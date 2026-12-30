//! What a composed IFCX tree looks like: its elements with their properties, its meshes, curves
//! and point clouds placed and coloured, its storeys, and the facts of its elements as an
//! IFC-SPF file gives them.

use super::super::ifc_facts::{is_type, Class, Given, IfcFacts, Part};
use super::super::pcd::PcdLoader;
use super::super::{Loader, Source, DEFAULT_COLOR};
use super::compose::{Composed, Tree, CLASS, MATERIAL, NAME};
use super::notes::{self, Notes};
use super::read::{Attribute, Shape, CURVES, MESH, POINTS};
use crate::export::ifcx as names;
use crate::export::ifcx_sets::IFC4_ELEMENT;
use crate::export::ifcx_surface as surface;
use crate::model::{Layer, LevelBranch, TexVertex, TextureImage, Texturing};
use glam::{DMat3, DMat4, DVec3};
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::{btree_map, BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// How deep the tree is followed: a building is some ten nodes deep.
const DEPTH: usize = 1000;
/// The most triangles, or as many points: what no card holds.
const TRIANGLES: usize = 40_000_000;
/// How far from zero (metres, in plan) single precision no longer keeps the millimetres of what is
/// drawn there.
const FAR: f64 = 10_000.0;
/// The name IFCX Explorer gives a node.
const LABEL: &str = "openaec::label";

/// Geometry that marks out a volume instead of something built: starts hidden, as in IFC.
fn helper(class: &str) -> bool {
    ["IfcSpace", "IfcSpatialZone", "IfcExternalSpatialElement", "IfcOpeningElement", "IfcOpeningStandardCase", "IfcVoidingFeature", "IfcVirtualElement"]
        .iter()
        .any(|c| c.eq_ignore_ascii_case(class))
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
}

/// `[[a, b, c, d], ..]` with the translation in the last row (as USD): read as columns, it is ours.
fn transform(node: &Composed, notes: &mut Notes) -> Option<DMat4> {
    let given = node.attribute("usd::xformop")?;
    let said = || node.source.as_deref().unwrap_or_default();
    let rows = given.get("transform").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let all: Option<Vec<f64>> = match rows.first() {
        Some(Value::Array(_)) => rows.iter().flat_map(|r| r.as_array().into_iter().flatten()).map(number).collect(),
        _ => rows.iter().map(number).collect(),
    };
    let Some(m) = all.filter(|m| m.len() == 16) else {
        notes.say(&notes::TRANSFORM, said());
        return None;
    };
    let placed = DMat4::from_cols_slice(&m);
    // the other way round the last column is a perspective, which no building has
    if [m[3], m[7], m[11]] != [0.0; 3] && [m[12], m[13], m[14]] == [0.0; 3] {
        notes.say(&notes::TRANSPOSED, said());
        return Some(placed.transpose());
    }
    Some(placed)
}

/// The phases a node says it is made in and goes in (`openaec::library::phase`).
fn phase(node: &Composed) -> Option<bim_core::Phased> {
    use crate::document::phases::{CUT_OFF, DRIVING};
    let said = node.attribute(names::LIBRARY_PHASE)?;
    let name = |key: &str| said.get(key).and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
    let (made, gone) = (name("made"), name("demolished"));
    // the head cut off a pile was driven with it
    let made = made.or_else(|| (gone.as_deref() == Some(CUT_OFF)).then(|| DRIVING.to_string()));
    (made.is_some() || gone.is_some()).then_some(bim_core::Phased { made, gone })
}

fn invisible(node: &Composed) -> bool {
    let v = node.attribute("usd::usdgeom::visibility");
    v.and_then(|v| v.get("visibility")).or(v).and_then(Value::as_str) == Some("invisible")
}

/// The colour (RGBA, 0..1) a node sets for itself and its children, `from` being the one it is
/// given.
fn color(node: &Composed, from: Option<[f32; 4]>) -> Option<[f32; 4]> {
    let rgb = |v: &Value| -> Option<[f32; 4]> {
        let c: Vec<f64> = v.as_array()?.iter().filter_map(number).collect();
        (c.len() >= 3).then(|| [c[0], c[1], c[2], c.get(3).copied().unwrap_or(1.0)].map(|v| v.clamp(0.0, 1.0) as f32))
    };
    let faded = |c: Option<[f32; 4]>, opacity: Option<f64>| match opacity {
        Some(opacity) => {
            let [r, g, b, _] = c.unwrap_or([DEFAULT_COLOR[0], DEFAULT_COLOR[1], DEFAULT_COLOR[2], 1.0]);
            Some([r, g, b, opacity.clamp(0.0, 1.0) as f32])
        }
        None => c,
    };
    if let Some(c) = node.attribute("gltf::material").and_then(|m| m.get("pbrMetallicRoughness")?.get("baseColorFactor")).and_then(rgb) {
        return Some(c);
    }
    // as IFCX Explorer writes it: `openaec::appearance` with a `color` and an `opacity`
    if let Some(appearance) = node.attribute("openaec::appearance") {
        if let Some(c) = appearance.get("color").and_then(rgb) {
            return faded(Some(c), appearance.get("opacity").and_then(number));
        }
    }
    let own = node.attribute("bsi::ifc::presentation::diffuseColor").and_then(rgb);
    faded(own.or(from), node.attribute("bsi::ifc::presentation::opacity").and_then(number))
}

/// The name a node gives itself.
fn own_name(node: &Composed) -> Option<String> {
    [NAME, LABEL].iter().find_map(|key| node.attribute(key).map(text).filter(|n| !n.trim().is_empty()))
}

/// The name of a type.
fn type_name(kind: &Composed) -> Option<String> {
    own_name(kind).or_else(|| kind.attribute("bsi::ifc::prop::TypeName").map(text).filter(|n| !n.trim().is_empty()))
}

/// The name of a material, else its code.
fn material_name(material: &Composed) -> Option<String> {
    own_name(material).or_else(|| material_code(material))
}

fn material_code(node: &Composed) -> Option<String> {
    node.attribute(MATERIAL).map(|m| text(m.get("code").unwrap_or(m))).filter(|n| !n.trim().is_empty())
}

/// A storey as a level: its name (else its name as a child) and its `Elevation` (else the Z of
/// its placement).
fn storey(node: &Composed, name: &str, world: DMat4) -> (String, f32) {
    let elevation = node.attribute("bsi::ifc::prop::Elevation").and_then(number);
    let elevation = elevation.or_else(|| node.attribute("openaec::spatial")?.get("elevationM").and_then(number));
    (own_name(node).unwrap_or_else(|| name.to_string()), elevation.unwrap_or(world.w_axis.z) as f32)
}

/// A value for the properties panel.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The element's properties: name, class, tree path, source path and attributes.
fn properties(node: &Composed, name: &str, class: &str, tree: &str) -> Map<String, Value> {
    let mut props = Map::new();
    props.insert("Name".into(), own_name(node).unwrap_or_else(|| name.to_string()).into());
    props.insert("Class".into(), class.into());
    // as the reader of IFC-SPF says it: all that asks for the class of an element asks for this
    if !class.is_empty() {
        props.insert("IfcType".into(), class.into());
    }
    props.insert("Path".into(), tree.into());
    if let Some(source) = &node.source {
        props.insert("Id".into(), source.as_ref().into());
    }
    for (key, value) in node.attributes.iter().filter_map(|(key, value)| Some((&**key, value.value()?))) {
        let skip = ["usd::", "points::", "pcd::", "gltf::", "customdata", "__", "bsi::ifc::presentation::"];
        // (the source of a wall comes back by itself)
        if [names::LAYER_SET, names::LIBRARY_PHASE, names::SOURCE_WALL, CLASS, NAME].contains(&key) || surface::owns(key) || skip.iter().any(|s| key.starts_with(s)) {
            continue;
        }
        if key == crate::scene::members::SOURCE_TYPE {
            for (field, property) in [("name", "type"), ("symbol", "SourceTypeId"), ("category", "category"), ("family", "family"), ("material", "materials")] {
                if let Some(v) = value.get(field).and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    props.entry(property).or_insert_with(|| Value::from(v));
                }
            }
            continue;
        }
        if key == crate::scene::members::SWEEP {
            if value["unit"] == "m" && value["frame"] == "project" {
                props.insert(key.to_string(), text(&value["definition"]).into());
            }
            continue;
        }
        if key == MATERIAL {
            props.insert("Material".into(), text(value.get("code").unwrap_or(value)).into());
            continue;
        }
        // (its classes are among the facts of the element)
        if let (IFC4_ELEMENT, Value::Object(fields)) = (key, value) {
            for (field, v) in fields {
                match field.as_str() {
                    "classifications" => {}
                    "globalId" => {
                        props.entry("GlobalId").or_insert_with(|| text(v).into());
                    }
                    _ => {
                        props.insert(format!("{key}::{field}"), text(v).into());
                    }
                }
            }
            continue;
        }
        // the property sets of an IFC file, as IFCX Explorer keeps them
        if let ("openaec::properties", Value::Object(sets)) = (key, value) {
            for (set, fields) in sets {
                match fields {
                    Value::Object(fields) => props.extend(fields.iter().map(|(field, v)| (format!("{set}.{field}"), text(v).into()))),
                    v => {
                        props.insert(set.clone(), text(v).into());
                    }
                }
            }
            continue;
        }
        let key = key.strip_prefix("bsi::ifc::prop::").unwrap_or(key);
        match value {
            Value::Object(fields) => {
                for (field, v) in fields {
                    props.insert(format!("{key}::{field}"), text(v).into());
                }
            }
            v => {
                let shown = v.as_f64().and_then(|n| bim_library::schema::shown_property(key, n));
                props.insert(key.to_string(), shown.unwrap_or_else(|| text(v)).into());
            }
        }
    }
    props
}

