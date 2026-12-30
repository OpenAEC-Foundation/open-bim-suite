#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::edit::{edit_points};
use crate::app::App;
use bim_core::{ElementId};
use glam::{DVec2, DVec3};
use iced::Color;


use suite_modeller::edit::EditEvent;

use suite_modeller::ModelTool;

use crate::app::Message;

use crate::viewport::Navigate;

use bim_core::Refusal;

use glam::Vec3;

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

pub fn click(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

/// Walls drawn through `points`, one after the other; the tool is off after.
pub fn walls(app: &mut App, points: &[(f64, f64)]) {
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for &(x, y) in points {
        click(app, x, y);
    }
    app.set_model_tool(None);
}

/// Drags grip `index` of the selected element to scene point (x, y).
pub fn drag(app: &mut App, index: usize, x: f64, y: f64) {
    let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
}

pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
    let (p, _) = edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
    (p[0].truncate(), p[1].truncate())
}

/// A run of `role` from (0, 0) to (5, 0) at the foot of the level, 400 by 200.
fn run(app: &mut App, role: bim_core::LinearRole) -> ElementId {
    let shape = bim_core::Shape::Linear(bim_core::LinearDef { start: DVec3::ZERO, end: DVec3::new(5.0, 0.0, 0.0), profile: bim_core::ProfileDef::Rectangle { width: 0.4, height: 0.2 }, roll: 0.0, role });
    let id = app.add_element("Run", None, shape).expect("a run");
    app.keep_model_history();
    id
}

#[test]
fn a_selected_duct_has_the_grips_of_a_beam_and_dragging_an_end_moves_it_in_one_step() {
    let grips = |app: &App| app.grip_overlay(Color::BLACK, Color::WHITE).map(|o| o.points);
    let mut beam = modelling();
    let b = run(&mut beam, bim_core::LinearRole::Member);
    beam.select_modelled(b);
    let beam_grips = grips(&beam).expect("a beam has grips: its ends and its middle");
    assert_eq!(beam_grips, vec![Vec3::ZERO, Vec3::new(5.0, 0.0, 0.0), Vec3::new(2.5, 0.0, 0.0)]);
    for role in [bim_core::LinearRole::Duct, bim_core::LinearRole::Pipe, bim_core::LinearRole::CableTray] {
        let mut app = modelling();
        let id = run(&mut app, role);
        app.select_modelled(id);
        assert_eq!(grips(&app), Some(beam_grips.clone()), "{role:?}");
        // the end grip drags the end, without edit mode; one undo takes it back
        let length = |app: &App| match &app.modeller.model.get(id).unwrap().shape {
            bim_core::Shape::Linear(l) => (l.end - l.start).length(),
            _ => unreachable!(),
        };
        assert!((length(&app) - 5.0).abs() < 1e-9);
        drag(&mut app, 1, 7.0, 0.0);
        assert_eq!(ends(&app, id.0), (DVec2::ZERO, DVec2::new(7.0, 0.0)), "{role:?}");
        assert!((length(&app) - 7.0).abs() < 1e-9 && app.modeller.edit.is_none());
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected, its grips at its new ends");
        let _ = app.update(Message::Undo);
        assert_eq!(ends(&app, id.0), (DVec2::ZERO, DVec2::new(5.0, 0.0)), "one undo: {role:?}");
    }
}

#[test]
fn only_a_kind_that_may_carry_reinforcement_is_given_it() {
    for role in [bim_core::LinearRole::Duct, bim_core::LinearRole::Pipe, bim_core::LinearRole::CableTray] {
        let mut app = modelling();
        let id = run(&mut app, role);
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        assert!(app.modeller.model.get(id).unwrap().reinforcement.is_none(), "{role:?} takes no reinforcement");
    }
    // a reinforcing bar is no host for reinforcement either
    let mut app = modelling();
    let id = run(&mut app, bim_core::LinearRole::Member);
    let mut bar = app.modeller.model.get(id).unwrap().clone();
    bar.kind_data = bim_core::LinearData::bar_of(None);
    app.modeller.model.replace(bar).unwrap();
    app.select_modelled(id);
    let _ = app.update(Message::Reinforce(true));
    assert!(app.modeller.model.get(id).unwrap().reinforcement.is_none());
    // a member is
    let mut app = modelling();
    let id = run(&mut app, bim_core::LinearRole::Member);
    app.select_modelled(id);
    let _ = app.update(Message::Reinforce(true));
    assert!(app.modeller.model.get(id).unwrap().reinforcement.is_some());
}

