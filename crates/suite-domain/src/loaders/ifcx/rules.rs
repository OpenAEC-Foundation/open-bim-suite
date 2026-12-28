//! The rules of IFCX, each with a small file of its own: how its nodes compose, what its shapes
//! mean, and what a file with a fault does.

use super::*;
use crate::model::{Layer, Model};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::fmt::Write;

/// A triangle of half a square metre from the origin.
const TRIANGLE: &str = r#""usd::usdgeom::mesh":{"points":[[0,0,0],[1,0,0],[0,1,0]],"faceVertexIndices":[0,1,2]}"#;

fn file(imports: &str, nodes: &str) -> String {
    format!(r#"{{"header":{{"ifcxVersion":"ifcx_alpha"}},"imports":[{imports}],"schemas":{{}},"data":[{nodes}]}}"#)
}

fn bytes(name: &str, text: &str) -> Source {
    Source::Bytes { name: name.into(), data: Arc::new(text.as_bytes().to_vec()) }
}

/// The model of the files with these nodes, the later over the earlier.
fn stack(layers: &[&str]) -> Result<Model, String> {
    let sources: Vec<Source> = layers.iter().enumerate().map(|(k, nodes)| bytes(&format!("layer {k}.ifcx"), &file("", nodes))).collect();
    crate::loaders::load_stack(&sources, &Progress::default())
}

fn open(nodes: &str) -> Model {
    // (written with the letter T where the triangle stands)
    stack(&[&nodes.replace("\"T\"", TRIANGLE)]).expect("it opens")
}

/// What the model says of how it was read.
fn faults(model: &Model) -> Vec<&str> {
    model.project.info.iter().filter(|(key, _)| key == ROW).map(|(_, said)| said.as_str()).collect()
}

/// A property of the element with this name.
fn prop(model: &Model, name: &str, key: &str) -> Option<String> {
    let said = |id: u64, key: &str| model.element_props(id).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
    let id = model.props.keys().copied().find(|id| said(*id, "Name").as_deref() == Some(name)).unwrap_or_else(|| panic!("no element {name}"));
    said(id, key)
}

fn layer<'a>(model: &'a Model, name: &str) -> &'a Layer {
    model.layers.iter().find(|l| l.name == name).unwrap_or_else(|| panic!("no layer {name}"))
}

/// The low corner of the drawn part of a layer.
fn corner(layer: &Layer) -> [f32; 3] {
    layer.positions.as_chunks::<3>().0.iter().fold([f32::MAX; 3], |low, p| std::array::from_fn(|k| low[k].min(p[k])))
}

fn points(layer: &Layer) -> Vec<[f32; 3]> {
    layer.positions.as_chunks::<3>().0.to_vec()
}

fn area(layer: &Layer) -> f32 {
    let all = points(layer);
    let at = |i: u32| glam::Vec3::from_array(all[i as usize]);
    layer.indices.as_chunks::<3>().0.iter().map(|&[a, b, c]| (at(b) - at(a)).cross(at(c) - at(a)).length() / 2.0).sum()
}

// ------------------------------------------------------------------------------------------------
// composition
// ------------------------------------------------------------------------------------------------

