//! IFC5 / IFCX (`.ifcx`), the native file of the project document: the model as IfcX nodes
//! (a project, a building, its storeys from the document's levels, and one node per element
//! with its class, name, properties, colour and triangle mesh), and the document's floor
//! plans, sections, elevations and sheets as `o3v::` nodes, which the IFCX reader gives back to
//! the document. Coordinates are the model's (metres, Z up); an element under a storey is
//! placed relative to it, as the storey's transform moves its children.
//!
//! What is written here is a file of its own, with a new header (its version, author and time).
//! A project that was opened from an IFCX file is saved into that file by [`super::ifcx_keep`],
//! which keeps what others wrote in it.

use super::Writer;
use crate::document::{uuid, Document};
use crate::model::Model;
use crate::scene::members;
use crate::units::{UnitKey, UnitKeySet};
use bim_library::schema::{class_value, property_value, without_nulls};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::Path;

pub const COMPONENTS: &str = "openaec::componentData";
pub struct IfcxWriter;

impl Writer for IfcxWriter {
    fn name(&self) -> &'static str {
        "IFC5 (IFCX)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["ifcx"]
    }

    fn mime(&self) -> &'static str {
        "application/json"
    }

    fn write(&self, model: &Model, document: &Document, file_name: &str, mut out: &mut dyn Write) -> io::Result<()> {
        write(model, document, file_name, &mut out)
    }
}

/// Property keys that are written as their own attributes, not as properties.
const OWN_KEYS: [&str; 10] = ["Name", "name", "IfcType", "Class", "class", "Path", "Id", DEFINITION, DERIVED, super::ifc::NLSFB];

/// The property of a modelled element that holds its definitions (a JSON array: the element's
/// and its connections'); written as the node's [`MODEL_ELEMENT`] attribute, from which the
/// reader gives the elements back.
pub const DEFINITION: &str = "OpenAEC_definition";
/// The attribute that holds a modelled element's definitions (a JSON array: the element's and its
/// connections'): what the suite needs to rebuild it. It replaces `openaec::element`, a name
/// IFCX Explorer uses for a description of an element.
pub const MODEL_ELEMENT: &str = "openaec::obs::modelElement";
/// The name [`MODEL_ELEMENT`] replaces: still read, never written.
pub const LEGACY_ELEMENT: &str = "openaec::element";

/// The axis, layers and openings of a source wall before adoption.
pub const SOURCE_WALL: &str = "openaec::sourceWall";
/// The attribute of a wall's node that says how it is built: its axis, base and height, with
/// units and the frame they are in. Written beside [`MODEL_ELEMENT`] for readers that do not know
/// the suite's model; the suite rebuilds an element from its model element alone.
pub const WALL_DEFINITION: &str = "openaec::wallDefinition";
/// The attribute of a layer set's node: an ordered set of layers, each a material and a
/// thickness, that walls and slabs of the same build-up share.
pub const MATERIAL_LAYERS: &str = "openaec::materialLayers";
/// The attribute of a wall's or slab's node that says how it uses a layer set: which one, from
/// what reference, in which direction and how far offset from it.
pub const LAYER_SET_USAGE: &str = "openaec::materialLayerSetUsage";
/// The attribute of a wall's or slab's node that names its layer set, as the shared schema has it.
pub const LAYER_SET: &str = "openaec::materialLayerSet";

/// The attributes an element's definitions give besides [`MODEL_ELEMENT`] (its [`WALL_DEFINITION`]
/// and its [`LAYER_SET_USAGE`]), and the node of the layer set it uses ([`MATERIAL_LAYERS`]) as
/// (path, node, the keys of its materials), for the file named `file_name`.
#[allow(clippy::type_complexity)]
fn shape_attributes(definition: &Value, file_name: &str) -> (Vec<(&'static str, Value)>, Option<(String, Value, Vec<String>)>) {
    use bim_core::element::PlanarForm;
    let mut attributes = Vec::new();
    let Some(element) = definition.as_array().and_then(|all| all.first()).and_then(|e| serde_json::from_value::<bim_core::Element>(e.clone()).ok()) else { return (attributes, None) };
    let bim_core::Shape::Planar(p) = element.shape_in_project(&bim_core::TileGrid::default()) else { return (attributes, None) };
    let plan = |v: glam::DVec2| json!([v.x, v.y]);
    let wall = matches!(p.form, PlanarForm::Wall { .. });
    if let PlanarForm::Wall { start, end, base, height } = &p.form {
        attributes.push((WALL_DEFINITION, json!({"kind": "straight", "unit": "m", "frame": "project", "axis": {"start": plan(*start), "end": plan(*end)}, "base": base, "height": height, "thickness": p.total_thickness()})));
    }
    let Some(build_up) = p.build_up.as_ref().filter(|_| wall || matches!(p.form, PlanarForm::Slab { .. })) else { return (attributes, None) };
    let layers: Vec<Value> = build_up.layers.iter().map(|l| json!({"material": bim_library::ifcx::material_path(&l.material), "thicknessM": l.thickness, "cavity": l.cavity})).collect();
    // one node per distinct set: the same build-up with other layers is another set
    let path = uuid(&format!("{file_name}/materialLayers/{}/{}", build_up.id, Value::Array(layers.clone())));
    let (reference, direction) = if wall { ("axis", "right-to-left") } else { ("top", "downward") };
    attributes.push((LAYER_SET_USAGE, json!({"layerSet": path, "reference": reference, "direction": direction, "offset": 0.0, "unit": "m", "thickness": build_up.thickness()})));
    attributes.push((LAYER_SET, path.clone().into()));
    let node = json!({"path": path, "attributes": {MATERIAL_LAYERS: {"name": build_up.id, "layers": layers}}});
    (attributes, Some((path, node, build_up.layers.iter().map(|l| l.material.clone()).collect())))
}

/// Whether an attribute holds elements this suite modelled (one, or an array of the element and
/// its connections). IFCX Explorer writes a description under the legacy name (its category,
/// materials, storey): that node is drawn from its mesh as any other.
pub fn modelled(definition: &Value) -> bool {
    let element = |v: &Value| serde_json::from_value::<bim_core::Element>(v.clone()).is_ok();
    match definition {
        Value::Array(all) => !all.is_empty() && all.iter().all(element),
        one => element(one),
    }
}

/// What a node holds as its modelled element, whatever it holds: its [`MODEL_ELEMENT`], else its
/// [`LEGACY_ELEMENT`] (for the files of a project kept in Git, where a layer's node is read as it
/// stands; see [`super::variants`]).
pub fn element_attribute<'a>(attribute: impl Fn(&str) -> Option<&'a Value>) -> Option<&'a Value> {
    [MODEL_ELEMENT, LEGACY_ELEMENT].into_iter().find_map(attribute)
}

/// The definitions a node holds: its [`MODEL_ELEMENT`], else its [`LEGACY_ELEMENT`] where that
/// holds modelled elements. `attribute` gives a node's attribute by name (none where absent or null).
pub fn model_element<'a>(attribute: impl Fn(&str) -> Option<&'a Value>) -> Option<&'a Value> {
    [MODEL_ELEMENT, LEGACY_ELEMENT].into_iter().filter_map(attribute).find(|d| modelled(d))
}
/// The property of an element the modelled project makes by itself from its other elements (a
/// space, from its walls): written as the node's `openaec::derived` attribute, by which the
/// reader leaves its mesh out, the project making it again.
pub const DERIVED: &str = "OpenAEC_derived";
/// The attribute of the node that holds the names given to a modelled project's spaces.
pub const ROOMS: &str = "openaec::rooms";

/// The attribute of the node that holds a model's groups: each with its id, its name, the ids
/// of its elements, and for an assembly its mark (see `bim_core::group`). The reader gives it
/// back among the project's definitions, under this key.
pub const GROUPS: &str = "openaec::groups";
/// The attribute of the node that holds the numberings kept with a modelled project (see
/// `bim_core::numbering`); the reader gives it back among the project's definitions.
pub const NUMBERINGS: &str = "openaec::numberings";
/// The attribute of the node that holds what the user says of the systems of the building
/// services (see `bim_core::service_system`); the reader gives it back the same way.
pub const SYSTEMS: &str = "openaec::systems";
/// The attribute of the node that holds a modelled project's design options and variants (see
/// `bim_core::options`); the reader gives it back among the project's definitions, under this key.
pub const OPTIONS: &str = "openaec::options";
/// The attribute that marks the file of a design option of a project kept in Git (see
/// [`super::variants`]): the project's base file, the option's id and its name.
pub const OPTION_LAYER: &str = "openaec::option";
/// The attribute that marks the file of a variant of a project kept in Git: the project's base
/// file, the variant's name and its options.
pub const VARIANT: &str = "openaec::variant";

/// The attribute of the site's node that holds its reference height: the height of the project's
/// zero level above NAP, in metres.
pub const SITE_ELEVATION: &str = "bsi::ifc::prop::RefElevation";

/// The attribute of a grid line's node that holds its definition: its name and its ends in plan
/// (`start`, `end`: x, y in metres). The reader gives it back among the project's definitions,
/// under this key.
pub const GRID: &str = "openaec::grid";

/// The key the reader gives a file's library back under, among the project's definitions: the
/// materials and types of its `openaec::material`, `openaec::buildup`, `openaec::lineartype` and
/// `openaec::systemtype` nodes (see `bim_library::ifcx`).
pub const LIBRARY: &str = "openaec::library";
/// The phase an element is made in (`made`) and the one it goes in (`demolished`), as the parts of
/// the library say it: by the name of a phase, or by the work ([`crate::document::phases::CUT_OFF`]).
pub const LIBRARY_PHASE: &str = "openaec::library::phase";

/// The key the reader gives a file's drawing standard back under, among the project's
/// definitions: the nodes of its kinds of drawing and their settings (see `bim_library::drawing`).
pub const STANDARDS: &str = "openaec::drawing::standards";
/// The key under which a file's house style comes back, as the reader read it.
pub const HOUSE: &str = "openaec::housestyle::held";

