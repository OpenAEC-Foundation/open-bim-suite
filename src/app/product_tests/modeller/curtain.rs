#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::curtain::*;
use crate::app::App;
use bim_core::{BayPanel, ElementId, Shape, SystemDef};
use glam::{DVec3};

use super::modeller_lib::{click, modelling};

use suite_modeller::ModelTool;


use crate::app::Message;

use crate::viewport::Navigate;

/// A curtain wall of 6 m along x, 3 m high, in bays of 1.5, and its id.
pub fn wall() -> (App, ElementId) {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
    app.place_message(suite_modeller::placement::PlaceMessage::Field(suite_modeller::placement::PlaceField::Height, "3".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    app.set_model_tool(None);
    app.modeller.points.clear();
    let id = app.modeller.model.iter().next().unwrap().id;
    (app, id)
}

pub fn system(app: &App, id: ElementId) -> SystemDef {
    let Shape::System(s) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    s
}

/// A click on the wall's face at `u` along and `v` up, seen from the front.
pub fn face_click(app: &mut App, u: f64, v: f64, add: bool) {
    let (sx, sy) = app.on_screen(DVec3::new(u, 0.0, v), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add }));
}

#[test]
fn curtain_members_become_regular_lines_without_duplicate_solids() {
    let (mut app, id) = wall();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let count = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcMember").count();
    let n = count(&app);
    let _ = app.update(Message::CurtainTool(CurtainTool::Member));
    face_click(&mut app, 1.5, 0.6, false);
    assert_eq!(count(&app), n - 1);
    let first = app.selected_modelled()[0];
    let linear = |app: &App, id| {
        let Shape::Linear(line) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        line
    };
    let upright = linear(&app, first);
    assert!((upright.start.x - 1.5).abs() < 1e-6 && upright.end.z > upright.start.z);
    let _ = app.update(Message::CurtainTool(CurtainTool::Member));
    face_click(&mut app, 0.7, 1.5, false);
    assert_eq!(count(&app), n - 2);
    let rail = linear(&app, app.selected_modelled()[0]);
    assert!((rail.end.x - 1.5).abs() < 1e-6 && (rail.start.z - 1.5).abs() < 1e-6);
    let grid = system(&app, id).grid.unwrap();
    assert_eq!(grid.released, vec![(1, None), (0, Some(1))]);
    let encoded = serde_json::to_string(&grid).unwrap();
    assert_eq!(serde_json::from_str::<bim_core::OwnGrid>(&encoded).unwrap(), grid);
}

#[test]
fn grid_lines_are_added_taken_away_and_typed_and_a_bay_gets_a_panel_of_its_own() {
    let (mut app, id) = wall();
    assert_eq!(system(&app, id).grid, None);
    // from above a click on the wall adds an upright line there
    let _ = app.update(Message::CurtainTool(CurtainTool::Line));
    click(&mut app, 2.2, 0.1);
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 3.0, 4.5]);
    // from the front: near the foot an upright line, in the middle of a bay near its side a level one
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    face_click(&mut app, 5.2, 0.1, false);
    face_click(&mut app, 0.1, 2.0, false);
    let own = system(&app, id).grid.unwrap();
    assert_eq!((own.along.clone(), own.up.clone()), (vec![1.5, 2.2, 3.0, 4.5, 5.2], vec![1.5, 2.0]));
    // Shift and a click takes the line nearest away
    face_click(&mut app, 3.05, 0.6, true);
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 4.5, 5.2]);
    // the Panel tool steps a bay through closed, open and glass again
    let plates = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| matches!(p.class, "IfcPlate" | "IfcCovering" | "IfcDoor")).count();
    let all = plates(&app);
    let _ = app.update(Message::CurtainTool(CurtainTool::Panel));
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!((system(&app, id).grid.unwrap().panels, plates(&app)), (vec![(0, 0, BayPanel::Solid)], all));
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!(system(&app, id).grid.unwrap().panels, vec![(0, 0, BayPanel::Door)]);
    assert_eq!(app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcDoor").count(), 1);
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!((system(&app, id).grid.unwrap().panels, plates(&app)), (vec![(0, 0, BayPanel::Open)], all - 1));
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!(plates(&app), all);
    // a drag with the Grid line tool moves the line it began on: the one at 4.5 to 4.0
    let _ = app.update(Message::CurtainTool(CurtainTool::Line));
    let (a, b) = (app.on_screen(DVec3::new(4.52, 0.0, 0.8), 1000.0, 800.0).unwrap(), app.on_screen(DVec3::new(4.0, 0.0, 0.9), 1000.0, 800.0).unwrap());
    for done in [false, true] {
        let _ = app.update(Message::Navigate(Navigate::Box { x0: a.0, y0: a.1, x1: b.0, y1: b.1, width: 1000.0, height: 800.0, done, add: false }));
    }
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 4.0, 5.2]);
    assert!(app.box_select.is_none());
    let _ = app.update(Message::CurtainTool(CurtainTool::Line));
    // a line is typed where it stands and removed in the properties; one step back each
    let _ = app.update(Message::CurtainTool(CurtainTool::Panel));
    app.select_modelled(id);
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::GridAlong(1), "2.4".into()));
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.4, 4.0, 5.2]);
    let _ = app.update(Message::RemoveGridLine(false, 0));
    assert_eq!(system(&app, id).grid.unwrap().up, [2.0]);
    let _ = app.update(Message::Undo);
    assert_eq!(system(&app, id).grid.unwrap().up, [1.5, 2.0]);
    app.select_modelled(id);
    // a line closer to the next than a member is wide is refused, and the wall stays
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::GridAlong(1), "1.52".into()));
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.4, 4.0, 5.2]);
    assert!(app.modeller.refusal.is_some(), "and it is told why");
    // Equal bays gives the grid of its spacing back
    let _ = app.update(Message::EqualGrid);
    assert_eq!(system(&app, id).grid, None);
}

