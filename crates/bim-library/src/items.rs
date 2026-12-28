//! What every kind of type of a library has in common: the node it is in a file, the materials
//! it is made of, what is known of it beside itself (its aspects and its link), and so what has
//! to go, to come or to be told apart when one is removed, copied or taken from another library.

use crate::aspect::Aspect;
use crate::link::LinkKind;
use crate::material::Names;
use crate::{ifcx, Lang, Library, LibraryError};

impl LinkKind {
    /// The path of the node of type `id` of this kind: what its aspects are of.
    pub fn path(self, id: &str) -> String {
        match self {
            LinkKind::BuildUp => ifcx::buildup_path(id),
            LinkKind::Linear => ifcx::linear_type_path(id),
            LinkKind::System => ifcx::system_type_path(id),
            LinkKind::Object => crate::object::path(id),
            LinkKind::Connection => crate::connection::path(id),
            LinkKind::Service => crate::service::path(id),
            LinkKind::Cover => crate::service::cover_path(id),
        }
    }
}

/// `base`, or the first of "base 2", "base 3", ... that `taken` says is free.
fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    // (a copy of "door 2" is "door 3", not "door 2 2")
    let stem = base.rsplit_once(' ').filter(|(stem, n)| !stem.is_empty() && n.parse::<u32>().is_ok_and(|n| (2..100).contains(&n)) && taken(stem)).map_or(base, |(stem, _)| stem);
    (2..).map(|n| format!("{stem} {n}")).find(|name| !taken(name)).unwrap_or_default()
}

/// `names`, in each language told apart from the names of `others`: "door", then "door 2".
pub fn apart<'a>(names: &Names, others: impl Iterator<Item = &'a Names> + Clone) -> Names {
    let of = |lang: Lang| free_name(names.get(lang), |name| others.clone().any(|other| other.get(lang) == name));
    Names::new(&of(Lang::Nl), &of(Lang::En), &of(Lang::De), &of(Lang::Fr))
}

impl Library {
    /// The materials type `id` of `kind` is made of, each once; none when the library has no
    /// such type.
    pub fn materials_of(&self, kind: LinkKind, id: &str) -> Vec<String> {
        let mut keys: Vec<&String> = match kind {
            LinkKind::BuildUp => self.buildup(id).map(|b| b.layers.iter().map(|l| &l.material).collect()),
            LinkKind::Linear => self.linear_type(id).map(|t| vec![&t.material]),
            LinkKind::System => self.system_type(id).map(|t| t.faces().flat_map(|(_, _, members, panels)| members.map(|m| &m.material).into_iter().chain(std::iter::once(&panels.material))).collect()),
            LinkKind::Object => self.object_type(id).map(|o| o.material.iter().collect()),
            LinkKind::Connection => self.connection_type(id).map(|c| c.material.iter().collect()),
            LinkKind::Service => self.service_type(id).map(|s| vec![&s.material]),
            LinkKind::Cover => self.cover_type(id).map(|c| vec![&c.material]),
        }
        .unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        keys.retain(|key| seen.insert(*key));
        keys.into_iter().cloned().collect()
    }

    /// The types made of material `key`, of every kind, in library order.
    pub fn made_of(&self, key: &str) -> Vec<(LinkKind, String)> {
        LinkKind::ALL.into_iter().flat_map(|kind| self.ids(kind).into_iter().map(move |id| (kind, id))).filter(|(kind, id)| self.materials_of(*kind, id).iter().any(|material| material == key)).collect()
    }

    /// The name of type `id` of `kind` in `lang`, as the library lists it.
    pub fn type_name(&self, kind: LinkKind, id: &str, lang: Lang) -> Option<String> {
        match kind {
            LinkKind::BuildUp => self.name(id, lang),
            LinkKind::Linear => self.linear_name(id, lang),
            LinkKind::System => self.system_name(id, lang),
            LinkKind::Object => self.object_type(id).map(|o| o.name(lang).to_string()),
            LinkKind::Connection => self.connection_type(id).map(|c| c.name(lang)),
            LinkKind::Service => self.service_type(id).map(|s| s.name(lang).to_string()),
            LinkKind::Cover => self.cover_type(id).map(|c| c.name(&self.materials, lang)),
        }
    }