/// The path of the node of every element written in a file of `model`, by (layer, element id; a
/// layer without elements is `u64::MAX`). An element read from an IFCX file keeps the path of its
/// node there (its `Id`, with its `Path`); any other gets one made from its number alone, not
/// from the name of the file or the place of its layer: so that saving under another name, or
/// with the layers in another order, leaves every path where it was, and what refers to an
/// element (a view that hides it) still finds it. No two elements share a path.
pub fn element_paths(model: &Model) -> HashMap<(usize, u64), String> {
    let mut paths: HashMap<(usize, u64), String> = HashMap::new();
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut nodes: Vec<(usize, u64)> = Vec::new();
    for (li, layer) in model.layers.iter().enumerate().filter(|(_, l)| !l.points) {
        if layer.elements.is_empty() {
            nodes.push((li, u64::MAX));
        }
        let mut seen = std::collections::HashSet::new();
        nodes.extend(layer.elements.iter().filter(|e| seen.insert(e.0)).map(|e| (li, e.0)));
    }
    // first the paths the file already gave
    let mut kept: HashMap<u64, String> = HashMap::new();
    for &(li, id) in nodes.iter().filter(|n| n.1 != u64::MAX) {
        let given = model.project.authored_paths.get(&id).cloned().or_else(|| model.props.get(&id).and_then(|json| serde_json::from_str::<Value>(json).ok()).and_then(|props| {
            props.get("Path")?;
            props.get("Id")?.as_str().filter(|p| !p.is_empty()).map(str::to_string)
        }));
        let Some(given) = given else { continue };
        // an element drawn on several layers has its first node there; the others derive from it
        let path = if kept.contains_key(&id) { uuid(&format!("{given}/layer/{li}")) } else { given.clone() };
        if taken.insert(path.clone()) {
            kept.entry(id).or_insert(given);
            paths.insert((li, id), path);
        }
    }
    // then the new ones
    let mut first: std::collections::HashSet<u64> = std::collections::HashSet::new();
    for &(li, id) in &nodes {
        if paths.contains_key(&(li, id)) {
            continue;
        }
        let seed = if id == u64::MAX {
            format!("element/layer/{li}")
        } else if first.insert(id) {
            format!("element/{id}")
        } else {
            format!("element/{li}/{id}")
        };
        let mut path = uuid(&seed);
        let mut n = 1;
        while !taken.insert(path.clone()) {
            n += 1;
            path = uuid(&format!("{seed}/{n}"));
        }
        paths.insert((li, id), path);
    }
    paths
}

/// The mesh of the triangles `indices` of `layer`: their own vertices numbered from 0, the faces
/// over them, and the mean colour of the vertices where the layer colours them.
#[allow(clippy::type_complexity)]
fn mesh_of(layer: &crate::model::Layer, indices: &[u32]) -> (Vec<[f32; 3]>, Vec<u32>, Option<[f64; 4]>, Vec<[u8; 4]>) {
    // a corner is one point however many faces meet in it: a reader finds their normals itself
    let mut number: HashMap<([u32; 3], Option<[u8; 4]>), u32> = HashMap::new();
    let mut points: Vec<[f32; 3]> = Vec::new();
    let mut faces: Vec<u32> = Vec::with_capacity(indices.len());
    let mut colour = [0u64; 4];
    let mut colours = Vec::new();
    for &k in indices {
        let p = &layer.positions[k as usize * 3..k as usize * 3 + 3];
        let p = [p[0], p[1], p[2]];
        let c = layer.colors.as_ref().and_then(|c| c.get(k as usize)).copied();
        let n = *number.entry((p.map(f32::to_bits), c)).or_insert_with(|| {
            points.push(p);
            if let Some(c) = c {
                colours.push(c);
                (0..4).for_each(|i| colour[i] += c[i] as u64);
            }
            points.len() as u32 - 1
        });
        faces.push(n);
    }
    let n = number.len().max(1) as f64;
    let colour = layer.colors.is_some().then(|| colour.map(|c| c as f64 / n / 255.0));
    if colours.len() != points.len() || colours.windows(2).all(|pair| pair[0] == pair[1]) {
        colours.clear();
    }
    (points, faces, colour, colours)
}

/// Whether element `id` is one the Modeller made: its definition is in its properties.
fn made_here(model: &Model, id: u64) -> bool {
    model.props.get(&id).is_some_and(|json| json.contains(DEFINITION))
}

/// The triangles of `ranges` (a layer, the first index, the index count) as one layer.
fn joined(model: &Model, ranges: &[(usize, u32, u32)]) -> crate::model::Layer {
    let mut out = crate::model::Layer::default();
    let colours = out.colors.insert(Vec::new());
    for &(li, first, count) in ranges {
        let layer = &model.layers[li];
        let mut number: HashMap<u32, u32> = HashMap::new();
        for &k in layer.indices.get(first as usize..(first + count) as usize).unwrap_or_default() {
            let n = *number.entry(k).or_insert_with(|| {
                out.positions.extend_from_slice(&layer.positions[k as usize * 3..k as usize * 3 + 3]);
                let own = layer.color.map(|c| (c * 255.0).round() as u8);
                colours.push(layer.colors.as_ref().and_then(|c| c.get(k as usize)).copied().unwrap_or([own[0], own[1], own[2], 255]));
                colours.len() as u32 - 1
            });
            out.indices.push(n);
        }
    }
    out
}

/// `v` as the shortest number that is read back as the same one: `-0.26`, where the number itself
/// written out in full is `-0.25999999046325684`.
fn short(v: f32) -> f64 {
    v.to_string().parse().unwrap_or(f64::from(v))
}

/// The colours of a mesh's points, as rows of how many points on have a colour and that colour's
/// four numbers.
pub(crate) const COLOUR_RUNS: &str = "openaec::vertexRGBARuns";

fn runs(colours: &[[u8; 4]]) -> Vec<[u32; 5]> {
    let mut runs: Vec<[u32; 5]> = Vec::new();
    for c in colours {
        let [r, g, b, a] = c.map(u32::from);
        match runs.last_mut() {
            Some([n, x, y, z, w]) if [*x, *y, *z, *w] == [r, g, b, a] => *n += 1,
            _ => runs.push([1, r, g, b, a]),
        }
    }
    runs
}

/// The mesh of a node, kept as it is until it is written: as a JSON value its numbers take ten
/// times the memory, more than there is for a large model.
pub(super) struct MeshData {
    pub points: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub colours: Vec<[u8; 4]>,
}

impl MeshData {
    /// What it holds, in a word: the same for two meshes only when every number of them is.
    pub(super) fn content(&self) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let half = |salt: u8| {
            let mut h = DefaultHasher::new();
            salt.hash(&mut h);
            self.points.iter().for_each(|p| p.map(f32::to_bits).hash(&mut h));
            self.indices.hash(&mut h);
            self.colours.hash(&mut h);
            h.finish()
        };
        format!("{:016x}{:016x}", half(1), half(2))
    }

    fn value(self) -> Value {
        let points: Vec<[f64; 3]> = self.points.into_iter().map(|p| p.map(short)).collect();
        let mut mesh = json!({"points":points, "faceVertexIndices":self.indices});
        if !self.colours.is_empty() {
            mesh[COLOUR_RUNS] = json!(runs(&self.colours));
        }
        mesh
    }
}

impl serde::Serialize for MeshData {
    // as its value is written, number for number
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("faceVertexIndices", &self.indices)?;
        if !self.colours.is_empty() {
            map.serialize_entry(COLOUR_RUNS, &runs(&self.colours))?;
        }
        map.serialize_entry("points", &self.points)?;
        map.end()
    }
}

/// The one key of what stands in the graph for a mesh: its place among the meshes beside it.
const MESH_AT: &str = "\0mesh";

/// The meshes of a graph beside it.
#[derive(Default)]
pub(super) struct Meshes(Vec<MeshData>);

impl Meshes {
    fn keep(&mut self, points: Vec<[f32; 3]>, indices: Vec<u32>, colours: Vec<[u8; 4]>) -> Value {
        self.keep_mesh(MeshData { points, indices, colours })
    }

    pub(super) fn keep_mesh(&mut self, mesh: MeshData) -> Value {
        self.0.push(mesh);
        json!({ MESH_AT: self.0.len() - 1 })
    }

    fn of(value: &Value) -> Option<usize> {
        value.as_object().filter(|m| m.len() == 1)?.get(MESH_AT)?.as_u64().map(|k| k as usize)
    }

    /// The mesh `value` stands for, taken out; none where it stands for no mesh.
    pub(super) fn take(&mut self, value: &Value) -> Option<MeshData> {
        let k = Self::of(value)?;
        Some(std::mem::replace(self.0.get_mut(k)?, MeshData { points: Vec::new(), indices: Vec::new(), colours: Vec::new() }))
    }

    /// Puts every mesh in its place in `value`.
    pub(super) fn fill(&mut self, value: &mut Value) {
        if let Some(k) = Self::of(value) {
            let mesh = std::mem::replace(&mut self.0[k], MeshData { points: Vec::new(), indices: Vec::new(), colours: Vec::new() });
            *value = mesh.value();
            return;
        }
        match value {
            Value::Array(of) => of.iter_mut().for_each(|v| self.fill(v)),
            Value::Object(of) => of.values_mut().for_each(|v| self.fill(v)),
            _ => {}
        }
    }
}

/// A part of the graph, written with the meshes in their places.
struct Written<'a>(&'a Value, &'a Meshes);

impl serde::Serialize for Written<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let Written(value, meshes) = self;
        if let Some(mesh) = Meshes::of(value).and_then(|k| meshes.0.get(k)) {
            return mesh.serialize(s);
        }
        match value {
            Value::Array(of) => s.collect_seq(of.iter().map(|v| Written(v, meshes))),
            Value::Object(of) => s.collect_map(of.iter().map(|(k, v)| (k, Written(v, meshes)))),
            other => other.serialize(s),
        }
    }
}

/// Writes the model and its document as an IFCX file named `file_name`.
pub fn write(model: &Model, document: &Document, file_name: &str, out: &mut impl Write) -> io::Result<()> {
    if super::source::is_archive(Path::new(file_name)) {
        return Err(io::Error::other("Use a new .ifcx name for the editable project"));
    }
    let mut meshes = Meshes::default();
    let graph = graph(model, document, file_name, false, &mut meshes);
    // its header and imports before its nodes, as [`bim_library::schema::Ordered`] has them
    for (i, part) in bim_library::schema::PARTS.into_iter().enumerate() {
        write!(out, "{}\"{part}\":", if i == 0 { "{" } else { "," })?;
        serde_json::to_writer(&mut *out, &Written(&graph[part], &meshes)).map_err(io::Error::other)?;
    }
    out.write_all(b"}")
}

