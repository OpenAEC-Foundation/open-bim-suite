//! What an IFC file says of its elements is still there after it was kept as IFCX.

use super::*;
use crate::loaders::ifc_facts::Facet;
use serde_json::Value;

const WALL: &str = "0Wall00000000000000001";
const BASIN: &str = "0Basin0000000000000001";

/// The model as an IFCX file, and that file opened again.
fn kept(model: &Model) -> (Value, Model) {
    let file = crate::export::ifcx::write_value(model, &Document::from_model(model), "house.ifcx", false);
    let model = opened(&file);
    (file, model)
}

fn opened(file: &Value) -> Model {
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: std::sync::Arc::new(file.to_string().into_bytes()) };
    crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("a project that can be read")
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

/// The house, of which the wall has a class of two classifications, one with its location.
fn classed() -> String {
    HOUSE.replace(
        "ENDSEC;\nEND-ISO",
        "#101=IFCCLASSIFICATION($,$,$,'NL-SfB',$,$,$);\n#102=IFCCLASSIFICATIONREFERENCE($,'21.11','Outer walls',#101,$,$);\n\
         #103=IFCRELASSOCIATESCLASSIFICATION('0Class0000000000000001',$,$,$,(#36),#102);\n\
         #104=IFCCLASSIFICATION($,$,$,'House codes',$,$,$);\n#105=IFCCLASSIFICATIONREFERENCE('https://example.org/w-1','W-1','Street side',#104,$,$);\n\
         #106=IFCRELASSOCIATESCLASSIFICATION('0Class0000000000000002',$,$,$,(#36),#105);\nENDSEC;\nEND-ISO",
    )
}

/// The classifications of the element with GlobalId `guid`, with their codes.
fn codes(model: &Model, guid: &str) -> Vec<(String, String)> {
    let all = model.project.facts.as_ref().expect("the facts of the file").codes_of(of_guid(model, guid) as u32);
    all.into_iter().map(|class| (class.system, class.code)).collect()
}

#[test]
fn an_ifcx_file_is_written_as_ifc_with_its_classes_and_its_types() {
    let (mut file, read) = kept(&read_back(&classed()));
    let codes_of_wall = [("NL-SfB".to_string(), "21.11".to_string()), ("House codes".to_string(), "W-1".to_string())];
    let s = ifc(&read);
    sound(&s);
    let back = read_back(&s);
    assert_eq!(codes(&back, WALL), codes_of_wall);
    assert!(codes(&back, BASIN).is_empty());
    for (guid, class, name, kind) in [(WALL, "IfcWallType", "Outer 300", "STANDARD"), (BASIN, "IfcSanitaryTerminalType", "Basin 60", "WASHHANDBASIN")] {
        assert_eq!(type_of(&back, guid), [("Class", class), ("Name", name), ("PredefinedType", kind)].map(|(k, v)| (k.to_string(), v.to_string())));
    }
    // a class told in an attribute of its own too is told once, and not as a property
    let wall = file["data"].as_array_mut().unwrap().iter_mut().find(|n| n["attributes"]["bsi::ifc::prop::GlobalId"] == WALL).unwrap();
    wall["attributes"]["nlsfb::class"] = serde_json::json!({"code": "21.11", "name": "Outer walls"});
    let s = ifc(&opened(&file));
    sound(&s);
    let coded = number(s.lines().find(|l| l.contains("=IFCCLASSIFICATIONREFERENCE(") && l.contains("'21.11'")).expect("the code"));
    let relation = s.lines().find(|l| l.contains("=IFCRELASSOCIATESCLASSIFICATION(") && l.ends_with(&format!(",{coded});"))).expect("what has it");
    assert_eq!(relation.matches('#').count(), 3, "the relation, the wall and the code: {relation}");
    assert!(!s.contains("nlsfb::class"));
}

#[test]
fn a_class_keeps_the_location_its_file_gives() {
    let place = |model: &Model| {
        let all = model.project.facts.as_ref().expect("the facts of the file").codes_of(of_guid(model, WALL) as u32);
        all.into_iter().find(|class| class.code == "W-1").expect("the class").uri
    };
    let mut model = read_back(&classed());
    assert_eq!(place(&model), "https://example.org/w-1");
    for turn in ["first", "second"] {
        let (file, read) = kept(&model);
        let classes = &node(&file, WALL)["openaec::ifc4::element"]["classifications"];
        assert_eq!(classes[1], serde_json::json!({"system": "House codes", "code": "W-1", "name": "Street side", "uri": "https://example.org/w-1"}), "{turn}");
        // (none is made up for the other)
        assert_eq!(classes[0], serde_json::json!({"system": "NL-SfB", "code": "21.11", "name": "Outer walls"}), "{turn}");
        assert_eq!(place(&read), "https://example.org/w-1", "{turn}");
        model = read;
    }
    let s = ifc(&model);
    assert!(s.contains("IFCCLASSIFICATIONREFERENCE('https://example.org/w-1','W-1','Street side',#"));
    assert_eq!(place(&read_back(&s)), "https://example.org/w-1");
}

#[test]
fn an_nl_sfb_code_described_elsewhere_keeps_that_place_in_ifc() {
    let s = ifc(&read_back(&classed().replace("($,'21.11'", "('https://example.org/21.11','21.11'")));
    sound(&s);
    assert!(s.contains("IFCCLASSIFICATIONREFERENCE('https://example.org/21.11','21.11','Outer walls',#"));
    assert!(!s.contains("/nlsfb2005/2.2/class/21.11"));
}
