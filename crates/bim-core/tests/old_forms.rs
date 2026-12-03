//! Piles and reinforcing bars as files of earlier versions hold them: loose fields on the element
//! beside its linear definition. They read as they always did, and are written the same way.

use bim_core::{Element, LinearKind, Model};
use serde_json::{json, Value};

const SHAPE: &str = r#""shape":{"linear":{"start":[1.0,2.0,0.0],"end":[1.0,2.0,-12.0],"profile":{"kind":"rectangle","width":0.25,"height":0.25},"roll":0.0}}"#;

/// A round bar lying across, as a hairpin takes it.
const BAR: &str = r#""shape":{"linear":{"start":[0.0,0.0,1.0],"end":[0.3,0.0,1.0],"profile":{"kind":"circle","diameter":0.012},"roll":0.0}}"#;

fn bar(fields: &str) -> Value {
    serde_json::from_str(&format!(r#"{{"id":7,"name":"B","tile":{{"x":0,"y":0}},{fields}{BAR}}}"#)).unwrap()
}

fn element(fields: &str) -> Value {
    serde_json::from_str(&format!(r#"{{"id":7,"name":"E","tile":{{"x":0,"y":0}},{fields}{SHAPE}}}"#)).unwrap()
}

fn read(value: &Value) -> Element {
    serde_json::from_value(value.clone()).unwrap()
}

/// Read and written again, the element is what the file held.
fn same_on_disk(value: Value) -> Element {
    let e = read(&value);
    assert_eq!(serde_json::to_value(&e).unwrap(), value);
    e
}

#[test]
fn a_pile_with_all_it_has_reads_and_writes_as_before() {
    let value = element(r#""pile_number":3,"pile_mark":"P3","pile":{"kind":"precast-concrete","cone_resistance":"CPT-1","zone":{"zone":9,"locked":true}},"#);
    let e = same_on_disk(value);
    assert_eq!(e.linear_kind(), Some(LinearKind::Pile));
    assert!(e.is_pile());
}

#[test]
fn a_pile_with_only_a_number_or_only_a_type_is_still_a_pile() {
    let numbered = same_on_disk(element(r#""pile_number":0,"#));
    assert_eq!(numbered.linear_kind(), Some(LinearKind::Pile));
    let typed = same_on_disk(element(r#""pile":{"kind":"screw-pile"},"#));
    assert_eq!(typed.linear_kind(), Some(LinearKind::Pile));
    let bare = same_on_disk(element(r#""pile":{},"#));
    assert_eq!(bare.linear_kind(), Some(LinearKind::Pile));
}

#[test]
fn a_reinforcing_bar_reads_and_writes_as_before() {
    let bar = same_on_disk(element(r#""reinforcing_bar":true,"#));
    assert_eq!(bar.linear_kind(), Some(LinearKind::ReinforcingBar));
    let hairpin = same_on_disk(element(r#""reinforcing_bar":true,"hairpin_leg":0.4,"#));
    assert_eq!(hairpin.linear_kind(), Some(LinearKind::ReinforcingBar));
}

#[test]
fn an_element_with_neither_writes_neither() {
    let plain = same_on_disk(element(""));
    assert_eq!(plain.linear_kind(), Some(LinearKind::Column));
    let written = serde_json::to_string(&plain).unwrap();
    for word in ["pile", "reinforcing_bar", "hairpin_leg"] {
        assert!(!written.contains(word), "{written}");
    }
}

#[test]
fn a_pile_that_is_a_bar_too_is_a_pile() {
    // an earlier file may hold both; the pile came first in the kind, as it does now
    let e = read(&element(r#""pile_number":2,"reinforcing_bar":true,"#));
    assert_eq!(e.linear_kind(), Some(LinearKind::Pile));
}

#[test]
fn a_copied_pile_is_a_new_pile_and_a_hairpin_is_made_from_its_leg() {
    let mut model = Model::default();
    let pile = model.add(read(&element(r#""pile_number":3,"pile_mark":"P3","pile":{"kind":"precast-concrete"},"#))).unwrap();
    let written = serde_json::to_value(model.get(pile).unwrap()).unwrap();
    assert_eq!((written["pile_number"].clone(), written.get("pile_mark").cloned(), written["pile"].clone()), (json!(0), None, json!({"kind": "precast-concrete"})));
    // a bar with a leg is a hairpin: its body is the hairpin's, which is no straight member
    let plain = model.add(read(&bar(r#""reinforcing_bar":true,"#))).unwrap();
    let hairpin = model.add(read(&bar(r#""reinforcing_bar":true,"hairpin_leg":0.4,"#))).unwrap();
    let volume = |id| model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    assert!((volume(plain) - volume(hairpin)).abs() > 1e-9, "{} {}", volume(plain), volume(hairpin));
}
