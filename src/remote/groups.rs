//! The commands `groups` and `reinforce` of the Modeller: the groups and assemblies of the
//! modelled project (see `bim_core::group`), and the nets of its slabs and walls.

use crate::app::App;
use bim_core::reinforcement::{Net, Nets};
use bim_core::element::{PlanarDef, PlanarForm};
use bim_core::{ElementId, Shape};
use serde_json::{json, Value};
use suite_modeller::GroupsExt;
use super::openings::ids;

type Answer = Result<Value, String>;


fn listed(app: &App) -> Value {
    app.modeller.model.groups().iter().map(|g| json!({ "id": g.id, "name": g.name, "elements": g.members.iter().map(|m| m.0).collect::<Vec<_>>(), "assembly": g.assembly, "mark": g.mark, "origin": g.origin.map(|o| o.to_array()) })).collect()
}

/// `action`: `list` (without one); `make` (`elements`: the ids of modelled elements, `name`);
/// `add` and `remove` (`group`, `elements`); `ungroup`, `select` and `drawing` (`group`);
/// `rename` (`group`, `name`); `assembly` (`group`, `on`); `mark` (`group`, `mark`). Each is one
/// step to take back. `origin` (`group`, `at`: [x, y, z] in metres, or null for its middle) puts
/// its origin elsewhere, and `turn` (`group`, `axis`: x, y or z, `degrees`) turns it about it.
/// Answers with the groups as they are then; `drawing` also with the sheet
/// that shows.
pub fn groups(app: &mut App, a: &Value) -> Answer {
    let action = a.get("action").and_then(Value::as_str).unwrap_or("list");
    let group = || a.get("group").and_then(Value::as_u64).filter(|id| app.modeller.model.group(*id).is_some()).ok_or("group: the id of a group of the model (see action list)".to_string());
    let refused = |app: &App| app.modeller.refusal.map(|r| r.to_string());
    match action {
        "list" => {}
        "make" => {
            let elements = ids(a.get("elements"))?;
            let id = app.modeller.model.add_group(a.get("name").and_then(Value::as_str).unwrap_or(""), &elements).map_err(|_| "elements: the ids of modelled elements (see find_elements)".to_string())?;
            let members = app.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
            app.show_modelled();
            app.select_modelled_group(&members);
        }
        "add" | "remove" => {
            let (id, elements) = (group()?, ids(a.get("elements"))?);
            // one that is not there, or in no group, would be left out in silence
            if elements.is_empty() || elements.iter().any(|id| app.modeller.model.get(*id).is_none()) {
                return Err("elements: the ids of modelled elements (see find_elements)".into());
            }
            let done = if action == "add" { app.modeller.model.add_to_group(id, &elements) } else { app.modeller.model.remove_from_group(id, &elements) };
            done.map_err(|_| "no such group".to_string())?;
            let members = app.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
            app.show_modelled();
            app.select_modelled_group(&members);
        }
        "ungroup" => {
            let id = group()?;
            let members = app.modeller.model.remove_group(id).map(|g| g.members).unwrap_or_default();
            app.show_modelled();
            app.select_modelled_group(&members);
        }
        "select" => {
            let members = app.modeller.model.group(group()?).map(|g| g.members.clone()).unwrap_or_default();
            app.select_modelled_group(&members);
        }
        "rename" => {
            let id = group()?;
            app.rename_group(id, a.get("name").and_then(Value::as_str).ok_or("name required")?);
        }
        "assembly" => {
            let id = group()?;
            app.set_group_assembly(id, a.get("on").and_then(Value::as_bool).unwrap_or(true));
        }
        "mark" => {
            let id = group()?;
            app.set_group_mark(id, a.get("mark").and_then(Value::as_str).ok_or("mark required")?);
            if let Some(why) = refused(app) {
                return Err(why);
            }
        }
        "origin" => {
            let id = group()?;
            let at = match a.get("at") {
                None | Some(Value::Null) => None,
                Some(v) => Some(serde_json::from_value::<[f64; 3]>(v.clone()).map_err(|_| "at: [x, y, z] in metres, or null".to_string())?.into()),
            };
            app.set_group_origin(id, at);
        }
        "turn" => {
            use suite_modeller::{gizmo::GizmoExt, transform::{Map, TransformExt}};
            let id = group()?;
            let degrees = a.get("degrees").and_then(Value::as_f64).filter(|d| d.is_finite()).ok_or("degrees required")?;
            let axis = match a.get("axis").and_then(Value::as_str).unwrap_or("z") {
                "x" => glam::DVec3::X,
                "y" => glam::DVec3::Y,
                "z" => glam::DVec3::Z,
                _ => return Err("axis: x, y or z".into()),
            };
            let members = app.modeller.model.group(id).map(|g| g.members.clone()).unwrap_or_default();
            app.select_modelled_group(&members);
            let about = app.gizmo_middle().ok_or("the group does not show")?;
            app.transform_elements(&members, &Map::turn(axis, about, degrees.to_radians()), false);
            if let Some(why) = refused(app) {
                return Err(why);
            }
        }
        "drawing" => {
            let id = group()?;
            app.assembly_drawing(id, crate::app::widgets::standalone_language());
            return Ok(json!({ "groups": listed(app), "sheets": app.document.sheets().iter().map(|s| s.name.clone()).collect::<Vec<_>>() }));
        }
        other => return Err(format!("groups: unknown action {other} (list, make, add, remove, ungroup, select, rename, assembly, mark, origin, turn, drawing)")),
    }
    Ok(super::paged_in(json!({ "groups": listed(app) }), "groups", a))
}

