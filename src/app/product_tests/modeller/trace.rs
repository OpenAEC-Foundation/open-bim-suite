use crate::app::{App, ext::*};
use bim_core::{Shape,element::PlanarForm};
use crate::app::Message;
use std::sync::Arc;
use serde_json::{json, Value};

fn sample() -> (App, Value) {
    let mut app = App::default();
    let mut room = crate::app::core_tests::layers::tests::room();
    let model = Arc::get_mut(&mut room).unwrap();
    model.path = "sample.ifc".into();
    model
        .props
        .insert(10, json!({"GlobalId":"wall"}).to_string());
    model
        .props
        .insert(20, json!({"GlobalId":"other"}).to_string());
    app.set_model(room);
    app.modeller.in_modeller = true;
    let item = json!({"name":"Wall","level":"00","refs":["wall"],
        "bounds":[[0,0,0],[8,5,3]],"sketch":{"kind":"wall","start":[0,2.5],"end":[8,2.5],
        "base":0,"height":3,"thickness":0.1}});
    (app, item)
}

fn data(items: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"source":"sample.ifc","items":items})).unwrap()
}

#[test]
fn trace_keeps_unmatched_geometry_and_can_be_undone() {
    let (mut app, item) = sample();
    let mut stale = item.clone();
    stale["refs"] = json!(["other"]);
    let _ = app.update(Message::TraceRead(data(json!([item, stale]))));
    assert_eq!(app.modeller.model.iter().count(), 1);
    assert!(app.models[0].model.element_ranges(10).is_empty());
    assert!(!app.models[0].model.element_ranges(20).is_empty());
    assert_eq!(app.modeller.taken.len(), 1);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.taken.is_empty());
    assert_eq!(app.modeller.model.iter().count(), 0);
}

#[test]
fn separate_floor_islands_share_a_source_but_keep_their_own_sketches() {
    let (mut app, mut item) = sample();
    item["sketch"] = json!({"kind":"floor","top":3,"thickness":0.2,"contours":[
        {"outline":[[0,0],[4,0],[4,5],[0,5]],"holes":[[[1,1],[1,2],[2,2],[2,1]]]},
        {"outline":[[6,0],[8,0],[8,5],[6,5]]}
    ]});
    app.trace_reference(&data(json!([item]))).unwrap();
    assert_eq!(app.modeller.model.iter().count(), 2);
    assert_eq!(app.modeller.taken.len(), 1);
}

#[test]
fn measured_wall_stretches_with_the_axis_and_refuses_an_open_shell() {
    let (mut app, mut item) = sample();
    item["sketch"]["thickness"] = json!(5);
    // A triangular prism, with one end sloping from the base to the head.
    item["fitted"] = json!({
        "vertices":[[0,0,0],[1,0,0],[0,0,1],[0,1,0],[1,1,0],[0,1,1]],
        "triangles":[[0,1,2],[3,5,4],[0,3,4],[0,4,1],[1,4,5],[1,5,2],[2,5,3],[2,3,0]]
    });
    let mut bad = item.clone();
    bad["fitted"]["triangles"].as_array_mut().unwrap().pop();
    assert!(app.trace_reference(&data(json!([bad]))).is_err());
    assert!(app.modeller.taken.is_empty());
    app.trace_reference(&data(json!([item]))).unwrap();
    let model = &mut app.modeller.model;
    let element = model.iter().next().unwrap().clone();
    let mut next = element.shape_in_project(&model.grid);
    if let Shape::Planar(p) = &mut next {
        p.thickness = 2.;
        if let PlanarForm::Wall { end, .. } = &mut p.form {
            end.x = 12.;
        }
    }
    model.replace(element.reshaped(&model.grid, next)).unwrap();
    let solid = &model.evaluate(element.id).unwrap()[0].solid;
    assert!((solid.volume() - 36.).abs() < 1e-6);
}

#[test]
fn conflicting_sources_abort_the_entire_batch() {
    let (mut app, item) = sample();
    assert!(app.trace_reference(&data(json!([item, item]))).is_err());
    assert!(app.modeller.taken.is_empty());
    assert_eq!(app.modeller.model.iter().count(), 0);
    app.modeller.in_modeller = false;
    assert!(app.trace_reference(&data(json!([item]))).is_err());
    assert!(app.modeller.taken.is_empty());
}
