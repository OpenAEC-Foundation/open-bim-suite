//! Groups: elements that belong together and are picked, moved and copied as one, as the groups
//! of the reference modeller are. A hull of a floor, its walls and what is cast into it is one
//! group; copied, it is a second group of the copies.
//!
//! - **An element is in one group at most.** Grouping it again takes it out of the group it was
//!   in; a group left without elements is gone.
//! - **A group can be an assembly**: what a workshop or a site makes as one piece. An assembly
//!   has a mark no other assembly of the model has (A1, A2, ...), and a file gives it as an
//!   element of its own that its members are the parts of.

use crate::element::Element;
use crate::model::Model;
use crate::{ElementId, Refusal};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// A group of elements of a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// What the model knows it by; never given twice.
    pub id: u64,
    pub name: String,
    /// Its elements, in id order.
    pub members: Vec<ElementId>,
    /// Made as one piece: it has a mark of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assembly: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// The point it is moved and turned by (project coordinates, metres), when it was set by
    /// hand; none: its middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<DVec3>,
}

impl Model {
    /// The groups, in the order they were made.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, id: u64) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// The group `element` is in.
    pub fn group_of(&self, element: ElementId) -> Option<&Group> {
        self.groups.iter().find(|g| g.members.contains(&element))
    }

    /// The name a new group gets when none is given: Group 1, Group 2, ...
    pub fn next_group_name(&self) -> String {
        let taken = |n: u64| self.groups.iter().any(|g| g.name == format!("Group {n}"));
        format!("Group {}", (1..).find(|n| !taken(*n)).unwrap_or(1))
    }

    /// Makes a group of `members` (those the model has), named `name`; an element that was in
    /// another group leaves it. Refused when none of them is in the model.
    pub fn add_group(&mut self, name: &str, members: &[ElementId]) -> Result<u64, Refusal> {
        let mut members: Vec<ElementId> = members.iter().copied().filter(|id| self.get(*id).is_some()).collect();
        members.sort();
        members.dedup();
        if members.is_empty() {
            return Err(Refusal::Missing);
        }
        for group in &mut self.groups {
            group.members.retain(|m| !members.contains(m));
        }
        self.groups.retain(|g| !g.members.is_empty());
        let id = self.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        let name = if name.trim().is_empty() { self.next_group_name() } else { name.trim().to_string() };
        self.groups.push(Group { id, name, members, assembly: false, mark: None, origin: None });
        Ok(id)
    }

    /// Adds `members` (those the model has) to the group `id`; one that was in another group
    /// leaves that. Refused when there is no such group.
    pub fn add_to_group(&mut self, id: u64, members: &[ElementId]) -> Result<(), Refusal> {
        if self.group(id).is_none() {
            return Err(Refusal::Missing);
        }
        let new: Vec<ElementId> = members.iter().copied().filter(|m| self.get(*m).is_some()).collect();
        for group in &mut self.groups {
            if group.id == id {
                group.members.extend(new.iter().copied());
                group.members.sort();
                group.members.dedup();
            } else {
                group.members.retain(|m| !new.contains(m));
            }
        }
        self.groups.retain(|g| !g.members.is_empty());
        Ok(())
    }

    /// Takes `members` out of the group `id`: they stay in the model, on their own. A group
    /// left without elements is gone.
    pub fn remove_from_group(&mut self, id: u64, members: &[ElementId]) -> Result<(), Refusal> {
        let group = self.groups.iter_mut().find(|g| g.id == id).ok_or(Refusal::Missing)?;
        group.members.retain(|m| !members.contains(m));
        self.groups.retain(|g| !g.members.is_empty());
        Ok(())
    }

    /// Takes a group apart: its elements stay, each on its own. The group that was.
    pub fn remove_group(&mut self, id: u64) -> Option<Group> {
        let at = self.groups.iter().position(|g| g.id == id)?;
        Some(self.groups.remove(at))
    }

    pub fn rename_group(&mut self, id: u64, name: &str) -> Result<(), Refusal> {
        let name = name.trim();
        let group = self.groups.iter_mut().find(|g| g.id == id).ok_or(Refusal::Missing)?;
        if !name.is_empty() {
            group.name = name.to_string();
        }
        Ok(())
    }

    /// Puts the origin of group `id` at `origin` (project coordinates), or back at its middle.
    pub fn set_group_origin(&mut self, id: u64, origin: Option<DVec3>) -> Result<(), Refusal> {
        let group = self.groups.iter_mut().find(|g| g.id == id).ok_or(Refusal::Missing)?;
        group.origin = origin.filter(|o| o.is_finite());
        Ok(())
    }

    /// After `moved` went through `map`: the origin of every group that moved whole goes along.
    /// (Its connections are not moved but found again, so they do not count.)
    pub fn group_origins_follow(&mut self, moved: &[ElementId], map: impl Fn(DVec3) -> DVec3) {
        let joint = |m: &ElementId| self.get(*m).is_some_and(|e| matches!(e.shape, crate::element::Shape::Connection(_)));
        let whole: Vec<u64> = self.groups.iter().filter(|g| g.origin.is_some() && g.members.iter().all(|m| moved.contains(m) || joint(m))).map(|g| g.id).collect();
        for group in self.groups.iter_mut().filter(|g| whole.contains(&g.id)) {
            group.origin = group.origin.map(&map);
        }
    }

