//! The files of a modelled project kept in Git, with design options and variants (see
//! `bim_core::options`): next to its base file `<name>.ifcx`, a file per design option and a file
//! per variant, each an ordinary IFCX file.
//!
//! - **The base file** holds the base: the elements of no option (also those an option takes
//!   away), the levels, the drawings and the library, and the definitions of the options and
//!   variants (`openaec::options`).
//! - **An option's file**, `options/<id>.ifcx`, is a layer over the base file, which it imports: the
//!   nodes of the option's elements and their places under the storeys, and `null` for the places
//!   of the base elements it takes away, so a reader that composes the two leaves those out. The
//!   joins of the option's elements to base elements come with them.
//! - **A variant's file**, `variants/<name>.ifcx`, is tiny: it imports the base file and the files
//!   of its options, so any reader that follows imports opens the variant as one model.
//!
//! An element's node has the same path in every file ([`super::ifcx::stable_element_path`]): it
//! keeps it when it goes from the base to an option, and an option's file can take a base element
//! away by its path.
//!
//! The files are written for Git ([`git_text`]): a node a line, in the order of their paths, so a
//! change of an element is a change of its line; and a file whose content did not change is not
//! written again ([`same_content`]), so its time stays and Git sees no change.

use super::ifcx::{OPTION_LAYER, VARIANT};
use crate::document::uuid;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The file of design option `id`, relative to the base file's folder.
pub fn option_file(id: &str) -> String {
    format!("options/{id}.ifcx")
}

/// The file of the variant named `name`, relative to the base file's folder.
pub fn variant_file(name: &str) -> String {
    format!("variants/{}.ifcx", bim_core::options::slug(name))
}

/// A file's header, as the IFCX writer writes it.
fn header(id: &str) -> Value {
    json!({
        "id": id,
        "ifcxVersion": "ifcx_alpha",
        "dataVersion": "1.0.0",
        "openaecSchema": bim_library::schema::RELEASE,
        "author": format!("Open BIM Suite {}", env!("CARGO_PKG_VERSION")),
        "timestamp": super::ifcx::timestamp(),
    })
}

/// The paths a node holds as its children.
fn child_paths(node: &Value) -> impl Iterator<Item = &str> {
    node.get("children").and_then(Value::as_object).into_iter().flat_map(|c| c.values()).filter_map(Value::as_str)
}

