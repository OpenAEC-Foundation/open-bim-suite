//! Saving into the IFCX file that was opened, so that nothing in it is lost.
//!
//! The suite knows only part of what an `.ifcx` may hold. The file is therefore kept as it was
//! opened, with what the suite would have written right after: only where that differs from what
//! it writes now did the user change something, and only that changes in the file. The rest keeps
//! its own text: what other software or a newer version wrote, the order of the keys and every
//! digit of a number. Saved without a change, the file stays the same to the byte.
//!
//! A file someone else saved in the meantime is not written over: the changes go onto what is
//! there now, and where both changed the same place nothing is written and the place is named.
//!
//! The comparing itself is that of `ifcx-save`, which the other programs that write IFCX share.
//! Here is what the suite has to add to it: which node of the file its own nodes stand for
//! ([`fit`]), and meshes that are compared by what they hold, without taking them apart
//! ([`told`]).

use super::ifcx::{anchor, anchor_path, graph, moved_by, timestamp, MeshData, Meshes, ANCHOR, CURVES, GRID, MODEL_ELEMENT};
use crate::document::Document;
use crate::model::Model;
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MESH: &str = "usd::usdgeom::mesh";
const CLOUD: &str = "points::array";
const PLACE: &str = "usd::xformop";
const CLASS: &str = "bsi::ifc::class";
const NAME: &str = "bsi::ifc::prop::Name";
/// What the text that stands for a mesh begins with. No text of a file does: the character is
/// not one a file has.
const TOLD: &str = "\u{0}mesh:";
/// The same, as JSON has it.
const TOLD_JSON: &str = "\"\\u0000mesh:";

/// The text of a file, packed while the project is open.
#[derive(Debug)]
pub struct Packed(Vec<u8>);

impl Packed {
    /// None for what is no text.
    pub fn of(bytes: &[u8]) -> Option<Arc<Packed>> {
        std::str::from_utf8(bytes).ok()?;
        let mut out = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        out.write_all(bytes).ok()?;
        out.finish().ok().map(|b| Arc::new(Packed(b)))
    }

    fn text(&self) -> Result<String, Refused> {
        let mut text = String::new();
        flate2::read::DeflateDecoder::new(&self.0[..]).read_to_string(&mut text).map_err(|e| Refused::Other(e.to_string()))?;
        Ok(text)
    }
}

/// Why nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Someone else changed these places in the meantime, and so did the user.
    Clash(Vec<String>),
    /// In this list it cannot be seen which entry of the file a change belongs to, and the file
    /// says more of them than the suite reads.
    Unclear(String),
    /// This element stands in the file under something that is moved or turned itself: its new
    /// shape would end up elsewhere.
    Placed(String),
    Other(String),
}

/// An IFCX file that is open: its text, and the project as it was right after opening.
#[derive(Clone)]
pub struct Opened {
    path: PathBuf,
    text: Arc<Packed>,
    model: Arc<Model>,
    document: Document,
}

/// A file as it is to be written, and as it is to be compared with the next time.
struct Merged {
    file: String,
    opened: String,
}