#[test]
fn curtain_grip_tracks_the_fixed_end_and_ignores_its_old_axis() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
    click(&mut app, 0., 0.);
    click(&mut app, 8., 0.);
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    app.modeller.snaps.polar = true;
    app.modeller.snaps.ortho = false;
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let (x, y) = app.on_screen(DVec3::new(6., 6.1, 0.), 1000., 800.).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000., height: 800. }));
    let preview = app.placing_overlay(Color::BLACK).unwrap();
    assert_eq!(preview.mark.unwrap().0, suite_modeller::snaps::Snap::Polar);
    assert!((preview.cursor.x - preview.cursor.y).abs() < 1e-5);
    let _ = app.update(Message::Edit(EditEvent::Release));
    let (a, b) = ends(&app, 1);
    assert_eq!(a, DVec2::ZERO);
    assert!(b.distance(DVec2::splat(6.05)) < 0.001);
    assert!(app.modeller.snap_mark.is_none());
    app.modeller.snaps.polar = false;
    app.modeller.snaps.ortho = true;
    app.modeller.snaps.grid = false;
    drag(&mut app, 0, 3.0, 3.1);
    let (a, fixed) = ends(&app, 1);
    assert_eq!(fixed, b);
    assert!(a.distance(DVec2::new(3., 3.1)) > 0.01);
    app.modeller.snaps.ortho = false;
    drag(&mut app, 0, 3.0, 3.1);
    assert!(ends(&app, 1).0.distance(DVec2::new(3., 3.1)) < 0.001);
}

#[test]
fn a_selected_wall_has_grips_and_dragging_an_end_moves_it_without_edit_mode() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
    assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "nothing selected");
    app.select_modelled(ElementId(1));
    let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
    assert_eq!(grips.points, vec![Vec3::ZERO, Vec3::new(5.0, 0.0, 0.0), Vec3::new(2.5, 0.0, 0.0)]);
    drag(&mut app, 1, 7.0, 2.0);
    assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(7.0, 2.0)));
    assert!(app.modeller.edit.is_none(), "no edit mode after");
    assert_eq!(app.selected_modelled(), vec![ElementId(1)], "the wall stays selected, its grips at its new ends");
    assert_eq!(app.grip_overlay(Color::BLACK, Color::WHITE).unwrap().points[1], Vec3::new(7.0, 2.0, 0.0));
}

#[test]
fn in_perspective_a_walls_end_takes_no_point_of_a_storey_below_that_shows_under_the_cursor() {
    let mut app = App::default();
    app.new_model("Level 0");
    let wall = |a: DVec2, b: DVec2, base: f64| bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start: a, end: b, base, height: 2.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let high = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0), 6.0)).unwrap();
    // seen from 14 m above the wall's foot, a point 6 m lower at 20 / 14 of the way from the
    // middle shows where the wall is to end
    let middle = DVec2::new(2.5, 0.0);
    let goal = DVec2::new(1.0, 0.8);
    let below = middle + (goal - middle) * 20.0 / 14.0;
    app.add_element("Wall", None, wall(below, below + DVec2::new(-4.0, 1.0), 0.0)).unwrap();
    app.select_modelled(high);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    (app.camera.ortho, app.camera.distance) = (false, 14.0);
    app.camera.target = (app.model_matrix()).transform_point3(glam::Vec3::new(2.5, 0.0, 6.0));
    let (w, h) = app.viewport_size;
    let to = app.on_screen(goal.extend(6.0), w, h).unwrap();
    let low = app.on_screen(below.extend(0.0), w, h).unwrap();
    assert!((to.0 - low.0).hypot(to.1 - low.1) < 12.0, "the low point shows there too: {to:?} {low:?}");
    let from = app.handles_shown().unwrap()[0].unwrap();
    assert_eq!(app.drag_handle(from, to), Some(0));
    let (start, _) = ends(&app, high.0);
    assert!((start - goal).length() < 0.03, "{start}");
}

