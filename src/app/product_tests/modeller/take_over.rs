#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::take_over::*;
use crate::app::{App};
use crate::model::Model;
use crate::selection::Pickable;
use bim_core::element::PlanarForm;
use bim_core::{Element, LinearDef, PlanarDef, ProfileDef, Shape};
use glam::{DVec3};
use std::sync::Arc;


use suite_modeller::edit::{edit_points, EditEvent};

use crate::app::Message;

use crate::model::ElementKey;

use glam::Vec3;

use iced::Color;

use std::path::PathBuf;

/// The app with the house open, seen from the top (10 px per metre, the origin in the middle
/// of 1000 × 800), in the Modeller.
pub fn opened() -> App {
    let mut app = App::default();
    app.set_model(house());
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app.modeller.in_modeller = true;
    app
}

pub fn select(app: &mut App, id: u64) {
    app.click(Some(Pickable::Element(id)), false);
}

/// Drags grip `index` of the selected wall to scene point (x, y) on the floor.
pub fn drag(app: &mut App, index: usize, x: f64, y: f64) {
    let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
}

/// A file with a concrete beam (21) along x, a column (22) and a floor (23).
pub fn frame() -> Arc<Model> {
    let with = |mut layer: crate::model::Layer, props: &str| {
        let id = layer.elements[0].0;
        layer.name = "Structure".into();
        layer.props = vec![(id, props.into())];
        layer
    };
    let layers = vec![
        with(boxed(21, [0.0, 5.0, 2.5], [6.0, 5.3, 3.0]), r#"{"IfcType":"IfcBeam","type":"Concrete beam 300x500"}"#),
        with(boxed(22, [10.0, 0.0, 0.0], [10.4, 0.4, 3.0]), r#"{"IfcType":"IfcColumn","type":"Column 400x400"}"#),
        with(boxed(23, [0.0, 0.0, -0.2], [6.0, 4.0, 0.0]), r#"{"IfcType":"IfcSlab","type":"Floor 200"}"#),
    ];
    let mut model = Model::new(std::path::PathBuf::from("C:/work/frame.ifc"), "IFC", layers);
    model.project.levels = vec![("Level 0".into(), 0.0)];
    Arc::new(model)
}

#[test]
fn a_beam_and_a_column_of_the_file_are_made_out_of_their_meshes_and_a_floor_is_not() {
    let model = frame();
    // the beam: along x through the middle of its section, 0.3 wide and 0.5 high
    let beam = member_from_mesh(&model, 21, false, None).expect("a beam");
    assert!(beam.start.abs_diff_eq(DVec3::new(0.0, 5.15, 2.75), 1e-4) && beam.end.abs_diff_eq(DVec3::new(6.0, 5.15, 2.75), 1e-4), "{beam:?}");
    assert_eq!(beam.profile, ProfileDef::Rectangle { width: 0.3, height: 0.5 });
    // the column: upright, from its foot to its top
    let column = member_from_mesh(&model, 22, true, None).expect("a column");
    assert!(column.start.abs_diff_eq(DVec3::new(10.2, 0.2, 0.0), 1e-4) && column.end.abs_diff_eq(DVec3::new(10.2, 0.2, 3.0), 1e-4), "{column:?}");
    // a steel profile its type names, as the library's table has it
    assert!(named_profile(&["HEA 200".into()]).is_some() && named_profile(&["Beam IPE300 S355".into()]).is_some());
    assert!(named_profile(&["Concrete beam 300x500".into()]).is_none());
    // a profile that is not what the mesh is: not taken
    assert!(member_from_mesh(&model, 21, false, named_profile(&["HEA 200".into()])).is_some(), "the rectangle, when the named profile does not fit");
    // in the Modeller: the beam has grips and a drag takes it over; the floor stays the file's
    let mut app = App::default();
    app.set_model(frame());
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app.modeller.in_modeller = true;
    select(&mut app, 23);
    assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "a floor is no member");
    select(&mut app, 21);
    let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("the beam's grips");
    assert_eq!(grips.points.len(), 3);
    // pressed on a grip: taken over, as the editable beam it is, and the file's mesh of it leaves
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let members: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&app.modeller.model.grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
    assert_eq!(members.len(), 1, "taken over as an editable beam");
    assert!(members[0].start.abs_diff_eq(DVec3::new(0.0, 5.15, 2.75), 1e-4) && members[0].end.abs_diff_eq(DVec3::new(6.0, 5.15, 2.75), 1e-4), "{:?}", members[0]);
    assert!(matches!(&members[0].profile, ProfileDef::Catalogue {
        designation, shape: bim_library::ProfileShape::Rectangle {width:0.3,depth:0.5}
    } if designation == "Concrete beam 300x500"));
    assert_eq!(app.modeller.taken.len(), 1);
}

/// The house with grid lines A (along its wall 7) and 1 (across it).
fn house_on_grids() -> Arc<Model> {
    let mut model = Arc::try_unwrap(house()).unwrap();
    let line = |name: &str, a: [f32; 3], b: [f32; 3]| crate::model::GridLine { name: name.into(), a, b, rise: 0.0, bare: [false; 2] };
    model.project.grids = vec![line("A", [-1.0, 0.0, 0.0], [7.0, 0.0, 0.0]), line("1", [0.0, -1.0, 0.0], [0.0, 5.0, 0.0])];
    Arc::new(model)
}

#[test]
fn the_grid_lines_of_the_file_come_with_the_first_wall_taken_over_and_only_once() {
    use glam::DVec2;
    let mut app = App::default();
    app.set_model(house_on_grids());
    app.modeller.in_modeller = true;
    select(&mut app, 7);
    let source = app.source_gripped().expect("a wall to take over");
    assert!(app.take_over(source).is_some());
    let grids: Vec<(String, DVec2, DVec2)> = app.modeller.model.grids().iter().map(|g| (g.name.clone(), g.start, g.end)).collect();
    assert_eq!(grids, vec![("A".to_string(), DVec2::new(-1.0, 0.0), DVec2::new(7.0, 0.0)), ("1".to_string(), DVec2::new(0.0, -1.0), DVec2::new(0.0, 5.0))]);
    // a second time adds none
    app.take_grids_over(&grids);
    assert_eq!(app.modeller.model.grids().len(), 2);
}

#[test]
fn a_wall_of_a_file_that_was_moved_and_turned_is_taken_over_where_the_scene_shows_it_with_its_grid_lines() {
    use glam::DVec2;
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("C:/work/site.ifc"), "IFC", vec![boxed(1, [-20.0, -20.0, -1.0], [-19.0, -19.0, 0.0])])));
    app.add_model(house_on_grids());
    app.models[1].placed.moved = DVec3::new(10.0, 5.0, 1.5);
    app.models[1].placed.turned = 90.0;
    app.replace_models();
    app.modeller.in_modeller = true;
    let scene = app.model.clone().unwrap();
    let shown = scene.element_with_key(ElementKey { model: 1, source: 7 }).unwrap();
    let mesh = scene.element_bounds(shown).unwrap();
    let line = scene.project.grids.iter().find(|g| g.name == "A").expect("the file's grid line in the scene").clone();
    select(&mut app, shown);
    let source = app.source_gripped().expect("a wall to take over");
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) = &source.shape else { panic!() };
    // the wall's axis runs through the middle of its mesh in the scene, not where the file drew it
    let middle = (*start + *end) / 2.0;
    let centre = DVec2::new(f64::from(mesh.min[0] + mesh.max[0]) / 2.0, f64::from(mesh.min[1] + mesh.max[1]) / 2.0);
    assert!(middle.distance(centre) < 1e-3, "{middle} is not {centre}");
    assert!((start.distance(*end) - 6.0).abs() < 1e-6 && (start.x - end.x).abs() < 1e-6, "turned a quarter: along y, {start} {end}");
    assert!((base - f64::from(mesh.min[2])).abs() < 1e-3, "{base}");
    // and the grid lines come where the scene shows them
    assert!(app.take_over(source).is_some());
    let taken = app.modeller.model.grids().iter().find(|g| g.name == "A").expect("grid line A taken over").clone();
    let shown_line = [DVec2::new(f64::from(line.a[0]), f64::from(line.a[1])), DVec2::new(f64::from(line.b[0]), f64::from(line.b[1]))];
    assert!(taken.start.distance(shown_line[0]) < 1e-3 && taken.end.distance(shown_line[1]) < 1e-3, "{taken:?} is not {shown_line:?}");
    assert!((taken.start.x - taken.end.x).abs() < 1e-3, "turned with the file: {taken:?}");
}

