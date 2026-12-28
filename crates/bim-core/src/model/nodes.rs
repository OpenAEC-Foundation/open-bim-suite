//! A junction has one spine and any number of incident branches.
//! References and dimensions belong to a single persistent connection.
use super::*;
use std::collections::{BTreeSet, HashSet};

fn nearest(l: &LinearDef, p: DVec3) -> usize {
    usize::from(l.end.distance_squared(p) < l.start.distance_squared(p))
}

fn ends(l: &LinearDef) -> [DVec3; 2] {
    [l.start, l.end]
}

fn station(l: &LinearDef, p: DVec3) -> f64 {
    crate::predicates::along_segment(p, l.start, l.end)
}

fn branch_end(main: &LinearDef, l: &LinearDef) -> usize {
    usize::from(
        join::to_segment(l.end, main.start, main.end)
            < join::to_segment(l.start, main.start, main.end),
    )
}

fn side(kind: ConnectionKind) -> bool {
    matches!(
        kind,
        ConnectionKind::Butt
            | ConnectionKind::ButtToProfile
            | ConnectionKind::EndPlate(_)
            | ConnectionKind::FinPlate(_)
            | ConnectionKind::Gusset(_)
            | ConnectionKind::Steps
            | ConnectionKind::Joint(_)
            | ConnectionKind::Tee(_)
    )
}

