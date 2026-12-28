//! The commands of the Modeller for a script or an AI agent: a list of them is carried out in one
//! go, by the code the tools of the ribbon use (`tool_shape`, `joins_follow`). The elements of a
//! command go into the model together, the view is made anew once, and the whole list is one step
//! to take back. When one command is refused nothing of the list stays: the answer says which one
//! it was and why.
//!
//! What each command takes is described where an agent reads it: `src/remote/mcp.rs`. Everything
//! is in metres and degrees.

use crate::app::kinds::modeller::base::{reference, ModelTool, Reference};
use crate::app::kinds::modeller::placement::{LocationLine, Settings};
use crate::app::App;
use crate::ext::modeller::*;
use bim_core::element::{PlanarForm, PointDef, Slope};
use bim_core::{Element, ElementId, LinearKind, OpeningKind, PlanarDef, Shape, SlabRole, Top, VoidForm};
use glam::{DVec2, DVec3};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

type Params = Map<String, Value>;
type Answer<T = Value> = Result<T, String>;

/// How far from a wall a door or a window may be put that names no wall (metres, from its faces).
const NEAR_WALL: f64 = 0.5;
/// How far a grid line goes on past the outermost line it crosses.
const PAST: f64 = 1.0;
/// The most copies one command makes.
const COPIED: usize = 50_000;
/// The most elements one listing gives.
const LISTED: usize = 500;

/// Which parameters each command takes; another one is an error.
const COMMANDS: [(&str, &[&str]); 10] = [
    ("model.level", &["levels"]),
    ("model.grid", &["x", "y", "lines", "past"]),
    ("model.add", &["kind", "at", "closed", "in", "level", "type", "width", "depth", "height", "offset", "sill", "location", "grade", "name", "service", "round", "rotation", "mirrored", "holes", "slope", "edge", "railing", "spiral", "winders", "to_level"]),
    ("model.copy", &["elements", "by", "times", "levels"]),
    ("model.move", &["elements", "by"]),
    ("model.change", &["elements", "type", "width", "depth", "height", "to_level", "grade", "name", "finish"]),
    ("model.delete", &["elements"]),
    ("model.list", &["kind", "level", "elements", "offset", "limit"]),
    ("model.types", &["kind", "search", "limit"]),
    ("model.rooms", &["level", "offset", "limit"]),
];

/// What a kind of `model.add` places.
struct Kind {
    tool: ModelTool,
    role: SlabRole,
}

const KINDS: [(&str, ModelTool, SlabRole); 20] = [
    ("wall", ModelTool::Wall, SlabRole::Floor),
    ("floor", ModelTool::Slab, SlabRole::Floor),
    ("roof", ModelTool::Slab, SlabRole::Roof),
    ("ceiling", ModelTool::Slab, SlabRole::Ceiling),
    ("beam", ModelTool::Linear(LinearKind::Beam), SlabRole::Floor),
    ("column", ModelTool::Linear(LinearKind::Column), SlabRole::Floor),
    ("pile", ModelTool::Linear(LinearKind::Pile), SlabRole::Floor),
    ("duct", ModelTool::Linear(LinearKind::Duct), SlabRole::Floor),
    ("pipe", ModelTool::Linear(LinearKind::Pipe), SlabRole::Floor),
    ("cable_tray", ModelTool::Linear(LinearKind::CableTray), SlabRole::Floor),
    ("system", ModelTool::System, SlabRole::Floor),
    ("stair", ModelTool::Stair, SlabRole::Floor),
    ("door", ModelTool::Door, SlabRole::Floor),
    ("window", ModelTool::Window, SlabRole::Floor),
    ("opening", ModelTool::Void, SlabRole::Floor),
    ("object", ModelTool::Point, SlabRole::Floor),
    // words that mean the same
    ("slab", ModelTool::Slab, SlabRole::Floor),
    ("member", ModelTool::Linear(LinearKind::Beam), SlabRole::Floor),
    ("void", ModelTool::Void, SlabRole::Floor),
    ("curtain_wall", ModelTool::System, SlabRole::Floor),
];

fn kind_of(p: &Params) -> Answer<Kind> {
    let word = p.get("kind").and_then(Value::as_str).ok_or("kind is required")?;
    KINDS.iter().find(|(name, ..)| *name == word).map(|&(_, tool, role)| Kind { tool, role }).ok_or_else(|| {
        format!("unknown kind {word}: {}", KINDS[..16].iter().map(|k| k.0).collect::<Vec<_>>().join(", "))
    })
}

fn number(p: &Params, key: &str) -> Answer<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|v| v.is_finite()).map(Some).ok_or(format!("{key}: a number")),
    }
}

/// A size: a number above zero.
fn size(p: &Params, key: &str) -> Answer<Option<f64>> {
    match number(p, key)? {
        Some(v) if v <= 0.0 => Err(format!("{key}: above 0, in metres")),
        v => Ok(v),
    }
}

fn flag(p: &Params, key: &str) -> Answer<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(v) => v.as_bool().ok_or(format!("{key}: true or false")),
    }
}

fn word<'a>(p: &'a Params, key: &str) -> Answer<Option<&'a str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_str().map(Some).ok_or(format!("{key}: a text")),
    }
}

/// A whole number from `least` up to `most`.
fn whole(p: &Params, key: &str, least: usize, most: usize) -> Answer<Option<usize>> {
    match number(p, key)? {
        None => Ok(None),
        Some(n) if n.fract() == 0.0 && (least as f64..=most as f64).contains(&n) => Ok(Some(n as usize)),
        Some(_) => Err(format!("{key}: a whole number from {least} to {most}")),
    }
}

/// The parts of one of a list of objects are those it can have: a misspelt one would be left out
/// in silence.
fn only(v: &Value, known: &[&str], say: &str) -> Answer<()> {
    match v.as_object() {
        Some(o) => o.keys().find(|k| !known.contains(&k.as_str())).map_or(Ok(()), |k| Err(format!("unknown {k}; {say}"))),
        None => Err(say.into()),
    }
}

/// Refuses a parameter that means nothing for what is placed: it would be left out in silence.
fn fits_kind(p: &Params, tool: ModelTool) -> Answer<()> {
    let opening = matches!(tool, ModelTool::Door | ModelTool::Window | ModelTool::Void);
    let turned = matches!(tool, ModelTool::Point) || tool.linear_kind().is_some_and(|k| reference(k).plumb());
    let own: [(&[&str], bool, &str); 4] = [
        (&["holes", "slope", "edge"], tool == ModelTool::Slab, "a floor, a roof or a ceiling"),
        (&["railing", "spiral", "winders"], tool == ModelTool::Stair, "a stair"),
        (&["in", "sill"], opening, "a door, a window or an opening"),
        (&["rotation"], turned, "a column, a pile or an object"),
    ];
    for (keys, fits, of) in own {
        if let Some(key) = keys.iter().find(|k| !fits && p.get(**k).is_some_and(|v| !v.is_null() && *v != false && *v != 0)) {
            return Err(format!("{key} is only of {of}"));
        }
    }
    Ok(())
}

/// How far to move: `[dx, dy]` or `[dx, dy, dz]`.
fn step(p: &Params) -> Option<DVec3> {
    match numbers(p.get("by")?)?[..] {
        [x, y] => Some(DVec3::new(x, y, 0.0)),
        [x, y, z] => Some(DVec3::new(x, y, z)),
        _ => None,
    }
}

/// A list of numbers.
fn numbers(v: &Value) -> Option<Vec<f64>> {
    v.as_array()?.iter().map(|n| n.as_f64().filter(|n| n.is_finite())).collect()
}

/// Points of a path or an outline: `[[x, y], ...]`.
fn points(v: &Value) -> Option<Vec<DVec3>> {
    v.as_array()?
        .iter()
        .map(|p| match numbers(p)?[..] {
            [x, y] => Some(DVec3::new(x, y, f64::NAN)),
            [x, y, z] => Some(DVec3::new(x, y, z)),
            _ => None,
        })
        .collect()
}

