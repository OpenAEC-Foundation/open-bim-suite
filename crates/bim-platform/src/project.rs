//! A project: a folder with its models and documents, and beside it the project file that says
//! what the platform knows of it.

use crate::http::{extension, Refused};
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What the viewer opens as a model or a point cloud.
pub const MODELS: [&str; 9] = ["ifc", "ifcx", "ifczip", "rvt", "skp", "e57", "las", "laz", "ply"];
/// The largest model the page can take in.
const LARGEST_MODEL: u64 = 1_500_000_000;
pub const PROJECT_FILE: &str = ".project.ifcx";
/// The release of the shared IFCX schema a project file is written by, as its import; the same as
/// the rest of the suite's (`bim_library::schema`).
pub const SCHEMA: &str = "https://github.com/OpenAEC-Foundation/ifcx-schema/releases/download/v2026.52.1/openaec.ifcx";
/// The attribute of the project's node, and the name it had before (as `web/platform/src/schema.js`
/// has them): both are read, and a project file made here has the first.
const PROJECT: &str = "o3v::project";
const PROJECT_BEFORE: &str = "openaec::project";
const PLATFORM: &str = "openaec::platform";
const ACTOR: &str = "openaec::actor";
const REPORT: &str = "openaec::report";
const NAME: &str = "bsi::ifc::prop::Name";
/// A name with one of these is no address the page can follow.
const NO_ADDRESS: [char; 3] = ['#', '?', '%'];
/// The statuses a file can have; project files may still hold the Dutch names.
pub const STATUSES: [&str; 4] = ["Draft", "For review", "Final", "Superseded"];

/// The attributes of the project's node; none for a file that is no project file.
pub fn attributes(file: &Value) -> Option<&Value> {
    file["data"].as_array()?.iter().map(|n| &n["attributes"]).find(|a| mark(a).is_some())
}

fn attributes_mut(file: &mut Value) -> Option<&mut Value> {
    file.get_mut("data")?.as_array_mut()?.iter_mut().find(|n| mark(&n["attributes"]).is_some()).map(|n| &mut n["attributes"])
}

/// The name under which a node holds the project; none when what it holds is not laid out as one.
fn mark(attributes: &Value) -> Option<&'static str> {
    let platform = &attributes[PLATFORM];
    [PROJECT, PROJECT_BEFORE].into_iter().find(|name| attributes[*name].is_object() && (platform.is_null() || platform.is_object()))
}

fn list<'a>(of: &'a Value, name: &str) -> &'a [Value] {
    of[name].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    of[name].as_str().unwrap_or_default()
}

/// The models of a project as the platform describes them, or as the suite linked them.
fn models(attributes: &Value) -> &[Value] {
    let described = &attributes[PLATFORM]["models"];
    if described.is_array() { list(&attributes[PLATFORM], "models") } else { mark(attributes).map(|m| list(&attributes[m], "models")).unwrap_or_default() }
}

fn reports(file: &Value) -> impl Iterator<Item = &Value> {
    list(file, "data").iter().map(|n| &n["attributes"]).filter(|a| a[REPORT].is_object())
}

fn status_of(model: &Value) -> Value {
    // (the newest version stands first)
    list(model, "versions").first().map_or(Value::Null, |v| v["status"].clone())
}

/// The models, the documents and the reports a project names, each with its status.
pub fn files(file: &Value) -> Vec<Value> {
    let Some(of) = attributes(file) else { return Vec::new() };
    let line = |kind: &str, path: &str, label: &str, status: Value| json!({ "path": path, "label": if label.is_empty() { path.rsplit('/').next().unwrap_or(path) } else { label }, "kind": kind, "status": status });
    let models = models(of).iter().map(|m| {
        let path = list(m, "versions").first().map_or("", |v| text(v, "path"));
        line("model", if path.is_empty() { text(m, "path") } else { path }, text(m, "name"), status_of(m))
    });
    let documents = list(&of[PLATFORM], "documents").iter().map(|d| line("document", text(d, "path"), text(d, "label"), d["status"].clone()));
    let reports = reports(file).map(|a| line("report", text(&a[REPORT], "path"), text(a, NAME), a[REPORT]["status"].clone()));
    models.chain(documents).chain(reports).collect()
}

