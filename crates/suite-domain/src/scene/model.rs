//! The neutral scene model every loader produces: Z-up, metres (or file units), one
//! triangle mesh or point cloud per layer.

use super::units::FastHashMap;
use bim_projection::parallel;
use crate::structural::display::StructuralDisplay;
use crate::structural::{StructuralIndex, StructuralItem, StructuralPart};
use glam::DVec3;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// One layer: a named triangle mesh with a single base colour (plus optional vertex colours).
#[derive(Debug, Clone, Default)]
pub struct Layer {
    pub name: String,
    /// Base colour (sRGB, 0..1).
    pub color: [f32; 3],
    /// xyz per vertex, Z up.
    pub positions: Vec<f32>,
    /// xyz per vertex, unit length; same length as `positions`.
    pub normals: Vec<f32>,
    /// Optional per-vertex sRGB colours (RGBA8); overrides `color` when present.
    pub colors: Option<Vec<[u8; 4]>>,
    /// Triangle list.
    pub indices: Vec<u32>,
    /// Pickable elements (BIM formats): element id, first index and index count in `indices`,
    /// sorted by first index.
    pub elements: Vec<(u64, u32, u32)>,
    /// The stretches of `indices` (first and count, in order) that lie wholly within the closed
    /// body the same element has on another layer: bars in their concrete. A view leaves them
    /// out while that body is closed.
    pub inside: Vec<(u32, u32)>,
    /// Element properties as flat JSON objects; moved into [`Model::props`] by [`Model::new`].
    pub props: Vec<(u64, String)>,
    /// Hidden in the file (a hidden SketchUp tag): starts switched off.
    pub hidden: bool,
    /// A point cloud (LAS, LAZ, E57): every vertex is a point, drawn as a dot of a few pixels;
    /// no `indices`, `normals` or `elements`.
    pub points: bool,
    /// Line segments (curves, text and hatch lines of CAD and NURBS models): pairs of vertex
    /// indices, drawn unlit in their vertices' colours in every view mode. Their vertices are
    /// not used by `indices`.
    pub lines: Vec<u32>,
    /// The curves among the line segments that are elements: (element id, first index into
    /// `lines`, index count), as `elements` for the triangles.
    pub line_elements: Vec<(u64, u32, u32)>,
    /// Images on the surfaces (textured materials and decals), when any vertex shows one.
    pub texturing: Option<Box<Texturing>>,
    /// A splat scene (3D Gaussian splatting): with `points`, every vertex is the centre of a
    /// splat and its colour the splat's base colour with its opacity in the fourth byte; drawn
    /// as sorted, blended Gaussians rather than dots.
    pub splats: Option<Arc<SplatData>>,
}

/// The images on a layer's surfaces: per vertex what it shows of which image, and the images.
#[derive(Debug, Clone, Default)]
pub struct Texturing {
    /// One per vertex, as `positions`; drawn without images when the lengths differ.
    pub vertices: Vec<TexVertex>,
    pub images: Vec<Arc<TextureImage>>,
}

/// What a vertex shows of the images of its layer: the material's image repeats across the
/// surface; a decal's shows only within 0..1 of its coordinates.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TexVertex {
    /// u, v in the material's image, then u, v in the decal's.
    pub uv: [f32; 4],
    /// The material's image and the decal's, by index + 1 into [`Texturing::images`] (0 none).
    pub image: [u16; 2],
    /// How much the material's image replaces the surface colour, and the decal's opacity
    /// (255 all); then whether the material's image also gives transparency (1).
    pub amount: [u8; 4],
}

/// An image a surface shows: straight sRGB pixels, row by row from the top.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextureImage {
    /// The image file as the model names it.
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// RGBA8, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// What a splat layer has beyond its centres and base colours.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SplatData {
    /// The covariance of every splat (xx, xy, xz, yy, yz, zz), in the axes of the layer.
    pub covariances: Vec<[f32; 6]>,
    /// The degree of the view-dependent colour: 0 to 3.
    pub sh_degree: u8,
    /// Its coefficients beyond degree 0, `((degree + 1)^2 - 1) * 3` per splat (each as red,
    /// green, blue).
    pub sh: Vec<f32>,
    /// The turn from the axes of the layer to the axes of the coefficients, row by row.
    pub sh_frame: [[f32; 3]; 3],
    /// The base colours are linear, not sRGB.
    pub linear: bool,
}

impl SplatData {
    /// Turns the splats about the vertical (with their layer's centres turned the same way).
    pub fn turn_z(&mut self, sin: f32, cos: f32) {
        let r = [[cos, -sin, 0.0], [sin, cos, 0.0], [0.0, 0.0, 1.0]];
        for c in &mut self.covariances {
            let m = [[c[0], c[1], c[2]], [c[1], c[3], c[4]], [c[2], c[4], c[5]]];
            // R M R^T
            let rm: Vec<[f32; 3]> = (0..3).map(|i| [0, 1, 2].map(|j| (0..3).map(|k| r[i][k] * m[k][j]).sum())).collect();
            let out = |i: usize, j: usize| (0..3).map(|k| rm[i][k] * r[j][k]).sum::<f32>();
            *c = [out(0, 0), out(0, 1), out(0, 2), out(1, 1), out(1, 2), out(2, 2)];
        }
        // a direction of the turned layer is turned back before the old frame
        let f = self.sh_frame;
        self.sh_frame = [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| f[i][k] * r[j][k]).sum()));
    }
}

/// So many vertices and indices a thread of its own is worth, making layers ready.
const LAYERS_AT_ONCE: usize = 100_000;

impl Layer {
    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }

    /// How much work it is to go through: its vertices and its indices.
    fn length(&self) -> usize {
        self.vertex_count() + self.indices.len()
    }

    /// Gives back what its lists hold beyond their contents: a list that grew by doubling, as
    /// those of a reader do, holds up to twice what is in it.
    fn let_go_of_spare_room(&mut self) {
        fn fit<T>(list: &mut Vec<T>) {
            if list.capacity() > list.len() + list.len() / 16 {
                list.shrink_to_fit();
            }
        }
        fit(&mut self.positions);
        fit(&mut self.normals);
        fit(&mut self.indices);
        fit(&mut self.elements);
        fit(&mut self.lines);
        fit(&mut self.line_elements);
        if let Some(colors) = &mut self.colors {
            fit(colors);
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// The points of a point cloud layer (0 for a mesh).
    pub fn point_count(&self) -> usize {
        if self.points { self.vertex_count() } else { 0 }
    }

    /// The triangles of the elements (or the whole layer) that enclose volume, for the cut fill.
    pub fn solid_indices(&self) -> Vec<u32> {
        self.solid_bodies(true).0
    }

    /// As [`Self::solid_indices`], and where each element's lie among them with the box round
    /// them. Without what lies within closed bodies (`Self::inside`) unless `all`: the fill of
    /// those bodies covers it.
    pub fn solid_bodies(&self, all: bool) -> (Vec<u32>, Vec<SolidBody>) {
        let whole = [(0u64, 0u32, self.indices.len() as u32)];
        let ranges = if self.elements.is_empty() { &whole[..] } else { &self.elements[..] };
        let (mut out, mut bodies) = (Vec::new(), Vec::new());
        for &(_, first, count) in ranges {
            let from = out.len();
            // up to and between what is left out (in its order in the layer)
            let (mut at, end) = (first, first + count);
            let next = if all { self.inside.len() } else { self.inside.partition_point(|&(a, n)| a + n <= first) };
            for &(a, n) in self.inside[next..].iter().take_while(|i| i.0 < end) {
                out.extend_from_slice(self.indices.get(at as usize..a.max(at) as usize).unwrap_or_default());
                at = at.max(a + n).min(end);
            }
            out.extend_from_slice(self.indices.get(at as usize..end as usize).unwrap_or_default());
            let tris = &out[from..];
            if tris.is_empty() || !tris.iter().all(|&i| 3 * (i as usize) + 2 < self.positions.len()) || !encloses_volume(&self.positions, tris) {
                out.truncate(from);
                continue;
            }
            let (min, max) = tris.iter().map(|&i| glam::Vec3::from_slice(&self.positions[3 * i as usize..])).fold((glam::Vec3::INFINITY, glam::Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
            bodies.push(SolidBody { from: from as u32, to: out.len() as u32, min, max });
        }
        (out, bodies)
    }

    /// The element drawn by triangle `tri`, if the layer has elements.
    pub fn element_at(&self, tri: usize) -> Option<u64> {
        let at = (3 * tri) as u32;
        let k = self.elements.partition_point(|e| e.1 <= at).checked_sub(1)?;
        let (id, first, count) = self.elements[k];
        (at < first + count).then_some(id)
    }
}

/// The triangles of one element that enclose volume, among those of its layer
/// ([`Layer::solid_bodies`]), and the box round them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolidBody {
    pub from: u32,
    pub to: u32,
    pub min: glam::Vec3,
    pub max: glam::Vec3,
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Bounds {
    pub fn empty() -> Self {
        Self { min: [f32::INFINITY; 3], max: [f32::NEG_INFINITY; 3] }
    }

    pub fn is_valid(&self) -> bool {
        (0..3).all(|i| self.min[i].is_finite() && self.max[i].is_finite() && self.min[i] <= self.max[i])
    }

    pub fn extend(&mut self, p: [f32; 3]) {
        for i in 0..3 {
            self.min[i] = self.min[i].min(p[i]);
            self.max[i] = self.max[i].max(p[i]);
        }
    }

    pub fn center(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| 0.5 * (self.min[i] + self.max[i]))
    }

    pub fn size(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| self.max[i] - self.min[i])
    }

    pub fn radius(&self) -> f32 {
        let s = self.size();
        0.5 * (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt()
    }
}

/// An element as its own file names it: the index of its model among the open ones and its id
/// in that file. It stays the same when another model is added; the id in the shown model
/// ([`Model::combine`] renumbers) does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElementKey {
    pub model: u32,
    pub source: u64,
}

#[path = "shared_layers.rs"]
mod shared_layers;
use shared_layers::SharedLayer;
pub use shared_layers::{Layers, Ready};

/// Labelled property strings for the last edit of a federated project.
/// The per-file cache is discarded on rename, relabelling or removal.
#[derive(Debug, Default, Clone)]
pub struct EditProperties(Vec<FileProperties>);

#[derive(Debug, Default, Clone)]
struct FileProperties {
    placed: shared_layers::Placed,
    name: String,
    label: Option<(String, String)>,
    entries: HashMap<u64, Labelled>,
}

/// The properties of an element with the name of its file in them, and what they were made from.
#[derive(Debug, Clone)]
struct Labelled {
    text: String,
    /// What it was made from, where that is not simply the start of `text` and a brace.
    raw: Option<String>,
    /// How long that start is.
    start: usize,
}

impl Labelled {
    fn new(raw: &str, source: &str, label: Option<&(String, String)>) -> Self {
        let made = Self { text: with_source(raw, source, label), raw: None, start: raw.len().saturating_sub(1) };
        // (held once: what an element says is most of what a large model says)
        if made.of(raw) { made } else { Self { raw: Some(raw.to_owned()), ..made } }
    }

    /// Whether it was made from `raw`.
    fn of(&self, raw: &str) -> bool {
        match &self.raw {
            Some(old) => old == raw,
            None => raw.len() == self.start + 1 && raw.ends_with('}') && self.text.as_bytes().get(..self.start) == Some(&raw.as_bytes()[..self.start]),
        }
    }
}

impl FileProperties {
    fn update(&mut self, model: &Model, source: &str, label: Option<&(String, String)>) {
        if self.name != source || self.label.as_ref() != label {
            self.name = source.to_owned();
            self.label = label.cloned();
            self.entries.clear();
        }
        self.entries.retain(|id, _| model.props.contains_key(id));
        for (&id, raw) in &model.props {
            if self.entries.get(&id).is_some_and(|old| old.of(raw)) { continue; }
            self.entries.insert(id, Labelled::new(raw, source, label));
        }
    }
}

/// How many bytes the file of a model is. The copies of a model share it: after the file was
/// written again they all say what it is now, without a model being made anew.
#[derive(Debug, Clone, Default)]
pub struct FileSize(Arc<AtomicU64>);

impl FileSize {
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, bytes: u64) {
        self.0.store(bytes, Ordering::Relaxed);
    }
}

impl From<u64> for FileSize {
    fn from(bytes: u64) -> FileSize {
        FileSize(Arc::new(AtomicU64::new(bytes)))
    }
}

/// A loaded model.
#[derive(Debug, Clone)]
pub struct Model {
    /// Unique id, used by the GPU cache to know when to upload.
    pub id: u64,
    pub path: PathBuf,
    pub format: String,
    pub file_size: FileSize,
    pub load_time: Duration,
    pub layers: Layers,
    pub bounds: Bounds,
    /// The file was Y up and the loader turned it to Z up.
    pub source_y_up: bool,
    /// Element properties (flat JSON object per element id).
    pub props: HashMap<u64, String>,
    /// For a combined model ([`Model::combine`]): the key of every element and back; empty for
    /// a model of one file, whose ids are the keys.
    pub keys: HashMap<u64, ElementKey>,
    pub ids: HashMap<ElementKey, u64>,
    /// Views saved in the file (Revit), in world coordinates.
    pub views: Vec<SavedView>,
    /// What the file says about the project besides geometry (Revit).
    pub project: ProjectData,
    /// Structural analysis models (nodes, members, supports, ...): typed document objects with
    /// element ids, drawn from the document rather than from layer triangles. Set with
    /// [`Model::set_structural`].
    pub structural: Vec<StructuralPart>,
    /// Element id → structural object, built by [`Model::set_structural`].
    pub structural_index: StructuralIndex,
    /// What the renderer draws of the structural parts (member axes, node glyphs), derived with
    /// them by [`Model::set_structural`]: on the load worker for a loaded file, never per frame.
    pub structural_display: Option<Arc<StructuralDisplay>>,
    /// Where each source model sits in the world (f64, Z up, metres); index = the `model` of a
    /// [`StructuralPart`]. One entry for a loaded file, one per file for a combined model.
    pub origins: Vec<Origin>,
}

/// Where a source model's display coordinates sit in the world, in f64 (Z up, metres).
///
/// A display point `q` (the f32 positions of the layers, relative to the model's anchor) is the
/// world point `anchor + q - shift`. `shift` is the translation [`Model::combine`] applied to
/// align the model with the first one (display alignment on Add, under 10 km).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Origin {
    /// The anchor the loader subtracted; `None` when the format has none (the display
    /// coordinates are the file's own).
    pub anchor: Option<DVec3>,
    /// The translation applied to the display coordinates by [`Model::combine`].
    pub shift: DVec3,
}