impl Model {
    /// Solve the shared node in project space. Only branch indices change
    /// when combining the individual cuts. The primary is always member 0.
    pub(super) fn linear_node(
        &self,
        c: &ConnectionDef,
        kind: JoinKind,
    ) -> Result<(Vec<ElementId>, JoinResult), Refusal> {
        if !side(c.kind) {
            return Err(Refusal::TwoMembers);
        }
        let ids: Vec<_> = c.members().collect();
        if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
            return Err(Refusal::SameMember);
        }
        let main = self.member(c.primary)?;
        let first = Member::of(&main)?;
        let base = self.kind_of(c.primary).ok_or(Refusal::NotLinear)?;
        if c.kind != ConnectionKind::Steps && base.is_service() != c.kind.is_fitting() {
            return Err(Refusal::NotLinear);
        }
        let mut service = self.elements[&c.primary].service;
        let mut at: Option<DVec3> = None;
        let mut result = JoinResult::default();
        let mut directions: Vec<DVec3> = vec![];
        let mut made = crate::steps::Made::default();
        for (i, &id) in ids.iter().enumerate().skip(1) {
            let branch = self.member(id)?;
            let other = self.elements[&id].service;
            if !self.kind_of(id).is_some_and(|k| k.runs_with(base)) || !serves(service, other) {
                return Err(Refusal::NotLinear);
            }
            service = service.or(other);
            let end = branch_end(&main, &branch);
            let q = ends(&branch)[end];
            let p = main.start.lerp(main.end, station(&main, q));
            if at.is_some_and(|a| a.distance(p) > TOUCH) {
                return Err(Refusal::NotTouching);
            }
            at = Some(p);
            let ray = (ends(&branch)[1 - end] - q).normalize_or_zero();
            if directions.iter().any(|d| d.dot(ray) > 1. - 1e-8) {
                return Err(Refusal::SameMember);
            }
            directions.push(ray);
            // A main split at the node can continue straight on the other side.
            // There is no end plate or extra elbow between its two halves.
            if (main.end - main.start).normalize().cross(ray).length() < 1e-6 {
                let k = nearest(&main, p);
                if q.distance(ends(&main)[k]) > TOUCH
                    || ray.dot(ends(&main)[1 - k] - p) >= 0.
                    || branch.profile != main.profile
                {
                    return Err(Refusal::NotInLine);
                }
                continue;
            }
            let second = Member::of(&branch)?;
            let one = if c.kind == ConnectionKind::Steps {
                let (one, own) = crate::steps::branch(&c.steps, i - 1, &first, &second)?;
                made.add(own);
                one
            } else {
                join::cuts(kind, &[first.clone(), second])?
            };
            let index = |k| if k == 0 { 0 } else { i };
            result
                .trims
                .extend(one.trims.into_iter().map(|(k, e, p)| (index(k), e, p)));
            result
                .removals
                .extend(one.removals.into_iter().map(|(k, s)| (index(k), s)));
            result
                .additions
                .extend(one.additions.into_iter().map(|(k, s)| (index(k), s)));
            result.parts.extend(one.parts);
            result.bolts.extend(one.bolts);
        }
        result.parts.extend(made.finished()?);
        Ok((ids, result))
    }

    /// Replace the selected members' individual joins at one station by one
    /// editable junction. Reject a partial overlap with another junction.
    pub fn connect_node(
        &mut self,
        ids: &[ElementId],
        kind: ConnectionKind,
        name: &str,
    ) -> Result<ElementId, Refusal> {
        let c = ConnectionDef::of(kind, ids).ok_or(Refusal::TwoMembers)?;
        self.check_connection(&c)?;
        let mut remove = Vec::new();
        // (one that joins two of them, or that has the first of them)
        let joints: BTreeSet<ElementId> = c.members().flat_map(|m| self.connections_of(m)).map(|e| e.id).collect();
        for e in joints.into_iter().filter_map(|id| self.get(id)) {
            let Shape::Connection(old) = &e.shape else {
                continue;
            };
            // (what couples precast slabs and walls takes the place of its own kind only)
            let coupling = |k: ConnectionKind| match k {
                ConnectionKind::Joint(j) if crate::precast::joins_blocks(j.form) => Some(j.form),
                _ => None,
            };
            if coupling(old.kind) != coupling(kind) {
                continue;
            }
            // (floors lie on more than one support: a strip takes the place of the one on its own)
            if matches!(kind, ConnectionKind::Joint(j) if j.form == bim_library::joint::Form::Infill) {
                if old.primary == c.primary {
                    remove.push(e.id);
                }
                continue;
            }
            // (a connector of one member names it twice: a cap or a base plate stays)
            if old.kind == ConnectionKind::Cut || old.primary == old.secondary || old.members().filter(|a| c.joins(*a)).count() < 2
            {
                continue;
            }
            if !old.members().all(|a| c.joins(a)) {
                // (a wall over a floor on two walls is coupled to each of them)
                if coupling(kind).is_some() {
                    continue;
                }
                return Err(Refusal::TwoMembers);
            }
            remove.push(e.id);
        }
        let mut next = self.clone();
        let mut element = remove
            .first()
            .and_then(|id| self.get(*id))
            .cloned()
            .unwrap_or_else(|| {
                Element::in_project(
                    &self.grid,
                    name,
                    self.elements[&c.primary].level.clone(),
                    Shape::Connection(c.clone()),
                )
            });
        element.service = ids
            .iter()
            .find_map(|id| self.elements[id].service)
            .filter(|_| kind.is_fitting());
        element.shape = Shape::Connection(c);
        element.name = name.into();
        let id = if let Some((&id, rest)) = remove.split_first() {
            for &old in rest {
                next.remove(old);
            }
            next.replace(element)?;
            id
        } else {
            next.add(element)?
        };
        // (a strip on a support takes nothing off what it lies between: a floor with all its
        // recesses is not made again for each of the beams under it)
        let takes = !matches!(kind, ConnectionKind::Joint(j) if j.form == bim_library::joint::Form::Infill);
        for &member in ids.iter().filter(|_| takes) {
            if next.evaluate(member)?.is_empty() {
                return Err(Refusal::TooShortForFitting);
            }
        }
        *self = next;
        Ok(id)
    }

    /// Makes tee `id` one fitting with the tee that stands on the same place of its main run: two
    /// branches on either side are a cross. The id of what is left, the older of the two; none when
    /// no other stands there, or the two do not go together.
    pub(super) fn cross_with(&mut self, id: ElementId) -> Option<ElementId> {
        let Shape::Connection(c) = &self.get(id)?.shape else { return None };
        if !matches!(c.kind, ConnectionKind::Tee(_)) {
            return None;
        }
        let (main, branch, at) = (c.primary, c.secondary, self.movable_node(id)?);
        let (members, kind, name) = self.connections_of(main).find_map(|e| {
            let Shape::Connection(o) = &e.shape else { return None };
            let same = e.id != id && o.primary == main && matches!(o.kind, ConnectionKind::Tee(_)) && self.movable_node(e.id)?.distance(at) < TOUCH;
            same.then(|| (o.members().chain([branch]).collect::<Vec<_>>(), o.kind, e.name.clone()))
        })?;
        self.connect_node(&members, kind, &name).ok()
    }

    /// Fitting `id` of three runs or more without the branch that is gone, or that no longer
    /// comes to it; none when it is no such fitting, or nothing of it is left. Those of `moved` go
    /// first: a branch that slid along the run is no longer at the place of the others.
    pub(super) fn without_branch(&self, id: ElementId, moved: &[ElementId]) -> Option<Element> {
        let element = self.get(id)?;
        let Shape::Connection(c) = &element.shape else { return None };
        if c.others.is_empty() || !c.kind.is_fitting() {
            return None;
        }
        let made = |members: &[ElementId]| -> Option<ConnectionDef> {
            let of = ConnectionDef::of(c.kind, members).filter(|of| of.primary == c.primary)?;
            let rest = ConnectionDef { secondary: of.secondary, others: of.others, ..c.clone() };
            self.check_connection(&rest).is_ok().then_some(rest)
        };
        let left: Vec<ElementId> = c.members().filter(|m| self.elements.contains_key(m)).collect();
        let gone = left.len() < 1 + 1 + c.others.len();
        let stayed: Vec<ElementId> = left.iter().copied().filter(|m| !moved.contains(m)).collect();
        let rest = made(&left).filter(|_| gone).or_else(|| made(&stayed).filter(|_| stayed.len() < left.len())).or_else(|| {
            (1..left.len()).find_map(|k| {
                let mut fewer = left.clone();
                fewer.remove(k);
                made(&fewer)
            })
        })?;
        Some(Element { shape: Shape::Connection(rest), ..element.clone() })
    }

    /// Makes linear element `id` two: it stops at `before`, and a new one like it, named `name`,
    /// goes on from `after` to where it ended (both points on its axis). What was joined to it
    /// past the cut is joined to the new one. Nothing that it meets moves: that is what sets this
    /// apart from giving it another end. Gives the new one; the model stays as it was when it is
    /// refused.
    pub fn part_in_two(&mut self, id: ElementId, before: DVec3, after: DVec3, name: &str) -> Result<ElementId, Refusal> {
        let e = self.get(id).cloned().ok_or(Refusal::Missing)?;
        let Shape::Linear(line) = e.shape_in_project(&self.grid) else { return Err(Refusal::NotLinear) };
        let cut = station(&line, (before + after) / 2.0);
        let mut next = self.clone();
        let mut beyond = e.reshaped(&self.grid, Shape::Linear(LinearDef { start: after, ..line.clone() }));
        (beyond.name, beyond.source) = (name.to_string(), None);
        beyond.reinforcement_areas.clear();
        let beyond = next.add(beyond)?;
        let joints: Vec<ElementId> = next.connections_of(id).map(|j| j.id).collect();
        for joint in joints {
            let Some(mut joint) = next.get(joint).cloned() else { continue };
            // (two runs beside each other share no point: the end nearest to the other)
            let aside = |c: &ConnectionDef| {
                let other = next.member(c.members().find(|m| *m != id)?).ok()?;
                matches!(c.kind, ConnectionKind::Transition(_)).then(|| ends(&line)[branch_end(&other, &line)])
            };
            let Shape::Connection(c) = &mut joint.shape else { continue };
            if !next.join_node(joint.id).or_else(|| aside(c)).is_some_and(|at| station(&line, at) > cut) {
                continue;
            }
            for member in [&mut c.primary, &mut c.secondary].into_iter().chain(c.others.iter_mut()).filter(|m| **m == id) {
                *member = beyond;
            }
            next.insert(joint);
        }
        next.insert(e.reshaped(&self.grid, Shape::Linear(LinearDef { end: before, ..line })));
        // a cut is of the part that is there, or of both when it is made where they meet
        let cuts: Vec<Element> = next.connections_of(id).filter(|j| matches!(&j.shape, Shape::Connection(c) if c.kind == ConnectionKind::Cut)).cloned().collect();
        for mut joint in cuts {
            let Shape::Connection(c) = &mut joint.shape else { continue };
            let kept = next.check_connection(c).is_ok();
            for member in [&mut c.primary, &mut c.secondary].into_iter().filter(|m| **m == id) {
                *member = beyond;
            }
            if next.check_connection(c).is_err() {
                continue;
            }
            if kept {
                joint.name = next.free_name(&joint.name, 2);
                next.add(joint)?;
            } else {
                next.insert(joint);
            }
        }
        for part in [id, beyond] {
            if next.evaluate(part)?.is_empty() {
                return Err(Refusal::TooShortForFitting);
            }
        }
        *self = next;
        Ok(beyond)
    }

    /// The handle, G and Move all address the same node in project space.
    pub fn movable_node(&self, id: ElementId) -> Option<DVec3> {
        let Shape::Connection(c) = &self.get(id)?.shape else {
            return None;
        };
        // (an offset follows the two runs it joins, which each lie where they are put)
        if matches!(c.kind, ConnectionKind::Apart | ConnectionKind::Cut | ConnectionKind::Transition(join::Transition { offset: Some(_), .. })) {
            return None;
        }
        // a connector of one member, or one that joins a member beside its end (a beam that runs
        // on over a column's head), has no point its members share
        if matches!(c.kind, ConnectionKind::Joint(_)) {
            let main = self.member(c.primary).ok()?;
            let away = |id: ElementId| self.member(id).map_or(true, |l| join::to_segment(ends(&l)[branch_end(&main, &l)], main.start, main.end) > TOUCH);
            if c.primary == c.secondary || c.members().skip(1).any(away) {
                return None;
            }
        }
        let main = self.member(c.primary).ok()?;
        if let ConnectionKind::Cap(cap) = &c.kind {
            return Some(ends(&main)[usize::from(cap.at_end)]);
        }
        let branch = self.member(c.secondary).ok()?;
        let q = ends(&branch)[branch_end(&main, &branch)];
        Some(main.start.lerp(main.end, station(&main, q)))
    }
}

