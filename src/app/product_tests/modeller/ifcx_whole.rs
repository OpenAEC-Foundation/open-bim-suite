//! Everything a modelled project holds goes into its IFCX file and comes back from it.

use super::modeller_lib::modelling;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::reinforcement::{BarArea, Cover, CoverFace, Extra, LineForm, Nets};
use bim_core::{BayPanel, ConnectionDef, ConnectionKind, Element, ElementId, GridDef, LinearDef, Opening, OwnGrid, PlanarDef, ProfileDef, Shape, SystemDef};
use glam::{DVec2, DVec3};
use serde_json::json;
use std::sync::Arc;
use suite_modeller::placement::PlaceMessage;
use suite_modeller::*;

fn wall(a: [f64; 2], b: [f64; 2], openings: Vec<Opening>) -> Shape {
    Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a.into(), end: b.into(), base: 0.0, height: 3.0 }, thickness: 0.2, openings, build_up: None })
}

fn linear(a: [f64; 3], b: [f64; 3], profile: ProfileDef) -> Shape {
    Shape::Linear(LinearDef { start: a.into(), end: b.into(), profile, roll: 0.0, role: Default::default() })
}

/// The kinds a command adds, beside each other from y = 40: a stair, a roof, a ceiling, an opening
/// in a wall, piles and a curtain wall with lines and panels of its own.
fn commanded(app: &mut App) {
    let level = app.document.levels()[0].name.clone();
    let above = app.document.levels()[1].name.clone();
    let field = |x: f64| json!([[x, 40.0], [x + 6.0, 40.0], [x + 6.0, 44.0], [x, 44.0]]);
    let commands = json!([
        { "id": "model.add", "as": "wall", "params": { "kind": "wall", "level": level, "at": [[0, 50], [6, 50]], "width": 0.2, "height": 3 } },
        { "id": "model.add", "params": { "kind": "opening", "in": "$wall.0", "at": [4], "width": 0.5, "height": 0.5, "sill": 1 } },
        { "id": "model.add", "params": { "kind": "stair", "level": level, "to_level": above, "at": [[1, 60], [5, 60]], "width": 1, "railing": true } },
        { "id": "model.add", "params": { "kind": "roof", "level": above, "at": field(0.0), "width": 0.2, "slope": 30 } },
        { "id": "model.add", "params": { "kind": "ceiling", "level": level, "at": field(10.0) } },
        { "id": "model.add", "params": { "kind": "pile", "level": level, "at": [[20, 40], [23, 40]] } },
        { "id": "model.add", "params": { "kind": "system", "level": level, "at": [[30, 40], [36, 40]], "height": 3 } },
    ]);
    app.run_model_commands(&commands, false).expect("one of each");
    let mut curtain = app.modeller.model.iter().find(|e| e.class() == "IfcCurtainWall").expect("the curtain wall").clone();
    let Shape::System(system) = &mut curtain.shape else { unreachable!() };
    system.grid = Some(OwnGrid { along: vec![1.5, 2.2, 4.5], up: vec![1.5], panels: vec![(0, 0, BayPanel::Solid), (2, 0, BayPanel::Door)], ..Default::default() });
    app.modeller.model.replace(curtain).unwrap();
}

