//! The name and the colour the user gives a system of the building services: "Supply west", not
//! only the kind of service it is.
//!
//! A system is all that is connected in one service ([`Model::service_systems`]): it is found,
//! not kept. What is kept with the project is what the user says of it, with the elements it
//! was of. A system that changes keeps its name through those it still has: the one with most of
//! them ([`Model::follow_systems`]).

use crate::element::{ElementId, Service, Shape};
use crate::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What the user says of one system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedSystem {
    pub service: Service,
    /// Empty: it goes by its service.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// None: that of its service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[u8; 3]>,
    /// The elements it is of, in id order.
    pub of: Vec<ElementId>,
}

impl Model {
    /// The systems that have a name or a colour of their own.
    pub fn named_systems(&self) -> &[NamedSystem] {
        &self.systems
    }

    /// Puts back the systems a file kept.
    pub fn keep_systems(&mut self, systems: Vec<NamedSystem>) {
        self.systems = systems;
        self.systems.iter_mut().for_each(|s| s.of.sort_unstable());
    }

    /// What the user says of the system run or fitting `id` is part of. An appliance is in more
    /// than one, so it is of none here.
    pub fn named_system_of(&self, id: ElementId) -> Option<&NamedSystem> {
        if self.systems.is_empty() {
            return None;
        }
        let e = self.get(id).filter(|e| !matches!(e.shape, Shape::Point(_)))?;
        let service = match &e.shape {
            Shape::Connection(c) => e.service.or_else(|| self.get(c.primary)?.service),
            _ => e.service,
        };
        self.systems.iter().find(|s| Some(s.service) == service && s.of.binary_search(&id).is_ok())
    }

    /// What the user says of the system of `service` with `members`.
    pub fn named_system(&self, service: Service, members: &[ElementId]) -> Option<&NamedSystem> {
        self.systems.iter().find(|s| s.service == service && members.iter().any(|id| s.of.binary_search(id).is_ok()))
    }

    /// Changes what is said of the system of `service` with `members`; one that says nothing any
    /// more is not kept.
    pub fn say_of_system(&mut self, service: Service, members: &[ElementId], change: impl FnOnce(&mut NamedSystem)) {
        let at = self.systems.iter().position(|s| s.service == service && members.iter().any(|id| s.of.binary_search(id).is_ok()));
        let mut said = at.map_or_else(|| NamedSystem { service, name: String::new(), colour: None, of: Vec::new() }, |at| self.systems.remove(at));
        change(&mut said);
        said.of = members.to_vec();
        said.of.sort_unstable();
        if !said.name.is_empty() || said.colour.is_some() {
            self.systems.insert(at.unwrap_or(self.systems.len()), said);
        }
    }

    /// Lets every name go along with its system as `now` has them: what was drawn onto a system
    /// is part of it, and of a system cut in two the largest piece keeps the name. A name whose
    /// elements are all gone goes too.
    pub fn follow_systems(&mut self, now: &[(Service, Vec<ElementId>)]) {
        if self.systems.is_empty() {
            return;
        }
        let mut taken: BTreeSet<usize> = BTreeSet::new();
        let mut kept = Vec::new();
        for mut said in std::mem::take(&mut self.systems) {
            let shared = |members: &[ElementId]| members.iter().filter(|id| said.of.binary_search(id).is_ok()).count();
            let best = now.iter().enumerate().filter(|(k, (service, _))| *service == said.service && !taken.contains(k)).map(|(k, (_, members))| (shared(members), std::cmp::Reverse(k))).filter(|(n, _)| *n > 0).max();
            if let Some((_, std::cmp::Reverse(k))) = best {
                taken.insert(k);
                said.of = now[k].1.clone();
                said.of.sort_unstable();
                kept.push(said);
            }
        }
        self.systems = kept;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{LinearDef, LinearRole};
    use crate::{Element, ProfileDef, TileGrid};
    use glam::DVec3;

    fn pipe(m: &mut Model, from: f64, to: f64) -> ElementId {
        let grid = m.grid;
        let profile = ProfileDef::Circle { diameter: 0.1 };
        let mut e = Element::in_project(&grid, "Pipe", None, Shape::Linear(LinearDef { start: DVec3::new(from, 0.0, 2.0), end: DVec3::new(to, 0.0, 2.0), profile, roll: 0.0, role: LinearRole::Pipe }));
        e.service = Some(Service::ColdWater);
        m.add(e).unwrap()
    }

    #[test]
    fn a_name_goes_along_with_its_system() {
        let mut m = Model::new(TileGrid::default());
        let (a, b) = (pipe(&mut m, 0.0, 5.0), pipe(&mut m, 5.0, 10.0));
        let apart = pipe(&mut m, 20.0, 25.0);
        let systems = m.service_systems();
        assert_eq!(systems.len(), 2);
        m.say_of_system(systems[0].0, &systems[0].1, |s| {
            s.name = "Cold west".into();
            s.colour = Some([1, 2, 3]);
        });
        assert_eq!(m.named_system_of(b).map(|s| s.name.as_str()), Some("Cold west"));
        assert!(m.named_system_of(apart).is_none());
        // a pipe drawn on is part of it, one gone is not
        let c = pipe(&mut m, 10.0, 12.0);
        m.remove(a);
        let now = m.service_systems();
        m.follow_systems(&now);
        assert_eq!(m.named_system_of(c).map(|s| s.name.as_str()), Some("Cold west"));
        assert!(!m.named_systems()[0].of.contains(&a));
        // it survives being written, and says nothing any more once both are cleared
        let text = serde_json::to_string(m.named_systems()).unwrap();
        assert_eq!(serde_json::from_str::<Vec<NamedSystem>>(&text).unwrap(), m.named_systems());
        let of = m.named_systems()[0].of.clone();
        m.say_of_system(Service::ColdWater, &of, |s| {
            s.name.clear();
            s.colour = None;
        });
        assert!(m.named_systems().is_empty());
    }
}
