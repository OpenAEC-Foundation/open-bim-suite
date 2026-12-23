//! Extra lines in an open sketch, and selecting lines of it.
use super::modeller_lib::modelling;
use super::sketch::{click, floor, seg, slab_of, type_keys};
use crate::app::{App, Message};
use crate::viewport::Navigate;
use crate::app::kinds::modeller::edit::EditEvent;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};
use iced::Color;
use openaec_ui::Language;
use suite_modeller::sketch::*;
use suite_modeller::*;

/// A plain wall 4 m long and 3 m high, its face open as a sketch and seen from the front.
fn wall() -> (App, ElementId) {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::new(1.0, 1.0), end: DVec2::new(5.0, 1.0), base: 0.0, height: 3.0 };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    let _ = app.update(Message::SketchEdit);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    (app, id)
}

fn openings(app: &App, id: ElementId) -> Vec<bim_core::Opening> {
    let Shape::Planar(PlanarDef { openings, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    openings
}

/// A click on the point (x, y) of the open sketch, wherever its plane stands.
fn click_on(app: &mut App, x: f64, y: f64, add: bool) {
    let p = app.modeller.sketch.as_ref().unwrap().lift(DVec2::new(x, y));
    let (sx, sy) = app.on_screen(p, 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add }));
}

fn chosen(app: &App) -> Vec<usize> {
    app.modeller.sketch.as_ref().unwrap().chosen()
}

/// A box over the plane of the open sketch from the point `from` to the point `to`, as dragged.
fn drag_box(app: &mut App, from: (f64, f64), to: (f64, f64), add: bool) {
    let screen = |app: &App, (x, y): (f64, f64)| {
        let p = app.modeller.sketch.as_ref().unwrap().lift(DVec2::new(x, y));
        app.on_screen(p, 1000.0, 800.0).unwrap()
    };
    let (a, b) = (screen(app, from), screen(app, to));
    let _ = app.update(Message::Navigate(Navigate::Box { x0: a.0, y0: a.1, x1: b.0, y1: b.1, width: 1000.0, height: 800.0, done: true, add }));
}

#[test]
fn a_closed_loop_drawn_inside_the_face_of_a_wall_becomes_an_opening_in_one_step() {
    let (mut app, id) = wall();
    type_keys(&mut app, "rc");
    click_on(&mut app, 1.5, 0.9, false);
    click_on(&mut app, 2.5, 2.1, false);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 8, "the outline and the rectangle");
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    let made = openings(&app, id);
    assert_eq!(made.len(), 1);
    assert!((made[0].along - 1.5).abs() < 0.02 && (made[0].sill - 0.9).abs() < 0.02 && (made[0].width - 1.0).abs() < 0.03 && (made[0].height - 1.2).abs() < 0.03, "{:?}", made[0]);
    let _ = app.update(Message::Undo);
    assert!(openings(&app, id).is_empty(), "one Undo takes the opening back");
}

#[test]
fn lines_that_do_not_close_in_the_face_of_a_wall_are_told_and_the_wall_stays() {
    let (mut app, id) = wall();
    let before = app.modeller.model.get(id).unwrap().clone();
    type_keys(&mut app, "li");
    click_on(&mut app, 1.5, 1.0, false);
    click_on(&mut app, 2.5, 1.5, false);
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Escape);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 5);
    let _ = app.update(Message::EditMode);
    let sketch = app.modeller.sketch.as_ref().expect("the sketch stays open");
    assert_eq!(sketch.error, Some(SketchError::Gap));
    assert!(app.sketch_hint(Language::English).unwrap().contains("not closed"));
    assert_eq!(app.modeller.model.get(id).unwrap().shape, before.shape, "the wall as it was");
    // the loose line selected and removed: the face finishes
    click_on(&mut app, 2.0, 1.25, false);
    assert_eq!(chosen(&app), vec![4]);
    let _ = app.update(Message::DeletePicked);
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
}