/// A concrete floor with nets, a cover per side, an area and hairpins along an edge, and a concrete
/// beam with its usual bars, closer stirrups at an end and more bars.
fn reinforced(app: &mut App, level: &Option<String>) {
    let slab = PlanarForm::Slab { outline: [[0.0, 70.0], [6.0, 70.0], [6.0, 74.0], [0.0, 74.0]].map(DVec2::from).to_vec(), holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
    let floor = app.add_element("Concrete floor", level.clone(), Shape::Planar(PlanarDef { form: slab, thickness: 0.25, openings: Vec::new(), build_up: None })).unwrap();
    let beam = app.add_element("Concrete beam", level.clone(), linear([10.0, 70.0, 3.0], [16.0, 70.0, 3.0], ProfileDef::Rectangle { width: 0.3, height: 0.5 })).unwrap();
    let model = &mut app.modeller.model;
    let mut said = model.get(floor).unwrap().clone();
    said.nets = Some(Nets::default());
    said.cover = Some(Cover { top: 0.03, bottom: 0.035, side: 0.04, sides: vec![(1, 0.05)], classes: vec![(CoverFace::Top, "XC4".into())] });
    let corners = [[1.0, 1.0], [3.0, 1.0], [3.0, 2.0], [1.0, 2.0]].map(DVec2::from).to_vec();
    said.bar_areas = vec![BarArea { top: None, turn: 30.0, beyond: 0.4, ..BarArea::new("Column strip", corners) }];
    said.extras = vec![Extra::Line { a: DVec2::new(0.5, 0.0), b: DVec2::new(5.5, 0.0), diameter: 0.01, spacing: 0.15, length: 0.6, form: LineForm::Hairpin, sort: None }];
    model.replace(said).unwrap();
    let mut said = model.get(beam).unwrap().clone();
    said.reinforcement = Some(Default::default());
    said.extras = vec![
        Extra::Stirrups { from: 0.0, to: 1.0, diameter: 0.008, spacing: 0.1, sort: None },
        Extra::Bars { from: 1.0, to: 3.0, count: 2, diameter: 0.02, top: false, sort: None },
    ];
    model.replace(said).unwrap();
}

/// A project with an element of every kind and all that is kept beside the elements: the file
/// `openaec/check/check_tool.py` asks for as "a document with everything the tool can make" is
/// the one this gives.
fn everything() -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.document.add_level("Level 1", 3.1).unwrap();
    app.document.set_phases(vec!["Now".into(), "New".into()]);
    let level = Some(app.document.levels()[0].path.clone());
    let library = app.library.clone();
    let add = |app: &mut App, name: &str, shape: Shape| app.add_element(name, level.clone(), shape).unwrap_or_else(|e| panic!("{name}: {e:?}"));

    // walls that meet at a corner, one with a door and one of layers; a floor
    let door = Opening { along: 1.0, sill: 0.0, width: 0.93, height: 2.315, framing: None };
    let first = add(&mut app, "Wall", wall([0.0, 0.0], [6.0, 0.0], vec![door]));
    add(&mut app, "Wall", wall([6.0, 0.0], [6.0, 4.0], Vec::new()));
    let layers = library.buildups_of(bim_library::Role::Wall).next().and_then(|b| bim_core::BuildUpDef::from_library(&library, &b.id)).expect("a layered wall in the library");
    let Shape::Planar(plain) = wall([0.0, 8.0], [5.0, 8.0], Vec::new()) else { unreachable!() };
    add(&mut app, "Wall", Shape::Planar(plain.with_build_up(Some(layers))));
    let floor = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]].map(DVec2::from).to_vec(), holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None });
    add(&mut app, "Floor", floor);
    // steel with a connection between, a timber beam, and a system of the library
    let steel = |name: &str| ProfileDef::steel(name).unwrap_or_else(|| panic!("{name} is in the catalogue"));
    let column = add(&mut app, "Column", linear([10.0, 0.0, 0.0], [10.0, 0.0, 3.0], steel("HEA 200")));
    let beam = add(&mut app, "Beam", linear([10.0, 0.0, 2.4], [13.6, 0.0, 2.4], steel("IPE 200")));
    // (one comes by itself where a beam meets a column; else it is put there)
    if app.modeller.model.connections_of(column).next().is_none() {
        add(&mut app, "End plate", Shape::Connection(ConnectionDef::new(ConnectionKind::EndPlate(Default::default()), column, beam)));
    }
    add(&mut app, "Beam", linear([10.0, 5.0, 2.4], [13.6, 5.0, 2.4], ProfileDef::Rectangle { width: 0.07, height: 0.2 }));
    let frame = library.system_types_of(bim_library::SystemGroup::TimberFrame).next().expect("a timber frame in the library").id.clone();
    let generic = SystemDef { start: DVec2::new(20.0, 0.0), end: DVec2::new(23.6, 0.0), base: 0.0, height: 2.7, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    add(&mut app, "Frame", Shape::System(generic.typed_from(&library, &frame).expect("a frame of that type")));
    commanded(&mut app);
    reinforced(&mut app, &level);
    let extension = [add(&mut app, "Extension", wall([0.0, 80.0], [5.0, 80.0], Vec::new())), add(&mut app, "Rear wall", wall([0.0, 84.0], [5.0, 84.0], Vec::new()))];
    // services: two ducts that meet, and a lamp
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    app.place_message(PlaceMessage::Service(Some(bim_core::Service::SupplyAir)));
    app.place_service_runs(&json!({"runs": [{"start": [0, 20, 2.7], "end": [5, 20, 2.7], "width": 0.3}, {"start": [5, 20, 2.7], "end": [5, 20, 6.1], "width": 0.3}]})).unwrap();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_service_points(&json!({"class": "IfcLightFixture", "size": [0.6, 0.6, 0.015], "points": [{"at": [1, 20, 2.635]}]})).unwrap();
    app.select_tool();

    // what an element says besides its shape
    let model = &mut app.modeller.model;
    let mut said = model.get(first).unwrap().clone();
    said.facts = vec![("Supplier".into(), "Someone".into()), ("Cost".into(), "12.50".into())];
    said.mark = Some("W-01".into());
    said.grade = Some("C30/37".into());
    said.phase = bim_core::Phased { made: Some("Now".into()), gone: Some("New".into()) };
    model.replace(said).unwrap();
    // one the kernel makes nothing of: as high as nothing
    let mut flat = Element::in_project(&model.grid, "Wall of no height", None, wall([30.0, 0.0], [34.0, 0.0], Vec::new()));
    flat.id = ElementId(900);
    if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) = &mut flat.shape {
        *height = 0.0;
    }
    model.insert(flat);
    // and beside the elements: grid lines, one locked and one curved, a group, a numbering, a system
    for (name, x, locked, rise) in [("1", 0.0, false, 0.0), ("2", 6.0, true, 0.0), ("10", 12.0, false, 0.5)] {
        model.insert_grid(GridDef { name: name.into(), start: DVec2::new(x, -1.0), end: DVec2::new(x, 9.0), z_offsets: [0.0; 2], locked, rise, bare: [false, x > 0.0] }).unwrap();
    }
    model.insert_group(serde_json::from_value(json!({"id": 1, "name": "Steel", "members": [column, beam], "mark": "A1"})).unwrap());
    model.keep_numbering(serde_json::from_value(json!({"name": "Doors", "classes": ["IfcDoor"], "equal": true})).unwrap(), None);
    let (_, of) = app.modeller.systems.first().expect("the ducts are a system");
    model.keep_systems(vec![serde_json::from_value(json!({"service": "supply_air", "name": "Supply 1", "colour": [1, 2, 3], "of": of})).unwrap()]);
    app.modeller.rooms = vec![serde_json::from_value(json!({"level": level, "at": [2.0, 2.0], "name": "Kitchen"})).unwrap()];
    // a design option with a wall of its own that takes another away, in a variant not shown
    let option = app.modeller.options.add_option("Extension", Some("rear")).unwrap();
    app.modeller.options.assign(&extension[..1], Some(&option)).unwrap();
    app.modeller.options.set_removed(&option, &extension[1..], true).unwrap();
    app.modeller.options.add_variant("Large", &[option.as_str()]).unwrap();
    app.options_follow();
    // drawings: a plan with a dimension and a text and a section, both on a sheet
    let path = level.expect("the ground level");
    let plan = app.document.plans().iter().find(|p| p.level == path).map(|p| p.path.clone()).or_else(|| app.document.add_plan(&path)).unwrap();
    assert!(app.document.add_dimension(&plan, [0.0, 0.0], [6.0, 0.0]) && app.document.add_note(&plan, [1.0, 1.0], "To be checked"));
    let section = app.document.add_section("Section A", [-1.0, 2.0], [12.0, 2.0], 8.0).unwrap();
    let sheet = app.document.add_sheet("Plans");
    for view in [&plan, &section] {
        app.document.place_plan(&sheet, view).unwrap();
    }
    app.show_modelled();
    app
}

