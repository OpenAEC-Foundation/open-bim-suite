//! The issues of a BCF archive as values: topics with their comments and viewpoints, read from
//! BCF 2.0, 2.1 and 3.0 and written as BCF 2.1 or, when asked, as BCF 3.0.
//!
//! A topic that is not changed is written back as it was read, byte for byte (in the version it
//! was read from); a changed or new one is written from its values. Files of the archive that
//! belong to no topic (the project file, extensions, documents) are kept as they are.

use crate::references::References;
use crate::{escape, safe_path, xml};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use roxmltree::Node;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

/// The largest archive read, packed and unpacked, and the most files in it: room for thousands
/// of issues with a picture each, and an end to one that unpacks without end.
const MAX_COMPRESSED: usize = 512 << 20;
const MAX_EXPANDED: usize = 1 << 30;
const MAX_ENTRIES: usize = 100_000;

/// The files something was read from, with the version of BCF they are of; none once it is
/// changed. Two things that say the same are the same, whatever they were read from.
#[derive(Debug, Clone, Default)]
pub struct Source<T>(Option<Arc<(String, T)>>);

impl<T> PartialEq for Source<T> {
    fn eq(&self, _: &Source<T>) -> bool {
        true
    }
}

impl<T> Source<T> {
    fn of(version: &str, files: T) -> Source<T> {
        Source(Some(Arc::new((version.to_string(), files))))
    }

    /// The files, when they are of this version.
    fn as_version(&self, version: &str) -> Option<&T> {
        self.0.as_deref().filter(|(of, _)| of == version).map(|(_, files)| files)
    }
}

/// The moment a date of BCF names, to tell which comes first: files say it in the time of one
/// place or another, with parts of a second or without. One without a time zone counts as UTC;
/// what is no date comes before all others.
pub fn moment(date: &str) -> Option<DateTime<Utc>> {
    let date = date.trim();
    let plain = |format: &str| NaiveDateTime::parse_from_str(date, format).ok();
    DateTime::parse_from_rfc3339(date)
        .map(|d| d.with_timezone(&Utc))
        .ok()
        .or_else(|| plain("%Y-%m-%dT%H:%M:%S%.f").or_else(|| plain("%Y-%m-%dT%H:%M")).or_else(|| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0)).map(|d| d.and_utc()))
}

/// The issues of a project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Issues {
    /// The version the archive was read as (`2.0`, `2.1`, `3.0`); written as 2.1.
    pub version: String,
    /// The project's id and name, when the archive names one.
    pub project: Option<(String, String)>,
    pub topics: Vec<Topic>,
    /// What of the archive could not be read; the topics beside it are here.
    pub unread: Vec<Unread>,
    /// The files that belong to no topic, by their path in the archive; those of a topic that
    /// could not be read among them, so that writing the archive again does not lose it.
    other: BTreeMap<String, Vec<u8>>,
}

/// A part of an archive that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unread {
    /// The topic by its folder, or the one file of the archive that is damaged by its path.
    pub path: String,
    /// The title of the topic, where its markup still says it.
    pub title: String,
    pub why: String,
}

impl Unread {
    /// A damaged file of the archive.
    fn file(path: &str, why: impl std::fmt::Display) -> Unread {
        Unread { path: path.to_string(), title: String::new(), why: why.to_string() }
    }

    /// A topic whose files do not say what they should.
    fn topic(folder: &str, markup: Option<&Vec<u8>>, why: String) -> Unread {
        // (markup that breaks off half way mostly has its title before that)
        let markup = markup.map(|b| String::from_utf8_lossy(b)).unwrap_or_default();
        let title = markup.split_once("<Title>").and_then(|(_, after)| after.split_once("</Title>")).map(|(title, _)| title.trim().to_string());
        Unread { path: folder.to_string(), title: title.unwrap_or_default(), why }
    }
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.title.as_str() {
            "" => write!(f, "{}: {}", self.path, self.why),
            title => write!(f, "{title} ({}): {}", self.path, self.why),
        }
    }
}

/// An issue: what is asked, by whom, of whom, and how it stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topic {
    pub guid: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub priority: String,
    pub labels: Vec<String>,
    pub description: String,
    pub creation_date: String,
    pub creation_author: String,
    pub modified_date: String,
    pub modified_author: String,
    pub due_date: String,
    pub assigned_to: String,
    pub stage: String,
    pub index: Option<i64>,
    pub comments: Vec<Comment>,
    pub viewpoints: Vec<Viewpoint>,
    /// The models, documents and topics it refers to.
    pub references: References,
    /// The files of its folder as they were read.
    pub(crate) original: Source<BTreeMap<String, Vec<u8>>>,
    /// The files of its folder that are no markup, viewpoint or snapshot (attachments).
    pub(crate) attachments: BTreeMap<String, Vec<u8>>,
}

/// A remark on a topic.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comment {
    pub guid: String,
    pub date: String,
    pub author: String,
    pub text: String,
    /// The viewpoint it was made at.
    pub viewpoint: Option<String>,
    pub modified_date: String,
    pub modified_author: String,
}

/// How a camera looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lens {
    /// The angle it sees over its height (degrees).
    Perspective { field_of_view: f64 },
    /// The height it sees (model units).
    Orthogonal { view_to_world_scale: f64 },
}

/// Where a viewpoint looks from (the model's coordinates, Z up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewCamera {
    pub position: [f64; 3],
    pub direction: [f64; 3],
    pub up: [f64; 3],
    pub lens: Lens,
}

/// A plane that cuts the model: what lies on the side its direction points to is left out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClippingPlane {
    pub location: [f64; 3],
    pub direction: [f64; 3],
}

/// A view of the model that goes with a topic: the camera, what is selected, shown and coloured,
/// where the model is cut, and a picture of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Viewpoint {
    pub guid: String,
    pub camera: Option<ViewCamera>,
    /// The IFC GlobalIds of the selected elements.
    pub selection: Vec<String>,
    /// Whether elements show unless they are an exception.
    pub default_visibility: bool,
    /// The elements that show when the others do not, or do not when the others do.
    pub exceptions: Vec<String>,
    pub spaces_visible: bool,
    pub space_boundaries_visible: bool,
    pub openings_visible: bool,
    /// Colours (`AARRGGBB` or `RRGGBB`, hexadecimal) with the elements that have them.
    pub coloring: Vec<(String, Vec<String>)>,
    pub clipping_planes: Vec<ClippingPlane>,
    /// Lines drawn in the view, from and to (the model's coordinates): dimensions, as BCF's
    /// `Lines`.
    pub lines: Vec<([f64; 3], [f64; 3])>,
    /// Remarks standing at a point of the model: where, and the text. BCF has no place for
    /// them; they go in a file of their own beside the viewpoint (`*.notes.xml`), which other
    /// tools leave alone.
    pub notes: Vec<([f64; 3], String)>,
    /// Marks drawn in the model: what each is (`arrow`, `line`, `cloud`) and the points it runs
    /// through. Kept with the remarks.
    pub marks: Vec<(String, Vec<[f64; 3]>)>,
    /// The picture: its file name in the topic's folder and its bytes (PNG or JPEG).
    pub snapshot: Option<(String, Vec<u8>)>,
    /// Its file as it was read: written again as long as the view is what the file says, for
    /// what else it says (pictures standing in the model, what tool each element comes from).
    pub source: Source<Vec<u8>>,
}

/// A new identifier, as BCF writes them.
pub fn new_guid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The identifier of a topic made of a check: the same for the same `key` (what was checked and
/// what failed), on every computer and after the issues were written and read again. So the
/// topic two people make of one finding is one topic when their issues come together. A topic a
/// person writes has a random one ([`new_guid`]).
pub fn check_guid(key: &[u8]) -> String {
    const CHECKS: uuid::Uuid = uuid::Uuid::from_u128(0x9a45da85_d8e1_4708_b3c5_123fced17463);
    uuid::Uuid::new_v5(&CHECKS, key).to_string()
}

/// This moment, as BCF writes its dates.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl Topic {
    /// A new, open topic by `author`.
    pub fn new(title: &str, author: &str) -> Topic {
        Topic { guid: new_guid(), title: title.to_string(), kind: "Issue".into(), status: "Open".into(), creation_date: now(), creation_author: author.to_string(), ..Topic::default() }
    }

    /// Its files that are no markup, viewpoint or picture, by their names.
    pub fn attachments(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.attachments
    }

    pub fn set_attachments(&mut self, files: BTreeMap<String, Vec<u8>>) {
        self.attachments = files;
    }

    /// Has the topic written from its values as they are now, not as it was read: for a copy
    /// that goes elsewhere.
    pub fn written_anew(&mut self) {
        self.original = Source::default();
    }

    /// Marks it changed by `author`: it is written from its values from now on.
    pub fn touch(&mut self, author: &str) {
        self.written_anew();
        self.modified_date = now();
        self.modified_author = author.to_string();
    }

    /// A new comment by `author`, at one of its viewpoints or at none.
    pub fn comment(&mut self, text: &str, author: &str, viewpoint: Option<String>) {
        self.comments.push(Comment { guid: new_guid(), date: now(), author: author.to_string(), text: text.to_string(), viewpoint, ..Comment::default() });
        self.touch(author);
    }

    /// Every element one of its viewpoints selects, each once, in order.
    pub fn elements(&self) -> Vec<&str> {
        let mut seen = std::collections::BTreeSet::new();
        self.viewpoints.iter().flat_map(|v| &v.selection).map(String::as_str).filter(|g| seen.insert(*g)).collect()
    }
}

