#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::transform::*;
use super::modeller_lib::modelling;
use crate::app::App;
use bim_core::element::{Opening, PlanarForm};
use bim_core::{ElementId, LinearDef, Shape};
use glam::{DVec2, DVec3};


use suite_modeller::ModelTool;

use crate::app::Message;

use crate::viewport::Navigate;

use bim_core::PlanarDef;

use glam::Vec3;

/// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800,
/// with a wall from (0, 0) to (4, 0), selected.
pub fn a_wall() -> (App, ElementId) {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    let shape = app.shape_for(ModelTool::Wall, DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0));
    let id = app.add_element("Wall", None, shape).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    (app, id)
}

pub fn click(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

pub fn ends(app: &App, id: ElementId) -> (DVec2, DVec2) {
    match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => (start, end),
        other => panic!("{other:?}"),
    }
}

pub fn near(a: DVec2, b: [f64; 2]) -> bool {
    a.distance(DVec2::from(b)) < 1e-6
}

#[test]
fn a_shape_picked_on_a_floor_plan_is_moved_copied_turned_and_mirrored() {
    use crate::app::drawings::marks::{DrawKind, MarkPick};
    use crate::document::ShapeKind;
    let (mut app, _) = a_wall();
    app.click(None, false);
    let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
    let _ = app.update(Message::NewPlan(level));
    app.anim = None;
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
    let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, vec![[[20.0, 20.0], [21.0, 20.0]]]));
    let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[10.0, 10.0], [12.0, 11.0]])));
    let corners = |app: &App, run: std::ops::Range<usize>| app.document.view_lines(&plan)[run].iter().map(|l| l[0]).collect::<Vec<_>>();
    let close = |a: &[[f64; 2]], b: &[[f64; 2]]| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6);
    // nothing picked: the move waits for a click on an element, and Esc ends it
    assert!(app.drawn_picked().is_none());
    let _ = app.update(Message::Transform(TransformKind::Move));
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.is_empty()));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.transform.is_none());
    // a side of the rectangle picked: Move takes all of it from one click to the next
    let _ = app.update(Message::PickMark(Some(MarkPick::Line(2))));
    assert_eq!(app.drawn_picked(), Some((plan.clone(), 1..5)));
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, -10.0, -5.0);
    click(&mut app, -9.0, -3.0);
    assert!(app.modeller.transform.is_none());
    assert!(close(&corners(&app, 1..5), &[[11.0, 12.0], [13.0, 12.0], [13.0, 13.0], [11.0, 13.0]]), "{:?}", corners(&app, 1..5));
    assert_eq!(app.mark_pick, Some(MarkPick::Line(1)), "it stays picked");
    // Copy leaves it and makes another rectangle after the other lines, picked
    let _ = app.update(Message::Transform(TransformKind::Copy));
    click(&mut app, -10.0, -5.0);
    click(&mut app, -15.0, -5.0);
    assert_eq!(app.document.view_lines(&plan).len(), 9);
    assert_eq!(app.document.view_shapes(&plan).iter().map(|s| (s.kind, s.run())).collect::<Vec<_>>(), [(ShapeKind::Rectangle, 1..5), (ShapeKind::Rectangle, 5..9)]);
    assert!(close(&corners(&app, 5..9), &[[6.0, 12.0], [8.0, 12.0], [8.0, 13.0], [6.0, 13.0]]));
    assert_eq!(app.mark_pick, Some(MarkPick::Line(5)));
    // Rotate turns the copy a quarter about a point: from east of it to north of it
    let _ = app.update(Message::Transform(TransformKind::Rotate));
    click(&mut app, -10.0, -10.0);
    click(&mut app, -5.0, -10.0);
    click(&mut app, -10.0, -5.0);
    assert!(close(&corners(&app, 5..9), &[[-32.0, 6.0], [-32.0, 8.0], [-33.0, 8.0], [-33.0, 6.0]]), "{:?}", corners(&app, 5..9));
    // Mirror leaves a mirrored copy of the line alone, which is no shape
    let _ = app.update(Message::PickMark(Some(MarkPick::Line(0))));
    let _ = app.update(Message::Transform(TransformKind::Mirror));
    click(&mut app, -10.0, -10.0);
    click(&mut app, -10.0, -5.0);
    assert_eq!(app.document.view_lines(&plan).len(), 10);
    assert_eq!(app.document.view_shapes(&plan).len(), 2);
    let l = app.document.view_lines(&plan)[9];
    assert!(close(&l, &[[-40.0, 20.0], [-41.0, 20.0]]), "{l:?}");
    // the wall did not move with any of it
    assert!(near(ends(&app, ElementId(1)).0, [0.0, 0.0]));
}

#[test]
fn move_takes_the_selected_wall_from_one_click_to_the_next_and_undo_brings_it_back() {
    let (mut app, id) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::Move));
    assert!(app.modeller.transform.is_some());
    click(&mut app, 10.0, 5.0);
    click(&mut app, 12.0, 8.0);
    let (a, b) = ends(&app, id);
    assert!(near(a, [2.0, 3.0]) && near(b, [6.0, 3.0]), "{a} {b}");
    assert!(app.modeller.transform.is_none(), "done after its two clicks");
    assert_eq!(app.selected_modelled(), [id], "what was moved stays selected");
    assert_eq!(app.modeller.model.len(), 1);
    let _ = app.update(Message::Undo);
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 0.0]) && near(b, [4.0, 0.0]), "one step back: {a} {b}");
}

#[test]
fn copy_leaves_the_wall_and_makes_another_with_the_next_number() {
    let (mut app, id) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::Copy));
    let ink = iced::Color::BLACK;
    assert!(app.placing_overlay(ink).is_none());
    click(&mut app, 10.0, 5.0);
    let source = app.placing_overlay(ink).unwrap().faces;
    assert!(!source.is_empty());
    let (x, y) = app.on_screen(DVec3::new(10.0, 8.0, 0.0), 1000.0, 800.0).unwrap();
    let hover = Navigate::Hover { x, y, width: 1000.0, height: 800.0 };
    let _ = app.update(Message::Navigate(hover.clone()));
    let preview = app.placing_overlay(ink).unwrap();
    assert_eq!(app.modeller.model.len(), 1);
    assert_eq!(preview.faces[0][0][0] - source[0][0][0], glam::Vec3::new(0.0, 3.0, 0.0));
    let _ = app.update(Message::Navigate(Navigate::HoverOff));
    assert!(app.placing_overlay(ink).is_none());
    let _ = app.update(Message::Navigate(hover));
    click(&mut app, 10.0, 8.0);
    // the copy stays on, from the same base point, for the next copy
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.len() == 1));
    let walls: Vec<&bim_core::Element> = app.modeller.model.iter().filter(|e| e.class() == "IfcWall").collect();
    assert_eq!(walls.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Wall 1", "Wall 2"]);
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 0.0]) && near(b, [4.0, 0.0]), "the first stays");
    let copy = walls[1].id;
    let (a, b) = ends(&app, copy);
    assert!(near(a, [0.0, 3.0]) && near(b, [4.0, 3.0]), "{a} {b}");
    assert_eq!(app.selected_modelled(), [copy], "the copy is selected, to copy on");
}

#[test]
fn rotate_turns_about_the_first_click_by_the_angle_between_the_next_two() {
    let (mut app, id) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::Rotate));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    assert!(app.modeller.transform.is_some(), "a turn takes three clicks");
    click(&mut app, 0.0, 5.0);
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 0.0]) && near(b, [0.0, 4.0]), "a quarter turn: {a} {b}");
}

