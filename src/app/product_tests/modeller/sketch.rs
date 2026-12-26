#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::sketch::*;
use suite_modeller::edit::{EditEvent};
use crate::app::App;
use bim_core::element::{bowed, PlanarForm};
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};
use iced::Color;
use openaec_ui::Language;
use std::f64::consts::{PI};

use super::modeller_lib::modelling;


use crate::app::Message;

use crate::viewport::Navigate;

pub fn seg(a: (f64, f64), b: (f64, f64)) -> Segment {
    Segment::line(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
}

pub fn near(a: &[Segment], b: &[Segment]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(s, o)| s.a.distance(o.a) < 1e-9 && s.b.distance(o.b) < 1e-9 && (s.bulge - o.bulge).abs() < 1e-9)
}

/// A floor 4 × 3 m with its top at 0, selected.
pub fn floor() -> (App, ElementId) {
    let mut app = modelling();
    let outline = vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
    let shape = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None });
    let id = app.add_element("Floor", None, shape).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    (app, id)
}

/// A click on the point of the sketch's plane (the ground when no sketch is open) under (x, y).
pub fn click(app: &mut App, x: f64, y: f64) {
    let z = app.modeller.sketch.as_ref().filter(|s| s.face.is_none()).map_or(0.0, |s| s.top);
    let (sx, sy) = app.on_screen(DVec3::new(x, y, z), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

/// The letters typed in the sketch, one after the other: a tool is two (LI, TR ...).
pub fn type_keys(app: &mut App, keys: &str) {
    for c in keys.chars() {
        let _ = app.update(Message::EditKey(c));
    }
}

/// The outline, the openings and the bulges of floor `id`.
pub fn slab_of(app: &App, id: ElementId) -> (Vec<DVec2>, Vec<Vec<DVec2>>, Vec<f64>) {
    let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    (outline, holes, bulges)
}

/// A new project with the Slab tool chosen as from the ribbon: the sketch of a new floor.
pub fn new_floor() -> App {
    let mut app = modelling();
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
    app
}

pub fn slabs(app: &App) -> Vec<ElementId> {
    app.modeller.model.iter().filter(|e| e.class() == "IfcSlab").map(|e| e.id).collect()
}

pub fn stairs(app: &App) -> Vec<ElementId> {
    app.modeller.model.iter().filter(|e| e.class() == "IfcStair").map(|e| e.id).collect()
}

pub fn stair_of(app: &App, id: ElementId) -> (f64, f64, usize, bim_core::StairShape) {
    let Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, height, risers, shape, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    (base, height, risers, shape)
}

pub fn roofs(app: &App) -> Vec<(f64, Option<bim_core::Slope>)> {
    let grid = app.modeller.model.grid;
    let area = |ring: &[DVec2]| (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>().abs() / 2.0;
    app.modeller
        .model
        .iter()
        .filter(|e| e.class() == "IfcRoof")
        .filter_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, slope, .. }, .. }) => Some(((area(&outline) * 1e6).round() / 1e6, slope)),
            _ => None,
        })
        .collect()
}

#[test]
fn tab_from_rotate_picks_the_floor_edge_on_mouse_down() {
    use iced::{mouse, Point, Rectangle, Size};
    use iced::widget::canvas::Program;
    let (mut app, _) = floor();
    let _ = app.update(Message::Transform(suite_modeller::transform::TransformKind::Rotate));
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.transform.is_none());
    let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
    let (x, y) = app.on_screen(DVec3::new(2.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
    let action = overlay.update(&mut Default::default(), &iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Rectangle::new(Point::ORIGIN, Size::new(1000.0, 800.0)), mouse::Cursor::Available(Point::new(x, y))).unwrap();
    let _ = app.update(action.into_inner().0.unwrap());
    assert_eq!(app.modeller.sketch.as_ref().unwrap().picked, Some(0));
    assert_eq!(app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap().selected_sketch_line.unwrap().len(), 2);
}

#[test]
fn co_copies_the_selected_floor_edge_from_the_clicked_base_point() {
    use crate::product::Product;
    use crate::shell::{Msg, Studio};
    use iced::keyboard::{Key, Modifiers};
    use openaec_ui::keyboard::KeyPress;
    let (app, floor) = floor();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio.app.select_modelled(floor);
    let co = |studio: &mut Studio| {
        for key in ["c", "o"] {
            let _ = studio.update(Msg::Key(KeyPress { key: Key::Character(key.into()), modifiers: Modifiers::empty() }));
        }
    };
    studio.app.modeller.cursor3d.fresh = true;
    co(&mut studio);
    let copy = studio.app.modeller.transform.as_ref().unwrap();
    assert_eq!(copy.kind, suite_modeller::transform::TransformKind::Copy);
    assert!(copy.points.is_empty());
    let _ = studio.update(Msg::App(Message::Escape));
    let _ = studio.update(Msg::App(Message::EditMode));
    click(&mut studio.app, 2.0, 0.0);
    let original = studio.app.modeller.sketch.as_ref().unwrap().segments[0];
    studio.app.camera.ortho = false;
    co(&mut studio);
    assert!(!studio.app.camera.ortho);
    click(&mut studio.app, 10.0, 10.0);
    click(&mut studio.app, 12.0, 13.0);
    let sketch = studio.app.modeller.sketch.as_ref().unwrap();
    assert_eq!(sketch.segments.len(), 5);
    assert_eq!(sketch.segments[0], original);
    let copy = sketch.segments[4];
    assert!(copy.a.distance(original.a + DVec2::new(2.0, 3.0)) < MEET);
    assert!(copy.b.distance(original.b + DVec2::new(2.0, 3.0)) < MEET);
}

#[test]
fn shift_holds_a_line_of_the_sketch_straight_on_from_its_last_point() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    let lines = |app: &App| app.modeller.sketch.as_ref().unwrap().segments.len();
    let before = lines(&app);
    type_keys(&mut app, "li");
    // without Shift a line goes where it is clicked, askew as it may be
    click(&mut app, 1.0, 1.0);
    click(&mut app, 3.0, 1.4);
    let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
    assert!(lines(&app) == before + 1 && (s.b - glam::DVec2::new(3.0, 1.4)).length() < 1e-9, "{s:?}");
    // with Shift held the next one runs level from there, as far as the cursor is along it,
    // and the one after it plumb
    let _ = app.update(Message::Modifiers(iced::keyboard::Modifiers::SHIFT));
    click(&mut app, 5.0, 1.9);
    let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
    assert!((s.a - glam::DVec2::new(3.0, 1.4)).length() < 1e-9 && (s.b - glam::DVec2::new(5.0, 1.4)).length() < 1e-9, "{s:?}");
    click(&mut app, 5.6, 5.0);
    let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
    assert!(lines(&app) == before + 3 && (s.b - glam::DVec2::new(5.0, 5.0)).length() < 1e-9, "{s:?}");
    // released, it is free again
    let _ = app.update(Message::Modifiers(iced::keyboard::Modifiers::empty()));
    click(&mut app, 8.0, 6.5);
    let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
    assert!(lines(&app) == before + 4 && (s.b - glam::DVec2::new(8.0, 6.5)).length() < 1e-9, "{s:?}");
}

#[test]
fn a_line_of_the_sketch_drawn_nearly_straight_runs_straight_and_closes_square() {
    let mut app = new_floor();
    // an outline clicked by hand: each corner a little off the line from the one before
    click(&mut app, 1.0, 1.0);
    click(&mut app, 6.0, 1.07);
    click(&mut app, 6.06, 4.0);
    // back to above the first point, a little off level and a little past it: level, and
    // plumb above the first point
    click(&mut app, 1.04, 4.05);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    let points: Vec<DVec2> = sketch.segments.iter().map(|s| s.b).collect();
    let want = [DVec2::new(6.0, 1.0), DVec2::new(6.0, 4.0), DVec2::new(1.0, 4.0)];
    assert_eq!(points.len(), 3);
    for (p, w) in points.iter().zip(want) {
        assert!(p.distance(w) < 1e-9, "{p} for {w}: {points:?}");
    }
    // a line that is meant askew stays askew
    click(&mut app, 3.0, 6.0);
    let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
    assert!(s.b.distance(DVec2::new(3.0, 6.0)) < 1e-9, "{s:?}");
    // and with Ortho off a line goes where it is clicked
    app.modeller.snaps.toggle(suite_modeller::snaps::Snap::Ortho);
    click(&mut app, 7.0, 6.05);
    let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
    assert!(s.b.distance(DVec2::new(7.0, 6.05)) < 1e-9, "{s:?}");
}

