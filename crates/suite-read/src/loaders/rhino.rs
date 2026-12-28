//! Rhino 3D models (`.3dm`), Rhino 1 to 9. The file is read by the `threedm-read` crate
//! ([rhino-dll](https://github.com/OpenAEC-Foundation/rhino-dll)): its layers, materials, block
//! definitions and objects as meshes (exact geometry, SubD, texts and filled hatches meshed as
//! Rhino meshes them), polylines (curves and hatch lines), points and block instances. This
//! loader draws that model.
//!
//! One layer per Rhino layer (its full path, `Parent::Child`), in the layer colour, hidden when
//! the layer or one of its parents is off; the members of a block instance on a layer that is
//! off go to that (hidden) layer. Block instances with their nested blocks and transforms.
//! Every object is a pickable element with its name, object type, layer, id, material and user
//! text; a block instance is one element. Objects take their display colour by layer, object or
//! parent (blocks), or their material's diffuse colour and transparency when they have a
//! material; black (Rhino's default layer colour) without a material draws in the viewer's
//! grey; Brep face colours (Rhino 7) and mesh vertex colours are kept. Curves draw as lines.
//! Units are converted to metres; Rhino is Z up; a model far from zero (survey coordinates)
//! moves to a local origin, kept in the project information. Point clouds are thinned out while
//! drawing; blocks, meshes and points are drawn up to limits, so that a damaged or hostile file
//! cannot exhaust memory or run for ever. Lights are drawn as a small cross and the line they shine
//! along. Layouts become sheets, their details viewports. What is left out is
//! counted in the project information; hidden objects go to hidden layers of their own. Clipping planes are drawn; the one that clips the
//! perspective view is the section the model opens with.

use super::{Loaded, Loader, Phase, Progress, Source, DEFAULT_COLOR};
use crate::model::{DraftFill, Layer, ModelDot, ProjectData, SavedView, Sheet, SheetRect, SheetViewport, ViewCamera, ViewKind};
use crate::section::SectionPlane;
use glam::{DMat3, DMat4, DVec3};
use std::collections::{BTreeMap, HashMap, HashSet};
use threedm_read::{Attributes, ClippingPlane, File, Geometry, Material, Mesh, RhinoLayer, Uuid};

pub struct RhinoLoader;

impl Loader for RhinoLoader {
    fn name(&self) -> &'static str {
        "Rhino"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["3dm"]
    }

    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|l| l.layers)
    }

    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let data = source.read()?;
        let file = threedm_read::read_with(&data, &threedm_read::Options { font: Some(crate::INTER_REGULAR), resolve_font: system_font_resolver() })?;
        progress.set(Phase::Convert);
        let (layers, info, section, views, sheets, dots) = convert(&file);
        if layers.iter().all(|l| l.indices.is_empty() && l.lines.is_empty() && !(l.points && !l.positions.is_empty())) {
            // say why, e.g. polysurfaces saved without their render meshes
            let left_out = info.iter().find(|(k, _)| k == "Rhino objects left out").map_or("no objects", |(_, v)| v.as_str());
            return Err(format!("{}: nothing to draw in this Rhino file ({left_out})", source.name()));
        }
        Ok(Loaded { structural: Vec::new(), origin: None, layers, views, project: ProjectData { info, section, sheets, dots, ..ProjectData::default() } })
    }
}


// ---------------------------------------------------------------------------------------------
// From the file to layers: one layer per Rhino layer, objects and block instances as elements.

/// Block instances nested deeper than this are left out.
const MAX_BLOCK_DEPTH: usize = 32;

/// At most this many objects are drawn through block instances (every member of every placed
/// instance counts): nested blocks multiply, and a damaged or hostile file could otherwise keep
/// them going for ever. Smaller in the (unoptimised) tests, which run into it.
const MAX_BLOCK_PARTS: usize = if cfg!(test) { 100_000 } else { 10_000_000 };

/// At most this many triangles are drawn, block instances included, and at most three vertices
/// per triangle, so that indices stay well within a u32. The browser has less memory.
const MAX_TRIANGLES: usize = if cfg!(target_arch = "wasm32") { 8_000_000 } else { 40_000_000 };
const MAX_DRAWN_VERTICES: usize = 3 * MAX_TRIANGLES;

struct Scene<'f> {
    file: &'f File<'f>,
    /// Rhino layer by the index objects use.
    layers: HashMap<i32, usize>,
    /// Rhino layer by id, for the parents.
    layer_ids: HashMap<Uuid, usize>,
    /// The full path of a Rhino layer and whether it and its parents are on, worked out once.
    lineages: HashMap<usize, (String, bool)>,
    materials: HashMap<i32, usize>,
    blocks: HashMap<Uuid, usize>,
    objects: HashMap<Uuid, usize>,
    /// Viewer layers: meshes and points per Rhino layer (`None`: an object without a layer).
    /// The viewer's layers by Rhino layer, and whether they hold its hidden objects.
    meshes: BTreeMap<(Option<usize>, bool), Layer>,
    points: BTreeMap<(Option<usize>, bool), Layer>,
    /// Drawing hidden objects: they go to hidden layers of their own.
    hiding: bool,
    /// What the layouts hold, by the id of their page viewport.
    pages: HashMap<Uuid, PageContent>,
    /// The text dots, as labels.
    dots: Vec<ModelDot>,
    /// Hidden objects drawn (on those layers).
    hidden_objects: usize,
    next_id: u64,
    /// The block definitions being drawn: one met again contains itself.
    expanding: HashSet<Uuid>,
    /// Block members drawn so far, and whether the current instance was cut short by
    /// [`MAX_BLOCK_PARTS`].
    parts: usize,
    cut: bool,
    /// Triangles and vertices drawn so far.
    triangles: usize,
    vertices: usize,
    /// The points of the file; every `stride`-th point met is drawn, at most `MAX_POINTS`.
    total_points: usize,
    stride: u64,
    seen: u64,
    kept: usize,
    /// The local origin (metres) taken off everything drawn.
    origin: Option<DVec3>,
    /// What was drawn and what was left out, by kind.
    drawn: BTreeMap<&'static str, usize>,
    skipped: BTreeMap<&'static str, usize>,
    /// The objects drawn with meshes the viewer made (by the address of their meshes).
    meshed: HashSet<usize>,
}

