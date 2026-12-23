//! The command `openings` of the Modeller: the openings (sparingen) of the modelled project that
//! are elements of their own (see `bim_core::void`).

use crate::app::App;
use bim_core::element::PointDef;
use bim_core::{ElementId, Shape, VoidForm};
use serde_json::{json, Value};
use suite_modeller::voids::CLEARANCE;
use suite_modeller::VoidsExt;

type Answer = Result<Value, String>;

fn ids(v: Option<&Value>) -> Vec<ElementId> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(ElementId).collect()
}

fn listed(app: &App) -> Value {
    let model = &app.modeller.model;
    let mm = |v: f64| (v * 10_000.0).round() / 10.0;
    model
        .iter()
        .filter_map(|e| {
            let form = e.void_form()?;
            let Shape::Point(p) = e.shape_in_project(&model.grid) else { return None };
            let walls: Vec<u64> = model.iter().filter(|w| model.cutting_openings(w).iter().any(|(id, _)| *id == e.id)).map(|w| w.id.0).collect();
            Some(json!({ "id": e.id.0, "name": e.name, "at": p.at.to_array(), "width": mm(p.size.x), "height": mm(p.size.z), "length": mm(p.size.y), "draft": mm(form.draft), "draft_degrees": form.angle(p.size.y).to_degrees(), "wide": if form.left { "inside" } else { "outside" }, "clearance": mm(form.clearance), "around": form.around.map(|f| f.0), "walls": walls }))
        })
        .collect()
}

/// `action`: `list` (without one); `place` (`wall`, `along`, `sill`, `width`, `height`); `around`
/// (`elements`: doors and windows); `set` (`elements`: openings, and what of them is other).
/// `draft`, `wide` and `clearance` go with each. Sizes in mm. Each is one step to take back.
/// Answers with the openings as they are then.
pub fn openings(app: &mut App, a: &Value) -> Answer {
    let mm = |key: &str| -> Result<Option<f64>, String> {
        match a.get(key) {
            None => Ok(None),
            Some(v) => v.as_f64().filter(|v| v.is_finite() && *v >= 0.0).map(|v| Some(v / 1000.0)).ok_or(format!("{key}: a size in mm, not below 0")),
        }
    };
    let size = |key: &str| Ok::<_, String>(mm(key)?.filter(|v| *v > 0.0));
    let left = match a.get("wide").and_then(Value::as_str) {
        None => None,
        Some("inside") => Some(true),
        Some("outside") => Some(false),
        Some(_) => return Err("wide: inside or outside".into()),
    };
    let (draft, clearance) = (mm("draft")?, mm("clearance")?);
    let form = VoidForm { draft: draft.unwrap_or(0.0), left: left.unwrap_or(false), clearance: clearance.unwrap_or(CLEARANCE), around: None };
    match a.get("action").and_then(Value::as_str).unwrap_or("list") {
        "list" => {}
        "place" => {
            let wall = a.get("wall").and_then(Value::as_u64).ok_or("wall: the id of a wall")?;
            let need = |v: Option<f64>, key: &str| v.ok_or(format!("{key}: in mm"));
            let (along, width, height) = (need(mm("along")?, "along")?, need(size("width")?, "width")?, need(size("height")?, "height")?);
            app.void_in(ElementId(wall), along, mm("sill")?.unwrap_or(0.0), width, height, form).map_err(|r| r.to_string())?;
            app.show_modelled();
        }
        "around" => {
            app.voids_around(&ids(a.get("elements")), form).map_err(|_| "elements: doors or windows of the modelled project that have no opening of their own yet")?;
            app.show_modelled();
        }
        "set" => {
            let grid = app.modeller.model.grid;
            let (width, height) = (size("width")?, size("height")?);
            let mut changed = Vec::new();
            for id in ids(a.get("elements")) {
                let Some(e) = app.modeller.model.get(id) else { return Err(format!("no element {}", id.0)) };
                let Some(mut form) = e.void_form() else { return Err(format!("{} is no opening", id.0)) };
                let Shape::Point(p) = e.shape_in_project(&grid) else { continue };
                let mut out = e.reshaped(&grid, Shape::Point(PointDef { size: glam::DVec3::new(width.unwrap_or(p.size.x), p.size.y, height.unwrap_or(p.size.z)), ..p }));
                form.draft = draft.unwrap_or(form.draft);
                form.left = left.unwrap_or(form.left);
                form.clearance = clearance.unwrap_or(form.clearance);
                match a.get("around") {
                    Some(Value::Null) => form.around = None,
                    Some(v) => form.around = Some(v.as_u64().map(ElementId).ok_or("around: the id of a door or a window, or null")?),
                    None => {}
                }
                out.void = Some(form);
                changed.push(out);
            }
            if changed.is_empty() {
                return Err("elements: the ids of the openings to change".into());
            }
            app.modeller.model.edit_connected(changed, &[]).map_err(|r| r.to_string())?;
            app.show_modelled();
        }
        other => return Err(format!("unknown action {other}: list, place, around or set")),
    }
    Ok(json!({ "openings": listed(app) }))
}
