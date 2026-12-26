#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::shape_handles::*;
use suite_modeller::edit::{edit_points};
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::DVec3;
use iced::Color;

use super::modeller_lib::modelling;


use suite_modeller::edit::EditEvent;

use crate::app::Message;

use glam::{DVec2, Vec3};

/// A wall 4 m long and 3 m high on the ground, selected, seen from the front and above.
pub fn wall_selected() -> (App, ElementId) {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    // placing it is a step of its own, as it is when a tool places it
    app.keep_model_history();
    app.select_modelled(id);
    (app, id)
}

pub fn height_of(app: &App, id: ElementId) -> f64 {
    stands(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap().1
}

/// Drags the top grip to scene height `z` (above the wall's middle) and lets go.
pub fn drag_top(app: &mut App, z: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(2.0, 0.0, z), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index: TOP_GRIP, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
}

#[test]
fn the_foot_grip_moves_the_base_and_leaves_the_top_where_it_is() {
    use suite_modeller::shape_handles::BASE_GRIP;
    let (mut app, id) = wall_selected();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let stands_now = |app: &App| stands(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap();
    assert_eq!(stands_now(&app), (0.0, 3.0));
    // the foot dragged up to 0.5 m: the base is there, the top still at 3 m
    let (sx, sy) = app.on_screen(DVec3::new(2.0, 0.0, 0.5), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index: BASE_GRIP, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let (base, height) = stands_now(&app);
    assert!((base - 0.5).abs() < 1e-9 && (height - 2.5).abs() < 1e-9, "{base} {height}");
    let (ends, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
    assert!((ends[0].truncate() - glam::DVec2::ZERO).length() < 1e-9 && (ends[1].truncate() - glam::DVec2::new(4.0, 0.0)).length() < 1e-9);
    // one step takes it back
    let _ = app.update(Message::Undo);
    assert_eq!(stands_now(&app), (0.0, 3.0));
}

#[test]
fn the_top_grip_shows_where_it_stands_apart_and_drags_the_height() {
    let (mut app, id) = wall_selected();
    // from straight above the top lies on the middle: three grips
    assert_eq!(app.grip_overlay(Color::BLACK, Color::WHITE).unwrap().points.len(), 3);
    // from the front: the middle at half the height, one at the middle of the top, one at the foot
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let grips = app.grip_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert_eq!(grips.points.len(), 5);
    assert_eq!(grips.points[2], Vec3::new(2.0, 0.0, 1.5));
    assert_eq!(grips.points[TOP_GRIP], Vec3::new(2.0, 0.0, 3.0));
    assert_eq!(grips.points[suite_modeller::shape_handles::BASE_GRIP], Vec3::new(2.0, 0.0, 0.0));
    // dragged up to 3.5 m: the wall is that high, its base and its ends as they were
    drag_top(&mut app, 3.5);
    assert!((height_of(&app, id) - 3.5).abs() < 1e-9, "{}", height_of(&app, id));
    let (ends, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
    assert_eq!((ends[0], ends[1]), (DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
    assert!(app.modeller.edit.is_none());
    assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
    // one step to take back
    let _ = app.update(Message::Undo);
    assert!((height_of(&app, id) - 3.0).abs() < 1e-9);
}

#[test]
fn a_top_near_a_level_goes_to_it_and_a_height_refused_changes_nothing() {
    let (mut app, id) = wall_selected();
    let _ = app.document.add_level("Level 1", 2.8);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    // 2.76 m is within reach of the level at 2.8 m
    drag_top(&mut app, 2.76);
    assert!((height_of(&app, id) - 2.8).abs() < 1e-9, "{}", height_of(&app, id));
    // below its own base: refused, the wall as it was
    drag_top(&mut app, -1.0);
    assert!((height_of(&app, id) - 2.8).abs() < 1e-9);
    assert!(app.modeller.refusal.is_some());
    assert!(app.modeller.edit.is_none());
}

#[test]
fn the_top_grip_takes_the_level_it_is_dropped_on_and_frees_the_top_elsewhere() {
    let (mut app, id) = wall_selected();
    let _ = app.document.add_level("Level 1", 2.8);
    let first = app.document.levels()[1].path.clone();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    // dropped near Level 1: the top reaches that level, and follows it
    drag_top(&mut app, 2.76);
    assert_eq!(app.modeller.model.get(id).unwrap().top, Some(bim_core::Top { level: first.clone(), offset: 0.0 }));
    app.set_level(&first, "Level 1", 3.1).unwrap();
    assert!((height_of(&app, id) - 3.1).abs() < 1e-9);
    // dropped away from any level: a height of its own
    app.select_modelled(id);
    drag_top(&mut app, 3.5);
    assert_eq!(app.modeller.model.get(id).unwrap().top, None);
    assert!((height_of(&app, id) - 3.5).abs() < 1e-9);
    // which a level's move then leaves alone
    app.set_level(&first, "Level 1", 3.2).unwrap();
    assert!((height_of(&app, id) - 3.5).abs() < 1e-9);
}

#[test]
fn base_drag_keeps_top_constraint_and_is_undoable() {
    let (mut app, id) = wall_selected();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let _ = app.document.add_level("Upper", 3.2);
    drag_top(&mut app, 3.2);
    let constraint = app.modeller.model.get(id).unwrap().top.clone();
    let p = app.handles_shown().unwrap()[BASE_GRIP].unwrap();
    assert_eq!(app.drag_handle(p, (p.0, p.1 + 6.0)), Some(BASE_GRIP));
    let e = app.modeller.model.get(id).unwrap();
    let (base, height) = stands(&e.shape_in_project(&app.modeller.model.grid)).unwrap();
    assert!((base + 0.6).abs() < 1e-6 && (base + height - 3.2).abs() < 1e-6);
    assert!(constraint.is_some());
    assert_eq!(e.top, constraint);
    let _ = app.update(Message::Undo);
    assert!((height_of(&app, id) - 3.2).abs() < 1e-6);
}
