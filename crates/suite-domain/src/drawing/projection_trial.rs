//! A first trial of a floor plan in the shared definitions (`docs/architecture/drawings-in-ifcx.md`):
//! its lines as IFCCAD keeps them, in millimetres, and beside each line the view it is in, what
//! it is to that view and every element it comes from, as `openaec::projection` has it. The app
//! writes its views as `o3v::view::plan` still; this holds what the change needs of the model.

use super::projection::{plan_at, scene, Shown};
use crate::export::ifcx::element_paths;
use crate::model::{Layer, Model};
use bim_library::uuid;
use bim_projection::sources::{plan_sources, Role};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

const VIEW: &str = "26d1afd9-e640-53e8-8b83-78dc70fe0a96";
const LAYOUT: &str = "a5be95ed-311b-57ba-b4f7-e5df9677ebc5";
const WALL: u64 = 1;
const COLUMN: u64 = 2;
/// The cut and how deep the plan looks (metres).
const CUT: f32 = 1.2;
const DEPTH: f32 = 1.3;

/// The boxes of an element on a layer of its own.
fn element(id: u64, name: &str, boxes: &[([f32; 3], [f32; 3])]) -> Layer {
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for (lo, hi) in boxes {
        let base = (positions.len() / 3) as u32;
        for k in 0..8 {
            positions.extend([[lo, hi][k & 1][0], [lo, hi][k >> 1 & 1][1], [lo, hi][k >> 2][2]]);
        }
        let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [1, 3, 7, 5], [3, 2, 6, 7], [2, 0, 4, 6]];
        indices.extend(sides.iter().flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d]).map(|v: u32| base + v));
    }
    let count = indices.len() as u32;
    Layer { name: name.into(), positions, indices, elements: vec![(id, 0, count)], ..Layer::default() }
}

/// A wall, high over its first 200 mm and low over the rest up to `end`, and a column against
/// the high part: the example of the shared schema.
fn building(end: f32) -> Model {
    let wall = element(WALL, "Wall", &[([0.0, 0.0, 0.0], [0.2, 0.2, 3.0]), ([0.2, 0.0, 0.0], [end, 0.2, 1.0])]);
    let column = element(COLUMN, "Column", &[([0.0, -0.2, 0.0], [0.2, 0.0, 3.0])]);
    Model::new(PathBuf::from("trial.obj"), "OBJ", vec![wall, column])
}

/// The plan of `model` as nodes. What `before` holds and no projection made (a line drawn by
/// hand) stays, with its place in the order.
fn drawn(model: &Model, before: &[Value]) -> Vec<Value> {
    let paths = element_paths(model);
    let path = |id: u64| paths.iter().find(|((_, e), _)| *e == id).map(|(_, p)| p.clone());
    let cut = plan_at(model, Shown::all(), CUT - DEPTH, CUT);
    let mut children = Map::new();
    let mut nodes = vec![json!({"path": VIEW, "attributes": {"openaec::projection::view": {
        "source": uuid("trial.ifcx/project"), "kind": "downwardPlan", "direction": "negativeZ",
        "cutOffsetM": CUT, "depthM": DEPTH, "output": "cut-and-projected"}}})];
    let mm = |p: [f32; 2]| p.map(|v| (f64::from(v) * 1e6).round() / 1e3);
    for (i, line) in plan_sources(&scene(model), Shown::all(), CUT - DEPTH, CUT, &cut).iter().enumerate() {
        let at = uuid(&format!("{VIEW}/line/{i}"));
        let mut attributes = json!({"ifccad::geom::lineSegment": {"start": mm(line.line[0]), "end": mm(line.line[1])}});
        // of an element without a path nothing is said, and then not of the others either
        let elements: Option<Vec<String>> = line.elements.iter().map(|id| path(*id)).collect();
        if let Some(elements) = elements.filter(|e| !e.is_empty()) {
            let role = if line.role == Role::Cut { "Cut" } else { "Projected" };
            attributes["openaec::projection::source"] = json!({"view": VIEW, "role": role, "elements": elements});
        }
        children.insert(uuid(&format!("{at}/key")), at.clone().into());
        nodes.push(json!({"path": at, "attributes": attributes}));
    }
    let by_hand: Vec<&Value> = before.iter().filter(|n| n["attributes"].get("ifccad::geom::lineSegment").is_some() && n["attributes"].get("openaec::projection::source").is_none()).collect();
    if let Some(layout) = before.iter().find(|n| n["path"] == LAYOUT) {
        children.extend(layout["children"].as_object().unwrap().iter().filter(|(_, to)| by_hand.iter().any(|n| n["path"] == **to)).map(|(k, v)| (k.clone(), v.clone())));
    }
    nodes.extend(by_hand.into_iter().cloned());
    let order: Vec<&String> = children.keys().collect();
    nodes.push(json!({"path": LAYOUT, "attributes": {"ifccad::layout": {"kind": "Model", "tabIndex": 0}, "ifccad::drawOrder": order}, "children": children}));
    nodes
}