impl Viewpoint {
    /// A new viewpoint that shows everything.
    pub fn new() -> Viewpoint {
        Viewpoint { guid: new_guid(), default_visibility: true, openings_visible: false, ..Viewpoint::default() }
    }
}

fn text(node: Node<'_, '_>, name: &str) -> String {
    node.children().find(|n| n.has_tag_name(name)).and_then(|n| n.text()).unwrap_or("").trim().to_owned()
}

fn attribute(node: Node<'_, '_>, name: &str) -> String {
    node.attribute(name).unwrap_or("").trim().to_owned()
}

fn flag(node: Node<'_, '_>, name: &str, or: bool) -> bool {
    match node.attribute(name).map(|v| v.trim().to_ascii_lowercase()) {
        Some(v) if v == "true" || v == "1" => true,
        Some(v) if v == "false" || v == "0" => false,
        _ => or,
    }
}

fn vector(node: Node<'_, '_>, name: &str) -> Option<[f64; 3]> {
    let parent = node.children().find(|n| n.has_tag_name(name))?;
    let mut out = [0.0; 3];
    for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
        out[k] = text(parent, axis).parse::<f64>().ok().filter(|v| v.is_finite())?;
    }
    Some(out)
}

fn guids(node: Node<'_, '_>) -> Vec<String> {
    node.descendants().filter(|n| n.has_tag_name("Component")).map(|n| attribute(n, "IfcGuid")).filter(|g| !g.is_empty()).collect()
}

/// A viewpoint file as a viewpoint, without its picture.
fn read_viewpoint(bytes: &[u8], guid: &str) -> Result<Viewpoint, String> {
    let doc = xml(bytes)?;
    let root = doc.root_element();
    let mut view = Viewpoint { guid: Some(attribute(root, "Guid")).filter(|g| !g.is_empty()).unwrap_or_else(|| guid.to_string()), default_visibility: true, ..Viewpoint::default() };
    if let Some(components) = root.children().find(|n| n.has_tag_name("Components")) {
        let child = |name: &str| components.children().find(|n| n.has_tag_name(name));
        match (child("Selection"), child("Visibility")) {
            (None, None) => {
                // BCF 2.0: every component says for itself whether it is selected and shown
                let all: Vec<Node> = components.children().filter(|n| n.has_tag_name("Component")).collect();
                view.selection = all.iter().filter(|n| flag(**n, "Selected", false)).map(|n| attribute(*n, "IfcGuid")).filter(|g| !g.is_empty()).collect();
                let shown: Vec<String> = all.iter().filter(|n| flag(**n, "Visible", true)).map(|n| attribute(*n, "IfcGuid")).filter(|g| !g.is_empty()).collect();
                let hidden: Vec<String> = all.iter().filter(|n| !flag(**n, "Visible", true)).map(|n| attribute(*n, "IfcGuid")).filter(|g| !g.is_empty()).collect();
                // only hidden ones named: the rest shows; else what is named is what shows
                if !hidden.is_empty() || shown.is_empty() {
                    view.exceptions = hidden;
                } else if view.selection.len() < shown.len() {
                    view.default_visibility = false;
                    view.exceptions = shown;
                }
                for n in all.iter().filter(|n| n.attribute("Color").is_some()) {
                    let (color, guid) = (attribute(*n, "Color"), attribute(*n, "IfcGuid"));
                    match view.coloring.iter_mut().find(|(c, _)| *c == color) {
                        Some((_, list)) => list.push(guid),
                        None => view.coloring.push((color, vec![guid])),
                    }
                }
            }
            (selection, visibility) => {
                view.selection = selection.map(guids).unwrap_or_default();
                if let Some(v) = visibility {
                    view.default_visibility = flag(v, "DefaultVisibility", true);
                    view.exceptions = v.children().find(|n| n.has_tag_name("Exceptions")).map(guids).unwrap_or_default();
                }
            }
        }
        // the hints: under the components (2.1) or under their visibility (3.0)
        if let Some(hints) = components.descendants().find(|n| n.has_tag_name("ViewSetupHints")) {
            view.spaces_visible = flag(hints, "SpacesVisible", false);
            view.space_boundaries_visible = flag(hints, "SpaceBoundariesVisible", false);
            view.openings_visible = flag(hints, "OpeningsVisible", false);
        }
        if let Some(coloring) = child("Coloring") {
            for color in coloring.children().filter(|n| n.has_tag_name("Color")) {
                view.coloring.push((attribute(color, "Color"), guids(color)));
            }
        }
    }
    let camera = |name: &str| root.children().find(|n| n.has_tag_name(name));
    let (perspective, orthogonal) = (camera("PerspectiveCamera"), camera("OrthogonalCamera"));
    if let Some(node) = perspective.or(orthogonal) {
        let number = |name: &str| text(node, name).parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0);
        let lens = if perspective.is_some() { Lens::Perspective { field_of_view: number("FieldOfView").unwrap_or(60.0) } } else { Lens::Orthogonal { view_to_world_scale: number("ViewToWorldScale").unwrap_or(10.0) } };
        if let (Some(position), Some(direction), Some(up)) = (vector(node, "CameraViewPoint"), vector(node, "CameraDirection"), vector(node, "CameraUpVector")) {
            if direction.iter().any(|v| v.abs() > 1e-12) {
                view.camera = Some(ViewCamera { position, direction, up, lens });
            }
        }
    }
    for line in root.descendants().filter(|n| n.has_tag_name("Line")) {
        if let (Some(from), Some(to)) = (vector(line, "StartPoint"), vector(line, "EndPoint")) {
            view.lines.push((from, to));
        }
    }
    for plane in root.descendants().filter(|n| n.has_tag_name("ClippingPlane")) {
        if let (Some(location), Some(direction)) = (vector(plane, "Location"), vector(plane, "Direction")) {
            view.clipping_planes.push(ClippingPlane { location, direction });
        }
    }
    Ok(view)
}

