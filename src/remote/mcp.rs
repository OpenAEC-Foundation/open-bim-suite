//! The MCP side of the viewer, shared by both ways an AI agent reaches it:
//!
//! - `open-3d-viewer-mcp`, the MCP server over stdio that an MCP client starts on the desktop;
//! - the viewer's own MCP endpoint over streamable HTTP, for the OpenAEC SuperCloud
//!   (OpenAEC-Blueprint `docs/supercloud-koppeling.md`, route B, and OpenAEC-Blueprint#61):
//!   with `OPENAEC_MCP_POORT` and `OPENAEC_MCP_GEHEIM` the viewer serves
//!   `http://<OPENAEC_MCP_ADRES>:<port>/mcp` for the internal network of its container.
//!
//! One set of tools for both: the definitions, the JSON-RPC handling and the answers are here; how
//! a command reaches the viewer (its control port, or its own command queue) is the caller's.
//!
//! Tool names: the desktop clients know them without a prefix (`open_file`, `get_state`). In the
//! SuperCloud every tool carries the prefix of the tool, `viewer3d_`, so they do not clash with
//! those of other tools in the same conversation, and the three the contract names have its
//! names: `viewer3d_open` (open a file in the work folder), `viewer3d_opslaan` (save) and
//! `viewer3d_stand` (what is open). A call is accepted under every one of these names.
//!
//! What a command takes is checked before it runs, and a search finds the best first, with the
//! code of every OpenAEC tool (`openaec_command`).

use openaec_command::Command;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// The prefix of this tool's MCP tools in the SuperCloud.
pub const PREFIX: &str = "viewer3d_";

/// The names the SuperCloud contract gives to opening, saving and the state: `<tool>_open`,
/// `<tool>_opslaan` and `<tool>_stand`.
const CONTRACT_NAMES: [(&str, &str); 3] = [("open_file", "viewer3d_open"), ("save_file", "viewer3d_opslaan"), ("get_state", "viewer3d_stand")];

const INSTRUCTIONS: &str = "Open BIM Suite shows 3D and BIM models (IFC, Revit, SketchUp, glTF, OBJ, STL, PLY). \
The scene is Z up, in metres for Revit, SketchUp and glTF. Start with open_file (or get_state to see what is open), \
then screenshot to look at the viewport. Pixel coordinates (pick, screen points in measure_* and section_plane) are \
pixels of the last viewport screenshot. Elements (BIM) have ids and properties: find them with find_elements, \
inspect with get_element (size, area, volume), highlight with select. Measurements are drawn in the viewport until \
clear_measurements. Camera and section commands land at once, so a screenshot right after shows the result.";

/// What an agent has to know to model at once, without asking for anything first.
const MODELLING: &str = "\n\nEverything is a command, run with command_run; command_list finds commands and says what they take. \
Send as many commands as you can in one command_run: a whole storey, or a whole building, in one call is much faster than a call \
per element. Modelling commands that follow one another go into the model together and are one step to take back (edit.undo); when one \
is refused none of them is kept and the error says which one and why.\n\
Modelling (the Modeller, metres and degrees, x east, y north, z up):\n\
- file.new {level}: an empty project with one level at 0\n\
- model.level {levels: [{name, elevation}]}\n\
- model.grid {x: [..], y: [..]}: numbered lines at each x, lettered lines at each y; or {lines: [{name, at: [x1,y1,x2,y2]}]}\n\
- model.add {kind, at, level, ...}. at by kind: wall, beam, duct, pipe, cable_tray, system (curtain wall, frame), stair: [x1,y1,x2,y2], a list \
of those, or a path [[x,y],...] with closed: true to go round; beams and services also take [x1,y1,z1,x2,y2,z2] for their axis. \
floor, roof, ceiling: a rectangle [x1,y1,x2,y2], an outline [[x,y],...], or a list of those; holes the same way. column, pile, object: [x,y] or \
[x,y,rotation], or a list. door, window, opening: with in: wall ids, distances along the wall to the middle [1.2, 4.0]; without in, points [[x,y],...] in the walls there. \
Sizes: width is the thickness of a wall or floor and the width of the rest, depth the height of a beam's section, height how high it stands \
(left out: up to the next level). type is a type of the library or a steel profile (HEA200).\n\
- model.copy {elements, levels: [names]} repeats a storey; {elements, by: [dx,dy,dz], times} repeats a bay\n\
- model.move {elements, by}, model.change {elements, type, width, depth, height, ...}, model.delete {elements}\n\
- model.list {} gives levels, grid lines and counts; {kind, level} a row per element; model.types {kind, search} the types; model.rooms the rooms with their surfaces\n\
- drawings {action: new_plan, level}, {action: dimensions, view}, {action: new_sheet, name}, {action: place, sheet, view} make drawings\n\
The user sees agents do this work in the window; app.show sets that and films it. \
A command may have as: \"name\"; later commands of the same call use its elements as \"$name\" (all) or \"$name.0\" (the first). elements also takes ids, \"12..57\" and \"selection\".\n\
Example: {\"commands\": [{\"id\":\"model.level\",\"params\":{\"levels\":[{\"name\":\"Ground\",\"elevation\":0},{\"name\":\"First\",\"elevation\":3}]}}, \
{\"id\":\"model.add\",\"as\":\"facade\",\"params\":{\"kind\":\"wall\",\"level\":\"Ground\",\"width\":0.3,\"at\":[[0,0],[10,0],[10,8],[0,8]],\"closed\":true}}, \
{\"id\":\"model.add\",\"params\":{\"kind\":\"window\",\"in\":\"$facade.0\",\"at\":[2,5,8]}}, \
{\"id\":\"model.add\",\"params\":{\"kind\":\"floor\",\"level\":\"Ground\",\"at\":[0,0,10,8]}}, {\"id\":\"app.screenshot\"}]}";

/// Which tools a client is shown. A call is accepted under every name whichever it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    /// The two every OpenAEC app has (OpenAEC-Blueprint `docs/opdrachten.md`): one finds the
    /// commands, one runs them. The whole list costs an agent some thirty thousand tokens before
    /// it has done anything.
    Commands,
    /// Every command as a tool of its own. (No client is shown them so any more; the tests are.)
    #[cfg_attr(not(test), allow(dead_code))]
    Plain,
    /// The same under the SuperCloud's names.
    Prefixed,
}

const PREFIXED_NOTE: &str = " Here every tool name starts with viewer3d_: open_file is viewer3d_open, save_file is \
viewer3d_opslaan, get_state is viewer3d_stand, and the others are viewer3d_ plus the name used above. Files are in \
the work folder; give paths relative to it.";

fn point_schema(what: &str) -> Value {
    json!({
        "description": format!("{what}: [x, y, z] in world coordinates, {{\"screen\": [x, y], \"snap\": true}} for what is under that pixel of the last viewport screenshot (snap = nearest corner of the face), or {{\"element\": id}} for the centre of an element"),
        "oneOf": [
            { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
            { "type": "object", "properties": { "screen": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "snap": { "type": "boolean" } }, "required": ["screen"] },
            { "type": "object", "properties": { "element": { "type": ["integer", "string"] } }, "required": ["element"] }
        ]
    })
}

fn vec3_schema(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": ["number", "null"] }, "minItems": 3, "maxItems": 3, "description": description })
}

fn target_schema(description: &str) -> Value {
    json!({
        "description": format!("{description}: \"model\", \"selection\", an element id or a list of element ids"),
        "oneOf": [
            { "type": "string" },
            { "type": "integer" },
            { "type": "array", "items": { "type": ["integer", "string"] } }
        ]
    })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str], read_only: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
        "annotations": { "readOnlyHint": read_only, "destructiveHint": false, "openWorldHint": false },
    })
}

