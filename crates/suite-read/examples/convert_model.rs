//! Converts a model file the desktop reads (a Revit file among them) into a file the browser
//! build of the viewer opens: IFCX, the viewer's own project file, with one node per element
//! holding its class, name, properties, colour and mesh, and the levels of the model.
//!
//!   cargo run --release -p suite-read --example convert_model -- model.rvt model.ifcx [--views]
//!
//! The IFCX is made light for the browser: corners that coincide (to a tenth of a millimetre)
//! are written once, and an element of a Revit category gets the IFC class that goes with it,
//! so its layers are told apart. The plans and sections of the source are left out, unless
//! `--views` asks for them: they weigh, and a project keeps its own views in its project file.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

/// The IFC class that goes with a Revit category (lower case); none: left as it is.
fn class_of(category: &str) -> Option<&'static str> {
    Some(match category {
        "walls" => "IfcWall",
        "floors" => "IfcSlab",
        "roofs" | "fascias" | "gutters" => "IfcRoof",
        "ceilings" => "IfcCovering",
        "doors" => "IfcDoor",
        "windows" => "IfcWindow",
        "curtain panels" => "IfcPlate",
        "curtain wall mullions" => "IfcMember",
        "structural framing" => "IfcBeam",
        "structural columns" | "columns" => "IfcColumn",
        "structural foundations" => "IfcFooting",
        "stairs" | "runs" | "landings" => "IfcStair",
        "railings" | "top rails" | "handrails" => "IfcRailing",
        "structural rebar" => "IfcReinforcingBar",
        "furniture" | "furniture systems" | "casework" => "IfcFurniture",
        "plumbing fixtures" => "IfcSanitaryTerminal",
        "ducts" => "IfcDuctSegment",
        "duct fittings" => "IfcDuctFitting",
        "air terminals" => "IfcAirTerminal",
        "pipes" => "IfcPipeSegment",
        "pipe fittings" => "IfcPipeFitting",
        "electrical fixtures" | "data devices" => "IfcOutlet",
        "lighting fixtures" => "IfcLightFixture",
        "lighting devices" => "IfcSwitchingDevice",
        "mechanical equipment" => "IfcUnitaryEquipment",
        "topography" | "toposolid" | "pads" | "site" => "IfcSite",
        _ => return None,
    })
}

/// A mesh with every corner once: its points as one list of coordinates (to a tenth of a
/// millimetre), its triangles by their corners, those without a surface left out.
fn welded(mesh: &Value) -> Option<Value> {
    let points: Vec<[i64; 3]> = mesh["points"].as_array()?.iter().map(|p| Some([0, 1, 2].map(|k| (p[k].as_f64().unwrap_or(0.0) * 1e4).round() as i64))).collect::<Option<_>>()?;
    let mut at: HashMap<[i64; 3], usize> = HashMap::new();
    let (mut list, mut faces): (Vec<f64>, Vec<usize>) = (Vec::new(), Vec::new());
    for t in mesh["faceVertexIndices"].as_array()?.chunks_exact(3) {
        let corners: Vec<[i64; 3]> = t.iter().filter_map(|i| points.get(i.as_u64()? as usize).copied()).collect();
        let [a, b, c] = corners[..] else { continue };
        if a == b || b == c || a == c {
            continue;
        }
        for p in [a, b, c] {
            let next = at.len();
            let k = *at.entry(p).or_insert_with(|| {
                list.extend(p.map(|v| v as f64 / 1e4));
                next
            });
            faces.push(k);
        }
    }
    Some(json!({ "points": list, "faceVertexIndices": faces }))
}

/// Makes the IFCX at `path` light for the browser.
fn lighten(path: &Path, views: bool) -> Result<(), String> {
    let text = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut file: Value = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
    let data = file["data"].as_array_mut().ok_or("no data in the file")?;
    if !views {
        data.retain(|n| !n["attributes"].as_object().is_some_and(|a| a.keys().any(|k| k.starts_with("o3v::") && !bim_library::ifcx::owns(k))));
    }
    for node in data {
        let Some(attributes) = node["attributes"].as_object_mut() else { continue };
        if let Some(mesh) = attributes.get("usd::usdgeom::mesh").and_then(welded) {
            attributes.insert("usd::usdgeom::mesh".into(), mesh);
        }
        let category = attributes.get("bsi::ifc::prop::category").and_then(Value::as_str).unwrap_or_default().to_lowercase();
        let plain = attributes.get("bsi::ifc::class").is_some_and(|c| c["code"] == "IfcBuildingElementProxy");
        if let Some(class) = class_of(&category).filter(|_| plain) {
            attributes.insert("bsi::ifc::class".into(), bim_library::schema::class_value(class));
        }
        // an element named only by its category is named by its family, type and id, as Revit says it
        let word = |key: &str| attributes.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        if word("bsi::ifc::prop::Name") == word("bsi::ifc::prop::category") {
            if let (Some(family), Some(ty), Some(id)) = (word("bsi::ifc::prop::family"), word("bsi::ifc::prop::type"), word("bsi::ifc::prop::id")) {
                attributes.insert("bsi::ifc::prop::Name".into(), json!(format!("{family}:{ty}:{id}")));
            }
        }
    }
    std::fs::write(path, serde_json::to_vec(&bim_library::schema::Ordered(&file)).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn main() {
    suite_read::install();
    let views = std::env::args().any(|a| a == "--views");
    let mut args = std::env::args().skip(1).filter(|a| a != "--views");
    let (Some(from), Some(to)) = (args.next(), args.next()) else {
        eprintln!("usage: convert_model <model file> <output .ifcx or .ifc>");
        std::process::exit(2);
    };
    let start = Instant::now();
    let model = match suite_domain::loaders::load(Path::new(&from)) {
        Ok(model) => model,
        Err(e) => {
            eprintln!("{from}: {e}");
            std::process::exit(1);
        }
    };
    let read = start.elapsed().as_secs_f32();
    let elements: usize = model.layers.iter().map(|l| l.elements.len()).sum();
    eprintln!("read {from} in {read:.1} s: {} layers, {elements} elements, {} triangles, {} levels", model.layers.len(), model.triangle_count(), model.project.levels.len());
    let mut document = suite_domain::document::Document::default();
    document.recognise(&model);
    if let Err(e) = suite_domain::export::save(&model, &document, Path::new(&to), true) {
        eprintln!("{to}: {e}");
        std::process::exit(1);
    }
    if to.to_lowercase().ends_with(".ifcx") {
        if let Err(e) = lighten(Path::new(&to), views) {
            eprintln!("{to}: {e}");
            std::process::exit(1);
        }
    }
    let bytes = std::fs::metadata(&to).map(|m| m.len()).unwrap_or(0);
    eprintln!("written {to} in {:.1} s: {:.1} MB", start.elapsed().as_secs_f32() - read, bytes as f64 / 1e6);
}