    /// Takes type `id` of `kind` out, with what was known of it: its aspects and its link. The
    /// next type that gets its id starts without them. Whether the library had it.
    pub fn remove_type(&mut self, kind: LinkKind, id: &str) -> bool {
        if !self.has(kind, id) {
            return false;
        }
        match kind {
            LinkKind::BuildUp => self.buildups.retain(|t| t.id != id),
            LinkKind::Linear => self.linear_types.retain(|t| t.id != id),
            LinkKind::System => self.system_types.retain(|t| t.id != id),
            LinkKind::Object => self.object_types.retain(|t| t.id != id),
            LinkKind::Connection => self.connection_types.retain(|t| t.id != id),
            LinkKind::Service => self.service_types.retain(|t| t.id != id),
            LinkKind::Cover => self.cover_types.retain(|t| t.id != id),
        }
        let path = kind.path(id);
        self.aspects.retain(|a| a.item != path);
        self.links.retain(|l| !(l.kind == kind && l.id == id));
        true
    }

    /// Takes material `key` out, with what was known of it. Refused, with how many types are
    /// made of it, while one is.
    pub fn remove_material(&mut self, key: &str) -> Result<(), usize> {
        let used = self.made_of(key).len();
        if used > 0 {
            return Err(used);
        }
        self.materials.retain(|m| m.key != key);
        let path = ifcx::material_path(key);
        self.aspects.retain(|a| a.item != path);
        Ok(())
    }

    /// Gives the item at `to` what `from` knows of its item at `item` (its costs, its physics,
    /// its maker), where it has none of the kind. What a copy of an item starts with.
    pub fn take_aspects(&mut self, from: &Library, item: &str, to: &str) {
        for aspect in from.aspects.iter().filter(|a| a.item == item) {
            if self.aspect(to, aspect.kind).is_none() {
                let _ = self.set_aspect(Aspect { item: to.to_string(), ..aspect.clone() });
            }
        }
    }

    /// As [`Library::take_aspects`], of an item of this library itself. A mark tells one type of a
    /// library from another, so a copy beside its original starts without.
    pub fn copy_aspects(&mut self, item: &str, to: &str) {
        let known: Vec<Aspect> = self.aspects.iter().filter(|a| a.item == item && a.kind != crate::aspect::Kind::Mark).cloned().collect();
        self.take_aspects(&Library { aspects: known, ..Library::default() }, item, to);
    }

    /// Material `key` of `from`, with what is known of it, when this library lacks it.
    pub fn bring_material(&mut self, from: &Library, key: &str) -> Result<(), LibraryError> {
        let Some(material) = from.material(key).filter(|_| self.material(key).is_none()) else { return Ok(()) };
        self.add_material(material.clone())?;
        let path = ifcx::material_path(key);
        self.take_aspects(from, &path, &path);
        Ok(())
    }

