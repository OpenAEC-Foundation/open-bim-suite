//! The command `numbering`: marks by a rule for the elements shown (see `bim_core::numbering`),
//! worked out for any file, and written into the elements of the modelled project.

use crate::app::App;
use bim_core::numbering::{doubles, Item, Rule};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use suite_modeller::NumberingExt;

type Answer = Result<Value, String>;

/// The rule asked for: `rule` as it is given, else the one the project keeps as `name`, else the
/// usual one.
fn rule_of(app: &App, a: &Value) -> Result<Rule, String> {
    match (a.get("rule"), a.get("name").and_then(Value::as_str)) {
        (Some(given), name) => {
            let mut given = given.clone();
            if let (Some(o), Some(name)) = (given.as_object_mut(), name) {
                o.insert("name".into(), name.into());
            }
            if let Some(o) = given.as_object_mut() {
                o.entry("name").or_insert("".into());
            }
            serde_json::from_value(given).map_err(|e| format!("rule: {e}"))
        }
        (None, Some(name)) => app.modeller.model.numberings().iter().find(|r| r.name == name).cloned().ok_or(format!("no numbering named {name}")),
        (None, None) => Ok(Rule::default()),
    }
}

pub fn numbering(app: &mut App, a: &Value) -> Answer {
    let action = a.get("action").and_then(Value::as_str).unwrap_or("list");
    let listed = |app: &App| json!({ "numberings": app.modeller.model.numberings() });
    match action {
        "list" => Ok(listed(app)),
        "keep" => {
            let rule = rule_of(app, a)?;
            if rule.name.trim().is_empty() {
                return Err("name: what the numbering is called".into());
            }
            let was = rule.name.clone();
            app.modeller.model.keep_numbering(rule, Some(&was));
            app.show_modelled();
            Ok(listed(app))
        }
        "remove" => {
            let name = a.get("name").and_then(Value::as_str).ok_or("name is required")?;
            if !app.modeller.model.remove_numbering(name) {
                return Err(format!("no numbering named {name}"));
            }
            app.show_modelled();
            Ok(listed(app))
        }
        "preview" | "apply" => {
            let rule = rule_of(app, a)?;
            let ids: Option<HashSet<u64>> = a.get("elements").and_then(Value::as_array).map(|l| l.iter().filter_map(super::id_of).collect());
            let in_sight = a.get("shown").and_then(Value::as_bool).unwrap_or(false);
            let mut all = app.numbering_items(None, in_sight);
            if rule.equal {
                let own: HashMap<u64, bim_core::ElementId> = app.modeller.model.iter().filter_map(|e| Some((app.shown_id(e.id)?, e.id))).collect();
                let taken = || all.iter().filter(|i| rule.takes(i)).map(|i| i.id);
                let asked = taken().filter(|id| ids.as_ref().is_none_or(|ids| ids.contains(id)));
                let alike = app.modeller.model.alike(asked.filter_map(|id| own.get(&id).copied()), taken().filter_map(|id| own.get(&id).copied()));
                for item in all.iter_mut() {
                    item.likeness = own.get(&item.id).and_then(|id| alike.get(id)).cloned().unwrap_or_default();
                }
            }
            let items: Vec<Item> = all.iter().filter(|i| ids.as_ref().is_none_or(|ids| ids.contains(&i.id))).cloned().collect();
            if action == "apply" {
                // only what is modelled here is written; its marks are one step to take back
                let own: HashMap<u64, u64> = app.modeller.model.iter().filter_map(|e| Some((app.shown_id(e.id)?, e.id.0))).collect();
                let own: Vec<Item> = items.into_iter().filter_map(|mut i| { i.id = *own.get(&i.id)?; Some(i) }).collect();
                if own.is_empty() {
                    return Err("none of the elements is one of the modelled project; preview gives the marks of any file".into());
                }
                let changed = app.apply_numbering(&rule, &own).map_err(|r| r.to_string())?;
                return Ok(json!({ "changed": changed, "elements": own.len() }));
            }
            let numbered = rule.number(&items);
            let twice = doubles(&rule, &all, &numbered);
            let by_id: HashMap<u64, &Item> = items.iter().map(|i| (i.id, i)).collect();
            let model = app.model.clone().ok_or("no model")?;
            let out: Vec<Value> = numbered
                .iter()
                .map(|n| {
                    let item = by_id[&n.id];
                    let global = model.element_props(n.id).into_iter().find(|(k, _)| ["GlobalId", "IFC GlobalId", "Id"].contains(&k.as_str())).map(|(_, v)| v);
                    json!({ "id": n.id, "globalId": global, "class": item.class, "type": item.type_name, "level": item.level, "name": item.name, "before": n.before, "after": n.after })
                })
                .collect();
            Ok(json!({ "numbered": out, "doubles": twice }))
        }
        _ => Err("action: list, preview, apply, keep or remove".into()),
    }
}
