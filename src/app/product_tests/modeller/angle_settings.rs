#![allow(dead_code)]
use super::modeller_lib::{click, modelling};
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use glam::{DVec2, DVec3};
use suite_modeller::snaps::{AxisHold, Snap};
use suite_modeller::*;

/// The point the cursor at scene point `p` is taken to.
fn at(app: &App, p: DVec3) -> DVec3 {
    let (w, h) = (800.0, 600.0);
    let (x, y) = app.on_screen(p, w, h).unwrap();
    app.snapped(p, x, y, w, h)
}

fn near(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 0.02
}

fn walls(app: &App) -> Vec<(DVec2, DVec2)> {
    let grid = app.modeller.model.grid;
    app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)),
        _ => None,
    }).collect()
}

/// A wall tool with its first point at (x, y), single walls or a chain.
fn drawing_from(x: f64, y: f64, chain: bool) -> App {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    app.modeller.placement.chain = chain;
    click(&mut app, x, y);
    app
}

#[test]
fn ortho_holds_the_line_on_the_nearest_step_however_far_the_cursor_is_off() {
    let mut app = drawing_from(0.0, 0.0, true);
    assert!(app.modeller.snaps.ortho);
    // 90 degrees to begin with: 40 degrees off along x is still along x, 80 off is along y
    assert!(near(at(&app, DVec3::new(6.0, 5.0, 0.0)), DVec3::new(6.0, 0.0, 0.0)));
    assert!(near(at(&app, DVec3::new(1.0, 7.0, 0.0)), DVec3::new(0.0, 7.0, 0.0)));
    // steps of 45 degrees: (3, 4) is 53 degrees, so on the diagonal, 7 / sqrt 2 along it
    let _ = app.update(Message::AngleStep(45.0));
    assert!(near(at(&app, DVec3::new(3.0, 4.0, 0.0)), DVec3::new(3.5, 3.5, 0.0)));
    // far off, nearly upright: onto the y axis, not within a few degrees only
    assert!(near(at(&app, DVec3::new(0.5, 10.0, 0.0)), DVec3::new(0.0, 10.0, 0.0)));
    // steps of 30: 100 degrees is 90
    let _ = app.update(Message::AngleStep(30.0));
    let p = at(&app, DVec3::new(-1.0, 5.5, 0.0));
    assert!(p.x.abs() < 0.02, "{p}");
    // a step typed in the status bar: 22.5 degrees, and 30 degrees is held to it
    let _ = app.update(Message::AngleStepText("22,5".into()));
    assert_eq!(app.modeller.angles.step, 22.5);
    let p = at(&app, DVec3::new(10.0 * 30f64.to_radians().cos(), 10.0 * 30f64.to_radians().sin(), 0.0));
    let held = (p.y).atan2(p.x).to_degrees();
    assert!((held - 22.5).abs() < 0.2, "{held}");
    // text that is no step leaves the step alone
    let _ = app.update(Message::AngleStepText("abc".into()));
    assert_eq!(app.modeller.angles.step, 22.5);
    // a preset picked takes the text away
    let _ = app.update(Message::AngleStep(45.0));
    assert!(app.modeller.angle_text.is_none() && app.modeller.angles.step == 45.0);
}

#[test]
fn shift_holds_the_line_for_the_moment_and_ortho_off_leaves_it_free() {
    let mut app = drawing_from(0.0, 0.0, true);
    app.modeller.snaps.toggle(Snap::Ortho);
    let free = DVec3::new(5.0, 1.34, 0.0);
    assert!(near(at(&app, free), free));
    app.modifiers = iced::keyboard::Modifiers::SHIFT;
    assert!(near(at(&app, free), DVec3::new(5.0, 0.0, 0.0)), "Shift holds it on the step");
    app.modifiers = iced::keyboard::Modifiers::empty();
    assert!(near(at(&app, free), free));
}

#[test]
fn the_steps_count_from_the_last_segment_when_asked() {
    // a chain: first wall to (4, 3), 36.87 degrees; the next one counts from there
    let mut app = drawing_from(0.0, 0.0, true);
    app.modeller.snaps.toggle(Snap::Ortho);
    click(&mut app, 4.0, 3.0);
    assert!(app.modeller.last_heading.is_some_and(|h| (h - 3f64.atan2(4.0).to_degrees()).abs() < 1e-9));
    app.modeller.snaps.toggle(Snap::Ortho);
    let _ = app.update(Message::AngleFromLast);
    assert!(app.modeller.angles.from_last);
    // 90 degree steps from that segment: 36.87, 126.87 (up and to the left), and so on
    let held = at(&app, DVec3::new(3.0, 11.0, 0.0));
    let d = held - DVec3::new(4.0, 3.0, 0.0);
    let heading = d.y.atan2(d.x).to_degrees();
    assert!((heading - 126.87).abs() < 0.3, "{heading}");
    assert!((d.length() - 7.0).abs() < 0.05, "{}", d.length());
    // from the x axis again
    let _ = app.update(Message::AngleFromLast);
    assert!(near(at(&app, DVec3::new(3.0, 11.0, 0.0)), DVec3::new(4.0, 11.0, 0.0)));
    // the readout counts the angle the way the setting says
    app.modeller.cursor = Some(DVec3::new(4.0, 7.0, 0.0));
    assert_eq!(app.tool_readout().as_deref(), Some("4000 mm  90.0°"));
    let _ = app.update(Message::AngleFromLast);
    let shown = app.tool_readout().unwrap();
    assert!(shown.ends_with("53.1°"), "{shown}");
}

