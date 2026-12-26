#![allow(dead_code)]
use suite_modeller::*;
use crate::app::App;
use bim_core::Shape;
use glam::DVec3;


use super::modeller_lib::modelling;

use suite_modeller::edit::{edit_points, EditEvent};

use crate::app::Message;

use bim_core::element::PlanarForm;

use bim_core::{ElementId, LinearDef, PlanarDef, ProfileDef};

use glam::DVec2;

pub fn beam(app: &mut App) -> ElementId {
    let shape = Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.8), end: DVec3::new(4.0, 0.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
    let id = app.add_element("Beam", None, shape).unwrap();
    app.keep_model_history();
    id
}

pub fn ends(app: &App, id: ElementId) -> (DVec3, DVec3) {
    let (p, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
    (p[0], p[1])
}

/// Tab on the element, its point `index` picked and grabbed with G.
pub fn grab(app: &mut App, id: ElementId, index: usize) {
    // Tab opens edit mode; it stays open after a move is put down
    if app.modeller.edit.is_none() {
        app.select_modelled(id);
        app.open_edit_mode(id);
    }
    let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let _ = app.update(Message::EditKey('g'));
}

pub fn keys(app: &mut App, typed: &str) {
    for c in typed.chars() {
        let _ = app.update(Message::EditKey(c));
    }
}

#[test]
fn a_typed_distance_lifts_a_beams_end_in_one_step() {
    let mut app = modelling();
    let id = beam(&mut app);
    grab(&mut app, id, 1);
    keys(&mut app, "z500");
    assert_eq!(app.typed_distance(), Some("500"));
    let _ = app.update(Message::MeasureFinish);
    assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 3.3)).length() < 1e-9, "{:?}", ends(&app, id));
    assert!(app.modeller.edit.is_some(), "edit mode stays");
    let _ = app.update(Message::Undo);
    assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 2.8)).length() < 1e-9, "one step back");
}

#[test]
fn with_no_axis_a_member_grows_along_itself() {
    let mut app = modelling();
    let id = beam(&mut app);
    grab(&mut app, id, 1);
    keys(&mut app, "1000");
    let _ = app.update(Message::MeasureFinish);
    assert!((ends(&app, id).1 - DVec3::new(5.0, 0.0, 2.8)).length() < 1e-9, "{:?}", ends(&app, id));
    // its start, a minus: 0.5 m shorter from that end
    grab(&mut app, id, 0);
    keys(&mut app, "-500,0");
    let _ = app.update(Message::MeasureFinish);
    assert!((ends(&app, id).0 - DVec3::new(0.5, 0.0, 2.8)).length() < 1e-9, "{:?}", ends(&app, id));
}

#[test]
fn backspace_takes_a_character_back_and_enter_needs_a_number() {
    let mut app = modelling();
    let id = beam(&mut app);
    grab(&mut app, id, 1);
    keys(&mut app, "x12");
    let _ = app.update(Message::DeletePicked);
    assert_eq!(app.typed_distance(), Some("1"));
    let _ = app.update(Message::DeletePicked);
    assert_eq!(app.typed_distance(), None);
    // a minus alone is no number: Enter puts nothing down
    keys(&mut app, "-");
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_some()), "the grab is still on");
    assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 2.8)).length() < 1e-9);
    // Esc drops the move and what was typed
    let _ = app.update(Message::Escape);
    assert_eq!(app.typed_distance(), None);
    assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 2.8)).length() < 1e-9);
}

#[test]
fn typing_on_a_walls_end_without_an_axis_moves_nothing() {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    grab(&mut app, id, 1);
    keys(&mut app, "2");
    let _ = app.update(Message::MeasureFinish);
    assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 0.0)).length() < 1e-9, "no direction: nothing moves");
    // held to x it does
    keys(&mut app, "x2000");
    let _ = app.update(Message::MeasureFinish);
    assert!((ends(&app, id).1 - DVec3::new(6.0, 0.0, 0.0)).length() < 1e-9, "{:?}", ends(&app, id));
}

#[test]
fn the_top_grip_takes_a_typed_distance() {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let _ = app.update(Message::Edit(EditEvent::Press { index: suite_modeller::shape_handles::TOP_GRIP, add: false }));
    keys(&mut app, "400");
    let _ = app.update(Message::MeasureFinish);
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((height - 3.4).abs() < 1e-9, "{height}");
}
