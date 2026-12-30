//! How long the clash tests of a large project take, measured on request on a project made here:
//! `cargo test -p open-3d-viewer --lib how_long_the_clash_tests -- --ignored --nocapture`.

use crate::app::kinds::validator::state::KeptRun;
use crate::collab::rules::{ClashKind, ClashRule, Selector, SelectorExt};
use crate::model::{Layer, Model};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use suite_validator::panel::*;

/// The classes of the elements, one after the other.
const CLASSES: [&str; 6] = ["IfcWall", "IfcSlab", "IfcBeam", "IfcPipeSegment", "IfcDuctSegment", "IfcCableCarrierSegment"];

/// A box.
fn block(layer: &mut Layer, id: u64, lo: [f32; 3], hi: [f32; 3]) {
    let (first, base) = (layer.indices.len() as u32, (layer.positions.len() / 3) as u32);
    for i in 0..8 {
        layer.positions.extend([0, 1, 2].map(|axis| if i >> axis & 1 == 0 { lo[axis] } else { hi[axis] }));
        layer.normals.extend([0.0, 0.0, 1.0]);
    }
    for quad in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
        layer.indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]].map(|i: u32| base + i));
    }
    layer.elements.push((id, first, 36));
}

/// A round bar of `sides` faces along x, as pipes and ducts are.
fn pipe(layer: &mut Layer, id: u64, at: [f32; 3], length: f32, radius: f32, sides: u32) {
    let (first, base) = (layer.indices.len() as u32, (layer.positions.len() / 3) as u32);
    for end in [0.0, length] {
        for k in 0..sides {
            let turn = k as f32 / sides as f32 * std::f32::consts::TAU;
            layer.positions.extend([at[0] + end, at[1] + radius * turn.cos(), at[2] + radius * turn.sin()]);
            layer.normals.extend([0.0, turn.cos(), turn.sin()]);
        }
    }
    for k in 0..sides {
        let next = (k + 1) % sides;
        layer.indices.extend([k, next, sides + next, k, sides + next, sides + k].map(|i| base + i));
    }
    for k in 1..sides - 1 {
        layer.indices.extend([0, k + 1, k, sides, sides + k, sides + k + 1].map(|i| base + i));
    }
    layer.elements.push((id, first, layer.indices.len() as u32 - first));
}

/// `count` elements in six models over a site of `extent` metres and ten storeys: walls, floors and
/// beams as boxes, pipes, ducts and trays as round bars; each with its properties. `moved`: the
/// elements that lie 0.3 m further.
fn project(count: usize, extent: f32, moved: Range<usize>) -> (Model, Vec<(String, Range<usize>)>) {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut layers: Vec<Layer> = CLASSES.iter().map(|class| Layer { name: class.to_string(), ..Layer::default() }).collect();
    for k in 0..count {
        let id = k as u64 + 1;
        let shift = if moved.contains(&k) { 0.3 } else { 0.0 };
        let at = [next() * extent + shift, next() * extent, (next() * 10.0).floor() * 3.0 + next() * 2.0];
        let kind = k % 6;
        let long = 0.5 + next() * 4.0;
        match kind {
            0 => block(&mut layers[0], id, at, [at[0] + long, at[1] + 0.2, at[2] + 2.8]),
            1 => block(&mut layers[1], id, at, [at[0] + long, at[1] + long, at[2] + 0.2]),
            2 => block(&mut layers[2], id, at, [at[0] + long, at[1] + 0.2, at[2] + 0.4]),
            _ => pipe(&mut layers[kind], id, at, long, 0.05 + next() * 0.2, 24),
        }
        layers[kind].props.push((id, String::new()));
    }
    for (kind, layer) in layers.iter_mut().enumerate() {
        for (id, props) in &mut layer.props {
            *props = format!("{{\"GlobalId\":\"g{id:021}\",\"IfcType\":\"{}\",\"Name\":\"Element {id}\",\"Pset_Common.Reference\":\"T{}\",\"Pset_Common.IsExternal\":\"false\",\"Pset_Common.FireRating\":\"60\",\"Storey\":\"{:02}\",\"Material\":\"M{}\",\"Volume\":\"0.42\"}}", CLASSES[kind], *id % 40, *id % 10, *id % 7);
        }
    }
    let model = Model::new(PathBuf::from("project.ifc"), "IFC", layers);
    // (a large layer goes in parts, each of its name)
    let models = CLASSES.map(|class| {
        let places: Vec<usize> = model.layers.iter().enumerate().filter(|(_, layer)| layer.name.starts_with(class)).map(|(k, _)| k).collect();
        (format!("{class}.ifc"), places[0]..places[places.len() - 1] + 1)
    });
    (model, models.to_vec())
}

