use super::*;
use bim_core::join::{Bend, Tee, Transition};
use bim_core::{ConnectionDef, LinearRole};

#[test]
fn what_is_done_at_once_comes_back_in_its_order() {
    let work = |n: u64| -> Vec<Box<dyn FnOnce() -> u64 + Send>> {
        (0..n).map(|k| -> Box<dyn FnOnce() -> u64 + Send> {
            Box::new(move || {
                // the first is ready last
                std::thread::sleep(std::time::Duration::from_millis(5 * (n - k)));
                k
            })
        }).collect()
    };
    assert_eq!(at_once(work(6)), [0, 1, 2, 3, 4, 5]);
    assert_eq!(at_once(work(1)), [0]);
    assert!(at_once(work(0)).is_empty());
}

/// The words the exported "Kind" property of a connection holds: data, in English as an IFC
/// file's, and so the same whatever the interface language.
#[test]
fn a_connection_exports_its_kind_under_the_same_words() {
    let model = bim_core::Model::default();
    let library = bim_library::Library::default();
    let kind_of = |kind: ConnectionKind| {
        let shape = Shape::Connection(ConnectionDef::new(kind, ElementId(1), ElementId(2)));
        let element = Element::in_project(&model.grid, "Connection", None, shape);
        let json: serde_json::Value = serde_json::from_str(&properties(&model, &element, &[], &[], None, None, &library)).unwrap();
        json["Kind"].as_str().unwrap().to_string()
    };
    assert_eq!(kind_of(ConnectionKind::Butt), "Butt");
    assert_eq!(kind_of(ConnectionKind::ButtToProfile), "Butt to profile");
    assert_eq!(kind_of(ConnectionKind::Mitre), "Mitre");
    assert_eq!(kind_of(ConnectionKind::Bend(Bend::of(LinearRole::Duct))), "Bend");
    assert_eq!(kind_of(ConnectionKind::Tee(Tee::of(LinearRole::Pipe))), "Tee");
    assert_eq!(kind_of(ConnectionKind::Transition(Transition::of(LinearRole::CableTray))), "Transition");
}