/// A topic's folder as a topic, without the files it was read from.
fn read_topic(folder: &str, files: &BTreeMap<String, Vec<u8>>, version: &str) -> Result<Topic, String> {
    let markup = files.get("markup.bcf").ok_or_else(|| format!("{folder}: no markup"))?;
    let doc = xml(markup)?;
    let node = doc.descendants().find(|n| n.has_tag_name("Topic")).ok_or_else(|| format!("{folder}: no topic"))?;
    let mut topic = Topic {
        guid: Some(attribute(node, "Guid")).filter(|g| !g.is_empty()).unwrap_or_else(|| folder.to_string()),
        title: text(node, "Title"),
        kind: attribute(node, "TopicType"),
        status: attribute(node, "TopicStatus"),
        priority: text(node, "Priority"),
        labels: node.descendants().filter(|n| n.has_tag_name("Labels") || n.has_tag_name("Label")).filter(|n| n.children().all(|c| !c.is_element())).filter_map(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
        description: text(node, "Description"),
        creation_date: text(node, "CreationDate"),
        creation_author: text(node, "CreationAuthor"),
        modified_date: text(node, "ModifiedDate"),
        modified_author: text(node, "ModifiedAuthor"),
        due_date: text(node, "DueDate"),
        assigned_to: text(node, "AssignedTo"),
        stage: text(node, "Stage"),
        index: text(node, "Index").parse().ok(),
        references: References::read(doc.root_element(), node),
        ..Topic::default()
    };
    // comments and viewpoints: beside the topic (2.x) or inside it (3.0)
    for c in doc.descendants().filter(|n| n.has_tag_name("Comment") && n.attribute("Guid").is_some()) {
        topic.comments.push(Comment {
            guid: attribute(c, "Guid"),
            date: text(c, "Date"),
            author: text(c, "Author"),
            text: text(c, "Comment"),
            viewpoint: c.children().find(|n| n.has_tag_name("Viewpoint")).map(|v| attribute(v, "Guid")).filter(|g| !g.is_empty()),
            modified_date: text(c, "ModifiedDate"),
            modified_author: text(c, "ModifiedAuthor"),
        });
    }
    let mut used: Vec<String> = vec!["markup.bcf".into()];
    let listed: Vec<Node> = doc.descendants().filter(|n| (n.has_tag_name("Viewpoints") || n.has_tag_name("ViewPoint")) && n.attribute("Guid").is_some()).collect();
    for v in &listed {
        let (file, picture) = (text(*v, "Viewpoint"), text(*v, "Snapshot"));
        let guid = attribute(*v, "Guid");
        let mut view = match files.get(&file) {
            Some(bytes) => Viewpoint { source: Source::of(version, bytes.clone()), ..read_viewpoint(bytes, &guid)? },
            None => Viewpoint { guid: guid.clone(), default_visibility: true, ..Viewpoint::default() },
        };
        view.guid = guid;
        if let Some(bytes) = files.get(&picture) {
            view.snapshot = Some((picture.clone(), bytes.clone()));
        }
        if let Some(bytes) = files.get(&notes_file(&file)) {
            (view.notes, view.marks) = read_notes(bytes);
            used.push(notes_file(&file));
        }
        used.extend([file, picture]);
        topic.viewpoints.push(view);
    }
    // 2.0: one viewpoint and one picture under fixed names, not listed
    if listed.is_empty() {
        if let Some(bytes) = files.get("viewpoint.bcfv") {
            let mut view = read_viewpoint(bytes, &topic.guid)?;
            let picture = ["snapshot.png", "snapshot.jpg"].into_iter().find(|p| files.contains_key(*p));
            view.snapshot = picture.map(|p| (p.to_string(), files[p].clone()));
            used.extend(["viewpoint.bcfv".to_string(), picture.unwrap_or_default().to_string()]);
            topic.viewpoints.push(view);
        }
    }
    topic.attachments = files.iter().filter(|(name, _)| !used.contains(name)).map(|(n, b)| (n.clone(), b.clone())).collect();
    Ok(topic)
}

fn point(name: &str, v: [f64; 3]) -> String {
    format!("<{name}><X>{}</X><Y>{}</Y><Z>{}</Z></{name}>", v[0], v[1], v[2])
}

fn components(list: &[String]) -> String {
    list.iter().map(|g| format!("<Component IfcGuid=\"{}\"/>", escape(g))).collect()
}

/// The file of a viewpoint's remarks, beside the viewpoint's own file.
fn notes_file(viewpoint_file: &str) -> String {
    format!("{}.notes.xml", viewpoint_file.strip_suffix(".bcfv").unwrap_or(viewpoint_file))
}

fn write_notes(view: &Viewpoint) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Notes>");
    for (at, text) in &view.notes {
        out += &format!("<Note>{}<Text>{}</Text></Note>", point("Location", *at), escape(text));
    }
    for (kind, points) in &view.marks {
        out += &format!("<Mark Kind=\"{}\">{}</Mark>", escape(kind), points.iter().map(|p| point("Point", *p)).collect::<String>());
    }
    out + "</Notes>\n"
}

/// The remarks and the marks of a viewpoint's file of them.
#[allow(clippy::type_complexity)]
fn read_notes(bytes: &[u8]) -> (Vec<([f64; 3], String)>, Vec<(String, Vec<[f64; 3]>)>) {
    let Ok(doc) = xml(bytes) else { return (Vec::new(), Vec::new()) };
    let notes = doc.descendants().filter(|n| n.has_tag_name("Note")).filter_map(|n| Some((vector(n, "Location")?, text(n, "Text")))).collect();
    let xyz = |p: Node| {
        let mut out = [0.0; 3];
        for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
            out[k] = text(p, axis).parse::<f64>().ok().filter(|v| v.is_finite())?;
        }
        Some(out)
    };
    let marks = doc.descendants().filter(|n| n.has_tag_name("Mark")).map(|n| (attribute(n, "Kind"), n.children().filter(|c| c.has_tag_name("Point")).filter_map(xyz).collect())).collect();
    (notes, marks)
}

/// A viewpoint as its BCF 2.1 file, or (`three`) its BCF 3.0 file: there the hints are under
/// the visibility and a camera says how wide its picture is.
fn write_viewpoint(view: &Viewpoint, three: bool) -> String {
    // the file it was read from, as long as that says the same
    if let Some(bytes) = view.source.as_version(if three { "3.0" } else { "2.1" }) {
        let beside = Viewpoint { notes: view.notes.clone(), marks: view.marks.clone(), snapshot: view.snapshot.clone(), ..Viewpoint::default() };
        let same = |read: Viewpoint| Viewpoint { notes: beside.notes, marks: beside.marks, snapshot: beside.snapshot, ..read } == *view;
        if read_viewpoint(bytes, &view.guid).is_ok_and(same) {
            if let Ok(text) = std::str::from_utf8(bytes) {
                return text.to_string();
            }
        }
    }
    let mut out = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<VisualizationInfo Guid=\"{}\">", escape(&view.guid));
    let hints = format!("<ViewSetupHints SpacesVisible=\"{}\" SpaceBoundariesVisible=\"{}\" OpeningsVisible=\"{}\"/>", view.spaces_visible, view.space_boundaries_visible, view.openings_visible);
    out += "<Components>";
    if !three {
        out += &hints;
    }
    if !view.selection.is_empty() {
        out += &format!("<Selection>{}</Selection>", components(&view.selection));
    }
    out += &format!("<Visibility DefaultVisibility=\"{}\">", view.default_visibility);
    if three {
        out += &hints;
    }
    if !view.exceptions.is_empty() {
        out += &format!("<Exceptions>{}</Exceptions>", components(&view.exceptions));
    }
    out += "</Visibility>";
    if !view.coloring.is_empty() {
        out += "<Coloring>";
        for (color, list) in &view.coloring {
            out += &format!("<Color Color=\"{}\">{}</Color>", escape(color), components(list));
        }
        out += "</Coloring>";
    }
    out += "</Components>";
    if let Some(c) = &view.camera {
        let (name, lens) = match c.lens {
            Lens::Perspective { field_of_view } => ("PerspectiveCamera", format!("<FieldOfView>{field_of_view}</FieldOfView>")),
            Lens::Orthogonal { view_to_world_scale } => ("OrthogonalCamera", format!("<ViewToWorldScale>{view_to_world_scale}</ViewToWorldScale>")),
        };
        let aspect = if three { "<AspectRatio>1.5</AspectRatio>" } else { "" };
        out += &format!("<{name}>{}{}{}{lens}{aspect}</{name}>", point("CameraViewPoint", c.position), point("CameraDirection", c.direction), point("CameraUpVector", c.up));
    }
    // 3.0 has the lines after the planes
    let lines = |out: &mut String| {
        if !view.lines.is_empty() {
            *out += "<Lines>";
            for (from, to) in &view.lines {
                *out += &format!("<Line>{}{}</Line>", point("StartPoint", *from), point("EndPoint", *to));
            }
            *out += "</Lines>";
        }
    };
    if !three {
        lines(&mut out);
    }
    if !view.clipping_planes.is_empty() {
        out += "<ClippingPlanes>";
        for plane in &view.clipping_planes {
            out += &format!("<ClippingPlane>{}{}</ClippingPlane>", point("Location", plane.location), point("Direction", plane.direction));
        }
        out += "</ClippingPlanes>";
    }
    if three {
        lines(&mut out);
    }
    out + "</VisualizationInfo>\n"
}

