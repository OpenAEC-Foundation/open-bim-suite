#![allow(dead_code)]
use suite_library::buildups::*;
use crate::app::ext::*;
use suite_library::Shelf;
use crate::app::{App};
use bim_library::{Layer, Role};
use openaec_ui::Language;

use suite_library::Source;


use bim_library::Lang;

#[test]
fn a_build_up_is_edited_layer_by_layer() {
    let mut app = App::default();
    let walls = app.library.buildups_of(Role::Wall).count();
    // a wall more: one layer, picked to be edited
    let _ = app.buildup_update(BuildUpMessage::Add);
    let id = app.buildup_view.picked.clone().expect("the new build-up is picked");
    assert_eq!((app.library.buildups_of(Role::Wall).count(), app.library.buildup(&id).map(|b| b.layers.len())), (walls + 1, Some(1)));
    // its layer: a material and a thickness typed in millimetres, taken at Enter
    let _ = app.buildup_update(BuildUpMessage::Material(0, "brick".into()));
    let _ = app.buildup_update(BuildUpMessage::Typed(0, "10".into()));
    assert_eq!(app.library.buildup(&id).unwrap().layers[0].thickness, 0.1, "not before Enter");
    let _ = app.buildup_update(BuildUpMessage::Typed(0, "102,5".into()));
    let _ = app.buildup_update(BuildUpMessage::Done);
    assert_eq!(app.library.buildup(&id).unwrap().layers[0], Layer::new("brick", 0.1025));
    // layers more, each like the one before it, then changed and moved
    let _ = app.buildup_update(BuildUpMessage::AddLayer(0));
    let _ = app.buildup_update(BuildUpMessage::AddLayer(1));
    let _ = app.buildup_update(BuildUpMessage::Material(2, "concrete".into()));
    let _ = app.buildup_update(BuildUpMessage::Move(2, true));
    let _ = app.buildup_update(BuildUpMessage::Move(0, true));
    let materials: Vec<&str> = app.library.buildup(&id).unwrap().layers.iter().map(|l| l.material.as_str()).collect();
    assert_eq!(materials, ["brick", "concrete", "brick"]);
    // its name follows its layers, until it is given one of its own
    let rule = app.library.name(&id, Lang::En).unwrap();
    assert!(rule.to_lowercase().contains("concrete") && rule.ends_with("307.5"), "{rule}");
    let _ = app.buildup_update(BuildUpMessage::Named("Gevel type A".into()));
    assert_eq!(app.library.name(&id, Lang::En).as_deref(), Some("Gevel type A"));
    let _ = app.buildup_update(BuildUpMessage::Named(" ".into()));
    assert_eq!(app.library.name(&id, Lang::En), Some(rule));
    // what does not check is refused: a thickness of nothing, a material the library lacks,
    // the last layer taken away
    let _ = app.buildup_update(BuildUpMessage::Typed(1, "0".into()));
    let _ = app.buildup_update(BuildUpMessage::Done);
    assert!(app.buildup_view.refused.is_some() && app.buildup_view.draft.is_some());
    let _ = app.buildup_update(BuildUpMessage::Material(1, "unobtainium".into()));
    assert_eq!(app.library.buildup(&id).unwrap().layers[1].material, "concrete");
    let _ = app.buildup_update(BuildUpMessage::RemoveLayer(2));
    let _ = app.buildup_update(BuildUpMessage::RemoveLayer(1));
    let _ = app.buildup_update(BuildUpMessage::RemoveLayer(0));
    assert_eq!(app.library.buildup(&id).unwrap().layers.len(), 1, "its last layer stays");
    // a copy to change, and the build-up gone again
    let _ = app.buildup_update(BuildUpMessage::Duplicate);
    let copy = app.buildup_view.picked.clone().unwrap();
    assert_ne!(copy, id);
    assert_eq!(app.library.buildup(&copy).unwrap().layers, app.library.buildup(&id).unwrap().layers);
    let _ = app.buildup_update(BuildUpMessage::Remove);
    assert!(app.library.buildup(&copy).is_none() && app.buildup_view.picked.is_none());
}

