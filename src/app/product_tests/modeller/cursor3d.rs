#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::cursor3d::*;
use suite_modeller::transform::TransformKind;
use crate::app::App;
use glam::{DVec3, Vec3};

use super::modeller_lib::click;

use suite_modeller::ModelTool;


use suite_modeller::edit::edit_points;

use crate::app::Message;

use crate::viewport::Navigate;

use bim_core::Shape;

use glam::DVec2;

/// A new model in the Modeller, seen from above.
pub fn modelling() -> App {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    app
}

/// Shift and the right button at scene point (x, y) on the ground.
pub fn place(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Cursor3d { x: sx, y: sy, width: 1000.0, height: 800.0 }));
}

pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
    let (p, _) = edit_points(&app.modeller.model.get(bim_core::ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
    (p[0].truncate(), p[1].truncate())
}

#[test]
fn the_cursor_is_placed_shows_and_goes_home() {
    let mut app = modelling();
    assert_eq!(app.modeller.cursor3d, Cursor3d::default());
    assert!(app.cursor3d_overlay().is_some(), "it shows at home too");
    assert!(app.cursor3d_snap().is_none(), "at home it is no snap point");
    place(&mut app, 3.004, 2.0);
    assert_eq!(app.modeller.cursor3d, Cursor3d { at: DVec3::new(3.0, 2.0, 0.0), placed: true, fresh: true });
    assert_eq!(app.cursor3d_overlay().map(|m| m.at), Some(Vec3::new(3.0, 2.0, 0.0)));
    // dragged a little, it moves: where it was does not hold it
    place(&mut app, 3.2, 2.0);
    assert_eq!(app.modeller.cursor3d.at, DVec3::new(3.2, 2.0, 0.0));
    let _ = app.update(Message::Cursor3dHome);
    assert_eq!(app.modeller.cursor3d, Cursor3d::default());
    // not in the Viewer
    app.modeller.in_modeller = false;
    place(&mut app, 3.0, 2.0);
    assert_eq!(app.modeller.cursor3d, Cursor3d::default());
    assert!(app.cursor3d_overlay().is_none());
}

#[test]
fn a_fresh_cursor_is_the_first_point_of_the_next_wall_and_a_snap_point_after() {
    let mut app = modelling();
    place(&mut app, 2.0, 1.0);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    assert_eq!(app.modeller.points, vec![DVec3::new(2.0, 1.0, 0.0)]);
    assert!(!app.modeller.cursor3d.fresh, "spent");
    click(&mut app, 6.0, 1.0);
    assert_eq!(ends(&app, 1), (DVec2::new(2.0, 1.0), DVec2::new(6.0, 1.0)));
    // the tool taken again starts where the user clicks: the cursor is spent
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    assert!(app.modeller.points.is_empty());
    app.set_model_tool(None);
    // a column has one click: the cursor does not place it by itself
    place(&mut app, 7.0, 5.0);
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    assert!(app.modeller.points.is_empty() && app.modeller.cursor3d.fresh);
    // but a click near the cursor lands on it: 0.3 m off is 3 px
    click(&mut app, 7.3, 5.2);
    let column = app.modeller.model.iter().find(|e| matches!(e.shape, Shape::Linear(_))).expect("a column");
    let Shape::Linear(c) = column.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert_eq!(c.start.truncate(), DVec2::new(7.0, 5.0));
}

#[test]
fn enter_takes_the_cursor_as_the_base_of_a_move_and_the_centre_of_a_rotate() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    app.set_model_tool(None);
    app.select_modelled(bim_core::ElementId(1));
    // the cursor on the wall's end; Move, Enter: it goes from there with one click
    place(&mut app, 4.0, 0.0);
    app.begin_transform(TransformKind::Move);
    assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.len()), Some(0));
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.len()), Some(1));
    click(&mut app, 4.0, 2.0);
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, 2.0), DVec2::new(4.0, 2.0)));
    // a second move asks for its base again
    app.begin_transform(TransformKind::Move);
    assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.len()), Some(0));
    let _ = app.update(Message::Escape);
    // Rotate, Enter: about the cursor at (4, 0); from east to north is a quarter turn
    app.select_modelled(bim_core::ElementId(1));
    app.begin_transform(TransformKind::Rotate);
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.clone()), Some(vec![DVec3::new(4.0, 0.0, 0.0)]));
    click(&mut app, 6.0, 0.0);
    click(&mut app, 4.0, 3.0);
    let (a, b) = ends(&app, 1);
    assert!((a - DVec2::new(2.0, -4.0)).length() < 1e-9 && (b - DVec2::new(2.0, 0.0)).length() < 1e-9, "{a} {b}");
}