/// The files of a topic's folder, written from its values: as BCF 2.1, or (`three`) as BCF 3.0,
/// where the labels, the comments and the viewpoints are lists inside the topic.
fn write_topic(topic: &Topic, three: bool) -> BTreeMap<String, Vec<u8>> {
    let mut files = topic.attachments.clone();
    let tag = |name: &str, value: &str| if value.is_empty() { String::new() } else { format!("<{name}>{}</{name}>", escape(value)) };
    let refers = &topic.references;
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Markup>");
    out += &refers.header(three);
    out += &format!("<Topic Guid=\"{}\"{} TopicType=\"{}\" TopicStatus=\"{}\">", escape(&topic.guid), refers.number(three), escape(&topic.kind), escape(&topic.status));
    // in the order of the schema
    out += &refers.before_title(three);
    out += &format!("<Title>{}</Title>", escape(&topic.title));
    out += &tag("Priority", &topic.priority);
    out += &topic.index.map(|i| format!("<Index>{i}</Index>")).unwrap_or_default();
    if three {
        if !topic.labels.is_empty() {
            out += &format!("<Labels>{}</Labels>", topic.labels.iter().map(|l| tag("Label", l)).collect::<String>());
        }
    } else {
        out += &topic.labels.iter().map(|l| tag("Labels", l)).collect::<String>();
    }
    out += &format!("<CreationDate>{}</CreationDate><CreationAuthor>{}</CreationAuthor>", escape(&topic.creation_date), escape(&topic.creation_author));
    out += &tag("ModifiedDate", &topic.modified_date);
    out += &tag("ModifiedAuthor", &topic.modified_author);
    out += &tag("DueDate", &topic.due_date);
    out += &tag("AssignedTo", &topic.assigned_to);
    out += &tag("Stage", &topic.stage);
    out += &tag("Description", &topic.description);
    out += &refers.after_description(three);
    if !three {
        out += "</Topic>";
    }
    if three && !topic.comments.is_empty() {
        out += "<Comments>";
    }
    for c in &topic.comments {
        out += &format!("<Comment Guid=\"{}\"><Date>{}</Date><Author>{}</Author><Comment>{}</Comment>", escape(&c.guid), escape(&c.date), escape(&c.author), escape(&c.text));
        if let Some(v) = &c.viewpoint {
            out += &format!("<Viewpoint Guid=\"{}\"/>", escape(v));
        }
        out += &tag("ModifiedDate", &c.modified_date);
        out += &tag("ModifiedAuthor", &c.modified_author);
        out += "</Comment>";
    }
    if three && !topic.comments.is_empty() {
        out += "</Comments>";
    }
    if three && !topic.viewpoints.is_empty() {
        out += "<Viewpoints>";
    }
    let listed = if three { "ViewPoint" } else { "Viewpoints" };
    for (k, view) in topic.viewpoints.iter().enumerate() {
        // the first under the names every reader knows
        let file = if k == 0 { "viewpoint.bcfv".to_string() } else { format!("{}.bcfv", view.guid) };
        out += &format!("<{listed} Guid=\"{}\"><Viewpoint>{}</Viewpoint>", escape(&view.guid), escape(&file));
        if let Some((name, bytes)) = &view.snapshot {
            let extension = if name.to_ascii_lowercase().ends_with(".jpg") || name.to_ascii_lowercase().ends_with(".jpeg") { "jpg" } else { "png" };
            let picture = if k == 0 { format!("snapshot.{extension}") } else { format!("{}.{extension}", view.guid) };
            out += &format!("<Snapshot>{}</Snapshot>", escape(&picture));
            files.insert(picture, bytes.clone());
        }
        out += &format!("</{listed}>");
        if !(view.notes.is_empty() && view.marks.is_empty()) {
            files.insert(notes_file(&file), write_notes(view).into_bytes());
        }
        files.insert(file, write_viewpoint(view, three).into_bytes());
    }
    if three {
        if !topic.viewpoints.is_empty() {
            out += "</Viewpoints>";
        }
        out += "</Topic>";
    }
    out += "</Markup>\n";
    files.insert("markup.bcf".into(), out.into_bytes());
    files
}

/// Whether a file of an archive says something of the archive itself: its version, its project,
/// the lists of what its topics may use. Each version of BCF has its own.
fn of_the_archive(name: &str) -> bool {
    name == "bcf.version" || name.ends_with(".bcfp") || matches!(name, "extensions.xml" | "extensions.xsd")
}

impl Topic {
    /// The files of its folder: as they were read when it was not changed and they are of the
    /// version asked for, else from its values.
    fn files(&self, three: bool) -> Cow<'_, BTreeMap<String, Vec<u8>>> {
        match self.original.as_version(if three { "3.0" } else { "2.1" }) {
            Some(files) => Cow::Borrowed(files),
            None => Cow::Owned(write_topic(self, three)),
        }
    }
}

/// What taking in the issues of another did to the issues here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Merged {
    /// Issues that were not here yet.
    pub added: usize,
    /// Issues here that the other changed later, or remarked on.
    pub updated: usize,
    /// Issues both have the same.
    pub unchanged: usize,
}

/// What differs between two states of the same project's issues, by issue id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Issues that were not there before.
    pub new: Vec<String>,
    /// Issues that changed (an edit, a remark, a new status) and are not closed by it.
    pub changed: Vec<String>,
    /// Issues that were open before and are closed now.
    pub closed: Vec<String>,
    /// Issues that were there before and are not any more.
    pub removed: Vec<String>,
}

impl Changes {
    /// Nothing differs.
    pub fn is_empty(&self) -> bool {
        self.new.is_empty() && self.changed.is_empty() && self.closed.is_empty() && self.removed.is_empty()
    }
}

impl Topic {
    /// The status is the final one of BCF's own list (`Closed`), or its Dutch word.
    pub fn is_closed(&self) -> bool {
        let s = self.status.trim();
        s.eq_ignore_ascii_case("closed") || s.eq_ignore_ascii_case("gesloten")
    }

    /// When the issue last changed: the latest of its own dates and those of its comments, as
    /// the file says it. Which of two comes first tells [`moment`].
    pub fn stamp(&self) -> &str {
        let dates = self.comments.iter().flat_map(|c| [&c.date, &c.modified_date]);
        [&self.creation_date, &self.modified_date].into_iter().chain(dates).map(String::as_str).max_by_key(|d| moment(d)).unwrap_or_default()
    }

    /// Whether it was changed later than `other`.
    pub fn newer_than(&self, other: &Topic) -> bool {
        moment(self.stamp()) > moment(other.stamp())
    }

    /// Takes in the comments of another state of the same issue that are not here, all in the
    /// order they were made. Answers how many.
    pub fn take_comments(&mut self, others: impl IntoIterator<Item = Comment>) -> usize {
        let before = self.comments.len();
        for comment in others {
            if !self.comments.iter().any(|c| c.guid == comment.guid) {
                self.comments.push(comment);
            }
        }
        let new = self.comments.len() - before;
        if new > 0 {
            // (as it was read it does not have them)
            self.written_anew();
            self.comments.sort_by_key(|c| moment(&c.date));
        }
        new
    }
}

impl Issues {
    /// No issues yet, to be written as BCF 2.1.
    pub fn new() -> Issues {
        Issues { version: "2.1".into(), ..Issues::default() }
    }

    /// Takes in the issues another sent, without losing what was done here: an issue that is new
    /// is added; of one both have, the one changed last stands, with the comments of both. The
    /// documents that are not here come along.
    pub fn merge(&mut self, theirs: Issues) -> Merged {
        let mut done = Merged::default();
        let broken = |name: &str| theirs.unread.iter().any(|u| name.split_once('/').is_some_and(|(folder, _)| folder == u.path));
        for (name, bytes) in theirs.other {
            if !of_the_archive(&name) && !broken(&name) {
                self.other.entry(name).or_insert(bytes);
            }
        }
        for topic in theirs.topics {
            match self.topics.iter_mut().find(|t| t.guid == topic.guid) {
                None => {
                    self.topics.push(topic);
                    done.added += 1;
                }
                Some(mine) => {
                    let newer = topic.newer_than(mine);
                    let other = if newer { std::mem::replace(mine, topic) } else { topic };
                    let remarks = mine.take_comments(other.comments);
                    if newer || remarks > 0 {
                        done.updated += 1;
                    } else {
                        done.unchanged += 1;
                    }
                }
            }
        }
        done
    }

    /// What is new, changed and closed here against an earlier state of the same issues, and
    /// what has left; each in the order of the issues here (the removed in the earlier order).
    pub fn changes_since(&self, earlier: &Issues) -> Changes {
        let mut out = Changes::default();
        for topic in &self.topics {
            match earlier.topics.iter().find(|t| t.guid == topic.guid) {
                None => out.new.push(topic.guid.clone()),
                Some(before) if topic != before => {
                    if topic.is_closed() && !before.is_closed() {
                        out.closed.push(topic.guid.clone());
                    } else {
                        out.changed.push(topic.guid.clone());
                    }
                }
                Some(_) => {}
            }
        }
        out.removed = earlier.topics.iter().filter(|t| !self.topics.iter().any(|n| n.guid == t.guid)).map(|t| t.guid.clone()).collect();
        out
    }

    /// The issues that pass `keep`, as an archive of their own to send: the project and version
    /// stay, the files that belong to no issue too, but not a topic that could not be read.
    pub fn only(&self, keep: impl Fn(&Topic) -> bool) -> Issues {
        let mut out = Issues { topics: self.topics.iter().filter(|t| keep(t)).cloned().collect(), ..self.clone() };
        for part in std::mem::take(&mut out.unread) {
            out.other.retain(|name, _| name.split_once('/').is_none_or(|(folder, _)| folder != part.path));
        }
        out
    }

    /// The files that belong to no topic; those of a topic that could not be read go when the
    /// same topic is here all the same (it was taken in from another archive).
    fn others(&self) -> impl Iterator<Item = (&String, &Vec<u8>)> {
        self.other.iter().filter(|(name, _)| {
            let folder = name.split_once('/').map(|(folder, _)| folder);
            !(self.unread.iter().any(|u| Some(u.path.as_str()) == folder) && self.topics.iter().any(|t| Some(t.guid.as_str()) == folder))
        })
    }