/// Gives the slabs and walls `elements` (ids of modelled elements) their nets, or with
/// `on: false` takes them away, in one step: `cover`, and `bottom` and `top` as
/// `[diameter, spacing]`, all in mm (`top: null` for one net only; a wall's bottom net is the
/// one in its left face). Without sizes: the usual nets. Answers with how many were changed and
/// which were no slab or wall.
pub fn reinforce(app: &mut App, a: &Value) -> Answer {
    let elements = ids(a.get("elements"))?;
    if elements.is_empty() {
        return Err("elements: the ids of the slabs and walls to reinforce".into());
    }
    // what the starters and the hairpins are for: starters, or a starter net
    let sort = |v: Option<&Value>| -> Result<Option<bim_core::reinforcement::BarSort>, String> {
        let Some(key) = v.and_then(|o| o.get("sort")).and_then(Value::as_str) else { return Ok(None) };
        bim_core::reinforcement::BarSort::from_key(key).map(Some).ok_or_else(|| format!("sort: one of {}", bim_core::reinforcement::BarSort::ALL.map(|s| s.key()).join(", ")))
    };
    let (starter_sort, hairpin_sort) = (sort(a.get("starters"))?, sort(a.get("hairpins"))?);
    let on = a.get("on").and_then(Value::as_bool).unwrap_or(true);
    let mm = |v: &Value| v.as_f64().filter(|n| n.is_finite() && *n > 0.0).map(|n| n / 1000.0);
    if let Some(cover) = a.get("cover").filter(|v| !v.is_null()) {
        mm(cover).ok_or("cover: in mm, above 0")?;
    }
    let net = |v: Option<&Value>| -> Option<Net> {
        let pair = v?.as_array().filter(|p| p.len() == 2)?;
        Some(Net { diameter: mm(&pair[0])?, spacing: mm(&pair[1])? })
    };
    // what is not given stays as the element has it (the usual nets when it has none)
    let top = match a.get("top") {
        Some(Value::Null) => Some(None),
        Some(given) => Some(Some(net(Some(given)).ok_or("top: [diameter, spacing] in mm, or null for one net only")?)),
        None => None,
    };
    if let Some(bottom) = a.get("bottom").filter(|v| !v.is_null()) {
        net(Some(bottom)).ok_or("bottom: [diameter, spacing] in mm")?;
    }
    let nets = |had: Option<Nets>| {
        let had = had.unwrap_or_default();
        Nets { cover: a.get("cover").and_then(mm).or(had.cover), bottom: net(a.get("bottom")).unwrap_or(had.bottom), top: top.unwrap_or(had.top), cages: had.cages }
    };
    // the bars that tie a wall to its slab: starters along its foot, hairpins over its head
    let size = |v: Option<&Value>, key: &str| v.and_then(|o| o.get(key)).and_then(mm);
    let starters = a.get("starters").map(|s| -> Result<(f64, f64, f64, f64, Option<bool>), String> {
        let side = match s.get("side").and_then(Value::as_str) {
            None => None,
            Some("left") => Some(true),
            Some("right") => Some(false),
            Some(_) => return Err("starters.side: left or right".into()),
        };
        match (size(Some(s), "diameter"), size(Some(s), "spacing"), size(Some(s), "up"), size(Some(s), "in")) {
            (Some(d), Some(h), Some(up), Some(into)) => Ok((d, h, up, into, side)),
            _ => Err("starters: { diameter, spacing, up, in, side } in mm, side left or right".into()),
        }
    });
    let starters = starters.transpose()?;
    let hairpins = a.get("hairpins").map(|s| match (size(Some(s), "diameter"), size(Some(s), "spacing"), size(Some(s), "leg")) {
        (Some(d), Some(h), Some(leg)) => Ok((d, h, leg)),
        _ => Err("hairpins: { diameter, spacing, leg } in mm"),
    });
    let hairpins = hairpins.transpose()?;
    let (mut changed, mut skipped) = (Vec::new(), Vec::new());
    for id in elements {
        match app.modeller.model.get(id) {
            Some(e) if matches!(e.shape, Shape::Planar(_)) => {
                let mut e = e.clone();
                e.nets = on.then(|| nets(e.nets));
                if !on {
                    e.extras.clear();
                }
                if on && e.nets.is_some() {
                    if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) = &e.shape {
                        use bim_core::reinforcement::Extra;
                        if let Some((diameter, spacing, up, into, side)) = starters {
                            let left = side.or_else(|| app.modeller.model.footing_of(&e).and_then(|f| f.inward_left)).unwrap_or(true);
                            e.extras.retain(|x| !matches!(x, Extra::Starters { .. }));
                            e.extras.push(Extra::Starters { diameter, spacing, up, into, left, floor: 0, sort: starter_sort });
                        }
                        if let Some((diameter, spacing, leg)) = hairpins {
                            e.extras.retain(|x| !matches!(x, Extra::HeadHairpins { .. }));
                            e.extras.push(Extra::HeadHairpins { diameter, spacing, leg, sort: hairpin_sort });
                        }
                        if let (Some(n), Shape::Planar(def)) = (&e.nets, &e.shape) {
                            n.bent(def, &app.modeller.model.openings_of(e.id), &e.extras, &app.modeller.model.footings_of(&e), &e.covers()).map_err(|r| format!("wall {}: {r}", e.id.0))?;
                        }
                    }
                }
                changed.push(e);
            }
            _ => skipped.push(id.0),
        }
    }
    if changed.is_empty() {
        return Err("none of the elements is a slab or a wall of the modelled project".into());
    }
    let count = changed.len();
    app.modeller.model.edit_connected(changed, &[]).map_err(|r| r.to_string())?;
    app.show_modelled();
    Ok(json!({ "changed": count, "skipped": skipped }))
}