/// The file of design option `id` (named `name`) of the project whose base file is `base_name`.
/// `full` is the file of the project with the option built (the base without what it takes away,
/// and its elements), written with stable paths; `base` the base file. `elements` are the
/// option's elements, `removed` the base elements it takes away, `joins` the joins of its elements
/// to base elements whose definitions a base element's node holds in `full`.
pub fn option_layer(base_name: &str, id: &str, name: &str, full: &Value, base: &Value, elements: &[u64], removed: &[u64], joins: &[u64]) -> Value {
    let nodes = |file: &Value| file.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
    let (full, base) = (nodes(full), nodes(base));
    // the option's elements' nodes, and the nodes they hold (a framed system's assemblies)
    let mut own: BTreeSet<String> = elements.iter().map(|e| super::ifcx::stable_element_path(base_name, *e)).collect();
    loop {
        let held: Vec<String> = full.iter().filter(|n| n["path"].as_str().is_some_and(|p| own.contains(p))).flat_map(|n| child_paths(n).map(str::to_string).collect::<Vec<_>>()).filter(|p| !own.contains(p)).collect();
        if held.is_empty() {
            break;
        }
        own.extend(held);
    }
    let mut data: Vec<Value> = full.iter().filter(|n| n["path"].as_str().is_some_and(|p| own.contains(p))).cloned().collect();
    // where they hang: the storey or the building that holds each, by the name it holds it under;
    // and the places of the base elements taken away, emptied
    let mut places: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let tops: BTreeSet<String> = elements.iter().map(|e| super::ifcx::stable_element_path(base_name, *e)).collect();
    for node in &full {
        let Some(children) = node.get("children").and_then(Value::as_object) else { continue };
        for (key, target) in children {
            if target.as_str().is_some_and(|t| tops.contains(t)) {
                places.entry(node["path"].as_str().unwrap_or_default().to_string()).or_default().insert(key.clone(), target.clone());
            }
        }
    }
    let gone: BTreeSet<String> = removed.iter().map(|e| super::ifcx::stable_element_path(base_name, *e)).collect();
    for node in &base {
        let Some(children) = node.get("children").and_then(Value::as_object) else { continue };
        for (key, target) in children {
            if target.as_str().is_some_and(|t| gone.contains(t)) {
                places.entry(node["path"].as_str().unwrap_or_default().to_string()).or_default().insert(key.clone(), Value::Null);
            }
        }
    }
    // the layer sets they use
    let sets: BTreeSet<String> = data.iter().map(|n| &n["attributes"]).flat_map(|a| [&a[super::ifcx::LAYER_SET_USAGE]["layerSet"], &a[super::ifcx::LAYER_SET]]).filter_map(|path| path.as_str().map(str::to_string)).collect();
    data.extend(full.iter().filter(|n| n["path"].as_str().is_some_and(|p| sets.contains(p))).cloned());
    // and the materials of those the base file has no node of
    let known: BTreeSet<&str> = base.iter().filter_map(|n| n["path"].as_str()).collect();
    let materials: BTreeSet<String> = data.iter().filter_map(|n| n["attributes"][super::ifcx::MATERIAL_LAYERS]["layers"].as_array()).flatten().filter_map(|l| l["material"].as_str()).filter(|m| !known.contains(m)).map(str::to_string).collect();
    data.extend(full.iter().filter(|n| n["path"].as_str().is_some_and(|p| materials.contains(p))).cloned());
    data.extend(places.into_iter().map(|(path, children)| json!({ "path": path, "children": children })));
    // the joins of its elements to the base, which a base element's node held: on the option's
    // own node, with what marks the file
    let joins: BTreeSet<u64> = joins.iter().copied().collect();
    let mut held: Vec<Value> = Vec::new();
    for node in full.iter().filter(|n| n["path"].as_str().is_some_and(|p| !own.contains(p))) {
        if let Some(all) = super::ifcx::element_attribute(|k| node["attributes"].get(k).filter(|v| !v.is_null())).and_then(Value::as_array) {
            held.extend(all.iter().filter(|d| d["id"].as_u64().is_some_and(|i| joins.contains(&i))).cloned());
        }
    }
    let mut attributes = Map::new();
    attributes.insert(OPTION_LAYER.into(), json!({ "project": base_name, "option": id, "name": name }));
    if !held.is_empty() {
        attributes.insert(super::ifcx::MODEL_ELEMENT.into(), Value::Array(held));
    }
    data.push(json!({ "path": uuid(&format!("{base_name}/option/{id}")), "attributes": attributes }));
    json!({
        "header": header(&option_file(id)),
        "imports": [bim_library::schema::import(), { "uri": format!("../{base_name}") }],
        "schemas": {},
        "data": data,
    })
}

/// The file of the variant named `name` of the project whose base file is `base_name`, that builds
/// `options` (their ids): it imports the base file and their files, and says what it is.
pub fn variant_layer(base_name: &str, name: &str, options: &[String]) -> Value {
    let mut imports = vec![bim_library::schema::import(), json!({ "uri": format!("../{base_name}") })];
    imports.extend(options.iter().map(|o| json!({ "uri": format!("../{}", option_file(o)) })));
    json!({
        "header": header(&variant_file(name)),
        "imports": imports,
        "schemas": {},
        "data": [{ "path": uuid(&format!("{base_name}/variant/{}", bim_core::options::slug(name))), "attributes": { VARIANT: { "project": base_name, "name": name, "options": options } } }],
    })
}