    /// Reads a `.bcfzip` / `.bcf` archive. A topic or a file in it that is damaged does not keep
    /// the others from being read: it is named in [`Issues::unread`]. Only an archive of which no
    /// topic can be read at all is refused.
    pub fn read(bytes: &[u8]) -> Result<Issues, String> {
        if bytes.len() > MAX_COMPRESSED {
            return Err("BCF archive is too large".into());
        }
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Invalid BCF archive: {e}"))?;
        if zip.len() > MAX_ENTRIES {
            return Err("BCF archive has too many entries".into());
        }
        let mut folders: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
        let mut other = BTreeMap::new();
        let mut unread = Vec::new();
        let mut total = 0usize;
        for k in 0..zip.len() {
            let name = zip.name_for_index(k).unwrap_or_default().replace('\\', "/");
            let mut entry = match zip.by_index(k) {
                Ok(entry) => entry,
                Err(e) => {
                    unread.push(Unread::file(&name, e));
                    continue;
                }
            };
            if entry.is_dir() {
                continue;
            }
            safe_path(&name)?;
            let mut data = Vec::new();
            let read = (&mut entry).take((MAX_EXPANDED - total) as u64 + 1).read_to_end(&mut data);
            total += data.len();
            if total > MAX_EXPANDED {
                return Err("BCF archive expands too far".into());
            }
            if let Err(e) = read {
                unread.push(Unread::file(&name, e));
                continue;
            }
            match name.split_once('/') {
                Some((folder, file)) if !file.contains('/') => {
                    folders.entry(folder.to_string()).or_default().insert(file.to_string(), data);
                }
                _ => {
                    other.insert(name, data);
                }
            }
        }
        let version = other
            .get("bcf.version")
            .and_then(|b| xml(b).ok().map(|d| attribute(d.root_element(), "VersionId")))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "2.1".into());
        let project = other.iter().find(|(name, _)| name.ends_with(".bcfp")).and_then(|(_, b)| {
            let doc = xml(b).ok()?;
            let node = doc.descendants().find(|n| n.has_tag_name("Project"))?;
            Some((attribute(node, "ProjectId"), text(node, "Name")))
        });
        let mut topics = Vec::new();
        for (folder, files) in folders {
            if files.contains_key("markup.bcf") {
                match read_topic(&folder, &files, &version) {
                    Ok(topic) => {
                        topics.push(Topic { original: Source::of(&version, files), ..topic });
                        continue;
                    }
                    Err(why) => unread.push(Unread::topic(&folder, files.get("markup.bcf"), why)),
                }
            }
            // a folder of documents, or a topic that does not read: kept as it is
            other.extend(files.into_iter().map(|(name, b)| (format!("{folder}/{name}"), b)));
        }
        if topics.is_empty() && !unread.is_empty() {
            return Err(unread.iter().map(Unread::to_string).collect::<Vec<_>>().join("; "));
        }
        // as their numbers say, else by when they were made
        topics.sort_by_key(|t| (t.index.is_none(), t.index, moment(&t.creation_date)));
        Ok(Issues { version, project, topics, unread, other })
    }

    /// Writes the archive as BCF 2.1; a topic read from 2.1 and not changed since goes back as
    /// it was.
    pub fn write(&self) -> Result<Vec<u8>, String> {
        self.write_as(false)
    }

    /// Writes the archive as BCF 3.0: its version, the project, the lists of what the topics
    /// use (their types, statuses, priorities, labels, people and stages) along with what the
    /// archive it was read from had in them, each topic, and the documents. A topic read from
    /// 3.0 and not changed since goes back as it was.
    fn write_three(&self) -> Result<Vec<u8>, String> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        put("bcf.version", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Version VersionId=\"3.0\"/>\n")?;
        let (id, name) = self.project.clone().unwrap_or_else(|| (new_guid(), String::new()));
        put("project.bcfp", format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ProjectInfo><Project ProjectId=\"{}\"><Name>{}</Name></Project></ProjectInfo>\n", escape(&id), escape(&name)).as_bytes())?;
        let known = self.other.get("extensions.xml").and_then(|b| xml(b).ok());
        let list = |outer: &str, inner: &str, values: Vec<&str>| {
            let mut values: Vec<&str> = values;
            if let Some(doc) = &known {
                values.extend(doc.descendants().filter(|n| n.has_tag_name(inner)).filter_map(|n| n.text()).map(str::trim));
            }
            values.retain(|v| !v.is_empty());
            values.sort_unstable();
            values.dedup();
            format!("<{outer}>{}</{outer}>", values.iter().map(|v| format!("<{inner}>{}</{inner}>", escape(v))).collect::<String>())
        };
        let t = &self.topics;
        let extensions = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Extensions>{}{}{}{}{}{}{}</Extensions>\n",
            list("TopicTypes", "TopicType", t.iter().map(|x| x.kind.as_str()).collect()),
            list("TopicStatuses", "TopicStatus", t.iter().map(|x| x.status.as_str()).collect()),
            list("Priorities", "Priority", t.iter().map(|x| x.priority.as_str()).collect()),
            list("TopicLabels", "TopicLabel", t.iter().flat_map(|x| x.labels.iter().map(String::as_str)).collect()),
            list("Users", "User", t.iter().flat_map(|x| [x.creation_author.as_str(), x.assigned_to.as_str(), x.modified_author.as_str()]).chain(t.iter().flat_map(|x| x.comments.iter().map(|c| c.author.as_str()))).collect()),
            list("SnippetTypes", "SnippetType", t.iter().flat_map(|x| x.references.snippet.iter().map(|s| s.kind.as_str())).collect()),
            list("Stages", "Stage", t.iter().map(|x| x.stage.as_str()).collect()),
        );
        put("extensions.xml", extensions.as_bytes())?;
        for (name, bytes) in self.others().filter(|(name, _)| !of_the_archive(name)) {
            put(name, bytes)?;
        }
        for topic in &self.topics {
            for (name, bytes) in topic.files(true).iter() {
                put(&format!("{}/{name}", topic.guid), bytes)?;
            }
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }

    /// Writes the archive as BCF 2.1 or (`three`) as BCF 3.0.
    pub fn write_as(&self, three: bool) -> Result<Vec<u8>, String> {
        if three {
            return self.write_three();
        }
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        put("bcf.version", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Version VersionId=\"2.1\"><DetailedVersion>2.1</DetailedVersion></Version>\n")?;
        let as_read = self.version == "2.1";
        for (name, bytes) in self.others().filter(|(name, _)| name.as_str() != "bcf.version") {
            // the project file of another version does not fit this one
            if as_read || !name.ends_with(".bcfp") {
                put(name, bytes)?;
            }
        }
        if let Some((id, name)) = self.project.as_ref().filter(|_| !self.other.keys().any(|n| n.ends_with(".bcfp")) || !as_read) {
            let project = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ProjectExtension><Project ProjectId=\"{}\"><Name>{}</Name></Project><ExtensionSchema/></ProjectExtension>\n", escape(id), escape(name));
            put("project.bcfp", project.as_bytes())?;
        }
        for topic in &self.topics {
            for (name, bytes) in topic.files(false).iter() {
                put(&format!("{}/{name}", topic.guid), bytes)?;
            }
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_gives_its_topic_the_same_identifier_every_time() {
        let guid = check_guid(b"house.ifc/fire rating/wall 12");
        assert_eq!(guid, check_guid(b"house.ifc/fire rating/wall 12"));
        assert_ne!(guid, check_guid(b"house.ifc/fire rating/wall 13"));
        // an identifier as BCF writes them, made of a name
        assert_eq!(uuid::Uuid::parse_str(&guid).map(|id| id.get_version_num()), Ok(5));
        assert_ne!(new_guid(), new_guid());
    }

    #[test]
    fn the_changes_since_an_earlier_state_are_new_changed_and_closed() {
        let mut earlier = Issues::new();
        let mut kept = Topic::new("Duct", "an");
        kept.modified_date = "2026-11-01T09:00:00Z".into();
        let mut edited = Topic::new("Door", "an");
        edited.modified_date = "2026-11-02T09:00:00Z".into();
        let mut finished = Topic::new("Sprinkler", "an");
        finished.status = "Open".into();
        let gone = Topic::new("Gone", "an");
        earlier.topics = vec![kept.clone(), edited.clone(), finished.clone(), gone.clone()];
        let mut now = Issues::new();
        let mut edited_now = edited.clone();
        edited_now.modified_date = "2026-11-09T09:00:00Z".into();
        edited_now.status = "Resolved".into();
        let mut finished_now = finished.clone();
        finished_now.status = "Closed".into();
        finished_now.modified_date = "2026-11-10T09:00:00Z".into();
        let fresh = Topic::new("Fresh", "bo");
        now.topics = vec![kept.clone(), edited_now, finished_now, fresh.clone()];
        let seen = now.changes_since(&earlier);
        assert_eq!(seen.new, vec![fresh.guid.clone()]);
        assert_eq!(seen.changed, vec![edited.guid.clone()]);
        assert_eq!(seen.closed, vec![finished.guid.clone()]);
        assert_eq!(seen.removed, vec![gone.guid.clone()]);
        assert!(now.changes_since(&now).is_empty(), "the same state has no changes");
    }

    #[test]
    fn taking_in_another_s_issues_keeps_what_was_done_here() {
        let mut mine = Issues::new();
        let mut kept = Topic::new("Duct through beam", "an");
        kept.creation_date = "2026-11-01T09:00:00Z".into();
        kept.modified_date = kept.creation_date.clone();
        let mut answered = Topic::new("Door too narrow", "an");
        answered.creation_date = "2026-11-02T09:00:00Z".into();
        answered.modified_date = answered.creation_date.clone();
        answered.comment("Mine, said here", "an", None);
        answered.comments[0].date = "2026-11-03T09:00:00Z".into();
        answered.modified_date = "2026-11-03T09:00:00Z".into();
        mine.topics = vec![kept.clone(), answered.clone()];
        // the other answered one issue, left one alone and made a new one
        let mut theirs = Issues::new();
        let mut reply = answered.clone();
        reply.comments.clear();
        reply.status = "Resolved".into();
        reply.modified_date = "2026-11-05T09:00:00Z".into();
        reply.comment("Widened to 0.95 m", "bo", None);
        reply.comments[0].date = "2026-11-05T09:00:00Z".into();
        reply.modified_date = "2026-11-05T09:00:00Z".into();
        let fresh = Topic::new("Sprinkler under duct", "bo");
        theirs.topics = vec![kept.clone(), reply, fresh.clone()];
        let done = mine.merge(theirs.clone());
        assert_eq!(done, Merged { added: 1, updated: 1, unchanged: 1 });
        assert_eq!(mine.topics.len(), 3);
        let merged = &mine.topics[1];
        assert_eq!(merged.status, "Resolved", "the later change stands");
        let said: Vec<&str> = merged.comments.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(said, ["Mine, said here", "Widened to 0.95 m"], "with the comments of both, by date");
        // the same file again changes nothing
        assert_eq!(mine.merge(theirs), Merged { added: 0, updated: 0, unchanged: 3 });
        // and a part of the issues goes out as an archive of its own
        let open = mine.only(|t| t.status != "Resolved");
        assert_eq!(open.topics.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Duct through beam", "Sprinkler under duct"]);
        assert_eq!(Issues::read(&open.write().unwrap()).unwrap().topics.len(), 2);
    }

    #[test]
    fn issues_written_as_bcf_3_read_back_the_same() {
        let mut issues = Issues::new();
        let mut topic = Topic::new("Leiding door wand", "an");
        topic.kind = "Clash".into();
        topic.labels = vec!["MEP".into(), "Constructie".into()];
        topic.comment("Graag verleggen", "bo", None);
        let mut view = Viewpoint::new();
        view.selection = vec!["G1".into(), "G2".into()];
        view.camera = Some(ViewCamera { position: [1.0, 2.0, 3.0], direction: [0.0, 1.0, 0.0], up: [0.0, 0.0, 1.0], lens: Lens::Perspective { field_of_view: 45.0 } });
        view.lines.push(([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        view.snapshot = Some(("snapshot.png".into(), vec![1, 2, 3]));
        topic.viewpoints.push(view);
        issues.topics.push(topic);
        let bytes = issues.write_as(true).unwrap();
        let again = Issues::read(&bytes).unwrap();
        assert_eq!(again.version, "3.0");
        let (a, b) = (&issues.topics[0], &again.topics[0]);
        assert_eq!((&a.title, &a.kind, &a.labels, &a.comments, &a.viewpoints), (&b.title, &b.kind, &b.labels, &b.comments, &b.viewpoints));
        // the lists every 3.0 archive has
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut extensions = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("extensions.xml").unwrap(), &mut extensions).unwrap();
        assert!(extensions.contains("<TopicType>Clash</TopicType>") && extensions.contains("<User>bo</User>"), "{extensions}");
    }

    fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn files(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
        let mut zip = ZipArchive::new(Cursor::new(bytes.to_vec())).unwrap();
        (0..zip.len())
            .map(|k| {
                let mut entry = zip.by_index(k).unwrap();
                let mut data = Vec::new();
                entry.read_to_end(&mut data).unwrap();
                (entry.name().to_string(), data)
            })
            .collect()
    }

    fn markup(bytes: &[u8], guid: &str) -> String {
        String::from_utf8(files(bytes).remove(&format!("{guid}/markup.bcf")).unwrap()).unwrap()
    }

    const DOCUMENT: &str = "7b1a3c50-0f0e-4a5e-9d0c-1f2e3d4c5b6a";

    /// An archive of BCF 2.1 as another tool may write it, with all a topic can refer to.
    fn from_elsewhere() -> Vec<u8> {
        pack(&[
            ("bcf.version", b"<Version VersionId=\"2.1\"/>"),
            ("notes.pdf", b"a document"),
            (
                "a1/markup.bcf",
                b"<Markup><Header><File IfcProject=\"0YvctVUKr0kugbFTf53O9L\" isExternal=\"true\"><Filename>house.ifc</Filename><Date>2026-01-01T10:00:00Z</Date><Reference>https://example.org/house.ifc</Reference></File></Header><Topic Guid=\"a1\" TopicStatus=\"Open\"><ReferenceLink>https://example.org/1?a=1&amp;b=2</ReferenceLink><ReferenceLink>https://example.org/2</ReferenceLink><Title>Duct</Title><CreationDate>2026-01-02T10:00:00Z</CreationDate><CreationAuthor>an</CreationAuthor><BimSnippet SnippetType=\"clash\" isExternal=\"false\"><Reference>clash.xml</Reference><ReferenceSchema>https://example.org/clash.xsd</ReferenceSchema></BimSnippet><DocumentReference Guid=\"d1\" isExternal=\"false\"><ReferencedDocument>../notes.pdf</ReferencedDocument><Description>What was agreed</Description></DocumentReference><RelatedTopic Guid=\"b2\"/></Topic><Viewpoints Guid=\"v1\"><Viewpoint>viewpoint.bcfv</Viewpoint></Viewpoints></Markup>",
            ),
            ("a1/clash.xml", b"<clash/>"),
            (
                "a1/viewpoint.bcfv",
                b"<VisualizationInfo Guid=\"v1\"><Components><Selection><Component IfcGuid=\"G1\" OriginatingSystem=\"a tool\" AuthoringToolId=\"42\"/></Selection><Visibility DefaultVisibility=\"true\"/></Components><Bitmap><Bitmap>PNG</Bitmap><Reference>logo.png</Reference></Bitmap></VisualizationInfo>",
            ),
            ("a1/logo.png", b"png"),
        ])
    }

    #[test]
    fn a_changed_topic_keeps_what_it_refers_to_and_its_views_as_they_were() {
        let bytes = from_elsewhere();
        let mut issues = Issues::read(&bytes).unwrap();
        let refers = issues.topics[0].references.clone();
        assert_eq!((refers.models.len(), refers.links.len(), refers.documents.len(), refers.related.len()), (1, 2, 1, 1));
        issues.topics[0].status = "Closed".into();
        issues.topics[0].touch("bo");
        let again = issues.write().unwrap();
        let said = markup(&again, "a1");
        assert!(said.contains("TopicStatus=\"Closed\""), "{said}");
        // in the order the schema has them
        let places: Vec<usize> = ["<Header><File IfcProject=\"0YvctVUKr0kugbFTf53O9L\" isExternal=\"true\"><Filename>house.ifc", "<ReferenceLink>https://example.org/1?a=1&amp;b=2</ReferenceLink>", "<Title>", "<BimSnippet SnippetType=\"clash\" isExternal=\"false\"><Reference>clash.xml", "<ReferencedDocument>../notes.pdf", "<RelatedTopic Guid=\"b2\"/>"]
            .iter()
            .map(|part| said.find(part).unwrap_or_else(|| panic!("no {part} in {said}")))
            .collect();
        assert!(places.is_sorted(), "{places:?}");
        let (before, after) = (files(&bytes), files(&again));
        for name in ["a1/viewpoint.bcfv", "a1/logo.png", "a1/clash.xml", "notes.pdf"] {
            assert_eq!(before[name], after[name], "{name}");
        }
        // a view that did change is written from its values
        issues.topics[0].viewpoints[0].selection.push("G2".into());
        let view = files(&issues.write().unwrap()).remove("a1/viewpoint.bcfv").unwrap();
        assert!(String::from_utf8(view).unwrap().contains("G2"));
    }

    #[test]
    fn what_a_topic_refers_to_goes_over_to_bcf_3_and_back_and_the_documents_with_it() {
        let issues = Issues::read(&from_elsewhere()).unwrap();
        let three = issues.write_as(true).unwrap();
        let said = markup(&three, "a1");
        for part in ["<Header><Files><File ", "IsExternal=\"true\"", "<ReferenceLinks><ReferenceLink>", "<DocumentReferences><DocumentReference Guid=\"d1\"><Url>../notes.pdf</Url>", "<RelatedTopics><RelatedTopic Guid=\"b2\"/></RelatedTopics>"] {
            assert!(said.contains(part), "no {part} in {said}");
        }
        assert_eq!(files(&three)["notes.pdf"], b"a document");
        let back = Issues::read(&three).unwrap();
        let (a, b) = (&issues.topics[0].references, &back.topics[0].references);
        assert_eq!((&a.models, &a.links, &a.snippet, &a.related), (&b.models, &b.links, &b.snippet, &b.related));
    }

    #[test]
    fn an_archive_of_bcf_3_keeps_its_documents_its_lists_and_the_topics_that_did_not_change() {
        let document = format!("documents/{DOCUMENT}");
        let topic = |guid: &str| format!("<Markup><Topic Guid=\"{guid}\" ServerAssignedId=\"ISSUE-7\" TopicType=\"Clash\" TopicStatus=\"Open\"><Title>Duct</Title><CreationDate>2026-01-02T10:00:00Z</CreationDate><CreationAuthor>an</CreationAuthor><DocumentReferences><DocumentReference Guid=\"d1\"><DocumentGuid>{DOCUMENT}</DocumentGuid></DocumentReference></DocumentReferences></Topic></Markup>");
        let (one, two) = (topic("a1"), topic("a2"));
        let bytes = pack(&[
            ("bcf.version", b"<Version VersionId=\"3.0\"/>"),
            ("extensions.xml", b"<Extensions><TopicTypes><TopicType>Request</TopicType></TopicTypes><Users><User>cor</User></Users></Extensions>"),
            ("documents.xml", b"<DocumentInfo/>"),
            (&document, b"a document"),
            ("a1/markup.bcf", one.as_bytes()),
            ("a2/markup.bcf", two.as_bytes()),
        ]);
        let mut issues = Issues::read(&bytes).unwrap();
        issues.topics[1].touch("bo");
        let again = issues.write_as(true).unwrap();
        let written = files(&again);
        assert_eq!((&written["documents.xml"], &written[&document]), (&b"<DocumentInfo/>".to_vec(), &b"a document".to_vec()));
        assert_eq!(markup(&again, "a1"), one, "it did not change");
        let said = markup(&again, "a2");
        assert!(said.contains(&format!("<DocumentGuid>{DOCUMENT}</DocumentGuid>")) && said.contains("ServerAssignedId=\"ISSUE-7\""), "{said}");
        let lists = String::from_utf8(written["extensions.xml"].clone()).unwrap();
        for part in ["<TopicType>Clash</TopicType><TopicType>Request</TopicType>", "<User>an</User><User>bo</User><User>cor</User>"] {
            assert!(lists.contains(part), "no {part} in {lists}");
        }
        // among issues of another version its markup is written anew, not as it was
        let mut mine = Issues::new();
        mine.merge(issues);
        let bytes = mine.write().unwrap();
        assert!(!markup(&bytes, "a1").contains("DocumentReferences"));
        assert_eq!(files(&bytes)[&document], b"a document");
    }

    /// Three issues, of which the markup of the second breaks off half way.
    fn one_broken() -> Vec<u8> {
        let markup = |guid: &str| format!("<Markup><Topic Guid=\"{guid}\" TopicStatus=\"Open\"><Title>Issue {guid}</Title><Index>{}</Index></Topic></Markup>", &guid[1..]);
        let (one, three) = (markup("a1"), markup("a3"));
        pack(&[
            ("bcf.version", b"<Version VersionId=\"2.1\"/>"),
            ("a1/markup.bcf", one.as_bytes()),
            ("a2/markup.bcf", b"<Markup><Topic Guid=\"a2\"><Title>Issue a2</Title><Desc"),
            ("a2/snapshot.png", b"png"),
            ("a3/markup.bcf", three.as_bytes()),
        ])
    }

    #[test]
    fn a_topic_that_does_not_read_leaves_the_others_and_is_named_and_kept() {
        let bytes = one_broken();
        let issues = Issues::read(&bytes).unwrap();
        assert_eq!(issues.topics.iter().map(|t| t.guid.as_str()).collect::<Vec<_>>(), ["a1", "a3"]);
        let [unread] = issues.unread.as_slice() else { panic!("{:?}", issues.unread) };
        assert_eq!((unread.path.as_str(), unread.title.as_str()), ("a2", "Issue a2"));
        assert!(unread.to_string().starts_with("Issue a2 (a2): Invalid BCF XML"), "{unread}");
        // writing the issues again does not lose it, in either version
        assert_eq!(files(&issues.write().unwrap()), files(&bytes).into_iter().map(|(name, b)| if name == "bcf.version" { (name, files(&issues.write().unwrap())["bcf.version"].clone()) } else { (name, b) }).collect());
        assert_eq!(files(&issues.write_as(true).unwrap())["a2/snapshot.png"], b"png");
        assert_eq!(Issues::read(&issues.write().unwrap()).unwrap().unread, issues.unread);
        // what is sent to another, or taken in from one, is without it
        let sent = issues.only(|t| t.guid == "a1");
        assert!(sent.unread.is_empty() && !files(&sent.write().unwrap()).contains_key("a2/markup.bcf"));
        let mut mine = Issues::new();
        mine.merge(issues.clone());
        assert_eq!((mine.topics.len(), files(&mine.write().unwrap()).contains_key("a2/snapshot.png")), (2, false));
        // the same issue taken in whole from another stands in its place
        let mut whole = Issues::new();
        whole.topics.push(Topic { guid: "a2".into(), ..Topic::new("Whole", "bo") });
        let mut both = issues;
        both.merge(whole);
        let again = Issues::read(&both.write().unwrap()).unwrap();
        assert_eq!((again.topics.len(), again.unread.len()), (3, 0));
        // an archive with nothing that reads says why
        let nothing = pack(&[("a2/markup.bcf", b"<Markup>")]);
        assert!(Issues::read(&nothing).unwrap_err().starts_with("a2: Invalid BCF XML"));
    }

    #[test]
    fn a_damaged_file_in_the_archive_is_named_and_the_rest_is_read() {
        // one byte of the picture, which lies unpacked in the archive, is another
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in [("a1/markup.bcf", &b"<Markup><Topic Guid=\"a1\"><Title>Duct</Title></Topic></Markup>"[..]), ("a1/snapshot.png", b"PICTURE"), ("a2/markup.bcf", b"<Markup><Topic Guid=\"a2\"><Title>Door</Title></Topic></Markup>")] {
            zip.start_file(name, SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
            zip.write_all(body).unwrap();
        }
        let mut bytes = zip.finish().unwrap().into_inner();
        let at = bytes.windows(7).position(|w| w == b"PICTURE").unwrap();
        bytes[at] = b'X';
        let issues = Issues::read(&bytes).unwrap();
        assert_eq!(issues.topics.len(), 2);
        assert_eq!(issues.unread.iter().map(|u| u.path.as_str()).collect::<Vec<_>>(), ["a1/snapshot.png"]);
        // and of the markup of one of them
        let at = bytes.windows(4).position(|w| w == b"Door").unwrap();
        bytes[at] = b'X';
        let issues = Issues::read(&bytes).unwrap();
        assert_eq!((issues.topics.len(), issues.unread.len()), (1, 2));
        assert_eq!(issues.unread[1].path, "a2/markup.bcf");
    }

    #[test]
    fn a_comment_taken_in_is_written_too() {
        // both have the issue as it was read; the other added a comment without changing the rest
        let first = sample().write().unwrap();
        let (mut mine, mut theirs) = (Issues::read(&first).unwrap(), Issues::read(&first).unwrap());
        let mut said = theirs.topics[0].comments[0].clone();
        (said.guid, said.text) = (new_guid(), "Agreed".into());
        theirs.topics[0].comments.push(said);
        assert_eq!(mine.merge(theirs).updated, 1);
        let again = Issues::read(&mine.write().unwrap()).unwrap();
        assert_eq!(again.topics[0].comments.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Move the wall 100 mm", "Agreed"]);
    }

    #[test]
    fn of_two_dates_the_later_moment_counts_not_the_later_text() {
        // half past nine in Amsterdam is before nine in Greenwich
        assert!(moment("2026-07-01T09:30:00+02:00") < moment("2026-07-01T09:00:00Z"));
        assert!(moment("2026-07-01T09:00:00Z") < moment("2026-07-01T09:00:00.5Z"));
        assert_eq!(moment("2026-07-01T09:00:00"), moment("2026-07-01T09:00:00Z"));
        assert!(moment("") < moment("2026-07-01"));
        let mut mine = Issues::new();
        let mut topic = Topic::new("Duct", "an");
        topic.creation_date = "2026-07-01T08:00:00Z".into();
        topic.modified_date = "2026-07-01T09:00:00Z".into();
        let mut earlier = topic.clone();
        topic.status = "Closed".into();
        earlier.modified_date = "2026-07-01T09:30:00+02:00".into();
        let mut theirs = Issues::new();
        mine.topics.push(topic);
        theirs.topics.push(earlier);
        assert_eq!(mine.merge(theirs).updated, 0);
        assert_eq!(mine.topics[0].status, "Closed", "the later change stands");
    }

    #[test]
    fn a_thousand_issues_with_a_picture_each_read_back() {
        let mut issues = Issues::new();
        for k in 0..1000 {
            let mut topic = Topic::new(&format!("Clash {k}"), "an");
            let mut view = Viewpoint::new();
            view.snapshot = Some(("snapshot.png".into(), vec![k as u8; 64]));
            topic.viewpoints.push(view);
            issues.topics.push(topic);
        }
        assert_eq!(Issues::read(&issues.write().unwrap()).unwrap().topics.len(), 1000);
    }

    fn sample() -> Issues {
        let mut issues = Issues::new();
        let mut topic = Topic::new("Wall through beam", "an@example.org");
        topic.priority = "High".into();
        topic.labels = vec!["Structure".into(), "Level 01".into()];
        topic.assigned_to = "bo@example.org".into();
        topic.description = "The wall <W-12> & the beam overlap".into();
        let mut view = Viewpoint::new();
        view.camera = Some(ViewCamera { position: [1.0, -8.5, 3.25], direction: [0.0, 1.0, -0.2], up: [0.0, 0.2, 1.0], lens: Lens::Perspective { field_of_view: 55.0 } });
        view.selection = vec!["0LV8Pid0X3IA3jJLVDPidY".into(), "2O2Fr$t4X7Zf8NOew3FLOH".into()];
        view.default_visibility = false;
        view.exceptions = view.selection.clone();
        view.coloring = vec![("FFFF0000".into(), vec!["0LV8Pid0X3IA3jJLVDPidY".into()])];
        view.clipping_planes = vec![ClippingPlane { location: [0.0, 0.0, 2.5], direction: [0.0, 0.0, 1.0] }];
        view.snapshot = Some(("snapshot.png".into(), vec![0x89, b'P', b'N', b'G']));
        let at = view.guid.clone();
        topic.viewpoints.push(view);
        let mut second = Viewpoint::new();
        second.camera = Some(ViewCamera { position: [0.0, 0.0, 30.0], direction: [0.0, 0.0, -1.0], up: [0.0, 1.0, 0.0], lens: Lens::Orthogonal { view_to_world_scale: 12.0 } });
        topic.viewpoints.push(second);
        topic.comment("Move the wall 100 mm", "bo@example.org", Some(at));
        issues.topics.push(topic);
        issues
    }

    #[test]
    fn issues_written_read_back_as_they_were() {
        let issues = sample();
        let again = Issues::read(&issues.write().unwrap()).unwrap();
        assert_eq!(again.version, "2.1");
        assert_eq!(again.topics.len(), 1);
        let (a, b) = (&issues.topics[0], &again.topics[0]);
        assert_eq!((&a.guid, &a.title, &a.status, &a.priority, &a.labels, &a.assigned_to, &a.description), (&b.guid, &b.title, &b.status, &b.priority, &b.labels, &b.assigned_to, &b.description));
        assert_eq!(a.comments, b.comments);
        assert_eq!(a.viewpoints, b.viewpoints);
        assert_eq!(b.elements(), ["0LV8Pid0X3IA3jJLVDPidY", "2O2Fr$t4X7Zf8NOew3FLOH"]);
    }

    #[test]
    fn an_unchanged_topic_goes_back_byte_for_byte_and_a_changed_one_from_its_values() {
        let first = sample().write().unwrap();
        let mut read = Issues::read(&first).unwrap();
        assert_eq!(files(&first), files(&read.write().unwrap()));
        read.topics[0].status = "Closed".into();
        read.topics[0].touch("an@example.org");
        let again = Issues::read(&read.write().unwrap()).unwrap();
        assert_eq!((again.topics[0].status.as_str(), again.topics[0].modified_author.as_str()), ("Closed", "an@example.org"));
        assert_eq!(again.topics[0].viewpoints.len(), 2);
    }

    #[test]
    fn version_3_markup_and_version_2_components_read() {
        let pack = |files: &[(&str, &str)]| {
            let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
            for (name, body) in files {
                zip.start_file(*name, SimpleFileOptions::default()).unwrap();
                zip.write_all(body.as_bytes()).unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        let three = pack(&[
            ("bcf.version", "<Version VersionId=\"3.0\"/>"),
            ("a1/markup.bcf", "<Markup><Topic Guid=\"a1\" TopicType=\"Clash\" TopicStatus=\"Active\"><Title>Duct</Title><Labels><Label>MEP</Label></Labels><Comments><Comment Guid=\"c1\"><Date>2026-01-02T10:00:00Z</Date><Author>an</Author><Comment>See here</Comment><Viewpoint Guid=\"v1\"/></Comment></Comments><Viewpoints><ViewPoint Guid=\"v1\"><Viewpoint>v1.bcfv</Viewpoint><Snapshot>v1.png</Snapshot></ViewPoint></Viewpoints></Topic></Markup>"),
            ("a1/v1.bcfv", "<VisualizationInfo Guid=\"v1\"><Components><Selection><Component IfcGuid=\"G1\"/></Selection><Visibility DefaultVisibility=\"true\"><ViewSetupHints SpacesVisible=\"true\"/><Exceptions><Component IfcGuid=\"G2\"/></Exceptions></Visibility></Components><OrthogonalCamera><CameraViewPoint><X>1</X><Y>2</Y><Z>3</Z></CameraViewPoint><CameraDirection><X>0</X><Y>0</Y><Z>-1</Z></CameraDirection><CameraUpVector><X>0</X><Y>1</Y><Z>0</Z></CameraUpVector><ViewToWorldScale>20</ViewToWorldScale><AspectRatio>1.5</AspectRatio></OrthogonalCamera></VisualizationInfo>"),
            ("a1/v1.png", "png"),
        ]);
        let issues = Issues::read(&three).unwrap();
        let topic = &issues.topics[0];
        assert_eq!((issues.version.as_str(), topic.kind.as_str(), topic.labels.clone()), ("3.0", "Clash", vec!["MEP".to_string()]));
        assert_eq!((topic.comments.len(), topic.comments[0].viewpoint.as_deref()), (1, Some("v1")));
        let view = &topic.viewpoints[0];
        assert_eq!((view.selection.clone(), view.exceptions.clone(), view.spaces_visible), (vec!["G1".to_string()], vec!["G2".to_string()], true));
        assert_eq!(view.camera.map(|c| c.lens), Some(Lens::Orthogonal { view_to_world_scale: 20.0 }));
        assert!(view.snapshot.is_some());
        // written as 2.1 and read again: the same issue
        let again = Issues::read(&issues.write().unwrap()).unwrap();
        // the first picture goes under the name every reader knows
        let mut views = topic.viewpoints.clone();
        views[0].snapshot.as_mut().unwrap().0 = "snapshot.png".into();
        assert_eq!((again.version.as_str(), &again.topics[0].viewpoints, &again.topics[0].comments), ("2.1", &views, &topic.comments));

        let two = pack(&[
            ("bcf.version", "<Version VersionId=\"2.0\"/>"),
            ("b1/markup.bcf", "<Markup><Topic Guid=\"b1\" TopicStatus=\"Open\"><Title>Old</Title></Topic></Markup>"),
            ("b1/viewpoint.bcfv", "<VisualizationInfo><Components><Component IfcGuid=\"G1\" Selected=\"true\" Visible=\"true\"/><Component IfcGuid=\"G2\" Visible=\"false\"/></Components></VisualizationInfo>"),
            ("b1/snapshot.png", "png"),
        ]);
        let issues = Issues::read(&two).unwrap();
        let view = &issues.topics[0].viewpoints[0];
        assert_eq!((view.selection.clone(), view.default_visibility, view.exceptions.clone(), view.snapshot.is_some()), (vec!["G1".to_string()], true, vec!["G2".to_string()], true));
    }
    #[test]
    fn dimensions_and_remarks_go_with_a_viewpoint() {
        let mut issues = Issues::new();
        let mut topic = Topic::new("Maat", "an");
        let mut view = Viewpoint::new();
        view.lines.push(([0.0, 0.0, 0.0], [3.0, 4.0, 0.5]));
        view.notes.push(([1.0, 2.0, 3.0], "Hier <te> laag & \"scheef\"".into()));
        view.marks.push(("arrow".into(), vec![[0.0, 0.0, 1.0], [1.0, 1.0, 1.0]]));
        view.marks.push(("cloud".into(), vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]]));
        let mut second = Viewpoint::new();
        second.notes.push(([4.0, 5.0, 6.0], "Tweede".into()));
        topic.viewpoints = vec![view.clone(), second.clone()];
        issues.topics.push(topic);
        let bytes = issues.write().unwrap();
        let back = Issues::read(&bytes).unwrap();
        let views = &back.topics[0].viewpoints;
        assert_eq!((&views[0].lines, &views[0].notes), (&view.lines, &view.notes));
        assert_eq!(views[0].marks, view.marks);
        assert_eq!((&views[1].lines, &views[1].notes), (&second.lines, &second.notes));
        // read and written again unchanged, the remarks' files stay
        assert_eq!(Issues::read(&back.write().unwrap()).unwrap().topics[0].viewpoints[1].notes, second.notes);
    }
}