#[test]
fn x_and_y_typed_while_turning_in_3d_are_the_axis_it_turns_about() {
    let mut app = modelling();
    let run = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { start: a, end: b, profile: bim_core::ProfileDef::Circle { diameter: 0.1 }, roll: 0.0, role: bim_core::LinearRole::Pipe });
    let id = app.add_element("Pipe", None, run(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0))).unwrap();
    let _ = app.update(Message::Escape);
    app.select_modelled(id);
    app.keep_model_history();
    let _ = app.update(Message::Transform(TransformKind::Rotate));
    assert!(app.turns_in_3d());
    // X, then Y in its place; the same key again is upright
    for (key, axis) in [('x', Some(DVec3::X)), ('y', Some(DVec3::Y)), ('y', None), ('y', Some(DVec3::Y)), ('z', None), ('y', Some(DVec3::Y))] {
        let _ = app.update(Message::ToolAxis(key));
        assert_eq!(app.modeller.transform.as_ref().unwrap().upright, axis, "{key}");
    }
    click(&mut app, 0.0, 0.0);
    enter(&mut app, "-90");
    let grid = app.modeller.model.grid;
    let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&grid) else { panic!("a pipe") };
    assert!(l.start.length() < 1e-6 && (l.end - DVec3::new(0.0, 0.0, 4.0)).length() < 1e-6, "a riser now: {l:?}");
    let _ = app.update(Message::Undo);
    let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&grid) else { panic!("a pipe") };
    assert!((l.end.x - 4.0).abs() < 1e-6, "in one step");
}

/// The walls of the model as they lie, in the order they were made.
fn walls_of(app: &App) -> Vec<(DVec2, DVec2)> {
    let ids: Vec<ElementId> = app.modeller.model.iter().filter(|e| e.class() == "IfcWall").map(|e| e.id).collect();
    ids.into_iter().map(|id| ends(app, id)).collect()
}

/// `text` typed and Enter, as the keys send them.
fn enter(app: &mut App, text: &str) {
    for c in text.chars() {
        let _ = app.update(Message::ToolDigit(c));
    }
    let _ = app.update(Message::MeasureFinish);
}

#[test]
fn scale_makes_a_wall_longer_about_its_base_point_by_clicks_or_a_typed_factor() {
    let (mut app, id) = a_wall();
    // three clicks: about the wall's start, a length of 2 m becomes 4 m: twice as long
    let _ = app.update(Message::Transform(TransformKind::Scale));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 2.0, 0.0);
    click(&mut app, 4.0, 0.0);
    assert!(app.modeller.transform.is_none());
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 0.0]) && near(b, [8.0, 0.0]), "{a} {b}");
    assert_eq!(app.modeller.model.len(), 1, "scaled, not copied");
    // a factor typed after the base point: half as long again, about its end
    app.select_modelled(id);
    let _ = app.update(Message::Transform(TransformKind::Scale));
    click(&mut app, 8.0, 0.0);
    for c in "0,5".chars() {
        let _ = app.update(Message::ToolDigit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.transform.is_none());
    let (a, b) = ends(&app, id);
    assert!(near(a, [4.0, 0.0]) && near(b, [8.0, 0.0]), "{a} {b}");
    // one step takes it back
    let _ = app.update(Message::Undo);
    assert!(near(ends(&app, id).1, [8.0, 0.0]) && near(ends(&app, id).0, [0.0, 0.0]));
}

#[test]
fn a_scaling_goes_along_one_axis_and_keeps_its_openings_with_the_wall() {
    let (mut app, id) = a_wall();
    let wall = |a: DVec2, b: DVec2| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: 0.0, height: 2.6 }, thickness: 0.1, openings: vec![Opening { along: 2.0, width: 1.0, sill: 0.0, height: 2.0, framing: None }], build_up: None });
    let map = |along| Map::Scale { about: DVec2::ZERO, factor: 2.0, along };
    let opening = |shape: &Shape, map: Map| match transformed(shape, &map) {
        Some(Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, openings, .. })) => (start, end, openings[0].along, openings[0].width),
        _ => panic!("a wall"),
    };
    // a wall along x is twice as long; one square to that axis only goes along with its place
    let (a, b, at, width) = opening(&wall(DVec2::new(1.0, 1.0), DVec2::new(5.0, 1.0)), map(Some(DVec2::X)));
    assert!(near(a, [2.0, 1.0]) && near(b, [10.0, 1.0]) && (at - 4.5).abs() < 1e-9 && width == 1.0, "{a} {b} {at}");
    let (a, b, at, _) = opening(&wall(DVec2::new(1.0, 1.0), DVec2::new(1.0, 5.0)), map(Some(DVec2::X)));
    assert!(near(a, [2.0, 1.0]) && near(b, [2.0, 5.0]) && (at - 2.0).abs() < 1e-9, "{a} {b} {at}");
    // the section of a column stands as it did
    let column = Shape::Linear(LinearDef { start: DVec3::new(1.0, 1.0, 0.0), end: DVec3::new(1.0, 1.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.3, height: 0.2 }, roll: 0.5, role: bim_core::LinearRole::Member });
    let Some(Shape::Linear(l)) = transformed(&column, &map(Some(DVec2::X))) else { panic!("a column") };
    assert!(l.roll == 0.5 && (l.start - DVec3::new(2.0, 1.0, 0.0)).length() < 1e-9);
    // by clicks: with X typed only how far they are along x counts; the same key lets it go
    let _ = app.update(Message::Transform(TransformKind::Scale));
    for (key, along) in [('y', Some(DVec2::Y)), ('y', None), ('x', Some(DVec2::X))] {
        let _ = app.update(Message::ToolAxis(key));
        assert_eq!(app.modeller.transform.as_ref().unwrap().along, along);
    }
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 5.0);
    click(&mut app, 15.0, 20.0);
    assert!(near(ends(&app, id).0, [0.0, 0.0]) && near(ends(&app, id).1, [6.0, 0.0]), "{}", ends(&app, id).1);
}

#[test]
fn a_number_typed_before_the_base_point_counts_from_the_middle_of_what_is_selected() {
    let (mut app, id) = a_wall();
    let lies = |app: &App, a: [f64; 2], b: [f64; 2], what: &str| {
        let now = ends(app, id);
        assert!(near(now.0, a) && near(now.1, b), "{what}: {} {}", now.0, now.1);
    };
    let begin = |app: &mut App, kind: TransformKind| {
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::Escape);
        app.select_modelled(id);
        let _ = app.update(Message::Transform(kind));
        assert!(app.tool_drawing() && app.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty()));
    };
    let axis = |app: &mut App, c: char| { let _ = app.update(Message::ToolAxis(c)); };
    // a quarter turn about its middle, in one step
    begin(&mut app, TransformKind::Rotate);
    enter(&mut app, "90");
    lies(&app, [2.0, -2.0], [2.0, 2.0], "turned");
    let _ = app.update(Message::Undo);
    lies(&app, [0.0, 0.0], [4.0, 0.0], "one step back");
    // twice as long about its middle; along y it stays as long as it is
    begin(&mut app, TransformKind::Scale);
    axis(&mut app, 'x');
    enter(&mut app, "2");
    lies(&app, [-2.0, 0.0], [6.0, 0.0], "scaled");
    let _ = app.update(Message::Undo);
    begin(&mut app, TransformKind::Scale);
    axis(&mut app, 'y');
    enter(&mut app, "2");
    lies(&app, [0.0, 0.0], [4.0, 0.0], "scaled along y");
    // a click makes what is typed too, wherever it is
    begin(&mut app, TransformKind::Scale);
    let _ = app.update(Message::ToolDigit('3'));
    assert_eq!(app.tool_readout().as_deref(), Some("× 3"));
    click(&mut app, 9.0, 9.0);
    assert!(app.modeller.transform.is_none());
    lies(&app, [-4.0, 0.0], [8.0, 0.0], "scaled by a click");
    let _ = app.update(Message::Undo);
    // a move waits for its base point, and keeps the axis typed before it: half a metre up, and
    // with a minus the other way
    for (typed, y) in [("500", 0.5), ("-500", 0.0)] {
        begin(&mut app, TransformKind::Move);
        axis(&mut app, 'y');
        assert!(!app.tool_digit('5'), "no distance yet");
        click(&mut app, 9.0, 9.0);
        enter(&mut app, typed);
        lies(&app, [0.0, y], [4.0, y], typed);
    }
    // a copy three metres on
    begin(&mut app, TransformKind::Copy);
    axis(&mut app, 'y');
    enter(&mut app, "3000");
    let walls = walls_of(&app);
    assert!(walls.len() == 2 && near(walls[1].0, [0.0, 3.0]) && near(walls[1].1, [4.0, 3.0]), "{walls:?}");
    // what says nothing of a number leaves the base point to be clicked
    begin(&mut app, TransformKind::Scale);
    assert!(!app.tool_digit('-') && !app.tool_digit('<') && !app.tool_tab());
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty()) && app.modeller.length_typed.is_empty());
}