/// The entries of a list in an attribute, to change; nothing is made where there is none.
fn inside<'a>(attributes: &'a mut Value, of: &str, list: &str) -> impl Iterator<Item = &'a mut Value> {
    attributes.get_mut(of).and_then(|p| p.get_mut(list)).and_then(Value::as_array_mut).into_iter().flatten()
}

/// Gives a model (a version of it, by its path), a document (or a revision of it) or a report a
/// status, and says what that changed.
pub fn set_status(file: &mut Value, path: &str, status: &str) -> Result<Vec<String>, Refused> {
    if !STATUSES.contains(&status) {
        return Err(Refused::new(422, format!("the status is one of: {}", STATUSES.join(", "))));
    }
    let mut before: Option<String> = None;
    let mut set = |at: &mut Value| {
        let was = at["status"].as_str().unwrap_or("none").to_string();
        at["status"] = json!(status);
        before = before.take().or(Some(was));
    };
    if let Some(attributes) = attributes_mut(file) {
        // (described first: a project the suite made only links its models)
        let linked: Vec<Value> = models(attributes).iter().map(|m| json!({ "path": m["path"] })).collect();
        if attributes[PLATFORM]["models"].is_null() && linked.iter().any(|m| m["path"] == *path) {
            attributes[PLATFORM]["models"] = json!(linked);
        }
        for model in inside(attributes, PLATFORM, "models") {
            let whole = model["path"] == *path;
            if whole && list(model, "versions").is_empty() {
                model["versions"] = json!([{ "version": "A", "date": "", "status": "Draft", "path": path, "note": "" }]);
            }
            // (the newest version of this path, else the newest there is)
            let place = list(model, "versions").iter().position(|v| v["path"] == *path).or(whole.then_some(0));
            if let Some(version) = place.and_then(|k| model.get_mut("versions")?.get_mut(k)).filter(|v| v.is_object()) {
                set(version);
            }
        }
        for document in inside(attributes, PLATFORM, "documents") {
            let revision = list(document, "revisions").iter().position(|r| r["path"] == *path);
            if document["path"] == *path {
                set(document);
            } else if let Some(revision) = revision.and_then(|k| document.get_mut("revisions")?.get_mut(k)) {
                set(revision);
            }
        }
    }
    for node in file.get_mut("data").and_then(Value::as_array_mut).into_iter().flatten() {
        if node["attributes"][REPORT]["path"] == *path {
            set(&mut node["attributes"][REPORT]);
        }
    }
    let before = before.ok_or(Refused::new(409, "the project has no such file"))?;
    Ok(vec![format!("{path}: {before} -> {status}")])
}

/// What a project file says that only an admin changes: what the project is, whose it is, its
/// extensions and which models are kept in Git.
fn admins_part(file: &Value) -> Value {
    let Some(of) = attributes(file) else { return Value::Null };
    let platform = &of[PLATFORM];
    let plain = |v: &Value| if v.as_str() == Some("") || v.as_array().is_some_and(Vec::is_empty) { Value::Null } else { v.clone() };
    let fields = ["number", "name", "client", "location", "description", "extensions"].map(|f| plain(&platform[f]));
    let actors: Vec<Value> = list(file, "data").iter().filter(|n| !n["attributes"][ACTOR].is_null()).cloned().collect();
    json!({ "fields": fields, "actors": actors, "git": platform["git"]["enabled"] == true })
}

/// Whether a save changes what only an admin changes.
pub fn admins_only(before: &Value, after: &Value) -> bool {
    let kept = |file: &Value| -> Vec<(String, bool)> { attributes(file).map(|a| models(a).iter().map(|m| (text(m, "path").to_string(), m["git"]["enabled"] == true)).collect()).unwrap_or_default() };
    let known = kept(before);
    // (a model that is new or gone says nothing of who switched it)
    let git = kept(after).iter().any(|(path, on)| if let Some((_, was)) = known.iter().find(|(p, _)| p == path) { was != on } else { *on });
    git || admins_part(before) != admins_part(after)
}

/// The most changes said of one save.
const MOST_SAID: usize = 40;