#[test]
fn a_new_run_has_no_last_segment_to_count_from() {
    let mut app = drawing_from(0.0, 0.0, false);
    click(&mut app, 4.0, 3.0);
    assert!(app.modeller.last_heading.is_none());
    app.modeller.placement.chain = true;
    click(&mut app, 0.0, 20.0);
    click(&mut app, 5.0, 20.0);
    assert!(app.modeller.last_heading.is_some_and(|h| h.abs() < 1e-9));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.last_heading.is_none());
}

#[test]
fn x_and_y_hold_the_line_to_an_axis_until_pressed_again_or_clicked() {
    let mut app = drawing_from(2.0, 3.0, true);
    app.modeller.snaps.toggle(Snap::Ortho);
    let free = DVec3::new(8.0, 7.0, 0.0);
    app.tool_axis('x');
    assert_eq!(app.modeller.axis_hold, Some(AxisHold::X));
    assert!(near(at(&app, free), DVec3::new(8.0, 3.0, 0.0)));
    app.tool_axis('y');
    assert!(near(at(&app, free), DVec3::new(2.0, 7.0, 0.0)));
    // the same key again lets go
    app.tool_axis('y');
    assert!(app.modeller.axis_hold.is_none());
    assert!(near(at(&app, free), free));
    // the hold ends with the click
    app.tool_axis('x');
    click(&mut app, 8.0, 7.0);
    assert_eq!(walls(&app), [(DVec2::new(2.0, 3.0), DVec2::new(8.0, 3.0))]);
    assert!(app.modeller.axis_hold.is_none());
    // nothing to hold while no tool draws
    app.set_model_tool(None);
    app.tool_axis('x');
    assert!(app.modeller.axis_hold.is_none());
}

#[test]
fn a_typed_angle_next_to_the_typed_length_places_the_wall_that_way() {
    let mut app = drawing_from(1.0, 1.0, false);
    for c in "2000".chars() {
        assert!(app.tool_digit(c));
    }
    assert!(app.tool_digit('<') && !app.tool_digit('<'), "one angle only");
    assert!(app.tool_digit('-'), "a minus right after the < is the angle's");
    assert!(!app.tool_digit('-'), "and only there");
    for c in "45".chars() {
        assert!(app.tool_digit(c));
    }
    assert_eq!(app.tool_readout().as_deref(), Some("2000 mm  <-45°"));
    let _ = app.update(Message::MeasureFinish);
    let (a, b) = walls(&app)[0];
    let r = 2.0 / 2f64.sqrt();
    assert!((a - DVec2::new(1.0, 1.0)).length() < 1e-9 && (b - DVec2::new(1.0 + r, 1.0 - r)).length() < 1e-9, "{a} {b}");
    // an angle alone keeps the cursor's distance
    let mut app = drawing_from(0.0, 0.0, false);
    app.modeller.cursor = Some(DVec3::new(3.0, 4.0, 0.0));
    for c in "<90".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    let (_, b) = walls(&app)[0];
    assert!((b - DVec2::new(0.0, 5.0)).length() < 1e-9, "{b}");
    // Backspace takes the angle back digit by digit, Esc drops it all
    let mut app = drawing_from(0.0, 0.0, false);
    for c in "500<30".chars() {
        app.tool_digit(c);
    }
    let _ = app.update(Message::DeletePicked);
    assert_eq!(app.modeller.length_typed, "500<3");
    let _ = app.update(Message::Escape);
    assert!(app.modeller.length_typed.is_empty());
}

#[test]
fn a_typed_angle_counts_from_the_last_segment_when_the_setting_says_so() {
    // the last wall ran along y; 90 degrees from it turns left, to the west
    let mut app = drawing_from(0.0, 0.0, true);
    click(&mut app, 0.0, 3.0);
    let _ = app.update(Message::AngleFromLast);
    for c in "1000<90".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    let (a, b) = walls(&app)[1];
    assert!((a - DVec2::new(0.0, 3.0)).length() < 1e-9 && (b - DVec2::new(-1.0, 3.0)).length() < 1e-9, "{a} {b}");
}

#[test]
fn all_snaps_off_for_one_click_takes_the_point_as_it_is_and_then_goes_back() {
    let mut app = drawing_from(0.0, 0.0, false);
    let free = DVec3::new(5.0, 1.34, 0.0);
    assert!(near(at(&app, free), DVec3::new(5.0, 0.0, 0.0)), "Ortho holds it");
    let _ = app.update(Message::SnapsOffOnce);
    assert!(app.modeller.snaps_off_once);
    assert!(near(at(&app, free), free), "no snap holds it");
    click(&mut app, 5.0, 1.34);
    assert!(!app.modeller.snaps_off_once, "one click only");
    let (_, b) = walls(&app)[0];
    assert!((b - DVec2::new(5.0, 1.34)).length() < 0.02, "{b}");
    // the switch pressed twice before the click: back to what it was
    click(&mut app, 0.0, 10.0);
    let _ = app.update(Message::SnapsOffOnce);
    let _ = app.update(Message::SnapsOffOnce);
    assert!(near(at(&app, free + DVec3::new(0.0, 10.0, 0.0)), DVec3::new(5.0, 10.0, 0.0)));
}
