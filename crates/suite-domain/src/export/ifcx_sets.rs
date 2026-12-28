//! What an IFC file says of its elements besides their shape, in an IFCX file: their property
//! sets and quantities, and the attributes (a tag, a description) the model does not hold as
//! properties. They are with the file and not with the elements ([`IfcFacts`]), so a writer that
//! goes by the properties alone would lose them.

use crate::loaders::ifc_facts::{Facet, IfcFacts};
use crate::model::Model;
use bim_library::schema::property_value;
use serde_json::{Map, Value};

/// The sets of an element by their names, each with its values by theirs, as they read. The
/// reader makes a property `Set.Property` of each.
pub const SETS: &str = "openaec::properties";
const PROPERTY: &str = "bsi::ifc::prop::";

/// The facts of the IFC file element `id` is from, and its number there.
fn file(model: &Model, id: u64) -> Option<(&IfcFacts, u32)> {
    let project = &model.project;
    if project.facts_of.is_empty() {
        // (only in an IFC file are the numbers of the elements those of its records; what an IFCX
        // file says of an element is among its properties)
        let facts = project.facts.as_deref().filter(|_| model.format == "IFC")?;
        return Some((facts, u32::try_from(id).ok()?));
    }
    let key = model.element_key(id);
    Some((project.facts_of.get(key.model as usize)?.as_deref()?, u32::try_from(key.source).ok()?))
}

/// The set and the name a property `Set.Property` is of; a point in a name (`No. of bars`)
/// makes no set.
fn of_set(key: &str) -> Option<(&str, &str)> {
    let (set, name) = key.strip_prefix(PROPERTY)?.split_once('.')?;
    (!set.is_empty() && !name.is_empty() && !name.starts_with(' ') && !key[PROPERTY.len()..].contains("::")).then_some((set, name))
}

/// Puts the properties of sets among the `attributes` of element `id` in their sets, and adds
/// what its IFC file says that is not among them.
pub(super) fn tell(model: &Model, id: u64, attributes: &mut Map<String, Value>) {
    let mut sets: Map<String, Value> = Map::new();
    // (what was read from a set goes back there: a property beside it would say it twice, and
    // differently once it is changed)
    let read: Vec<String> = attributes.keys().filter(|key| of_set(key).is_some()).cloned().collect();
    for key in read {
        let (Some((set, name)), Some(value)) = (of_set(&key), attributes.remove(&key)) else { continue };
        if let Value::Object(set) = sets.entry(set).or_insert_with(|| Map::new().into()) {
            set.insert(name.into(), value);
        }
    }
    let said = file(model, id).map(|(facts, id)| facts.of(id)).unwrap_or_default();
    for said in said {
        match said.facet {
            Facet::Attributes => {
                for (key, value) in said.rows.into_iter().filter(|(key, value)| key != "Class" && !value.is_empty()) {
                    attributes.entry(format!("{PROPERTY}{key}")).or_insert_with(|| property_value(&key, &value));
                }
            }
            Facet::PropertySet | Facet::Quantities => {
                // (a set of quantities may have the name of a property set)
                if let Value::Object(set) = sets.entry(said.name).or_insert_with(|| Map::new().into()) {
                    for (key, value) in said.rows {
                        set.entry(key).or_insert_with(|| value.into());
                    }
                }
            }
            _ => {}
        }
    }
    if !sets.is_empty() {
        attributes.insert(SETS.into(), sets.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::model::Layer;
    use std::sync::Arc;

    /// A wall with a property set, quantities and a tag, as record 7 of an IFC file; `rating` is
    /// what its set says.
    fn wall(rating: &str) -> Arc<Model> {
        let step = format!(
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #7=IFCWALL('1abcdefghijklmnopqrstu',$,'Wall','Faces the street',$,$,$,'W-07',.SOLIDWALL.);\n\
             #10=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('{rating}'),$);\n\
             #11=IFCPROPERTYSET('5abcdefghijklmnopqrstu',$,'Pset_WallCommon',$,(#10));\n\
             #12=IFCRELDEFINESBYPROPERTIES('7abcdefghijklmnopqrstu',$,$,$,(#7),#11);\n\
             #13=IFCQUANTITYCOUNT('Pieces',$,$,3.,$);\n\
             #14=IFCELEMENTQUANTITY('6abcdefghijklmnopqrstu',$,'Qto_WallBaseQuantities',$,$,(#13));\n\
             #15=IFCRELDEFINESBYPROPERTIES('8abcdefghijklmnopqrstu',$,$,$,(#7),#14);\n\
             ENDSEC;\nEND-ISO-10303-21;\n"
        );
        let layer = Layer { name: "Walls".into(), positions: vec![0., 0., 0., 1., 0., 0., 1., 0., 3.], indices: vec![0, 1, 2], elements: vec![(7, 0, 3)], ..Layer::default() };
        let mut model = Model::new("wall.ifc".into(), "IFC", vec![layer]);
        model.props.insert(7, r#"{"Name":"Wall","IfcType":"IfcWall"}"#.into());
        model.project.facts = Some(Arc::new(IfcFacts::read(step.as_bytes(), 1.0)));
        Arc::new(model)
    }

    fn walls(model: &Model) -> Vec<Value> {
        let file = super::super::ifcx::write_value(model, &Document::default(), "walls.ifcx", false);
        file["data"].as_array().unwrap().iter().filter(|n| n["attributes"]["bsi::ifc::class"]["code"] == "IfcWall").map(|n| n["attributes"].clone()).collect()
    }

    #[test]
    fn the_sets_and_the_attributes_of_an_ifc_file_are_kept() {
        let all = walls(&wall("REI 60"));
        assert_eq!(all.len(), 1);
        assert_eq!(all[0][SETS]["Pset_WallCommon"]["FireRating"], "REI 60");
        assert!(all[0][SETS]["Qto_WallBaseQuantities"]["Pieces"].is_string(), "{}", all[0]);
        assert_eq!((&all[0]["bsi::ifc::prop::Tag"], &all[0]["bsi::ifc::prop::Description"]), (&"W-07".into(), &"Faces the street".into()));
    }

    #[test]
    fn of_two_files_each_element_has_what_its_own_file_says() {
        let all = walls(&Model::combine(&[wall("REI 60"), wall("REI 90")]));
        let mut ratings: Vec<&str> = all.iter().map(|a| a[SETS]["Pset_WallCommon"]["FireRating"].as_str().unwrap()).collect();
        ratings.sort_unstable();
        assert_eq!(ratings, ["REI 60", "REI 90"]);
    }

    #[test]
    fn what_was_read_from_a_set_goes_back_there() {
        let mut model = Model::clone(&wall("REI 60"));
        model.format = "IFCX".into();
        model.props.insert(7, r#"{"Name":"Wall","IfcType":"IfcWall","Pset_WallCommon.FireRating":"REI 90","No. of bars":"4"}"#.into());
        let all = walls(&model);
        assert_eq!(all[0][SETS], serde_json::json!({"Pset_WallCommon": {"FireRating": "REI 90"}}));
        assert!(all[0].get("bsi::ifc::prop::Pset_WallCommon.FireRating").is_none());
        assert_eq!(all[0]["bsi::ifc::prop::No. of bars"], "4");
    }

    #[test]
    fn the_numbers_of_another_kind_of_file_are_not_those_of_its_records() {
        let mut other = Model::clone(&wall("REI 60"));
        other.format = "OBJ".into();
        assert!(walls(&other)[0].get(SETS).is_none());
    }
}
