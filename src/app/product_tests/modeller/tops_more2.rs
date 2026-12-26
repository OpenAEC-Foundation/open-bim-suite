#![allow(dead_code)]
use suite_modeller::*;
use super::modeller_lib::*;
use crate::app::{App};
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape, Top};


use suite_modeller::transform::TransformKind;

use bim_core::{LinearDef, ProfileDef};

use glam::{DVec2, DVec3};

/// A modelling app with Level 0 at 0 m and Level 1 at 3 m: their paths.
pub fn two_levels() -> (App, String, String) {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.document.add_level("Level 1", 3.0);
    let paths: Vec<String> = app.document.levels().iter().map(|l| l.path.clone()).collect();
    (app, paths[0].clone(), paths[1].clone())
}

pub fn wall(app: &mut App, level: &str, height: f64) -> ElementId {
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height };
    app.add_element("Wall", Some(level.to_string()), Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap()
}

/// A wall's base and height.
pub fn stands(app: &App, id: ElementId) -> (f64, f64) {
    match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) => (base, height),
        other => panic!("{other:?}"),
    }
}

pub fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

#[test]
fn a_wall_moved_keeps_its_top() {
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
    app.select_modelled(w);
    app.begin_transform(TransformKind::Move);
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 2.0);
    assert_eq!(app.modeller.model.get(w).unwrap().top, Some(Top { level: first, offset: 0.0 }));
}

#[test]
fn a_wall_reaches_its_top_level_and_follows_it() {
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
    assert!(close(stands(&app, w), (0.0, 3.0)), "{:?}", stands(&app, w));
    app.set_level(&first, "Level 1", 3.4).unwrap();
    assert!(close(stands(&app, w), (0.0, 3.4)), "{:?}", stands(&app, w));
    app.set_level(&ground, "Level 0", 0.2).unwrap();
    assert!(close(stands(&app, w), (0.2, 3.2)), "{:?}", stands(&app, w));
}

#[test]
fn a_top_offset_and_a_column() {
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.set_top(w, Some(Top { level: first.clone(), offset: -0.3 })).unwrap();
    assert!(close(stands(&app, w), (0.0, 2.7)));
    let column = Shape::Linear(LinearDef { start: DVec3::new(6.0, 0.0, 0.0), end: DVec3::new(6.0, 0.0, 2.5), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
    let c = app.add_element("Column", Some(ground.clone()), column).unwrap();
    app.set_top(c, Some(Top { level: first, offset: 0.0 })).unwrap();
    let Shape::Linear(l) = app.modeller.model.get(c).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((l.end.z - 3.0).abs() < 1e-9 && l.start.z == 0.0, "{l:?}");
}

#[test]
fn a_level_moved_below_a_base_is_refused() {
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
    assert!(app.set_level(&first, "Level 1", -1.0).is_err());
    assert_eq!(app.document.level(&first).unwrap().elevation, 3.0);
    assert!(close(stands(&app, w), (0.0, 3.0)));
}