impl Origin {
    /// The display coordinates of a world point, in f64.
    pub fn display(&self, world: DVec3) -> DVec3 {
        world - self.anchor.unwrap_or(DVec3::ZERO) + self.shift
    }

    /// The world point of display coordinates.
    pub fn world(&self, display: DVec3) -> DVec3 {
        display - self.shift + self.anchor.unwrap_or(DVec3::ZERO)
    }
}

/// Above this distance between two models' anchors, [`Model::combine`] does not align them: the
/// f32 display would lose millimetres.
pub const ALIGN_LIMIT: f64 = 10_000.0;

/// Spatial ownership is keyed by identity, independent of display names and elevations.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelBranch {
    pub site: Option<(String, String)>,
    pub building: Option<(String, String)>,
    pub name: String,
    pub elevation: f32,
}

/// An element of the modelled project that shows nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Undrawn {
    pub id: u64,
    /// The path of its node.
    pub path: String,
    pub name: String,
    pub class: &'static str,
    /// The path of its level.
    pub level: Option<String>,
    /// Its definition and those of its connections, as the properties of one that shows hold them.
    pub definition: String,
}

impl ProjectData {
    /// The names of the grid lines of the modelled project, in its order; of a file that was read,
    /// those the modelled project takes over from it.
    pub fn modelled_grid_names(&self) -> Vec<&str> {
        match self.modelled_grids.is_empty() {
            true => self.elements.iter().filter_map(|d| d.get(crate::export::ifcx::GRID)?.get("name")?.as_str()).collect(),
            false => self.modelled_grids.iter().map(|g| g.name.as_str()).collect(),
        }
    }
}

/// How much of the geometry of a file is in the model, for a file that can be too heavy to show
/// in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coverage {
    /// How many of the models in the file show, and how many there are.
    pub shown: usize,
    pub models: usize,
    /// How many elements have fewer triangles than in the file: openings and small details of
    /// them may be missing, and what is measured or checked on their shape is about right.
    pub simplified: usize,
}

/// Project data besides geometry (Revit): project information, levels, phases, grids, rooms,
/// sheets.
#[derive(Debug, Clone, Default)]
pub struct ProjectData {
    /// How much of the geometry of a file too heavy to show in full is in the model.
    pub coverage: Option<Coverage>,
    /// The text of the IFCX file it was read from, to save into (see `export::ifcx_keep`).
    pub source_text: Option<std::sync::Arc<crate::export::ifcx_keep::Packed>>,
    /// IFCX node paths of editable elements, keyed by their numeric kernel IDs.
    pub authored_paths: HashMap<u64, String>,
    /// How the file's browser can order its views (Revit): each of its organizations, with the
    /// folders of each of [`Model::views`] of this file; and the one it is taken to show.
    pub view_orders: Vec<ViewOrder>,
    pub view_order: Option<usize>,
    /// Sheets (Revit, beta): the paper and the views placed on it.
    pub sheets: Vec<Sheet>,
    /// Drawings without a model (Revit, beta): legends and drafting views, with their lines,
    /// texts and dimensions.
    pub drafts: Vec<Draft>,
    /// The cut the file opens with, in display coordinates (Rhino: the clipping plane that clips
    /// its perspective view).
    pub section: Option<crate::section::SectionPlane>,
    /// Labels on points of the model, a fixed size on the screen whatever the distance, as
    /// Rhino draws its text dots: display coordinates, text, background colour and the layer
    /// (by name) whose visibility they follow.
    pub dots: Vec<ModelDot>,
    /// The cut patterns of the materials (Revit), by the material's name: how a cut through an
    /// element of that material is hatched.
    pub cut_patterns: std::collections::HashMap<String, crate::hatching::Pattern>,
    /// The parts elements are made of, where they are of several materials (a modelled wall's
    /// layers): the layer of the model, the first index and the index count of the part's
    /// triangles, and its material in `part_materials`; sorted by layer and first index. A cut
    /// through such an element is a face per part, each hatched as its material.
    pub parts: Vec<(usize, u32, u32, u32)>,
    /// The assemblies elements are made of (the prefab units of a modelled timber frame): where
    /// each is drawn within its element; sorted by layer and first index. An export writes each
    /// as an assembly of its own under its element.
    pub assemblies: Vec<Assembly>,
    /// The reinforcing bars modelled elements carry in their concrete: the layer of the model,
    /// the first vertex and the vertex count of each run of them; sorted. They show in 3D and
    /// are left out of the cut drawings, where a reinforcement drawing has its own signs for them.
    pub bars: Vec<(usize, u32, u32)>,
    /// What a floor plan draws by a symbol and so does not cut: the leaf of each modelled door
    /// (drawn open, with its swing) and the pane of each window (a line); the layer, the first
    /// vertex and the vertex count of each, sorted.
    pub symbolised: Vec<(usize, u32, u32)>,
    /// What the parts are made of: each material with how a cut through it is hatched.
    pub part_materials: Vec<crate::hatching::PartMaterial>,
    /// The earth under the terrain a section cuts (Revit, the settings of the site): the height
    /// down to which it is filled (metres) and the name of the material it is hatched as.
    pub earth: Option<(f32, Option<String>)>,
    /// The phases of the elements and of the views (Revit): what a view leaves out or draws in
    /// halftone.
    pub phasing: crate::phasing::Phasing,
    /// What the elements of an IFCX file say themselves of the phase they are made in and the one
    /// they go in, by the names of phases or of work ([`crate::document::phases::DRIVING`]).
    pub phased: HashMap<u64, bim_core::Phased>,
    /// Per view (its path) the elements it leaves out because their family shows none of their
    /// solids as the view looks at them (Revit): a pile in a plan that draws only its symbol.
    pub switched_off: std::collections::HashMap<String, std::collections::HashSet<u64>>,
    /// Per view (its path) how it draws elements otherwise than their materials say (Revit: the
    /// filters of the view or of its template), by element.
    pub looks: std::collections::HashMap<String, std::sync::Arc<std::collections::HashMap<u64, crate::hatching::Look>>>,
    /// The pairs of elements joined in the file (Revit), the smaller id first: a drawing leaves
    /// out the line between two of them of one material.
    pub joins: std::collections::HashSet<(u64, u64)>,
    /// The properties of what the legends and drafting views draw, by its element in the file.
    pub drawn: crate::scene::drawn::Drawn,
    /// What a reader knows of the parts of its drawings, by the element their lines and texts
    /// carry: a JSON array of `[name, value]` pairs as the reader wrote it, read when the part
    /// is picked.
    pub drawn_pairs: std::collections::HashMap<u64, String>,
    /// What an IFC file says of its elements besides their shape, by their ids in that file.
    pub facts: Option<std::sync::Arc<crate::loaders::ifc_facts::IfcFacts>>,
    /// In a scene of several files: those of each that is an IFC or an IFCX file, by the number of the file
    /// ([`ElementKey::model`]). Empty in the model of one file.
    pub facts_of: Vec<Option<std::sync::Arc<crate::loaders::ifc_facts::IfcFacts>>>,
    /// Project information: (key, value). Built-in keys: `number`, `name`, `client`, `status`;
    /// other keys are the captions of the project's own parameters.
    pub info: Vec<(String, String)>,
    /// Values a simulation file gives at the points or cells of its mesh, and where the vertices
    /// of its layers come from (VTK).
    pub fields: Option<std::sync::Arc<crate::fields::Fields>>,
    /// Levels: name and elevation (metres), low to high.
    pub levels: Vec<(String, f32)>,
    /// The path the file gives a level, by its name: what its elements and plans name it by. A
    /// level without one gets a path of its name and elevation.
    pub level_paths: Vec<(String, String)>,
    pub level_branches: std::collections::BTreeMap<String, LevelBranch>,
    pub spatial_containment: HashMap<String, String>,
    /// Phases in the order of the project.
    pub phases: Vec<String>,
    pub grids: Vec<GridLine>,
    /// The grid lines of the modelled project as it holds them, in its order: what a dimension on
    /// a grid line counts by, and whether each is locked. Those of `grids` are where they show.
    pub modelled_grids: Vec<bim_core::GridDef>,
    /// The elements of the modelled project that show nothing (the kernel refuses to make them,
    /// or nothing is left of them): no layer holds them, a file must.
    pub undrawn: Vec<Undrawn>,
    pub rooms: Vec<Room>,
    /// The drawings of an IFCX file this viewer wrote: floor plans, sections and sheets as its
    /// `o3v::` nodes (path, attributes), in file order; the project document takes them over.
    pub drawings: Vec<(String, serde_json::Value)>,
    /// The definitions of elements this viewer modelled, as an IFCX file it wrote holds them
    /// (`openaec::obs::modelElement`); the modeller takes them over.
    pub elements: Vec<serde_json::Value>,
    /// Read-only, versioned parameter dictionaries, one per source document.
    pub components: Vec<Arc<serde_json::Value>>,
    /// Adopted identities in the first file, for its drawings and schedules.
    pub source_ids: HashMap<u64, u64>,
    /// The library of the modelled project as IFCX nodes (its materials and types): an IFCX file
    /// written from the model holds them, and the reader gives the library back.
    pub types: Vec<serde_json::Value>,
    /// The walls of the file the Modeller can take over as editable walls (Revit), by element id.
    pub walls: HashMap<u64, SourceWall>,
    /// Schedules: computed after the model shows, as they take seconds on a large project.
    pub schedules: Later<Vec<Schedule>>,
    /// Where in the world the zero of each analysis model of the file lies that is drawn, for a
    /// file that says it of each; else they are all at the file's own.
    pub structural_zeros: Vec<DVec3>,
    /// The drawings of the file (Revit), read after the model shows: on a large project they
    /// take far longer than the model itself. [`ProjectData::take_over`] puts them in.
    pub later: Later<Drawings>,
}

/// What the drawings of a file add to its project: the parts of [`ProjectData`] a loader may
/// leave for after the model shows.
#[derive(Debug, Clone, Default)]
pub struct Drawings {
    pub sheets: Vec<Sheet>,
    pub drafts: Vec<Draft>,
    pub phasing: crate::phasing::Phasing,
    pub switched_off: std::collections::HashMap<String, std::collections::HashSet<u64>>,
    pub looks: std::collections::HashMap<String, std::sync::Arc<std::collections::HashMap<u64, crate::hatching::Look>>>,
    pub joins: std::collections::HashSet<(u64, u64)>,
    pub drawn: crate::scene::drawn::Drawn,
    pub drawings: Vec<(String, serde_json::Value)>,
}

impl ProjectData {
    /// Whether vertex `v` of `layer` is of a reinforcing bar (see `bars`).
    pub fn bar_at(&self, layer: usize, v: u32) -> bool {
        let Some(k) = self.bars.partition_point(|b| (b.0, b.1) <= (layer, v)).checked_sub(1) else { return false };
        let (of, first, count) = self.bars[k];
        of == layer && v < first + count
    }

    /// Whether vertex `v` of `layer` is of what a floor plan draws by a symbol (see `symbolised`).
    pub fn symbol_at(&self, layer: usize, v: u32) -> bool {
        let Some(k) = self.symbolised.partition_point(|b| (b.0, b.1) <= (layer, v)).checked_sub(1) else { return false };
        let (of, first, count) = self.symbolised[k];
        of == layer && v < first + count
    }

    /// Puts in the drawings that were read after the model.
    pub fn take_over(&mut self, drawings: Drawings) {
        self.sheets = drawings.sheets;
        self.drafts = drawings.drafts;
        self.phasing = drawings.phasing;
        self.switched_off = drawings.switched_off;
        self.looks = drawings.looks;
        self.joins = drawings.joins;
        self.drawn = drawings.drawn;
        self.drawings = drawings.drawings;
    }
}

/// An assembly of an element: a prefab unit of a framed system, as the model draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct Assembly {
    /// The layer of the model, the first index and the index count of its triangles.
    pub layer: usize,
    pub first: u32,
    pub count: u32,
    /// The element it is of, which of that element's assemblies it is (from 1) and how many
    /// that element has.
    pub element: u64,
    pub number: u32,
    pub of: u32,
    /// Its mark, as its element drawings carry it.
    pub mark: String,
    /// How long it is (metres) and how many parts it is made of.
    pub length: f64,
    pub parts: u32,
}

impl ProjectData {
    /// The assemblies of element `id` drawn in `layer`, in order.
    pub fn assemblies_of(&self, layer: usize, id: u64) -> impl Iterator<Item = &Assembly> {
        self.assemblies.iter().filter(move |a| a.layer == layer && a.element == id)
    }

    /// The material (in `part_materials`) of the part that triangle `tri` of `layer` draws,
    /// when the triangle is of a part.
    pub fn part_at(&self, layer: usize, tri: usize) -> Option<u32> {
        if self.parts.is_empty() {
            return None;
        }
        let at = (3 * tri) as u32;
        let k = self.parts.partition_point(|p| (p.0, p.1) <= (layer, at)).checked_sub(1)?;
        let (of, first, count, material) = self.parts[k];
        (of == layer && at < first + count).then_some(material)
    }
}

impl Model {
    /// Reads now what the loader left for after the model shows (its drawings), if anything.
    pub fn complete(&mut self) {
        if let Some(work) = self.project.later.take() {
            self.project.take_over(work());
        }
    }
}

/// A wall of an opened file that the Modeller can take over as an editable wall (Revit), in the
/// model's display coordinates (metres, Z up): the file's location line as its axis, its base and
/// height, its type's total thickness, the doors and windows in it as openings, and the name of
/// its base level.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SourceWall {
    pub start: glam::DVec2,
    pub end: glam::DVec2,
    pub base: f64,
    pub height: f64,
    pub thickness: f64,
    pub openings: Vec<bim_core::Opening>,
    /// The doors and windows that make those openings, each with its own hole: where the parts of
    /// one door overlap, `openings` has one hole and this has each part.
    #[serde(default)]
    pub fills: Vec<SourceFill>,
    pub level: Option<String>,
    /// Its type's layers, from its exterior face in; empty when the file gives none.
    pub layers: Vec<SourceLayer>,
    /// Its exterior face is on the left, walking from `start` to `end`.
    pub exterior_left: bool,
}

/// A door or window in a wall of an opened file: its element, which of the two it is, and the
/// hole it makes in the wall (along the wall's line from its start, and up from its base).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SourceFill {
    pub element: u64,
    pub door: bool,
    pub opening: bim_core::Opening,
}

