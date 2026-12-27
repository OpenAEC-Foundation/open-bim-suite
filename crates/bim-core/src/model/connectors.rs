//! The connectors of the catalogue in a model: one parametric connection of one to four members
//! (see [`crate::connector`]). One of a single member (a cap, a base plate, a stiffener) names
//! that member as its primary and its secondary.
use super::*;
use crate::precast::{self, Block, Floor, Plank, Support};
use bim_library::joint::{Form, Joint, Param, Place};

mod fitting;

/// The elements of a connector as the kernel takes them.
enum Joined {
    Members(Vec<Member>),
    /// Slabs and walls, by their outlines.
    Blocks(Vec<Block>),
    /// The slabs of one floor.
    Floor(Floor),
    /// What floors lie on, and all that is on it.
    Support(Support, Vec<Block>),
}

impl Joined {
    fn cuts(&self, j: &Joint) -> Result<JoinResult, Refusal> {
        match self {
            Joined::Members(m) => connector::cuts(j, m),
            Joined::Blocks(b) => precast::cuts(j, b),
            Joined::Floor(floor) => precast::in_floor(j, floor),
            Joined::Support(support, over) => precast::on_support(j, support, over),
        }
    }

    fn fitted(&self, j: &Joint) -> Result<Joint, Refusal> {
        match self {
            Joined::Members(m) => connector::fitted(j, m),
            Joined::Blocks(b) => precast::fitted(j, b),
            Joined::Floor(floor) => floor.fitted(j),
            Joined::Support(support, over) => precast::on_support(j, support, over).map(|_| *j),
        }
    }
}

impl Model {
    /// What the connector `j` of `c` does to its members, in the frame of tile (0, 0).
    pub(super) fn connector_join(&self, c: &ConnectionDef, j: &Joint) -> Result<(Vec<ElementId>, JoinResult), Refusal> {
        let ids: Vec<ElementId> = if j.members == 1 { vec![c.primary] } else { c.members().collect() };
        let single = c.primary == c.secondary && c.others.is_empty();
        if single != (j.members == 1) || ids.len() != usize::from(j.members) {
            return Err(Refusal::TwoMembers);
        }
        let result = self.connector_members(&ids, j)?.cuts(j)?;
        Ok((ids, result))
    }

    /// The connector `j` of `c` with the nearest sizes that fit its members; none where none do.
    pub(super) fn fitted_connector(&self, c: &ConnectionDef, j: &Joint) -> Option<Joint> {
        let ids: Vec<ElementId> = if j.members == 1 { vec![c.primary] } else { c.members().collect() };
        self.connector_members(&ids, j).ok()?.fitted(j).ok()
    }

    /// What the connectors between precast slabs and walls take out of element `id`, a planar
    /// one or a system, in its tile's frame.
    pub(super) fn recesses(&self, element: &Element) -> Vec<Solid> {
        let offset = self.grid.offset(TileKey::default(), element.tile);
        let mut all = Vec::new();
        for e in self.connections_of(element.id) {
            let Shape::Connection(c) = &e.shape else { continue };
            let ConnectionKind::Joint(j) = &c.kind else { continue };
            if !precast::joins_blocks(j.form) {
                continue;
            }
            let joined = self.join_of(e);
            let Ok((ids, made)) = joined.as_ref() else { continue };
            all.extend(made.removals.iter().filter(|(k, _)| ids.get(*k) == Some(&element.id)).map(|(_, s)| s.translated(offset)));
        }
        all
    }

    /// The stretches connection `joint` cuts off the ends of member `id` that `of` says, up to where it is whole
    /// again: none where it makes that longer, and none of a round member (its hoops are not cut
    /// lower, nor left out).
    fn cut_off(&self, id: ElementId, joint: &Element, of: impl Fn(MemberEnd) -> bool) -> Vec<crate::reinforcement::Tongue> {
        let Shape::Connection(c) = &joint.shape else { return Vec::new() };
        let (Ok(def), true) = (self.member(id), c.joins(id)) else { return Vec::new() };
        let (Ok((axes, length)), Ok(profile)) = (crate::element::linear_axes(&def), def.profile.profile()) else { return Vec::new() };
        let joined = self.join_of(joint);
        let Ok((ids, made)) = joined.as_ref() else { return Vec::new() };
        let (lo, hi) = profile.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        if crate::reinforcement::caged(&profile).is_some_and(|(_, round)| round) {
            return Vec::new();
        }
        let ends = made.trims.iter().filter(|(k, end, plane)| ids.get(*k) == Some(&id) && of(*end) && plane.normal.dot(axes.z).abs() > 1e-3);
        ends.map(|(_, end, plane)| {
            let whole = |from: f64, to: f64, cut: f64| crate::reinforcement::Tongue { from, to, lo: lo.y, hi: hi.y, cut };
            let along = |x: f64, y: f64| (plane.point - axes.origin - axes.x * x - axes.y * y).dot(plane.normal) / plane.normal.dot(axes.z);
            let corners = [along(lo.x, lo.y), along(hi.x, lo.y), along(hi.x, hi.y), along(lo.x, hi.y)].into_iter();
            // made longer than its line is, as a column that comes up to the pad under a beam
            let least = match end {
                MemberEnd::Start => -corners.clone().fold(f64::NEG_INFINITY, f64::max),
                MemberEnd::End => corners.clone().fold(f64::INFINITY, f64::min) - length,
            };
            if least > 1e-3 {
                return if *end == MemberEnd::Start { whole(-least, 0.0, 0.0) } else { whole(length, length + least, length) };
            }
            let (from, to) = match end {
                MemberEnd::Start => (0.0, corners.fold(0.0, f64::max)),
                MemberEnd::End => (corners.fold(length, f64::min), length),
            };
            crate::reinforcement::Tongue { from, to, lo: 0.0, hi: 0.0, cut: along(0.0, 0.0) }
        })
        .filter(|t| t.to - t.from > 1e-3 && t.to - t.from < length)
        .collect()
    }

