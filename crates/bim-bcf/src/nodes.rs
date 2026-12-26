//! Issues as nodes of an IFCX file: a node for every topic under one that holds them all, and one
//! for every viewpoint under its topic. They stand in a file of their own, or in the file of the
//! model they are about; every other node of that file keeps its own text.
//!
//! An element is named by its IFC GlobalId, as BCF does, and by its node where the file has it.

use crate::issues::{ClippingPlane, Comment, Issues, Lens, Topic, ViewCamera, Viewpoint};
use crate::references::References;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

/// The attribute of the node that holds the issues; the name of each of the three starts with
/// [`ISSUE`].
pub const ISSUES: &str = "openaec::issues";
/// The attribute of an issue's node.
pub const ISSUE: &str = "openaec::issue";
/// The attribute of the node of one of its viewpoints.
pub const VIEWPOINT: &str = "openaec::issueViewpoint";

const NAME: &str = "bsi::ifc::prop::Name";
const DESCRIPTION: &str = "bsi::ifc::prop::Description";

#[derive(Deserialize)]
struct File<'a> {
    #[serde(borrow)]
    data: &'a RawValue,
}

/// A node read for its attributes only.
#[derive(Deserialize)]
struct Node {
    #[serde(default)]
    path: String,
    #[serde(default)]
    attributes: Map<String, Value>,
}

impl Node {
    fn of_issues(&self) -> bool {
        [ISSUES, ISSUE, VIEWPOINT].iter().any(|key| self.attributes.contains_key(*key))
    }
}

/// Whether `bytes` are an IFCX file and no BCF archive.
pub fn is_ifcx(bytes: &[u8]) -> bool {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes).iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{')
}

/// The nodes of an IFCX text, each as it stands there, and where their list lies in it.
fn nodes_of(text: &str) -> Result<(Vec<&RawValue>, std::ops::Range<usize>), String> {
    let file: File = serde_json::from_str(text).map_err(|e| format!("not an IFCX file: {e}"))?;
    let list = file.data.get();
    let start = list.as_ptr() as usize - text.as_ptr() as usize;
    let nodes = serde_json::from_str(list).map_err(|e| format!("not an IFCX file: {e}"))?;
    Ok((nodes, start..start + list.len()))
}

/// The nodes of a text that `mark` stands in, read.
fn marked<'a>(nodes: &'a [&'a RawValue], mark: &'a str) -> impl Iterator<Item = (usize, Node)> + 'a {
    nodes.iter().enumerate().filter(move |(_, n)| n.get().contains(mark)).filter_map(|(k, n)| Some((k, serde_json::from_str(n.get()).ok()?)))
}

/// Leaves out what says nothing: an empty text or list.
fn said(value: Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(fields.into_iter().filter(|(_, v)| !(v.is_null() || v.as_str() == Some("") || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Map::is_empty))).collect()),
        other => other,
    }
}

fn elements(guids: &[String], node_of: &HashMap<String, String>) -> Value {
    guids.iter().map(|guid| said(json!({ "globalId": guid, "node": node_of.get(guid) }))).collect()
}

