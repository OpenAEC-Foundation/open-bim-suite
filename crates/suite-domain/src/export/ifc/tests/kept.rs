//! What an IFC file says of its elements is still there after it was kept as IFCX.

use super::*;
use crate::loaders::ifc_facts::Facet;
use serde_json::Value;

const WALL: &str = "0Wall00000000000000001";
const BASIN: &str = "0Basin0000000000000001";

/// The model as an IFCX file, and that file opened again.
fn kept(model: &Model) -> (Value, Model) {
    let file = crate::export::ifcx::write_value(model, &Document::from_model(model), "house.ifcx", false);
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: std::sync::Arc::new(file.to_string().into_bytes()) };
    let model = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("a project that can be read");
    (file, model)
}

/// The attributes of the node of the element with GlobalId `guid`.
fn node<'a>(file: &'a Value, guid: &str) -> &'a Value {
    &file["data"].as_array().unwrap().iter().find(|n| n["attributes"]["bsi::ifc::prop::GlobalId"] == guid).expect("the element")["attributes"]
}

/// What the file of `model` says of the type of the element with GlobalId `guid`.
fn type_of(model: &Model, guid: &str) -> Vec<(String, String)> {
    let all = model.project.facts.as_ref().expect("the facts of the file").of(of_guid(model, guid) as u32);
    all.into_iter().find(|said| said.facet == Facet::Type).map(|said| said.rows).unwrap_or_default()
}

#[test]
fn the_type_of_an_element_is_kept_with_its_class_and_its_kind() {
    let mut model = read_back(HOUSE);
    let said = |rows: &[(&str, &str)]| rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
    let (wall, basin) = (
        said(&[("Class", "IfcWallType"), ("Name", "Outer 300"), ("PredefinedType", "STANDARD")]),
        said(&[("Class", "IfcSanitaryTerminalType"), ("Name", "Basin 60"), ("PredefinedType", "WASHHANDBASIN")]),
    );
    assert_eq!((type_of(&model, WALL), type_of(&model, BASIN)), (wall.clone(), basin.clone()));
    for turn in ["first", "second"] {
        let (file, read) = kept(&model);
        let path = &node(&file, WALL)["openaec::elementType"];
        let named: Vec<&Value> = file["data"].as_array().unwrap().iter().filter(|n| n["path"] == *path).collect();
        assert_eq!(named.len(), 1, "{turn}: {path}");
        assert_eq!((&named[0]["attributes"]["bsi::ifc::class"]["code"], &named[0]["attributes"]["bsi::ifc::prop::Name"]), (&"IfcWallType".into(), &"Outer 300".into()), "{turn}");
        assert_eq!((type_of(&read, WALL), type_of(&read, BASIN)), (wall.clone(), basin.clone()), "{turn}");
        // the type is no element, and its path is no property of the wall
        let elements = |model: &Model| model.project.info.iter().find(|(k, _)| k == "IFCX elements").map(|(_, v)| v.parse::<usize>().unwrap()).unwrap();
        let classed = file["data"].as_array().unwrap().iter().filter_map(|n| n["attributes"]["bsi::ifc::class"]["code"].as_str()).filter(|class| !class.ends_with("Type")).count();
        assert_eq!(elements(&read), classed, "{turn}");
        assert!(!read.element_props(of_guid(&read, WALL)).iter().any(|(k, _)| k.contains("elementType")), "{turn}");
        model = read;
    }
}

#[test]
fn types_of_one_name_in_two_files_stay_what_they_are() {
    let other = HOUSE.replace("'0", "'1").replace("$,$,$,.STANDARD.);", "$,$,$,.SHEAR.);");
    let scene = Model::combine(&[HOUSE, &other].map(|text| std::sync::Arc::new(read_back(text))));
    let (_, read) = kept(&scene);
    for (guid, kind) in [(WALL, "STANDARD"), ("1Wall00000000000000001", "SHEAR")] {
        assert!(type_of(&read, guid).contains(&("PredefinedType".into(), kind.into())), "{guid}: {:?}", type_of(&read, guid));
    }
}