#[test]
fn a_closed_loop_inside_a_slab_is_a_hole_and_a_loose_line_is_told() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditMode);
    type_keys(&mut app, "rc");
    click(&mut app, 1.0, 1.0);
    click(&mut app, 2.0, 2.0);
    type_keys(&mut app, "li");
    // (a click near a corner or a line lands on it: the points are given in metres)
    let _ = app.sketch_place_at(DVec2::new(3.0, 1.0));
    let _ = app.sketch_place_at(DVec2::new(3.5, 2.0));
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::EditMode);
    let sketch = app.modeller.sketch.as_ref().expect("a loose line keeps the sketch open");
    assert_eq!(sketch.error, Some(SketchError::Gap));
    assert!(app.sketch_hint(Language::English).unwrap().contains("not closed"));
    let (outline, holes, _) = slab_of(&app, id);
    assert_eq!((outline.len(), holes.len()), (4, 0), "the slab as it was");
    // a line that starts in a corner of the outline makes a branch there: told as well
    let last = app.modeller.sketch.as_ref().unwrap().segments.len() - 1;
    app.modeller.sketch.as_mut().unwrap().segments[last] = seg((0.0, 0.0), (0.5, 2.0));
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::Branch));
    // the loose line selected and removed, the loop becomes a hole in one step
    app.modeller.sketch.as_mut().unwrap().choose(vec![last]);
    let _ = app.update(Message::DeletePicked);
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    let (outline, holes, _) = slab_of(&app, id);
    assert_eq!((outline.len(), holes.len()), (4, 1));
    let _ = app.update(Message::Undo);
    assert_eq!(slab_of(&app, id).1.len(), 0, "one Undo takes the hole back");
}

#[test]
fn a_click_selects_a_line_shift_adds_or_removes_one_and_a_click_on_nothing_lets_go() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    click(&mut app, 2.0, 0.0);
    assert_eq!(chosen(&app), vec![0]);
    click_on(&mut app, 4.0, 1.5, true);
    assert_eq!(chosen(&app), vec![0, 1]);
    click_on(&mut app, 2.0, 0.0, true);
    assert_eq!(chosen(&app), vec![1], "Shift on a selected line takes it out");
    click_on(&mut app, 2.0, 3.0, false);
    assert_eq!(chosen(&app), vec![2], "a click alone selects that line only");
    click(&mut app, 2.0, 1.5);
    assert!(chosen(&app).is_empty());
    // the lines selected show lit, one after the other
    click_on(&mut app, 2.0, 0.0, false);
    click_on(&mut app, 2.0, 3.0, true);
    let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert_eq!(overlay.selected_sketch_line.unwrap().len(), 5, "two lines of two points, and a gap");
}

#[test]
fn a_box_selects_the_lines_by_the_direction_it_is_drawn_in_and_shift_adds() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    let start = app.on_screen(DVec3::new(-0.5, -0.5, 0.0), 1000.0, 800.0).unwrap().0;
    let end = app.on_screen(DVec3::new(4.5, 0.5, 0.0), 1000.0, 800.0).unwrap().0;
    let (left_to_right, right_to_left) = if start < end { (((-0.5, -0.5), (4.5, 0.5)), ((4.5, 0.5), (-0.5, -0.5))) } else { (((4.5, 0.5), (-0.5, -0.5)), ((-0.5, -0.5), (4.5, 0.5))) };
    // about two corners: those two and the line between them, not the lines that leave there
    drag_box(&mut app, left_to_right.0, left_to_right.1, false);
    assert_eq!(chosen(&app), vec![0]);
    // over no corner, as the model's own box selection: from left to right it takes what it touches
    let (mut from, mut to) = (left_to_right.0, left_to_right.1);
    (from.1, to.1) = (1.0, 2.0);
    drag_box(&mut app, from, to, false);
    assert_eq!(chosen(&app), vec![1, 3]);
    // from right to left only what lies wholly inside it
    drag_box(&mut app, right_to_left.0, right_to_left.1, false);
    assert_eq!(chosen(&app), vec![0]);
    // Shift adds, a box over nothing lets go
    drag_box(&mut app, (4.5, 3.5), (-0.5, 2.5), true);
    assert_eq!(chosen(&app), vec![0, 2]);
    drag_box(&mut app, (8.0, 8.0), (9.0, 9.0), false);
    assert!(chosen(&app).is_empty());
}

