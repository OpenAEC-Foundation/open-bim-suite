#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::levels::*;
use crate::app::{App, Message};
use crate::document::{LevelError};
use bim_core::element::PlanarForm;
use bim_core::{Shape};
use openaec_ui::Language;
use std::sync::Arc;

use super::modeller_lib::modelling;


use bim_core::PlanarDef;

use glam::DVec2;

pub fn wall(app: &mut App, level: Option<String>, base: f64) -> bim_core::ElementId {
    let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(4.0, 0.0), base, height: 3.0 };
    app.add_element("Wall", level, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap()
}

pub fn base_of(app: &App, id: bim_core::ElementId) -> f64 {
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    base
}

#[test]
fn a_level_is_renamed_and_moved_and_its_elements_follow() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let ground = app.document.levels()[0].path.clone();
    let _ = app.document.add_level("Level 1", 3.0);
    let first = app.document.levels()[1].path.clone();
    let (low, high, loose) = (wall(&mut app, Some(ground.clone()), 0.0), wall(&mut app, Some(first.clone()), 3.0), wall(&mut app, None, 6.0));
    // the form of the first floor: another name, 3.4 m up
    let send = |app: &mut App, m: LevelEditMessage| {
        let _ = app.update(Message::LevelEdit(m));
    };
    send(&mut app, LevelEditMessage::Open(Arc::from(first.as_str())));
    assert_eq!(app.modeller.level_edit.as_ref().map(|f| (f.name.as_str(), f.elevation.as_str())), Some(("Level 1", "3.000")));
    send(&mut app, LevelEditMessage::Name("Verdieping".into()));
    send(&mut app, LevelEditMessage::Elevation("3,4".into()));
    send(&mut app, LevelEditMessage::Apply);
    assert!(app.modeller.level_edit.is_none());
    let level = app.document.level(&first).unwrap();
    assert_eq!((level.name.as_str(), level.elevation), ("Verdieping", 3.4));
    assert!((base_of(&app, high) - 3.4).abs() < 1e-9, "its wall went up with it");
    assert_eq!((base_of(&app, low), base_of(&app, loose)), (0.0, 6.0), "the others stay");
    // what the viewport shows follows
    let top = app.world_bounds().unwrap().max[2];
    assert!((top - 9.0).abs() < 1e-3, "{top}");
    // a name another level has, and an elevation that is no number, stay in the form
    send(&mut app, LevelEditMessage::Open(Arc::from(first.as_str())));
    send(&mut app, LevelEditMessage::Name("level 0".into()));
    send(&mut app, LevelEditMessage::Apply);
    assert_eq!(app.modeller.level_edit.as_ref().and_then(|f| f.error), Some(LevelEditError::Level(LevelError::DuplicateName)));
    send(&mut app, LevelEditMessage::Name("Verdieping".into()));
    send(&mut app, LevelEditMessage::Elevation("hoog".into()));
    send(&mut app, LevelEditMessage::Apply);
    assert_eq!(app.modeller.level_edit.as_ref().and_then(|f| f.error), Some(LevelEditError::Level(LevelError::BadElevation)));
    assert!((base_of(&app, high) - 3.4).abs() < 1e-9, "nothing moved");
    send(&mut app, LevelEditMessage::Cancel);
    assert!(app.modeller.level_edit.is_none());
}

#[test]
fn a_new_level_of_the_modeller_gets_a_floor_plan() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.update(Message::NewLevel("Level"));
    let _ = app.update(Message::AddLevel);
    let added = app.document.levels().last().unwrap().path.clone();
    assert!(app.document.plans().iter().any(|p| p.level == added));
    // outside the Modeller a level is a level only
    app.modeller.in_modeller = false;
    let _ = app.update(Message::NewLevel("Level"));
    let _ = app.update(Message::AddLevel);
    assert_eq!(app.document.plans().len(), 1);
    assert!(app.level_edit_button(&added, "Level", crate::theme::ThemeKind::Light.palette(), Language::English).is_none());
}