    /// The mark the next assembly gets: the first of A1, A2, ... no assembly has.
    pub fn next_assembly_mark(&self) -> String {
        let taken = |mark: &str| self.groups.iter().any(|g| g.mark.as_deref() == Some(mark));
        (1..).map(|n| format!("A{n}")).find(|m| !taken(m)).unwrap_or_else(|| "A1".into())
    }

    /// Makes a group an assembly, with the next mark, or a plain group again, without one.
    pub fn set_assembly(&mut self, id: u64, assembly: bool) -> Result<(), Refusal> {
        let mark = self.next_assembly_mark();
        let group = self.groups.iter_mut().find(|g| g.id == id).ok_or(Refusal::Missing)?;
        if group.assembly != assembly {
            group.assembly = assembly;
            group.mark = assembly.then_some(mark);
        }
        Ok(())
    }

    /// Gives an assembly the mark `mark`. Refused when another assembly has it, when it is
    /// empty, or when the group is no assembly: the mark of an assembly is its own.
    pub fn set_group_mark(&mut self, id: u64, mark: &str) -> Result<(), Refusal> {
        let mark = mark.trim();
        if mark.is_empty() || self.groups.iter().any(|g| g.id != id && g.mark.as_deref() == Some(mark)) {
            return Err(Refusal::MarkTaken);
        }
        let group = self.groups.iter_mut().find(|g| g.id == id && g.assembly).ok_or(Refusal::Missing)?;
        group.mark = Some(mark.to_string());
        Ok(())
    }

    /// After elements were copied (`copies`: each source with its copy): every group all of
    /// whose members were copied gets a twin of the copies, under its name; an assembly's twin
    /// is an assembly with the next mark. Its origin is still where the source has it. The new
    /// groups.
    pub fn groups_copied(&mut self, copies: &[(ElementId, ElementId)]) -> Vec<u64> {
        let copy_of = |id: &ElementId| copies.iter().find(|(from, _)| from == id).map(|(_, to)| *to);
        let twins: Vec<(String, bool, Option<DVec3>, Vec<ElementId>)> = self
            .groups
            .iter()
            .filter_map(|g| Some((g.name.clone(), g.assembly, g.origin, g.members.iter().map(copy_of).collect::<Option<Vec<_>>>()?)))
            .collect();
        let mut made = Vec::new();
        for (name, assembly, origin, members) in twins {
            let Ok(id) = self.add_group(&name, &members) else { continue };
            let _ = self.set_group_origin(id, origin);
            if assembly {
                let _ = self.set_assembly(id, true);
            }
            made.push(id);
        }
        made
    }

    /// Puts a group back as a file has it (reading): its members that the model lacks are left
    /// out, and one without members is not kept. A mark another assembly has already is given
    /// anew.
    pub fn insert_group(&mut self, mut group: Group) {
        group.members.retain(|m| self.get(*m).is_some() && self.group_of(*m).is_none());
        if group.members.is_empty() {
            return;
        }
        if self.groups.iter().any(|g| g.id == group.id) {
            group.id = self.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        }
        if group.assembly && (group.mark.is_none() || self.groups.iter().any(|g| g.mark == group.mark)) {
            group.mark = Some(self.next_assembly_mark());
        }
        if !group.assembly {
            group.mark = None;
        }
        self.groups.push(group);
    }