#[test]
fn a_build_up_of_another_library_is_edited_as_a_copy_in_the_project() {
    let mut app = App::default();
    let inb = bim_library::inb::library();
    let template = inb.buildups_of(Role::Floor).next().expect("a floor of the template").clone();
    let floors = app.library.buildups_of(Role::Floor).count();
    let _ = app.libraries_update(suite_library::LibrariesMessage::Search("anhydriet".into()));
    let _ = app.buildup_update(BuildUpMessage::Copy(Shelf::Netherlands, template.id.clone()));
    let id = app.buildup_view.picked.clone().expect("the copy is picked");
    let copy = app.library.buildup(&id).unwrap();
    assert_eq!((copy.role, &copy.layers, &copy.name), (Role::Floor, &template.layers, &template.name));
    assert_eq!(app.library.buildups_of(Role::Floor).count(), floors + 1);
    // every material its layers need came with it, and it shows on the project's page
    assert_eq!(copy.check(&app.library.materials), Ok(()));
    assert_eq!((app.libraries.source, app.libraries.query.as_str(), app.buildup_view.shown()), (Source::Project, "", Role::Floor));
    // the template's own stays as it was
    assert_eq!(bim_library::inb::library().buildup(&template.id), Some(&template));
}

#[test]
fn the_project_page_lists_the_build_ups_and_the_pane_edits_the_picked_one() {
    let mut app = App::default();
    let _ = app.libraries_update(suite_library::LibrariesMessage::Source(Source::Project));
    let _ = app.buildup_update(BuildUpMessage::Open(Role::Floor));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), Language::English));
        assert!(page.find("Floors").is_ok() && page.find("+ Build-up").is_ok() && page.find("Concrete 200").is_ok());
    }
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.buildup_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Pick a wall, floor, roof or ceiling on the page to edit its build-up.").is_ok());
    }
    let id = app.library.buildups_of(Role::Floor).next().unwrap().id.clone();
    let _ = app.buildup_update(BuildUpMessage::Pick(id));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.buildup_pane(app.theme.palette(), Language::English));
    assert!(pane.find("Top side up").is_ok() && pane.find("Duplicate").is_ok() && pane.find("Own name").is_ok());
}

#[test]
fn a_build_up_says_what_a_delivery_asks_and_the_pane_what_is_missing() {
    let mut app = App::default();
    let id = app.library.buildups_of(Role::Wall).next().unwrap().id.clone();
    let _ = app.buildup_update(BuildUpMessage::Pick(id.clone()));
    let of = |app: &App| app.library.buildup(&id).unwrap().clone();
    let lacks = |app: &App| of(app).missing(&app.library.materials).len();
    let before = lacks(&app);
    assert!(before >= 2, "a starter wall has no fire rating and no code of four digits");
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.buildup_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Loadbearing").is_ok() && pane.find("External").is_ok() && pane.find("Fire rating").is_ok());
    }
    let _ = app.buildup_update(BuildUpMessage::Bearing(Some(true)));
    let _ = app.buildup_update(BuildUpMessage::External(Some(false)));
    let _ = app.buildup_update(BuildUpMessage::FireRating(" REI 60 ".into()));
    let wall = of(&app);
    assert_eq!((wall.delivery.load_bearing, wall.delivery.is_external, wall.delivery.fire_rating.as_deref()), (Some(true), Some(false), Some("REI 60")));
    assert!(!wall.is_external(&app.library.materials) && lacks(&app) < before);
    // back to its code, and no rating
    let _ = app.buildup_update(BuildUpMessage::Bearing(None));
    let _ = app.buildup_update(BuildUpMessage::External(None));
    let _ = app.buildup_update(BuildUpMessage::FireRating("  ".into()));
    assert!(of(&app).delivery.is_empty());
    assert_eq!(lacks(&app), before);
}