/// A layer of a wall of an opened file: its material as the file names it (empty: none), its
/// thickness in metres, what the file says it is for, and its material's colour.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SourceLayer {
    pub material: String,
    pub thickness: f64,
    pub function: String,
    pub colour: Option<[u8; 3]>,
}

/// Work a loader leaves for after the model shows; whoever takes it runs it (once).
pub struct Later<T>(Arc<Left<T>>);

type Work<T> = Box<dyn FnOnce() -> T + Send>;

struct Left<T> {
    work: Mutex<Option<Work<T>>>,
    /// What the work gave, where it is kept (see [`Later::get`]).
    made: OnceLock<T>,
    /// Whether the window took it.
    taken: AtomicBool,
}

impl<T> Later<T> {
    pub fn new(work: impl FnOnce() -> T + Send + 'static) -> Self {
        Self(Arc::new(Left { work: Mutex::new(Some(Box::new(work))), made: OnceLock::new(), taken: AtomicBool::new(false) }))
    }

    /// The work, the first time (`None` when there is none or it was taken).
    pub fn take(&self) -> Option<Work<T>> {
        self.0.work.lock().ok()?.take()
    }

    /// What the work gives, which is done now where it was not yet and then kept; none where
    /// there is no work, or where someone took it ([`Later::take`]).
    pub fn get(&self) -> Option<&T> {
        if self.0.made.get().is_none() {
            // (who comes while another is at work waits for it)
            let mut work = self.0.work.lock().ok()?;
            if let Some(work) = work.take() {
                let _ = self.0.made.set(work());
            }
        }
        self.0.made.get()
    }

    /// Whether there is nothing in it and never was.
    pub fn is_none(&self) -> bool {
        !self.0.taken.load(Ordering::Relaxed) && self.0.made.get().is_none() && self.0.work.try_lock().is_ok_and(|work| work.is_none())
    }
}

impl<T: Clone + Default + Send + Sync + 'static> Later<T> {
    /// The work as [`Later::take`] gives it, once, while what it gives is kept for who asks after
    /// that ([`Later::get`]): the window shows it, and a file is written with it.
    pub fn take_kept(&self) -> Option<Work<T>> {
        if self.is_none() || self.0.taken.swap(true, Ordering::Relaxed) {
            return None;
        }
        let own = self.clone();
        Some(Box::new(move || own.get().cloned().unwrap_or_default()))
    }
}

impl<T> Default for Later<T> {
    fn default() -> Self {
        Self(Arc::new(Left { work: Mutex::default(), made: OnceLock::new(), taken: AtomicBool::new(false) }))
    }
}

impl<T> Clone for Later<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> std::fmt::Debug for Later<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let waiting = self.0.work.try_lock().is_ok_and(|w| w.is_some());
        write!(f, "Later({})", if waiting { "waiting" } else { "none" })
    }
}

/// A grid line (world, metres) at the height it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct GridLine {
    pub name: String,
    pub a: [f32; 3],
    pub b: [f32; 3],
    /// How far the middle of a curved one lies to the left of the straight line between its ends,
    /// in plan; 0 for a straight one.
    pub rise: f32,
    /// The ends (its first, its second) that show no bubble.
    pub bare: [bool; 2],
}

impl GridLine {
    /// The way it runs in plan.
    pub fn course(&self) -> bim_core::Course {
        let flat = |p: [f32; 3]| glam::DVec2::new(f64::from(p[0]), f64::from(p[1]));
        bim_core::Course { start: flat(self.a), end: flat(self.b), rise: f64::from(self.rise) }
    }

    pub fn is_curved(&self) -> bool {
        self.rise != 0.0 && self.course().is_curved()
    }

    /// The piece of it from part `from` to part `to` of its length; both may lie beyond its ends.
    pub fn part(&self, from: f64, to: f64) -> GridLine {
        let (a, b) = (glam::Vec3::from_array(self.a), glam::Vec3::from_array(self.b));
        let mut line = GridLine { a: a.lerp(b, from as f32).to_array(), b: a.lerp(b, to as f32).to_array(), ..self.clone() };
        if self.is_curved() {
            let piece = self.course().part(from, to);
            (line.a[0], line.a[1]) = (piece.start.x as f32, piece.start.y as f32);
            (line.b[0], line.b[1]) = (piece.end.x as f32, piece.end.y as f32);
            line.rise = piece.rise as f32;
        }
        line
    }

    /// The points it is drawn through: its two ends, or those of its arc.
    pub fn points(&self) -> Vec<[f32; 3]> {
        if !self.is_curved() {
            return vec![self.a, self.b];
        }
        let points = self.course().points();
        let last = (points.len() - 1) as f32;
        points.iter().enumerate().map(|(k, p)| [p.x as f32, p.y as f32, self.a[2] + (self.b[2] - self.a[2]) * k as f32 / last]).collect()
    }
}

/// A room: number, name, level and the values of the project's own room parameters.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Room {
    pub number: String,
    pub name: String,
    pub level: Option<String>,
    pub extra: Vec<(String, String)>,
}

/// A schedule (Revit): a table of elements the file defines. The file keeps only its
/// definition; the loader computed the rows.
#[derive(Debug, Clone, Default)]
pub struct Schedule {
    pub name: String,
    /// The title above the table (the name unless the file sets another).
    pub title: String,
    /// Headings of the shown columns.
    pub columns: Vec<String>,
    pub rows: Vec<ScheduleRow>,
    /// The rows could be computed (not yet for material takeoffs and key schedules).
    pub computed: bool,
}

/// A row of a schedule: one cell per column, as Revit shows it (empty when there is no value
/// or the elements of a group differ; `None` when the loader could not work the value out).
#[derive(Debug, Clone, Default)]
pub struct ScheduleRow {
    pub cells: Vec<Option<String>>,
    /// The image a cell shows instead of a text, per column; empty when the row has none.
    pub images: Vec<Option<iced::widget::image::Handle>>,

    /// The elements of the row: one when itemized, the group's otherwise.
    pub elements: Vec<u64>,
    /// The grand total.
    pub total: bool,
}

/// A sheet (Revit, beta): the paper and the views placed on it, in sheet metres (x right, y up)
/// with the title block's insertion point at the origin.
#[derive(Debug, Clone, Default)]
pub struct Sheet {
    pub number: String,
    pub name: String,
    /// Number and name: "CP-21 Constructietekening".
    pub title: String,
    /// The paper, when the title block tells its size.
    pub paper: Option<SheetRect>,
    pub viewports: Vec<SheetViewport>,
    /// The lines of its title block.
    pub lines: Vec<[[f32; 2]; 2]>,
    /// The texts of its title block: its fixed ones and its labels, filled in.
    pub texts: Vec<DraftText>,
    /// The schedules placed on it.
    pub tables: Vec<SheetTable>,
    /// The images of its title block, such as a logo.
    pub images: Vec<SheetImage>,
    /// The regions of its title block filled in one colour.
    pub fills: Vec<DraftFill>,
    /// The colour of each line of its title block that has one of its own: as many as `lines`,
    /// or none.
    pub line_colors: Vec<Option<[u8; 3]>>,
    /// How wide each of those lines is on the paper (metres) that has a width of its own: as many
    /// as `lines`, or none.
    pub line_widths: Vec<Option<f32>>,
}

/// A label on a point of the model (see [`ProjectData::dots`]).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ModelDot {
    pub at: [f32; 3],
    pub text: String,
    pub color: [u8; 3],
    pub layer: String,
}

/// An image on a sheet (sheet metres).
#[derive(Debug, Clone)]
pub struct SheetImage {
    pub center: [f32; 2],
    /// Its width and height.
    pub size: [f32; 2],
    /// How it is turned (radians, counterclockwise).
    pub angle: f32,
    pub image: iced::widget::image::Handle,
}

impl Sheet {
    pub fn new(number: String, name: String, paper: Option<SheetRect>, viewports: Vec<SheetViewport>) -> Self {
        let title = Self::title_of(&number, &name);
        Self { number, name, title, paper, viewports, lines: Vec::new(), texts: Vec::new(), tables: Vec::new(), images: Vec::new(), fills: Vec::new(), line_colors: Vec::new(), line_widths: Vec::new() }
    }

    /// How wide line `k` of its title block is on the paper (metres), when it has a width of its own.
    pub fn line_width(&self, k: usize) -> Option<f32> {
        if self.line_widths.len() == self.lines.len() { self.line_widths[k] } else { None }
    }

    fn title_of(number: &str, name: &str) -> String {
        [number, name].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ")
    }

    /// What the sheet covers: the paper, every viewport and every schedule, and what its title
    /// block draws.
    pub fn extent(&self) -> Option<SheetRect> {
        let tables = self.tables.iter().map(SheetTable::rect);
        let images = self.images.iter().map(|i| SheetRect::around(i.center, i.size));
        let points = self.lines.iter().flatten().copied().chain(self.texts.iter().flat_map(|t| [t.at, [t.at[0] + t.width, t.at[1] + t.height]]));
        let block = points.map(|p| SheetRect { min: p, max: p });
        self.paper.iter().copied().chain(self.viewports.iter().map(|v| v.rect)).chain(tables).chain(images).chain(block).reduce(SheetRect::union)
    }
}

/// A schedule placed on a sheet, as the table the file stores for it (sheet metres).
#[derive(Debug, Clone, Default)]
pub struct SheetTable {
    /// The name of its schedule.
    pub schedule: String,
    /// Its upper left corner.
    pub origin: [f32; 2],
    /// The widths of its columns.
    pub columns: Vec<f32>,
    /// Its rows, from the top.
    pub rows: Vec<TableRow>,
}

/// A row of a [`SheetTable`].
#[derive(Debug, Clone, Default)]
pub struct TableRow {
    pub height: f32,
    /// Its cells, from the left; a cell another one covers is left out.
    pub cells: Vec<TableCell>,
    /// The title above the columns: its cell runs over the full width.
    pub title: bool,
    /// A blank line or a footer: no borders between its cells.
    pub plain: bool,
}

/// A cell of a [`SheetTable`].
#[derive(Debug, Clone, Default)]
pub struct TableCell {
    /// The column it starts in, and how many it covers.
    pub column: u16,
    pub span: u16,
    pub text: String,
    /// The height of its letters (metres on paper).
    pub size: f32,
    /// 0 left, 1 centre, 2 right.
    pub align: u8,
    /// 0 top, 1 middle, 2 foot.
    pub vertical: u8,
    /// It shows a value of the row's elements that the file does not store.
    pub open: bool,
    /// The image it shows, once the computed schedule gives it.
    pub image: Option<iced::widget::image::Handle>,
}

impl SheetTable {
    pub fn width(&self) -> f32 {
        self.columns.iter().sum()
    }

    /// What it covers on the sheet.
    pub fn rect(&self) -> SheetRect {
        let height: f32 = self.rows.iter().map(|r| r.height).sum();
        SheetRect { min: [self.origin[0], self.origin[1] - height], max: [self.origin[0] + self.width(), self.origin[1]] }
    }

    /// The table with its open cells filled from the computed schedule. A row of the table takes
    /// the one computed row that agrees with every text the file stores for it; where no text
    /// tells them apart, the rows go by their order when there are as many of each.
    pub fn filled(&self, computed: Option<&Schedule>) -> SheetTable {
        let mut table = self.clone();
        let Some(s) = computed.filter(|s| s.computed && s.columns.len() == self.columns.len()) else { return table };
        let values: Vec<&ScheduleRow> = s.rows.iter().filter(|r| !r.total).collect();
        let open = |r: &TableRow| !r.title && r.cells.iter().any(|c| c.open);
        let rows: Vec<usize> = (0..table.rows.len()).filter(|&k| open(&table.rows[k])).collect();
        // how a computed row stands to a row of the table: the texts they both have, and whether
        // all of those are the same
        let agrees = |row: &TableRow, value: &ScheduleRow| {
            let both = row.cells.iter().filter(|c| !c.text.trim().is_empty()).filter_map(|c| Some((c.text.trim(), value.cells.get(c.column as usize)?.as_deref()?.trim()))).filter(|(_, v)| !v.is_empty());
            let (mut compared, mut same) = (0, true);
            for (text, value) in both {
                compared += 1;
                same &= text == value;
            }
            (compared > 0).then_some(same)
        };
        let mut taken = vec![false; values.len()];
        let mut of: Vec<Option<usize>> = rows
            .iter()
            .map(|&k| {
                let mut candidates = (0..values.len()).filter(|&v| agrees(&table.rows[k], values[v]) == Some(true));
                let first = candidates.next()?;
                candidates.next().is_none().then_some(first)
            })
            .collect();
        // a computed row is one row of the table only
        for v in of.iter_mut() {
            if let Some(k) = *v {
                if std::mem::replace(&mut taken[k], true) {
                    *v = None;
                }
            }
        }
        if of.iter().all(Option::is_none) && rows.len() == values.len() {
            of = (0..rows.len()).map(Some).collect();
        }
        for (&k, value) in rows.iter().zip(of).filter_map(|(k, v)| Some((k, values[v?]))) {
            for cell in table.rows[k].cells.iter_mut().filter(|c| c.open) {
                let column = cell.column as usize;
                if let Some(Some(text)) = value.cells.get(column) {
                    cell.text.clone_from(text);
                }
                cell.image = value.images.get(column).cloned().flatten();
            }
        }
        table
    }
}

/// A rectangle on a sheet (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetRect {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl SheetRect {
    pub fn around(center: [f32; 2], size: [f32; 2]) -> Self {
        Self { min: [center[0] - size[0] / 2.0, center[1] - size[1] / 2.0], max: [center[0] + size[0] / 2.0, center[1] + size[1] / 2.0] }
    }

    pub fn union(self, o: Self) -> Self {
        Self { min: [self.min[0].min(o.min[0]), self.min[1].min(o.min[1])], max: [self.max[0].max(o.max[0]), self.max[1].max(o.max[1])] }
    }

    pub fn contains(&self, p: [f32; 2]) -> bool {
        (0..2).all(|k| self.min[k] <= p[k] && p[k] <= self.max[k])
    }

    pub fn center(&self) -> [f32; 2] {
        [(self.min[0] + self.max[0]) / 2.0, (self.min[1] + self.max[1]) / 2.0]
    }
}