#[test]
fn dragging_a_wall_of_the_file_takes_it_over_and_the_project_becomes_ifcx() {
    let mut app = opened();
    select(&mut app, 7);
    drag(&mut app, 1, 8.0, 0.15);
    // one modelled wall, as the file defines it, its end where it was dragged
    let walls: Vec<&Element> = app.modeller.model.iter().collect();
    assert_eq!(walls.len(), 1);
    let shape = walls[0].shape_in_project(&app.modeller.model.grid);
    let Shape::Planar(p) = &shape else { panic!() };
    assert_eq!((p.thickness, p.openings.len()), (0.3, 1));
    assert_eq!(edit_points(&shape).0, vec![DVec3::new(0.0, 0.15, 0.0), DVec3::new(8.0, 0.15, 0.0)]);
    assert_eq!(walls[0].name, "Basic 300 1");
    let level = app.document.levels().iter().find(|l| l.name == "Level 0").map(|l| l.path.clone());
    assert_eq!(walls[0].level, level);
    assert_eq!(app.selected_modelled(), vec![walls[0].id], "the new wall selected, its grips shown");
    assert!(app.modeller.edit.is_none());
    // the file's mesh of it is gone; the other wall is still the file's
    let scene = app.model.clone().unwrap();
    assert!(scene.element_with_key(ElementKey { model: 0, source: 7 }).is_none());
    assert!(scene.element_with_key(ElementKey { model: 0, source: 8 }).is_some());
    // an IFCX document named after the file, in its folder
    assert_eq!(scene.path, PathBuf::from("C:/work/house.ifcx"));
    assert!(app.title().starts_with("house.ifcx"));
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("openaec::obs::modelElement"), "the wall's definition is saved");
    // opened again: the wall taken over is editable, the file's other wall a mesh, each once
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    let read: Vec<Element> = back.modeller.model.iter().cloned().collect();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].shape_in_project(&back.modeller.model.grid), shape);
    let shown = back.model.as_ref().unwrap();
    assert_eq!(shown.layers.iter().map(|l| l.elements.len()).sum::<usize>(), 2, "the wall taken over and the file's other wall");
}