/// What a layout holds: lines and filled shapes on the paper (metres) and its details.
#[derive(Default)]
struct PageContent {
    /// The objects on it.
    objects: usize,
    lines: Vec<[[f32; 2]; 2]>,
    fills: Vec<DraftFill>,
    details: Vec<PageDetail>,
}

/// A detail on a layout: its outline on the paper (metres), the model view it shows and its
/// scale (page length per model length, in their units).
struct PageDetail {
    name: String,
    boundary: Vec<[f32; 2]>,
    view: threedm_read::View,
    scale: Option<f64>,
}

/// The colour an object is drawn in: sRGB and alpha.
type Rgba = [u8; 4];

fn opaque(c: [u8; 4]) -> Rgba {
    [c[0], c[1], c[2], 255]
}

/// How an object is coloured: its display colour (by layer, object or parent) and its material.
#[derive(Clone, Copy)]
struct Paint<'f> {
    color: Rgba,
    material: Option<&'f Material>,
}

impl Paint<'_> {
    /// The colour drawn: the material's diffuse colour and transparency when there is a
    /// material (a physically based one's base colour and opacity, as Rhino shows it), else the
    /// display colour.
    fn rgba(&self) -> Rgba {
        match self.material {
            Some(Material { pbr: Some(p), .. }) => {
                let c = |v: f32| (255.0 * v.clamp(0.0, 1.0)).round() as u8;
                [c(p.base_color[0]), c(p.base_color[1]), c(p.base_color[2]), (255.0 * p.opacity.clamp(0.0, 1.0)).round() as u8]
            }
            Some(m) => {
                let alpha = (255.0 * (1.0 - m.transparency.clamp(0.0, 1.0))).round() as u8;
                [m.diffuse[0], m.diffuse[1], m.diffuse[2], alpha]
            }
            None => display(self.color),
        }
    }
}

/// Where the members of a block instance are drawn.
#[derive(Clone, Copy)]
struct Placement<'f> {
    xform: DMat4,
    /// The instance's colour and material, for members by parent.
    parent: Paint<'f>,
    /// The Rhino layer of the outermost instance on a layer that is off: Rhino hides the whole
    /// instance, so its members go to that (hidden) layer instead of their own.
    off: Option<i32>,
}

impl<'f> Scene<'f> {
    fn new(file: &'f File<'f>) -> Self {
        let index = |n: usize, key: &dyn Fn(usize) -> i32| -> HashMap<i32, usize> {
            let mut map = HashMap::new();
            for k in 0..n {
                map.entry(key(k)).or_insert(k);
            }
            map
        };
        let mut layer_ids = HashMap::new();
        for (k, l) in file.layers.iter().enumerate().filter(|(_, l)| !l.id.is_nil()) {
            layer_ids.entry(l.id).or_insert(k);
        }
        let total_points: usize = file.objects.iter().map(|o| if let Geometry::Points { points, .. } = &o.geometry { points.len() / 24 } else { 0 }).sum();
        Scene {
            file,
            layers: index(file.layers.len(), &|k| file.layers[k].index),
            layer_ids,
            lineages: HashMap::new(),
            materials: index(file.materials.len(), &|k| file.materials[k].index),
            blocks: file.blocks.iter().enumerate().map(|(k, b)| (b.id, k)).collect(),
            objects: file.objects.iter().enumerate().filter(|(_, o)| !o.attributes.id.is_nil()).map(|(k, o)| (o.attributes.id, k)).collect(),
            meshes: BTreeMap::new(),
            hiding: false,
            pages: HashMap::new(),
            dots: Vec::new(),
            hidden_objects: 0,
            points: BTreeMap::new(),
            next_id: 1,
            expanding: HashSet::new(),
            parts: 0,
            cut: false,
            triangles: 0,
            vertices: 0,
            total_points,
            stride: total_points.div_ceil(super::pointcloud::MAX_POINTS).max(1) as u64,
            seen: 0,
            kept: 0,
            origin: None,
            drawn: BTreeMap::new(),
            skipped: BTreeMap::new(),
            meshed: HashSet::new(),
        }
    }