/// A run from one point to another; without a z it lies as high as its tool puts it.
fn run_of(v: &[f64]) -> Option<(DVec3, DVec3)> {
    match *v {
        [ax, ay, bx, by] => Some((DVec3::new(ax, ay, f64::NAN), DVec3::new(bx, by, f64::NAN))),
        [ax, ay, az, bx, by, bz] => Some((DVec3::new(ax, ay, az), DVec3::new(bx, by, bz))),
        _ => None,
    }
}

/// The runs `at` says: `[x1, y1, x2, y2]` (or with a z each), a list of those, or a path
/// `[[x, y], ...]` (`closed`: back to where it began).
fn runs(at: &Value, closed: bool) -> Answer<Vec<(DVec3, DVec3)>> {
    const SAY: &str = "at: [x1, y1, x2, y2] or [x1, y1, z1, x2, y2, z2], a list of those, or a path [[x, y], ...]";
    if let Some(v) = numbers(at) {
        return run_of(&v).map(|r| vec![r]).ok_or(SAY.into());
    }
    if let Some(path) = points(at) {
        if path.len() < 2 {
            return Err(SAY.into());
        }
        let mut out: Vec<_> = path.windows(2).map(|w| (w[0], w[1])).collect();
        if closed {
            out.push((path[path.len() - 1], path[0]));
        }
        return Ok(out);
    }
    at.as_array().filter(|l| !l.is_empty()).ok_or(SAY)?.iter().map(|v| numbers(v).and_then(|v| run_of(&v)).ok_or(SAY.to_string())).collect()
}

/// One outline: `[x1, y1, x2, y2]` (a rectangle) or `[[x, y], ...]`.
fn outline(v: &Value) -> Option<Vec<DVec2>> {
    if let Some(v) = numbers(v) {
        let [ax, ay, bx, by] = v[..] else { return None };
        let (lo, hi) = (DVec2::new(ax, ay).min(DVec2::new(bx, by)), DVec2::new(ax, ay).max(DVec2::new(bx, by)));
        return Some(vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]);
    }
    points(v).filter(|p| p.len() > 2).map(|p| p.into_iter().map(DVec3::truncate).collect())
}

/// One outline or a list of them.
fn outlines(v: &Value, key: &str) -> Answer<Vec<Vec<DVec2>>> {
    if let Some(one) = outline(v) {
        return Ok(vec![one]);
    }
    v.as_array().filter(|l| !l.is_empty()).and_then(|l| l.iter().map(outline).collect::<Option<Vec<_>>>()).ok_or(format!("{key}: a rectangle [x1, y1, x2, y2] or an outline [[x, y], ...], or a list of those"))
}

/// The places of what stands on a point: `[x, y]` or `[x, y, rotation]`, or a list of those.
fn spots(at: &Value) -> Answer<Vec<(DVec2, Option<f64>)>> {
    let one = |v: &[f64]| match *v {
        [x, y] => Some((DVec2::new(x, y), None)),
        [x, y, r] => Some((DVec2::new(x, y), Some(r))),
        _ => None,
    };
    const SAY: &str = "at: [x, y] or [x, y, rotation], or a list of those";
    if let Some(v) = numbers(at) {
        return one(&v).map(|s| vec![s]).ok_or(SAY.into());
    }
    at.as_array().filter(|l| !l.is_empty()).ok_or(SAY)?.iter().map(|v| numbers(v).and_then(|v| one(&v)).ok_or(SAY.to_string())).collect()
}