#[test]
fn a_corner_dragged_in_the_face_of_a_wall_lands_on_what_is_there() {
    let (mut app, _) = wall();
    // a second wall across the end of the face, its side at 4.4 m along it and its top at 2.5 m
    let form = PlanarForm::Wall { start: DVec2::new(5.5, -1.0), end: DVec2::new(5.5, 3.0), base: 0.0, height: 2.5 };
    app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    // near enough to see centimetres
    app.camera.distance /= 10.0;
    let corner = |app: &App| app.modeller.sketch.as_ref().unwrap().vertex.unwrap();
    let index = app.modeller.sketch.as_ref().unwrap().points().iter().position(|p| p.distance(DVec2::new(4.0, 3.0)) < 1e-6).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
    let mut drag = |x: f64, y: f64| {
        let p = app.modeller.sketch.as_ref().unwrap().lift(DVec2::new(x, y));
        let (x, y) = app.on_screen(p, 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
        corner(&app)
    };
    // on the corner of the other wall, twice: it stays there
    for (x, y) in [(4.42, 2.52), (4.39, 2.49)] {
        assert!(drag(x, y).distance(DVec2::new(4.4, 2.5)) < 1e-9, "{}", drag(x, y));
    }
    // on its side, and level with the other top corner
    assert!((drag(4.42, 1.3).x - 4.4).abs() < 1e-9);
    assert!((drag(3.0, 2.98).y - 3.0).abs() < 1e-9);
    // on another corner of the outline, and away again
    assert_eq!(drag(0.02, 2.98), DVec2::new(0.0, 3.0));
    assert_eq!(drag(0.01, 2.99), DVec2::new(0.0, 3.0));
    // over nothing it stays free
    assert!(drag(3.0, 1.7).distance(DVec2::new(3.0, 1.7)) < 0.011);
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Edit(EditEvent::Release));
    // moved with G it lands on the same: both top corners, by a box, up to the other wall's top
    drag_box(&mut app, (-0.3, 2.6), (4.3, 3.4), false);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().corners.len(), 2);
    let hover = |app: &mut App, x: f64, y: f64| {
        let p = app.modeller.sketch.as_ref().unwrap().lift(DVec2::new(x, y));
        let (x, y) = app.on_screen(p, 1000.0, 800.0).unwrap();
        app.sketch_hover(x, y, 1000.0, 800.0);
    };
    hover(&mut app, 2.0, 1.0);
    let _ = app.update(Message::EditKey('g'));
    let start = app.modeller.sketch.as_ref().unwrap().cursor.unwrap();
    hover(&mut app, start.x + 0.39, start.y - 0.48);
    let _ = app.update(Message::MeasureFinish);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.segments[1].b.distance(DVec2::new(4.4, 2.5)) < 1e-9 && sketch.segments[2].b.distance(DVec2::new(0.4, 2.5)) < 1e-9, "{:?}", sketch.segments);
    assert_eq!((sketch.segments[0].a, sketch.segments[0].b), (DVec2::ZERO, DVec2::new(4.0, 0.0)), "the foot stays");
}