#[test]
fn split_cuts_a_wall_in_two_where_it_is_clicked_and_a_drawn_line_too() {
    let (mut app, id) = a_wall();
    let _ = app.update(Message::SplitTool);
    assert!(app.modeller.split);
    // a click off every element cuts nothing; one on the wall cuts it there
    click(&mut app, 2.0, 9.0);
    assert_eq!(app.modeller.model.len(), 1);
    // (the click snaps as every click does: seen from this far, to the wall's middle)
    click(&mut app, 1.7, 0.0);
    assert_eq!(app.modeller.model.len(), 2);
    assert!(app.modeller.split, "on for the next cut");
    let other = app.modeller.model.iter().map(|e| e.id).find(|e| *e != id).unwrap();
    let ((a, b), (c, d)) = (ends(&app, id), ends(&app, other));
    assert!(near(a, [0.0, 0.0]) && near(b, [2.0, 0.0]) && near(c, [2.0, 0.0]) && near(d, [4.0, 0.0]), "{a} {b} {c} {d}");
    // unsnapped, the cut is where it is asked for
    let third = app.split_element(id, DVec2::new(0.6, 0.3)).expect("a cut");
    assert!(near(ends(&app, id).1, [0.6, 0.0]) && near(ends(&app, third).0, [0.6, 0.0]) && near(ends(&app, third).1, [2.0, 0.0]));
    let _ = app.update(Message::Undo);
    // a cut at an end makes nothing
    assert!(app.split_element(id, DVec2::new(0.0, 0.0)).is_none());
    assert_eq!(app.modeller.model.len(), 2);
    // Esc ends it, and one step takes the cut back
    let _ = app.update(Message::Escape);
    assert!(!app.modeller.split);
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 1);
    assert!(near(ends(&app, id).1, [4.0, 0.0]));
}

#[test]
fn a_ramp_is_drawn_with_two_clicks_and_rises_from_its_lower_end() {
    use bim_core::{PlanarDef, SlabRole};
    let (mut app, _) = a_wall();
    let before = app.modeller.model.len();
    let _ = app.update(Message::RampTool);
    assert!(app.modeller.ramp == Some(None) && app.ramp_hint(openaec_ui::Language::English).is_some());
    // its lower end, then its upper end six metres on
    click(&mut app, 0.0, 5.0);
    assert!(matches!(app.modeller.ramp, Some(Some(_))));
    assert_eq!(app.modeller.model.len(), before, "one click makes nothing yet");
    // the outline shows before the second click, and the bar says how steep
    let (sx, sy) = app.on_screen(DVec3::new(6.0, 5.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    assert!(!app.placing_overlay(iced::Color::BLACK).expect("a preview").faces.is_empty());
    assert!(app.ramp_hint(openaec_ui::Language::English).unwrap().contains("1:"), "{:?}", app.ramp_hint(openaec_ui::Language::English));
    click(&mut app, 6.0, 5.0);
    assert_eq!(app.modeller.model.len(), before + 1);
    assert_eq!(app.modeller.ramp, Some(None), "on for the next ramp");
    let grid = app.modeller.model.grid;
    let rise = app.ramp_rise();
    let (outline, slope, class) = app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, slope, role: SlabRole::Ramp, .. }, .. }) => Some((outline, slope, e.class())),
        _ => None,
    }).expect("a ramp");
    assert_eq!(class, "IfcRamp");
    // 1.2 m wide about the line clicked, rising from its last edge (the lower end) to the storey above
    let (lo, hi) = outline.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
    assert!((lo.x - 0.0).abs() < 1e-6 && (hi.x - 6.0).abs() < 1e-6 && (lo.y - 4.4).abs() < 1e-6 && (hi.y - 5.6).abs() < 1e-6, "{lo} {hi}");
    let slope = slope.expect("it rises");
    assert_eq!(slope.edge, 3);
    assert!((slope.angle.tan() - rise / 6.0).abs() < 1e-9 && rise > 0.0, "{} {rise}", slope.angle);
    assert!(near(outline[3], [0.0, 5.6]) && near(outline[0], [0.0, 4.4]), "its last edge is the lower end: {outline:?}");
    // Esc ends the tool; one step takes the ramp back
    let _ = app.update(Message::Escape);
    assert!(app.modeller.ramp.is_none());
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), before);
}

#[test]
fn a_move_follows_the_cursor_and_says_so_in_its_pointer() {
    let (mut app, id) = a_wall();
    let hover = |app: &mut App, x: f64, y: f64| {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    };
    assert_eq!(TransformKind::Move.pointer(), iced::mouse::Interaction::Move);
    assert_eq!(TransformKind::Copy.pointer(), iced::mouse::Interaction::Copy);
    let _ = app.update(Message::Transform(TransformKind::Move));
    // before the base point the cursor's point shows
    hover(&mut app, 0.5, 3.3);
    let before = app.placing_overlay(iced::Color::BLACK).expect("the cursor");
    assert!(before.faces.is_empty() && before.points.is_empty());
    // after it the wall hangs on the cursor, with the line it is moved along
    click(&mut app, 0.0, 3.3);
    hover(&mut app, 2.0, 6.3);
    let shown = app.placing_overlay(iced::Color::BLACK).expect("the wall at the cursor");
    let way = shown.faces.last().unwrap();
    assert!((way[0][0] - Vec3::new(0.0, 3.3, 0.0)).length() < 1e-3 && (way[0][1] - Vec3::new(2.0, 6.3, 0.0)).length() < 1e-3, "{way:?}");
    let ghost: Vec<Vec3> = shown.faces[..shown.faces.len() - 1].iter().flatten().flatten().copied().collect();
    assert!(!ghost.is_empty());
    let (lo, hi) = ghost.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    assert!((lo.x - 2.0).abs() < 0.3 && (hi.x - 6.0).abs() < 0.3 && lo.y > 2.5 && hi.y < 3.5, "{lo} {hi}");
    // the wall itself has not moved yet; the second click moves it there
    assert!(near(ends(&app, id).0, [0.0, 0.0]));
    click(&mut app, 2.0, 6.3);
    assert!(near(ends(&app, id).0, [2.0, 3.0]) && app.placing_overlay(iced::Color::BLACK).is_none());
}

