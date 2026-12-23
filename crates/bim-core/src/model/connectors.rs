//! The connectors of the catalogue in a model: one parametric connection of one to four members
//! (see [`crate::connector`]). One of a single member (a cap, a base plate, a stiffener) names
//! that member as its primary and its secondary.
use super::*;
use crate::precast::{self, Block, Floor, Plank};
use bim_library::joint::{Form, Joint, Param};

/// The elements of a connector as the kernel takes them.
enum Joined {
    Members(Vec<Member>),
    /// Slabs and walls, by their outlines.
    Blocks(Vec<Block>),
    /// The slabs of one floor.
    Floor(Floor),
}

impl Joined {
    fn cuts(&self, j: &Joint) -> Result<JoinResult, Refusal> {
        match self {
            Joined::Members(m) => connector::cuts(j, m),
            Joined::Blocks(b) => precast::cuts(j, b),
            Joined::Floor(floor) => precast::in_floor(j, floor),
        }
    }

    fn fitted(&self, j: &Joint) -> Result<Joint, Refusal> {
        match self {
            Joined::Members(m) => connector::fitted(j, m),
            Joined::Blocks(b) => precast::fitted(j, b),
            Joined::Floor(floor) => floor.fitted(j),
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
            let Ok((ids, made)) = self.connector_join(c, j) else { continue };
            all.extend(made.removals.into_iter().filter(|(k, _)| ids.get(*k) == Some(&element.id)).map(|(_, s)| s.translated(offset)));
        }
        all
    }

    /// What the connectors of concrete member `id` leave of its ends where they halve it: its
    /// reinforcement stays in that. Empty for a member that is not cut over its whole width.
    pub fn tongues(&self, id: ElementId) -> Vec<crate::reinforcement::Tongue> {
        let mut found = Vec::new();
        let halving = |e: &&Element| matches!(&e.shape, Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) if j.of == bim_library::joint::Material::Precast && !precast::joins_blocks(j.form));
        let mut joints = self.connections_of(id).filter(halving).peekable();
        if joints.peek().is_none() {
            return found;
        }
        let Ok(def) = self.member(id) else { return found };
        let (Ok((axes, length)), Ok(profile)) = (crate::element::linear_axes(&def), def.profile.profile()) else { return found };
        let (lo, hi) = profile.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        for e in joints {
            let Shape::Connection(c) = &e.shape else { continue };
            let ConnectionKind::Joint(j) = &c.kind else { continue };
            let Ok((ids, made)) = self.connector_join(c, j) else { continue };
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
            // each as far as the member is left
            for (_, end, plane) in made.trims.iter().filter(|(k, ..)| own(k)) {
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
        let boxes: Vec<(DVec3, DVec3)> = c.members().map(|id| self.block(id).ok().map(bounds)).collect::<Option<_>>()?;
        let (lo, hi) = boxes.iter().fold((DVec3::NEG_INFINITY, DVec3::INFINITY), |(lo, hi), b| (lo.max(b.0), hi.min(b.1)));
        Some((lo + hi) / 2.0)
    }

    /// Element `id` as a block a connector between precast slabs and walls joins: a wall, a level
    /// slab, a floor system, or a straight member that lies level or stands upright.
    fn block(&self, id: ElementId) -> Result<Block, Refusal> {
        let e = self.get(id).ok_or(Refusal::Missing)?;
        let offset = self.grid.origin(e.tile);
        let at = |b: Block| Block { outline: b.outline.iter().map(|p| *p + offset.truncate()).collect(), bottom: b.bottom + offset.z, top: b.top + offset.z };
        match &e.shape {
            Shape::Planar(p) => match &p.form {
                PlanarForm::Wall { start, end, base, height } => Ok(at(Block::strip(*start, *end, p.total_thickness(), *base, base + height))),
                PlanarForm::Slab { outline, top, slope: None, .. } => Ok(at(Block::new(outline.clone(), top - p.total_thickness(), *top))),
                _ => Err(Refusal::NotLinear),
            },
            Shape::System(s) => crate::system::deck(s).map(at).ok_or(Refusal::NotLinear),
            Shape::Linear(_) if self.kind_of(id).is_some_and(LinearKind::is_member) => Block::of(&Member::of(&self.member(id)?)?).ok_or(Refusal::NotLinear),
            _ => Err(Refusal::NotLinear),
        }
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
                let at = |b: Block| Block { outline: b.outline.iter().map(|p| *p + offset.truncate()).collect(), bottom: b.bottom + offset.z, top: b.top + offset.z };
                let moved = |p: Plank| Plank { origin: p.origin + offset.truncate(), bottom: p.bottom + offset.z, top: p.top + offset.z, ..p };
                return Ok(Joined::Floor(Floor {
                    whole: crate::system::deck(s).map(at),
                    seams: crate::system::slab_seams(s).into_iter().map(|pair| pair.map(at)).collect(),
                    planks: crate::system::planks(s).into_iter().map(moved).collect(),
                }));
            }
            return ids.iter().map(|id| self.block(*id)).collect::<Result<_, _>>().map(Joined::Blocks);
        }
        ids.iter()
            .enumerate()
            .map(|(k, &id)| {
                let on_slab = k == 0 && j.form == Form::Foot && ids.len() == 2 && self.member(id) == Err(Refusal::NotLinear);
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
    /// None for another connector of more members: which of them it joins has to be picked.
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
        if j.members == 2 && j.place == bim_library::joint::Place::Line {
            let members = members();
            let mut groups = Vec::new();
            for (k, (a, first)) in members.iter().enumerate() {
                for (b, second) in &members[k + 1..] {
                    match crate::join::nearly_in_line(first, second, crate::connector::SEAT_TURN) {
                        Ok(((MemberEnd::Start, MemberEnd::End), ..)) => groups.push(vec![*b, *a]),
                        Ok(_) => groups.push(vec![*a, *b]),
                        Err(_) => {}
                    }
                }
            }
            return groups;
        }
        if !precast::joins_blocks(j.form) || j.members > 3 {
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
    use bim_library::joint::{catalogue, entry};

    fn model_of(j: &Joint) -> (Model, Vec<ElementId>) {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        // one for the joints of a floor: a floor of three slabs
        if precast::joins_blocks(j.form) && j.members == 1 {
            let id = m.add(Element::in_project(&grid, "floor", None, Shape::System(floor(3.6, 6.0)))).unwrap();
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
        let library = bim_library::Library::starter();
        let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(length, 0.0), base: 0.0, height: span, spacing: DVec2::ONE, member: DVec2::splat(0.05), panel: 0.1, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, grid: None };
        s.laid(library.system_type("system.hollow-core-200").unwrap()).unwrap()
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
        assert!(bars.iter().all(|(lo, hi)| (lo.y < -0.05 && hi.y < 0.6) || (hi.y > 6.05 && lo.y > 5.4)), "{bars:?}");
        assert!(bars.iter().all(|(lo, hi)| hi.z < 0.0 && hi.z - lo.z > 0.05));
        // each lies in a core: seven a slab, a core pitch apart about its middle
        let slab = |x: f64| (x / 1.2).floor() * 1.2 + 0.6;
        assert!(bars.iter().all(|(lo, hi)| { let x = (lo.x + hi.x) / 2.0; ((x - slab(x)).abs() - 0.163).abs() < 0.01 }), "{bars:?}");
        assert!(volume(&m, ids[0]) < whole);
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
        // a beam over a column has one of its own: at the ends of the row
        let over = m.connector_groups(&ids, &entry("steel.head.one").unwrap().joint);
        assert_eq!(over, [vec![columns[0], beams[0]], vec![columns[3], beams[2]]]);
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