    fn layer(&self, index: i32) -> Option<&'f RhinoLayer> {
        self.layers.get(&index).map(|&k| &self.file.layers[k])
    }

    fn material(&self, index: i32) -> Option<&'f Material> {
        self.materials.get(&index).map(|&k| &self.file.materials[k])
    }

    /// The full path of Rhino layer `k` (`Parent::Child`) and whether it and all its parents are
    /// on. Parents are followed up to 64 levels, and a cycle of parents stops at the first layer
    /// met again.
    fn lineage(&mut self, k: usize) -> &(String, bool) {
        if !self.lineages.contains_key(&k) {
            let layers = &self.file.layers;
            let mut chain = vec![k];
            while chain.len() < 64 {
                let parent = layers[chain[chain.len() - 1]].parent;
                match self.layer_ids.get(&parent) {
                    Some(&p) if !chain.contains(&p) => chain.push(p),
                    _ => break,
                }
            }
            let path = chain.iter().rev().map(|&p| layers[p].name.as_str()).collect::<Vec<_>>().join("::");
            let shown = chain.iter().all(|&p| layers[p].visible);
            self.lineages.insert(k, (path, shown));
        }
        &self.lineages[&k]
    }

    /// Whether the layer of index `index` and all its parents are on.
    fn layer_shown(&mut self, index: i32) -> bool {
        match self.layers.get(&index) {
            Some(&k) => self.lineage(k).1,
            None => true,
        }
    }

    fn viewer_layer(&mut self, layer: i32, points: bool) -> &mut Layer {
        let key = (self.layers.get(&layer).copied(), self.hiding);
        if (if points { &self.points } else { &self.meshes }).contains_key(&key) {
            let map = if points { &mut self.points } else { &mut self.meshes };
            return map.get_mut(&key).unwrap();
        }
        let (name, color, hidden) = match key.0 {
            Some(k) => {
                let color = display(opaque(self.file.layers[k].color));
                let (path, shown) = self.lineage(k).clone();
                (path, color, !shown)
            }
            None => ("Default".to_string(), display([0, 0, 0, 255]), false),
        };
        let map = if points { &mut self.points } else { &mut self.meshes };
        let name = if key.1 { format!("{name} (hidden objects)") } else { name };
        map.entry(key).or_insert_with(|| Layer {
            name: if points { format!("{name} (points)") } else { name },
            color: [color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0],
            hidden: hidden || key.1,
            points,
            colors: Some(Vec::new()),
            ..Layer::default()
        })
    }

    /// The colour and material of an object; `parent` those of the block instance it is part
    /// of. Colour and material each come by layer, object or parent, independently; by parent
    /// outside a block is by layer, as in Rhino.
    fn paint(&self, a: &Attributes, parent: Option<Paint<'f>>) -> Paint<'f> {
        let layer = self.layer(a.layer);
        let material = match (a.material_source, parent) {
            (1, _) => self.material(a.material),
            (3, Some(p)) => p.material,
            _ => layer.and_then(|l| self.material(l.material)),
        };
        let layer_color = layer.map(|l| opaque(l.color)).unwrap_or([0, 0, 0, 255]);
        let color = match (a.color_source, parent) {
            (1, _) => opaque(a.color),
            (3, Some(p)) => p.color,
            _ => layer_color,
        };
        Paint { color, material }
    }

    /// What a clipping plane clips: the views (by name), how deep and which objects.
    fn clip_props(&self, p: &ClippingPlane) -> Vec<(String, String)> {
        let views: Vec<&str> = self.file.views.iter().filter(|v| p.enabled && p.viewports.contains(&v.id)).map(|v| v.name.as_str()).collect();
        let mut out = vec![("Clips".to_string(), if views.is_empty() { "no view (off)".to_string() } else { views.join(", ") })];
        if let Some(d) = p.depth {
            out.push(("Clipping depth (m)".into(), format!("{}", d * self.file.meters)));
        }
        if let Some(s) = &p.selection {
            let what = format!("{} objects, {} layers", s.objects.len(), s.layers.len());
            out.push(("Clips only".into(), if s.except { format!("all but {what}") } else { what }));
        }
        out
    }

    /// The cut the file opens with: the first clipping plane in model space that clips a
    /// perspective view of the file, as a section plane in display coordinates. Clipping planes
    /// that clip to a depth or clip only some objects are not taken: the viewer's section plane
    /// cuts everything beyond it.
    fn section(&self) -> (Option<SectionPlane>, usize) {
        let perspective: Vec<Uuid> = self.file.views.iter().filter(|v| v.perspective).map(|v| v.id).collect();
        let planes: Vec<&ClippingPlane> = self
            .file
            .objects
            .iter()
            .filter(|o| o.attributes.mode != 3 && o.attributes.space != 2)
            .filter_map(|o| match &o.geometry {
                Geometry::ClippingPlane(p) if p.enabled && p.viewports.iter().any(|v| perspective.contains(v)) => Some(p),
                _ => None,
            })
            .collect();
        let origin = self.origin.unwrap_or(DVec3::ZERO);
        let section = planes.iter().find(|p| p.depth.is_none() && p.selection.is_none()).and_then(|p| {
            let normal = p.normal.normalize_or_zero();
            let at = p.origin * self.file.meters - origin;
            (normal != DVec3::ZERO && at.is_finite()).then(|| SectionPlane { normal: normal.as_vec3(), offset: normal.dot(at) as f32 })
        });
        (section, planes.len())
    }

    /// An object on a layout, kept for its sheet: its lines and filled shapes (texts, hatches,
    /// arrowheads) flat on the paper, or a detail: the model view it shows, where.
    fn page_object(&mut self, object: &threedm_read::RhinoObject<'_>) {
        let a = &object.attributes;
        let unit = self.file.page_meters as f32;
        let flat = |p: &DVec3| [p.x as f32 * unit, p.y as f32 * unit];
        let color = self.paint(a, None).rgba();
        let content = self.pages.entry(a.viewport).or_default();
        let add_lines = |content: &mut PageContent, lines: &[Vec<DVec3>]| {
            for line in lines {
                content.lines.extend(line.windows(2).map(|w| [flat(&w[0]), flat(&w[1])]));
            }
        };
        let add_meshes = |content: &mut PageContent, meshes: &[Mesh]| {
            for m in meshes {
                let loops = m.faces.iter().flat_map(|f| if f[2] == f[3] { vec![[f[0], f[1], f[2]]] } else { vec![[f[0], f[1], f[2]], [f[0], f[2], f[3]]] }).filter_map(|t| t.iter().map(|&i| m.positions.get(i as usize)).map(|q| q.map(|q| [q[0] as f32 * unit, q[1] as f32 * unit])).collect()).collect();
                content.fills.push(DraftFill { element: 0, loops, color: [color[0], color[1], color[2]] });
            }
        };
        match &object.geometry {
            Geometry::Lines(lines, _) => add_lines(content, lines),
            Geometry::Meshes(meshes, _) => add_meshes(content, meshes),
            Geometry::Drawing { lines, meshes, .. } => {
                add_lines(content, lines);
                add_meshes(content, meshes);
            }
            Geometry::Detail { boundary, view, scale, .. } => {
                content.details.push(PageDetail { name: if a.name.is_empty() { view.name.clone() } else { a.name.clone() }, boundary: boundary.iter().map(flat).collect(), view: view.clone(), scale: *scale });
            }
            _ => {
                *self.skipped.entry("objects on layouts not drawn on their sheet").or_default() += 1;
                return;
            }
        }
        content.objects += 1;
    }

    /// The layouts as sheets, each with its paper, what lies on it and its details as viewports
    /// showing the model as their view looks at it; those views are added to `views`.
    fn sheets(&mut self, views: &mut Vec<SavedView>) -> Vec<Sheet> {
        let origin = self.origin.unwrap_or(DVec3::ZERO);
        let meters = self.file.meters;
        let page_meters = self.file.page_meters;
        let mut pages: Vec<(&threedm_read::View, &threedm_read::Page)> = self.file.views.iter().filter_map(|v| v.page.as_ref().map(|p| (v, p))).collect();
        pages.sort_by_key(|(_, p)| p.number);
        let mut sheets = Vec::new();
        for (view, page) in pages {
            let content = self.pages.remove(&view.id).unwrap_or_default();
            if content.objects > 0 {
                *self.drawn.entry("objects on layouts").or_default() += content.objects;
            }
            let mut viewports = Vec::new();
            for d in content.details {
                let Some(rect) = d.boundary.iter().map(|&p| SheetRect { min: p, max: p }).reduce(SheetRect::union) else { continue };
                let v = &d.view;
                views.push(SavedView {
                    name: format!("{} – {}", view.name, d.name),
                    kind: ViewKind::ThreeD,
                    camera: Some(ViewCamera {
                        eye: (v.location * meters - origin).as_vec3().to_array(),
                        forward: v.direction.as_vec3().to_array(),
                        perspective: v.perspective,
                        fov_y: (v.perspective && v.fov_y > 0.0).then_some(v.fov_y as f32),
                    }),
                    clip: None,
                    plan: None,
                    level: None,
                    folder: vec![view.name.clone()],
                    shadows: None, style: None,
                    drawing: None,
                });
                // what a metre of the model is on the paper, and where the model's origin lies
                // on it: the camera's point in the middle of the detail
                let ratio = d.scale.map_or(0.0, |s| s * page_meters / meters) as f32;
                let right = v.direction.cross(v.up).normalize_or_zero();
                let at = v.location * meters - origin;
                let middle = [(rect.min[0] + rect.max[0]) / 2.0, (rect.min[1] + rect.max[1]) / 2.0];
                let shift = [at.dot(right) as f32 * ratio, at.dot(v.up) as f32 * ratio];
                viewports.push(SheetViewport {
                    title: d.name.clone(),
                    view: Some(views.len() - 1),
                    rect,
                    estimated: false,
                    scale: if ratio > 0.0 { format!("1:{}", (1.0 / ratio).round()) } else { String::new() },
                    detail: None,
                    label: None,
                    origin: [middle[0] - shift[0], middle[1] - shift[1]],
                    ratio,
                    drawing: None,
                    anchor: None,
                    turn: [1.0, 0.0],
                    draft: None,
                    written: None,
                    face: crate::typeface::Face::default(),
                    split: None,
                    outline: None,
                });
            }
            let paper = Some(SheetRect { min: [0.0, 0.0], max: [(page.width * 0.001) as f32, (page.height * 0.001) as f32] });
            let number = (page.number + 1).to_string();
            sheets.push(Sheet { lines: content.lines, fills: content.fills, ..Sheet::new(number, view.name.clone(), paper, viewports) });
        }
        // objects on a layout the file does not have
        let lost: usize = self.pages.values().map(|c| c.objects).sum();
        if lost > 0 {
            *self.skipped.entry("objects on layouts").or_default() += lost;
        }
        sheets
    }

    /// Element properties: name, object type, layer, id, material, block, user text.
    fn props(&mut self, a: &Attributes, kind: &str, block: Option<&str>, user: &[(String, String)]) -> String {
        let mut p = serde_json::Map::new();
        if !a.name.is_empty() {
            p.insert("Name".into(), a.name.clone().into());
        } else if let Some(b) = block {
            p.insert("Name".into(), b.into());
        }
        p.insert("Type".into(), kind.into());
        if let Some(b) = block {
            p.insert("Block".into(), b.into());
        }
        if let Some(&k) = self.layers.get(&a.layer) {
            p.insert("Layer".into(), self.lineage(k).0.clone().into());
        }
        if let Some(m) = self.paint(a, None).material.filter(|m| !m.name.is_empty()) {
            p.insert("Material".into(), m.name.clone().into());
        }
        if !a.id.is_nil() {
            p.insert("Id".into(), a.id.to_string().into());
        }
        let groups: Vec<&str> = a.groups.iter().filter_map(|g| self.file.groups.iter().find(|(i, _)| i == g)).map(|(_, n)| n.as_str()).collect();
        if !groups.is_empty() {
            p.insert("Groups".into(), groups.join(", ").into());
        }
        if !a.url.is_empty() {
            p.insert("URL".into(), a.url.clone().into());
        }
        if a.plot_weight_source == 1 {
            p.insert("Print width (mm)".into(), if a.plot_weight < 0.0 { "no print".to_string() } else { a.plot_weight.to_string() }.into());
        }
        if a.plot_color_source == 1 {
            let c = a.plot_color;
            p.insert("Print colour".into(), format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]).into());
        }
        for (key, value) in user {
            let key = if p.contains_key(key) { format!("{key} (user text)") } else { key.clone() };
            p.insert(key, value.clone().into());
        }
        serde_json::Value::Object(p).to_string()
    }

    fn run(&mut self) {
        let root = DMat4::from_scale(DVec3::splat(self.file.meters));
        let file = self.file;
        // Hidden objects use the remaining drawing budget and do not choose the origin before
        // visible geometry, even when they occur first in the file.
        let objects = file.objects.iter().filter(|o| o.attributes.visible && o.attributes.mode != 1)
            .chain(file.objects.iter().filter(|o| !o.attributes.visible || o.attributes.mode == 1));
        for object in objects {
            let a = &object.attributes;
            if a.mode == 3 {
                continue; // block definition geometry, drawn by its instances
            }
            if a.space == 2 {
                self.page_object(object);
                continue;
            }
            // hidden objects (Hide, or hidden by mode) are read too, onto hidden layers of their
            // own, so that they can be shown
            self.hiding = !a.visible || a.mode == 1;
            let id = self.next_id;
            self.next_id += 1;
            match &object.geometry {
                Geometry::Skipped(why) => *self.skipped.entry(why).or_default() += 1,
                Geometry::Instance { definition, xform } => {
                    let name = self.blocks.get(definition).map(|&k| file.blocks[k].name.clone()).unwrap_or_default();
                    let props = self.props(a, "Block instance", Some(&name), &object.user);
                    let off = (!self.layer_shown(a.layer)).then_some(a.layer);
                    let at = Placement { xform: root * *xform, parent: self.paint(a, None), off };
                    let mut first = Some(props);
                    self.cut = false;
                    let drawn = self.instance(*definition, at, id, &mut first, 1);
                    if self.cut {
                        *self.skipped.entry("block instances cut short (too many parts)").or_default() += 1;
                    }
                    *if drawn { self.drawn.entry("block instances") } else { self.skipped.entry("empty block instances") }.or_default() += 1;
                    self.hidden_objects += usize::from(drawn && self.hiding);
                }
                geometry => {
                    let kind = match geometry {
                        Geometry::Meshes(_, kind) | Geometry::Points { kind, .. } | Geometry::Lines(_, kind) | Geometry::Drawing { kind, .. } => *kind,
                        Geometry::ClippingPlane(_) => "Clipping plane",
                        _ => "",
                    };
                    let props = match geometry {
                        Geometry::ClippingPlane(p) => {
                            let user: Vec<_> = self.clip_props(p).into_iter().chain(object.user.iter().cloned()).collect();
                            self.props(a, kind, None, &user)
                        }
                        _ => self.props(a, kind, None, &object.user),
                    };
                    let color = self.paint(a, None).rgba();
                    let mut first = Some(props);
                    if self.draw(geometry, a.layer, root, color, id, &mut first) {
                        *self.drawn.entry(plural(kind)).or_default() += 1;
                        self.hidden_objects += usize::from(self.hiding);
                        // a text dot: its text on a label at its point, as Rhino draws it
                        if let (Geometry::Points { points, .. }, Some((_, text))) = (geometry, object.user.iter().find(|(k, _)| k == "Text")) {
                            if points.len() >= 24 {
                                let f = |k: usize| f64::from_le_bytes(points[8 * k..8 * k + 8].try_into().unwrap());
                                let at = root.transform_point3(DVec3::new(f(0), f(1), f(2))) - self.origin(None);
                                let layer = self.viewer_layer(a.layer, true).name.clone();
                                if at.is_finite() && !text.is_empty() {
                                    self.dots.push(ModelDot { at: at.as_vec3().to_array(), text: text.clone(), color: [color[0], color[1], color[2]], layer });
                                }
                            }
                        }
                    }
                }
            }
        }
        for light in &file.lights {
            self.light(light, root);
        }
    }

    /// A light as an element: a small cross where it is, and where it shines a line (a spot's cone
    /// axis, a directional light's direction) or its shape (the line or rectangle of a linear or
    /// rectangular light), in its colour, with its values as properties. Lights that move with
    /// the camera and ambient light have no place in the model and are counted.
    fn light(&mut self, light: &threedm_read::Light, root: DMat4) {
        use threedm_read::LightKind;
        if light.camera {
            *self.skipped.entry("lights that move with the camera").or_default() += 1;
            return;
        }
        let p = light.location;
        let mut lines: Vec<Vec<DVec3>> = match light.kind {
            LightKind::Ambient | LightKind::Unknown => {
                *self.skipped.entry("ambient lights (no place)").or_default() += 1;
                return;
            }
            LightKind::Point => Vec::new(),
            LightKind::Spot | LightKind::Directional => vec![vec![p, p + light.direction]],
            LightKind::Linear => vec![vec![p, p + light.length]],
            LightKind::Rectangular => vec![vec![p, p + light.length, p + light.length + light.width, p + light.width, p]],
        };
        if !p.is_finite() {
            *self.skipped.entry("lights that could not be read").or_default() += 1;
            return;
        }
        let a = Attributes { id: light.id, name: light.name.clone(), layer: light.layer, visible: light.visible, ..Attributes::default() };
        let c = light.diffuse;
        let mut values = vec![
            ("Light".to_string(), format!("{:?}", light.kind)),
            ("On".to_string(), if light.on { "yes" } else { "no" }.to_string()),
            ("Intensity".to_string(), format!("{}", light.intensity)),
            ("Colour".to_string(), format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])),
        ];
        if light.kind == LightKind::Spot {
            values.push(("Spot angle (degrees)".into(), format!("{}", light.spot_angle)));
            values.push(("Hot spot".into(), format!("{}", light.hotspot)));
        }
        if light.watts > 0.0 {
            values.push(("Watts".into(), format!("{}", light.watts)));
        }
        let props = self.props(&a, "Light", None, &values);
        let id = self.next_id;
        self.next_id += 1;
        self.hiding = !light.visible;
        let color: Rgba = [c[0], c[1], c[2], 255];
        // a cross of 20 cm where it is
        let r = 0.1 / self.file.meters;
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            lines.push(vec![p - axis * r, p + axis * r]);
        }
        let mut first = Some(props);
        if self.draw(&Geometry::Lines(lines, "Light"), light.layer, root, color, id, &mut first) {
            *self.drawn.entry("lights").or_default() += 1;
            self.hidden_objects += usize::from(self.hiding);
        }
        self.hiding = false;
    }

    /// Draws the objects of a block definition, placed by `at`, as part of element `id`.
    fn instance(&mut self, definition: Uuid, at: Placement<'f>, id: u64, props: &mut Option<String>, depth: usize) -> bool {
        if depth > MAX_BLOCK_DEPTH {
            *self.skipped.entry("blocks nested too deep").or_default() += 1;
            return false;
        }
        let Some(&k) = self.blocks.get(&definition) else { return false };
        if !self.expanding.insert(definition) {
            *self.skipped.entry("blocks that contain themselves").or_default() += 1;
            return false;
        }
        let file = self.file;
        let mut drawn = false;
        for uuid in &file.blocks[k].objects {
            if self.parts >= MAX_BLOCK_PARTS {
                self.cut = true;
                break;
            }
            self.parts += 1;
            let Some(&o) = self.objects.get(uuid) else { continue };
            let object = &file.objects[o];
            let a = &object.attributes;
            if !a.visible {
                continue;
            }
            let paint = self.paint(a, Some(at.parent));
            drawn |= match &object.geometry {
                Geometry::Instance { definition, xform: inner } => {
                    let off = at.off.or_else(|| (!self.layer_shown(a.layer)).then_some(a.layer));
                    self.instance(*definition, Placement { xform: at.xform * *inner, parent: paint, off }, id, props, depth + 1)
                }
                geometry => self.draw(geometry, at.off.unwrap_or(a.layer), at.xform, paint.rgba(), id, props),
            };
        }
        self.expanding.remove(&definition);
        drawn
    }

    /// The local origin, taken from the first point drawn (`first`): that point in whole metres
    /// when it is far from zero, as the point cloud readers do, so that survey coordinates keep
    /// their precision in f32.
    fn origin(&mut self, first: Option<DVec3>) -> DVec3 {
        match first {
            Some(p) => *self.origin.get_or_insert_with(|| DVec3::from(super::pointcloud::origin_for(p.to_array()))),
            None => self.origin.unwrap_or(DVec3::ZERO),
        }
    }

    /// Adds meshes or points to the layer of `layer`; the first part drawn carries the props.
    fn draw(&mut self, geometry: &Geometry<'_>, layer: i32, xform: DMat4, color: Rgba, id: u64, props: &mut Option<String>) -> bool {
        let color = ink(geometry, color);
        match geometry {
            Geometry::Meshes(meshes, _) => {
                // the meshes within the triangle and vertex limits
                let fits: Vec<&Mesh> = meshes
                    .iter()
                    .filter(|m| {
                        let vertices = if m.normals.is_some() { m.positions.len() } else { 3 * m.triangles };
                        let fits = self.triangles + m.triangles <= MAX_TRIANGLES && self.vertices + vertices <= MAX_DRAWN_VERTICES;
                        if fits {
                            self.triangles += m.triangles;
                            self.vertices += vertices;
                        }
                        fits
                    })
                    .collect();
                if fits.len() < meshes.len() {
                    *self.skipped.entry("objects beyond the triangle limit").or_default() += 1;
                }
                let first = fits.iter().flat_map(|m| &m.positions).map(|p| xform.transform_point3(DVec3::from(p.map(f64::from)))).find(|p| p.is_finite());
                let origin = self.origin(first);
                let target = self.viewer_layer(layer, false);
                let start = target.indices.len() as u32;
                for mesh in fits {
                    add_mesh(target, mesh, xform, origin, color);
                }
                let count = target.indices.len() as u32 - start;
                if count == 0 {
                    return false;
                }
                target.elements.push((id, start, count));
                if let Some(p) = props.take() {
                    target.props.push((id, p));
                }
                if meshes.iter().any(|m| m.computed) {
                    self.meshed.insert(meshes.as_ptr() as usize);
                }
                true
            }
            Geometry::Lines(polylines, _) => {
                let first = polylines.iter().flatten().map(|p| xform.transform_point3(*p)).find(|p| p.is_finite());
                let origin = self.origin(first);
                let target = self.viewer_layer(layer, false);
                let before = target.lines.len();
                for line in polylines {
                    let points: Vec<DVec3> = line.iter().map(|p| xform.transform_point3(*p) - origin).collect();
                    if points.len() < 2 || points.iter().any(|p| !p.is_finite()) {
                        continue;
                    }
                    let base = (target.positions.len() / 3) as u32;
                    for p in &points {
                        target.positions.extend(p.to_array().map(|v| v as f32));
                        target.normals.extend([0.0; 3]);
                    }
                    target.colors.get_or_insert_with(Vec::new).extend(std::iter::repeat_n(color, points.len()));
                    target.lines.extend((0..points.len() as u32 - 1).flat_map(|k| [base + k, base + k + 1]));
                }
                let count = (target.lines.len() - before) as u32;
                if count == 0 {
                    return false;
                }
                target.line_elements.push((id, before as u32, count));
                if let Some(p) = props.take() {
                    target.props.push((id, p));
                }
                true
            }
            Geometry::Points { points, colors, .. } => {
                let count = points.len() / 24;
                if count == 0 {
                    return false;
                }
                if self.kept >= super::pointcloud::MAX_POINTS {
                    *self.skipped.entry("point objects beyond the point limit").or_default() += 1;
                    return false;
                }
                let point = |k: usize| {
                    let f = |i: usize| f64::from_le_bytes(points[24 * k + 8 * i..24 * k + 8 * i + 8].try_into().unwrap());
                    xform.transform_point3(DVec3::new(f(0), f(1), f(2)))
                };
                let origin = self.origin((0..count).map(point).find(|p| p.is_finite()));
                // thinned out while drawing: only every stride-th point of the file is converted
                let (stride, mut seen, mut kept) = (self.stride, self.seen, self.kept);
                let target = self.viewer_layer(layer, true);
                for k in 0..count {
                    let keep = seen % stride == 0;
                    seen += 1;
                    if !keep {
                        continue;
                    }
                    if kept >= super::pointcloud::MAX_POINTS {
                        break;
                    }
                    let p = point(k);
                    if !p.is_finite() {
                        continue;
                    }
                    target.positions.extend((p - origin).to_array().map(|v| v as f32));
                    let c = colors.map_or(color, |c| [c[4 * k], c[4 * k + 1], c[4 * k + 2], 255]);
                    target.colors.get_or_insert_with(Vec::new).push(c);
                    kept += 1;
                }
                (self.seen, self.kept) = (seen, kept);
                true
            }
            Geometry::Drawing { lines, meshes, kind } => {
                // dimensions and leaders: their lines, and their arrowheads and text, as one element
                let drew_lines = self.draw(&Geometry::Lines(lines.clone(), kind), layer, xform, color, id, props);
                let drew_meshes = self.draw(&Geometry::Meshes(meshes.clone(), kind), layer, xform, color, id, props);
                drew_lines || drew_meshes
            }
            Geometry::ClippingPlane(p) => {
                // its rectangle, as Rhino draws it
                let ring = p.corners.iter().chain(&p.corners[..1]).copied().collect();
                self.draw(&Geometry::Lines(vec![ring], "Clipping plane"), layer, xform, color, id, props)
            }
            _ => false,
        }
    }

    /// The views saved by name, as saved 3D views with their camera (display coordinates).
    fn views(&self) -> Vec<SavedView> {
        let origin = self.origin.unwrap_or(DVec3::ZERO);
        self.file
            .named_views
            .iter()
            .filter(|v| v.direction != DVec3::ZERO && v.direction.is_finite() && v.location.is_finite())
            .map(|v| SavedView {
                name: v.name.clone(),
                kind: ViewKind::ThreeD,
                camera: Some(ViewCamera {
                    eye: (v.location * self.file.meters - origin).as_vec3().to_array(),
                    forward: v.direction.as_vec3().to_array(),
                    perspective: v.perspective,
                    fov_y: (v.perspective && v.fov_y.is_finite() && v.fov_y > 0.0).then_some(v.fov_y as f32),
                }),
                clip: None,
                plan: None,
                level: None,
                folder: Vec::new(),
                shadows: None, style: None,
                drawing: None,
            })
            .collect()
    }

    fn finish(mut self) -> (Vec<Layer>, Vec<(String, String)>, Option<SectionPlane>, Vec<SavedView>, Vec<Sheet>, Vec<ModelDot>) {
        // first the layouts, which count what they hold
        let mut views = self.views();
        let sheets = self.sheets(&mut views);
        // the layers of hidden objects last
        let (meshes, points) = (std::mem::take(&mut self.meshes), std::mem::take(&mut self.points));
        let (shown, hidden): (Vec<_>, Vec<_>) = meshes.into_iter().chain(points).partition(|((_, hiding), _)| !hiding);
        let mut layers: Vec<Layer> = shown.into_iter().chain(hidden).map(|(_, l)| l).collect();
        for layer in &mut layers {
            // one colour for the whole layer: no vertex colours
            let base = [0, 1, 2].map(|k| (layer.color[k] * 255.0).round() as u8);
            if layer.colors.as_ref().is_some_and(|c| c.iter().all(|c| c[..3] == base && c[3] == 255)) {
                layer.colors = None;
            }
        }
        let file = self.file;
        let mut info = vec![("Rhino file version".to_string(), version_name(file.versions.archive))];
        if !file.application.is_empty() {
            info.push(("Rhino application".into(), file.application.clone()));
        }
        info.push(("Rhino units".into(), if file.meters == 1.0 { file.unit.to_string() } else { format!("{} (converted to metres)", file.unit) }));
        if let Some(o) = self.origin.filter(|o| *o != DVec3::ZERO) {
            info.push(("Rhino world origin (metres)".into(), format!("{}, {}, {}", o.x, o.y, o.z)));
        }
        if let Some(anchor) = &file.settings.earth_anchor {
            info.extend(georeference(anchor, file.meters, self.origin.unwrap_or(DVec3::ZERO)));
        }
        let list = |m: &BTreeMap<&str, usize>| m.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ");
        if !self.drawn.is_empty() {
            info.push(("Rhino objects drawn".into(), list(&self.drawn)));
        }
        if !self.meshed.is_empty() {
            info.push(("Rhino objects meshed by the viewer".into(), format!("{} (saved without a render mesh)", self.meshed.len())));
        }
        if self.stride > 1 {
            info.push(("Rhino points".into(), format!("{} in the file, every {}th drawn", self.total_points, self.stride)));
        }
        if !self.skipped.is_empty() {
            info.push(("Rhino objects left out".into(), list(&self.skipped)));
        }
        if !file.damaged.is_empty() {
            info.push(("Rhino unreadable records".into(), list(&file.damaged)));
        }
        if self.hidden_objects > 0 {
            info.push(("Rhino hidden objects".into(), format!("{} (on hidden layers of their own)", self.hidden_objects)));
        }

        let (section, clipping) = self.section();
        if clipping > 0 {
            let how = match (section.is_some(), clipping) {
                (true, 1) => "1, the section plane".to_string(),
                (true, n) => format!("{n}, the first the section plane"),
                (false, n) => format!("{n}, not cut (to a depth or of some objects only)"),
            };
            info.push(("Rhino clipping planes of the perspective view".into(), how));
        }
        let dots = std::mem::take(&mut self.dots);
        (layers, info, section, views, sheets, dots)
    }
}