#[test]
fn a_layered_wall_of_the_file_keeps_its_layers_and_materials() {
    // the house, its wall 7 a cavity wall with its exterior on the left of its line
    let mut model = Arc::try_unwrap(house()).ok().expect("one owner");
    let layer = |material: &str, thickness: f64, colour| crate::model::SourceLayer { material: material.into(), thickness, function: "Structure".into(), colour };
    let wall = model.project.walls.get_mut(&7).unwrap();
    wall.layers = vec![layer("Metselwerk", 0.1, None), layer("Luchtspouw", 0.04, None), layer("Steenwol plaat", 0.06, Some([230, 200, 90])), layer("Kalkzandsteen", 0.1, None)];
    wall.exterior_left = true;
    let mut app = opened();
    app.set_model(Arc::new(model));
    app.modeller.in_modeller = true;
    select(&mut app, 7);
    // the grip at the file's end of the wall, (6, 0.15), dragged out to 8 m
    drag(&mut app, 1, 8.0, 0.15);
    let taken = app.modeller.model.iter().next().expect("taken over").clone();
    let shape = taken.shape_in_project(&app.modeller.model.grid);
    let Shape::Planar(p) = &shape else { panic!() };
    let build_up = p.build_up.as_ref().expect("a build-up");
    assert_eq!(build_up.layers.iter().map(|l| l.material.as_str()).collect::<Vec<_>>(), ["brick", "luchtspouw", "steenwol-plaat", "sand-lime"]);
    assert_eq!(build_up.layers.iter().map(|l| l.cavity).collect::<Vec<_>>(), [false, true, false, false]);
    assert!((p.total_thickness() - 0.3).abs() < 1e-12);
    // its exterior is on the right now: the wall runs the other way, and the end dragged is
    // the one that was pressed; the door is where it was, counted from the other end
    assert_eq!(edit_points(&shape).0, vec![DVec3::new(8.0, 0.15, 0.0), DVec3::new(0.0, 0.15, 0.0)]);
    assert!((p.openings[0].along - 6.1).abs() < 1e-9 && (p.openings[0].width - 0.9).abs() < 1e-9, "{:?}", p.openings);
    // the library has the file's materials and the type; the solids are in their colours
    assert_eq!(app.library.material("steenwol-plaat").map(|m| m.colour), Some([230, 200, 90]));
    assert!(app.library.buildup(&build_up.id).is_some());
    let parts = app.modeller.model.evaluate(taken.id).unwrap();
    assert_eq!(parts.len(), 3, "the cavity has no solid");
    // saved and opened again, the wall has the same layers and the library the materials
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    let read = back.modeller.model.iter().next().expect("the wall").clone();
    assert_eq!(read.shape_in_project(&back.modeller.model.grid), shape);
    assert_eq!(back.library.material("steenwol-plaat").map(|m| m.colour), Some([230, 200, 90]));
}

