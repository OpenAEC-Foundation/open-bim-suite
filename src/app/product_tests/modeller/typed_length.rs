#![allow(dead_code)]
use suite_modeller::*;
use glam::DVec3;


use super::modeller_lib::{click, modelling};

use suite_modeller::ModelTool;

use crate::app::Message;

use bim_core::element::PlanarForm;

use bim_core::{PlanarDef, Shape};

use glam::DVec2;

#[test]
fn a_length_typed_after_the_first_click_places_the_wall_that_long_the_way_the_cursor_points() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    assert!(!app.tool_digit('3'), "nothing to type a length for before the first click");
    click(&mut app, 1.0, 1.0);
    // the cursor points north; 3600 typed, a digit taken back and typed again
    app.modeller.cursor = Some(DVec3::new(1.0, 2.5, 0.0));
    assert_eq!(app.tool_readout().as_deref(), Some("1500 mm  90.0°"));
    for c in "3609".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::DeletePicked);
    assert!(app.tool_digit('0'));
    assert_eq!(app.tool_readout().as_deref(), Some("3600 mm"));
    let _ = app.update(Message::MeasureFinish);
    let ends = |app: &crate::app::App, k: usize| match app.modeller.model.iter().nth(k).map(|e| e.shape_in_project(&app.modeller.model.grid)) {
        Some(Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. })) => (start, end),
        other => panic!("{other:?}"),
    };
    let (a, b) = ends(&app, 0);
    assert!((a - DVec2::new(1.0, 1.0)).length() < 1e-9 && (b - DVec2::new(1.0, 4.6)).length() < 1e-9, "{a} {b}");
    // the chain goes on from its end: east, 2 m
    app.modeller.cursor = Some(DVec3::new(3.0, 4.6, 0.0));
    for c in "2000".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    let (a, b) = ends(&app, 1);
    assert!((a - DVec2::new(1.0, 4.6)).length() < 1e-9 && (b - DVec2::new(3.0, 4.6)).length() < 1e-9, "{a} {b}");
    // Esc drops what is typed and keeps the tool drawing
    assert!(app.tool_digit('5'));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.length_typed.is_empty() && app.tool_drawing());
    // a grid line takes a typed length too, and its tool stays on as after a click
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Escape);
    app.toggle_grid_tool();
    app.modeller.points.push(DVec3::new(0.0, -2.0, 0.0));
    app.modeller.cursor = Some(DVec3::new(0.0, 5.0, 0.0));
    for c in "9000".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    let line = app.modeller.model.grids()[0].clone();
    assert!((line.end - DVec2::new(0.0, 7.0)).length() < 1e-9 && app.modeller.grid_tool, "{line:?}");
}

#[test]
fn the_points_of_a_grid_line_are_placed_in_metres_as_the_remote_does() {
    let mut app = modelling();
    app.annotates = true;
    app.modeller.in_modeller = true;
    app.toggle_grid_tool();
    // the first point starts the line, the second ends it; the tool waits for the next
    let first = app.place_model_point(-5.0, -3.0, None, None).expect("the grid tool takes a point");
    assert_eq!(first["started"], true, "{first}");
    assert!(app.modeller.model.grids().is_empty());
    let second = app.place_model_point(8.0, -3.0, None, None).expect("and the end");
    assert_eq!(second["grid_line"], 0, "{second}");
    let line = app.modeller.model.grids()[0].clone();
    assert!((line.start - DVec2::new(-5.0, -3.0)).length() < 1e-9 && (line.end - DVec2::new(8.0, -3.0)).length() < 1e-9, "{line:?}");
    assert!(app.modeller.grid_tool);
}

#[test]
fn the_preview_of_a_grid_line_and_a_wall_ends_at_the_length_typed() {
    let mut app = modelling();
    // a grid line from (0, -2): the cursor lies far north, 9000 typed, the preview ends there
    app.toggle_grid_tool();
    app.modeller.points.push(DVec3::new(0.0, -2.0, 0.0));
    app.modeller.cursor = Some(DVec3::new(0.0, 5.0, 0.0));
    let end = |app: &crate::app::App| app.placing_overlay(iced::Color::BLACK).unwrap().faces[0][0][1];
    assert_eq!(end(&app).y, 5.0, "without a length the line goes to the cursor");
    for c in "9000".chars() {
        assert!(app.tool_digit(c));
    }
    assert!((end(&app) - glam::Vec3::new(0.0, 7.0, 0.0)).length() < 1e-5, "{}", end(&app));
    // an angle typed turns it: 3000 at 90 degrees from the point
    app.modeller.length_typed = "3000<0".into();
    let turned = end(&app);
    assert!((turned - glam::Vec3::new(3.0, -2.0, 0.0)).length() < 1e-4, "{turned}");
    // what Enter places is what was shown
    app.modeller.length_typed = "9000".into();
    let shown = end(&app);
    let _ = app.update(Message::MeasureFinish);
    let line = app.modeller.model.grids()[0].clone();
    assert!((line.end.as_vec2() - shown.truncate()).length() < 1e-5, "{line:?} {shown}");
    // a wall's body follows the typed length too
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 1.0, 1.0);
    app.modeller.cursor = Some(DVec3::new(2.0, 1.0, 0.0));
    let width = |app: &crate::app::App| {
        let o = app.placing_overlay(iced::Color::BLACK).unwrap();
        let all: Vec<glam::Vec3> = o.faces.iter().flatten().flatten().copied().collect();
        all.iter().map(|p| p.x).fold(f32::MIN, f32::max) - all.iter().map(|p| p.x).fold(f32::MAX, f32::min)
    };
    assert!((width(&app) - 1.0).abs() < 1e-4);
    for c in "4000".chars() {
        assert!(app.tool_digit(c));
    }
    assert!((width(&app) - 4.0).abs() < 1e-4, "{}", width(&app));
}