#[test]
fn ctrl_and_a_click_on_an_end_picks_it_and_g_and_mv_move_it() {
    use crate::app::modeller::keys::ModelKey;
    for key in [ModelKey::Grab, ModelKey::Move] {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
        app.select_modelled(ElementId(1));
        let steps = app.modeller.model.clone();
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: true }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        assert!(app.points_picked() && app.modeller.edit.as_ref().unwrap().picked == [1]);
        assert_eq!(app.modeller.model, steps, "nothing moved yet");
        let _ = app.update(Message::ModelKey(key, openaec_ui::Language::English));
        assert!(app.edit_follows_cursor());
        let (x, y) = app.on_screen(DVec3::new(7.0, 2.0, 0.0), 1000.0, 800.0).unwrap();
        // MV asks for its base point first: until that click nothing moves
        if key == ModelKey::Move {
            assert!(app.edit_hover(x, y, 1000.0, 800.0));
            let (bx, by) = app.on_screen(DVec3::new(5.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
            assert!(app.edit_hover(bx + 3.0, by, 1000.0, 800.0));
            assert_eq!(app.modeller.edit.as_ref().unwrap().grab.as_ref().unwrap().delta, DVec3::ZERO);
            app.edit_click();
            assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
            assert!(app.edit_follows_cursor(), "the base point is said, the move goes on");
        }
        assert!(app.edit_hover(x, y, 1000.0, 800.0));
        app.edit_click();
        assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(7.0, 2.0)));
    }
}

#[test]
fn a_wall_selected_on_a_plan_lights_up_whole_also_where_the_plan_does_not_cut_it() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    assert!(app.selected_outlines(&plan).is_empty());
    app.select_modelled(ElementId(1));
    let outlines = app.selected_outlines(&plan);
    assert_eq!((outlines.len(), outlines[0].1.len()), (1, 1), "{outlines:?}");
    let xs = outlines[0].1[0].iter().map(|p| p[0]);
    assert!(xs.clone().fold(f64::MAX, f64::min).abs() < 1e-3 && (xs.fold(f64::MIN, f64::max) - 5.0).abs() < 1e-3);
    assert!(std::sync::Arc::ptr_eq(&outlines, &app.selected_outlines(&plan)), "kept until something changes");
    // seen from aside its whole face
    let side = app.document.add_section("A", [-1.0, -2.0], [6.0, -2.0], 10.0).unwrap();
    assert_eq!(app.selected_outlines(&side).len(), 1);
    // and not from a section that looks the other way
    let away = app.document.add_section("B", [6.0, -2.0], [-1.0, -2.0], 10.0).unwrap();
    assert!(app.selected_outlines(&away).is_empty());
}

#[test]
fn the_middle_grip_moves_the_wall_and_the_walls_joined_to_it_follow() {
    let mut app = modelling();
    // three walls in a U, open to the south: 1 west, 2 north, 3 east
    walls(&mut app, &[(0.0, 0.0), (0.0, 4.0), (6.0, 4.0), (6.0, 0.0)]);
    app.select_modelled(ElementId(2));
    drag(&mut app, 2, 3.0, 5.0);
    assert_eq!(ends(&app, 2), (DVec2::new(0.0, 5.0), DVec2::new(6.0, 5.0)), "the north wall a metre north");
    assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(0.0, 5.0)), "the corners go with it");
    assert_eq!(ends(&app, 3), (DVec2::new(6.0, 5.0), DVec2::new(6.0, 0.0)));
}

#[test]
fn a_wall_ending_on_the_moved_one_slides_along_its_own_line_to_meet_it() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
    walls(&mut app, &[(3.0, 0.0), (3.0, 4.0)]);
    // the second starts on the first's axis: a T-junction
    app.select_modelled(ElementId(1));
    drag(&mut app, 2, 3.0, -2.0);
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, -2.0), DVec2::new(6.0, -2.0)));
    assert_eq!(ends(&app, 2), (DVec2::new(3.0, -2.0), DVec2::new(3.0, 4.0)));
    // dragging an END of the first wall brings nothing along: the T stays where it is
    drag(&mut app, 1, 6.0, 2.0);
    assert_eq!(ends(&app, 2), (DVec2::new(3.0, -2.0), DVec2::new(3.0, 4.0)));
}

#[test]
fn dragging_an_end_grip_moves_only_that_end_and_leaves_the_walls_at_the_corner() {
    let mut app = modelling();
    // two walls meeting at (4, 0)
    walls(&mut app, &[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)]);
    app.select_modelled(ElementId(1));
    drag(&mut app, 1, 6.0, 1.0);
    assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(6.0, 1.0)), "that end only");
    assert_eq!(ends(&app, 2), (DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0)), "the wall at the corner stays");
    // and the start end the same way
    drag(&mut app, 0, -5.0, -3.0);
    assert_eq!(ends(&app, 1), (DVec2::new(-5.0, -3.0), DVec2::new(6.0, 1.0)));
}