/// What a project file says that it did not say before, for the list of what changed.
pub fn differences(before: &Value, after: &Value) -> Vec<String> {
    let mut said = Vec::new();
    let (old, new) = (files(before), files(after));
    let is = |a: &Value, b: &Value| a["path"] == b["path"] && a["kind"] == b["kind"];
    for f in &new {
        let what = format!("{} {}", text(f, "kind"), text(f, "label"));
        match old.iter().find(|o| is(o, f)) {
            None => said.push(format!("{what}: added")),
            Some(o) if o["status"] != f["status"] => said.push(format!("{what}: {} -> {}", o["status"].as_str().unwrap_or("none"), f["status"].as_str().unwrap_or("none"))),
            Some(_) => {}
        }
    }
    said.extend(old.iter().filter(|o| !new.iter().any(|f| is(o, f))).map(|o| format!("{} {}: removed", text(o, "kind"), text(o, "label"))));
    // the other things the platform keeps, by name
    let empty = Value::Null;
    let (a, b) = (attributes(before).map_or(&empty, |a| &a[PLATFORM]), attributes(after).map_or(&empty, |a| &a[PLATFORM]));
    let mut names: Vec<&String> = [a, b].into_iter().filter_map(Value::as_object).flat_map(|o| o.keys()).collect();
    names.sort();
    names.dedup();
    said.extend(names.into_iter().filter(|n| !["models", "documents", "folder", "version"].contains(&n.as_str()) && a[n.as_str()] != b[n.as_str()]).map(|n| format!("{n}: changed")));
    // and the nodes beside the project's own
    let nodes = |file: &Value| -> std::collections::BTreeMap<String, Value> { list(file, "data").iter().filter(|n| mark(&n["attributes"]).is_none()).map(|n| (text(n, "path").to_string(), n.clone())).collect() };
    let (a, b) = (nodes(before), nodes(after));
    let counts = [("added", b.keys().filter(|k| !a.contains_key(*k)).count()), ("removed", a.keys().filter(|k| !b.contains_key(*k)).count()), ("changed", b.iter().filter(|(k, v)| a.get(*k).is_some_and(|o| o != *v)).count())];
    said.extend(counts.into_iter().filter(|(_, n)| *n > 0).map(|(what, n)| format!("{n} entries: {what}")));
    if said.len() > MOST_SAID {
        let more = said.len() - MOST_SAID;
        said.truncate(MOST_SAID);
        said.push(format!("and {more} more"));
    }
    said
}

/// A project file that is to be written: made for a new folder, or with what came into it.
pub struct Found {
    pub project: Value,
    /// The names of the files that are new in it.
    pub names: Vec<String>,
}

/// The project files in `folder`, by name. A folder in it without one gets one, and files that
/// came into a folder since are added to its project: `write` puts such a file in its place. A
/// project that cannot be read or written does not hide the others.
pub fn projects_in(folder: &Path, write: impl Fn(&str, Found) -> io::Result<()>) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with('.') || name.contains(NO_ADDRESS) {
            continue;
        }
        if name.ends_with(PROJECT_FILE) && entry.path().is_file() {
            names.push(name);
        } else if entry.path().is_dir() && crate::store::real(folder, &entry.path()).is_some() {
            let file = folder.join(format!("{name}{PROJECT_FILE}"));
            let found = if file.exists() { with_new_files(&file, &entry.path(), &name) } else { project_of(&entry.path(), &name) };
            match found.and_then(|f| f.map(|f| write(&name, f)).transpose()) {
                Ok(Some(())) => names.push(format!("{name}{PROJECT_FILE}")),
                Ok(None) => {}
                Err(e) => eprintln!("the project {name} was not brought up to date: {e}"),
            }
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

/// What the folder of a project holds, as the project file names it.
#[derive(Default)]
struct Held {
    linked: Vec<Value>,
    models: Vec<Value>,
    documents: Vec<Value>,
    /// The names of these files: what is not among them came later.
    names: Vec<String>,
}

fn held(folder: &Path, title: &str, wanted: impl Fn(&str) -> bool) -> io::Result<Held> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    let mut held = Held::default();
    for file in files {
        let (Some(name), Some(label)) = (file.file_name().and_then(|n| n.to_str()), file.file_stem().and_then(|n| n.to_str())) else { continue };
        if name.contains(NO_ADDRESS) || name.starts_with('.') || !wanted(name) {
            continue;
        }
        // (a file that went away since the folder was read)
        let Ok(about) = file.metadata() else { continue };
        let (path, ext) = (format!("{title}/{name}"), extension(&file));
        if MODELS.contains(&ext.as_str()) && about.len() <= LARGEST_MODEL {
            held.linked.push(json!({ "path": path, "visible": true, "discipline": format!("{} · {:.1} MB", ext.to_uppercase(), about.len() as f64 / 1e6) }));
            held.models.push(json!({ "path": path, "name": label, "versions": [{ "version": "A", "date": about.modified().map(day).unwrap_or_default(), "status": "Draft", "path": path, "note": name }] }));
        } else if ["pdf", "bcfzip"].contains(&ext.as_str()) {
            held.documents.push(json!({ "label": format!("{label} ({ext})"), "path": path }));
        } else {
            continue;
        }
        held.names.push(name.to_string());
    }
    Ok(held)
}