    /// Member `id` as floors lie on it: as far as other members do not cut it off.
    fn as_support(&self, id: ElementId) -> Result<LinearDef, Refusal> {
        let mut def = self.member(id)?;
        let along = (def.end - def.start).normalize_or_zero();
        let length = def.start.distance(def.end);
        let (mut from, mut to) = (0.0_f64, length);
        for e in self.connections_of(id) {
            let Shape::Connection(c) = &e.shape else { continue };
            if matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre | ConnectionKind::ButtToProfile) {
                for t in self.cut_off(id, e, |_| true) {
                    if t.from + t.to < length { from = from.max(t.to) } else { to = to.min(t.from) }
                }
            }
        }
        if to - from > 0.05 {
            (def.start, def.end) = (def.start + along * from, def.start + along * to);
        }
        Ok(def)
    }

    /// What the connectors of concrete member `id` leave of its ends where they halve it: its
    /// reinforcement stays in that. An end cut off by a connection of any kind is a tongue with
    /// nothing left, one that reaches on past its line a tongue of the whole section. Empty for a member that is not cut over its whole width.
    pub fn tongues(&self, id: ElementId) -> Vec<crate::reinforcement::Tongue> {
        let mut found = Vec::new();
        let halving = |e: &&Element| matches!(&e.shape, Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) if j.of == bim_library::joint::Material::Precast && !precast::joins_blocks(j.form));
        let mut joints = self.connections_of(id).filter(|e| matches!(e.shape, Shape::Connection(_))).peekable();
        if joints.peek().is_none() {
            return found;
        }
        let (halved, others): (Vec<&Element>, Vec<&Element>) = joints.partition(|e| halving(e));
        let Ok(def) = self.member(id) else { return found };
        let (Ok((axes, length)), Ok(profile)) = (crate::element::linear_axes(&def), def.profile.profile()) else { return found };
        let (lo, hi) = profile.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        // where several cut the same end, one of them does (see `Model::joined`)
        let mut by: std::collections::HashMap<MemberEnd, (Option<f64>, ElementId)> = Default::default();
        for e in self.connections_of(id) {
            let Shape::Connection(c) = &e.shape else { continue };
            if !c.joins(id) {
                continue;
            }
            let joined = self.join_of(e);
            let Ok((ids, made)) = joined.as_ref() else { continue };
            for (_, end, plane) in made.trims.iter().filter(|(k, ..)| ids.get(*k) == Some(&id)) {
                let at = crate::join::along(&axes, plane);
                if by.get(end).is_none_or(|(before, _)| crate::join::shorter(*end, *before, at)) {
                    by.insert(*end, (at, e.id));
                }
            }
        }
        let cuts = |end: MemberEnd, c: ElementId| by.get(&end).is_some_and(|(_, own)| *own == c);
        for e in others {
            if let Shape::Connection(c) = &e.shape {
                // (what joins slabs and walls does nothing to the ends of what they lie on)
                if !matches!(&c.kind, ConnectionKind::Joint(j) if precast::joins_blocks(j.form)) {
                    found.extend(self.cut_off(id, e, |end| cuts(end, e.id)));
                }
            }
        }
        for e in halved {
            let joined = self.join_of(e);
            let Ok((ids, made)) = joined.as_ref() else { continue };
            let own = |k: &usize| ids.get(*k) == Some(&id);
            let from = found.len();
            for (_, tool) in made.removals.iter().filter(|(k, _)| own(k)) {
                let within: Vec<DVec3> = tool.positions.iter().map(|p| *p - axes.origin).map(|q| DVec3::new(q.dot(axes.x), q.dot(axes.y), q.dot(axes.z))).collect();
                let (a, b) = within.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), q| (a.min(*q), b.max(*q)));
                if a.x > lo.x + 1e-3 || b.x < hi.x - 1e-3 {
                    continue;
                }
                let left = if a.y <= lo.y + 1e-3 && b.y < hi.y - 1e-3 { (b.y, hi.y) } else if b.y >= hi.y - 1e-3 && a.y > lo.y + 1e-3 { (lo.y, a.y) } else { continue };
                // how far it goes in on the member's own line
                let at_start = a.z + b.z < length;
                let on_line = within.iter().flat_map(|p| within.iter().map(move |q| (*p, *q))).filter(|(p, q)| p.x < 0.0 && q.x > 0.0).map(|(p, q)| p.z + (q.z - p.z) * p.x / (p.x - q.x));
                let cut = on_line.reduce(|m, z| if at_start { m.max(z) } else { m.min(z) }).unwrap_or(if at_start { b.z } else { a.z });
                found.push(crate::reinforcement::Tongue { from: a.z, to: b.z, lo: left.0, hi: left.1, cut });
            }
            if found.len() == from {
                found.extend(self.cut_off(id, e, |end| cuts(end, e.id)));
                continue;
            }
            // each as far as the member is left
            for (_, end, plane) in made.trims.iter().filter(|(k, end, _)| own(k) && cuts(*end, e.id)) {
                let at = (plane.point - axes.origin).dot(axes.z);
                for t in &mut found[from..] {
                    if *end == MemberEnd::Start { t.from = t.from.max(at) } else { t.to = t.to.min(at) }
                }
            }
            for t in &mut found[from..] {
                if made.trims.iter().all(|(k, ..)| !own(k)) {
                    (t.from, t.to) = (t.from.max(0.0), t.to.min(length));
                }
            }
        }
        found
    }

    /// Where a connector between precast slabs and walls stands: the middle of what their boxes
    /// have in common, or lies between them; of one floor its own middle.
    pub(super) fn blocks_node(&self, c: &ConnectionDef) -> Option<DVec3> {
        let bounds = |b: Block| {
            let (lo, hi) = b.outline.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            (lo.extend(b.bottom), hi.extend(b.top))
        };
        // on a support: over the middle of that
        if matches!(c.kind, ConnectionKind::Joint(j) if j.form == Form::Infill) {
            let (lo, hi) = bounds(self.block(c.primary).ok()?);
            return Some(((lo + hi) / 2.0).with_z(hi.z));
        }
        let boxes: Vec<(DVec3, DVec3)> = c.members().map(|id| self.block(id).ok().map(bounds)).collect::<Option<_>>()?;
        let (lo, hi) = boxes.iter().fold((DVec3::NEG_INFINITY, DVec3::INFINITY), |(lo, hi), b| (lo.max(b.0), hi.min(b.1)));
        Some((lo + hi) / 2.0)
    }

    /// Element `id` as a block a connector between precast slabs and walls joins: a wall, a level
    /// slab, a floor system, or a straight member that lies level or stands upright.
    fn block(&self, id: ElementId) -> Result<Block, Refusal> {
        let e = self.get(id).ok_or(Refusal::Missing)?;
        let offset = self.grid.origin(e.tile);
        let at = |b: Block| b.moved(offset);
        match &e.shape {
            Shape::Planar(p) => match &p.form {
                PlanarForm::Wall { start, end, base, height } => Ok(at(Block::strip(*start, *end, p.total_thickness(), *base, base + height))),
                PlanarForm::Slab { outline, top, slope: None, .. } => Ok(at(Block::new(outline.clone(), top - p.total_thickness(), *top))),
                _ => Err(Refusal::NotLinear),
            },
            Shape::System(s) => crate::system::deck(s).map(at).ok_or(Refusal::NotLinear),
            Shape::Linear(_) if self.kind_of(id).is_some_and(LinearKind::is_member) => Block::of(&Member::of(&self.as_support(id)?)?).ok_or(Refusal::NotLinear),
            _ => Err(Refusal::NotLinear),
        }
    }

    /// Whether element `id` is a floor: a level slab, a system that lies or a hollow slab by itself.
    fn is_floor(&self, id: ElementId) -> bool {
        self.get(id).is_some_and(|e| matches!(&e.shape, Shape::Linear(_)) && self.block(id).is_ok_and(|b| !b.cores.is_empty()) || matches!(&e.shape, Shape::System(s) if s.system_type.as_ref().is_some_and(|t| t.lying)) || matches!(&e.shape, Shape::Planar(p) if matches!(p.form, PlanarForm::Slab { slope: None, .. })))
    }

    /// Whether floors may lie along element `id`: no floor itself, and no column.
    fn is_support(&self, id: ElementId) -> bool {
        !self.is_floor(id) && !self.member(id).is_ok_and(|m| (m.end - m.start).truncate().length() < 1e-3)
    }

    /// The members `ids` as a connector `j` takes them: structural members, each once; for a base
    /// plate the first may be the slab under the column's foot.
    fn connector_members(&self, ids: &[ElementId], j: &Joint) -> Result<Joined, Refusal> {
        if (1..ids.len()).any(|k| ids[..k].contains(&ids[k])) {
            return Err(Refusal::SameMember);
        }
        if precast::joins_blocks(j.form) {
            if let [only] = ids {
                let e = self.get(*only).ok_or(Refusal::Missing)?;
                let Shape::System(s) = &e.shape else { return Err(Refusal::NotLinear) };
                let offset = self.grid.origin(e.tile);
                let at = |b: Block| b.moved(offset);
                let moved = |p: Plank| Plank { origin: p.origin + offset.truncate(), bottom: p.bottom + offset.z, top: p.top + offset.z, ..p };
                return Ok(Joined::Floor(Floor {
                    whole: crate::system::deck(s).map(at),
                    seams: crate::system::slab_seams(s).into_iter().map(|pair| pair.map(at)).collect(),
                    planks: crate::system::planks(s).into_iter().map(moved).collect(),
                }));
            }
            let blocks: Vec<Block> = ids.iter().map(|id| self.block(*id)).collect::<Result<_, _>>()?;
            if j.form != Form::Infill {
                return Ok(Joined::Blocks(blocks));
            }
            let (base, over) = blocks.split_first().ok_or(Refusal::TwoMembers)?;
            // a beam with a ledge carries them on that
            let floors = ids[1..].iter().zip(over).filter(|(id, _)| self.is_floor(**id)).map(|(_, b)| b);
            let mut floors: Vec<&Block> = floors.collect();
            // where some lie on top of it, a lower one is beside it: on what carries its end
            if floors.iter().any(|b| b.bottom >= base.top - precast::SEAT) {
                floors.retain(|b| b.bottom >= base.top - precast::SEAT);
            }
            let (bottom, top) = floors.into_iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), b| (lo.min(b.bottom), hi.max(b.top)));
            let support = match self.as_support(ids[0]).and_then(|def| Member::of(&def)) {
                Ok(m) if bottom < top => Support::of(&m, bottom, top).ok_or(Refusal::NotTouching)?,
                _ => Support::level(base.clone()),
            };
            return Ok(Joined::Support(support, over.to_vec()));
        }
        ids.iter()
            .enumerate()
            .map(|(k, &id)| {
                let on_slab = k == 0 && matches!(j.form, Form::Foot | Form::Socket | Form::Rods) && ids.len() == 2 && self.member(id) == Err(Refusal::NotLinear);
                let def = if on_slab {
                    self.slab_under(id, &self.member(ids[1])?)?
                } else {
                    let def = self.member(id)?;
                    if !self.kind_of(id).is_some_and(LinearKind::is_member) {
                        return Err(Refusal::NotLinear);
                    }
                    def
                };
                Member::of(&def)
            })
            .collect::<Result<_, _>>()
            .map(Joined::Members)
    }

    /// The order of `ids` and the sizes with which the connector `j` can be made of them: the
    /// order given where it goes, else one in which it does (a beam picked before its column);
    /// the sizes of `j` where they fit, else the nearest that do ([`connector::fitted`]). The
    /// reason it cannot be made in the order given where it goes in none.
    pub fn connector_for(&self, ids: &[ElementId], j: &Joint) -> Result<(Vec<ElementId>, Joint), Refusal> {
        if j.form == Form::Infill {
            // the support first, whichever it was picked as; of floors as many as lie on it
            let j = j.joining(u8::try_from(ids.len()).map_err(|_| Refusal::TwoMembers)?);
            if ids.len() < 2 || j.check().is_err() {
                return Err(Refusal::TwoMembers);
            }
            let mut why = Refusal::NotTouching;
            for first in ids.iter().filter(|id| self.is_support(**id)) {
                let order: Vec<ElementId> = std::iter::once(*first).chain(ids.iter().copied().filter(|id| id != first)).collect();
                match self.connector_members(&order, &j).and_then(|m| m.cuts(&j)) {
                    Ok(_) => return Ok((order, j)),
                    Err(e) => why = e,
                }
            }
            return Err(why);
        }
        if ids.is_empty() || ids.len() != usize::from(j.members) {
            return Err(Refusal::TwoMembers);
        }
        let mut orders = vec![Vec::new()];
        for _ in ids {
            orders = orders.iter().flat_map(|o: &Vec<ElementId>| ids.iter().filter(|id| !o.contains(id)).map(|id| o.iter().copied().chain([*id]).collect()).collect::<Vec<_>>()).collect();
        }
        if orders.is_empty() {
            return Err(Refusal::SameMember);
        }
        let mut first = None;
        let mut sized = Vec::new();
        for order in orders {
            let made = self.connector_members(&order, j).and_then(|members| members.cuts(j).map_err(|why| {
                if why == Refusal::BoltsDoNotFit {
                    sized.push((order.clone(), members));
                }
                why
            }));
            match made {
                Ok(_) => return Ok(self.from_outside(order, *j)),
                Err(why) => _ = first.get_or_insert(why),
            }
        }
        for (order, members) in sized {
            if let Ok(fits) = members.fitted(j) {
                return Ok(self.from_outside(order, fits));
            }
        }
        Err(first.unwrap_or(Refusal::NotTouching))
    }

    /// Ducts measured from the outside of their walls: the outside is the side no floor lies on
    /// near the joint. Where there is one on both sides or on neither, `j` as it was.
    fn from_outside(&self, order: Vec<ElementId>, j: Joint) -> (Vec<ElementId>, Joint) {
        if j.form != Form::Ducts || j.get(Param::Inset) <= 0.0 || order.len() < 2 {
            return (order, j);
        }
        let turned = || -> Option<Joint> {
            let (below, above) = (self.block(order[0]).ok()?, self.block(order[1]).ok()?);
            let (t, n) = above.axis()?;
            let ((x0, x1), (y0, y1)) = (above.reach(t), above.reach(n));
            let floors: Vec<Block> = self
                .iter()
                .filter(|e| matches!(&e.shape, Shape::System(_)) || matches!(&e.shape, Shape::Planar(p) if matches!(p.form, PlanarForm::Slab { .. })))
                .filter_map(|e| self.block(e.id).ok())
                .filter(|b| b.top > below.top - 0.6 && b.top < above.bottom + 0.3)
                .collect();
            let lies = |p: DVec2| floors.iter().any(|f| crate::predicates::point_in_ring(p, &f.outline) == crate::predicates::Inside::Inside);
            let side = |y: f64| [0.2, 0.5, 0.8].iter().filter(|s| lies(t * (x0 + (x1 - x0) * **s) + n * y)).count();
            let (left, right) = (side(y0 - 0.4), side(y1 + 0.4));
            (left != right).then(|| j.with(Param::Flip, f64::from(u8::from(right > left))))
        };
        match turned() {
            Some(turned) if self.connector_members(&order, &turned).is_ok_and(|m| m.cuts(&turned).is_ok()) => (order, turned),
            _ => (order, j),
        }
    }

    /// The groups of `ids` the connector `j` can be tried on: each element for one of a single
    /// element; for one of precast slabs and walls every two or three of them that touch in a row;
    /// for one of two members in a line every two that meet end to end, first the one that runs
    /// up to the joint, so that along a row of beams drawn one way each carries the next; for one
    /// of beams on a column head every column with as many beams on it as the connector takes.
    /// For one of a beam to a column or to a beam every beam with each that its end meets, and for
    /// one under a column every column with what it stands on. None for another connector of more
    /// members ([`Model::connects_many`]): which of them it joins has to be picked.
    pub fn connector_groups(&self, ids: &[ElementId], j: &Joint) -> Vec<Vec<ElementId>> {
        if j.members == 1 {
            return ids.iter().map(|id| vec![*id]).collect();
        }
        let members = || -> Vec<(ElementId, Member)> {
            ids.iter().filter(|id| self.kind_of(**id).is_some_and(LinearKind::is_member)).filter_map(|id| Some((*id, Member::of(&self.member(*id).ok()?).ok()?))).collect()
        };
        if j.form == Form::Head {
            let members = members();
            let flat = |p: DVec3| p.with_z(0.0);
            return members
                .iter()
                .filter(|(_, c)| c.axes.z.z.abs() > 0.99)
                .filter_map(|(id, c)| {
                    let top = if c.start().z > c.end().z { c.start() } else { c.end() };
                    // its axis over the column, and the column up into it or as far under it as a
                    // pad, a plate or a screed is thick
                    let on = members.iter().filter(|(_, b)| b.axes.z.z.abs() < 0.1).filter(|(_, b)| {
                        let (low, high) = b.profile.outer().iter().map(|p| (b.start() + b.axes.x * p.x + b.axes.y * p.y).z).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
                        crate::join::to_segment(flat(top), flat(b.start()), flat(b.end())) < c.radius() + 0.05 && top.z > low - 0.2 && top.z < high
                    });
                    let group: Vec<ElementId> = std::iter::once(*id).chain(on.map(|(b, _)| *b)).collect();
                    (group.len() == usize::from(j.members)).then_some(group)
                })
                .collect();
        }
        if j.members == 2 && j.place == Place::Line {
            let members = members();
            let mut groups = Vec::new();
            for (k, (a, first)) in members.iter().enumerate() {
                for (b, second) in &members[k + 1..] {
                    // (columns drawn with the bed of mortar between them)
                    let met = match crate::join::over_a_joint(first, second, if j.form == Form::Rods { crate::connector::BED } else { 0.0 }) {
                        Ok((ends, p, n, _)) => Ok((ends, p, n)),
                        Err(_) => crate::join::nearly_in_line(first, second, crate::connector::SEAT_TURN),
                    };
                    match met {
                        Ok(((MemberEnd::Start, MemberEnd::End), ..)) => groups.push(vec![*b, *a]),
                        Ok(_) => groups.push(vec![*a, *b]),
                        Err(_) => {}
                    }
                }
            }
            return groups;
        }
        if j.members == 2 && matches!(j.place, Place::ColumnFlange | Place::ColumnWeb | Place::BeamToBeam | Place::Knee | Place::Base) {
            return self.framed(ids, j.place);
        }
        if !precast::joins_blocks(j.form) || j.members > 3 && j.form != Form::Infill {
            return Vec::new();
        }
        let boxes: Vec<(ElementId, DVec3, DVec3)> = ids
            .iter()
            .filter_map(|id| {
                let b = self.block(*id).ok()?;
                let (lo, hi) = b.outline.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                Some((*id, lo.extend(b.bottom), hi.extend(b.top)))
            })
            .collect();
        if j.form == Form::Infill {
            // each beam or wall with the floors on it, and what goes through or stands beside those
            let within = |a: &(ElementId, DVec3, DVec3), b: &(ElementId, DVec3, DVec3)| a.1.truncate().cmplt(b.2.truncate() - 0.005).all() && b.1.truncate().cmplt(a.2.truncate() - 0.005).all();
            // (asked once of each: over a storey there are a thousand)
            let floors: std::collections::HashSet<ElementId> = boxes.iter().map(|b| b.0).filter(|id| self.is_floor(*id)).collect();
            return boxes
                .iter()
                .filter(|s| !floors.contains(&s.0) && self.is_support(s.0))
                .filter_map(|s| {
                    // under them, or beside them with a ledge
                    let on: Vec<_> = boxes.iter().filter(|f| floors.contains(&f.0) && within(s, f) && f.1.z > s.1.z + 0.05 && f.1.z < s.2.z + 0.13).collect();
                    on.first()?;
                    // (floors of more than one height, the shell of a wide slab beside a hollow-core
                    // one: a column beside any of them counts)
                    let (lo, hi) = on.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), f| (lo.min(f.1.z), hi.max(f.2.z)));
                    let more = boxes.iter().filter(|o| o.0 != s.0 && !floors.contains(&o.0) && within(s, o) && o.1.z < hi - 0.02 && o.2.z > lo + 0.02);
                    let group: Vec<ElementId> = std::iter::once(s.0).chain(on.iter().map(|f| f.0)).chain(more.map(|o| o.0)).collect();
                    (group.len() <= usize::from(bim_library::joint::MOST_ON_SUPPORT)).then_some(group)
                })
                .collect();
        }
        // walls coupled over the joint between the floors stand that much apart
        let apart = if j.form == Form::Ducts && j.members == 2 { DVec3::new(0.11, 0.11, precast::DUCT_JOINT) } else { DVec3::splat(0.11) };
        let touch = |a: usize, b: usize| a != b && boxes[a].1.cmple(boxes[b].2 + apart).all() && boxes[b].1.cmple(boxes[a].2 + apart).all();
        let n = boxes.len();
        let beside: Vec<Vec<usize>> = (0..n).map(|a| (0..n).filter(|b| touch(a, *b)).collect()).collect();
        let mut groups = Vec::new();
        for (mid, near) in beside.iter().enumerate() {
            for (k, a) in near.iter().enumerate() {
                if j.members == 2 {
                    if *a > mid {
                        groups.push(vec![boxes[mid].0, boxes[*a].0]);
                    }
                    continue;
                }
                groups.extend(near[k + 1..].iter().map(|b| vec![boxes[*a].0, boxes[*b].0, boxes[mid].0]));
            }
        }
        groups
    }

    /// Whether [`Model::connector_groups`] finds by itself, among more elements than `j` joins, those
    /// it is made between.
    pub fn connects_many(j: &Joint) -> bool {
        j.members == 1 || j.members <= 3 && precast::joins_blocks(j.form) || j.form == Form::Head
            || j.members == 2 && matches!(j.place, Place::Line | Place::ColumnFlange | Place::ColumnWeb | Place::BeamToBeam | Place::Knee | Place::Base)
    }

    /// The pairs of `ids` that meet at `place`, first the one that runs on: a beam's end at a
    /// column or at another beam, or a column's foot on what it stands on.
    fn framed(&self, ids: &[ElementId], place: Place) -> Vec<Vec<ElementId>> {
        let members: Vec<(ElementId, LinearKind, Member)> = ids
            .iter()
            .filter_map(|id| Some((*id, self.kind_of(*id).filter(|k| k.is_member())?, Member::of(&self.member(*id).ok()?).ok()?)))
            .collect();
        let (on, of) = match place {
            Place::Base => (None, LinearKind::Column),
            Place::BeamToBeam => (Some(LinearKind::Beam), LinearKind::Beam),
            _ => (Some(LinearKind::Column), LinearKind::Beam),
        };
        let mut groups: Vec<Vec<ElementId>> = Vec::new();
        for (id, _, m) in members.iter().filter(|(_, kind, _)| *kind == of) {
            for (host, kind, h) in members.iter().filter(|(host, kind, _)| host != id && on.is_none_or(|on| on == *kind)) {
                let meet = if place == Place::Base {
                    let foot = m.start().z.min(m.end().z);
                    match kind {
                        LinearKind::Column => crate::join::over_a_joint(h, m, crate::connector::BED).is_ok_and(|(_, p, ..)| p.z < foot + crate::model::JOIN_TOLERANCE),
                        _ => crate::join::butt_frame(h, m).is_ok_and(|(end, ..)| (m.end_of(end).0.z - foot).abs() < 1e-6),
                    }
                } else {
                    crate::join::butt_frame(h, m).is_ok()
                };
                // (two beams that meet in a corner: once)
                if meet && !groups.iter().any(|g| g[0] == *id && g[1] == *host) {
                    groups.push(vec![*host, *id]);
                }
            }
            if place == Place::Base {
                let Ok(def) = self.member(*id) else { continue };
                groups.extend(ids.iter().filter(|slab| self.slab_under(**slab, &def).is_ok()).map(|slab| vec![*slab, *id]));
            }
        }
        groups
    }

    /// Joins `ids` (one to four members, in any order) with the connector `j`, named `name`, in
    /// the place of the connections that joined just these before. Returns the connection and
    /// the connector as it was made: smaller where the members are too small for `j`.
    pub fn connect_with(&mut self, ids: &[ElementId], j: &Joint, name: &str) -> Result<(ElementId, Joint), Refusal> {
        let (order, made) = self.connector_for(ids, j)?;
        let kind = ConnectionKind::Joint(made);
        let id = if let [only] = order[..] {
            self.connect_single(only, made, name)?
        } else {
            self.connect_node(&order, kind, name)?
        };
        Ok((id, made))
    }

    /// A connector of one member: in the place of one of the same form at the same end.
    fn connect_single(&mut self, id: ElementId, made: Joint, name: &str) -> Result<ElementId, Refusal> {
        let shape = Shape::Connection(ConnectionDef::new(ConnectionKind::Joint(made), id, id));
        let same = self.connections_of(id).find(|e| matches!(&e.shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Joint(o) if o.members == 1 && o.form == made.form && o.on(Param::AtStart) == made.on(Param::AtStart) && o.count(Param::Sides) == made.count(Param::Sides)))).cloned();
        let mut next = self.clone();
        let joint = match same {
            Some(mut e) => {
                (e.shape, e.name) = (shape, name.into());
                let id = e.id;
                next.replace(e)?;
                id
            }
            None => next.add(Element::in_project(&self.grid, name, self.elements[&id].level.clone(), shape))?,
        };
        if next.evaluate(id)?.is_empty() {
            return Err(Refusal::TooShortForFitting);
        }
        *self = next;
        Ok(joint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SystemDef;
    use crate::boolean::{boolean, BooleanOp};
    use crate::solid::Solid;
    use bim_library::joint::{catalogue, entry};

    fn model_of(j: &Joint) -> (Model, Vec<ElementId>) {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        // one for the joints of a floor: a floor of three slabs
        if precast::joins_blocks(j.form) && j.members == 1 {
            // (bars across go over wide slabs)
            let laid = if j.form == Form::CrossBars { floor_of("system.wide-slab-200", 7.2, 6.0) } else { floor(3.6, 6.0) };
            let id = m.add(Element::in_project(&grid, "floor", None, Shape::System(laid))).unwrap();
            return (m, vec![id]);
        }
        let ids = connector::example(j).into_iter().map(|l| m.add(Element::in_project(&grid, "m", None, Shape::Linear(l))).unwrap()).collect();
        (m, ids)
    }

    #[test]
    fn every_connector_joins_the_members_of_a_model_picked_in_any_order() {
        let wrong: Vec<String> = std::thread::scope(|scope| {
            let work: Vec<_> = (0..4)
                .map(|t| {
                    scope.spawn(move || {
                        catalogue()
                            .iter()
                            .skip(t)
                            .step_by(4)
                            .filter_map(|e| {
                                let (mut m, mut ids) = model_of(&e.joint);
                                ids.reverse();
                                let (joint, made) = match m.connect_with(&ids, &e.joint, "C") {
                                    Ok(done) => done,
                                    Err(why) => return Some(format!("{}: {why:?}", e.key)),
                                };
                                if made.members != e.joint.members || ids.iter().any(|id| m.connections_of(*id).count() != 1) {
                                    return Some(format!("{}: not one connection", e.key));
                                }
                                // it stays when the joins are looked over, and comes back from a file as it was
                                m.update_joins("J", Some(&ids));
                                let Some(kept) = m.get(joint) else { return Some(format!("{}: gone", e.key)) };
                                let text = serde_json::to_string(kept).unwrap();
                                (serde_json::from_str::<Element>(&text).ok().as_ref() != Some(kept)).then(|| format!("{}: not read back", e.key))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            work.into_iter().flat_map(|w| w.join().unwrap()).collect()
        });
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    /// A floor of 200 thick hollow-core slabs with its top at 0.
    fn floor(length: f64, span: f64) -> SystemDef {
        floor_of("system.hollow-core-200", length, span)
    }

    fn floor_of(kind: &str, length: f64, span: f64) -> SystemDef {
        let library = bim_library::Library::starter();
        let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(length, 0.0), base: 0.0, height: span, spacing: DVec2::ONE, member: DVec2::splat(0.05), panel: 0.1, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, grid: None, pitch: 0.0 };
        s.laid(library.system_type(kind).unwrap()).unwrap()
    }

    #[test]
    fn bars_lie_across_the_joints_of_a_wide_slab_floor_on_its_plates() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let id = m.add(Element::in_project(&grid, "floor", None, Shape::System(floor_of("system.wide-slab-200", 7.2, 6.0)))).unwrap();
        let before = volume(&m, id);
        let (bars, _) = m.connect_with(&[id], &entry("precast.cross_bars.floor").unwrap().joint, "Bars").unwrap();
        let made = m.evaluate(bars).unwrap();
        // two joints of 6 m between three plates, a bar at every 200
        assert_eq!(made.len(), 2 * 30);
        for part in made.iter() {
            let (lo, hi) = part.solid.bounds();
            assert!((hi.x - lo.x - 1.0).abs() < 1e-6 && (-0.1401..-0.13).contains(&lo.z) && hi.z < -0.02, "on the plate of 60 and in the topping: {lo} {hi}");
        }
        assert!((volume(&m, id) - before).abs() < 1e-9, "nothing is taken out of the floor");
        // hollow slabs have nothing to lay them in
        let hollow = m.add(Element::in_project(&grid, "floor", None, Shape::System(SystemDef { start: DVec2::new(20.0, 0.0), end: DVec2::new(23.6, 0.0), ..floor(3.6, 6.0) }))).unwrap();
        assert!(m.connect_with(&[hollow], &entry("precast.cross_bars.floor").unwrap().joint, "Bars").err() == Some(Refusal::NoTopping));
    }

    fn volume(m: &Model, id: ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    #[test]
    fn a_hammerhead_recess_is_taken_out_of_the_slabs_of_a_floor_in_one_joint_or_in_each() {
        let j = entry("precast.hammer.floor").unwrap().joint;
        let (mut m, ids) = model_of(&j);
        let whole = volume(&m, ids[0]);
        let (joint, made) = m.connect_with(&ids, &j, "Hammerhead").unwrap();
        let each = whole - volume(&m, ids[0]);
        assert!(each > 0.0);
        let count = |m: &Model, class: &str| m.evaluate(joint).unwrap().iter().filter(|p| p.class == class).count();
        // two joints between three slabs, two recesses in each: two stirrups and four bars in one
        assert_eq!(count(&m, "IfcReinforcingBar"), 24);
        assert_eq!(m.evaluate(joint).unwrap().iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")).count(), 4);
        // the head of each opens a core, which is filled past it up to its plugs
        let floor = m.get(ids[0]).unwrap().clone();
        let Shape::System(s) = &floor.shape else { panic!() };
        let cores: Vec<f64> = crate::system::planks(s).iter().flat_map(|p| p.cores.clone()).collect();
        for p in m.evaluate(joint).unwrap().iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")) {
            let (lo, hi) = p.solid.bounds();
            assert!((hi.y - lo.y - 0.54).abs() < 1e-6 && (lo.z + 0.169).abs() < 1e-6, "{lo} {hi}");
            assert!(cores.iter().any(|c| (c - 0.055 - lo.x).abs() < 1e-6) && cores.iter().any(|c| (c + 0.055 - hi.x).abs() < 1e-6), "{lo} {hi}: {cores:?}");
            assert!(crate::Mesh::of(&p.solid).is_ok());
        }
        // at a quarter and three quarters of the span
        let at: Vec<f64> = m.evaluate(joint).unwrap().iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")).map(|p| { let (lo, hi) = p.solid.bounds(); (lo.y + hi.y) / 2.0 }).collect();
        assert!(at.iter().all(|y| (y - 1.5).abs() < 1e-6 || (y - 4.5).abs() < 1e-6), "{at:?}");
        // only in the second joint
        let mut one = m.get(joint).unwrap().clone();
        let Shape::Connection(c) = &mut one.shape else { panic!() };
        c.kind = ConnectionKind::Joint(made.with(Param::Seam, 2.0));
        m.edit_connected(vec![one], &[]).unwrap();
        assert_eq!(count(&m, "IfcReinforcingBar"), 12);
        let second = whole - volume(&m, ids[0]);
        assert!((each - 2.0 * second).abs() < 0.1 * each, "{each} {second}");
        // taken away, the floor is whole again
        m.remove(joint);
        assert!((volume(&m, ids[0]) - whole).abs() < 1e-9);
    }

    #[test]
    fn a_floor_gets_slots_in_the_ends_of_each_slab_and_hammerheads_along_its_outer_sides() {
        let slots = entry("precast.slot.floor").unwrap().joint;
        let (mut m, ids) = model_of(&slots);
        let whole = volume(&m, ids[0]);
        let (slot, made) = m.connect_with(&ids, &slots, "Slots").unwrap();
        let of = |m: &Model, id: ElementId, class: &str| m.evaluate(id).unwrap().into_iter().filter(|p| p.class == class).map(|p| p.solid.bounds()).collect::<Vec<_>>();
        // three slabs, two cores at both ends; every bar runs on past the end and down
        let bars = of(&m, slot, "IfcReinforcingBar");
        assert_eq!(bars.len(), 12);
        assert!(bars.iter().all(|(lo, hi)| (lo.y < -0.05 && hi.y > 0.7 && hi.y < 0.85) || (hi.y > 6.05 && lo.y > 5.15 && lo.y < 5.3)), "{bars:?}");
        assert!(bars.iter().all(|(lo, hi)| hi.z < 0.0 && hi.z - lo.z > 0.05));
        // each lies in a core: seven a slab, a core pitch apart about its middle
        let slab = |x: f64| (x / 1.2).floor() * 1.2 + 0.6;
        assert!(bars.iter().all(|(lo, hi)| { let x = (lo.x + hi.x) / 2.0; ((x - slab(x)).abs() - 0.163).abs() < 0.01 }), "{bars:?}");
        assert!(volume(&m, ids[0]) < whole);
        // every core is filled at both ends up to its plug, further in where it has a slot
        let fills: Vec<(DVec3, DVec3)> = m.evaluate(slot).unwrap().into_iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")).map(|p| p.solid.bounds()).collect();
        assert_eq!(fills.len(), 3 * 7 * 2, "one piece in each");
        let deep = |(lo, hi): &(DVec3, DVec3)| ((hi.y - lo.y) * 1000.0).round();
        assert_eq!(fills.iter().filter(|f| deep(f) == 810.0).count(), 12, "{fills:?}");
        assert_eq!(fills.iter().filter(|f| deep(f) == 190.0).count(), 30);
        assert!(fills.iter().all(|(lo, hi)| (hi.x - lo.x - 0.11).abs() < 1e-6 && hi.z.abs() < 1e-9 && (lo.z + 0.169).abs() < 1e-6));
        // hammerheads along the two outer sides go with them; those in the joints as well
        let sides = entry("precast.hammer.sides").unwrap().joint;
        let (outer, _) = m.connect_with(&ids, &sides, "Sides").unwrap();
        let (inner, _) = m.connect_with(&ids, &entry("precast.hammer.floor").unwrap().joint, "Joints").unwrap();
        assert_eq!(m.connections_of(ids[0]).count(), 3);
        let stirrups = of(&m, outer, "IfcReinforcingBar");
        assert_eq!(stirrups.len(), 2 * 2 * 3, "two stirrups and one bar in each of the four");
        assert!(stirrups.iter().any(|(lo, _)| lo.x < -0.05) && stirrups.iter().any(|(_, hi)| hi.x > 3.65), "out over the strip beside");
        assert!(m.evaluate(inner).is_ok());
        // a floor askew: the slots follow the ends of the slabs
        let mut askew = m.get(ids[0]).unwrap().clone();
        let Shape::System(s) = &mut askew.shape else { panic!() };
        s.outline = [(0.0, 0.0), (3.6, 0.9), (3.6, 5.5), (0.0, 6.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
        m.edit_connected(vec![askew], &[]).unwrap();
        let bars = of(&m, slot, "IfcReinforcingBar");
        assert_eq!(bars.len(), 12);
        let far = bars.iter().filter(|(lo, _)| lo.x > 2.4 && lo.y < 2.0).map(|(lo, _)| lo.y).fold(f64::INFINITY, f64::min);
        assert!(far > 0.6 && far < 0.8, "{far}");
        assert_eq!(made.members, 1);
        // too thin a floor is refused
        let thin = slots.with(Param::Depth, 0.19).with(Param::Cover, 0.08);
        assert!(precast::in_floor(&thin, &Floor::default()).is_err());
    }

    #[test]
    fn a_hammerhead_along_a_side_a_little_askew_opens_the_core_beside_it() {
        let sides = entry("precast.hammer.sides").unwrap().joint;
        let (mut m, ids) = model_of(&sides);
        let (joint, _) = m.connect_with(&ids, &sides, "Sides").unwrap();
        // 180 and 400 out of true over the six metres of the slabs
        for (out, off) in [(0.18, 0.012), (0.4, 0.025)] {
            let mut floor = m.get(ids[0]).unwrap().clone();
            let Shape::System(s) = &mut floor.shape else { panic!() };
            s.outline = [(0.0, 0.0), (3.6, 0.0), (3.6, 6.0), (out, 6.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
            let cores: Vec<f64> = crate::system::planks(s).iter().flat_map(|p| p.cores.clone()).collect();
            m.edit_connected(vec![floor], &[]).unwrap();
            let fills: Vec<_> = m.evaluate(joint).unwrap().iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")).map(|p| p.solid.bounds()).filter(|(lo, _)| lo.x < 1.0).collect();
            assert_eq!(fills.len(), 2, "{fills:?}");
            for (_, hi) in &fills {
                assert!(cores.iter().any(|c| (c + 0.055 - hi.x).abs() < off), "{out}: {hi}: {cores:?}");
            }
        }
    }

    #[test]
    fn a_strip_is_cast_on_a_support_between_all_that_lies_on_it() {
        let volume = |m: &Model, id: ElementId| m.evaluate(id).unwrap().iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")).map(|p| p.solid.volume()).sum::<f64>();
        let bars = |m: &Model, id: ElementId| m.evaluate(id).unwrap().iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).count();
        // two floors with 100 on a beam of 500 wide: 300 between them, over the 10 under them too
        let middle = entry("precast.infill.middle").unwrap().joint;
        let (mut m, ids) = model_of(&middle);
        let solids = |m: &Model| ids.iter().map(|id| m.evaluate(*id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>()).collect::<Vec<_>>();
        let alone = solids(&m);
        let (joint, made) = m.connect_with(&[ids[1], ids[0], ids[2]], &middle, "Strip").unwrap();
        assert_eq!(made.members, 3);
        assert_eq!(solids(&m), alone, "it takes nothing off them");
        let of = |m: &Model, id: ElementId| match &m.get(id).unwrap().shape { Shape::Connection(c) => c.primary, _ => panic!() };
        assert_eq!(of(&m, joint), ids[0], "the beam carries them");
        let long = 1.2 - 2.0 * 0.0015;
        assert!((volume(&m, joint) - 0.3 * 0.21 * long).abs() < 2e-3, "{}", volume(&m, joint));
        assert_eq!(bars(&m, joint), 4 + 4);
        // a column of 300 through it is left out, and it is found with all of it selected
        let up = LinearDef { start: DVec3::new(0.0, 0.0, -0.21), end: DVec3::new(0.0, 0.0, 2.0), profile: crate::ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() };
        let grid = m.grid;
        let column = m.add(Element::in_project(&grid, "column", None, Shape::Linear(up))).unwrap();
        let mut all = ids.clone();
        all.push(column);
        let groups = m.connector_groups(&all, &middle);
        assert!(groups.iter().any(|g| g[0] == ids[0] && g.len() == 4), "{groups:?}");
        let before = volume(&m, joint);
        let (joint, made) = m.connect_with(&all, &middle, "Strip").unwrap();
        assert_eq!(made.members, 4);
        assert!((before - volume(&m, joint) - 0.3 * 0.3 * 0.21).abs() < 1e-3);
        // on the ledge of a beam it lies between the upstand and the floor
        let end = entry("precast.infill.end").unwrap().joint;
        let (mut m, ids) = model_of(&end);
        let mut beam = m.get(ids[0]).unwrap().clone();
        let Shape::Linear(l) = &mut beam.shape else { panic!() };
        let step = [(-0.15, -0.2), (0.15, -0.2), (0.15, 0.4), (0.0, 0.4), (0.0, 0.2), (-0.15, 0.2)].map(DVec2::from).to_vec();
        l.profile = crate::ProfileDef::Polygon { outer: step.clone(), holes: Vec::new() };
        m.edit_connected(vec![beam.clone()], &[]).unwrap();
        let (joint, _) = m.connect_with(&ids, &end, "Strip").unwrap();
        let one = volume(&m, joint);
        let Shape::Linear(l) = &mut beam.shape else { panic!() };
        l.profile = crate::ProfileDef::Polygon { outer: step.iter().rev().map(|p| DVec2::new(-p.x, p.y)).collect(), holes: Vec::new() };
        m.edit_connected(vec![beam], &[]).unwrap();
        // on one side of the upstand 50 is left, on the other the floor would stand in it
        let mut both = [one, volume(&m, joint)];
        both.sort_by(f64::total_cmp);
        assert!((both[0] - 0.05 * 0.21 * long).abs() < 1e-3 || both[0] < 1e-6, "{both:?}");
        assert!((both[1] - 0.05 * 0.21 * long).abs() < 1e-3 || (both[1] - 0.15 * 0.21 * long).abs() < 1e-3, "{both:?}");
    }

    #[test]
    fn the_fills_of_a_floor_askew_lie_in_it_and_beside_each_other() {
        let slots = entry("precast.slot.floor").unwrap().joint;
        let (mut m, ids) = model_of(&slots);
        let ring: Vec<DVec2> = [[39.295, -4.511], [32.941, -2.334], [34.187, 1.022], [33.887, 1.114], [28.606, -14.283], [31.879, -15.456], [35.172, -16.532]].map(DVec2::from).to_vec();
        let mut floor = m.get(ids[0]).unwrap().clone();
        let Shape::System(s) = &mut floor.shape else { panic!() };
        *s = SystemDef { outline: ring.clone(), start: ring[4], end: ring[6], ..s.clone() }.laid(bim_library::Library::starter().system_type("system.hollow-core-320").unwrap()).unwrap();
        s.system_type.as_mut().unwrap().cores = Some(bim_library::system::Cores::new(4, 0.205, 0.262));
        m.edit_connected(vec![floor], &[]).unwrap();
        let mut parts = Vec::new();
        for key in ["precast.slot.floor", "precast.hammer.sides"] {
            let (joint, _) = m.connect_with(&ids, &entry(key).unwrap().joint, key).unwrap();
            parts.extend(m.evaluate(joint).unwrap().iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")).cloned());
        }
        let top = parts[0].solid.bounds().1.z;
        let whole = Solid::extrude(&crate::profile::Profile::new(ring, Vec::new()).unwrap(), &crate::solid::Axes::new(DVec3::Z * (top - 0.32), DVec3::X, DVec3::Z).unwrap(), 0.32).unwrap();
        for (k, p) in parts.iter().enumerate() {
            p.solid.check().unwrap();
            let within = boolean(&p.solid, &whole, BooleanOp::Intersection).unwrap().volume();
            assert!((p.solid.volume() - within).abs() < 1e-4, "fill {k} sticks out of the floor");
            for (j, o) in parts.iter().enumerate().skip(k + 1) {
                if let Ok(common) = boolean(&p.solid, &o.solid, BooleanOp::Intersection) {
                    assert!(common.volume() < 1e-6, "fills {k} and {j} overlap");
                }
            }
        }
        // two slots and two open cores at each end of each slab but the one core a corner of the
        // floor lies in, and the hammerheads of the sides
        assert_eq!(parts.len(), 51);
    }

    #[test]
    fn a_slab_sawn_along_its_length_has_no_slot_or_core_filled_through_its_side() {
        let slots = entry("precast.slot.floor").unwrap().joint;
        // floors that run out in a point: their far side lies at up to 60 degrees to the slabs' ends
        for ring in [[[0.0, 0.0], [7.2, 0.0], [9.6, 7.0], [-1.4, 3.0]], [[0.0, 0.0], [7.2, 0.0], [7.2, 1.0], [1.2, 9.0]], [[0.0, 0.0], [7.2, 0.0], [6.0, 8.0], [5.0, 8.0]]] {
            let ring: Vec<DVec2> = ring.map(DVec2::from).to_vec();
            let (mut m, ids) = model_of(&slots);
            let mut floor = m.get(ids[0]).unwrap().clone();
            let Shape::System(s) = &mut floor.shape else { panic!() };
            *s = SystemDef { outline: ring.clone(), start: ring[0], end: ring[1], ..s.clone() }.laid(bim_library::Library::starter().system_type("system.hollow-core-320").unwrap()).unwrap();
            s.system_type.as_mut().unwrap().cores = Some(bim_library::system::Cores::new(4, 0.205, 0.262));
            m.edit_connected(vec![floor], &[]).unwrap();
            let (joint, _) = m.connect_with(&ids, &slots, "slots").unwrap();
            let parts: Vec<_> = m.evaluate(joint).unwrap().iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete")).cloned().collect();
            assert!(parts.len() > 6, "{ring:?}: {}", parts.len());
            let top = parts[0].solid.bounds().1.z;
            let whole = Solid::extrude(&crate::profile::Profile::new(ring.clone(), Vec::new()).unwrap(), &crate::solid::Axes::new(DVec3::Z * (top - 0.32), DVec3::X, DVec3::Z).unwrap(), 0.32).unwrap();
            for p in &parts {
                p.solid.check().unwrap();
                let within = boolean(&p.solid, &whole, BooleanOp::Intersection).map_or(0.0, |s| s.volume());
                assert!((p.solid.volume() - within).abs() < 1e-4, "{ring:?}: a fill at {:?} sticks out of the floor", p.solid.bounds());
                let (lo, hi) = p.solid.bounds();
                assert!((hi - lo).truncate().max_element() < 1.0, "{ring:?}: a fill drawn out along a sawn side: {lo} {hi}");
            }
        }
    }

    #[test]
    fn a_slab_on_a_support_has_its_slots_at_its_cores_and_every_core_filled() {
        for (key, slabs) in [("precast.slot.end", 1), ("precast.slot.middle", 2)] {
            let j = entry(key).unwrap().joint;
            let (mut m, ids) = model_of(&j);
            let (joint, _) = m.connect_with(&ids, &j, key).unwrap();
            let parts = m.evaluate(joint).unwrap();
            let fills: Vec<(DVec3, DVec3)> = parts.iter().filter(|p| p.material.as_deref() == Some("in-situ-concrete") && p.solid.bounds().1.x < 0.55).map(|p| p.solid.bounds()).collect();
            // four cores 290 apart: slots in two of them, the other two open at their ends
            assert_eq!(fills.len(), 4 * slabs, "{key}: {fills:?}");
            for (lo, hi) in &fills {
                let x = ((lo.x + hi.x) * 500.0).round().abs();
                assert!((x - 145.0).abs() < 1.5 || (x - 435.0).abs() < 1.5, "{key}: {x}");
                assert!((hi.x - lo.x - 0.205).abs() < 1e-6 && (hi.z - lo.z - 0.1725).abs() < 1e-6);
            }
            assert_eq!(fills.iter().filter(|(lo, hi)| hi.y - lo.y > 0.7).count(), 2 * slabs, "{key}: {fills:?}");
            assert!(parts.iter().all(|p| crate::Mesh::of(&p.solid).is_ok()));
        }
    }

    #[test]
    fn a_connector_of_walls_is_made_wherever_those_picked_meet() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let wall = |x: f64, base: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x + 3.0, 0.0), base, height: 2.8 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        // two walls beside each other, three storeys high, on 20 of mortar
        let ids: Vec<ElementId> = (0..6).map(|k| m.add(Element::in_project(&grid, "wall", None, wall(f64::from(k % 2) * 3.02, f64::from(k / 2) * 2.82))).unwrap()).collect();
        let ducts = entry("precast.ducts.wall").unwrap().joint;
        let groups = m.connector_groups(&ids, &ducts);
        let made: Vec<ElementId> = groups.iter().filter_map(|g| m.connect_with(g, &ducts, "Ducts").ok()).map(|(id, _)| id).collect();
        assert_eq!(made.len(), 4, "each wall on the one under it, of {} tried", groups.len());
        assert!(made.iter().all(|id| m.evaluate(*id).is_ok()));
        assert!(m.connector_groups(&ids, &entry("steel.end_plate.beam_column").map_or(entry("timber.dovetail.beam").unwrap().joint, |e| e.joint)).is_empty());
    }

    #[test]
    fn beams_on_columns_are_joined_on_every_head_that_carries_as_many_as_the_connector_takes() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let mut add = |start: DVec3, end: DVec3, size: [f64; 2]| {
            let shape = Shape::Linear(crate::LinearDef { start, end, profile: crate::ProfileDef::Rectangle { width: size[0], height: size[1] }, roll: 0.0, role: Default::default() });
            m.add(Element::in_project(&grid, "member", None, shape)).unwrap()
        };
        // four columns under a row of three beams, one more storey on the second of them
        let columns: Vec<ElementId> = (0..4).map(|k| add(DVec3::new(f64::from(k) * 5.0, 0.0, 0.0), DVec3::new(f64::from(k) * 5.0, 0.0, 3.0), [0.4, 0.4])).collect();
        let beams: Vec<ElementId> = (0..3).map(|k| add(DVec3::new(f64::from(k) * 5.0, 0.0, 3.27), DVec3::new(f64::from(k + 1) * 5.0, 0.0, 3.27), [0.4, 0.5])).collect();
        let above = add(DVec3::new(5.0, 0.0, 3.52), DVec3::new(5.0, 0.0, 6.0), [0.4, 0.4]);
        let ids: Vec<ElementId> = [&beams[..], &columns[..], &[above][..]].concat();
        let head = entry("precast.head.two").unwrap().joint;
        let groups = m.connector_groups(&ids, &head);
        assert_eq!(groups, [vec![columns[1], beams[0], beams[1]], vec![columns[2], beams[1], beams[2]]], "not at the ends, and not on the column above");
        for g in &groups {
            let (id, made) = m.connect_with(g, &head, "Head").unwrap();
            assert!(m.evaluate(id).is_ok());
            assert_eq!(made.members, 3);
        }
        // a column drawn 150 mm short comes up to the pad under the beams
        let tops = |m: &Model| m.evaluate(columns[1]).unwrap()[0].solid.bounds().1.z;
        let whole = tops(&m);
        let mut short = m.get(columns[1]).unwrap().clone();
        let Shape::Linear(l) = &mut short.shape else { panic!() };
        l.end.z -= 0.15;
        m.edit_connected(vec![short], &[]).unwrap();
        assert!((tops(&m) - whole).abs() < 1e-6, "{} {whole}", tops(&m));
        // and its bars go up with it, in the model and in the list of them
        let mut caged = m.get(columns[1]).unwrap().clone();
        caged.reinforcement = Some(crate::reinforcement::Reinforcement::default());
        m.edit_connected(vec![caged.clone()], &[]).unwrap();
        let Shape::Linear(l) = &caged.shape else { panic!() };
        let (cover, long) = (caged.reinforcement.as_ref().unwrap().cover, l.end.z - l.start.z);
        let bars = m.evaluate(columns[1]).unwrap().iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).map(|p| p.solid.bounds().1.z).fold(0.0, f64::max);
        assert!((bars - (whole - cover)).abs() < 1e-3, "{bars} {whole}");
        let tongues = m.tongues(columns[1]);
        assert!(tongues.len() == 1 && tongues[0].is_left() && (tongues[0].to - long - (whole - l.end.z)).abs() < 1e-6, "{tongues:?}");
        let rows = caged.reinforcement.as_ref().unwrap().rows_cut(&l.profile.profile().unwrap(), long, &[], &tongues).unwrap();
        assert!((rows[0].length - (whole - l.start.z - 2.0 * cover)).abs() < 1e-3, "{} {whole}", rows[0].length);
        // a beam over a column has one of its own: at the ends of the row
        let over = m.connector_groups(&ids, &entry("steel.head.one").unwrap().joint);
        assert_eq!(over, [vec![columns[0], beams[0]], vec![columns[3], beams[2]]]);
    }

    #[test]
    fn a_wall_joint_is_cast_between_loops_of_both_walls() {
        let wall = |x: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x + 3.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let ids = [0.0, 3.0].map(|x| m.add(Element::in_project(&grid, "wall", None, wall(x))).unwrap());
        let joint = entry("precast.wall_seam.loops").unwrap().joint;
        let volume = |m: &Model, id: ElementId, what: &str| m.evaluate(id).unwrap().iter().filter(|p| what.is_empty() || p.material.as_deref() == Some(what)).map(|p| p.solid.volume()).sum::<f64>();
        let before = volume(&m, ids[0], "");
        let (id, _) = m.connect_with(&ids, &joint, "Seam").unwrap();
        // 60 of either wall is cast in place instead
        for wall in ids {
            assert!((before - volume(&m, wall, "") - 0.06 * 0.2 * 3.0).abs() < 1e-6);
        }
        assert!((volume(&m, id, "in-situ-concrete") - 0.12 * 0.2 * 3.0).abs() < 1e-6);
        let bars = m.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcReinforcingBar").count();
        assert_eq!(bars, 2 * 8 + 2, "a pair of loops at every 400, and two bars standing in them");
    }

    #[test]
    fn a_strip_between_a_low_shell_and_a_higher_floor_leaves_out_the_column_that_stands_on_the_beam() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let linear = |start: DVec3, end: DVec3, width: f64, height: f64| Shape::Linear(LinearDef { start, end, profile: crate::ProfileDef::Rectangle { width, height }, roll: 0.0, role: Default::default() });
        let slab = |[x0, x1]: [f64; 2], top: f64, thickness: f64| Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: [(x0, 0.0), (x1, 0.0), (x1, 6.0), (x0, 6.0)].map(DVec2::from).to_vec(), holes: Vec::new(), top, slope: None, bulges: Default::default(), role: Default::default() }, thickness, openings: Vec::new(), build_up: None });
        // the shell ends 30 over the beam, the other floor 210; the column starts 10 over the beam
        let picked: Vec<ElementId> = [
            linear(DVec3::new(0.0, 0.0, 3.46), DVec3::new(0.0, 6.0, 3.46), 0.6, 0.54),
            slab([-4.0, -0.2], 3.76, 0.06),
            slab([0.2, 4.0], 3.94, 0.2),
            linear(DVec3::new(0.0, 3.0, 3.74), DVec3::new(0.0, 3.0, 7.2), 0.4, 0.4),
        ].into_iter().map(|shape| m.add(Element::in_project(&grid, "e", None, shape)).unwrap()).collect();
        let groups = m.connector_groups(&picked, &entry("precast.infill.middle").unwrap().joint);
        assert_eq!(groups, vec![picked]);
    }

    #[test]
    fn a_strip_on_a_beam_up_to_a_lower_one_stops_at_the_strip_on_that() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let add = |m: &mut Model, shape: Shape| m.add(Element::in_project(&grid, "e", None, shape)).unwrap();
        let beam = |a: [f64; 2], b: [f64; 2], width: f64, top: f64| Shape::Linear(crate::element::LinearDef { start: DVec2::from(a).extend(top - 0.27), end: DVec2::from(b).extend(top - 0.27), profile: crate::ProfileDef::Rectangle { width, height: 0.54 }, roll: 0.0, role: Default::default() });
        let slab = |outline: &[[f64; 2]], thickness: f64| Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: outline.iter().map(|p| DVec2::from(*p)).collect(), holes: Vec::new(), top: 3.94, slope: None, bulges: Default::default(), role: Default::default() }, thickness, openings: Vec::new(), build_up: None });
        // a beam along x under a thick floor, and one along y up to its axis, 65 higher, under two
        // thinner ones; the thick floor reaches over the end of that one
        let low = add(&mut m, beam([-4.0, 0.0], [4.0, 0.0], 0.5, 3.665));
        let high = add(&mut m, beam([0.0, 0.0], [0.0, 7.0], 0.6, 3.73));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, low, high)));
        let thick = add(&mut m, slab(&[[-4.0, -6.0], [4.0, -6.0], [4.0, -0.15], [-4.0, -0.15]], 0.265));
        let thin = [[[-4.0, 0.15], [-0.2, 0.15], [-0.2, 7.0], [-4.0, 7.0]], [[0.2, 0.15], [4.0, 0.15], [4.0, 7.0], [0.2, 7.0]]].map(|o| add(&mut m, slab(&o, 0.2)));
        let strip = entry("precast.infill.middle").unwrap().joint;
        let picked = [low, high, thick, thin[0], thin[1]];
        let groups = m.connector_groups(&picked, &strip);
        assert_eq!(groups.len(), 2);
        let made: Vec<ElementId> = groups.iter().map(|g| m.connect_with(g, &strip, "Strip").unwrap().0).collect();
        let fills: Vec<Solid> = made.iter().map(|id| m.evaluate(*id).unwrap().iter().find(|p| p.material.as_deref() == Some("in-situ-concrete")).unwrap().solid.clone()).collect();
        let ((a, b), (c, d)) = (fills[0].bounds(), fills[1].bounds());
        assert!((a.z - 3.665).abs() < 1e-6 && (b.y - 0.25).abs() < 1e-6 && (b.z - 3.94).abs() < 1e-6, "{a} {b}");
        assert!((c.z - 3.73).abs() < 1e-6 && (c.y - 0.25).abs() < 1e-6 && (d.x - c.x - 0.4).abs() < 1e-6, "{c} {d}");
        assert!(boolean(&fills[0], &fills[1], BooleanOp::Intersection).map_or(0.0, |s| s.volume()) < 1e-9);
        // made once more, each takes the place of the one on its own beam
        for g in &groups {
            m.connect_with(g, &strip, "Strip").unwrap();
        }
        assert_eq!(m.iter().filter(|e| matches!(&e.shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Joint(_)))).count(), 2);
    }

    #[test]
    fn a_wall_a_floor_and_a_wall_are_coupled_and_keep_a_slot_and_ducts_side_by_side() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let wall = |base: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, 0.03), end: DVec2::new(3.6, 0.03), base, height: 2.8 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        // the floor lies 70 on the wall under it, on 10 of mortar
        let under = m.add(Element::in_project(&grid, "under", None, wall(-3.01))).unwrap();
        let deck = m.add(Element::in_project(&grid, "floor", None, Shape::System(floor(3.6, 6.0)))).unwrap();
        let over = m.add(Element::in_project(&grid, "over", None, wall(0.02))).unwrap();
        let free = [under, deck, over].map(|id| volume(&m, id));
        let slots = entry("precast.slot.end").unwrap().joint;
        let (slot, _) = m.connect_with(&[deck, under], &slots, "Slots").unwrap();
        let ducts = entry("precast.ducts.floor").unwrap().joint.with(Param::Flip, 1.0);
        let made = m.connect_with(&[under, over, deck], &ducts, "Ducts");
        let made = made.or_else(|_| m.connect_with(&[under, over, deck], &ducts.with(Param::Flip, 0.0), "Ducts"));
        let (duct, _) = made.unwrap();
        assert!(m.get(slot).is_some() && m.get(duct).is_some(), "one does not take the place of the other");
        let now = [under, deck, over].map(|id| volume(&m, id));
        assert!((now[0] - free[0]).abs() < 1e-9 && now[1] < free[1] && now[2] < free[2], "{free:?} {now:?}");
        // moved off, the wall is no longer coupled
        let mut away = m.get(over).unwrap().clone();
        let Shape::Planar(p) = &mut away.shape else { panic!() };
        let PlanarForm::Wall { base, .. } = &mut p.form else { panic!() };
        *base += 1.0;
        assert!(m.edit_connected(vec![away], &[]).is_err() || m.evaluate(duct).is_err());
    }

    #[test]
    fn a_floor_laid_of_slabs_counts_among_the_slabs() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let id = m.add(Element::in_project(&grid, "floor", None, Shape::System(floor(3.6, 6.0)))).unwrap();
        let (walls, slabs) = m.volumes();
        assert!(walls == 0.0 && (slabs - volume(&m, id)).abs() < 1e-9 && slabs > 1.0, "{walls} {slabs}");
    }

    /// A straight concrete member of `w` by `h` metres.
    fn block_member(m: &mut Model, a: [f64; 3], b: [f64; 3], w: f64, h: f64) -> ElementId {
        let grid = m.grid;
        let def = LinearDef { start: DVec3::from_array(a), end: DVec3::from_array(b), profile: crate::ProfileDef::Rectangle { width: w, height: h }, roll: 0.0, role: Default::default() };
        m.add(Element::in_project(&grid, "member", None, Shape::Linear(def))).unwrap()
    }

    #[test]
    fn a_column_drawn_on_its_bed_of_mortar_stands_on_rods_with_that_bed_filled() {
        let rods = entry("precast.rods.column").unwrap().joint;
        for (gap, goes) in [(0.0, true), (0.02, true), (0.05, true), (0.2, false)] {
            let mut m = Model::new(TileGrid::default());
            let low = block_member(&mut m, [0.0, 0.0, 0.0], [0.0, 0.0, 3.0], 0.4, 0.4);
            let high = block_member(&mut m, [0.0, 0.0, 3.0 + gap], [0.0, 0.0, 6.0], 0.4, 0.4);
            assert_eq!(m.connector_groups(&[low, high], &rods).len(), usize::from(goes), "{gap}");
            let made = m.connect_with(&[high, low], &rods, "Rods");
            if !goes {
                // too far apart, and that is what it says
                assert_eq!(made.err(), Some(Refusal::NotTouching));
                continue;
            }
            let id = made.unwrap().0;
            let grout = m.evaluate(id).unwrap().into_iter().find(|p| p.material.as_deref() == Some("grout")).unwrap().solid.bounds();
            let bed = if gap > 0.0 { gap } else { 0.02 };
            assert!((grout.0.z - 3.0).abs() < 1e-6 && (grout.1.z - 3.0 - bed).abs() < 1e-6, "{gap}: {grout:?}");
        }
    }

    #[test]
    fn a_concrete_column_stands_on_a_slab_on_rods_or_in_a_socket() {
        for key in ["precast.rods.base", "precast.socket.foundation"] {
            for gap in [0.0, 0.02] {
                let mut m = Model::new(TileGrid::default());
                let grid = m.grid;
                let outline = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
                let form = PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
                let pad = m.add(Element::in_project(&grid, "pad", None, Shape::Planar(PlanarDef { form, thickness: 0.6, openings: Vec::new(), build_up: None }))).unwrap();
                let column = block_member(&mut m, [0.0, 0.0, gap], [0.0, 0.0, 3.0], 0.4, 0.4);
                let joint = entry(key).unwrap().joint;
                assert_eq!(m.connector_groups(&[column, pad], &joint), vec![vec![pad, column]], "{key} {gap}");
                let (id, _) = m.connect_with(&[column, pad], &joint, "Foot").unwrap();
                let parts = m.evaluate(id).unwrap();
                assert!(parts.iter().any(|p| p.material.as_deref() == Some("grout")), "{key} {gap}");
                let bottom = m.evaluate(column).unwrap().iter().map(|p| p.solid.bounds().0.z).fold(f64::INFINITY, f64::min);
                let wanted = if key.contains("socket") { 0.05 } else { 0.02 };
                assert!((bottom - wanted).abs() < 1e-6, "{key} {gap}: {bottom}");
                assert!(m.evaluate(pad).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>() < 2.4 + 1e-9);
            }
        }
    }

    #[test]
    fn a_connector_goes_on_every_joint_of_a_frame_picked_as_a_whole() {
        let mut m = Model::new(TileGrid::default());
        let columns = [0.0, 5.0, 10.0].map(|x| block_member(&mut m, [x, 0.0, 0.0], [x, 0.0, 4.0], 0.4, 0.4));
        let beams = [0.0, 5.0].map(|x| block_member(&mut m, [x + 0.2, 0.0, 3.0], [x + 4.8, 0.0, 3.0], 0.4, 0.5));
        let cross = block_member(&mut m, [2.5, 0.2, 3.0], [2.5, 5.0, 3.0], 0.3, 0.4);
        let all: Vec<ElementId> = columns.into_iter().chain(beams).chain([cross]).collect();
        let corbel = entry("precast.corbel.dowel").unwrap().joint;
        assert!(Model::connects_many(&corbel));
        let groups = m.connector_groups(&all, &corbel);
        assert_eq!(groups.len(), 4, "both ends of both beams, not the beam on a beam: {groups:?}");
        for g in &groups {
            assert!(columns.contains(&g[0]) && beams.contains(&g[1]));
            m.connect_with(g, &corbel, "Corbel").unwrap();
        }
        // the beam that ends on a beam, once
        let seated = catalogue().iter().find(|e| e.joint.members == 2 && e.joint.place == Place::BeamToBeam).unwrap().joint;
        assert_eq!(m.connector_groups(&all, &seated), vec![vec![beams[0], cross]]);
    }

    #[test]
    fn a_wall_over_a_floor_on_two_walls_is_coupled_to_each_of_them() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let mut wall = |from: f64, to: f64, base: f64| {
            let form = PlanarForm::Wall { start: DVec2::new(from, 0.03), end: DVec2::new(to, 0.03), base, height: 2.8 };
            m.add(Element::in_project(&grid, "wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None }))).unwrap()
        };
        let (left, right, over) = (wall(0.0, 3.6, -3.01), wall(3.6, 7.2, -3.01), wall(0.0, 7.2, 0.02));
        let deck = m.add(Element::in_project(&grid, "floor", None, Shape::System(floor(7.2, 6.0)))).unwrap();
        let ducts = entry("precast.ducts.floor").unwrap().joint;
        let picked = [left, right, deck, over];
        let couplings = |m: &Model| -> Vec<ElementId> { m.iter().filter(|e| matches!(&e.shape, Shape::Connection(_))).map(|e| e.id).collect() };
        for _ in 0..2 {
            // made once more, each takes the place of its own
            for group in m.connector_groups(&picked, &ducts) {
                let _ = m.connect_with(&group, &ducts, "Ducts");
            }
            let made = couplings(&m);
            assert_eq!(made.len(), 2, "one over each wall");
            for wall in [left, right] {
                assert_eq!(made.iter().filter(|id| matches!(&m.get(**id).unwrap().shape, Shape::Connection(c) if c.joins(wall) && c.joins(over) && c.joins(deck))).count(), 1);
            }
        }
    }

    #[test]
    fn ducts_are_spread_over_the_wall_above_however_it_lies_over_those_below() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let mut wall = |from: f64, to: f64, base: f64| {
            let form = PlanarForm::Wall { start: DVec2::new(from, 0.0), end: DVec2::new(to, 0.0), base, height: 2.8 };
            m.add(Element::in_project(&grid, "wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None }))).unwrap()
        };
        let (left, right, above) = (wall(-3.0, 1.0, 0.0), wall(1.02, 6.0, 0.0), wall(0.0, 5.0, 2.82));
        let ducts = entry("precast.ducts.wall").unwrap().joint.with(Param::Pitch, 1.1).with(Param::Edge, 0.3);
        let mut at: Vec<f64> = Vec::new();
        for below in [left, right] {
            let (id, _) = m.connect_with(&[below, above], &ducts, "Ducts").unwrap();
            let bars = m.evaluate(id).unwrap().into_iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS);
            at.extend(bars.map(|p| p.solid.bounds()).map(|(lo, hi)| (lo.x + hi.x) / 2.0));
        }
        at.sort_by(f64::total_cmp);
        // 300 from both ends of the wall above and 1100 apart: one over the one, four over the other
        let wanted = [0.3, 1.4, 2.5, 3.6, 4.7];
        assert!(at.len() == 5 && at.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-6), "{at:?}");
    }

    #[test]
    fn walls_are_coupled_over_the_joint_between_the_floors_and_through_one_drawn_into_them() {
        let grid = TileGrid::default();
        let wall = |base: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(3.6, 0.0), base, height: 2.8 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let two = entry("precast.ducts.wall").unwrap().joint;
        // 280 between the walls: a bed of concrete over the whole of it, with the bars through it
        let mut m = Model::new(grid);
        let walls = [0.0, 3.08].map(|base| m.add(Element::in_project(&grid, "wall", None, wall(base))).unwrap());
        assert_eq!(m.connector_groups(&walls, &two).len(), 1);
        let (id, _) = m.connect_with(&walls, &two, "Ducts").unwrap();
        let bed = m.evaluate(id).unwrap().into_iter().map(|p| p.solid.volume()).fold(0.0, f64::max);
        assert!((bed - 3.6 * 0.2 * 0.28).abs() < 1e-6, "{bed}");
        // half a metre is no joint
        let mut m = Model::new(grid);
        let walls = [0.0, 3.3].map(|base| m.add(Element::in_project(&grid, "wall", None, wall(base))).unwrap());
        assert!(m.connector_groups(&walls, &two).is_empty() && m.connect_with(&walls, &two, "Ducts").is_err());
        // a floor whose top is drawn 10 into the wall on it still lies between them, 100 does not
        for (into, goes) in [(0.01, true), (0.1, false)] {
            let mut m = Model::new(grid);
            let ids = [wall(0.0), wall(3.0 - into)].map(|s| m.add(Element::in_project(&grid, "wall", None, s)).unwrap());
            let corners = [(0.0, -0.1), (3.6, -0.1), (3.6, 6.0), (0.0, 6.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
            let slab = PlanarForm::Slab { outline: corners, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None };
            let floor = m.add(Element::in_project(&grid, "floor", None, Shape::Planar(PlanarDef { form: slab, thickness: 0.2, openings: Vec::new(), build_up: None }))).unwrap();
            assert_eq!(m.connect_with(&[ids[0], ids[1], floor], &entry("precast.ducts.floor").unwrap().joint, "Ducts").is_ok(), goes, "{into}");
        }
    }

    #[test]
    fn ducts_are_measured_from_the_side_without_a_floor() {
        // two walls on each other along the x axis, a floor at their joint to one side
        for (y, turned) in [(0.1, false), (-6.1, true)] {
            for way in [false, true] {
                let mut m = Model::new(TileGrid::default());
                let grid = m.grid;
                let ends = if way { [3.6, 0.0] } else { [0.0, 3.6] };
                let wall = |base: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(ends[0], 0.0), end: DVec2::new(ends[1], 0.0), base, height: 2.8 }, thickness: 0.2, openings: Vec::new(), build_up: None });
                let walls = [0.0, 2.82].map(|base| m.add(Element::in_project(&grid, "wall", None, wall(base))).unwrap());
                let corners = [(0.0, y), (3.6, y), (3.6, y + 6.0), (0.0, y + 6.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
                let slab = PlanarForm::Slab { outline: corners, holes: Vec::new(), top: 2.75, bulges: Vec::new(), role: Default::default(), slope: None };
                m.add(Element::in_project(&grid, "floor", None, Shape::Planar(PlanarDef { form: slab, thickness: 0.2, openings: Vec::new(), build_up: None }))).unwrap();
                let (id, _) = m.connect_with(&walls, &entry("precast.ducts.outside").unwrap().joint, "Ducts").unwrap();
                // the bars stand 80 from the face away from the floor
                let bars: Vec<_> = m.evaluate(id).unwrap().into_iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).collect();
                assert!(!bars.is_empty());
                for bar in bars {
                    let (lo, hi) = bar.solid.bounds();
                    let at = (lo.y + hi.y) / 2.0;
                    assert!((at - if turned { 0.02 } else { -0.02 }).abs() < 1e-3, "{at}");
                }
            }
        }
    }

    #[test]
    fn a_connector_follows_its_members_and_goes_with_them() {
        let j = entry("timber.dovetail.beam").unwrap().joint;
        let (mut m, ids) = model_of(&j);
        let free: Vec<f64> = ids.iter().map(|id| m.evaluate(*id).unwrap()[0].solid.volume()).collect();
        let (joint, _) = m.connect_with(&ids, &j, "Dovetail").unwrap();
        let cut: Vec<f64> = ids.iter().map(|id| m.evaluate(*id).unwrap()[0].solid.volume()).collect();
        assert!(cut[0] < free[0], "the socket is taken out of the first");
        // a deeper dovetail takes more out of it: the sizes stay parameters of the connection
        let mut deeper = m.get(joint).unwrap().clone();
        let Shape::Connection(c) = &mut deeper.shape else { panic!() };
        c.kind = ConnectionKind::Joint(j.with(Param::Depth, j.get(Param::Depth) + 0.01));
        m.edit_connected(vec![deeper], &[]).unwrap();
        assert!(m.evaluate(ids[0]).unwrap()[0].solid.volume() < cut[0]);
        // the beam moved along the other keeps its joint; taken away, the joint goes too
        let mut moved = m.get(ids[1]).unwrap().clone();
        let Shape::Linear(l) = &mut moved.shape else { panic!() };
        let along = m.member(ids[0]).unwrap();
        let by = (along.end - along.start).normalize() * 0.2;
        (l.start, l.end) = (l.start + by, l.end + by);
        m.edit_connected(vec![moved], &[]).unwrap();
        assert!(m.evaluate(joint).is_ok() && m.connections_of(ids[0]).count() == 1);
        m.remove(ids[1]);
        assert!(m.get(joint).is_none());
    }

    #[test]
    fn every_connector_suits_the_members_it_is_made_for_and_no_connector_of_other_places_all() {
        use bim_library::joint::fit::Misfit;
        let wrong: Vec<String> = catalogue().iter().filter_map(|e| {
            let (m, ids) = model_of(&e.joint);
            e.joint.suits(&m.picked(&ids)).err().map(|why| format!("{}: {why:?}", e.key))
        }).collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        // a floor by itself, and a wall on it
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let floor = m.add(Element::in_project(&grid, "floor", None, Shape::System(floor(3.6, 6.0)))).unwrap();
        let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(3.6, 0.0), base: -3.0, height: 2.8 }, thickness: 0.2, openings: Vec::new(), build_up: None };
        let wall = m.add(Element::in_project(&grid, "wall", None, Shape::Planar(wall))).unwrap();
        let suits = |key: &str, ids: &[ElementId]| entry(key).unwrap().joint.suits(&m.picked(ids));
        assert_eq!((suits("precast.hammer.floor", &[floor]), suits("precast.hammer.floor", &[wall])), (Ok(()), Err(Misfit::Laid)));
        assert_eq!((suits("precast.infill.end", &[wall, floor]), suits("precast.infill.end", &[wall, wall])), (Ok(()), Err(Misfit::Floor)));
        assert_eq!(suits("steel.cap.flush", &[floor]), Err(Misfit::Member));
        assert_eq!(suits("precast.ducts.wall", &[wall, floor]), Err(Misfit::Support));
    }

    #[test]
    fn a_connection_tells_what_each_of_its_members_does() {
        use bim_library::joint::fit::Role;
        let told = |m: &Model, id: ElementId| {
            let Shape::Connection(c) = &m.get(id).unwrap().shape else { panic!() };
            m.roles(c)
        };
        // the column runs through, whichever was picked first
        let j = entry("steel.three.end-plate").unwrap().joint;
        let (mut m, ids) = model_of(&j);
        let (joint, _) = m.connect_with(&[ids[1], ids[0], ids[2]], &j, "C").unwrap();
        let roles = told(&m, joint);
        assert_eq!(roles[0], (ids[0], Role::RunsThrough));
        assert!(roles.len() == 3 && roles[1..].iter().all(|(id, role)| *role == Role::Stops && ids[1..].contains(id)));
        // the kinds of the kernel itself
        let (a, b) = (ids[0], ids[1]);
        let of = |kind: ConnectionKind| m.roles(&ConnectionDef::new(kind, a, b));
        assert_eq!(of(ConnectionKind::Butt), [(a, Role::RunsThrough), (b, Role::Stops)]);
        assert_eq!(of(ConnectionKind::Mitre), [(a, Role::Stops), (b, Role::Stops)]);
        assert!(of(ConnectionKind::Cut).is_empty() && of(ConnectionKind::Apart).is_empty());
        let mut lap = ConnectionDef::new(ConnectionKind::Butt, a, b);
        lap.line.finish = Some(crate::EdgeFinish::Lap);
        assert_eq!(m.roles(&lap)[0].1, Role::Stops, "halved, neither runs through");
        // a cap has one member, which does nothing to another
        let cap = entry("steel.cap.flush").unwrap().joint;
        let (mut m, ids) = model_of(&cap);
        let (joint, _) = m.connect_with(&ids, &cap, "C").unwrap();
        assert!(told(&m, joint).is_empty());
    }

    #[test]
    fn a_connector_too_large_for_its_members_is_made_smaller_and_one_for_other_members_is_refused() {
        let j = entry("steel.fin.single").unwrap().joint;
        let (mut m, ids) = model_of(&j);
        let mut small = m.get(ids[1]).unwrap().clone();
        let Shape::Linear(l) = &mut small.shape else { panic!() };
        l.profile = crate::ProfileDef::steel("IPE 160").unwrap();
        m.replace(small).unwrap();
        let (_, made) = m.connect_with(&ids, &j, "C").unwrap();
        assert!(made != j && made.get(Param::Bolt) <= j.get(Param::Bolt), "{made:?}");
        assert_eq!(m.connector_for(&ids[..1], &j), Err(Refusal::TwoMembers));
        assert!(m.connect_with(&[ids[0], ids[0]], &j, "C").is_err());
    }
}
