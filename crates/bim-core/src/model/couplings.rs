//! The couplings between runs of the building services that go on from each other in one line:
//! placed where what the runs are of joins with a coupler, and kept as those runs change. A run
//! that says nothing of how it joins gets none, so a model without such runs stays as it is.
//!
//! An end holds one fitting: where a bend, a tee or a transition takes it there is no coupling.

use super::*;

impl Model {
    /// Keeps the couplings up to date where elements `changed` did (everywhere, when `None`), after
    /// [`Model::update_joins`]. `takes` says of a run whether it joins with a coupler; none where
    /// nothing says how it joins.
    ///
    /// - Two runs of one kind, profile and service that both take one and lie end to end in one
    ///   line get a coupling, named `name` and a number, where no other fitting holds their ends.
    /// - A coupling goes when its runs no longer meet so, when another fitting took one of their
    ///   ends, or when one of them joins another way since. One placed between runs that say
    ///   nothing of it stays.
    ///
    /// Returns the couplings added and removed.
    pub fn update_couplings(&mut self, name: &str, changed: Option<&[ElementId]>, takes: impl Fn(&Element) -> Option<bool>) -> (Vec<ElementId>, Vec<ElementId>) {
        // (a run that did not change itself may have got a bend on the end it had a coupling on)
        let near: BTreeSet<ElementId> = match changed {
            None => self.iter().map(|e| e.id).collect(),
            Some(ids) => ids.iter().flat_map(|id| self.connections_of(*id).flat_map(members_of).chain([*id])).collect(),
        };
        let joints: BTreeSet<ElementId> = near.iter().flat_map(|id| self.connections_of(*id)).map(|e| e.id).collect();
        let gone: Vec<ElementId> = joints
            .into_iter()
            .filter(|id| {
                let Some(e) = self.get(*id) else { return false };
                let Shape::Connection(c) = &e.shape else { return false };
                if !matches!(c.kind, ConnectionKind::Coupling(_)) {
                    return false;
                }
                if c.members().any(|run| self.get(run).is_none_or(|run| takes(run) == Some(false))) {
                    return true;
                }
                match self.join_of(e).as_ref() {
                    Ok((members, made)) => made.trims.iter().any(|(k, end, _)| members.get(*k).is_none_or(|run| self.end_held(*run, *end, Some(e.id)))),
                    Err(_) => true,
                }
            })
            .collect();
        for id in &gone {
            self.take_out(*id);
        }
        // a run that takes one, and what it is
        let coupled = |e: &Element| e.linear_kind().filter(|kind| kind.is_service() && takes(e) == Some(true));
        let runs: Vec<ElementId> = match changed {
            None => self.iter().map(|e| e.id).collect(),
            Some(ids) => ids.to_vec(),
        };
        let mut added = Vec::new();
        for id in runs {
            let Some((kind, service, level)) = self.get(id).and_then(|e| Some((coupled(e)?, e.service, e.level.clone()))) else { continue };
            let Ok(me) = self.member(id) else { continue };
            for (end, at) in [(MemberEnd::Start, me.start), (MemberEnd::End, me.end)] {
                if self.end_held(id, end, None) {
                    continue;
                }
                let next = self.near_point(Kind::Line, at, JOIN_TOLERANCE).into_iter().find_map(|o| {
                    if o.id == id || coupled(o) != Some(kind) || !serves(service, o.service) || self.joined_already(id, o.id) {
                        return None;
                    }
                    let line = self.member(o.id).ok().filter(|line| line.profile == me.profile)?;
                    let (there, _) = [(MemberEnd::Start, line.start), (MemberEnd::End, line.end)].into_iter().find(|(_, p)| p.distance(at) <= JOIN_TOLERANCE)?;
                    let in_line = (line.end - line.start).normalize_or_zero().cross((me.end - me.start).normalize_or_zero()).length() <= 1e-6;
                    (in_line && !self.end_held(o.id, there, None)).then_some((o.id, o.service))
                });
                let Some((other, theirs)) = next else { continue };
                let number = self.index().connections + 1;
                let coupling = ConnectionKind::Coupling(join::Coupling::of(kind.service_role()));
                let mut joint = Element::in_project(&self.grid, format!("{name} {number}"), level.clone(), Shape::Connection(ConnectionDef::new(coupling, id.min(other), id.max(other))));
                joint.service = service.or(theirs);
                // (runs shorter than half of it get none)
                if let Ok(joint) = self.add(joint) {
                    added.push(joint);
                }
            }
        }
        (added, gone)
    }

    /// Whether a connection cuts end `end` of run `run` or holds it, other than `but`.
    fn end_held(&self, run: ElementId, end: MemberEnd, but: Option<ElementId>) -> bool {
        self.connections_of(run).filter(|e| Some(e.id) != but).any(|e| match self.join_of(e).as_ref() {
            Ok((members, made)) => made.trims.iter().any(|(k, which, _)| *which == end && members.get(*k) == Some(&run)),
            Err(_) => false,
        })
    }
}