    /// The materials type `id` of `kind` of `from` is made of, as [`Library::bring_material`].
    pub fn bring_materials_of(&mut self, from: &Library, kind: LinkKind, id: &str) -> Result<(), LibraryError> {
        from.materials_of(kind, id).iter().try_for_each(|key| self.bring_material(from, key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aspect::Origin;
    use crate::cost::{Cost, Unit};
    use crate::link::GENERAL;
    use crate::{HatchKind, Material};

    fn origin() -> Origin {
        Origin { source: "own".into(), date: "2026-12-26".into(), region: None }
    }

    fn price(material: f64) -> Cost {
        Cost { unit: Unit::SquareMetre, currency: "EUR".into(), material, ..Cost::default() }
    }

    /// A type of each kind of the starter library, made of material "own" where its kind lets it.
    fn of_one_material() -> (Library, Vec<(LinkKind, String)>) {
        let mut library = Library::starter();
        library.add_material(Material::new("own", Names::same("own"), HatchKind::Generic, [1, 2, 3])).unwrap();
        let own = || "own".to_string();
        library.buildups[0].layers[0].material = own();
        library.linear_types[0].material = own();
        library.system_types[0].panels.material = own();
        library.object_types[0].material = Some(own());
        library.connection_types.iter_mut().find(|c| c.material.is_some()).expect("a connection of steel").material = Some(own());
        library.service_types[0].material = own();
        library.cover_types[0].material = own();
        let made = library.made_of("own");
        (library, made)
    }

    #[test]
    fn a_material_is_used_by_types_of_every_kind_and_not_removed_while_one_is_made_of_it() {
        let (mut library, made) = of_one_material();
        assert_eq!(made.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(), LinkKind::ALL.to_vec());
        for (kind, id) in made {
            assert!(library.remove_material("own").is_err(), "{id} is made of it");
            assert!(library.type_name(kind, &id, Lang::Nl).is_some_and(|name| !name.is_empty()));
            assert!(library.remove_type(kind, &id) && !library.remove_type(kind, &id));
        }
        assert_eq!(library.remove_material("own"), Ok(()));
        assert!(library.material("own").is_none());
    }

    #[test]
    fn what_was_known_of_a_removed_item_is_not_of_the_next_one_with_its_id() {
        let general = Library::starter();
        let mut library = Library::starter();
        library.link_all(GENERAL, &general);
        for kind in LinkKind::ALL {
            let id = library.ids(kind)[0].clone();
            let (path, other) = (kind.path(&id), kind.path(&library.ids(kind)[1]));
            library.set_cost(&path, &price(10.0), origin()).unwrap();
            library.set_cost(&other, &price(20.0), origin()).unwrap();
            assert!(library.links.iter().any(|l| l.kind == kind && l.id == id), "{id} is linked");
            assert!(library.remove_type(kind, &id));
            assert!(library.cost(&path).is_none() && library.cost(&other).is_some(), "{path}");
            assert!(!library.links.iter().any(|l| l.kind == kind && l.id == id), "{id} is no longer linked");
        }
        let path = ifcx::material_path("mirror");
        library.set_cost(&path, &price(1.0), origin()).unwrap();
        library.remove_material("mirror").unwrap();
        assert!(library.cost(&path).is_none());
    }

    #[test]
    fn a_copy_starts_with_what_is_known_and_goes_its_own_way() {
        let mut library = Library::starter();
        library.materials.push(Material { key: "copy".into(), ..library.materials[0].clone() });
        let (from, to) = (ifcx::material_path(&library.materials[0].key), ifcx::material_path("copy"));
        library.set_cost(&from, &price(10.0), origin()).unwrap();
        library.copy_aspects(&from, &to);
        library.set_cost(&to, &price(12.0), origin()).unwrap();
        assert_eq!((library.cost(&from).unwrap().0.material, library.cost(&to).unwrap().0.material), (10.0, 12.0));
        // what the copy has of its own is not written over
        library.copy_aspects(&from, &to);
        assert_eq!(library.cost(&to).unwrap().0.material, 12.0);
    }

    #[test]
    fn a_name_is_told_apart_in_every_language_by_the_first_free_number() {
        let door = Names::new("deur", "door", "Tür", "porte");
        let mut have = vec![door.clone()];
        for _ in 0..2 {
            let next = apart(have.last().unwrap(), have.iter());
            have.push(next);
        }
        assert_eq!(have.iter().map(|n| n.en.as_str()).collect::<Vec<_>>(), ["door", "door 2", "door 3"]);
        assert_eq!(have[2].nl, "deur 3");
        assert_eq!(apart(&door, have[1..].iter()), door, "a name nobody has stays");
        // a number that is part of the name is no count: nothing is called "HEA"
        let hea = Names::same("HEA 20");
        assert_eq!(apart(&hea, [hea.clone()].iter()).en, "HEA 20 2");
    }
}