fn viewpoint_value(view: &Viewpoint, node_of: &HashMap<String, String>) -> Value {
    let camera = view.camera.map(|c| {
        let mut value = json!({ "position": c.position, "direction": c.direction, "up": c.up });
        match c.lens {
            Lens::Perspective { field_of_view } => value["fieldOfView"] = json!(field_of_view),
            Lens::Orthogonal { view_to_world_scale } => value["viewToWorldScale"] = json!(view_to_world_scale),
        }
        value
    });
    let mut value = said(json!({
        "guid": view.guid,
        "camera": camera,
        "selection": elements(&view.selection, node_of),
        "exceptions": elements(&view.exceptions, node_of),
        "coloring": view.coloring.iter().map(|(color, guids)| json!({ "color": color, "elements": elements(guids, node_of) })).collect::<Vec<_>>(),
        "clippingPlanes": view.clipping_planes.iter().map(|p| json!({ "location": p.location, "direction": p.direction })).collect::<Vec<_>>(),
        "lines": view.lines.iter().map(|(from, to)| json!({ "from": from, "to": to })).collect::<Vec<_>>(),
        "notes": view.notes.iter().map(|(at, text)| json!({ "at": at, "text": text })).collect::<Vec<_>>(),
        "marks": view.marks.iter().map(|(kind, points)| json!({ "kind": kind, "points": points })).collect::<Vec<_>>(),
        "snapshot": view.snapshot.as_ref().map(|(name, bytes)| json!({ "name": name, "data": STANDARD.encode(bytes) })),
    }));
    for (key, on) in [("defaultVisibility", view.default_visibility), ("spacesVisible", view.spaces_visible), ("spaceBoundariesVisible", view.space_boundaries_visible), ("openingsVisible", view.openings_visible)] {
        value[key] = on.into();
    }
    value
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn point(value: &Value) -> Option<[f64; 3]> {
    <[f64; 3]>::deserialize(value).ok()
}

fn guids(value: &Value, key: &str) -> Vec<String> {
    list(value, key).iter().map(|e| text(e, "globalId")).filter(|g| !g.is_empty()).collect()
}

fn file_of(value: &Value) -> Option<(String, Vec<u8>)> {
    Some((text(value, "name"), STANDARD.decode(value.get("data")?.as_str()?).ok()?))
}

fn viewpoint_of(value: &Value) -> Viewpoint {
    let flag = |key: &str, or: bool| value.get(key).and_then(Value::as_bool).unwrap_or(or);
    let camera = value.get("camera").and_then(|c| {
        let lens = match (c.get("fieldOfView").and_then(Value::as_f64), c.get("viewToWorldScale").and_then(Value::as_f64)) {
            (_, Some(view_to_world_scale)) => Lens::Orthogonal { view_to_world_scale },
            (seen, None) => Lens::Perspective { field_of_view: seen.unwrap_or(60.0) },
        };
        Some(ViewCamera { position: point(c.get("position")?)?, direction: point(c.get("direction")?)?, up: point(c.get("up")?)?, lens })
    });
    Viewpoint {
        guid: text(value, "guid"),
        camera,
        selection: guids(value, "selection"),
        default_visibility: flag("defaultVisibility", true),
        exceptions: guids(value, "exceptions"),
        spaces_visible: flag("spacesVisible", false),
        space_boundaries_visible: flag("spaceBoundariesVisible", false),
        openings_visible: flag("openingsVisible", false),
        coloring: list(value, "coloring").iter().map(|c| (text(c, "color"), guids(c, "elements"))).collect(),
        clipping_planes: list(value, "clippingPlanes").iter().filter_map(|p| Some(ClippingPlane { location: point(p.get("location")?)?, direction: point(p.get("direction")?)? })).collect(),
        lines: list(value, "lines").iter().filter_map(|n| Some((point(n.get("from")?)?, point(n.get("to")?)?))).collect(),
        notes: list(value, "notes").iter().filter_map(|n| Some((point(n.get("at")?)?, text(n, "text")))).collect(),
        marks: list(value, "marks").iter().map(|m| (text(m, "kind"), list(m, "points").iter().filter_map(point).collect())).collect(),
        snapshot: value.get("snapshot").and_then(file_of),
        ..Viewpoint::default()
    }
}

fn topic_value(topic: &Topic) -> Value {
    said(json!({
        "guid": topic.guid,
        "type": topic.kind,
        "status": topic.status,
        "priority": topic.priority,
        "labels": topic.labels,
        "creationDate": topic.creation_date,
        "creationAuthor": topic.creation_author,
        "modifiedDate": topic.modified_date,
        "modifiedAuthor": topic.modified_author,
        "dueDate": topic.due_date,
        "assignedTo": topic.assigned_to,
        "stage": topic.stage,
        "index": topic.index,
        "comments": topic.comments.iter().map(|c| said(json!({
            "guid": c.guid, "date": c.date, "author": c.author, "text": c.text, "viewpoint": c.viewpoint,
            "modifiedDate": c.modified_date, "modifiedAuthor": c.modified_author,
        }))).collect::<Vec<_>>(),
        "references": (!topic.references.is_empty()).then_some(&topic.references),
        "attachments": topic.attachments().iter().map(|(name, bytes)| json!({ "name": name, "data": STANDARD.encode(bytes) })).collect::<Vec<_>>(),
    }))
}

fn topic_of(attributes: &Map<String, Value>) -> Option<Topic> {
    let value = attributes.get(ISSUE)?;
    let named = |key: &str| attributes.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let mut topic = Topic {
        guid: text(value, "guid"),
        title: named(NAME),
        kind: text(value, "type"),
        status: text(value, "status"),
        priority: text(value, "priority"),
        labels: list(value, "labels").iter().filter_map(Value::as_str).map(str::to_string).collect(),
        description: named(DESCRIPTION),
        creation_date: text(value, "creationDate"),
        creation_author: text(value, "creationAuthor"),
        modified_date: text(value, "modifiedDate"),
        modified_author: text(value, "modifiedAuthor"),
        due_date: text(value, "dueDate"),
        assigned_to: text(value, "assignedTo"),
        stage: text(value, "stage"),
        index: value.get("index").and_then(Value::as_i64),
        comments: list(value, "comments")
            .iter()
            .map(|c| Comment {
                guid: text(c, "guid"),
                date: text(c, "date"),
                author: text(c, "author"),
                text: text(c, "text"),
                viewpoint: Some(text(c, "viewpoint")).filter(|v| !v.is_empty()),
                modified_date: text(c, "modifiedDate"),
                modified_author: text(c, "modifiedAuthor"),
            })
            .collect(),
        references: value.get("references").and_then(|r| References::deserialize(r).ok()).unwrap_or_default(),
        ..Topic::default()
    };
    topic.set_attachments(list(value, "attachments").iter().filter_map(file_of).collect::<BTreeMap<_, _>>());
    Some(topic).filter(|t| !t.guid.is_empty())
}

/// The path of a node of the issues, the same each time they are written.
fn path(of: &str) -> String {
    uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, format!("openaec/issues/{of}").as_bytes()).to_string()
}

