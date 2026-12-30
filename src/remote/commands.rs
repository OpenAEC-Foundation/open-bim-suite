//! Every command of the suite under its fixed name, `group.name`, as every OpenAEC tool lists its
//! own (`openaec/GIDS.md`): the screen, the command line, an AI assistant and other programs run
//! the same ones. A name stays for good; scripts use it. What a command does and takes is said
//! where it is carried out (`mcp.rs`); here it gets its name, its other words and a closed list of
//! parameters.

use super::{mcp, LATER};
use openaec_command::Command;
use serde_json::{json, Value};

/// The fixed name of each command, and the name it has inside the app.
pub const NAMES: &[(&str, &str)] = &[
    // every OpenAEC tool has these
    ("file.new", "new_project"),
    ("file.open", "open_file"),
    ("file.save", "save_file"),
    ("document.inspect", "get_state"),
    ("document.preview", "preview"),
    ("app.screenshot", "screenshot"),
    ("app.folders", "folders"),
    ("edit.undo", "undo"),
    ("edit.redo", "redo"),
    // the window
    ("app.show", "show"),
    ("app.button", "ui_button"),
    ("app.cancel", "cancel"),
    ("ui.controls", "ui_controls"),
    ("ui.select", "ui_select"),
    ("ui.wheel", "ui_wheel"),
    ("ui.press", "ui_press"),
    ("ui.type", "ui_type"),
    ("ui.key", "ui_key"),
    ("pointer.hover", "hover"),
    ("pointer.rightClick", "right_click"),
    ("pointer.drag", "drag"),
    ("pointer.dragHandle", "drag_handle"),
    // the open files
    ("file.models", "list_models"),
    ("file.show", "set_model_visibility"),
    ("file.opacity", "model_opacity"),
    ("file.place", "place_model"),
    ("project.info", "get_project_info"),
    ("layer.list", "list_layers"),
    ("layer.show", "set_layer_visibility"),
    // the 3D view
    ("view.fit", "zoom_to"),
    ("view.set", "set_view"),
    ("view.camera", "set_camera"),
    ("view.navigate", "navigate"),
    ("view.pick", "pick"),
    ("view.display", "set_display"),
    ("view.explode", "explode"),
    ("view.list", "list_views"),
    ("view.apply", "apply_view"),
    ("view.patterns", "surface_patterns"),
    ("view.remarks", "remarks"),
    ("section.box", "section_box"),
    ("section.plane", "section_plane"),
    ("measure.distance", "measure_distance"),
    ("measure.angle", "measure_angle"),
    ("measure.between", "measure_between_elements"),
    ("measure.clear", "clear_measurements"),
    // the elements
    ("element.find", "find_elements"),
    ("element.get", "get_element"),
    ("element.mesh", "element_mesh"),
    ("element.select", "select"),
    ("element.hide", "hide_elements"),
    ("element.isolate", "isolate_elements"),
    ("element.showAll", "show_all_elements"),
    ("element.color", "color_elements"),
    ("schedule.list", "list_schedules"),
    ("schedule.get", "get_schedule"),
    // drawings and sheets
    ("sheet.list", "list_sheets"),
    ("sheet.get", "get_sheet"),
    ("sheet.export", "export_sheets"),
    ("sheet.place", "place_view"),
    ("drawing.manage", "drawings"),
    ("drawing.open", "open_drawing"),
    ("drawing.click", "click_drawing"),
    ("drawing.export", "export_drawing"),
    ("drawing.hatch", "hatch_standard"),
    ("drawing.elements", "element_drawings"),
    ("underlay.manage", "underlays"),
    // the Modeller
    ("model.run", "model_run"),
    ("model.reinforce", "reinforce"),
    ("tool.point", "place_model_point"),
    ("tool.cursor", "place_cursor"),
    ("tool.type", "tool_type"),
    ("tool.option", "tool_option"),
    ("sketch.line", "sketch_line"),
    ("mep.points", "place_service_points"),
    ("mep.runs", "place_service_runs"),
    ("mep.report", "pressure_report"),
    ("energy.model", "energy_model"),
    ("group.manage", "groups"),
    ("numbering.manage", "numbering"),
    ("opening.manage", "openings"),
    ("option.manage", "modeller_options"),
    ("foundation.aids", "construction_aids"),
    // structure
    ("structural.list", "list_structural"),
    ("structural.issues", "get_structural_issues"),
    ("structural.get", "get_structural_element"),
    ("structural.find", "find_structural"),
    ("structural.results", "analysis"),
    // the surroundings
    ("gis.location", "set_gis_location"),
    ("gis.map", "load_map"),
    ("gis.surroundings", "load_surroundings"),
    // point clouds
    ("pointcloud.edit", "edit_points"),
    ("pointcloud.compare", "collab_cloud"),
    // the Validator and the Collaborator
    ("validator.state", "collab_state"),
    ("rules.manage", "collab_rules"),
    ("rules.views", "collab_views"),
    ("check.run", "collab_check"),
    ("clash.manage", "collab_clashes"),
    ("clash.pairs", "clash_pairs"),
    ("issue.manage", "collab_issue"),
    ("issue.bcf", "collab_bcf"),
    ("issue.server", "collab_server"),
    ("issue.share", "collab_share"),
    ("report.house", "collab_house"),
    ("report.save", "collab_export"),
    ("colour.byProperty", "collab_colours"),
    ("selection.sets", "collab_sets"),
    ("classification.manage", "collab_classification"),
    ("takeoff.make", "collab_takeoff"),
    ("version.compare", "collab_compare"),
    ("ifc.validate", "validate_ifc"),
    ("ifc.optimize", "optimize_ifc"),
];