#[test]
fn a_mirror_shows_its_axis_and_the_image_across_it_before_the_second_click() {
    let (mut app, id) = a_wall();
    let hover = |app: &mut App, x: f64, y: f64| {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    };
    let _ = app.update(Message::Transform(TransformKind::Mirror));
    // before the first click the cursor's point shows, and nothing else
    hover(&mut app, -1.0, 3.3);
    let before = app.placing_overlay(iced::Color::BLACK).expect("the cursor");
    assert!(before.faces.is_empty() && before.points.is_empty());
    // the axis from the first point to the cursor, and the wall's image across it
    click(&mut app, -1.0, 3.3);
    hover(&mut app, 5.3, 3.3);
    let shown = app.placing_overlay(iced::Color::BLACK).expect("the axis");
    assert_eq!(shown.points.len(), 1);
    let axis = shown.faces.last().unwrap();
    assert_eq!(axis.len(), 1);
    assert!((axis[0][0] - Vec3::new(-1.0, 3.3, 0.0)).length() < 1e-3 && (axis[0][1] - Vec3::new(5.3, 3.3, 0.0)).length() < 1e-3, "{axis:?}");
    let image: Vec<Vec3> = shown.faces[..shown.faces.len() - 1].iter().flatten().flatten().copied().collect();
    assert!(!image.is_empty(), "the wall across the axis");
    let (lo, hi) = image.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    assert!(lo > 6.0 && hi < 7.2, "about y = 6.6: {lo} to {hi}");
    // it turns with the cursor: an upright axis puts the image to the other side
    hover(&mut app, -1.0, 8.0);
    let turned = app.placing_overlay(iced::Color::BLACK).unwrap();
    let xs: Vec<f32> = turned.faces[..turned.faces.len() - 1].iter().flatten().flatten().map(|p| p.x).collect();
    assert!(xs.iter().all(|x| *x < -1.9 && *x > -6.1), "{xs:?}");
    // the second click makes what was shown, and the preview is gone
    click(&mut app, -1.0, 8.0);
    assert!(app.modeller.transform.is_none() && app.placing_overlay(iced::Color::BLACK).is_none());
    assert_eq!(app.modeller.model.len(), 2);
    assert!(near(ends(&app, id).0, [0.0, 0.0]), "the wall itself stays");
}

#[test]
fn an_array_makes_a_row_of_copies_a_step_apart_and_is_one_step_to_take_back() {
    let (mut app, _) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::Array));
    click(&mut app, 10.0, 5.0);
    click(&mut app, 10.0, 8.0);
    // the points are in: nothing is made until the number is given
    assert_eq!(app.modeller.model.len(), 1);
    assert!(app.array_counting());
    assert_eq!(app.placing_overlay(iced::Color::BLACK).unwrap().faces.len() % 2, 0, "three to begin with: two copies shown");
    assert!(!app.tool_digit('<'), "the number is digits");
    enter(&mut app, "4");
    let walls = walls_of(&app);
    assert_eq!(walls.len(), 4);
    for (k, (a, b)) in walls.iter().enumerate() {
        assert!(near(*a, [0.0, 3.0 * k as f64]) && near(*b, [4.0, 3.0 * k as f64]), "{k}: {a} {b}");
    }
    assert!(app.modeller.transform.is_none() && app.modeller.length_typed.is_empty());
    assert_eq!(app.selected_modelled().len(), 3, "the copies are selected");
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 1, "one step back takes the row");
    // the number is kept for the next array, which a click makes as it is
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::Transform(TransformKind::Array));
    click(&mut app, 10.0, 5.0);
    click(&mut app, 10.0, 6.0);
    click(&mut app, 20.0, 20.0);
    assert_eq!(walls_of(&app).len(), 4);
}

#[test]
fn an_array_to_the_last_spreads_its_copies_and_takes_a_typed_distance() {
    let (mut app, _) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::Array));
    // Tab: the points say where the last one comes
    assert!(app.tool_tab() && app.modeller.array_last);
    click(&mut app, 10.0, 5.0);
    let (x, y) = app.on_screen(DVec3::new(10.0, 9.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
    enter(&mut app, "6000");
    assert!(app.array_counting(), "the distance is in, the number is next");
    enter(&mut app, "5");
    let walls = walls_of(&app);
    assert_eq!(walls.len(), 5);
    for (k, (a, _)) in walls.iter().enumerate() {
        assert!(near(*a, [0.0, 1.5 * k as f64]), "{k}: {a}");
    }
}

#[test]
fn a_radial_array_turns_its_copies_about_the_centre() {
    let (mut app, _) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::ArrayRadial));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    click(&mut app, 0.0, 5.0);
    assert!(app.array_counting() && app.modeller.model.len() == 1);
    enter(&mut app, "3");
    let walls = walls_of(&app);
    assert_eq!(walls.len(), 3);
    assert!(near(walls[1].1, [0.0, 4.0]) && near(walls[2].1, [-4.0, 0.0]), "a quarter turn each: {:?}", walls);
    // to the last, a whole turn typed: spread evenly round the circle
    let _ = app.update(Message::Undo);
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::Transform(TransformKind::ArrayRadial));
    app.modeller.array_last = true;
    click(&mut app, 0.0, 0.0);
    enter(&mut app, "360");
    assert!(app.array_counting());
    enter(&mut app, "4");
    let walls = walls_of(&app);
    assert_eq!(walls.len(), 4);
    assert!(near(walls[1].1, [0.0, 4.0]) && near(walls[2].1, [-4.0, 0.0]) && near(walls[3].1, [0.0, -4.0]), "{:?}", walls);
}

#[test]
fn ar_is_the_array_of_what_is_selected_and_the_arc_with_nothing_selected() {
    let (mut app, _) = a_wall();
    use suite_modeller::keys::ModelKey;
    let l = openaec_ui::Language::English;
    let _ = app.update(Message::ModelKey(ModelKey::Array, l));
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::Array));
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::ModelKey(ModelKey::ArrayRadial, l));
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::ArrayRadial));
    // nothing selected: the arc on the view, as before
    let _ = app.update(Message::Escape);
    app.click(None, false);
    assert!(app.selected_modelled().is_empty());
    let _ = app.update(Message::ModelKey(ModelKey::Array, l));
    assert!(app.modeller.transform.is_none());
}

#[test]
fn mirror_makes_a_copy_across_the_axis_that_keeps_its_sides_and_its_openings() {
    let (mut app, id) = a_wall();
    // a door 0.5 from the wall's start
    let grid = app.modeller.model.grid;
    let mut e = app.modeller.model.get(id).cloned().unwrap();
    let mut shape = e.shape_in_project(&grid);
    if let Shape::Planar(p) = &mut shape {
        p.openings.push(Opening { along: 0.5, sill: 0.0, width: 0.9, height: 2.1, framing: None });
    }
    e = e.reshaped(&grid, shape);
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    app.select_modelled(id);
    let _ = app.update(Message::Transform(TransformKind::Mirror));
    // the axis: the line x = 5
    click(&mut app, 5.0, -3.0);
    click(&mut app, 5.0, 3.0);
    assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcWall").count(), 2, "the wall and its mirror image");
    let copy = app.selected_modelled()[0];
    assert_ne!(copy, id);
    let (a, b) = ends(&app, copy);
    // its ends changed places, so it still runs the way the first does
    assert!(near(a, [6.0, 0.0]) && near(b, [10.0, 0.0]), "{a} {b}");
    let Shape::Planar(p) = app.modeller.model.get(copy).unwrap().shape_in_project(&grid) else { panic!() };
    // the door, 0.5 from the first's start, is 0.5 from the image's end: at x = 9.5 back to 8.6
    assert!((p.openings[0].along - 2.6).abs() < 1e-9, "{:?}", p.openings);
}

