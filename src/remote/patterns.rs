//! The command `surface_patterns`: the patterns materials show on their surfaces in the 3D view
//! (the joints of brickwork, the boards of a cladding), given by the name of the material.

use crate::app::App;
use serde_json::{json, Value};
use suite_domain::surface_pattern::{PatternGrid, SurfacePattern};

type Answer = Result<Value, String>;

fn pattern(name: &str, v: &Value) -> Result<SurfacePattern, String> {
    let number = |g: &Value, key: &str| g.get(key).and_then(Value::as_f64).filter(|n| n.is_finite());
    let grids = v.get("grids").and_then(Value::as_array).ok_or(format!("{name}: grids is a list of {{ angle, origin, shift, offset, dashes }}"))?;
    let grids = grids
        .iter()
        .map(|g| {
            let origin = g.get("origin").and_then(Value::as_array).map(|o| [o.first().and_then(Value::as_f64).unwrap_or(0.0), o.get(1).and_then(Value::as_f64).unwrap_or(0.0)]).unwrap_or_default();
            Ok(PatternGrid {
                angle: number(g, "angle").unwrap_or(0.0),
                origin,
                shift: number(g, "shift").unwrap_or(0.0),
                offset: number(g, "offset").ok_or(format!("{name}: a grid needs its offset, the distance to the next line in metres"))?,
                dashes: g.get("dashes").and_then(Value::as_array).map(|d| d.iter().filter_map(Value::as_f64).collect()).unwrap_or_default(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let line = v.get("line").and_then(Value::as_array).filter(|c| c.len() == 3).map(|c| [0, 1, 2].map(|k| c[k].as_u64().unwrap_or(0).min(255) as u8)).unwrap_or([60, 60, 60]);
    Ok(SurfacePattern { line, grids })
}

/// `set` (an object: material name to `{ line: [r, g, b], grids: [...] }`) replaces the patterns,
/// `clear` takes them away, `on` shows or hides them; the lines are made again and what took a
/// pattern is told.
pub fn command(app: &mut App, a: &Value) -> Answer {
    if a.get("clear").and_then(Value::as_bool).unwrap_or(false) {
        app.surface_patterns.clear();
    }
    if let Some(set) = a.get("set") {
        let set = set.as_object().ok_or("set is an object: the name of a material to its pattern")?;
        let mut patterns = std::collections::BTreeMap::new();
        for (name, v) in set {
            let p = pattern(name, v)?;
            if !p.grids.is_empty() {
                patterns.insert(name.trim().to_lowercase(), p);
            }
        }
        app.surface_patterns = patterns;
    }
    if let Some(on) = a.get("on").and_then(Value::as_bool) {
        app.surface_patterns_on = on;
    }
    let (took, cut) = app.refresh_surface_patterns();
    Ok(json!({
        "on": app.surface_patterns_on,
        "materials": app.surface_patterns.len(),
        "lines": app.surface_pattern_lines.lines.len(),
        "cut_off": cut,
        "patterned": took.iter().map(|t| json!({ "material": t.material, "layers": t.layers, "elements": t.elements, "lines": t.lines })).collect::<Vec<_>>(),
        "layers": app.model.as_ref().map(|m| m.layers.iter().filter(|l| !l.indices.is_empty()).map(|l| l.name.clone()).collect::<Vec<_>>()).unwrap_or_default(),
    }))
}
