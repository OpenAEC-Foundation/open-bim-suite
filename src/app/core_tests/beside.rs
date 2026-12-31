//! Two views of one model beside each other (WT).
use crate::app::beside::{Seen, SeenScene, Side};
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::units::{UNIT_HIDDEN, UNIT_SELECTED};
use openaec_ui::Language;
use std::sync::Arc;

const TILE: Message = Message::TileViews(Language::English);

/// The sample building in 3D, with its first floor plan open and left again.
fn building() -> (App, String) {
    let mut app = App::default();
    app.add_demo_building();
    app.modeller.in_modeller = true;
    app.viewport_size = (1000.0, 500.0);
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlan(Arc::from(level.as_str())));
    app.finish_animation();
    let plan = app.active_plan.clone().expect("a plan");
    let _ = app.update(Message::SelectTab(0));
    (app, plan)
}

fn scene(app: &App) -> &SeenScene {
    match app.beside.as_ref().expect("two views").seen.as_ref() {
        Some(Seen::Scene(scene)) => scene,
        _ => panic!("no scene beside"),
    }
}

fn sides(app: &App) -> (Side, Side, bool) {
    let beside = app.beside.as_ref().expect("two views");
    (app.side_now().unwrap(), beside.side.clone(), beside.right)
}

fn draws(app: &App) {
    let _ = crate::app::test_ui(app, iced::Size::new(1400.0, 900.0));
}

#[test]
fn the_plan_stands_beside_the_3d_view_and_a_click_works_in_it() {
    let (mut app, plan) = building();
    let steps = app.can_undo();
    let before = (app.camera, app.visible.clone(), app.hidden.clone(), app.units.clone());
    let _ = app.update(TILE);
    let (three, drawing) = (Side::View(None), Side::View(Some(plan.clone())));
    assert_eq!(sides(&app), (three.clone(), drawing.clone(), false));
    // the plan is drawn as in its own tab: from above, cut, with its marks
    let seen = scene(&app);
    assert!(seen.camera.ortho && seen.section.is_some() && seen.marks.as_ref().is_some_and(|m| *m.view == *plan && m.cut.is_some()));
    // the 3D view is still the one at work, as it was
    assert_eq!((app.active_plan.as_ref(), &app.visible, &app.hidden, &app.units), (None, &before.1, &before.2, &before.3));
    assert_eq!((app.camera.yaw, app.camera.target), (before.0.yaw, before.0.target));
    draws(&app);

    let _ = app.update(Message::WorkBeside);
    assert_eq!(sides(&app), (drawing.clone(), three.clone(), true), "each stays in its half");
    assert_eq!(app.active_plan.as_deref(), Some(plan.as_str()));
    assert!(scene(&app).marks.is_none() && scene(&app).section.is_none());
    draws(&app);
    // its tab does the same as a click on it
    let _ = app.update(Message::SelectTab(0));
    assert_eq!(sides(&app), (three, drawing, false));

    let _ = app.update(TILE);
    assert!(app.beside.is_none());
    assert_eq!(app.camera, before.0, "one view again stands as it did");
    assert_eq!(app.can_undo(), steps, "looking is no step to take back");
}

#[test]
fn what_is_selected_hidden_or_moved_in_the_one_is_so_in_the_other() {
    let (mut app, plan) = building();
    let _ = app.update(TILE);
    let id = app.modeller.model.iter().find(|e| e.shape.is_wall()).expect("a wall").id;
    app.select_modelled(id);
    let _ = app.update(Message::CloseContextMenu);
    let count = |app: &App, flag: u8| scene(app).units.iter().filter(|u| u[3] as u8 & flag != 0).count();
    assert_eq!(count(&app, UNIT_SELECTED), app.units.iter().filter(|u| u[3] as u8 & UNIT_SELECTED != 0).count());
    assert!(count(&app, UNIT_SELECTED) > 0);
    // hiding is a matter of the one view
    let _ = app.update(Message::HideSelection);
    assert!(app.units.iter().any(|u| u[3] as u8 & UNIT_HIDDEN != 0));
    assert_eq!(count(&app, UNIT_HIDDEN), 0);
    let _ = app.update(Message::ShowAllElements);
    // a change of the model cuts the plan anew
    let cut = Arc::as_ptr(&app.cuts[&plan]);
    app.select_modelled(id);
    let _ = app.update(Message::CloseContextMenu);
    let _ = app.update(Message::DeletePicked);
    let now = scene(&app).marks.as_ref().unwrap().cut.clone().expect("cut");
    assert!(Arc::as_ptr(&now) != cut && Arc::ptr_eq(&now, &app.cuts[&plan]));
    draws(&app);
}