/// The lines of the sketch that is open, their ends in whole millimetres.
fn drawn(app: &App) -> Vec<[i64; 4]> {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    app.modeller.sketch.as_ref().expect("the sketch is open").segments.iter().map(|s| [mm(s.a.x), mm(s.a.y), mm(s.b.x), mm(s.b.y)]).collect()
}

/// Gives the sketch that is open these corners as its outline.
fn draw(app: &mut App, corners: &[(f64, f64)]) {
    use suite_modeller::sketch::{Segment, SegmentExt};
    let at = |k: usize| glam::DVec2::new(corners[k % corners.len()].0, corners[k % corners.len()].1);
    app.modeller.sketch.as_mut().unwrap().segments = (0..corners.len()).map(|k| Segment::line(at(k), at(k + 1))).collect();
}

#[test]
fn tab_on_a_curtain_wall_opens_its_sketch_and_a_sloping_head_drawn_there_is_one_step() {
    let (mut app, id) = wall();
    app.keep_model_history();
    app.select_modelled(id);
    assert!(app.wants_tab() && app.has_sketch_selection());
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.edit.is_none(), "not its two end points");
    assert_eq!(drawn(&app), [[0, 0, 6000, 0], [6000, 0, 6000, 3000], [6000, 3000, 0, 3000], [0, 3000, 0, 0]]);
    let before = system(&app, id);
    draw(&mut app, &[(0.0, 0.0), (6.0, 0.0), (6.0, 1.8), (0.0, 3.0)]);
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let s = system(&app, id);
    assert_eq!((s.outline.len(), s.height, app.selected_modelled()), (4, 3.0, vec![id]));
    let top = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().flat_map(|m| m.solid.positions.clone()).filter(|q| q.x > 5.9).map(|q| q.z).fold(0.0, f64::max);
    assert!(top(&app) < 1.85, "{}", top(&app));
    // it opens again as it was drawn
    let _ = app.update(Message::EditProfile);
    assert_eq!(drawn(&app), [[0, 0, 6000, 0], [6000, 0, 6000, 1800], [6000, 1800, 0, 3000], [0, 3000, 0, 0]]);
    let _ = app.update(Message::EditProfile);
    assert_eq!(system(&app, id), s, "a sketch nothing was changed in changes nothing");
    let _ = app.update(Message::Undo);
    assert_eq!(system(&app, id), before, "one step back");
    let _ = app.update(Message::Redo);
    assert_eq!(system(&app, id), s);
}