#[test]
fn a_connector_on_the_end_of_a_channel_stays_at_that_end_when_it_is_mirrored_or_flipped() {
    use bim_core::ProfileDef;
    let (mut app, _) = a_wall();
    let channel = Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::steel("UPN 200").unwrap(), roll: 0.0, role: Default::default() });
    let id = app.add_element("Channel", None, channel).unwrap();
    let stiffeners = bim_library::joint::entry("steel.stiffener.one").unwrap().joint;
    app.modeller.model.connect_with(&[id], &stiffeners, "Stiffeners").unwrap();
    app.show_modelled();
    // where the stiffeners of a channel stand along x
    let stand = |app: &App, id: ElementId| {
        let model = &app.modeller.model;
        let joint = model.connections_of(id).next().expect("its stiffeners");
        let (lo, hi) = model.evaluate(joint.id).unwrap()[0].solid.bounds();
        model.grid.origin(joint.tile).x + (lo.x + hi.x) / 2.0
    };
    let was = stand(&app, id);
    assert!(was > 3.0, "at its end: {was}");
    app.select_modelled(id);
    let _ = app.update(Message::Transform(TransformKind::Mirror));
    // across x = 10
    click(&mut app, 10.0, -3.0);
    click(&mut app, 10.0, 3.0);
    let image = app.selected_modelled()[0];
    assert_ne!(image, id);
    assert!((stand(&app, image) - (20.0 - was)).abs() < 0.02, "{} mirrors {was}", stand(&app, image));
    assert!((stand(&app, id) - was).abs() < 1e-9);
    // flipped about its own axis: still at the same end
    app.modeller.transform = None;
    app.select_modelled(id);
    let _ = app.update(Message::FlipMembers);
    assert!((stand(&app, id) - was).abs() < 0.02, "{} was {was}", stand(&app, id));
}

#[test]
fn a_frame_copied_or_mirrored_keeps_its_plates_and_bolts() {
    use bim_core::{ConnectionKind, ProfileDef};
    let (mut app, wall) = a_wall();
    app.modeller.model.remove(wall);
    let steel = |start: [f64; 3], end: [f64; 3], profile: &str, roll: f64| Shape::Linear(LinearDef { start: DVec3::from(start), end: DVec3::from(end), profile: ProfileDef::steel(profile).unwrap(), roll, role: Default::default() });
    let column = app.add_element("Column", None, steel([0.0, 0.0, 0.0], [0.0, 0.0, 4.0], "HEA 200", std::f64::consts::FRAC_PI_2)).unwrap();
    let beam = app.add_element("Beam", None, steel([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], "IPE 300", 0.0)).unwrap();
    let _ = app.update(Message::ConnectFrame);
    // a plate thicker than the one a frame gets by itself
    let joints = |app: &App| -> Vec<(ElementId, bim_core::ConnectionDef)> { app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some((e.id, c.clone())), _ => None }).collect() };
    let (joint, mut def) = joints(&app).remove(0);
    let ConnectionKind::EndPlate(plate) = &mut def.kind else { panic!("{def:?}") };
    plate.thickness = 0.03;
    let mut e = app.modeller.model.get(joint).unwrap().clone();
    e.shape = Shape::Connection(def.clone());
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    app.keep_model_history();
    for (kind, clicks) in [(TransformKind::Copy, [(0.0, 0.0), (0.0, 8.0)]), (TransformKind::Mirror, [(-6.0, -3.0), (-6.0, 3.0)])] {
        app.select_modelled_all(&[column, beam]);
        let _ = app.update(Message::Transform(kind));
        for (x, y) in clicks {
            click(&mut app, x, y);
        }
        assert!(app.modeller.refusal.is_none(), "{kind:?}: {:?}", app.modeller.refusal);
        let now = joints(&app);
        assert_eq!(now.len(), 2, "{kind:?}: one connection more, and no plain join beside it: {now:?}");
        let (copy, of) = now.iter().find(|(id, _)| *id != joint).unwrap();
        assert_eq!(of.kind, def.kind, "{kind:?}: with the sizes it had");
        assert!(!of.joins(column) && !of.joins(beam));
        let parts = |id: ElementId| app.modeller.model.evaluate(id).unwrap().len();
        assert_eq!(parts(*copy), parts(joint), "{kind:?}");
        let _ = app.update(Message::Undo);
        assert_eq!(joints(&app).len(), 1, "{kind:?}: one step back takes the copy with its connection");
        assert_eq!(app.modeller.model.len(), 3);
        app.modeller.transform = None;
    }
}

/// A ledge beam from (`x`, 0) to (`x` + 6, 0), its nib to the south, with closer stirrups over
/// its first metre.
fn a_ledge_beam(app: &mut App, x: f64) -> ElementId {
    use bim_core::{LinearDef, ProfileDef};
    let shape = bim_library::ProfileShape::Ledge { h: 1.0, b: 0.5, web: 0.2, left: 0.1, left_seat: 0.4, right_seat: 0.7, nib: 0.1, nib_h: 0.2 };
    let profile = ProfileDef::Catalogue { designation: "Ledge".into(), shape };
    let id = app.add_element("Beam", None, Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 3.0), end: DVec3::new(x + 6.0, 0.0, 3.0), profile, roll: 0.0, role: Default::default() })).unwrap();
    let mut e = app.modeller.model.get(id).cloned().unwrap();
    e.reinforcement = Some(Default::default());
    e.extras = vec![bim_core::reinforcement::Extra::Stirrups { from: 0.0, to: 1.0, diameter: 0.008, spacing: 0.1, sort: None }];
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    id
}

/// How far a member of [`a_ledge_beam`] stands out below its shoulder, to the south and to the
/// north, and the middle of its closer stirrups.
fn ledge_sides(app: &App, id: ElementId) -> (f64, f64, f64) {
    let model = &app.modeller.model;
    let e = model.get(id).unwrap();
    let origin = model.grid.origin(e.tile);
    let (mut south, mut north) = (f64::MAX, f64::MIN);
    let concrete = model.evaluate(id).unwrap().into_iter().find(|p| p.class != bim_core::reinforcement::BAR_CLASS).unwrap();
    for p in bim_core::Mesh::of(&concrete.solid).unwrap().positions {
        let p = origin + p;
        // (between the underside of the nib and its top)
        if p.z > 2.65 && p.z < 2.95 { (south, north) = (south.min(p.y), north.max(p.y)); }
    }
    let Shape::Linear(l) = e.shape_in_project(&model.grid) else { panic!() };
    let bim_core::reinforcement::Extra::Stirrups { from, to, .. } = e.extras[0] else { panic!() };
    (south, north, (l.start + (l.end - l.start).normalize() * ((from + to) / 2.0)).x)
}

#[test]
fn a_beam_whose_sides_differ_is_mirrored_with_its_profile_and_its_reinforcement() {
    let (mut app, _) = a_wall();
    let id = a_ledge_beam(&mut app, 0.0);
    let was = ledge_sides(&app, id);
    assert!((was.0 + 0.3).abs() < 1e-6 && (was.2 - 0.5).abs() < 1e-9, "the nib is at the south: {was:?}");
    app.select_modelled(id);
    let _ = app.update(Message::Transform(TransformKind::Mirror));
    // across x = 10: its image has the nib at the south too, and its closer stirrups at the far end
    click(&mut app, 10.0, -3.0);
    click(&mut app, 10.0, 3.0);
    let image = app.selected_modelled()[0];
    assert_ne!(image, id);
    let now = ledge_sides(&app, image);
    assert!((now.0 - was.0).abs() < 1e-6 && (now.1 - was.1).abs() < 1e-6 && (now.2 - 19.5).abs() < 1e-9, "{now:?} of {was:?}");
}