/// Ids as short as they can be said: "12..57" when they follow one another, else a list.
fn said(ids: &[ElementId]) -> Value {
    match ids {
        [] => json!([]),
        [one] => json!(one.0),
        [first, .., last] if ids.windows(2).all(|w| w[1].0 == w[0].0 + 1) => json!(format!("{}..{}", first.0, last.0)),
        _ => json!(ids.iter().map(|i| i.0).collect::<Vec<_>>()),
    }
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// What `text` asks for among types (their id and names): the one it is, or the one it is a part
/// of the name of. The error says what comes near.
fn pick_type(text: &str, all: &[(String, Vec<String>)]) -> Answer<String> {
    let asked = text.trim().to_lowercase();
    if let Some((id, _)) = all.iter().find(|(id, names)| id.to_lowercase() == asked || names.iter().any(|n| n.to_lowercase() == asked)) {
        return Ok(id.clone());
    }
    let words: Vec<&str> = asked.split_whitespace().collect();
    let near: Vec<&(String, Vec<String>)> = all.iter().filter(|(id, names)| std::iter::once(id).chain(names).any(|n| words.iter().all(|w| n.to_lowercase().contains(w)))).collect();
    match near[..] {
        [(id, _)] => Ok(id.clone()),
        [] => Err(format!("no type {text}; model.types lists them")),
        _ => Err(format!("{} types match {text}: {}", near.len(), near.iter().take(8).map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

/// What the commands of one list have made so far.
#[derive(Default)]
pub struct Run {
    /// The elements of a command with `as`.
    named: HashMap<String, Vec<ElementId>>,
    /// The elements made, whose joins are looked for at the end.
    joined: Vec<ElementId>,
    changed: bool,
}

#[easy_ext::ext(ModelCommandsExt)]
pub impl App {
    /// Carries out `commands` (`[{id, params, as}, ...]`) in order, in one step to take back: all
    /// of them, or none when one is refused. Answers with what each made. With `dry` it answers
    /// what they would make and leaves everything as it is.
    fn run_model_commands(&mut self, commands: &Value, dry: bool) -> Result<Value, String> {
        let list = commands.as_array().filter(|l| !l.is_empty()).ok_or("commands: [{\"id\": \"model.add\", \"params\": {...}}, ...]")?;
        if !self.annotates || !self.modeller.in_modeller || self.modeller.shown.is_none() {
            return Err("Open a project in the Modeller first".into());
        }
        if self.modeller.options_ui.composed {
            return Err("A variant's own file is only looked at: open the project to change it".into());
        }
        if self.modeller.edit.is_some() || self.modeller.sketch.is_some() || !self.modeller.points.is_empty() || self.modeller.transform.is_some() {
            return Err("The user is in the middle of an edit: finish or cancel it first".into());
        }
        let before = (self.modeller.model.clone(), self.library.clone(), self.document.levels().to_vec());
        // (a name given by an earlier call still says what that call made)
        let mut run = Run { named: self.modeller.command_names.clone(), ..Run::default() };
        let mut results = Vec::with_capacity(list.len());
        for (i, command) in list.iter().enumerate() {
            let id = command["id"].as_str().unwrap_or_default();
            match self.model_command(id, command, &mut run) {
                Ok(result) => results.push(result),
                Err(why) => {
                    self.modeller.model = before.0;
                    self.library = before.1;
                    if self.document.levels() != before.2.as_slice() {
                        self.document.set_levels(before.2);
                    }
                    return Err(format!("command {} ({id}): {why}. Nothing was changed", i + 1));
                }
            }
        }
        let mut out = json!({ "results": results });
        if dry {
            out["dry"] = json!(true);
        } else {
            self.modeller.command_names = std::mem::take(&mut run.named);
        }
        if run.changed {
            let made = std::mem::take(&mut run.joined);
            let last = self.modeller.model.iter().map(|e| e.id.0).max().unwrap_or(0);
            if !made.is_empty() {
                self.joins_follow(&made);
            }
            let joins: Vec<ElementId> = self.modeller.model.iter().filter(|e| e.id.0 > last).map(|e| e.id).collect();
            if !joins.is_empty() {
                out["joins"] = said(&joins);
            }
            if dry {
                self.modeller.model = before.0;
                self.library = before.1;
                if self.document.levels() != before.2.as_slice() {
                    self.document.set_levels(before.2);
                }
                self.modeller.refusal = None;
                return Ok(out);
            }
            self.modeller.refusal = None;
            if self.remote.shows_later && !self.others_follow() {
                self.show_modelled_later();
            } else {
                self.show_modelled();
            }
        }
        Ok(out)
    }

    fn model_command(&mut self, id: &str, command: &Value, run: &mut Run) -> Answer {
        let none = Params::new();
        let p = match &command["params"] {
            Value::Object(p) => p,
            Value::Null => &none,
            _ => return Err("params: an object".into()),
        };
        let (_, takes) = COMMANDS.iter().find(|c| c.0 == id).ok_or_else(|| format!("unknown command; there are {}", COMMANDS.map(|c| c.0).join(", ")))?;
        if let Some(other) = p.keys().find(|k| !takes.contains(&k.as_str())) {
            return Err(format!("unknown parameter {other}; it takes {}", takes.join(", ")));
        }
        if !matches!(command.get("as"), None | Some(Value::Null | Value::String(_))) {
            return Err("as: a name, a text".into());
        }
        let made = match id {
            "model.level" => return self.command_level(p, run),
            "model.grid" => return self.command_grid(p, run),
            "model.list" => return self.command_list(p, run),
            "model.types" => return self.command_types(p),
            "model.rooms" => return self.command_rooms(p),
            "model.add" => self.command_add(p, run)?,
            "model.copy" => self.command_copy(p, run)?,
            "model.move" => self.command_move(p, run)?,
            "model.change" => self.command_change(p, run)?,
            _ => {
                let ids = self.command_elements(p, "elements", run)?;
                self.modeller.model.remove_all(&ids);
                run.joined.retain(|i| !ids.contains(i));
                run.changed = true;
                return Ok(json!({ "deleted": ids.len() }));
            }
        };
        run.changed = true;
        run.joined.extend(&made);
        let out = json!({ "ids": said(&made), "count": made.len() });
        if let Some(name) = command["as"].as_str() {
            run.named.insert(name.trim_start_matches('$').to_string(), made);
        }
        Ok(out)
    }

    /// The elements parameter `key` says: ids, "12..57", "$name" (what a command of this list with
    /// that `as` made), "$name.0" (the first of those), "selection", or a list of these.
    fn command_elements(&self, p: &Params, key: &str, run: &Run) -> Answer<Vec<ElementId>> {
        let mut out = Vec::new();
        let given = p.get(key).ok_or(format!("{key} is required"))?;
        let one = std::slice::from_ref(given);
        for v in given.as_array().map_or(one, Vec::as_slice) {
            if let Some(id) = v.as_u64() {
                out.push(ElementId(id));
                continue;
            }
            let text = v.as_str().ok_or(format!("{key}: ids, \"12..57\", \"$name\" or \"selection\""))?;
            if let Some(name) = text.strip_prefix('$') {
                if let Some(all) = run.named.get(name) {
                    out.extend(all);
                } else {
                    let nth = name.rsplit_once('.').and_then(|(n, k)| run.named.get(n)?.get(k.parse::<usize>().ok()?));
                    out.push(*nth.ok_or(format!("{key}: no command before this one made {text}"))?);
                }
            } else if text == "selection" {
                out.extend(self.selected_modelled());
            } else if let Some((a, b)) = text.split_once("..").and_then(|(a, b)| Some((a.trim().parse::<u64>().ok()?, b.trim().parse::<u64>().ok()?))) {
                // (only those there are: some may be gone)
                out.extend(self.modeller.model.iter().map(|e| e.id).filter(|i| (a..=b).contains(&i.0)));
            } else {
                out.push(ElementId(text.trim().parse().map_err(|_| format!("{key}: what is {text}?"))?));
            }
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|i| seen.insert(*i));
        if let Some(gone) = out.iter().find(|i| self.modeller.model.get(**i).is_none()) {
            return Err(format!("{key}: there is no element {}", gone.0));
        }
        if out.is_empty() {
            return Err(format!("{key}: none"));
        }
        Ok(out)
    }

    /// The path of the level called `name` (or at that path).
    fn command_level_path(&self, name: &str) -> Answer<String> {
        let levels = self.document.levels();
        levels.iter().find(|l| l.path == name).or_else(|| levels.iter().find(|l| l.name.trim().to_lowercase() == name.trim().to_lowercase())).map(|l| l.path.clone()).ok_or_else(|| {
            format!("no level {name}; there are {}", levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", "))
        })
    }

    /// The level a command works on: its height, how high the storey is, and its path. The one
    /// worked on in the window when it names none.
    fn command_plane(&self, p: &Params) -> Answer<(f64, f64, Option<String>)> {
        let Some(name) = word(p, "level")? else { return Ok(self.work_plane()) };
        let path = self.command_level_path(name)?;
        let z = self.document.level(&path).map_or(0.0, |l| l.elevation);
        let above = self.level_above(Some(&path)).and_then(|a| self.document.level(&a)).map_or(crate::STOREY, |a| a.elevation - z);
        Ok((z, above, Some(path)))
    }

    /// Adds levels, each with its floor plan. One that is there already at that height is left.
    fn command_level(&mut self, p: &Params, run: &mut Run) -> Answer {
        const SAY: &str = "levels: [{\"name\": \"First floor\", \"elevation\": 3.0}, ...]";
        let mut added = 0;
        for l in p.get("levels").and_then(Value::as_array).ok_or(SAY)? {
            only(l, &["name", "elevation"], SAY)?;
            let (name, z) = (l["name"].as_str().ok_or(SAY)?, l["elevation"].as_f64().ok_or(SAY)?);
            if let Ok(path) = self.command_level_path(name) {
                let has = self.document.level(&path).map_or(z, |l| l.elevation);
                if (has - z).abs() > 1e-6 {
                    return Err(format!("level {name} is there already, at {has}"));
                }
                continue;
            }
            let index = self.document.add_level(name, z).map_err(|_| format!("level {name} cannot be added"))?;
            if let Some(path) = self.document.levels().get(index).map(|l| l.path.clone()) {
                self.level_added(&path);
            }
            added += 1;
        }
        run.changed |= added > 0;
        Ok(json!({ "added": added, "levels": self.levels_said() }))
    }

    fn levels_said(&self) -> Value {
        self.document.levels().iter().map(|l| json!([l.name, r3(l.elevation)])).collect()
    }

    /// Adds grid lines: numbered ones at each `x`, lettered ones at each `y`, and `lines`.
    fn command_grid(&mut self, p: &Params, run: &mut Run) -> Answer {
        let axis = |key: &str| match p.get(key) {
            None => Ok(Vec::new()),
            Some(v) => numbers(v).ok_or(format!("{key}: a list of numbers")),
        };
        let (xs, ys, past) = (axis("x")?, axis("y")?, number(p, "past")?.unwrap_or(PAST));
        let span = |of: &[f64]| (of.iter().copied().fold(f64::INFINITY, f64::min) - past, of.iter().copied().fold(f64::NEG_INFINITY, f64::max) + past);
        if (!xs.is_empty() || !ys.is_empty()) && (xs.is_empty() || ys.is_empty()) {
            return Err("x and y go together: each says how long the lines of the other are; else give lines".into());
        }
        let mut wanted: Vec<(Option<String>, DVec2, DVec2)> = Vec::new();
        if !xs.is_empty() {
            let ((x0, x1), (y0, y1)) = (span(&xs), span(&ys));
            wanted.extend(xs.iter().map(|&x| (None, DVec2::new(x, y0), DVec2::new(x, y1))));
            wanted.extend(ys.iter().map(|&y| (None, DVec2::new(x0, y), DVec2::new(x1, y))));
        }
        const LINES: &str = "lines: [{\"name\": \"A\", \"at\": [x1, y1, x2, y2]}, ...]";
        let lines: &[Value] = match p.get("lines") {
            None | Some(Value::Null) => &[],
            Some(v) => v.as_array().ok_or(LINES)?,
        };
        for l in lines {
            only(l, &["name", "at"], LINES)?;
            if !matches!(l["name"], Value::Null | Value::String(_)) {
                return Err(LINES.into());
            }
            let Some([ax, ay, bx, by]) = numbers(&l["at"]).and_then(|v| <[f64; 4]>::try_from(v).ok()) else { return Err(LINES.into()) };
            wanted.push((l["name"].as_str().map(str::to_string), DVec2::new(ax, ay), DVec2::new(bx, by)));
        }
        if wanted.is_empty() {
            return Err("x and y, or lines".into());
        }
        let mut names = Vec::new();
        for (name, start, end) in wanted {
            let name = name.unwrap_or_else(|| self.modeller.model.next_grid_name(start, end));
            let index = self.modeller.model.insert_grid(bim_core::GridDef { name: name.clone(), start, end, z_offsets: [0.0; 2], locked: false, rise: 0.0, bare: [false; 2] }).map_err(|r| r.to_string())?;
            self.lock_if_asked(index);
            names.push(name);
        }
        run.changed = true;
        Ok(json!({ "grid_lines": names }))
    }

    /// The types `tool` can place: the id and the names of each.
    fn types_of(&self, tool: ModelTool, role: SlabRole) -> Vec<(String, Vec<String>)> {
        use bim_library::Lang;
        let library = &self.library;
        let both = |nl: Vec<(&str, String)>, en: Vec<(&str, String)>| nl.into_iter().zip(en).map(|((id, nl), (_, en))| (id.to_string(), vec![nl, en])).collect::<Vec<_>>();
        let buildups = |role| both(library.names(role, Lang::Nl), library.names(role, Lang::En));
        let systems = |lying: bool| -> Vec<(String, Vec<String>)> {
            bim_library::system::SystemGroup::ALL.iter().flat_map(|&g| both(library.system_names(g, Lang::Nl), library.system_names(g, Lang::En))).filter(|(id, _)| library.system_type(id).is_some_and(|t| t.lying.is_some() == lying)).collect()
        };
        let objects = |group| library.object_types_of(group).map(|o| (o.id.clone(), vec![o.names.get(Lang::Nl).to_string(), o.names.get(Lang::En).to_string()])).collect::<Vec<_>>();
        match tool {
            ModelTool::Wall => buildups(bim_library::Role::Wall),
            ModelTool::Slab => {
                let mut all = buildups(crate::placement::slab_role(role));
                all.extend(systems(true));
                all
            }
            ModelTool::System => systems(false),
            ModelTool::Point => bim_library::object::ObjectGroup::ALL.iter().filter(|g| !matches!(g, bim_library::object::ObjectGroup::Door | bim_library::object::ObjectGroup::Window | bim_library::object::ObjectGroup::Stair)).flat_map(|g| objects(*g)).collect(),
            ModelTool::Door => objects(bim_library::object::ObjectGroup::Door),
            ModelTool::Window => objects(bim_library::object::ObjectGroup::Window),
            ModelTool::Linear(kind) if kind.is_member() => {
                // "HEA200" is HEA 200
                let steel = bim_library::profile::steel_profiles().iter().map(|s| (s.designation.clone(), vec![s.designation.replace(' ', "")]));
                let own = library.linear_types.iter().map(|t| (t.id.clone(), [Lang::Nl, Lang::En].iter().filter_map(|l| library.linear_name(&t.id, *l)).collect()));
                steel.chain(own).collect()
            }
            ModelTool::Linear(kind) => kind.carriers().flat_map(|c| library.service_types_of(c)).map(|t| (t.id.clone(), vec![t.name(Lang::Nl).to_string(), t.name(Lang::En).to_string()])).collect(),
            _ => Vec::new(),
        }
    }

    /// The settings of `tool` as the parameters say them; what they leave out is what the tool
    /// has before anything is typed in its strip.
    fn command_settings(&self, p: &Params, tool: ModelTool, role: SlabRole) -> Answer<Settings> {
        let mut s = Settings::default_for(tool);
        s.role = role;
        let (width, depth) = (size(p, "width")?, size(p, "depth")?);
        if flag(p, "round")? {
            s.round = true;
            if tool == ModelTool::Linear(LinearKind::Duct) {
                s = s.with_section(true);
            }
        }
        if let Some(asked) = word(p, "type")? {
            let all = self.types_of(tool, role);
            if all.is_empty() {
                return Err("type: this kind has no types; give width, depth and height".into());
            }
            let id = pick_type(asked, &all)?;
            // as thick as the type is, unless a width is given
            if let Some(b) = self.library.buildup(&id) {
                s.width = b.layers.iter().map(|l| l.thickness).sum();
            }
            if let Some(o) = self.library.object_type(&id) {
                (s.width, s.height) = (o.size[0], Some(o.size[2]));
                // an object is as large as its type and hangs where the type says; an appliance is
                // the one it is a type of
                if tool == ModelTool::Point {
                    if width.or(depth).or(size(p, "height")?).is_some() {
                        return Err(format!("type: {id} says its size; leave out width, depth and height"));
                    }
                    (s.depth, s.offset) = (o.size[1], o.base);
                    s.appliance = bim_core::PointRole::APPLIANCES.into_iter().find(|role| crate::placement::takes_object(*role, o)).unwrap_or_default();
                }
            }
            // a run of a service: the size of the series nearest to the one asked for
            if let Some(series) = self.library.service_type(&id) {
                s.round = series.section == bim_library::service::Section::Round;
                let (w, d) = (width.unwrap_or(s.width), depth.or(width.filter(|_| s.round)).unwrap_or(s.depth));
                let far = |size: &bim_library::service::Size| (size.width - w).abs() + (size.height - d).abs();
                if let Some(size) = series.sizes.iter().min_by(|a, b| far(a).total_cmp(&far(b))) {
                    (s.width, s.depth) = (size.width, size.height);
                    if (width.is_some() || depth.is_some()) && far(size) > 1e-6 {
                        return Err(format!("type: {id} is not made in this size; the nearest is {}, of: {}", size.nominal, series.sizes.iter().map(|size| size.nominal.as_str()).collect::<Vec<_>>().join(", ")));
                    }
                }
            }
            s.kind = Some(id);
        }
        s.width = width.unwrap_or(s.width);
        // (a square column or pile by its width alone; a round run is as deep as it is wide)
        let square = s.round || matches!(tool, ModelTool::Linear(LinearKind::Column | LinearKind::Pile | LinearKind::Pipe));
        s.depth = depth.unwrap_or(if square && width.is_some() { s.width } else { s.depth });
        s.height = size(p, "height")?.or(s.height);
        s.offset = number(p, "offset")?.unwrap_or(s.offset);
        s.sill = number(p, "sill")?.unwrap_or(s.sill);
        s.mirrored = flag(p, "mirrored")?;
        s.railing = p.get("railing").is_none_or(Value::is_null) || flag(p, "railing")?;
        s.spiral = flag(p, "spiral")?;
        s.winders = whole(p, "winders", 0, 12)?.unwrap_or(0);
        s.location = match word(p, "location")? {
            None | Some("centre" | "center") => LocationLine::Centre,
            Some("exterior" | "right") => LocationLine::Exterior,
            Some("interior" | "left") => LocationLine::Interior,
            Some(_) => return Err("location: centre, exterior (the face on the right of the way it runs) or interior".into()),
        };
        s.grade = word(p, "grade")?.map(str::to_string);
        s.service = match word(p, "service")? {
            None => None,
            Some(name) => Some(serde_json::from_value(json!(name)).map_err(|_| format!("service: one of {}", bim_core::Service::ALL.iter().filter_map(|s| serde_json::to_value(s).ok()?.as_str().map(str::to_string)).collect::<Vec<_>>().join(", ")))?),
        };
        Ok(s)
    }

    /// The name elements of `tool` get, before their number.
    fn command_name(&self, p: &Params, tool: ModelTool, s: &Settings) -> Answer<String> {
        let l = crate::app::generated_language();
        Ok(match (word(p, "name")?, tool, s.role) {
            (Some(name), ..) => name.to_string(),
            (_, ModelTool::Slab, SlabRole::Roof) => l.text("Dak", "Roof").into(),
            (_, ModelTool::Slab, SlabRole::Ceiling) => l.text("Plafond", "Ceiling").into(),
            (_, ModelTool::Point, _) => s.kind.as_deref().and_then(|id| self.library.object_type(id)).map_or(tool.label(l), |t| t.name(crate::app::kinds::library::explorer_tab::lang(l))).into(),
            (_, ModelTool::System, _) => s.kind.as_deref().and_then(|id| self.library.system_type(id)).map_or(tool.label(l), |t| t.group.name(crate::app::kinds::library::explorer_tab::lang(l))).into(),
            _ => tool.label(l).into(),
        })
    }

    /// Adds the elements of one kind at every place `at` says.
    fn command_add(&mut self, p: &Params, run: &mut Run) -> Answer<Vec<ElementId>> {
        let Kind { tool, role } = kind_of(p)?;
        fits_kind(p, tool)?;
        let s = self.command_settings(p, tool, role)?;
        let at = p.get("at").ok_or("at is required: where they are")?;
        let grid = self.modeller.model.grid;
        let (z, storey, level) = self.command_plane(p)?;
        let name = self.command_name(p, tool, &s)?;
        // each shape with the level of its element
        let mut shapes: Vec<(Shape, Option<String>)> = Vec::new();
        match tool {
            ModelTool::Door | ModelTool::Window | ModelTool::Void => shapes = self.command_openings(p, tool, at, &s, level.as_deref(), run)?,
            ModelTool::Slab => {
                let holes = p.get("holes").map(|h| outlines(h, "holes")).transpose()?.unwrap_or_default();
                let edge = whole(p, "edge", 0, usize::from(u16::MAX))?;
                let slope = number(p, "slope")?.map(|degrees| Slope { edge: edge.unwrap_or(0), angle: degrees.to_radians() });
                if edge.is_some() && slope.is_none() {
                    return Err("edge goes with slope: it is the edge the roof rises from".into());
                }
                for around in outlines(at, "at")? {
                    if let Some(edge) = edge.filter(|e| *e >= around.len()) {
                        return Err(format!("edge: there is no edge {edge}; the outline has {}, 0 the first", around.len()));
                    }
                    let (lo, hi) = around.iter().fold((around[0], around[0]), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
                    let mut shape = crate::tool_shape(tool, lo.extend(z), hi.extend(z), z, storey, &s, &self.library);
                    if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: cut, slope: rises, .. }, .. }) = &mut shape {
                        (*outline, *cut, *rises) = (around, holes.clone(), slope);
                    } else if around.len() != 4 || !holes.is_empty() || slope.is_some() {
                        return Err("a floor of planks is laid in a rectangle, without holes or a slope".into());
                    }
                    shapes.push((shape, level.clone()));
                }
            }
            ModelTool::Linear(kind) if reference(kind).plumb() => {
                for (spot, turned) in spots(at)? {
                    let s = Settings { sill: turned.or(number(p, "rotation")?).unwrap_or(0.0), ..s.clone() };
                    let a = spot.extend(z);
                    shapes.push((crate::tool_shape(tool, a, a, z, storey, &s, &self.library), level.clone()));
                }
            }
            ModelTool::Point => {
                let turned = number(p, "rotation")?;
                for (spot, own) in spots(at)? {
                    let mut shape = crate::tool_shape(tool, spot.extend(z), spot.extend(z), z, storey, &s, &self.library);
                    if let Shape::Point(d) = &mut shape {
                        d.rotation = own.or(turned).unwrap_or(0.0).to_radians();
                        if s.kind.is_some() { d.role = s.appliance; }
                    }
                    shapes.push((shape, level.clone()));
                }
            }
            _ => {
                for (from, to) in runs(at, flag(p, "closed")?)? {
                    let (mut a, mut b) = (from.truncate().extend(z), to.truncate().extend(z));
                    match tool {
                        ModelTool::Wall => (a, b) = self.wall_axis(a, b, &s),
                        ModelTool::Linear(kind) if reference(kind) == Reference::Top => (a, b) = self.beam_axis(kind, a, b, &s),
                        _ => {}
                    }
                    let mut shape = crate::tool_shape(tool, a, b, z, storey, &s, &self.library);
                    // with a height given for its ends, that is where its axis runs
                    if let (Shape::Linear(l), true) = (&mut shape, from.z.is_finite() && to.z.is_finite()) {
                        (l.start.z, l.end.z) = (from.z, to.z);
                    }
                    shapes.push((shape, level.clone()));
                }
            }
        }
        // what stands reaches the level above when no height was given, as one placed by hand
        let top = match word(p, "to_level")? {
            Some(to) => Some(self.command_level_path(to)?),
            None if s.height.is_none() && (matches!(tool, ModelTool::Wall | ModelTool::System) || tool.linear_kind().is_some_and(|k| reference(k) == Reference::Stands)) => self.level_above(level.as_deref()),
            None => None,
        };
        let top_z = top.as_deref().and_then(|t| self.document.level(t)).map(|l| l.elevation);
        let mut numbered: HashMap<&'static str, usize> = HashMap::new();
        let mut elements = Vec::with_capacity(shapes.len());
        for (mut shape, level) in shapes {
            let reaches = crate::tops::has_top(&shape);
            if let (Some(z), true) = (top_z.filter(|_| p.contains_key("to_level")), reaches) {
                shape = crate::tops::topped(&shape, z).unwrap_or(Err(bim_core::Refusal::NotPositive)).map_err(|_| "to_level: not above where it stands")?;
            }
            self.keep_build_up(&shape);
            let mut e = Element::in_project(&grid, "", level, shape);
            e.top = top.clone().filter(|_| reaches).map(|level| Top { level, offset: 0.0 });
            e.service = s.service.or_else(|| tool.service().and_then(|_| self.tool_service(tool)));
            match tool {
                ModelTool::Door | ModelTool::Window => e.object_type = s.kind.clone(),
                ModelTool::Point => {
                    e.object_type = s.kind.clone();
                    e.type_connectors = crate::type_select::connectors_of(&self.library, e.object_type.as_deref());
                }
                ModelTool::Linear(kind) if kind.is_service() => e.service_type = s.kind.clone(),
                ModelTool::Void => e.void = Some(VoidForm { draft: s.depth, left: s.mirrored, ..Default::default() }),
                ModelTool::Linear(LinearKind::Pile) => { e.kind_data.pile_mut(); }
                ModelTool::Linear(kind) if kind.takes_grade() => e.grade = s.grade.clone(),
                _ => {}
            }
            let class = e.class();
            let count = numbered.entry(class).or_insert_with(|| self.modeller.model.iter().filter(|o| o.class() == class).count());
            *count += 1;
            e.name = format!("{name} {count}");
            elements.push(e);
        }
        self.modeller.model.add_all(elements).map_err(|(k, r)| format!("place {}: {r}", k + 1))
    }

    /// The doors, windows or openings at `at`: with `in`, each a distance along those walls to its
    /// middle; without, points in plan, each in the wall it lies at.
    fn command_openings(&self, p: &Params, tool: ModelTool, at: &Value, s: &Settings, level: Option<&str>, run: &Run) -> Answer<Vec<(Shape, Option<String>)>> {
        let grid = self.modeller.model.grid;
        // a wall or a standing system: its line, its foot, and how thick it is
        let wall = |e: &Element| match e.shape_in_project(&grid) {
            Shape::Planar(d) => match d.form {
                PlanarForm::Wall { start, end, base, .. } => Some((start, end, base, d.total_thickness())),
                _ => None,
            },
            Shape::System(d) if !d.lies() => Some((d.start, d.end, d.base, d.member.max_element())),
            _ => None,
        };
        let kind = crate::openings::opening_kind(tool);
        let height = s.height.unwrap_or(2.1);
        let sill = if tool == ModelTool::Door && !p.contains_key("sill") { 0.0 } else { s.sill };
        let place = |id: ElementId, along: f64| -> Answer<(Shape, Option<String>)> {
            let host = self.modeller.model.get(id).ok_or("no such wall")?;
            let (start, end, base, thick) = wall(host).ok_or(format!("{} is no wall", id.0))?;
            let length = start.distance(end);
            if along - s.width / 2.0 < -1e-6 || along + s.width / 2.0 > length + 1e-6 {
                return Err(format!("at {} m, {} m wide, it does not fit in wall {} of {} m (at is the distance to its middle)", r3(along), r3(s.width), id.0, r3(length)));
            }
            let way = (end - start).try_normalize().ok_or("the wall has no length")?;
            let foot = (start + way * along).extend(base + sill);
            let size = DVec3::new(s.width, if kind == OpeningKind::Void { thick } else { crate::openings::LEAF }, height);
            Ok((Shape::Point(PointDef { at: foot, rotation: way.y.atan2(way.x), size, opening: Some(kind), mirrored: tool == ModelTool::Door && s.mirrored, role: Default::default() }), host.level.clone()))
        };
        if p.contains_key("in") {
            let hosts = self.command_elements(p, "in", run)?;
            let one = at.as_f64().map(|v| vec![v]);
            let along = one.or_else(|| numbers(at)).ok_or("at: with in, the distances along the wall to the middle of each, [1.2, 4.0]")?;
            return hosts.iter().flat_map(|h| along.iter().map(move |a| (*h, *a))).map(|(h, a)| place(h, a)).collect();
        }
        let walls: Vec<_> = self.modeller.model.iter().filter(|e| level.is_none() || e.level.as_deref() == level).filter_map(|e| Some((e.id, wall(e)?))).collect();
        spots(at)?.into_iter().map(|(q, _)| {
            let near = walls.iter().filter_map(|(id, (a, b, _, thick))| {
                let way = (*b - *a).try_normalize()?;
                let along = (q - *a).dot(way).clamp(0.0, a.distance(*b));
                Some((*id, along, (*a + way * along).distance(q) - thick / 2.0))
            }).min_by(|a, b| a.2.total_cmp(&b.2)).filter(|n| n.2 <= NEAR_WALL);
            let (id, along, _) = near.ok_or(format!("no wall at [{}, {}] on this level", r3(q.x), r3(q.y)))?;
            place(id, along)
        }).collect()
    }

    /// Copies elements: `times` times a step `by` further, or onto other levels.
    fn command_copy(&mut self, p: &Params, run: &Run) -> Answer<Vec<ElementId>> {
        let ids = self.command_elements(p, "elements", run)?;
        let from = ids.iter().find_map(|i| self.modeller.model.get(*i)?.level.clone());
        // each copy: how far it is moved, and how much higher its levels are
        let mut steps: Vec<(DVec3, Option<(f64, String)>)> = Vec::new();
        if let Some(levels) = p.get("levels") {
            if p.contains_key("by") || p.contains_key("times") {
                return Err("levels, or by with times: not both".into());
            }
            let z = from.as_deref().and_then(|f| self.document.level(f)).map(|l| l.elevation).ok_or("levels: these elements are on no level; use by")?;
            for l in levels.as_array().ok_or("levels: a list of names")? {
                let path = self.command_level_path(l.as_str().ok_or("levels: a list of names")?)?;
                let up = self.document.level(&path).map_or(z, |l| l.elevation) - z;
                steps.push((DVec3::Z * up, Some((up, path))));
            }
        } else {
            let by = step(p).ok_or("by: [dx, dy] or [dx, dy, dz], or levels: [names]")?;
            let times = whole(p, "times", 1, 10_000)?.unwrap_or(1);
            steps.extend((1..=times).map(|k| (by * k as f64, None)));
        }
        let grid = self.modeller.model.grid;
        // the level as much higher as this one, if there is one there
        let levels: Vec<(String, f64)> = self.document.levels().iter().map(|l| (l.path.clone(), l.elevation)).collect();
        let raised = |path: &str, up: f64| {
            let z = levels.iter().find(|l| l.0 == path)?.1 + up;
            levels.iter().find(|l| (l.1 - z).abs() < 1e-3).map(|l| l.0.clone())
        };
        let mut wanted = ids.clone();
        wanted.extend(ids.iter().flat_map(|i| self.modeller.model.cast_ins_of(*i)));
        let mut seen = std::collections::HashSet::new();
        // a connection is made again by the elements that meet; what else there is is copied
        let sources: Vec<Element> = wanted.into_iter().filter(|i| seen.insert(*i)).filter_map(|i| self.modeller.model.get(i)).filter(|e| !matches!(e.shape, Shape::Connection(_))).cloned().collect();
        if sources.is_empty() {
            return Err("elements: connections are made where elements meet, copy those".into());
        }
        if sources.len() * steps.len() > COPIED {
            return Err(format!("{} elements {} times is more than the {COPIED} copies one command makes", sources.len(), steps.len()));
        }
        let mut numbered: HashMap<&'static str, usize> = HashMap::new();
        for e in self.modeller.model.iter() {
            *numbered.entry(e.class()).or_default() += 1;
        }
        let mut copies = Vec::with_capacity(sources.len() * steps.len());
        for (by, up) in &steps {
            for e in &sources {
                let mut shape = e.shape_in_project(&grid);
                shape.translate(*by);
                let mut copy = e.reshaped(&grid, shape);
                if let Some((up, path)) = up {
                    copy.level = if e.level == from { Some(path.clone()) } else { e.level.as_deref().and_then(|l| raised(l, *up)).or(Some(path.clone())) };
                    // it reaches the level as much higher; with none there it keeps its height
                    copy.top = e.top.as_ref().and_then(|t| Some(Top { level: raised(&t.level, *up)?, offset: t.offset }));
                } else if by.z != 0.0 {
                    copy.top = None;
                }
                copy.source = None;
                copy.reinforcement_areas.clear();
                let base = e.name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(e.name.as_str(), |(base, _)| base);
                let count = numbered.entry(e.class()).or_default();
                *count += 1;
                copy.name = format!("{base} {count}");
                copies.push(copy);
            }
        }
        let made = self.modeller.model.add_all(copies).map_err(|(k, r)| format!("copy of {}: {r}", sources[k % sources.len()].id.0))?;
        // what belongs to another element belongs to that one's copy, and a group copied whole is one
        for of in made.chunks(sources.len()) {
            let mut pairs: Vec<(ElementId, ElementId)> = sources.iter().map(|e| e.id).zip(of.iter().copied()).collect();
            let now = |id: ElementId| pairs.iter().find(|(was, _)| *was == id).map(|(_, new)| *new);
            for (e, id) in sources.iter().zip(of) {
                if e.cast_in.is_none() && e.under.is_none() && e.on.is_none() && e.ties.is_empty() && e.electric.as_ref().is_none_or(|x| x.on.is_none()) && e.void.is_none_or(|v| v.around.is_none()) {
                    continue;
                }
                let Some(mut copy) = self.modeller.model.get(*id).cloned() else { continue };
                if let Some(c) = &mut copy.cast_in { c.host = now(c.host).unwrap_or(c.host); }
                if let Some(v) = &mut copy.void { v.around = v.around.and_then(now); }
                // (a copy follows a copy, not what its original follows)
                copy.ties = copy.ties.into_iter().filter_map(|t| Some(bim_core::ties::Tie { to: now(t.to)?, ..t })).collect();
                copy.under = copy.under.map(|u| now(u).unwrap_or(u));
                copy.on = copy.on.map(|u| now(u).unwrap_or(u));
                if let Some((board, _)) = copy.electric.as_mut().and_then(|x| x.on.as_mut()) { *board = now(*board).unwrap_or(*board); }
                self.modeller.model.replace(copy).map_err(|r| r.to_string())?;
            }
            let joints = self.modeller.model.connections_copied(&pairs, false);
            pairs.extend(joints);
            self.modeller.model.zones_copied(&pairs);
            if !self.modeller.model.groups().is_empty() {
                self.modeller.model.groups_copied(&pairs);
            }
        }
        Ok(made)
    }

    /// Moves elements, and what is joined to them as a move by hand does.
    fn command_move(&mut self, p: &Params, run: &Run) -> Answer<Vec<ElementId>> {
        let mut ids = self.command_elements(p, "elements", run)?;
        let by = step(p).ok_or("by: [dx, dy] or [dx, dy, dz]")?;
        // the doors and windows in a wall, and what is cast into it, go with it
        let mut there: std::collections::HashSet<ElementId> = ids.iter().copied().collect();
        for id in ids.clone() {
            for with in self.modeller.model.standing_in(id).into_iter().chain(self.modeller.model.cast_ins_of(id)) {
                if there.insert(with) { ids.push(with); }
            }
        }
        let grid = self.modeller.model.grid;
        let (mut changed, mut nodes) = (Vec::new(), Vec::new());
        for id in &ids {
            let Some(e) = self.modeller.model.get(*id) else { continue };
            if self.modeller.model.movable_node(*id).is_some() {
                nodes.push((*id, by));
            } else if !matches!(e.shape, Shape::Connection(_)) {
                let mut shape = e.shape_in_project(&grid);
                shape.translate(by);
                let mut moved = e.reshaped(&grid, shape);
                if by.z != 0.0 { moved.top = None; }
                changed.push(moved);
            }
        }
        let moved = self.modeller.model.edit_connected(changed, &nodes).map_err(|r| r.to_string())?;
        self.modeller.model.group_origins_follow(&ids, |q| q + by);
        Ok(moved)
    }

    /// Changes the type, the sizes or the name of elements.
    fn command_change(&mut self, p: &Params, run: &Run) -> Answer<Vec<ElementId>> {
        let ids = self.command_elements(p, "elements", run)?;
        let grid = self.modeller.model.grid;
        let (width, depth, height) = (size(p, "width")?, size(p, "depth")?, size(p, "height")?);
        let sized = width.is_some() || depth.is_some() || p.contains_key("type");
        let to_level = word(p, "to_level")?.map(|l| self.command_level_path(l)).transpose()?;
        let to_z = to_level.as_deref().and_then(|l| self.document.level(l)).map(|l| l.elevation);
        let finish = self.command_finish(p)?;
        if finish.is_empty() && !sized && height.is_none() && to_level.is_none() && word(p, "grade")?.is_none() && word(p, "name")?.is_none() {
            return Err("nothing to change: give type, width, depth, height, to_level, grade, name or finish".into());
        }
        if height.is_some() && to_level.is_some() {
            return Err("height or to_level: not both".into());
        }
        // what the tool makes with these settings gives the section or the layers
        let mut changed = Vec::with_capacity(ids.len());
        for id in &ids {
            let Some(e) = self.modeller.model.get(*id).cloned() else { continue };
            let wrong = |what: &str| format!("element {}: {what}", id.0);
            let mut shape = e.shape_in_project(&grid);
            let mut service_type = e.service_type.clone();
            let run_type = word(p, "type")?.filter(|_| e.linear_kind().is_some_and(|k| k.is_service()));
            if let (Some(asked), None, None) = (run_type, width, depth) {
                // a run of a service takes the size of the type nearest to its own
                let tool = ModelTool::Linear(e.linear_kind().unwrap_or(LinearKind::Duct));
                let id = pick_type(asked, &self.types_of(tool, SlabRole::Floor)).map_err(|w| wrong(&w))?;
                let made = crate::type_select::service_retyped(&self.library, &e, &id).ok_or_else(|| wrong("it cannot be of that type"))?;
                if let (Shape::Linear(l), Shape::Linear(m)) = (&mut shape, made.shape) { l.profile = m.profile; }
                service_type = made.service_type;
            } else if sized {
                let (tool, role) = match &shape {
                    Shape::Planar(d) => match &d.form {
                        PlanarForm::Wall { .. } => (ModelTool::Wall, SlabRole::Floor),
                        PlanarForm::Slab { role, .. } => (ModelTool::Slab, *role),
                        PlanarForm::Stair { .. } => return Err(wrong("a stair is changed in the window")),
                    },
                    Shape::Linear(_) => (ModelTool::Linear(e.linear_kind().unwrap_or(LinearKind::Beam)), SlabRole::Floor),
                    Shape::Point(d) => (match d.opening { Some(OpeningKind::Door) => ModelTool::Door, Some(OpeningKind::Window) => ModelTool::Window, Some(OpeningKind::Void) => ModelTool::Void, _ => ModelTool::Point }, SlabRole::Floor),
                    _ => return Err(wrong("its type is changed in the window")),
                };
                // (its name and grade are no part of its section)
                let asked: Params = p.iter().filter(|(k, _)| matches!(k.as_str(), "type" | "width" | "depth")).map(|(k, v)| (k.clone(), v.clone())).collect();
                let mut s = self.command_settings(&asked, tool, role).map_err(|w| wrong(&w))?;
                if run_type.is_some() { service_type = s.kind.clone(); }
                if let Shape::Linear(l) = &shape {
                    if run_type.is_none() {
                        s.round = matches!(l.profile, bim_core::ProfileDef::Circle { .. } | bim_core::ProfileDef::Catalogue { shape: bim_library::ProfileShape::Chs { .. }, .. });
                    }
                    if let bim_core::ProfileDef::Rectangle { width: w, height: h } = l.profile {
                        (s.width, s.depth) = (width.unwrap_or(w), depth.unwrap_or(h));
                    }
                }
                if let (Shape::Planar(d), false, Some(b)) = (&shape, p.contains_key("type"), shape_build_up(&shape)) {
                    if b.layers.len() > 1 {
                        return Err(wrong("its type says how thick it is: give another type"));
                    }
                    s.kind = Some(b.id.clone());
                    s.width = width.unwrap_or(d.total_thickness());
                }
                let made = crate::tool_shape(tool, DVec3::ZERO, DVec3::new(1.0, 1.0, 0.0), 0.0, crate::STOREY, &s, &self.library);
                match (&mut shape, made) {
                    (Shape::Planar(d), Shape::Planar(m)) => (d.thickness, d.build_up) = (m.thickness, m.build_up),
                    (Shape::Linear(l), Shape::Linear(m)) => l.profile = m.profile,
                    (Shape::Point(d), _) => {
                        let typed = p.contains_key("type");
                        d.size.x = if typed || width.is_some() { s.width } else { d.size.x };
                        d.size.y = depth.filter(|_| d.opening.is_none()).unwrap_or(d.size.y);
                        if typed { d.size.z = s.height.unwrap_or(d.size.z); }
                    }
                    _ => return Err(wrong("it cannot be of that type")),
                }
                self.keep_build_up(&shape);
            }
            let mut top = e.top.clone();
            if let Some(h) = height {
                shape = match &mut shape {
                    Shape::Point(d) => { d.size.z = h; shape }
                    _ => {
                        let (base, _) = crate::tops::base_and_top(&shape).ok_or_else(|| wrong("it has no height of its own"))?;
                        top = None;
                        crate::tops::topped(&shape, base + h).ok_or("height")?.map_err(|r| wrong(r.reason()))?
                    }
                };
            }
            if let (Some(level), Some(z)) = (&to_level, to_z) {
                shape = crate::tops::topped(&shape, z).ok_or_else(|| wrong("it reaches no level"))?.map_err(|r| wrong(r.reason()))?;
                top = Some(Top { level: level.clone(), offset: 0.0 });
            }
            let mut new = e.reshaped(&grid, shape);
            new.top = top;
            new.service_type = service_type;
            if p.contains_key("type") && matches!(new.shape, Shape::Point(_)) {
                let tool = if e.class() == "IfcDoor" { ModelTool::Door } else { ModelTool::Window };
                new.object_type = word(p, "type")?.map(|t| pick_type(t, &self.types_of(tool, SlabRole::Floor))).transpose()?;
            }
            if let Some(grade) = word(p, "grade")? { new.grade = Some(grade.to_string()); }
            if let Some(name) = word(p, "name")? { new.name = name.to_string(); }
            for (side, material) in &finish {
                if !bim_core::paint::Side::of(&new).contains(side) {
                    return Err(wrong("it has no such side: a wall has outside and inside, a slab top, bottom and edge"));
                }
                new.paint.retain(|p| p.side != *side);
                new.paint.extend(material.clone().map(|material| bim_core::paint::Paint { side: *side, material }));
            }
            changed.push(new);
        }
        self.modeller.model.edit_connected(changed, &[]).map_err(|r| r.to_string())?;
        Ok(ids)
    }

    /// The finishes `finish` asks: a material by its key or its name per side, null to leave the
    /// side bare.
    fn command_finish(&self, p: &Params) -> Answer<Vec<(bim_core::paint::Side, Option<String>)>> {
        let Some(asked) = p.get("finish") else { return Ok(Vec::new()) };
        let asked = asked.as_object().ok_or("finish: {\"outside\": \"<material>\"}")?;
        asked
            .iter()
            .map(|(side, material)| {
                let side = serde_json::from_value(json!(side)).map_err(|_| format!("finish: {side} is no side; outside, inside, top, bottom, edge"))?;
                let name = match material {
                    Value::Null => return Ok((side, None)),
                    Value::String(name) => name.as_str(),
                    _ => return Err("finish: a material by its key or name, or null to leave the side bare".to_string()),
                };
                let same = |m: &&bim_library::Material| m.key == name || [bim_library::Lang::Nl, bim_library::Lang::En].iter().any(|l| m.name(*l).eq_ignore_ascii_case(name));
                let material = self.library.materials.iter().find(same).ok_or_else(|| format!("finish: the library has no material {name}"))?;
                Ok((side, Some(material.key.clone())))
            })
            .collect()
    }

    /// The levels, the grid lines and the number of elements per class; with `kind`, `level` or
    /// `elements`, a row for each of those.
    fn command_list(&self, p: &Params, run: &Run) -> Answer {
        let model = &self.modeller.model;
        let mut out = json!({});
        if !["kind", "level", "elements"].iter().any(|k| p.contains_key(*k)) {
            let mut classes: std::collections::BTreeMap<&str, usize> = Default::default();
            for e in model.iter() {
                *classes.entry(e.class()).or_default() += 1;
            }
            out["levels"] = self.levels_said();
            out["grid_lines"] = model.grids().iter().map(|g| json!([g.name, r3(g.start.x), r3(g.start.y), r3(g.end.x), r3(g.end.y)])).collect();
            out["classes"] = json!(classes);
            return Ok(out);
        }
        let only = p.contains_key("elements").then(|| self.command_elements(p, "elements", run)).transpose()?.map(|l| l.into_iter().collect::<std::collections::HashSet<_>>());
        let level = word(p, "level")?.map(|l| self.command_level_path(l)).transpose()?;
        let kind = p.contains_key("kind").then(|| kind_of(p)).transpose()?;
        let grid = model.grid;
        let of_kind = |e: &Element| kind.as_ref().is_none_or(|k| match (&e.shape, k.tool) {
            (Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }), ModelTool::Wall) => true,
            (Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, .. }), ModelTool::Slab) => *role == k.role,
            (Shape::Planar(PlanarDef { form: PlanarForm::Stair { .. }, .. }), ModelTool::Stair) => true,
            (Shape::Linear(_), ModelTool::Linear(kind)) => e.linear_kind() == Some(kind),
            (Shape::System(_), ModelTool::System) => true,
            (Shape::Point(d), ModelTool::Door | ModelTool::Window | ModelTool::Void) => d.opening == Some(crate::openings::opening_kind(k.tool)),
            (Shape::Point(d), ModelTool::Point) => d.opening.is_none(),
            _ => false,
        });
        let found: Vec<&Element> = model.iter().filter(|e| only.as_ref().is_none_or(|o| o.contains(&e.id)) && (level.is_none() || e.level == level) && of_kind(e)).collect();
        let offset = number(p, "offset")?.unwrap_or(0.0).max(0.0) as usize;
        let limit = number(p, "limit")?.map_or(200, |l| l.max(1.0) as usize).min(LISTED);
        let level_name = |e: &Element| e.level.as_deref().and_then(|l| self.document.level(l)).map(|l| l.name.clone());
        out["total"] = json!(found.len());
        out["columns"] = json!(["id", "class", "name", "level", "at", "size", "type"]);
        out["rows"] = found.iter().skip(offset).take(limit).map(|e| {
            let shape = e.shape_in_project(&grid);
            let (at, size, of) = place_said(&shape);
            json!([e.id.0, e.class(), e.name, level_name(e), at, size, of.or_else(|| e.object_type.clone())])
        }).collect();
        Ok(out)
    }

    /// The rooms, with what closes each in.
    fn command_rooms(&self, p: &Params) -> Answer {
        let level = word(p, "level")?.map(|l| self.command_level_path(l)).transpose()?.and_then(|l| self.document.level(&l).map(|l| l.name.clone()));
        let offset = number(p, "offset")?.unwrap_or(0.0).max(0.0) as usize;
        let limit = number(p, "limit")?.map_or(100, |l| l.max(1.0) as usize).min(LISTED);
        let mut rooms = self.rooms_said();
        let rooms = rooms.as_array_mut().map(std::mem::take).unwrap_or_default();
        let found: Vec<Value> = rooms.into_iter().filter(|r| level.as_deref().is_none_or(|l| r["level"] == l)).collect();
        Ok(json!({ "total": found.len(), "units": "m, m², m³, m²K/W", "rooms": found.into_iter().skip(offset).take(limit).collect::<Vec<_>>() }))
    }

    /// The types of a kind: the id and the name of each.
    fn command_types(&self, p: &Params) -> Answer {
        let Kind { tool, role } = kind_of(p)?;
        let l = crate::app::generated_language();
        let asked = word(p, "search")?.unwrap_or_default().to_lowercase();
        let limit = number(p, "limit")?.map_or(60, |l| l.max(1.0) as usize).min(LISTED);
        let all: Vec<_> = self.types_of(tool, role).into_iter().filter(|(id, names)| asked.split_whitespace().all(|w| std::iter::once(id).chain(names).any(|n| n.to_lowercase().contains(w)))).collect();
        let rows: Vec<Value> = all.iter().take(limit).map(|(id, names)| json!([id, if l == openaec_ui::Language::Dutch { names.first() } else { names.last() }])).collect();
        Ok(json!({ "total": all.len(), "types": rows }))
    }
}