#[test]
fn a_rectangle_drawn_on_a_floor_and_trimmed_becomes_its_outline() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.segments.len()), Some(4), "Tab opens the sketch");
    assert!(app.modeller.edit.is_none());
    // a rectangle over the east side: from (3, 1) to (6, 2)
    type_keys(&mut app, "rc");
    click(&mut app, 3.0, 1.0);
    click(&mut app, 6.0, 2.0);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 8);
    // as it is, the two loops cross: the kernel makes no floor of them, the sketch stays
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_some() && app.modeller.refusal.is_some());
    // trim what lies inside: the rectangle's west side with its two stubs, and the floor's
    // east side between them
    type_keys(&mut app, "tr");
    click(&mut app, 3.0, 1.5);
    click(&mut app, 3.5, 1.0);
    click(&mut app, 3.5, 2.0);
    click(&mut app, 4.0, 1.5);
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.sketch.as_ref().map(|s| (s.error, s.segments.clone())));
    let (outline, holes, bulges) = slab_of(&app, id);
    assert_eq!((outline.len(), holes.len(), bulges.len()), (8, 0, 0), "{outline:?}");
    assert!((area2(&outline) - 2.0 * (12.0 + 2.0)).abs() < 1e-9, "the floor and the part of the rectangle outside it");
    assert_eq!(app.selected_modelled(), vec![id]);
    // one step to take back
    let _ = app.update(Message::Undo);
    assert_eq!(slab_of(&app, id).0.len(), 4);
}

#[test]
fn a_loop_inside_the_outline_is_an_opening_and_opens_again_as_lines() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditMode);
    type_keys(&mut app, "rc");
    click(&mut app, 1.0, 1.0);
    click(&mut app, 2.0, 2.0);
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    let (outline, holes, _) = slab_of(&app, id);
    assert_eq!((outline.len(), holes.len()), (4, 1));
    assert!((area2(&holes[0]) - 2.0).abs() < 1e-9);
    // opened again the opening's sides are lines too; removed, the floor is whole again
    app.select_modelled(id);
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 8);
    for _ in 0..4 {
        if let Some(sketch) = app.modeller.sketch.as_mut() {
            sketch.picked = Some(4);
        }
        let _ = app.update(Message::DeletePicked);
    }
    let _ = app.update(Message::EditMode);
    assert_eq!(slab_of(&app, id).1.len(), 0);
    // an opening outside the outline is refused
    app.select_modelled(id);
    let _ = app.update(Message::EditMode);
    type_keys(&mut app, "rc");
    click(&mut app, 6.0, 1.0);
    click(&mut app, 7.0, 2.0);
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_some() && app.modeller.refusal.is_some());
}

#[test]
fn a_side_drawn_as_an_arc_is_kept_as_an_arc() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditMode);
    // the east side goes, an arc from corner to corner through (5, 1.5) takes its place
    click(&mut app, 4.0, 1.5);
    let _ = app.update(Message::DeletePicked);
    type_keys(&mut app, "ar");
    click(&mut app, 4.0, 0.0);
    click(&mut app, 4.0, 3.0);
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.second.is_some()));
    click(&mut app, 5.0, 1.5);
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    let (outline, _, bulges) = slab_of(&app, id);
    assert_eq!(outline.len(), 4);
    assert_eq!(bulges.iter().filter(|b| **b != 0.0).count(), 1, "{bulges:?}");
    // it bows outward: the floor is larger than its four corners
    let ring = bowed(&outline, &bulges);
    assert!(ring.iter().any(|p| p.distance(DVec2::new(5.0, 1.5)) < 1e-6), "{ring:?}");
    assert!(area2(&ring) > 2.0 * 13.5);
    // opened again the arc is still one line
    app.select_modelled(id);
    let _ = app.update(Message::EditMode);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!((sketch.segments.len(), sketch.segments.iter().filter(|s| s.bulge != 0.0).count()), (4, 1));
}

#[test]
fn esc_leaves_the_sketch_with_the_floor_unchanged_and_a_gap_is_told() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditMode);
    // a line picked and removed: the outline has a gap, Tab says so and the sketch stays
    click(&mut app, 2.0, 0.0);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().picked, Some(0));
    let _ = app.update(Message::DeletePicked);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 3);
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().error, Some(SketchError::Gap));
    assert!(app.sketch_hint(Language::English).unwrap().contains("not closed"));
    // a line drawn back in, from corner to corner (the clicks land on the points)
    type_keys(&mut app, "li");
    click(&mut app, 0.05, 0.05);
    click(&mut app, 3.95, 0.05);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments[3], seg((0.0, 0.0), (4.0, 0.0)));
    assert_eq!(app.modeller.sketch.as_ref().unwrap().tool, SketchTool::Pick);
    type_keys(&mut app, "li");
    click(&mut app, 8.0, 8.0);
    // Esc: the line under way stops, then the tool goes, then the sketch leaves
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.first.is_none() && s.tool == SketchTool::Line));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Pick));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.is_none());
    assert_eq!(slab_of(&app, id).0.len(), 4, "the floor as it was");
}

#[test]
fn line_and_arc_share_the_endpoint_and_enter_commits_only_a_closed_floor() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditMode);
    click(&mut app, 2.0, 0.0);
    let _ = app.update(Message::DeletePicked);
    type_keys(&mut app, "li");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 2.0, -1.0);
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.sketch.as_ref().unwrap().error.is_some());
    type_keys(&mut app, "ar");
    click(&mut app, 4.0, 0.0);
    click(&mut app, 4.0, -3.0);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!(sketch.tool, SketchTool::Pick);
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.sketch.is_none());
    let (outline, _, bows) = slab_of(&app, id);
    assert_eq!(outline.len(), 5);
    assert_eq!(bows.iter().filter(|b| **b != 0.0).count(), 1);
}

#[test]
fn a_point_dragged_takes_the_ends_that_met_there() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditMode);
    let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).expect("the sketch shows");
    assert_eq!((overlay.points.len(), overlay.lines.as_ref().map(Vec::len)), (4, Some(4)));
    // the corner at (4, 3), point 2, out to (5, 4)
    let (sx, sy) = app.on_screen(DVec3::new(5.0, 4.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index: 2, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let _ = app.update(Message::EditMode);
    let (outline, ..) = slab_of(&app, id);
    assert!(outline.iter().any(|p| p.distance(DVec2::new(5.0, 4.0)) < 1e-9), "{outline:?}");
    assert!((area2(&outline) - 2.0 * (12.0 + 3.5)).abs() < 1e-9, "{outline:?}");
}

#[test]
fn the_sketch_of_a_floor_or_a_roof_lands_on_the_grid_lines_and_the_faces_of_the_model() {
    let mut app = modelling();
    // grid lines at y = 5.08 and x = -8.16, and a block whose east face is at x = 24.005
    app.add_grid_line(DVec2::new(-14.44, 5.08), DVec2::new(40.0, 5.08)).unwrap();
    app.add_grid_line(DVec2::new(-8.16, -7.47), DVec2::new(-8.16, 20.0)).unwrap();
    let block = bim_core::PointDef { at: DVec3::new(20.0, -10.0, 0.0), rotation: 0.0, size: DVec3::new(8.01, 8.0, 2.0), opening: None, mirrored: false, role: Default::default() };
    app.add_element("Block", None, Shape::Point(block)).unwrap();
    app.show_modelled();
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
    // beside the grid line: on it, whole along it; beside the crossing of the two: on it
    click(&mut app, 3.4567, 5.11);
    click(&mut app, -8.13, 5.05);
    // beside the block's east face and beside its corner
    click(&mut app, 24.06, -7.4321);
    click(&mut app, 24.04, -5.97);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    let points: Vec<DVec2> = sketch.segments.iter().map(|s| s.a).chain(sketch.segments.last().map(|s| s.b)).collect();
    let want = [DVec2::new(3.46, 5.08), DVec2::new(-8.16, 5.08), DVec2::new(24.005, -7.43), DVec2::new(24.005, -6.0)];
    assert_eq!(points.len(), 4, "{points:?}");
    for (p, w) in points.iter().zip(want) {
        assert!(p.distance(w) < 1e-9, "{p} for {w}: {points:?}");
    }
}

#[test]
fn the_slab_tool_opens_a_sketch_and_an_l_drawn_with_lines_becomes_a_floor() {
    let mut app = new_floor();
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && s.tool == SketchTool::Line));
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 2.0), (2.0, 2.0), (2.0, 5.0), (0.0, 5.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    assert!(slabs(&app).is_empty(), "not before it is finished");
    let _ = app.update(Message::EditMode);
    let made = slabs(&app);
    assert_eq!(made.len(), 1);
    let (outline, holes, _) = slab_of(&app, made[0]);
    assert_eq!((outline.len(), holes.len()), (6, 0));
    assert!((area2(&outline).abs() / 2.0 - 18.0).abs() < 1e-9);
    // the sketch and the tool are gone, the floor is selected; one step takes it back
    assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
    assert_eq!(app.selected_modelled(), made);
    let _ = app.update(Message::Undo);
    assert!(slabs(&app).is_empty());
}

