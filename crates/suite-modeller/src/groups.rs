//! Groups in the Modeller: the selected elements made one group (GP), a group taken apart (UG),
//! and a group picked as one. The groups themselves, and what an assembly is, are the model's
//! (see `bim_core::group`).
//!
//! - **A click on an element of a group picks the whole group**, and so do a click with Shift and
//!   a box round part of it.
//! - **Tab goes into the group that is picked**: from then on a click picks one element of it, to
//!   change it. Tab or Esc with nothing picked, or a click on an element outside it, leaves it.
//! - **A copy of a whole group is a group** of the copies (see `transform`).

use crate::app::App;
use crate::{EditExt, SelectExt};
use bim_core::ElementId;
use std::collections::HashSet;

#[easy_ext::ext(GroupsExt)]
pub impl App {
    /// The group all of the selected modelled elements are of, when they are exactly one group.
    fn selected_group(&self) -> Option<u64> {
        let picked = self.selected_modelled();
        let group = self.modeller.model.group_of(*picked.first()?)?;
        (group.members.len() == picked.len() && picked.iter().all(|id| group.members.contains(id))).then_some(group.id)
    }

    /// Makes one group of the selected modelled elements, and picks it. False when fewer than
    /// two are selected (one element is no group to make by hand).
    fn group_selected(&mut self) -> bool {
        let picked = self.selected_modelled();
        if picked.len() < 2 {
            return false;
        }
        // one whole group among what is picked, with elements of no group beside it: those join it
        let mut of: Vec<u64> = picked.iter().filter_map(|id| self.modeller.model.group_of(*id).map(|g| g.id)).collect();
        of.sort_unstable();
        of.dedup();
        if let [one] = of[..] {
            let whole = self.modeller.model.group(one).is_some_and(|g| g.members.iter().all(|m| picked.contains(m)));
            let loose: Vec<ElementId> = picked.iter().copied().filter(|id| self.modeller.model.group_of(*id).is_none()).collect();
            if whole && !loose.is_empty() && self.modeller.model.add_to_group(one, &loose).is_ok() {
                let members = self.modeller.model.group(one).map(|g| g.members.clone()).unwrap_or_default();
                self.show_modelled();
                self.select_modelled_group(&members);
                return true;
            }
        }
        match self.modeller.model.add_group("", &picked) {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled_group(&picked);
                true
            }
            Err(refusal) => {
                self.modeller.refusal = Some(refusal);
                false
            }
        }
    }

    /// Takes the groups of the selected elements apart: the elements stay, and stay selected.
    /// False when none of them was in a group.
    fn ungroup_selected(&mut self) -> bool {
        let picked = self.selected_modelled();
        let mut groups: Vec<u64> = picked.iter().filter_map(|id| self.modeller.model.group_of(*id).map(|g| g.id)).collect();
        groups.sort_unstable();
        groups.dedup();
        if groups.is_empty() {
            return false;
        }
        for id in groups {
            self.modeller.model.remove_group(id);
        }
        self.show_modelled();
        self.select_modelled_group(&picked);
        true
    }

    /// Gives the group `id` the name `name`; an empty name leaves it.
    fn rename_group(&mut self, id: u64, name: &str) {
        if self.modeller.model.rename_group(id, name).is_ok() {
            let members = self.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
            self.show_modelled();
            self.select_modelled_group(&members);
        }
    }

    /// Makes the group `id` an assembly (it gets the next mark) or a plain group again.
    fn set_group_assembly(&mut self, id: u64, assembly: bool) {
        if self.modeller.model.set_assembly(id, assembly).is_ok() {
            let members = self.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
            self.show_modelled();
            self.select_modelled_group(&members);
        }
    }

    /// Gives the assembly `id` the mark `mark`; one another assembly has is refused.
    fn set_group_mark(&mut self, id: u64, mark: &str) {
        match self.modeller.model.set_group_mark(id, mark) {
            Ok(()) => {
                self.modeller.refusal = None;
                let members = self.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
                self.show_modelled();
                self.select_modelled_group(&members);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Puts the origin of group `id` at `origin`, or with none back at its middle, and picks it.
    fn set_group_origin(&mut self, id: u64, origin: Option<glam::DVec3>) {
        if self.modeller.model.set_group_origin(id, origin).is_ok() {
            self.modeller.refusal = None;
            let members = self.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
            self.show_modelled();
            self.select_modelled_group(&members);
        }
    }

    /// Starts moving the origin of group `id` alone, or stops it when it is under way: the next
    /// click says where it comes (in 3D on a corner of the group under the cursor), and the
    /// arrows of the gizmo take it along an axis or over a distance typed.
    fn move_group_origin(&mut self, id: u64) {
        use crate::ext::modeller::*;
        use crate::transform::{Transform, TransformKind};
        if self.modeller.transform.take().is_some_and(|t| t.origin == Some(id)) {
            self.modeller.gizmo = None;
            return;
        }
        let Some(members) = self.modeller.model.group(id).map(|g| g.members.clone()) else { return };
        if self.selected_group() != Some(id) {
            self.select_modelled_group(&members);
        }
        self.modeller.gizmo = None;
        let Some(at) = self.gizmo_middle() else { return };
        self.modeller.refusal = None;
        self.modeller.length_typed.clear();
        (self.modeller.cursor, self.modeller.snap_mark) = (Some(at), None);
        let copy_faces = self.copy_source_faces(&members, None, None);
        self.modeller.transform = Some(Transform {
            kind: TransformKind::Move, elements: Vec::new(), grids: Vec::new(), line: None, plane: None, points: vec![at],
            copy_component: None, copy_faces, drawn: None, mark: None, upright: None, along: None, imported: Vec::new(), origin: Some(id), ends: Vec::new(),
        });
    }

    /// While the origin of a group is moved in 3D: the corner of the group under viewport point
    /// (x, y), the nearest to the eye of those within a snap of it.
    fn origin_corner(&self, x: f32, y: f32, width: f32, height: f32) -> Option<glam::DVec3> {
        use crate::ext::modeller::*;
        let t = self.modeller.transform.as_ref().filter(|t| t.origin.is_some())?;
        if self.drawing_view_shown() {
            return None;
        }
        let eye = self.ray_under(x, y, width, height).0;
        t.copy_faces.iter().flatten().flatten().map(|p| p.as_dvec3())
            .filter(|p| self.on_screen(*p, width, height).is_some_and(|s| (s.0 - x).hypot(s.1 - y) <= crate::SNAP_PIXELS))
            .min_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)))
    }

    /// Selects the modelled elements `ids` as they are shown, the first alone and the rest with it.
    fn select_modelled_group(&mut self, ids: &[ElementId]) {
        let Some(scene) = self.model.clone() else { return };
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        let mut first = true;
        for id in ids {
            if let Some(shown) = scene.element_with_key(crate::model::ElementKey { model: entry, source: id.0 }) {
                self.click(Some(crate::selection::Pickable::Element(shown)), !first);
                first = false;
            }
        }
    }

    /// The group that is gone into, while it is one.
    fn open_group(&self) -> Option<u64> {
        self.modeller.open_group.filter(|id| self.modeller.in_modeller && self.modeller.model.group(*id).is_some())
    }

    /// Whether Tab goes into a group now, or out of the one that is open.
    fn group_tab(&self) -> bool {
        self.annotates && self.modeller.in_modeller && self.selecting()
            && (self.selected_group().is_some_and(|id| self.modeller.model.group(id).is_some_and(|g| g.members.len() > 1))
                || self.open_group().is_some() && self.sel.items().is_empty())
    }

    /// Tab: into the group that is picked, with nothing of it picked yet, or out of the open one.
    fn toggle_group(&mut self) {
        match self.selected_group() {
            Some(id) if self.open_group() != Some(id) => {
                self.modeller.open_group = Some(id);
                self.sel.clear();
                self.selection_changed();
            }
            _ => { self.leave_group(); }
        }
    }

    /// Out of the open group, which is picked whole again. False when none was open.
    fn leave_group(&mut self) -> bool {
        let Some(id) = self.open_group() else { return false };
        self.modeller.open_group = None;
        let members = self.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
        self.select_modelled_group(&members);
        true
    }

    /// Esc with nothing picked in the open group leaves it. False when that is not so.
    fn escape_group(&mut self) -> bool {
        self.sel.items().is_empty() && self.leave_group()
    }

    /// After a click or a box changed what is picked from `was`: a group of which an element was
    /// picked is picked whole, and one of which an element was let go is let go, unless it is
    /// the open one. Only a click with Shift (`toggled`) lets go; one without on an element of a
    /// group already picked picks it again. An element outside the open group closes that. Returns whether it changed
    /// the selection.
    fn pick_whole_group(&mut self, was: &[ElementId], toggled: bool) -> bool {
        let picked = self.selected_modelled();
        if let Some(open) = self.open_group() {
            if picked.iter().any(|id| self.modeller.model.group_of(*id).is_none_or(|g| g.id != open)) {
                self.modeller.open_group = None;
            }
        }
        let open = self.modeller.open_group;
        let (was, now): (HashSet<ElementId>, HashSet<ElementId>) = (was.iter().copied().collect(), picked.iter().copied().collect());
        let mut turn = Vec::new();
        for group in self.modeller.model.groups().iter().filter(|g| Some(g.id) != open) {
            let held = group.members.iter().filter(|id| now.contains(id)).count();
            if held == 0 || held == group.members.len() {
                continue;
            }
            // an element of the whole group let go: the rest goes too; else the rest comes along
            let let_go = toggled && group.members.iter().all(|id| was.contains(id)) && now.len() + 1 == was.len();
            turn.extend(group.members.iter().copied().filter(|id| now.contains(id) == let_go));
        }
        let shown: Vec<u64> = turn.into_iter().filter_map(|id| self.shown_modelled(id)).collect();
        for id in &shown {
            self.sel.toggle(crate::selection::Pickable::Element(*id));
        }
        if !shown.is_empty() {
            self.selection_changed();
        }
        !shown.is_empty()
    }
}