/// Drags end `index` of the selected element by its arrow along `way` to under scene point `to`.
fn drag_way(app: &mut App, index: usize, way: DVec3, to: DVec3) {
    let _ = app.update(Message::Edit(EditEvent::PressWay { index, way }));
    let (x, y) = app.on_screen(to, 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
}

#[test]
fn the_end_of_a_wall_has_arrows_that_hold_it_along_the_wall_and_across_it() {
    let mut app = modelling();
    // a wall at a slant: Ortho would draw it straight
    (app.modeller.snaps.ortho, app.modeller.snaps.polar) = (false, false);
    walls(&mut app, &[(0.0, 0.0), (3.0, 4.0)]);
    assert!(ends(&app, 1).1.distance(DVec2::new(3.0, 4.0)) < 1e-9);
    app.select_modelled(ElementId(1));
    app.keep_model_history();
    let ways = app.grip_overlay(Color::BLACK, Color::WHITE).unwrap().ways;
    assert_eq!(ways.iter().map(|w| w.point).collect::<Vec<_>>(), [0, 0, 1, 1]);
    let (along, across) = (ways[2].way.as_dvec3(), ways[3].way.as_dvec3());
    // along: twice as long, whatever way the cursor strays
    drag_way(&mut app, 1, along, DVec3::new(6.0, 8.0, 0.0) + across * 3.0);
    let (a, b) = ends(&app, 1);
    assert!(a == DVec2::ZERO && b.distance(DVec2::new(6.0, 8.0)) < 1e-5, "{b}");
    assert!(app.modeller.edit.is_none() && app.selected_modelled() == [ElementId(1)]);
    let _ = app.update(Message::Undo);
    assert!(ends(&app, 1).1.distance(DVec2::new(3.0, 4.0)) < 1e-9, "one step");
    // across: the wall turns about its other end
    app.select_modelled(ElementId(1));
    drag_way(&mut app, 1, across, DVec3::new(3.0, 4.0, 0.0) + across + along * 2.0);
    assert!(ends(&app, 1).1.distance(DVec2::new(3.0, 4.0) + across.truncate()) < 1e-5, "{}", ends(&app, 1).1);
    // while it goes only the arrow it is held to shows, with its end
    let _ = app.update(Message::Edit(EditEvent::PressWay { index: 0, way: DVec3::X }));
    let shown = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert!(shown.ways.iter().all(|w| w.point == 0 && w.held));
    let _ = app.update(Message::Escape);
    // and with the arrows of the gizmo off an end is one arrow, as it was
    app.gizmo_parts.arrows = false;
    let plain = app.grip_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert_eq!((plain.ways.len(), plain.arrows.len()), (0, 2));
}

/// On a plan the ends of a pile lie on one spot: its grip and its arrows take the whole of it, so
/// it stays upright. In 3D an end still goes alone.
#[test]
fn a_pile_on_a_plan_is_moved_whole_by_the_grip_and_the_arrows_of_its_ends() {
    let mut app = modelling();
    let pile = bim_core::Shape::Linear(bim_core::LinearDef { start: DVec3::new(1.0, 1.0, -9.0), end: DVec3::new(1.0, 1.0, -1.0), profile: bim_core::ProfileDef::Circle { diameter: 0.3 }, roll: 0.0, role: Default::default() });
    let id = app.add_element("Pile", None, pile).unwrap();
    let axis = |app: &App| {
        let e = app.modeller.model.get(id).unwrap();
        let bim_core::Shape::Linear(l) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        [l.start, l.end]
    };
    let level = app.document.levels()[0].path.clone();
    let view = app.document.add_plan_of(&level, crate::document::PlanKind::StructuralUp, "Piles").unwrap();
    let camera = app.camera.clone();
    let _ = app.update(Message::OpenPlan(view.as_str().into()));
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    assert!(app.shown_view().is_some());
    app.select_modelled(id);
    app.keep_model_history();
    for end in 0..2 {
        drag_way(&mut app, end, DVec3::X, DVec3::new(3.0, 1.0, -1.0));
        let [a, b] = axis(&app);
        assert!(a.distance(DVec3::new(3.0, 1.0, -9.0)) < 0.02 && b.distance(DVec3::new(3.0, 1.0, -1.0)) < 0.02, "end {end}: {a} {b}");
        let _ = app.update(Message::Undo);
        assert_eq!(axis(&app), [DVec3::new(1.0, 1.0, -9.0), DVec3::new(1.0, 1.0, -1.0)], "one step");
        app.select_modelled(id);
    }
    // a click on an arrow waits for a distance, for the whole as well
    let _ = app.update(Message::Edit(EditEvent::PressWay { index: 1, way: DVec3::Y }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    "500".chars().for_each(|c| app.edit_type(c));
    assert!(app.edit_enter());
    assert!(axis(&app)[0].distance(DVec3::new(1.0, 1.5, -9.0)) < 1e-9 && axis(&app)[1].distance(DVec3::new(1.0, 1.5, -1.0)) < 1e-9, "{:?}", axis(&app));
    // in 3D the end alone
    app.active_plan = None;
    app.camera = camera;
    app.select_modelled(id);
    drag_way(&mut app, 1, DVec3::X, DVec3::new(3.0, 1.5, -1.0));
    let [a, b] = axis(&app);
    assert!(a.distance(DVec3::new(1.0, 1.5, -9.0)) < 1e-9 && b.x > 2.9, "{a} {b}");
}

#[test]
fn a_click_on_an_arrow_of_an_end_goes_on_along_it_and_takes_a_typed_distance() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
    app.select_modelled(ElementId(1));
    let click_way = |app: &mut App, way| {
        let _ = app.update(Message::Edit(EditEvent::PressWay { index: 1, way }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    };
    click_way(&mut app, DVec3::X);
    assert!(app.edit_follows_cursor(), "it waits for the cursor or a distance");
    "750".chars().for_each(|c| app.edit_type(c));
    assert!(app.edit_enter());
    assert!(ends(&app, 1).1.distance(DVec2::new(5.75, 0.0)) < 1e-9, "{}", ends(&app, 1).1);
    // the end stays picked: the next arrow, put down by a click where the end is by then
    assert!(app.points_picked());
    click_way(&mut app, DVec3::Y);
    let (x, y) = app.on_screen(DVec3::new(9.0, 1.0, 0.0), 1000.0, 800.0).unwrap();
    assert!(app.edit_hover(x, y, 1000.0, 800.0));
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    assert!(ends(&app, 1).1.distance(DVec2::new(5.75, 1.0)) < 1e-5, "{}", ends(&app, 1).1);
    assert!(!app.edit_follows_cursor());
    // Esc drops one under way
    click_way(&mut app, DVec3::Y);
    assert!(app.edit_hover(x, y - 50.0, 1000.0, 800.0));
    let _ = app.update(Message::Escape);
    assert!(ends(&app, 1).1.distance(DVec2::new(5.75, 1.0)) < 1e-5);
}

#[test]
fn an_end_held_to_its_arrow_stops_beside_the_point_under_the_cursor() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
    walls(&mut app, &[(8.123, 3.0), (8.123, 6.0)]);
    app.select_modelled(ElementId(1));
    drag_way(&mut app, 1, DVec3::X, DVec3::new(8.123, 3.0, 0.0));
    let (point, _) = ends(&app, 2);
    assert!(ends(&app, 1).1.distance(DVec2::new(point.x, 0.0)) < 1e-9, "{} beside {point}", ends(&app, 1).1);
}

#[test]
fn the_end_of_a_beam_goes_up_by_its_blue_arrow() {
    let mut app = modelling();
    let id = run(&mut app, bim_core::LinearRole::Member);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    app.select_modelled(id);
    assert_eq!(app.grip_overlay(Color::BLACK, Color::WHITE).unwrap().ways.len(), 6);
    drag_way(&mut app, 1, DVec3::Z, DVec3::new(6.0, 0.0, 1.5));
    let bim_core::Shape::Linear(l) = &app.modeller.model.get(id).unwrap().shape else { panic!("a beam") };
    assert!((l.end - l.start - DVec3::new(5.0, 0.0, 1.5)).length() < 1e-5, "{l:?}");
}

#[test]
fn a_grip_move_the_kernel_refuses_moves_nothing() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (5.0, 0.0), (5.0, 4.0)]);
    app.select_modelled(ElementId(1));
    // the first wall's end onto its start: no length
    drag(&mut app, 1, 0.0, 0.0);
    assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
    assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
    assert_eq!(ends(&app, 2), (DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0)), "the joined wall stays too");
    assert!(app.modeller.edit.is_none());
}

