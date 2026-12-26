#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::openings::*;
use suite_modeller::element_props::{DOOR, WINDOW};
use suite_modeller::ModelTool;
use crate::app::App;
use bim_core::element::{Opening};
use bim_core::{Shape};
use bim_core::ElementId;
use glam::{DVec3, Vec3};
use glam::DVec2;


use crate::app::Message;

use crate::viewport::Navigate;

/// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800,
/// with a wall from (0, 0) to (6, 0).
pub fn a_wall() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for x in [0.0, 6.0] {
        click(&mut app, x, 0.0);
    }
    app.set_model_tool(None);
    app
}

pub fn at(app: &App, x: f64, y: f64) -> (f32, f32) {
    app.on_screen(DVec3::new(x, y, 3.0), 1000.0, 800.0).unwrap()
}

pub fn click(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = at(app, x, y);
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

/// The openings of the wall: those the doors and windows standing in it cut.
pub fn openings(app: &App) -> Vec<Opening> {
    app.modeller.model.openings_of(ElementId(1))
}

#[test]
fn a_door_is_an_element_of_its_own_moved_from_wall_to_wall_and_left_when_its_wall_goes() {
    let mut app = a_wall();
    // a second wall, 4 m north of the first
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 4.0);
    click(&mut app, 6.0, 4.0);
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    click(&mut app, 2.0, 0.0);
    let door = app.modeller.model.iter().find(|e| e.class() == "IfcDoor").map(|e| e.id).expect("a door of its own");
    assert_eq!(app.modeller.model.get(door).unwrap().name, "Door 1");
    let cut = |app: &App, wall: u64| app.modeller.model.openings_of(ElementId(wall)).len();
    assert_eq!((cut(&app, 1), cut(&app, 2)), (1, 0));
    // a click away from any wall: a door that stands free
    click(&mut app, 2.0, 2.0);
    assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcDoor").count(), 2);
    assert_eq!((cut(&app, 1), cut(&app, 2)), (1, 0));
    // the first door moved 4 m north, into the second wall: the first closes, the second opens
    app.set_model_tool(None);
    app.select_modelled(door);
    app.begin_transform(suite_modeller::transform::TransformKind::Move);
    click(&mut app, 8.0, 1.0);
    click(&mut app, 8.0, 5.0);
    assert_eq!((cut(&app, 1), cut(&app, 2)), (0, 1));
    let whole = 6.0 * 3.0;
    let face = |app: &App, wall: u64| app.modeller.model.evaluate(ElementId(wall)).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>() / app.modeller.model.get(ElementId(wall)).map(|e| match &e.shape { Shape::Planar(p) => p.total_thickness(), _ => 1.0 }).unwrap();
    assert!((face(&app, 1) - whole).abs() < 1e-6 && face(&app, 2) < whole - 1.0, "{} {}", face(&app, 1), face(&app, 2));
    // the wall put on another level takes its door along
    let height = |app: &App| match app.modeller.model.get(door).unwrap().shape_in_project(&app.modeller.model.grid) { Shape::Point(p) => p.at.z, _ => panic!() };
    let (below, _) = (height(&app), app.document.add_level("Level 1", 3.0).unwrap());
    let first = app.document.levels().iter().find(|l| l.name == "Level 1").unwrap().path.clone();
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::Top(suite_modeller::tops::TopMessage::Base(first.clone())));
    assert_eq!((app.modeller.refusal, cut(&app, 2)), (None, 1));
    assert!((height(&app) - below - 3.0).abs() < 1e-9);
    assert_eq!(app.modeller.model.get(door).unwrap().level, Some(first));
    // the wall deleted, its door still stands
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::DeletePicked);
    assert!(app.modeller.model.get(ElementId(2)).is_none() && app.modeller.model.get(door).is_some());
}