#[test]
fn c_closes_the_line_under_way_and_the_right_button_finishes_an_outline_that_closes() {
    use crate::viewport::Navigate;
    let right = |app: &mut App| {
        let _ = app.update(Message::Navigate(Navigate::Context { x: 500.0, y: 400.0, width: 1000.0, height: 800.0 }));
    };
    // three corners of a triangle by the Line tool, then C: the line back to the first closes it
    let mut app = new_floor();
    for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)] {
        click(&mut app, x, y);
    }
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Line && s.first.is_some()));
    type_keys(&mut app, "cl");
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!((sketch.segments.len(), sketch.tool, sketch.first), (3, SketchTool::Pick, None), "closed: the tool lets go");
    assert!(loops(&sketch.segments).is_ok());
    let _ = app.update(Message::MeasureFinish);
    let made = slabs(&app);
    assert_eq!(made.len(), 1);
    assert!((area2(&slab_of(&app, made[0]).0).abs() / 2.0 - 6.0).abs() < 1e-9);
    // with no line under way C is still the Circle tool
    let mut app = new_floor();
    type_keys(&mut app, "ci");
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Circle));
    // the right button with an outline that is not closed stops the line under way, then the
    // tool, and neither opens the menu nor makes anything
    let mut app = new_floor();
    for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)] {
        click(&mut app, x, y);
    }
    right(&mut app);
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.first.is_none() && s.tool == SketchTool::Line) && app.context_menu.is_none());
    right(&mut app);
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Pick) && slabs(&app).is_empty());
    // a closed outline: the right button makes the floor, as Enter does
    let mut app = new_floor();
    type_keys(&mut app, "rc");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 2.0);
    right(&mut app);
    assert!(app.modeller.sketch.is_none() && app.context_menu.is_none());
    assert_eq!(slabs(&app).len(), 1);
}

#[test]
fn an_ellipse_drawn_in_the_sketch_is_a_round_of_arcs_through_points_of_the_ellipse() {
    let mut app = new_floor();
    type_keys(&mut app, "el");
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Ellipse));
    // its centre, the end of one axis (3 m out along x), a point that gives the other half axis (1 m)
    click(&mut app, 5.0, 4.0);
    click(&mut app, 8.0, 4.0);
    click(&mut app, 5.0, 5.0);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.segments.len() >= 8 && sketch.segments.iter().all(|s| s.bulge != 0.0), "arcs: {:?}", sketch.segments.len());
    assert!(loops(&sketch.segments).is_ok());
    // every arc's middle lies on the ellipse, and its area is that of the ellipse
    let on = |p: DVec2| (((p.x - 5.0) / 3.0).powi(2) + ((p.y - 4.0) / 1.0).powi(2) - 1.0).abs();
    assert!(sketch.segments.iter().all(|s| on(s.at(0.5)) < 2e-3), "{:?}", sketch.segments.iter().map(|s| on(s.at(0.5))).fold(0.0, f64::max));
    let ring = bowed(&sketch.segments.iter().map(|s| s.a).collect::<Vec<_>>(), &sketch.segments.iter().map(|s| s.bulge).collect::<Vec<_>>());
    assert!((area2(&ring).abs() / 2.0 - PI * 3.0).abs() < 0.03 * PI * 3.0, "{}", area2(&ring) / 2.0);
    // finished it is a floor that holds as much
    let _ = app.update(Message::EditMode);
    assert_eq!(slabs(&app).len(), 1, "{:?}", app.modeller.refusal);
}

#[test]
fn edit_sketch_on_a_floor_takes_a_notch_a_hole_and_an_ellipse_in_one_step_and_keeps_the_floor() {
    use suite_modeller::sketch::SketchError;
    let (mut app, id) = floor();
    let before = slab_of(&app, id);
    assert!(app.sketchable(id));
    // the sketch opens on the floor's four sides
    let _ = app.update(Message::EditMode);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!((sketch.element, sketch.segments.len()), (Some(id), 4));
    // a notch: a rectangle over the corner at (4, 0), trimmed to the corner's cut
    type_keys(&mut app, "rc");
    click(&mut app, 3.0, -1.0);
    click(&mut app, 5.0, 1.0);
    type_keys(&mut app, "tr");
    for (x, y) in [(3.5, 0.0), (4.0, 0.5), (3.0, -0.5), (4.0, -1.0), (5.0, 0.0), (4.5, 1.0)] {
        click(&mut app, x, y);
    }
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(loops(&sketch.segments).is_ok(), "{:?}", sketch.segments);
    // a round hole by the Circle tool, an oval one by the Ellipse tool
    type_keys(&mut app, "ci");
    click(&mut app, 1.0, 1.5);
    click(&mut app, 1.5, 1.5);
    type_keys(&mut app, "el");
    for (x, y) in [(2.3, 2.0), (2.8, 2.0), (2.3, 2.3)] {
        let _ = app.sketch_place_at(DVec2::new(x, y));
    }
    // with a line gone the outline does not close: told, and the sketch stays open
    let lines = app.modeller.sketch.as_ref().unwrap().segments.len();
    app.modeller.sketch.as_mut().unwrap().picked = Some(0);
    assert!(app.sketch_delete());
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::Gap));
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), lines - 1);
    // the line back (the floor's bottom side up to the notch), and Enter makes it all in one step
    app.modeller.sketch.as_mut().unwrap().segments.push(seg((0.0, 0.0), (3.0, 0.0)));
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let (outline, holes, bulges) = slab_of(&app, id);
    assert_eq!(outline.len(), 6, "{outline:?}");
    assert_eq!(holes.len(), 2);
    assert!(bulges.is_empty() || bulges.iter().all(|b| *b == 0.0));
    assert_eq!(app.modeller.model.get(id).unwrap().id, id);
    // one step takes it all back
    let _ = app.update(Message::Undo);
    let back = slab_of(&app, id);
    assert_eq!((back.0.len(), back.1.len()), (before.0.len(), before.1.len()), "one Undo takes it all back");
    // Escape leaves a sketch untouched
    app.select_modelled(id);
    let _ = app.update(Message::EditMode);
    type_keys(&mut app, "rc");
    click(&mut app, 1.0, 1.0);
    click(&mut app, 2.0, 2.0);
    let _ = app.update(Message::SketchCancel);
    assert!(app.modeller.sketch.is_none());
    assert_eq!(slab_of(&app, id).1.len(), 0);
}

