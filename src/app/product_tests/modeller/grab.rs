#![allow(dead_code)]
use suite_modeller::*;
use crate::app::App;
use bim_core::{ElementId, Shape};
use glam::DVec3;
use openaec_ui::Language;

use super::modeller_lib::click;

use suite_modeller::ModelTool;


use suite_modeller::edit::edit_points;

use suite_modeller::keys::ModelKey;

use crate::app::Message;

use crate::viewport::Navigate;

use glam::DVec2;

/// A new model in the Modeller, seen from above, with a wall from (0, 0) to (4, 0), selected.
pub fn wall_selected() -> App {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    app.set_model_tool(None);
    app.keep_model_history();
    app.select_modelled(ElementId(1));
    app
}

pub fn hover(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
}

pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
    let (p, _) = edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
    (p[0].truncate(), p[1].truncate())
}

pub fn near(a: (DVec2, DVec2), b: [(f64, f64); 2]) -> bool {
    (a.0 - DVec2::new(b[0].0, b[0].1)).length() < 1e-9 && (a.1 - DVec2::new(b[1].0, b[1].1)).length() < 1e-9
}

#[test]
fn g_grabs_the_selection_which_follows_the_cursor_until_a_click() {
    let mut app = wall_selected();
    let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
    assert!(app.modeller.grab.is_some() && app.modeller.transform.is_none(), "a grab, not Move's two clicks");
    // where the cursor first is, is where the move starts; from there it follows
    hover(&mut app, 6.0, 5.0);
    assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]));
    hover(&mut app, 7.0, 7.5);
    assert!(near(ends(&app, 1), [(1.0, 2.5), (5.0, 2.5)]), "{:?}", ends(&app, 1));
    hover(&mut app, 6.5, 6.0);
    assert!(near(ends(&app, 1), [(0.5, 1.0), (4.5, 1.0)]), "always from where it was, not step on step");
    // a click puts it down: the grab ends, one step to take back
    click(&mut app, 6.5, 6.0);
    assert!(app.modeller.grab.is_none());
    assert!(near(ends(&app, 1), [(0.5, 1.0), (4.5, 1.0)]));
    assert_eq!(app.selected_modelled(), vec![ElementId(1)]);
    let _ = app.update(Message::Undo);
    assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]), "one step back: {:?}", ends(&app, 1));
}

#[test]
fn an_axis_holds_the_move_a_typed_distance_sets_it_and_esc_puts_it_back() {
    let mut app = wall_selected();
    let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
    hover(&mut app, 2.0, 2.0);
    // held to y: the cursor's way along x counts for nothing
    let _ = app.update(Message::EditKey('y'));
    hover(&mut app, 5.0, 3.5);
    assert!(near(ends(&app, 1), [(0.0, 1.5), (4.0, 1.5)]), "{:?}", ends(&app, 1));
    // 2.4 typed: that far along y, whatever the cursor does; Backspace takes a character back
    for c in "2400,5".chars() {
        let _ = app.update(Message::EditKey(c));
    }
    let _ = app.update(Message::DeletePicked);
    hover(&mut app, 9.0, 9.0);
    assert!(near(ends(&app, 1), [(0.0, 2.4), (4.0, 2.4)]), "{:?}", ends(&app, 1));
    assert!(app.grab_hint(Language::English).unwrap().ends_with(" · Y · 2400, mm"));
    // Esc: back where it was, nothing to take back
    let _ = app.update(Message::Escape);
    assert!(app.modeller.grab.is_none());
    assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]));
    assert_eq!(app.selected_modelled(), vec![ElementId(1)], "it stays selected");
    // again, held to x and typed, put down with Enter
    let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
    for c in "x-1500".chars() {
        let _ = app.update(Message::EditKey(c));
    }
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.grab.is_none());
    assert!(near(ends(&app, 1), [(-1.5, 0.0), (2.5, 0.0)]), "{:?}", ends(&app, 1));
    let _ = app.update(Message::Undo);
    assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]));
}

#[test]
fn in_an_elevation_the_grab_moves_along_the_view_and_up_and_down() {
    let mut app = wall_selected();
    // from the front: x runs across the view, z up; y is the view's depth
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let at = |app: &App, x: f64, z: f64| app.on_screen(DVec3::new(x, 0.0, z), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
    for (x, z) in [(1.0, 0.5), (2.5, 1.7)] {
        let (sx, sy) = at(&app, x, z);
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    }
    let base = |app: &App| match app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { base, .. }, .. }) => base,
        _ => panic!(),
    };
    assert!(near(ends(&app, 1), [(1.5, 0.0), (5.5, 0.0)]), "{:?}", ends(&app, 1));
    assert!((base(&app) - 1.2).abs() < 1e-9, "{}", base(&app));
    // held to z: only up and down
    let _ = app.update(Message::EditKey('z'));
    let (sx, sy) = at(&app, 4.0, 0.9);
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]) && (base(&app) - 0.4).abs() < 1e-9, "{:?} {}", ends(&app, 1), base(&app));
    let _ = app.update(Message::MeasureFinish);
    let _ = app.update(Message::Undo);
    assert!((base(&app)).abs() < 1e-9, "one step back");
}

#[test]
fn in_an_elevation_a_walls_end_grip_moves_along_the_view_and_keeps_its_height() {
    use suite_modeller::edit::EditEvent;
    let mut app = wall_selected();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let (sx, sy) = app.on_screen(DVec3::new(6.0, 0.0, 2.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    assert!(near(ends(&app, 1), [(0.0, 0.0), (6.0, 0.0)]), "{:?}", ends(&app, 1));
    let (p, _) = edit_points(&app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid));
    assert!(p[0].z.abs() < 1e-9 && p[1].z.abs() < 1e-9, "the wall stays on its base");
}

#[test]
fn with_nothing_selected_g_grabs_nothing() {
    let mut app = wall_selected();
    let _ = app.update(Message::Escape);
    assert!(app.selected_modelled().is_empty());
    let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
    assert!(app.modeller.grab.is_none());
}
