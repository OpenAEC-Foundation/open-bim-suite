#![allow(dead_code)]
use suite_library::codes::*;
use crate::app::ext::*;
use crate::app::{App};
use bim_library::{Lang};
use openaec_ui::Language;



#[test]
fn a_code_is_added_changed_and_removed_with_its_types() {
    let mut app = App::default();
    let codes = app.library.codes.len();
    // a code more under the internal walls, named as they are, picked to be edited
    let _ = app.code_update(CodeMessage::Pick("22".into()));
    let _ = app.code_update(CodeMessage::Add);
    assert_eq!((app.library.codes.len(), app.code_view.picked.as_deref()), (codes + 1, Some("22.1")));
    assert_eq!(app.library.code_name("22.1", Lang::Nl).as_deref(), Some("binnenwanden"));
    let _ = app.code_update(CodeMessage::Named(Lang::Nl, "binnenwanden, niet constructief".into()));
    assert_eq!(app.library.code_name("22.1", Lang::Nl).as_deref(), Some("binnenwanden, niet constructief"));
    // two partitions take it: one code, many types
    for id in ["wall.metal-stud-75", "wall.sand-lime-100"] {
        let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Pick(id.into()));
        let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Coded(Some("22.1".into())));
    }
    assert_eq!(app.library.coded("22.1", false), ["wall.sand-lime-100", "wall.metal-stud-75"].iter().rev().copied().collect::<Vec<_>>());
    assert_eq!(type_names(&app.library, "22.1", Lang::En).len(), 2);
    // the code typed anew takes its types with it; what is no code is refused
    let _ = app.code_update(CodeMessage::Pick("22.1".into()));
    let _ = app.code_update(CodeMessage::Typed("wand".into()));
    let _ = app.code_update(CodeMessage::Done);
    assert!(app.code_view.refused.is_some() && app.library.code("22.1").is_some());
    let _ = app.code_update(CodeMessage::Typed("22.11".into()));
    let _ = app.code_update(CodeMessage::Done);
    assert_eq!((app.code_view.picked.as_deref(), app.library.code("22.1").is_some(), app.library.coded("22.11", false).len()), (Some("22.11"), false, 2));
    assert_eq!(app.library.buildup("wall.metal-stud-75").unwrap().code.as_deref(), Some("22.11"));
    // a code types have is not removed; once they have the rule's again, it is
    let _ = app.code_update(CodeMessage::Remove);
    assert!(app.library.code("22.11").is_some() && app.code_view.in_use == Some(2));
    for id in ["wall.metal-stud-75", "wall.sand-lime-100"] {
        let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Pick(id.into()));
        let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Coded(None));
    }
    let _ = app.code_update(CodeMessage::Pick("22.11".into()));
    let _ = app.code_update(CodeMessage::Remove);
    assert_eq!((app.library.codes.len(), app.code_view.picked.clone()), (codes, None));
    // a group every wall has by rule stays
    let _ = app.code_update(CodeMessage::Pick("21".into()));
    let _ = app.code_update(CodeMessage::Remove);
    assert!(app.library.code("21").is_some());
}

#[test]
fn the_pane_edits_the_picked_code() {
    let mut app = App::default();
    let _ = app.code_update(CodeMessage::Pick("21".into()));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.code_pane(app.theme.palette(), Language::English));
    let types = app.library.coded("21", false).len();
    assert!(types > 3);
    assert!(pane.find("21 · external walls").is_ok(), "the pane names the code");
    assert!(pane.find(format!("Types with this code: {types}").as_str()).is_ok() && pane.find("+ Code under it").is_ok(), "the pane counts its types");
}
