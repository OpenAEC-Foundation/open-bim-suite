//! Prints the surface patterns of the materials of a Revit file as JSON: by the material's
//! name, the colour of its lines and its grids in metres (angle in radians, origin, shift along
//! the line and offset to the next line, dashes), and whether the pattern is sized on paper.
//!
//!   cargo run --release -p suite-read --example rvt_surface_patterns -- model.rvt > patterns.json

use serde_json::{json, Map, Value};

fn main() {
    suite_read::install();
    let path = std::env::args().nth(1).expect("the path of a Revit file");
    let doc = rvt_read::Document::open(std::path::Path::new(&path)).expect("a Revit file that can be read");
    let mut out = Map::new();
    let mut fields: Vec<String> = Vec::new();
    for id in doc.object_ids_of_class("MaterialElem") {
        let Some(o) = doc.object(id) else { continue };
        let Some(material) = o.get("m_pMaterial").and_then(|v| o.deref(v)) else { continue };
        let Some(name) = material.get("m_name").and_then(|v| v.as_str()).filter(|n| !n.is_empty()) else { continue };
        if fields.is_empty() {
            fields = material.fields.iter().map(|f| f.name.clone()).filter(|f| f.to_lowercase().contains("surf") || f.to_lowercase().contains("pattern")).collect();
        }
        let pattern = material.get("m_surfacePatternId").and_then(|v| v.element()).unwrap_or(-1);
        let Some((grids, on_paper)) = rvt_read::materials::fill_pattern(&doc, pattern) else { continue };
        if grids.is_empty() {
            continue;
        }
        let colour = material.get("m_surfacePatternColor").and_then(|v| v.as_i64()).map(rvt_read::materials::rgb).unwrap_or([0; 3]);
        let grids: Vec<Value> = grids.iter().map(|g| json!({ "angle": g.angle, "origin": g.origin, "shift": g.shift, "offset": g.offset, "dashes": g.dashes })).collect();
        out.insert(name.to_string(), json!({ "line": colour, "onPaper": on_paper, "grids": grids }));
    }
    eprintln!("{} materials with a surface pattern; pattern fields of a material: {}", out.len(), fields.join(", "));
    println!("{}", serde_json::to_string(&Value::Object(out)).unwrap());
}