/// The lines that name `element`, from the file alone.
fn lines_of<'a>(nodes: &'a [Value], element: &str) -> Vec<&'a Value> {
    nodes.iter().filter(|n| n["attributes"]["openaec::projection::source"]["elements"].as_array().is_some_and(|e| e.iter().any(|p| p == element))).collect()
}

/// How long the lines on y = 0 are that have this role and come from just `elements`.
fn on_the_joint(nodes: &[Value], role: &str, elements: &[&str]) -> f64 {
    let of = |n: &&Value| {
        let source = &n["attributes"]["openaec::projection::source"];
        source["role"] == role && source["elements"].as_array().is_some_and(|e| e.len() == elements.len() && elements.iter().all(|p| e.iter().any(|q| q == p)))
    };
    let line = |n: &Value, end: &str, k: usize| n["attributes"]["ifccad::geom::lineSegment"][end][k].as_f64().unwrap();
    nodes.iter().filter(of).filter(|n| line(n, "start", 1).abs() < 1.0 && line(n, "end", 1).abs() < 1.0).map(|n| (line(n, "end", 0) - line(n, "start", 0)).abs()).sum()
}

/// Written as a file is, and read again.
fn reopened(nodes: Vec<Value>) -> Vec<Value> {
    serde_json::from_str(&serde_json::to_string(&nodes).unwrap()).unwrap()
}

#[test]
fn a_line_says_the_view_it_is_in_and_every_element_it_comes_from() {
    let model = building(1.8);
    let paths = element_paths(&model);
    let (wall, column) = (paths[&(0, WALL)].as_str(), paths[&(1, COLUMN)].as_str());
    let file = reopened(drawn(&model, &[]));
    // the cut line of the first 200 mm is of both, what is seen of the low wall of the wall alone
    assert!((on_the_joint(&file, "Cut", &[wall, column]) - 200.0).abs() < 3.0);
    assert!((on_the_joint(&file, "Projected", &[wall]) - 1600.0).abs() < 25.0);
    assert_eq!(on_the_joint(&file, "Projected", &[column]), 0.0);
    // from the wall its lines are found back, of both kinds; from the column the cut ones alone
    let roles = |of: &str| lines_of(&file, of).iter().map(|n| n["attributes"]["openaec::projection::source"]["role"].as_str().unwrap().to_string()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(roles(wall).into_iter().collect::<Vec<_>>(), ["Cut", "Projected"]);
    assert!(roles(column).contains("Cut"));
    // every line leads to the view, and the order names every key once
    let view = file.iter().find(|n| n["path"] == VIEW).unwrap();
    assert!((view["attributes"]["openaec::projection::view"]["cutOffsetM"].as_f64().unwrap() - 1.2).abs() < 1e-6, "the view in metres, the lines in millimetres");
    assert!(lines_of(&file, wall).iter().all(|n| n["attributes"]["openaec::projection::source"]["view"] == VIEW));
    let layout = file.iter().find(|n| n["path"] == LAYOUT).unwrap();
    assert_eq!(layout["attributes"]["ifccad::drawOrder"].as_array().unwrap().len(), layout["children"].as_object().unwrap().len());
}

#[test]
fn a_line_drawn_by_hand_stays_when_the_plan_is_made_again() {
    let mut file = drawn(&building(1.8), &[]);
    let hand = json!({"path": "hand", "attributes": {"ifccad::geom::lineSegment": {"start": [0.0, 500.0], "end": [900.0, 500.0]}}});
    file.push(hand.clone());
    let layout = file.iter_mut().find(|n| n["path"] == LAYOUT).unwrap();
    layout["children"]["hand-key"] = "hand".into();
    layout["attributes"]["ifccad::drawOrder"].as_array_mut().unwrap().push("hand-key".into());
    let model = building(2.8);
    let paths = element_paths(&model);
    let again = reopened(drawn(&model, &reopened(file)));
    assert_eq!(again.iter().filter(|n| n["path"] == "hand").collect::<Vec<_>>(), [&hand]);
    let layout = again.iter().find(|n| n["path"] == LAYOUT).unwrap();
    assert_eq!(layout["children"]["hand-key"], "hand");
    assert!(layout["attributes"]["ifccad::drawOrder"].as_array().unwrap().iter().any(|k| k == "hand-key"));
    assert!((on_the_joint(&again, "Projected", &[paths[&(0, WALL)].as_str()]) - 2600.0).abs() < 35.0, "the wall is longer, and so is its line");
}