#[test]
fn edit_sketch_on_a_plain_wall_is_the_same_sketch_in_its_face_with_its_openings_as_lines() {
    use suite_modeller::sketch::SketchError;
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::new(1.0, 1.0), end: DVec2::new(5.0, 1.0), base: 0.0, height: 3.0 };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    assert!(!app.sketchable(id) && app.outlined(id), "Tab and Edit sketch open the face of a wall");
    let _ = app.update(Message::SketchEdit);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!((sketch.element, sketch.segments.len(), sketch.face.is_some()), (Some(id), 4, true));
    // a window by the Rectangle tool: 1 m wide and 1.2 high, 1.5 m along and 0.9 up
    type_keys(&mut app, "rc");
    let p = DVec2::new;
    {
        let sketch = app.modeller.sketch.as_mut().unwrap();
        sketch.place(p(1.5, 0.9));
        sketch.place(p(2.5, 2.1));
    }
    // A gap keeps the profile open for correction.
    app.modeller.sketch.as_mut().unwrap().segments[1..3].clone_from_slice(&[seg((4.0, 0.0), (4.0, 2.0)), seg((4.0, 2.1), (0.0, 3.0))]);
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::Gap));
    app.modeller.sketch.as_mut().unwrap().segments[1..3].clone_from_slice(&[seg((4.0, 0.0), (4.0, 3.0)), seg((4.0, 3.0), (0.0, 3.0))]);
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let Shape::Planar(PlanarDef { openings, form: PlanarForm::Wall { height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert_eq!(height, 3.0);
    assert_eq!(openings.len(), 1);
    let o = openings[0];
    assert!((o.along - 1.5).abs() < 1e-6 && (o.sill - 0.9).abs() < 1e-6 && (o.width - 1.0).abs() < 1e-6 && (o.height - 1.2).abs() < 1e-6, "{o:?}");
    // one step takes it back
    let _ = app.update(Message::Undo);
    let Shape::Planar(PlanarDef { openings, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!(openings.is_empty());
}

#[test]
fn a_tool_is_two_letters_a_single_one_waits_and_esc_lets_it_go() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditMode);
    let state = |app: &App| {
        let s = app.modeller.sketch.as_ref().unwrap();
        (s.tool, s.pending)
    };
    // a letter alone does nothing but wait for its pair
    type_keys(&mut app, "t");
    assert_eq!(state(&app), (SketchTool::Pick, Some('t')));
    type_keys(&mut app, "r");
    assert_eq!(state(&app), (SketchTool::Trim, None), "T then R turns Trim on");
    // the same pair again lets the tool go
    type_keys(&mut app, "tr");
    assert_eq!(state(&app), (SketchTool::Pick, None));
    // a letter that starts no pair, or a second letter that makes none, is no command
    type_keys(&mut app, "x");
    assert_eq!(state(&app), (SketchTool::Pick, None));
    type_keys(&mut app, "lx");
    assert_eq!(state(&app), (SketchTool::Pick, None));
    // the second letter of a failed pair may start a pair of its own
    type_keys(&mut app, "ltr");
    assert_eq!(state(&app), (SketchTool::Trim, None));
    type_keys(&mut app, "tr");
    // Esc lets a waiting letter go and nothing else: the sketch stays, and the next letter waits again
    type_keys(&mut app, "t");
    let _ = app.update(Message::Escape);
    assert_eq!(state(&app), (SketchTool::Pick, None));
    assert!(app.modeller.sketch.is_some());
    type_keys(&mut app, "r");
    assert_eq!(state(&app), (SketchTool::Pick, Some('r')), "R waits for C");
    let _ = app.update(Message::Escape);
    // every pair, in either case
    for (pair, tool) in [("li", SketchTool::Line), ("RC", SketchTool::Rectangle), ("ci", SketchTool::Circle), ("ar", SketchTool::Arc), ("EL", SketchTool::Ellipse), ("sp", SketchTool::Spline), ("pk", SketchTool::Trace), ("tr", SketchTool::Trim)] {
        type_keys(&mut app, pair);
        assert_eq!(state(&app), (tool, None), "{pair}");
    }
    // the climb line is a stair's only
    type_keys(&mut app, "tr");
    type_keys(&mut app, "lp");
    assert_eq!(state(&app), (SketchTool::Pick, None));
    // CO takes the Copy tool and keeps the line picked
    click(&mut app, 2.0, 0.0);
    let picked = app.modeller.sketch.as_ref().unwrap().picked;
    assert!(picked.is_some());
    type_keys(&mut app, "co");
    assert_eq!(state(&app), (SketchTool::Copy, None));
    assert_eq!(app.modeller.sketch.as_ref().unwrap().picked, picked);
    // a stair's sketch has the climb line
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::SketchCancel);
    let mut app = modelling();
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
    app.toggle_stair_sketch();
    type_keys(&mut app, "lp");
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Path));
}

#[test]
fn cl_closes_the_chain_under_way_and_c_alone_waits() {
    let mut app = new_floor();
    for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)] {
        click(&mut app, x, y);
    }
    type_keys(&mut app, "c");
    assert_eq!(app.modeller.sketch.as_ref().map(|s| (s.segments.len(), s.pending)), Some((2, Some('c'))), "C alone closes nothing");
    type_keys(&mut app, "l");
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!((sketch.segments.len(), sketch.tool, sketch.first, sketch.pending), (3, SketchTool::Pick, None, None));
    assert!(loops(&sketch.segments).is_ok());
}

#[test]
fn a_spline_runs_smoothly_through_its_points_and_ends_with_the_right_button_or_enter() {
    let mut app = new_floor();
    type_keys(&mut app, "sp");
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Spline));
    for (x, y) in [(0.0, 0.0), (2.0, 2.0), (4.0, 0.0)] {
        click(&mut app, x, y);
    }
    // the points are held, and a curve to the cursor is the preview
    let sketch = app.modeller.sketch.as_mut().unwrap();
    assert_eq!((sketch.spline.len(), sketch.segments.len()), (3, 0));
    sketch.cursor = Some(DVec2::new(6.0, 2.0));
    let preview = sketch.preview();
    assert!(preview.len() > 12 && preview.last().unwrap().b.distance(DVec2::new(6.0, 2.0)) < 1e-9, "{}", preview.len());
    // the right button ends it: the curve joins the lines and goes through every point
    assert!(app.sketch_right_click());
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.spline.is_empty() && sketch.tool == SketchTool::Spline && sketch.segments.len() > 12);
    let curve = &sketch.segments;
    assert!(curve.windows(2).all(|w| w[0].b.distance(w[1].a) < 1e-9), "one chain");
    assert!(curve[0].a.distance(DVec2::ZERO) < 1e-9 && curve.last().unwrap().b.distance(DVec2::new(4.0, 0.0)) < 1e-9);
    assert!(curve.iter().any(|s| s.a.distance(DVec2::new(2.0, 2.0)) < 1e-9), "through its middle point");
    // smooth, not two straight lines: it bows out above the chord between its ends
    assert!(curve.iter().map(|s| s.a.y).fold(0.0, f64::max) >= 2.0 - 1e-9 && curve.iter().filter(|s| s.a.y > 1.0).count() > 3);
    // a further right button lets the tool go, as it does after lines
    assert!(app.sketch_right_click());
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Pick));
    // Enter ends a spline too; a second Enter finishes the sketch (and says it does not close)
    type_keys(&mut app, "sp");
    click(&mut app, 0.0, 5.0);
    click(&mut app, 3.0, 6.0);
    let before = app.modeller.sketch.as_ref().unwrap().segments.len();
    let _ = app.update(Message::MeasureFinish);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.spline.is_empty() && sketch.segments.len() > before && sketch.error.is_none());
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.error.is_some()));
    // Esc drops a spline that is not done
    click(&mut app, 8.0, 8.0);
    click(&mut app, 9.0, 9.0);
    let _ = app.update(Message::Escape);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.spline.is_empty() && sketch.tool == SketchTool::Spline);
}

#[test]
fn a_click_on_the_first_point_closes_a_spline_into_a_floor_in_one_step() {
    let mut app = new_floor();
    app.keep_model_history();
    type_keys(&mut app, "sp");
    for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)] {
        click(&mut app, x, y);
    }
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.spline.len()), Some(4));
    click(&mut app, 0.0, 0.0);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.spline.is_empty());
    assert_eq!(loops(&sketch.segments).map(|rings| rings.len()), Ok(1), "a closed curve is one loop");
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.sketch.is_none());
    let made = slabs(&app);
    assert_eq!(made.len(), 1);
    let (outline, ..) = slab_of(&app, made[0]);
    let area = area2(&outline).abs() / 2.0;
    assert!(outline.len() > 20 && area > 10.0 && area < 18.0, "{} points, {area}", outline.len());
    assert!(outline.iter().any(|p| p.distance(DVec2::new(4.0, 3.0)) < 1e-9));
    // one step takes it back
    let _ = app.update(Message::Undo);
    assert!(slabs(&app).is_empty());
}

#[test]
fn a_spline_is_trimmed_where_a_line_crosses_it() {
    let mut app = new_floor();
    type_keys(&mut app, "sp");
    for (x, y) in [(0.0, 0.0), (2.0, 2.0), (4.0, 0.0)] {
        click(&mut app, x, y);
    }
    let _ = app.sketch_right_click();
    let sketch = app.modeller.sketch.as_mut().unwrap();
    let whole = sketch.segments.len();
    // a line across the top of the curve cuts it in two places
    sketch.segments.push(seg((0.0, 1.5), (4.0, 1.5)));
    type_keys(&mut app, "tr");
    click(&mut app, 2.0, 2.0);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.segments.len() < whole + 1 && sketch.segments.len() > 4);
    let curve: Vec<&Segment> = sketch.segments.iter().filter(|s| s.curve).collect();
    assert!(curve.iter().all(|s| s.a.y <= 1.5 + 1e-6 && s.b.y <= 1.5 + 1e-6), "the whole top of the curve above the line is gone at one click");
    assert!(curve.iter().any(|s| s.a.distance(DVec2::ZERO) < 1e-9) && curve.iter().any(|s| s.b.distance(DVec2::new(4.0, 0.0)) < 1e-9), "both feet stay");
}

