use super::*;

#[test]
fn vectorworks_objects_take_the_class_their_file_gives_them() {
    // the entity of the IFC data Vectorworks keeps, also for the things of a type
    assert_eq!(vectorworks_class("IfcWallStandardCase", "wall"), ("IFCWALL", "NOTDEFINED"));
    assert_eq!(vectorworks_class("IfcDoor", "door"), ("IFCDOOR", "DOOR"));
    assert_eq!(vectorworks_class("IfcColumn", "beam"), ("IFCCOLUMN", "COLUMN"));
    assert_eq!(vectorworks_class("IfcSanitaryTerminalType", "symbol"), ("IFCSANITARYTERMINAL", "NOTDEFINED"));
    // without IFC data: by what the object is
    assert_eq!(vectorworks_class("", "window"), ("IFCWINDOW", "WINDOW"));
    assert_eq!(vectorworks_class("", "roof"), ("IFCSLAB", "ROOF"));
    assert_eq!(vectorworks_class("IfcSomethingElse", "extrude"), ("IFCBUILDINGELEMENTPROXY", "NOTDEFINED"));
}
use crate::model::{flat_shaded, Layer, Model};
use std::path::PathBuf;

mod identities;
mod kept;
mod places;

/// A unit cube with `n` triangles drawn per element.
fn cube(at: [f32; 3]) -> (Vec<f32>, Vec<u32>) {
    let mut p = Vec::new();
    for i in 0..8 {
        p.extend_from_slice(&[at[0] + (i & 1) as f32, at[1] + ((i >> 1) & 1) as f32, at[2] + ((i >> 2) & 1) as f32]);
    }
    let idx = vec![0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5];
    (p, idx)
}