#[test]
fn beams_are_flipped_about_their_own_axis_in_one_step() {
    let (mut app, _) = a_wall();
    let ids = [a_ledge_beam(&mut app, 0.0), a_ledge_beam(&mut app, 20.0)];
    let was = ids.map(|id| ledge_sides(&app, id));
    app.keep_model_history();
    app.select_modelled(ids[0]);
    app.select_modelled_all(&ids);
    let _ = app.update(Message::FlipMembers);
    for (id, was) in ids.iter().zip(was) {
        let now = ledge_sides(&app, *id);
        // the sides change places, the stirrups stay where they are
        assert!((now.0 + was.1).abs() < 1e-6 && (now.1 + was.0).abs() < 1e-6 && (now.2 - was.2).abs() < 1e-9, "{now:?} of {was:?}");
    }
    assert_eq!(app.selected_modelled().len(), 2, "they stay selected");
    let _ = app.update(Message::Undo);
    assert_eq!(ids.map(|id| ledge_sides(&app, id)), was);
    // a beam that is the same on both sides has nothing to flip
    let plain = app.add_element("Beam", None, Shape::Linear(bim_core::LinearDef { start: DVec3::new(0.0, 9.0, 3.0), end: DVec3::new(6.0, 9.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0, role: Default::default() })).unwrap();
    app.select_modelled(plain);
    assert!(app.members_to_flip().is_empty());
}

#[test]
fn the_reinforcement_of_a_beam_is_given_to_those_of_its_type_without_any() {
    use bim_core::reinforcement::Extra;
    let (mut app, _) = a_wall();
    let ids: Vec<_> = (0..4).map(|k| a_ledge_beam(&mut app, 20.0 * f64::from(k))).collect();
    let change = |app: &mut App, id, f: &dyn Fn(&mut bim_core::Element)| { let mut e = app.modeller.model.get(id).cloned().unwrap(); f(&mut e); app.modeller.model.replace(e).unwrap(); };
    // the first with closer stirrups at both ends; the second has its own; the third is longer
    // and the fourth has another profile, both without any
    let closer = |from: f64, to: f64| Extra::Stirrups { from, to, diameter: 0.008, spacing: 0.1, sort: None };
    change(&mut app, ids[0], &|e| e.extras = vec![closer(0.2, 1.2), closer(4.8, 5.8)]);
    change(&mut app, ids[2], &|e| { (e.reinforcement, e.extras) = (None, Vec::new()); if let Shape::Linear(l) = &mut e.shape { l.end.x += 2.0; } });
    change(&mut app, ids[3], &|e| { (e.reinforcement, e.extras) = (None, Vec::new()); if let Shape::Linear(l) = &mut e.shape { l.profile = bim_core::ProfileDef::Rectangle { width: 0.3, height: 0.5 }; } });
    app.show_modelled();
    app.keep_model_history();
    let own = app.modeller.model.get(ids[1]).cloned();
    app.select_modelled(ids[0]);
    let _ = app.update(Message::ReinforceType);
    let get = |app: &App, k: usize| app.modeller.model.get(ids[k]).cloned().unwrap();
    assert_eq!(get(&app, 2).reinforcement, get(&app, 0).reinforcement);
    let Extra::Stirrups { from, to, .. } = get(&app, 2).extras[1] else { panic!() };
    assert!((from - 6.8).abs() < 1e-9 && (to - 7.8).abs() < 1e-9, "as far from its own end: {from} {to}");
    assert_eq!(get(&app, 2).extras[0], closer(0.2, 1.2));
    assert!(Some(get(&app, 1)) == own && get(&app, 3).reinforcement.is_none());
    let _ = app.update(Message::Undo);
    assert!(get(&app, 2).reinforcement.is_none() && get(&app, 2).extras.is_empty());
}

#[test]
fn a_beam_gets_closer_stirrups_and_more_bars_at_a_press() {
    use bim_core::reinforcement::Extra;
    use crate::app::kinds::modeller::rebar::MemberExtra;
    let (mut app, _) = a_wall();
    let line = bim_core::LinearDef { role: Default::default(), start: DVec3::new(0.0, 20.0, 3.0), end: DVec3::new(7.0, 20.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.5, height: 0.54 }, roll: 0.0 };
    let id = app.add_element("Beam", None, Shape::Linear(line)).unwrap();
    app.show_modelled();
    app.keep_model_history();
    app.select_modelled(id);
    let _ = app.update(Message::Reinforce(true));
    let extras = |app: &App| app.modeller.model.get(id).unwrap().extras.clone();
    let _ = app.update(Message::ExtraAdd(MemberExtra::EndStirrups));
    let r = app.modeller.model.get(id).unwrap().reinforcement.unwrap();
    let [Extra::Stirrups { from: a, to: b, spacing, .. }, Extra::Stirrups { from: c, to: d, .. }] = extras(&app)[..] else { panic!("{:?}", extras(&app)) };
    assert!((a - r.cover).abs() < 1e-9 && (b - a - 1.0).abs() < 1e-9 && (d - 7.0 + r.cover).abs() < 1e-9 && (d - c - 1.0).abs() < 1e-9);
    assert_eq!(spacing, r.spacing / 2.0);
    let _ = app.update(Message::ExtraAdd(MemberExtra::Below));
    let _ = app.update(Message::ExtraAdd(MemberExtra::EndTops));
    assert!(matches!(extras(&app)[2..], [Extra::Bars { top: false, .. }, Extra::Bars { top: true, .. }, Extra::Bars { top: true, .. }]));
    // a step each
    let _ = app.update(Message::Undo);
    assert_eq!(extras(&app).len(), 3);
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    assert!(extras(&app).is_empty());
}

#[test]
fn a_pile_cap_gets_a_basket_and_a_column_a_cage() {
    use bim_core::reinforcement::BarKind;
    let (mut app, _) = a_wall();
    let block = |app: &mut App, x: f64, width: f64, height: f64, up: f64| {
        let line = bim_core::LinearDef { role: Default::default(), start: DVec3::new(x, 20.0, -up), end: DVec3::new(x, 20.0, 0.0), profile: bim_core::ProfileDef::Rectangle { width, height }, roll: 0.0 };
        app.add_element("Column", None, Shape::Linear(line)).unwrap()
    };
    let (cap, column) = (block(&mut app, 0.0, 2.2, 3.1, 1.2), block(&mut app, 10.0, 0.4, 0.4, 3.0));
    app.show_modelled();
    app.keep_model_history();
    let given = |app: &App, id| app.modeller.model.get(id).unwrap().reinforcement;
    app.select_modelled(column);
    let _ = app.update(Message::Reinforce(true));
    assert!(given(&app, column).is_some_and(|r| !r.basket));
    app.select_modelled(cap);
    let _ = app.update(Message::Reinforce(true));
    let laid = given(&app, cap).unwrap();
    assert!(laid.basket && laid.bottom.count == 14 && laid.side.count == 20, "{laid:?}");
    let rows = laid.bars(&bim_core::Profile::rectangle(2.2, 3.1).unwrap(), 1.2).unwrap();
    assert_eq!(rows.iter().map(|b| b.kind).collect::<Vec<_>>(), [BarKind::Top, BarKind::Bottom, BarKind::Side, BarKind::Stirrup, BarKind::Top]);
    // its sizes are those of a basket, and it can be a cage again: a step each
    let _ = app.update(Message::Basket(false));
    assert!(!given(&app, cap).unwrap().basket);
    let _ = app.update(Message::Undo);
    assert_eq!(given(&app, cap), Some(laid));
    let _ = app.update(Message::Undo);
    assert_eq!(given(&app, cap), None);
    // the caps have a schedule of their own: equal ones under one mark, what has none last
    app.select_modelled(cap);
    let _ = app.update(Message::Reinforce(true));
    {
        let more = [("PO10", 4.0, 2.2), ("PO2", 30.0, 1.0), ("PO2", 34.0, 1.0)].map(|(mark, x, wide)| {
            let id = block(&mut app, x, wide, 2.2, 1.2);
            let mut e = app.modeller.model.get(id).unwrap().clone();
            (e.mark, e.reinforcement) = (Some(mark.into()), Some(laid));
            app.modeller.model.edit_connected(vec![e], &[]).unwrap();
            id
        });
        app.show_modelled();
        let listed = app.schedules.iter().find(|s| ["Poerenstaat", "Pile cap schedule"].contains(&s.name.as_str())).expect("a schedule");
        let said: Vec<String> = listed.rows.iter().map(|r| r.cells.iter().enumerate().filter(|(k, _)| *k != 5 && *k != 6 && *k != 7).map(|(_, c)| c.clone().unwrap_or_default()).collect::<Vec<_>>().join(" ")).collect();
        assert_eq!((listed.columns.len(), said.len()), (9, 4), "{said:?}");
        assert_eq!(said[..3], ["PO2 2 2200 1000 1200 5.3", "PO10 1 2200 2200 1200 5.8", " 1 3100 2200 1200 8.2"]);
        assert!(said[3].contains(" 4 ") && said[3].ends_with(" 19.3"), "{said:?}");
        assert_eq!(listed.rows[0].elements, [more[1].0, more[2].0]);
        // on a sheet it is a table that says the same, and follows it
        let name = listed.name.clone();
        app.keep_model_history();
        let _ = app.update(Message::NewSheet("Caps"));
        let sheet: std::sync::Arc<str> = app.active_doc_sheet.as_deref().unwrap().into();
        assert!(app.schedules_to_place(app.document.sheet(&sheet).unwrap()).contains(&name));
        let _ = app.update(Message::PlaceSchedule(sheet.clone(), name.clone()));
        let placed = app.document.sheet(&sheet).unwrap().views[0].plan.clone();
        assert!(!app.schedules_to_place(app.document.sheet(&sheet).unwrap()).contains(&name), "once on a sheet");
        let table = |app: &App| app.document.view_tags(&placed).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
        let all = table(&app);
        assert!([&name[..], "PO2", "PO10", "2200", "19.3"].iter().all(|t| all.iter().any(|a| a == t)), "{all:?}");
        app.select_modelled(more[0]);
        let _ = app.update(Message::DeletePicked);
        assert!(!table(&app).iter().any(|t| t == "PO10"), "{:?}", table(&app));
        let _ = app.update(Message::Undo);
        assert_eq!(table(&app), all);
        let _ = app.update(Message::Undo);
        assert!(app.document.sheet(&sheet).is_some_and(|s| s.views.is_empty()), "placing it is a step");
    }
}

#[test]
fn align_moves_the_wall_square_to_the_line_clicked_first() {
    let (mut app, id) = a_wall();
    // a second wall along y = 3 to align to
    let shape = app.shape_for(ModelTool::Wall, DVec3::new(-2.0, 3.0, 0.0), DVec3::new(8.0, 3.0, 0.0));
    let other = app.add_element("Wall", None, shape).unwrap();
    app.show_modelled();
    app.select_modelled(id);
    let _ = app.update(Message::Transform(TransformKind::Align));
    click(&mut app, 12.0, 12.0);
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.line.is_none()), "a click on no line is not taken");
    click(&mut app, 7.0, 3.0);
    click(&mut app, 0.0, 0.0);
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 3.0]) && near(b, [4.0, 3.0]), "up to the line, not along it: {a} {b}");
    assert!(app.modeller.transform.is_none());
    // nothing selected: the wall under the second click moves, and its face clicked comes
    // onto the face clicked of the other
    app.sel.clear();
    let half = match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(w) => w.total_thickness() / 2.0,
        other => panic!("{other:?}"),
    };
    let _ = app.update(Message::Transform(TransformKind::Move));
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.is_empty()), "a move with nothing selected waits for its first click");
    let _ = app.update(Message::Escape);
    assert!(app.modeller.transform.is_none());
    app.select_modelled(id);
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 0.0, 3.0);
    click(&mut app, 0.0, 0.0);
    app.sel.clear();
    let _ = app.update(Message::Transform(TransformKind::Align));
    assert!(app.modeller.transform.is_some(), "Align starts with nothing selected");
    // the far face of the other wall, then the near face of this one
    click(&mut app, 7.0, 3.0 + half);
    click(&mut app, 2.0, -half);
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 3.0 + 2.0 * half]) && near(b, [4.0, 3.0 + 2.0 * half]), "face on face: {a} {b}");
    let _ = other;
}

