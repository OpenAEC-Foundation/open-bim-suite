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
    let given = props(&[("Name", "W1"), ("IsExternal", "True"), ("LoadBearing", "partly"), ("FireRating", "REI 60")]);
    let (common, own) = common_properties("IFCWALL", &given);
    assert_eq!(common, props(&[("IsExternal", "IFCBOOLEAN(.T.)"), ("FireRating", "IFCLABEL('REI 60')")]));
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
    let g = Guids { seed: "x.ifc".into() };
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

#[test]
fn a_modelled_cable_carrier_says_whether_it_is_a_tray_a_ladder_or_a_conduit() {
    let of = |kind: &str| {
        let props: Vec<(String, String)> = [("class", "IfcCableCarrierSegment"), ("PredefinedType", kind)].map(|(k, v)| (k.to_string(), v.to_string())).to_vec();
        let who = identity("Model", &Key::Element(1), "", &props, None);
        (who.class, who.predefined)
    };
    for kind in ["CABLETRAYSEGMENT", "CABLELADDERSEGMENT", "CONDUITSEGMENT"] {
        assert_eq!(of(kind), ("IFCCABLECARRIERSEGMENT", kind));
    }
    // no type of the library, or a word of another class
    assert_eq!([of("").1, of("ROOF").1], ["NOTDEFINED"; 2]);
}