/// A view placed on a sheet.
#[derive(Debug, Clone)]
pub struct SheetViewport {
    /// The view's name.
    pub title: String,
    /// The view in [`Model::views`], when the viewer can show it (not legends and drafting views).
    pub view: Option<usize>,
    pub rect: SheetRect,
    /// The size is a guess (the view has no active crop region).
    pub estimated: bool,
    /// "1:50".
    pub scale: String,
    pub detail: Option<String>,
    /// Where its title stands on the sheet (metres), when the sheet tells.
    pub label: Option<[f32; 2]>,
    /// Where the origin of the view's own drawing lies on the sheet (metres).
    pub origin: [f32; 2],
    /// What a metre of the view is on the sheet: 0.02 at 1:50.
    pub ratio: f32,
    /// The path of the document's view (plan, section or elevation) it shows, when it is one.
    pub drawing: Option<String>,
    /// The point of that view's drawing that lies at `origin` (metres), when the view tells.
    pub anchor: Option<[f64; 2]>,
    /// The direction of the view's own x on its drawing (unit): `[1, 0]` unless the view is turned
    /// on the sheet, as a plan whose crop is turned a quarter.
    pub turn: [f64; 2],
    /// The legend or drafting view in [`ProjectData::drafts`] it shows, when it is one.
    pub draft: Option<usize>,
    /// Its title as the type of its viewport writes it (its name and scale in one line; empty: the
    /// type shows none), when the file tells.
    pub written: Option<String>,
    /// The typeface its type writes that title in (bold, italic, its family).
    pub face: crate::typeface::Face,
    /// Its crop split in pieces, when the view's is: parts left out and the pieces moved together.
    pub split: Option<CropSplit>,
    /// The outline it shows its view within (sheet metres), when that is no box.
    pub outline: Option<Vec<[f32; 2]>>,
}

/// A crop split in pieces along one of the drawing's axes (0: across, 1: up): per piece the part
/// of the crop it shows (from and to, as fractions of the crop along that axis) and how far it is
/// moved along it (metres of the drawing).
#[derive(Debug, Clone, PartialEq)]
pub struct CropSplit {
    pub axis: u8,
    pub pieces: Vec<[f64; 3]>,
}

/// The kinds of drawing without a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftKind {
    Legend,
    Drafting,
    /// A drawing of a project that is no view of a model: a sheet, a section, a floor or panel
    /// drawing as its file keeps it.
    Drawing,
}

/// A drawing without a model (Revit, beta: a legend or a drafting view): what is drawn in it, in
/// its own plane (metres at full size, x right, y up). On paper it is `scale` times smaller.
#[derive(Debug, Clone)]
pub struct Draft {
    /// The view's element in its file.
    pub id: u64,
    pub name: String,
    pub kind: DraftKind,
    /// 1 : `scale`.
    pub scale: f32,
    pub lines: Vec<DraftLine>,
    pub texts: Vec<DraftText>,
    pub dimensions: Vec<DraftDimension>,
    /// Per line of `lines` its colour (red, green, blue), when its line style or its fill pattern
    /// has one that is not black.
    pub line_colors: Vec<Option<[u8; 3]>>,
    /// The regions filled in one colour, drawn under the lines.
    pub fills: Vec<DraftFill>,
}

/// A region of a drawing filled in one colour (red, green, blue): its outlines, the first its
/// outer one and the others its holes. `element` is the element of the file it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftFill {
    pub element: u64,
    pub loops: Vec<Vec<[f32; 2]>>,
    pub color: [u8; 3],
}

impl Draft {
    /// What it covers: lower left and upper right, `None` when it is empty.
    pub fn extent(&self) -> Option<SheetRect> {
        let lines = self.lines.iter().flat_map(|l| [l.a, l.b]);
        let texts = self.texts.iter().flat_map(|t| [t.at, [t.at[0] + t.width, t.at[1] + t.height]]);
        let dimensions = self.dimensions.iter().flat_map(|d| [d.from, d.to, d.measured[0], d.measured[1]]);
        lines.chain(texts).chain(dimensions).map(|p| SheetRect { min: p, max: p }).reduce(SheetRect::union)
    }
}

/// A line of a drawing: a detail line, or a piece of a curved one. `element` is the element of
/// the file it belongs to, which a click picks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DraftLine {
    pub element: u64,
    pub a: [f32; 2],
    pub b: [f32; 2],
}

/// A text of a drawing: its box from its lower left corner, and the size of its letters.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftText {
    pub element: u64,
    pub at: [f32; 2],
    pub width: f32,
    pub height: f32,
    /// The height of a line of letters (the font size).
    pub size: f32,
    /// Where its lines start in its box: 0 left, 1 middle, 2 right.
    pub align: u8,
    /// How it is turned about the foot of its box where its lines start (radians,
    /// counter-clockwise).
    pub angle: f32,
    pub text: String,
    /// The typeface of its letters: the app's own unless its file names one.
    pub face: crate::typeface::Face,
}

/// A dimension of a drawing: its line from `from` to `to`, and the two points it measures.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftDimension {
    pub element: u64,
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub measured: [[f32; 2]; 2],
    /// How it looks: the style of its type (sizes on paper).
    pub style: std::sync::Arc<crate::document::DimensionStyle>,
}

/// The kind of a saved view.

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ViewKind {
    ThreeD,
    Plan,
    Section,
    Elevation,
    Detail,
}

/// Where a saved view looks from (world, Z up, metres).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ViewCamera {
    pub eye: [f32; 3],
    /// Unit view direction, from the eye into the model.
    pub forward: [f32; 3],
    pub perspective: bool,
    /// Vertical field of view (radians), perspective views.
    pub fov_y: Option<f32>,
}

/// The heights a plan shows: from `low` up to the cut plane `high` (a ceiling plan looks up from
/// its cut plane: `from_below`).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlanRange {
    pub low: f32,
    pub high: f32,
    pub from_below: bool,
}

/// A view saved in the file, as the viewer can show it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedView {
    pub name: String,
    pub kind: ViewKind,
    pub camera: Option<ViewCamera>,
    /// What the view shows: a 3D view's section box or the crop of a section or elevation.
    pub clip: Option<crate::section::SectionBox>,
    pub plan: Option<PlanRange>,
    pub level: Option<String>,
    /// The folders it lies in where its file orders its views in folders, the outer one first.
    pub folder: Vec<String>,
    /// How it draws the model, where its file says (a 3D view's visual style).
    pub style: Option<ViewStyle>,
    /// Whether the sun throws shadows in it, where its file says (a 3D view).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadows: Option<bool>,
    /// Its drawing in the project document, where the file's drawings are read: a floor plan,
    /// section, elevation or detail then opens as that drawing, as its sheets show it.
    pub drawing: Option<String>,
}

/// A way the browser of a file orders its views: its name and, for each view of the file in
/// order, the folders it lies in (outer first), or none where the organization leaves it out.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ViewOrder {
    pub name: String,
    pub folders: Vec<Option<Vec<String>>>,
}

/// How a saved view draws the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ViewStyle {
    Wireframe,
    /// White surfaces that hide what lies behind them, and their edges.
    HiddenLine,
    Shaded,
    /// Shaded, with the edges drawn over it.
    ShadedEdges,
}