impl Opened {
    /// The file at `path` with `text`, which gave the project `model` with `document`.
    pub fn new(path: PathBuf, text: Arc<Packed>, model: Arc<Model>, document: Document) -> Self {
        Self { path, text, model, document }
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The text to save. `current` is what the file holds by now; none for a file of its own
    /// beside the opened one.
    fn merged(&self, model: &Model, document: &Document, current: Option<&str>) -> Result<Merged, Refused> {
        let text = self.text.text()?;
        let file = Held::of(&text)?;
        // the nodes of the project itself are named after the file as it was first written
        let name = file.id.clone().filter(|id| !id.trim().is_empty()).unwrap_or_else(|| file_name(&self.path));
        let mut meshes = HashMap::new();
        // in a file whose project stands at zero what lies far from it is far in its own node
        let each = anchor(model).is_some_and(|at| !file.stands_at(&moved_by(None, at)));
        let mut base = whole(&self.model, &self.document, &name, each, None);
        let mut ours = whole(model, document, &name, each, Some(&mut meshes));
        fit(&file, &mut base, &mut ours)?;
        if ["data", "imports", "schemas"].iter().all(|part| base[part] == ours[part]) {
            return Ok(Merged { file: current.unwrap_or(&text).to_string(), opened: text });
        }
        // what the suite adds may be said relative to the point it drew the file about: from then
        // on the file says which one that is
        if !file.anchored {
            let at = anchor_path(&name);
            base["data"].as_array_mut().into_iter().for_each(|nodes| nodes.retain(|n| path_of(n) != at));
        }
        // who saves last says so; the rest of the header is the file's
        let author = ours["header"]["author"].take();
        ours["header"] = base["header"].clone();
        ours["header"]["author"] = author;
        ours["header"]["timestamp"] = timestamp().into();
        base["header"]["author"] = Value::Null;
        let names = names_of(&base, &ours);
        let refused = |e| refusal(e, &names);
        let same = current.is_none_or(|now| now == text);
        let merged = match current {
            Some(now) => ifcx_save::save_onto(now, &text, &base, &ours, &[]),
            None => ifcx_save::save_copy(&text, &base, &ours),
        };
        let merged = filled(&merged.map_err(refused)?, &meshes);
        let opened = if same { merged.clone() } else { filled(&ifcx_save::save(&text, &base, &ours).map_err(refused)?, &meshes) };
        Ok(Merged { file: merged, opened })
    }
}

/// Saves the project as the `.ifcx` at `path`. Where it came from an IFCX file (`opened`), what
/// that holds goes along. Gives the file as it is open from now on; after a refusal nothing was
/// written and `opened` still holds.
pub fn save(opened: Option<&Opened>, model: Arc<Model>, document: Document, path: &Path, replace: bool) -> Result<Option<Opened>, Refused> {
    let name = file_name(path);
    let io = |e: std::io::Error| Refused::Other(format!("Cannot save {name}: {e}"));
    let write = |text: &str| super::write_file(path, replace, |out| out.write_all(text.as_bytes())).map_err(io);
    let Some(from) = opened else { return plain(model, document, path, replace).map_err(io) };
    let same = path == from.path || matches!((path.canonicalize(), from.path.canonicalize()), (Ok(a), Ok(b)) if a == b);
    let merged = if same {
        // as it is by now; a file that is gone is written again as it was, with the changes
        let now = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8(bytes).map_err(|e| Refused::Other(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => from.text.text()?,
            Err(e) => return Err(io(e)),
        };
        let merged = from.merged(&model, &document, Some(&now))?;
        if merged.file != now || !path.exists() {
            write(&merged.file)?;
        }
        merged
    } else {
        match from.merged(&model, &document, None) {
            // beside the opened file nothing is lost by writing it anew
            Err(Refused::Placed(_)) => return plain(model, document, path, replace).map_err(io),
            merged => {
                let merged = merged?;
                write(&merged.file)?;
                merged
            }
        }
    };
    Ok(Packed::of(merged.opened.as_bytes()).map(|text| Opened { path: path.to_path_buf(), text, model, document }))
}

/// The bytes of the project as the file `name`, with what `opened` holds (the web app, which
/// cannot look what became of the file).
pub fn bytes(opened: Option<&Opened>, model: Arc<Model>, document: Document, name: &str) -> Result<(Vec<u8>, Option<Opened>), Refused> {
    let merged = opened.map(|from| from.merged(&model, &document, None));
    let bytes = match merged {
        None | Some(Err(Refused::Placed(_))) => super::to_bytes(&model, &document, name).map_err(Refused::Other)?,
        Some(merged) => merged?.file.into_bytes(),
    };
    let text = Packed::of(&bytes);
    Ok((bytes, text.map(|text| Opened { path: name.into(), text, model, document })))
}

/// Writes the project as a file of its own, and keeps it as opened.
fn plain(model: Arc<Model>, document: Document, path: &Path, replace: bool) -> std::io::Result<Option<Opened>> {
    let name = file_name(path);
    super::write_file(path, replace, |out| {
        let mut out = out;
        super::ifcx::write(&model, &document, &name, &mut out)
    })?;
    let text = Packed::of(&std::fs::read(path)?);
    Ok(text.map(|text| Opened { path: path.to_path_buf(), text, model, document }))
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What the suite writes of a project, a node per path, with every mesh told by its content; the
/// meshes themselves go to `kept`.
fn whole(model: &Model, document: &Document, name: &str, each: bool, kept: Option<&mut HashMap<String, MeshData>>) -> Value {
    let mut meshes = Meshes::default();
    let mut file = graph(model, document, name, false, each, &mut meshes);
    let mut unused = HashMap::new();
    told(&mut file, &mut meshes, kept.unwrap_or(&mut unused));
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut nodes: Vec<Value> = Vec::new();
    for node in std::mem::take(&mut file["data"]).as_array_mut().map(std::mem::take).unwrap_or_default() {
        let place = *at.entry(path_of(&node).to_string()).or_insert(nodes.len());
        if place == nodes.len() {
            nodes.push(node);
            continue;
        }
        // (one path given twice: the last value of a name counts, as in the format)
        for (key, value) in node.as_object().into_iter().flatten() {
            match (nodes[place].get_mut(key).and_then(Value::as_object_mut), value) {
                (Some(into), Value::Object(more)) => into.extend(more.clone()),
                _ => nodes[place][key] = value.clone(),
            }
        }
    }
    file["data"] = nodes.into();
    file
}

/// Puts a text that tells what it holds in the place of every mesh in `value`.
fn told(value: &mut Value, meshes: &mut Meshes, kept: &mut HashMap<String, MeshData>) {
    if let Some(mesh) = meshes.take(value) {
        let key = format!("{TOLD}{}", mesh.content());
        *value = key.clone().into();
        kept.insert(key, mesh);
        return;
    }
    match value {
        Value::Array(of) => of.iter_mut().for_each(|v| told(v, meshes, kept)),
        Value::Object(of) => of.values_mut().for_each(|v| told(v, meshes, kept)),
        _ => {}
    }
}

/// `text` with the meshes in their places.
fn filled(text: &str, meshes: &HashMap<String, MeshData>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(TOLD_JSON) {
        out.push_str(&rest[..at]);
        let key = &rest[at + TOLD_JSON.len()..];
        let end = key.find('"').unwrap_or(key.len());
        if let Some(mesh) = meshes.get(&format!("{TOLD}{}", &key[..end])) {
            out.push_str(&serde_json::to_string(mesh).unwrap_or_default());
        } else {
            out.push_str("null");
        }
        rest = key.get(end + 1..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

fn path_of(node: &Value) -> &str {
    node["path"].as_str().unwrap_or_default()
}

/// What the opened file holds of its nodes, as far as the suite's own have to be fitted on them.
#[derive(Default)]
struct Held {
    /// The id in its header.
    id: Option<String>,
    /// Whether it says what point it was drawn about.
    anchored: bool,
    nodes: HashMap<String, HeldNode>,
    parents: HashMap<String, Vec<String>>,
}

#[derive(Default)]
struct HeldNode {
    /// Its children by name.
    children: BTreeMap<String, String>,
    class: Option<String>,
    mesh: bool,
    curves: bool,
    cloud: bool,
    /// The grid line it holds.
    grid: Option<Value>,
    place: Option<Value>,
    /// The number of the element it holds, where the suite modelled it.
    element: Option<u64>,
}

impl Held {
    fn of(text: &str) -> Result<Held, Refused> {
        #[derive(Deserialize)]
        struct File<'a> {
            #[serde(default)]
            header: Option<Value>,
            #[serde(borrow)]
            data: Vec<Node<'a>>,
        }
        #[derive(Deserialize)]
        struct Node<'a> {
            path: String,
            #[serde(default)]
            children: Option<BTreeMap<String, Value>>,
            #[serde(borrow, default)]
            attributes: Option<HashMap<Cow<'a, str>, &'a RawValue>>,
        }
        let file: File = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Refused::Other(format!("Not an IFCX file: {e}")))?;
        let mut held = Held { id: file.header.as_ref().and_then(|h| h["id"].as_str()).map(str::to_string), ..Held::default() };
        for node in file.data {
            let into = held.nodes.entry(node.path).or_default();
            for (name, child) in node.children.into_iter().flatten() {
                match child.as_str() {
                    Some(child) => drop(into.children.insert(name, child.to_string())),
                    None => drop(into.children.remove(&name)),
                }
            }
            for (name, raw) in node.attributes.into_iter().flatten() {
                let read = || serde_json::from_str::<Value>(raw.get()).ok().filter(|v| !v.is_null());
                match name.as_ref() {
                    CLASS => into.class = read().and_then(|v| v["code"].as_str().map(str::to_string)),
                    MESH => into.mesh = raw.get() != "null",
                    CURVES => into.curves = raw.get() != "null",
                    CLOUD => into.cloud = raw.get() != "null",
                    ANCHOR => held.anchored = true,
                    GRID => into.grid = read(),
                    PLACE => into.place = read(),
                    MODEL_ELEMENT => into.element = read().as_ref().and_then(element_number),
                    _ => {}
                }
            }
        }
        for (path, node) in &held.nodes {
            for child in node.children.values() {
                held.parents.entry(child.clone()).or_default().push(path.clone());
            }
        }
        Ok(held)
    }

    /// Whether its project stands at `place`.
    fn stands_at(&self, place: &Value) -> bool {
        self.nodes.values().any(|n| n.class.as_deref() == Some("IfcProject") && n.place.as_ref().is_some_and(|there| same_place(there, place)))
    }

    /// The one node of `class`; none where there are more.
    fn only(&self, class: &str) -> Option<&String> {
        let mut of = self.nodes.iter().filter(|(_, n)| n.class.as_deref() == Some(class)).map(|(path, _)| path);
        of.next().filter(|_| of.next().is_none())
    }

    /// All that lies under a node.
    fn under(&self, path: &str) -> BTreeSet<&str> {
        let mut found = BTreeSet::new();
        let mut next: Vec<&str> = vec![path];
        while let Some(at) = next.pop() {
            for child in self.nodes.get(at).into_iter().flat_map(|n| n.children.values()) {
                if found.insert(child.as_str()) {
                    next.push(child);
                }
            }
        }
        found
    }

    /// All a node lies under.
    fn above(&self, path: &str) -> BTreeSet<&str> {
        let mut found = BTreeSet::new();
        let mut next: Vec<&str> = vec![path];
        while let Some(at) = next.pop() {
            for parent in self.parents.get(at).into_iter().flatten() {
                if found.insert(parent.as_str()) {
                    next.push(parent);
                }
            }
        }
        found
    }
}

/// The number of the first element of a definition.
fn element_number(definition: &Value) -> Option<u64> {
    definition.as_array().map_or(Some(definition), |all| all.first())?["id"].as_u64()
}

/// The nodes of a file as the suite writes it, to be found by path.
struct Own {
    nodes: Vec<Value>,
    at: HashMap<String, usize>,
}

impl Own {
    fn of(file: &mut Value) -> Own {
        let nodes = file["data"].as_array_mut().map(std::mem::take).unwrap_or_default();
        let at = nodes.iter().enumerate().map(|(k, n)| (path_of(n).to_string(), k)).collect();
        Own { nodes, at }
    }

    fn get(&self, path: &str) -> Option<&Value> {
        self.at.get(path).map(|k| &self.nodes[*k])
    }

    /// Sets attribute `name` of node `path`, made where it is not there.
    fn set(&mut self, path: &str, name: &str, value: Value) {
        let k = *self.at.entry(path.to_string()).or_insert_with(|| {
            self.nodes.push(json!({"path": path, "attributes": {}}));
            self.nodes.len() - 1
        });
        self.nodes[k]["attributes"][name] = value;
    }
}

/// Makes the nodes the suite writes stand for those of the file, so that what is compared is the
/// same thing on both sides:
///
/// - the project, a building or a site the suite names itself is the one the file has, and an
///   element is the node that holds it;
/// - a child goes by the name it has in the file;
/// - a node the file lacks (the suite always writes its library, and a project to hang things
///   under) goes in as a whole once something that is written needs it, and not before;
/// - an element that got another shape loses the one the file gave it in another way.
fn fit(file: &Held, base: &mut Value, ours: &mut Value) -> Result<(), Refused> {
    let (mut b, mut o) = (Own::of(base), Own::of(ours));
    rename(file, &mut b, &mut o);
    for own in [&mut b, &mut o] {
        name_children(file, own);
    }
    let write = needed(file, &mut b, &o);
    reshape(file, &mut b, &mut o)?;
    b.nodes.retain(|n| !write.contains(path_of(n)));
    base["data"] = b.nodes.into();
    ours["data"] = o.nodes.into();
    Ok(())
}

/// Gives the nodes of the suite the paths they have in the file.
fn rename(file: &Held, base: &mut Own, ours: &mut Own) {
    let mut to: HashMap<String, String> = HashMap::new();
    let class = |n: &Value| n["attributes"][CLASS]["code"].as_str().unwrap_or_default().to_string();
    for of in ["IfcProject", "IfcSite", "IfcBuilding"] {
        let mut own: BTreeSet<&str> = base.nodes.iter().chain(&ours.nodes).filter(|n| class(n) == of).map(path_of).collect();
        // (one the file has already is itself)
        if own.iter().any(|p| file.nodes.contains_key(*p)) {
            continue;
        }
        if let (1, Some(there)) = (own.len(), file.only(of)) {
            to.insert(own.pop_first().unwrap_or_default().to_string(), there.clone());
        }
    }
    let held: HashMap<u64, &String> = file.nodes.iter().filter_map(|(path, n)| Some((n.element?, path))).collect();
    if !held.is_empty() {
        for node in &base.nodes {
            let path = path_of(node);
            if file.nodes.contains_key(path) {
                continue;
            }
            let there = element_number(&node["attributes"][MODEL_ELEMENT]).and_then(|id| held.get(&id));
            if let Some(there) = there.filter(|there| !base.at.contains_key(**there)) {
                to.insert(path.to_string(), (*there).clone());
            }
        }
    }
    rename_grids(file, base, ours, &mut to);
    rename_clouds(file, base, &mut to);
    if to.is_empty() {
        return;
    }
    fn put(value: &mut Value, to: &HashMap<String, String>) {
        match value {
            Value::String(text) => {
                if let Some(other) = to.get(text) {
                    *text = other.clone();
                }
            }
            Value::Array(of) => of.iter_mut().for_each(|v| put(v, to)),
            Value::Object(of) => of.values_mut().for_each(|v| put(v, to)),
            _ => {}
        }
    }
    for own in [base, ours] {
        own.nodes.iter_mut().for_each(|n| put(n, &to));
        own.at = own.nodes.iter().enumerate().map(|(k, n)| (path_of(n).to_string(), k)).collect();
    }
}

/// Adds to `to` the paths the file has the grid lines by: a file may name their nodes otherwise
/// (after their place in the list, as the suite did before). One that got another name stays the
/// node it was.
fn rename_grids(file: &Held, base: &Own, ours: &Own, to: &mut HashMap<String, String>) {
    type Lines<'a> = Vec<(&'a str, &'a Value)>;
    fn lines(own: &Own) -> Lines<'_> {
        own.nodes.iter().filter_map(|n| Some((path_of(n), n["attributes"].get(GRID)?))).collect()
    }
    let ends = |g: &Value| (g["start"].clone(), g["end"].clone());
    let (was, now) = (lines(base), lines(ours));
    let held: Lines = file.nodes.iter().filter_map(|(path, n)| Some((path.as_str(), n.grid.as_ref()?))).collect();
    let mut taken: HashSet<&str> = was.iter().map(|(path, _)| *path).collect();
    for (path, grid) in was.iter().filter(|(path, _)| !file.nodes.contains_key(*path)) {
        let mut named = held.iter().filter(|(there, g)| g["name"] == grid["name"] && !taken.contains(there));
        let there = match (named.next(), named.next()) {
            (one, None) => one,
            // several of one name: the one that lies there
            _ => held.iter().find(|(there, g)| g["name"] == grid["name"] && ends(g) == ends(grid) && !taken.contains(there)),
        };
        if let Some((there, _)) = there {
            taken.insert(there);
            to.insert(path.to_string(), there.to_string());
        }
    }
    let left: Lines = was.into_iter().filter(|(path, _)| !ours.at.contains_key(*path)).collect();
    let mut given: HashSet<&str> = HashSet::new();
    for (path, grid) in now.into_iter().filter(|(path, _)| !base.at.contains_key(*path)) {
        if let Some((there, _)) = left.iter().find(|(there, g)| ends(g) == ends(grid) && !given.contains(there)) {
            given.insert(there);
            let there = to.get(*there).cloned().unwrap_or_else(|| there.to_string());
            to.insert(path.to_string(), there);
        }
    }
}

/// Adds to `to` the paths the file has its point clouds by, which the reader names after the
/// child they are; not of one the file moves or turns, whose points are other ones here.
fn rename_clouds(file: &Held, base: &Own, to: &mut HashMap<String, String>) {
    for node in base.nodes.iter().filter(|n| n["attributes"].get(CLOUD).is_some() && !file.nodes.contains_key(path_of(n))) {
        let Some(name) = node["attributes"][NAME].as_str() else { continue };
        let mut called = file.nodes.values().filter_map(|n| n.children.get(name)).filter(|there| file.nodes.get(*there).is_some_and(|n| n.cloud));
        let (Some(there), None) = (called.next(), called.next()) else { continue };
        let still = file.above(there).into_iter().chain([there.as_str()]).all(|p| file.nodes.get(p).is_none_or(|n| n.place.is_none()));
        if still && !base.at.contains_key(there) {
            to.insert(path_of(node).to_string(), there.clone());
        }
    }
}

/// Calls the children of each node what the file calls them.
fn name_children(file: &Held, own: &mut Own) {
    for node in &mut own.nodes {
        let Some(there) = file.nodes.get(path_of(node)).filter(|n| !n.children.is_empty()) else { continue };
        let names: HashMap<&str, &String> = there.children.iter().map(|(name, path)| (path.as_str(), name)).collect();
        let Some(children) = node.get_mut("children").and_then(Value::as_object_mut) else { continue };
        let mut free: Vec<(String, Value)> = Vec::new();
        let mut named = Map::new();
        for (name, path) in std::mem::take(children) {
            match path.as_str().and_then(|p| names.get(p)) {
                Some(name) => drop(named.insert((*name).clone(), path)),
                None => free.push((name, path)),
            }
        }
        // a new one does not take the name of another
        for (name, path) in free {
            let mut key = name.clone();
            let mut n = 1;
            while named.contains_key(&key) || there.children.contains_key(&key) {
                n += 1;
                key = format!("{name} ({n})");
            }
            named.insert(key, path);
        }
        *children = named;
    }
}

/// The nodes the file lacks that go in as a whole now: those that changed, what they name, and
/// what they hang under. Where one of these hangs under a node the file has, that link is
/// taken out of `base`, so it is written too.
fn needed(file: &Held, base: &mut Own, ours: &Own) -> HashSet<String> {
    let mut parents: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for node in &ours.nodes {
        for (name, child) in node["children"].as_object().into_iter().flatten() {
            if let Some(child) = child.as_str() {
                parents.entry(child).or_default().push((path_of(node), name));
            }
        }
    }
    fn names<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
        match value {
            Value::String(text) => found.push(text),
            Value::Array(of) => of.iter().for_each(|v| names(v, found)),
            Value::Object(of) => of.values().for_each(|v| names(v, found)),
            _ => {}
        }
    }
    let mut write: HashSet<String> = HashSet::new();
    let mut next: Vec<&str> = ours.nodes.iter().filter(|n| base.get(path_of(n)) != Some(*n)).map(path_of).collect();
    let mut seen: HashSet<&str> = next.iter().copied().collect();
    while let Some(path) = next.pop() {
        let Some(node) = ours.get(path) else { continue };
        let there = file.nodes.contains_key(path);
        if !there {
            write.insert(path.to_string());
            for (parent, name) in parents.get(path).into_iter().flatten() {
                match file.nodes.get(*parent) {
                    Some(held) if held.children.values().any(|c| c == path) => {}
                    Some(_) => {
                        if let Some(children) = base.at.get(*parent).copied().and_then(|k| base.nodes[k].get_mut("children")).and_then(Value::as_object_mut) {
                            children.remove(*name);
                        }
                    }
                    None => {
                        if seen.insert(*parent) {
                            next.push(parent);
                        }
                    }
                }
            }
        }
        // what it names: of a node the file has, only what changed in it
        let mut found = Vec::new();
        match base.get(path).filter(|_| there) {
            Some(before) => {
                for part in ["children", "inherits", "attributes"] {
                    for (name, value) in node[part].as_object().into_iter().flatten() {
                        if before[part].get(name) != Some(value) {
                            names(value, &mut found);
                        }
                    }
                }
            }
            None => names(node, &mut found),
        }
        for name in found {
            if let Some((own, _)) = ours.at.get_key_value(name).filter(|(p, _)| !file.nodes.contains_key(*p)) {
                if seen.insert(own.as_str()) {
                    next.push(own);
                }
            }
        }
    }
    write
}

/// Whether two places are the same to a billionth.
fn same_place(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap_or(f64::NAN) - b.as_f64().unwrap_or(f64::NAN)).abs() < 1e-9,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_place(a, b)),
        (Value::Object(_), Value::Object(_)) => same_place(&a["transform"], &b["transform"]),
        _ => a == b,
    }
}