/// A wall of a sample taken over, and how many of its walls the kernel makes. Set `RVT_SAMPLE`
/// to a Revit 2024+ file; skipped when absent.
#[test]
fn a_wall_of_a_sample_is_taken_over() {
    let Some(path) = std::env::var_os("RVT_SAMPLE").map(PathBuf::from).filter(|p| p.exists()) else {
        eprintln!("skipped: set RVT_SAMPLE to a Revit 2024+ file");
        return;
    };
    let model = Arc::new(crate::loaders::load(&path).expect("rvt"));
    // how many of the file's drawn walls the kernel makes, and why not the others
    let grid = bim_core::TileGrid::default();
    let mut refusals = std::collections::BTreeMap::<String, usize>::new();
    let drawn: Vec<u64> = model.project.walls.keys().copied().filter(|id| !model.element_ranges(*id).is_empty()).collect();
    for id in &drawn {
        let w = &model.project.walls[id];
        let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
        if let Err(r) = bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))) {
            *refusals.entry(format!("{r:?}")).or_default() += 1;
        }
    }
    eprintln!("{} drawn walls, the kernel makes {}; refused: {refusals:?}", drawn.len(), drawn.len() - refusals.values().sum::<usize>());
    // the drawn walls with doors or windows: how many are made, and why not the others
    let mut with_openings = (0, 0);
    for id in drawn.iter().filter(|id| !model.project.walls[id].openings.is_empty()) {
        let w = &model.project.walls[id];
        let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
        with_openings.0 += 1;
        match bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))) {
            Ok(_) => with_openings.1 += 1,
            Err(r) => eprintln!("drawn wall {id} refused, {r:?}: {:.3} m long, {:.3} high, openings {:?}", w.start.distance(w.end), w.height, w.openings),
        }
    }
    eprintln!("{} drawn walls with doors or windows, the kernel makes {}", with_openings.0, with_openings.1);
    // a drawn wall the kernel makes, one with a door or window when there is one, taken over
    let mut app = App::default();
    app.set_model(model.clone());
    app.modeller.in_modeller = true;
    let makes = |id: &u64| {
        let w = &model.project.walls[id];
        let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
        bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))).is_ok()
    };
    let with_openings = drawn.iter().find(|id| !model.project.walls[id].openings.is_empty() && makes(id));
    let Some(&id) = with_openings.or_else(|| drawn.iter().find(|id| makes(id))) else {
        eprintln!("no drawn wall the kernel makes");
        return;
    };
    select(&mut app, id);
    let _ = app.update(Message::Edit(EditEvent::Press { index: 2, add: false }));
    app.modeller.edit.as_mut().unwrap().grab.as_mut().unwrap().delta = DVec3::new(0.5, 0.0, 0.0);
    let _ = app.update(Message::Edit(EditEvent::Release));
    let taken: Vec<&Element> = app.modeller.model.iter().collect();
    assert_eq!(taken.len(), 1, "{:?}", app.modeller.refusal);
    let Shape::Planar(p) = &taken[0].shape else { panic!() };
    assert_eq!(p.openings.len(), model.project.walls[&id].openings.len());
    let scene = app.model.clone().unwrap();
    assert!(scene.element_with_key(ElementKey { model: 0, source: id }).is_none());
    assert_eq!(scene.path.extension().and_then(|e| e.to_str()), Some("ifcx"));
    let t = std::time::Instant::now();
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "taken.ifcx").unwrap();
    eprintln!("took over wall {id} ({}, {} openings); IFCX of {} MB written in {:?}", taken[0].name, p.openings.len(), bytes.len() / 1_000_000, t.elapsed());
}