/// The commands that model, as `command_list` gives them. They run in the viewer by the list
/// (`model_run`), so that those that follow one another are one change.
pub fn model_commands() -> Vec<Value> {
    let n = |d: &str| json!({ "type": "number", "description": d });
    let t = |d: &str| json!({ "type": "string", "description": d });
    let b = |d: &str| json!({ "type": "boolean", "description": d });
    let at = |d: &str| json!({ "type": "array", "description": d });
    let elements = json!({ "description": "Ids [12, 13], \"12..57\", \"$name\" or \"$name.0\" of a command with as, \"selection\", or a list of these" });
    let kinds = json!({ "type": "string", "enum": ["wall", "floor", "roof", "ceiling", "beam", "column", "pile", "duct", "pipe", "cable_tray", "system", "stair", "door", "window", "opening", "object"] });
    vec![
        tool("model.level", "Add levels, each with its floor plan. One that is there at that height is left as it is.", json!({ "levels": { "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "elevation": { "type": "number" } }, "required": ["name", "elevation"] } } }), &["levels"], false),
        tool("model.grid", "Add grid lines: numbered ones at each x and lettered ones at each y, or lines of your own.", json!({ "x": at("Where the numbered lines cross the x axis"), "y": at("Where the lettered lines cross the y axis"), "past": n("How far they go on past the outermost (default 1)"), "lines": at("[{name, at: [x1, y1, x2, y2]}]") }), &[], false),
        tool("model.add", "Add elements of one kind at every place given, with the settings given. Returns their ids.", json!({
            "kind": kinds, "at": { "description": "Where: see the instructions of this server; [x1,y1,x2,y2], [[x,y],...] or a list" },
            "level": t("The name of their level (default: the one worked on in the window)"), "closed": b("A path goes back to where it began"),
            "in": elements, "type": t("A type of the library by id or name (model.types), or a steel profile"),
            "width": n("Thickness of a wall or floor; width or diameter of the rest"), "depth": n("Height of a beam's section, depth of a column or object"),
            "height": n("How high it stands; of a beam: its top above the level; of a pile: its length. Left out: up to the next level"), "to_level": t("Reach up to this level"),
            "offset": n("Above its level"), "sill": n("Of a window or an opening"), "location": t("centre (default), exterior (the face on the right of the way it runs) or interior: which lies on the line given"),
            "grade": t("Strength class"), "name": t("In place of the usual name; a number follows"), "service": t("Of a duct, pipe or cable tray: supply_air, cold_water, waste, ..."),
            "round": b("A round duct"), "rotation": n("Degrees"), "mirrored": b("A door hinged at the other side"),
            "holes": at("Of a floor: a rectangle, an outline or a list of those"), "slope": n("Of a roof: how it rises from an edge, in degrees"), "edge": { "type": "integer", "description": "The edge it rises from, 0 the first" }, "railing": b("Of a stair (default true)"), "spiral": b("A stair round the first point of 'at', its foot the way of the second; 'mirrored' turns it clockwise"), "winders": n("Treads that turn at each corner of a stair, in place of a landing")
        }), &["kind", "at"], false),
        tool("model.copy", "Copy elements onto other levels (with what they reach up to), or a number of times a step further.", json!({ "elements": elements, "levels": at("Names of the levels to copy to"), "by": at("[dx, dy] or [dx, dy, dz]"), "times": { "type": "integer" } }), &["elements"], false),
        tool("model.move", "Move elements; the doors and windows in a wall go along.", json!({ "elements": elements, "by": at("[dx, dy] or [dx, dy, dz]") }), &["elements", "by"], false),
        tool("model.change", "Change the type, sizes, top, grade or name of elements.", json!({ "elements": elements, "type": t("As model.add"), "width": n("As model.add"), "depth": n("As model.add"), "height": n("How high it stands"), "to_level": t("Reach up to this level"), "grade": t("Strength class"), "name": t("Its name"),
            "finish": { "type": "object", "description": "Paint or tiles per side: outside, inside (a wall), top, bottom, edge (a slab), each a material of the library by its key or name; null leaves the side bare" } }), &["elements"], false),
        tool("model.delete", "Delete elements, and the connections they are in.", json!({ "elements": elements }), &["elements"], false),
        tool("model.list", "Without parameters: the levels, the grid lines and how many elements there are per class. With kind, level or elements: a row per element (id, class, name, level, at, size, type).", json!({ "kind": kinds, "level": t("A level's name"), "elements": elements, "offset": { "type": "integer" }, "limit": { "type": "integer", "description": "Default 200, at most 500" } }), &[], true),
        tool("model.types", "The types a kind can be of: id and name.", json!({ "kind": kinds, "search": t("Words in the id or the name"), "limit": { "type": "integer" } }), &["kind"], true),
        tool("model.rooms", "The rooms with what closes each in: per wall what is behind it (a room's id, or null for outside), its area, that of its openings, how much of both lies under the ground (null while the project does not say where the ground is) and the thermal resistance of its layers where the library knows it; its ceiling and its floor the same, with how steep each part lies (degrees).", json!({ "level": t("A level's name"), "offset": { "type": "integer" }, "limit": { "type": "integer", "description": "Default 100, at most 500" } }), &[], true),
    ]
}

/// The names the two tools have in every OpenAEC app, with that of this one before them, and
/// their own names here. A client that is shown every tool sees the latter.
const COMMAND_TOOLS: [(&str, &str); 2] = [("suite_command_search", "command_list"), ("suite_command_run", "command_run")];

/// A text about the two tools with the names a client is shown them by.
fn with_shown_names(text: &str) -> String {
    COMMAND_TOOLS.iter().fold(text.to_string(), |text, (shown, name)| text.replace(name, shown))
}

/// The two tools of every OpenAEC app.
fn command_tools() -> [Value; 2] {
    [
        tool("command_list", "Find commands. Without parameters: only the names of all commands. With search (words, not all have to fit) or ids: those commands with their parameters, the best first.",
            json!({ "search": { "type": "string" }, "ids": { "type": "array", "items": { "type": "string" } }, "max": { "type": "integer", "description": "At most this many found (default 20)" } }), &[], true),
        tool("command_run", "Run commands one after another until the first that fails. Put as much as you can in one call. Modelling commands (model.*) that follow one another are one change and one step to take back.",
            json!({ "commands": { "type": "array", "minItems": 1, "items": { "type": "object", "properties": {
                "id": { "type": "string", "description": "model.add, file.open, app.screenshot, ... (command_list)" }, "params": { "type": "object" },
                "command": { "type": "string", "description": "The same as id, as the other OpenAEC tools call it" },
                "as": { "type": "string", "description": "A name for the elements a model command makes, used later in this call as $name" }
            } } }, "agent": { "type": "string", "description": "The name the user sees at this work in the window; several agents at once each take their own" },
                "dry": { "type": "boolean", "description": "Only try: answers what the modelling commands would make, or which one would be refused, and changes nothing. Only with model.* commands" } }), &["commands"], false),
    ]
}

/// Every command with its definition, under the name an agent runs it by.
fn commands() -> Vec<Value> {
    let mut all = model_commands();
    all.extend(tools().into_iter().filter(|t| !matches!(t["name"].as_str(), Some("command_list" | "command_run"))).map(|mut t| {
        if let Some((name, _)) = super::commands::NAMES.iter().find(|(_, plain)| t["name"] == *plain) {
            t["name"] = json!(name);
        }
        // (what is said of it names the other commands as they are run)
        t["description"] = json!(super::commands::renamed(t["description"].as_str().unwrap_or_default()));
        t
    }));
    all
}

/// The command behind a name `command_run` is given.
fn plain_command(id: &str) -> Option<String> {
    super::commands::plain(id).map(str::to_string).or_else(|| command_of(id)).filter(|c| !matches!(c.as_str(), "command_list" | "command_run"))
}

/// Every command with what it does and takes, for a client that is no MCP client.
pub fn described() -> Vec<Value> {
    commands().into_iter().map(|c| json!({ "id": c["name"], "about": c["description"], "params": c["inputSchema"]["properties"], "required": c["inputSchema"]["required"] })).collect()
}

/// Every command, or those a search finds (the best first), as every OpenAEC app describes its
/// own for programs, with the other words people use for it.
#[allow(dead_code)] // the MCP program gives only a search
pub fn catalog(search: Option<&str>) -> Vec<Value> {
    let all = commands();
    let told = |c: &Value| {
        let id = c["name"].as_str().unwrap_or_default();
        json!({ "id": id, "description": c["description"], "params": c["inputSchema"], "needsApp": false, "changes": c["annotations"]["readOnlyHint"] != true, "keywords": keywords(id).split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>() })
    };
    match search {
        Some(search) => ranked(&all, search).into_iter().map(|k| told(&all[k])).collect(),
        None => all.iter().map(told).collect(),
    }
}

/// The parameters a command cannot do without.
#[allow(dead_code)] // the command line asks before it runs anything
pub fn required(id: &str) -> Vec<String> {
    let plain = plain_command(id);
    let all = commands();
    let found = all.iter().find(|c| c["name"] == id).or_else(|| all.iter().find(|c| plain.is_some() && c["name"].as_str().and_then(plain_command) == plain));
    found.and_then(|c| c["inputSchema"]["required"].as_array()).into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect()
}

/// What is wrong with the parameters `args` of command `plain`, called `id` by who asked: one it
/// does not know is refused with those it takes. Left unsaid it would answer something else than
/// was asked: a search with a misspelt condition gives everything.
fn refused(plain: &str, id: &str, args: &Value) -> Option<String> {
    let command = &takes().get(plain)?.0;
    let takes: Vec<&str> = command.params["properties"].as_object().map(|p| p.keys().map(String::as_str).collect()).unwrap_or_default();
    if let Some(unknown) = args.as_object().and_then(|a| a.keys().find(|k| !takes.contains(&k.as_str()))) {
        return Some(if takes.is_empty() { format!("unknown parameter {unknown}; {id} takes none") } else { format!("unknown parameter {unknown}; {id} takes {}", takes.join(", ")) });
    }
    wrong(command, args)
}

/// What is wrong with the kinds of the values in `args` of command `plain`: a word where a number
/// goes, an id that is none in a list of ids. Left unsaid such a value is as if it were not given,
/// and the command does something else than was asked. (What it does not know and what is missing
/// a command says itself, or [`refused`] before it.)
pub fn mistyped(plain: &str, args: &Value) -> Option<String> {
    let command = &takes().get(plain)?.1;
    let known: serde_json::Map<String, Value> = args.as_object()?.iter().filter(|(k, _)| command.params["properties"].get(k.as_str()).is_some()).map(|(k, v)| (k.clone(), v.clone())).collect();
    wrong(command, &Value::Object(known))
}

fn wrong(command: &Command, args: &Value) -> Option<String> {
    let why = openaec_command::check(command, args).err()?;
    Some(why.strip_prefix(&format!("{}: ", command.id)).unwrap_or(&why).trim_end_matches('.').to_string())
}

/// What every command takes, as [`openaec_command::check`] reads it: all that is asked of it, and
/// only of what kind its values are.
fn takes() -> &'static std::collections::HashMap<String, (Command, Command)> {
    static TAKES: std::sync::OnceLock<std::collections::HashMap<String, (Command, Command)>> = std::sync::OnceLock::new();
    // one of several kinds is said as the check knows it
    fn plain_kinds(schema: &mut Value) {
        if let Some(schema) = schema.as_object_mut() {
            if let Some(kinds) = schema.get("type").and_then(Value::as_array).cloned() {
                schema.remove("type");
                schema.insert("anyOf".into(), kinds.iter().map(|k| json!({ "type": k })).collect());
            }
            if let Some(ways) = schema.remove("oneOf") {
                schema.insert("anyOf".into(), ways);
            }
            schema.values_mut().for_each(plain_kinds);
        } else if let Some(all) = schema.as_array_mut() {
            all.iter_mut().for_each(plain_kinds);
        }
    }
    fn only_kinds(schema: &mut Value) {
        if let Some(schema) = schema.as_object_mut() {
            for more in ["required", "enum", "minimum", "maximum"] {
                schema.remove(more);
            }
            schema.values_mut().for_each(only_kinds);
        } else if let Some(all) = schema.as_array_mut() {
            all.iter_mut().for_each(only_kinds);
        }
    }
    TAKES.get_or_init(|| {
        tools()
            .into_iter()
            .chain(command_tools())
            .filter_map(|mut t| {
                let name = t["name"].as_str()?.to_string();
                let mut all = Command::new(&name, "");
                all.params = t["inputSchema"].take();
                plain_kinds(&mut all.params);
                let mut kinds = all.clone();
                only_kinds(&mut kinds.params);
                Some((name, (all, kinds)))
            })
            .collect()
    })
}

/// Whether `id` is one of the modelling commands, which go into the model by the list
/// (`model_run`). Not every command of the group is: `model.reinforce` is one of its own.
fn models(id: &str) -> bool {
    id.starts_with("model.") && super::commands::plain(id).is_none()
}

/// Whether there is a command of this name.
pub fn is_command(id: &str) -> bool {
    if models(id) { model_commands().iter().any(|c| c["name"] == id) } else { plain_command(id).is_some() }
}

/// Other words people use for a command, which are in neither its name nor its explanation. Only a
/// search reads them.
fn keywords(id: &str) -> &'static str {
    super::commands::words_of(id)
}


/// How many commands a search gives when the agent does not say.
const MAX_FOUND: usize = 20;

/// Finds commands without giving the whole list, which stays in the memory of the agent: with
/// nothing asked only the `names`; with `ids` those commands; with `search` the best first, at
/// most `max` of them (and in `total` how many there are when that is more). When none fits, the
/// `groups` there are.
fn list_commands(args: &Value) -> Value {
    let search = args["search"].as_str().unwrap_or_default().trim();
    let ids: Vec<&str> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let all = commands();
    let name = |c: &Value| c["name"].as_str().unwrap_or_default().to_string();
    let whole = |c: &Value| json!({ "id": c["name"], "about": c["description"], "params": c["inputSchema"]["properties"], "required": c["inputSchema"]["required"] });
    if search.is_empty() && ids.is_empty() {
        return json!({ "names": all.iter().map(name).collect::<Vec<_>>() });
    }
    let asked = |c: &Value| ids.iter().any(|i| *i == name(c) || plain_command(i).is_some_and(|p| plain_command(&name(c)) == Some(p)));
    let mut found: Vec<Value> = all.iter().filter(|c| asked(c)).map(whole).collect();
    let max = args["max"].as_u64().map_or(MAX_FOUND, |m| m.clamp(1, 200) as usize);
    let ranked: Vec<usize> = ranked(&all, search).into_iter().filter(|&k| !asked(&all[k])).collect();
    let total = ranked.len();
    found.extend(ranked.into_iter().take(max).map(|k| whole(&all[k])));
    let mut out = json!({ "commands": found });
    if total > max {
        out["total"] = json!(total + found.len() - max);
    }
    if found.is_empty() {
        let mut groups: Vec<String> = all.iter().map(|c| name(c).split(['.', '_']).next().unwrap_or_default().to_string()).collect();
        groups.sort();
        groups.dedup();
        out["groups"] = json!(groups);
    }
    out
}

/// The commands that fit the words of a search, the best first, as every OpenAEC tool finds its
/// own ([`openaec_command::rank`]).
fn ranked(all: &[Value], search: &str) -> Vec<usize> {
    let others: Vec<Vec<String>> = all.iter().map(|c| keywords(c["name"].as_str().unwrap_or_default()).split_whitespace().map(str::to_string).collect()).collect();
    let entries: Vec<_> = all.iter().zip(&others).map(|(c, others)| openaec_command::rank::Entry { id: c["name"].as_str().unwrap_or_default(), description: c["description"].as_str().unwrap_or_default(), keywords: others }).collect();
    openaec_command::rank::rank(&entries, search).into_iter().map(|(k, _)| k).collect()
}

/// Runs the commands of `command_run`: the modelling ones that follow one another together, the
/// others each by itself. Gives the content of the answer and whether one failed.
fn run_commands(call: &mut Call, args: &Value) -> (Vec<Value>, bool) {
    let mut out = run_list(call, args);
    let mut content = vec![];
    for result in out["results"].as_array_mut().into_iter().flatten() {
        if let Some(Value::String(data)) = result.as_object_mut().and_then(|o| o.remove("png_base64")) {
            content.push(json!({ "type": "image", "data": data, "mimeType": "image/png" }));
        }
    }
    let failed = out.get("error").is_some();
    // what was wrong before anything ran is said alone
    let text = match (&out["error"], out.get("results")) {
        (Value::String(why), None) => why.clone(),
        _ => out.to_string(),
    };
    content.push(json!({ "type": "text", "text": text }));
    (content, failed)
}

/// Runs the commands of `args` until the first that fails: `results`, one per command, with
/// `error` and `not_run` when one failed. A picture is in its result as `png_base64`.
pub fn run_list(call: &mut Call, args: &Value) -> Value {
    let Some(mut list) = args["commands"].as_array().filter(|l| !l.is_empty()).cloned() else {
        return json!({ "error": "commands: [{\"id\": \"model.add\", \"params\": {...}}, ...]" });
    };
    // the other OpenAEC tools call the name of a command `command`: an assistant that knows them
    // is understood here too
    for one in list.iter_mut().filter_map(Value::as_object_mut).filter(|one| !one.contains_key("id")) {
        if let Some(name) = one.remove("command") {
            one.insert("id".into(), name);
        }
    }
    let id = |c: &Value| c["id"].as_str().unwrap_or_default().to_string();
    let models = |c: &Value| c["id"].as_str().is_some_and(models);
    // a name that is none is found before anything runs
    if let Some(k) = list.iter().position(|c| id(c).is_empty()) {
        return json!({ "error": format!("command {}: id is required: the name of the command. Nothing was run", k + 1) });
    }
    if let Some((k, c)) = list.iter().enumerate().find(|(_, c)| !models(c) && plain_command(&id(c)).is_none()) {
        return json!({ "error": format!("command {}: there is no command {}; search for it first. Nothing was run", k + 1, id(c)) });
    }
    // nor is one with a parameter its command does not know (the model commands say so themselves)
    let wrong = |c: &Value| -> Option<String> {
        if let Some(other) = c.as_object().and_then(|c| c.keys().find(|k| !["id", "params", "as"].contains(&k.as_str()))) {
            return Some(format!("unknown field {other}; a command is {{\"id\": ..., \"params\": {{...}}, \"as\": ...}}"));
        }
        if models(c) { None } else { refused(&plain_command(&id(c))?, &id(c), &c["params"]) }
    };
    if let Some((k, why)) = list.iter().enumerate().find_map(|(k, c)| Some((k, wrong(c)?))) {
        return json!({ "error": format!("command {} ({}): {why}. Nothing was run", k + 1, id(&list[k])) });
    }
    let dry = args["dry"] == true;
    if let Some((k, c)) = list.iter().enumerate().find(|(_, c)| dry && !models(c)) {
        return json!({ "error": format!("command {}: {} cannot be tried, only model.* commands can. Nothing was run", k + 1, id(c)) });
    }
    let (mut results, mut failed) = (Vec::new(), None);
    let mut k = 0;
    while k < list.len() && failed.is_none() {
        let first = k;
        let answer = if models(&list[k]) {
            while k < list.len() && models(&list[k]) {
                k += 1;
            }
            let mut run = json!({ "commands": &list[first..k] });
            if args["agent"].is_string() {
                run["agent"] = args["agent"].clone();
            }
            if dry {
                run["dry"] = json!(true);
            } else if k - first == 1 && !run["agent"].is_string() {
                // (a client that gives them one by one: shown together with the next)
                run[super::LATER] = json!(true);
            }
            call("model_run", &run, timeout_of("model_run"))
        } else {
            k += 1;
            let command = plain_command(&id(&list[first])).unwrap_or_default();
            let mut params = list[first].get("params").filter(|p| p.is_object()).cloned().unwrap_or_else(|| json!({}));
            if command == "drawings" && args["agent"].is_string() {
                params["agent"] = args["agent"].clone();
            }
            call(&command, &params, timeout_of(&command))
        };
        match answer {
            Ok(result) if !models(&list[first]) => results.push(result),
            Ok(mut result) => {
                match result.as_object_mut().and_then(|o| o.remove("results")) {
                    Some(Value::Array(each)) => {
                        results.extend(each);
                        // the connections made where the elements meet
                        if let Some(joins) = result.get("joins") {
                            results.push(json!({ "joins": joins }));
                        }
                    }
                    _ => results.push(result),
                }
            }
            Err(why) => failed = Some(if k - first > 1 { format!("commands {} to {}: {why}", first + 1, k) } else { format!("command {} ({}): {why}", first + 1, id(&list[first])) }),
        }
    }
    let mut out = json!({ "results": results });
    if let Some(why) = &failed {
        out["error"] = json!(why);
        out["not_run"] = json!(list.len() - k);
    }
    out
}

/// The tools, under their names without a prefix (the viewer's command names).
pub fn tools() -> Vec<Value> {
    let mut save = tool("save_file", "Use a .project.ifcx path to save a linked federation, keeping source files separate. Other .ifcx paths merge the open models. Save the open model as IFCX (IFC5, the viewer's project file with the model, its levels and drawings) or, with a .ifc path, as IFC 4 (IFC 4x3 with schema IFC4X3, as File > Export IFC 4x3 does), as File > Save as does, and wait until it is written. Without a path the changes go into the open .ifcx: what other software or someone else wrote in it stays, also since it was opened, and a clash is refused and named. Of another open file the .ifcx goes next to it, with the same name. Another file that exists is only replaced with overwrite: true. Returns the path written.",
        json!({
            "path": { "type": "string", "description": "Where to save: absolute, or relative to the work folder (OPENAEC_MAP) when there is one; the extension picks the format (.ifcx or .ifc). Default: the open .ifcx itself, or an .ifcx next to the open file of another format (<name>-viewer.ifcx for an .ifcx that can only be written anew, such as several models as one)" },
            "overwrite": { "type": "boolean", "description": "Replace the file when it exists (default false)" },
            "schema": { "type": "string", "enum": ["IFC4", "IFC4X3"], "description": "The IFC schema of a .ifc: IFC4 (default) or IFC4X3 (IFC 4x3 ADD2)" }
        }), &[], false);
    save["annotations"]["destructiveHint"] = json!(true);
    // writes a file with save_to, and replaces one with overwrite
    let mut screenshot = tool("screenshot", "Capture what the viewer shows as a PNG image. 'viewport' (default) is the 3D view only; its pixels are the coordinates for pick and screen points. 'window' is the whole window with ribbon and panels.",
        json!({
            "area": { "type": "string", "enum": ["viewport", "window"] },
            "max_size": { "type": "integer", "description": "Longest side in pixels (default 1600)" },
            "save_to": { "type": "string", "description": "Also write the PNG to this .png path (absolute, or relative to the work folder)" },
            "overwrite": { "type": "boolean", "description": "Replace the save_to file when it exists (default false)" }
        }), &[], false);
    screenshot["annotations"]["destructiveHint"] = json!(true);
    let mut preview = tool("preview", "A PNG image of the project itself, with nothing of the window round it: the drawing or sheet that is open (open_drawing), else the model in 3D as the camera sees it (view.set, view.fit). Works without a window too.",
        json!({
            "max_size": { "type": "integer", "description": "Longest side in pixels (default 1600)" },
            "save_to": { "type": "string", "description": "Also write the PNG to this .png path (absolute, or relative to the work folder)" },
            "overwrite": { "type": "boolean", "description": "Replace the save_to file when it exists (default false)" }
        }), &[], false);
    preview["annotations"]["destructiveHint"] = json!(true);
    let paging = |mut properties: Value, default: u32, max: u32| {
        properties["offset"] = json!({ "type": "integer", "description": "Skip this many (default 0)" });
        properties["limit"] = json!({ "type": "integer", "description": format!("At most this many (default {default}, at most {max})") });
        properties
    };
    vec![
        tool("get_state", "What the viewer shows now: the open model (file, counts, bounds, and for a file too heavy to show in full its coverage), whether only a preview of a file being read shows, camera, render mode, section box and plane, selection, active saved view, viewport size and measurements.", json!({}), &[], true),
        tool("open_file", "Open a model file in the viewer (as File > Open) and wait until it is loaded. Formats: IFC (.ifc .ifczip), IFC5 (.ifcx), STEP (.stp .step .stpz), Revit (.rvt .rfa), SketchUp (.skp), Blender (.blend), FreeCAD (.fcstd), Archicad (.pln .pla), Inventor (.ipt .iam), Allplan (.ndw .prj), Tekla (.db1, or the model folder), SolidWorks (.sldprt .sldasm), Solid Edge (.par .psm .asm), Vectorworks (.vwx .sta), Vertex BD (.vxz .vxm) and Hundegger BTL (.btl), BTLx (.btlx), coordination files of a model checker with their issues (.smc), project packages of several placed IFC models (.tbp), DWG/DXF/DGN (.dwg .dxf .dgn), CityJSON (.json .cityjson .jsonl .cityjsonl), CityGML (.gml .citygml), GeoJSON (.geojson), Shapefile (.shp), LandXML (.xml .landxml), glTF (.gltf .glb), 3D Tiles and terrain (.b3dm .i3dm .pnts .cmpt .terrain .zip), Voyager scenes (.svx .svx.json), Gaussian splats (.spz), USD (.usd .usda .usdc .usdz), Rhino (.3dm, Rhino 1 to 9), structural analysis models in sam-json (.samjson) in a text format (.e2k) and with their results in IFC (.ifcfemresults .ifcfem), VTK meshes and simulation results with their fields (.vtk .vtu .vtp .vts .vtr .vti .pvtu .pvtp .pvts .pvtr .pvti .vtm .pvd), FEM input decks (.inp), FEM bulk data (.bdf .nas .dat .blk .bulk), finite element meshes (.msh), structural analysis text models (.s2k .$2k), SAF structural analysis workbooks (.xlsx), COLLADA (.dae), VRML/X3D (.wrl .wrz .x3d .x3dv .x3dz .x3dvz), 3MF (.3mf), AMF (.amf), FBX (.fbx), 3DS (.3ds), .obj, .off, .stl, .ply, DICOM files with an embedded STL or OBJ model (.dcm .dicom), OpenDRIVE road networks (.xodr), URDF robots (.urdf), MagicaVoxel (.vox), point clouds LAS/LAZ (.las .laz), E57 (.e57), Leica PTS/PTX (.pts .ptx), PCD (.pcd), ASCII XYZ (.xyz .txt .csv .asc), also ESRI ASCII elevation grids (.asc), and OBJ/PLY/glTF point clouds. Returns the model summary.",
            json!({ "path": { "type": "string", "description": "Path of the file: absolute, or relative to the work folder (OPENAEC_MAP) when there is one" }, "paths": { "type": "array", "items": { "type": "string" }, "description": "Several files at once, instead of path: all are read and shown together (much faster than one call per file)" }, "add": { "type": "boolean", "description": "Add beside the models open (as Add does), instead of opening in their place" } }), &[], false),
        save,
        screenshot,
        preview,
        tool("folders", "The folders an AI agent may open files from and write in, as the user chose them (empty: every folder), and the work folder a path that is not absolute is taken from.", json!({}), &[], true),
        tool("list_layers", "The model's layers (Revit categories, SketchUp tags, glTF materials, OBJ groups) with index, visibility, triangle and element counts and colour, a page at a time (total and truncated tell whether there are more).",
            paging(json!({ "filter": { "type": "string", "description": "Only layers whose name contains this" } }), 100, 200), &[], true),
        tool("set_layer_visibility", "Show or hide layers, or isolate them (show only these).",
            json!({
                "layers": { "description": "Layer indices and/or names (exact, else contains), or \"all\"", "oneOf": [{ "type": "string" }, { "type": "integer" }, { "type": "array", "items": { "type": ["integer", "string"] } }] },
                "visible": { "type": "boolean" },
                "isolate": { "type": "boolean", "description": "Show only these layers" }
            }), &["layers"], false),
        tool("list_views", "Views saved in the file (Revit: 3D views, floor plans, sections, elevations) with index, kind and level, a page at a time.", paging(json!({}), 100, 200), &[], true),
        tool("apply_view", "Show a saved view: its camera and what it shows (section box, plan range).",
            json!({ "view": { "type": ["integer", "string"], "description": "Index or name of the view" } }), &["view"], false),
        tool("get_project_info", "Project data from the file: project information, levels with elevations, phases, grid lines (up to 200 each) and rooms with their parameters, a page of rooms at a time (offset and limit page the rooms; room_count is the total).", paging(json!({}), 20, 50), &[], true),
        tool("list_schedules", "Schedules in the file (Revit): index, name, column headings and row count. They are computed a few seconds after the model is in ('computing': true until then).", paging(json!({}), 200, 1000), &[], true),
        tool("get_schedule", "The rows of a schedule (Revit) as Revit shows them, computed from the elements, with the element ids of each row (usable with select). With show, the table opens under the 3D view.",
            paging(json!({
                "schedule": { "type": ["integer", "string"], "description": "Index or name of the schedule" },
                "show": { "type": "boolean", "description": "Open the schedule's table in the window" }
            }), 100, 200), &["schedule"], false),
        tool("list_sheets", "Sheets in the file (Revit, beta): index, number, name and the names of the views placed on each.", paging(json!({}), 200, 1000), &[], true),
        tool("get_sheet", "A sheet (Revit, beta): its paper and the views placed on it, as boxes in sheet millimetres (x right, y up) with title, detail number, scale and the view index for apply_view. With show, the sheet opens in its tab in the window.",
            json!({
                "sheet": { "type": ["integer", "string"], "description": "Index, sheet number or name" },
                "show": { "type": "boolean", "description": "Open the sheet in the window" }
            }), &["sheet"], false),
        tool("clash_pairs", "Whether the elements of each pair really run through each other, from their triangles: per pair whether the surfaces cross, whether one lies wholly inside the other, how deep (m) and where. Faces lying against each other are no clash. Find candidate pairs first from the bounds find_elements gives with details.",
            json!({ "pairs": { "type": "array", "items": { "type": "array", "items": { "type": ["integer", "string"] }, "minItems": 2, "maxItems": 2 }, "description": "Pairs of element ids, at most 2000" } }), &["pairs"], true),
        tool("find_elements", "Find BIM elements by their properties (category, family, type, level, name, ... as the properties panel shows them). Matching is case-insensitive and on 'contains'. With group_by, returns counts per value instead (e.g. walls per level). With shown: true only the elements in sight are found, without those of layers and models that are switched off.",
            paging(json!({
                "text": { "type": "string", "description": "Any property value contains this (or the element id)" },
                "where": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Property conditions, e.g. {\"category\": \"Doors\", \"level\": \"Level 1\"}" },
                "layer": { "type": "string", "description": "Only elements on layers whose name contains this" },
                "group_by": { "type": "string", "description": "Property to count by, e.g. \"level\" or \"type\"" },
                "details": { "type": "boolean", "description": "Every element with all its properties and its bounding box, up to 1000 a call: reads a whole model in a few calls" }
            }), 50, 100), &[], true),
        tool("get_element", "All properties of an element plus its measurements: bounding box (min, max, size, centre), surface area, and volume when its mesh is closed. Structural nodes, members and the other analysis objects are elements too (properties built from the analysis model, bounds from their nodes).",
            json!({ "id": { "type": ["integer", "string"] } }), &["id"], true),
        tool("element_mesh", "The shape of an element as triangles, a page at a time: points ([x, y, z] in metres, in the place get_element gives its bounds in) and triangles (three indices into the points of the same page). total is the number of triangles of the element; while truncated is true, ask again with offset. The analysis objects have no triangles.",
            paging(json!({ "id": { "type": ["integer", "string"] } }), 200, 5000), &["id"], true),
        tool("list_structural", "The structural analysis models in the open model (from .samjson files): per model its name, kind (analytical or physical axes), source, origin (world metres) and counts of nodes, members, surfaces, line supports, sections, load cases, combinations, actions, result sets and supports, and how many model notes (diagnostics) it has.",
            json!({}), &[], true),
        tool("get_structural_issues", "The model notes (diagnostics) of a structural analysis model: everything the importer skipped, guessed or converted (named supports expanded, default local axes, unknown profiles, ...), with the element id, kind and number of the object each is about, a page at a time.",
            paging(json!({
                "model": { "type": ["integer", "string"], "description": "Index from list_structural or (part of) the model's name; default all" },
                "code": { "type": "string", "description": "Only notes whose code contains this, e.g. \"named-support\"" },
                "object": { "type": ["integer", "string"], "description": "Only notes about this element id" }
            }), 100, 1000), &[], true),
        tool("get_structural_element", "A structural object (node, member, surface, line support, section, material, load case, combination, load or result set) as the analysis model holds it: world coordinates in f64 metres, member frame, section, insertion (cardinal point, eccentricity, end offsets), releases and support DOF codes (ux uy uz rx ry rz: 1 restrained or connected, 0 free or released, s spring, n nonlinear) with their names.",
            json!({ "id": { "type": ["integer", "string"], "description": "Element id (from find_structural, find_elements or get_structural_issues), as given; source ids are strings and are not element ids" } }), &["id"], true),
        tool("find_structural", "Find structural objects: element ids of one kind that pass the filters, a page at a time. With within, the nodes, members and surfaces inside a box (scene coordinates, as get_element's bounds): box selection. Element ids are small integers; pass them back as given (a decimal string is accepted too).",
            paging(json!({
                "kind": { "type": "string", "enum": ["node", "member", "surface", "line_support", "section", "material", "load_case", "combination", "action", "result_set"] },
                "model": { "type": ["integer", "string"], "description": "Index from list_structural or (part of) the model's name" },
                "support": { "type": "string", "description": "Nodes with this support: fixed, pinned, roller, sliding, spring, free, custom, a support name from the file, or any" },
                "section": { "type": "string", "description": "Members (or sections) whose section name contains this" },
                "member_kind": { "type": "string", "enum": ["beam", "truss", "cable", "tension_only", "compression_only", "rigid", "spring"] },
                "number": { "type": ["string", "number"], "description": "Exact source number" },
                "number_from": { "type": "number", "description": "Source numbers from this (numeric)" },
                "number_to": { "type": "number", "description": "Source numbers up to this (numeric)" },
                "within": {
                    "type": "object",
                    "properties": {
                        "min": vec3_schema("Lower corner [x, y, z]"),
                        "max": vec3_schema("Upper corner [x, y, z]"),
                        "crossing": { "type": "boolean", "description": "Also objects that only cross the box (default: wholly inside)" }
                    },
                    "required": ["min", "max"]
                }
            }), 1000, 10000), &[], true),
        tool("select", "Select (highlight) elements by id as a click would, and show their properties in the properties panel; or clear the selection. Structural nodes and members are selected too; a load or line support lights up the member or node it sits on (listed under `structural` in the answer).",
            json!({
                "ids": { "type": "array", "items": { "type": ["integer", "string"] } },
                "id": { "type": ["integer", "string"] },
                "zoom": { "type": "boolean", "description": "Also frame the selection" },
                "add": { "type": "boolean", "description": "Add to the selection instead of replacing it" },
                "clear": { "type": "boolean" }
            }), &[], false),
        tool("hide_elements", "Hide elements by id, or the selection when no ids are given, as Hide in the ribbon; the selection is cleared. Structural nodes, members and surfaces are hidden too. Undo brings them back.",
            json!({ "ids": { "type": "array", "items": { "type": ["integer", "string"] } } }), &[], false),
        tool("isolate_elements", "Hide every element but the given ones (or the selection), as Isolate in the ribbon; they stay selected. Structural nodes, members and surfaces count as elements.",
            json!({ "ids": { "type": "array", "items": { "type": ["integer", "string"] } } }), &[], false),
        tool("show_all_elements", "Show every element hidden with hide_elements or isolate_elements; layer and model switches stay as they are.",
            json!({}), &[], false),
        tool("undo", "Undo the last step: of the modelled project (each command that changes it is one step), or of what is shown (hidden elements, layer and model switches). undone says whether there was one.",
            json!({}), &[], false),
        tool("redo", "Redo what undo took back.",
            json!({}), &[], false),
        tool("pick", "What is under a pixel of the last viewport screenshot: the 3D point, face normal, layer, element and its properties, or a grid line (its name and ends). With select: true it also selects it, as a click.",
            json!({
                "x": { "type": "number" }, "y": { "type": "number" },
                "select": { "type": "boolean" }
            }), &["x", "y"], false),
        tool("set_view", "Turn the camera to a standard view and frame the model (as the view cube).",
            json!({ "preset": { "type": "string", "enum": ["iso", "top", "bottom", "front", "back", "left", "right"] } }), &["preset"], false),
        tool("set_camera", "Place the camera: eye and target points, or yaw/pitch (degrees; yaw 0 looks from +X, pitch 90 from above), distance to the target, field of view and projection. Omitted values stay.",
            json!({
                "eye": vec3_schema("Camera position [x, y, z]"),
                "target": vec3_schema("Point looked at [x, y, z]"),
                "yaw_deg": { "type": "number" }, "pitch_deg": { "type": "number" },
                "distance": { "type": "number" }, "fov_deg": { "type": "number" },
                "projection": { "type": "string", "enum": ["perspective", "orthographic"] }
            }), &[], false),
        tool("navigate", "Move the camera relative to where it is, as dragging and the wheel do: orbit around the selection, marked pivot or camera target (degrees), pan (metres, screen right/up), move forward (metres) and zoom (factor, 2 = twice as close). With a sheet open in its tab, zooms that sheet (factor) and pans it (pixels) instead.",
            json!({
                "orbit_yaw_deg": { "type": "number" }, "orbit_pitch_deg": { "type": "number" },
                "pan_right": { "type": "number" }, "pan_up": { "type": "number" },
                "move_forward": { "type": "number" }, "zoom": { "type": "number" }
            }), &[], false),
        tool("list_models", "List the open models with their indices, file names and visibility.", json!({}), &[], true),
        tool("set_model_visibility", "Show or hide a model by its index from list_models.",
            json!({ "model": { "type": "integer", "minimum": 0 }, "visible": { "type": "boolean" } }), &["model", "visible"], false),
        tool("set_gis_location", "Set the centre for subsequent GIS requests without moving existing models. Accepts RD x y or latitude, longitude.",
            json!({ "coordinates": { "type": "string" } }), &["coordinates"], false),
        tool("load_map", "Request the configured map around the chosen GIS location or model location. Loading is asynchronous.", json!({}), &[], false),
        tool("load_surroundings", "Request the selected surroundings layers at the current GIS location. Loading is asynchronous.", json!({}), &[], false),
        tool("zoom_to", "Frame the model, the selection or elements from the current direction. Use target 'visible' to fit only visible geometry.",
            json!({ "target": target_schema("What to frame") }), &[], false),
        tool("set_display", "Display settings: render mode (solid, wireframe, edges, hidden: hidden lines, rendered: the textures of the materials with sky, sunlight and shadows), ground grid, the model's grid lines, the dimensions between them in 3D, the levels in 3D with their marks, hiding the grid heads behind the model, the gizmo of a selection and its parts (arrows, square, ring_x, ring_y, ring_z), flip up axis (for files with Y up), fill of cut faces.",
            json!({
                "mode": { "type": "string", "enum": ["solid", "wireframe", "edges", "hidden", "rendered"] },
                "model_origins": { "type": "boolean" }, "grid": { "type": "boolean" }, "grid_lines": { "type": "boolean" }, "grid_dimensions": { "type": "boolean" }, "levels_3d": { "type": "boolean" }, "grid_heads_hidden": { "type": "boolean" },
                "gizmo": { "type": "boolean" }, "gizmo_parts": { "type": "object", "properties": { "arrows": { "type": "boolean" }, "square": { "type": "boolean" }, "ring_x": { "type": "boolean" }, "ring_y": { "type": "boolean" }, "ring_z": { "type": "boolean" } } },
                "flip_up": { "type": "boolean" }, "section_fill": { "type": "boolean" },
                "grid_extension": { "type": "number", "description": "How far the grid lines run past their ends to their bubbles (metres)" },
                "theme": { "type": "string", "enum": ["light", "dark", "blueprint", "high-contrast-dark", "high-contrast-light"] }
            }), &[], false),
        tool("explode", "The exploded view: pull the model apart per storey (Revit levels) or per element, by a percentage per axis, and switch it on or off. Frame it afterwards with zoom_to.",
            json!({
                "enabled": { "type": "boolean" },
                "mode": { "type": "string", "enum": ["storeys", "elements"] },
                "percent": { "type": "array", "items": { "type": ["number", "null"] }, "minItems": 3, "maxItems": 3, "description": "[x, y, z] from 0 to 100; null keeps a value" }
            }), &[], false),
        tool("section_box", "The section box: switch it on or off, fit it around the model, selection or elements, set its limits (min/max [x, y, z] in the box's frame; null keeps a value) or turn it about the vertical. Everything outside the box is cut away.",
            json!({
                "enabled": { "type": "boolean" },
                "fit": target_schema("Put the box around"),
                "min": vec3_schema("Lower limits [x, y, z]; null keeps a value"),
                "max": vec3_schema("Upper limits [x, y, z]; null keeps a value"),
                "turn_deg": { "type": "number" },
                "reset": { "type": "boolean", "description": "Back around the whole model" }
            }), &[], false),
        tool("section_plane", "A single cutting plane; everything on the side its normal points to is cut away. Place it on an axis (axis z, at 1.2 cuts away everything above 1.2 m: a floor plan cut), by a point and normal, or on the face under a screenshot pixel (as clicking a face). Then flip, move it along its normal, or remove it.",
            json!({
                "axis": { "type": "string", "enum": ["x", "y", "z"] },
                "at": { "type": "number", "description": "Coordinate along the axis" },
                "point": vec3_schema("A point on the plane"),
                "normal": vec3_schema("Normal, towards the side that is cut away"),
                "screen": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "Pixel [x, y] of the last viewport screenshot" },
                "flip": { "type": "boolean", "description": "Cut away the other side" },
                "move": { "type": "number", "description": "Move along the normal (metres)" },
                "offset": { "type": "number", "description": "Set the position along the normal" },
                "remove": { "type": "boolean" }
            }), &[], false),
        tool("export_sheets", "Export a series of sheets at once (those of the file, such as a Revit model's, and the project's own): list gives their titles; otherwise the sheets named (by number, name or title, * for a pattern; none: all) are written as format pdf, dwg, dxf, svg or png. With path: one PDF, a page per sheet in their order, to print the series. With folder: a file per sheet, named after it.",
            json!({
                "action": { "type": "string", "enum": ["list", "export"] },
                "sheets": { "type": "array", "items": { "type": "string" } },
                "format": { "type": "string", "enum": ["pdf", "dwg", "dxf", "svg", "png"] },
                "path": { "type": "string", "description": "One PDF of all the sheets" },
                "folder": { "type": "string", "description": "A file per sheet in this folder" }
            }), &[], false),
        tool("analysis", "What of a structural analysis model's results is drawn. Sets, where given: force (the internal force whose line is drawn: N, Vy, Vz, Mx, My, Mz or none), set (the result set, by its place), case (the load case whose loads are drawn, by its place; null for none), deformed, reactions and supports (true or false), scale, and envelope (none, all, uls or sls: the highest and lowest force line and the largest reactions over those combinations). Answers with what is drawn now and what there is: the result sets, the load cases, and the combinations with their factors.",
            json!({
                "force": { "type": "string" },
                "set": { "type": "integer" },
                "case": { "type": ["integer", "null"] },
                "deformed": { "type": "boolean" },
                "reactions": { "type": "boolean" },
                "supports": { "type": "boolean" },
                "envelope": { "type": "string", "enum": ["none", "all", "uls", "sls"], "description": "The least and the most over the combinations, in place of one set" },
                "scale": { "type": "number" }
            }), &[], false),
        tool("underlays", "The drawings laid on the levels (DWG, DXF, IFCCAD or PDF), drawn as lines in the 3D view and in the floor plans. list gives the levels and the underlays; add reads a drawing (path) and lays it on a level (name or path; the lowest without); set gives one (index; the last without) a level, a scale (model metres per metre of the drawing: 100 for a PDF at 1:100), an offset [x, y] in metres for its origin, or shown true/false; remove takes it away.",
            json!({
                "action": { "type": "string", "enum": ["list", "add", "set", "remove"] },
                "path": { "type": "string" },
                "index": { "type": "integer" },
                "level": { "type": "string" },
                "scale": { "type": "number" },
                "offset": { "type": "array", "items": { "type": "number" } },
                "height": { "type": "number", "description": "Above its level (metres)" },
                "rotation": { "type": "number", "description": "Degrees about the upright axis" },
                "turned": { "type": "array", "items": { "type": "number" }, "description": "Degrees about x, y and z" },
                "shown": { "type": "boolean" }
            }), &[], false),
        tool("drawings", "The 2D views and the sheets of the window, and the tools that mark a 2D view. action list (default) gives the levels, the floor plans, the sections, the sheets with the views on them, what is shown (3d, plan, section or sheet) and the tool that is on. new_plan (level: its name or path) makes a floor plan of a level and shows it; new_section (from, to: [x, y] in metres of the model) a section between two points; new_sheet (name) a sheet; format changes the open plan or section (scale denominator including placed copies, cut_mm, beyond_mm, text_mm for new notes, hatched, grids). place (sheet, view; optional screen [x,y,width,height] in logical pixels of the open sheet canvas; arrange: false keeps the places) puts a view on a sheet; arrange (sheet) lays its views out; dimensions (view) gives a floor plan or a section its usual dimensions: over all, and between its grid lines or levels; dimension (view, points: [[x, y], ...] in metres of the view, or a list of those) puts dimension lines through those points; text (view, at, text) puts a text; open (name) shows a view or a sheet; show_3d goes back to the 3D view; remove (name) takes a view or a sheet away. tool (tool: none, dimension, text, tag, tag_all, coordinate or level; text: the wording of a text; tag_type) switches a tool on for the clicks in the view: dimensions and texts on a 2D view or a sheet, tags and coordinates on a floor plan, level marks on a section. No tool goes on while the 3D view shows. tag (at: [x, y] in metres of the model; all: every element of that class on the storey; tag_type) puts a tag by the element at that point of the floor plan that shows, an element of a model that was read too, and says how many it made (tagged) and what they say (says). export gives the views, the sheets and what marks them as the nodes an IFCX file keeps them in (nodes); import (nodes) takes them over again, except the views the window has already: a floor plan finds its level by name, so the models come first. write (format: pdf, svg, dxf, dwg, png or ifccad; name: a view or a sheet to show first) gives the sheet or the view that shows as a file: its name and its bytes in base64 (file).", json!({ "action": { "type": "string" }, "nodes": { "type": "array", "items": { "type": "object" } }, "format": { "type": "string" }, "level": { "type": "string" }, "name": { "type": "string" }, "from": { "type": "array", "items": { "type": "number" } }, "to": { "type": "array", "items": { "type": "number" } }, "sheet": { "type": "string" }, "view": { "type": "string" }, "points": { "type": "array", "items": { "type": "array" } }, "agent": { "type": "string" }, "arrange": { "type": "boolean" }, "screen": { "type": "array", "items": { "type": "number" } }, "scale": { "type": "number" }, "cut_mm": { "type": "number" }, "beyond_mm": { "type": "number" }, "text_mm": { "type": "number" }, "hatched": { "type": "boolean" }, "grids": { "type": "boolean" }, "tool": { "type": "string" }, "text": { "type": "string" }, "tag_type": { "type": "string" }, "at": { "type": "array", "items": { "type": "number" } }, "all": { "type": "boolean" } }), &[], false),
        tool("surface_patterns", "The patterns materials show on their surfaces in the 3D view, as lines on the model: the joints of brickwork, the boards of a cladding. set is an object from the name of a material to its pattern, { line: [r, g, b], grids: [{ angle (radians), origin: [x, y], shift, offset, dashes }] } in metres on the surface, as a Revit file has the surface patterns of its materials; it replaces the patterns. A layer of the model takes the pattern of the material it is named after. clear takes the patterns away, on: false hides them. The answer says which materials drew on which layers, how many lines, whether they were cut off at the most the view draws, and the names of the layers of the model.", json!({ "set": { "type": "object" }, "clear": { "type": "boolean" }, "on": { "type": "boolean" } }), &[], false),
        tool("groups", "The Modeller: the groups and assemblies of the modelled project. A group is a set of elements picked, moved and copied as one; a group that is an assembly has a mark no other has (A1, A2, ...). action: list (without one); make (elements: ids of modelled elements, name); add and remove (group, elements); ungroup, select and drawing (group: the drawing is a plan and two sections of the group alone with their dimensions on a sheet); rename (group, name); assembly (group, on); mark (group, mark); origin (group, at: [x, y, z] in metres, or null for its middle: the point its gizmo stands at and it turns about); turn (group, axis: x, y or z, degrees, about its origin). Each is one undo step. Returns the groups with their ids, names, elements, marks and origins.", paging(json!({ "action": { "type": "string" }, "group": { "type": "integer" }, "elements": { "type": "array", "items": { "type": "integer" } }, "name": { "type": "string" }, "on": { "type": "boolean" }, "mark": { "type": "string" }, "at": { "type": ["array", "null"], "items": { "type": "number" } }, "axis": { "type": "string", "enum": ["x", "y", "z"] }, "degrees": { "type": "number" } }), 200, 1000), &[], false),
        tool("numbering", "Number elements by a rule, in the order they stand in the building. action: list (without one: the numberings the modelled project keeps); preview (what each element has and would get, and the marks that would occur twice; works for any file); apply (write the marks into the elements of the modelled project, one undo step); keep (with a name) and remove (name). The rule is given as rule, else the one kept under name, else the usual one (Door-1). rule: { classes: [\"IfcDoor\"] (none: every class), order: [{ axis: 0, 1 or 2, down, tolerance in metres: what differs less is on one row }], place: middle, low or high, parts: [{ kind: text, text } | { kind: value, field: class, type, level, name, material or group, keep: first characters } | { kind: counter, start, step, width, digits: number, capitals or letters, per: [fields it starts again for] }], target: mark or name, clear_others, equal: equal elements of the modelled project share one mark }. elements: ids to number (none: all); shown: only what is in sight.", json!({ "action": { "type": "string" }, "name": { "type": "string" }, "rule": { "type": "object" }, "elements": { "type": "array", "items": { "type": "integer" } }, "shown": { "type": "boolean" } }), &[], false),
        tool("openings", "The Modeller: openings (sparingen) in walls and level floors as elements of their own, each with a width, a height (in a floor: its length in plan), a sill, a length (the thickness of its wall or floor) and a draft: how much further out each side lies at its wide face than at its narrow one, so that its mould comes out. action: list (without one); place (wall: the id of a wall, along: from its start to the middle of the opening, width, height, sill: above the wall's base; or floor: the id of a level slab, x and y: the middle of the opening in metres, width, height; round: true makes a round one, its width is its diameter); around (elements: ids of doors and windows: an opening for each, which follows it when it is moved or changed; clearance: the space round it); set (elements: ids of openings; width, height, round, draft, wide, clearance, around: the id of a door or window to follow, or null to let go of it; around a frame its width, height and place come from that frame). wide: outside (the wall's right side) or inside, in a floor top or underside: the face it is widest at. All sizes in mm. Each action is one undo step. Returns the openings, with the walls or floors each is cut in.", paging(json!({ "action": { "type": "string" }, "wall": { "type": "integer" }, "floor": { "type": "integer" }, "x": { "type": "number" }, "y": { "type": "number" }, "round": { "type": "boolean" }, "along": { "type": "number" }, "sill": { "type": "number" }, "width": { "type": "number" }, "height": { "type": "number" }, "draft": { "type": "number" }, "wide": { "type": "string", "enum": ["outside", "inside", "top", "underside"] }, "clearance": { "type": "number" }, "around": { "type": ["integer", "null"] }, "elements": { "type": "array", "items": { "type": "integer" } } }), 200, 1000), &[], false),
        tool("reinforce", "The Modeller: give slabs and walls of the modelled project their nets, or with on: false take them away, in one undo step. elements: the ids of the modelled elements. cover in mm, and bottom and top as [diameter, spacing] in mm; top: null for one net only (a wall's bottom net is the one in its left face). What is not given stays as the element has it; an element without nets gets the usual ones. starters: { diameter, spacing, up, in, side: left or right } in mm gives the walls among the elements L-shaped starter bars along their foot (a leg of up in the wall, a leg of in in the slab they stand on, pointing to the given side of the wall seen from its start to its end; without side: towards the slab, else left; sort: starter-net when they come as a welded net); hairpins: { diameter, spacing, leg } in mm gives them hairpins over their head with a leg down each face. Returns how many were changed and which ids were no slab or wall.", json!({ "elements": { "type": "array", "items": { "type": "integer" } }, "on": { "type": "boolean" }, "starters": { "type": "object" }, "hairpins": { "type": "object" }, "cover": { "type": "number" }, "bottom": { "type": "array", "items": { "type": "number" } }, "top": { "type": ["array", "null"], "items": { "type": "number" } } }), &["elements"], false),
        tool("construction_aids", "What building the foundation needs beside the foundation itself, made from the piles and the footings in sight as a model of its own: the length each pile is driven over its head, its starter bars, the reinforcement cage of each footing beam and the formwork around each footing. cages is the standard of the project: a list of { name, width, top: [how many, diameter], bottom: [how many, diameter], flank: [how many, diameter], stirrups: [diameter, spacing] } in mm; a beam takes the cage of its width, else the first. cover, overlength, starters and formwork (mm) and name (the file's name) are optional. Beside the foundation stand the machines of the site (pile rig, excavator, trucks, truck mixer, concrete pump, mobile crane), each an element per colour under the machine's name; equipment: false leaves them out, aids: false leaves out what is made of the piles and footings (the machines then come as a model of their own). machines says where a machine stands, by its name: { at: [x, y], turned } in metres and degrees; the answer's stands says where each stands, ground on what level. objects is what else stands on the site: { name, outline: [[x, y], ...], height, colour: [r, g, b] }. piles and footings are the words an element is known by as one or the other, in its class, its name or its layer (a minus before a word: not those); without them the classes IfcPile and IfcFooting and the usual words. The answer holds text, the IFCX file of what was made (to keep and open as a model), and how many piles, footings, cages, bars and formworks there are.", json!({ "cages": { "type": "array", "items": { "type": "object" } }, "cover": { "type": "number" }, "overlength": { "type": "number" }, "starters": { "type": "number" }, "formwork": { "type": "number" }, "name": { "type": "string" }, "equipment": { "type": "boolean" }, "aids": { "type": "boolean" }, "machines": { "type": "object" }, "objects": { "type": "array", "items": { "type": "object" } }, "piles": { "type": ["array", "string"], "description": "A list of words, or a text with commas between them" }, "footings": { "type": ["array", "string"], "description": "As piles" } }), &[], false),
        tool("remarks", "Pins remarks in the 3D view, each at its place in the model with its number and the start of its text: set is the list that replaces the pins ({ at: [x, y, z], number, text, done, open }; done draws it faint, open larger with more of its text), clear: true takes them away; without either the pins are listed.", json!({ "set": { "type": "array", "items": { "type": "object", "properties": { "at": { "type": "array", "items": { "type": "number" } }, "number": { "type": ["string", "number"] }, "text": { "type": "string" }, "done": { "type": "boolean" }, "open": { "type": "boolean" } }, "required": ["at"] } }, "clear": { "type": "boolean" } }), &[], false),
        tool("color_elements", "Draws elements in colours of their own, as when a value over them is shown in a gradient: colors is a list of { ids, color: [r, g, b] } (0 to 255) and replaces what was painted before; ghost ({ keep: [ids], opacity }, the selection without keep) draws everything but those elements faint, so they stand out while the rest stays in sight; reset: true alone gives every element its own colours back.", json!({ "colors": { "type": "array", "items": { "type": "object", "properties": { "ids": { "type": "array", "items": { "type": "integer" } }, "color": { "type": "array", "items": { "type": "number" } } }, "required": ["ids", "color"] } }, "ghost": { "type": "object", "properties": { "keep": { "type": "array", "items": { "type": "integer" } }, "opacity": { "type": "number" } } }, "reset": { "type": "boolean" } }), &[], false),
        tool("model_opacity", "How see-through an open model is drawn (with layer, a part of a layer name: only those layers of it): opacity from 1 (solid) down to 0.05, so that what lies in or under it shows through (a subsurface under a building). Without an opacity: what each model has.",
            json!({ "model": { "type": ["integer", "string"], "description": "Index or file name" }, "opacity": { "type": "number", "description": "1 solid, down to 0.05" }, "layer": { "type": "string", "description": "Part of a layer name: only those layers" } }), &[], false),
        tool("place_model", "Where the open models lie, each moved, turned about Z and with its zero point as the project keeps them (the files are not changed). list gives each model's place; set gives a model (index or file name) a move [x, y, z] (metres), a turn (degrees, anticlockwise from above, about its zero point) or a zero point; align turns and moves it so two of its points land on two others (pairs: [{from: [x,y,z], to: [x,y,z]}, {from, to}], in the coordinates the viewport and measure_distance use); base chooses an origin (loaded, internal, world, site or map). remove detaches one external model from a federation, keeping its source file. Set pattern to match revisions by file name. replace puts a new revision of its file (path) in its place, moved and turned as before. report says why a model lies off: the unit, origin, site, map conversion and north of each file side by side, what is not as in the others, and how near each base brings it.",
            json!({
                "action": { "type": "string", "enum": ["list", "report", "set", "base", "align", "replace", "remove", "next"] },
                "placed": { "type": "array", "description": "next: where the models added after this stand, { moved, turned } or null each" },
                "hidden": { "type": "array", "items": { "type": "boolean" }, "description": "next: which of those start switched off" },
                "base": { "type": "string", "enum": ["loaded", "internal", "world", "site", "map"] },
                "all": { "type": "boolean", "description": "base: place every model by it, and those added later" },
                "pattern": { "type": "string" },
                "model": { "type": ["integer", "string"], "description": "Index from list, or file name" },
                "moved": { "type": "array", "items": { "type": "number" } },
                "turned": { "type": "number" },
                "zero": { "type": "array", "items": { "type": "number" } },
                "pairs": { "type": "array", "items": { "type": "object" } },
                "path": { "type": "string" }
            }), &[], false),
        tool("measure_distance", "Measure the distance between two points (also horizontal and vertical parts) and draw it in the viewport.",
            json!({ "a": point_schema("First point"), "b": point_schema("Second point"), "show": { "type": "boolean", "description": "Draw it (default true)" } }), &["a", "b"], false),
        tool("measure_angle", "Measure the angle at a vertex between two points and draw it in the viewport.",
            json!({ "a": point_schema("First point"), "vertex": point_schema("The vertex"), "b": point_schema("Second point"), "show": { "type": "boolean" } }), &["a", "vertex", "b"], false),
        tool("measure_between_elements", "Shortest distance between two elements (clearance), with the closest points, drawn in the viewport.",
            json!({ "a": { "type": ["integer", "string"] }, "b": { "type": ["integer", "string"] }, "show": { "type": "boolean" } }), &["a", "b"], false),
        tool("clear_measurements", "Remove the measurements drawn in the viewport.", json!({}), &[], false),
        tool("cancel", "Press Esc: stop placing a section plane, else clear the selection.", json!({}), &[], false),
        // the Modeller's viewport gestures
        tool("sketch_line", "The Modeller: pick a line of the sketch that is open by its place (0 for the first line drawn), as a click on it with the Pick tool does. With slope, a line of a roof's outline gets that angle in degrees; 0 takes its slope away (a gable, or one of the sides of a single plane).",
            json!({"index":{"type":"integer"},"slope":{"type":"number","description":"Degrees, 0 to 85; 0: no slope"}}), &["index"], false),
        tool("place_service_points", "Place appliances in the Modeller 3D view with the MEP Appliance tool. Each location is the centre of its bottom face in metres, rotation about Z in degrees. Optionally select an IFC appliance class and a storey.",
            json!({"level":{"type":"string"},"class":{"type":"string"},"size":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                "points":{"type":"array","minItems":1,"maxItems":512,"items":{"type":"object","required":["at"],"properties":{
                    "at":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},"rotation":{"type":"number"},"name":{"type":"string"}
                }}}}), &["points","size"], false),
        tool("energy_model", "The Modeller: the energy model of the rooms. Returns per room what goes through its surfaces a degree of difference (W/K), by what is behind them (exterior, ground, adjacent_room, unheated_space), whether the model is complete, and what it does not say (a material without conductivity, a window without a U-value, a room without a temperature). With path it is saved as IFCX as well, which Open Heatloss Studio opens. A surface without a U-value counts as 0: do not use the figures while complete is false.",
            json!({
                "path": { "type": "string", "description": "The .ifcx to write (absolute); left out: the figures alone" },
                "overwrite": { "type": "boolean", "description": "Write over a file that is there" },
                "language": { "type": "string", "description": "The language of what is missing: nl, en, …" }
            }), &[], false),
        tool("pressure_report", "The Modeller: the pressure lost in the ducts and the pipes. Returns per network its terminals and the way that loses most: to which terminal, its length in metres, its loss in Pa and how many places on it say no figure (the loss is then at least that much). With path it is saved as a PDF in the style of the office as well, as the Pressure loss report button does.",
            json!({
                "path": { "type": "string", "description": "The PDF to write (absolute); left out: the figures alone" },
                "overwrite": { "type": "boolean", "description": "Write over a file that is there" },
                "language": { "type": "string", "description": "The language of the report: en, nl, de or fr" }
            }), &[], false),
        tool("place_service_runs", "Enter 3D axes in metres using the active Modeller beam, column or MEP tool. Structural axes use rectangular sections. Service runs share the tool's service and round/rectangular setting. Width is the diameter for round sections. Use common endpoints at axis intersections for automatic fittings. Returns native element and connection IDs.",
            json!({"runs":{"type":"array","minItems":1,"maxItems":512,"items":{"type":"object","required":["start","end"],"properties":{
                "start":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                "end":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                "width":{"type":"number","exclusiveMinimum":0},"depth":{"type":"number","exclusiveMinimum":0},
                "name":{"type":"string"},"level":{"type":"string"}
            }}}}), &["runs"], false),
        tool("new_project", "Start an empty project with one level at 0. Refused when the open project has changes that are not saved, unless discard is true.",
            json!({ "level": { "type": "string", "description": "The name of its first level" }, "discard": { "type": "boolean" } }), &[], false),
        tool("show", "How the work of agents is shown to the user. What a command makes is there at once for you; the window plays it: agents with a name and a colour put the elements, the dimensions and the views on the sheets in place. on: false shows everything at once; agents: how many (1 to 24, usually 10); names: their names; seconds: how long the work of one command takes on the screen, or the whole of play (0: as long as fits the work); orbit: degrees a second the camera goes round the model meanwhile. play: true builds the whole open project once more, whatever file it came from: the model from the ground up, then the views with dimensions, then the sheets. film: the path of an .mp4 (absolute, or in the work folder) records that, with fps (30) and area: viewport (usual) or window; overwrite: true replaces a file; it needs ffmpeg on this computer. The answer comes at once: call again without parameters to see whether it still plays (seconds_left) and whether the film is ready. stop: true ends it.",
            json!({ "on": { "type": "boolean" }, "agents": { "type": "integer" }, "names": { "type": "array", "items": { "type": "string" } }, "seconds": { "type": "number" }, "orbit": { "type": "number" }, "play": { "type": "boolean" }, "film": { "type": "string" }, "fps": { "type": "integer" }, "area": { "type": "string", "enum": ["viewport", "window"] }, "overwrite": { "type": "boolean" }, "stop": { "type": "boolean" } }), &[], false),
        tool("model_run", "The Modeller: carry out modelling commands (model.level, model.grid, model.add, model.copy, model.move, model.change, model.delete, model.list, model.types; command_list says what they take) in one step to take back: all of them, or none when one is refused. Put a whole storey, or a whole building, in one list: that is much faster than a command per element. A command of the list is {id, params, as}; with as: \"walls\" later ones name what it made as \"$walls\" (all) or \"$walls.0\" (the first).",
            json!({ "commands": { "type": "array", "minItems": 1, "items": { "type": "object", "properties": { "id": { "type": "string" }, "params": { "type": "object" }, "as": { "type": "string" } }, "required": ["id"] } }, "dry": { "type": "boolean", "description": "Only answer what they would make; nothing is changed" }, "agent": { "type": "string", "description": "The name the user sees at this work in the window; several agents at once each take their own" } }), &["commands"], false),
        tool("place_model_point", "Click the active Modeller tool on its work plane at x and y in metres. The point must be visible in the viewport. Uses the same snaps, placement settings and undo as the window. Returns the snapped point, snap kind and newly created element IDs. A point no snap moved is taken exactly as given. While a sketch is open the point goes to the sketch tool that is on (Line, Rectangle, Circle, Arc), not rounded; Trim cuts the line at the point, and with no sketch tool that line is selected; finish the sketch with the control 'Finish sketch'. In the sketch of a wall x runs along the wall from its start and y up from its foot. With the Door or Window tool, give rotation: the door or window stands with the middle of its foot at the point, its width running that way, and cuts the walls it stands in. A door is hinged at the start of its width and opens to the left of the way it runs; mirrored: true hinges it at the end. With the Cast-in tool on (keys IV; choose its kind with tool_option), the point is a point of the plan: the item goes in the face of the wall under it that the point is nearer to (at the height of the tool's strip above the level worked on), or in the top of the slab under it, its axis square to the face and into that element, its outer end flush with the face; a sleeve goes through the whole thickness and cuts its hole. The item keeps the element it is cast into as its host, and goes with it when the host is moved or deleted. With a reinforcement tool on (Bars, Hairpins, Stirrups), the first point selects the element under it and starts the line, and the second ends it. With the Grid tool on, the first point starts a grid line and the second ends it (a grid line is drawn in the plan, too).",
            json!({"x":{"type":"number"},"y":{"type":"number"},"rotation":{"type":"number","description":"Door and Window: the way the width runs, in degrees from the x axis"},"mirrored":{"type":"boolean","description":"Door: hinged at the end of its width and not at its start"}}), &["x","y"], false),
        tool("modeller_options", "The Modeller: the design options and variants of the modelled project. action list (default) gives the options (id, name, group, elements, takes_away), the variants, the variant shown, the option edited, whether the project is kept in Git and what the variant shown holds (elements, wall and slab volume in m3). add_option (name, group: options of one group exclude each other), add_variant (name, options: their ids), assign (ids, option: its id, none for the base), take_away (option, ids, removed: false gives them back), edit (option: new elements go into it; none for the base), activate (variant: its name; none for the base alone), git (on: keep the project in Git; every save then writes a file per option and variant and commits them), delete_option (option), delete_variant (variant), quantities (variant), housing_demo (a terraced house with a dormer, two extensions of one group and a garage, in the variants Basis, Comfort and Maximaal).",
            json!({"action":{"type":"string","enum":["list","add_option","add_variant","assign","take_away","edit","activate","git","delete_option","delete_variant","quantities","housing_demo"]},"name":{"type":"string"},"group":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"ids":{"type":"array","items":{"type":"integer"}},"option":{"type":"string"},"variant":{"type":"string"},"removed":{"type":"boolean"},"on":{"type":"boolean"}}), &[], false),
        tool("place_cursor", "The Modeller: put the 3D cursor under a pixel of the last viewport screenshot, as Shift + the right button does. It lands on a point of an element near it, else on the level worked on.",
            json!({ "x": { "type": "number" }, "y": { "type": "number" } }), &["x", "y"], false),
        tool("click_drawing", "The Modeller: click on the drawing shown (a floor plan, a section or an elevation) at pixels of the last viewport screenshot, one after the other, as the mouse does. With a tool of the Annotate or Project tab on (ui_press its button first) the clicks place what it places: two for a section or a dimension, two for a line, a rectangle or a circle, one for a text; without a tool a click picks a dimension, a text or a section line.",
            json!({ "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 1, "description": "The clicks in order, each [x, y]" } }), &["points"], false),
        tool("export_drawing", "Write the drawing of the sheet or view shown in the active tab to a file, as its Export button does: the format is the path's extension (pdf, svg, dxf, dwg, png or ifccad).",
            json!({ "path": { "type": "string", "description": "Where to write it (absolute)" } }), &["path"], false),
        tool("tool_type", "The Modeller: the Type list of the tool that is on (Wall, Slab, Column, Beam, Curtain wall, and the building systems: Timber frame, Mass timber, Steel frame, Masonry and the others; a roof's types are the Roof tool's, its roof systems among them). Without a type it lists the types with their ids and names and tells which is picked; with one (an id or a name, exact, else the first that contains it) it picks that type, as choosing it in the list does. Use ui_select for the list in the GUI.",
            json!({
                "type": { "type": "string", "description": "The type to pick: its id or its name" },
                "language": { "type": "string", "description": "The language of the names: en, nl, de or fr" }
            }), &[], false),
        tool("tool_option", "The Modeller: the other lists of the strip of the tool that is on: the material of a wall, a floor or a roof (its type is then the one of that material alone, as thick as the Thickness field says, and its cut is hatched as the material; '-' for none), the service of a duct, pipe, cable tray or appliance (supply air, heating supply, cold water, ...; '-' for none) the kind of an appliance (radiator, boiler, pump, ...) and the kind of a cast-in item (threaded coupler, lifting anchor, sleeve, channel, cast-in plate; in English or as shown, e.g. koppelanker, hijsanker, doorvoer, UNP-profiel, instortplaat), as list 'kind'. Without a value it gives the lists with what they offer and what is picked; with a list and a value (a name in English or as shown, any case) it picks that, as choosing it in the list does. Use ui_select for a list in the GUI.",
            json!({
                "list": { "type": "string", "enum": ["material", "service", "kind"], "description": "The list to pick in" },
                "value": { "type": "string", "description": "What to pick: its name" },
                "language": { "type": "string", "description": "The language of the names shown: en, nl, de or fr" }
            }), &[], false),
        tool("hatch_standard", "The Modeller: the hatch standard the project's drawings hatch what is cut by: NEN 47 in colour (key openaec: the signs of NEN 47 on a colour, and more kinds of material; the one a project starts with) or NEN 47 (key nen47: the signs in black on the paper), or the pattern by the kind of material of ISO 128 (iso128), DIN 1356 (din1356) or ANSI (ansi), drawn schematically. Without a standard it lists them and says which is chosen; with one (its key or its name) it chooses that, as the list of the house style does, and the drawings follow.",
            json!({ "standard": { "type": "string", "description": "The standard to choose: nen47, openaec, or one of the project's own" } }), &[], false),
        tool("element_drawings", "The Modeller: write the element drawings of the framed systems (timber frames, steel frames, metal stud walls) into a folder, as the Element drawings button of the properties panel does: for every prefab unit the drawing of its frame with its dimensions and the list of its members, then one of every layer with boards or battens. Of every framed system, or of the selected ones with selection: true. Returns the files written. With sheets: true they are put on sheets of the project instead, one per prefab unit, and follow the model; with set: true as well the whole drawing set of the building is made: the list of drawings, elevations, façade fragments and a section, the building in space with its timber list, details, floor plans and the units.",
            json!({
                "folder": { "type": "string", "description": "The folder to write into (absolute); made when it is not there. Needed unless sheets is true" },
                "sheets": { "type": "boolean", "description": "Put the drawings on sheets of the project instead of writing files" },
                "set": { "type": "boolean", "description": "With sheets: the whole drawing set of the building, not the units alone" },
                "format": { "type": "string", "enum": ["pdf", "svg", "dxf", "dwg", "png", "ifccad"], "description": "pdf when left out" },
                "selection": { "type": "boolean", "description": "Only the selected systems" },
                "language": { "type": "string", "description": "The language of the material names: en, nl, de or fr" }
            }), &[], false),
        tool("open_drawing", "The project's own drawings: without a name, lists its floor plans, sections and elevations, and sheets; with one, opens that drawing in its tab (exact name, else the first that contains it).",
            json!({ "name": { "type": "string" } }), &[], false),
        tool("place_view", "The Modeller: put a floor plan, a section or an elevation of the project on one of its sheets, in the middle of the paper, as dragging it there from the list of views does. Both by name (exact, else the first that contains it); open_drawing lists them. With at (the middle of what shows of the view, in mm from the lower left corner of the paper) or scale a view already on the sheet is moved or drawn at that scale instead.",
            json!({
                "sheet": { "type": "string" }, "view": { "type": "string" },
                "at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "The middle of the view, in millimetres from the lower left corner of the paper" },
                "scale": { "type": "number", "description": "The 100 of 1 : 100" }
            }), &["sheet", "view"], false),
        tool("hover", "Rest the pointer on a pixel of the last viewport screenshot, as moving the mouse there does: a tool's preview runs to it, and elements grabbed with G follow it.",
            json!({ "x": { "type": "number" }, "y": { "type": "number" } }), &["x", "y"], false),
        tool("right_click", "Press the right button on a pixel of the last viewport screenshot, as the mouse does: in the Modeller it ends the command that runs (a tool, a chain of walls, a move or copy, a sketch's line) or makes the element of a sketch outline that closes; with nothing running it opens the menu. Tells whether the menu opened.",
            json!({ "x": { "type": "number" }, "y": { "type": "number" } }), &["x", "y"], false),
        tool("drag", "The Modeller, with Select or mesh editing active: drag with the left button from one pixel of the last viewport screenshot to another, as the mouse does. In 3D both drag directions select intersecting elements and grid lines. In fixed views and mesh editing a rightward box selects enclosed items and a leftward box selects intersecting items. In mesh editing mesh_vertices counts the selected vertices. A drag starting on a picked grid line moves the picked grid lines. Tells what is selected after it and whether grid lines moved.",
            json!({
                "from": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                "to": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                "add": { "type": "boolean", "description": "Shift held: add to what is selected" }
            }), &["from", "to"], false),
        tool("drag_handle", "The Modeller: drag a handle of the viewport from one pixel of the last viewport screenshot to another, as the mouse does: a grip of the selected element (a wall's ends, middle and top; a floor's edges, top and underside), or a point in edit mode or in a floor's sketch. Without from it lists where the handles are.",
            json!({
                "from": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                "to": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }
            }), &[], false),
        tool("edit_points", "The Pointcloud product: pick, delete, move and scale the points of the open point cloud, as its right pane does, every step to take back with undo (the last eight). The points are those the 3D view draws; the file is left as it is. 'picking' switches the Drag a box tool on or off; with it on, 'pick_box' picks the points in a rectangle between two pixels of the last viewport screenshot (as 'drag' does), 'pick_class' the points of a class or scan, 'pick_all' and 'pick_none' all or none; 'delete' takes the picked points out; 'move' and 'scale' change the picked points, or all points when none is picked. Returns how many points are picked and how many there are.",
            json!({
                "action": { "type": "string", "enum": ["picking", "pick_box", "pick_class", "pick_all", "pick_none", "delete", "move", "scale"] },
                "on": { "type": "boolean", "description": "picking: switch on (true) or off (false); default: toggle" },
                "from": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "pick_box: one corner, in pixels of the last viewport screenshot" },
                "to": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "pick_box: the opposite corner" },
                "add": { "type": "boolean", "description": "pick_box: add to what is picked (Shift)" },
                "class": { "type": "string", "description": "pick_class: the name of a class or scan, such as Ground or Building" },
                "by": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "move: metres along x, y and z" },
                "factor": { "type": "number", "description": "scale: the factor, above 0, about the centre of the picked points" }
            }), &["action"], false),
        // the window itself, as a person drives it
        tool("ui_controls", "The controls the window shows now (buttons, tabs, fields, checkboxes, lists), each with its index, role, accessible name, value, state (disabled, checked, selected) and bounds in window pixels. Use names or indices with ui_press and ui_type. In the Validator, validator gives models, checked_models, ids, running, reporting and notice. Wait until running is false and check notice after exporting.",
            json!({
                "filter": { "type": "string", "description": "Only controls whose name contains this, or whose role is this (e.g. button)" },
                "all": { "type": "boolean", "description": "Also areas and labels, not only controls" },
                "texts": { "type": "boolean", "description": "Also the texts the window shows, each with its bounds; ui_press takes such a text as a name" }
            }), &[], true),
        tool("ui_select", "Inspect or choose a dropdown in the active GUI. Use an index from ui_controls or the control name. Omit option and option_index to list labels in display order. Use exactly one to choose. The control object describes the state before selection. Refresh ui_controls to see the resulting state.",
            json!({
                "name": { "type": "string" },
                "index": { "type": "integer", "minimum": 0 },
                "nth": { "type": "integer", "minimum": 0 },
                "option": { "type": "string", "description": "Exact label ignoring case" },
                "option_index": { "type": "integer", "minimum": 0, "description": "Zero-based option position" },
                "dry_run": { "type": "boolean", "description": "Return the action without applying it" }
            }), &[], false),
        tool("ui_wheel", "Turn the wheel over a window point without clicking it: a view zooms (positive steps zoom in), a list or panel scrolls (negative steps go down). ui_controls and ui_press lay a panel out from its top, and find what lies below its end by name: a point ('at') in a scrolled panel is not what the window shows there. Coordinates use the logical pixels of ui_controls.",
            json!({
                "at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                "steps": { "type": "number", "minimum": -32, "maximum": 32 }
            }), &["at", "steps"], false),
        tool("ui_press", "Click a control of the window, as a mouse click does: the click goes through the widget, which sends what it sends (or nothing when it does not answer). Returns the messages it sent; 'answered': false means the control did nothing. Without file_path a file dialog opens normally. Poll ui_controls.validator for status after a Validator action.",
            json!({
                "option": { "type": "string", "description": "For a dropdown, the option label as returned by ui_select" },
                "option_index": { "type": "integer", "minimum": 0 },
                "file_path": { "type": "string", "description": "Supply the local file chosen for Open/Add model or Validator IDS, rules, BCF and report buttons. The clicked button determines the file type." },
                "overwrite": { "type": "boolean", "description": "Allow replacing an existing output file with file_path (default false)." },
                "name": { "type": "string", "description": "The control's accessible name, as ui_controls lists it (exact, else contains; any case). Where no control has it, the text of that wording the window shows is clicked" },
                "at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "In place of a control: a point of the window to click, [x, y] in the pixels ui_controls gives bounds in (its size). For what a panel shows that ui_controls does not list. ui_type and ui_key take it too." },
                "to": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "With at: a drag with the left button from at to here, as for a grip of a drawing's crop, a view on a sheet or a dimension" },
                "role": { "type": "string", "description": "Only controls of this role (Button, Tab, CheckBox, TextField, ComboBox, Switch, ...)" },
                "nth": { "type": "integer", "description": "Which of the controls that match (from 0)" },
                "index": { "type": "integer", "description": "The control's index from ui_controls, instead of a name" },
                "dry_run": { "type": "boolean", "description": "Only tell what the click would send; do not act on it" }
            }), &[], false),
        tool("ui_button", "Press a button of the ribbon, a menu or a shortcut by its fixed name (view.wireframe, grid.lock), whatever page of the ribbon is open. Without id: the names of all buttons, or with search those that fit, with their label, shortcut, and whether they are enabled and on. One that asks for a file takes file_path.",
            json!({
                "id": { "type": "string", "description": "The name of the button to press" },
                "search": { "type": "string", "description": "Instead of id: words to find buttons by" },
                "max": { "type": "integer", "description": "At most this many found (default 20)" },
                "file_path": { "type": "string", "description": "The file for a button that asks for one" },
                "overwrite": { "type": "boolean", "description": "Replace an existing output file (default false)" }
            }), &[], false),
        tool("ui_type", "Click a text field of the window and type into it, as a person types: its old text goes first unless replace is false.",
            json!({
                "name": { "type": "string" }, "role": { "type": "string" }, "nth": { "type": "integer" }, "index": { "type": "integer" },
                "text": { "type": "string" },
                "replace": { "type": "boolean", "description": "Clear the field first (default true)" },
                "dry_run": { "type": "boolean" }
            }), &["text"], false),
        tool("ui_key", "Press a key in the window (Enter, Escape, Tab, Delete, Backspace, PageUp, PageDown, F1 to F12, a letter or a digit), after clicking a control when one is named. With no control named, a key no field takes is the window's own: a shortcut, or a key of the Modeller (W wall, Tab edit mode or sketch, L R A T in a sketch, G X Y Z in edit mode). shift, ctrl: held with it.",
            json!({ "key": { "type": "string" }, "name": { "type": "string" }, "index": { "type": "integer" }, "shift": { "type": "boolean" }, "ctrl": { "type": "boolean" }, "dry_run": { "type": "boolean" } }), &["key"], false),
        // the BIM Validator
        tool("collab_state", "The BIM Validator: who you are (the author of issues), the rule set in use and those to choose from, the number of issues and open issues, the BCF file, the issue shown, checked models, clashes, the team that issues can be assigned to and the open models.", json!({}), &[], true),
        tool("collab_issue", "Issues (BCF topics): list, get one with its comments, make a new one of the view as it is (camera, selection, hidden elements, section plane), update its fields, comment, show it (go to its viewpoint) or remove it.",
            json!({
                "action": { "type": "string", "enum": ["list", "get", "new", "update", "comment", "show", "remove"] },
                "guid": { "type": "string", "description": "The issue (default: the one shown)" },
                "index": { "type": "integer", "description": "The issue by its place in the list (from 0), instead of guid" },
                "status": { "type": "string", "description": "list: only this status; new/update: Open, In Progress, Resolved or Closed" },
                "sort": { "type": "string", "enum": ["none", "title", "status", "priority", "assigned_to", "due_date", "changed"], "description": "list: the order, as in the panel" },
                "group": { "type": "string", "enum": ["none", "status", "priority", "type", "assigned_to", "label"], "description": "list: the issues of a value after each other, each with its group" },
                "title": { "type": "string" }, "description": { "type": "string" },
                "priority": { "type": "string", "description": "Low, Normal, High or Critical" },
                "type": { "type": "string", "description": "Issue, Clash, Remark, Request or Fault" },
                "assigned_to": { "type": "string", "description": "Who takes it on: a name or e-mail" },
                "due_date": { "type": "string", "description": "YYYY-MM-DD" },
                "labels": { "type": ["array", "string"], "description": "A list, or a text with commas between them" },
                "text": { "type": "string", "description": "comment: its text" },
                "viewpoint": { "type": "integer", "description": "show: which viewpoint (from 0)" },
                "offset": { "type": "integer", "description": "list: skip this many (default 0)" },
                "limit": { "type": "integer", "description": "list: at most this many (default 200, at most 1000)" }
            }), &["action"], false),
        tool("collab_bcf", "BCF files to and from the other parties. open takes in a .bcfzip / .bcf (BCF 2.0, 2.1 or 3.0): with no issues yet it is the project's issues, else its issues are merged in (new ones added; of one both have the later change stands, with the comments of both) and the answer says how many were new and updated. save writes all issues as BCF 2.1 (or 3.0 with version). send writes the issues for a party (open ones only unless open_only is false) and notes it in the list of exchanges. With guids, save and send write those issues alone, with their viewpoints.",
            json!({ "guids": { "type": "array", "items": { "type": "string" }, "description": "save, send: only these issues" }, "action": { "type": "string", "enum": ["open", "save", "send"] }, "path": { "type": "string" }, "version": { "type": "string", "enum": ["2.1", "3.0"] }, "party": { "type": "string", "description": "send: whom it goes to; open: whom it comes from" }, "open_only": { "type": "boolean" } }), &["action", "path"], false),
        tool("collab_rules", "Rule sets: list them (checks and clash tests, each with all its fields: kind hard, clearance, sight, frame, above, measure, must or free (room to work at the first side, clearance_mm deep, on one side or with both_sides on both); measure (volume, area, height, count, orientation) with bound_min and bound_max; except; a side taking what an earlier test found with a.found_by), select one (NL BIM Basis ILS, RVB BIM-norm 1.1, basic check, coordination of structure and services, or one opened), open or save a rule set file (.rules.json), load an IDS into it, or set the built-in model checks, the BIM basis ILS profile and who you are.",
            json!({
                "action": { "type": "string", "enum": ["list", "select", "open", "save", "load_ids", "set"] },
                "rule_set": { "type": ["integer", "string"], "description": "select: index or name" },
                "path": { "type": "string" },
                "model_checks": { "type": "boolean" }, "ils": { "type": "boolean" }, "rooms": { "type": "boolean", "description": "set: the checks of the rooms" },
                "clash_limit": { "type": "integer", "description": "set: the most clashes a run keeps (1 to 200000, 5000 at first)" },
                "user": { "type": "string", "description": "set: your name or e-mail, the author of what you make" }
            }), &["action"], false),
        #[cfg(feature = "validator")]
        tool("validate_ifc", "Run the Validator without a window or graphics adapter. Independent of the open project. Returns failed rule count and summary. Reports and BCF are optional new files. PDF omits viewport screenshots.", json!({
            "path": {"type":"string"},
            "rules": {"type":"string"},
            "language": {"type":"string"},
            "ids": {"type":"array","items":{"type":"string"}},
            "reports": {"type":"array","items":{"type":"string"},"description":"New output paths (.json, .html, .csv, .xlsx, .pdf)"},
            "issues": {"type":"string","description":"New .bcf or .bcfzip path"},
            "issues_per": {"type":"string","enum":["rule","finding","rule-storey"],"description":"What each issue holds: a failed rule with all its elements (rule, as left out), one element (finding), or a rule on one storey (rule-storey)"}
        }), &["path"], false),
        #[cfg(feature = "validator")]
        tool("optimize_ifc", "Write a new compact .ifc or a lossless .ifczip from a local .ifc source without opening a window. Returns both sizes in bytes.", json!({
            "path": {"type":"string"},
            "output": {"type":"string"}
        }), &["path","output"], false),
        tool("collab_check", "Check the open IFC models on the rule set in use (IDS, model checks, BIM basis ILS, rooms/doors/escape routes/fire when on) and wait for the outcome: per model and per rule passed, failed or not checkable, with counts. class (codes or names of the rule set's classifications: 21, 5*) holds the findings to its elements: in_class says how many of a rule are; an empty text takes the filter off.", json!({ "class": { "type": "string" } }), &[], false),
        tool("collab_server", "The project's issues on a BCF server (the open BCF API of buildingSMART, 2.1 or 3.0). set names the server (base: its address up to /bcf, token: the person's bearer token, project: its id or name, the first when left out) and brings the issues here and there to the same; sync does that again; off lets the server go. Topics, comments and viewpoints with their pictures go both ways; of an issue both changed the last change stands.",
            json!({ "action": { "type": "string", "enum": ["set", "sync", "off"] }, "base": { "type": "string" }, "token": { "type": "string" }, "project": { "type": "string" } }), &[], false),
        tool("collab_house", "The house the PDF reports are in the style of: the firm's name beside the logo, the colour of the bars and lines (#RRGGBB), and a logo file (SVG, PNG or JPEG; null for none). What is left empty follows the project's house style. Kept between sessions. brand gives the project the house style of an office: a brand.yaml, or the folder it is in with its logo; its name, colours, typefaces and logo go into the reports, the sheets and the saved project. Returns what is set.",
            json!({ "brand": { "type": "string", "description": "A brand.yaml or the folder it is in" }, "company": { "type": "string" }, "accent": { "type": "string" }, "logo": { "type": ["string", "null"] } }), &[], false),
        tool("collab_share", "Share the project through a folder (a network drive or a synced folder): the issues, each as a BCF file of its own, and the decisions on clashes. set names the folder and syncs, sync brings both sides to the same (the last change of an issue stands, with the comments of both), off stops sharing. With daily on, each day that was checked gets a summary in the folder for everyone (what passed, failed and changed since the last earlier day); the answer gives the last one.",
            json!({ "action": { "type": "string", "enum": ["set", "sync", "off"] }, "folder": { "type": "string" }, "daily": { "type": "boolean" } }), &[], false),
        tool("collab_cloud", "A point cloud against the model (both open together): the distance of each point to the model's surfaces. Colours the points (green within the tolerance, red at twice it, grey with no surface within half a metre) and answers with the counts, the mean and worst distance and the places where the most points are off. action off gives the cloud its own colours back.",
            json!({ "tolerance_mm": { "type": "number" }, "action": { "type": "string", "enum": ["compare", "align", "off"], "description": "align moves the scan onto the model (a move and a turn about the vertical) and compares" } }), &[], false),
        tool("collab_colours", "Colour the model by a property: each value its own colour, elements without one grey. Gives the legend (value, colour, count). Property: model, layer, class, type or any property key of the elements; none switches the colours off.",
            json!({ "property": { "type": "string" } }), &[], false),
        tool("collab_sets", "Selection sets of the rule set: list them, save the selection as one (by the elements' GlobalIds), add one by property value (* for any), select, isolate or hide one, remove one.",
            json!({
                "action": { "type": "string", "enum": ["list", "save", "add", "select", "isolate", "hide", "remove"] },
                "name": { "type": "string" }, "property": { "type": "string" }, "value": { "type": "string" }, "index": { "type": "integer" }
            }), &[], false),
        tool("collab_views", "Views made of rules, kept in the rule set: each rule takes elements (take: {classes: [\"IfcWall*\"], models, layers, names}, and/or a property with a value, * for any) and hides them or shows them in a colour ([r, g, b], none: their own) and transparency (per cent); the first rule that takes an element counts; others: as_they_are, see_through or hidden. list them, save one (with index: in its place), show one (gives the elements per rule), off, remove one.",
            json!({
                "action": { "type": "string", "enum": ["list", "save", "show", "off", "remove"] },
                "index": { "type": "integer" },
                "view": { "type": "object", "description": "{name, rules: [{take, property, value, hide, colour, transparency}], others}" }
            }), &[], false),
        tool("collab_classification", "The project's classifications by rules, kept in the rule set: each class (code, name, colour) takes the elements of its rules (take: {classes: [\"IfcWall*\"], models, layers}, conditions: [{property, value}] all holding; values with * ? and | between choices, any case, or a regular expression between slashes: /^W-\\d{3}/; the property @classes-in-file is what the IFC file itself gives the element); the first class that takes an element wins, with all: true on the classification every class that does counts. An element's class is the property @classification:<name>, for collab_colours, collab_takeoff, collab_sets and collab_views. list (also how many classifications and pairs the project file keeps: all of the rule set in use, written with the project and put back when it opens), example (adds NL-SfB), save one (with index: in its place), remove, colour the model by one, report (elements per class per model, and the first that no class takes). The matrix of classes: matrix lists its pairs, pair saves one ({classification, a: \"5*\", b: \"2*\", tolerance_mm, severity: critical|moderate|low, accept, on}; with index: in its place), pair_remove; its pairs run as clash tests with collab_clashes.",
            json!({
                "action": { "type": "string", "enum": ["list", "example", "save", "remove", "colour", "report", "matrix", "pair", "pair_remove"] },
                "index": { "type": "integer" },
                "pair": { "type": "object" },
                "classification": { "type": "object", "description": "{name, classes: [{code, name, colour: [r,g,b], rules: [{take, conditions: [{property, value}]}]}]}" }
            }), &[], false),
        tool("collab_takeoff", "Information takeoff: the elements (by class, e.g. [\"IfcWall*\"], and/or a property value) grouped by up to two properties (model, layer, class, type or a property key), with count, length, area and volume from the geometry; or with across (a property) a column per value of it, and under them the sum of what shows says. make shows it as a table under the 3D view (Excel from there) and returns its rows; keep stores it in the rule set (with a name alone: the one made last, under that name); list gives those kept.",
            json!({
                "action": { "type": "string", "enum": ["make", "keep", "list"] },
                "name": { "type": "string" }, "classes": { "type": "array", "items": { "type": "string" } },
                "property": { "type": "string" }, "value": { "type": "string" },
                "group_by": { "type": "array", "items": { "type": "string" } },
                "across": { "type": "string" }, "shows": { "type": "string", "enum": ["count", "length", "area", "volume"] }
            }), &[], false),
        tool("collab_clashes", "Clash tests: run those of the rule set (its list and its discipline matrix) on the open models and wait for them, list the clashes found (a clearance clash with its two nearest points, nearest: [[x,y,z],[x,y,z]], and its distance_mm), group them (by the element they share, by place or by a property of the first element), open a group, pick one (select both elements and frame where they clash), cut a section box around one (section), decide on one (accepted, rejected, open), comment on one or on a group (seen by everyone the project is shared with, and taken along by the issue made of it), make an issue of one or of all (one per group), each with a picture of its clashes. list with class (21, 5*) gives only those with an element of such a class of the rule set's classifications, until class is an empty text.",
            json!({
                "class": { "type": "string" },
                "action": { "type": "string", "enum": ["run", "list", "group", "open_group", "pick", "section", "decide", "comment", "issue", "issues"] },
                "index": { "type": "integer" },
                "by": { "type": "string", "enum": ["off", "element", "place", "property"], "description": "group: how the clashes are grouped; by property, with property: the name of the property of the first element of a clash" },
                "property": { "type": "string", "description": "group by property: the property to group by; list then gives each clash its group_value" },
                "group": { "type": "integer", "description": "open_group, comment: the group's number, as list gives it" },
                "text": { "type": "string", "description": "comment: what is said, of the clash (index) or of all clashes of the group (group)" },
                "decision": { "type": "string", "enum": ["open", "accepted", "rejected"] },
                "selection": { "type": "boolean", "description": "run: the selected elements against the rest" },
                "offset": { "type": "integer" }, "limit": { "type": "integer" }
            }), &["action"], false),
        tool("collab_compare", "Compare two versions of a model open together (by their place among the open models): elements added, removed and changed (properties, place or size), known by their GlobalId.",
            json!({ "old": { "type": "integer" }, "new": { "type": "integer" } }), &[], false),
        tool("collab_export", "Save a report: the issues as a page with pictures (issues), the check as HTML, CSV or JSON, a short summary of the check as text with what changed since the check before (summary), the clashes as CSV, or as PDF in the house style: the checks, the clashes (each group with a picture of the view on it) and the issues with their pictures (pdf; it answers at once and is written when its pictures are taken: wait until collab_state says report false), the issues alone (issues_pdf), or all as an Excel workbook (xlsx: rules, findings, clash groups, clashes, issues).",
            json!({ "kind": { "type": "string", "enum": ["issues", "html", "csv", "json", "clashes", "pdf", "issues_pdf", "xlsx", "summary"] }, "path": { "type": "string" } }), &["path"], false),
    ]
}