impl Issues {
    /// The issues as nodes: the one that holds them first. `node_of` gives the node of an element
    /// by its GlobalId.
    pub fn nodes(&self, node_of: &HashMap<String, String>) -> Vec<Value> {
        let mut out = Vec::new();
        let mut held = Map::new();
        for topic in &self.topics {
            let of = path(&topic.guid);
            held.insert(topic.guid.clone(), of.clone().into());
            let mut views = Map::new();
            let mut under = Vec::new();
            for (k, view) in topic.viewpoints.iter().enumerate() {
                let at = path(&format!("{}/{k}", topic.guid));
                views.insert(format!("viewpoint {}", k + 1), at.clone().into());
                under.push(json!({ "path": at, "attributes": { VIEWPOINT: viewpoint_value(view, node_of) } }));
            }
            let mut node = json!({ "path": of, "attributes": { NAME: topic.title, ISSUE: topic_value(topic) } });
            if !topic.description.is_empty() {
                node["attributes"][DESCRIPTION] = topic.description.clone().into();
            }
            if !views.is_empty() {
                node["children"] = views.into();
            }
            out.push(node);
            out.append(&mut under);
        }
        let project = self.project.as_ref().map(|(id, name)| said(json!({ "id": id, "name": name })));
        let mut top = json!({ "path": path(""), "attributes": { ISSUES: said(json!({ "bcfVersion": self.version, "project": project })) } });
        if !held.is_empty() {
            top["children"] = held.into();
        }
        out.insert(0, top);
        out
    }

