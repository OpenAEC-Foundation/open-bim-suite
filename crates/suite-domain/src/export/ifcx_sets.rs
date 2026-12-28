//! What an IFC file says of its elements besides their shape, in an IFCX file: their property
//! sets and quantities, their classes, their type, the layers they are made of, and the attributes
//! (a tag, a description) the model does not hold as properties. Most are with the file and not with the
//! elements ([`crate::loaders::ifc_facts::IfcFacts`]), so a writer that goes by the properties
//! alone would lose them.

use super::ifc::read::{class_of, record, told};
use crate::document::uuid;
use crate::loaders::ifc_facts::{is_type, Class, Facet};
use crate::model::Model;
use bim_library::schema::{class_value, property_value};
use serde_json::{json, Map, Value};

/// The sets of an element by their names, each with its values by theirs, as they read. The
/// reader makes a property `Set.Property` of each.
pub const SETS: &str = "openaec::properties";
/// What the shared schema has for an element of IFC 4 that is to lose nothing: here its
/// `classifications`, each with its `system`, `code` and `name` and the `uri` it is described at,
/// beside the `globalId` it asks for.
pub const IFC4_ELEMENT: &str = "openaec::ifc4::element";
const PROPERTY: &str = "bsi::ifc::prop::";

/// The set and the name a property `Set.Property` is of; a point in a name (`No. of bars`)
/// makes no set.
fn of_set(key: &str) -> Option<(&str, &str)> {
    let (set, name) = key.strip_prefix(PROPERTY)?.split_once('.')?;
    (!set.is_empty() && !name.is_empty() && !name.starts_with(' ') && !key[PROPERTY.len()..].contains("::")).then_some((set, name))
}

/// Puts the properties of sets among the `attributes` of element `id` in their sets, and adds
/// what its IFC file says that is not among them. `props`: the properties of the element.
pub(super) fn tell(model: &Model, id: u64, props: &[(String, String)], attributes: &mut Map<String, Value>) {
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
    let said = record(model, id).map(|r| r.facts.of(r.id)).unwrap_or_default();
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
    let classes: Vec<Value> = told(model, id).map(|r| r.facts.codes_of(r.id)).unwrap_or_default().into_iter().filter(|class| !told_apart(class, props)).map(|class| {
        let parts = [("system", class.system), ("code", class.code), ("name", class.name), ("uri", class.uri)];
        Value::Object(parts.into_iter().filter(|(_, said)| !said.is_empty()).map(|(key, said)| (key.to_string(), said.into())).collect())
    }).collect();
    let guid = props.iter().find(|(key, guid)| key == "GlobalId" && !guid.is_empty());
    if let Some((_, guid)) = guid.filter(|_| !classes.is_empty()) {
        attributes.insert(IFC4_ELEMENT.into(), json!({"globalId": guid, "classifications": classes}));
    }
}

/// Whether an IFCX file gave this class by an attribute of its own (`nlsfb::class`), which is
/// written as it was.
fn told_apart(class: &Class, props: &[(String, String)]) -> bool {
    props.iter().any(|(key, code)| {
        let system = key.strip_suffix("::code").unwrap_or(key).strip_suffix("::class");
        system.is_some_and(|s| s == class.system || (s == "nlsfb" && class.system == "NL-SfB")) && code.trim() == class.code
    })
}

/// The layer set an element that was read is made of, by its properties: the path of its node,
/// and that node and those of its materials by their paths. Elements of the same layers share one.
pub(super) fn layers(props: &[(String, String)], file_name: &str) -> Option<(String, Vec<(String, Value)>)> {
    class_of(props)?;
    let said = super::ifc::read_layers(props)?;
    let mut nodes = Vec::new();
    let layers: Vec<Value> = said.layers.iter().map(|(material, thickness, _)| {
        let path = uuid(&format!("{file_name}/material/{material}"));
        nodes.push((path.clone(), json!({"path": path, "attributes": {"bsi::ifc::prop::Name": material, bim_library::ifcx::MATERIAL: {"name": material}}})));
        json!({"material": path, "thicknessM": thickness})
    }).collect();
    let path = uuid(&format!("{file_name}/materialLayers/{}/{}", said.name, Value::Array(layers.clone())));
    nodes.push((path.clone(), json!({"path": path, "attributes": {super::ifcx::MATERIAL_LAYERS: {"name": said.name, "layers": layers}}})));
    Some((path, nodes))
}

/// The type of element `id`, as its file says it: the path of its node, and that node with its
/// class, its name, its kind and what is said of it. Elements of one type share it.
pub(super) fn kind(model: &Model, id: u64, file_name: &str) -> Option<(String, Value)> {
    let record = told(model, id)?;
    let said = record.facts.of(record.facts.type_of(record.id)?).into_iter().find(|said| said.facet == Facet::Attributes)?.rows;
    let mut attributes = Map::new();
    for (key, value) in &said {
        match key.as_str() {
            // (a node of another class would be an element)
            "Class" if is_type(value) => {
                attributes.insert("bsi::ifc::class".into(), class_value(value));
            }
            "Name" | "Description" | "Tag" | "ElementType" | "PredefinedType" => {
                attributes.insert(format!("{PROPERTY}{key}"), value.as_str().into());
            }
            _ => {}
        }
    }
    if attributes.is_empty() {
        return None;
    }
    let path = uuid(&format!("{file_name}/type/{}", Value::Object(attributes.clone())));
    Some((path.clone(), json!({"path": path, "attributes": attributes})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::loaders::ifc_facts::IfcFacts;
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
        model.project.facts = None;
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