#[test]
fn tab_on_a_plain_wall_opens_its_sketch_in_its_face_and_tab_makes_the_wall_of_it_in_one_step() {
    use suite_modeller::sketch::SketchError;
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::new(1.0, 1.0), end: DVec2::new(5.0, 1.0), base: 0.0, height: 3.0 };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    assert!(app.wants_tab());
    let _ = app.update(Message::EditMode);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!((sketch.element, sketch.segments.len(), sketch.face.is_some()), (Some(id), 4, true));
    assert!(app.modeller.edit.is_none(), "Tab on a wall no longer opens its grips");
    // the outline is made 5 m long and 2.5 m high; a window of 1 m by 1.2 m inside it
    let p = DVec2::new;
    {
        let sketch = app.modeller.sketch.as_mut().unwrap();
        sketch.segments = suite_modeller::sketch::rectangle(p(0.0, 0.0), p(5.0, 2.5)).to_vec();
    }
    type_keys(&mut app, "rc");
    {
        let sketch = app.modeller.sketch.as_mut().unwrap();
        sketch.place(p(1.5, 0.9));
        sketch.place(p(2.5, 2.1));
    }
    // A gap keeps the profile open for correction.
    let before = app.modeller.model.clone();
    let saved = app.modeller.sketch.as_ref().unwrap().segments.clone();
    app.modeller.sketch.as_mut().unwrap().segments[1..3].clone_from_slice(&[seg((5.0, 0.0), (5.0, 2.0)), seg((5.0, 2.1), (0.0, 2.5))]);
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::Gap));
    assert_eq!(app.modeller.model, before);
    app.modeller.sketch.as_mut().unwrap().segments = saved;
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let Shape::Planar(PlanarDef { openings, form: PlanarForm::Wall { start, end, height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!(start.distance(p(1.0, 1.0)) < 1e-9 && end.distance(p(6.0, 1.0)) < 1e-9 && (height - 2.5).abs() < 1e-9);
    assert_eq!(openings.len(), 1);
    assert!((openings[0].along - 1.5).abs() < 1e-6 && (openings[0].sill - 0.9).abs() < 1e-6 && (openings[0].width - 1.0).abs() < 1e-6 && (openings[0].height - 1.2).abs() < 1e-6);
    // one step takes it all back
    let _ = app.update(Message::Undo);
    let Shape::Planar(PlanarDef { openings, form: PlanarForm::Wall { end, height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!(openings.is_empty() && end.distance(p(5.0, 1.0)) < 1e-9 && height == 3.0);
}

#[test]
fn the_element_whose_sketch_is_open_is_left_out_of_the_view_so_its_lines_show() {
    let (mut app, id) = floor();
    let hidden = |app: &App| {
        let index = app.explode_index.clone().expect("the model is shown");
        let unit = index.element_unit(app.shown_modelled(id).expect("the floor is shown")).unwrap();
        app.units[unit][3] as u8 & crate::units::UNIT_HIDDEN != 0
    };
    assert!(!hidden(&app));
    let _ = app.update(Message::EditMode);
    assert!(hidden(&app), "the floor is not drawn while its outline is a sketch");
    // and the lines are there to be drawn
    let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert!(overlay.lines.as_ref().is_some_and(|l| l.len() >= 4) && overlay.points.len() == 4);
    let _ = app.update(Message::SketchCancel);
    assert!(!hidden(&app), "Esc shows it again");
    // finishing shows the floor made from the lines
    let _ = app.update(Message::EditMode);
    assert!(hidden(&app));
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none() && !hidden(&app));
}

#[test]
fn a_circle_drawn_in_the_sketch_is_a_round_floor() {
    let mut app = new_floor();
    type_keys(&mut app, "ci");
    click(&mut app, 3.0, 3.0);
    click(&mut app, 5.0, 3.0);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    // four quarter arcs, each bowing out to the circle
    assert_eq!(sketch.segments.len(), 4);
    assert!(sketch.segments.iter().all(|s| (s.at(0.5).distance(DVec2::new(3.0, 3.0)) - 2.0).abs() < 1e-9), "{:?}", sketch.segments);
    let _ = app.update(Message::EditMode);
    let made = slabs(&app);
    assert_eq!(made.len(), 1);
    let volume: f64 = app.modeller.model.evaluate(made[0]).unwrap().iter().map(|p| p.solid.volume()).sum();
    let thickness = app.modeller.placement.of(suite_modeller::ModelTool::Slab).width;
    // (the kernel makes the round of chords: a little less than the circle)
    assert!((volume / thickness - PI * 4.0).abs() < 0.15, "{volume}");
}

#[test]
fn the_sides_of_walls_taken_over_end_in_their_corners_and_cancel_makes_nothing() {
    use bim_core::element::PlanarForm;
    let mut app = modelling();
    // four walls round a room of 4 by 3 (their axes), 0.2 thick
    let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let form = PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 };
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    }
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
    type_keys(&mut app, "pk");
    // a click on the inner side of each wall
    for (x, y) in [(2.0, 0.1), (3.9, 1.5), (2.0, 2.9), (0.1, 1.5)] {
        click(&mut app, x, y);
    }
    let _ = app.update(Message::EditMode);
    let made = slabs(&app);
    assert_eq!(made.len(), 1, "{:?} {:?}", app.modeller.sketch.as_ref().map(|s| (s.error, s.segments.clone())), app.modeller.refusal);
    let (outline, ..) = slab_of(&app, made[0]);
    // the room between the inner sides: 3.8 by 2.8
    assert!((area2(&outline).abs() / 2.0 - 3.8 * 2.8).abs() < 1e-9, "{outline:?}");
    // Cancel in a new sketch makes nothing and lets the tool go
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
    click(&mut app, 10.0, 10.0);
    click(&mut app, 12.0, 10.0);
    let _ = app.update(Message::SketchCancel);
    assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
    assert_eq!(slabs(&app).len(), 1);
}

#[test]
fn two_clicks_of_the_stair_tool_draw_a_straight_stair_as_long_as_its_treads() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let mut app = modelling();
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
    assert!(app.modeller.sketch.is_none(), "the tool draws at once; its sketch is asked for");
    app.place_message(PlaceMessage::Field(PlaceField::Height, "3".into()));
    // (without its railing: the treads are counted)
    app.place_message(PlaceMessage::Railing(false));
    // the second click says the way: 3 m in 17 steps of 176 mm, 16 treads of 250 mm, 4 m long
    click(&mut app, 1.0, 1.0);
    click(&mut app, 2.0, 1.0);
    let made = stairs(&app);
    assert_eq!(made.len(), 1);
    let (base, height, risers, shape) = stair_of(&app, made[0]);
    assert_eq!((base, height, risers), (0.0, 3.0, 17));
    assert_eq!(shape, bim_core::StairShape::Run { path: vec![DVec2::new(1.0, 1.0), DVec2::new(5.0, 1.0)], width: 1.0, winders: 0 });
    assert_eq!(app.modeller.model.evaluate(made[0]).unwrap().len(), 16);
    // with the strip's Railing on (as it starts) the next has balusters and handrails too
    app.place_message(PlaceMessage::Railing(true));
    click(&mut app, 1.0, 12.0);
    click(&mut app, 2.0, 12.0);
    let railed = *stairs(&app).last().unwrap();
    assert_eq!(app.modeller.model.evaluate(railed).unwrap().len(), 16 + 2 * 16 + 2 * 15);
    app.modeller.model.remove(railed);
    app.place_message(PlaceMessage::Railing(false));
    // steps typed, and no going: from click to click
    app.place_message(PlaceMessage::Field(PlaceField::Sill, "13".into()));
    app.place_message(PlaceMessage::Field(PlaceField::Depth, "0".into()));
    click(&mut app, 1.0, 5.0);
    click(&mut app, 1.0, 8.0);
    let (_, _, risers, shape) = stair_of(&app, stairs(&app)[1]);
    assert_eq!((risers, shape), (13, bim_core::StairShape::Run { path: vec![DVec2::new(1.0, 5.0), DVec2::new(1.0, 8.0)], width: 1.0, winders: 0 }));
    // its steps are typed in its properties, and it shows what they come to
    let second = stairs(&app)[1];
    app.set_model_tool(None);
    app.select_modelled(second);
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::Risers, "16".into()));
    assert_eq!(stair_of(&app, second).2, 16);
    let el = app.modeller.model.get(second).unwrap();
    assert_eq!(app.element_field_text(el, suite_modeller::element_props::ElementField::Risers), "16", "a count, not a length");
    let scene = app.model.as_ref().unwrap();
    let going: Vec<String> = scene.elements_with("Risers", "16").iter().flat_map(|e| scene.element_props(*e)).filter(|(k, _)| k == "Going" || k == "Riser height").map(|(_, v)| v).collect();
    assert_eq!(going, ["200 mm", "187.5 mm"]);
    // the extension for the Netherlands holds it to the limits of the building decree
    let says = |app: &App, words: &str| crate::app::test_ui(app, iced::Size::new(1400.0, 2400.0)).find(words).is_ok();
    let least = "Meets the least sizes of an existing building";
    app.modeller.netherlands = false;
    assert!(!says(&app, least));
    app.modeller.netherlands = true;
    assert!(says(&app, least));
    // ten steps of 300 mm are too high
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::Risers, "10".into()));
    assert!(!says(&app, least) && says(&app, "Riser 300 mm: at most 220 mm"));
}

