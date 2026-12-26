#![allow(dead_code)]
use crate::app::ext::*;
use super::modeller_lib::modelling;
use crate::app::Message;

#[test]
fn page_up_and_down_step_through_the_levels() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.document.add_level("Level 1", 3.0);
    app.step_level(true);
    assert_eq!(app.work_plane().0, 3.0);
    app.step_level(true);
    assert_eq!(app.work_plane().0, 3.0, "no level above the highest");
    app.step_level(false);
    app.step_level(false);
    assert_eq!(app.work_plane().0, 0.0, "none below the lowest");
    // the keys do the same, and the status line names the level
    let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::LevelUp, openaec_ui::Language::English));
    assert_eq!(app.work_plane().0, 3.0);
    assert!(app.select_hint(openaec_ui::Language::English).unwrap_or_default().contains("Level 1"));
}

#[test]
fn with_a_floor_plan_shown_the_levels_floor_plan_opens() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.document.add_level("Level 1", 3.0);
    let ground = app.document.levels()[0].path.clone();
    app.new_plan(&ground);
    app.step_level(true);
    let shown = app.active_plan.clone().and_then(|p| app.document.plan(&p).map(|p| p.level.clone()));
    assert_eq!(shown, Some(app.document.levels()[1].path.clone()), "Level 1's plan, made for it");
    assert_eq!(app.work_plane().0, 3.0);
}