/// The name of a tool in the SuperCloud: the contract's name, else the prefix plus the name.
pub fn prefixed_name(name: &str) -> String {
    match CONTRACT_NAMES.iter().find(|(plain, _)| *plain == name) {
        Some((_, contract)) => contract.to_string(),
        None => format!("{PREFIX}{name}"),
    }
}

/// The viewer command behind a tool name: the plain name, the prefixed one or the contract's.
pub fn command_of(name: &str) -> Option<String> {
    let plain = CONTRACT_NAMES
        .iter()
        .find(|(_, contract)| *contract == name)
        .map(|(plain, _)| plain.to_string())
        .or_else(|| COMMAND_TOOLS.iter().find(|(shown, _)| *shown == name).map(|(_, plain)| plain.to_string()))
        .unwrap_or_else(|| name.strip_prefix(PREFIX).unwrap_or(name).to_string());
    // (the definitions are long: their names are looked up once)
    static NAMES: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| tools().iter().chain(&command_tools()).filter_map(|t| t["name"].as_str().map(str::to_string)).collect());
    names.contains(&plain).then_some(plain)
}

/// The tools as `tools/list` gives them: with the SuperCloud names when `prefixed`.
pub fn tool_list(names: Names) -> Vec<Value> {
    let mut all = command_tools().to_vec();
    if names != Names::Commands {
        all.extend(tools());
    } else {
        for t in &mut all {
            for key in ["name", "description"] {
                t[key] = json!(with_shown_names(t[key].as_str().unwrap_or_default()));
            }
        }
    }
    let mut tools = all;
    if names == Names::Prefixed {
        for t in &mut tools {
            let name = prefixed_name(t["name"].as_str().unwrap_or_default());
            t["name"] = json!(name);
        }
    }
    tools
}

