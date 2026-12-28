//! The words files hold for how elements meet: a connection's kind and a join's kind. They are
//! what files of earlier versions hold, so they stay as they are whatever the code calls them.

use bim_core::join::{Bend, Coupling, JoinKind, Tee, Transition};
use bim_core::{ConnectionKind, LinearRole};
use serde_json::json;

fn written<T: serde::Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn a_connection_kind_is_written_under_the_same_words() {
    assert_eq!(written(&ConnectionKind::Butt), json!("butt"));
    assert_eq!(written(&ConnectionKind::Mitre), json!("mitre"));
    assert_eq!(written(&ConnectionKind::ButtToProfile), json!("butt_to_profile"));
    assert_eq!(written(&ConnectionKind::Cut), json!("cut"));
    assert_eq!(written(&ConnectionKind::Apart), json!("apart"));
    assert_eq!(written(&ConnectionKind::Bend(Bend::of(LinearRole::Duct))), json!({"bend": {"radius": 1.0, "role": "duct"}}));
    assert_eq!(written(&ConnectionKind::Tee(Tee::of(LinearRole::Pipe))), json!({"tee": {"length": 0.1, "role": "pipe"}}));
    assert_eq!(written(&ConnectionKind::Transition(Transition::of(LinearRole::CableTray))), json!({"transition": {"length": 0.3, "role": "cable_tray"}}));
    assert_eq!(written(&ConnectionKind::Transition(Transition::beside(LinearRole::Duct, bim_core::join::Offset::Round))), json!({"transition": {"length": 0.3, "role": "duct", "offset": "round"}}));
    assert_eq!(written(&ConnectionKind::Coupling(Coupling::of(LinearRole::Pipe))), json!({"coupling": {"length": 0.1, "role": "pipe"}}));
}

#[test]
fn a_connection_kind_reads_back_from_its_words() {
    for text in [r#""butt""#, r#""mitre""#, r#""butt_to_profile""#, r#"{"bend":{"radius":1.5,"role":"pipe"}}"#, r#"{"tee":{"length":0.2,"role":"duct"}}"#, r#"{"transition":{"length":0.3,"role":"cable_tray"}}"#, r#"{"coupling":{"length":0.1,"role":"cable_tray"}}"#] {
        let kind: ConnectionKind = serde_json::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(serde_json::to_string(&kind).unwrap(), text);
    }
}

#[test]
fn a_join_kind_is_written_under_the_same_words() {
    assert_eq!(written(&JoinKind::Butt), json!("butt"));
    assert_eq!(written(&JoinKind::Mitre), json!("mitre"));
    assert_eq!(written(&JoinKind::ButtToProfile), json!("butt_to_profile"));
    assert_eq!(written(&JoinKind::Bend(Bend::of(LinearRole::Duct))), json!({"bend": {"radius": 1.0, "role": "duct"}}));
    assert_eq!(written(&JoinKind::Tee(Tee::of(LinearRole::Pipe))), json!({"tee": {"length": 0.1, "role": "pipe"}}));
    assert_eq!(written(&JoinKind::Transition(Transition::of(LinearRole::CableTray))), json!({"transition": {"length": 0.3, "role": "cable_tray"}}));
}