#[test]
fn undo_gives_the_files_wall_back_and_redo_takes_it_over_again() {
    let mut app = opened();
    select(&mut app, 7);
    drag(&mut app, 1, 8.0, 0.15);
    let files = |app: &App, id: u64| app.model.as_ref().unwrap().element_with_key(ElementKey { model: 0, source: id }).is_some();
    assert!(!files(&app, 7) && app.modeller.model.len() == 1);
    // taken back: no modelled wall, the wall of the file where it was, the project the file again
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.is_empty());
    assert!(files(&app, 7) && files(&app, 8), "the wall is the file's again");
    assert!(app.modeller.project_file.is_none() && app.modeller.taken.is_empty());
    assert_eq!(app.document.levels().len(), 1, "the file's level stays");
    let shown = app.model.as_ref().unwrap().element_with_key(ElementKey { model: 0, source: 7 }).unwrap();
    select(&mut app, shown);
    assert!(app.source_gripped().is_some(), "and can be taken over again");
    // made again: the editable wall with its dragged end, the file's mesh of it gone
    let _ = app.update(Message::Redo);
    assert!(!files(&app, 7) && files(&app, 8));
    let wall = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
    assert_eq!(edit_points(&wall).0[1], DVec3::new(8.0, 0.15, 0.0));
    assert_eq!(app.modeller.project_file, Some(PathBuf::from("C:/work/house.ifcx")));
    // a second step on the wall is taken back alone: the wall stays the project's
    let id = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(id);
    drag(&mut app, 1, 9.0, 0.15);
    let _ = app.update(Message::Undo);
    assert!(!files(&app, 7) && app.modeller.model.len() == 1);
    let wall = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
    assert_eq!(edit_points(&wall).0[1], DVec3::new(8.0, 0.15, 0.0));
}

#[test]
fn a_wall_the_kernel_cannot_make_stays_the_files() {
    let mut model = Arc::try_unwrap(house()).unwrap();
    // two openings that overlap
    model.project.walls.get_mut(&7).unwrap().openings.push(bim_core::Opening { along: 1.5, sill: 1.0, width: 1.0, height: 1.0, framing: None });
    let mut app = opened();
    app.set_model(Arc::new(model));
    app.modeller.in_modeller = true;
    select(&mut app, 7);
    drag(&mut app, 1, 8.0, 0.15);
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::OpeningsOverlap));
    assert!(app.modeller.model.is_empty());
    let scene = app.model.clone().unwrap();
    assert!(scene.element_with_key(ElementKey { model: 0, source: 7 }).is_some());
    assert!(app.modeller.project_file.is_none());
}