/// The layer set `set` names: its name, and of each layer the name of its material and its
/// thickness in metres.
fn layer_set(tree: &Tree, set: &Value) -> Option<(String, Vec<(String, f64)>)> {
    let said = tree.node(paths(set).first()?)?.attribute(names::MATERIAL_LAYERS)?;
    let material = |layer: &Value| material_name(tree.node(paths(layer.get("material")?).first()?)?);
    let layers: Vec<(String, f64)> = said.get("layers")?.as_array()?.iter().filter_map(|layer| Some((material(layer).unwrap_or_default(), number(layer.get("thicknessM")?)?))).collect();
    (!layers.is_empty()).then(|| (said.get("name").map(text).unwrap_or_default(), layers))
}

/// The paths a value names: one, `{ref}`, or a list of either.
fn paths(value: &Value) -> Vec<&str> {
    fn one(value: &Value) -> Option<&str> {
        value.as_str().or_else(|| value.get("ref")?.as_str())
    }
    match value {
        Value::Array(all) => all.iter().filter_map(one).collect(),
        value => one(value).into_iter().collect(),
    }
}

/// Standard base64 (no padding needed).
pub fn base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// Little-endian 32-bit floats.
pub fn floats(bytes: &[u8]) -> Vec<f64> {
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64).collect()
}

fn to_rgba(c: [f32; 4]) -> [u8; 4] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Whether a polygon bends the same way at every corner: then a fan of triangles fills it.
fn convex(polygon: &[DVec3]) -> bool {
    let n = polygon.len();
    let around = (0..n).map(|k| (polygon[k] - polygon[0]).cross(polygon[(k + 1) % n] - polygon[0])).sum::<DVec3>();
    let least = -1e-9 * around.length();
    (0..n).all(|k| {
        let [a, b, c] = [polygon[k], polygon[(k + 1) % n], polygon[(k + 2) % n]];
        (b - a).cross(c - b).dot(around.normalize_or_zero()) >= least
    })
}

/// Puts a polygon in `out` as triangles of its corners, the same way round.
fn triangles(polygon: &[DVec3], out: &mut Vec<[usize; 3]>) {
    out.clear();
    if polygon.len() > 3 && !convex(polygon) {
        let ring = polygon.iter().map(DVec3::to_array).collect();
        if let Some((triangles, _)) = super::super::rings::triangulate(&[ring]) {
            *out = triangles;
            return;
        }
    }
    out.extend((1..polygon.len().saturating_sub(1)).map(|k| [0, k, k + 1]));
}

struct Element {
    id: u64,
    /// Its phases, its own or those of the element it is of.
    phase: Option<bim_core::Phased>,
    layer: Option<(bool, String)>,
    class: String,
    props: String,
    /// How its wall was built, as its file has it.
    wall: Option<Value>,
    /// Where it is drawn: the layer, and the place of its properties there.
    drawn: Cell<Option<(usize, usize)>>,
    /// Whether it names a material itself, and else those its shapes are made of.
    of_material: bool,
    materials: RefCell<Vec<String>>,
}

