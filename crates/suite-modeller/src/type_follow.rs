//! Elements follow their type.
//!
//! An element of the modelled project keeps a copy of its type, so it is whole without the
//! library: a wall or a slab its build-up's layers, a system its type's grid, members, panels
//! and layers, a column or a beam its type's profile. When a type is changed in the Library
//! product, the elements made of it are made again as the type is now, each as far as the
//! kernel can make it. One the kernel refuses stays as it was, and the editor's pane says so.
//!
//! A wall, a slab or a system holds its type by the type's id. A column or a beam holds it by
//! the type's English name, kept as its profile's designation, as a profile of the steel table
//! is held by its designation: when a linear type's name changes (with its profile, its
//! material or a name typed for it) its elements take the new name with the new profile.
//!
//! The change of a type and of its elements is one step of the history: taken back, the type
//! and its elements are as they were (see `undo`). Elements can still be behind their type, in
//! a file whose elements were made before their type changed: the pane then says how many
//! elements are not as the type is now, with a button that makes them so.

use crate::ext::modeller::*;
use crate::app::{joined, App};
use crate::type_select::{object_retyped, service_retyped};

pub use suite_app::app::type_follow::*;

#[easy_ext::ext(TypeFollowExt)]
pub impl App {
    /// The elements of the modelled project made of type `of`, and those of them that are not
    /// as the type is now.
    fn type_use_impl(&self, of: TypeRef) -> Use {
        if let TypeRef::Object(id) | TypeRef::Service(id) = of {
            let made = |e: &bim_core::Element| match of {
                TypeRef::Object(_) => e.object_type.as_deref() == Some(id),
                _ => e.service_type.as_deref() == Some(id),
            };
            let mut used = Use::default();
            for e in self.modeller.model.iter().filter(|e| made(e)) {
                used.elements.push(e.id);
                if self.as_type_makes(e, of).is_some_and(|now| now != *e) {
                    used.stale.push(e.id);
                }
            }
            return used;
        }
        users(&self.modeller.model, &self.library, of)
    }

    /// Element `e` as type `of` (an object type or a service type) makes it now; none when it is
    /// not of that type or the type gives it nothing.
    fn as_type_makes(&self, e: &bim_core::Element, of: TypeRef) -> Option<bim_core::Element> {
        match of {
            TypeRef::Object(id) => object_retyped(&self.library, e, id, false),
            TypeRef::Service(id) => service_retyped(&self.library, e, id),
            _ => None,
        }
    }

    /// The elements of the modelled project made of type `of` are made as the type is now.
    fn follow_type_impl(&mut self, of: TypeRef) -> Followed {
        if let TypeRef::Object(id) | TypeRef::Service(id) = of {
            let made: Vec<bim_core::Element> = self
                .modeller
                .model
                .iter()
                .filter(|e| if matches!(of, TypeRef::Object(_)) { e.object_type.as_deref() == Some(id) } else { e.service_type.as_deref() == Some(id) })
                .filter_map(|e| self.as_type_makes(e, of).filter(|now| now != e))
                .collect();
            let done = replace_elements(&mut self.modeller.model, made);
            return self.followed(done);
        }
        let done = follow(&mut self.modeller.model, &self.library, of);
        self.followed(done)
    }

    /// The columns and beams of the modelled project follow their linear types, by the ties
    /// read `before` the types changed.
    fn follow_linear_impl(&mut self, before: &[LinearLink]) -> Followed {
        let done = relink(&mut self.modeller.model, before, &self.library);
        self.followed(done)
    }

    /// The walls and slabs of the modelled project made of a build-up with a layer of material
    /// `key` follow it: a material hatched as air is a cavity in them.
    fn follow_material_impl(&mut self, key: &str) -> Followed {
        let ids: Vec<String> = self.library.buildups.iter().filter(|b| b.layers.iter().any(|layer| layer.material == key)).map(|b| b.id.clone()).collect();
        let mut all = Followed::default();
        for id in ids {
            let done = follow(&mut self.modeller.model, &self.library, TypeRef::BuildUp(&id));
            all.changed.extend(done.changed);
            all.refused.extend(done.refused);
        }
        self.followed(all)
    }

    /// The types that follow a general library made what the general library has now, and the
    /// elements made of them as the types are now. How many types changed.
    fn sync_library_links(&mut self) -> usize {
        let before = linear_links(&self.library);
        let joins = joined::untold(&self.modeller.model, &self.library);
        let changed = self.library.sync(&|key| bim_library::link::source(key));
        changed.iter().for_each(|id| joined::tell(&mut self.modeller.model, &joins, id));
        self.follow_changed_types(&changed, &before);
        changed.len()
    }

    /// The elements made of the types `ids` follow them (the ties of the linear types as they were
    /// `before`).
    fn follow_changed_types(&mut self, ids: &[String], before: &[LinearLink]) {
        if ids.is_empty() {
            return;
        }
        use bim_library::link::LinkKind;
        let mut linear = false;
        for id in ids {
            match self.library.link_kind(id) {
                Some(LinkKind::BuildUp) => drop(self.follow_type_impl(TypeRef::BuildUp(id))),
                Some(LinkKind::System) => drop(self.follow_type_impl(TypeRef::System(id))),
                Some(LinkKind::Object) => drop(self.follow_type_impl(TypeRef::Object(id))),
                Some(LinkKind::Service) => drop(self.follow_type_impl(TypeRef::Service(id))),
                Some(LinkKind::Connection) => drop(self.follow_type_impl(TypeRef::Connection(id))),
                Some(LinkKind::Linear) => linear = true,
                _ => {}
            }
        }
        if linear {
            self.follow_linear_impl(before);
        }
        if self.modeller.shown.is_some() && self.modeller.model.iter().next().is_some() {
            self.show_modelled();
        }
        self.settle_library_editors();
    }

    /// Restores the link of type `id`: it becomes the general library's again, and its elements
    /// follow.
    fn restore_type_link(&mut self, id: &str) {
        let before = linear_links(&self.library);
        let joins = joined::untold(&self.modeller.model, &self.library);
        if self.library.restore_link(id, &|key| bim_library::link::source(key)) {
            joined::tell(&mut self.modeller.model, &joins, id);
            self.follow_changed_types(&[id.to_string()], &before);
        }
    }

    /// Links type `id`, which has no link, to the general library's type that is just as it.
    fn link_type_to_library(&mut self, id: &str) {
        let sources: Vec<(&str, &bim_library::Library)> = [bim_library::link::GENERAL, bim_library::link::NETHERLANDS].into_iter().filter_map(|key| Some((key, bim_library::link::source(key)?))).collect();
        if self.library.link_to_identical(id, &sources).is_none() {
            self.status = crate::app::Status::Error(crate::app::generated_language().text("Geen type van de algemene bibliotheek is precies zoals dit type", "No type of the general library is just as this type").to_string());
        }
    }

    /// The joins follow the elements that changed, and what was refused is kept for the pane
    /// (an editor forgets it at its next message). The model is shown again by the editor
    /// that asked.
    fn followed(&mut self, done: Followed) -> Followed {
        if !done.changed.is_empty() {
            self.joins_follow(&done.changed);
        }
        self.follow_refused.extend(done.refused.iter().copied());
        done
    }
}