#[test]
fn repeated_edits_share_static_layers_but_refresh_bounds_and_pick_ids() {
    use crate::explode::ExplodeIndex;
    use crate::model::EditProperties;
    let mut cache = EditProperties::default();
    let source = frame();
    let mut sources = [source.clone(), frame()];
    let a = Model::combine_edited(&sources, &[], &[], &[], &mut cache);
    let ia = ExplodeIndex::new(&a);
    let mut edited = source.without_elements(&Default::default());
    let original = source.layers[1].positions[0];
    edited.layers[1].positions[0] = 70.;
    assert_eq!(source.layers[1].positions[0], original);
    sources[0] = Arc::new(edited);
    let b = Model::combine_edited(&sources, &[], &[], &[], &mut cache);
    let ib = ExplodeIndex::rebuild(&b, Some((&a, &ia)));
    for i in 0..a.layers.len() {
        assert_eq!(a.layers.shared_with(i, &b.layers), i != 1);
        assert_eq!(Arc::ptr_eq(&ia.vertex_units[i], &ib.vertex_units[i]), i != 1);
    }
    assert_eq!(b.bounds.max[0], 70.);
    assert_ne!(a.bounds.max[0], 70.);
    assert_eq!(ib.vertex_units, ExplodeIndex::new(&b).vertex_units);
    // Keep the second source but change how the first numbers its elements.
    let mut changed = source.as_ref().clone();
    changed.layers[0].elements[0].0 = 99;
    sources[0] = Arc::new(changed);
    let moves = [DVec3::ZERO, DVec3::Y];
    let turns = [0., 90.];
    for (m, t) in [(&[][..], &[][..]), (&moves[..], &turns[..])] {
        let fresh = Model::combine_labelled(&sources, m, t, &[]);
        let cached = Model::combine_edited(&sources, m, t, &[], &mut cache);
        let reuse = ExplodeIndex::rebuild(&cached, Some((&b, &ib)));
        let full = ExplodeIndex::new(&fresh);
        // the numbers may differ (what stays keeps its own), what they stand for does not
        let owners = |i: &ExplodeIndex| i.vertex_units.iter().map(|l| l.iter().map(|&u| i.owner(u as usize)).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(owners(&reuse), owners(&full));
        assert_eq!(cached.bounds.min, fresh.bounds.min);
        assert_eq!(cached.bounds.max, fresh.bounds.max);
        for (old, new) in fresh.layers.iter().zip(&cached.layers) {
            assert_eq!(old.elements, new.elements);
            assert_eq!(old.positions, new.positions);
        }
    }
}

#[test]
fn a_change_leaves_the_layers_it_does_not_touch_as_they_were() {
    use bim_core::{Element, LinearDef, ProfileDef, Shape};
    let mut app = App::default();
    app.new_model("Level 0");
    let member = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
    let add = |app: &mut App, name: &str, x: f64, up: bool| {
        let a = DVec3::new(x, 0.0, 0.0);
        let e = Element::in_project(&app.modeller.model.grid, name, None, member(a, if up { a + DVec3::Z * 3.0 } else { a + DVec3::Y * 4.0 }));
        let id = app.modeller.model.add(e).unwrap();
        app.show_modelled();
        id
    };
    let column = add(&mut app, "Column", 0.0, true);
    let beam = add(&mut app, "Beam", 20.0, false);
    let layer = |app: &App, id: bim_core::ElementId| app.model.as_ref().unwrap().layers.iter().position(|l| l.elements.iter().any(|e| e.0 == id.0)).unwrap();
    assert_ne!(layer(&app, column), layer(&app, beam));
    let (before, units) = (app.model.clone().unwrap(), app.explode_index.clone().unwrap());
    // a column more: the layer of the beam is the same one, down to the numbers of its vertices
    let second = add(&mut app, "Column", 5.0, true);
    let (after, now) = (app.model.clone().unwrap(), app.explode_index.clone().unwrap());
    let (c, b) = (layer(&app, column), layer(&app, beam));
    assert!(after.layers.shared_with(b, &before.layers) && !after.layers.shared_with(c, &before.layers));
    assert!(Arc::ptr_eq(&units.vertex_units[b], &now.vertex_units[b]));
    assert_eq!(units.element_unit(beam.0), now.element_unit(beam.0));
    assert_ne!(now.element_unit(second.0), now.element_unit(beam.0));
    // the column goes: its number is given out again, to nobody else's harm
    let free = now.element_unit(column.0);
    app.modeller.model.remove(column);
    app.show_modelled();
    assert_eq!(app.explode_index.as_ref().unwrap().element_unit(column.0), None);
    let third = add(&mut app, "Column", 9.0, true);
    let last = app.explode_index.clone().unwrap();
    assert_eq!(last.element_unit(third.0), free);
    assert_eq!(last.len(), now.len());
    let made_anew = crate::explode::ExplodeIndex::new(app.model.as_ref().unwrap());
    for id in [beam, second, third] {
        assert_eq!(last.unit_bounds(last.element_unit(id.0).unwrap() as u32), made_anew.unit_bounds(made_anew.element_unit(id.0).unwrap() as u32));
    }
    assert_eq!((last.rest(), last.storeys()), (made_anew.rest(), made_anew.storeys()));
}

#[test]
fn tab_on_a_plain_mesh_layer_moves_its_vertices_too() {
    let mut layer = boxed(5, [0.0; 3], [1.0; 3]);
    layer.elements.clear();
    layer.props.clear();
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("box.obj"), "OBJ", vec![layer])));
    app.modeller.in_modeller = true;
    app.click(Some(Pickable::Layer(0)), false);
    assert!(app.wants_tab());
    let _ = app.update(Message::EditProfile);
    assert!(app.editing_mesh());
    super::edit::check_tab_navigation(&app);
    for c in "ag".chars() { let _ = app.update(Message::EditKey(c)); }
    assert!(app.edit_follows_cursor());
    super::edit::check_tab_navigation(&app);
    for c in "x2000".chars() { let _ = app.update(Message::EditKey(c)); }
    let _ = app.update(Message::MeasureFinish);
    let _ = app.update(Message::EditProfile);
    let l = &app.models[0].model.layers[0];
    assert!(l.indices.iter().all(|i| l.positions[3 * *i as usize] >= 2.0));
}