/// The project whose option or variant file `file` is (its base file's name), when it is one.
pub fn layer_of(file: &Value) -> Option<String> {
    file.get("data")?.as_array()?.iter().find_map(|n| {
        let a = &n["attributes"];
        a.get(OPTION_LAYER).or_else(|| a.get(VARIANT)).and_then(|m| m["project"].as_str()).map(str::to_string)
    })
}

/// The definitions an option's file holds: its elements and their joins.
pub fn definitions_of(file: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for node in file.get("data").and_then(Value::as_array).into_iter().flatten() {
        match super::ifcx::element_attribute(|k| node["attributes"].get(k).filter(|v| !v.is_null())) {
            Some(Value::Array(all)) => out.extend(all.iter().cloned()),
            Some(one) => out.push(one.clone()),
            None => {}
        }
    }
    out
}

/// An IFCX file as text for Git: its header and imports each on a line, and a node a line, in
/// the order of their paths.
pub fn git_text(file: &Value) -> String {
    let line = |v: &Value| serde_json::to_string(v).unwrap_or_default();
    let mut nodes: Vec<&Value> = file.get("data").and_then(Value::as_array).map(|d| d.iter().collect()).unwrap_or_default();
    nodes.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let mut out = String::from("{\n");
    for key in ["header", "imports", "schemas"] {
        out.push_str(&format!("  {}: {},\n", line(&json!(key)), line(file.get(key).unwrap_or(&Value::Null))));
    }
    out.push_str("  \"data\": [\n");
    for (i, node) in nodes.iter().enumerate() {
        out.push_str("    ");
        out.push_str(&line(node));
        out.push_str(if i + 1 < nodes.len() { ",\n" } else { "\n" });
    }
    out.push_str("  ]\n}\n");
    out
}

