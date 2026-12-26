#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::tops::*;
use crate::app::{App};
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape, Top};

use super::modeller_lib::{click, modelling};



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
fn undo_puts_the_level_and_its_walls_back() {
    use suite_modeller::levels::LevelEditMessage as Edit;
    use crate::app::Message;
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
    app.keep_model_history();
    for m in [Edit::Open(std::sync::Arc::from(first.as_str())), Edit::Elevation("3.4".into()), Edit::Apply] {
        let _ = app.update(Message::LevelEdit(m));
    }
    assert_eq!(app.document.level(&first).unwrap().elevation, 3.4);
    assert!(close(stands(&app, w), (0.0, 3.4)));
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.level(&first).unwrap().elevation, 3.0, "the level is back");
    assert!(close(stands(&app, w), (0.0, 3.0)), "and the wall with it");
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.level(&first).unwrap().elevation, 3.4);
    assert!(close(stands(&app, w), (0.0, 3.4)));
}

#[test]
fn undoing_the_first_element_of_a_new_model_keeps_its_level() {
    use suite_modeller::ModelTool;
    use crate::app::Message;
    let mut app = modelling();
    let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    assert_eq!(app.modeller.model.len(), 1);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.is_empty());
    assert_eq!(app.document.levels().len(), 1, "the first level stays");
}

#[test]
fn a_level_added_by_its_form_stays_when_a_later_step_is_taken_back() {
    use suite_modeller::ModelTool;
    use crate::app::Message;
    let mut app = modelling();
    let _ = app.update(Message::NewLevel("Level"));
    let _ = app.update(Message::AddLevel);
    assert_eq!(app.document.levels().len(), 2);
    let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.is_empty());
    assert_eq!(app.document.levels().len(), 2, "the level added before the wall stays");
}

#[test]
fn the_properties_set_a_top_and_typing_a_height_frees_it() {
    use suite_modeller::element_props::ElementField;
    use crate::app::Message;
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.select_modelled(w);
    // the levels a top can take: free, then those above the base
    let choices = app.top_choices(app.modeller.model.get(w).unwrap(), openaec_ui::Language::English);
    assert_eq!(choices.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Free", "Level 1"]);
    let _ = app.update(Message::Top(TopMessage::Level(Some(first.clone()))));
    assert!(close(stands(&app, w), (0.0, 3.0)));
    assert_eq!(app.selected_modelled(), vec![w], "it stays selected");
    // an offset typed: the top that far above the level
    let _ = app.update(Message::Top(TopMessage::Offset("-0,25".into())));
    assert!(close(stands(&app, w), (0.0, 2.75)), "{:?}", stands(&app, w));
    assert_eq!(app.modeller.model.get(w).unwrap().top, Some(Top { level: first.clone(), offset: -0.25 }));
    // a height typed frees the top
    let _ = app.update(Message::ElementField(ElementField::Height, "2.4".into()));
    assert_eq!(app.modeller.model.get(w).unwrap().top, None);
    assert!(close(stands(&app, w), (0.0, 2.4)));
    // free by the list
    let _ = app.update(Message::Top(TopMessage::Level(Some(first))));
    let _ = app.update(Message::Top(TopMessage::Level(None)));
    assert_eq!(app.modeller.model.get(w).unwrap().top, None);
    assert!(close(stands(&app, w), (0.0, 3.0)), "its height stays what it was");
    // a beam has no top to set
    let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 5.0, 2.8), end: DVec3::new(4.0, 5.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
    let b = app.add_element("Beam", Some(ground), beam).unwrap();
    assert!(app.top_choices(app.modeller.model.get(b).unwrap(), openaec_ui::Language::English).is_empty());
}

#[test]
fn the_properties_put_an_element_on_another_base_level() {
    use crate::app::Message;
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.select_modelled(w);
    app.keep_model_history();
    let shown = |app: &App| crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.base_level_row(app.modeller.model.get(w).unwrap(), app.theme.palette(), openaec_ui::Language::English).unwrap()).find("Base level").is_ok();
    assert!(shown(&app), "the level is there to choose");
    // it goes up with the level, as high as it was, and is one step to take back
    let _ = app.update(Message::Top(TopMessage::Base(first.clone())));
    assert!(close(stands(&app, w), (3.0, 2.0)), "{:?}", stands(&app, w));
    assert_eq!(app.modeller.model.get(w).unwrap().level.as_deref(), Some(first.as_str()));
    assert_eq!(app.selected_modelled(), vec![w], "it stays selected");
    let _ = app.update(Message::Undo);
    assert!(close(stands(&app, w), (0.0, 2.0)));
    assert_eq!(app.modeller.model.get(w).unwrap().level.as_deref(), Some(ground.as_str()));
    // a wall whose top reaches the first floor cannot stand on it: nothing changes
    app.select_modelled(w);
    let _ = app.update(Message::Top(TopMessage::Level(Some(first.clone()))));
    let _ = app.update(Message::Top(TopMessage::Base(first.clone())));
    assert!(app.modeller.refusal.is_some());
    assert!(close(stands(&app, w), (0.0, 3.0)), "{:?}", stands(&app, w));
    assert_eq!(app.modeller.model.get(w).unwrap().level.as_deref(), Some(ground.as_str()));
    // a beam goes too, as far under the level as it lay
    let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 5.0, -0.2), end: DVec3::new(4.0, 5.0, -0.2), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
    let b = app.add_element("Beam", Some(ground), beam).unwrap();
    app.select_modelled(b);
    let _ = app.update(Message::Top(TopMessage::Base(first)));
    let Shape::Linear(l) = app.modeller.model.get(b).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((l.start.z - 2.8).abs() < 1e-9 && (l.end.z - 2.8).abs() < 1e-9);
}

#[test]
fn the_wall_tool_reaches_the_level_above() {
    use suite_modeller::ModelTool;
    use crate::app::Message;
    let (mut app, _ground, first) = two_levels();
    let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let placed = app.modeller.model.iter().next().unwrap().clone();
    assert_eq!(placed.top, Some(Top { level: first.clone(), offset: 0.0 }), "up to Level 1");
    // on the highest level there is none above: a height of its own
    let _ = app.update(Message::SelectTool);
    app.step_level(true);
    let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
    click(&mut app, 0.0, 5.0);
    click(&mut app, 4.0, 5.0);
    let upper = app.modeller.model.iter().find(|e| e.level.as_deref() == Some(first.as_str())).unwrap();
    assert_eq!(upper.top, None);
}

#[test]
fn removing_a_level_frees_the_tops_that_reach_it() {
    let (mut app, ground, first) = two_levels();
    let w = wall(&mut app, &ground, 2.0);
    app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
    let _ = app.update(crate::app::Message::RemoveLevel(std::sync::Arc::from(first.as_str())));
    assert!(app.document.level(&first).is_none());
    assert_eq!(app.modeller.model.get(w).unwrap().top, None);
    assert!(close(stands(&app, w), (0.0, 3.0)), "its height kept");
}