    /// An element is gone: it leaves its group, and a group left empty is gone with it.
    pub(crate) fn ungroup_removed(&mut self, removed: &[Element]) {
        if self.groups.is_empty() {
            return;
        }
        for group in &mut self.groups {
            group.members.retain(|m| !removed.iter().any(|e| e.id == *m));
        }
        self.groups.retain(|g| !g.members.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{PlanarDef, PlanarForm, Shape};
    use crate::tile::TileGrid;
    use glam::DVec2;

    fn wall(model: &mut Model, x: f64) -> ElementId {
        let grid = model.grid;
        let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        model.add(Element::in_project(&grid, "Wall", None, shape)).unwrap()
    }

    #[test]
    fn an_element_is_in_one_group_and_a_group_without_elements_is_gone() {
        let mut m = Model::new(TileGrid::default());
        let (a, b, c) = (wall(&mut m, 0.0), wall(&mut m, 2.0), wall(&mut m, 4.0));
        let first = m.add_group("", &[b, a]).unwrap();
        assert_eq!((m.group(first).unwrap().name.as_str(), &m.group(first).unwrap().members[..]), ("Group 1", &[a, b][..]));
        assert_eq!(m.group_of(a).map(|g| g.id), Some(first));
        assert_eq!(m.group_of(c), None);
        // b grouped again with c leaves the first group
        let second = m.add_group("Hull", &[b, c]).unwrap();
        assert_eq!((&m.group(first).unwrap().members[..], &m.group(second).unwrap().members[..]), (&[a][..], &[b, c][..]));
        // a taken too: the first group has nothing left and is gone
        m.add_group("", &[a]).unwrap();
        assert!(m.group(first).is_none());
        assert_eq!(m.groups().iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Hull", "Group 1"]);
        // an element that is removed leaves its group
        m.remove(b);
        assert_eq!(&m.group(second).unwrap().members[..], &[c][..]);
        // a added to the hull leaves its own group, which is gone; taken out again it stands alone
        let lone = m.group_of(a).unwrap().id;
        m.add_to_group(second, &[a]).unwrap();
        assert!(m.group(lone).is_none());
        assert_eq!(&m.group(second).unwrap().members[..], &[a, c][..]);
        m.remove_from_group(second, &[a]).unwrap();
        assert_eq!((m.group_of(a), &m.group(second).unwrap().members[..]), (None, &[c][..]));
        assert_eq!(m.add_to_group(99, &[a]), Err(Refusal::Missing));
        // nothing of the model: no group
        assert_eq!(m.add_group("x", &[ElementId(99)]), Err(Refusal::Missing));
        // taken apart, the elements stay
        assert!(m.remove_group(second).is_some() && m.get(c).is_some() && m.group_of(c).is_none());
    }

    #[test]
    fn an_assembly_has_a_mark_no_other_has() {
        let mut m = Model::new(TileGrid::default());
        let (a, b, c) = (wall(&mut m, 0.0), wall(&mut m, 2.0), wall(&mut m, 4.0));
        let (one, two, three) = (m.add_group("", &[a]).unwrap(), m.add_group("", &[b]).unwrap(), m.add_group("", &[c]).unwrap());
        m.set_assembly(one, true).unwrap();
        m.set_assembly(two, true).unwrap();
        assert_eq!((m.group(one).unwrap().mark.as_deref(), m.group(two).unwrap().mark.as_deref(), m.group(three).unwrap().mark.as_deref()), (Some("A1"), Some("A2"), None));
        // a mark of one's own, but not another's, and none for a plain group
        assert_eq!(m.set_group_mark(two, "BAK-1"), Ok(()));
        assert_eq!(m.set_group_mark(two, "A1"), Err(Refusal::MarkTaken));
        assert_eq!(m.set_group_mark(three, "X"), Err(Refusal::Missing));
        // a plain group again has none, and its mark is free
        m.set_assembly(one, false).unwrap();
        assert_eq!(m.group(one).unwrap().mark, None);
        m.set_assembly(three, true).unwrap();
        assert_eq!(m.group(three).unwrap().mark.as_deref(), Some("A1"));
    }

    #[test]
    fn a_group_copied_whole_is_a_group_of_the_copies() {
        let mut m = Model::new(TileGrid::default());
        let (a, b, c) = (wall(&mut m, 0.0), wall(&mut m, 2.0), wall(&mut m, 4.0));
        let hull = m.add_group("Hull", &[a, b]).unwrap();
        m.set_assembly(hull, true).unwrap();
        let (a2, b2, c2) = (wall(&mut m, 10.0), wall(&mut m, 12.0), wall(&mut m, 14.0));
        // all of it copied, with a loose element beside it: one new group, an assembly with its own mark
        let made = m.groups_copied(&[(a, a2), (b, b2), (c, c2)]);
        assert_eq!(made.len(), 1);
        let twin = m.group(made[0]).unwrap();
        assert_eq!((twin.name.as_str(), &twin.members[..], twin.mark.as_deref()), ("Hull", &[a2, b2][..], Some("A2")));
        // a part of a group copied is no group
        let a3 = wall(&mut m, 20.0);
        assert!(m.groups_copied(&[(a, a3)]).is_empty());
        assert_eq!(m.group_of(a3), None);
    }

    #[test]
    fn a_group_read_from_a_file_keeps_what_the_model_has_of_it() {
        let mut m = Model::new(TileGrid::default());
        let (a, b) = (wall(&mut m, 0.0), wall(&mut m, 2.0));
        m.insert_group(Group { id: 7, name: "Hull".into(), members: vec![a, ElementId(50)], assembly: true, mark: Some("A1".into()), origin: None });
        // the same id and the same mark again: it gets its own
        m.insert_group(Group { id: 7, name: "Deck".into(), members: vec![b], assembly: true, mark: Some("A1".into()), origin: None });
        m.insert_group(Group { id: 9, name: "Nothing".into(), members: vec![ElementId(51)], assembly: false, mark: None, origin: None });
        let said: Vec<_> = m.groups().iter().map(|g| (g.id, g.name.as_str(), g.members.clone(), g.mark.as_deref())).collect();
        assert_eq!(said, [(7, "Hull", vec![a], Some("A1")), (8, "Deck", vec![b], Some("A2"))]);
        // written and read again it is the same model
        let again: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(again.groups(), m.groups());
    }
}