#[test]
fn a_spiral_stair_stands_round_the_first_click_and_mirrored_turns_the_other_way() {
    use suite_modeller::element_props::ElementField as F;
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let mut app = modelling();
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
    app.place_message(PlaceMessage::Field(PlaceField::Height, "3".into()));
    app.place_message(PlaceMessage::Spiral(true));
    click(&mut app, 1.0, 1.0);
    click(&mut app, 2.0, 1.0);
    let made = stairs(&app);
    assert_eq!(made.len(), 1, "{:?}", app.modeller.refusal);
    let turned = |app: &App| match stair_of(app, stairs(app)[0]).3 {
        bim_core::StairShape::Spiral { centre, foot, width, turn } => (centre, foot, width, turn),
        other => panic!("{other:?}"),
    };
    let (centre, foot, width, turn) = turned(&app);
    assert!(centre.distance(DVec2::ONE) < 1e-9 && foot.distance(DVec2::new(2.1, 1.0)) < 1e-9 && width == 1.0);
    // 16 treads of 250 mm on the middle of their length, 600 mm from the centre
    assert!((turn - 4.0 / 0.6).abs() < 1e-9);
    // its turn is typed, in one step to take back
    app.set_model_tool(None);
    app.select_modelled(made[0]);
    app.keep_model_history();
    let _ = app.update(Message::ElementField(F::Turn, "-270".into()));
    assert!((turned(&app).3.to_degrees() + 270.0).abs() < 1e-9);
    let _ = app.update(Message::Undo);
    assert!((turned(&app).3 - turn).abs() < 1e-9);
    // the next one drawn turns the other way
    let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
    app.place_message(PlaceMessage::Mirrored(true));
    click(&mut app, 8.0, 1.0);
    click(&mut app, 9.0, 1.0);
    let last = *stairs(&app).last().unwrap();
    assert!(matches!(stair_of(&app, last).3, bim_core::StairShape::Spiral { turn, .. } if turn < 0.0));
}

#[test]
fn a_stair_is_sketched_in_an_outline_or_along_a_line_with_a_landing() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let stair_tool = |app: &mut App| {
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
        app.place_message(PlaceMessage::Field(PlaceField::Height, "3".into()));
        app.place_message(PlaceMessage::Railing(false));
        let _ = app.update(Message::StairSketch);
    };
    let mut app = modelling();
    stair_tool(&mut app);
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.stair && s.new.is_some()));
    // an outline alone is told to want its line
    type_keys(&mut app, "rc");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 8.0, 6.0);
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::NoPath));
    // with the line from its foot to its head: 17 steps, 16 treads across the outline
    type_keys(&mut app, "lp");
    click(&mut app, 0.0, 3.0);
    click(&mut app, 8.0, 3.0);
    let _ = app.update(Message::EditMode);
    let made = stairs(&app);
    assert_eq!(made.len(), 1, "{:?}", app.modeller.refusal);
    let (_, height, risers, shape) = stair_of(&app, made[0]);
    assert!(matches!(shape, bim_core::StairShape::Outline { foot, head, .. } if foot == DVec2::new(0.0, 3.0) && head == DVec2::new(8.0, 3.0)));
    assert_eq!((height, risers, app.modeller.model.evaluate(made[0]).unwrap().len()), (3.0, 17, 16));
    assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
    // a line alone with a corner: two flights and a landing, as wide as the strip says
    stair_tool(&mut app);
    type_keys(&mut app, "lp");
    for (x, y) in [(20.0, 0.0), (23.0, 0.0), (23.0, 3.0)] {
        click(&mut app, x, y);
    }
    let _ = app.update(Message::EditMode);
    let made = stairs(&app);
    assert_eq!(made.len(), 2, "{:?}", app.modeller.refusal);
    let (.., shape) = stair_of(&app, made[1]);
    assert_eq!(shape, bim_core::StairShape::Run { path: vec![DVec2::new(20.0, 0.0), DVec2::new(23.0, 0.0), DVec2::new(23.0, 3.0)], width: 1.0, winders: 0 });
    assert_eq!(app.modeller.model.evaluate(made[1]).unwrap().len(), 16);
    // one step takes it back
    let _ = app.update(Message::Undo);
    assert_eq!(stairs(&app).len(), 1);
}

/// The top of every roof plane, sorted.
pub fn roof_tops(app: &App) -> Vec<f64> {
    let grid = app.modeller.model.grid;
    let mut tops: Vec<f64> = app
        .modeller
        .model
        .iter()
        .filter(|e| e.class() == "IfcRoof")
        .filter_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) => Some((top * 1e6).round() / 1e6),
            _ => None,
        })
        .collect();
    tops.sort_by(f64::total_cmp);
    tops
}

#[test]
fn a_roof_lies_on_top_of_the_storey_it_is_drawn_on_and_the_height_typed_adds_to_it() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let mut app = modelling();
    let ground = app.document.levels()[0].path.clone();
    let _ = app.document.add_level("Level 1", 3.4);
    let first = app.document.levels()[1].path.clone();
    let draw = |app: &mut App, raised: &str| {
        let _ = app.update(Message::RoofTool("Roof"));
        app.place_message(PlaceMessage::Field(PlaceField::Sill, "0".into()));
        app.place_message(PlaceMessage::Field(PlaceField::Offset, raised.into()));
        type_keys(app, "rc");
        click(app, 0.0, 0.0);
        click(app, 4.0, 4.0);
        let _ = app.update(Message::EditMode);
    };
    // on the ground level, with a level 3.4 m above it: the roof's top is that level's
    app.modeller.level = Some(ground);
    draw(&mut app, "0");
    assert_eq!(roof_tops(&app), [3.4], "{:?}", app.modeller.refusal);
    // on the top level, which has no level above it: the storey walls are given there (3 m)
    let _ = app.update(Message::Undo);
    app.modeller.level = Some(first);
    draw(&mut app, "0");
    assert_eq!(roof_tops(&app), [6.4]);
    // a height typed in the strip is added to the top of the walls
    let _ = app.update(Message::Undo);
    draw(&mut app, "0,5");
    assert_eq!(roof_tops(&app), [6.9]);
}