#[test]
fn tab_edits_unclassified_geometry_and_undo_restores_the_original_file() {
    let mut app = App::default();
    let mut original = frame();
    // Keep mesh editing coverage on an object without a planar definition.
    Arc::make_mut(&mut original).props.insert(23, r#"{"IfcType":"IfcBuildingElementProxy","type":"Block"}"#.into());
    app.set_model(original.clone());
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.modeller.in_modeller = true;
    select(&mut app, 23);
    assert!(app.wants_tab());
    let _ = app.update(Message::EditProfile);
    let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert_eq!(overlay.points.len(), 8);
    assert_eq!(overlay.mesh.unwrap().0.len(), 18);
    let (sx,sy) = app.on_screen(DVec3::new(4.0, 1.0, 0.0), 1000.0, 800.0).unwrap();
    for (mode, count) in [('3', 3), ('2', 2)] {
        let _ = app.update(Message::EditKey(mode));
        assert!(app.mesh_pick(sx,sy,1000.0,800.0,false));
        assert_eq!(app.modeller.edit.as_ref().unwrap().picked.len(), count);
    }
    let _ = app.update(Message::EditKey('1'));
    let _ = app.update(Message::EditKey('a'));
    for c in "gz1000".chars() { let _ = app.update(Message::EditKey(c)); }
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(app.edit_overlay(Color::BLACK, Color::WHITE).unwrap().points[0].z, 0.8);
    assert_eq!(app.mesh_preview().unwrap().len(), 12);
    let _ = app.update(Message::Escape);
    assert!(app.modeller.mesh_changes.is_empty());
    select(&mut app, 23);
    let _ = app.update(Message::EditProfile);
    for c in "agz1000".chars() { let _ = app.update(Message::EditKey(c)); }
    let _ = app.update(Message::MeasureFinish);
    let _ = app.update(Message::EditProfile);
    let top = |app: &App, source| {
        let model = app.model.as_ref().unwrap();
        model.element_bounds(model.element_with_key(ElementKey { model: 0, source }).unwrap()).unwrap().max[2]
    };
    assert_eq!(top(&app, 23), 1.0);
    assert_eq!(top(&app, 21), 3.0);
    assert_eq!(original.element_bounds(23).unwrap().max[2], 0.0);
    assert!(app.unsaved());
    let _ = app.update(Message::Undo);
    assert_eq!(top(&app, 23), 0.0);
    let _ = app.update(Message::Redo);
    assert_eq!(top(&app, 23), 1.0);
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "frame.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "frame.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap();
    assert!(loaded.layers.iter().flat_map(|l| &l.elements).any(|(id, _, _)| loaded.element_bounds(*id).is_some_and(|b| (b.max[2] - 1.0).abs() < 1e-5)));
}

#[test]
fn create_similar_reads_a_reference_wall_without_removing_it() {
    for id in [7, 8] {
        let mut app = opened();
        select(&mut app, id);
        app.create_similar(openaec_ui::Language::English);
        let (tool, settings) = app.tool_settings().unwrap();
        assert_eq!(tool, crate::app::modeller::ModelTool::Wall);
        assert!((settings.width - 0.3).abs() < 1e-5);
        assert_eq!(settings.height, Some(3.0));
        assert!(app.modeller.taken.is_empty());
        assert!(!app.model.as_ref().unwrap().element_ranges(id).is_empty());
    }
}

#[test]
fn a_view_of_the_file_leaves_out_a_beam_that_was_taken_over_once_the_project_is_saved_and_opened() {
    use crate::phasing::{Look, ViewPhase};
    // a view of the state before: the beam comes in the phase after it, and is joined to the column
    let view = "b7f0c3de-0000-8000-8000-000000000001".to_string();
    let mut file = Arc::try_unwrap(frame()).ok().unwrap();
    // (as a Revit file says of its elements which they are)
    file.props.get_mut(&21).unwrap().insert_str(1, r#""SourceDocument":"frame","SourceElementId":"21","#);
    file.project.phases = vec!["Existing".into(), "New".into()];
    file.project.phasing.elements = [(21, (1, None)), (22, (0, None))].into();
    file.project.phasing.views = [(view.clone(), ViewPhase { phase: 0, show: [1; 7] })].into();
    file.project.joins = [(21, 22)].into_iter().collect();
    file.project.switched_off = [(view.clone(), [21, 23].into_iter().collect())].into();
    let mut app = App::default();
    app.set_model(Arc::new(file));
    app.modeller.in_modeller = true;
    app.viewport_size = (1000.0, 800.0);
    if app.modeller.model.is_empty() {
        select(&mut app, 21);
        let source = app.source_gripped().expect("the beam of the file");
        app.take_over(source).expect("the beam");
        app.show_modelled();
    }
    // the beam as the scene shows it, found by what it is
    let beam = |app: &App| {
        let scene = app.model.clone().unwrap();
        let id = *scene.props.iter().find(|(_, said)| said.contains(crate::export::ifcx::DEFINITION) && said.contains("IfcBeam")).expect("the modelled beam").0;
        (scene, id)
    };
    let holds = |app: &App, when: &str| {
        let (scene, id) = beam(app);
        assert_eq!(scene.project.phasing.look(&view, id), Look::Hidden, "{when}: by its phase");
        assert!(scene.project.switched_off[&view].contains(&id), "{when}: switched off");
        assert!(scene.project.joins.iter().any(|(a, b)| *a == id || *b == id), "{when}: joined");
        // and of no other element: the numbers of the file's own are not those of the project
        let hidden: Vec<u64> = scene.props.keys().copied().filter(|other| scene.project.phasing.look(&view, *other) == Look::Hidden).collect();
        assert_eq!(hidden, [id], "{when}: only the beam");
    };
    holds(&app, "taken over");
    for when in ["opened again", "opened a second time"] {
        let scene = app.model.clone().unwrap();
        let data = crate::export::to_bytes(&scene, &app.document, "frame.ifcx").unwrap();
        let read = crate::loaders::load_with(&crate::loaders::Source::Bytes { name: "frame.ifcx".into(), data: Arc::new(data) }, &crate::loaders::Progress::default()).unwrap();
        app = App::default();
        app.set_model(Arc::new(read));
        app.modeller.in_modeller = true;
        assert_eq!(app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Linear(_))).count(), 1, "{when}");
        holds(&app, when);
    }
}