/// The path of the node of element `id` of the project whose base file is named `file_name`, in
/// whichever of its files the element is written: the same in its base file and in the file of a
/// design option, whatever its layer (see [`write_value`]).
pub fn stable_element_path(file_name: &str, id: u64) -> String {
    uuid(&format!("{file_name}/element/{id}"))
}

/// The path of the node of a layer's element: its one of `paths` ([`element_paths`]), or with
/// `stable` for an element [`stable_element_path`].
fn node_path(paths: &HashMap<(usize, u64), String>, file_name: &str, layer: usize, id: u64, stable: bool) -> String {
    if stable && id != u64::MAX {
        stable_element_path(file_name, id)
    } else {
        paths.get(&(layer, id)).cloned().unwrap_or_else(|| uuid(&format!("element/{layer}/{id}")))
    }
}

/// The IFCX file of the model and its document, named `file_name`, as JSON. With `stable`, the
/// node of an element is named by its id alone ([`stable_element_path`]), not by its layer too:
/// so it keeps its path when another file of the project (a design option) holds it, or when the
/// layers come in another order.
pub fn write_value(model: &Model, document: &Document, file_name: &str, stable: bool) -> Value {
    let mut meshes = Meshes::default();
    let mut graph = graph(model, document, file_name, stable, &mut meshes);
    meshes.fill(&mut graph);
    graph
}

/// That file with its meshes beside it.
pub(super) fn graph(model: &Model, document: &Document, file_name: &str, stable: bool, meshes: &mut Meshes) -> Value {
    let stem = Path::new(file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let project = uuid(&format!("{file_name}/project"));
    let building = uuid(&format!("{file_name}/building"));
    let paths = element_paths(model);
    let levels = document.levels();
    let mut data: Vec<Value> = Vec::new();
    // the meshes of modelled elements: equal ones are written once (not where the nodes of two
    // files are compared or laid over each other, each element by itself)
    let mut shapes = super::ifcx_shapes::Shapes::default();
    let mut layer_sets: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    let mut layer_materials: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    // children of the building (elements without a storey) and of every storey
    let mut building_children = Map::new();
    let mut storey_children: Vec<Map<String, Value>> = vec![Map::new(); levels.len()];
    let add_child = |children: &mut Map<String, Value>, name: String, path: String| {
        let mut key = name.clone();
        let mut n = 1;
        while children.contains_key(&key) {
            n += 1;
            key = format!("{name} ({n})");
        }
        children.insert(key, path.into());
    };

    // a modelled element is one node, also when its parts are on layers of their own
    let mut drawn: HashMap<u64, Vec<(usize, u32, u32)>> = HashMap::new();
    for (li, layer) in model.layers.iter().enumerate() {
        for &(id, first, count) in &layer.elements {
            drawn.entry(id).or_default().push((li, first, count));
        }
    }
    drawn.retain(|id, ranges| ranges.len() > 1 && made_here(model, *id));
    for (li, layer) in model.layers.iter().enumerate() {
        if layer.points {
            let path = uuid(&format!("{file_name}/cloud/{li}"));
            let positions: Vec<[f32; 3]> = layer.positions.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
            let mut cloud = json!({"positions": positions});
            if let Some(colors) = &layer.colors {
                let colors: Vec<[f32; 3]> = colors.iter().map(|c| [c[0], c[1], c[2]].map(|v| v as f32 / 255.0)).collect();
                cloud["colors"] = json!(colors);
            }
            data.push(json!({"path": path, "attributes": {"bsi::ifc::prop::Name": layer.name, "points::array": cloud}}));
            add_child(&mut building_children, layer.name.clone(), path);
            continue;
        }
        // an element per range; a layer without elements is one element
        let whole = [(u64::MAX, 0u32, layer.indices.len() as u32)];
        let ranges: &[(u64, u32, u32)] = if layer.elements.is_empty() { &whole } else { &layer.elements };
        for &(id, first, count) in ranges {
            let Some(indices) = layer.indices.get(first as usize..(first + count) as usize) else { continue };
            let own = [(li, first, count)];
            let ranges: &[(usize, u32, u32)] = drawn.get(&id).map_or(&own, Vec::as_slice);
            if ranges[0] != own[0] {
                continue;
            }
            let one = (ranges.len() > 1).then(|| crate::model::Layer { name: super::ifc::whole_layer(&layer.name).to_string(), color: layer.color, hidden: layer.hidden, ..joined(model, ranges) });
            let (layer, indices) = one.as_ref().map_or((layer, indices), |one| (one, &one.indices[..]));
            let mut props = if id == u64::MAX { Vec::new() } else { model.element_props(id) };
            // the levels of a pile or a zone against NAP too, where the project says its zero lies
            if let Some(zero) = document.reference_height() {
                let nap = bim_core::pile::nap_properties(&props, zero);
                props.extend(nap);
            }
            let prop = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
            let source = if prop(DEFINITION).is_none() { members::SourceType::read(&props) } else { None };
            let class = source.as_ref().and_then(members::SourceType::class).or(prop("IfcType")).or(prop("Class")).or(prop("class")).filter(|c| c.starts_with("Ifc")).unwrap_or("IfcBuildingElementProxy").to_string();
            let name = prop("Name").or(prop("name")).map(str::to_string).unwrap_or_else(|| layer.name.clone());
            // its own vertices, numbered from 0, and its lowest point
            let (points, faces, colour, colours) = mesh_of(layer, indices);
            if points.is_empty() {
                continue;
            }
            let base = points.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min) as f64;
            // its storey: the level it names, else the highest at or below its lowest point
            let storey = prop("Id").or_else(|| prop("ExpressId")).and_then(|id| model.project.spatial_containment.get(id))
                .and_then(|path| levels.iter().position(|level| &level.path == path))
                .or_else(|| prop("level").and_then(|l| levels.iter().position(|level| level.name == l)))
                .or_else(|| levels.iter().rposition(|level| level.elevation <= base + 0.01));
            let lift = storey.map_or(0.0, |s| levels[s].elevation) as f32;
            let lifted = |points: Vec<[f32; 3]>| -> Vec<[f32; 3]> { points.into_iter().map(|p| [p[0], p[1], p[2] - lift]).collect() };
            let rgba = colour.unwrap_or([layer.color[0] as f64, layer.color[1] as f64, layer.color[2] as f64, 1.0]);
            let mut attributes = Map::new();
            attributes.insert("bsi::ifc::class".into(), class_value(&class));
            attributes.insert("bsi::ifc::prop::Name".into(), name.clone().into());
            for (key, value) in props.iter().filter(|(k, _)| !OWN_KEYS.contains(&k.as_str()) && k != members::SWEEP) {
                attributes.insert(format!("bsi::ifc::prop::{key}"), property_value(key, value));
            }
            if let Some(said) = model.project.phased.get(&id) {
                attributes.insert(LIBRARY_PHASE.into(), without_nulls(json!({"made": said.made, "demolished": said.gone})));
            }
            if let Some(wall) = model.project.walls.get(&id) {
                attributes.insert(SOURCE_WALL.into(), json!(wall));
            }
            if let Some(source) = source {
                let key = uuid(&serde_json::json!([class, source.category, source.family, source.symbol, source.name]).to_string());
                attributes.insert(members::SOURCE_TYPE.into(), json!({"key": key, "category":source.category,
                    "family":source.family, "name":source.name, "symbol":source.symbol, "material":source.material}));
                if let Some((sweep, fitted)) = members::from_range(layer, indices, &source) {
                    attributes.insert(members::SWEEP.into(), without_nulls(json!({"unit":"m","frame":"project","definition":sweep,"fitted":fitted})));
                }
            }
            // The view's layer switches use the original display name, independent of IFC class.
            attributes.insert("o3v::layer".into(), json!({"name": layer.name, "hidden": layer.hidden}));
            if let Some(source) = prop("SourceModel") {
                let name = layer.name.strip_prefix(&format!("{source} / ")).unwrap_or(&layer.name);
                attributes.entry("bsi::ifc::prop::SourceLayer").or_insert_with(|| Value::from(name));
            }
            // its NL-SfB code as IFCX has it, not as a property
            if let Some(code) = prop(super::ifc::NLSFB).filter(|code| bim_library::nlsfb::valid(code)) {
                attributes.insert(bim_library::nlsfb::CLASS.into(), bim_library::nlsfb::class_value(code));
            }
            if let Some(definition) = prop(DEFINITION).and_then(|d| serde_json::from_str::<Value>(d).ok()) {
                let (extra, layer_set) = shape_attributes(&definition, file_name);
                attributes.extend(extra.into_iter().map(|(k, v)| (k.to_string(), v)));
                if let Some((path, set, materials)) = layer_set {
                    layer_sets.insert(path, set);
                    layer_materials.extend(materials);
                }
                attributes.insert(MODEL_ELEMENT.into(), definition);
            }
            let share = !stable && attributes.contains_key(MODEL_ELEMENT);
            if let Some(derived) = prop(DERIVED) {
                attributes.insert("openaec::derived".into(), derived.into());
            }
            attributes.insert("bsi::ifc::presentation::diffuseColor".into(), json!([rgba[0], rgba[1], rgba[2]]));
            if rgba[3] < 0.999 {
                attributes.insert("bsi::ifc::presentation::opacity".into(), json!(rgba[3]));
            }
            let path = node_path(&paths, file_name, li, id, stable);
            // a framed system is its prefab units: each an assembly of its own under it, with
            // the unit's part of the mesh; the system itself has none then
            let mut units = Map::new();
            let mut of_units: std::collections::BTreeMap<u32, (&crate::model::Assembly, Vec<(usize, u32, u32)>)> = Default::default();
            for &(li, first, count) in ranges {
                for a in model.project.assemblies_of(li, id).filter(|a| a.first >= first && a.first + a.count <= first + count) {
                    of_units.entry(a.number).or_insert_with(|| (a, Vec::new())).1.push((li, a.first, a.count));
                }
            }
            for (a, own) in of_units.into_values() {
                let own = joined(model, &own);
                let (points, faces, colour, colours) = mesh_of(&own, &own.indices);
                if points.is_empty() {
                    continue;
                }
                let rgba = colour.unwrap_or(rgba);
                let unit = if stable { uuid(&format!("{file_name}/element/{id}/assembly/{}", a.number)) } else { uuid(&format!("{path}/assembly/{}", a.number)) };
                let mut node = json!({"path": unit, "attributes": {
                    "bsi::ifc::class": class_value("IfcElementAssembly"),
                    "bsi::ifc::prop::Name": a.mark,
                    "bsi::ifc::prop::Unit": format!("{} / {}", a.number, a.of),
                    "bsi::ifc::prop::Length": property_value("Length", &crate::document::metres_text(a.length, 3)),
                    "bsi::ifc::prop::Parts": a.parts.to_string(),
                    "bsi::ifc::presentation::diffuseColor": [rgba[0], rgba[1], rgba[2]],
                }});
                if share {
                    shapes.keep(data.len(), lifted(points), faces, colours);
                } else {
                    node["attributes"]["usd::usdgeom::mesh"] = meshes.keep(lifted(points), faces, colours);
                }
                data.push(node);
                units.insert(a.mark.clone(), unit.into());
            }
            if units.is_empty() {
                if share {
                    shapes.keep(data.len(), lifted(points), faces, colours);
                } else {
                    attributes.insert("usd::usdgeom::mesh".into(), meshes.keep(lifted(points), faces, colours));
                }
                data.push(json!({"path": path, "attributes": attributes}));
            } else {
                data.push(json!({"path": path, "children": units, "attributes": attributes}));
            }
            let label = if id == u64::MAX { name } else { format!("{name} #{id}") };
            match storey {
                Some(s) => add_child(&mut storey_children[s], label, path),
                None => add_child(&mut building_children, label, path),
            }
        }
    }

    shapes.write(&mut data, meshes);
    // the layer sets the walls and slabs use, each once
    data.extend(layer_sets.into_values());
    // the storeys, with their elements; the building and the project above them
    for (mut node, children) in document.ifcx_nodes().into_iter().zip(storey_children) {
        node["children"] = Value::Object(children);
        data.push(node);
    }
    // Keep distinct branches even when buildings share the same storey names.
    let mut project_children = Map::new();
    let mut buildings = std::collections::BTreeMap::new();
    let mut sites = std::collections::BTreeMap::new();
    let default_site = document.reference_height().map(|_| (uuid(&format!("{file_name}/site")), "Site".to_string()));
    let needs_default = levels.is_empty() || !building_children.is_empty();
    // what no branch says of (a level made here, an element without one) goes under the one
    // building there is
    let known = &model.project.level_branches;
    let one: std::collections::BTreeSet<&String> = known.values().filter_map(|b| b.building.as_ref()).map(|(path, _)| path).collect();
    let only = known.values().find(|b| b.building.is_some()).filter(|_| one.len() == 1);
    let mut by_level = |level: Option<&crate::document::Level>| {
        let branch = level.and_then(|l| known.get(&l.path)).or(only);
        let site = branch.and_then(|b| b.site.clone()).or_else(|| default_site.clone());
        let (path,name) = branch.and_then(|b| b.building.clone()).unwrap_or_else(|| {
            let path = site.as_ref().map(|s| uuid(&format!("{}/building",s.0))).unwrap_or_else(||building.clone());
            (path, "Building".to_string())
        });
        let (_,_,children) = buildings.entry(path).or_insert_with(|| (name, site, Map::new()));
        if let Some(l) = level { add_child(children,l.name.clone(),l.path.clone()); }
        else { children.extend(std::mem::take(&mut building_children)); }
    };
    if needs_default { by_level(None); }
    for level in levels { by_level(Some(level)); }
    for (path,(name,site,children)) in buildings {
        data.push(json!({"path":path,"children":children,"attributes":{"bsi::ifc::class":class_value("IfcBuilding"),"bsi::ifc::prop::Name":name}}));
        if let Some((id,caption)) = site {
            let (_,children) = sites.entry(id).or_insert_with(||(caption,Map::new()));
            add_child(children,name,path);
        } else { add_child(&mut project_children,name,path); }
    }
    for (path,(name,children)) in sites {
        let mut attrs = json!({"bsi::ifc::class":class_value("IfcSite"),"bsi::ifc::prop::Name":name});
        if let Some(z) = document.reference_height() { attrs[SITE_ELEVATION] = z.into(); }
        data.push(json!({"path":path,"children":children,"attributes":attrs}));
        add_child(&mut project_children,name,path);
    }
    let base = levels.iter().map(|l| l.elevation).reduce(f64::min).unwrap_or_default() as f32;
    for (i, grid) in model.project.grids.iter().enumerate() {
        let z_offsets = [grid.a, grid.b].map(|p| (f64::from(p[2] - base) * 1e4).round() / 1e4);
        let path = uuid(&format!("{file_name}/grid/{i}"));
        // to a tenth of a millimetre: the scene keeps them in single precision
        let end = |p: [f32; 3]| json!([(f64::from(p[0]) * 1e4).round() / 1e4, (f64::from(p[1]) * 1e4).round() / 1e4]);
        let mut key = format!("Grid {}", grid.name);
        let mut n = 1;
        while project_children.contains_key(&key) {
            n += 1;
            key = format!("Grid {} ({n})", grid.name);
        }
        project_children.insert(key, path.clone().into());
        let mut definition = json!({"name": grid.name, "start": end(grid.a), "end": end(grid.b), "z_offsets": z_offsets});
        if grid.rise != 0.0 {
            definition["rise"] = ((f64::from(grid.rise) * 1e5).round() / 1e5).into();
        }
        if grid.bare != [false; 2] {
            definition["bare"] = json!(grid.bare);
        }
        data.push(json!({"path": path, "attributes": {"bsi::ifc::class": class_value("IfcGridAxis"), "bsi::ifc::prop::Name": grid.name, GRID: definition}}));
    }
    // the library of a modelled project: its materials and types, as a library file holds them
    data.extend(model.project.types.iter().cloned());
    let mut keys = std::collections::HashSet::new();
    for components in &model.project.components {
        let Some(key) = components["key"].as_str() else { continue };
        if keys.insert(key) {
            data.push(json!({"path": uuid(&format!("components/{key}")), "attributes": {COMPONENTS: components.as_ref()}}));
        }
    }
    // a material a layer set names that the library does not hold: a node with its key for a name,
    // so the set's reference leads somewhere
    let held: std::collections::HashSet<&str> = data.iter().filter_map(|n| n["path"].as_str()).collect();
    let bare: Vec<Value> = layer_materials.into_iter().map(|key| (bim_library::ifcx::material_path(&key), key)).filter(|(path, _)| !held.contains(path.as_str())).map(|(path, key)| json!({"path": path, "attributes": {"bsi::ifc::prop::Name": key, bim_library::ifcx::MATERIAL: {"name": key}}})).collect();
    data.extend(bare);
    data.push(json!({"path": project, "children": project_children, "attributes": {"bsi::ifc::class": class_value("IfcProject"), "bsi::ifc::prop::Name": stem}}));
    data.extend(document.ifcx_drawing_nodes_with(&|set| hidden_paths(model, file_name, set, stable)));

    json!({
        "header": {
            "id": file_name,
            "profile": "openaec.studio/1",
            "ifcxVersion": "ifcx_alpha",
            "dataVersion": "1.0.0",
            "author": format!("Open BIM Suite {}", env!("CARGO_PKG_VERSION")),
            "timestamp": timestamp(),
        },
        "imports": [bim_library::schema::import()],
        "schemas": {},
        "data": data,
    })
}