/// Other English words people use for a command, which are in neither its name nor what is said
/// of it. Only a search reads them.
const KEYWORDS: &[(&str, &str)] = &[
    ("model.level", "storey floor height elevation"),
    ("model.grid", "axis axes bay stramien"),
    ("model.add", "create draw build wall slab column beam roof door window stair pile footing duct pipe"),
    ("model.copy", "duplicate repeat array storey"),
    ("model.move", "shift displace offset"),
    ("model.change", "edit modify set resize thickness material"),
    ("model.delete", "remove erase"),
    ("model.list", "count inventory read"),
    ("model.types", "library catalogue profile family"),
    ("model.rooms", "spaces walls outside heat loss surfaces area volume"),
    ("model.run", "batch many building at once script"),
    ("model.reinforce", "rebar bars mesh stirrup concrete"),
    ("file.new", "create blank empty start"),
    ("file.open", "load import read ifc revit"),
    ("file.save", "write export store document ifc ifcx"),
    ("file.models", "federation linked loaded"),
    ("file.show", "visible hide federation"),
    ("file.opacity", "transparent ghost see-through"),
    ("file.place", "move rotate origin base point align"),
    ("document.inspect", "status summary info state"),
    ("document.preview", "picture image render thumbnail result"),
    ("app.screenshot", "picture image render photo capture"),
    ("app.show", "film video movie record agents"),
    ("app.folders", "directory permission allowed path"),
    ("app.button", "ribbon menu shortcut toolbar action press command"),
    ("app.cancel", "escape stop abort"),
    ("edit.undo", "revert back mistake"),
    ("edit.redo", "again repeat"),
    ("ui.controls", "widgets fields buttons accessibility tree"),
    ("ui.press", "click tap"),
    ("ui.type", "enter text input fill"),
    ("ui.key", "keyboard shortcut enter escape"),
    ("ui.select", "dropdown combo choose option"),
    ("ui.wheel", "scroll zoom"),
    ("pointer.hover", "mouse move preview"),
    ("pointer.drag", "mouse move grab"),
    ("view.fit", "zoom frame centre extents"),
    ("view.set", "top front side perspective parallel orientation"),
    ("view.camera", "eye target position look"),
    ("view.navigate", "pan rotate zoom orbit walk"),
    ("view.pick", "point click under what"),
    ("view.display", "wireframe shaded edges render mode grid"),
    ("view.explode", "pull apart exploded storeys"),
    ("view.list", "saved plans sections elevations"),
    ("view.patterns", "texture brick tile hatch"),
    ("view.remarks", "pin note comment marker"),
    ("section.box", "crop clip cut"),
    ("section.plane", "clip cut slice"),
    ("measure.distance", "length ruler dimension"),
    ("measure.between", "clearance gap nearest"),
    ("element.find", "search filter query where"),
    ("element.get", "properties parameters volume area size"),
    ("element.mesh", "geometry triangles vertices faces shape"),
    ("element.select", "highlight pick choose"),
    ("element.hide", "invisible"),
    ("element.showAll", "unhide reveal"),
    ("element.color", "paint highlight gradient"),
    ("project.info", "rooms levels storeys address phases"),
    ("layer.show", "category hide isolate"),
    ("schedule.get", "table rows quantities"),
    ("sheet.export", "pdf print plot paper"),
    ("sheet.place", "viewport layout"),
    ("drawing.manage", "dimension label tag text detail annotate layout title block floor plan"),
    ("drawing.open", "floor plan section elevation tab"),
    ("drawing.export", "pdf svg dxf dwg print plot"),
    ("drawing.hatch", "pattern fill"),
    ("drawing.elements", "shop workshop fabrication pdf"),
    ("underlay.manage", "background trace pdf dwg"),
    ("opening.manage", "hole recess penetration"),
    ("numbering.manage", "mark tag sequence"),
    ("group.manage", "block assembly prefab"),
    ("option.manage", "alternative variant scenario"),
    ("mep.runs", "duct pipe cable services"),
    ("mep.points", "sanitary radiator fixture equipment"),
    ("mep.report", "pressure loss flow friction duct pipe pdf"),
    ("energy.model", "heat loss transmission u-value thermal rooms ifcx export"),
    ("gis.location", "coordinates address rd georeference"),
    ("gis.map", "aerial satellite background"),
    ("gis.surroundings", "context buildings terrain neighbourhood"),
    ("structural.results", "forces moments deflection diagram"),
    ("issue.manage", "remark comment topic bcf"),
    ("clash.manage", "collision interference overlap detection"),
    ("check.run", "validate verify quality rules ids"),
    ("takeoff.make", "quantities quantity bill schedule excel"),
    ("version.compare", "difference changed revision"),
    ("report.save", "export html csv pdf summary"),
    ("ifc.validate", "check verify rules ids"),
    ("ifc.optimize", "compress smaller compact"),
];