/// Under what name what belongs to a 3D view of the file is kept beside that of the document's
/// views (its hidden lines, the elements it leaves out): by its place among [`Model::views`].
pub fn view3d_key(view: usize) -> String {
    format!("view3d/{view}")
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// An id no model has yet: a model changed in place (its points recoloured) is drawn again.
pub fn fresh_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

impl Model {
    /// Compose loaded files in the app. The first file keeps its element ids; the elements of
    /// the others are numbered after the highest id so far that a JSON number holds exactly
    /// ([`crate::structural::MAX_SAFE_ID`]), so adding a file changes no id and the new ids stay
    /// compact. [`Model::element_key`] names every element by its file and its own id.
    ///
    /// Structural parts come along with their documents untouched (source ids stay in the
    /// documents; [`StructuralPart::element_id`] gives the new element id), and the origins of
    /// every source model are kept. When the model or the first anchored model has structural
    /// parts or is an IFCX file, a model whose anchor lies within [`ALIGN_LIMIT`] of the first
    /// anchored model's is
    /// moved by the f64 difference (rounded once to f32), so both draw in one frame; a farther
    /// model stays where it is, with a note in the project information. Models without an anchor
    /// are never moved, and an IFC with another IFC, both without structural parts, combine as they
    /// always have.
    pub fn combine(models: &[std::sync::Arc<Model>]) -> Self {
        Self::combine_moved(models, &[])
    }

    /// As [`Model::combine`], each model moved by its entry in `moves` (metres; none: not moved):
    /// its layers, views, levels and grids move, and its origin's shift takes the move, so world
    /// coordinates stay those of its file.
    pub fn combine_moved(models: &[std::sync::Arc<Model>], moves: &[DVec3]) -> Self {
        Self::combine_placed(models, moves, &[])
    }

    /// As [`Model::combine_moved`], each model also turned about its zero point by its entry in
    /// `turns` (degrees, anticlockwise seen from above; none: not turned), before it is moved:
    /// its layers and grids turn, and where its views look from. A turned model's world
    /// coordinates are no longer those of its file; the clip boxes of its views do not turn.
    pub fn combine_placed(models: &[std::sync::Arc<Model>], moves: &[DVec3], turns: &[f64]) -> Self {
        Self::combine_labelled(models, moves, turns, &[])
    }

    /// As [`Model::combine_placed`], each element also told the discipline and the party of its
    /// model (`labels`: discipline and party per model; none: not told), as `Discipline` and
    /// `Party`, next to `SourceModel`.
    pub fn combine_labelled(models: &[std::sync::Arc<Model>], moves: &[DVec3], turns: &[f64], labels: &[(String, String)]) -> Self {
        Self::compose(models, moves, turns, labels, None)
    }

    /// The editor's sources have already been through Model::new. Relabelling
    /// IDs and rigid placement preserve vertex ownership and layer partitions.
    pub fn combine_edited(models: &[Arc<Model>], moves: &[DVec3], turns: &[f64], labels: &[(String,String)], properties: &mut EditProperties) -> Self {
        properties.0.resize_with(models.len(), FileProperties::default);
        Self::compose(models, moves, turns, labels, Some(properties))
    }

    fn compose(models: &[Arc<Model>], moves: &[DVec3], turns: &[f64], labels: &[(String,String)], mut properties: Option<&mut EditProperties>) -> Self {
        let mut layers = Layers::default();
        let mut props = HashMap::new();
        let mut views = Vec::new();
        let mut project = ProjectData::default();
        let phased: Vec<_> = models.iter().map(|m| (m.file_name(), &m.project.phases[..], !m.project.phasing.views.is_empty())).collect();
        let (phases, places) = crate::phasing::merged(&phased);
        project.phases = phases;
        let mut origins = Vec::new();
        let mut parts = Vec::new();
        let mut next_id = 1u64;
        let (mut keys, mut ids) = (HashMap::new(), HashMap::new());
        // display alignment: to the first model that knows its anchor (and whether it has
        // structural parts, or is an IFCX file, whose coordinates are those of the world)
        let world = |m: &Model| !m.structural.is_empty() || m.format == "IFCX";
        let reference = models.iter().find_map(|m| Some((m.origins.iter().find_map(|o| o.anchor)?, world(m))));
        for (m, model) in models.iter().enumerate() {
            let source = model.file_name();
            let mut sources: Vec<u64> = model.props.keys().copied()
                .chain(model.layers.iter().flat_map(|layer| layer.elements.iter().chain(&layer.line_elements).map(|e| e.0)))
                .chain(model.structural_index.element_ids()).collect();
            sources.sort_unstable();
            sources.dedup();
            keys.reserve(sources.len());
            ids.reserve(sources.len());
            // the first model keeps its own ids, the others follow after the highest JSON-safe id
            // so far, so no id changes when another model is added and the new ids stay compact
            let remap: FastHashMap<u64, u64> = sources.into_iter().map(|id| {
                let mapped = if m == 0 { id } else {
                    // (an element that came back from the project's own file goes by the number
                    // that file's views and joins name it by, one just taken over by its own there)
                    let path = model.project.authored_paths.get(&id);
                    let own = path.filter(|path| models[0].project.authored_paths.get(&id) == Some(*path)).map(|_| id);
                    own.filter(|_| m == 1).or_else(|| model.project.source_ids.get(&id).copied())
                        .filter(|k| m == 1 && !keys.contains_key(k) && *k <= crate::structural::MAX_SAFE_ID)
                        .unwrap_or(next_id)
                };
                if mapped <= crate::structural::MAX_SAFE_ID {
                    next_id = next_id.max(mapped + 1);
                }
                let key = ElementKey { model: m as u32, source: id };
                keys.insert(mapped, key);
                ids.insert(key, mapped);
                (id, mapped)
            }).collect();
            // the shift that aligns this model, and the translation that takes it there
            let anchor = model.origins.iter().find_map(|o| o.anchor);
            // only where an analysis model or an IFCX file takes part: other meshes combine as
            // they always have
            let aligns = world(model) || reference.is_some_and(|(_, world)| world);
            let (shift, far) = match (anchor, reference) {
                (Some(_), Some(_)) if !aligns => (None, None),
                (Some(a), Some((r, _))) if (a - r).length() < ALIGN_LIMIT => (Some(a - r), None),
                (Some(a), Some((r, _))) => (None, Some((a - r).length())),
                _ => (None, None),
            };
            let current = model.origins.first().map_or(DVec3::ZERO, |o| o.shift);
            let by = moves.get(m).copied().unwrap_or(DVec3::ZERO);
            let moved = Some(shift.unwrap_or(current) + by - current).filter(|t| *t != DVec3::ZERO);
            // the turn about the model's zero point, where the scene draws it
            let turn = turns.get(m).copied().filter(|degrees| *degrees != 0.0).map(|degrees| (degrees.to_radians().sin_cos(), current));
            let first_origin = origins.len() as u32;
            origins.extend(model.origins.iter().map(|o| Origin { anchor: o.anchor, shift: shift.unwrap_or(o.shift) + by }));
            if model.origins.is_empty() {
                origins.push(Origin::default());
            }
            if let Some(d) = far {
                project.info.push((format!("{source} / Not aligned"), format!(
                    "its origin is {d:.0} m from the first model's, more than {:.0} km: drawn in its own coordinates",
                    ALIGN_LIMIT / 1000.0
                )));
            }
            project.facts_of.push(model.project.facts.clone().filter(|_| matches!(model.format.as_str(), "IFC" | "IFCX")));
            // the reinforcing bars and what a plan draws by a symbol: with the layers they are of
            let first_layer = layers.len();
            project.bars.extend(model.project.bars.iter().map(|&(l, first, count)| (first_layer + l, first, count)));
            project.symbolised.extend(model.project.symbolised.iter().map(|&(l, first, count)| (first_layer + l, first, count)));
            let mut placed = properties.as_deref_mut().map(|cache| &mut cache.0[m].placed);
            if let Some(cache) = &mut placed { cache.set(&source, moved, turn, model.layers.len()); }
            // the layers were made ready with their own file: what is copied is as ready
            let build = |raw: &SharedLayer| {
                let mut layer = raw.data.as_ref().clone();
                layer.name = format!("{source} / {}", layer.name);
                for element in layer.elements.iter_mut().chain(&mut layer.line_elements) { element.0 = remap[&element.0]; }
                if let Some(((sin, cos), pivot)) = turn {
                    turn_about(&mut layer.positions, &mut layer.normals, sin, cos, pivot);
                    if let Some(splats) = &mut layer.splats {
                        Arc::make_mut(splats).turn_z(sin as f32, cos as f32);
                    }
                }
                if let Some(t) = moved {
                    translate(&mut layer.positions, t);
                }
                let layer = SharedLayer::from(layer);
                layer.bounds();
                layer
            };
            let asked: Vec<_> = model.layers.0.iter().enumerate().map(|(i, raw)| (raw, placed.as_ref().and_then(|cache| cache.kept(i, raw, &remap)))).collect();
            let shown = parallel::each(asked, |(raw, kept)| if kept.is_some() { 0 } else { raw.data.length() }, LAYERS_AT_ONCE, |(raw, kept)| kept.unwrap_or_else(|| build(raw)));
            if let Some(cache) = placed { cache.keep(&model.layers.0, &shown); }
            layers.0.extend(shown);
            for (id, wall) in &model.project.walls {
                if let Some(mapped) = remap.get(id) {
                    let mut wall = wall.clone();
                    if let Some(((sin,cos), pivot)) = turn {
                        let rotation = glam::DVec2::new(cos,sin);
                        let pivot = pivot.truncate();
                        wall.start = pivot + rotation.rotate(wall.start-pivot);
                        wall.end = pivot + rotation.rotate(wall.end-pivot);
                    }
                    if let Some(by) = moved {
                        wall.start += by.truncate();
                        wall.end += by.truncate();
                        wall.base += by.z;
                    }
                    project.walls.insert(*mapped,wall);
                }
            }
            project.phased.extend(model.project.phased.iter().filter_map(|(id, said)| Some((*remap.get(id)?, said.clone()))));
            for (id, path) in &model.project.authored_paths {
                if let Some(mapped) = remap.get(id) {
                    project.authored_paths.insert(*mapped, path.clone());
                }
            }
            if let Some(cache) = properties.as_deref_mut() {
                let file = &mut cache.0[m];
                file.update(model, &source, labels.get(m));
                props.extend(file.entries.iter().map(|(id, said)| (remap[id], said.text.clone())));
            } else {
                let said: Vec<(&u64, &String)> = model.props.iter().collect();
                props.reserve(said.len());
                for part in parallel::stretches(&said, 2000, |part| part.iter().map(|(id, value)| (remap[*id], with_source(value, &source, labels.get(m)))).collect::<Vec<_>>()) {
                    props.extend(part);
                }
            }
            parts.extend(model.structural.iter().map(|part| part.renumbered(first_origin + part.model, |id| remap[&id])));
            let (first_view, first_draft) = (views.len(), project.drafts.len());
            project.sheets.extend(model.project.sheets.iter().cloned().map(|mut sheet| {
                for v in &mut sheet.viewports {
                    v.view = v.view.map(|i| i + first_view);
                    v.draft = v.draft.map(|i| i + first_draft);
                }
                sheet.number = format!("{source} / {}", sheet.number);
                sheet.title = Sheet::title_of(&sheet.number, &sheet.name);
                sheet
            }));
            // the phases its elements have in its views, and what else its views say of them
            if let Some(places) = &places[m] {
                project.phasing.join(&model.project.phasing, places, |id| remap.get(&id).copied());
            }
            if m > 0 {
                let own = &model.project;
                project.switched_off.extend(own.switched_off.iter().map(|(view, off)| (view.clone(), off.iter().filter_map(|id| remap.get(id).copied()).collect())));
                project.looks.extend(own.looks.iter().map(|(view, looks)| (view.clone(), Arc::new(looks.iter().filter_map(|(id, look)| Some((*remap.get(id)?, look.clone()))).collect()))));
                project.joins.extend(own.joins.iter().filter_map(|(a, b)| Some((*remap.get(a)?, *remap.get(b)?))).map(|(a, b)| (a.min(b), a.max(b))));
            } else {
                (project.switched_off, project.looks, project.joins) = (model.project.switched_off.clone(), model.project.looks.clone(), model.project.joins.clone());
            }
            let t = moved.map_or(glam::Vec3::ZERO, |t| t.as_vec3());
            views.extend(model.views.iter().cloned().map(|mut view| {
                view.name = format!("{source} / {}", view.name);
                if let Some(c) = &mut view.camera {
                    if let Some(((sin, cos), pivot)) = turn {
                        turn_about(&mut c.eye, &mut [], sin, cos, pivot);
                    }
                    c.eye = (glam::Vec3::from_array(c.eye) + t).to_array();
                }
                if let Some(c) = &mut view.clip {
                    // the box frame turns about its pivot: moving pivot and limits moves the box
                    c.pivot += t;
                    c.min += t;
                    c.max += t;
                }
                view
            }));
            project.info.extend(model.project.info.iter().map(|(key, value)| (format!("{source} / {key}"), value.clone())));
            project.levels.extend(model.project.levels.iter().map(|(name, z)| (name.clone(), z + t.z)));
            project.grids.extend(model.project.grids.iter().cloned().map(|mut g| {
                if let Some(((sin, cos), pivot)) = turn {
                    turn_about(&mut g.a, &mut [], sin, cos, pivot);
                    turn_about(&mut g.b, &mut [], sin, cos, pivot);
                }
                g.a = (glam::Vec3::from_array(g.a) + t).to_array();
                g.b = (glam::Vec3::from_array(g.b) + t).to_array();
                g
            }));
            project.modelled_grids.extend(model.project.modelled_grids.iter().cloned());
            project.undrawn.extend(model.project.undrawn.iter().cloned());
            project.rooms.extend(model.project.rooms.iter().cloned());
            project.types.extend(model.project.types.iter().cloned());
            project.components.extend(model.project.components.iter().cloned());
            project.spatial_containment.extend(model.project.spatial_containment.clone());
            for (path, mut branch) in model.project.level_branches.clone() {
                branch.elevation += t.z;
                project.level_branches.insert(path, branch);
            }
            project.drawings.extend(model.project.drawings.iter().cloned());
            project.drafts.extend(model.project.drafts.iter().cloned());
            if turn.is_none() {
                project.dots.extend(model.project.dots.iter().cloned().map(|mut dot| {
                    dot.at = (glam::Vec3::from_array(dot.at) + t).to_array();
                    dot.layer = format!("{source} / {}", dot.layer);
                    dot
                }));
            }
        }
        // An imported model and its adopted elements are still one drawing set.
        if models.len() == 2 && !models[1].project.source_ids.is_empty() {
            let first = &models[0].project;
            project.sheets = first.sheets.clone();
            project.level_paths = first.level_paths.clone();
            project.view_orders = first.view_orders.clone();
            project.view_order = first.view_order;
            project.schedules = first.schedules.clone();
            project.phasing = first.phasing.clone();
            project.switched_off = first.switched_off.clone();
            project.looks = first.looks.clone();
            project.drawn = first.drawn.clone();
            project.drawn_pairs = first.drawn_pairs.clone();
            project.joins = first.joins.clone();
            project.earth = first.earth.clone();
            views = models[0].views.clone();
        } else if let Some((first, others)) = models.split_first() {
            // What only the first says of its elements, which keep their ids, and of its drawings
            // stays said beside models that say nothing of the kind.
            if !others.is_empty() {
                let first = &first.project;
                if others.iter().all(|m| m.project.schedules.is_none()) {
                    project.schedules = first.schedules.clone();
                }
                // (the parts of a drawing go by the numbers of their own file)
                if others.iter().all(|m| m.project.drafts.is_empty()) {
                    project.drawn = first.drawn.clone();
                    project.drawn_pairs = first.drawn_pairs.clone();
                }
                project.earth = first.earth.clone();
                if others.iter().all(|m| m.views.is_empty()) {
                    project.view_orders = first.view_orders.clone();
                    project.view_order = first.view_order;
                }
            }
        }
        project.levels.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        project.levels.dedup();
        let path = format!("{} models", models.len()).into();
        let mut combined = Self::prepared(path, "Multiple models".into(), layers, props);
        combined.keys = keys;
        combined.ids = ids;
        combined.views = views;
        combined.project = project;
        combined.origins = origins;
        combined.set_structural(parts);
        combined.file_size = models.iter().map(|m| m.file_size.get()).sum::<u64>().into();
        combined.load_time = models.iter().map(|m| m.load_time).sum();
        combined
    }

    /// Builds a model from layers: drops empty layers and computes the bounds.
    pub fn new(path: PathBuf, format: impl Into<String>, mut layers: Vec<Layer>) -> Self {
        let mut props = HashMap::with_capacity(layers.iter().map(|l| l.props.len()).sum());
        for layer in &mut layers {
            props.extend(std::mem::take(&mut layer.props));
        }
        let layers = parallel::each(layers, Layer::length, LAYERS_AT_ONCE, |layer| Self::ready(layer, &mut HashMap::new()));
        Self::of_ready(path, format, layers, props)
    }

    /// `layer` as a scene takes it, its elements' properties added to `props`: none when it has
    /// nothing to show.
    pub fn ready(mut layer: Layer, props: &mut HashMap<u64, String>) -> Ready {
        props.extend(std::mem::take(&mut layer.props));
        if layer.positions.is_empty() || !(layer.points || !layer.indices.is_empty() || !layer.lines.is_empty()) {
            return Ready::default();
        }
        unshare_element_vertices(&mut layer);
        let parts = if layer.points { split_points(layer, MAX_PART_POINTS) } else { split_layer(layer, MAX_PART_VERTICES, MAX_PART_TRIANGLES) };
        Ready(parts.into_iter().map(|mut layer| {
            layer.let_go_of_spare_room();
            let layer = SharedLayer::from(layer);
            layer.bounds();
            layer
        }).collect())
    }

    /// A model of layers made ready before (see [`Model::ready`]), with the properties of their
    /// elements.
    pub fn of_ready(path: PathBuf, format: impl Into<String>, layers: Vec<Ready>, props: HashMap<u64, String>) -> Self {
        Self::prepared(path, format.into(), Layers(layers.into_iter().flat_map(|l| l.0).collect()), props)
    }

    fn prepared(path: PathBuf, format: String, layers: Layers, props: HashMap<u64, String>) -> Self {
        let mut bounds = Bounds::empty();
        for layer in &layers.0 {
            let b = layer.bounds();
            if b.is_valid() {
                bounds.extend(b.min);
                bounds.extend(b.max);
            }
        }
        let file_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            path,
            format: format.into(),
            file_size: file_size.into(),
            load_time: Duration::ZERO,
            layers,
            bounds,
            source_y_up: false,
            props,
            keys: HashMap::new(),
            ids: HashMap::new(),
            views: Vec::new(),
            project: ProjectData::default(),
            structural: Vec::new(),
            structural_index: StructuralIndex::default(),
            structural_display: None,
            origins: vec![Origin::default()],
        }
    }

    /// Installs structural parts: indexes their objects by element id (compact ids after the
    /// model's own, see [`StructuralIndex::build`]) and adds their units (nodes, members with the
    /// bulge of their arcs, surfaces) to the bounds. A model of only places-less objects
    /// (sections, materials, load cases) gets a small box around the origin, so the camera, grid
    /// and section box have something to frame. `origins` must cover the `model` of every part.
    pub fn set_structural(&mut self, parts: Vec<StructuralPart>) {
        if parts.is_empty() {
            self.structural = Vec::new();
            self.structural_index = StructuralIndex::default();
            self.structural_display = None;
            return;
        }
        // compact structural ids start after every element id the model has
        let first_free = self
            .layers
            .iter()
            .flat_map(|l| l.elements.iter().map(|e| e.0))
            .chain(self.props.keys().copied())
            .filter(|&id| id <= crate::structural::MAX_SAFE_ID)
            .max()
            .map_or(1, |id| id + 1);
        let (parts, index) = StructuralIndex::build(parts, first_free);
        self.structural = parts;
        self.structural_index = index;
        self.structural_display = Some(Arc::new(StructuralDisplay::build(&self.structural, &self.origins)));
        for (_, b) in self.structural_index.unit_bounds(&self.structural, &self.origins) {
            self.bounds.extend(b.min);
            self.bounds.extend(b.max);
        }
        if !self.bounds.is_valid() {
            self.bounds = Bounds { min: [-1.0; 3], max: [1.0; 3] };
        }
    }

    /// The structural object with element id `id`.
    pub fn structural_item(&self, id: u64) -> Option<StructuralItem<'_>> {
        self.structural_index.get(&self.structural, id)
    }

    /// The bounds of an element at rest (model space): a structural object's point, segment or
    /// target box, else the box of its triangles.
    pub fn element_bounds(&self, id: u64) -> Option<Bounds> {
        if let Some(item) = self.structural_item(id) {
            return item.bounds(&self.origins);
        }
        let mut b = Bounds::empty();
        for (l, first, count) in self.element_ranges(id) {
            let layer = &self.layers[l];
            for &i in layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]) {
                if let Some(p) = layer.positions.get(3 * i as usize..3 * i as usize + 3) {
                    b.extend([p[0], p[1], p[2]]);
                }
            }
        }
        b.is_valid().then_some(b)
    }

    /// An element as a frame in the plane of its wall, from its triangles: its own width, height,
    /// depth and turn, where [`Model::element_bounds`] follows the model's axes. `wall` is the
    /// direction its wall runs in, when the file says so.
    pub fn frame_candidate(&self, id: u64, wall: Option<[f64; 2]>) -> Option<super::frame_candidate::FrameCandidate> {
        let mut corners = Vec::new();
        for (l, first, count) in self.element_ranges(id) {
            let layer = &self.layers[l];
            for &i in layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]) {
                if let Some(p) = layer.positions.get(3 * i as usize..3 * i as usize + 3) {
                    corners.push([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
                }
            }
        }
        super::frame_candidate::frame_of(&corners, wall)
    }

    pub fn file_name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn vertex_count(&self) -> usize {
        self.layers.iter().map(Layer::vertex_count).sum()
    }

    pub fn triangle_count(&self) -> usize {
        self.layers.iter().map(Layer::triangle_count).sum()
    }

    /// What a copy of its geometry and of what its elements say takes, in bytes.
    pub fn bytes(&self) -> u64 {
        let layers = self.layers.iter().map(|l| {
            let floats = l.positions.len() + l.normals.len() + l.indices.len() + l.lines.len() + l.colors.as_ref().map_or(0, Vec::len);
            4 * floats + std::mem::size_of_val(&l.elements[..]) + std::mem::size_of_val(&l.line_elements[..])
        }).sum::<usize>();
        (layers + self.props.values().map(String::len).sum::<usize>()) as u64
    }

    /// The points of the point cloud layers.
    pub fn point_count(&self) -> usize {
        self.layers.iter().map(Layer::point_count).sum()
    }

    /// The elements whose property `key` is `value`, both ignoring case, in layer order and each
    /// once. `category` falls back to the element's first layer name, as the remote
    /// `find_elements` does.
    pub fn elements_with(&self, key: &str, value: &str) -> Vec<u64> {
        let (key, value) = (key.to_lowercase(), value.to_lowercase());
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for layer in &self.layers {
            for &(id, ..) in &layer.elements {
                if !seen.insert(id) {
                    continue;
                }
                let found = self.element_props(id).into_iter().find(|(k, _)| k.to_lowercase() == key).map(|(_, v)| v.to_lowercase());
                let found = found.or_else(|| (key == "category").then(|| layer.name.to_lowercase()));
                if found.as_deref() == Some(value.as_str()) {
                    out.push(id);
                }
            }
        }
        out
    }

    /// Whether it is made of several models.
    pub fn is_combined(&self) -> bool {
        !self.keys.is_empty() || self.format == "Multiple models"
    }

    /// The key of element `id`: its model and its id in that model's file.
    pub fn element_key(&self, id: u64) -> ElementKey {
        self.keys.get(&id).copied().unwrap_or(ElementKey { model: 0, source: id })
    }

    /// The element with `key`, as this model numbers it.
    pub fn element_with_key(&self, key: ElementKey) -> Option<u64> {
        if self.keys.is_empty() {
            return (key.model == 0).then_some(key.source);
        }
        self.ids.get(&key).copied()
    }

    /// This model without the elements `gone`: their triangles, properties and walls left out, and
    /// a layer left empty by them too; the rest as it was. It is a model of its own (a new id).
    pub fn without_elements(&self, gone: &std::collections::HashSet<u64>) -> Self {
        let layers = Layers(self.layers.0.iter().map(|shared| {
                let layer = &shared.data;
                if !layer.elements.iter().chain(&layer.line_elements).any(|e| gone.contains(&e.0)) {
                    return shared.clone();
                }
                let mut layer = layer.as_ref().clone();
                if layer.elements.iter().any(|e| gone.contains(&e.0)) {
                    let mut indices = Vec::with_capacity(layer.indices.len());
                    let mut elements = Vec::with_capacity(layer.elements.len());
                    // the triangles of no element stay where they are among the others
                    let mut at = 0usize;
                    for &(id, first, count) in &layer.elements {
                        let (first, end) = (first as usize, (first + count) as usize);
                        indices.extend_from_slice(&layer.indices[at.min(first)..first]);
                        if !gone.contains(&id) {
                            elements.push((id, indices.len() as u32, count));
                            indices.extend_from_slice(&layer.indices[first..end]);
                        }
                        at = at.max(end);
                    }
                    indices.extend_from_slice(&layer.indices[at.min(layer.indices.len())..]);
                    layer.indices = indices;
                    layer.elements = elements;
                }
                if layer.line_elements.iter().any(|e| gone.contains(&e.0)) {
                    // the curves of the elements gone; segments of no element stay
                    let mut lines = Vec::with_capacity(layer.lines.len());
                    let mut elements = Vec::with_capacity(layer.line_elements.len());
                    let mut at = 0usize;
                    for &(id, first, count) in &layer.line_elements {
                        let (first, end) = ((first as usize).min(layer.lines.len()), ((first + count) as usize).min(layer.lines.len()));
                        lines.extend_from_slice(&layer.lines[at.min(first)..first]);
                        if !gone.contains(&id) {
                            elements.push((id, lines.len() as u32, (end - first) as u32));
                            lines.extend_from_slice(&layer.lines[first..end]);
                        }
                        at = at.max(end);
                    }
                    lines.extend_from_slice(&layer.lines[at.min(layer.lines.len())..]);
                    layer.lines = lines;
                    layer.line_elements = elements;
                }
                layer.into()
            })
            .filter(|l| l.data.points || !l.data.indices.is_empty() || !l.data.lines.is_empty())
            .collect());
        let mut project = self.project.clone();
        project.walls.retain(|id, _| !gone.contains(id));
        let mut model = Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            path: self.path.clone(),
            format: self.format.clone(),
            file_size: self.file_size.clone(),
            load_time: self.load_time,
            layers,
            bounds: self.bounds,
            source_y_up: self.source_y_up,
            props: self.props.iter().filter(|(id, _)| !gone.contains(id)).map(|(id, p)| (*id, p.clone())).collect(),
            keys: self.keys.clone(),
            ids: self.ids.clone(),
            views: self.views.clone(),
            project,
            structural: Vec::new(),
            structural_index: StructuralIndex::default(),
            structural_display: None,
            origins: self.origins.clone(),
        };
        model.set_structural(self.structural.clone());
        model
    }

    /// Where an element is drawn: (layer, first index, index count) per range.
    pub fn element_ranges(&self, id: u64) -> Vec<(usize, u32, u32)> {
        let mut out = Vec::new();
        for (i, layer) in self.layers.iter().enumerate() {
            out.extend(layer.elements.iter().filter(|e| e.0 == id).map(|e| (i, e.1, e.2)));
        }
        out
    }

    /// The properties of an element as (key, value) pairs in file order.
    /// Structural objects keep no stored properties: theirs are built from the document.
    pub fn element_props(&self, id: u64) -> Vec<(String, String)> {
        let Some(json) = self.props.get(&id) else {
            return self.structural_item(id).map(|item| item.props()).unwrap_or_default();
        };
        match serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(json) {
            Ok(map) => map
                .into_iter()
                .map(|(k, v)| (k, value_text(&v)))
                .collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// The properties of an element with the model it comes from added, as `SourceModel`: in a
/// federation, what tells who modelled it, kept when the whole is saved as one file. One that
/// already names a source keeps it. The discipline and the party of the model, when it has them,
/// go with it.
fn with_source(json: &str, source: &str, label: Option<&(String, String)>) -> String {
    let wanted = [("SourceModel", Some(source)), ("Discipline", label.map(|l| l.0.as_str()).filter(|v| !v.trim().is_empty())), ("Party", label.map(|l| l.1.as_str()).filter(|v| !v.trim().is_empty()))];
    // nearly every element has none of these yet: they are written after what it has, without
    // reading the whole of it (a scene is built again with every model that is added, and
    // reading the properties of every element each time is what took longest)
    let body = json.trim_end();
    if body.starts_with('{') && body.ends_with('}') && !wanted.iter().any(|(key, value)| value.is_some() && json.contains(&format!("\"{key}\""))) {
        let mut out = String::with_capacity(body.len() + source.len() + 64);
        out.push_str(&body[..body.len() - 1]);
        let mut empty = out[1..].trim().is_empty();
        for (key, value) in wanted {
            let Some(value) = value else { continue };
            if !empty {
                out.push(',');
            }
            empty = false;
            out.push_str(&serde_json::Value::from(key).to_string());
            out.push(':');
            out.push_str(&serde_json::Value::from(value).to_string());
        }
        out.push('}');
        return out;
    }
    with_source_read(json, source, label)
}

/// As [`with_source`], reading the properties: for an element that names one of them already.
fn with_source_read(json: &str, source: &str, label: Option<&(String, String)>) -> String {
    let Ok(mut map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(json) else { return json.to_string() };
    map.entry("SourceModel").or_insert_with(|| source.into());
    for (key, value) in [("Discipline", label.map(|l| l.0.as_str())), ("Party", label.map(|l| l.1.as_str()))] {
        if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
            map.entry(key).or_insert_with(|| value.into());
        }
    }
    serde_json::Value::Object(map).to_string()
}

/// Turns points about the vertical through `pivot`, and their normals along.
fn turn_about(positions: &mut [f32], normals: &mut [f32], sin: f64, cos: f64, pivot: DVec3) {
    for p in positions.chunks_exact_mut(3) {
        let (x, y) = (f64::from(p[0]) - pivot.x, f64::from(p[1]) - pivot.y);
        p[0] = (pivot.x + x * cos - y * sin) as f32;
        p[1] = (pivot.y + x * sin + y * cos) as f32;
    }
    for n in normals.chunks_exact_mut(3) {
        let (x, y) = (f64::from(n[0]), f64::from(n[1]));
        n[0] = (x * cos - y * sin) as f32;
        n[1] = (x * sin + y * cos) as f32;
    }
}

/// Moves xyz triples by `t`, each coordinate rounded once from f64.
fn translate(positions: &mut [f32], t: DVec3) {
    for p in positions.chunks_exact_mut(3) {
        for k in 0..3 {
            p[k] = (p[k] as f64 + t[k]) as f32;
        }
    }
}

/// GPU buffer limits (wgpu default `max_buffer_size` is 256 MiB): at 32 bytes per vertex and up
/// to 6 line indices per triangle, parts stay below that.
pub const MAX_PART_VERTICES: usize = 8_000_000;
pub const MAX_PART_TRIANGLES: usize = 10_000_000;
/// Points per GPU buffer: 16 bytes each (position and colour).
pub const MAX_PART_POINTS: usize = 12_000_000;

/// Splits a point cloud layer into parts of at most `max` points, named as [`split_layer`] does.
pub fn split_points(mut layer: Layer, max: usize) -> Vec<Layer> {
    let n = layer.vertex_count();
    // a splat scene stays whole: its loader keeps it within the limit
    if n <= max || layer.splats.is_some() {
        return vec![layer];
    }
    let count = n.div_ceil(max);
    let mut parts = Vec::with_capacity(count);
    // from the back, so the source shrinks as the parts grow
    for k in (0..count).rev() {
        let mut part = empty_like(&layer);
        part.points = true;
        part.name = format!("{} (part {}/{count})", layer.name, k + 1);
        part.positions = layer.positions.split_off(3 * k * max);
        part.colors = layer.colors.as_mut().map(|c| c.split_off((k * max).min(c.len())));
        parts.push(part);
    }
    parts.reverse();
    parts
}

/// The name of the layer that `name` is a part of: without the " (part n/m)" of a split layer.
pub fn unsplit_layer(name: &str) -> &str {
    match name.rfind(" (part ") {
        Some(i) if name.ends_with(')') => &name[..i],
        _ => name,
    }
}

/// Splits a layer that is too big for one GPU buffer into parts named "Name (part n)".
pub fn split_layer(layer: Layer, max_vertices: usize, max_triangles: usize) -> Vec<Layer> {
    if layer.vertex_count() <= max_vertices && layer.triangle_count() <= max_triangles {
        return vec![layer];
    }
    let mut parts = Vec::new();
    let mut remap: Vec<u32> = vec![u32::MAX; layer.vertex_count()];
    let mut part = empty_like(&layer);
    let mut used: Vec<u32> = Vec::new();
    // per source triangle: (part, first index in the part), for the element ranges
    let mut placed: Vec<Option<(usize, u32)>> = vec![None; layer.triangle_count()];
    for (t, tri) in layer.indices.chunks_exact(3).enumerate() {
        if tri.iter().any(|&i| i as usize >= remap.len()) {
            continue;
        }
        if part.vertex_count() + 3 > max_vertices || part.triangle_count() + 1 > max_triangles {
            for &u in &used {
                remap[u as usize] = u32::MAX;
            }
            used.clear();
            parts.push(std::mem::replace(&mut part, empty_like(&layer)));
        }
        placed[t] = Some((parts.len(), part.indices.len() as u32));
        for &i in tri {
            if remap[i as usize] == u32::MAX {
                remap[i as usize] = part.vertex_count() as u32;
                used.push(i);
                let s = 3 * i as usize;
                part.positions.extend_from_slice(&layer.positions[s..s + 3]);
                part.normals.extend_from_slice(layer.normals.get(s..s + 3).unwrap_or(&[0.0; 3]));
                if let (Some(dst), Some(src)) = (part.colors.as_mut(), layer.colors.as_ref()) {
                    dst.push(src.get(i as usize).copied().unwrap_or([255; 4]));
                }
            }
            part.indices.push(remap[i as usize]);
        }
    }
    if !part.indices.is_empty() {
        parts.push(part);
    }
    // where a stretch of the indices came to lie: its part, and its first index and count there
    let mapped = |first: u32, count: u32, place: &mut dyn FnMut(usize, u32, u32)| {
        let mut run: Option<(usize, u32, u32)> = None;
        for t in (first / 3)..(first + count) / 3 {
            let Some((p, at)) = placed.get(t as usize).copied().flatten() else { continue };
            match &mut run {
                Some((rp, rf, rc)) if *rp == p && *rf + *rc == at => *rc += 3,
                _ => {
                    if let Some((rp, rf, rc)) = run.take() {
                        place(rp, rf, rc);
                    }
                    run = Some((p, at, 3));
                }
            }
        }
        if let Some((rp, rf, rc)) = run {
            place(rp, rf, rc);
        }
    };
    for &(id, first, count) in &layer.elements {
        mapped(first, count, &mut |part, first, count| parts[part].elements.push((id, first, count)));
    }
    for &(first, count) in &layer.inside {
        mapped(first, count, &mut |part, first, count| parts[part].inside.push((first, count)));
    }
    let n = parts.len();
    for (k, p) in parts.iter_mut().enumerate() {
        p.name = format!("{} (part {}/{n})", layer.name, k + 1);
    }
    parts
}

fn empty_like(layer: &Layer) -> Layer {
    Layer {
        name: layer.name.clone(),
        color: layer.color,
        positions: Vec::new(),
        normals: Vec::new(),
        colors: layer.colors.as_ref().map(|_| Vec::new()),
        hidden: layer.hidden,
        ..Layer::default()
    }
}

/// Gives every element of a layer its own vertices: a vertex used by the triangles of two
/// elements (or of an element and of no element) is copied, so the exploded view can move an
/// element without dragging its neighbours along.
pub fn unshare_element_vertices(layer: &mut Layer) {
    if layer.elements.is_empty() {
        return;
    }
    // the owner of every triangle: 1 + the element's number in the layer, 0 outside elements
    let mut number: FastHashMap<u64, u32> = FastHashMap::default();
    let mut owner_of_triangle = vec![0u32; layer.triangle_count()];
    for &(id, first, count) in &layer.elements {
        let next = number.len() as u32 + 1;
        let owner = *number.entry(id).or_insert(next);
        let end = (((first + count) / 3) as usize).min(owner_of_triangle.len());
        if let Some(tris) = owner_of_triangle.get_mut(first as usize / 3..end) {
            tris.fill(owner);
        }
    }
    let n = layer.vertex_count();
    let mut owner_of_vertex = vec![u32::MAX; n];
    let mut copies: FastHashMap<(u32, u32), u32> = FastHashMap::default();
    let Layer { positions, normals, colors, indices, .. } = layer;
    for (k, index) in indices.iter_mut().enumerate() {
        let (v, Some(&owner)) = (*index as usize, owner_of_triangle.get(k / 3)) else { break };
        if v >= n || owner_of_vertex[v] == owner {
            continue;
        }
        if owner_of_vertex[v] == u32::MAX {
            owner_of_vertex[v] = owner;
            continue;
        }
        *index = *copies.entry((*index, owner)).or_insert_with(|| {
            let copy = (positions.len() / 3) as u32;
            if normals.len() == positions.len() {
                normals.extend_from_within(3 * v..3 * v + 3);
            }
            if let Some(c) = colors.as_mut().filter(|c| c.len() == copy as usize) {
                c.push(c[v]);
            }
            positions.extend_from_within(3 * v..3 * v + 3);
            copy
        });
    }
}

/// Converts Y-up coordinates (x, y, z) to Z-up (x, -z, y), in place, for xyz triples.
pub fn y_up_to_z_up(values: &mut [f32]) {
    for v in values.chunks_exact_mut(3) {
        let (y, z) = (v[1], v[2]);
        v[1] = -z;
        v[2] = y;
    }
}

/// Splits an indexed triangle mesh into unshared vertices with flat face normals.
pub fn flat_shaded(positions: &[f32], indices: &[u32]) -> (Vec<f32>, Vec<f32>, Vec<u32>) {
    let mut out_p = Vec::with_capacity(indices.len() * 3);
    let mut out_n = Vec::with_capacity(indices.len() * 3);
    let vertex_count = (positions.len() / 3) as u32;
    for tri in indices.chunks_exact(3) {
        if tri.iter().any(|&i| i >= vertex_count) {
            continue;
        }
        let p = [tri[0], tri[1], tri[2]].map(|i| {
            let i = i as usize * 3;
            glam::Vec3::new(positions[i], positions[i + 1], positions[i + 2])
        });
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        for v in p {
            out_p.extend_from_slice(&[v.x, v.y, v.z]);
            out_n.extend_from_slice(&[n.x, n.y, n.z]);
        }
    }
    let count = (out_p.len() / 3) as u32;
    (out_p, out_n, (0..count).collect())
}

/// Smooth vertex normals (area weighted) for an indexed mesh.
pub fn smooth_normals(positions: &[f32], indices: &[u32]) -> Vec<f32> {
    let n = positions.len() / 3;
    let mut normals = vec![glam::Vec3::ZERO; n];
    let at = |i: u32| {
        let i = i as usize * 3;
        glam::Vec3::new(positions[i], positions[i + 1], positions[i + 2])
    };
    for tri in indices.chunks_exact(3) {
        if tri.iter().any(|&i| i as usize >= n) {
            continue;
        }
        let face = (at(tri[1]) - at(tri[0])).cross(at(tri[2]) - at(tri[0]));
        for &i in tri {
            normals[i as usize] += face;
        }
    }
    normals.iter().flat_map(|v| v.normalize_or(glam::Vec3::Z).to_array()).collect()
}

/// A property's value as text: a text as it is, another value as JSON writes it.
pub fn value_text(value: &serde_json::Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// The value of a text property, found in an element's properties as they are kept (one JSON
/// object, see [`Model::props`]) without reading the others; its escapes are read. None for a
/// number, a yes or no and what is not there: [`prop_value`] gives those too.
pub fn prop_text<'a>(props: &'a str, key: &str) -> Option<Cow<'a, str>> {
    let quoted = serde_json::Value::from(key).to_string();
    if let Some(at) = props.find(&format!("{quoted}:\"")) {
        let text = &props[at + quoted.len() + 1..];
        let bytes = text.as_bytes();
        let mut end = 1;
        while *bytes.get(end)? != b'"' {
            end += if bytes[end] == b'\\' { 2 } else { 1 };
        }
        let raw = &text[1..end];
        return Some(if raw.contains('\\') { serde_json::from_str(&text[..=end]).map_or(Cow::Borrowed(raw), Cow::Owned) } else { Cow::Borrowed(raw) });
    }
    match stored_value(props, &quoted, key)? {
        serde_json::Value::String(text) => Some(Cow::Owned(text)),
        _ => None,
    }
}

/// The value of a property as text, whatever it is, as [`prop_text`] finds it.
pub fn prop_value<'a>(props: &'a str, key: &str) -> Option<Cow<'a, str>> {
    prop_text(props, key).or_else(|| stored_value(props, &serde_json::Value::from(key).to_string(), key).filter(|v| !v.is_null()).map(|v| Cow::Owned(value_text(&v))))
}