#[test]
fn two_corners_selected_move_and_the_others_stay() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    let points = app.modeller.sketch.as_ref().unwrap().points();
    let at = |x: f64, y: f64| points.iter().position(|p| p.distance(DVec2::new(x, y)) < 1e-6).unwrap();
    let moved = |app: &App| {
        let s = &app.modeller.sketch.as_ref().unwrap().segments;
        [s[0].a, s[0].b, s[2].a, s[2].b]
    };
    let still = [DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
    // both by a box, then by a click and a Shift click: G takes these two alone
    for by_box in [true, false] {
        if by_box {
            drag_box(&mut app, (-0.5, -0.5), (4.5, 0.5), false);
        } else {
            let _ = app.update(Message::Edit(EditEvent::Press { index: at(0.0, 0.0), add: false }));
            let _ = app.update(Message::Edit(EditEvent::Release));
            let _ = app.update(Message::Edit(EditEvent::Press { index: at(4.0, 0.0), add: true }));
            let _ = app.update(Message::Edit(EditEvent::Release));
        }
        let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!(overlay.picked.iter().filter(|p| **p).count(), 2);
        assert_eq!((overlay.selected_sketch_line.unwrap().len(), overlay.fading.len()), (2, 2), "the line between is lit, its neighbours fade");
        for c in "gy-1".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(moved(&app), [DVec2::new(0.0, -1.0), DVec2::new(4.0, -1.0), still[0], still[1]]);
        assert_eq!(app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap().picked.iter().filter(|p| **p).count(), 2, "still selected");
        for c in "gy1".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(moved(&app), [DVec2::ZERO, DVec2::new(4.0, 0.0), still[0], still[1]]);
        let _ = app.update(Message::Escape);
        assert!(app.modeller.sketch.as_ref().unwrap().marked().is_empty());
    }
}

#[test]
fn esc_clears_the_selection_and_the_sketch_stays_then_it_leaves() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    click(&mut app, 2.0, 0.0);
    click_on(&mut app, 2.0, 3.0, true);
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.is_some() && chosen(&app).is_empty());
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.is_none());
}

#[test]
fn delete_removes_every_line_selected() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    click(&mut app, 2.0, 0.0);
    click_on(&mut app, 2.0, 3.0, true);
    let _ = app.update(Message::DeletePicked);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!(sketch.segments, vec![seg((4.0, 0.0), (4.0, 3.0)), seg((0.0, 3.0), (0.0, 0.0))]);
    assert!(sketch.chosen().is_empty());
}

#[test]
fn g_moves_the_whole_selection_and_co_copies_it() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    click(&mut app, 2.0, 0.0);
    click_on(&mut app, 2.0, 3.0, true);
    for c in "gx0,5".chars() {
        let _ = app.update(Message::EditKey(c));
    }
    let lines = app.modeller.sketch.as_ref().unwrap().segments.clone();
    assert_eq!((lines[0].a.x, lines[0].b.x, lines[2].a.x, lines[2].b.x), (0.5, 4.5, 4.5, 0.5), "the bottom line and the top line both went");
    let _ = app.update(Message::Escape);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments[0], seg((0.0, 0.0), (4.0, 0.0)), "Esc puts it back");
    // copied: from a base point to a target, both lines, which are what is selected then
    type_keys(&mut app, "co");
    click_on(&mut app, 2.0, 1.5, false);
    click_on(&mut app, 2.0, 2.5, false);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!(sketch.segments.len(), 6);
    assert_eq!(sketch.chosen(), vec![4, 5]);
    for (copy, original) in [(4, 0), (5, 2)] {
        let (c, o) = (sketch.segments[copy], sketch.segments[original]);
        assert!(c.a.distance(o.a + DVec2::Y) < 0.02 && c.b.distance(o.b + DVec2::Y) < 0.02, "{c:?} {o:?}");
    }
}

#[test]
fn picking_a_line_by_its_place_replaces_the_selection() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    click(&mut app, 2.0, 0.0);
    click_on(&mut app, 2.0, 3.0, true);
    assert_eq!(app.sketch_pick_line(1, None), Ok(4));
    assert_eq!(chosen(&app), vec![1]);
}