/// A test of each pair of trades, as a matrix of disciplines asks.
fn matrix() -> Vec<ClashRule> {
    let pairs = [(0, 3), (0, 4), (0, 5), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4), (3, 5), (4, 5)];
    pairs.into_iter().map(|(a, b)| ClashRule { name: format!("{a} x {b}"), a: Selector::classes(&[CLASSES[a]]), b: Selector::classes(&[CLASSES[b]]), ..ClashRule::default() }).collect()
}

/// Per project: its elements made ready, the tests the first time, the same tests again, and the
/// tests after a hundred elements moved.
#[test]
#[ignore = "a measurement; run it by name"]
fn how_long_the_clash_tests_of_a_large_project_take() {
    for (count, extent) in [(20_000, 150.0), (100_000, 330.0)] {
        let (model, models) = project(count, extent, 0..0);
        println!("{count} elements, {} triangles (times in ms)", model.triangle_count());
        let (changed, _) = project(count, extent, count / 2..count / 2 + 100);
        let all = vec![ClashRule { name: "all".into(), ..ClashRule::default() }];
        let near = vec![ClashRule { name: "near".into(), kind: ClashKind::Clearance, clearance_mm: 50.0, ..ClashRule::default() }];
        for (what, rules) in [("one test", all), ("one clearance test", near), ("ten tests of a matrix", matrix())] {
            let kept = KeptRun::default();
            let run = |model: &Model, rules: &[ClashRule]| {
                let start = Instant::now();
                let found = run_clashes_kept(model, &models, rules, &AtomicBool::new(false), 200_000, &kept).len();
                (start.elapsed().as_secs_f64() * 1e3, found)
            };
            let ready = run(&model, &[]).0;
            let (first, found) = run(&model, &rules);
            let (again, same) = run(&model, &rules);
            let ready_again = run(&changed, &[]).0;
            let (after, now) = run(&changed, &rules);
            assert_eq!(found, same);
            // the changed project from nothing finds the same number
            assert_eq!(now, run_clashes_kept(&changed, &models, &rules, &AtomicBool::new(false), 200_000, &KeptRun::default()).len());
            println!("  {what}: made ready {ready:.0} ms, first run {first:.0} ms ({found} clashes), again {again:.0} ms, a hundred moved: made ready {ready_again:.0} ms, run {after:.0} ms ({now} clashes)");
        }
    }
}

/// What the window itself waits for when a run is done: its clashes taken into the list, with
/// what an earlier run said of them.
#[test]
#[ignore = "a measurement; run it by name"]
fn how_long_the_window_takes_the_clashes_of_a_run() {
    use crate::app::ext::*;
    let mut app = crate::app::App::default();
    let (model, _) = project(100_000, 330.0, 0..0);
    app.set_model(std::sync::Arc::new(model));
    let run = |app: &mut crate::app::App| {
        let start = Instant::now();
        let said = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        (start.elapsed().as_secs_f64() * 1e3, said["clashes"].clone())
    };
    for what in ["the first run", "the same run again"] {
        let (ms, clashes) = run(&mut app);
        println!("{what}, with its list: {ms:.0} ms ({clashes} clashes)");
    }
    // every element renamed and modelled anew: what was said of a clash is found by name and place
    let (mut model, _) = project(100_000, 330.0, 0..0);
    for props in model.props.values_mut() {
        *props = props.replace("\"GlobalId\":\"g", "\"GlobalId\":\"h");
    }
    app.set_model(std::sync::Arc::new(model));
    let (ms, clashes) = run(&mut app);
    println!("a run on elements modelled anew, with its list: {ms:.0} ms ({clashes} clashes)");
}

/// The same on a file: `O3V_CLASH_FILE` names it (skipped without it). The run is the one the
/// window starts, with the tests a new project has.
#[test]
#[ignore = "reads a file"]
fn how_long_the_clash_run_of_a_file_takes() {
    use crate::app::ext::*;
    let Some(file) = std::env::var_os("O3V_CLASH_FILE").map(PathBuf::from) else { return };
    let start = Instant::now();
    let model = crate::loaders::load(&file).unwrap();
    println!("read in {:.1} s: {} layers, {} triangles", start.elapsed().as_secs_f64(), model.layers.len(), model.triangle_count());
    let mut app = crate::app::App::default();
    app.set_model(std::sync::Arc::new(model));
    for what in ["the first run", "the same run again"] {
        let start = Instant::now();
        let said = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        println!("{what}: {:.1} s, {} clashes", start.elapsed().as_secs_f64(), said["clashes"]);
    }
}