type Deltas = BTreeMap<ElementId, [DVec3; 2]>;
const EPS: f64 = 1e-8;

fn set_delta(moves: &mut Deltas, id: ElementId, k: usize, d: DVec3) -> Result<bool, Refusal> {
    let v = &mut moves.entry(id).or_default()[k];
    if v.distance(d) < EPS {
        return Ok(false);
    }
    if v.length() > EPS {
        return Err(Refusal::NotTouching);
    }
    *v = d;
    Ok(true)
}

impl Model {
    /// Apply a group edit against a single immutable snapshot. Endpoints
    /// that weren't dragged stay fixed unless they share a moving node.
    /// No intermediate state is evaluated or allowed to break a reference.
    pub fn edit_connected(
        &mut self,
        changed: Vec<Element>,
        nodes: &[(ElementId, DVec3)],
    ) -> Result<Vec<ElementId>, Refusal> {
        let mut moves = Deltas::new();
        let mut dirty = BTreeSet::new();
        let mut next = self.clone();
        let mut affected = BTreeSet::new();
        let mut point_moves = BTreeMap::new();
        // those of which only what is said of them changed: their solids need no trying
        let mut said = BTreeSet::new();
        for element in changed {
            let id = element.id;
            let old = self.get(id).ok_or(Refusal::Missing)?;
            if crate::delta::only_words(&element, old) {
                said.insert(id);
                next.insert(element);
                continue;
            }
            match (
                old.shape_in_project(&self.grid),
                element.shape_in_project(&self.grid),
            ) {
                (Shape::Linear(a), Shape::Linear(b)) => {
                    if a.role.is_service() && (a.profile != b.profile || a.roll != b.roll) {
                        // A size edit can change the tangent and insertion lengths
                        // on both sides, even though neither axis has moved.
                        for fitting in self.connections_of(id) {
                            if matches!(&fitting.shape,Shape::Connection(c) if c.kind.is_fitting()) {
                                affected.insert(fitting.id);
                                if let Shape::Connection(c) = &fitting.shape { affected.extend(c.members()); }
                            }
                        }
                    }
                    let ds = [b.start - a.start, b.end - a.end];
                    if ds.iter().any(|d| d.length() > EPS) {
                        moves.insert(id, ds);
                        dirty.insert(id);
                    }
                }
                (Shape::Point(a), Shape::Point(b))
                    if (a != b || old.type_connectors != element.type_connectors) && !old.connectors().is_empty() =>
                {
                    // Translation alone is insufficient when the type changes
                    // the equipment dimensions or a port turns with the body.
                    let new_ports = b.connectors_as(&element.type_connectors);
                    for (i,(old,run)) in self.connectors(id).into_iter().enumerate() {
                        let Some(run) = run else { continue };
                        let port = new_ports.get(i).filter(|p| p.role == old.role
                            && serves(p.service.or(element.service),self.elements[&run].service))
                            .ok_or(Refusal::NotTouching)?;
                        let k = nearest(&self.member(run)?,old.at);
                        if set_delta(&mut moves,run,k,port.at-old.at)? { dirty.insert(run); }
                    }
                }
                _ => {}
            }
            affected.insert(id);
            next.insert(element);
        }
        let requested: BTreeMap<_, _> = nodes.iter().copied().collect();
        let mut pending: BTreeSet<_> = requested.keys().copied().collect();
        let mut check = BTreeSet::new();
        loop {
            // A device moves with a run on it, and takes the other runs on it along. Its ports are
            // detected only in the original model and only for compatible roles and services:
            // never join a coincident crossing.
            let mut moved: Vec<ElementId> = dirty.iter().rev().copied().filter(|id| self.kind_of(*id).is_some_and(LinearKind::is_service)).collect();
            while let Some(run) = moved.pop() {
                let line = self.member(run)?;
                let met = ends(&line).into_iter().flat_map(|q| self.near_point(Kind::Port, q, TOUCH));
                let met: BTreeSet<ElementId> = met.map(|e| e.id).filter(|id| !affected.contains(id)).collect();
                for device in met {
                    let ports: Vec<_> = self.connectors(device).into_iter().filter_map(|(port, run)| Some((port, run?))).collect();
                    let by = moves.get(&run).copied().unwrap_or_default();
                    let mut mine = ports.iter().filter(|(_, on)| *on == run).map(|(port, _)| by[nearest(&line, port.at)]).peekable();
                    if mine.peek().is_none() {
                        continue;
                    }
                    if let Some(d) = mine.find(|d| d.length() > EPS) {
                        point_moves.entry(device).or_insert(d);
                    }
                    let Some(&v) = point_moves.get(&device) else { continue };
                    for (port, on) in ports {
                        if set_delta(&mut moves, on, nearest(&self.member(on)?, port.at), v)? && dirty.insert(on) {
                            moved.push(on);
                        }
                    }
                }
            }
            for id in std::mem::take(&mut dirty) {
                // Equal straight segments need no physical fitting. Preserve
                // their common endpoint, but never weld crossing routes.
                if self.kind_of(id).is_some_and(LinearKind::is_service) {
                    let line = self.member(id)?;
                    let ds = moves[&id];
                    let direction = (line.end - line.start).normalize_or_zero();
                    let met = ends(&line).into_iter().flat_map(|p| self.near_point(Kind::Line, p, TOUCH));
                    let met: BTreeSet<ElementId> = met.map(|e| e.id).collect();
                    for other in met.into_iter().filter_map(|o| self.get(o)).filter(|o| o.id!=id && o.linear_kind()==self.kind_of(id)
                        && serves(o.service,self.elements[&id].service)) {
                        let peer = self.member(other.id)?;
                        if direction.cross((peer.end-peer.start).normalize_or_zero()).length()>1e-6
                            || self.connections_of(id).any(|e|matches!(&e.shape,Shape::Connection(c) if c.joins(other.id))) {
                            continue;
                        }
                        for (k,p) in ends(&line).into_iter().enumerate() {
                            if ds[k].length()<=EPS { continue }
                            let j=nearest(&peer,p);
                            if p.distance(ends(&peer)[j])<=TOUCH
                                && (ends(&line)[1-k]-p).dot(ends(&peer)[1-j]-p)<0.
                                && set_delta(&mut moves,other.id,j,ds[k])? {
                                dirty.insert(other.id);
                            }
                        }
                    }
                }
                pending.extend(
                    self.connections_of(id)
                        .filter(|e| self.movable_node(e.id).is_some())
                        .map(|e| e.id),
                );
            }
            let Some(joint) = pending.pop_first() else {
                if !dirty.is_empty() {
                    continue;
                }
                break;
            };
            check.insert(joint);
            let Shape::Connection(c) = &self.get(joint).ok_or(Refusal::Missing)?.shape else {
                return Err(Refusal::NotLinear);
            };
            let main = self.member(c.primary)?;
            let p = self.movable_node(joint).ok_or(Refusal::NotLinear)?;
            let t = station(&main, p);
            let spine_end = nearest(&main, p);
            let interior = side(c.kind) && ends(&main)[spine_end].distance(p) > TOUCH;
            let ds = moves.get(&c.primary).copied().unwrap_or_default();
            let at = if interior {
                ds[0].lerp(ds[1], t)
            } else {
                ds[spine_end]
            };
            let mut motion = requested.get(&joint).copied();
            let mut branches = Vec::new();
            // (a cap is of its run alone, which has no branch then)
            for id in c.members().skip(1).filter(|id| *id != c.primary) {
                let l = self.member(id)?;
                let k = branch_end(&main, &l);
                branches.push((id, k));
                if let Some(d) = moves.get(&id).map(|v| v[k]).filter(|v| v.length() > EPS) {
                    if motion.is_some_and(|v| v.distance(d) > EPS) {
                        return Err(Refusal::NotTouching);
                    }
                    motion = Some(d);
                }
            }
            let d = motion.unwrap_or(at);
            // A split spine has one shared direction. Sliding the junction
            // changes the two lengths. A transverse drag moves the spine
            // sideways, never turning its continuation into a third tee.
            if !interior
                && (!c.others.is_empty()
                    || matches!(
                        c.kind,
                        ConnectionKind::Transition(_) | ConnectionKind::Coupling(_) | ConnectionKind::Splice(_)
                    ))
            {
                let axis = (ends(&main)[1 - spine_end] - p).normalize_or_zero();
                let a = (1 - spine_end, ends(&main)[1 - spine_end] - p);
                for &(id, k) in &branches {
                    let l = self.member(id)?;
                    let b = (1 - k, ends(&l)[1 - k] - p);
                    if axis.dot(b.1.normalize_or_zero()) > -1. + 1e-10 {
                        continue;
                    }
                    let far = moves.get(&id).map_or(DVec3::ZERO, |v| v[b.0]);
                    let dir = if ds[a.0].length() > EPS {
                        (a.1 + ds[a.0] - d).normalize_or_zero()
                    } else if far.length() > EPS {
                        -(b.1 + far - d).normalize_or_zero()
                    } else {
                        axis
                    };
                    if dir.length_squared() < 0.5 {
                        return Err(Refusal::NotInLine);
                    }
                    for (member, (end, offset), sign) in [(c.primary, a, 1.), (id, b, -1.)] {
                        let shift = moves.get(&member).map_or(DVec3::ZERO, |v| v[end]);
                        let length = dir.dot(offset + shift - d);
                        if sign * length < crate::LINEAR_TOLERANCE {
                            return Err(Refusal::TooShortForFitting);
                        }
                        let target = d + dir * length - offset;
                        if set_delta(&mut moves, member, end, target)? {
                            dirty.insert(member);
                        }
                    }
                }
            }
            if d.length() < EPS {
                continue;
            }
            // Sliding along a through member leaves it in place. A transverse
            // displacement translates its axis, taking its other joints along.
            if interior {
                let a = main.start + ds[0];
                let b = main.end + ds[1];
                let dir = (b - a).try_normalize().ok_or(Refusal::NotTouching)?;
                let diff = p + d - a;
                let shift = diff - dir * dir.dot(diff);
                if shift.length() > EPS {
                    for k in 0..2 {
                        if set_delta(&mut moves, c.primary, k, ds[k] + shift)? {
                            dirty.insert(c.primary);
                        }
                    }
                }
            } else {
                branches.push((c.primary, spine_end));
            }
            for (id, k) in branches {
                if set_delta(&mut moves, id, k, d)? {
                    dirty.insert(id);
                }
            }
        }
        for (id, ds) in moves {
            let old = self.member(id)?;
            let e = next.get(id).ok_or(Refusal::Missing)?;
            let mut l = next.member(id)?;
            l.start = old.start + ds[0];
            l.end = old.end + ds[1];
            next.insert(e.reshaped(&next.grid, Shape::Linear(l)));
            affected.insert(id);
        }
        for (id, d) in point_moves {
            if affected.contains(&id) {
                continue;
            }
            let e = self.get(id).ok_or(Refusal::Missing)?;
            let Shape::Point(mut pt) = e.shape_in_project(&self.grid) else {
                return Err(Refusal::Missing);
            };
            pt.at += d;
            next.insert(e.reshaped(&self.grid, Shape::Point(pt)));
            affected.insert(id);
        }
        // (a junction is asked for by itself and by each of its members)
        let kept = next.keep_joins();
        for id in check {
            next.evaluate(id)?;
            if let Shape::Connection(c) = &next.elements[&id].shape {
                affected.extend(c.members());
            }
        }
        for &id in &affected {
            let parts = match next.evaluate(id) {
                // a coupling holds runs of one size: of another it makes way for a transition when
                // the joins are kept up, so it does not hold the size back
                Err(Refusal::NotInLine) if matches!(&next.elements[&id].shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Coupling(_))) => continue,
                parts => parts?,
            };
            if parts.is_empty() && next.kind_of(id).is_some() {
                return Err(Refusal::TooShortForFitting);
            }
        }
        drop(kept);
        *self = next;
        affected.append(&mut said);
        Ok(affected.into_iter().collect())
    }
}