/// The element nodes written for a model's units: (unit, node path), a unit once per layer it
/// is drawn on. A layer without elements is one node, the rest of that layer; the rest of a
/// layer of a combined model is not named, its layers not being told apart by model here.
fn element_nodes(model: &Model, file_name: &str, stable: bool) -> Vec<(UnitKey, String)> {
    let paths = element_paths(model);
    let one_file = model.origins.len() <= 1;
    let mut whole = std::collections::HashSet::new();
    let mut nodes = Vec::new();
    for (li, layer) in model.layers.iter().enumerate().filter(|(_, l)| !l.points) {
        if layer.elements.is_empty() {
            if one_file {
                nodes.push((UnitKey::LayerRest { model: 0, layer: li as u32 }, node_path(&paths, file_name, li, u64::MAX, stable)));
            }
            continue;
        }
        let mut seen = std::collections::HashSet::new();
        for &(id, _, _) in layer.elements.iter().filter(|e| seen.insert(e.0)) {
            // (a modelled element is written once, where it is drawn first)
            if made_here(model, id) && !whole.insert(id) {
                continue;
            }
            nodes.push((UnitKey::Element(model.element_key(id)), node_path(&paths, file_name, li, id, stable)));
        }
    }
    nodes
}

/// The attribute a view's node gets for the elements it hides: the paths of their nodes in the
/// file named `file_name` (`hidden`), or, when it hides most of them (Isolate), the paths of
/// those it shows (`shown`).
fn hidden_paths(model: &Model, file_name: &str, hidden: &UnitKeySet, stable: bool) -> Option<(&'static str, Value)> {
    let nodes = element_nodes(model, file_name, stable);
    let (off, on): (Vec<_>, Vec<_>) = nodes.into_iter().partition(|(key, _)| hidden.contains(key));
    if off.is_empty() {
        return None;
    }
    let paths = |nodes: Vec<(UnitKey, String)>| Value::from(nodes.into_iter().map(|(_, path)| Value::from(path)).collect::<Vec<_>>());
    Some(if off.len() > on.len() { ("shown", paths(on)) } else { ("hidden", paths(off)) })
}

