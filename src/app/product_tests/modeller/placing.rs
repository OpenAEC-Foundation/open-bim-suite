#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::placing::*;
use crate::app::App;
use bim_core::{Shape};
use glam::{Vec3};
use iced::{Color};


use suite_modeller::ModelTool;

use crate::app::Message;

use crate::viewport::Navigate;

use bim_core::element::PlanarForm;

use bim_core::PlanarDef;

use glam::{DVec2, DVec3};

/// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
pub fn modelling() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app
}

pub fn screen(app: &App, x: f64, y: f64) -> (f32, f32) {
    app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap()
}

pub fn hover(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = screen(app, x, y);
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
}

pub fn click(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = screen(app, x, y);
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

/// The smallest box round the preview's faces.
pub fn bounds(o: &PlacingOverlay) -> (Vec3, Vec3) {
    let all = o.faces.iter().flatten().flatten();
    (all.clone().fold(Vec3::INFINITY, |a, p| a.min(*p)), all.fold(Vec3::NEG_INFINITY, |a, p| a.max(*p)))
}

#[test]
fn a_wall_follows_the_cursor_at_its_full_size_and_is_placed_as_shown() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    hover(&mut app, 0.0, 0.0);
    assert!(app.placing_overlay(Color::BLACK).unwrap().faces.is_empty(), "no body before the first click");
    click(&mut app, 0.0, 0.0);
    // nearly straight: the preview straightens as the click will
    hover(&mut app, 4.0, 0.2);
    let preview = app.placing_overlay(Color::BLACK).unwrap();
    assert_eq!(preview.faces.len(), 6, "a box");
    let (lo, hi) = bounds(&preview);
    assert!((lo - Vec3::new(0.0, -0.1, 0.0)).length() < 1e-5 && (hi - Vec3::new(4.0, 0.1, 3.0)).length() < 1e-5, "{lo} {hi}");
    let shown = app.placing().unwrap();
    click(&mut app, 4.0, 0.2);
    let placed = app.modeller.model.get(bim_core::ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid);
    assert_eq!(placed, shown);
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end, .. }, .. }) = placed else { panic!() };
    assert_eq!(end, DVec2::new(4.0, 0.0));
    // the next wall starts at that end: no length yet, so no body until the cursor moves on
    assert!(app.placing_overlay(Color::BLACK).unwrap().faces.is_empty());
    hover(&mut app, 4.0, 3.0);
    assert_eq!(app.placing_overlay(Color::BLACK).unwrap().faces.len(), 6);
}

#[test]
fn a_column_shows_under_the_cursor_before_a_click_and_esc_takes_the_preview_away() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    hover(&mut app, 2.0, 1.0);
    let (lo, hi) = bounds(&app.placing_overlay(Color::BLACK).unwrap());
    assert!((lo - Vec3::new(1.85, 0.85, 0.0)).length() < 1e-5 && (hi - Vec3::new(2.15, 1.15, 3.0)).length() < 1e-5, "{lo} {hi}");
    let _ = app.update(Message::Escape);
    assert!(app.modeller.tool.is_none());
    assert!(app.placing_overlay(Color::BLACK).is_none());
    // off the viewport: no preview
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    hover(&mut app, 2.0, 1.0);
    let _ = app.update(Message::Navigate(Navigate::HoverOff));
    assert!(app.placing_overlay(Color::BLACK).is_none());
}