/// Black, Rhino's colour for the default layer, draws in the viewer's grey.
fn display(c: Rgba) -> Rgba {
    if c[..3] == [0, 0, 0] {
        let g = DEFAULT_COLOR.map(|v| (v * 255.0).round() as u8);
        [g[0], g[1], g[2], c[3]]
    } else {
        c
    }
}

/// Curves, texts, dimensions and leaders in black (Rhino's default colour) draw dark, as ink,
/// rather than in the viewer's grey for surfaces, which hardly shows lines and letters.
fn ink(geometry: &Geometry<'_>, color: Rgba) -> Rgba {
    let drafting = match geometry {
        Geometry::Lines(..) | Geometry::Drawing { .. } => true,
        Geometry::Meshes(_, kind) => *kind == "Text",
        _ => false,
    };
    if drafting && color[..3] == display([0, 0, 0, 255])[..3] {
        [38, 38, 38, color[3]]
    } else {
        color
    }
}

fn plural(kind: &str) -> &'static str {
    match kind {
        "Mesh" => "meshes",
        "Surface" => "surfaces",
        "Polysurface" => "polysurfaces",
        "Extrusion" => "extrusions",
        "Point cloud" => "point clouds",
        "Point" => "points",
        "SubD" => "SubD objects",
        "Curve" => "curves",
        "Hatch" => "hatches",
        "Text" => "texts",
        "Dimension" => "dimensions",
        "Leader" => "leaders",
        "Center mark" => "center marks",
        "Text dot" => "text dots",
        "Clipping plane" => "clipping planes",
        "Light" => "lights",
        _ => "objects",
    }
}