    /// The issues as the text of an IFCX file that names the schemas `imports`. With `into`, the
    /// text of a file that is there: its issues give way to these, and all else in it stays.
    pub fn write_ifcx(&self, into: Option<&str>, imports: &[Value]) -> Result<String, String> {
        let Some(there) = into else {
            let one = |value: &Value| serde_json::to_string_pretty(value).map_err(|e| e.to_string());
            let header = json!({ "id": "", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "Open BIM Suite", "timestamp": crate::issues::now() });
            return Ok(format!("{{\n\"header\": {},\n\"imports\": {},\n\"schemas\": {{}},\n\"data\": {}\n}}\n", one(&header)?, one(&imports.into())?, one(&self.nodes(&HashMap::new()).into())?));
        };
        let there = there.trim_start_matches('\u{feff}');
        let (nodes, at) = nodes_of(there)?;
        let node_of: HashMap<String, String> = marked(&nodes, "GlobalId")
            .filter_map(|(_, node)| {
                let guid = node.attributes.iter().find(|(key, _)| key.ends_with("GlobalId"))?.1.as_str()?.to_string();
                Some((guid, node.path))
            })
            .collect();
        let old: std::collections::HashSet<usize> = marked(&nodes, ISSUE).filter(|(_, node)| node.of_issues()).map(|(k, _)| k).collect();
        let mut kept: Vec<String> = nodes.iter().enumerate().filter(|(k, _)| !old.contains(k)).map(|(_, n)| n.get().to_string()).collect();
        for node in self.nodes(&node_of) {
            kept.push(serde_json::to_string(&node).map_err(|e| e.to_string())?);
        }
        Ok(format!("{}[\n{}\n]{}", &there[..at.start], kept.join(",\n"), &there[at.end..]))
    }

    /// The issues an IFCX text holds, in the order they were written; none is no error.
    pub fn read_ifcx(source: &str) -> Result<Issues, String> {
        let source = source.trim_start_matches('\u{feff}');
        let (nodes, _) = nodes_of(source)?;
        let mut issues = Issues::new();
        let mut last = None;
        for (_, node) in marked(&nodes, ISSUE) {
            if let Some(top) = node.attributes.get(ISSUES) {
                issues.version = Some(text(top, "bcfVersion")).filter(|v| !v.is_empty()).unwrap_or_else(|| "2.1".into());
                issues.project = top.get("project").map(|p| (text(p, "id"), text(p, "name")));
            }
            if let Some(topic) = topic_of(&node.attributes) {
                last = Some(issues.topics.len());
                issues.topics.push(topic);
            }
            // a viewpoint stands after the issue it is of
            if let (Some(view), Some(topic)) = (node.attributes.get(VIEWPOINT), last.and_then(|k| issues.topics.get_mut(k))) {
                topic.viewpoints.push(viewpoint_of(view));
            }
        }
        Ok(issues)
    }