/// The other words people use for the command with fixed name `id`, apart by a space.
pub fn words_of(id: &str) -> &'static str {
    KEYWORDS.iter().find(|(name, _)| *name == id).map_or("", |(_, words)| words)
}

/// The name inside the app of the command with fixed name `id`. None for a modelling command
/// (`model.add`), which goes into the model by the list ([`mcp::model_commands`]), and for a
/// button ([`button`]).
pub fn plain(id: &str) -> Option<&'static str> {
    NAMES.iter().find(|(name, _)| *name == id).map(|(_, plain)| *plain)
}

/// How command `plain` is called by who asks for it: by its fixed name.
pub fn said(plain: &str) -> &str {
    NAMES.iter().find(|(_, name)| *name == plain).map_or(plain, |(id, _)| id)
}

/// The fixed name of a button as a command: `file.save-as` is `file.saveAs`. A name begins with a
/// letter: `view.3d` is `view.view3d`.
pub fn of_button(id: &str) -> String {
    let id = match id.split_once('.') {
        Some((group, name)) if name.starts_with(|c: char| c.is_ascii_digit()) => format!("{group}.{group}{name}"),
        _ => id.to_string(),
    };
    let mut out = String::with_capacity(id.len());
    let mut up = false;
    for c in id.chars() {
        match c {
            '-' | '_' => up = true,
            c if up => {
                out.extend(c.to_uppercase());
                up = false;
            }
            c => out.push(c),
        }
    }
    out
}