/// What a node gives what it holds.
#[derive(Clone, Default)]
struct Here<'a> {
    world: DMat4,
    color: Option<[f32; 4]>,
    element: Option<Rc<Element>>,
    branch: Rc<LevelBranch>,
    storey: Option<&'a str>,
}

/// A node whose children are being gone through.
struct Step<'a> {
    children: btree_map::Iter<'a, Rc<str>, Rc<Composed>>,
    /// The length of its path in the tree.
    path: usize,
    here: Here<'a>,
}

/// What a tree shows and says.
#[derive(Default)]
pub struct Drawn {
    /// By name, the hidden ones last, then the point clouds.
    pub layers: Vec<Layer>,
    /// The facts of the elements, by their ids.
    pub facts: Option<IfcFacts>,
    pub elements: usize,
    /// The storeys (`IfcBuildingStorey`): name and elevation.
    pub levels: Vec<(String, f32)>,
    /// The path of each storey's node, by the storey's name.
    pub level_paths: Vec<(String, String)>,
    pub branches: BTreeMap<String, LevelBranch>,
    pub containment: HashMap<String, String>,
    pub authored_paths: HashMap<u64, String>,
    /// The path of the node each element was made of, as often as it is drawn.
    pub nodes: Vec<(Rc<str>, u64)>,
    pub phased: HashMap<u64, bim_core::Phased>,
    pub walls: HashMap<u64, crate::model::SourceWall>,
    /// The definitions of elements this viewer modelled (`openaec::obs::modelElement`, or the
    /// legacy `openaec::element`).
    pub definitions: Vec<Value>,
    /// The reference height of the site (`IfcSite`): where the project's zero lies above NAP.
    pub site_elevation: Option<f64>,
}