/// The elements a view of an IFCX file hides, from its node's attribute (`hidden` or `shown`,
/// see [`hidden_paths`]): the elements of `model`, read from that file, whose nodes are named.
pub fn hidden_in(model: &Model, view: &Value) -> UnitKeySet {
    let (list, shown) = match (view.get("hidden"), view.get("shown")) {
        (Some(list), _) => (list, false),
        (None, Some(list)) => (list, true),
        (None, None) => return UnitKeySet::default(),
    };
    let named: std::collections::HashSet<&str> = list.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // the reader keeps the path of an element's node as its `Id`
    let mut units = Vec::new();
    for (li, layer) in model.layers.iter().enumerate().filter(|(_, l)| !l.points) {
        if layer.elements.is_empty() {
            units.push((UnitKey::LayerRest { model: 0, layer: li as u32 }, None));
        }
        for &(id, _, _) in &layer.elements {
            units.push((UnitKey::Element(model.element_key(id)), Some(id)));
        }
    }
    let path_of = |id: u64| -> Option<String> {
        let props: Value = serde_json::from_str(model.props.get(&id)?).ok()?;
        Some(props.get("Id")?.as_str()?.to_string())
    };
    let mut hidden: UnitKeySet = units
        .into_iter()
        .filter(|(_, id)| {
            let named = id.and_then(path_of).is_some_and(|p| named.contains(p.as_str()));
            named != shown
        })
        .map(|(key, _)| key)
        .collect();
    // The loader returns authored definitions before the Modeller rebuilds their meshes.
    // In a mixed file that rebuilt model follows the imported geometry.
    let index = u32::from(model.layers.iter().any(|layer| !layer.indices.is_empty()));
    for (&id, path) in &model.project.authored_paths {
        if named.contains(path.as_str()) != shown {
            hidden.insert(UnitKey::Element(crate::model::ElementKey { model: index, source: id }));
        }
    }
    hidden
}

/// Now, as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn timestamp() -> String {
    timestamp_of(web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64)
}