fn version_name(archive: u32) -> String {
    let rhino = match archive {
        2..=5 => archive,
        v => v / 10,
    };
    format!("Rhino {rhino} (archive version {archive})")
}

/// Adds the triangles of a mesh, transformed and moved by `-origin`, with its normals (or flat
/// ones) and colours.
fn add_mesh(layer: &mut Layer, mesh: &Mesh, xform: DMat4, origin: DVec3, color: Rgba) {
    let n = mesh.positions.len() as u32;
    let normal_matrix = DMat3::from_mat4(xform).inverse().transpose();
    let mirrored = xform.determinant() < 0.0;
    let color = mesh.color.map_or(color, opaque);
    // in f64 up to the local origin, so that survey coordinates keep their precision
    let point = |i: u32| xform.transform_point3(DVec3::from(mesh.positions[i as usize].map(f64::from))) - origin;
    let vertex_color = |i: u32| mesh.colors.as_ref().map_or(color, |c| {
        let c = c[i as usize];
        [c[0], c[1], c[2], 255 - c[3]]
    });
    let colors = layer.colors.get_or_insert_with(Vec::new);
    let mut triangles = Vec::with_capacity(2 * mesh.faces.len());
    for f in &mesh.faces {
        if f.iter().any(|&i| i >= n) {
            continue;
        }
        if f[2] == f[3] {
            triangles.push([f[0], f[1], f[2]]);
            continue;
        }
        // a quad splits along its shorter diagonal, as Rhino draws it (a bent quad differs)
        let d = |a: u32, b: u32| (DVec3::from(mesh.positions[a as usize].map(f64::from)) - DVec3::from(mesh.positions[b as usize].map(f64::from))).length_squared();
        if d(f[0], f[2]) <= d(f[1], f[3]) {
            triangles.extend([[f[0], f[1], f[2]], [f[0], f[2], f[3]]]);
        } else {
            triangles.extend([[f[0], f[1], f[3]], [f[1], f[2], f[3]]]);
        }
    }
    if let Some(normals) = &mesh.normals {
        // shared vertices with the file's normals
        let base = layer.positions.len() as u32 / 3;
        for i in 0..n {
            layer.positions.extend(point(i).to_array().map(|v| v as f32));
            // the inverse transpose keeps normals outward under a mirroring transform too
            let normal = (normal_matrix * DVec3::from(normals[i as usize].map(f64::from))).normalize_or_zero();
            layer.normals.extend(normal.to_array().map(|v| v as f32));
            colors.push(vertex_color(i));
        }
        for t in triangles {
            let (b, c) = if mirrored { (t[2], t[1]) } else { (t[1], t[2]) };
            layer.indices.extend([base + t[0], base + b, base + c]);
        }
    } else {
        // flat shaded
        for t in triangles {
            let order = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
            let p = order.map(|k| point(t[k]));
            let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            let base = layer.positions.len() as u32 / 3;
            for (k, &corner) in order.iter().enumerate() {
                layer.positions.extend(p[k].to_array().map(|v| v as f32));
                layer.normals.extend(normal.to_array().map(|v| v as f32));
                colors.push(vertex_color(t[corner]));
            }
            layer.indices.extend([base, base + 1, base + 2]);
        }
    }
}