#[test]
fn esc_drops_a_grip_drag_and_tab_still_opens_edit_mode() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grips));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.edit.is_none());
    assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
    // Tab on the wall opens its sketch now, and Esc leaves it again
    assert!(app.wants_tab());
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.edit.is_none() && app.modeller.sketch.is_some());
    let _ = app.update(Message::SketchCancel);
    // its points are edit mode's when that is opened
    app.open_edit_mode(ElementId(1));
    assert!(app.modeller.edit.as_ref().is_some_and(|e| !e.grips));
    assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "edit mode shows its own points");
}

#[test]
fn a_click_on_an_end_picks_it_and_a_click_beside_it_lets_it_go_and_selects() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
    walls(&mut app, &[(0.0, 5.0), (5.0, 5.0)]);
    app.select_modelled(ElementId(1));
    let before = app.modeller.model.clone();
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    assert!(app.points_picked() && app.modeller.edit.as_ref().unwrap().picked == [1]);
    assert_eq!(app.modeller.model, before, "a click moves nothing");
    // it can be dragged from there, and stays picked
    drag(&mut app, 1, 7.0, 1.0);
    assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(7.0, 1.0)));
    assert!(app.points_picked());
    // a click on another wall selects that at once
    click(&mut app, 2.5, 5.0);
    assert!(app.modeller.edit.is_none());
    assert_eq!(app.selected_modelled(), [ElementId(2)]);
    // and one on nothing lets all go
    let _ = app.update(Message::Edit(EditEvent::Press { index: 0, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    click(&mut app, 20.0, 20.0);
    assert!(app.modeller.edit.is_none() && app.selected_modelled().is_empty());
}

/// The model of the project is made anew at every change, and what was said of it stays.
#[test]
fn the_model_of_the_project_keeps_its_discipline_through_a_change() {
    let mut app = modelling();
    let wall = |y: f64| bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start: DVec2::new(0.0, y), end: DVec2::new(6.0, y), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    app.add_element("Wall", None, wall(0.0)).unwrap();
    app.show_modelled();
    (app.models[0].discipline, app.models[0].party) = ("Structure".into(), "Engineer BV".into());
    app.models[0].placed.moved = DVec3::new(1.0, 2.0, 0.0);
    app.add_element("Wall", None, wall(4.0)).unwrap();
    app.show_modelled();
    let of = &app.models[0];
    assert_eq!((of.discipline.as_str(), of.party.as_str(), of.placed.moved), ("Structure", "Engineer BV", DVec3::new(1.0, 2.0, 0.0)));
}

#[test]
fn a_window_stays_where_it_stands_when_the_foot_or_an_end_moves_and_goes_along_with_the_whole_wall() {
    use bim_core::element::PlanarForm;
    use bim_core::{Opening, PlanarDef, Shape};
    use suite_modeller::shape_handles::BASE_GRIP;
    let mut app = modelling();
    app.camera.distance = 10.0 / (app.camera.fov_y * 0.5).tan();
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 };
    let openings = vec![Opening { along: 1.0, sill: 0.0, width: 1.0, height: 2.1, framing: None }, Opening { along: 3.0, sill: 1.0, width: 1.0, height: 1.2, framing: None }];
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings, build_up: None })).unwrap();
    app.select_modelled(id);
    let stand = |app: &App| {
        let Shape::Planar(p) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        let PlanarForm::Wall { start, base, .. } = p.form else { panic!() };
        // where they are in the project: along, foot and head
        p.openings.iter().map(|o| [start.x + o.along, base + o.sill, base + o.sill + o.height].map(|v| (v * 1000.0).round())).collect::<Vec<_>>()
    };
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let (sx, sy) = app.on_screen(DVec3::new(3.0, 0.0, 0.25), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index: BASE_GRIP, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    // the door stands on the new foot and keeps its head, the window stays
    assert_eq!(stand(&app), [[1000.0, 250.0, 2100.0], [3000.0, 1000.0, 2200.0]]);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    drag(&mut app, 0, 0.5, 0.0);
    assert_eq!(ends(&app, id.0).0, DVec2::new(0.5, 0.0));
    assert_eq!(stand(&app).iter().map(|o| o[0]).collect::<Vec<_>>(), [1000.0, 3000.0]);
    app.select_modelled(id);
    // by its middle, a metre along itself: the wall goes with all that is in it
    let (points, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
    let to = (points[0] + points[1]) / 2.0 + DVec3::X;
    drag(&mut app, 2, to.x, to.y);
    assert_eq!(stand(&app).iter().map(|o| o[0]).collect::<Vec<_>>(), [2000.0, 4000.0]);
}