/// A property by reading them all, only when its name is among them.
fn stored_value(props: &str, quoted: &str, key: &str) -> Option<serde_json::Value> {
    props.contains(quoted).then(|| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(props).ok()?.remove(key)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_is_read_with_its_escapes_and_a_number_only_where_any_value_will_do() {
        let texts = ["Wall", "", "W \"1\"", "C:\\new\\table", "two\nlines\tand a tab", "caf\u{e9} \u{1}", "ends in \\", "\"Name\":\"other\""];
        for text in texts {
            for key in ["Name", "a \"quoted\" key"] {
                let kept = serde_json::json!({ "before": "\"Name\"", key: text, "z": 1 });
                for props in [kept.to_string(), serde_json::to_string_pretty(&kept).unwrap()] {
                    assert_eq!(prop_text(&props, key).as_deref(), Some(text), "{props}");
                    assert_eq!(prop_value(&props, key).as_deref(), Some(text), "{props}");
                }
            }
        }
        let props = r#"{"LoadBearing":true,"Width":0.2,"Mark":null,"Parts":["a"],"Note":"Width"}"#;
        for (key, value) in [("LoadBearing", Some("true")), ("Width", Some("0.2")), ("Mark", None), ("Parts", Some(r#"["a"]"#)), ("Gone", None)] {
            assert_eq!((prop_text(props, key), prop_value(props, key).as_deref()), (None, value), "{key}");
        }
        // what is written for a slash and a letter by its number is that letter
        assert_eq!(prop_text(r#"{"Name":"\u0041\/B"}"#, "Name").as_deref(), Some("A/B"));
        // properties that break off give nothing, and nothing falls over
        for props in ["", "{", r#"{"Name":"#, r#"{"Name":""#, r#"{"Name":"a\"#, r#"{"Name":"a\""#] {
            assert_eq!(prop_value(props, "Name"), None, "{props}");
        }
    }

    #[test]
    fn the_source_of_an_element_is_written_after_what_it_has() {
        let label = ("Structure".to_string(), "Engineer \"A\"".to_string());
        let read = |json: &str| serde_json::from_str::<serde_json::Value>(json).unwrap();
        // written without reading the properties, it is what reading them gives
        for json in [r#"{"Name":"LIGGER","IfcType":"IfcBeam"}"#, "{}", "{ }", r#"{"Name":"a } b"} "#, r#"{"Note":"its SourceModel is unknown"}"#] {
            for label in [None, Some(&label)] {
                assert_eq!(read(&with_source(json, "a \"b\".ifc", label)), read(&with_source_read(json, "a \"b\".ifc", label)), "{json}");
            }
        }
        assert_eq!(with_source(r#"{"Name":"LIGGER"}"#, "a.ifc", None), r#"{"Name":"LIGGER","SourceModel":"a.ifc"}"#);
        // an element that names its source keeps it, and so its party
        assert_eq!(read(&with_source(r#"{"SourceModel":"first.ifc","Party":"B"}"#, "a.ifc", Some(&label))), read(r#"{"SourceModel":"first.ifc","Party":"B","Discipline":"Structure"}"#));
        // what is no object stays as it is
        assert_eq!(with_source("[1]", "a.ifc", None), "[1]");
    }

    /// A model of one square, element `id`, at x.
    fn square(name: &str, id: u64, x: f32) -> std::sync::Arc<Model> {
        let layer = Layer {
            name: "Walls".into(),
            positions: vec![x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0],
            indices: vec![0, 1, 2, 0, 2, 3],
            elements: vec![(id, 0, 6)],
            props: vec![(id, format!(r#"{{"Name":"{name}"}}"#))],
            ..Layer::default()
        };
        std::sync::Arc::new(Model::new(PathBuf::from(format!("{name}.rvt")), "Revit", vec![layer]))
    }

    #[test]
    fn a_model_is_turned_about_its_zero_point_before_it_is_moved() {
        // the second square, from x 2 to 3, a quarter turn anticlockwise and then 10 m east
        let models = [square("a", 1, 0.0), square("b", 1, 2.0)];
        let scene = Model::combine_placed(&models, &[DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)], &[0.0, 90.0]);
        let corners = |layer: &Layer| layer.positions.chunks_exact(3).map(|p| [p[0].round(), p[1].round()]).collect::<Vec<_>>();
        assert_eq!(corners(&scene.layers[0]), [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        // (2, 0) turns to (0, 2); (3, 1) to (-1, 3)
        assert_eq!(corners(&scene.layers[1]), [[10.0, 2.0], [10.0, 3.0], [9.0, 3.0], [9.0, 2.0]]);
        // no turn is what moving alone gives
        let moved = Model::combine_moved(&models, &[DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)]);
        assert_eq!(Model::combine_placed(&models, &[DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)], &[0.0, 0.0]).layers[1].positions, moved.layers[1].positions);
    }

    #[test]
    fn elements_with_matches_exactly_ignoring_case() {
        let walls = Layer {
            name: "Walls".into(),
            positions: vec![0.0; 18],
            indices: vec![0, 1, 2, 3, 4, 5],
            elements: vec![(1, 0, 3), (2, 3, 3)],
            props: vec![(1, r#"{"level":"00"}"#.into()), (2, r#"{"category":"Wall","level":"01"}"#.into())],
            ..Layer::default()
        };
        let m = Model::new(PathBuf::from("x.rvt"), "Revit", vec![walls]);
        assert_eq!(m.elements_with("category", "walls"), vec![1], "falls back to the layer name");
        assert_eq!(m.elements_with("Category", "WALL"), vec![2]);
        assert_eq!(m.elements_with("level", "0"), Vec::<u64>::new(), "exact, not a part");
        assert_eq!(m.elements_with("LEVEL", "01"), vec![2]);
    }

    #[test]
    fn a_layer_whose_points_were_all_deleted_keeps_its_place_when_models_are_combined() {
        let points = |name: &str| Layer { name: name.into(), points: true, positions: vec![1.0, 2.0, 3.0], ..Layer::default() };
        let mut cloud = Model::new("cloud.las".into(), "LAS", vec![points("Ground"), points("Building")]);
        cloud.layers[0].positions.clear();
        let m = Model::combine(&[std::sync::Arc::new(cloud), square("b", 7, 2.0)]);
        assert_eq!(m.layers.iter().map(|l| l.vertex_count()).collect::<Vec<_>>(), vec![0, 1, 4]);
        assert!(m.bounds.is_valid() && m.bounds.min == [1.0, 0.0, 0.0], "{:?}", m.bounds);
    }

    #[test]
    fn combine_keeps_source_ids_as_keys() {
        let m = Model::combine(&[square("a", 7, 0.0), square("b", 7, 2.0)]);
        let ids: Vec<u64> = m.layers.iter().map(|l| l.elements[0].0).collect();
        assert_ne!(ids[0], ids[1]);
        assert_eq!(m.element_key(ids[0]), ElementKey { model: 0, source: 7 });
        assert_eq!(m.element_key(ids[1]), ElementKey { model: 1, source: 7 });
    }

    #[test]
    fn a_combined_element_says_which_model_it_comes_from() {
        let m = Model::combine(&[square("a", 7, 0.0), square("b", 7, 2.0)]);
        let ids: Vec<u64> = m.layers.iter().map(|l| l.elements[0].0).collect();
        let source = |id| m.element_props(id).into_iter().find(|(k, _)| k == "SourceModel").map(|(_, v)| v);
        assert_eq!(source(ids[0]).as_deref(), Some("a.rvt"));
        assert_eq!(source(ids[1]).as_deref(), Some("b.rvt"));
        // its other properties stay
        assert!(m.element_props(ids[1]).iter().any(|(k, v)| k == "Name" && v == "b"));
    }

    #[test]
    fn edited_composition_tracks_changed_properties_placement_and_labels() {
        let mut cache = EditProperties::default();
        let mut sources = vec![square("one",1,0.), square("two",1,2.)];
        let moves = [DVec3::X, DVec3::ZERO];
        let turns = [45.,0.];
        for i in 0..5 {
            if i == 2 { Arc::make_mut(&mut sources[0]).props.insert(1, r#"{"name":"new"}"#.into()); }
            if i == 4 { Arc::make_mut(&mut sources[0]).props.clear(); }
            let labels = [(if i<3 { "A" } else { "B" }.to_owned(),String::new())];
            let fresh = Model::combine_labelled(&sources,&moves,&turns,&labels);
            let edited = Model::combine_edited(&sources,&moves,&turns,&labels,&mut cache);
            assert_eq!(edited.props,fresh.props);
            assert_eq!(edited.keys,fresh.keys);
            assert_eq!(edited.layers[0].positions,fresh.layers[0].positions);
            assert_eq!(edited.layers[1].elements,fresh.layers[1].elements);
            assert_eq!(edited.bounds.max, fresh.bounds.max);
        }
    }

    #[test]
    fn the_properties_of_an_edited_project_are_not_kept_beside_their_labelled_text() {
        let label = ("Structure".to_string(), String::new());
        for (raw, twice) in [(r#"{"Name":"wall"}"#, false), ("{}", false), (r#"{ "Discipline":"Fire" }"#, true), (r#"{"Name":"a"} "#, true), ("[1]", true), ("", false)] {
            let said = Labelled::new(raw, "a.ifc", Some(&label));
            assert_eq!(said.text, with_source(raw, "a.ifc", Some(&label)));
            assert!(said.of(raw), "{raw}");
            assert!(!twice || said.raw.is_some(), "{raw}");
            assert!(twice || raw.is_empty() || said.raw.is_none(), "{raw}");
            for other in [r#"{"Name":"walk"}"#, r#"{"Name":"wall","B":1}"#, r#"{"Name":"wall","SourceModel":"a.ifc"}"#, r#"{"Name":"wall"]"#, "{", "[2]"] {
                assert!(!said.of(other), "{raw} is not {other}");
            }
        }
    }

    /// A model of `layers` layers of `count` squares each, every square an element.
    fn squares(name: &str, layers: usize, count: usize) -> Arc<Model> {
        let layers = (0..layers).map(|l| {
            let mut layer = Layer { name: format!("Layer {l}"), ..Layer::default() };
            for k in 0..count as u32 {
                let (x, y) = (2.0 * k as f32, 5.0 * l as f32);
                layer.positions.extend([x, y, 0.0, x + 1.0, y, 0.0, x + 1.0, y + 1.0, 0.0, x, y + 1.0, 0.0]);
                layer.normals.extend([0.0, 0.0, 1.0].repeat(4));
                layer.indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + 4 * k));
                let id = 8 * (l * count + k as usize) as u64 + 8;
                layer.elements.push((id, 6 * k, 6));
                layer.props.push((id, format!(r#"{{"Name":"{l}/{k}"}}"#)));
            }
            layer
        }).collect();
        Arc::new(Model::new(PathBuf::from(format!("{name}.ifc")), "IFC", layers))
    }

    #[test]
    fn a_model_holds_no_more_room_than_its_geometry_takes() {
        let model = squares("a", 3, 9000);
        for layer in &model.layers {
            for (held, used) in [(layer.positions.capacity(), layer.positions.len()), (layer.normals.capacity(), layer.normals.len()), (layer.indices.capacity(), layer.indices.len()), (layer.elements.capacity(), layer.elements.len())] {
                assert!(held <= used + used / 16, "{held} held for {used}");
            }
        }
    }

    #[test]
    fn many_layers_made_at_once_combine_in_their_order_and_place() {
        // (enough for several threads)
        let (a, b) = (squares("a", 12, 5000), squares("b", 7, 9000));
        let m = Model::combine_moved(&[a.clone(), b.clone()], &[DVec3::ZERO, DVec3::new(0.0, 0.0, 3.0)]);
        assert_eq!(m.layers.len(), 19);
        assert_eq!(m.props.len(), 12 * 5000 + 7 * 9000);
        for (l, (layer, bounds)) in m.layers.iter().zip(m.layers.bounds()).enumerate() {
            let (model, from, up) = if l < 12 { (0, &a.layers[l], 0.0) } else { (1, &b.layers[l - 12], 3.0) };
            assert_eq!(layer.name, format!("{} / {}", if model == 0 { "a.ifc" } else { "b.ifc" }, from.name));
            assert_eq!(layer.indices, from.indices);
            assert_eq!((bounds.min[2], bounds.max[2]), (up, up));
            assert_eq!(bounds.max[0], 2.0 * (from.elements.len() - 1) as f32 + 1.0);
            for (shown, own) in [(layer.elements[0], from.elements[0]), (*layer.elements.last().unwrap(), *from.elements.last().unwrap())] {
                assert_eq!(m.element_key(shown.0), ElementKey { model, source: own.0 });
                let said = &if model == 0 { &a } else { &b }.props[&own.0];
                assert!(m.props[&shown.0].starts_with(&said[..said.len() - 1]), "{} of {said}", m.props[&shown.0]);
            }
        }
    }

    #[test]
    fn a_scene_of_several_files_takes_the_bytes_of_each() {
        let (a, b) = (squares("a", 2, 10), squares("b", 1, 10));
        // a square: 4 vertices of 24 bytes, 6 indices of 4, an element of 16
        assert_eq!(b.bytes(), 10 * (4 * 24 + 6 * 4 + 16) + b.props.values().map(|p| p.len() as u64).sum::<u64>());
        let scene = Model::combine(&[a.clone(), b.clone()]);
        // (its elements also say which file they are of)
        assert_eq!(scene.bytes(), a.bytes() + b.bytes() + 30 * r#","SourceModel":"a.ifc""#.len() as u64);
    }

    #[test]
    fn a_layer_left_empty_keeps_its_place_among_those_of_the_other_files() {
        let mut a = (*squares("a", 3, 2)).clone();
        // every point of it cleaned away, as the point cloud tools do
        a.layers.edit_slice(|layers| layers[1] = Layer { name: "Layer 1".into(), points: true, ..Layer::default() });
        let m = Model::combine(&[Arc::new(a), squares("b", 1, 2)]);
        let names: Vec<&str> = m.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["a.ifc / Layer 0", "a.ifc / Layer 1", "a.ifc / Layer 2", "b.ifc / Layer 0"]);
    }

    #[test]
    fn a_combined_element_carries_the_discipline_and_party_of_its_model() {
        let labels = [("Structure".to_string(), "Engineer BV".to_string()), (String::new(), String::new())];
        let m = Model::combine_labelled(&[square("a", 7, 0.0), square("b", 7, 2.0)], &[], &[], &labels);
        let ids: Vec<u64> = m.layers.iter().map(|l| l.elements[0].0).collect();
        let get = |id, key: &str| m.element_props(id).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
        assert_eq!((get(ids[0], "Discipline").as_deref(), get(ids[0], "Party").as_deref()), (Some("Structure"), Some("Engineer BV")));
        assert_eq!((get(ids[1], "Discipline"), get(ids[1], "Party")), (None, None), "a model without them adds none");
    }

    #[test]
    fn element_with_key_inverts_element_key() {
        let m = Model::combine(&[square("a", 7, 0.0), square("b", 9, 2.0)]);
        for id in m.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)) {
            assert_eq!(m.element_with_key(m.element_key(id)), Some(id));
        }
    }

    #[test]
    fn single_model_keys_are_identity() {
        let m = square("a", 42, 0.0);
        assert_eq!(m.element_key(42), ElementKey { model: 0, source: 42 });
        assert_eq!(m.element_with_key(ElementKey { model: 0, source: 42 }), Some(42));
    }

    #[test]
    fn y_up_conversion() {
        let mut v = vec![1.0, 2.0, 3.0];
        y_up_to_z_up(&mut v);
        assert_eq!(v, vec![1.0, -3.0, 2.0]);
    }

    #[test]
    fn splits_big_layers() {
        let (positions, normals, indices) = flat_shaded(
            &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0],
            &[0, 1, 2, 0, 2, 3, 0, 1, 2],
        );
        let elements = vec![(7, 0, 6), (8, 6, 3)];
        let layer = Layer { name: "L".into(), color: [1.0; 3], positions, normals, indices, elements, ..Layer::default() };
        let parts = split_layer(layer, 6, 100);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].elements, vec![(7, 0, 6)]);
        assert_eq!(parts[1].elements, vec![(8, 0, 3)]);
        assert_eq!(parts[1].element_at(0), Some(8));
        assert_eq!(parts[0].element_at(1), Some(7));
        assert_eq!(parts[0].triangle_count(), 2);
        assert_eq!(parts[1].triangle_count(), 1);
        assert_eq!(parts[1].name, "L (part 2/2)");
        assert!(parts.iter().all(|p| p.indices.iter().all(|&i| (i as usize) < p.vertex_count())));
    }

    #[test]
    fn point_layers_are_kept_and_split() {
        let layer = Layer {
            name: "Ground".into(),
            positions: (0..15).map(|v| v as f32).collect(),
            colors: Some((0..5).map(|i| [i, 0, 0, 255]).collect()),
            points: true,
            ..Layer::default()
        };
        let parts = split_points(layer.clone(), 2);
        assert_eq!(parts.iter().map(Layer::point_count).collect::<Vec<_>>(), [2, 2, 1]);
        assert_eq!(parts[1].positions, [6.0, 7.0, 8.0, 9.0, 10.0, 11.0]);
        assert_eq!(parts[2].colors, Some(vec![[4, 0, 0, 255]]));
        assert_eq!(parts[0].name, "Ground (part 1/3)");
        let model = Model::new(PathBuf::from("cloud.las"), "LAS", vec![layer]);
        assert_eq!((model.layers.len(), model.point_count(), model.triangle_count()), (1, 5, 0));
        assert_eq!(model.bounds.max, [12.0, 13.0, 14.0]);
    }

    #[test]
    fn elements_get_their_own_vertices() {
        // two triangles sharing the edge 1-2: element 7, element 8; a third triangle outside both
        let positions = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0];
        let mut layer = Layer {
            normals: [0.0, 0.0, 1.0].repeat(4),
            colors: Some(vec![[1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255], [0; 4]]),
            positions: positions.clone(),
            indices: vec![0, 1, 2, 1, 3, 2, 2, 3, 1],
            elements: vec![(7, 0, 3), (8, 3, 3)],
            ..Layer::default()
        };
        unshare_element_vertices(&mut layer);
        // element 8 gets copies of 1 and 2; the free triangle its own copies of 2, 3 and 1
        assert_eq!(layer.indices, vec![0, 1, 2, 4, 3, 5, 6, 7, 8]);
        assert_eq!(layer.vertex_count(), 9);
        assert_eq!(layer.normals.len(), layer.positions.len());
        assert_eq!(&layer.positions[12..18], &positions[3..9]);
        assert_eq!(layer.colors.as_ref().map(|c| c[5]), Some([7, 8, 9, 255]));
        // nothing shared: unchanged
        let before = layer.clone();
        unshare_element_vertices(&mut layer);
        assert_eq!((layer.indices, layer.positions), (before.indices, before.positions));
    }

    #[test]
    fn sheets_do_not_enclose_volume() {
        // a closed tetrahedron, one face wound the other way
        let p = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        assert!(encloses_volume(&p, &[0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 2, 3]));
        // a single sheet of two triangles
        let q = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0];
        assert!(!encloses_volume(&q, &[0, 1, 2, 0, 2, 3]));
        let layer = Layer { positions: q.to_vec(), indices: vec![0, 1, 2, 0, 2, 3], ..Layer::default() };
        assert!(layer.solid_indices().is_empty());
        // two bodies in one element, the first within another: only the second is filled
        let one = |at: f32| [[at, 0.0, 0.0], [at + 1.0, 0.0, 0.0], [at, 1.0, 0.0], [at, 0.0, 1.0]].concat();
        let faces = [0u32, 2, 1, 0, 1, 3, 1, 2, 3, 0, 2, 3];
        let two = Layer { positions: [one(0.0), one(5.0)].concat(), indices: faces.iter().copied().chain(faces.map(|i| i + 4)).collect(), elements: vec![(7, 0, 24)], inside: vec![(0, 12)], ..Layer::default() };
        assert_eq!(two.solid_bodies(true).0.len(), 24);
        let (indices, bodies) = two.solid_bodies(false);
        assert_eq!(indices, faces.map(|i| i + 4));
        assert_eq!(bodies, [SolidBody { from: 0, to: 12, min: glam::Vec3::new(5.0, 0.0, 0.0), max: glam::Vec3::new(6.0, 1.0, 1.0) }]);
    }

    #[test]
    fn flat_normals_of_xy_triangle_point_up() {
        let (p, n, i) = flat_shaded(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], &[0, 1, 2]);
        assert_eq!(p.len(), 9);
        assert_eq!(i, vec![0, 1, 2]);
        assert_eq!(&n[0..3], &[0.0, 0.0, 1.0]);
    }
}

/// Whether a set of triangles encloses volume, for the cut fill of the section box. Only open
/// sheets (terrain, leaves, entourage) are refused: they make the fill's surface count odd outside
/// any solid. Seams with T-junctions and faces wound the other way do not disturb the count, so a
/// set passes when either test says closed: the area vectors nearly cancel (racbasicsample: walls
/// at most 0.10, mullions 0.22 with some faces wound the other way; terrain 0.98, planting 0.65),
/// or almost every welded edge is paired (at most 2 %; a large terrain sheet leaves only its
/// border open, 12 %).
pub fn encloses_volume(positions: &[f32], indices: &[u32]) -> bool {
    if openness(positions, indices) <= 0.3 {
        return true;
    }
    let (open, all) = open_edges(positions, indices);
    open as f32 <= 0.02 * all as f32
}

/// How far a set of triangles (index triples into `positions`) is from enclosing a volume: the
/// length of the sum of the area vectors over the sum of the areas. A closed, consistently wound
/// surface sums to zero (divergence theorem), T-junctions or not; an open sheet such as terrain
/// is near 1.
pub fn openness(positions: &[f32], indices: &[u32]) -> f32 {
    let at = |i: u32| {
        let i = 3 * i as usize;
        glam::DVec3::new(positions[i] as f64, positions[i + 1] as f64, positions[i + 2] as f64)
    };
    let (mut sum, mut area) = (glam::DVec3::ZERO, 0.0);
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (at(tri[0]), at(tri[1]), at(tri[2]));
        let n = (b - a).cross(c - a);
        sum += n;
        area += n.length();
    }
    if area <= 0.0 { 0.0 } else { (sum.length() / area) as f32 }
}

/// Open edges and all edges of a set of triangles (index triples into `positions`), with the
/// vertices welded by position: a closed surface uses every edge an even number of times.
pub fn open_edges(positions: &[f32], indices: &[u32]) -> (usize, usize) {
    use std::collections::HashMap;
    let key = |i: u32| -> [i32; 3] {
        let i = 3 * i as usize;
        [0, 1, 2].map(|k| (positions[i + k] * 1e4).round() as i32)
    };
    let mut edges: HashMap<([i32; 3], [i32; 3]), u32> = HashMap::with_capacity(indices.len());
    for tri in indices.chunks_exact(3) {
        let k = [key(tri[0]), key(tri[1]), key(tri[2])];
        for (a, b) in [(k[0], k[1]), (k[1], k[2]), (k[2], k[0])] {
            if a != b {
                *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
            }
        }
    }
    (edges.values().filter(|&&n| n % 2 == 1).count(), edges.len())
}

/// Axis-aligned bounds of transformed bounds.
pub fn transform_bounds(b: &Bounds, m: &glam::Mat4) -> Bounds {
    if !b.is_valid() {
        return *b;
    }
    let mut out = Bounds::empty();
    for i in 0..8 {
        let p = glam::Vec3::new(
            if i & 1 == 0 { b.min[0] } else { b.max[0] },
            if i & 2 == 0 { b.min[1] } else { b.max[1] },
            if i & 4 == 0 { b.min[2] } else { b.max[2] },
        );
        out.extend(m.transform_point3(p).to_array());
    }
    out
}