/// Texts in the font the file names, from the system's fonts (the desktop app): none on the web.
fn system_font_resolver() -> Option<fn(&threedm_read::Font) -> Option<&'static [u8]>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Some(system_fonts::font)
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// The fonts of the system by family and style, found once; each loaded when a text asks for it
/// and kept for the rest of the run.
#[cfg(not(target_arch = "wasm32"))]
mod system_fonts {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    /// (family in lower case, bold, italic) → file and face index.
    type Index = HashMap<(String, bool, bool), (PathBuf, u32)>;

    fn folders() -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(windows) = std::env::var_os("WINDIR") {
            out.push(PathBuf::from(windows).join("Fonts"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            out.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
        }
        out.extend(["/usr/share/fonts", "/usr/local/share/fonts", "/Library/Fonts", "/System/Library/Fonts"].map(PathBuf::from));
        if let Some(home) = std::env::var_os("HOME") {
            out.push(PathBuf::from(&home).join(".fonts"));
            out.push(PathBuf::from(&home).join("Library").join("Fonts"));
        }
        out
    }

    fn files(dir: &std::path::Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 3 {
                files(&p, depth + 1, out);
            } else if p.extension().is_some_and(|x| ["ttf", "otf", "ttc"].iter().any(|t| x.eq_ignore_ascii_case(t))) {
                out.push(p);
            }
        }
    }