/// How long a command may take: opening and saving a large model takes minutes.
pub fn timeout_of(command: &str) -> Duration {
    Duration::from_secs(if matches!(command, "open_file" | "save_file" | "model_run" | "validate_ifc" | "optimize_ifc" | "collab_check" | "collab_clashes" | "collab_compare" | "collab_takeoff" | "collab_cloud") { 900 } else { 60 })
}

/// How a tool call reaches the viewer: command, arguments, time-out; the viewer's answer.
pub type Call<'a> = dyn FnMut(&str, &Value, Duration) -> Result<Value, String> + 'a;

fn call_tool(call: &mut Call, name: &str, args: &Value) -> Value {
    let Some(command) = command_of(name) else {
        return json!({ "content": [{ "type": "text", "text": format!("unknown tool '{name}'") }], "isError": true });
    };
    if let Some(why) = refused(&command, name, args) {
        return json!({ "content": [{ "type": "text", "text": why }], "isError": true });
    }
    if command == "command_list" {
        return json!({ "content": [{ "type": "text", "text": list_commands(args).to_string() }], "isError": false });
    }
    if command == "command_run" {
        let (content, failed) = run_commands(call, args);
        return json!({ "content": content, "isError": failed });
    }
    match call(&command, args, timeout_of(&command)) {
        Ok(mut result) => {
            let image = result.as_object_mut().and_then(|o| o.remove("png_base64"));
            // compact: answers stay small for the assistant
            let text = serde_json::to_string(&result).unwrap_or_default();
            let mut content = vec![];
            if let Some(Value::String(data)) = image {
                content.push(json!({ "type": "image", "data": data, "mimeType": "image/png" }));
            }
            content.push(json!({ "type": "text", "text": text }));
            json!({ "content": content, "isError": false })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

/// Answers one JSON-RPC message; `None` for a notification.
pub fn handle(msg: &Value, names: Names, call: &mut Call) -> Option<Value> {
    let id = msg.get("id")?.clone(); // notifications get no answer
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let result = match msg["method"].as_str().unwrap_or("") {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = PROTOCOL_VERSIONS.iter().find(|v| **v == asked).unwrap_or(&PROTOCOL_VERSIONS[0]);
            let instructions = match names {
                Names::Prefixed => format!("{INSTRUCTIONS}{PREFIXED_NOTE}{MODELLING}"),
                Names::Commands => format!("{}{}", super::commands::renamed(INSTRUCTIONS), super::commands::renamed(MODELLING)),
                Names::Plain => format!("{INSTRUCTIONS}{MODELLING}"),
            };
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "open-3d-viewer", "title": "Open BIM Suite", "version": env!("CARGO_PKG_VERSION") },
                "instructions": instructions,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tool_list(names) }),
        "tools/call" => call_tool(call, params["name"].as_str().unwrap_or(""), params.get("arguments").unwrap_or(&json!({}))),
        method => {
            return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method not found: {method}") } }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Answers a message or a batch as text; `None` when it held only notifications.
pub fn handle_text(text: &str, names: Names, call: &mut Call) -> Option<String> {
    let answer = match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(batch)) => {
            let answers: Vec<Value> = batch.iter().filter_map(|m| handle(m, names, call)).collect();
            (!answers.is_empty()).then(|| Value::Array(answers))
        }
        Ok(msg) => handle(&msg, names, call),
        Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
    };
    answer.map(|a| a.to_string())
}

// ---- the HTTP endpoint (OpenAEC SuperCloud) -----------------------------------------------------

/// The shortest secret accepted.
const MIN_SECRET: usize = 16;
/// The largest request body (a JSON-RPC message).
const MAX_BODY: usize = 16 << 20;
/// The largest body under `/v1`, which every calculation service of the SuperCloud keeps to.
const MAX_INPUT: usize = 2 << 20;

/// What a program has to know of the paths it may ask without a token.
const HEALTH: [&str; 2] = ["/health", "/v1/health"];
const DESCRIPTION: &str = "/v1/openapi.json";

/// Gives the SHA-256 of bytes in hexadecimal; from the program, as this file uses no library.
pub type Digest = fn(&[u8]) -> String;

/// What the token of a client is held against.
#[derive(Clone)]
enum Secret {
    /// The token itself.
    Token(Arc<str>),
    /// Only its SHA-256: who reads the memory or the settings of the program cannot ask with it.
    /// More than one while a key is replaced by the next: both are taken then.
    Hash(Arc<[String]>, Digest),
}

impl Secret {
    fn fits(&self, token: &str) -> bool {
        match self {
            Self::Token(own) => same(token.as_bytes(), own.as_bytes()),
            Self::Hash(own, digest) => {
                let asked = digest(token.as_bytes());
                // (all of them, so the time says nothing of which it was)
                own.iter().fold(false, |fits, own| fits | same(asked.as_bytes(), own.as_bytes()))
            }
        }
    }
}

impl From<&str> for Secret {
    fn from(token: &str) -> Self {
        Self::Token(token.into())
    }
}

/// Where the viewer serves MCP over HTTP: `OPENAEC_MCP_POORT`, `OPENAEC_MCP_GEHEIM` (every
/// request sends `Authorization: Bearer <secret>`) and `OPENAEC_MCP_ADRES` (default `0.0.0.0`,
/// the container's internal network, in managed mode; else `127.0.0.1`).
pub struct HttpConfig {
    pub addr: IpAddr,
    pub port: u16,
    secret: Secret,
    /// The largest file a client may put (bytes).
    largest_file: usize,
}

impl std::fmt::Debug for HttpConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never the secret
        write!(f, "HttpConfig({}:{})", self.addr, self.port)
    }
}