#[test]
fn align_brings_a_wall_end_onto_a_line_across_it_as_its_shape_handle_would_in_one_step() {
    let (mut app, id) = a_wall();
    // a wall across at x = 6, its face toward ours at 6 - half
    let shape = app.shape_for(ModelTool::Wall, DVec3::new(6.0, -3.0, 0.0), DVec3::new(6.0, 3.0, 0.0));
    app.add_element("Wall", None, shape).unwrap();
    app.show_modelled();
    app.keep_model_history();
    app.select_modelled(id);
    let half = match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(w) => w.total_thickness() / 2.0,
        other => panic!("{other:?}"),
    };
    let _ = app.update(Message::Transform(TransformKind::Align));
    click(&mut app, 6.0 - half, 2.0);
    // the end of the wall: it runs on to the face, its start stays
    click(&mut app, 4.0, 0.0);
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 0.0]) && near(b, [6.0 - half, 0.0]), "the end onto the face: {a} {b}");
    let _ = app.update(Message::Undo);
    let (a, b) = ends(&app, id);
    assert!(near(a, [0.0, 0.0]) && near(b, [4.0, 0.0]), "one step back: {a} {b}");
}

#[test]
fn align_to_the_top_of_a_floor_brings_a_wall_top_onto_it_and_moves_nothing_else() {
    let (mut app, id) = a_wall();
    let outline = vec![DVec2::new(10.0, 0.0), DVec2::new(14.0, 0.0), DVec2::new(14.0, 4.0), DVec2::new(10.0, 4.0)];
    let slab = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.5, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
    app.add_element("Floor", None, slab).unwrap();
    app.show_modelled();
    app.keep_model_history();
    app.sel.clear();
    let _ = app.update(Message::Transform(TransformKind::Align));
    // the floor's top, clicked inside it away from its edges: a face, not a line
    click(&mut app, 12.0, 2.0);
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.line.is_none() && t.plane.is_some_and(|(on, n)| (on.z - 3.5).abs() < 1e-9 && n == DVec3::Z)), "the floor's top is the reference");
    // the wall's top, seen from above: its height runs up to the floor's top, its foot stays
    click(&mut app, 2.0, 0.0);
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, start, end }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert_eq!((base, height), (0.0, 3.5));
    assert!(near(start, [0.0, 0.0]) && near(end, [4.0, 0.0]), "it does not move: {start} {end}");
    assert!(app.modeller.transform.is_none());
}

#[test]
fn esc_drops_the_points_then_the_transform_and_nothing_selected_waits_for_a_click() {
    let (mut app, id) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 1.0, 1.0);
    let _ = app.update(Message::Escape);
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty()));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.transform.is_none());
    assert!(near(ends(&app, id).0, [0.0, 0.0]), "nothing moved");
    app.sel.clear();
    let _ = app.update(Message::Transform(TransformKind::Move));
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.is_empty() && t.points.is_empty()), "it waits for a click on an element");
}

#[test]
fn x_and_shift_hold_a_move_from_its_first_point_whatever_the_second_click_lands_on() {
    use crate::app::kinds::modeller::snaps::AxisHold;
    let (mut app, id) = a_wall();
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 10.0, 5.0);
    let _ = app.update(Message::ToolAxis('x'));
    assert_eq!(app.modeller.axis_hold, Some(AxisHold::X));
    click(&mut app, 12.0, 8.0);
    assert!(near(ends(&app, id).0, [2.0, 0.0]), "{}", ends(&app, id).0);
    assert!(app.modeller.axis_hold.is_none(), "the click lets the axis go");
    // Shift holds it to the nearest angle step: straight up here
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 10.0, 5.0);
    let _ = app.update(Message::Modifiers(iced::keyboard::Modifiers::SHIFT));
    click(&mut app, 12.0, 9.0);
    assert!(near(ends(&app, id).0, [2.0, 4.0]), "{}", ends(&app, id).0);
    // without either it goes where it is clicked
    let _ = app.update(Message::Modifiers(iced::keyboard::Modifiers::empty()));
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 10.0, 5.0);
    click(&mut app, 12.0, 9.0);
    assert!(near(ends(&app, id).0, [4.0, 8.0]), "{}", ends(&app, id).0);
}