/// The date and time (UTC) of `seconds` since 1970.
pub fn timestamp_of(seconds: i64) -> String {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // days since 1970-01-01 to a civil date (H. Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loaders::{Progress, Source};
    use crate::model::Layer;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// Two storeys of a room, each its own element (8 x 5 x 3 m walls), with properties.
    fn house() -> Model {
        let walls = |z: f32| -> Vec<f32> {
            [[0.0, 0.0], [8.0, 0.0], [8.0, 5.0], [0.0, 5.0]].iter().flat_map(|&[x, y]| [x, y, z]).chain([[0.0, 0.0], [8.0, 0.0], [8.0, 5.0], [0.0, 5.0]].iter().flat_map(|&[x, y]| [x, y, z + 3.0])).collect()
        };
        let ring = [0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
        let mut positions = walls(0.0);
        positions.extend(walls(3.0));
        let mut indices: Vec<u32> = ring.to_vec();
        indices.extend(ring.iter().map(|i| i + 8));
        let layer = Layer {
            name: "Walls".into(),
            color: [0.8, 0.5, 0.3],
            positions,
            indices,
            elements: vec![(10, 0, 24), (20, 24, 24)],
            props: vec![
                (10, r#"{"Name":"Ground walls","IfcType":"IfcWall","level":"00","FireRating":"R60"}"#.into()),
                (20, r#"{"Name":"First walls","category":"Walls"}"#.into()),
            ],
            ..Layer::default()
        };
        let mut model = Model::new(PathBuf::from("house.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        model
    }

    fn reopen(bytes: Vec<u8>) -> Model {
        let source = Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        crate::loaders::load_with(&source, &Progress::default()).expect("IFCX")
    }

    #[test]
    fn a_point_is_written_as_its_shortest_number_and_read_back_the_same() {
        let points = [[-0.26_f32, 30.4452229, 11.1623173], [1.0e-7, -1234.5678, 0.1], [f32::MIN_POSITIVE, 3.0, 16_777_215.0]];
        let mesh = MeshData { points: points.to_vec(), indices: vec![0, 1, 2], colours: vec![[1, 2, 3, 255], [1, 2, 3, 255], [4, 5, 6, 255]] };
        let written = serde_json::to_string(&mesh).unwrap();
        let text = mesh.value().to_string();
        assert_eq!(written, text, "written as its value is");
        assert!(text.contains("[[2,1,2,3,255],[1,4,5,6,255]]"), "{text}");
        assert!(text.contains("[-0.26,"), "{text}");
        let read: Value = serde_json::from_str(&text).unwrap();
        for (row, p) in read["points"].as_array().unwrap().iter().zip(points) {
            assert_eq!([0, 1, 2].map(|k| row[k].as_f64().unwrap() as f32), p);
        }
    }

    #[test]
    fn the_model_and_its_document_come_back_from_ifcx() {
        let model = house();
        let mut document = Document::from_model(&model);
        document.add_level("Roof", 6.0).unwrap();
        let ground = document.levels()[0].path.clone();
        let plan = document.add_plan(&ground).unwrap();
        document.add_dimension(&plan, [0.0, 0.0], [8.0, 0.0]);
        document.set_crop(&plan, Some(([-1.0, -1.0], [9.0, 6.0])));
        let section = document.add_section("Section A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap();
        let sheet = document.add_sheet("Plans");
        document.place_plan(&sheet, &plan);
        document.place_plan(&sheet, &section);
        document.move_placed(&sheet, 1, [0.3, 0.2]);

        let mut bytes = Vec::new();
        write(&model, &document, "house.ifcx", &mut bytes).unwrap();
        let back = reopen(bytes);
        assert_eq!(back.layers.len(), 1);
        assert_eq!(back.layers[0].name, "Walls");
        // the geometry where it was, by element, with class, name and properties
        assert_eq!(back.triangle_count(), model.triangle_count());
        for (got, want) in back.bounds.min.iter().chain(&back.bounds.max).zip(model.bounds.min.iter().chain(&model.bounds.max)) {
            assert!((got - want).abs() < 1e-4, "{:?} {:?}", back.bounds, model.bounds);
        }
        let props: Vec<&String> = back.props.values().collect();
        assert!(props.iter().any(|p| p.contains("\"Class\":\"IfcWall\"") && p.contains("\"Name\":\"Ground walls\"") && p.contains("\"FireRating\":\"R60\"")), "{props:?}");
        assert!(props.iter().any(|p| p.contains("\"Class\":\"IfcBuildingElementProxy\"") && p.contains("\"category\":\"Walls\"")), "{props:?}");
        // the levels, the added one too
        let levels: Vec<(&str, f32)> = back.project.levels.iter().map(|(n, z)| (n.as_str(), *z)).collect();
        assert_eq!(levels, [("00", 0.0), ("01", 3.0), ("Roof", 6.0)]);
        // the drawings: plan with its dimension and crop, the section, the sheet with both
        let again = Document::from_model(&back);
        let p = again.plan(&plan).expect("the floor plan");
        assert_eq!((p.name.as_str(), again.level(&p.level).map(|l| l.name.as_str())), ("00", Some("00")));
        assert_eq!((p.dimensions.len(), p.crop), (1, Some(([-1.0, -1.0], [9.0, 6.0]))));
        let s = again.section(&section).expect("the section");
        assert_eq!((s.name.as_str(), s.from, s.to, s.depth), ("Section A", [-1.0, 2.5], [9.0, 2.5], 20.0));
        let sh = again.sheet(&sheet).expect("the sheet");
        assert_eq!((sh.title.as_str(), sh.views.len(), sh.views[1].at), ("A01 Plans", 2, [0.3, 0.2]));
        assert!(timestamp().ends_with('Z') && timestamp().len() == 20);
    }

    #[test]
    fn a_federation_saved_as_one_file_keeps_which_model_each_element_came_from() {
        let a = Arc::new(house());
        let b = Arc::new(house());
        let combined = Model::combine(&[a, b]);
        let document = Document::from_model(&combined);
        let mut bytes = Vec::new();
        write(&combined, &document, "federation.ifcx", &mut bytes).unwrap();
        let back = reopen(bytes);
        let sources: std::collections::BTreeSet<&str> = back.props.values().filter_map(|p| p.split("\"SourceModel\":\"").nth(1)).filter_map(|rest| rest.split('"').next()).collect();
        assert_eq!(sources.into_iter().collect::<Vec<_>>(), ["house.rvt"], "{:?}", back.props.values().collect::<Vec<_>>());
        assert!(back.props.values().filter(|p| p.contains("\"SourceModel\"")).count() >= 4, "every element of both models");
    }

    #[test]
    fn the_elements_a_view_hides_come_back_from_ifcx() {
        let model = house();
        let mut document = Document::from_model(&model);
        let ground = document.levels()[0].path.clone();
        let (plan, section) = (document.add_plan(&ground).unwrap(), document.add_section("A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap());
        let ground_walls = UnitKey::Element(model.element_key(10));
        let first_walls = UnitKey::Element(model.element_key(20));
        // the plan hides the ground walls; the section isolates them (it hides the rest)
        document.set_view_hidden(&plan, Arc::new(UnitKeySet::from_iter([ground_walls])));
        let mut bytes = Vec::new();
        write(&model, &document, "house.ifcx", &mut bytes).unwrap();
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        let view = |path: &str| file["data"].as_array().unwrap().iter().find(|n| n["path"] == path).unwrap()["attributes"].clone();
        assert_eq!(view(&plan)["o3v::view::plan"]["hidden"], json!([element_paths(&model)[&(0, 10)]]), "the node of the element");
        assert!(view(&section)["o3v::view::section"].get("hidden").is_none());
        let back = reopen(bytes);
        let named = |name: &str| {
            let id = *back.props.iter().find(|(_, p)| p.contains(&format!("\"Name\":\"{name}\""))).unwrap().0;
            UnitKey::Element(back.element_key(id))
        };
        let again = Document::from_model(&back);
        assert_eq!(again.view_hidden(&plan).unwrap().iter().collect::<Vec<_>>(), [&named("Ground walls")]);
        assert!(again.view_hidden(&section).unwrap().is_empty());
        // hiding most of them (here all), the file names those shown
        document.set_view_hidden(&section, Arc::new(UnitKeySet::from_iter([first_walls, ground_walls])));
        let mut bytes = Vec::new();
        write(&model, &document, "house.ifcx", &mut bytes).unwrap();
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        let section_node = file["data"].as_array().unwrap().iter().find(|n| n["path"] == section.as_str()).unwrap()["attributes"]["o3v::view::section"].clone();
        assert_eq!(section_node["shown"], json!([]));
        let again = Document::from_model(&reopen(bytes));
        assert_eq!(again.view_hidden(&section).unwrap().len(), 2, "every element hidden");
    }

    /// The paths of the element nodes (those with a mesh) of an IFCX file, with their names.
    fn element_nodes_of(bytes: &[u8]) -> std::collections::BTreeMap<String, String> {
        let file: Value = serde_json::from_slice(bytes).unwrap();
        file["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["attributes"].get("usd::usdgeom::mesh").is_some())
            .map(|n| (n["attributes"]["bsi::ifc::prop::Name"].as_str().unwrap().to_string(), n["path"].as_str().unwrap().to_string()))
            .collect()
    }

    fn saved(model: &Model, document: &Document, name: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        write(model, document, name, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_new_element_has_a_path_that_does_not_depend_on_the_file_name() {
        let model = house();
        let document = Document::from_model(&model);
        let a = element_nodes_of(&saved(&model, &document, "house.ifcx"));
        let b = element_nodes_of(&saved(&model, &document, "copy of house.ifcx"));
        assert_eq!(a.len(), 2);
        assert_eq!(a, b, "saved as another name");
        assert_ne!(a["Ground walls"], a["First walls"]);
    }

    #[test]
    fn an_element_keeps_its_path_when_the_layers_come_in_another_order() {
        let model = house();
        let document = Document::from_model(&model);
        let before = element_nodes_of(&saved(&model, &document, "house.ifcx"));
        // the same elements, each on a layer of its own, the second one first
        let walls = &model.layers[0];
        let one = |name: &str, id: u64, range: std::ops::Range<usize>| Layer {
            name: name.into(),
            color: walls.color,
            positions: walls.positions[range.start * 8 * 3..range.end * 8 * 3].to_vec(),
            indices: walls.indices[range.start * 24..range.end * 24].iter().map(|i| i - range.start as u32 * 8).collect(),
            elements: vec![(id, 0, 24)],
            props: vec![model.props.get_key_value(&id).map(|(k, v)| (*k, v.clone())).unwrap()],
            ..Layer::default()
        };
        let mut moved = Model::new(PathBuf::from("house.rvt"), "Revit", vec![one("Upper", 20, 1..2), one("Lower", 10, 0..1)]);
        moved.project.levels = model.project.levels.clone();
        let after = element_nodes_of(&saved(&moved, &Document::from_model(&moved), "house.ifcx"));
        assert_eq!(before, after);
    }

    #[test]
    fn an_element_read_from_a_file_keeps_its_path_when_saved_as_another_file_and_views_still_find_it() {
        let model = house();
        let mut document = Document::from_model(&model);
        let ground = document.levels()[0].path.clone();
        let plan = document.add_plan(&ground).unwrap();
        document.set_view_hidden(&plan, Arc::new(UnitKeySet::from_iter([UnitKey::Element(model.element_key(10))])));
        let first = saved(&model, &document, "house.ifcx");
        let nodes = element_nodes_of(&first);

        // opened, edited nothing, saved as another name, opened again
        let opened = reopen(first);
        let document = Document::from_model(&opened);
        let second = saved(&opened, &document, "elsewhere/new name.ifcx");
        assert_eq!(element_nodes_of(&second), nodes, "the same nodes under another name");
        let again = reopen(second);
        let document = Document::from_model(&again);
        let named = |name: &str| {
            let id = *again.props.iter().find(|(_, p)| p.contains(&format!("\"Name\":\"{name}\""))).unwrap().0;
            UnitKey::Element(again.element_key(id))
        };
        assert_eq!(document.view_hidden(&plan).unwrap().iter().collect::<Vec<_>>(), [&named("Ground walls")], "the hidden element still resolves");
        // and a third time, from the file read the second time
        assert_eq!(element_nodes_of(&saved(&again, &document, "third.ifcx")), nodes);
    }

    #[test]
    fn two_elements_never_share_a_path() {
        // a file's element takes the path a new element would be given
        let mut model = house();
        let taken = uuid("element/20");
        model.props.insert(10, format!(r#"{{"Name":"Ground walls","Path":"x","Id":"{taken}"}}"#));
        let paths = element_paths(&model);
        assert_eq!(paths[&(0, 10)], taken);
        assert_ne!(paths[&(0, 20)], taken);
    }

    #[test]
    fn a_level_mark_says_its_height_against_peil_nap_or_both() {
        use bim_core::LevelBasis;
        let model = house();
        let mut document = Document::from_model(&model);
        let section = document.add_section("A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap();
        assert!(document.add_level_mark(&section, [1.0, 2.7]));
        let says = |document: &Document| document.view_notes(&section).unwrap()[0].text.clone();
        assert_eq!(says(&document), "+2.700", "no reference height: relative to the project zero");
        // the zero lies 1.25 m above NAP: a mark at +2.700 stands at NAP +3.950
        document.set_reference_height(Some(1.25)).unwrap();
        assert_eq!((document.reference_height(), says(&document)), (Some(1.25), "+2.700".to_string()), "peil is the basis until another is chosen");
        document.set_level_basis(LevelBasis::Both);
        assert_eq!(says(&document), "+2.700 = NAP +3.950");
        document.set_level_basis(LevelBasis::Nap);
        assert_eq!(says(&document), "NAP +3.950");
        // moved, it says the height it stands at now
        assert!(document.move_note(&section, 0, [1.0, -0.0001]));
        assert_eq!(says(&document), "NAP +1.250");
        document.set_level_basis(LevelBasis::Both);
        assert_eq!(says(&document), "+0.000 = NAP +1.250");
        assert_eq!(document.level_label(-1.5), "-1.500 = NAP -0.250");
        // a height that is no number is refused; none takes the NAP height away
        assert!(document.set_reference_height(Some(f64::NAN)).is_err());
        assert_eq!(document.reference_height(), Some(1.25));
        document.set_reference_height(None).unwrap();
        assert_eq!(says(&document), "+0.000");
    }

    #[test]
    fn the_reference_height_and_the_basis_survive_a_save() {
        use bim_core::LevelBasis;
        let model = house();
        let mut document = Document::from_model(&model);
        let section = document.add_section("A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap();
        assert!(document.add_level_mark(&section, [1.0, 2.7]));
        // without a reference height the file has no site
        let plain: Value = serde_json::from_slice(&saved(&model, &document, "house.ifcx")).unwrap();
        assert!(plain["data"].as_array().unwrap().iter().all(|n| n["attributes"]["bsi::ifc::class"]["code"] != "IfcSite"));

        document.set_reference_height(Some(1.25)).unwrap();
        document.set_level_basis(LevelBasis::Both);
        let bytes = saved(&model, &document, "house.ifcx");
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        let site = file["data"].as_array().unwrap().iter().find(|n| n["attributes"]["bsi::ifc::class"]["code"] == "IfcSite").expect("the site node");
        assert_eq!(site["attributes"][SITE_ELEVATION], 1.25, "the site's reference height");
        let project = file["data"].as_array().unwrap().iter().find(|n| n["attributes"]["bsi::ifc::class"]["code"] == "IfcProject").unwrap();
        assert_eq!(project["children"]["Site"], site["path"], "the site under the project");

        let back = reopen(bytes);
        let again = Document::from_model(&back);
        assert_eq!((again.reference_height(), again.level_basis()), (Some(1.25), LevelBasis::Both));
        assert_eq!(again.view_notes(&section).unwrap()[0].text, "+2.700 = NAP +3.950");
        assert_eq!(back.project.levels.iter().map(|(n, z)| (n.as_str(), *z)).collect::<Vec<_>>(), [("00", 0.0), ("01", 3.0)], "the storeys under the building under the site");
        // and again, under another name
        let third = Document::from_model(&reopen(saved(&back, &again, "elsewhere.ifcx")));
        assert_eq!((third.reference_height(), third.level_basis()), (Some(1.25), LevelBasis::Both));
    }

    #[test]
    fn ifcx_is_a_save_format() {
        let writer = crate::export::writer_for("house.ifcx").expect("an IFCX writer");
        assert_eq!(writer.extensions(), ["ifcx"]);
        let model = house();
        let bytes = crate::export::to_bytes(&model, &Document::from_model(&model), "house.ifcx").unwrap();
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(file["header"]["ifcxVersion"], "ifcx_alpha");
    }

    #[test]
    fn a_model_opened_with_minimal_metadata_can_be_saved_and_reopened() {
        let model = house();
        let mut document = Document::from_model(&model);
        let ground = document.levels()[0].path.clone();
        let plan = document.add_plan(&ground).unwrap();
        document.add_dimension(&plan, [0.0, 0.0], [8.0, 0.0]);
        let original = crate::export::to_bytes(&model, &document, "house.ifcx").unwrap();
        let original: Value = serde_json::from_slice(&original).unwrap();
        for header in [None, Some(json!({})), Some(json!({"author": ""})), Some(json!({"ifcxVersion": "ifcx_alpha"}))] {
            let mut source = original.clone();
            match header {
                Some(header) => { source["header"] = header; }
                None => { source.as_object_mut().unwrap().remove("header"); }
            }
            let opened = reopen(serde_json::to_vec(&source).unwrap());
            assert_eq!(opened.triangle_count(), model.triangle_count());
            let opened_document = Document::from_model(&opened);
            let saved = crate::export::to_bytes(&opened, &opened_document, "saved.ifcx").unwrap();
            let output: Value = serde_json::from_slice(&saved).unwrap();
            // Suite exports its scene as a new project, with its own metadata. This is
            // distinct from saving the original ifcx-core document without modification.
            assert_eq!(output["header"]["id"], "saved.ifcx");
            assert_eq!(output["header"]["ifcxVersion"], "ifcx_alpha");
            assert_eq!(output["header"]["dataVersion"], "1.0.0");
            assert_eq!(output["header"]["author"], format!("Open BIM Suite {}", env!("CARGO_PKG_VERSION")));
            assert!(output["header"]["timestamp"].as_str().unwrap().ends_with('Z'));
            ifcx_core::parser::from_slice(&saved).expect("Suite output is readable by the shared core");
            let reopened = reopen(saved);
            assert_eq!(reopened.triangle_count(), model.triangle_count());
            assert_eq!(reopened.project.levels, opened.project.levels);
            assert!(reopened.props.values().any(|p| p.contains("\"FireRating\":\"R60\"")));
            let back_document = Document::from_model(&reopened);
            assert_eq!(back_document.plan(&plan).expect("saved plan").dimensions.len(), 1);
        }
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_headerless_file_can_be_opened_saved_and_reopened_on_disk() {
        let model = house();
        let initial = crate::export::to_bytes(&model, &Document::from_model(&model), "house.ifcx").unwrap();
        let mut input: Value = serde_json::from_slice(&initial).unwrap();
        input.as_object_mut().unwrap().remove("header");
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.ifcx");
        std::fs::write(&source, serde_json::to_vec(&input).unwrap()).unwrap();
        let opened = crate::loaders::load_with(&Source::File(source), &Progress::default()).unwrap();
        let destination = directory.path().join("saved.ifcx");
        crate::export::save(&opened, &Document::from_model(&opened), &destination, false).unwrap();
        let saved = ifcx_core::parser::from_file(&destination).expect("the saved file is valid core input");
        assert_eq!(serde_json::to_value(saved).unwrap()["header"]["id"], "saved.ifcx");
        let reopened = crate::loaders::load_with(&Source::File(destination), &Progress::default()).unwrap();
        assert_eq!(reopened.triangle_count(), model.triangle_count());
        assert_eq!(reopened.project.levels, opened.project.levels);
        assert!(reopened.props.values().any(|p| p.contains("\"FireRating\":\"R60\"")));
    }

    /// The names of the attributes of a modelled element.
    mod names {
        use super::*;
        use bim_core::element::PlanarForm;
        use bim_core::{Element, ElementId, PlanarDef, Shape, TileGrid};
        use glam::DVec2;

        fn wall(id: u64, a: (f64, f64), b: (f64, f64), height: f64) -> Element {
            let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height }, thickness: 0.2, openings: Vec::new(), build_up: None });
            let mut e = Element::in_project(&TileGrid::default(), format!("Wall {id}"), None, shape);
            e.id = ElementId(id);
            e
        }

        /// A model with one modelled wall, as the modeller makes one: its definitions among its
        /// properties, a mesh of a single triangle.
        fn modelled_model(walls: &[Element]) -> Model {
            let definition = serde_json::to_string(walls).unwrap();
            let props = json!({"Name": "Wall", "IfcType": "IfcWall", DEFINITION: definition}).to_string();
            let layer = Layer {
                name: "Walls".into(),
                color: [0.8, 0.5, 0.3],
                positions: vec![0.0, 0.0, 0.0, 5.0, 0.0, 0.0, 5.0, 0.0, 3.0],
                indices: vec![0, 1, 2],
                elements: vec![(walls[0].id.0, 0, 3)],
                props: vec![(walls[0].id.0, props)],
                ..Layer::default()
            };
            Model::new(PathBuf::from("huis.ifcx"), "IFCX", vec![layer])
        }

        fn saved(model: &Model) -> Value {
            write_value(model, &Document::from_model(model), "huis.ifcx", false)
        }

        fn open(text: &str) -> Model {
            reopen(text.as_bytes().to_vec())
        }

        fn elements(model: &Model) -> Vec<Element> {
            model.project.elements.iter().filter(|d| d.get("id").is_some()).map(|d| serde_json::from_value(d.clone()).unwrap()).collect()
        }

        fn wall_node(file: &Value) -> &Value {
            file["data"].as_array().unwrap().iter().find(|n| n["attributes"]["bsi::ifc::class"]["code"] == "IfcWall").expect("the wall's node")
        }

        /// A file as an earlier version wrote it: the definitions under `openaec::element`.
        const OLD: &str = r#"{"header":{"id":"huis.ifcx","ifcxVersion":"ifcx_alpha","dataVersion":"1.0.0","author":"Open BIM Suite 2026.47.1","timestamp":"2026-11-30T09:00:00Z"},"imports":[],"schemas":{},"data":[
            {"path":"w1","attributes":{"bsi::ifc::class":{"code":"IfcWall"},"bsi::ifc::prop::Name":"Wall 1","openaec::element":[{"id":1,"name":"Wall 1","tile":{"x":0,"y":0},"shape":{"planar":{"form":{"wall":{"start":[0.0,0.0],"end":[5.0,0.0],"base":0.0,"height":3.0}},"thickness":0.2}}}],"usd::usdgeom::mesh":{"points":[[0,0,0],[5,0,0],[5,0,3]],"faceVertexIndices":[0,1,2]}}},
            {"path":"project","children":{"Wall 1 #1":"w1"},"attributes":{"bsi::ifc::class":{"code":"IfcProject"}}}
        ]}"#;

        #[test]
        fn a_modelled_element_is_written_under_the_new_name_only() {
            let wall = wall(1, (0.0, 0.0), (5.0, 0.0), 3.0);
            let file = saved(&modelled_model(std::slice::from_ref(&wall)));
            let attributes = &wall_node(&file)["attributes"];
            assert_eq!(attributes[MODEL_ELEMENT], json!([wall]));
            assert!(attributes.get(LEGACY_ELEMENT).is_none(), "the overloaded name is not written any more");
        }

        #[test]
        fn the_round_trip_through_the_new_name_gives_the_elements_back_unchanged() {
            let mut one = wall(1, (0.0, 0.0), (5.0, 0.0), 3.0);
            if let Shape::Planar(p) = &mut one.shape {
                p.openings.push(bim_core::element::Opening { along: 1.0, sill: 0.0, width: 0.9, height: 2.1, framing: None });
            }
            let join = wall(9, (5.0, 0.0), (5.0, 4.0), 3.0);
            let file = saved(&modelled_model(&[one.clone(), join.clone()]));
            assert_eq!(elements(&open(&file.to_string())), vec![one, join]);
        }

        fn layered_wall(id: u64, build_up: &str) -> Element {
            let mut e = wall(id, (0.0, 0.0), (5.0, 0.0), 3.0);
            if let Shape::Planar(p) = &mut e.shape {
                let layer = |material: &str, thickness: f64, cavity: bool| bim_core::element::LayerDef { material: material.into(), thickness, cavity };
                let p2 = p.clone().with_build_up(Some(bim_core::element::BuildUpDef { id: build_up.into(), layers: vec![layer("brick", 0.1, false), layer("air", 0.04, true), layer("concrete", 0.1, false)] }));
                *p = p2;
            }
            e
        }

        /// Two walls, each its own element of one layer.
        fn two_walls(first: &Element, second: &Element) -> Model {
            let props = |e: &Element| json!({"Name": e.name, "IfcType": "IfcWall", DEFINITION: serde_json::to_string(&[e]).unwrap()}).to_string();
            let layer = Layer {
                name: "Walls".into(),
                color: [0.8, 0.5, 0.3],
                positions: vec![0.0, 0.0, 0.0, 5.0, 0.0, 0.0, 5.0, 0.0, 3.0],
                indices: vec![0, 1, 2, 0, 1, 2],
                elements: vec![(first.id.0, 0, 3), (second.id.0, 3, 3)],
                props: vec![(first.id.0, props(first)), (second.id.0, props(second))],
                ..Layer::default()
            };
            Model::new(PathBuf::from("huis.ifcx"), "IFCX", vec![layer])
        }

        fn nodes_with<'a>(file: &'a Value, attribute: &str) -> Vec<&'a Value> {
            file["data"].as_array().unwrap().iter().filter(|n| n["attributes"].get(attribute).is_some()).collect()
        }

        #[test]
        fn a_wall_says_how_it_is_built_and_which_layer_set_it_uses() {
            let (one, two) = (layered_wall(1, "cavity"), layered_wall(2, "cavity"));
            let file = saved(&two_walls(&one, &two));
            let walls = nodes_with(&file, WALL_DEFINITION);
            assert_eq!(walls.len(), 2);
            let definition = &walls[0]["attributes"][WALL_DEFINITION];
            assert_eq!(definition["kind"], "straight");
            assert_eq!(definition["unit"], "m");
            assert_eq!(definition["axis"], json!({"start": [0.0, 0.0], "end": [5.0, 0.0]}));
            assert_eq!((definition["base"].as_f64(), definition["height"].as_f64()), (Some(0.0), Some(3.0)));
            // both walls use the one layer set, which holds the layers in order; every material
            // it names has a node
            use bim_library::ifcx::material_path;
            for key in ["brick", "air", "concrete"] {
                assert!(file["data"].as_array().unwrap().iter().any(|n| n["path"] == material_path(key) && n["attributes"]["openaec::material"]["name"].is_string()), "{key}");
            }
            let sets = nodes_with(&file, MATERIAL_LAYERS);
            assert_eq!(sets.len(), 1, "a layer set is shared");
            let set = &sets[0]["attributes"][MATERIAL_LAYERS];
            assert_eq!(set["layers"], json!([{"material": material_path("brick"), "thicknessM": 0.1, "cavity": false}, {"material": material_path("air"), "thicknessM": 0.04, "cavity": true}, {"material": material_path("concrete"), "thicknessM": 0.1, "cavity": false}]));
            for node in &walls {
                let usage = &node["attributes"][LAYER_SET_USAGE];
                assert_eq!(usage["layerSet"], sets[0]["path"]);
                assert_eq!(node["attributes"][LAYER_SET], sets[0]["path"]);
                assert_eq!((usage["reference"].as_str(), usage["direction"].as_str()), (Some("axis"), Some("right-to-left")));
            }
            // a wall without a build-up has a definition and no layers
            let plain = saved(&modelled_model(&[wall(1, (0.0, 0.0), (5.0, 0.0), 3.0)]));
            assert_eq!(nodes_with(&plain, WALL_DEFINITION).len(), 1);
            assert!(nodes_with(&plain, MATERIAL_LAYERS).is_empty() && nodes_with(&plain, LAYER_SET_USAGE).is_empty());
        }

        #[test]
        fn a_file_follows_the_shared_schema() {
            let (one, two) = (layered_wall(1, "cavity"), layered_wall(2, "cavity"));
            let model = two_walls(&one, &two);
            let file = saved(&model);
            for node in file["data"].as_array().unwrap() {
                let Some(attributes) = node["attributes"].as_object() else { continue };
                if let Some(class) = attributes.get("bsi::ifc::class") {
                    assert!(class["uri"].as_str().is_some_and(|uri| uri.ends_with(class["code"].as_str().unwrap())), "{class}");
                }
                for name in ["Height", "Length", "Volume"] {
                    assert!(attributes.get(&format!("bsi::ifc::prop::{name}")).is_none_or(Value::is_number), "{name} of {node}");
                }
                for (name, value) in attributes.iter().filter(|(name, _)| name.starts_with("o3v::")) {
                    assert_eq!(value, &bim_library::schema::without_nulls(value.clone()), "{name}");
                }
            }
            // written, the release of the schema stands before the nodes, and nothing else differs
            let mut bytes = Vec::new();
            write(&model, &Document::from_model(&model), "huis.ifcx", &mut bytes).unwrap();
            let text = String::from_utf8(bytes).unwrap();
            assert!(text.find("releases/download/v").unwrap() < text.find("\"data\":").unwrap());
            let read: Value = serde_json::from_str(&text).unwrap();
            assert_eq!((&read["data"], &read["imports"]), (&file["data"], &file["imports"]));
        }

        #[test]
        fn a_height_is_a_number_in_the_file_and_shows_with_its_unit_whatever_the_file() {
            const FILE: &str = r#"{"header":{"ifcxVersion":"ifcx_alpha"},"imports":[],"schemas":{},"data":[
                {"path":"w","attributes":{"bsi::ifc::class":{"code":"IfcWall"},"bsi::ifc::prop::Height":HEIGHT,"usd::usdgeom::mesh":{"points":[[0,0,0],[1,0,0],[0,1,0]],"faceVertexIndices":[0,1,2]}}}]}"#;
            // as a file has it today, and as the suite wrote it before
            for height in ["2.8", "\"2.800 m\""] {
                let model = open(&FILE.replace("HEIGHT", height));
                assert!(model.props.values().any(|p| p.contains(r#""Height":"2.800 m""#)), "{height}: {:?}", model.props);
                let again = saved(&model);
                assert!(again["data"].as_array().unwrap().iter().any(|n| n["attributes"]["bsi::ifc::prop::Height"] == json!(2.8)));
            }
        }

        #[test]
        fn the_suite_rebuilds_from_the_model_element_and_leaves_the_split_attributes_alone() {
            let (one, two) = (layered_wall(1, "cavity"), layered_wall(2, "cavity"));
            let text = saved(&two_walls(&one, &two)).to_string();
            let back = open(&text);
            assert_eq!(elements(&back), vec![one.clone(), two.clone()]);
            // the layer set's node is no element, and what another program says in the split
            // attributes does not change the model element
            let count = |m: &Model| m.project.info.iter().find(|(k, _)| k == "IFCX elements").map(|(_, v)| v.clone());
            let plain = open(&saved(&two_walls(&wall(1, (0.0, 0.0), (5.0, 0.0), 3.0), &wall(2, (0.0, 0.0), (5.0, 0.0), 3.0))).to_string());
            assert_eq!(count(&back), count(&plain));
            let mut file: Value = serde_json::from_str(&text).unwrap();
            let mut changed = 0;
            for node in file["data"].as_array_mut().unwrap() {
                if let Some(definition) = node["attributes"].get_mut(WALL_DEFINITION) {
                    definition["height"] = json!(9.0);
                    changed += 1;
                }
            }
            assert_eq!(changed, 2);
            let edited = file.to_string();
            assert_eq!(elements(&open(&edited)), vec![one, two]);
        }

        #[test]
        fn a_layer_set_a_slab_uses_runs_from_its_top_down() {
            let mut slab = wall(1, (0.0, 0.0), (5.0, 0.0), 3.0);
            slab.shape = Shape::Planar(
                PlanarDef { form: PlanarForm::Slab { outline: vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.0, openings: Vec::new(), build_up: None }
                    .with_build_up(Some(bim_core::element::BuildUpDef { id: "floor".into(), layers: vec![bim_core::element::LayerDef { material: "screed".into(), thickness: 0.05, cavity: false }] })),
            );
            let file = saved(&modelled_model(std::slice::from_ref(&slab)));
            let node = file["data"].as_array().unwrap().iter().find(|n| n["attributes"].get(LAYER_SET_USAGE).is_some()).unwrap();
            assert_eq!(node["attributes"][LAYER_SET_USAGE]["reference"], "top");
            assert_eq!(node["attributes"][LAYER_SET_USAGE]["direction"], "downward");
            assert!(node["attributes"].get(WALL_DEFINITION).is_none());
        }

        #[test]
        fn a_file_written_in_the_old_form_opens_as_it_did() {
            let old = open(OLD);
            let read = elements(&old);
            assert_eq!(read.len(), 1);
            assert_eq!((read[0].id, read[0].name.as_str()), (ElementId(1), "Wall 1"));
            // its mesh is made again from the definition, not drawn from the file
            assert_eq!(old.layers.iter().map(|l| l.indices.len()).sum::<usize>(), 0);
            // the same file with the new name holds the same elements
            assert_eq!(elements(&open(&OLD.replace(LEGACY_ELEMENT, MODEL_ELEMENT))), read);
        }

        #[test]
        fn a_description_under_the_legacy_name_is_not_a_modelled_element() {
            assert!(!modelled(&json!({"category": "Overige bouwdelen"})));
            let attributes: HashMap<&str, Value> = [(LEGACY_ELEMENT, json!({"category": "Overige bouwdelen", "role": "component"}))].into();
            assert!(model_element(|k| attributes.get(k)).is_none());
        }

        /// A pile and a reinforcing bar as files of earlier versions hold them: loose fields on the
        /// element beside its linear definition, under both names of the attribute.
        const OLD_LINEAR: &str = r#"{"header":{"id":"huis.ifcx","ifcxVersion":"ifcx_alpha","dataVersion":"1.0.0","author":"Open BIM Suite 2026.47.1","timestamp":"2026-11-30T09:00:00Z"},"imports":[],"schemas":{},"data":[
            {"path":"p1","attributes":{"bsi::ifc::class":{"code":"IfcPile"},"openaec::element":[{"id":1,"name":"Pile 1","tile":{"x":0,"y":0},"pile_number":3,"pile_mark":"P3","pile":{"kind":"precast-concrete","cone_resistance":"CPT-1","zone":{"zone":9,"locked":true}},"shape":{"linear":{"start":[1.0,2.0,0.0],"end":[1.0,2.0,-12.0],"profile":{"kind":"rectangle","width":0.25,"height":0.25},"roll":0.0}}}],"usd::usdgeom::mesh":{"points":[[0,0,0],[5,0,0],[5,0,3]],"faceVertexIndices":[0,1,2]}}},
            {"path":"b1","attributes":{"bsi::ifc::class":{"code":"IfcReinforcingBar"},"openaec::obs::modelElement":[{"id":2,"name":"Bar 2","tile":{"x":0,"y":0},"reinforcing_bar":true,"hairpin_leg":0.4,"shape":{"linear":{"start":[0.0,0.0,1.0],"end":[0.3,0.0,1.0],"profile":{"kind":"circle","diameter":0.012},"roll":0.0}}}],"usd::usdgeom::mesh":{"points":[[0,0,0],[5,0,0],[5,0,3]],"faceVertexIndices":[0,1,2]}}},
            {"path":"project","children":{"Pile 1 #1":"p1","Bar 2 #2":"b1"},"attributes":{"bsi::ifc::class":{"code":"IfcProject"}}}
        ]}"#;

        #[test]
        fn a_pile_and_a_bar_of_an_earlier_file_read_and_are_written_as_they_were() {
            let mut read = elements(&open(OLD_LINEAR));
            read.sort_by_key(|e| e.id);
            assert_eq!(read.iter().map(|e| e.linear_kind()).collect::<Vec<_>>(), [Some(bim_core::LinearKind::Pile), Some(bim_core::LinearKind::ReinforcingBar)]);
            let file: Value = serde_json::from_str(OLD_LINEAR).unwrap();
            let held = |path: &str, name: &str| file["data"].as_array().unwrap().iter().find(|n| n["path"] == path).unwrap()["attributes"][name][0].clone();
            assert_eq!(serde_json::to_value(&read[0]).unwrap(), held("p1", LEGACY_ELEMENT));
            assert_eq!(serde_json::to_value(&read[1]).unwrap(), held("b1", MODEL_ELEMENT));
            // saved again, they are written under the new name with the same fields
            let file_out = saved(&modelled_model(&read));
            let node = file_out["data"].as_array().unwrap().iter().find(|n| n["attributes"].get(MODEL_ELEMENT).is_some()).expect("a node of modelled elements");
            assert_eq!(node["attributes"][MODEL_ELEMENT], json!([held("p1", LEGACY_ELEMENT), held("b1", MODEL_ELEMENT)]));
        }

        #[test]
        fn an_old_base_with_a_new_layer_over_it_reads_the_layer() {
            // the layer over the file: the same node, the wall now 4 m high, under the new name
            let layer = r#"{"header":{"id":"options/ext.ifcx","ifcxVersion":"ifcx_alpha"},"imports":[{"uri":"../huis.ifcx"}],"schemas":{},"data":[
                {"path":"w1","attributes":{"openaec::obs::modelElement":[{"id":1,"name":"Wall 1","tile":{"x":0,"y":0},"shape":{"planar":{"form":{"wall":{"start":[0.0,0.0],"end":[5.0,0.0],"base":0.0,"height":4.0}},"thickness":0.2}}}]}}
            ]}"#;
            let bytes = |name: &str, text: &str| Source::Bytes { name: name.into(), data: Arc::new(text.as_bytes().to_vec()) };
            let stack = crate::loaders::load_stack(&[bytes("huis.ifcx", OLD), bytes("ext.ifcx", layer)], &Progress::default()).expect("an old base under a new layer");
            let read = elements(&stack);
            assert_eq!(read.len(), 1, "the element once, not once per name");
            let Shape::Planar(p) = &read[0].shape else { panic!() };
            assert!(matches!(p.form, PlanarForm::Wall { height, .. } if height == 4.0), "the layer's wall, not the base's");
        }
    }
}