#[test]
fn a_window_placed_in_a_wall_of_the_file_takes_that_wall_over_and_is_one_step() {
    let mut app = opened();
    let before = app.model.as_ref().unwrap().triangle_count();
    let at = |app: &App, x: f64, y: f64| app.on_screen(DVec3::new(x, y, 3.0), 1000.0, 800.0).unwrap();
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    let click = |app: &mut App, (x, y): (f32, f32)| { let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false })); };
    let p = at(&app, 4.0, 0.15);
    click(&mut app, p);
    assert_eq!(app.modeller.refusal, None);
    let made: Vec<Element> = app.modeller.model.iter().cloned().collect();
    let window = made.iter().find_map(|e| match &e.shape { Shape::Point(p) => Some(p.clone()), _ => None }).expect("the window");
    assert!(made.iter().any(|e| matches!(e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }))), "its wall is the project's now");
    assert_eq!(made.len(), 2);
    assert!(window.rotation.sin().abs() < 1e-9, "it runs along the wall: {}", window.rotation);
    assert_eq!(app.modeller.taken.len(), 1);
    app.undo_step();
    assert!(app.modeller.model.is_empty() && app.modeller.taken.is_empty(), "one step takes both back");
    assert_eq!(app.model.as_ref().unwrap().triangle_count(), before);
    // a wall that is only a mesh stays as it is, and the program says so
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    let p = at(&app, 0.15, 2.5);
    click(&mut app, p);
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::OfFile));
    assert!(app.modeller.model.is_empty());
    // beside the walls it still goes where it is clicked
    let p = at(&app, 9.0, 9.0);
    click(&mut app, p);
    assert_eq!(app.modeller.model.iter().count(), 1);
    // and with it the file is a project of its name; taken back, it is the file again
    assert_eq!(app.modeller.project_file, Some(PathBuf::from("C:/work/house.ifcx")));
    assert_eq!(app.model.as_ref().unwrap().file_name(), "house.ifcx");
    app.undo_step();
    assert_eq!(app.modeller.project_file, None);
    assert_eq!(app.model.as_ref().unwrap().file_name(), "house.rvt");
}
