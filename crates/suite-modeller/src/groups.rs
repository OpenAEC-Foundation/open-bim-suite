//! Groups in the Modeller: the selected elements made one group (GP), a group taken apart (UG),
//! and a group picked as one. The groups themselves, and what an assembly is, are the model's
//! (see `bim_core::group`).
//!
//! - **A click on an element of a group picks the whole group**; a click on an element of the
//!   group that is picked already picks that element alone, to change it.
//! - **A copy of a whole group is a group** of the copies (see `transform`).

use crate::app::App;
use bim_core::ElementId;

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
            copy_component: None, copy_faces, drawn: None, mark: None, upright: None, imported: false, origin: Some(id),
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

    /// After a click picked one modelled element: when it is of a group that was not picked
    /// already, the whole group is picked. Returns whether it widened the selection.
    fn pick_whole_group(&mut self, was: &[ElementId]) -> bool {
        let picked = self.selected_modelled();
        let [one] = picked[..] else { return false };
        let Some(group) = self.modeller.model.group_of(one) else { return false };
        // a click in the group that is picked already goes into it: that element alone
        if group.members.len() < 2 || (was.len() == group.members.len() && was.iter().all(|id| group.members.contains(id))) {
            return false;
        }
        let members = group.members.clone();
        self.select_modelled_group(&members);
        true
    }
}