#[test]
fn a_roof_falls_to_the_drains_clicked_and_keeps_them_when_its_outline_changes() {
    use suite_app::app::kinds::modeller::falls::FallMessage;
    use bim_core::{PlanarDef, PlanarForm};
    let mut app = a_wall();
    app.modeller.in_modeller = true;
    let form = |x: f64| PlanarForm::Slab { outline: vec![DVec2::new(x, 2.0), DVec2::new(9.0, 2.0), DVec2::new(9.0, 8.0), DVec2::new(x, 8.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::SlabRole::Roof, slope: None };
    let roof = app.add_element("Roof", None, Shape::Planar(PlanarDef { form: form(1.0), thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(roof);
    let volume = |app: &App| app.modeller.model.evaluate(roof).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let level = volume(&app);
    let _ = app.update(crate::app::Message::Falls(FallMessage::Place));
    click(&mut app, 3.0, 5.0);
    app.keep_model_history();
    click(&mut app, 7.0, 5.0);
    app.keep_model_history();
    let drains = |app: &App| {
        let e = app.modeller.model.get(roof).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        e.surface.as_ref().and_then(|s| s.falls.as_ref()).map_or(Vec::new(), |f| f.drains.iter().map(|d| (outline[0] + *d).round()).collect())
    };
    assert_eq!(drains(&app), [DVec2::new(3.0, 5.0), DVec2::new(7.0, 5.0)]);
    assert!(volume(&app) < level - 0.1, "thinner at the drains");
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Void), "the next click places the next");
    app.set_model_tool(None);
    // the underside falls along: as thick everywhere
    let _ = app.update(crate::app::Message::Falls(FallMessage::Even(true)));
    assert!((volume(&app) - level).abs() < 1e-3);
    let _ = app.update(crate::app::Message::Falls(FallMessage::Typed("2,5".into())));
    let _ = app.update(crate::app::Message::Falls(FallMessage::Apply));
    assert_eq!(app.modeller.model.get(roof).unwrap().surface.as_ref().unwrap().falls.as_ref().unwrap().fall, 0.025);
    // its first corner moves: the drains stay where they are
    let was = app.modeller.model.get(roof).unwrap().clone();
    let wider = was.reshaped(&app.modeller.model.grid, Shape::Planar(PlanarDef { form: form(0.0), thickness: 0.3, openings: Vec::new(), build_up: None }));
    app.modeller.model.replace(wider).unwrap();
    app.show_modelled();
    assert_eq!(drains(&app), [DVec2::new(3.0, 5.0), DVec2::new(7.0, 5.0)]);
    app.keep_model_history();
    for left in [2, 2, 2, 1, 0] {
        let _ = app.update(crate::app::Message::Undo);
        assert_eq!(drains(&app).len(), left);
    }
}

#[test]
fn a_window_goes_to_another_wall_with_its_size_and_its_sill() {
    let mut app = a_wall();
    app.modeller.in_modeller = true;
    let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::new(8.0, 0.0), end: glam::DVec2::new(8.0, 6.0), base: 0.0, height: 3.0 };
    let other = app.add_element("Wall", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    click(&mut app, 4.0, 0.0);
    app.set_model_tool(None);
    let window = app.modeller.model.iter().find(|e| e.class() == "IfcWindow").unwrap().id;
    let first = app.modeller.model.hosted_openings(app.modeller.model.get(ElementId(1)).unwrap());
    assert_eq!(first.len(), 1);
    app.keep_model_history();
    app.select_modelled(window);
    let _ = app.update(crate::app::Message::PickWall);
    // beside the walls: it waits
    click(&mut app, 3.0, 2.0);
    assert_eq!(app.modeller.rehosting, Some(window));
    click(&mut app, 8.0, 3.0);
    assert_eq!((app.modeller.rehosting, app.modeller.tool), (None, None));
    app.keep_model_history();
    let model = &app.modeller.model;
    assert!(model.hosted_openings(model.get(ElementId(1)).unwrap()).is_empty());
    let now = model.hosted_openings(model.get(other).unwrap());
    assert_eq!((now.len(), now[0].0), (1, window), "the same window");
    let (was, now) = (first[0].1, now[0].1);
    assert!((now.width - was.width).abs() < 1e-9 && (now.height - was.height).abs() < 1e-9 && (now.sill - was.sill).abs() < 1e-9, "{now:?}");
    let _ = app.update(crate::app::Message::Undo);
    assert_eq!(app.modeller.model.hosted_openings(app.modeller.model.get(ElementId(1)).unwrap()).len(), 1, "one step");
}

#[test]
fn a_click_on_a_wall_puts_a_door_there_and_a_window_on_its_sill() {
    let mut app = a_wall();
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    click(&mut app, 2.0, 0.05);
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    click(&mut app, 4.5, -0.05);
    let placed = openings(&app);
    let expected = [Opening { along: 1.55, sill: DOOR.2, width: DOOR.0, height: DOOR.1, framing: None }, Opening { along: 3.9, sill: WINDOW.2, width: WINDOW.0, height: WINDOW.1, framing: None }];
    assert_eq!(placed.len(), 2);
    for (o, e) in placed.iter().zip(&expected) {
        assert!((o.along - e.along).abs() < 1e-9 && (o.sill, o.width, o.height) == (e.sill, e.width, e.height), "{o:?}");
    }
    assert!(app.modeller.tool.is_some(), "the tool stays on for the next");
    // beside the wall: nothing
    click(&mut app, 3.0, 2.0);
    assert_eq!(openings(&app).len(), 2);
}

#[test]
fn a_click_on_a_timber_frame_wall_frames_a_door_and_a_window_and_a_curtain_wall_takes_none() {
    use bim_core::SystemDef;
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
    let framed = |app: &App| app.modeller.model.openings_of(id);
    // a curtain wall is no wall to put a door in: the door placed there stands free
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    click(&mut app, 2.0, 0.0);
    assert!(framed(&app).is_empty());
    let free = app.modeller.model.iter().find(|e| e.class() == "IfcDoor").map(|e| e.id).expect("a door of its own");
    app.modeller.model.remove(free);
    // as a timber frame it takes the door and the window where they are clicked
    app.select_modelled(id);
    assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
    // the Door tool is still on
    click(&mut app, 2.0, 0.0);
    assert_eq!((app.modeller.refusal.clone(), framed(&app).len()), (None, 1), "the door is framed");
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    click(&mut app, 4.5, 0.0);
    let placed = framed(&app);
    let expected = [Opening { along: 1.55, sill: DOOR.2, width: DOOR.0, height: DOOR.1, framing: None }, Opening { along: 3.9, sill: WINDOW.2, width: WINDOW.0, height: WINDOW.1, framing: None }];
    assert_eq!(placed.len(), 2, "{placed:?}");
    for (o, e) in placed.iter().zip(&expected) {
        assert!((o.along - e.along).abs() < 1e-9 && (o.sill, o.width, o.height) == (e.sill, e.width, e.height), "{o:?}");
    }
    // and one step back takes the window out again
    let _ = app.update(Message::Undo);
    assert_eq!(framed(&app).len(), 1);
}

#[test]
fn a_metal_stud_partition_is_built_and_takes_a_door() {
    use bim_core::SystemDef;
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
    app.select_modelled(id);
    for (kind, boards) in [("system.metal-stud-75-1", 2), ("system.metal-stud-100-2", 4)] {
        app.select_modelled(id);
        assert_eq!(app.assign_system_type(kind), 1, "{kind}");
        let parts = app.modeller.model.evaluate(id).unwrap();
        // studs at 600 over 6 m, between a bottom and a top track
        assert!(parts.len() > 12, "{kind}: {} parts", parts.len());
        let Shape::System(typed) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        let t = typed.system_type.as_ref().unwrap();
        assert_eq!((t.member_material.as_str(), t.layers.len()), ("steel", boards), "{kind}");
    }
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    click(&mut app, 3.0, 0.0);
    assert_eq!((app.modeller.refusal.clone(), app.modeller.model.openings_of(id).len()), (None, 1));
}

#[test]
fn near_the_end_the_opening_stays_inside_the_wall_and_shows_before_the_click() {
    let mut app = a_wall();
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    let (sx, sy) = at(&app, 5.9, 0.0);
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let aim = app.modeller.aim.clone().expect("over the wall");
    assert!((aim.opening.along - (6.0 - WINDOW.0 - JAMB)).abs() < 1e-9, "{}", aim.opening.along);
    let preview = app.placing_overlay(iced::Color::BLACK).unwrap();
    assert_eq!(preview.faces.len(), 6, "the opening's box");
    let z: Vec<f32> = preview.faces.iter().flatten().flatten().map(|p| p.z).collect();
    assert!((z.iter().cloned().fold(f32::INFINITY, f32::min) - WINDOW.2 as f32).abs() < 1e-5);
    click(&mut app, 5.9, 0.0);
    assert_eq!(openings(&app).len(), 1);
}