pub struct Scene<'a> {
    tree: &'a Tree<'a>,
    notes: &'a mut Notes,
    out: Drawn,
    /// The layers of `out` by whether they are hidden and their names.
    index: BTreeMap<(bool, String), usize>,
    clouds: BTreeMap<String, Layer>,
    next_id: u64,
    /// How many nodes may still be gone through, and triangles drawn.
    visits: usize,
    room: usize,
    given: Given,
    /// The elements made of what their shapes inherit.
    bound: Vec<Rc<Element>>,
    /// The elements of each node.
    of_node: HashMap<&'a str, Vec<u32>>,
    kinds: HashMap<*const Composed, u32>,
    /// The images read so far, by the paths of their nodes.
    images: HashMap<&'a str, Option<Arc<TextureImage>>>,
    /// What brings the coordinates of the file to those that are drawn.
    start: DMat4,
    /// What is in which group: the element and the path of the group, and the group and the paths
    /// of what is in it.
    grouped: Vec<(u32, &'a str)>,
    members: Vec<(u32, &'a str)>,
}

impl<'a> Scene<'a> {
    /// An empty scene for `tree`, in which at most `visits` nodes are gone through.
    pub fn new(tree: &'a Tree<'a>, visits: usize, notes: &'a mut Notes) -> Self {
        Scene {
            tree,
            notes,
            out: Drawn::default(),
            index: BTreeMap::new(),
            clouds: BTreeMap::new(),
            next_id: 0,
            visits,
            room: TRIANGLES,
            given: Given::default(),
            bound: Vec::new(),
            of_node: HashMap::new(),
            kinds: HashMap::new(),
            images: HashMap::new(),
            start: DMat4::IDENTITY,
            grouped: Vec::new(),
            members: Vec::new(),
        }
    }

    /// Numbers what is drawn after `highest`, the highest number a modelled element of the file has:
    /// those keep theirs, and no two elements have one number.
    pub fn number_after(&mut self, highest: u64) {
        // (the numbers of what is drawn are kept in four bytes here)
        if highest < u64::from(u32::MAX / 2) {
            self.next_id = highest;
        }
    }

    /// Draws what follows relative to `anchor`, a point of the file.
    pub fn draw_from(&mut self, anchor: DVec3) {
        self.start = DMat4::from_translation(-anchor);
    }

    /// The point to draw the tree under `roots` from where it lies so far from zero, as national
    /// coordinates do, that single precision would lose its millimetres: whole metres, near the
    /// middle of its shapes in plan. None where it lies near zero, and for a tree with things the
    /// suite wrote relative to the project's own zero.
    pub fn far(&self, roots: &[&'a str]) -> Option<DVec3> {
        // (what is wrong with a placement is said when it is drawn)
        let mut unsaid = Notes::default();
        let mut visits = self.visits;
        let (mut x, mut y) = (Vec::new(), Vec::new());
        let mut clouds: Vec<(&Value, DMat4)> = Vec::new();
        let mut next: Vec<(&Composed, DMat4)> = roots.iter().filter_map(|root| self.tree.node(root)).map(|node| (&**node, DMat4::IDENTITY)).collect();
        while let Some((node, from)) = next.pop() {
            if visits == 0 {
                break;
            }
            visits -= 1;
            if invisible(node) {
                continue;
            }
            let ours = ["openaec::derived", names::GRID, names::SOURCE_WALL, crate::scene::members::SWEEP];
            if ours.iter().any(|key| node.attribute(key).is_some()) || names::model_element(|name| node.attribute(name)).is_some() {
                return None;
            }
            let world = transform(node, &mut unsaid).map_or(from, |placed| from * placed);
            for (key, attribute) in &node.attributes {
                let first = match (&**key, attribute) {
                    (MESH | CURVES | POINTS, Attribute::Shape(shape)) => shape.points.first().copied(),
                    ("points::base64", Attribute::Value(cloud)) => cloud.get("positions").and_then(Value::as_str).and_then(|text| {
                        // (the three numbers of one point)
                        let first = floats(&base64(text.get(..16)?));
                        Some(DVec3::new(*first.first()?, *first.get(1)?, *first.get(2)?))
                    }),
                    ("pcd::base64", Attribute::Value(cloud)) => {
                        clouds.push((cloud, world));
                        None
                    }
                    _ => None,
                };
                if let Some(p) = first.map(|p| world.transform_point3(p)).filter(|p| p.is_finite()) {
                    x.push(p.x);
                    y.push(p.y);
                }
            }
            next.extend(node.children.values().map(|child| (&**child, world)));
        }
        // a file of such clouds alone: one has to be read to know where it lies
        if x.is_empty() {
            let (cloud, world) = clouds.first()?;
            let (origin, _) = pcd(cloud, "cloud").ok()?;
            let p = world.transform_point3(origin);
            (x, y) = (vec![p.x], vec![p.y]);
        }
        let middle = |mut all: Vec<f64>| {
            all.sort_unstable_by(f64::total_cmp);
            all[all.len() / 2].round()
        };
        let at = DVec3::new(middle(x), middle(y), 0.0);
        if at.length() <= FAR {
            return None;
        }
        // where the project is what lies far, its own zero is the point
        let of_project = roots.iter().filter_map(|root| self.tree.node(root)).filter(|node| node.class().is_some_and(|c| c.eq_ignore_ascii_case("IfcProject"))).find_map(|node| {
            let placed = transform(node, &mut unsaid)?;
            let zero = placed.w_axis.truncate();
            (placed == DMat4::from_translation(zero) && zero.truncate().distance(at.truncate()) <= FAR).then_some(zero)
        });
        Some(of_project.unwrap_or(at))
    }

    /// Goes through the tree under `root`, each node before what it holds.
    pub fn draw(&mut self, root: &'a str) {
        let Some(node) = self.tree.node(root) else { return };
        let mut path = root.to_string();
        let Some(here) = self.enter(node, root, &path, &Here { world: self.start, ..Here::default() }) else { return };
        let mut steps = vec![Step { children: node.children.iter(), path: path.len(), here }];
        while let Some(step) = steps.last_mut() {
            path.truncate(step.path);
            let Some((name, child)) = step.children.next() else {
                steps.pop();
                continue;
            };
            if self.visits == 0 {
                return self.notes.say(&notes::MANY, root);
            }
            self.visits -= 1;
            path.push('/');
            path.push_str(name);
            let Some(here) = self.enter(child, name, &path, &step.here) else { continue };
            if child.children.is_empty() {
                continue;
            }
            if steps.len() >= DEPTH {
                self.notes.say(&notes::DEEP, child.source.as_deref().unwrap_or(name));
                continue;
            }
            steps.push(Step { children: child.children.iter(), path: path.len(), here });
        }
    }

    /// Takes in one node; what it gives its children, or none where they are left out.
    fn enter(&mut self, node: &'a Composed, name: &str, tree: &str, from: &Here<'a>) -> Option<Here<'a>> {
        if invisible(node) {
            return None;
        }
        // a modelled element: its definitions (its own and its connections') come back, its mesh is
        // made from them again
        if let (Some(path), Some(owner)) = (&node.source, from.storey) {
            self.out.containment.insert(path.to_string(), owner.to_string());
        }
        if let Some(definition) = names::model_element(|name| node.attribute(name)) {
            // The first definition belongs to this node. Further definitions are its connections.
            let element = definition.as_array().and_then(|items| items.first()).unwrap_or(definition);
            if let (Some(id), Some(path)) = (element.get("id").and_then(Value::as_u64), &node.source) {
                self.out.authored_paths.insert(id, path.to_string());
            }
            match definition {
                Value::Array(all) => self.out.definitions.extend(all.iter().cloned()),
                one => self.out.definitions.push(one.clone()),
            }
            return None;
        }
        // what a modelled project makes from its elements by itself (a space): made again
        if node.attribute("openaec::derived").is_some() {
            return None;
        }
        // a type of elements that shows nothing stands nowhere: its elements say what it is
        let shows = |key: &str| ["usd::", "points::", "pcd::"].iter().any(|shape| key.starts_with(shape));
        if node.class().is_some_and(is_type) && node.children.is_empty() && !node.attributes.keys().any(|key| shows(key)) {
            return None;
        }
        // a grid line this viewer wrote: its definition comes back under its key
        if let Some(grid) = node.attribute(names::GRID) {
            self.out.definitions.push(serde_json::json!({ names::GRID: grid }));
            return None;
        }
        let mut here = Here { color: color(node, from.color), ..from.clone() };
        if let Some(placed) = transform(node, self.notes) {
            here.world *= placed;
        }
        // a part of an element that has phases of its own (the head of a pile, cut off later) is
        // an element by itself, so a view can leave it out
        let part = phase(node).zip(from.element.as_ref()).filter(|(said, whole)| whole.phase.as_ref() != Some(said));
        if let Some(class) = node.class() {
            self.place(node, name, class, &mut here);
            here.element = Some(self.element(node, name, class, tree, from.element.as_deref()));
        } else if let Some((said, whole)) = part {
            if let Some(made) = said.made {
                self.out.phased.entry(whole.id).or_insert_with(|| bim_core::Phased { made: Some(made), gone: None });
            }
            here.element = Some(self.element(node, name, "IfcBuildingElementPart", tree, Some(whole)));
        } else if let Some(element) = &from.element {
            self.bind(node, element);
        }
        for (key, attribute) in &node.attributes {
            match (&**key, attribute) {
                (MESH, Attribute::Shape(mesh)) => self.mesh(mesh, node, name, tree, &here),
                (CURVES, Attribute::Shape(curves)) => self.curves(curves, node, name, tree, &here),
                (POINTS, Attribute::Shape(cloud)) => {
                    let colours = cloud.colours.iter().map(|c| to_rgba([c.x as f32, c.y as f32, c.z as f32, 1.0])).collect();
                    self.cloud(&cloud.points, colours, node, name, &here);
                }
                ("points::base64", Attribute::Value(cloud)) => {
                    let decode = |key: &str| -> Vec<DVec3> {
                        let values = cloud.get(key).and_then(Value::as_str).map(|s| floats(&base64(s))).unwrap_or_default();
                        values.as_chunks::<3>().0.iter().map(|c| DVec3::from_array(*c)).collect()
                    };
                    let colours = decode("colors").iter().map(|c| to_rgba([c.x as f32, c.y as f32, c.z as f32, 1.0])).collect();
                    self.cloud(&decode("positions"), colours, node, name, &here);
                }
                ("pcd::base64", Attribute::Value(cloud)) => self.pcd(cloud, node, name, &here),
                _ => {}
            }
        }
        Some(here)
    }

    /// Where a site, a building or a storey stands in the project.
    fn place(&mut self, node: &'a Composed, name: &str, class: &str, here: &mut Here<'a>) {
        let is = |of: &str| class.eq_ignore_ascii_case(of);
        let (site, building) = (is("IfcSite"), is("IfcBuilding"));
        if site || building {
            let path = node.source.as_deref().map_or_else(|| crate::document::uuid(name), str::to_string);
            let said = Some((path, own_name(node).unwrap_or_else(|| name.to_string())));
            let branch = Rc::make_mut(&mut here.branch);
            if site {
                branch.site = said;
                branch.building = None;
            } else {
                branch.building = said;
            }
        }
        if site && self.out.site_elevation.is_none() {
            self.out.site_elevation = node.attribute(names::SITE_ELEVATION).and_then(number);
        }
        if is(crate::document::STOREY_CLASS) {
            let level = storey(node, name, here.world);
            if let Some(path) = &node.source {
                self.out.level_paths.push((level.0.clone(), path.to_string()));
                here.storey = Some(&**path);
                let branch = Rc::make_mut(&mut here.branch);
                branch.name = level.0.clone();
                branch.elevation = level.1;
                self.out.branches.insert(path.to_string(), branch.clone());
            }
            self.out.levels.push(level);
        }
    }

    /// The element a node is, with what the file says of it; `whole` holds it.
    fn element(&mut self, node: &'a Composed, name: &str, class: &str, tree: &str, whole: Option<&Element>) -> Rc<Element> {
        self.next_id += 1;
        let id = self.next_id;
        self.out.nodes.extend(node.source.clone().map(|path| (path, id)));
        let layer = node.attribute("o3v::layer").and_then(|value| {
            let name = value.get("name")?.as_str()?.trim();
            (!name.is_empty()).then(|| (value["hidden"].as_bool().unwrap_or(false), name.to_string()))
        });
        let phase = phase(node).or_else(|| whole.and_then(|e| e.phase.clone()));
        if let Some(said) = &phase {
            self.out.phased.insert(id, said.clone());
        }
        let mut props = properties(node, name, class, tree);
        let mut materials: Vec<String> = Vec::new();
        if !class.is_empty() {
            self.out.elements += 1;
            materials = self.facts(id as u32, node, class, &mut props, whole);
        }
        Rc::new(Element {
            id,
            phase,
            layer,
            class: if class.is_empty() { "Unclassified".into() } else { class.to_string() },
            props: Value::Object(props).to_string(),
            wall: node.attribute(names::SOURCE_WALL).cloned(),
            drawn: Cell::new(None),
            of_material: !materials.is_empty(),
            materials: RefCell::new(materials),
        })
    }

    /// Keeps the facts of element `id`, and adds to its properties the type and the materials it
    /// is of; the materials.
    fn facts(&mut self, id: u32, node: &'a Composed, class: &str, props: &mut Map<String, Value>, whole: Option<&Element>) -> Vec<String> {
        let tree = self.tree;
        // its type, by inheritance or by name
        let named = node.attribute(names::ELEMENT_TYPE).and_then(|path| tree.node(paths(path).first()?));
        if named.is_some() {
            // (said by its name)
            props.remove(names::ELEMENT_TYPE);
        }
        if let Some(kind) = node.kind.as_ref().or(named) {
            let said = type_name(kind);
            if let Some(name) = said.as_ref().filter(|_| !["type", "Type", "ObjectType", "family"].iter().any(|key| props.contains_key(*key))) {
                props.insert("Type".into(), name.as_str().into());
            }
            let given = &mut self.given;
            let number = *self.kinds.entry(Rc::as_ptr(kind)).or_insert_with(|| {
                let number = given.number();
                let other = |key: &str| kind.attribute(&format!("bsi::ifc::prop::{key}")).map(text).unwrap_or_default();
                let rows = [("Class", kind.class().unwrap_or_default().to_string()), ("Name", said.unwrap_or_default()), ("Description", other("Description")), ("Tag", other("Tag")), ("ElementType", other("ElementType")), ("PredefinedType", other("PredefinedType"))];
                given.object(number, rows.iter().map(|(key, said)| (*key, said.as_str())));
                number
            });
            self.given.of_type(id, number);
        }
        let mut materials: Vec<String> = node.materials.iter().filter_map(|m| material_name(m)).collect();
        for path in node.attribute("openaec::assignedMaterials").map(paths).unwrap_or_default() {
            materials.extend(tree.node(path).and_then(|m| material_name(m)));
        }
        if materials.is_empty() {
            materials.extend(props.get("Material").map(text).filter(|m| !m.trim().is_empty()));
        } else {
            materials.dedup();
            props.entry("Material").or_insert_with(|| materials.join(", ").into());
        }
        // the layers it is made of, else the materials
        match node.attribute(names::LAYER_SET).and_then(|set| layer_set(tree, set)) {
            Some((name, layers)) => self.given.layers(id, &name, &layers),
            None => materials.iter().for_each(|material| self.given.material(id, material)),
        }
        for (key, value) in node.attributes.iter().filter_map(|(key, value)| Some((&**key, value.value()?))) {
            // a class of another classification than IFC's own: `nlsfb::class`
            if let Some(system) = key.strip_suffix("::class").filter(|_| key != CLASS) {
                if let Some(code) = value.get("code").unwrap_or(value).as_str().map(str::trim).filter(|code| !code.is_empty()) {
                    let said = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
                    let system = if system == "nlsfb" { "NL-SfB" } else { system };
                    self.given.class(id, &Class { system: system.into(), code: code.into(), name: said("name"), uri: said("uri") });
                }
            }
        }
        // the classes an IFC file gave it
        for class in node.attribute(IFC4_ELEMENT).and_then(|said| said.get("classifications")?.as_array()).into_iter().flatten() {
            let said = |key: &str| class.get(key).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
            let mut class = Class { system: said("system"), code: said("code"), name: said("name"), uri: said("uri") };
            if class.system.is_empty() {
                class.system = "Classification".into();
            }
            if !(class.code.is_empty() && class.name.is_empty()) {
                self.given.class(id, &class);
            }
        }
        let value = |key: &str| -> Option<&'a Value> { node.attribute(key) };
        self.grouped.extend(value("bsi::ifc::system::partofsystem").map(paths).unwrap_or_default().into_iter().map(|group| (id, group)));
        self.members.extend(value("openaec::system").and_then(|system| system.get("members")).map(paths).unwrap_or_default().into_iter().map(|member| (id, member)));
        if let Some(path) = &node.source {
            self.of_node.entry(path).or_default().push(id);
        }
        if let Some(whole) = whole.filter(|whole| whole.class != "Unclassified") {
            let one_of = |all: &[&str], class: &str| all.iter().any(|c| c.eq_ignore_ascii_case(class));
            let spatial = |class: &str| one_of(&["IfcProject", "IfcSite", "IfcBuilding", "IfcFacility", "IfcBuildingStorey", "IfcSpace", "IfcSpatialZone"], class);
            let how = if one_of(&["IfcGroup", "IfcSystem", "IfcDistributionSystem", "IfcDistributionCircuit", "IfcBuildingSystem", "IfcBuiltSystem", "IfcZone"], &whole.class) {
                Part::Group
            } else if spatial(&whole.class) && !spatial(class) {
                Part::Contained
            } else {
                Part::Assembly
            };
            self.given.part_of(id, how, whole.id as u32);
        }
        // what the pane shows already it does not show twice; this is for what asks by name
        let rows: Vec<(&str, String)> = props.iter().filter(|(key, _)| !matches!(key.as_str(), "Class" | "IfcType" | "Name" | "Path" | "Id" | "Material") && !key.contains("::")).map(|(key, v)| (key.as_str(), text(v))).collect();
        let name = props.get("Name").and_then(Value::as_str).unwrap_or_default();
        self.given.object(id, [("Class", class), ("Name", name)].into_iter().chain(rows.iter().map(|(key, said)| (*key, said.as_str()))));
        materials
    }

    /// Takes in the material a shape of `element` is made of, where the element names none.
    fn bind(&mut self, node: &Composed, element: &Rc<Element>) {
        if element.of_material || element.class == "Unclassified" {
            return;
        }
        let own = material_code(node).filter(|_| node.materials.is_empty());
        for name in node.materials.iter().filter_map(|m| material_name(m)).chain(own) {
            let mut all = element.materials.borrow_mut();
            if all.is_empty() {
                self.bound.push(element.clone());
            }
            if !all.contains(&name) {
                all.push(name);
            }
        }
    }

    /// The element shapes of `here` are of: a shape outside any classified element is its own.
    fn whose(&mut self, node: &'a Composed, name: &str, tree: &str, here: &Here<'a>) -> Rc<Element> {
        match &here.element {
            Some(element) => element.clone(),
            None => self.element(node, name, "", tree, None),
        }
    }

    /// The layer of an element, with its properties in it.
    fn layer(&mut self, element: &Element, rgba: [u8; 4]) -> &mut Layer {
        let at = match element.drawn.get() {
            Some((at, _)) => at,
            None => {
                let key = element.layer.clone().unwrap_or_else(|| {
                    let hidden = helper(&element.class);
                    (hidden, if hidden { format!("Helpers: {}", element.class) } else { element.class.clone() })
                });
                let at = match self.index.get(&key) {
                    Some(at) => *at,
                    None => {
                        self.out.layers.push(Layer {
                            name: key.1.clone(),
                            color: [rgba[0], rgba[1], rgba[2]].map(|v| v as f32 / 255.0),
                            colors: Some(Vec::new()),
                            hidden: key.0,
                            ..Layer::default()
                        });
                        self.index.insert(key, self.out.layers.len() - 1);
                        self.out.layers.len() - 1
                    }
                };
                let layer = &mut self.out.layers[at];
                element.drawn.set(Some((at, layer.props.len())));
                layer.props.push((element.id, element.props.clone()));
                if let Some(wall) = element.wall.as_ref().and_then(|wall| serde_json::from_value(wall.clone()).ok()) {
                    self.out.walls.insert(element.id, wall);
                }
                at
            }
        };
        &mut self.out.layers[at]
    }

    /// The colour a shape gives each of its points: one for every point, or (as they are written
    /// now) one for so many points on.
    fn colours(&mut self, shape: &Shape, place: &str) -> Option<Vec<[u8; 4]>> {
        let points = shape.points.len();
        let byte = |c: &[f64]| -> Option<[u8; 4]> { c.iter().all(|v| (0.0..=255.0).contains(v)).then(|| std::array::from_fn(|k| c[k] as u8)) };
        let colours: Option<Vec<[u8; 4]>> = if shape.rgba.len() == points {
            shape.rgba.iter().map(|c| byte(c)).collect()
        } else {
            let enough = shape.runs.iter().map(|run| run[0]).sum::<f64>() == points as f64 && shape.runs.iter().all(|run| run[0] >= 0.0 && run[0].fract() == 0.0);
            enough.then(|| shape.runs.iter().map(|run| Some(std::iter::repeat_n(byte(&run[1..])?, run[0] as usize))).collect::<Option<Vec<_>>>()).flatten().map(|runs| runs.into_iter().flatten().collect())
        };
        if colours.is_none() && !(shape.rgba.is_empty() && shape.runs.is_empty()) {
            self.notes.say(&notes::COLOURS, place);
        }
        colours
    }

    /// What the `points` points of the mesh of `node` show of images, and these: as
    /// [`Texturing`] has them.
    fn texturing(&mut self, node: &'a Composed, points: usize, place: &str) -> Option<Texturing> {
        let (vertices, paths) = surface::vertices_of(node.attribute(surface::TEXTURING)?).filter(|(vertices, _)| vertices.len() == points).or_else(|| {
            self.notes.say(&notes::IMAGE, place);
            None
        })?;
        let tree = self.tree;
        // (one that cannot be read is not shown, the others are)
        let images: Vec<Option<Arc<TextureImage>>> = paths.into_iter().map(|path| {
            let notes = &mut *self.notes;
            self.images.entry(path).or_insert_with(|| {
                let read = tree.node(path).and_then(|node| surface::image_of(node.attribute(surface::IMAGE)?)).map(Arc::new);
                if read.is_none() {
                    notes.say(&notes::IMAGE, path);
                }
                read
            }).clone()
        }).collect();
        let mut own = Texturing::default();
        let at: Vec<u16> = images.iter().map(|image| image.as_ref().map_or(0, |image| surface::place_of(&mut own.images, image))).collect();
        let place = |k: u16| usize::from(k).checked_sub(1).and_then(|k| at.get(k)).copied().unwrap_or(0);
        own.vertices = vertices.into_iter().map(|v: TexVertex| TexVertex { image: v.image.map(place), ..v }).collect();
        (!own.images.is_empty()).then_some(own)
    }

    fn mesh(&mut self, mesh: &Shape, node: &'a Composed, name: &str, tree: &str, here: &Here<'a>) {
        if mesh.points.is_empty() || mesh.indices.is_empty() {
            return;
        }
        let points: Vec<DVec3> = mesh.points.iter().map(|p| here.world.transform_point3(*p)).collect();
        let place = node.source.as_deref().unwrap_or(tree);
        let colours = self.colours(mesh, place);
        let texturing = self.texturing(node, points.len(), place);
        // the place of each of its images among those of the layer
        let mut images: Vec<u16> = Vec::new();
        // one for every point, or one for every corner of every face
        let (points_n, corners_n) = (mesh.points.len(), mesh.indices.len());
        let by_corner = mesh.normals.len() == corners_n && mesh.normals.len() != points_n;
        let normals: Vec<DVec3> = if mesh.normals.len() == points_n || by_corner {
            let turned = DMat3::from_mat4(here.world).inverse().transpose();
            mesh.normals.iter().map(|n| (turned * *n).normalize_or_zero()).collect()
        } else {
            if !mesh.normals.is_empty() {
                self.notes.say(&notes::NORMALS, place);
            }
            Vec::new()
        };
        let all;
        let counts = if mesh.counts.is_empty() {
            all = vec![3i64; mesh.indices.len().div_ceil(3)];
            &all
        } else {
            &mesh.counts
        };
        let holes: HashSet<i64> = mesh.holes.iter().copied().collect();
        let element = self.whose(node, name, tree, here);
        let rgba = to_rgba(here.color.unwrap_or([DEFAULT_COLOR[0], DEFAULT_COLOR[1], DEFAULT_COLOR[2], 1.0]));
        let flip = (here.world.determinant() < 0.0) != mesh.clockwise;
        let (mut start, mut wrong, mut drawn) = (0usize, 0usize, 0usize);
        let mut short = false;
        let (mut p, mut threes) = (Vec::new(), Vec::new());
        'faces: for (face, &count) in counts.iter().enumerate() {
            let corners = usize::try_from(count).ok().and_then(|count| mesh.indices.get(start..start.checked_add(count)?));
            let Some(corners) = corners else {
                // (where the next face begins is not known either)
                short = true;
                break;
            };
            let from = start;
            start += corners.len();
            if holes.contains(&(face as i64)) {
                continue;
            }
            p.clear();
            p.extend(corners.iter().filter_map(|&i| points.get(usize::try_from(i).ok()?).copied()).filter(|p| p.as_vec3().is_finite()));
            if p.len() != corners.len() {
                wrong += 1;
                continue;
            }
            triangles(&p, &mut threes);
            for &t in &threes {
                let t = if flip { [t[0], t[2], t[1]] } else { t };
                let [a, b, c] = t.map(|j| p[j]);
                let flat = (b - a).cross(c - a).normalize_or_zero();
                if flat == DVec3::ZERO {
                    continue;
                }
                if self.room == 0 {
                    self.notes.say(&notes::MANY, place);
                    break 'faces;
                }
                self.room -= 1;
                drawn += 1;
                let layer = self.layer(&element, rgba);
                if let Some(own) = &texturing {
                    let count = layer.vertex_count();
                    let all = layer.texturing.get_or_insert_default();
                    if images.is_empty() {
                        images = own.images.iter().map(|image| surface::place_of(&mut all.images, image)).collect();
                    }
                    // (what came before it without images shows none)
                    all.vertices.resize(count, TexVertex::default());
                    all.vertices.extend(t.map(|j| {
                        let shown = own.vertices[corners[j] as usize];
                        TexVertex { image: shown.image.map(|k| usize::from(k).checked_sub(1).map_or(0, |k| images[k])), ..shown }
                    }));
                }
                for j in t {
                    let own = normals.get(if by_corner { from + j } else { corners[j] as usize }).copied().filter(|n| n.is_finite() && *n != DVec3::ZERO);
                    layer.indices.push(layer.vertex_count() as u32);
                    layer.positions.extend(p[j].as_vec3().to_array());
                    layer.normals.extend(own.unwrap_or(flat).as_vec3().to_array());
                    layer.colors.get_or_insert_default().push(colours.as_ref().map_or(rgba, |c| c[corners[j] as usize]));
                }
            }
        }
        if short || (self.room > 0 && start != mesh.indices.len()) {
            self.notes.say(&notes::COUNTS, place);
        }
        self.notes.count(&notes::FACES, wrong, place);
        if drawn > 0 {
            let layer = self.layer(&element, rgba);
            let first = (layer.indices.len() - 3 * drawn) as u32;
            note_range(&mut layer.elements, element.id, first, 3 * drawn as u32);
        }
    }

    /// Curves: lines through the points of each.
    fn curves(&mut self, curves: &Shape, node: &'a Composed, name: &str, tree: &str, here: &Here<'a>) {
        let place = node.source.as_deref().unwrap_or(tree);
        let all;
        let counts = if curves.counts.is_empty() {
            all = vec![curves.points.len() as i64];
            &all
        } else {
            &curves.counts
        };
        let mut lines: Vec<[DVec3; 2]> = Vec::new();
        // the points each line runs between, for their colours
        let mut ends: Vec<[usize; 2]> = Vec::new();
        let mut start = 0usize;
        for &count in counts {
            let Some(points) = usize::try_from(count).ok().and_then(|count| curves.points.get(start..start.checked_add(count)?)) else {
                self.notes.say(&notes::COUNTS, place);
                break;
            };
            for (k, w) in points.windows(2).enumerate() {
                let line = [w[0], w[1]].map(|p| here.world.transform_point3(p));
                if line.iter().all(|p| p.as_vec3().is_finite()) {
                    lines.push(line);
                    ends.push([start + k, start + k + 1]);
                }
            }
            start += points.len();
        }
        let colours = self.colours(curves, place);
        lines.truncate(self.room);
        self.room -= lines.len();
        if lines.is_empty() {
            return;
        }
        let element = self.whose(node, name, tree, here);
        let rgba = here.color.map_or([38, 38, 38, 255], to_rgba);
        let layer = self.layer(&element, rgba);
        let first = layer.lines.len() as u32;
        for (p, at) in lines.iter().flatten().zip(ends.iter().flatten()) {
            layer.lines.push(layer.vertex_count() as u32);
            layer.positions.extend(p.as_vec3().to_array());
            layer.normals.extend([0.0; 3]);
            layer.colors.get_or_insert_default().push(colours.as_ref().map_or(rgba, |c| c[*at]));
        }
        note_range(&mut layer.line_elements, element.id, first, 2 * lines.len() as u32);
    }

    fn pcd(&mut self, cloud: &Value, node: &Composed, name: &str, here: &Here) {
        let (origin, layers) = match pcd(cloud, name) {
            Ok(read) => read,
            Err(why) => return self.notes.say(&notes::CLOUD, &format!("{}: {why}", node.source.as_deref().unwrap_or(name))),
        };
        for layer in &layers {
            let points: Vec<DVec3> = layer.positions.as_chunks::<3>().0.iter().map(|p| origin + glam::Vec3::from_array(*p).as_dvec3()).collect();
            self.cloud(&points, layer.colors.clone().unwrap_or_default(), node, name, here);
        }
    }

    fn cloud(&mut self, points: &[DVec3], colours: Vec<[u8; 4]>, node: &Composed, name: &str, here: &Here) {
        let points = &points[..points.len().min(self.room)];
        self.room -= points.len();
        if points.is_empty() {
            return;
        }
        let base = to_rgba(here.color.unwrap_or([0.2, 0.2, 0.2, 1.0]));
        // (one the suite wrote says what it is called: not after the building it hangs under)
        let said = node.attribute("o3v::layer");
        let called = said.and_then(|l| l["name"].as_str());
        let label = called.unwrap_or_else(|| here.element.as_ref().map_or(name, |e| e.class.as_str()));
        let splats = node.attribute(surface::SPLATS).and_then(|value| {
            let read = surface::splats_of(value, points.len(), DMat3::from_mat4(here.world)).filter(|_| points.iter().all(|p| here.world.transform_point3(*p).as_vec3().is_finite()));
            if read.is_none() {
                self.notes.say(&notes::SPLATS, node.source.as_deref().unwrap_or(name));
            }
            read
        });
        // the splats of a scene are a layer by themselves, whatever else has its name
        let mut key = label.to_string();
        while self.clouds.get(&key).is_some_and(|other| splats.is_some() || other.splats.is_some()) {
            key.push(' ');
        }
        // (and whether it showed)
        let hidden = said.is_some_and(|l| l["hidden"] == true);
        let layer = self.clouds.entry(key).or_insert_with(|| {
            let color = [base[0], base[1], base[2]].map(|v| v as f32 / 255.0);
            Layer { name: format!("Point cloud: {label}"), color, colors: Some(Vec::new()), points: true, hidden, ..Layer::default() }
        });
        // several of one name are one layer: that shows when one of them does
        layer.hidden &= hidden;
        for (i, p) in points.iter().enumerate() {
            let p = here.world.transform_point3(*p).as_vec3();
            if !p.is_finite() {
                continue;
            }
            layer.positions.extend(p.to_array());
            layer.colors.get_or_insert_default().push(colours.get(i).copied().unwrap_or(base));
        }
        if let Some((splats, opacity)) = splats {
            layer.colors.get_or_insert_default().iter_mut().zip(opacity).for_each(|(colour, opacity)| colour[3] = opacity);
            layer.splats = Some(Arc::new(splats));
        }
    }

    pub fn finish(mut self) -> Drawn {
        for element in std::mem::take(&mut self.bound) {
            let materials = element.materials.take();
            materials.iter().for_each(|name| self.given.material(element.id as u32, name));
            if let Some((_, props)) = element.drawn.get().and_then(|(at, row)| self.out.layers[at].props.get_mut(row)) {
                // (its properties are an object that holds its name at least)
                props.truncate(props.len() - 1);
                props.push_str(&format!(",\"Material\":{}}}", Value::from(materials.join(", "))));
            }
        }
        // the groups: elements of the tree themselves, or nodes beside it
        let mut numbers: HashMap<&str, u32> = HashMap::new();
        for (element, path) in std::mem::take(&mut self.grouped) {
            let group = match self.of_node.get(path).and_then(|all| all.first()) {
                Some(group) => *group,
                None => {
                    let Some(node) = self.tree.node(path) else {
                        self.notes.say(&notes::UNKNOWN, path);
                        continue;
                    };
                    let given = &mut self.given;
                    *numbers.entry(path).or_insert_with(|| {
                        let number = given.number();
                        let name = own_name(node).unwrap_or_else(|| path.to_string());
                        given.object(number, [("Class", node.class().unwrap_or("IfcSystem")), ("Name", name.as_str())]);
                        number
                    })
                }
            };
            self.given.part_of(element, Part::Group, group);
        }
        for (group, path) in std::mem::take(&mut self.members) {
            for &element in self.of_node.get(path).into_iter().flatten().filter(|element| **element != group) {
                self.given.part_of(element, Part::Group, group);
            }
        }
        let mut layers = std::mem::take(&mut self.out.layers);
        let mut sorted: Vec<Layer> = self.index.values().map(|at| std::mem::take(&mut layers[*at])).collect();
        if sorted.iter().all(|l| l.hidden) {
            // a file of only spaces or openings: show them
            sorted.iter_mut().for_each(|l| l.hidden = false);
        }
        for layer in &mut sorted {
            let count = layer.vertex_count();
            if let Some(texturing) = &mut layer.texturing {
                texturing.vertices.resize(count, TexVertex::default());
            }
            // one opaque colour for the whole layer: no vertex colours
            let single = layer.colors.as_ref().and_then(|c| c.windows(2).all(|w| w[0] == w[1]).then(|| c.first().copied()).flatten());
            if let Some(c) = single.filter(|c| c[3] == 255) {
                layer.color = [c[0], c[1], c[2]].map(|v| v as f32 / 255.0);
                layer.colors = None;
            }
        }
        if sorted.is_empty() && self.clouds.values().all(|l| l.hidden) {
            // a file of nothing but hidden clouds: show them
            self.clouds.values_mut().for_each(|l| l.hidden = false);
        }
        sorted.extend(self.clouds.into_values());
        self.out.layers = sorted;
        self.out.facts = self.given.finish();
        self.out
    }
}

