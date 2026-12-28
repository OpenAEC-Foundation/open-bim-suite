//! The connectors of the catalogue ([`crate::joint`]) as connection types of a library.
//!
//! The library compiled in has one for each, under the connector's own key. A project takes one
//! when it is picked in the Library, or when a connector is made with it in the model; from then on
//! it is the project's: its sizes are changed there, and the connectors of the type follow.

use super::{Between, ConnectionType, Family, Recipe};
use crate::joint::{catalogue, Entry, Material, Place};
use crate::material::Names;

/// The family of the connectors of members of `of`.
pub fn family(of: Material) -> Family {
    match of {
        Material::Steel => Family::Steel,
        Material::Timber => Family::Timber,
        Material::Precast => Family::Concrete,
    }
}

/// The type of a connector of the catalogue. It is named in Dutch and in English there: in the
/// other languages it has the English name.
pub fn type_of(entry: &Entry) -> ConnectionType {
    let j = entry.joint;
    let between = if matches!(j.place, Place::Seam | Place::Bearing | Place::Stack) { Between::Planars } else { Between::Members };
    let recipe = Recipe::Joint(j);
    ConnectionType {
        names: Some(Names::new(&entry.nl, &entry.en, &entry.en, &entry.en)),
        material: recipe.has_parts().then(|| j.metal.key().to_string()),
        ..ConnectionType::new(&entry.key, family(j.of), between, recipe)
    }
}

/// The types of the whole catalogue, in its order.
pub fn types() -> Vec<ConnectionType> {
    catalogue().iter().map(type_of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::joint::{entry, Param};
    use crate::{Lang, Library};

    #[test]
    fn every_connector_is_a_type_of_the_library_compiled_in_and_none_of_a_new_project() {
        let (general, project) = (Library::general(), Library::starter());
        assert_eq!(general.connection_types.len(), project.connection_types.len() + catalogue().len());
        assert!(project.connection_types.iter().all(|t| !matches!(t.recipe, Recipe::Joint(_))));
        for e in catalogue() {
            let t = general.connection_type(&e.key).unwrap_or_else(|| panic!("{}", e.key));
            assert_eq!((t.recipe, t.name(Lang::Nl), t.name(Lang::Fr)), (Recipe::Joint(e.joint), e.nl.clone(), e.en.clone()));
            t.check().unwrap_or_else(|why| panic!("{}: {why}", e.key));
            assert!(!t.recipe.name(Lang::Nl).is_empty() && !t.recipe.sizes(Lang::En).is_empty(), "{}", e.key);
        }
        assert_eq!(general.connection_types_of(Family::Timber).count(), project.connection_types_of(Family::Timber).count() + 20);
    }

    #[test]
    fn a_connector_type_reads_back_from_a_file_and_is_named_by_its_sizes() {
        let mut library = Library::starter();
        let mut own = type_of(entry("steel.end-plate.flush").unwrap());
        let Recipe::Joint(j) = own.recipe else { panic!("a connector") };
        (own.id, own.names, own.recipe) = ("office.end-plate".into(), None, Recipe::Joint(j.typed(Param::Thickness, 25.0).unwrap()));
        library.add_connection_type(own.clone()).unwrap();
        assert_eq!(own.name(Lang::En), "End plate 25 mm, M20");
        let file = crate::ifcx::file(&library, "test", "test", "2026-12-28T00:00:00Z");
        assert_eq!(crate::ifcx::read(&file).unwrap().connection_type("office.end-plate"), Some(&own));
        // what no connector can be is no type
        own.id = "office.end-plate-2".into();
        own.recipe = Recipe::Joint(j.with(Param::Thickness, 0.2));
        assert!(library.add_connection_type(own).is_err());
    }
}