#[test]
fn looking_round_leaves_the_view_beside_as_it_is_drawn() {
    let (mut app, _) = building();
    let _ = app.update(TILE);
    let (units, camera) = (scene(&app).units.clone(), scene(&app).camera);
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Orbit { dx: 30.0, dy: 5.0 }));
    assert!(Arc::ptr_eq(&units, &scene(&app).units) && scene(&app).camera == camera);
    // and a message that changes nothing of it does not have it drawn again
    let _ = app.update(Message::ToggleGrid);
    assert!(Arc::ptr_eq(&units, &scene(&app).units));
}

#[test]
fn a_view_that_is_closed_makes_room_for_another_or_leaves_one() {
    let (mut app, plan) = building();
    let _ = app.update(TILE);
    let level = app.document.levels()[1].path.clone();
    let _ = app.update(Message::NewPlan(Arc::from(level.as_str())));
    let other = app.active_plan.clone().unwrap();
    assert_eq!(sides(&app).1, Side::View(Some(plan.clone())), "the plan opened takes the half worked in");
    let _ = app.update(Message::CloseTab(1));
    assert_eq!(sides(&app), (Side::View(Some(other)), Side::View(None), false));
    let _ = app.update(Message::CloseTab(1));
    assert!(app.beside.is_none() && app.active_plan.is_none());
}

#[test]
fn with_the_3d_view_alone_its_first_plan_opens_and_without_one_it_says_so() {
    let (mut app, plan) = building();
    let _ = app.update(Message::CloseTab(1));
    // (not one of the site, nor of another level)
    let levels: Vec<String> = app.document.levels().iter().map(|l| l.path.clone()).collect();
    let others = [app.document.add_plan(&levels[0]).unwrap(), app.document.add_plan(&levels[1]).unwrap()];
    app.document.set_view_scale(&others[0], 500.0);
    app.document.set_view_scale(&plan, 100.0);
    let _ = app.update(TILE);
    assert_eq!(sides(&app), (Side::View(None), Side::View(Some(plan)), false));

    // a file with levels and no plans: in the Modeller one is made
    for modeller in [true, false] {
        let mut app = App::default();
        let mut model = crate::model::Model::new("a.ifc".into(), "IFC", vec![crate::model::Layer { name: "A".into(), positions: vec![0., 0., 0., 1., 0., 0., 0., 1., 3.], indices: vec![0, 1, 2], ..Default::default() }]);
        model.project.levels = vec![("ground".into(), 0.0), ("first".into(), 3.0)];
        app.set_model(Arc::new(model));
        app.modeller.in_modeller = modeller;
        let _ = app.update(TILE);
        assert_eq!((app.beside.is_some(), app.document.plans().len()), (modeller, usize::from(modeller)));
        if modeller {
            assert_eq!(app.active_plan, None, "the 3D view stays the one worked in");
            assert_eq!(app.document.plans()[0].level, app.document.levels()[0].path);
            draws(&app);
        }
    }

    let mut app = App::default();
    let mut model = crate::model::Model::new("a.ifc".into(), "IFC", vec![crate::model::Layer { name: "A".into(), positions: vec![0., 0., 0., 1., 0., 0., 0., 1., 0.], indices: vec![0, 1, 2], ..Default::default() }]);
    model.project.levels.clear();
    app.set_model(Arc::new(model));
    let _ = app.update(TILE);
    assert!(app.beside.is_none());
    assert!(matches!(&app.status, crate::app::Status::Error(e) if e.contains("Only one view")), "{:?}", app.document.plans().len());
}

#[test]
fn a_sheet_stands_beside_a_view_and_lies_as_it_was_left() {
    let (mut app, plan) = building();
    let sheet = app.document.add_sheet("Plan");
    let _ = app.document.place_plan(&sheet, &plan);
    app.open_doc_sheet(&sheet);
    (app.sheet_zoom, app.sheet_pan) = (2.0, [30.0, -10.0]);
    let _ = app.update(TILE);
    assert_eq!(sides(&app).0, Side::Sheet(sheet.clone()));
    draws(&app);
    let _ = app.update(Message::WorkBeside);
    assert!(matches!(&app.beside.as_ref().unwrap().seen, Some(Seen::Sheet(d)) if d.zoom == 2.0 && d.pan == [30.0, -10.0]));
    draws(&app);
    let _ = app.update(Message::WorkBeside);
    assert_eq!((sides(&app).0, app.sheet_zoom, app.sheet_pan), (Side::Sheet(sheet), 2.0, [30.0, -10.0]));
}