/// An element the file gave a shape in a way of its own (moved, or with its mesh in a node under
/// it) and that has another now: what gave it the old one goes. Refused where the file moves or
/// turns what the element hangs under in a way the suite does not write.
fn reshape(file: &Held, base: &mut Own, ours: &mut Own) -> Result<(), Refused> {
    let still = json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]);
    let moved = |path: &str, base: &Own| -> bool {
        let Some(place) = file.nodes.get(path).and_then(|n| n.place.as_ref()) else { return false };
        let known = base.get(path).map(|n| &n["attributes"][PLACE]).filter(|p| !p.is_null());
        !known.map_or_else(|| same_place(&place["transform"], &still), |known| same_place(place, known))
    };
    let mut drop_place = Vec::new();
    let mut drop_mesh = Vec::new();
    let mut hangs: HashMap<String, Vec<String>> = HashMap::new();
    for node in &ours.nodes {
        for child in node["children"].as_object().into_iter().flat_map(|c| c.values()).filter_map(Value::as_str) {
            hangs.entry(child.to_string()).or_default().push(path_of(node).to_string());
        }
    }
    for node in &ours.nodes {
        let path = path_of(node);
        let before = base.get(path);
        let changed = |of: &str| {
            let shape = &node["attributes"][of];
            !shape.is_null() && before.is_none_or(|n| n["attributes"][of] != *shape)
        };
        let (mesh, curves) = (changed(MESH), changed(CURVES));
        if !(mesh || curves || changed(CLOUD)) {
            continue;
        }
        // a shape that is shared hangs under nothing itself
        let over: Vec<&str> = hangs.get(path).into_iter().flatten().map(String::as_str).collect();
        let above = over.iter().flat_map(|p| file.above(p).into_iter().chain([*p])).any(|p| moved(p, base));
        if above {
            return Err(Refused::Placed(node["attributes"][NAME].as_str().unwrap_or(path).to_string()));
        }
        let Some(held) = file.nodes.get(path) else { continue };
        // (one it has a place for, as the suite would write it, has to be written where the file
        // has another)
        let (was, now) = (before.map_or(&Value::Null, |n| &n["attributes"][PLACE]), &node["attributes"][PLACE]);
        let other = if now.is_null() { held.place.is_some() && was.is_null() } else { was == now && !held.place.as_ref().is_some_and(|there| same_place(there, now)) };
        if other {
            drop_place.push(path.to_string());
        }
        for (of, changed, there) in [(MESH, mesh, held.mesh), (CURVES, curves, held.curves)] {
            if changed && !there {
                let has = |p: &&str| file.nodes.get(*p).is_some_and(|n| if of == MESH { n.mesh } else { n.curves });
                drop_mesh.extend(file.under(path).into_iter().filter(has).filter(|p| !ours.at.contains_key(*p)).map(|p| (p.to_string(), of)));
            }
        }
    }
    // (what was known and is not written any more leaves the file)
    for path in drop_place {
        base.set(&path, PLACE, "was".into());
    }
    for (path, of) in drop_mesh {
        base.set(&path, of, "was".into());
        if !ours.at.contains_key(&path) {
            ours.at.insert(path.clone(), ours.nodes.len());
            ours.nodes.push(json!({"path": path, "attributes": {}}));
        }
    }
    Ok(())
}