impl HttpConfig {
    /// An endpoint of a program that is started for it alone.
    pub fn new(addr: IpAddr, port: u16, secret: String) -> Result<Self, String> {
        if secret.chars().count() < MIN_SECRET || !secret.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(format!("the token is at least {MIN_SECRET} letters, digits and signs, without spaces"));
        }
        Ok(Self { addr, port, secret: secret.as_str().into(), largest_file: MAX_FILE })
    }

    /// The same endpoint, which keeps only the SHA-256 of its token.
    pub fn hashed(mut self, digest: Digest) -> Self {
        if let Secret::Token(token) = &self.secret {
            self.secret = Secret::Hash([digest(token.as_bytes())].into(), digest);
        }
        self
    }

    /// An endpoint for the token with this SHA-256, which the program itself never knows; for each
    /// of them where there are more, with a comma or a space between.
    pub fn of_hash(addr: IpAddr, port: u16, sha256: &str, digest: Digest) -> Result<Self, String> {
        let all: Vec<String> = sha256.split(|c: char| c == ',' || c.is_whitespace()).filter(|one| !one.is_empty()).map(str::to_ascii_lowercase).collect();
        if all.is_empty() || all.iter().any(|one| one.len() != 64 || !one.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err("the SHA-256 of the key is 64 hexadecimal digits".into());
        }
        if all.len() > MAX_KEYS {
            return Err(format!("at most {MAX_KEYS} keys at once"));
        }
        Ok(Self { addr, port, secret: Secret::Hash(all.into(), digest), largest_file: MAX_FILE })
    }

    /// The same endpoint, which takes no file of more than `bytes`.
    pub fn with_files_of(mut self, bytes: usize) -> Self {
        self.largest_file = bytes.min(MAX_FILE);
        self
    }

    /// From the variables `var` gives: `None` when neither port nor secret is set, an error when
    /// they do not make a working endpoint.
    pub fn from_vars(var: impl Fn(&str) -> Option<String>, managed: bool) -> Option<Result<Self, String>> {
        let port = var("OPENAEC_MCP_POORT").filter(|v| !v.trim().is_empty());
        let secret = var("OPENAEC_MCP_GEHEIM").filter(|v| !v.is_empty());
        if port.is_none() && secret.is_none() {
            return None;
        }
        Some((|| {
            let port = port.ok_or("OPENAEC_MCP_GEHEIM is set but OPENAEC_MCP_POORT is not")?;
            let port: u16 = port.trim().parse().ok().filter(|p| *p > 0).ok_or(format!("OPENAEC_MCP_POORT={port} is not a port (1-65535)"))?;
            let secret = secret.ok_or("OPENAEC_MCP_POORT is set but OPENAEC_MCP_GEHEIM is not")?;
            if secret.chars().count() < MIN_SECRET {
                return Err(format!("OPENAEC_MCP_GEHEIM is shorter than {MIN_SECRET} characters"));
            }
            let addr = match var("OPENAEC_MCP_ADRES").filter(|v| !v.trim().is_empty()) {
                Some(a) => a.trim().parse().map_err(|_| format!("OPENAEC_MCP_ADRES={a} is not an IP address"))?,
                None if managed => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                None => IpAddr::V4(Ipv4Addr::LOCALHOST),
            };
            Ok(Self { addr, port, secret: secret.as_str().into(), largest_file: MAX_FILE })
        })())
    }

    /// From the environment of this process.
    pub fn from_env(managed: bool) -> Option<Result<Self, String>> {
        Self::from_vars(|name| std::env::var(name).ok(), managed)
    }

    /// Binds the endpoint and serves it on a thread of its own; `handler` answers a request body
    /// (JSON-RPC) with a response body, or `None` for notifications only.
    pub fn serve(self, handler: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> std::io::Result<()> {
        self.serve_with(handler, None).map(|_| ())
    }

    /// The same, with every path but `/mcp` for `api`. Gives the port it listens on.
    pub fn serve_with(self, handler: impl Fn(&str) -> Option<String> + Send + Sync + 'static, api: Option<Arc<Api>>) -> std::io::Result<u16> {
        let listener = TcpListener::bind((self.addr, self.port))?;
        let port = listener.local_addr()?.port();
        eprintln!("MCP server listening on http://{}:{port}/mcp", self.addr);
        let (secret, largest) = (self.secret, self.largest_file);
        let handler = Arc::new(handler);
        let active = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new().name("mcp-http".into()).spawn(move || {
            for stream in listener.incoming() {
                let mut stream = match stream {
                    Ok(stream) => stream,
                    // out of file descriptors and the like: wait for some to come free, not spin
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                };
                // a thread per connection, but not more than MAX_CONNECTIONS of them, taken
                // before the secret is checked: no flood of (slow) clients uses up the threads
                if active.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
                    active.fetch_sub(1, Ordering::AcqRel);
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                    let _ = send(&mut stream, Reply::refusal("", 503, "too many connections"));
                    continue;
                }
                let slot = Slot(active.clone());
                let (secret, handler, api) = (secret.clone(), handler.clone(), api.clone());
                let spawned = std::thread::Builder::new().spawn(move || {
                    let _slot = slot;
                    let _ = http_connection(stream, &secret, &*handler, api.as_deref(), largest);
                });
                // no thread to be had: the connection closes (and its slot comes free)
                if spawned.is_err() {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        })?;
        Ok(port)
    }
}

/// What answers the requests that are not MCP: method, path with its query, and body.
pub type Api = dyn Fn(&str, &str, &[u8]) -> Reply + Send + Sync;

/// An answer to a request that is not MCP.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(status: u16, value: &Value) -> Self {
        Self { status, content_type: "application/json", body: value.to_string().into_bytes() }
    }

    /// A refusal, in the one shape every service of the SuperCloud has: a code for programs, what
    /// is wrong and what to do about it. The addresses from before `/v1` also say it as `error`,
    /// as they always did.
    pub fn refusal(path: &str, status: u16, why: &str) -> Self {
        let (code, remedy) = match status {
            400 => ("bad_request", "Send a well-formed address, and a JSON object as the body."),
            401 => ("unauthorized", "Send the header Authorization: Bearer <key>, with the key this service was started with."),
            403 => ("forbidden", "Ask from a program instead of a browser, and stay within the work folder."),
            404 if path.contains("/files") => ("not_found", "GET /v1/files lists the work folder."),
            413 if path.contains("/files") => ("too_large", "Put a smaller file, or start the service with a larger --max-file."),
            404 => ("not_found", "GET /v1/tools lists the commands."),
            405 => ("method_not_allowed", "GET /v1/openapi.json says which method each address takes."),
            409 => ("exists", "Choose another name, or say that it may be replaced."),
            411 => ("length_required", "Send the header Content-Length."),
            413 => ("too_large", "Send less at once, or put a file in the work folder and name it."),
            422 => ("invalid_input", "Correct the input; GET /v1/tools says what each command takes."),
            503 => ("busy", "Ask again when a request before it is done."),
            504 => ("timeout", "Ask for less at once, or try again later."),
            _ => ("failed", "Try again; the log of the service may say more."),
        };
        let mut said = json!({ "error_code": code, "melding": why, "remedie": remedy });
        if !path.starts_with("/v1/") {
            said["error"] = json!(why);
        }
        Self::json(status, &said)
    }
}