    fn index() -> &'static Index {
        static INDEX: OnceLock<Index> = OnceLock::new();
        INDEX.get_or_init(|| {
            let mut map = Index::new();
            let mut paths = Vec::new();
            for dir in folders() {
                files(&dir, 0, &mut paths);
            }
            for path in paths {
                // large fonts (East Asian scripts) are left out of the search: reading them all
                // would take long
                if std::fs::metadata(&path).map_or(true, |m| m.len() > 20_000_000) {
                    continue;
                }
                let Ok(data) = std::fs::read(&path) else { continue };
                let faces = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
                for k in 0..faces {
                    let Ok(face) = ttf_parser::Face::parse(&data, k) else { continue };
                    let family = face
                        .names()
                        .into_iter()
                        .filter(|n| n.name_id == ttf_parser::name_id::FAMILY || n.name_id == ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
                        .find_map(|n| n.to_string());
                    let Some(family) = family else { continue };
                    let key = (family.to_lowercase(), face.is_bold(), face.is_italic());
                    map.entry(key).or_insert((path.clone(), k));
                }
            }
            map
        })
    }

    /// The font file of a family in a style: that style, else its regular face.
    pub(super) fn font(font: &threedm_read::Font) -> Option<&'static [u8]> {
        static LOADED: OnceLock<Mutex<HashMap<PathBuf, Option<&'static [u8]>>>> = OnceLock::new();
        let family = font.family.trim().to_lowercase();
        if family.is_empty() {
            return None;
        }
        let index = index();
        let (path, face) = index.get(&(family.clone(), font.bold, font.italic)).or_else(|| index.get(&(family, false, false)))?;
        if *face != 0 {
            // a face of a collection: the setter takes the first face of what it is given
            return None;
        }
        let mut loaded = LOADED.get_or_init(Default::default).lock().ok()?;
        *loaded.entry(path.clone()).or_insert_with(|| std::fs::read(path).ok().map(|d| &*Box::leak(d.into_boxed_slice())))
    }
}