/// The project file of a folder of models and documents, or none when it holds neither.
fn project_of(folder: &Path, title: &str) -> io::Result<Option<Found>> {
    let held = held(folder, title, |_| true)?;
    if held.names.is_empty() {
        return Ok(None);
    }
    let digits = title.len() - title.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = title.split_at(digits);
    let name = if rest.trim().is_empty() { title } else { rest.trim() };
    let project = json!({
        "header": { "id": "", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "Open BIM Platform", "timestamp": format!("{}T00:00:00.000Z", day(SystemTime::now())) },
        "imports": [{ "uri": SCHEMA }],
        "schemas": {},
        "data": [{ "path": uuid::Uuid::new_v4().to_string(), "attributes": {
            (PROJECT): { "version": 1, "models": held.linked },
            (PLATFORM): { "version": 1, "number": number, "name": name, "models": held.models, "documents": held.documents, "folder": held.names },
        } }],
    });
    Ok(Some(Found { project, names: held.names }))
}

/// The project in `file` with what was put in its folder since, or none when nothing was. A
/// project file made elsewhere does not say what its folder held, and stays as it is; so does one
/// that cannot be read. What someone took out of the project does not come back.
fn with_new_files(file: &Path, folder: &Path, title: &str) -> io::Result<Option<Found>> {
    let bytes = fs::read(file)?;
    let text = String::from_utf8_lossy(&bytes);
    let Ok(mut project) = serde_json::from_slice::<Value>(&bytes) else { return Ok(None) };
    let Some(attributes) = attributes_mut(&mut project) else { return Ok(None) };
    let Some(known) = attributes[PLATFORM]["folder"].as_array().map(|f| f.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()) else { return Ok(None) };
    let mut new = held(folder, title, |name| !known.iter().any(|k| k == name))?;
    if new.names.is_empty() {
        return Ok(None);
    }
    // (a file the page put there itself, such as a report, is in the project already)
    let named = |v: &Value| text.contains(&v["path"].to_string());
    new.linked.retain(|v| !named(v));
    new.models.retain(|v| !named(v));
    new.documents.retain(|v| !named(v));
    let names = new.names.clone();
    let project_mark = mark(attributes).unwrap_or(PROJECT);
    let mut add = |of: &str, list: &str, more: Vec<Value>| {
        let list = &mut attributes[of][list];
        if !list.is_array() {
            *list = json!([]);
        }
        list.as_array_mut().into_iter().for_each(|l| l.extend(more.iter().cloned()));
    };
    add(project_mark, "models", new.linked);
    add(PLATFORM, "models", new.models);
    add(PLATFORM, "documents", new.documents);
    add(PLATFORM, "folder", new.names.into_iter().map(Value::String).collect());
    Ok(Some(Found { project, names }))
}

/// The date of a moment, `2026-12-23` (UTC).
pub fn day(at: SystemTime) -> String {
    let days = at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 86_400) as i64);
    // the civil calendar in years that begin on 1 March, so the leap day comes last
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}