fn revit_model() -> Model {
    let (p1, i1) = cube([0.0, 0.0, 0.0]);
    let (p2, i2) = cube([3.0, 0.0, 3.0]);
    let mut positions = p1;
    positions.extend(p2);
    let mut indices = i1;
    indices.extend(i2.iter().map(|i| i + 8));
    let (positions, normals, indices) = flat_shaded(&positions, &indices);
    let walls = Layer {
        name: "Walls".into(),
        color: [0.9, 0.88, 0.84],
        positions,
        normals,
        indices,
        elements: vec![(101, 0, 36), (102, 36, 36)],
        props: vec![
            (101, r#"{"id":"101","category":"Walls","family":"Basic Wall","type":"Ext 300","level":"Level 1","materials":"Brick, Concrete"}"#.into()),
            (102, r#"{"id":"102","category":"Walls","family":"Basic Wall","type":"Int 100","materials":"Gypsum"}"#.into()),
        ],
        ..Layer::default()
    };
    let mut m = Model::new(PathBuf::from("test.rvt"), "Revit", vec![walls]);
    m.project.levels = vec![("Level 1".into(), 0.0), ("Level 2".into(), 3.0)];
    m.project.info = vec![("name".into(), "Café 't Hoekje".into()), ("number".into(), "P-01".into())];
    m
}

fn ifc(model: &Model) -> String {
    let mut out = Vec::new();
    write(model, &Document::from_model(model), "test.ifc", &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn ifc4x3(model: &Model) -> String {
    let mut out = Vec::new();
    write_schema(model, &Document::from_model(model), "test.ifc", Schema::Ifc4x3, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

/// A Rhino model with a curve of its own (an annotation) and a box.
fn rhino_curve_model() -> Model {
    let (positions, idx) = cube([0.0, 0.0, 0.0]);
    let (mut positions, normals, indices) = flat_shaded(&positions, &idx);
    let first = (positions.len() / 3) as u32;
    positions.extend_from_slice(&[0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 1.0, 0.0]);
    let mut normals = normals;
    normals.extend_from_slice(&[0.0; 9]);
    let layer = Layer {
        name: "Default".into(),
        color: [0.2, 0.2, 0.2],
        positions,
        normals,
        indices,
        elements: vec![(1, 0, 36)],
        lines: vec![first, first + 1, first + 1, first + 2],
        inside: Vec::new(), line_elements: vec![(2, 0, 4)],
        props: vec![(1, r#"{"Type":"Brep","Id":"a"}"#.into()), (2, r#"{"Type":"Curve","Id":"b"}"#.into())],
        ..Layer::default()
    };
    Model::new(PathBuf::from("test.3dm"), "Rhino", vec![layer])
}

#[test]
fn ifc4x3_names_its_schema_and_writes_its_own_attributes() {
    for model in [revit_model(), rhino_curve_model()] {
        let s = ifc4x3(&model);
        assert!(s.contains("FILE_SCHEMA(('IFC4X3_ADD2'));"), "{s}");
        assert!(s.contains("ViewDefinition [ReferenceView]"), "{s}");
        // point lists: with their (empty) TagList
        let lists: Vec<&str> = s.lines().filter(|l| l.contains("=IFCCARTESIANPOINTLIST3D(")).collect();
        assert!(!lists.is_empty());
        assert!(lists.iter().all(|l| l.ends_with("),$);")), "{lists:?}");
        // the same elements as IFC 4, apart from those attributes
        let four = ifc(&model);
        let classes = |s: &str| s.lines().filter_map(|l| l.split_once('=').map(|(_, r)| r.split('(').next().unwrap_or("").to_string())).collect::<Vec<_>>();
        assert_eq!(classes(&s), classes(&four));
    }
    // an annotation has a predefined type in IFC 4x3, none in IFC 4
    let model = rhino_curve_model();
    let x3 = ifc4x3(&model);
    let annotation = x3.lines().find(|l| l.contains("=IFCANNOTATION(")).expect("an annotation");
    assert!(annotation.ends_with(",.NOTDEFINED.);"), "{annotation}");
    let four = ifc(&model);
    let annotation = four.lines().find(|l| l.contains("=IFCANNOTATION(")).expect("an annotation");
    assert!(annotation.ends_with(")") || annotation.ends_with(");"));
    assert!(!annotation.contains(".NOTDEFINED."), "{annotation}");
    // IFC 4 as it was
    assert!(four.contains("FILE_SCHEMA(('IFC4'));"));
    assert!(four.lines().filter(|l| l.contains("=IFCCARTESIANPOINTLIST3D(")).all(|l| l.ends_with("));")));
}

#[test]
fn schema_names() {
    for n in ["IFC4X3", "ifc4x3", "IFC4X3_ADD2", "4x3", "IFC 4x3"] {
        assert_eq!(Schema::parse(n), Some(Schema::Ifc4x3), "{n}");
    }
    for n in ["IFC4", "ifc4", "IFC 4", "4"] {
        assert_eq!(Schema::parse(n), Some(Schema::Ifc4), "{n}");
    }
    assert_eq!(Schema::parse("IFC2X3"), None);
    assert_eq!(Schema::Ifc4x3.label(), "IFC 4x3");
}

#[test]
fn tekla_objects_get_the_class_tekla_exports_them_as() {
    assert_eq!(tekla_class("KOLOM", "Column", "COLUMN", "HEA300", Some(Run::Plumb)), ("IFCCOLUMN", "NOTDEFINED"));
    assert_eq!(tekla_class("SPANT", "Beam", "BEAM", "IPE400", Some(Run::Level)), ("IFCBEAM", "NOTDEFINED"));
    // a beam neither level nor plumb is a member; a plumb one stays a beam
    assert_eq!(tekla_class("SCHROEF", "Beam", "BEAM", "D8", Some(Run::Inclined)), ("IFCMEMBER", "NOTDEFINED"));
    assert_eq!(tekla_class("ANKER", "Beam", "BEAM", "D12", Some(Run::Plumb)), ("IFCBEAM", "NOTDEFINED"));
    assert_eq!(tekla_class("LUIFELLIGGER", "Polybeam", "", "IPE200", None).0, "IFCBEAM");
    assert_eq!(tekla_class("VLOER", "Slab", "SLAB", "200", None), ("IFCSLAB", "NOTDEFINED"));
    assert_eq!(tekla_class("POER", "Pad footing", "", "1500*1500", None), ("IFCFOOTING", "PAD_FOOTING"));
    assert_eq!(tekla_class("FUNDERINGSBALK", "Strip footing", "", "600*800", None), ("IFCFOOTING", "STRIP_FOOTING"));
    // fasteners without a predefined type
    assert_eq!(tekla_class("WELD", "Weld", "", "", None), ("IFCFASTENER", ""));
    assert_eq!(tekla_class("M20 7990", "Bolt group", "", "", None), ("IFCMECHANICALFASTENER", ""));
    assert_eq!(tekla_class("BEUGEL", "Rebar group", "", "", None), ("IFCREINFORCINGBAR", "NOTDEFINED"));
    assert_eq!(tekla_class("STAAF", "Single rebar", "", "", None), ("IFCREINFORCINGBAR", "NOTDEFINED"));
    // a beam or column of a plate's section stays one ("flat wide beams as plates" off)
    assert_eq!(tekla_class("PLAAT", "Column", "COLUMN", "PL10*150", Some(Run::Plumb)).0, "IFCCOLUMN");
    assert_eq!(tekla_class("SCHOTJE", "Beam", "BEAM", "FL80*10", Some(Run::Level)).0, "IFCBEAM");
    // a profile part: by its part type, else a beam
    assert_eq!(tekla_class("H_PAAL", "Profile part", "COLUMN", "300*300", Some(Run::Plumb)).0, "IFCCOLUMN");
    assert_eq!(tekla_class("H_NOKKAP", "Profile part", "", "PL3", Some(Run::Level)).0, "IFCBEAM");
    // a file that does not say what the part is: by its name, in English or Dutch, or profile
    assert_eq!(tekla_class("COLUMN", "", "", "HEA200", None).0, "IFCCOLUMN");
    assert_eq!(tekla_class("GORDING", "", "", "UNP160", None).0, "IFCBEAM");
    assert_eq!(tekla_class("P1", "", "", "PL10", None).0, "IFCPLATE");
    // what Tekla's export leaves out
    assert!(tekla_left_out("Control point") && tekla_left_out("Grid plane") && tekla_left_out("Point load"));
    assert!(!tekla_left_out("Beam") && !tekla_left_out("Weld"));
}

/// A bar of `length` along `along`, 0.1 square (quantised to 0.01 mm), as one face set.
fn bar(along: [f64; 3], length: f64) -> Body {
    let n = { let l = (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).sqrt(); along.map(|c| c / l) };
    // two directions across it
    let up = if n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = cross(n, up);
    let lu = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    let u = u.map(|c| c / lu);
    let v = cross(n, u);
    let corner = |i: usize| [0, 1, 2].map(|k| ((i & 1) as f64 * length * n[k] + ((i >> 1) & 1) as f64 * 0.1 * u[k] + ((i >> 2) & 1) as f64 * 0.1 * v[k]) * 1e5).map(|c| c.round() as i64);
    let (_, idx) = cube([0.0; 3]);
    let mut set = FaceSet::default();
    for t in idx.chunks_exact(3) {
        set.triangle([corner(t[0] as usize), corner(t[1] as usize), corner(t[2] as usize)]);
    }
    Body { origin: [0; 3], sets: vec![([0; 4], set)], curves: Vec::new(), min_z: 0.0 }
}

#[test]
fn bodies_run_along_their_longest_edges() {
    assert_eq!(run(&bar([1.0, 0.0, 0.0], 3.0)), Some(Run::Level));
    assert_eq!(run(&bar([1.0, 1.0, 0.0], 0.3)), Some(Run::Level));
    assert_eq!(run(&bar([0.0, 0.0, 1.0], 0.3)), Some(Run::Plumb));
    assert_eq!(run(&bar([1.0, 0.0, 2.0], 0.3)), Some(Run::Inclined));
    assert_eq!(run(&bar([0.0, 1.0, 0.01], 5.0)), Some(Run::Inclined));
    // a cube runs any of its ways, but not along a diagonal
    assert_ne!(run(&bar([1.0, 0.0, 0.0], 0.1)), Some(Run::Inclined));
    assert_eq!(run(&Body { origin: [0; 3], sets: Vec::new(), curves: Vec::new(), min_z: 0.0 }), None);
}

/// Two Tekla parts: a column with its GUID, and a beam whose GlobalId the column already has.
fn tekla_model() -> Model {
    let (p1, i1) = cube([0.0, 0.0, 0.0]);
    let (p2, i2) = cube([0.0, 0.0, 4.2]);
    let mut positions = p1;
    positions.extend(p2);
    let mut indices = i1;
    indices.extend(i2.iter().map(|i| i + 8));
    let (positions, normals, indices) = flat_shaded(&positions, &indices);
    let parts = Layer {
        name: "Class 2".into(),
        positions,
        normals,
        indices,
        elements: vec![(5701, 0, 36), (5726, 36, 36)],
        props: vec![
            (5701, r#"{"Name":"KOLOM","Type":"Column","Profile":"HEA300","Material":"S355J2","Class":"2","Tekla id":5701,"IFC GlobalId":"0jkHcwGzv0G8EA3Z1pFnsL"}"#.into()),
            (5726, r#"{"Name":"LIGGER","Type":"Beam","Profile":"IPE300","Material":"S355J2","Class":"3","Tekla id":5726,"IFC GlobalId":"0jkHcwGzv0G8EA3Z1pFnsL"}"#.into()),
        ],
        ..Layer::default()
    };
    let mut m = Model::new(PathBuf::from("hal.db1"), "Tekla Structures", vec![parts]);
    m.project.levels = vec![("+0".into(), 0.0), ("+4200".into(), 4.2)];
    m
}

#[test]
fn tekla_parts_keep_their_own_global_ids_on_their_levels() {
    let s = ifc(&tekla_model());
    let column = s.lines().find(|l| l.contains("=IFCCOLUMN(")).unwrap();
    // named as the file's own program writes a part: its name, its profile as the description
    // and its material as the tag
    assert!(column.contains("('0jkHcwGzv0G8EA3Z1pFnsL',$,'KOLOM','HEA300',$,") && column.contains(",'S355J2',"), "{column}");
    // a GlobalId twice: the second element gets one of its own
    let beam = s.lines().find(|l| l.contains("=IFCBEAM(")).unwrap();
    assert!(!beam.contains("0jkHcwGzv0G8EA3Z1pFnsL") && beam.contains(",'LIGGER','IPE300',$,") && beam.contains(",'S355J2',"), "{beam}");
    assert_eq!(s.matches("=IFCBUILDINGSTOREY(").count(), 2);
    assert_eq!(own_global_id(&[("IFC GlobalId".into(), "not a guid".into())]), None);
}

#[test]
fn what_ifc_has_a_common_property_set_for_is_written_there() {
    let props = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
    let given = props(&[("Name", "W1"), ("IsExternal", "True"), ("LoadBearing", "partly"), ("FireRating", "REI 60"), ("Reference", "W-01")]);
    let (common, own) = common_properties("IFCWALL", &given);
    assert_eq!(common, props(&[("IsExternal", "IFCBOOLEAN(.T.)"), ("FireRating", "IFCLABEL('REI 60')"), ("Reference", "IFCIDENTIFIER('W-01')")]));
    assert_eq!(own, props(&[("Name", "W1"), ("LoadBearing", "partly")]), "no yes or no stays the text it is");
    // a door does not bear in IFC's set; a class without such a set keeps all with the model's own
    assert_eq!(common_properties("IFCDOOR", &props(&[("LoadBearing", "true")])).0, Vec::new());
    assert_eq!(common_properties("IFCBUILDINGELEMENTPROXY", &given), (vec![], given.clone()));
}

#[test]
fn a_material_has_its_strength_class_in_the_property_sets_of_ifc() {
    let library = bim_library::ocondat::library();
    let concrete = library.material("concrete-c20-25").expect("the material");
    let mut model = tekla_model();
    // both parts are of it: its properties are written once
    let named = concrete.name(bim_library::Lang::En).to_string();
    for props in model.props.values_mut() {
        *props = props.replace("S355J2", &named);
    }
    model.project.types = bim_library::ifcx::nodes(&library);
    for (s, end) in [(ifc(&model), ",$)"), (ifc4x3(&model), ",$,$)")] {
        let entity = |part: &str| s.lines().filter(|l| l.contains(part)).collect::<Vec<_>>();
        let material = entity("=IFCMATERIAL(")[0].split('=').next().unwrap().to_string();
        let sets = entity("=IFCMATERIALPROPERTIES(");
        assert!(sets.iter().all(|l| l.ends_with(&format!(",{material});"))), "{sets:?}");
        for name in ["Strength class", "Pset_MaterialCommon", "Pset_MaterialMechanical", "Pset_MaterialConcrete"] {
            assert_eq!(sets.iter().filter(|l| l.contains(&format!("('{name}',"))).count(), 1, "{name}");
        }
        assert_eq!(entity("'StrengthClass',$,IFCLABEL('C20/25'),$)").len(), 1);
        // in pascals and kilograms per cubic metre, whatever the file has its lengths in
        assert!(entity("'CompressiveStrength',$,IFCPRESSUREMEASURE(20000000.),#").len() == 1 && entity("'MassDensity',$,IFCMASSDENSITYMEASURE(2400.),#").len() == 1);
        assert!(entity("=IFCSIUNIT(*,.PRESSUREUNIT.,$,.PASCAL.)").len() == 1);
        assert!(entity("=IFCDERIVEDUNIT(").iter().all(|l| l.ends_with(&format!("UNIT.{end};"))));
    }
    // a material of no strength class has none
    assert!(!ifc(&tekla_model()).contains("IFCMATERIALPROPERTIES"));
}

#[test]
fn a_label_of_a_plan_is_an_annotation_assigned_to_its_element() {
    let model = tekla_model();
    let mut document = Document::from_model(&model);
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    assert!(document.add_label(&plan, 5726, "Profile"));
    // a label of an element that is not in the file, and one that never said anything, are left out
    assert!(document.add_label(&plan, 99, "Profile"));
    assert!(document.add_label(&plan, 5701, "Profile"));
    document.view_labels_mut(&plan).unwrap()[0].last = "IPE300 S355J2".into();
    document.view_labels_mut(&plan).unwrap()[1].last = "gone".into();
    let mut out = Vec::new();
    write(&model, &document, "test.ifc", &mut out).unwrap();
    let s = String::from_utf8(out).unwrap();
    let annotations: Vec<&str> = s.lines().filter(|l| l.contains("=IFCANNOTATION(")).collect();
    assert_eq!(annotations.len(), 1, "{annotations:?}");
    assert!(annotations[0].contains(",$,'IPE300 S355J2',$,'Label',$,$"), "{}", annotations[0]);
    let annotation = annotations[0].split('=').next().unwrap();
    let beam = s.lines().find(|l| l.contains("=IFCBEAM(")).unwrap().split('=').next().unwrap();
    let relation = s.lines().find(|l| l.contains("=IFCRELASSIGNSTOPRODUCT(")).expect("a relation");
    assert!(relation.ends_with(&format!("({annotation}),$,{beam});")), "{relation}");
}

/// The entity (`#12`) that the annotation which says `label` is assigned to, as its line.
fn labelled_by<'a>(file: &'a str, label: &str) -> Option<&'a str> {
    let annotation = file.lines().find(|l| l.contains("=IFCANNOTATION(") && l.contains(&format!(",$,'{label}',$,'Label',")))?.split('=').next()?;
    let relation = file.lines().find(|l| l.contains("=IFCRELASSIGNSTOPRODUCT(") && l.contains(&format!("({annotation}),$,")))?;
    let of = relation.rsplit(',').next()?.trim_end_matches(");");
    file.lines().find(|l| l.starts_with(&format!("{of}=")))
}

#[test]
fn a_label_of_a_room_is_an_annotation_assigned_to_the_space_it_stands_in() {
    // two rooms beside each other on the first level, and one above the first of them
    let mut layer = Layer { name: "IfcSpace".into(), ..Layer::default() };
    for (id, at, name, level) in [(1u64, [0.0, 0.0, 0.0], "Hall", "Level 1"), (2, [2.0, 0.0, 0.0], "Kitchen", "Level 1"), (3, [0.0, 0.0, 3.0], "Bedroom", "Level 2")] {
        let (positions, indices) = cube(at);
        let (base, first) = ((layer.positions.len() / 3) as u32, layer.indices.len() as u32);
        layer.positions.extend(positions);
        layer.indices.extend(indices.iter().map(|i| i + base));
        layer.elements.push((id, first, 36));
        // (the kitchen is in no zone)
        let mut said = serde_json::json!({"Name": name, "class": "IfcSpace", "level": level, crate::export::ifcx::DERIVED: "space"});
        if name != "Kitchen" {
            said["Zone"] = "Flat 1".into();
        }
        layer.props.push((id, said.to_string()));
    }
    let (positions, normals, indices) = flat_shaded(&layer.positions, &layer.indices);
    let layer = Layer { positions, normals, indices, ..layer };
    let mut model = Model::new(PathBuf::from("rooms.ifcx"), "IFCX", vec![layer]);
    model.project.levels = vec![("Level 1".into(), 0.0), ("Level 2".into(), 3.0)];
    let mut document = Document::from_model(&model);
    let levels: Vec<String> = document.levels().iter().map(|l| l.path.clone()).collect();
    let plans: Vec<String> = levels.iter().map(|level| document.add_plan(level).unwrap()).collect();
    // (the last one stands in no room: it is left out)
    for (plan, at, said) in [(0, [2.4, 0.6], "Kitchen 1"), (1, [0.5, 0.5], "Bedroom 1"), (0, [0.5, 0.5], "Hall 1"), (0, [9.0, 9.0], "Nowhere")] {
        assert!(document.add_room_label(&plans[plan], at, crate::document::LabelType::ROOM));
        document.view_labels_mut(&plans[plan]).unwrap().last_mut().unwrap().last = said.into();
    }
    for schema in [Schema::Ifc4, Schema::Ifc4x3] {
        let mut out = Vec::new();
        write_schema(&model, &document, "rooms.ifc", schema, &mut out).unwrap();
        let s = String::from_utf8(out).unwrap();
        for room in ["Hall", "Kitchen", "Bedroom"] {
            let space = labelled_by(&s, &format!("{room} 1")).unwrap_or_else(|| panic!("{room} is labelled"));
            assert!(space.contains("=IFCSPACE(") && space.contains(&format!(",'{room}',")), "{space}");
        }
        assert_eq!(s.matches("=IFCANNOTATION(").count(), 3);
        // the rooms of a zone, on two levels, are assigned to one IfcZone
        let zones: Vec<&str> = s.lines().filter(|l| l.contains("=IFCZONE(")).collect();
        assert_eq!(zones.len(), 1, "{zones:?}");
        assert!(zones[0].ends_with(",$,'Flat 1',$,$,$);"), "{}", zones[0]);
        let to = format!(",$,{});", zones[0].split('=').next().unwrap());
        let members = s.lines().find(|l| l.contains("=IFCRELASSIGNSTOGROUP(") && l.ends_with(&to)).unwrap();
        assert_eq!(members.matches('#').count(), 4, "itself, two rooms and the zone: {members}");
    }
}

#[test]
fn a_label_finds_its_modelled_element_among_the_models_of_other_files() {
    use bim_core::element::{PlanarDef, PlanarForm};
    let wall = PlanarDef { form: PlanarForm::Wall { start: glam::DVec2::new(0.0, 0.5), end: glam::DVec2::new(1.0, 0.5), base: 0.0, height: 1.0 }, thickness: 1.0, openings: Vec::new(), build_up: None };
    let mut element = bim_core::Element::in_project(&Default::default(), "Modelled wall", None, bim_core::Shape::Planar(wall));
    // the id another file has too, and one that only the other file has
    element.id = bim_core::ElementId(101);
    let (positions, indices) = cube([0.0, 0.0, 0.0]);
    let (positions, normals, indices) = flat_shaded(&positions, &indices);
    let props = serde_json::json!({"Name": "Modelled wall", "class": "IfcWall", crate::export::ifcx::DEFINITION: serde_json::to_string(&[element]).unwrap()}).to_string();
    let own = Model::new(PathBuf::from("own.ifcx"), "IFCX", vec![Layer { name: "IfcWall".into(), positions, normals, indices, elements: vec![(101, 0, 36)], props: vec![(101, props)], ..Layer::default() }]);
    let model = Model::combine(&[std::sync::Arc::new(revit_model()), std::sync::Arc::new(own)]);
    let mut document = Document::from_model(&model);
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    for (id, said) in [(101, "of the wall"), (102, "of a wall that is gone")] {
        assert!(document.add_label(&plan, id, "Profile"));
        document.view_labels_mut(&plan).unwrap().last_mut().unwrap().last = said.into();
    }
    let mut out = Vec::new();
    write(&model, &document, "both.ifc", &mut out).unwrap();
    let s = String::from_utf8(out).unwrap();
    let of = labelled_by(&s, "of the wall").expect("it is labelled");
    assert!(of.contains("'Modelled wall'"), "{of}");
    assert_eq!(labelled_by(&s, "of a wall that is gone"), None, "not the element of the other file with that number");
}

#[test]
fn levels_added_to_the_document_become_storeys_in_order() {
    let model = revit_model();
    let mut document = Document::from_model(&model);
    document.add_level("Roof", 6.0).unwrap();
    document.add_level("Foundation", -1.5).unwrap();
    let mut out = Vec::new();
    write(&model, &document, "test.ifc", &mut out).unwrap();
    let s = String::from_utf8(out).unwrap();
    let storeys: Vec<&str> = s.lines().filter(|l| l.contains("=IFCBUILDINGSTOREY(")).collect();
    assert_eq!(storeys.len(), 4, "{storeys:?}");
    for (line, (name, elevation)) in storeys.iter().zip([("Foundation", -1.5), ("Level 1", 0.0), ("Level 2", 3.0), ("Roof", 6.0)]) {
        let written = line.rsplit(".ELEMENT.,").next().and_then(|v| v.strip_suffix(");")).and_then(|v| v.parse::<f64>().ok());
        assert!(line.contains(&format!(",'{name}',")) && written == Some(elevation), "{line}");
    }
}

#[test]
fn the_site_holds_the_reference_height_against_nap_and_it_is_read_back() {
    let model = revit_model();
    let mut document = Document::from_model(&model);
    let site = |document: &Document| {
        let mut out = Vec::new();
        write(&model, document, "test.ifc", &mut out).unwrap();
        let s = String::from_utf8(out).unwrap();
        (s.lines().find(|l| l.contains("=IFCSITE(")).unwrap().to_string(), s)
    };
    assert!(site(&document).0.ends_with(".ELEMENT.,$,$,$,$,$);"), "no reference height: none written");
    // peil 0 lies 1.25 m above NAP
    document.set_reference_height(Some(1.25)).unwrap();
    let (line, text) = site(&document);
    assert!(line.ends_with(".ELEMENT.,$,$,1.25,$,$);"), "{line}");
    let opened = crate::loaders::load_with(&crate::loaders::Source::Bytes { name: "test.ifc".into(), data: std::sync::Arc::new(text.into_bytes()) }, &crate::loaders::Progress::default()).expect("IFC");
    assert_eq!(opened.project.info.iter().find(|(k, _)| k == crate::document::SITE_REFERENCE_KEY).map(|(_, v)| v.as_str()), Some("1.250"));
    assert_eq!(Document::from_model(&opened).reference_height(), Some(1.25));
    // below NAP
    document.set_reference_height(Some(-0.4)).unwrap();
    assert!(site(&document).0.ends_with(".ELEMENT.,$,$,-0.4,$,$);"), "{}", site(&document).0);
}

#[test]
fn revit_walls_become_ifc_walls_on_their_storeys() {
    let s = ifc(&revit_model());
    assert_eq!(s.matches("=IFCWALL(").count(), 2);
    assert_eq!(s.matches("=IFCBUILDINGSTOREY(").count(), 2);
    assert!(s.contains("'Basic Wall:Ext 300',$,'Ext 300',#") && s.contains(",'101',.NOTDEFINED.)"));
    // the second wall stands on level 2 (z = 3): placed relative to it at z 0
    assert_eq!(s.matches("=IFCRELCONTAINEDINSPATIALSTRUCTURE(").count(), 2);
    assert!(s.contains("IFCCARTESIANPOINT((3.,0.,0.))"));
    // closed cubes, 12 triangles of 8 welded points each
    assert_eq!(s.matches(",.T.,((").count(), 2);
    // one material set for the first wall, one material for the second
    assert!(s.contains("IFCMATERIALCONSTITUENTSET('Brick, Concrete'"));
    assert_eq!(s.matches("=IFCMATERIAL(").count(), 3);
    assert!(s.contains("IFCPROJECT(") && s.contains("'Caf\\X2\\00E9\\X0\\ ''t Hoekje'"));
    assert!(s.contains("IFCPRESENTATIONLAYERASSIGNMENT('Walls'"));
}

#[test]
fn nl_sfb_codes_are_classification_references() {
    let mut model = revit_model();
    let coded = |id: u64, code: &str| (id, format!(r#"{{"id":"{id}","category":"Walls","type":"W","NL-SfB":"{code}"}}"#));
    model.props = [coded(101, "21.22"), coded(102, "21.22")].into_iter().collect();
    let s = ifc(&model);
    // the classification once, a reference for the code, both walls under it
    assert_eq!((s.matches("=IFCCLASSIFICATION(").count(), s.matches("=IFCCLASSIFICATIONREFERENCE(").count(), s.matches("=IFCRELASSOCIATESCLASSIFICATION(").count()), (1, 1, 1));
    assert!(s.contains("IFCCLASSIFICATIONREFERENCE('https://identifier.buildingsmart.org/uri/nlsfb/nlsfb2005/2.2/class/21.22','21.22','external walls',#"), "{}", s.lines().find(|l| l.contains("CLASSIFICATIONREFERENCE")).unwrap_or_default());
    // (not as a property too)
    assert!(!s.contains("IFCPROPERTYSINGLEVALUE('NL-SfB'"));
    let relation = s.lines().find(|l| l.contains("=IFCRELASSOCIATESCLASSIFICATION(")).unwrap();
    assert_eq!(relation.matches('#').count(), 4, "the relation, two walls and the reference: {relation}");
    // without codes no classification is written; what is no code is left out
    assert!(!ifc(&revit_model()).contains("IFCCLASSIFICATION"));
    model.props = [coded(101, "wand")].into_iter().collect();
    assert!(!ifc(&model).contains("IFCCLASSIFICATION"));
}

#[test]
fn archicad_elements_keep_their_class() {
    let (positions, indices) = cube([0.0, 0.0, 0.0]);
    let layer = Layer {
        name: "Walls".into(),
        positions,
        indices: [indices.clone(), indices.clone(), indices.clone(), indices.clone(), indices.clone(), indices].concat(),
        elements: vec![(1, 0, 36), (2, 36, 36), (3, 72, 36), (4, 108, 36), (5, 144, 36), (6, 180, 36)],
        props: vec![
            (1, r#"{"Name":"W-001","category":"Wall","level":"Ground Floor"}"#.into()),
            (2, r#"{"Name":"Slab","category":"Slab","level":"Ground Floor"}"#.into()),
            (3, r#"{"Name":"CRE - 001","category":"Column","level":"Ground Floor"}"#.into()),
            (4, r#"{"Name":"BMR - 001","category":"Beam","level":"Ground Floor"}"#.into()),
            (5, r#"{"Name":"RT - 002","category":"Roof","level":"Ground Floor"}"#.into()),
            (6, r#"{"Name":"Sofa Layout 26.gsm","category":"Object","level":"Ground Floor"}"#.into()),
        ],
        ..Layer::default()
    };
    let mut m = Model::new(PathBuf::from("house.pln"), "Archicad", vec![layer]);
    m.project.levels = vec![("Ground Floor".into(), 0.0)];
    let s = ifc(&m);
    assert_eq!(s.matches("=IFCWALL(").count(), 1);
    assert!(s.contains("'W-001'") && s.contains(".FLOOR.)"));
    assert_eq!(s.matches("=IFCSLAB(").count(), 2);
    assert!(s.contains("'RT - 002'") && s.contains(".ROOF.)"));
    assert_eq!(s.matches("=IFCCOLUMN(").count(), 1);
    assert_eq!(s.matches("=IFCBEAM(").count(), 1);
    assert!(s.contains("'CRE - 001'") && s.contains(".COLUMN.)") && s.contains(".BEAM.)"));
    // a library object is a box of any kind (furniture, kitchen, text, plant): a proxy
    assert_eq!(s.matches("=IFCBUILDINGELEMENTPROXY(").count(), 1);
    assert!(s.contains("'Sofa Layout 26.gsm'"));
}

#[test]
fn archicad_meshes_are_terrain_and_zones_spaces_of_their_storey() {
    let (positions, indices) = cube([0.0, 0.0, 0.0]);
    let layer = |name: &str, id: u64, props: &str| Layer {
        name: name.into(),
        positions: positions.clone(),
        indices: indices.clone(),
        elements: vec![(id, 0, 36)],
        props: vec![(id, props.into())],
        ..Layer::default()
    };
    let mut m = Model::new(
        PathBuf::from("house.pln"),
        "Archicad",
        vec![
            layer("Terrain", 1, r#"{"Name":"Ter 0.00","category":"Mesh","level":"Ground Floor"}"#),
            layer("Zones", 2, r#"{"Name":"01 Living Room","category":"Zone","level":"Ground Floor"}"#),
        ],
    );
    m.project.levels = vec![("Ground Floor".into(), 0.0)];
    let s = ifc(&m);
    assert!(s.contains("=IFCGEOGRAPHICELEMENT(") && s.contains(".TERRAIN.)"));
    let space = s.lines().find(|l| l.contains("=IFCSPACE(")).expect("a space");
    assert!(space.contains("'01 Living Room'") && space.ends_with(",.ELEMENT.,.SPACE.,$);"), "{space}");
    // the space is aggregated by the storey, and not in its containment
    let id = space.split('=').next().unwrap();
    let storey = s.lines().find(|l| l.contains("=IFCBUILDINGSTOREY(")).unwrap().split('=').next().unwrap();
    assert!(s.lines().any(|l| l.contains("=IFCRELAGGREGATES(") && l.contains(&format!(",{storey},({id})"))), "{s}");
    assert!(!s.lines().any(|l| l.contains("=IFCRELCONTAINEDINSPATIALSTRUCTURE(") && l.contains(&format!("{id})")) || l.contains(&format!("{id},"))));
}

#[test]
fn archicad_openings_stay_out_of_the_export() {
    let (positions, indices) = cube([0.0, 0.0, 0.0]);
    let wall = Layer {
        name: "Walls".into(),
        positions: positions.clone(),
        indices: indices.clone(),
        elements: vec![(1, 0, 36)],
        props: vec![(1, r#"{"Name":"SW - 002","category":"Wall"}"#.into())],
        ..Layer::default()
    };
    let opening = Layer {
        name: "Openings".into(),
        positions,
        indices,
        elements: vec![(2, 0, 36)],
        props: vec![(2, r#"{"Name":"DOO - 001","category":"Opening","Type":"Door"}"#.into())],
        hidden: true,
        ..Layer::default()
    };
    let s = ifc(&Model::new(PathBuf::from("house.pln"), "Archicad", vec![wall, opening]));
    assert_eq!(s.matches("=IFCWALL(").count(), 1);
    assert!(!s.contains("DOO - 001") && !s.contains("IFCBUILDINGELEMENTPROXY(") && !s.contains("IFCOPENINGELEMENT("));
}

#[test]
fn global_ids_are_stable_and_unique() {
    let a = ifc(&revit_model());
    let b = ifc(&revit_model());
    let strip = |s: &str| s.lines().filter(|l| !l.starts_with("FILE_NAME")).collect::<Vec<_>>().join("\n");
    assert_eq!(strip(&a), strip(&b));
    let g = Guids { seed: "x.ifc".into(), given: Default::default() };
    let all: std::collections::HashSet<String> = (0..10_000).map(|i| g.get(&format!("element/{i}"))).collect();
    assert_eq!(all.len(), 10_000);
    assert!(all.iter().all(|s| s.len() == 22 && matches!(s.as_bytes()[0], b'0'..=b'3')));
}

#[test]
fn layers_without_elements_are_one_proxy_each() {
    let (p, i) = cube([0.0, 0.0, 0.0]);
    let layer = Layer { name: "Body (part 1/2)".into(), color: [1.0, 0.0, 0.0], positions: p, indices: i, ..Layer::default() };
    let m = Model::new(PathBuf::from("cube.stl"), "STL", vec![layer]);
    let s = ifc(&m);
    assert_eq!(s.matches("=IFCBUILDINGELEMENTPROXY(").count(), 1);
    assert!(s.contains("'Body'") && s.contains("IFCCOLOURRGB($,1.,0.,0.)"));
    assert!(s.contains("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)"));
}

#[test]
fn large_unitless_models_are_millimetres() {
    let (p, i) = cube([0.0, 0.0, 0.0]);
    let p = p.iter().map(|v| v * 2000.0).collect();
    let m = Model::new(PathBuf::from("part.stl"), "STL", vec![Layer { name: "part".into(), positions: p, indices: i, ..Layer::default() }]);
    assert!(ifc(&m).contains("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)"));
}

#[test]
fn degenerate_triangles_are_dropped() {
    let mut s = FaceSet::default();
    s.triangle([[0, 0, 0], [1, 0, 0], [2, 0, 0]]);
    s.triangle([[0, 0, 0], [0, 0, 0], [0, 1, 0]]);
    s.triangle([[0, 0, 0], [1, 0, 0], [0, 1, 0]]);
    assert_eq!(s.triangles.len(), 1);
    assert!(!s.closed());
}

#[test]
fn step_values() {
    assert_eq!(fixed(0, 5), "0.");
    assert_eq!(fixed(1250, 2), "12.5");
    assert_eq!(fixed(-5, 5), "-0.00005");
    assert_eq!(fixed(-300_000, 5), "-3.");
    assert_eq!(real(0.5), "0.5");
    assert_eq!(text("a'b\\c"), "'a''b\\\\c'");
    assert_eq!(text("m²"), "'m\\X2\\00B2\\X0\\'");
    assert_eq!(compress_guid(0), "0000000000000000000000");
    assert_eq!(compress_guid(u128::MAX), "3$$$$$$$$$$$$$$$$$$$$$");
    assert_eq!(base_layer_name("Walls (part 2/3)"), "Walls");
    assert_eq!(timestamp().len(), 19);
}

/// A STEP file in millimetres as another program writes one: two storeys of the same name, on
/// the ground floor a wall of a type with a window in it, on the first floor a washbasin that only
/// its type says is one, and a space with a material.
const HOUSE: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');
FILE_NAME('house.ifc','2026-01-01T00:00:00',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#2=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
#3=IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.);
#4=IFCUNITASSIGNMENT((#1,#2,#3));
#5=IFCCARTESIANPOINT((0.,0.,0.));
#6=IFCAXIS2PLACEMENT3D(#5,$,$);
#7=IFCDIRECTION((-0.5,0.8660254));
#8=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#6,#7);
#9=IFCPROJECT('0Project00000000000001',$,'House',$,$,$,$,(#8),#4);
#10=IFCLOCALPLACEMENT($,#6);
#11=IFCSITE('0Site00000000000000001',$,'Plot 7',$,$,#10,$,$,.ELEMENT.,(52,9,18,61200),(5,23,13,941600),$,$,$);
#12=IFCBUILDING('0Building0000000000001',$,'House A',$,$,#10,$,$,.ELEMENT.,$,$,$);
#13=IFCBUILDINGSTOREY('0Storey000000000000001',$,'Floor',$,$,#10,$,$,.ELEMENT.,0.);
#14=IFCCARTESIANPOINT((0.,0.,3000.));
#15=IFCAXIS2PLACEMENT3D(#14,$,$);
#16=IFCLOCALPLACEMENT(#10,#15);
#17=IFCBUILDINGSTOREY('0Storey000000000000002',$,'Floor',$,$,#16,$,$,.ELEMENT.,3000.);
#18=IFCRELAGGREGATES('0Agg000000000000000001',$,$,$,#9,(#11));
#19=IFCRELAGGREGATES('0Agg000000000000000002',$,$,$,#11,(#12));
#20=IFCRELAGGREGATES('0Agg000000000000000003',$,$,$,#12,(#13,#17));
#21=IFCDIRECTION((0.,0.,1.));
#30=IFCCARTESIANPOINT((2000.,150.));
#31=IFCAXIS2PLACEMENT2D(#30,$);
#32=IFCRECTANGLEPROFILEDEF(.AREA.,$,#31,4000.,300.);
#33=IFCEXTRUDEDAREASOLID(#32,#6,#21,2800.);
#34=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#33));
#35=IFCPRODUCTDEFINITIONSHAPE($,$,(#34));
#36=IFCWALLSTANDARDCASE('0Wall00000000000000001',$,'Wall 1','the front','Outer 300',#10,#35,'W-01',$);
#40=IFCCARTESIANPOINT((1500.,-100.,900.));
#41=IFCAXIS2PLACEMENT3D(#40,$,$);
#42=IFCLOCALPLACEMENT(#10,#41);
#43=IFCCARTESIANPOINT((500.,250.));
#44=IFCAXIS2PLACEMENT2D(#43,$);
#45=IFCRECTANGLEPROFILEDEF(.AREA.,$,#44,1000.,500.);
#46=IFCEXTRUDEDAREASOLID(#45,#6,#21,1400.);
#47=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#46));
#48=IFCPRODUCTDEFINITIONSHAPE($,$,(#47));
#49=IFCOPENINGELEMENT('0Opening00000000000001',$,'Hole',$,$,#42,#48,$,.OPENING.);
#50=IFCRECTANGLEPROFILEDEF(.AREA.,$,#44,1000.,100.);
#51=IFCEXTRUDEDAREASOLID(#50,#6,#21,1400.);
#52=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#51));
#53=IFCPRODUCTDEFINITIONSHAPE($,$,(#52));
#54=IFCWINDOW('0Window000000000000001',$,'Window 1',$,$,#42,#53,$,1400.,1000.,.SKYLIGHT.,.NOTDEFINED.,$);
#55=IFCRELVOIDSELEMENT('0Voids0000000000000001',$,$,$,#36,#49);
#56=IFCRELFILLSELEMENT('0Fills0000000000000001',$,$,$,#49,#54);
#60=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#51));
#61=IFCPRODUCTDEFINITIONSHAPE($,$,(#60));
#62=IFCFLOWTERMINAL('0Basin0000000000000001',$,'Basin',$,$,#16,#61,'WT1');
#63=IFCSANITARYTERMINALTYPE('0BasinType000000000001',$,'Basin 60',$,$,$,$,$,$,.WASHHANDBASIN.);
#64=IFCRELDEFINESBYTYPE('0Typed0000000000000001',$,$,$,(#62),#63);
#65=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#33));
#66=IFCPRODUCTDEFINITIONSHAPE($,$,(#65));
#67=IFCSPACE('0Space0000000000000001',$,'0.01',$,$,#10,#66,'Hall',.ELEMENT.,.INTERNAL.,$);
#68=IFCRELAGGREGATES('0Agg000000000000000004',$,$,$,#13,(#67));
#69=IFCRELCONTAINEDINSPATIALSTRUCTURE('0In0000000000000000001',$,$,$,(#36,#54),#13);
#70=IFCRELCONTAINEDINSPATIALSTRUCTURE('0In0000000000000000002',$,$,$,(#62),#17);
#80=IFCMATERIAL('Brick',$,$);
#81=IFCMATERIAL('Wool',$,$);
#82=IFCMATERIALLAYER(#80,100.,$,$,$,$,$);
#83=IFCMATERIALLAYER(#81,200.,$,$,$,$,$);
#84=IFCMATERIALLAYERSET((#82,#83),'Outer 300',$);
#85=IFCWALLTYPE('0WallType0000000000001',$,'Outer 300',$,$,(#90),$,$,$,.STANDARD.);
#86=IFCRELDEFINESBYTYPE('0Typed0000000000000002',$,$,$,(#36),#85);
#87=IFCRELASSOCIATESMATERIAL('0Made00000000000000001',$,$,$,(#85),#84);
#88=IFCRELASSOCIATESMATERIAL('0Made00000000000000002',$,$,$,(#67),#80);
#89=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$);
#90=IFCPROPERTYSET('0Set000000000000000001',$,'Pset_WallCommon',$,(#89));
#91=IFCPROPERTYSINGLEVALUE('Depth',$,IFCPOSITIVELENGTHMEASURE(40.),$);
#92=IFCPROPERTYSINGLEVALUE('Count',$,IFCINTEGER(3),$);
#93=IFCPROPERTYSET('0Set000000000000000002',$,'Maker',$,(#91,#92));
#94=IFCRELDEFINESBYPROPERTIES('0Has000000000000000001',$,$,$,(#36,#54),#93);
#95=IFCQUANTITYLENGTH('Length',$,$,4000.,$);
#96=IFCQUANTITYVOLUME('NetVolume',$,$,2.94,$);
#97=IFCELEMENTQUANTITY('0Set000000000000000003',$,'Qto_WallBaseQuantities',$,$,(#95,#96));
#98=IFCRELDEFINESBYPROPERTIES('0Has000000000000000002',$,$,$,(#36),#97);
ENDSEC;
END-ISO-10303-21;
";

fn read_back(text: &str) -> Model {
    let source = crate::loaders::Source::Bytes { name: "read.ifc".into(), data: std::sync::Arc::new(text.as_bytes().to_vec()) };
    crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("a file that can be read")
}

/// The line of the entity of `class` in a file, when it has one of it.
fn only<'a>(text: &'a str, class: &str) -> &'a str {
    let all: Vec<&str> = text.lines().filter(|l| l.contains(&format!("={class}("))).collect();
    assert_eq!(all.len(), 1, "{class}: {all:?}");
    all[0]
}

fn number(line: &str) -> &str {
    line.split('=').next().unwrap()
}

/// Every reference in the file is to an entity of it, and no GlobalId stands in it twice.
fn sound(text: &str) {
    let numbers: HashSet<&str> = text.lines().filter(|l| l.starts_with('#')).map(number).collect();
    let mut given = HashSet::new();
    for line in text.lines().filter(|l| l.starts_with('#')) {
        let (_, said) = line.split_once('=').unwrap();
        let mut quoted = false;
        for (at, c) in said.char_indices() {
            if c == '\'' {
                quoted = !quoted;
            } else if c == '#' && !quoted {
                let digits = said[at + 1..].find(|c: char| !c.is_ascii_digit()).map_or(said.len(), |n| at + 1 + n);
                assert!(numbers.contains(&said[at..digits]), "{line}");
            }
        }
        let first = said.split_once("('").map(|(_, rest)| rest.split('\'').next().unwrap_or_default()).unwrap_or_default();
        if first.len() == 22 && said.contains("',$,") && !said.starts_with("IFCMATERIAL") {
            assert!(given.insert(first), "twice: {line}");
        }
    }
}

#[test]
fn an_ifc_file_that_was_read_is_written_as_what_it_was() {
    let model = read_back(HOUSE);
    let s = ifc(&model);
    sound(&s);
    // its project, site, building and storeys, by their own ids and names
    assert!(only(&s, "IFCSITE").contains(",.ELEMENT.,(52,9,18,61200),(5,23,13,941600),$,"), "{}", only(&s, "IFCSITE"));
    assert!(!s.contains("Site latitude"), "not as a property besides");
    for own in ["IFCPROJECT('0Project00000000000001',$,'House'", "IFCSITE('0Site00000000000000001',$,'Plot 7'", "IFCBUILDING('0Building0000000000001',$,'House A'", "IFCBUILDINGSTOREY('0Storey000000000000001',$,'Floor'", "IFCBUILDINGSTOREY('0Storey000000000000002',$,'Floor'"] {
        assert!(s.contains(own), "{own}");
    }
    // each element its class, id, name, description, object type, tag and kind; what only a
    // type says of an element is what it is
    let wall = only(&s, "IFCWALL");
    assert!(wall.contains("('0Wall00000000000000001',$,'Wall 1','the front','Outer 300',#") && wall.ends_with(",'W-01',.STANDARD.);"), "{wall}");
    let window = only(&s, "IFCWINDOW");
    assert!(window.contains("('0Window000000000000001',$,'Window 1',") && window.ends_with(",$,1.4,1.,.SKYLIGHT.,.NOTDEFINED.,$);"), "{window}");
    let basin = only(&s, "IFCSANITARYTERMINAL");
    assert!(basin.contains("'0Basin0000000000000001'") && basin.ends_with(",'WT1',.WASHHANDBASIN.);"), "{basin}");
    let space = only(&s, "IFCSPACE");
    assert!(space.contains("'0.01'") && space.ends_with(",'Hall',.ELEMENT.,.INTERNAL.,$);"), "{space}");
    assert!(!s.contains("IFCBUILDINGELEMENTPROXY("));
    // the hole is an opening of the wall that the window fills, and stands on no storey itself
    let opening = only(&s, "IFCOPENINGELEMENT");
    assert!(opening.contains("('0Opening00000000000001',$,'Hole',") && opening.ends_with(",$,.OPENING.);"), "{opening}");
    assert!(only(&s, "IFCRELVOIDSELEMENT").ends_with(&format!(",{},{});", number(wall), number(opening))));
    assert!(only(&s, "IFCRELFILLSELEMENT").ends_with(&format!(",{},{});", number(opening), number(window))));
    // each on its own storey, though both have one name
    let on = |storey: &str| {
        let storey = number(s.lines().find(|l| l.contains(storey)).unwrap());
        s.lines().find(|l| l.contains("=IFCRELCONTAINEDINSPATIALSTRUCTURE(") && l.ends_with(&format!(",{storey});"))).unwrap_or_default().to_string()
    };
    assert!(on("'0Storey000000000000001'").contains(&format!("({},{})", number(wall), number(window))), "{}", on("'0Storey000000000000001'"));
    assert!(on("'0Storey000000000000002'").contains(&format!("({})", number(basin))));
    // the types with their sets and layers; the layers of the wall are told once
    let ty = only(&s, "IFCWALLTYPE");
    assert!(ty.contains(",$,'Outer 300',$,$,(#") && ty.ends_with(",$,$,$,.STANDARD.);"), "{ty}");
    assert!(only(&s, "IFCSANITARYTERMINALTYPE").contains("'Basin 60'"));
    assert!(s.lines().any(|l| l.contains("=IFCRELDEFINESBYTYPE(") && l.ends_with(&format!(",({}),{});", number(wall), number(ty)))));
    only(&s, "IFCMATERIALLAYERSET");
    assert_eq!(s.matches("=IFCMATERIALLAYER(").count(), 2);
    // a space is made of nothing
    assert!(!s.lines().any(|l| l.contains("=IFCRELASSOCIATESMATERIAL(") && l.contains(number(space))));
    // one set of two elements stays one set; each value of its own kind, in metres
    assert_eq!(s.matches(",'Maker',").count(), 1);
    assert!(s.contains("IFCPROPERTYSINGLEVALUE('Depth',$,IFCPOSITIVELENGTHMEASURE(0.04),$)") && s.contains("('Count',$,IFCINTEGER(3),$)") && s.contains("('IsExternal',$,IFCBOOLEAN(.T.),$)"));
    assert!(s.contains("IFCQUANTITYLENGTH('Length',$,$,4.,$)") && s.contains("IFCQUANTITYVOLUME('NetVolume',$,$,2.94,$)"));
    // nothing of what the program itself says of it, and the north where it was
    for own in ["'ExpressId'", "'IfcType'", "'GlobalId'", "'IFC world origin (metres)'", "'Host'"] {
        assert!(!s.contains(own), "{own}");
    }
    assert!(s.contains("IFCDIRECTION((-0.5,0.866025") || s.contains("IFCDIRECTION((-0.499999") || s.contains("IFCDIRECTION((-0.500000"), "{}", s.lines().find(|l| l.contains("IFCDIRECTION")).unwrap());

    // and read and written once more it says the same
    let again = ifc(&read_back(&s));
    let told = |s: &str| {
        let mut all: Vec<String> = s.lines().filter(|l| l.starts_with('#')).map(|l| {
            // (without the numbers of the entities)
            let mut out = String::new();
            let mut skip = false;
            for c in l.split_once('=').unwrap().1.chars() {
                skip = c == '#' || (skip && c.is_ascii_digit());
                if !skip {
                    out.push(c);
                }
            }
            out
        }).filter(|l| ["IFCWALL", "IFCWINDOW", "IFCSANITARY", "IFCSPACE", "IFCOPENING", "IFCBUILDING", "IFCPROPERTY", "IFCQUANTITY", "IFCMATERIAL", "IFCSITE"].iter().any(|k| l.starts_with(k))).collect();
        all.sort();
        all
    };
    // (the ids of the types and the sets follow from this program: they are left out)
    let plain = |s: &str| told(s).into_iter().map(|l| if l.contains("TYPE(") || l.starts_with("IFCPROPERTYSET(") { l.split_once(',').unwrap().1.to_string() } else { l }).collect::<Vec<_>>();
    assert_eq!(plain(&s), plain(&again));
}

/// The element with GlobalId `guid`.
fn of_guid(model: &Model, guid: &str) -> u64 {
    let own = |id: &u64| model.element_props(*id).iter().any(|(k, v)| k == "GlobalId" && v == guid);
    *model.props.keys().find(|id| own(id)).unwrap_or_else(|| panic!("no {guid}"))
}

#[test]
fn of_a_scene_of_two_files_each_element_is_written_with_what_its_own_file_says() {
    // two files with the same numbers for other records
    let other = HOUSE.replace("'0", "'1").replace("('Depth',$,IFCPOSITIVELENGTHMEASURE(40.)", "('Depth',$,IFCPOSITIVELENGTHMEASURE(55.)").replace("'Basin 60'", "'Basin 70'").replace("2.94", "3.5");
    let scene = Model::combine(&[HOUSE, &other].map(|text| std::sync::Arc::new(read_back(text))));
    let s = ifc(&scene);
    sound(&s);
    let back = read_back(&s);
    let facts = back.project.facts.as_ref().expect("the facts of the file");
    let said = |guid: &str, name: &str| facts.property(of_guid(&back, guid) as u32, name).unwrap_or_default();
    for (file, depth, volume, basin) in [("0", "0.04 m", "2.94", "Basin 60"), ("1", "0.055 m", "3.5", "Basin 70")] {
        let wall = format!("{file}Wall00000000000000001");
        assert_eq!((said(&wall, "Maker.Depth").as_str(), said(&wall, "Maker.Count").as_str()), (depth, "3"));
        assert_eq!((said(&wall, "Qto_WallBaseQuantities.NetVolume").as_str(), said(&wall, "Pset_WallCommon.IsExternal").as_str()), (volume, "true"));
        assert_eq!(said(&format!("{file}Window000000000000001"), "Maker.Depth"), depth);
        let basin_type = facts.type_of(of_guid(&back, &format!("{file}Basin0000000000000001")) as u32).expect("its type");
        assert_eq!(facts.property(basin_type, "Name").as_deref(), Some(basin));
        // and each hole is in the wall of its own file
        let hole = s.lines().find(|l| l.contains(&format!("=IFCOPENINGELEMENT('{file}Opening"))).expect("its hole");
        let host = s.lines().find(|l| l.contains(&format!("=IFCWALL('{wall}'"))).expect("its wall");
        assert!(s.lines().any(|l| l.contains("=IFCRELVOIDSELEMENT(") && l.ends_with(&format!(",{},{});", number(host), number(hole)))));
    }
    // a set two elements of one file share is there once for that file
    assert_eq!(s.matches(",'Maker',").count(), 2);
}

#[test]
fn a_file_kept_as_ifcx_still_says_its_classes_and_its_layers() {
    let classed = HOUSE.replace(
        "ENDSEC;\nEND-ISO",
        "#101=IFCCLASSIFICATION($,$,$,'NL-SfB',$,$,$);\n#102=IFCCLASSIFICATIONREFERENCE($,'21.11','Outer walls',#101,$,$);\n\
         #103=IFCRELASSOCIATESCLASSIFICATION('0Class0000000000000001',$,$,$,(#36),#102);\nENDSEC;\nEND-ISO",
    );
    const WALL: &str = "0Wall00000000000000001";
    let kept = |model: &Model| crate::export::ifcx::write_value(model, &Document::from_model(model), "house.ifcx", false);
    let reopen = |file: &serde_json::Value| {
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: std::sync::Arc::new(file.to_string().into_bytes()) };
        crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("a project that can be read")
    };
    let classes = |model: &Model| model.project.facts.as_ref().unwrap().classes_of(of_guid(model, WALL) as u32);
    let layers = |model: &Model| {
        let all = model.project.facts.as_ref().unwrap().of(of_guid(model, WALL) as u32);
        let made: Vec<_> = all.into_iter().filter(|f| f.facet == crate::loaders::ifc_facts::Facet::Material).collect();
        assert_eq!(made.len(), 1, "{made:?}");
        (made[0].name.clone(), made[0].rows.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>())
    };
    let first = read_back(&classed);
    assert_eq!(classes(&first), [("NL-SfB".to_string(), "21.11 Outer walls".to_string())]);
    let mut file = kept(&first);
    for turn in ["first", "second"] {
        let nodes = file["data"].as_array().unwrap();
        let wall = &nodes.iter().find(|n| n["attributes"]["bsi::ifc::prop::GlobalId"] == WALL).expect("the wall")["attributes"];
        assert_eq!(wall["openaec::ifc4::element"], serde_json::json!({"globalId": WALL, "classifications": [{"system": "NL-SfB", "code": "21.11", "name": "Outer walls"}]}), "{turn}");
        let node = |path: &serde_json::Value| &nodes.iter().find(|n| n["path"] == *path).expect("the node it names")["attributes"];
        let set = &node(&wall["openaec::materialLayerSet"])["openaec::materialLayers"];
        let said: Vec<_> = set["layers"].as_array().unwrap().iter().map(|l| (node(&l["material"])["openaec::material"]["name"].as_str().unwrap(), l["thicknessM"].as_f64().unwrap())).collect();
        assert_eq!((set["name"].as_str(), said), (Some("Outer 300"), vec![("Brick", 0.1), ("Wool", 0.2)]), "{turn}");
        let read = reopen(&file);
        assert_eq!(classes(&read), classes(&first), "{turn}");
        assert_eq!(layers(&read), ("Outer 300".to_string(), vec!["Layer 1: Brick, 0.1 m".to_string(), "Layer 2: Wool, 0.2 m".to_string()]), "{turn}");
        assert!(!read.element_props(of_guid(&read, WALL)).iter().any(|(k, _)| k.contains("ifc4")), "not a property besides");
        file = kept(&read);
    }
}

#[test]
fn a_class_the_schema_does_not_have_is_a_proxy_that_names_it() {
    let props = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
    let who = |class: &str, more: &[(&str, &str)], x3: bool| {
        let mut said = props(&[("IfcType", class), ("Name", "X")]);
        said.extend(props(more));
        let who = read::identity(class, &said, &[], x3);
        (who.class, who.predefined, who.object_type)
    };
    // a course of a road is of IFC 4x3
    assert_eq!(who("IfcCourse", &[("PredefinedType", "PAVEMENT")], true).0, "IFCCOURSE");
    assert_eq!(who("IfcCourse", &[], false), ("IFCBUILDINGELEMENTPROXY", "NOTDEFINED", Some("IfcCourse".to_string())));
    // a kind of its own only with the name of it
    assert_eq!(who("IfcWall", &[("PredefinedType", "USERDEFINED")], false).1, "NOTDEFINED");
    assert_eq!(who("IfcWall", &[("PredefinedType", "USERDEFINED"), ("ObjectType", "Dike")], false).1, "USERDEFINED");
    // a class that only says it is a segment has no predefined type to give
    assert_eq!(who("IfcFlowSegment", &[], false), ("IFCFLOWSEGMENT", "", None));
    assert_eq!(who("IfcWallElementedCase", &[("PredefinedType", "partitioning")], false), ("IFCWALL", "PARTITIONING", None));
}

#[test]
fn every_class_with_attributes_of_its_own_is_written_with_all_of_them() {
    let sizes = Sizes::default();
    let count = |class: &str, x3: bool| after_tag(class, "NOTDEFINED", x3, &sizes, &real).matches(',').count();
    // as many as the schemas give the class after its tag
    for (class, of) in [("IFCDOOR", 5), ("IFCWINDOW", 5), ("IFCELEMENTASSEMBLY", 2), ("IFCMECHANICALFASTENER", 3), ("IFCPILE", 2), ("IFCREINFORCINGBAR", 6), ("IFCREINFORCINGMESH", 10), ("IFCSTAIRFLIGHT", 5), ("IFCTENDON", 9), ("IFCTENDONANCHOR", 2), ("IFCSPACE", 3), ("IFCWALL", 1), ("IFCFLOWSEGMENT", 0)] {
        assert_eq!((count(class, false), count(class, true)), (of, of), "{class}");
    }
    assert_eq!((count("IFCVIRTUALELEMENT", false), count("IFCVIRTUALELEMENT", true), count("IFCTENDONCONDUIT", true)), (0, 1, 2));
    // a bar and a door say how big they are
    let sizes = Sizes { overall: Some([2.1, 0.9]), bar: Some([0.012, 3.0]), grade: Some("B500B".into()), bolt: Some([0.02, 0.06]) };
    assert_eq!(after_tag("IFCDOOR", "DOOR", false, &sizes, &real), ",2.1,0.9,.DOOR.,.NOTDEFINED.,$");
    assert_eq!(after_tag("IFCREINFORCINGBAR", "MAIN", false, &sizes, &real), ",'B500B',0.012,0.000113,3.,.MAIN.,$");
    assert_eq!(after_tag("IFCMECHANICALFASTENER", "BOLT", false, &sizes, &real), ",0.02,0.06,.BOLT.");
}

#[test]
fn an_element_keeps_its_global_id_when_others_come_and_the_file_is_renamed() {
    let path = "7d6a2c9e-3f10-4b52-9a77-0c1d2e3f4a5b";
    let mut model = revit_model();
    model.project.authored_paths.insert(102, path.into());
    let id_of = |s: &str, name: &str| s.lines().find(|l| l.contains("=IFCWALL(") && l.contains(name)).unwrap().split('\'').nth(1).unwrap().to_string();
    let first = ifc(&model);
    let own = id_of(&first, "Int 100");
    assert_eq!(own, compress_guid(0x7d6a2c9e_3f10_4b52_9a77_0c1d2e3f4a5b));
    // under another file name, and with a storey added below
    model.project.levels.insert(0, ("Cellar".into(), -3.0));
    let mut out = Vec::new();
    write(&model, &Document::from_model(&model), "other.ifc", &mut out).unwrap();
    assert_eq!(id_of(&String::from_utf8(out).unwrap(), "Int 100"), own);
    // a storey keeps its id too, whatever comes below it
    let storey = |s: &str| s.lines().find(|l| l.contains("=IFCBUILDINGSTOREY(") && l.contains("'Level 2'")).unwrap().split('\'').nth(1).unwrap().to_string();
    let second = ifc(&model);
    assert_eq!(storey(&first), storey(&second));
    sound(&second);
    // asked for twice, an id is another: none stands twice in a file
    let ids = Guids { seed: "x".into(), given: Default::default() };
    assert_ne!(ids.get("a"), ids.get("a"));
    assert_eq!((ids.own(&own), ids.own(&own)), (Some(own), None));
}

#[test]
fn a_model_brought_near_the_origin_goes_back_where_it_was() {
    let mut model = revit_model();
    model.origins = vec![crate::model::Origin { anchor: Some(glam::DVec3::new(155_000.5, 463_000.25, 2.0)), shift: glam::DVec3::ZERO }];
    let s = ifc(&model);
    let point = number(s.lines().find(|l| l.contains("=IFCCARTESIANPOINT((155000.5,463000.25,2.))")).expect("the site's place")).to_string();
    let axes = number(s.lines().find(|l| l.contains(&format!("=IFCAXIS2PLACEMENT3D({point},"))).unwrap()).to_string();
    let placement = number(s.lines().find(|l| l.contains(&format!("=IFCLOCALPLACEMENT($,{axes})"))).unwrap()).to_string();
    assert!(only(&s, "IFCSITE").contains(&format!(",{placement},")));
    // with a map conversion that says so, and turned to the map's north
    model.project.info.extend([("Georeference latitude, longitude".into(), "52.155017, -5.387206".into()), ("Georeference coordinate system".into(), "EPSG:28992".into()), ("Georeference eastings, northings (m)".into(), "0, 0".into()), ("Georeference rotation (degrees)".into(), "90".into())]);
    let s = ifc(&model);
    assert!(!s.contains("IFCCARTESIANPOINT((155000.5"));
    assert!(only(&s, "IFCSITE").contains(",.ELEMENT.,(52,9,18,61200),(-5,-23,-13,-941600),$,"), "{}", only(&s, "IFCSITE"));
    assert!(only(&s, "IFCMAPCONVERSION").ends_with(",-463000.25,155000.5,2.,0.,1.,$);"), "{}", only(&s, "IFCMAPCONVERSION"));
    let context = s.lines().find(|l| l.contains("=IFCGEOMETRICREPRESENTATIONCONTEXT(")).unwrap();
    let north = context.trim_end_matches(");").rsplit(',').next().unwrap();
    assert!(s.contains(&format!("\n{north}=IFCDIRECTION((1.,0.));")), "x runs north");
}

#[test]
fn a_steel_model_has_one_grid_a_level_and_a_skewed_one_is_not_called_rectangular() {
    let line = |name: &str, a: [f32; 2], b: [f32; 2]| crate::model::GridLine { name: name.into(), a: [a[0], a[1], 0.0], b: [b[0], b[1], 0.0], rise: 0.0, bare: [false; 2] };
    let mut model = tekla_model();
    model.project.grids = vec![line("1", [0.0, 0.0], [0.0, 5.0]), line("2", [4.0, 0.0], [4.0, 5.0]), line("A", [0.0, 0.0], [4.0, 0.0])];
    let s = ifc(&model);
    assert_eq!((s.matches("=IFCGRID(").count(), s.matches(".RECTANGULAR.").count()), (2, 2), "one on each of its two levels");
    sound(&s);
    model.project.grids[2].b = [4.0, 1.0, 0.0];
    assert_eq!(ifc(&model).matches(".IRREGULAR.").count(), 2);
    // another model has one, on its lowest storey
    let mut model = revit_model();
    model.project.grids = vec![line("1", [0.0, 0.0], [0.0, 5.0]), line("A", [0.0, 0.0], [4.0, 0.0])];
    assert_eq!(ifc(&model).matches("=IFCGRID(").count(), 1);
}

#[test]
fn family_types_are_types_of_their_class() {
    let s = ifc(&revit_model());
    assert_eq!(s.matches("=IFCWALLTYPE(").count(), 2);
    let ty = s.lines().find(|l| l.contains("=IFCWALLTYPE(") && l.contains("'Basic Wall:Ext 300'")).unwrap();
    let wall = s.lines().find(|l| l.contains("=IFCWALL(") && l.contains("'Basic Wall:Ext 300'")).unwrap();
    assert!(s.lines().any(|l| l.contains("=IFCRELDEFINESBYTYPE(") && l.ends_with(&format!("({}),{});", number(wall), number(ty)))));
    sound(&s);
    sound(&ifc4x3(&revit_model()));
}

#[test]
fn a_modelled_cable_carrier_says_whether_it_is_a_tray_a_ladder_or_a_conduit() {
    let of = |kind: &str| {
        let props: Vec<(String, String)> = [("class", "IfcCableCarrierSegment"), ("PredefinedType", kind)].map(|(k, v)| (k.to_string(), v.to_string())).to_vec();
        let who = identity("Model", &Key::Element(1), "", &props, None, &[], false);
        (who.class, who.predefined)
    };
    for kind in ["CABLETRAYSEGMENT", "CABLELADDERSEGMENT", "CONDUITSEGMENT"] {
        assert_eq!(of(kind), ("IFCCABLECARRIERSEGMENT", kind));
    }
    // no type of the library, or a word of another class
    assert_eq!([of("").1, of("ROOF").1], ["NOTDEFINED"; 2]);
}