/// The names of the nodes by path, for what is said to the user.
fn names_of(base: &Value, ours: &Value) -> HashMap<String, String> {
    let nodes = |file: &Value| file["data"].as_array().cloned().unwrap_or_default();
    nodes(base).iter().chain(&nodes(ours)).filter_map(|n| Some((path_of(n).to_string(), n["attributes"][NAME].as_str()?.to_string()))).collect()
}

/// A place in the file as the user knows it: the element's name and what of it.
fn place(at: &str, names: &HashMap<String, String>) -> String {
    let known = names.iter().filter(|(path, _)| at.strip_prefix(path.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))).max_by_key(|(path, _)| path.len());
    let Some((path, name)) = known else { return at.to_string() };
    let what = at[path.len()..].trim_start_matches('/');
    let what = what.rsplit("::").next().unwrap_or(what);
    if what.is_empty() { name.clone() } else { format!("{name} ({what})") }
}

fn refusal(e: ifcx_save::SaveError, names: &HashMap<String, String>) -> Refused {
    match e {
        ifcx_save::SaveError::Clash(all) => {
            let mut all: Vec<String> = all.iter().map(|at| place(at, names)).collect();
            all.dedup();
            Refused::Clash(all)
        }
        ifcx_save::SaveError::Unclear(at) => Refused::Unclear(place(&at, names)),
        other => Refused::Other(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loaders::{load_with, Progress, Source};

    /// A file as another program writes it: numbers written out in its own way, data of its own at
    /// every level, a wall with its mesh in a node under it, and a node the suite knows nothing of.
    const FOREIGN: &str = r#"{
  "header": { "id": "other/house.ifcx", "ifcxVersion": "ifcx_alpha", "dataVersion": "3", "author": "someone", "timestamp": "2026-01-01", "other::seal": 1.50 },
  "imports": [], "schemas": { "other::kind": { "value": { "dataType": "String" } } },
  "other::top": [1.0, 2.00],
  "data": [
    { "path": "p", "children": { "House": "b" }, "attributes": { "bsi::ifc::class": { "code": "IfcProject", "uri": "x" }, "bsi::ifc::prop::Name": "Job" } },
    { "path": "b", "children": { "Ground": "s" }, "attributes": { "bsi::ifc::class": { "code": "IfcBuilding" }, "bsi::ifc::prop::Name": "House", "other::kind": "barn" } },
    { "path": "s", "children": { "Wall": "w", "Post": "c" }, "attributes": { "bsi::ifc::class": { "code": "IfcBuildingStorey" }, "bsi::ifc::prop::Name": "Ground" } },
    { "path": "w", "other::lock": true, "children": { "Body": "w-body" }, "attributes": { "bsi::ifc::class": { "code": "IfcWall" }, "bsi::ifc::prop::Name": "Wall 1", "other::price": 12345678901234567890.10 } },
    { "path": "w-body", "attributes": { "usd::usdgeom::mesh": { "points": [[0,0,0],[4.00,0,0],[4,0,3]], "faceVertexIndices": [0,1,2] } } },
    { "path": "c", "attributes": { "bsi::ifc::class": { "code": "IfcColumn" }, "bsi::ifc::prop::Name": "Post 1", "usd::usdgeom::mesh": { "points": [[5,0,0],[5,1,0],[5,0,3]], "faceVertexIndices": [0,1,2] } } },
    { "path": "task", "attributes": { "other::work": { "days": 3, "of": "w" } } }
  ]
}
"#;

    fn open(text: &str) -> Opened {
        let source = Source::Bytes { name: "house.ifcx".into(), data: Arc::new(text.as_bytes().to_vec()) };
        let model = Arc::new(load_with(&source, &Progress::default()).unwrap());
        let document = Document::from_model(&model);
        Opened::new("house.ifcx".into(), Packed::of(text.as_bytes()).unwrap(), model, document)
    }

    /// The nodes of a text by path.
    fn nodes(text: &str) -> HashMap<String, Value> {
        let file: Value = serde_json::from_str(text).unwrap();
        file["data"].as_array().unwrap().iter().map(|n| (path_of(n).to_string(), n.clone())).collect()
    }

    #[test]
    fn a_file_saved_without_a_change_is_the_same_to_the_byte() {
        let opened = open(FOREIGN);
        let merged = opened.merged(&opened.model, &opened.document, Some(FOREIGN)).unwrap();
        assert_eq!(merged.file, FOREIGN);
        // and one the suite wrote itself too
        let own = String::from_utf8(crate::export::to_bytes(&opened.model, &opened.document, "own.ifcx").unwrap()).unwrap();
        let again = open(&own);
        assert_eq!(again.merged(&again.model, &again.document, Some(&own)).unwrap().file, own);
    }

    #[test]
    fn only_what_the_user_changed_changes_in_the_file() {
        let opened = open(FOREIGN);
        let mut document = opened.document.clone();
        document.add_level("First floor", 3.0).unwrap();
        let saved = opened.merged(&opened.model, &document, Some(FOREIGN)).unwrap().file;
        // what the suite does not know is there as it was, every digit of it
        for kept in ["\"other::seal\": 1.50", "\"other::top\": [1.0, 2.00]", "12345678901234567890.10", "\"other::lock\": true", "[4.00,0,0]", "\"other::work\": { \"days\": 3, \"of\": \"w\" }", "\"other::kind\": \"barn\"", "\"id\": \"other/house.ifcx\""] {
            assert!(saved.contains(kept), "{kept} in {saved}");
        }
        let (before, now) = (nodes(FOREIGN), nodes(&saved));
        // the one new node is the level, which hangs under the building the file has
        let new: Vec<&Value> = now.iter().filter(|(path, _)| !before.contains_key(*path)).map(|(_, n)| n).collect();
        assert_eq!(new.len(), 1, "{new:?}");
        assert_eq!(new[0]["attributes"][NAME], "First floor");
        assert!(now["b"]["children"].as_object().unwrap().values().any(|c| c == path_of(new[0])));
        for path in ["p", "s", "w", "w-body", "c", "task"] {
            assert_eq!(now[path], before[path], "{path}");
        }
        // and it opens with all of it
        let again = open(&saved);
        assert_eq!(again.document.levels().len(), opened.document.levels().len() + 1);
        assert_eq!(again.model.triangle_count(), opened.model.triangle_count());
    }

    #[test]
    fn a_grid_line_that_got_another_name_is_the_same_node() {
        // two lines under paths the suite would not give them
        let grid = |name: &str, x: f64| json!({"path": format!("g{x}"), "attributes": {"other::note": name, GRID: {"name": name, "start": [x, 0.0], "end": [x, 9.0], "z_offsets": [0.0, 0.0]}}}).to_string();
        let text = FOREIGN.replace("\"children\": { \"House\": \"b\" }", "\"children\": { \"House\": \"b\", \"one\": \"g1\", \"two\": \"g2\" }").replace("\"data\": [", &format!("\"data\": [ {}, {},", grid("1", 1.0), grid("2", 2.0)));
        let opened = open(&text);
        let with = |names: &[(&str, f32)]| {
            let mut model = (*opened.model).clone();
            model.project.grids = names.iter().map(|(name, x)| crate::model::GridLine { name: name.to_string(), a: [*x, 0.0, 0.0], b: [*x, 9.0, 0.0], rise: 0.0, bare: [false; 2] }).collect();
            Arc::new(model)
        };
        let opened = Opened::new(opened.path.clone(), opened.text.clone(), with(&[("1", 1.0), ("2", 2.0)]), opened.document.clone());
        assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text, "nothing changed");
        // one gets another name, and there comes a third
        let saved = opened.merged(&with(&[("1", 1.0), ("B", 2.0), ("3", 3.0)]), &opened.document, Some(&text)).unwrap().file;
        let (was, now) = (nodes(&text), nodes(&saved));
        assert_eq!(now["g1"], was["g1"]);
        assert_eq!((&now["g2"]["attributes"][GRID]["name"], &now["g2"]["attributes"]["other::note"]), (&json!("B"), &json!("2")), "with what others said of it");
        let new: Vec<&Value> = now.iter().filter(|(path, _)| !was.contains_key(*path)).map(|(_, n)| &n["attributes"][GRID]["name"]).collect();
        assert_eq!(new, [&json!("3")]);
        // and one that is gone leaves the file
        let saved = opened.merged(&with(&[("2", 2.0)]), &opened.document, Some(&text)).unwrap().file;
        assert!(nodes(&saved).get("g1").is_none_or(|n| n["attributes"].get(GRID).is_none_or(Value::is_null)), "{saved}");
    }

    #[test]
    fn a_point_cloud_that_is_taken_out_leaves_the_file() {
        let cloud = r#"{ "path": "scans", "children": { "Scan": "c1" } }, { "path": "c1", "attributes": { "points::array": { "positions": [[1,2,3],[4,5,6]] } } },"#;
        let text = FOREIGN.replace("\"data\": [", &format!("\"data\": [ {cloud}"));
        let opened = open(&text);
        assert_eq!(opened.model.point_count(), 2);
        assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text);
        let was = &opened.model;
        let mut model = Model::new(was.path.clone(), was.format.clone(), was.layers.iter().filter(|l| !l.points).cloned().collect());
        (model.props, model.project) = (was.props.clone(), was.project.clone());
        let again = open(&opened.merged(&model, &opened.document, Some(&text)).unwrap().file);
        assert_eq!((again.model.point_count(), again.model.triangle_count()), (0, opened.model.triangle_count()));
    }

    /// The file the programs that write IFCX check their saving with, as it is.
    fn shared() -> String {
        include_str!("../../../../openaec/check/shared.ifcx").replace("\r\n", "\n")
    }

    /// The same with a storey in it.
    fn shared_with_a_storey() -> String {
        let text = shared();
        let with = text.replacen("\"data\": [", "\"data\": [\n    { \"path\": \"storey\", \"attributes\": { \"bsi::ifc::class\": { \"code\": \"IfcBuildingStorey\" }, \"bsi::ifc::prop::Name\": \"Ground\", \"bsi::ifc::prop::Elevation\": 0 } },", 1);
        assert_ne!(with, text);
        with
    }

    /// Everything `before` says, node by node as the format composes them, that `after` does not:
    /// what `openaec/check/check_ifcx_lossless.py` looks for.
    fn lost(before: &str, after: &str) -> Vec<String> {
        type Raw<'a> = BTreeMap<String, &'a RawValue>;
        /// Every value by its place, as its own text without the space between.
        fn places(text: &str) -> BTreeMap<String, String> {
            let plain = |raw: &RawValue| {
                let (mut out, mut quoted, mut escaped) = (String::new(), false, false);
                for c in raw.get().chars() {
                    if quoted || !c.is_whitespace() {
                        out.push(c);
                    }
                    (quoted, escaped) = (quoted ^ (c == '"' && !escaped), quoted && c == '\\' && !escaped);
                }
                out
            };
            let mut out = BTreeMap::new();
            let file: Raw = serde_json::from_str(text).unwrap();
            for (key, raw) in &file {
                match key.as_str() {
                    "data" => {
                        for node in serde_json::from_str::<Vec<Raw>>(raw.get()).unwrap() {
                            let path = plain(node["path"]);
                            for (key, raw) in &node {
                                match key.as_str() {
                                    "children" | "inherits" | "attributes" => out.extend(serde_json::from_str::<Raw>(raw.get()).unwrap().iter().map(|(name, raw)| (format!("{path}/{key}/{name}"), plain(raw)))),
                                    _ => drop(out.insert(format!("{path}/{key}"), plain(raw))),
                                }
                            }
                        }
                    }
                    "header" | "schemas" => out.extend(serde_json::from_str::<Raw>(raw.get()).unwrap().iter().map(|(name, raw)| (format!("{key}/{name}"), plain(raw)))),
                    "imports" => out.extend(serde_json::from_str::<Vec<&RawValue>>(raw.get()).unwrap().iter().map(|raw| (format!("imports/{}", plain(raw)), String::new()))),
                    _ => drop(out.insert(key.clone(), plain(raw))),
                }
            }
            out
        }
        let after = places(after);
        places(before).into_iter().filter(|(place, said)| !["header/timestamp", "header/author"].contains(&place.as_str()) && after.get(place) != Some(said)).map(|(place, said)| format!("{place}: {said}")).collect()
    }

    #[test]
    fn the_file_all_programs_check_their_saving_with_loses_nothing() {
        keeps_all_of(shared(), 0);
        keeps_all_of(shared_with_a_storey(), 1);
    }

    /// Opens `text`, one of the two above with `levels` levels in it, and saves it in every way.
    fn keeps_all_of(text: String, levels: usize) {
        // (the check itself sees what is lost)
        assert_eq!(lost(&text, &text), Vec::<String>::new());
        for (was, now) in [("9007199254740993123", "9007199254740993000"), ("[1, 2.0, 3]", "[1, 2.0]"), ("\"type\": \"wall\"", ""), (", \"integrity\": \"x\"", ""), ("a field of the file", "a field")] {
            assert!(text.contains(was) && !lost(&text, &text.replacen(was, now, 1)).is_empty(), "{was}");
        }
        let opened = open(&text);
        assert_eq!(opened.document.levels().len(), levels);
        assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text, "without a change");
        // a level, a plan with a dimension and a sheet
        let mut document = opened.document.clone();
        document.add_level("First floor", 3.0).unwrap();
        let plan = document.add_plan(&document.levels()[0].path.clone()).unwrap();
        assert!(document.add_dimension(&plan, [0.0, 0.0], [4.0, 0.0]));
        let sheet = document.add_sheet("Plans");
        document.place_plan(&sheet, &plan);
        let saved = opened.merged(&opened.model, &document, Some(&text)).unwrap();
        assert_eq!(lost(&text, &saved.file), Vec::<String>::new());
        assert!(saved.file.contains("First floor") && saved.file.contains("o3v::sheet"));
        // and once more, from what was saved
        let again = open(&saved.file);
        assert_eq!((again.document.levels().len(), again.document.plans().len(), again.document.sheets().len()), (levels + 1, 1, 1));
        let mut document = again.document.clone();
        assert!(document.add_note(&plan, [1.0, 1.0], "Text"));
        let second = again.merged(&again.model, &document, Some(&saved.file)).unwrap().file;
        assert_eq!(lost(&text, &second), Vec::<String>::new());
        // someone else saved in the meantime: what they said stays, and so does what we did
        let meanwhile = text.replacen("goedgekeurd", "afgekeurd", 1).replacen("\"acme\": {", "\"acme2\": 5, \"acme\": {", 1);
        assert_eq!(lost(&meanwhile, &text).len(), 2);
        let both = opened.merged(&opened.model, &again.document, Some(&meanwhile)).unwrap().file;
        assert_eq!(lost(&meanwhile, &both), Vec::<String>::new());
        assert!(both.contains("First floor"));
    }

    #[test]
    fn a_file_without_any_shape_opens_and_loses_nothing() {
        // elements without a shape, what the suite knows nothing of, and a file with no node
        let head = r#"{ "header": { "id": "other/list.ifcx", "ifcxVersion": "ifcx_alpha", "author": "someone", "timestamp": "2026-01-01" },
  "imports": [], "schemas": {}, "other::top": [1.0, 2.00],
  "data": ["#;
        let full = format!(r#"{head}
    {{ "path": "w", "attributes": {{ "bsi::ifc::class": {{ "code": "IfcWall" }}, "bsi::ifc::prop::Name": "Wall", "other::cost": 12.50 }} }},
    {{ "path": "task", "children": {{ "of": "w" }}, "attributes": {{ "other::work": {{ "days": 3 }}, "z": null }} }}
  ] }}"#);
        for text in [full, format!("{head}] }}")] {
            let opened = open(&text);
            assert!(opened.model.layers.is_empty() && opened.document.levels().is_empty());
            assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text, "without a change");
            assert_eq!(opened.merged(&opened.model, &opened.document, None).unwrap().file, text, "nor under another name");
            let mut document = opened.document.clone();
            document.add_level("First floor", 3.0).unwrap();
            let saved = opened.merged(&opened.model, &document, Some(&text)).unwrap().file;
            assert_eq!(lost(&text, &saved), Vec::<String>::new());
            assert_eq!(open(&saved).document.levels().len(), 1, "{saved}");
        }
    }

    #[test]
    fn a_node_said_twice_and_what_a_newer_version_wrote_stay_as_they_are() {
        // the same path in two nodes, a null, fields beside the attributes, a node by its type only
        let more = r#"{ "path": "task", "inherits": { "kind": "work-type" }, "other::note": [1, 2.0, null], "attributes": { "other::work": { "days": 3, "of": "w" }, "z": null } },
    { "path": "w", "attributes": { "other::later": { "parts": [{ "a": 0.1234567890123456789012345 }, {}] } } },
    { "path": "work-type", "attributes": {} }"#;
        let text = FOREIGN.replace(r#"{ "path": "task", "attributes": { "other::work": { "days": 3, "of": "w" } } }"#, more);
        assert_ne!(text, FOREIGN);
        let opened = open(&text);
        assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text);
        let mut document = opened.document.clone();
        document.add_level("First floor", 3.0).unwrap();
        let saved = opened.merged(&opened.model, &document, Some(&text)).unwrap().file;
        assert!(saved.contains("First floor"));
        for line in more.split(",\n").map(str::trim) {
            assert!(saved.contains(line), "{line} in {saved}");
        }
    }

    #[test]
    fn a_shape_that_changed_takes_the_place_of_the_one_in_the_file() {
        let opened = open(FOREIGN);
        let mut model = (*opened.model).clone();
        for k in 0..model.layers.len() {
            for p in model.layers[k].positions.chunks_exact_mut(3) {
                p[1] += 1.0;
            }
        }
        let saved = opened.merged(&model, &opened.document, Some(FOREIGN)).unwrap().file;
        assert!(!saved.contains("mesh:"), "{saved}");
        let again = open(&saved);
        assert_eq!(again.model.triangle_count(), opened.model.triangle_count(), "each once");
        let y = |m: &Model| m.layers.iter().flat_map(|l| l.positions.chunks_exact(3)).map(|p| p[1]).fold(f32::INFINITY, f32::min);
        assert_eq!(y(&again.model), 1.0);
        assert!(saved.contains("12345678901234567890.10") && saved.contains("other::work"));
        // under a building the file turned, it is refused
        let turned = FOREIGN.replace("\"other::kind\": \"barn\"", "\"usd::xformop\": { \"transform\": [[0,1,0,0],[-1,0,0,0],[0,0,1,0],[0,0,0,1]] }");
        let opened = open(&turned);
        let mut model = (*opened.model).clone();
        model.layers.iter_mut().for_each(|l| l.positions[0] += 1.0);
        assert!(matches!(opened.merged(&model, &opened.document, Some(&turned)), Err(Refused::Placed(_))));
    }

    /// The foreign file in national coordinates.
    fn far() -> String {
        FOREIGN.replace("[[0,0,0],[4.00,0,0],[4,0,3]]", "[[155000.125,463000.5,0],[155004.125,463000.5,0],[155004.125,463000.5,3]]").replace("[[5,0,0],[5,1,0],[5,0,3]]", "[[155005.125,463000.5,0],[155005.125,463001.5,0],[155005.125,463000.5,3]]")
    }

    /// Where the points of the elements of this class lie in the world.
    fn world(model: &Model, layer: &str) -> Vec<[f64; 3]> {
        let origin = model.origins[0].anchor.unwrap_or_default();
        let layer = model.layers.iter().find(|l| l.name == layer).unwrap();
        layer.positions.chunks_exact(3).map(|p| (origin + glam::DVec3::new(p[0].into(), p[1].into(), p[2].into())).to_array()).collect()
    }

    #[test]
    fn what_changes_in_a_file_in_national_coordinates_lies_where_it_should() {
        let text = far();
        let opened = open(&text);
        assert_eq!(opened.model.origins[0].anchor.map(|a| a.y), Some(463_001.0));
        assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text, "to the byte without a change");
        let mut model = (*opened.model).clone();
        let k = model.layers.iter().position(|l| l.name == "IfcColumn").unwrap();
        model.layers[k].positions.chunks_exact_mut(3).for_each(|p| p[1] += 1.0);
        let saved = opened.merged(&model, &opened.document, Some(&text)).unwrap().file;
        assert!(saved.contains("[155004.125,463000.5,3]"), "the wall is as it was: {saved}");
        assert!(saved.contains(ANCHOR), "it says what the suite drew it about");
        let again = open(&saved);
        assert_eq!(again.model.origins[0].anchor, opened.model.origins[0].anchor);
        let mut post = world(&opened.model, "IfcColumn");
        post.iter_mut().for_each(|p| p[1] += 1.0);
        assert_eq!(world(&again.model, "IfcColumn"), post);
        assert_eq!(world(&again.model, "IfcWall"), world(&opened.model, "IfcWall"));
        // a program that knows nothing of that point finds the post there too
        let place = &nodes(&saved)["c"]["attributes"];
        let at = |k: usize| place[PLACE]["transform"][3][k].as_f64().unwrap() + place[MESH]["points"][0][k].as_f64().unwrap();
        assert_eq!([at(0), at(1)], [155_005.125, 463_001.5]);
        // and saved once more it is that file
        assert_eq!(again.merged(&again.model, &again.document, Some(&saved)).unwrap().file, saved);
    }

    #[test]
    fn the_curves_of_others_go_along_and_change_with_their_element() {
        let text = FOREIGN.replace(r#""children": { "Wall": "w", "Post": "c" }"#, r#""children": { "Wall": "w", "Post": "c", "Line": "l", "Route": "r" }"#).replace(
            r#"    { "path": "task""#,
            r#"    { "path": "l", "attributes": { "bsi::ifc::class": { "code": "IfcAnnotation" }, "bsi::ifc::prop::Name": "Line 1", "other::pen": 0.50, "usd::usdgeom::basiscurves": { "points": [[0,0,0],[1.50,0,0],[1.5,2,0]] } } },
    { "path": "r", "children": { "Body": "r-body" }, "attributes": { "bsi::ifc::class": { "code": "IfcPipeSegment" }, "bsi::ifc::prop::Name": "Route 1" } },
    { "path": "r-body", "attributes": { "usd::usdgeom::basiscurves": { "points": [[0,5,0],[3,5,0]] } } },
    { "path": "task""#,
        );
        let opened = open(&text);
        assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text);
        // written as a new file
        let lines = |model: &Model| {
            let mut all: Vec<_> = model.layers.iter().filter(|l| !l.lines.is_empty()).map(|l| (l.name.clone(), l.lines.iter().map(|k| l.positions[3 * *k as usize..][..3].to_vec()).collect::<Vec<_>>())).collect();
            all.sort_by(|a, b| a.0.cmp(&b.0));
            all
        };
        let new = String::from_utf8(crate::export::to_bytes(&opened.model, &opened.document, "new.ifcx").unwrap()).unwrap();
        assert_eq!(lines(&opened.model).len(), 2);
        assert_eq!(lines(&open(&new).model), lines(&opened.model));
        // and moved in the file it is in
        let mut model = (*opened.model).clone();
        for k in 0..model.layers.len() {
            if !model.layers[k].lines.is_empty() {
                model.layers[k].positions.chunks_exact_mut(3).for_each(|p| p[2] += 1.0);
            }
        }
        let saved = opened.merged(&model, &opened.document, Some(&text)).unwrap().file;
        assert!(saved.contains("\"other::pen\": 0.50"), "{saved}");
        assert_eq!(lines(&open(&saved).model), lines(&model), "each once, where it is now");
    }

    #[test]
    fn what_a_file_has_beside_its_elements_stays_when_it_is_saved_again() {
        let text = String::from_utf8(crate::export::to_bytes(&super::super::ifcx_beside::tests::full(), &Document::default(), "own.ifcx").unwrap()).unwrap();
        let opened = open(&text);
        assert_eq!(opened.merged(&opened.model, &opened.document, Some(&text)).unwrap().file, text);
        let mut document = opened.document.clone();
        document.add_level("First floor", 3.0).unwrap();
        let saved = opened.merged(&opened.model, &document, Some(&text)).unwrap().file;
        let beside = |text: &str| nodes(text).into_values().find(|n| n["attributes"].get(super::super::ifcx_beside::SCHEDULES).is_some()).expect("the node");
        assert_eq!(beside(&saved), beside(&text));
        assert!(saved.contains("First floor"));
    }

    #[test]
    fn what_someone_else_saved_meanwhile_stays_and_a_clash_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("house.ifcx");
        std::fs::write(&path, FOREIGN).unwrap();
        let mut opened = open(FOREIGN);
        opened.path = path.clone();
        // another program writes a price in the meantime
        std::fs::write(&path, FOREIGN.replace("\"days\": 3", "\"days\": 5")).unwrap();
        let mut document = opened.document.clone();
        document.add_level("First floor", 3.0).unwrap();
        let next = save(Some(&opened), opened.model.clone(), document.clone(), &path, true).unwrap().unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"days\": 5") && saved.contains("First floor"));
        // saved once more after another change: theirs is still theirs
        document.add_level("Second floor", 6.0).unwrap();
        let next = save(Some(&next), opened.model.clone(), document.clone(), &path, true).unwrap().unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"days\": 5") && saved.contains("First floor") && saved.contains("Second floor"));
        // the same level renamed here and there: nothing is written, and it is said where
        let theirs = saved.replace("Second floor", "Attic");
        std::fs::write(&path, &theirs).unwrap();
        let level = document.levels().iter().find(|l| l.name == "Second floor").unwrap().path.clone();
        document.set_level(&level, "Roof", 6.0).unwrap();
        let refused = save(Some(&next), opened.model.clone(), document.clone(), &path, true).err().unwrap();
        assert!(matches!(&refused, Refused::Clash(at) if at.len() == 1 && at[0].contains("Name")), "{refused:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        // under another name it can always be saved
        let copy = dir.path().join("copy.ifcx");
        assert!(save(Some(&next), opened.model.clone(), document, &copy, true).unwrap().is_some());
        let copy = std::fs::read_to_string(&copy).unwrap();
        assert!(copy.contains("Roof") && copy.contains("other::work"));
    }
}
