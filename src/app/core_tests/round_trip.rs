//! A building read from IFC, kept as an IFCX project and opened again: that it is the same, and
//! what that costs for a large one. The large one is run by hand:
//! `cargo test --release -p open-3d-viewer --lib round_trip -- --ignored --nocapture`.
use super::opening_time::{building, measured};
use crate::document::Document;
use crate::loaders::{self, Source};
use crate::model::Model;
use std::collections::BTreeMap;
use std::sync::Arc;

fn read(name: &str, data: Arc<Vec<u8>>) -> Model {
    loaders::load_first(&[Source::Bytes { name: name.into(), data }], &loaders::Progress::default()).expect(name)
}

fn kept(model: &Model) -> Vec<u8> {
    let mut out = Vec::new();
    crate::export::ifcx::write(model, &Document::from_model(model), "building.ifcx", &mut out).expect("the project");
    out
}

/// Of every element, by its name: its triangles, its box in millimetres and the values of the
/// properties the file gave it.
fn told(model: &Model) -> BTreeMap<String, (u32, [i64; 6], Vec<String>)> {
    let mut all = BTreeMap::new();
    for layer in &model.layers {
        for &(id, first, count) in &layer.elements {
            let props = model.element_props(id);
            let name = props.iter().find(|(k, _)| k == "Name").map_or_else(|| format!("#{id}"), |(_, v)| v.clone());
            let mut values: Vec<String> = props.into_iter().map(|(_, v)| v).filter(|v| v.starts_with("value ")).collect();
            values.sort();
            let one = all.entry(name).or_insert((0, [i64::MAX, i64::MAX, i64::MAX, i64::MIN, i64::MIN, i64::MIN], values));
            one.0 += count / 3;
            for v in &layer.indices[first as usize..(first + count) as usize] {
                for k in 0..3 {
                    let at = (f64::from(layer.positions[*v as usize * 3 + k]) * 1000.0).round() as i64;
                    one.1[k] = one.1[k].min(at);
                    one.1[k + 3] = one.1[k + 3].max(at);
                }
            }
        }
    }
    all
}

#[track_caller]
fn same(before: &Model, after: &Model, count: usize) {
    let (a, b) = (told(before), told(after));
    assert_eq!((a.len(), b.len()), (count, count), "every element by its name");
    for (name, (triangles, sides, values)) in &a {
        let there = &b[name];
        assert_eq!((triangles, values), (&there.0, &there.2), "{name}");
        assert_eq!(values.len(), 24, "{name}");
        assert!(sides.iter().zip(&there.1).all(|(p, q)| (p - q).abs() <= 1), "{name}: {sides:?} {:?}", there.1);
    }
}

#[test]
fn a_building_kept_as_ifcx_opens_as_it_was() {
    let first = read("building.ifc", Arc::new(building(240)));
    let again = read("building.ifcx", Arc::new(kept(&first)));
    same(&first, &again, 240);
    // and a second time, now from the project itself
    same(&first, &read("building.ifcx", Arc::new(kept(&again))), 240);
}

#[test]
#[ignore = "measures"]
fn round_trip_of_a_large_building() {
    const COUNT: usize = 20_000;
    let ifc = Arc::new(building(COUNT));
    let model = read("building.ifc", ifc.clone());
    let (file, ms, most, _) = measured(3, || kept(&model));
    let file = Arc::new(file);
    println!("20 000 elements, {:.0} MB as IFC, {} triangles; as IFCX {:.0} MB", ifc.len() as f64 / 1e6, model.triangle_count(), file.len() as f64 / 1e6);
    println!("writing it: {ms:.0} ms, {most:.0} MB held at most");
    let (again, ms, most, left) = measured(3, || read("building.ifcx", file.clone()));
    println!("opening it: {ms:.0} ms, {most:.0} MB held at most, {left:.0} MB after");
    same(&model, &again, COUNT);
    println!("every element with its triangles, its place and its 24 properties is there");
}