#[test]
fn a_click_with_a_distance_typed_goes_that_far_and_a_minus_goes_the_other_way() {
    let (mut app, id) = a_wall();
    let type_in = |app: &mut App, typed: &str| typed.chars().for_each(|c| assert!(app.tool_digit(c), "{typed}"));
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 10.0, 5.0);
    type_in(&mut app, "1500");
    click(&mut app, 15.0, 5.0);
    assert!(near(ends(&app, id).0, [1.5, 0.0]), "{}", ends(&app, id).0);
    assert!(app.modeller.length_typed.is_empty() && app.modeller.transform.is_none());
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 10.0, 5.0);
    app.modeller.cursor = Some(DVec3::new(15.0, 5.0, 0.0));
    type_in(&mut app, "-1500,5");
    let _ = app.update(Message::MeasureFinish);
    assert!(near(ends(&app, id).0, [-0.0005, 0.0]), "{}", ends(&app, id).0);
}

#[test]
fn every_line_a_box_took_is_copied_and_arrayed_and_one_step_takes_it_back() {
    use crate::app::drawings::marks::DrawKind;
    let (mut app, _) = a_wall();
    app.click(None, false);
    let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
    let _ = app.update(Message::NewPlan(level));
    app.anim = None;
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
    for y in [20.0, 22.0] {
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, vec![[[20.0, y], [21.0, y]]]));
    }
    app.set_lines_picked(vec![0, 1]);
    let starts = |app: &App| app.document.view_lines(&plan).iter().map(|l| l[0].map(|v| (v * 1e6).round() / 1e6)).collect::<Vec<_>>();
    let _ = app.update(Message::Transform(TransformKind::Copy));
    click(&mut app, -10.0, -10.0);
    click(&mut app, -15.0, -10.0);
    assert_eq!(starts(&app), [[20.0, 20.0], [20.0, 22.0], [15.0, 20.0], [15.0, 22.0]]);
    assert_eq!(app.lines_picked(), [2, 3], "the copies are picked");
    let _ = app.update(Message::Undo);
    assert_eq!(starts(&app).len(), 2, "one step");
    app.set_lines_picked(vec![0, 1]);
    let _ = app.update(Message::Transform(TransformKind::Array));
    click(&mut app, -10.0, -10.0);
    click(&mut app, -15.0, -10.0);
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(starts(&app).len(), 6, "three of both");
    let _ = app.update(Message::Undo);
    assert_eq!(starts(&app).len(), 2, "one step");
}

#[test]
fn a_command_begun_ends_the_one_before_it_and_another_view_starts_it_anew() {
    use crate::app::drawings::marks::DrawKind;
    let (mut app, _) = a_wall();
    app.modeller.in_modeller = true;
    let on = |app: &App| app.commands_on().iter().filter(|on| **on).count();
    // one after the other: never two that wait for the same click
    let begin: [Message; 8] = [
        Message::Transform(TransformKind::Move),
        Message::ModelTool(Some((ModelTool::Wall, "Wall"))),
        Message::DrawTool(Some(DrawKind::Line)),
        Message::ModelTool(Some((ModelTool::Wall, "Wall"))),
        Message::LabelTool(Some(false)),
        Message::GridTool,
        Message::NoteTool(true),
        Message::Transform(TransformKind::Copy),
    ];
    for (k, message) in begin.into_iter().enumerate() {
        let _ = app.update(message);
        assert_eq!(on(&app), 1, "message {k}: {:?}", app.commands_on());
    }
    // (a dimension is measured in 3D, and drawn on a plan: either way the copy is over)
    let _ = app.update(Message::DimensionTool(true));
    assert_eq!((on(&app), app.measure.tool), (0, Some(crate::measure::Tool::Dimension)));
    let _ = app.update(Message::DimensionTool(false));
    // a wall begun on one storey does not end on the next: the tool stays, its point goes
    // (a new model has a level and no plan of it yet)
    app.document.add_level("Level 1", 3.0).unwrap();
    for level in app.document.levels().iter().map(|l| l.path.clone()).collect::<Vec<_>>() {
        app.level_added(&level);
    }
    app.show_modelled();
    let plans: Vec<String> = app.document.plans().iter().map(|p| p.path.clone()).collect();
    app.open_plan(&plans[0]);
    let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
    app.modeller.points.push(DVec3::new(1.0, 1.0, 0.0));
    let _ = app.update(Message::OpenPlan(plans[1].as_str().into()));
    assert_eq!(app.shown_view(), Some(plans[1].as_str()));
    assert!(app.modeller.tool.is_some() && app.modeller.points.is_empty());
}

#[test]
fn a_beam_cut_in_two_leaves_each_connection_with_the_part_it_is_on() {
    use bim_core::LinearKind;
    let (mut app, _) = a_wall();
    let beam = |app: &mut App, a: DVec3, b: DVec3| {
        let shape = app.shape_for(ModelTool::Linear(LinearKind::Beam), a, b);
        app.add_element("Beam", None, shape).unwrap()
    };
    let main = beam(&mut app, DVec3::new(0.0, 10.0, 0.0), DVec3::new(6.0, 10.0, 0.0));
    let left = beam(&mut app, DVec3::new(0.0, 10.0, 0.0), DVec3::new(0.0, 14.0, 0.0));
    let right = beam(&mut app, DVec3::new(6.0, 10.0, 0.0), DVec3::new(6.0, 14.0, 0.0));
    app.joins_follow(&[main, left, right]);
    app.keep_model_history();
    let with = |app: &App, id: ElementId| app.modeller.model.connections_of(id).filter_map(|e| if let Shape::Connection(c) = &e.shape { c.members().find(|m| *m != id) } else { None }).collect::<Vec<_>>();
    assert_eq!((with(&app, left), with(&app, right)), (vec![main], vec![main]));
    let new = app.split_element(main, DVec2::new(2.0, 10.0)).expect("a cut");
    assert_eq!((with(&app, left), with(&app, right)), (vec![main], vec![new]), "the far connection goes with the far part");
    assert_eq!(app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).count(), 2, "and none between the parts, which run on");
    let _ = app.update(Message::Undo);
    assert_eq!((with(&app, left), with(&app, right)), (vec![main], vec![main]), "one step");
}

#[test]
fn offset_copies_the_wall_selected_to_the_side_clicked_and_on_from_there() {
    let (mut app, id) = a_wall();
    let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
    let _ = app.update(Message::NewPlan(level));
    app.anim = None;
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app.click(None, false);
    let _ = app.update(Message::OffsetTool);
    assert!(app.modeller.offset.is_none(), "nothing is selected");
    app.select_modelled(id);
    let _ = app.update(Message::OffsetTool);
    let _ = app.update(Message::OffsetText("1250,5".into()));
    click(&mut app, 1.0, -3.0);
    click(&mut app, 1.0, -6.0);
    let mut lines: Vec<f64> = app.modeller.model.iter().map(|e| ends(&app, e.id)).inspect(|(a, b)| assert!((b.x - a.x - 4.0).abs() < 1e-9 && a.y == b.y)).map(|(a, _)| a.y).collect();
    lines.sort_by(f64::total_cmp);
    assert_eq!(lines.len(), 3);
    assert!((lines[0] + 2.501).abs() < 1e-9 && (lines[1] + 1.2505).abs() < 1e-9 && lines[2].abs() < 1e-9, "{lines:?}");
    // one step each
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 2);
}
