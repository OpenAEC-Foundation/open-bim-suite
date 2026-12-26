#![allow(dead_code)]
use suite_validator::rule_views::*;
use crate::app::ext::*;
use crate::app::{App};
use crate::collab::rules::{Others, RuleView, ViewRule};
use openaec_ui::Language;
use std::sync::Arc;


use crate::collab::rules::{RuleSet, Selector};

fn with_rules(app: &mut App) -> &mut RuleSet {
    app.collab.rule_sets.push(RuleSet::default());
    app.collab.rule_set = app.collab.rule_sets.len() - 1;
    app.collab.rules_mut().unwrap()
}

#[test]
fn a_view_colours_hides_and_leaves_the_rest_see_through() {
    let mut app = App::default();
    app.set_model(Arc::new(super::panel::two_blocks()));
    // element 1 is a wall, 2 a pipe
    let view = RuleView {
        name: "Walls red".into(),
        rules: vec![
            ViewRule { take: Selector::classes(&["IfcWall*"]), colour: Some([214, 40, 40]), transparency: 25, ..ViewRule::default() },
            ViewRule { take: Selector::classes(&["IfcPipe*"]), hide: true, ..ViewRule::default() },
        ],
        others: Others::SeeThrough,
    };
    let taken = app.view_rules_taking(&view);
    assert_eq!(taken.get(&1), Some(&0));
    assert_eq!(taken.get(&2), Some(&1));
    with_rules(&mut app).views.push(view);
    let _ = app.rule_views_handle(Event::Show(Some(0)));
    let index = app.explode_index.clone().expect("units");
    let unit = |id: u64| index.element_unit(id).unwrap();
    let looks = app.unit_looks.clone();
    assert_eq!(looks[unit(1)][0] as u32, (214u32 << 16 | 40 << 8 | 40) + 1, "the wall red");
    assert!((looks[unit(1)][2] - 0.25).abs() < 1e-6, "a quarter see-through");
    assert_ne!(app.units[unit(2)][3] as u8 & crate::units::UNIT_HIDDEN, 0, "the pipe hidden");
    // the same view again: off, the model as it is
    let _ = app.rule_views_handle(Event::Show(Some(0)));
    assert!(app.unit_looks.iter().all(|l| *l == [0.0; 4]));
    assert_eq!(app.units[unit(2)][3] as u8 & crate::units::UNIT_HIDDEN, 0);
}

#[test]
fn a_rule_takes_by_property_value_and_the_first_rule_wins() {
    let mut app = App::default();
    app.set_model(Arc::new(super::panel::two_blocks()));
    let view = RuleView {
        rules: vec![
            ViewRule { property: "Name".into(), value: "E2*".into(), colour: Some([40, 110, 210]), ..ViewRule::default() },
            ViewRule { colour: Some([150, 150, 150]), ..ViewRule::default() },
        ],
        ..RuleView::default()
    };
    let taken = app.view_rules_taking(&view);
    assert_eq!((taken.get(&2), taken.get(&1)), (Some(&0), Some(&1)), "{taken:?}");
}

#[test]
fn a_view_is_edited_kept_and_shown_from_the_rule_set() {
    let mut app = App::default();
    app.set_model(Arc::new(super::panel::two_blocks()));
    let _ = with_rules(&mut app);
    let _ = app.rule_views_handle(Event::Edit(None));
    assert!(app.collab.views.view.is_some(), "a draft shows as it is edited");
    let _ = app.rule_views_handle(Event::Name("Structure".into()));
    let _ = app.rule_views_handle(Event::AddRule);
    let _ = app.rule_views_handle(Event::RuleHide(1, shows(Language::English)[1].clone()));
    let _ = app.rule_views_handle(Event::Keep);
    let kept = &app.collab.rules().unwrap().views;
    assert_eq!(kept.len(), 1);
    assert_eq!((kept[0].name.as_str(), kept[0].rules.len(), kept[0].rules[1].hide), ("Structure", 2, true));
    assert_eq!(app.collab.views.shown, Some(0));
    // removed while shown: off
    let _ = app.rule_views_handle(Event::Remove(0));
    assert!(app.collab.views.view.is_none() && app.collab.rules().unwrap().views.is_empty());
    // the remote saves one as JSON and shows it
    let saved = app.rule_views_command(&serde_json::json!({ "action": "save", "view": { "name": "Pipes", "rules": [{ "take": { "classes": ["IfcPipe*"] }, "colour": [40, 110, 210] }], "others": "hidden" } })).unwrap();
    assert_eq!(saved["index"], 0);
    let shown = app.rule_views_command(&serde_json::json!({ "action": "show", "index": 0 })).unwrap();
    assert_eq!(shown["elements_per_rule"], serde_json::json!([1]));
}