#[test]
fn of_what_a_node_inherits_the_later_in_the_file_wins_and_its_own_over_both() {
    // (`z` stands before `a`, so the order is that of the file, not of the names)
    let model = open(r#"
        {"path":"w","inherits":{"z":"first","a":"second"},"attributes":{"bsi::ifc::class":"IfcWall","bsi::ifc::prop::Own":"wall"}},
        {"path":"first","attributes":{"bsi::ifc::prop::Both":"first","bsi::ifc::prop::One":"first","bsi::ifc::prop::Own":"first","T"}},
        {"path":"second","attributes":{"bsi::ifc::prop::Both":"second","bsi::ifc::prop::Own":"second"}}"#);
    let said = ["Both", "One", "Own"].map(|key| prop(&model, "w", key).unwrap());
    assert_eq!(said, ["second", "first", "wall"]);
    assert!(faults(&model).is_empty(), "{:?}", faults(&model));
}

#[test]
fn an_inheritance_replaced_by_a_later_layer_keeps_its_place() {
    let base = r#"{"path":"w","inherits":{"z":"first","a":"second"},"attributes":{"bsi::ifc::class":"IfcWall"}},
        {"path":"first","attributes":{"bsi::ifc::prop::Both":"first"}}, {"path":"third","attributes":{"bsi::ifc::prop::Both":"third"}},
        {"path":"second","attributes":{"bsi::ifc::prop::Both":"second","T"}}"#.replace("\"T\"", TRIANGLE);
    let model = stack(&[&base, r#"{"path":"w","inherits":{"z":"third"}}"#]).unwrap();
    assert_eq!(prop(&model, "w", "Both").as_deref(), Some("second"));
}

#[test]
fn null_takes_a_child_an_inheritance_and_an_attribute_away() {
    let base = r#"
        {"path":"h","children":{"A":"a","B":"b"},"attributes":{"bsi::ifc::class":"IfcBuilding"}},
        {"path":"a","inherits":{"kind":"k"},"attributes":{"bsi::ifc::class":"IfcWall","bsi::ifc::prop::Gone":"yes","bsi::ifc::prop::Stays":"yes","T"}},
        {"path":"b","attributes":{"bsi::ifc::class":"IfcSlab","T"}},
        {"path":"k","attributes":{"bsi::ifc::prop::Inherited":"yes"}}"#.replace("\"T\"", TRIANGLE);
    let whole = stack(&[&base]).unwrap();
    assert_eq!((whole.layers.len(), prop(&whole, "A", "Inherited").as_deref()), (2, Some("yes")));
    let over = r#"{"path":"h","children":{"B":null}}, {"path":"a","inherits":{"kind":null},"attributes":{"bsi::ifc::prop::Gone":null}}"#;
    let model = stack(&[&base, over]).unwrap();
    // the slab is left out, not drawn as a root of its own; neither is what was inherited
    assert_eq!(model.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["IfcWall"]);
    assert_eq!(["Gone", "Stays", "Inherited"].map(|key| prop(&model, "A", key)), [None, Some("yes".into()), None]);
    // a third layer brings one back
    let model = stack(&[&base, over, r#"{"path":"h","children":{"B":"b"}}"#]).unwrap();
    assert_eq!(model.layers.len(), 2);
}

#[test]
fn inheritance_goes_on_through_a_chain_and_a_path_reaches_into_what_is_inherited() {
    // a window of a type of a make: the pane of its frame is moved in one window only
    let model = open(r#"
        {"path":"h","children":{"W1":"w1","W2":"w2"},"attributes":{"bsi::ifc::class":"IfcBuilding"}},
        {"path":"w1","inherits":{"type":"type"}}, {"path":"w2","inherits":{"type":"type"}},
        {"path":"type","inherits":{"make":"make"},"attributes":{"bsi::ifc::class":"IfcWindowType","bsi::ifc::prop::TypeName":"W 900"}},
        {"path":"make","children":{"Frame":"frame"},"attributes":{"bsi::ifc::prop::Maker":"ours"}},
        {"path":"frame","children":{"Pane":"pane"}},
        {"path":"pane","attributes":{"T"}},
        {"path":"w1/Frame/Pane","attributes":{"usd::xformop":{"transform":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[5,0,0,1]]}}}"#);
    let windows = layer(&model, "IfcWindow");
    assert_eq!(windows.elements.len(), 2, "each window is an element of the class its type is for");
    let mut low: Vec<f32> = points(windows).chunks(3).map(|t| t.iter().map(|p| p[0]).fold(f32::MAX, f32::min)).collect();
    low.sort_by(f32::total_cmp);
    assert_eq!(low, [0.0, 5.0], "only the pane of the first moved");
    for name in ["W1", "W2"] {
        assert_eq!(["Maker", "Type"].map(|key| prop(&model, name, key)), [Some("ours".to_string()), Some("W 900".to_string())]);
    }
    assert!(faults(&model).is_empty(), "{:?}", faults(&model));
}

#[test]
fn placements_go_down_the_tree_and_every_root_is_drawn() {
    // turned a quarter in a storey 3 m up; and a second root without either
    let model = open(r#"
        {"path":"s","children":{"W":"w"},"attributes":{"bsi::ifc::class":"IfcBuildingStorey","usd::xformop":{"transform":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,3,1]]}}},
        {"path":"w","attributes":{"bsi::ifc::class":"IfcWall","usd::xformop":{"transform":[0,1,0,0, -1,0,0,0, 0,0,1,0, 10,0,0,1]},"T"}},
        {"path":"alone","attributes":{"bsi::ifc::class":"IfcSlab","T"}}"#);
    // (1,0,0) goes to (10,1,3), (0,1,0) to (9,0,3)
    assert_eq!(points(layer(&model, "IfcWall")), [[10.0, 0.0, 3.0], [10.0, 1.0, 3.0], [9.0, 0.0, 3.0]]);
    assert_eq!(corner(layer(&model, "IfcSlab")), [0.0; 3]);
    assert_eq!(model.project.levels, [("s".to_string(), 3.0)]);
}

#[test]
fn a_placement_that_is_none_is_said_and_one_the_other_way_round_is_read_so() {
    let model = open(r#"
        {"path":"a","attributes":{"bsi::ifc::class":"IfcWall","usd::xformop":{"transform":[[1,0,0],[0,1,0],[0,0,1]]},"T"}},
        {"path":"b","attributes":{"bsi::ifc::class":"IfcSlab","usd::xformop":{"transform":[[1,0,0,7],[0,1,0,0],[0,0,1,2],[0,0,0,1]]},"T"}}"#);
    assert_eq!(corner(layer(&model, "IfcWall")), [0.0; 3]);
    assert_eq!(corner(layer(&model, "IfcSlab")), [7.0, 0.0, 2.0]);
    assert_eq!(faults(&model), ["A placement is no 4 x 4 matrix and was left out: a", "A placement has its translation in the last column; it was read that way round: b"]);
}

#[test]
fn what_is_invisible_goes_with_all_under_it_until_a_layer_shows_it() {
    let base = r#"
        {"path":"h","children":{"A":"a","B":"b"},"attributes":{"bsi::ifc::class":"IfcBuilding"}},
        {"path":"a","children":{"Body":"body"},"attributes":{"bsi::ifc::class":"IfcWall","usd::usdgeom::visibility":{"visibility":"invisible"}}},
        {"path":"b","children":{"Body":"body"},"attributes":{"bsi::ifc::class":"IfcSlab"}},
        {"path":"body","attributes":{"T"}}"#.replace("\"T\"", TRIANGLE);
    assert_eq!(stack(&[&base]).unwrap().layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["IfcSlab"]);
    let shown = stack(&[&base, r#"{"path":"a","attributes":{"usd::usdgeom::visibility":{"visibility":"inherited"}}}"#]).unwrap();
    assert_eq!(shown.layers.len(), 2);
}

#[test]
fn a_material_colours_what_is_under_it_and_the_nearest_colour_counts() {
    let model = open(r#"
        {"path":"h","children":{"A":"a","B":"b","C":"c"},"attributes":{"bsi::ifc::class":"IfcBuilding"}},
        {"path":"a","children":{"Body":"body"},"inherits":{"material":"brick"},"attributes":{"bsi::ifc::class":"IfcWall"}},
        {"path":"b","children":{"Body":"painted"},"inherits":{"material":"brick"},"attributes":{"bsi::ifc::class":"IfcSlab"}},
        {"path":"c","children":{"Body":"bare"},"attributes":{"bsi::ifc::class":"IfcDoor"}},
        {"path":"body","attributes":{"T"}},
        {"path":"painted","attributes":{"bsi::ifc::presentation::diffuseColor":[0,1,0],"bsi::ifc::presentation::opacity":0.5,"T"}},
        {"path":"bare","inherits":{"material":"oak"},"attributes":{"T"}},
        {"path":"brick","attributes":{"bsi::ifc::presentation::diffuseColor":[1,0,0],"bsi::ifc::material":{"code":"B1"},"bsi::ifc::prop::Name":"Brick"}},
        {"path":"oak","attributes":{"bsi::ifc::presentation::diffuseColor":[0,0,1],"bsi::ifc::material":{"code":"Oak"}}}"#);
    assert_eq!(layer(&model, "IfcWall").color, [1.0, 0.0, 0.0]);
    assert_eq!(layer(&model, "IfcSlab").colors.as_ref().unwrap()[0], [0, 255, 0, 128]);
    assert_eq!(layer(&model, "IfcDoor").color, [0.0, 0.0, 1.0]);
    // the material is what an element is made of, by its own node or by its shape's; its name is
    // not the name of the element
    assert_eq!(prop(&model, "A", "Material").as_deref(), Some("B1"));
    assert_eq!(prop(&model, "C", "Material").as_deref(), Some("Oak"));
    let facts = model.project.facts.as_ref().unwrap();
    let id = model.props.keys().copied().find(|id| model.element_props(*id).contains(&("Name".into(), "A".into()))).unwrap();
    assert_eq!(facts.property(id as u32, "Material").as_deref(), Some("Brick"));
}

// ------------------------------------------------------------------------------------------------
// shapes
// ------------------------------------------------------------------------------------------------

fn mesh(rest: &str) -> Model {
    stack(&[&format!(r#"{{"path":"w","attributes":{{"bsi::ifc::class":"IfcWall","usd::usdgeom::mesh":{{{rest}}}}}}}"#)]).expect("it opens")
}

/// An L of 3 square metres, six corners round, the inner one last but two.
const ELL: &str = "[0,0,0],[2,0,0],[2,1,0],[1,1,0],[1,2,0],[0,2,0]";

#[test]
fn a_face_of_many_corners_is_filled_as_it_is_and_faces_up_or_down_as_written() {
    // from each corner on, so none happens to be a good one to fan from
    for from in 0..6 {
        let round: Vec<String> = (0..6).map(|k| ((k + from) % 6).to_string()).collect();
        let model = mesh(&format!(r#""points":[{ELL}],"faceVertexCounts":[6],"faceVertexIndices":[{}]"#, round.join(",")));
        let wall = layer(&model, "IfcWall");
        assert!((area(wall) - 3.0).abs() < 1e-5, "from corner {from}: {}", area(wall));
        assert!(wall.normals.as_chunks::<3>().0.iter().all(|n| n[2] > 0.99));
    }
    let model = mesh(&format!(r#""points":[{ELL}],"faceVertexCounts":[6],"faceVertexIndices":[0,1,2,3,4,5],"orientation":"leftHanded""#));
    let wall = layer(&model, "IfcWall");
    assert!(wall.normals.as_chunks::<3>().0.iter().all(|n| n[2] < -0.99) && (area(wall) - 3.0).abs() < 1e-5);
}

#[test]
fn a_face_named_as_a_hole_is_not_drawn() {
    let model = mesh(r#""points":[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]],"faceVertexCounts":[4,4],"faceVertexIndices":[0,1,2,3,4,5,6,7],"holeIndices":[0]"#);
    let wall = layer(&model, "IfcWall");
    assert_eq!((wall.triangle_count(), corner(wall)[2]), (2, 1.0));
    assert!(faults(&model).is_empty(), "{:?}", faults(&model));
}

#[test]
fn normals_of_the_points_or_of_the_corners_are_taken_and_turned_with_the_shape() {
    let of = |normals: &str, corners: &str| {
        let model = stack(&[&format!(r#"{{"path":"w","attributes":{{"bsi::ifc::class":"IfcWall","usd::xformop":{{"transform":[[0,1,0,0],[-1,0,0,0],[0,0,1,0],[0,0,0,1]]}},
            "usd::usdgeom::mesh":{{"points":[[0,0,0],[1,0,0],[1,1,0],[0,1,0]],"faceVertexIndices":[{corners}],"normals":[{normals}]}}}}}}"#)]).unwrap();
        let first: [f32; 3] = layer(&model, "IfcWall").normals[..3].try_into().unwrap();
        (first.map(f32::round), faults(&model).len())
    };
    // x of the shape is y of the world
    assert_eq!(of("[1,0,0],[0,0,1],[0,0,1],[0,0,1]", "0,1,2"), ([0.0, 1.0, 0.0], 0), "one a point");
    assert_eq!(of("[1,0,0],[1,0,0],[1,0,0],[0,0,1],[0,0,1],[0,0,1]", "0,1,2,0,2,3"), ([0.0, 1.0, 0.0], 0), "one a corner");
    assert_eq!(of("[1,0,0]", "0,1,2"), ([0.0, 0.0, 1.0], 1), "one for nothing: the face's own, and it is said");
}

#[test]
fn faces_that_name_no_point_are_left_out_and_said() {
    let model = mesh(r#""points":[[0,0,0],[1,0,0],[0,1,0]],"faceVertexIndices":[0,1,2, 0,1,3, 0,1,-1, 0,1,9007199254740993, 2,1,"x", 0,1e300,2, 0,1.5,2]"#);
    assert_eq!(layer(&model, "IfcWall").triangle_count(), 1);
    assert_eq!(faults(&model), ["A value of the wrong kind was passed over: usd::usdgeom::mesh, faceVertexIndices", "Faces name a point that is not there and were left out (6 x): w"]);
    // counts that promise more corners than there are, or none, or fewer than none
    for counts in ["3,3", "3,-3", "3,18446744073709551615", "3,1e18"] {
        let model = mesh(&format!(r#""points":[[0,0,0],[1,0,0],[0,1,0]],"faceVertexIndices":[0,1,2],"faceVertexCounts":[{counts}]"#));
        assert_eq!((layer(&model, "IfcWall").triangle_count(), faults(&model)), (1, vec!["The corners of the faces do not add up: w"]), "{counts}");
    }
}

#[test]
fn a_point_that_is_none_keeps_its_place() {
    let model = mesh(r#""points":[[0,0,0],"none",[1,0,0],[0,1,0]],"faceVertexIndices":[0,2,3, 0,1,2]"#);
    let wall = layer(&model, "IfcWall");
    assert_eq!((wall.triangle_count(), area(wall)), (1, 0.5));
}

#[test]
fn curves_are_lines_and_clouds_are_points() {
    let scan = STANDARD.encode("VERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\nCOUNT 1 1 1\nWIDTH 2\nHEIGHT 1\nPOINTS 2\nDATA ascii\n1 2 3\n4 5 6\n");
    let model = open(&r#"
        {"path":"h","children":{"Axis":"axis","Scan":"scan"},"attributes":{"usd::xformop":{"transform":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,10,1]]}}},
        {"path":"axis","attributes":{"bsi::ifc::class":"IfcAlignment","usd::usdgeom::basiscurves":{"points":[[0,0,0],[1,0,0],[2,1,0],[5,5,0],[6,5,0]],"curveVertexCounts":[3,2]}}},
        {"path":"scan","attributes":{"pcd::base64":"SCAN"}}"#.replace("SCAN", &scan));
    let axis = layer(&model, "IfcAlignment");
    assert_eq!((axis.lines.len(), axis.line_elements.len()), (6, 1), "two lines of the first curve, one of the second");
    assert!(points(axis).iter().all(|p| p[2] == 10.0));
    let cloud = model.layers.iter().find(|l| l.points).expect("a point cloud");
    assert_eq!(points(cloud), [[1.0, 2.0, 13.0], [4.0, 5.0, 16.0]]);
    assert!(faults(&model).is_empty(), "{:?}", faults(&model));
    // one curve where no counts are given; and a scan that is none is said
    let model = open(r#"{"path":"a","attributes":{"usd::usdgeom::basiscurves":{"points":[[0,0,0],[1,0,0],[2,1,0]]},"pcd::base64":"AAAA"}}"#);
    assert_eq!(model.layers.iter().map(|l| l.lines.len()).sum::<usize>(), 4);
    assert!(faults(&model)[0].starts_with("A point cloud could not be read: a: "), "{:?}", faults(&model));
}

// ------------------------------------------------------------------------------------------------
// files of others: other versions, imports, faults
// ------------------------------------------------------------------------------------------------

#[test]
fn a_value_of_the_wrong_kind_costs_that_value() {
    let model = open(r#"
        7, "node", null, {"path":5}, {"path":""},
        {"path":"a","children":["x"],"inherits":"k","attributes":{"bsi::ifc::class":"IfcWall","bsi::ifc::prop::Stays":3,"T"}},
        {"path":"b","children":{"x":4,"Body":"body"},"inherits":null,"attributes":{"bsi::ifc::class":{"code":"IfcSlab"},"usd::xformop":7,"bsi::ifc::presentation::diffuseColor":"red","usd::usdgeom::mesh":[1,2]}},
        {"path":"body","children":null,"attributes":{"T"}},
        {"path":"c","attributes":[]}"#);
    assert_eq!(model.layers.iter().map(|l| (l.name.as_str(), l.triangle_count())).collect::<Vec<_>>(), [("IfcSlab", 1), ("IfcWall", 1)]);
    assert_eq!(prop(&model, "a", "Stays").as_deref(), Some("3"));
    let said = faults(&model).join("\n");
    assert!(said.contains("A value of the wrong kind was passed over (8 x): data, children, inherits"), "{said}");
    assert!(said.contains("A node without a path was passed over (2 x)"), "{said}");
}

#[test]
fn what_is_not_in_the_file_and_what_goes_round_is_said() {
    let model = open(r#"
        {"path":"h","children":{"A":"a","Gone":"nowhere"},"attributes":{"bsi::ifc::class":"IfcBuilding"}},
        {"path":"a","inherits":{"type":"lost"},"attributes":{"bsi::ifc::class":"IfcWall","T"}},
        {"path":"a/Panel","attributes":{"bsi::ifc::prop::Name":"no such child"}},
        {"path":"r","children":{"x":"p"}}, {"path":"p","children":{"y":"q"}}, {"path":"q","children":{"z":"p"}}"#);
    assert_eq!(layer(&model, "IfcWall").triangle_count(), 1);
    let said = faults(&model);
    assert!(said.contains(&"A node that is held or inherited is not in the file (2 x): lost (a), nowhere (h)"), "{said:?}");
    assert!(said.contains(&"Something is added to a child that is not there: a/Panel"), "{said:?}");
    assert!(said.contains(&"Nodes hold or inherit each other in a circle, which was cut: p → q → p"), "{said:?}");
    // in the words of the window
    let dutch_said: Vec<String> = said.iter().filter_map(|said| dutch(said)).collect();
    assert_eq!(dutch_said.len(), said.len(), "{said:?}");
    assert!(dutch_said.contains(&"Er wordt iets toegevoegd aan een kind dat er niet is: a/Panel".to_string()), "{dutch_said:?}");
    assert_eq!(dutch("Spaces only"), None);
    // a file that is nothing but a circle has no beginning
    let error = stack(&[r#"{"path":"p","children":{"y":"q"}}, {"path":"q","children":{"z":"p"}}"#]).unwrap_err();
    assert!(error.contains("a cycle"), "{error}");
}

#[test]
fn a_chain_of_any_length_ends_and_so_does_a_model_without_end() {
    const LONG: usize = 50_000;
    // each inherits the next, the last has the shape
    let mut chain = r#"{"path":"n0","inherits":{"k":"n1"},"attributes":{"bsi::ifc::class":"IfcWall"}}"#.to_string();
    for k in 1..LONG {
        write!(chain, r#",{{"path":"n{k}","inherits":{{"k":"n{}"}}}}"#, k + 1).unwrap();
    }
    write!(chain, r#",{{"path":"n{LONG}","attributes":{{{TRIANGLE}}}}}"#).unwrap();
    assert_eq!(layer(&stack(&[&chain]).unwrap(), "IfcWall").triangle_count(), 1);
    // each holds the next: deeper than any building
    let mut chain = format!(r#"{{"path":"n0","children":{{"k":"n1"}},"attributes":{{"bsi::ifc::class":"IfcWall",{TRIANGLE}}}}}"#);
    for k in 1..LONG {
        write!(chain, r#",{{"path":"n{k}","children":{{"k":"n{}"}}}}"#, k + 1).unwrap();
    }
    let model = stack(&[&chain]).unwrap();
    assert_eq!(layer(&model, "IfcWall").triangle_count(), 1);
    assert!(faults(&model).iter().any(|said| said.starts_with("The tree is too deep")), "{:?}", faults(&model));
    // each holds the next twice: two to the fiftieth shapes
    let mut twice = format!(r#"{{"path":"n0","children":{{"a":"n1","b":"n1"}},"attributes":{{"bsi::ifc::class":"IfcWall",{TRIANGLE}}}}}"#);
    for k in 1..50 {
        write!(twice, r#",{{"path":"n{k}","children":{{"a":"n{0}","b":"n{0}"}}}}"#, k + 1).unwrap();
    }
    twice.push_str(r#",{"path":"n50"}"#);
    let model = stack(&[&twice]).unwrap();
    assert!(faults(&model).iter().any(|said| said.starts_with("The nodes hold each other so often")), "{:?}", faults(&model));
    // a path of a hundred thousand steps
    let long = "a/".repeat(100_000);
    let model = open(&format!(r#"{{"path":"a","attributes":{{"T"}}}}, {{"path":"{long}","attributes":{{}}}}"#));
    assert!(faults(&model)[0].starts_with("A path of too many steps"), "{:?}", faults(&model));
    // and values in values in values are refused, not followed to the end of the stack
    let deep = format!(r#"{{"path":"a","attributes":{{"x":{}{}}}}}"#, "[".repeat(100_000), "]".repeat(100_000));
    assert!(stack(&[&deep]).unwrap_err().contains("not an IFCX file"));
}

#[test]
fn a_damaged_file_is_refused_or_read_and_never_breaks_the_reader() {
    let seed = file("", r#"{"path":"h","children":{"A":"a","B":"b"},"attributes":{"bsi::ifc::class":"IfcBuildingStorey"}},{"path":"a","inherits":{"type":"k"},"attributes":{"bsi::ifc::class":"IfcWall","usd::xformop":{"transform":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[2,0,0,1]]}}},{"path":"k","children":{"Body":"b"}},{"path":"a/Body","attributes":{"bsi::ifc::presentation::opacity":0.5}},{"path":"b","attributes":{"usd::usdgeom::mesh":{"points":[[0,0,0],[2,0,0],[2,1,0],[1,1,0],[1,2,0],[0,2,0]],"faceVertexCounts":[6],"faceVertexIndices":[0,1,2,3,4,5],"holeIndices":[],"normals":[[0,0,1]]}}}"#);
    assert!(IfcxLoader.load(&bytes("seed.ifcx", &seed)).is_ok());
    crate::loaders::damage::assert_robust("IFCX", seed.as_bytes(), |bytes| {
        let _ = IfcxLoader.load_with(&Source::Bytes { name: "x.ifcx".into(), data: Arc::new(bytes.to_vec()) }, &Progress::default());
    });
}

#[test]
fn other_versions_are_read_as_far_as_they_are_the_same_and_it_is_said() {
    // the names with a version in them, and an import without an object, as earlier files have
    let old = format!(r#"{{"header":{{"ifcxVersion":"ifc5_beta"}},"imports":["https://example.org/schema.ifcx"],"data":[{{"path":"w","attributes":{{"bsi::ifc::v5a::class":{{"code":"IfcWall"}},"bsi::ifc::v5a::prop::Name":"Old",{TRIANGLE}}}}}]}}"#);
    let model = crate::loaders::load_with(&bytes("old.ifcx", &old), &Progress::default()).unwrap();
    assert_eq!(prop(&model, "Old", "IfcType").as_deref(), Some("IfcWall"));
    assert_eq!(faults(&model), ["Written in another version of IFCX: ifc5_beta (old.ifcx)"]);
    // the list the very first drafts were
    let error = crate::loaders::load_with(&bytes("draft.ifcx", r#"[{"def":"def","name":"x"}]"#), &Progress::default()).unwrap_err();
    assert!(error.contains("first drafts"), "{error}");
}

#[test]
fn a_header_that_names_another_release_of_the_schema_than_the_imports_is_said() {
    let with = |header: &str| {
        let text = file(&bim_library::schema::import().to_string(), &format!(r#"{{"path":"w","attributes":{{{TRIANGLE}}}}}"#)).replace(r#""ifcx_alpha""#, &format!(r#""ifcx_alpha","openaecSchema":"{header}""#));
        let model = crate::loaders::load_with(&bytes("house.ifcx", &text), &Progress::default()).unwrap();
        let release = model.project.info.iter().find(|(key, _)| key == "IFCX schema").map(|(_, v)| v.clone());
        (release, faults(&model).iter().map(|said| said.to_string()).collect::<Vec<_>>())
    };
    let release = bim_library::schema::RELEASE;
    assert_eq!(with(&format!("v{release}")), (Some(release.to_string()), Vec::new()));
    let (counts, said) = with("v2020.1.0");
    assert_eq!(counts.as_deref(), Some(release));
    assert_eq!(said, [format!("The header names another release of the shared schema than the imports, which count: 2020.1.0, {release} (house.ifcx)")]);
}

#[test]
fn imports_are_found_beside_the_file_above_it_and_in_its_package() {
    let dir = std::env::temp_dir().join(format!("o3v-ifcx-imports-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let write = |name: &str, imports: &str, nodes: &str| std::fs::write(dir.join(name), file(imports, &nodes.replace("\"T\"", TRIANGLE))).unwrap();
    write("the walls.ifcx", r#"{"uri":"sub/top.ifcx"}"#, r#"{"path":"w","attributes":{"bsi::ifc::class":"IfcWall","bsi::ifc::prop::From":"walls","T"}}"#);
    write("slabs.ifcx", "", r#"{"path":"s","attributes":{"bsi::ifc::class":"IfcSlab","T"}}"#);
    std::fs::write(dir.join("half.ifcx"), "{\"data\": [").unwrap();
    std::fs::write(dir.join("manifest.json"), r#"{"files":[{"id":"urn:house:slabs","path":"slabs.ifcx"},{"id":"urn:out","path":"../out.ifcx"}]}"#).unwrap();
    write("sub/top.ifcx", r#"{"uri":"../the%20walls.ifcx"},{"uri":"urn:house:slabs"},{"uri":"gone.ifcx"},{"uri":"../half.ifcx"},{"uri":"//elsewhere/share/x.ifcx"},{"uri":"urn:out"}"#, r#"{"path":"w","attributes":{"bsi::ifc::prop::From":"top"}}"#);
    let model = crate::loaders::load(&dir.join("sub").join("top.ifcx"));
    let _ = std::fs::remove_dir_all(&dir);
    let model = model.expect("it opens with what is there");
    assert_eq!(model.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["IfcSlab", "IfcWall"]);
    assert_eq!(prop(&model, "w", "From").as_deref(), Some("top"), "the file is stronger than what it imports");
    let said = faults(&model);
    assert!(said.contains(&"Files import each other in a circle: top.ifcx"), "{said:?}");
    assert!(said.contains(&"An imported file is not there (3 x): gone.ifcx, //elsewhere/share/x.ifcx, urn:out"), "{said:?}");
    assert!(said.iter().any(|s| s.starts_with("An imported file could not be read: IFCX: half.ifcx is not an IFCX file, or one that is cut off")), "{said:?}");
}

#[test]
fn a_file_opened_together_with_what_it_imports_misses_nothing() {
    let base = file("", &format!(r#"{{"path":"w","attributes":{{{TRIANGLE}}}}}"#));
    let over = file(r#"{"uri":"./Base.ifcx"}"#, r#"{"path":"w","attributes":{"bsi::ifc::class":"IfcWall"}}"#);
    let model = crate::loaders::load_stack(&[bytes("base.ifcx", &base), bytes("over.ifcx", &over)], &Progress::default()).unwrap();
    assert!(faults(&model).is_empty(), "{:?}", faults(&model));
    let alone = file(r#"{"uri":"./base.ifcx"}"#, &format!(r#"{{"path":"w","attributes":{{{TRIANGLE}}}}}"#));
    assert_eq!(faults(&crate::loaders::load_with(&bytes("over.ifcx", &alone), &Progress::default()).unwrap()), ["An imported file is not there: ./base.ifcx"]);
}

#[test]
fn a_file_with_nothing_to_draw_opens_and_says_what_it_holds() {
    let said = |model: &Model| model.project.info.iter().find(|(key, _)| key == CONTENTS).map(|(_, said)| said.clone());
    let model = stack(&[r#"{"path":"a","attributes":{"bsi::ifc::class":{"code":"IfcWall"}}},{"path":"b","attributes":{"bsi::ifc::class":"IfcWall"}},
        {"path":"h","children":{"A":"a","B":"b"},"attributes":{"bsi::ifc::class":"IfcBuilding"}},{"path":"t","attributes":{"other::work":3}}"#]).unwrap();
    assert!(model.layers.is_empty() && faults(&model).is_empty());
    let found = said(&model).unwrap();
    assert_eq!(found, "Nothing to draw; nodes in the file: 4 (IfcBuilding 1, IfcWall 2)");
    assert_eq!(dutch(&found).as_deref(), Some("Niets om te tekenen; knopen in het bestand: 4 (IfcBuilding 1, IfcWall 2)"));
    assert_eq!(said(&stack(&[""]).unwrap()).as_deref(), Some("Nothing to draw; nodes in the file: 0"));
    // one with a shape, or with work to go on with, does not say so
    assert_eq!(said(&open(r#"{"path":"a","attributes":{"T"}}"#)), None);
    assert_eq!(said(&stack(&[r#"{"path":"s","attributes":{"bsi::ifc::class":"IfcBuildingStorey","bsi::ifc::prop::Elevation":3}}"#]).unwrap()), None);
}

#[test]
fn a_file_whose_shapes_were_lost_is_refused_with_why() {
    let shape = |mesh: &str| stack(&[&format!(r#"{{"path":"w","attributes":{{"bsi::ifc::class":"IfcWall","usd::usdgeom::mesh":{mesh}}}}}"#)]).unwrap_err();
    let error = shape(r#"{"points":[[0,0,0],[1,0,0],[0,1,0]],"faceVertexIndices":[7,8,9]}"#);
    assert!(error.contains("Faces name a point that is not there"), "{error}");
    let alone = file(r#"{"uri":"./base.ifcx"}"#, r#"{"path":"w","attributes":{"bsi::ifc::class":"IfcWall"}}"#);
    let error = crate::loaders::load_with(&bytes("over.ifcx", &alone), &Progress::default()).unwrap_err();
    assert!(error.contains("An imported file is not there: ./base.ifcx"), "{error}");
    // no file, half a file, and one without nodes
    for broken in ["", "{", "[]", r#"{"header": {}}"#, r#"{"header": {}, "data": [{"path": "w""#] {
        let error = crate::loaders::load_with(&bytes("broken.ifcx", broken), &Progress::default()).unwrap_err();
        assert!(error.contains("not an IFCX file") || error.contains("first drafts"), "{broken}: {error}");
    }
}

#[test]
fn a_file_that_only_adds_to_another_says_so() {
    let error = stack(&[r#"{"path":"house/wall","attributes":{"bsi::ifc::prop::FireRating":"R60"}}"#]).unwrap_err();
    assert!(error.contains("open it together with that file"), "{error}");
}
