//! The command `openings` of the Modeller: the openings (sparingen) of the modelled project that
//! are elements of their own (see `bim_core::void`).

use crate::app::App;
use bim_core::element::PointDef;
use bim_core::{ElementId, Shape, VoidForm};
use serde_json::{json, Value};
use suite_modeller::voids::CLEARANCE;
use suite_modeller::VoidsExt;

type Answer = Result<Value, String>;

/// The ids in a list; none when it holds something else, which would be left out in silence.
pub(super) fn ids(v: Option<&Value>) -> Result<Vec<ElementId>, String> {
    let list = match v {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(v) => v.as_array().ok_or("elements: a list of ids")?,
    };
    list.iter().map(|id| id.as_u64().map(ElementId).ok_or_else(|| format!("elements: {id} is no id of an element"))).collect()
}

fn listed(app: &App) -> Value {
    let model = &app.modeller.model;
    let mm = |v: f64| (v * 10_000.0).round() / 10.0;
    model
        .iter()
        .filter_map(|e| {
            let form = e.void_form()?;
            let Shape::Point(p) = e.shape_in_project(&model.grid) else { return None };
            let walls: Vec<u64> = model.iter().filter(|w| model.lies_in(w, e) || model.cutting_openings(w).iter().any(|(id, _)| *id == e.id)).map(|w| w.id.0).collect();
            Some(json!({ "id": e.id.0, "name": e.name, "at": p.at.to_array(), "in": if form.lying { "floor" } else { "wall" }, "round": form.round, "width": mm(p.size.x), "height": mm(if form.lying { p.size.y } else { p.size.z }), "length": mm(form.through(p.size)), "draft": mm(form.draft), "draft_degrees": form.angle(form.through(p.size)).to_degrees(), "wide": match (form.lying, form.left) { (false, true) => "inside", (false, false) => "outside", (true, true) => "underside", (true, false) => "top" }, "clearance": mm(form.clearance), "around": form.around.map(|f| f.0), "walls": walls }))
        })
        .collect()
}

/// `action`: `list` (without one); `place` (`wall`, `along`, `sill`, `width`, `height`, or `floor` with
/// `x` and `y` of its middle, in metres, and `round`: its width is its diameter); `around`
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
        Some("inside" | "underside") => Some(true),
        Some("outside" | "top") => Some(false),
        Some(_) => return Err("wide: inside or outside, of one in a floor underside or top".into()),
    };
    let (draft, clearance) = (mm("draft")?, mm("clearance")?);
    let form = VoidForm { draft: draft.unwrap_or(0.0), left: left.unwrap_or(false), clearance: clearance.unwrap_or(CLEARANCE), round: a.get("round").and_then(Value::as_bool).unwrap_or(false), ..Default::default() };
    match a.get("action").and_then(Value::as_str).unwrap_or("list") {
        "list" => {}
        "place" => {
            let need = |v: Option<f64>, key: &str| v.ok_or(format!("{key}: in mm"));
            if let Some(floor) = a.get("floor").filter(|v| !v.is_null()) {
                let floor = floor.as_u64().ok_or("floor: the id of a level slab")?;
                let at = |key: &str| a.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or(format!("{key}: of the middle of the opening, in metres"));
                let width = need(size("width")?, "width")?;
                let length = if form.round { width } else { need(size("height")?, "height")? };
                app.void_through(ElementId(floor), glam::DVec2::new(at("x")?, at("y")?), glam::DVec2::new(width, length), form).map_err(|r| r.to_string())?;
                app.show_modelled();
                return Ok(super::paged_in(json!({ "openings": listed(app) }), "openings", a));
            }
            let wall = a.get("wall").and_then(Value::as_u64).ok_or("wall: the id of a wall, or floor: that of a level slab")?;
            let (along, width, height) = (need(mm("along")?, "along")?, need(size("width")?, "width")?, if form.round { size("width")?.unwrap_or_default() } else { need(size("height")?, "height")? });
            app.void_in(ElementId(wall), along, mm("sill")?.unwrap_or(0.0), width, height, form).map_err(|r| r.to_string())?;
            app.show_modelled();
        }
        "around" => {
            app.voids_around(&ids(a.get("elements"))?, form).map_err(|_| "elements: doors or windows of the modelled project that have no opening of their own yet")?;
            app.show_modelled();
        }
        "set" => {
            let grid = app.modeller.model.grid;
            let (width, height) = (size("width")?, size("height")?);
            let mut changed = Vec::new();
            for id in ids(a.get("elements"))? {
                let Some(e) = app.modeller.model.get(id) else { return Err(format!("no element {}", id.0)) };
                let Some(mut form) = e.void_form() else { return Err(format!("{} is no opening", id.0)) };
                let Shape::Point(p) = e.shape_in_project(&grid) else { continue };
                let mut out = e.reshaped(&grid, Shape::Point(PointDef { size: if form.lying { glam::DVec3::new(width.unwrap_or(p.size.x), height.unwrap_or(p.size.y), p.size.z) } else { glam::DVec3::new(width.unwrap_or(p.size.x), p.size.y, height.unwrap_or(p.size.z)) }, ..p }));
                form.round = a.get("round").and_then(Value::as_bool).unwrap_or(form.round);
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
    Ok(super::paged_in(json!({ "openings": listed(app) }), "openings", a))
}