#[test]
fn the_grid_lines_and_doors_of_a_curtain_wall_stay_where_they_stand_when_its_sketch_moves_its_start() {
    let (mut app, id) = wall();
    let e = app.modeller.model.get(id).unwrap().clone();
    let mut s = system(&app, id);
    s.grid = Some(bim_core::OwnGrid { along: vec![1.0, 2.5, 4.0], up: vec![2.1], panels: vec![(1, 0, BayPanel::Door)], ..Default::default() });
    let grid = app.modeller.model.grid;
    app.modeller.model.replace(e.reshaped(&grid, Shape::System(s))).unwrap();
    app.show_modelled();
    app.select_modelled(id);
    let door = |app: &App| {
        let made = app.modeller.model.evaluate(id).unwrap();
        let doors: Vec<_> = made.iter().filter(|m| m.class == "IfcDoor").map(|m| m.solid.bounds()).collect();
        assert_eq!(doors.len(), 1);
        doors[0]
    };
    let stood = door(&app);
    let _ = app.update(Message::EditProfile);
    // half a metre off its start, a metre longer
    draw(&mut app, &[(0.5, 0.0), (7.0, 0.0), (7.0, 3.0), (0.5, 3.0)]);
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let s = system(&app, id);
    assert!((s.start.x - 0.5).abs() < 1e-9 && (s.end.x - 7.0).abs() < 1e-9 && s.outline.is_empty());
    let own = s.grid.unwrap();
    assert!(own.along.iter().zip([0.5, 2.0, 3.5]).all(|(a, b)| (a - b).abs() < 1e-9) && own.along.len() == 3, "{own:?}");
    let now = door(&app);
    assert!((now.0 - stood.0).length() < 1e-6 && (now.1 - stood.1).length() < 1e-6, "{stood:?} {now:?}");
}

#[test]
fn a_head_drawn_off_its_level_in_the_sketch_is_no_longer_the_height_of_that_level() {
    use suite_modeller::tops::*;
    let (mut app, id) = wall();
    let level = app.document.levels().first().map(|l| l.path.clone());
    let Some(level) = level else { panic!("a level") };
    app.set_top(id, Some(bim_core::element::Top { level, offset: 3.0 })).unwrap();
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    draw(&mut app, &[(0.0, 0.0), (6.0, 0.0), (6.0, 2.4), (0.0, 2.4)]);
    let _ = app.update(Message::EditProfile);
    let e = app.modeller.model.get(id).unwrap();
    assert!(e.top.is_none() && (system(&app, id).height - 2.4).abs() < 1e-9);
}

#[test]
fn tab_in_a_plan_shows_the_face_of_the_wall_and_the_plan_comes_back_after_the_sketch() {
    use crate::viewport::camera::ViewPreset;
    let (mut app, id) = wall();
    let timber = {
        let generic = SystemDef { start: glam::DVec2::new(8.0, 0.0), end: glam::DVec2::new(8.0, 5.0), grid: None, ..system(&app, id) };
        let s = generic.typed_from(&app.library, "system.timber-frame-140").unwrap();
        let grid = app.modeller.model.grid;
        app.modeller.model.add(bim_core::Element::in_project(&grid, "Frame", None, Shape::System(s))).unwrap()
    };
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlan(std::sync::Arc::from(level.as_str())));
    app.anim = None;
    app.camera.set_preset(ViewPreset::Top);
    let plan = app.active_plan.clone().expect("the plan shows");
    for (id, faces) in [(id, glam::Vec3::Y), (timber, glam::Vec3::NEG_X)] {
        app.select_modelled(id);
        let _ = app.update(Message::EditProfile);
        assert!(app.modeller.sketch.is_some() && app.active_plan.is_none(), "the 3D view shows the sketch");
        let (_, to, _) = app.anim.take().expect("the view turns");
        app.camera = to;
        let looks = (to.target - to.eye()).normalize();
        assert!(looks.dot(faces) > 0.99, "square at the wall: {looks}");
        // all of the outline is in the picture
        let (w, h) = app.viewport_size;
        let face = app.modeller.sketch.as_ref().unwrap().face.unwrap();
        for s in app.modeller.sketch.as_ref().unwrap().segments.clone() {
            let (x, y) = app.on_screen(face.origin + face.along * s.a.x + DVec3::Z * s.a.y, w, h).unwrap();
            assert!(x > 0.0 && x < w && y > 0.0 && y < h, "{x} {y} of {w} {h}");
        }
        // Tab: done, and back in the plan
        let _ = app.update(Message::EditProfile);
        assert!(app.modeller.sketch.is_none());
        assert_eq!((app.active_plan.as_deref(), app.selected_modelled()), (Some(plan.as_str()), vec![id]));
    }
    // another view opened meanwhile stays
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    app.open_plan(&plan);
    app.load_view(None);
    let _ = app.update(Message::EditProfile);
    assert_eq!(app.active_plan.as_deref(), Some(plan.as_str()));
    // in the 3D view the camera stays where the face can be drawn on
    app.load_view(None);
    app.anim = None;
    app.camera.set_preset(ViewPreset::Iso);
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_some() && app.anim.is_none());
    let _ = app.update(Message::EditProfile);
    assert!(app.active_plan.is_none());
}