/// The buttons of the window that are commands of their own: those that are no command yet under
/// the same name (`file.save` is the command, whoever gives it).
fn buttons() -> &'static [(String, crate::shell::Button)] {
    static ALL: std::sync::OnceLock<Vec<(String, crate::shell::Button)>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let models: Vec<String> = mcp::model_commands().iter().filter_map(|c| c["name"].as_str().map(str::to_string)).collect();
        crate::shell::every_button().into_iter().map(|b| (of_button(b.id), b)).filter(|(id, _)| plain(id).is_none() && !models.contains(id)).collect()
    })
}

/// The button behind the command with fixed name `id`, by its name in the window.
pub fn button(id: &str) -> Option<&'static str> {
    buttons().iter().find(|(name, _)| name == id).map(|(_, button)| button.id)
}

/// Carries out command `id` with `params`: `place` puts the files it names where they may be (or
/// refuses), `call` hands the command, under its name inside the app, to the app. A modelling
/// command goes into the model by the list, here a list of one; a picture comes back as one for an
/// assistant.
pub fn carry(id: &str, params: &Value, place: &dyn Fn(&str, &mut Value) -> Result<(), String>, call: &mut dyn FnMut(&str, &Value) -> Result<Value, String>) -> Result<Value, String> {
    let mut args = if params.is_object() { params.clone() } else { json!({}) };
    let mut result = match plain(id) {
        Some(plain) => {
            place(plain, &mut args)?;
            call(plain, &args)?
        }
        None if id.starts_with("model.") => {
            let name = args.as_object_mut().and_then(|a| a.remove("as"));
            let mut one = json!({ "id": id, "params": args });
            if let Some(name) = name {
                one["as"] = name;
            }
            let mut done = call("model_run", &json!({ "commands": [one], LATER: true }))?;
            match done.as_object_mut().and_then(|d| d.remove("results")) {
                Some(Value::Array(mut each)) if each.len() == 1 => {
                    let mut first = each.remove(0);
                    if let (Some(joins), Some(first)) = (done.get("joins"), first.as_object_mut()) {
                        first.insert("joins".into(), joins.clone());
                    }
                    first
                }
                Some(other) => json!({ "results": other }),
                None => done,
            }
        }
        None => match button(id) {
            // a button of the window: pressed, as a click on it or its shortcut does
            Some(button) => {
                args["id"] = json!(button);
                place("ui_button", &mut args)?;
                call("ui_button", &args)?
            }
            None => return Err(format!("there is no command {id}")),
        },
    };
    if let Some(Value::String(data)) = result.as_object_mut().and_then(|r| r.remove("png_base64")) {
        result["image"] = json!({ "data": data, "mediaType": "image/png" });
    }
    Ok(result)
}