fn shape_build_up(shape: &Shape) -> Option<&bim_core::BuildUpDef> {
    match shape {
        Shape::Planar(d) => d.build_up.as_ref(),
        _ => None,
    }
}

/// Where a shape is, its sizes and its type, as `model.add` takes them.
fn place_said(shape: &Shape) -> (Value, Value, Option<String>) {
    let xy = |q: &DVec2| json!([r3(q.x), r3(q.y)]);
    match shape {
        Shape::Planar(d) => {
            let of = d.build_up.as_ref().map(|b| b.id.clone());
            let thick = r3(d.total_thickness());
            match &d.form {
                PlanarForm::Wall { start, end, base, height } => (json!([r3(start.x), r3(start.y), r3(end.x), r3(end.y)]), json!({ "width": thick, "base": r3(*base), "height": r3(*height) }), of),
                PlanarForm::Slab { outline, top, holes, .. } => (outline.iter().map(xy).collect(), json!({ "width": thick, "top": r3(*top), "holes": holes.len() }), of),
                PlanarForm::Stair { base, height, risers, .. } => (Value::Null, json!({ "base": r3(*base), "height": r3(*height), "risers": risers }), None),
            }
        }
        Shape::Linear(l) => (json!([r3(l.start.x), r3(l.start.y), r3(l.start.z), r3(l.end.x), r3(l.end.y), r3(l.end.z)]), json!(l.profile.name()), None),
        Shape::Point(d) => (json!([r3(d.at.x), r3(d.at.y), r3(d.at.z), r3(d.rotation.to_degrees())]), json!({ "width": r3(d.size.x), "depth": r3(d.size.y), "height": r3(d.size.z) }), None),
        Shape::System(d) => (json!([r3(d.start.x), r3(d.start.y), r3(d.end.x), r3(d.end.y)]), json!({ "base": r3(d.base), "height": r3(d.height) }), d.system_type.as_ref().map(|t| t.id.clone())),
        Shape::Connection(c) => (Value::Null, json!({ "joins": c.members().map(|m| m.0).collect::<Vec<_>>() }), None),
    }
}
