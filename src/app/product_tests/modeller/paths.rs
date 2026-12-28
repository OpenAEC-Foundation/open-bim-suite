//! The tools that take their clicks along a path or on a wall: a railing, a ramp with landings,
//! a wall sweep and a wall reveal.
use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::kinds::modeller::base::PathKind;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape, SlabRole};
use glam::DVec2;

fn started(kind: PathKind) -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.update(Message::PathTool(kind));
    assert!(app.modeller.path.as_ref().is_some_and(|p| p.kind == kind) && app.path_hint(openaec_ui::Language::English).is_some());
    app
}

fn shape_of(app: &App, id: ElementId) -> Shape {
    app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid)
}

fn wall(app: &mut App) -> ElementId {
    let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 };
    let level = app.work_plane().2;
    app.add_element("Wall", level, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap()
}

#[test]
fn a_railing_stands_along_every_stretch_of_the_path_clicked() {
    let mut app = started(PathKind::Railing);
    click(&mut app, 0.0, 0.0);
    assert_eq!(app.modeller.model.len(), 0, "one point is no railing yet");
    click(&mut app, 4.0, 0.0);
    click(&mut app, 4.0, 3.0);
    let made: Vec<_> = app.modeller.model.iter().map(|e| (e.id, e.object_type.clone())).collect();
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|(_, of)| of.as_deref() == Some(suite_modeller::paths::RAILING_TYPE)), "{made:?}");
    let Shape::Point(first) = shape_of(&app, made[0].0) else { panic!() };
    let Shape::Point(second) = shape_of(&app, made[1].0) else { panic!() };
    // 4 m along x about (2, 0), then 3 m along y about (4, 1.5): as long as its stretch
    assert!((first.size.x - 4.0).abs() < 1e-6 && first.at.truncate().distance(DVec2::new(2.0, 0.0)) < 1e-6 && first.rotation.abs() < 1e-9);
    assert!((second.size.x - 3.0).abs() < 1e-6 && second.at.truncate().distance(DVec2::new(4.0, 1.5)) < 1e-6 && (second.rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert!(first.size.z > 0.8 && first.size.y < 0.2);
    // Enter ends the path and keeps the tool; Escape then puts it away
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.path.as_ref().is_some_and(|p| p.points.is_empty()));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.path.is_none());
    // each stretch is a step to take back
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 1);
}

#[test]
fn a_ramp_along_a_path_is_made_of_runs_and_a_landing_when_its_path_is_ended() {
    let mut app = started(PathKind::Ramp);
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 0.0);
    click(&mut app, 10.0, 5.0);
    assert_eq!(app.modeller.model.len(), 0, "nothing is made before the path is ended");
    let _ = app.update(Message::MeasureFinish);
    let slabs: Vec<_> = app.modeller.model.iter().map(|e| (e.id, e.class())).collect();
    assert_eq!(slabs.len(), 3, "two runs and a landing");
    assert!(slabs.iter().all(|(_, class)| *class == "IfcRamp"), "{slabs:?}");
    let tops: Vec<(f64, bool)> = slabs.iter().map(|(id, _)| match shape_of(&app, *id) {
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, slope, role: SlabRole::Ramp, .. }, .. }) => (top, slope.is_some()),
        other => panic!("{other:?}"),
    }).collect();
    // the first run from the level, the landing where it ends, level, and the second from there
    assert!(tops[0].0.abs() < 1e-9 && tops[0].1 && !tops[1].1 && tops[2].1, "{tops:?}");
    assert!(tops[1].0 > 0.1 && (tops[1].0 - tops[2].0).abs() < 1e-9, "{tops:?}");
    assert_eq!(app.selected_modelled().len(), 3);
    assert!(app.modeller.path.as_ref().is_some_and(|p| p.points.is_empty()), "the tool stays on for the next");
    // all of it is one step back
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 0);
}

#[test]
fn a_click_beside_a_wall_lays_a_profile_along_that_side_of_it() {
    let mut app = started(PathKind::Sweep);
    let _ = app.update(Message::PathTool(PathKind::Sweep));
    assert!(app.modeller.path.is_none(), "the button once more puts the tool away");
    let wall = wall(&mut app);
    let _ = app.update(Message::PathTool(PathKind::Sweep));
    click(&mut app, 3.0, 0.3);
    assert_eq!(app.modeller.model.len(), 2);
    let sweep = app.modeller.model.iter().find(|e| e.id != wall).unwrap().id;
    let Shape::Linear(l) = shape_of(&app, sweep) else { panic!() };
    // against the side at y = +0.1, over the wall's length, 900 mm up
    let out = 0.1 + suite_modeller::paths::SWEEP_SIZE[0] / 2.0;
    assert!((l.start.y - out).abs() < 1e-9 && (l.end.y - out).abs() < 1e-9, "{l:?}");
    assert!(l.start.x.abs() < 1e-9 && (l.end.x - 6.0).abs() < 1e-9 && (l.start.z - 0.9).abs() < 1e-9);
    // a click on the other side lays one there; one far from any wall lays none
    click(&mut app, 3.0, -0.3);
    click(&mut app, 3.0, 4.0);
    assert_eq!(app.modeller.model.len(), 3);
}

#[test]
fn a_click_beside_a_wall_cuts_a_groove_in_that_side_of_it() {
    let mut app = started(PathKind::Reveal);
    let wall = wall(&mut app);
    let volume = |app: &App| app.modeller.model.evaluate(wall).expect("a wall").iter().map(|p| p.solid.volume()).sum::<f64>();
    let whole = volume(&app);
    click(&mut app, 3.0, 0.3);
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    assert_eq!(app.modeller.model.len(), 2);
    let groove = app.modeller.model.iter().find(|e| e.id != wall).unwrap();
    assert_eq!(groove.cast_in.as_ref().map(|c| (c.host, c.kind)), Some((wall, bim_core::CastInKind::Slot)));
    // the wall lost what the groove takes out: 6 m long, 20 mm high, 15 mm deep
    let cut = whole - volume(&app);
    assert!((cut - 6.0 * 0.02 * 0.015).abs() < 2e-4, "{cut}");
}