#[test]
fn the_roof_tool_makes_a_plane_from_every_eave_and_a_gable_where_a_line_has_no_slope() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let mut app = modelling();
    let _ = app.update(Message::RoofTool("Roof"));
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some()) && app.sketching_roof());
    assert_eq!(app.modeller.placement.of(suite_modeller::ModelTool::Slab).sill, ROOF_PITCH);
    // a rectangle of 10 by 6, every line an eave at 30 degrees: a hip roof of four planes
    type_keys(&mut app, "rc");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 6.0);
    let _ = app.update(Message::EditMode);
    let mut made = roofs(&app);
    made.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(made.iter().map(|r| r.0).collect::<Vec<_>>(), [9.0, 9.0, 21.0, 21.0], "{:?}", app.modeller.refusal);
    assert!(made.iter().all(|r| r.1.is_some_and(|s| (s.angle.to_degrees() - 30.0).abs() < 1e-9)));
    assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
    // the ridge and the four hips are mitres, so that no plane runs through another
    let mitres = |app: &App| app.modeller.model.iter().filter(|e| matches!(&e.shape, Shape::Connection(c) if c.kind == bim_core::ConnectionKind::Mitre)).count();
    assert_eq!(mitres(&app), 5);
    // one step takes the whole roof back
    let _ = app.update(Message::Undo);
    assert!(roofs(&app).is_empty() && mitres(&app) == 0);
    // the short sides without a slope (H on the picked line), the long ones at 45: a gable roof
    let _ = app.update(Message::RoofTool("Roof"));
    app.place_message(PlaceMessage::Field(PlaceField::Sill, "45".into()));
    type_keys(&mut app, "rc");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 6.0);
    type_keys(&mut app, "rc");
    for (x, y) in [(0.0, 3.0), (10.0, 3.0)] {
        click(&mut app, x, y);
        assert!(app.modeller.sketch.as_ref().unwrap().picked.is_some());
        app.sketch_key('h');
    }
    let _ = app.update(Message::EditMode);
    let made = roofs(&app);
    assert_eq!(made.iter().map(|r| r.0).collect::<Vec<_>>(), [30.0, 30.0], "{:?}", app.modeller.refusal);
    // every line without a slope, or the strip's angle at 0: one flat roof
    let _ = app.update(Message::RoofTool("Roof"));
    app.place_message(PlaceMessage::Field(PlaceField::Sill, "0".into()));
    type_keys(&mut app, "rc");
    click(&mut app, 20.0, 0.0);
    click(&mut app, 24.0, 4.0);
    let _ = app.update(Message::EditMode);
    let made = roofs(&app);
    assert_eq!((made.len(), made[2]), (3, (16.0, None)));
    // a picked line gets an angle of its own: a single pitch of 10 degrees from that eave
    let _ = app.update(Message::RoofTool("Roof"));
    app.place_message(PlaceMessage::Field(PlaceField::Sill, "0".into()));
    type_keys(&mut app, "rc");
    click(&mut app, 30.0, 0.0);
    click(&mut app, 34.0, 4.0);
    type_keys(&mut app, "rc");
    click(&mut app, 32.0, 0.0);
    let _ = app.update(Message::SketchSlope("10".into()));
    let _ = app.update(Message::EditMode);
    let made = roofs(&app);
    assert_eq!(made.len(), 4, "{:?}", app.modeller.refusal);
    assert!(made[3].0 == 16.0 && made[3].1.is_some_and(|s| (s.angle.to_degrees() - 10.0).abs() < 1e-9), "{:?}", made[3]);
}

#[test]
fn the_roof_tool_roofs_an_l_wing_by_wing() {
    let mut app = modelling();
    let _ = app.update(Message::RoofTool("Roof"));
    for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (4.0, 4.0), (4.0, 10.0), (0.0, 10.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    let _ = app.update(Message::EditMode);
    let mut made: Vec<f64> = roofs(&app).iter().map(|r| r.0).collect();
    made.sort_by(f64::total_cmp);
    // two hip roofs, 10 by 4 and 4 by 10: two triangles of 4 and two trapezia of 16 each
    assert_eq!(made, [4.0, 4.0, 4.0, 4.0, 16.0, 16.0, 16.0, 16.0], "{:?}", app.modeller.refusal);
    let _ = app.update(Message::Undo);
    assert!(roofs(&app).is_empty(), "one step");
}

#[test]
fn g_moves_a_picked_profile_line_and_a_single_corner_with_numeric_preview() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditProfile);
    click(&mut app, 4., 1.5);
    for c in "gx0,5".chars() { let _ = app.update(Message::EditKey(c)); }
    let profile = |a:&App| a.modeller.sketch.as_ref().unwrap().segments.clone();
    assert_eq!(profile(&app)[1].a.x, 4.5);
    assert_eq!(profile(&app)[1].b.x, 4.5);
    assert_eq!(profile(&app)[2].a.x, 4.5);
    let _ = app.update(Message::Escape);
    assert_eq!(profile(&app)[1].b.x, 4.);
    let _ = app.update(Message::Edit(EditEvent::Press { index:0,add:false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    for c in "gy-0.58".chars() { let _ = app.update(Message::EditKey(c)); }
    let _ = app.update(Message::DeletePicked);
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(profile(&app)[0].a.y, -0.5);
    assert_eq!(profile(&app)[0].b.y, 0.);
    let _ = app.update(Message::EditProfile);
    assert!(slab_of(&app,id).0.contains(&DVec2::new(0.,-0.5)));
}

#[test]
fn tab_navigation_on_floor() {
    let (mut app, _) = floor();
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_some());
    super::edit::check_tab_navigation(&app);
}

#[test]
fn an_arc_of_a_sketch_bends_by_the_grip_in_its_middle() {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::X * 4., base: 1., height: 3. };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    // the top, 3 m above the foot, as an arc that rises 2 m
    let sketch = app.modeller.sketch.as_mut().unwrap();
    let (a, b) = (sketch.segments[2].a, sketch.segments[2].b);
    sketch.segments[2] = Segment::through(a, b, DVec2::new(2., 5.));
    let before = sketch.segments.clone();
    let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert_eq!((overlay.wall_edges.unwrap().len(), overlay.arc_grips.len(), overlay.arc_grips[0].0), (3, 1, 2));
    let press = EditEvent::Press { index: overlay.points.len() + 2, add: false };
    app.sketch_event(press);
    let middle = |app: &App| app.modeller.sketch.as_ref().unwrap().segments[2].at(0.5);
    for (to, height) in [(DVec2::new(2.3, 6.504), 6.5), (DVec2::new(1.0, 3.2), 3.2), (DVec2::new(2., 4.8), 4.8)] {
        app.modeller.sketch.as_mut().unwrap().drag_grip(to);
        assert!(middle(&app).distance(DVec2::new(2., height)) < 1e-9, "{}", middle(&app));
    }
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert_eq!((sketch.segments[2].a, sketch.segments[2].b), (a, b), "its ends stay");
    assert!(loops(&sketch.segments).is_ok(), "{:?}", sketch.segments);
    let hint = app.sketch_hint(Language::English).unwrap();
    assert!(hint.contains("1800 mm"), "{hint}");
    // Esc puts it back; let go, the wall takes it, as one step
    app.sketch_escape();
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments, before);
    app.sketch_event(press);
    app.modeller.sketch.as_mut().unwrap().drag_grip(DVec2::new(2., 4.8));
    app.sketch_event(EditEvent::Release);
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_none(), "taken: {:?}", app.modeller.refusal);
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    let again = &app.modeller.sketch.as_ref().unwrap().segments;
    assert!(again.iter().any(|s| s.bulge != 0. && s.at(0.5).distance(DVec2::new(2., 4.8)) < 0.02), "{again:?}");
}

#[test]
fn wall_edge_drag_keeps_neighbours_connected_and_can_be_cancelled() {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::X * 4., base: 1., height: 3. };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert_eq!(overlay.wall_edges.unwrap().len(), 4);
    let press = EditEvent::Press { index: overlay.points.len() + 2, add: false };
    let original = app.modeller.sketch.as_ref().unwrap().segments.clone();
    app.sketch_event(press);
    let sketch = app.modeller.sketch.as_mut().unwrap();
    sketch.drag_grip(DVec2::new(1.7, 3.5));
    sketch.drag_grip(DVec2::new(2.1, 3.25));
    assert_eq!(sketch.segments[0], original[0]);
    assert_eq!(sketch.segments[2].a, DVec2::new(4., 3.25));
    assert_eq!(sketch.segments[2].b, DVec2::new(0., 3.25));
    assert!(loops(&sketch.segments).is_ok());
    app.sketch_escape();
    app.sketch_event(EditEvent::Release);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments, original);
    app.sketch_event(press);
    app.modeller.sketch.as_mut().unwrap().drag_grip(DVec2::new(2., 3.5));
    app.sketch_event(EditEvent::Release);
    assert!(!app.profile_moving());
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments[2].a.y, 3.5);
    app.sketch_event(EditEvent::Press { index: 2, add: false });
    let sketch = app.modeller.sketch.as_mut().unwrap();
    sketch.drag_grip(DVec2::new(0., 3.5));
    sketch.drag_grip(DVec2::new(3., 3.5));
    assert_eq!(sketch.segments[2], Segment::line(DVec2::new(3., 3.5), DVec2::new(0., 3.5)));
    app.sketch_event(EditEvent::Release);
    app.sketch_key('l');
    app.sketch_key('i');
    assert!(app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap().wall_edges.unwrap().is_empty());
}