/// The text of a command with the names inside the app replaced by the fixed ones.
pub fn renamed(text: &str) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut names: Vec<(&str, &str)> = NAMES.iter().map(|(id, plain)| (*plain, *id)).collect();
    names.extend([("command_run", "suite_command_run"), ("command_list", "suite_command_search")]);
    // (the longest first: `select` is in `ui_select`; a name is a whole word, with `_` in it or not)
    names.retain(|(plain, _)| plain.contains('_'));
    names.sort_by_key(|(plain, _)| std::cmp::Reverse(plain.len()));
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'text: while !rest.is_empty() {
        let starts = out.chars().next_back().is_none_or(|c| !word(c) && c != '.');
        if starts {
            for (plain, id) in &names {
                if let Some(after) = rest.strip_prefix(plain) {
                    if after.chars().next().is_none_or(|c| !word(c)) {
                        out.push_str(id);
                        rest = after;
                        continue 'text;
                    }
                }
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The parameters of a command as a closed list: a name it does not know is refused, and every
/// parameter says of what kind it is (one that takes more than one kind says each).
fn closed(mut schema: Value) -> Value {
    schema["type"] = json!("object");
    schema["additionalProperties"] = json!(false);
    if !schema["properties"].is_object() {
        schema["properties"] = json!({});
    }
    for (_, of) in schema["properties"].as_object_mut().into_iter().flatten() {
        let said = ["type", "enum", "anyOf", "oneOf"].iter().any(|k| of.get(*k).is_some());
        if !said {
            of["type"] = if of.get("items").is_some() { json!("array") } else if of.get("properties").is_some() { json!("object") } else { json!(["string", "number", "boolean", "array", "object"]) };
        }
        if let Some(text) = of["description"].as_str().map(renamed) {
            of["description"] = json!(text);
        }
    }
    if schema["required"].as_array().is_some_and(Vec::is_empty) {
        if let Some(schema) = schema.as_object_mut() {
            schema.remove("required");
        }
    }
    schema
}

/// Every command of the suite, as the command line, an assistant and the API list them.
pub fn list() -> Vec<Command> {
    let named = "A name for the elements this command makes; a later model.* command names them as \"$name\" (all) or \"$name.0\" (the first).";
    let mut all: Vec<Command> = Vec::new();
    let mut add = |id: &str, tool: &Value, models: bool| {
        let mut params = closed(tool["inputSchema"].clone());
        if models {
            params["properties"]["as"] = json!({ "type": "string", "description": named });
        }
        all.push(Command {
            id: id.to_string(),
            description: renamed(tool["description"].as_str().unwrap_or_default()),
            params,
            needs_app: false,
            changes: tool["annotations"]["readOnlyHint"] != true,
            keywords: KEYWORDS.iter().find(|(name, _)| *name == id).map(|(_, words)| words.split(' ').map(str::to_string).collect()).unwrap_or_default(),
        });
    };
    for tool in mcp::model_commands() {
        add(tool["name"].as_str().unwrap_or_default(), &tool, true);
    }
    let tools = mcp::tools();
    for (id, plain) in NAMES {
        if let Some(tool) = tools.iter().find(|t| t["name"] == *plain) {
            add(id, tool, false);
        }
    }
    drop(add);
    // every button and shortcut of the window, by the name it has there
    for (id, button) in buttons() {
        let mut command = Command::new(id, &format!("{}. A button of the window ({}): it does what a click on it does, on what is open and selected.", button.about, button.id));
        // found by where it stands too: the products it is a button of
        command.keywords = ["ribbon", "toolbar", "shortcut"].into_iter().chain(button.products.iter().copied()).map(str::to_string).collect();
        if button.asks {
            command = command
                .param("file_path", json!({ "type": "string", "description": "The file it would ask for in a window." }))
                .param("overwrite", json!({ "type": "boolean", "description": "Replace that file when it is there." }));
        }
        all.push(command.changes());
    }
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_one_fixed_name_and_a_closed_list_of_parameters() {
        let all = list();
        // nothing the app can do is left without a name
        let unnamed: Vec<String> = mcp::tools().iter().filter_map(|t| t["name"].as_str().map(str::to_string)).filter(|n| !matches!(n.as_str(), "command_list" | "command_run") && !NAMES.iter().any(|(_, plain)| plain == n)).collect();
        assert!(unnamed.is_empty(), "{unnamed:?}");
        assert_eq!(all.len(), NAMES.len() + mcp::model_commands().len() + buttons().len());
        // every button and shortcut of the window is a command, under its own name or as one that was there
        let every = crate::shell::every_button();
        assert!(every.len() > 150, "{}", every.len());
        for b in &every {
            assert!(all.iter().any(|c| c.id == of_button(b.id)), "{}", b.id);
        }
        assert_eq!((of_button("file.save-as"), button("file.saveAs"), button("file.save"), button("view.wireframe")), ("file.saveAs".to_string(), Some("file.save-as"), None, Some("view.wireframe")));
        assert_eq!((of_button("view.3d"), button("view.view3d")), ("view.view3d".to_string(), Some("view.3d")));
        let named = |text: &str| {
            let (group, name) = text.split_once('.').unwrap_or_default();
            let lower = |c: char| c.is_ascii_lowercase();
            group.starts_with(lower) && name.starts_with(lower) && group.chars().chain(name.chars()).all(|c| c.is_ascii_alphanumeric())
        };
        let mut ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
        assert!(ids.iter().all(|id| named(id)), "{ids:?}");
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        for must in ["app.folders", "app.screenshot", "document.inspect", "document.preview", "file.new", "file.open", "file.save", "edit.undo"] {
            assert!(ids.contains(&must), "{must}");
        }
        for c in &all {
            assert!(!c.description.is_empty(), "{}", c.id);
            assert_eq!((c.params["type"].as_str(), c.params["additionalProperties"].as_bool()), (Some("object"), Some(false)), "{}", c.id);
            for (name, of) in c.params["properties"].as_object().unwrap() {
                assert!(["type", "enum", "anyOf", "oneOf"].iter().any(|k| of.get(*k).is_some()), "{}.{name}", c.id);
            }
        }
        // more than half are found by other words too, and none of the words is for a command that is not there
        assert!(all.iter().filter(|c| !c.keywords.is_empty()).count() * 2 >= all.len());
        assert!(KEYWORDS.iter().all(|(id, _)| ids.contains(id)), "{:?}", KEYWORDS.iter().map(|k| k.0).filter(|id| !ids.contains(id)).collect::<Vec<_>>());
        // what reads the model says so, what changes it too
        let of = |id: &str| all.iter().find(|c| c.id == id).unwrap();
        assert!(!of("document.inspect").changes && of("file.save").changes && of("model.add").changes && !of("model.list").changes);
        assert_eq!((plain("file.save"), plain("model.add"), plain("clash.manage")), (Some("save_file"), None, Some("collab_clashes")));
    }

    #[test]
    fn no_command_needs_the_window() {
        // the suite draws its window without a screen too, so every command works in a session of
        // its own; one that does need the open app may only be about the screen itself, and says so
        let all = list();
        let needs: Vec<&str> = all.iter().filter(|c| c.needs_app && !["ui.", "pointer.", "app."].iter().any(|g| c.id.starts_with(g))).map(|c| c.id.as_str()).collect();
        assert!(needs.is_empty(), "{needs:?}");
        // an assistant that reaches the app itself is told the same
        for told in mcp::catalog(None) {
            let command = all.iter().find(|c| told["id"] == c.id.as_str());
            assert_eq!(command.map(|c| c.needs_app), told["needsApp"].as_bool(), "{}", told["id"]);
        }
    }

    #[test]
    fn what_is_said_of_a_command_names_the_others_by_their_fixed_names() {
        assert_eq!(renamed("Show what hide_elements or isolate_elements hid; see get_state."), "Show what element.hide or element.isolate hid; see document.inspect.");
        // a word that only holds a name, or a name that is a common word, stays
        assert_eq!(renamed("my_get_state and select it, get_state_now"), "my_get_state and select it, get_state_now");
        assert_eq!(renamed("run with command_run; ui_select lists"), "run with suite_command_run; ui.select lists");
        let all = list();
        let said: String = all.iter().map(|c| c.description.as_str()).collect::<Vec<_>>().join(" ");
        for (_, plain) in NAMES.iter().filter(|(_, plain)| plain.contains('_')) {
            let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let alone = said.match_indices(plain).any(|(at, _)| !said[..at].ends_with(word) && !said[at + plain.len()..].starts_with(word));
            assert!(!alone, "{plain}");
        }
    }
}