/// The largest file a client puts, and the time it has for it.
const MAX_FILE: usize = 1 << 30;
const FILE_TIME: Duration = Duration::from_secs(600);
/// The most keys a service takes at the same time.
const MAX_KEYS: usize = 8;

/// Connections served at the same time; the next ones are refused at once.
const MAX_CONNECTIONS: usize = 32;
/// The time a client has for its whole request, head and body.
const REQUEST_TIME: Duration = Duration::from_secs(30);
/// What is read of a refused request's rest before closing, at most (and for a second at most).
const DRAIN: u64 = 64 << 10;

/// A connection's place among the [`MAX_CONNECTIONS`]; given back when the connection ends.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A stream whose reads stop at a deadline, not only after a pause: a client that sends a byte
/// now and then cannot hold its connection open.
struct Deadline {
    stream: TcpStream,
    until: Instant,
}

impl Read for Deadline {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "the request took too long"));
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

/// The parts of an HTTP request the endpoint looks at.
#[derive(Debug, Default)]
struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// An answer without a JSON-RPC body: status and text.
type Refusal = (u16, &'static str);

/// Whether the endpoint takes a request, before its body is read: no browser (a request with an
/// `Origin` header), the right secret, the path `/mcp` and the method POST.
fn admit(req: &Request, secret: &Secret) -> Result<(), Refusal> {
    known(req, secret)?;
    if req.path.split('?').next() != Some("/mcp") {
        return Err((404, "the MCP endpoint is /mcp"));
    }
    if req.method != "POST" {
        return Err((405, "only POST: this server sends no event stream"));
    }
    Ok(())
}

/// Whether a request comes from a client that may ask anything here: no browser, the right secret.
fn known(req: &Request, secret: &Secret) -> Result<(), Refusal> {
    if req.header("origin").is_some() {
        return Err((403, "requests from a browser (with an Origin header) are not accepted"));
    }
    let token = req.header("authorization").and_then(|v| v.split_once(' ')).filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer")).map(|(_, t)| t.trim());
    if !token.is_some_and(|t| secret.fits(t)) {
        return Err((401, "missing or wrong Authorization: Bearer <token>"));
    }
    Ok(())
}

/// Compares in constant time (for equal lengths).
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn read_request(reader: &mut impl BufRead) -> std::io::Result<Option<Request>> {
    let mut lines = vec![];
    loop {
        let mut line = String::new();
        if reader.by_ref().take(8192).read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']).to_string();
        if line.is_empty() {
            if lines.is_empty() {
                continue; // a stray empty line before the request
            }
            break;
        }
        if lines.len() > 100 {
            return Err(std::io::Error::other("too many headers"));
        }
        lines.push(line);
    }
    let mut parts = lines[0].split_whitespace();
    let mut req = Request { method: parts.next().unwrap_or("").to_string(), path: parts.next().unwrap_or("").to_string(), headers: vec![] };
    for line in &lines[1..] {
        if let Some((name, value)) = line.split_once(':') {
            req.headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    Ok(Some(req))
}

fn respond(stream: &mut TcpStream, status: u16, content_type: Option<&str>, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        409 => "Conflict",
        413 => "Payload Too Large",
        422 => "Unprocessable Content",
        500 => "Internal Server Error",
        504 => "Gateway Timeout",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n", body.len());
    if let Some(t) = content_type {
        head.push_str(&format!("Content-Type: {t}\r\n"));
    }
    match status {
        401 => head.push_str("WWW-Authenticate: Bearer\r\n"),
        405 => head.push_str("Allow: POST\r\n"),
        _ => {}
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// One request per connection: admit it, read the body, answer, close.
fn http_connection(stream: TcpStream, secret: &Secret, handler: &dyn Fn(&str) -> Option<String>, api: Option<&Api>, largest: usize) -> std::io::Result<()> {
    let mut write = stream.try_clone()?;
    // a client that does not take its answer does not hold the connection either
    write.set_write_timeout(Some(REQUEST_TIME))?;
    let mut reader = BufReader::new(Deadline { stream, until: Instant::now() + REQUEST_TIME });
    let answered = match read_request(&mut reader) {
        Ok(None) => Ok(()),
        Err(e) => Err(e),
        Ok(Some(req)) => match api.filter(|_| req.path.split('?').next() != Some("/mcp")) {
            Some(api) => answer_api(&req, &mut reader, &mut write, secret, api, largest),
            None => answer_request(&req, &mut reader, &mut write, secret, handler),
        },
    };
    // Close without a reset: a socket closed with unread data in it (a refused request's body)
    // sends RST, and the client may lose the answer. Only a little, briefly.
    let _ = write.shutdown(std::net::Shutdown::Write);
    reader.get_mut().until = Instant::now() + Duration::from_secs(1);
    let _ = std::io::copy(&mut reader.by_ref().take(DRAIN), &mut std::io::sink());
    answered
}

fn send(write: &mut TcpStream, r: Reply) -> std::io::Result<()> {
    respond(write, r.status, Some(r.content_type), &r.body)
}

/// A request that is not MCP: whether the program runs, or one for `api` of a client that is known.
fn answer_api(req: &Request, reader: &mut BufReader<Deadline>, write: &mut TcpStream, secret: &Secret, api: &Api, largest: usize) -> std::io::Result<()> {
    let refuse = |status: u16, why: &str| Reply::refusal(&req.path, status, why);
    if req.method == "GET" && HEALTH.contains(&req.path.as_str()) {
        // (a service that has more to say of itself says it)
        let own = api("GET", HEALTH[1], b"");
        let own = Some(own).filter(|own| own.status == 200 && serde_json::from_slice::<Value>(&own.body).is_ok_and(|said| said["status"] == "ok"));
        return send(write, own.unwrap_or_else(|| Reply::json(200, &json!({ "status": "ok", "name": "Open BIM Suite", "version": env!("CARGO_PKG_VERSION") }))));
    }
    // what the service can do is no secret: a client reads it before it has a key
    if req.method == "GET" && req.path == DESCRIPTION {
        return send(write, api(&req.method, &req.path, b""));
    }
    if let Err((status, why)) = known(req, secret) {
        return send(write, refuse(status, why));
    }
    if req.header("transfer-encoding").is_some() {
        return send(write, refuse(411, "send Content-Length, not chunks"));
    }
    let length = match req.header("content-length").map(str::parse::<usize>) {
        None if matches!(req.method.as_str(), "POST" | "PUT") => return send(write, refuse(411, "Content-Length is required")),
        None => 0,
        Some(Ok(length)) => length,
        Some(Err(_)) => return send(write, refuse(400, "Content-Length is not a number")),
    };
    let file = req.method == "PUT";
    let most = if file { largest } else if req.path.starts_with("/v1/") { MAX_INPUT } else { MAX_BODY };
    if length > most {
        return send(write, refuse(413, "the request is too large"));
    }
    if file {
        reader.get_mut().until = Instant::now() + FILE_TIME;
    }
    // clients that ask first (curl, with a larger body) wait for this before they send it
    if req.header("expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue")) {
        write.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    // (the room for it comes as it comes in, not at a client's word)
    let mut body = Vec::new();
    if reader.by_ref().take(length as u64).read_to_end(&mut body)? < length {
        return send(write, refuse(400, "the body is shorter than Content-Length says"));
    }
    send(write, api(&req.method, &req.path, &body))
}

fn answer_request(req: &Request, reader: &mut impl BufRead, write: &mut TcpStream, secret: &Secret, handler: &dyn Fn(&str) -> Option<String>) -> std::io::Result<()> {
    let refuse = |status: u16, why: &str| Reply::refusal(&req.path, status, why);
    if let Err((status, why)) = admit(req, secret) {
        return send(write, refuse(status, why));
    }
    if req.header("transfer-encoding").is_some() {
        return send(write, refuse(411, "send Content-Length, not chunks"));
    }
    let Some(length) = req.header("content-length").and_then(|v| v.parse::<usize>().ok()) else {
        return send(write, refuse(411, "Content-Length is required"));
    };
    if length > MAX_BODY {
        return send(write, refuse(413, "the request is too large"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let Ok(text) = String::from_utf8(body) else {
        return send(write, refuse(400, "the body is not UTF-8"));
    };
    match handler(&text) {
        Some(answer) => respond(write, 200, Some("application/json"), answer.as_bytes()),
        None => respond(write, 202, None, b""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_viewer() -> impl FnMut(&str, &Value, Duration) -> Result<Value, String> {
        |cmd: &str, _: &Value, _: Duration| Err(format!("no viewer for {cmd}"))
    }

    #[test]
    fn tools_have_unique_names_and_object_schemas() {
        for listed in [Names::Commands, Names::Plain, Names::Prefixed] {
            let (tools, prefixed) = (tool_list(listed), listed == Names::Prefixed);
            let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
            let n = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), n);
            assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"));
            assert_eq!(names.iter().all(|n| n.starts_with(PREFIX)), prefixed);
        }
    }

    #[test]
    fn a_client_sees_two_tools_and_reaches_every_command_through_them() {
        assert_eq!(tool_list(Names::Commands).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["suite_command_search", "suite_command_run"]);
        assert_eq!((command_of("suite_command_search").as_deref(), command_of("command_run").as_deref()), (Some("command_list"), Some("command_run")));
        // every command is listed once, under a name command_run takes
        let all = list_commands(&json!({}));
        assert!(all.get("commands").is_none(), "only the names, unasked");
        let all = all["names"].as_array().unwrap();
        assert_eq!(all.len(), tools().len() + model_commands().len());
        assert!(all.iter().all(|c| { let n = c.as_str().unwrap(); n.starts_with("model.") || plain_command(n).is_some() }));
        assert_eq!((plain_command("document.preview").as_deref(), all.iter().any(|c| c == "document.preview")), (Some("preview"), true));
        // what a client is shown before it does anything stays small
        let shown = json!(tool_list(Names::Commands)).to_string().len() + INSTRUCTIONS.len() + MODELLING.len();
        assert!(shown < 8000, "{shown}");
        let found = list_commands(&json!({ "ids": ["model.add"], "search": "clash" }));
        assert!(found["commands"].as_array().unwrap().iter().any(|c| c["params"]["kind"]["enum"][0] == "wall"));
    }

    #[test]
    fn an_unknown_parameter_is_refused_with_those_the_command_takes_before_anything_runs() {
        let mut ran = 0;
        let mut call = |_: &str, _: &Value, _: Duration| { ran += 1; Ok(json!({})) };
        let mut run = |commands: Value| run_list(&mut call, &json!({ "commands": commands }))["error"].as_str().unwrap_or_default().to_string();
        let why = run(json!([{ "id": "app.screenshot" }, { "id": "find_elements", "params": { "query": "wall" } }]));
        assert!(why.starts_with("command 2 (find_elements): unknown parameter query; find_elements takes") && why.contains("where") && why.contains("offset"), "{why}");
        assert!(run(json!([{ "id": "find_elements", "args": { "text": "wall" } }])).contains("unknown field args"));
        assert_eq!(run(json!([{ "id": "find_elements", "params": { "text": "wall", "limit": 5 } }])), "");
        assert_eq!(ran, 1, "the refused ones ran nothing");
        // called as a tool by itself too, by whichever name
        let mut none = no_viewer();
        for name in ["find_elements", "viewer3d_find_elements"] {
            let said = call_tool(&mut none, name, &json!({ "query": "wall" }));
            assert!(said["isError"] == true && said["content"][0]["text"].as_str().unwrap().contains(&format!("{name} takes")), "{said}");
        }
    }

    #[test]
    fn a_value_of_the_wrong_kind_and_a_missing_one_are_refused_before_anything_runs() {
        let mut ran = 0;
        let mut call = |_: &str, _: &Value, _: Duration| { ran += 1; Ok(json!({})) };
        for (id, params, said) in [
            ("element.get", json!({}), "id is required"),
            ("file.open", json!({ "path": 5 }), "path is a string"),
            ("opening.manage", json!({ "action": "set", "elements": ["window"] }), "elements"),
            ("opening.manage", json!({ "action": "set", "round": "yes" }), "round is a boolean"),
            ("element.find", json!({ "limit": "ten" }), "limit"),
        ] {
            let done = run_list(&mut call, &json!({ "commands": [{ "id": "document.inspect" }, { "id": id, "params": params }] }));
            let why = done["error"].as_str().unwrap_or_default();
            assert!(why.starts_with("command 2") && why.contains(said) && why.contains("Nothing was run"), "{id} {params}: {done}");
        }
        // one of several kinds, and nothing given, are right
        for (id, params) in [("get_element", json!({ "id": "12" })), ("get_element", json!({ "id": 12 })), ("find_elements", json!({ "text": null }))] {
            assert_eq!(refused(&command_of(id).unwrap(), id, &params), None, "{id} {params}");
        }
        assert_eq!(ran, 0);
        // the app itself is told by the kinds alone: a command says itself what it misses
        assert_eq!((mistyped("get_element", &json!({})), mistyped("openings", &json!({ "action": "nope", "_later": 1 }))), (None, None));
        assert!(mistyped("openings", &json!({ "elements": [1, "a"] })).is_some());
    }

    #[test]
    fn a_search_gives_the_best_first_and_no_more_than_asked() {
        let ids = |v: &Value| v["commands"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // a word of the name goes before one of the explanation, and not every word has to fit
        assert_eq!(ids(&list_commands(&json!({ "search": "edit.undo" })))[0], "edit.undo");
        assert_eq!(ids(&list_commands(&json!({ "search": "zzz screenshot" })))[0], "app.screenshot");
        // (words as "the" say nothing of a command, one as "model" is said of many)
        assert!(ids(&list_commands(&json!({ "search": "the" }))).is_empty());
        let many = list_commands(&json!({ "search": "model" }));
        assert_eq!(ids(&many).len(), 20);
        assert!(many["total"].as_u64().unwrap() > 20);
        assert_eq!(ids(&list_commands(&json!({ "search": "model", "max": 3 }))).len(), 3);
        // the words people use beside those of the command
        for (search, best) in [("video", "app.show"), ("rebar", "model.reinforce"), ("collision", "clash.manage"), ("storey height", "model.level"), ("unhide", "element.showAll")] {
            assert_eq!(ids(&list_commands(&json!({ "search": search })))[0], best, "{search}");
        }
        // nothing fits: the groups there are, to look further in
        let none = list_commands(&json!({ "search": "qqqq" }));
        assert!(ids(&none).is_empty() && none["groups"].as_array().unwrap().iter().any(|g| g == "model"), "{none}");
    }

    #[test]
    fn modelling_commands_that_follow_one_another_go_together() {
        let mut seen = Vec::new();
        let mut call = |cmd: &str, args: &Value, _: Duration| {
            seen.push((cmd.to_string(), args["commands"].as_array().map_or(0, Vec::len)));
            Ok(match cmd {
                "model_run" => json!({ "results": args["commands"].as_array().unwrap().iter().map(|_| json!({ "count": 1 })).collect::<Vec<_>>(), "joins": 9 }),
                "screenshot" => json!({ "width": 2, "png_base64": "AAAA" }),
                _ => json!({}),
            })
        };
        let ask = |commands: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "command_run", "arguments": { "commands": commands } } });
        let answer = handle(&ask(json!([{ "id": "file.open", "params": { "path": "a.ifcx" } }, { "id": "model.level" }, { "id": "model.add" }, { "id": "app.screenshot" }, { "id": "model.list" }])), Names::Commands, &mut call).unwrap();
        let content = answer["result"]["content"].as_array().unwrap();
        assert_eq!((content[0]["type"].as_str(), content[1]["type"].as_str(), answer["result"]["isError"].as_bool()), (Some("image"), Some("text"), Some(false)));
        // a command of the group that is none of the list goes by itself
        let own = handle(&ask(json!([{ "id": "model.reinforce", "params": { "elements": [1] } }])), Names::Commands, &mut |cmd: &str, _: &Value, _: Duration| Ok(json!({ "ran": cmd }))).unwrap();
        assert!(own["result"]["content"][0]["text"].as_str().unwrap().contains("\"ran\":\"reinforce\""), "{own}");
        // named as the other OpenAEC tools name them it runs too
        let other = handle(&ask(json!([{ "command": "document.inspect", "params": {} }])), Names::Commands, &mut |cmd: &str, _: &Value, _: Duration| Ok(json!({ "ran": cmd }))).unwrap();
        assert!(other["result"]["content"][0]["text"].as_str().unwrap().contains("\"ran\":\"get_state\""), "{other}");
        // a wrong name stops the list before anything runs
        let wrong = handle(&ask(json!([{ "id": "model.add" }, { "id": "nope" }])), Names::Commands, &mut call).unwrap();
        assert_eq!(wrong["result"]["isError"], true);
        assert_eq!(seen, [("open_file".to_string(), 0), ("model_run".to_string(), 2), ("screenshot".to_string(), 0), ("model_run".to_string(), 1)]);
        // the first that fails ends it, and what was done before it is said
        let mut fails = |cmd: &str, _: &Value, _: Duration| if cmd == "undo" { Err("no".to_string()) } else { Ok(json!({ "done": 1 })) };
        let half = handle(&ask(json!([{ "id": "document.inspect" }, { "id": "edit.undo" }, { "id": "edit.redo" }])), Names::Commands, &mut fails).unwrap();
        let said: Value = serde_json::from_str(half["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!((said["results"].as_array().unwrap().len(), said["not_run"].clone(), said["error"].as_str().unwrap().contains("command 2 (edit.undo)")), (1, json!(1), true));
    }

    #[test]
    fn supercloud_names_lead_to_the_same_commands() {
        let names: Vec<String> = tool_list(Names::Prefixed).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        for contract in ["viewer3d_open", "viewer3d_opslaan", "viewer3d_stand", "viewer3d_screenshot", "viewer3d_find_elements"] {
            assert!(names.iter().any(|n| n == contract), "{contract} is listed");
        }
        assert_eq!(command_of("viewer3d_open").as_deref(), Some("open_file"));
        assert_eq!(command_of("viewer3d_opslaan").as_deref(), Some("save_file"));
        assert_eq!(command_of("viewer3d_stand").as_deref(), Some("get_state"));
        assert_eq!(command_of("viewer3d_select").as_deref(), Some("select"));
        // the names the desktop clients use keep working, also the prefixed form of them
        assert_eq!(command_of("open_file").as_deref(), Some("open_file"));
        assert_eq!(command_of("viewer3d_open_file").as_deref(), Some("open_file"));
        assert_eq!(command_of("viewer3d_nope"), None);
        assert_eq!(command_of("calc_stand"), None);
    }

    #[test]
    fn answers_initialize_and_lists_tools() {
        let mut call = no_viewer();
        let init = handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } }), Names::Plain, &mut call).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), Names::Plain, &mut call).is_none());
        let list = handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }), Names::Plain, &mut call).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().len() > 20);
        let bad = handle(&json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" }), Names::Plain, &mut call).unwrap();
        assert_eq!(bad["error"]["code"], -32601);
    }

    #[test]
    fn calls_pass_the_command_and_return_images() {
        let mut seen = vec![];
        let mut call = |cmd: &str, args: &Value, timeout: Duration| {
            seen.push((cmd.to_string(), args.clone(), timeout));
            Ok(json!({ "width": 2, "png_base64": "AAAA" }))
        };
        let msg = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "viewer3d_open", "arguments": { "path": "a.ifc" } } });
        let answer = handle(&msg, Names::Prefixed, &mut call).unwrap();
        let content = answer["result"]["content"].as_array().unwrap();
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[1]["type"], "text");
        // unknown tools are an error result, not a protocol error, and never reach the viewer
        let unknown = handle(&json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": { "name": "rm_rf" } }), Names::Prefixed, &mut call).unwrap();
        assert_eq!(unknown["result"]["isError"], true);
        // a batch with only a notification has no answer
        assert!(handle_text(r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#, Names::Prefixed, &mut call).is_none());
        assert!(handle_text("{not json", Names::Prefixed, &mut call).unwrap().contains("-32700"));
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "open_file");
        assert_eq!(seen[0].1["path"], "a.ifc");
        assert_eq!(seen[0].2, Duration::from_secs(900));
    }

    #[test]
    fn http_config_comes_from_the_environment() {
        let vars = |list: &'static [(&'static str, &'static str)]| move |name: &str| list.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string());
        assert!(HttpConfig::from_vars(vars(&[]), true).is_none());
        let ok = HttpConfig::from_vars(vars(&[("OPENAEC_MCP_POORT", "3001"), ("OPENAEC_MCP_GEHEIM", "0123456789abcdef")]), true).unwrap().unwrap();
        assert_eq!((ok.addr, ok.port), (IpAddr::V4(Ipv4Addr::UNSPECIFIED), 3001));
        assert!(!format!("{ok:?}").contains("0123"), "the secret stays out of logs");
        let local = HttpConfig::from_vars(vars(&[("OPENAEC_MCP_POORT", "3001"), ("OPENAEC_MCP_GEHEIM", "0123456789abcdef")]), false).unwrap().unwrap();
        assert_eq!(local.addr, IpAddr::V4(Ipv4Addr::LOCALHOST));
        let set = HttpConfig::from_vars(vars(&[("OPENAEC_MCP_POORT", "3001"), ("OPENAEC_MCP_GEHEIM", "0123456789abcdef"), ("OPENAEC_MCP_ADRES", "10.0.0.5")]), true).unwrap().unwrap();
        assert_eq!(set.addr.to_string(), "10.0.0.5");
        for bad in [
            &[("OPENAEC_MCP_POORT", "3001")][..],
            &[("OPENAEC_MCP_GEHEIM", "0123456789abcdef")][..],
            &[("OPENAEC_MCP_POORT", "3001"), ("OPENAEC_MCP_GEHEIM", "short")][..],
            &[("OPENAEC_MCP_POORT", "0"), ("OPENAEC_MCP_GEHEIM", "0123456789abcdef")][..],
            &[("OPENAEC_MCP_POORT", "70000"), ("OPENAEC_MCP_GEHEIM", "0123456789abcdef")][..],
        ] {
            let list: Vec<(String, String)> = bad.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
            let var = |name: &str| list.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
            assert!(HttpConfig::from_vars(var, true).unwrap().is_err(), "{bad:?} is refused");
        }
    }

    #[test]
    fn the_endpoint_refuses_browsers_and_wrong_secrets() {
        let secret = &Secret::from("0123456789abcdef");
        let req = |method: &str, path: &str, headers: &[(&str, &str)]| Request {
            method: method.into(),
            path: path.into(),
            headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
        };
        let auth = ("Authorization", "Bearer 0123456789abcdef");
        assert_eq!(admit(&req("POST", "/mcp", &[auth]), secret), Ok(()));
        assert_eq!(admit(&req("POST", "/mcp?x=1", &[("authorization", "bearer 0123456789abcdef")]), secret), Ok(()));
        assert_eq!(admit(&req("POST", "/mcp", &[auth, ("Origin", "https://evil.example")]), secret).unwrap_err().0, 403);
        assert_eq!(admit(&req("POST", "/mcp", &[]), secret).unwrap_err().0, 401);
        assert_eq!(admit(&req("POST", "/mcp", &[("Authorization", "Bearer 0123456789abcdeX")]), secret).unwrap_err().0, 401);
        assert_eq!(admit(&req("POST", "/mcp", &[("Authorization", "Basic 0123456789abcdef")]), secret).unwrap_err().0, 401);
        assert_eq!(admit(&req("POST", "/", &[auth]), secret).unwrap_err().0, 404);
        assert_eq!(admit(&req("GET", "/mcp", &[auth]), secret).unwrap_err().0, 405);
    }

    #[test]
    fn a_trickling_client_is_cut_off_at_the_deadline() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        // a byte every 50 ms, which no per-read time-out would ever stop
        let client = std::thread::spawn(move || {
            let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            while s.write_all(b"P").is_ok() && s.flush().is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let (stream, _) = listener.accept().unwrap();
        let start = Instant::now();
        let mut reader = BufReader::new(Deadline { stream, until: start + Duration::from_millis(400) });
        let err = read_request(&mut reader).unwrap_err();
        assert!(matches!(err.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock), "{err}");
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(reader);
        client.join().unwrap();
    }

    #[test]
    fn other_paths_go_to_the_api_of_a_known_client_only() {
        let config = HttpConfig::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0, "0123456789abcdef".into()).unwrap();
        let api: Arc<Api> = Arc::new(|method: &str, path: &str, body: &[u8]| Reply::json(200, &json!({ "asked": format!("{method} {path} {}", body.len()) })));
        let port = config.with_files_of(1000).serve_with(|_| None, Some(api)).unwrap();
        let ask = |head: &str, body: &str| {
            let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            write!(s, "{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).unwrap();
            answer
        };
        let auth = "Authorization: Bearer 0123456789abcdef";
        assert!(ask("GET /health HTTP/1.1", "").contains("\"ok\""));
        assert!(ask("POST /api/x HTTP/1.1", "{}").starts_with("HTTP/1.1 401"));
        assert!(ask(&format!("POST /api/x HTTP/1.1\r\n{auth}\r\nOrigin: http://localhost"), "{}").starts_with("HTTP/1.1 403"));
        assert!(ask(&format!("PUT /files/a?b HTTP/1.1\r\n{auth}"), "12345").contains("PUT /files/a?b 5"));
        assert!(ask(&format!("GET /mcp HTTP/1.1\r\n{auth}"), "").starts_with("HTTP/1.1 405"), "MCP stays as it is");
        assert!(HttpConfig::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0, "short".into()).is_err());
        // the addresses under /v1: these two for everyone, the rest for who has the key
        let health = ask("GET /v1/health HTTP/1.1", "");
        assert!(health.contains("\"status\":\"ok\"") && health.contains("\"name\"") && health.contains("\"version\""), "{health}");
        assert!(ask("GET /v1/openapi.json HTTP/1.1", "").starts_with("HTTP/1.1 200"));
        let refused = ask("GET /v1/tools HTTP/1.1", "");
        assert!(refused.starts_with("HTTP/1.1 401") && refused.contains("\"error_code\":\"unauthorized\"") && refused.contains("\"melding\"") && refused.contains("\"remedie\""), "{refused}");
        assert!(!refused.contains("\"error\":"), "one shape under /v1");
        assert!(ask("POST /api/x HTTP/1.1", "{}").contains("\"error\":"), "the older addresses say it as before too");
        // refused on what the head says, before a byte of the body
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        write!(s, "POST /v1/tools/x HTTP/1.1\r\n{auth}\r\nContent-Length: 3000000\r\n\r\n").unwrap();
        s.shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = String::new();
        s.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 413") && answer.contains("too_large"), "{answer}");
        let large = ask(&format!("PUT /v1/files/a HTTP/1.1\r\n{auth}"), &"x".repeat(1001));
        assert!(large.starts_with("HTTP/1.1 413") && large.contains("--max-file"), "{large}");
    }

    #[test]
    fn an_endpoint_may_know_only_the_hash_of_its_key() {
        // (no digest: what stands in for one here turns the bytes round)
        fn turned(bytes: &[u8]) -> String {
            bytes.iter().rev().map(|b| format!("{b:02x}")).collect()
        }
        let key = "0123456789abcdef0123456789abcdef";
        let at = (IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        let fits = |c: &HttpConfig, k: &str| c.secret.fits(k);
        let made = HttpConfig::new(at.0, at.1, key.into()).unwrap().hashed(turned);
        assert!(matches!(&made.secret, Secret::Hash(kept, _) if !kept.concat().contains("0123")));
        assert!(fits(&made, key) && !fits(&made, "0123456789abcdef0123456789abcdeX") && !fits(&made, &turned(key.as_bytes())));
        let given = HttpConfig::of_hash(at.0, at.1, &format!(" {} ", turned(key.as_bytes()).to_uppercase()), turned).unwrap();
        assert!(fits(&given, key) && !fits(&given, "other"));
        // the old key and the new one, while clients change over
        let next = "fedcba9876543210fedcba9876543210";
        let both = HttpConfig::of_hash(at.0, at.1, &format!("{}, {}", turned(key.as_bytes()), turned(next.as_bytes())), turned).unwrap();
        assert!(fits(&both, key) && fits(&both, next) && !fits(&both, "other"));
        assert!(HttpConfig::of_hash(at.0, at.1, &vec!["a".repeat(64); MAX_KEYS + 1].join(" "), turned).is_err());
        for bad in ["", " , ", "abc", key, &"g".repeat(64), &format!("{} abc", "a".repeat(64))] {
            assert!(HttpConfig::of_hash(at.0, at.1, bad, turned).is_err(), "{bad}");
        }
    }

    #[test]
    fn serves_mcp_over_http() {
        let config = HttpConfig { addr: IpAddr::V4(Ipv4Addr::LOCALHOST), port: 0, secret: "0123456789abcdef".into(), largest_file: MAX_FILE };
        // bind on a free port ourselves, then serve it as `serve` does
        let listener = TcpListener::bind((config.addr, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let secret = config.secret.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let secret = secret.clone();
                std::thread::spawn(move || {
                    let _ = http_connection(stream, &secret, &|body| handle_text(body, Names::Prefixed, &mut no_viewer()), None, MAX_FILE);
                });
            }
        });
        let post = |body: &str, extra: &str| {
            let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            write!(s, "POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer 0123456789abcdef\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).unwrap();
            answer
        };
        let list = post(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "");
        assert!(list.starts_with("HTTP/1.1 200"), "{list}");
        assert!(list.contains("viewer3d_open") && list.contains("viewer3d_opslaan"));
        assert!(post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, "").starts_with("HTTP/1.1 202"));
        assert!(post("{}", "Origin: http://localhost\r\n").starts_with("HTTP/1.1 403"));
    }
}