/// Whether the file `existing` holds what `file` would: the same nodes and imports, the header
/// apart from its time and author.
pub fn same_content(existing: &[u8], file: &Value) -> bool {
    let Ok(mut old) = serde_json::from_slice::<Value>(existing) else { return false };
    let mut new = file.clone();
    for v in [&mut old, &mut new] {
        if let Some(h) = v.get_mut("header").and_then(Value::as_object_mut) {
            h.remove("timestamp");
            h.remove("author");
        }
        if let Some(data) = v.get_mut("data").and_then(Value::as_array_mut) {
            data.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
        }
    }
    old == new
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loaders::{load_with, Progress, Source};
    use bim_core::element::PlanarForm;
    use bim_core::{Element, ElementId, PlanarDef, Shape, TileGrid};
    use glam::DVec2;

    fn wall(id: u64, a: (f64, f64), b: (f64, f64)) -> Value {
        let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let mut e = Element::in_project(&TileGrid::default(), format!("Wall {id}"), None, shape);
        e.id = ElementId(id);
        serde_json::to_value(vec![e]).unwrap()
    }

    fn node(base: &str, id: u64, definition: Value) -> Value {
        json!({ "path": super::super::ifcx::stable_element_path(base, id), "attributes": { "bsi::ifc::class": { "code": "IfcWall" }, "openaec::element": definition } })
    }

    /// A base file with walls 1, 2 and 3 under one storey, as the writer writes one.
    fn base_file() -> Value {
        let p = |id| super::super::ifcx::stable_element_path("huis.ifcx", id);
        json!({ "header": header("huis.ifcx"), "imports": [], "schemas": {}, "data": [
            node("huis.ifcx", 1, wall(1, (0.0, 0.0), (5.0, 0.0))),
            node("huis.ifcx", 2, wall(2, (5.0, 0.0), (5.0, 4.0))),
            node("huis.ifcx", 3, wall(3, (5.0, 4.0), (0.0, 4.0))),
            { "path": "storey", "children": { "Wall 1 #1": p(1), "Wall 2 #2": p(2), "Wall 3 #3": p(3) }, "attributes": { "bsi::ifc::class": { "code": "IfcBuildingStorey" }, "bsi::ifc::prop::Name": "00" } },
            { "path": "project", "children": { "00": "storey" }, "attributes": { "bsi::ifc::class": { "code": "IfcProject" }, "openaec::options": { "options": [{ "id": "ext", "name": "Extension" }] } } },
        ]})
    }

    /// The project with the extension built: wall 3 taken away, walls 7 and 8 added, and a join of
    /// base wall 2 to wall 7 (number 9) that wall 2's node holds.
    fn full_file() -> Value {
        let p = |id| super::super::ifcx::stable_element_path("huis.ifcx", id);
        let mut two = wall(2, (5.0, 0.0), (5.0, 4.0));
        two.as_array_mut().unwrap().push(json!({ "id": 9, "name": "Join" }));
        json!({ "header": header("huis.ifcx"), "imports": [], "schemas": {}, "data": [
            node("huis.ifcx", 1, wall(1, (0.0, 0.0), (5.0, 0.0))),
            node("huis.ifcx", 2, two),
            node("huis.ifcx", 7, wall(7, (5.0, 4.0), (5.0, 6.0))),
            node("huis.ifcx", 8, wall(8, (5.0, 6.0), (0.0, 6.0))),
            { "path": "storey", "children": { "Wall 1 #1": p(1), "Wall 2 #2": p(2), "Wall 7 #7": p(7), "Wall 8 #8": p(8) }, "attributes": { "bsi::ifc::class": { "code": "IfcBuildingStorey" } } },
            { "path": "project", "children": { "00": "storey" }, "attributes": { "bsi::ifc::class": { "code": "IfcProject" } } },
        ]})
    }

    #[test]
    fn an_option_file_holds_its_elements_their_places_and_empties_those_it_takes_away() {
        let p = |id| super::super::ifcx::stable_element_path("huis.ifcx", id);
        let layer = option_layer("huis.ifcx", "ext", "Extension", &full_file(), &base_file(), &[7, 8], &[3], &[9]);
        assert_eq!(layer["header"]["id"], "options/ext.ifcx");
        assert_eq!(layer["imports"], json!([bim_library::schema::import(), { "uri": "../huis.ifcx" }]));
        let data = layer["data"].as_array().unwrap();
        let paths: Vec<&str> = data.iter().filter_map(|n| n["path"].as_str()).collect();
        assert!(paths.contains(&p(7).as_str()) && paths.contains(&p(8).as_str()));
        assert!(!paths.contains(&p(1).as_str()) && !paths.contains(&p(2).as_str()), "no base element's node");
        let storey = data.iter().find(|n| n["path"] == "storey").unwrap();
        assert_eq!(storey["children"], json!({ "Wall 7 #7": p(7), "Wall 8 #8": p(8), "Wall 3 #3": null }));
        // the join a base element held comes with the option, on the node that marks the file
        let mark = data.iter().find(|n| n["attributes"].get(OPTION_LAYER).is_some()).unwrap();
        assert_eq!(mark["attributes"][super::super::ifcx::MODEL_ELEMENT], json!([{ "id": 9, "name": "Join" }]));
        assert!(mark["attributes"].get(super::super::ifcx::LEGACY_ELEMENT).is_none());
        // either name gives its definitions back
        let old = json!({ "data": [{ "path": "a", "attributes": { "openaec::element": [{ "id": 1 }] } }, { "path": "b", "attributes": { "openaec::obs::modelElement": [{ "id": 2 }] } }] });
        assert_eq!(definitions_of(&old), [json!({ "id": 1 }), json!({ "id": 2 })]);
        assert_eq!(layer_of(&layer).as_deref(), Some("huis.ifcx"));
        let ids: Vec<u64> = definitions_of(&layer).iter().filter_map(|d| d["id"].as_u64()).collect();
        assert_eq!(ids, [7, 8, 9]);
    }

    #[test]
    fn an_option_file_brings_the_layer_sets_its_elements_use() {
        let p = |id| super::super::ifcx::stable_element_path("huis.ifcx", id);
        let mut full = full_file();
        let data = full["data"].as_array_mut().unwrap();
        let seven = data.iter_mut().find(|n| n["path"] == p(7).as_str()).unwrap();
        seven["attributes"]["openaec::materialLayerSetUsage"] = json!({ "layerSet": "ls" });
        data.push(json!({ "path": "ls", "attributes": { "openaec::materialLayers": { "name": "brick", "layers": [{ "material": "m", "thicknessM": 0.1 }] } } }));
        data.push(json!({ "path": "m", "attributes": { "openaec::material": { "name": "brick" } } }));
        data.push(json!({ "path": "other", "attributes": { "openaec::materialLayers": { "name": "unused" } } }));
        let layer = option_layer("huis.ifcx", "ext", "Extension", &full, &base_file(), &[7, 8], &[3], &[]);
        let paths: Vec<&str> = layer["data"].as_array().unwrap().iter().filter_map(|n| n["path"].as_str()).collect();
        assert!(paths.contains(&"ls") && paths.contains(&"m") && !paths.contains(&"other"), "{paths:?}");
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_variant_file_composes_the_base_and_its_options_through_the_loader() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, file: &Value| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, git_text(file)).unwrap();
            path
        };
        write("huis.ifcx", &base_file());
        write(&option_file("ext"), &option_layer("huis.ifcx", "ext", "Extension", &full_file(), &base_file(), &[7, 8], &[3], &[]));
        let variant = write(&variant_file("Met uitbouw"), &variant_layer("huis.ifcx", "Met uitbouw", &["ext".to_string()]));
        assert!(variant.ends_with("variants/met-uitbouw.ifcx") || variant.ends_with("variants\\met-uitbouw.ifcx"));
        let loaded = load_with(&Source::File(variant), &Progress::default()).unwrap();
        let mut ids: Vec<u64> = loaded.project.elements.iter().filter_map(|d| d["id"].as_u64()).collect();
        ids.sort();
        assert_eq!(ids, [1, 2, 7, 8], "the base without wall 3, with the extension's walls");
        // the files composed say what they are: the options' definitions, a variant's mark
        assert!(loaded.project.elements.iter().any(|d| d.get(VARIANT).is_some_and(|v| v["name"] == "Met uitbouw")));
        assert!(loaded.project.elements.iter().any(|d| d.get(super::super::ifcx::OPTIONS).is_some()));
        // the base alone: all three
        let base = load_with(&Source::File(dir.path().join("huis.ifcx")), &Progress::default()).unwrap();
        let mut ids: Vec<u64> = base.project.elements.iter().filter_map(|d| d["id"].as_u64()).collect();
        ids.sort();
        assert_eq!(ids, [1, 2, 3]);
        assert!(!base.project.elements.iter().any(|d| d.get(VARIANT).is_some()));
    }

    #[test]
    fn a_file_for_git_is_a_node_a_line_and_the_same_content_is_seen_whatever_its_time() {
        let file = base_file();
        let text = git_text(&file);
        assert_eq!(text.lines().count(), 4 + 5 + 3, "{text}");
        assert!(text.lines().all(|l| l.len() < 2000));
        let back: Value = serde_json::from_str(&text).unwrap();
        assert!(same_content(text.as_bytes(), &file));
        // saved again later: another time, the same content
        let mut later = file.clone();
        later["header"]["timestamp"] = json!("2030-01-01T00:00:00Z");
        assert!(same_content(text.as_bytes(), &later));
        // a node changed is a change
        let mut changed = back;
        changed["data"][0]["attributes"]["bsi::ifc::prop::Name"] = json!("Other");
        assert!(!same_content(text.as_bytes(), &changed));
        assert!(!same_content(b"not json", &file));
    }
}