/// The point cloud of a `pcd::base64` attribute, and the point its layers are relative to: far
/// coordinates are moved to an origin of the cloud's own, which it says.
fn pcd(cloud: &Value, name: &str) -> Result<(DVec3, Vec<Layer>), String> {
    let data = ["data", "base64", "content"].iter().find_map(|key| cloud.get(key)).unwrap_or(cloud);
    let text = data.as_str().ok_or("no text")?;
    let loaded = PcdLoader.load_with(&Source::Bytes { name: format!("{name}.pcd"), data: Arc::new(base64(text)) }, &Default::default())?;
    let origin: Vec<f64> = super::super::pointcloud::origin_of(&loaded.project.info).map(|o| o.split(',').filter_map(|v| v.trim().parse().ok()).collect()).unwrap_or_default();
    Ok((if let [x, y, z] = origin[..] { DVec3::new(x, y, z) } else { DVec3::ZERO }, loaded.layers))
}

/// Adds the range of an element in a layer to the one before where they join.
fn note_range(ranges: &mut Vec<(u64, u32, u32)>, id: u64, first: u32, count: u32) {
    match ranges.last_mut() {
        Some(last) if last.0 == id && last.1 + last.2 == first => last.2 += count,
        _ => ranges.push((id, first, count)),
    }
}