/// The georeference of the scene's origin from the file's earth anchor point: the latitude and
/// longitude of a point of the model, and which way north is in it. In the Netherlands as a map
/// conversion to RD New (EPSG:28992): the eastings, northings and height of the scene's origin
/// (the Rhino origin, or the local origin a model far from zero moves to) and how the model is
/// turned on the grid; elsewhere its latitude and longitude.
fn georeference(anchor: &threedm_read::EarthAnchor, meters: f64, origin: DVec3) -> Vec<(String, String)> {
    let (lat, lon) = (anchor.latitude, anchor.longitude);
    if !(lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0) || (lat == 0.0 && lon == 0.0) {
        return Vec::new();
    }
    // the model turned by `turn` on the grid: its north at (sin, cos) of it in the model
    let north = anchor.model_north;
    let turn = if north.x.hypot(north.y) > 1e-12 { north.x.atan2(north.y) } else { 0.0 };
    let d = origin - anchor.model_point * meters;
    let (east, northward) = (d.x * turn.cos() - d.y * turn.sin(), d.x * turn.sin() + d.y * turn.cos());
    let height = anchor.elevation + d.z;
    let mut out = Vec::new();
    if !anchor.name.is_empty() {
        out.push(("Georeference name".to_string(), anchor.name.clone()));
    }
    let rd = bim_gis::LatLon::new(lat, lon).to_rd();
    if rd.valid() {
        let at = bim_gis::Rd::new(rd.x + east, rd.y + northward);
        let place = at.to_wgs84();
        out.push(("Georeference coordinate system".into(), "EPSG:28992".into()));
        out.push(("Georeference eastings, northings (m)".into(), format!("{:.3}, {:.3}", at.x, at.y)));
        out.push(("Georeference height (m)".into(), format!("{height:.3}")));
        out.push(("Georeference rotation (degrees)".into(), format!("{:.4}", turn.to_degrees())));
        out.push(("Georeference latitude, longitude".into(), format!("{:.6}, {:.6}", place.lat, place.lon)));
    } else {
        out.push(("Georeference latitude, longitude".into(), format!("{lat:.6}, {lon:.6}")));
        out.push(("Georeference height (m)".into(), format!("{:.3}", anchor.elevation)));
    }
    out
}

fn convert(file: &File<'_>) -> (Vec<Layer>, Vec<(String, String)>, Option<SectionPlane>, Vec<SavedView>, Vec<Sheet>, Vec<ModelDot>) {
    let mut scene = Scene::new(file);
    scene.run();
    scene.finish()
}

#[cfg(test)]
pub(super) mod tests;