fn written(app: &App) -> Vec<u8> {
    crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "whole.ifcx").unwrap()
}

fn opened(bytes: Vec<u8>) -> App {
    let source = crate::loaders::Source::Bytes { name: "whole.ifcx".into(), data: Arc::new(bytes) };
    let read = crate::loaders::load_stack(&[source], &crate::loaders::Progress::default()).expect("the file opens");
    let mut app = modelling();
    let _ = app.update(Message::Loaded(Ok(Arc::new(read))));
    app
}

#[test]
fn every_kind_of_element_and_what_stands_beside_them_comes_back_from_the_file() {
    let app = everything();
    let was = &app.modeller.model;
    assert!(was.evaluate(ElementId(900)).map_or(true, |parts| parts.is_empty()), "an element that shows nothing is among them");
    let bytes = written(&app);
    let again = opened(bytes.clone());
    let now = &again.modeller.model;
    let ids = |m: &bim_core::Model| m.iter().map(|e| (e.id, e.name.clone())).collect::<Vec<_>>();
    assert_eq!(ids(now), ids(was));
    for e in was.iter() {
        assert_eq!(now.get(e.id), Some(e), "{}", e.name);
    }
    // (the lines come in the order of their names)
    let grids = |m: &bim_core::Model| {
        let mut all = m.grids().to_vec();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    };
    assert_eq!(grids(now), grids(was));
    assert_eq!(now.groups(), was.groups());
    assert_eq!(now.numberings(), was.numberings());
    assert_eq!(now.named_systems(), was.named_systems());
    assert_eq!(serde_json::to_value(&again.modeller.rooms).unwrap(), serde_json::to_value(&app.modeller.rooms).unwrap());
    assert_eq!(again.document.phases(), app.document.phases());
    let levels = |app: &App| app.document.levels().iter().map(|l| (l.path.clone(), l.name.clone(), l.elevation)).collect::<Vec<_>>();
    assert_eq!(levels(&again), levels(&app));
    // each kind is in it, so none is forgotten here without a word
    for class in ["IfcStair", "IfcRoof", "IfcCovering", "IfcOpeningElement", "IfcPile", "IfcCurtainWall", "IfcSlab", "IfcBeam", "IfcColumn", "IfcWall"] {
        assert!(was.iter().any(|e| e.class() == class), "{class}");
    }
    // the options with what the choice shown leaves out, and the drawings
    assert_eq!(again.modeller.options, app.modeller.options);
    assert_eq!(app.modeller.options.parked.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Extension"]);
    assert_eq!((again.document.sheets(), app.document.sheets()[0].views.len()), (app.document.sheets(), 2));
    let sections = |app: &App| app.document.sections().iter().map(|s| (s.path.clone(), s.name.clone(), s.kind, s.from, s.to, s.depth, s.scale)).collect::<Vec<_>>();
    assert_eq!(sections(&again), sections(&app));
    let plans = |app: &App| app.document.plans().iter().map(|p| (p.path.clone(), p.name.clone(), p.level.clone(), p.scale, p.dimensions.clone(), p.notes.clone())).collect::<Vec<_>>();
    assert_eq!(plans(&again), plans(&app));

    // saved again without a change it is the same file, to the byte
    let save = |app: &App| {
        let from = app.opened_file();
        let from = from.lock().unwrap();
        assert!(from.is_some(), "the file is kept to save into");
        crate::export::ifcx_keep::bytes(from.as_ref(), app.model.clone().unwrap(), app.document_now(), "whole.ifcx").expect("saved").0
    };
    let second = save(&again);
    assert!(second == bytes, "{}", first_difference(&bytes, &second));

    // and a small change is a small difference
    let mut changed = again;
    let mut column = changed.modeller.model.iter().find(|e| e.class() == "IfcColumn").expect("the column").clone();
    let name = column.name.clone();
    column.facts.push(("Supplier".into(), "Another".into()));
    changed.modeller.model.replace(column).unwrap();
    changed.show_modelled();
    let nodes = |bytes: &[u8]| -> std::collections::BTreeMap<String, serde_json::Value> {
        let file: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        file["data"].as_array().unwrap().iter().map(|n| (n["path"].as_str().unwrap().to_string(), n.clone())).collect()
    };
    let (before, after) = (nodes(&bytes), nodes(&save(&changed)));
    let differ: Vec<&serde_json::Value> = after.iter().filter(|(path, node)| before.get(*path) != Some(*node)).map(|(_, n)| &n["attributes"]["bsi::ifc::prop::Name"]).collect();
    assert_eq!(differ, [&json!(name)]);
    assert_eq!(before.len(), after.len());
}

/// Where two texts part, with what stands there.
fn first_difference(a: &[u8], b: &[u8]) -> String {
    let at = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let part = |t: &[u8]| String::from_utf8_lossy(&t[at.saturating_sub(200)..(at + 200).min(t.len())]).into_owned();
    format!("{} and {} bytes, at {at}:\n{}\n---\n{}", a.len(), b.len(), part(a), part(b))
}

/// A project of `n` walls, each of its own length, as the Modeller shows them.
fn many(n: usize) -> (Arc<crate::model::Model>, crate::document::Document) {
    let mut model = bim_core::Model::default();
    for k in 0..n {
        let at = DVec2::new((k % 100) as f64 * 8.0, (k / 100) as f64 * 5.0);
        let door = Opening { along: 1.0, sill: 0.0, width: 0.9, height: 2.1, framing: None };
        let end = at + DVec2::new(4.0 + k as f64 * 0.0001, 0.0);
        model.insert(Element { id: ElementId(k as u64 + 1), ..Element::in_project(&model.grid, "Wall", None, wall(at.to_array(), end.to_array(), vec![door])) });
    }
    let shown = viewer_model(&model, &[], &bim_library::Library::default());
    let document = crate::document::Document::from_model(&shown);
    (Arc::new(shown), document)
}

/// How long saving takes and how large the file is: a new file, saved again without a change,
/// and with one element changed.
#[test]
#[ignore = "a measurement; run it by name"]
fn measures_saving_a_large_project_as_ifcx() {
    let n = 20_000;
    let (model, document) = many(n);
    let of = |what: &str, start: std::time::Instant, bytes: usize| println!("{what}: {:.0} ms, {:.2} MB", start.elapsed().as_secs_f64() * 1e3, bytes as f64 / 1e6);
    for turn in 1..=3 {
        println!("turn {turn} of 3, {n} walls with a door, 0 ms");
        let start = std::time::Instant::now();
        let bytes = crate::export::to_bytes(&model, &document, "many.ifcx").unwrap();
        of("a new file", start, bytes.len());
        let text = crate::export::ifcx_keep::Packed::of(&bytes).unwrap();
        let opened = crate::export::ifcx_keep::Opened::new("many.ifcx".into(), text, model.clone(), document.clone());
        let start = std::time::Instant::now();
        let (same, _) = crate::export::ifcx_keep::bytes(Some(&opened), model.clone(), document.clone(), "many.ifcx").unwrap();
        of("into the file, nothing changed", start, same.len());
        assert!(same == bytes);
        let mut changed = (*model).clone();
        let props = changed.props.get_mut(&1).unwrap();
        *props = props.replacen("\"Wall\"", "\"Wall one\"", 1);
        let start = std::time::Instant::now();
        let (other, _) = crate::export::ifcx_keep::bytes(Some(&opened), Arc::new(changed), document.clone(), "many.ifcx").unwrap();
        of("into the file, one wall changed", start, other.len());
        assert!(other != bytes);
    }
    let start = std::time::Instant::now();
    let (model, document) = cloud(1_000_000);
    println!("a cloud of a million points made, {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    let start = std::time::Instant::now();
    let bytes = crate::export::to_bytes(&model, &document, "cloud.ifcx").unwrap();
    of("a cloud of a million points in colour", start, bytes.len());
}

fn cloud(n: usize) -> (crate::model::Model, crate::document::Document) {
    let positions = (0..n).flat_map(|k| DVec3::new((k % 1000) as f64 * 0.013, (k / 1000) as f64 * 0.017, (k % 7) as f64 * 0.31).as_vec3().to_array()).collect();
    let colors = Some((0..n).map(|k| [(k % 256) as u8, (k % 200) as u8, (k % 150) as u8, 255]).collect());
    let layer = crate::model::Layer { name: "Scan".into(), points: true, positions, colors, ..Default::default() };
    let model = crate::model::Model::new("cloud.las".into(), "LAS", vec![layer]);
    let document = crate::document::Document::from_model(&model);
    (model, document)
}
