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
use crate::app::App;
use bim_core::{BuildUpDef, Element, ElementId, LinearDef, Model, ProfileDef, Refusal, Shape};
use bim_library::{Lang, Library, LinearRole};
use openaec_ui::Language;
use crate::theme::Palette;

pub use suite_app::app::type_follow::*;

#[easy_ext::ext(TypeFollowExt)]
pub impl App {
    /// The elements of the modelled project made of type `of`, and those of them that are not
    /// as the type is now.
    fn type_use_impl(&self, of: TypeRef) -> Use {
        users(&self.modeller.model, &self.library, of)
    }

    /// The elements of the modelled project made of type `of` are made as the type is now.
    fn follow_type_impl(&mut self, of: TypeRef) -> Followed {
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