    /// The issues of a file: a BCF archive or an IFCX file.
    pub fn read_any(bytes: &[u8]) -> Result<Issues, String> {
        if !is_ifcx(bytes) {
            return Issues::read(bytes);
        }
        let issues = Issues::read_ifcx(std::str::from_utf8(bytes).map_err(|e| e.to_string())?)?;
        if issues.topics.is_empty() {
            return Err("this IFCX file holds no issues".into());
        }
        Ok(issues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Issues {
        let mut issues = Issues::new();
        issues.project = Some(("p-1".into(), "House".into()));
        let mut topic = Topic::new("Wall through beam", "an");
        topic.priority = "High".into();
        topic.labels = vec!["Structure".into()];
        topic.description = "The wall & the beam overlap".into();
        topic.index = Some(3);
        let mut view = Viewpoint::new();
        view.camera = Some(ViewCamera { position: [1.0, -8.5, 3.25], direction: [0.0, 1.0, -0.2], up: [0.0, 0.2, 1.0], lens: Lens::Perspective { field_of_view: 55.0 } });
        view.selection = vec!["G1".into(), "G2".into()];
        view.default_visibility = false;
        view.exceptions = view.selection.clone();
        view.coloring = vec![("FFFF0000".into(), vec!["G1".into()])];
        view.clipping_planes = vec![ClippingPlane { location: [0.0, 0.0, 2.5], direction: [0.0, 0.0, 1.0] }];
        view.lines = vec![([0.0; 3], [1.0, 0.0, 0.0])];
        view.notes = vec![([1.0, 2.0, 3.0], "Here".into())];
        view.marks = vec![("arrow".into(), vec![[0.0; 3], [1.0; 3]])];
        view.snapshot = Some(("snapshot.png".into(), vec![0x89, b'P', b'N', b'G']));
        let at = view.guid.clone();
        topic.viewpoints.push(view);
        let mut above = Viewpoint::new();
        above.camera = Some(ViewCamera { position: [0.0, 0.0, 30.0], direction: [0.0, 0.0, -1.0], up: [0.0, 1.0, 0.0], lens: Lens::Orthogonal { view_to_world_scale: 12.0 } });
        topic.viewpoints.push(above);
        topic.comment("Move the wall 100 mm", "bo", Some(at));
        topic.set_attachments([("note.txt".to_string(), b"see the drawing".to_vec())].into());
        topic.references.links = vec!["https://example.org/1".into()];
        topic.references.documents = vec![crate::references::Document { guid: "d-1".into(), reference: "../notes.pdf".into(), ..Default::default() }];
        issues.topics = vec![topic, Topic::new("Door too narrow", "bo")];
        issues
    }

    #[test]
    fn issues_in_an_ifcx_file_of_their_own_read_back_the_same() {
        let issues = sample();
        let text = issues.write_ifcx(None, &[json!({ "uri": "https://example.org/schema.ifcx" })]).unwrap();
        assert!(is_ifcx(text.as_bytes()) && !is_ifcx(&issues.write().unwrap()));
        let whole: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(whole["imports"][0]["uri"], "https://example.org/schema.ifcx");
        assert_eq!(Issues::read_any(text.as_bytes()).unwrap(), issues);
        assert_eq!(Issues::read_any(&issues.write().unwrap()).unwrap().topics.len(), 2, "an archive too");
    }

    #[test]
    fn issues_lie_in_the_file_of_their_model_and_the_rest_of_it_keeps_its_text() {
        let wall = r#"{ "path": "wall-1",   "attributes": {"bsi::ifc::prop::GlobalId": "G1", "x::length": 1.50} }"#;
        let model = format!("{{\"header\": {{\"author\": \"another\"}},\n \"data\": [{wall}], \"own\": 2.0}}");
        let issues = sample();
        let text = issues.write_ifcx(Some(&model), &[]).unwrap();
        assert!(text.starts_with("{\"header\": {\"author\": \"another\"},\n \"data\": [") && text.ends_with(", \"own\": 2.0}"), "{text}");
        assert!(text.contains(wall), "{text}");
        assert_eq!(Issues::read_ifcx(&text).unwrap(), issues);
        // an element is named by its node where the file has it
        let whole: Value = serde_json::from_str(&text).unwrap();
        let view = whole["data"].as_array().unwrap().iter().find_map(|n| n["attributes"].get(VIEWPOINT)).unwrap();
        assert_eq!(view["selection"], json!([{ "globalId": "G1", "node": "wall-1" }, { "globalId": "G2" }]));
        // written again, the issues that were there give way
        let fewer = issues.only(|t| t.title.starts_with("Door"));
        let again = fewer.write_ifcx(Some(&text), &[]).unwrap();
        assert_eq!(Issues::read_ifcx(&again).unwrap(), fewer);
        assert_eq!(serde_json::from_str::<Value>(&again).unwrap()["data"].as_array().unwrap().len(), 3, "the wall, the holder and one issue");
        // a file without issues says so, and what is no IFCX is not written into
        assert!(Issues::read_any(model.as_bytes()).is_err());
        assert!(issues.write_ifcx(Some("{\"a\": 1}"), &[]).is_err());
    }
}