#[test]
fn tab_edits_the_elevation_and_the_same_wall_reopens_in_ifcx() {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::X * 4.0, base: 1.0, height: 3.0 };
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    let sketch = app.modeller.sketch.as_mut().unwrap();
    assert_eq!(sketch.lift(DVec2::new(4.0, 3.0)), DVec3::new(4.0, 0.0, 4.0));
    sketch.segments[1].b.y = 2.0;
    sketch.segments[2].a.y = 2.0;
    sketch.segments.extend(rectangle(DVec2::new(1.0, 0.5), DVec2::new(2.0, 1.5)));
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    let volume = app.modeller.model.evaluate(id).unwrap()[0].solid.volume();
    assert!((volume - 1.8).abs() < 1e-6, "{volume}");
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "wall.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "wall.ifcx".into(), data: std::sync::Arc::new(bytes) };
    let mut back = modelling();
    back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap()));
    back.select_modelled(id);
    let _ = back.update(Message::EditProfile);
    assert_eq!(back.modeller.sketch.as_ref().unwrap().segments.len(), 8);
    let _ = back.update(Message::Escape);
    let wall = back.modeller.model.get(id).unwrap();
    assert_eq!(wall.wall_profile.len(), 1, "only the sloped outline belongs to the profile");
    let Shape::Planar(planar) = wall.shape_in_project(&back.modeller.model.grid) else { panic!() };
    assert_eq!(planar.openings.len(), 1, "the rectangular opening stays editable after import");
    let opening = planar.openings[0];
    assert_eq!((opening.along, opening.sill, opening.width, opening.height), (1., 0.5, 1., 1.));
    let restored = back.modeller.model.evaluate(id).unwrap()[0].solid.volume();
    assert!((restored - volume).abs() < 1e-6);
}

#[test]
fn tab_follows_the_roof_plane_and_preserves_its_slope() {
    let (mut app, id) = floor();
    let mut host = app.modeller.model.get(id).unwrap().clone();
    let Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, slope, .. }, .. }) = &mut host.shape else { panic!() };
    *role = bim_core::SlabRole::Roof;
    *slope = Some(bim_core::Slope { edge: 0, angle: PI / 4.0 });
    app.modeller.model.replace(host).unwrap();
    app.show_modelled();
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    assert!(app.sketch_hint(Language::English).unwrap().contains("roof"));
    let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert!((overlay.points[2].z - 3.0).abs() < 1e-5);
    let sketch = app.modeller.sketch.as_mut().unwrap();
    sketch.segments[1].b.x = 5.0;
    sketch.segments[2].a.x = 5.0;
    let _ = app.update(Message::EditProfile);
    assert_eq!(slab_of(&app, id).0[2].x, 5.0);
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.as_ref().unwrap().rise.is_some());
}

#[test]
fn tr_trims_a_profile_without_switching_to_rectangle_and_starts_plan_trim() {
    use crate::product::Product;
    use crate::shell::{Msg, Studio};
    use iced::keyboard::{Key, Modifiers, key::Named};
    use openaec_ui::keyboard::KeyPress;
    let (app, floor) = floor();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio.app.select_modelled(floor);
    let _ = studio.update(Msg::App(Message::EditProfile));
    let press = |s: &mut Studio, key| {
        let _ = s.update(Msg::Key(KeyPress { key, modifiers: Modifiers::empty() }));
    };
    let tool = |s: &Studio| s.app.modeller.sketch.as_ref().unwrap().tool;
    press(&mut studio, Key::Character("T".into()));
    assert_eq!(studio.app.modeller.sketch.as_ref().unwrap().pending, Some('t'));
    press(&mut studio, Key::Character("r".into()));
    assert_eq!(tool(&studio), SketchTool::Trim);
    click(&mut studio.app, 2., 0.);
    assert_eq!(studio.app.modeller.sketch.as_ref().unwrap().segments.len(), 3);
    press(&mut studio, Key::Named(Named::Escape));
    press(&mut studio, Key::Character("t".into()));
    press(&mut studio, Key::Named(Named::Escape));
    assert_eq!(tool(&studio), SketchTool::Pick);
    press(&mut studio, Key::Character("r".into()));
    press(&mut studio, Key::Character("c".into()));
    assert_eq!(tool(&studio), SketchTool::Rectangle);
    let _ = studio.update(Msg::App(Message::SketchCancel));
    let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    for key in ["t", "r"] {
        press(&mut studio, Key::Character(key.into()));
    }
    assert_eq!(studio.app.modeller.pair_edit.as_ref().unwrap().kind, crate::app::drawn_edit::PairKind::Trim);
}

#[test]
fn undo_in_a_sketch_takes_back_what_was_drawn_and_leaves_the_model_under_it() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditProfile);
    let lines = |app: &App| app.modeller.sketch.as_ref().expect("the sketch stays open").segments.clone();
    let before = lines(&app);
    assert!(!app.can_undo(), "nothing is drawn in it yet");
    // Undo with nothing drawn does not take the floor away from under its sketch
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(id).is_some() && lines(&app) == before);
    // a rectangle is one step, and so is a line that goes
    type_keys(&mut app, "rc");
    click(&mut app, 1.0, 1.0);
    click(&mut app, 2.0, 2.0);
    let drawn = lines(&app);
    assert_eq!(drawn.len(), 8);
    let _ = app.update(Message::Escape);
    click(&mut app, 4.0, 1.5);
    let _ = app.update(Message::DeletePicked);
    assert_eq!(lines(&app).len(), 7);
    let _ = app.update(Message::Undo);
    assert_eq!(lines(&app), drawn);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.tool == SketchTool::Pick && sketch.first.is_none() && sketch.chosen().is_empty());
    let _ = app.update(Message::Undo);
    assert_eq!(lines(&app), before);
    assert!(!app.can_undo() && app.can_redo());
    let _ = app.update(Message::Redo);
    assert_eq!(lines(&app), drawn);
    // a move is one step, however it went
    let _ = app.update(Message::Edit(EditEvent::Press { index: 0, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    for c in "gy-0.58".chars() { let _ = app.update(Message::EditKey(c)); }
    assert!(!app.can_undo(), "not while it is under way");
    let _ = app.update(Message::MeasureFinish);
    assert!(lines(&app) != drawn && !app.can_redo());
    let _ = app.update(Message::Undo);
    assert_eq!(lines(&app), drawn);
    // finished it is one step of the model, as before
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_none());
    assert_eq!(slab_of(&app, id).1.len(), 1);
    let _ = app.update(Message::Undo);
    assert_eq!(slab_of(&app, id).1.len(), 0);
}

#[test]
fn undo_in_a_chain_of_lines_goes_on_from_the_point_before() {
    let mut app = new_floor();
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 2.0)] {
        click(&mut app, x, y);
    }
    let _ = app.update(Message::Undo);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(near(&sketch.segments, &[seg((0.0, 0.0), (6.0, 0.0))]), "{:?}", sketch.segments);
    assert!(sketch.first.is_some_and(|p| p.distance(DVec2::new(6.0, 0.0)) < 1e-6), "{:?}", sketch.first);
    click(&mut app, 6.0, 3.0);
    assert!(near(&app.modeller.sketch.as_ref().unwrap().segments, &[seg((0.0, 0.0), (6.0, 0.0)), seg((6.0, 0.0), (6.0, 3.0))]));
    // back to nothing: no line is under way from a point that is gone
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    let sketch = app.modeller.sketch.as_ref().unwrap();
    assert!(sketch.segments.is_empty() && sketch.first.is_none());
}

#[test]
fn esc_lets_a_corner_picked_go_before_it_leaves_the_sketch() {
    let (mut app, id) = floor();
    let _ = app.update(Message::EditProfile);
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    for c in "gx500".chars() { let _ = app.update(Message::EditKey(c)); }
    let _ = app.update(Message::MeasureFinish);
    let _ = app.update(Message::Escape);
    let sketch = app.modeller.sketch.as_ref().expect("what was drawn is not thrown away with the corner");
    assert!(sketch.vertex.is_none() && sketch.marked().is_empty());
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.is_none(), "then the sketch");
    assert_eq!(slab_of(&app, id).0.len(), 4);
}
