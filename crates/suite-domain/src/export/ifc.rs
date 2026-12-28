//! IFC 4 (ISO 16739-1:2018, ADD2 TC1) or IFC 4x3 (ISO 16739-1:2024, IFC4X3_ADD2) as a STEP
//! physical file (ISO 10303-21), for every model the viewer opens. Written by the viewer itself,
//! without an IFC library.
//!
//! - The two schemas differ in what this writer writes in three places only: IFC 4x3 point lists
//!   have a `TagList` (written empty), an IfcAnnotation has a `PredefinedType`, and the header
//!   names the schema (`IFC4X3_ADD2`) and its Reference View.
//!
//! - Spatial structure: project, site, building and one storey per level of the model (Revit),
//!   else one storey; each element is contained in its level, or the storey it stands on.
//! - One IFC element per element of the model (Revit elements, Tekla parts, SketchUp components,
//!   glTF nodes) and one per layer for geometry outside elements (OBJ objects, STL, PLY). The
//!   class follows the Revit category, the Tekla part name or the Archicad or Vectorworks element (IfcWall,
//!   IfcSlab, IfcBeam, ...); anything else is an IfcBuildingElementProxy.
//! - Archicad openings (already cut from their walls) are left out; Archicad library objects,
//!   drawn as boxes of any kind, are IfcBuildingElementProxy; Archicad meshes are
//!   IfcGeographicElement (terrain), and zones IfcSpace, part of their storey (IfcRelAggregates).
//! - Body: one IfcTriangulatedFaceSet per colour, relative to the element's placement, welded,
//!   without degenerate triangles, `Closed` when every edge joins two triangles, styled with one
//!   shared IfcSurfaceStyle per colour.
//! - Curves (Rhino curves, hatch lines, dimensions and leaders): an IfcIndexedPolyCurve per
//!   polyline in an 'Annotation' representation, styled with an IfcCurveStyle. An element of
//!   curves only, and Rhino's texts, hatches, dimensions and leaders, are IfcAnnotation.
//! - The element's properties as one property set named after the source format, its materials
//!   as IfcMaterial (one) or IfcMaterialConstituentSet (several), the model's layers as
//!   IfcPresentationLayerAssignment.
//! - A modelled element has the class of its definition (IfcWall, IfcSlab, IfcBeam, ...). A wall
//!   or slab with a build-up has its layers as an IfcMaterialLayerSet (each layer its material,
//!   its thickness, and `IsVentilated` for a cavity), named after its type, through an
//!   IfcMaterialLayerSetUsage: a wall's along its axis, centred on it; a slab's from its top down.
//! - Of a modelled element the writer also knows its definition (`super::ifc_modelled`): a wall,
//!   a level slab or a member that is one profile extruded, as shown, is an IfcExtrudedAreaSolid
//!   ('SweptSolid') instead of triangles; each opening of a wall is an IfcOpeningElement that
//!   voids it (IfcRelVoidsElement), filled by the door or window standing in it
//!   (IfcRelFillsElement). The grid lines are an IfcGrid of the lowest storey, when they run two
//!   ways (it has two sets of axes).
//! - An element read from an IFC file is written as what it was: its class, kind, GlobalId, type
//!   and property sets (`read`), and its openings as openings of what they void. A class the
//!   schema written does not have is a proxy that names it.
//! - The type of an element (a build-up, a profile, a Revit family type) is an IfcTypeObject of its
//!   class, with the layer set or the profile set it is made of; the sizes a modelled element is
//!   defined by are its base quantities (`types`).
//! - Bars in the concrete of an element are an IfcReinforcingBar beside it, not part of its body.
//! - GlobalIds: that of the file an element was read from, else that of its node in the project
//!   file, which stays when the project is saved under another name; the others are derived from
//!   the file name and what they belong to, so saving again gives the same ids.
//! - Units: metres. OBJ, STL and PLY carry no unit; such a model larger than 500 units is taken to
//!   be in millimetres.

mod classes;
pub(super) mod read;
mod types;

use crate::document::Document;
use crate::loaders::ifc_facts::Class;
use crate::model::Model;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

/// The IFC schema a `.ifc` is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Schema {
    /// IFC 4 ADD2 TC1, what a `.ifc` is unless IFC 4x3 is asked for.
    #[default]
    Ifc4,
    /// IFC 4x3 ADD2, the current ISO 16739-1.
    Ifc4x3,
}

impl Schema {
    /// Its name in the file header.
    fn step(self) -> &'static str {
        match self {
            Schema::Ifc4 => "IFC4",
            Schema::Ifc4x3 => "IFC4X3_ADD2",
        }
    }

    /// Its name for people: "IFC 4", "IFC 4x3".
    pub fn label(self) -> &'static str {
        match self {
            Schema::Ifc4 => "IFC 4",
            Schema::Ifc4x3 => "IFC 4x3",
        }
    }

    /// The schema a name gives: IFC4, IFC4X3, IFC4X3_ADD2, 4x3 (any case, with or without a space).
    pub fn parse(name: &str) -> Option<Schema> {
        let n: String = name.chars().filter(|c| !c.is_whitespace() && *c != '.').collect::<String>().to_uppercase();
        match n.trim_start_matches("IFC") {
            "4" | "4ADD2" | "4ADD2TC1" => Some(Schema::Ifc4),
            "4X3" | "4X3ADD2" | "4X3_ADD2" => Some(Schema::Ifc4x3),
            _ => None,
        }
    }
}

/// IFC 4 for a `.ifc`.
pub struct IfcWriter;

/// IFC 4x3 for a `.ifc`, when that is asked for (File > Export IFC 4x3, `save_file` with a schema).
pub struct Ifc4x3Writer;

impl super::Writer for IfcWriter {
    fn name(&self) -> &'static str {
        "IFC 4"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["ifc"]
    }

    fn mime(&self) -> &'static str {
        "application/x-step"
    }

    fn write(&self, model: &Model, document: &Document, file_name: &str, mut out: &mut dyn Write) -> io::Result<()> {
        write(model, document, file_name, &mut out)
    }
}

impl super::Writer for Ifc4x3Writer {
    fn name(&self) -> &'static str {
        "IFC 4x3"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["ifc"]
    }

    fn mime(&self) -> &'static str {
        "application/x-step"
    }

    fn write(&self, model: &Model, document: &Document, file_name: &str, mut out: &mut dyn Write) -> io::Result<()> {
        write_schema(model, document, file_name, Schema::Ifc4x3, &mut out)
    }
}

/// Length unit and coordinate resolution of the file.
#[derive(Clone, Copy)]
struct Units {
    millimetres: bool,
    /// Decimals written for coordinates: 0.01 mm, finer for a small model (a millionth of its
    /// size), so that its thin parts keep their triangles.
    decimals: u32,
    /// One millimetre in quantised coordinates.
    mm: i64,
}

impl Units {
    fn of(model: &Model) -> Self {
        let unitless = matches!(model.format.as_str(), "OBJ" | "STL" | "PLY");
        if unitless && model.bounds.is_valid() && model.bounds.size().iter().any(|&s| s > 500.0) {
            return Units { millimetres: true, decimals: 2, mm: 100 };
        }
        // metres: to 0.01 mm, or a millionth of the model's size when that is smaller
        let size = if model.bounds.is_valid() { model.bounds.size().iter().fold(0.0f64, |m, &s| m.max(s as f64)) } else { 0.0 };
        let decimals = if size > 0.0 && size.is_finite() { ((-(size * 1e-6).log10()).ceil() as i64).clamp(5, 9) as u32 } else { 5 };
        Units { millimetres: false, decimals, mm: 10i64.pow(decimals - 3) }
    }

    /// Quantised coordinate of a model value.
    fn quantise(&self, v: f64) -> i64 {
        (v * 10f64.powi(self.decimals as i32)).round() as i64
    }
}

/// What an IFC element is made from: an element of the model, or a layer's geometry outside
/// elements.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Element(u64),
    Layer(String),
    /// An assembly of an element (a prefab unit of a framed system): the element and its number.
    Assembly(u64, u32),
    /// The reinforcing bars in the concrete of an element, drawn on a layer of their own.
    Bars(u64),
    /// The fire stop in a sleeve or an opening, drawn on a layer of its own.
    Stop(u64),
    /// A part of a connection (a plate, a bolt, a weld): the connection and its place in it.
    Piece(u64, usize),
}

/// An element to write: its key and where it is drawn (layer, first index, index count).
struct Product {
    key: Key,
    ranges: Vec<(usize, u32, u32)>,
    /// Where its curves are drawn (layer, first index into `lines`, index count).
    lines: Vec<(usize, u32, u32)>,
    /// The layer it is drawn in first, for its presentation layer.
    layer: String,
}

/// The layer of the elements that a layer of parts is of ("IfcCurtainWall › IfcPlate": the first);
/// any other layer's own name.
pub(super) fn whole_layer(name: &str) -> &str {
    match name.split_once(" › ") {
        Some((whole, part)) if whole.ends_with("IfcCurtainWall") && part.starts_with("Ifc") => whole,
        _ => name,
    }
}

/// A layer's name without the " (part n/m)" of a split layer.
fn base_layer_name(name: &str) -> &str {
    crate::model::unsplit_layer(whole_layer(name))
}

/// Whether the triangles in `ranges` (as those of a [`Product`]) lie over or under point `at`, seen
/// from above.
fn covers(model: &Model, ranges: &[(usize, u32, u32)], at: [f64; 2]) -> bool {
    let at = glam::DVec2::from(at);
    ranges.iter().any(|&(li, first, count)| {
        let layer = &model.layers[li];
        let corner = |i: &u32| Some(glam::DVec2::new(*layer.positions.get(3 * *i as usize)? as f64, *layer.positions.get(3 * *i as usize + 1)? as f64));
        layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]).chunks_exact(3).any(|t| {
            let (Some(a), Some(b), Some(c)) = (corner(&t[0]), corner(&t[1]), corner(&t[2])) else { return false };
            let area = (b - a).perp_dot(c - a);
            // (one that stands upright covers nothing; on an edge between two is in both)
            let sides = [(b - a).perp_dot(at - a), (c - b).perp_dot(at - b), (a - c).perp_dot(at - c)].map(|s| s * area.signum());
            area.abs() > 1e-6 && sides.iter().all(|s| *s >= -1e-6)
        })
    })
}

/// The elements of a model in drawing order, plus one per layer for its triangles outside
/// elements.
fn products(model: &Model) -> Vec<Product> {
    let mut out: Vec<Product> = Vec::new();
    let mut at: HashMap<Key, usize> = HashMap::new();
    let mut add = |key: Key, range: (usize, u32, u32), layer: &str, curve: bool| {
        if range.2 < if curve { 2 } else { 3 } {
            return;
        }
        let i = *at.entry(key.clone()).or_insert_with(|| {
            out.push(Product { key, ranges: Vec::new(), lines: Vec::new(), layer: layer.to_string() });
            out.len() - 1
        });
        if curve {
            out[i].lines.push(range);
        } else {
            out[i].ranges.push(range);
        }
    };

    for (li, layer) in model.layers.iter().enumerate() {
        // Archicad openings are already cut from their walls. An IfcOpeningElement would need
        // IfcRelVoidsElement and no storey, which this writer does not write: left out.
        if model.format == "Archicad" && layer.name == "Openings" {
            continue;
        }
        let name = base_layer_name(&layer.name);
        // an opening of the Modeller is written with the wall it is in, not as a thing beside it
        // (but for the fire stop in it)
        let stop = layer.name.split_once(" › ").is_some_and(|(_, part)| crate::model::unsplit_layer(part) == bim_core::fire_stop::CLASS);
        if name == "IfcOpeningElement" && !stop && layer.elements.iter().any(|e| model.props.get(&e.0).is_some_and(|p| p.contains(crate::export::ifcx::DEFINITION))) {
            continue;
        }
        let bars = layer.name.split_once(" › ").is_some_and(|(_, part)| crate::model::unsplit_layer(part) == "IfcReinforcingBar");
        let loose = Key::Layer(name.to_string());
        let mut covered = 0u32;
        for &(id, first, count) in &layer.elements {
            if first > covered {
                add(loose.clone(), (li, covered, first - covered), name, false);
            }
            // (a file that was read has them as elements of their own)
            let of = if bars && read::class_of(&model.element_props(id)).is_none() { Key::Bars(id) } else if stop && model.props.get(&id).is_some_and(|p| p.contains(crate::export::ifcx::DEFINITION)) { Key::Stop(id) } else { Key::Element(id) };
            add(of, (li, first, count), name, false);
            // the element's assemblies after it, each with its own part of the element's triangles
            for a in model.project.assemblies_of(li, id).filter(|a| a.first >= first && a.first + a.count <= first + count) {
                add(Key::Assembly(id, a.number), (li, a.first, a.count), name, false);
            }
            covered = covered.max(first + count);
        }
        let len = layer.indices.len() as u32;
        if len > covered {
            add(loose, (li, covered, len - covered), name, false);
        }
        for &(id, first, count) in &layer.line_elements {
            add(Key::Element(id), (li, first, count), name, true);
        }
    }
    // the openings of a file after what they are in, and what stands in them
    out.sort_by_cached_key(|p| matches!(p.key, Key::Element(id) if read::is_opening(&model.element_props(id))));
    out
}

/// The parts of the connection `product` is, each with the triangles of it that are the part's;
/// none for what is no connection of several parts, or when its definition is not what is shown.
fn taken_apart(model: &Model, product: &Product, modelled: &super::ifc_modelled::Modelled) -> Vec<(super::ifc_modelled::Piece, (usize, u32, u32))> {
    let (Key::Element(id), &[(li, first, count)], true) = (&product.key, &product.ranges[..], product.lines.is_empty()) else { return Vec::new() };
    modelled.pieces_drawn(&model.layers[li], *id, first, count).into_iter().map(|(piece, first, count)| (piece, (li, first, count))).collect()
}

/// The name of the material with this `key` in the library of the project; the key as words for
/// one it lacks.
pub(super) fn material_name(model: &Model, key: &str) -> String {
    let own = model.project.types.iter().map(|node| &node["attributes"]).find(|a| a[bim_library::ifcx::MATERIAL]["key"] == key).and_then(|a| a["bsi::ifc::prop::Name"].as_str());
    own.map_or_else(|| {
        let words = key.replace('-', " ");
        words.chars().next().map_or(String::new(), |c| c.to_uppercase().chain(words.chars().skip(1)).collect())
    }, str::to_string)
}

/// Where an element is placed: a point (metres, world), and which way in plan its x axis runs.
/// It stands upright.
#[derive(Clone, Copy, Debug)]
struct Frame {
    origin: glam::DVec3,
    x: glam::DVec2,
}

impl Frame {
    /// A direction of the world in it.
    fn turned(&self, v: glam::DVec3) -> glam::DVec3 {
        glam::DVec3::new(v.truncate().dot(self.x), self.x.perp_dot(v.truncate()), v.z)
    }

    /// A point of the world in it.
    fn local(&self, p: glam::DVec3) -> glam::DVec3 {
        self.turned(p - self.origin)
    }
}

/// An element that is written, for what refers to it.
struct Placed {
    entity: u64,
    storey: usize,
    /// Where it reaches (metres, world).
    reach: (glam::DVec3, glam::DVec3),
    placement: u64,
    frame: Frame,
    /// What the GlobalIds of what belongs to it follow from.
    key: String,
}

/// A storey that is written.
struct Storey {
    entity: u64,
    placement: u64,
    /// Quantised.
    elevation: i64,
    /// What the GlobalIds of its relations follow from.
    key: String,
}

/// One IfcTriangulatedFaceSet under construction: welded points (quantised, relative to the
/// element's placement) and triangles.
#[derive(Default)]
struct FaceSet {
    weld: HashMap<[i64; 3], u32>,
    points: Vec<[i64; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl FaceSet {
    fn point(&mut self, p: [i64; 3]) -> u32 {
        *self.weld.entry(p).or_insert_with(|| {
            self.points.push(p);
            self.points.len() as u32 - 1
        })
    }

    /// Adds a triangle unless it collapsed: two corners on one point, or all three on a line.
    fn triangle(&mut self, t: [[i64; 3]; 3]) {
        let e1 = [0, 1, 2].map(|k| (t[1][k] - t[0][k]) as i128);
        let e2 = [0, 1, 2].map(|k| (t[2][k] - t[0][k]) as i128);
        let cross = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        if cross == [0, 0, 0] {
            return;
        }
        let t = t.map(|p| self.point(p));
        self.triangles.push(t);
    }

    /// Every edge joins exactly two triangles: the set bounds a volume.
    fn closed(&self) -> bool {
        let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(self.triangles.len() * 2);
        for t in &self.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        !edges.is_empty() && edges.values().all(|&n| n == 2)
    }
}

/// An element's body: its placement (quantised, world) and one face set per colour (sRGB8 and
/// alpha).
struct Body {
    origin: [i64; 3],
    sets: Vec<([u8; 4], FaceSet)>,
    /// Polylines (quantised, relative to the placement) and their colours.
    curves: Vec<([u8; 4], Vec<[i64; 3]>)>,
    min_z: f64,
}

impl Body {
    /// The same body relative to `frame` instead of to its corner.
    fn placed(mut self, frame: &Frame, scale: f64) -> Body {
        let origin = self.origin;
        let turned = |p: [i64; 3]| {
            let world = glam::DVec3::from_array([0, 1, 2].map(|k| (origin[k] + p[k]) as f64 / scale));
            frame.local(world).to_array().map(|v| (v * scale).round() as i64)
        };
        for (_, set) in &mut self.sets {
            set.points.iter_mut().for_each(|p| *p = turned(*p));
        }
        for (_, curve) in &mut self.curves {
            curve.iter_mut().for_each(|p| *p = turned(*p));
        }
        self.origin = frame.origin.to_array().map(|v| (v * scale).round() as i64);
        self
    }
}

/// `paint`: one colour for all of it, in place of the model's.
fn body(model: &Model, product: &Product, units: Units, paint: Option<[u8; 4]>) -> Option<Body> {
    // the triangles, quantised (world), with their colour
    let mut tris: Vec<([[i64; 3]; 3], [u8; 4])> = Vec::new();
    for &(li, first, count) in &product.ranges {
        let layer = &model.layers[li];
        let base = layer.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let Some(indices) = layer.indices.get(first as usize..(first + count) as usize) else { continue };
        for t in indices.chunks_exact(3) {
            let Some(corners) = t
                .iter()
                .map(|&i| {
                    let p = layer.positions.get(3 * i as usize..3 * i as usize + 3)?;
                    p.iter().all(|v| v.is_finite()).then(|| [0, 1, 2].map(|k| units.quantise(p[k] as f64)))
                })
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let colour = match (paint, &layer.colors) {
                (Some(p), _) => p,
                (None, Some(c)) => c.get(t[0] as usize).copied().unwrap_or([base[0], base[1], base[2], 255]),
                (None, None) => [base[0], base[1], base[2], 255],
            };
            tris.push(([corners[0], corners[1], corners[2]], colour));
        }
    }
    // the curves: segments joined into polylines where one ends at the next one's start
    let mut curves: Vec<([u8; 4], Vec<[i64; 3]>)> = Vec::new();
    for &(li, first, count) in &product.lines {
        let layer = &model.layers[li];
        let base = layer.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let Some(segments) = layer.lines.get(first as usize..(first + count) as usize) else { continue };
        let point = |i: u32| {
            let p = layer.positions.get(3 * i as usize..3 * i as usize + 3)?;
            p.iter().all(|v| v.is_finite()).then(|| [0, 1, 2].map(|k| units.quantise(p[k] as f64)))
        };
        let mut last: Option<u32> = None;
        for s in segments.chunks_exact(2) {
            let (Some(a), Some(b)) = (point(s[0]), point(s[1])) else {
                last = None;
                continue;
            };
            if last != Some(s[0]) || curves.is_empty() {
                let colour = match &layer.colors {
                    Some(c) => c.get(s[0] as usize).copied().unwrap_or([base[0], base[1], base[2], 255]),
                    None => [base[0], base[1], base[2], 255],
                };
                curves.push((colour, vec![a]));
            }
            curves.last_mut().unwrap().1.push(b);
            last = Some(s[1]);
        }
    }
    let mut min = [i64::MAX; 3];
    for p in tris.iter().flat_map(|(t, _)| t).chain(curves.iter().flat_map(|(_, c)| c)) {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
        }
    }
    // the placement: the lower corner of the element, on whole millimetres
    let origin = min.map(|v| v.div_euclid(units.mm) * units.mm);
    let mut sets: Vec<([u8; 4], FaceSet)> = Vec::new();
    let mut by_colour: HashMap<[u8; 4], usize> = HashMap::new();
    for (t, colour) in tris {
        let i = *by_colour.entry(colour).or_insert_with(|| {
            sets.push((colour, FaceSet::default()));
            sets.len() - 1
        });
        sets[i].1.triangle(t.map(|p| [0, 1, 2].map(|k| p[k] - origin[k])));
    }
    sets.retain(|(_, s)| !s.triangles.is_empty());
    for (_, c) in &mut curves {
        for p in c.iter_mut() {
            *p = [0, 1, 2].map(|k| p[k] - origin[k]);
        }
        c.dedup();
    }
    curves.retain(|(_, c)| c.len() >= 2);
    let min_z = min[2] as f64 / 10f64.powi(units.decimals as i32);
    (!sets.is_empty() || !curves.is_empty()).then_some(Body { origin, sets, curves, min_z })
}

/// The IFC class and predefined type for an element of a Revit category (the viewer's batch
/// names).
fn revit_class(category: &str) -> Option<(&'static str, &'static str)> {
    Some(match category {
        "Walls" => ("IFCWALL", "NOTDEFINED"),
        "Floors" => ("IFCSLAB", "FLOOR"),
        "Pads" => ("IFCSLAB", "BASESLAB"),
        "Ceilings" => ("IFCCOVERING", "CEILING"),
        "Roofs" => ("IFCROOF", "NOTDEFINED"),
        "Stairs" => ("IFCSTAIR", "NOTDEFINED"),
        "Ramps" => ("IFCRAMP", "NOTDEFINED"),
        "Railings" => ("IFCRAILING", "NOTDEFINED"),
        "Doors" => ("IFCDOOR", "DOOR"),
        "Windows" => ("IFCWINDOW", "WINDOW"),
        "Columns" => ("IFCCOLUMN", "NOTDEFINED"),
        "Structural framing" => ("IFCBEAM", "NOTDEFINED"),
        "Structural foundations" => ("IFCFOOTING", "NOTDEFINED"),
        "Curtain panels" => ("IFCPLATE", "CURTAIN_PANEL"),
        "Curtain wall mullions" => ("IFCMEMBER", "MULLION"),
        "Furniture and casework" => ("IFCFURNITURE", "NOTDEFINED"),
        "Plumbing fixtures" => ("IFCSANITARYTERMINAL", "NOTDEFINED"),
        "Lighting fixtures" => ("IFCLIGHTFIXTURE", "NOTDEFINED"),
        "Ducts" => ("IFCDUCTSEGMENT", "NOTDEFINED"),
        "Pipes" => ("IFCPIPESEGMENT", "NOTDEFINED"),
        "Pipe fittings" => ("IFCPIPEFITTING", "NOTDEFINED"),
        "Cable trays and conduits" => ("IFCCABLECARRIERSEGMENT", "NOTDEFINED"),
        "Rebar" => ("IFCREINFORCINGBAR", "NOTDEFINED"),
        "Topography" => ("IFCGEOGRAPHICELEMENT", "TERRAIN"),
        "Planting" => ("IFCGEOGRAPHICELEMENT", "NOTDEFINED"),
        _ => return None,
    })
}

/// How a straight part runs: level, plumb, or inclined (neither).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    Level,
    Plumb,
    Inclined,
}

/// How a body runs: the direction most of its edge length lies along. A profile's side faces each
/// add two edges along its length, and only one (longer) diagonal each, in a direction of its
/// own. `None` without edges.
fn run(body: &Body) -> Option<Run> {
    let mut edges: Vec<[f64; 3]> = Vec::new();
    for (_, set) in &body.sets {
        for t in &set.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (set.points[a as usize], set.points[b as usize]);
                edges.push([0, 1, 2].map(|k| (b[k] - a[k]) as f64));
            }
        }
    }
    let length = |e: &[f64; 3]| (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
    // edge length by direction (to a thousandth, either way along), and the longest edge of each
    let mut by_direction: HashMap<[i32; 3], (f64, usize)> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        let l = length(e);
        if l == 0.0 {
            continue;
        }
        let first = e.iter().copied().find(|c| *c != 0.0).unwrap_or(1.0);
        let d = e.map(|c| (c / l * first.signum() * 1000.0).round() as i32);
        // its longest edge gives a direction most exactly
        let entry = by_direction.entry(d).or_insert((0.0, i));
        entry.0 += l;
        if l > length(&edges[entry.1]) {
            entry.1 = i;
        }
    }
    let mut candidates: Vec<(f64, usize)> = by_direction.into_values().collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    // edge length along a direction: of the edges within about 0.06° of it (so also those just
    // across a thousandth)
    let along = |d: &[f64; 3]| {
        let l = length(d);
        edges
            .iter()
            .filter(|e| {
                let c = [e[1] * d[2] - e[2] * d[1], e[2] * d[0] - e[0] * d[2], e[0] * d[1] - e[1] * d[0]];
                length(&c) <= 1e-3 * l * length(e)
            })
            .map(length)
            .sum::<f64>()
    };
    let axis = candidates.iter().take(4).map(|&(_, i)| &edges[i]).max_by(|a, b| along(a).total_cmp(&along(b)))?;
    let rise = axis[2].abs() / length(axis);
    Some(if rise < 1e-3 {
        Run::Level
    } else if rise > 1.0 - 1e-6 {
        Run::Plumb
    } else {
        Run::Inclined
    })
}

/// The IFC class and predefined type of a Tekla object, as Tekla's own IFC export gives it: by
/// what the file says it is (its `Type`: column, beam, polybeam, contour plate, slab, pad or strip
/// footing, weld, bolt group, rebar), else by its part type, else by its name (COLUMN, BEAM, ...
/// and their Dutch words) and profile. A beam that runs neither level nor plumb is a member (as
/// Tekla exports an inclined beam); a beam of a plate's section stays a beam (Tekla's "flat wide
/// beams as plates" off). Fasteners have no predefined type (`""`, written `$`).
fn tekla_class(name: &str, kind: &str, part_type: &str, profile: &str, run: Option<Run>) -> (&'static str, &'static str) {
    let beam = if run == Some(Run::Inclined) { ("IFCMEMBER", "NOTDEFINED") } else { ("IFCBEAM", "NOTDEFINED") };
    match kind {
        "Column" => return ("IFCCOLUMN", "NOTDEFINED"),
        "Beam" | "Polybeam" => return beam,
        "Contour plate" => return ("IFCPLATE", "NOTDEFINED"),
        "Slab" => return ("IFCSLAB", "NOTDEFINED"),
        "Pad footing" => return ("IFCFOOTING", "PAD_FOOTING"),
        "Strip footing" => return ("IFCFOOTING", "STRIP_FOOTING"),
        "Weld" => return ("IFCFASTENER", ""),
        "Bolt group" => return ("IFCMECHANICALFASTENER", ""),
        "Rebar group" | "Single rebar" => return ("IFCREINFORCINGBAR", "NOTDEFINED"),
        _ => {}
    }
    match part_type.to_uppercase().as_str() {
        "COLUMN" => return ("IFCCOLUMN", "NOTDEFINED"),
        "BEAM" | "POLYBEAM" => return beam,
        "PLATE" | "CONTOUR_PLATE" => return ("IFCPLATE", "NOTDEFINED"),
        "SLAB" => return ("IFCSLAB", "NOTDEFINED"),
        "PAD_FOOTING" => return ("IFCFOOTING", "PAD_FOOTING"),
        "STRIP_FOOTING" => return ("IFCFOOTING", "STRIP_FOOTING"),
        _ => {}
    }
    // a profile part the file says nothing more of: a beam (Tekla's profile parts are beams)
    if kind == "Profile part" && run.is_some() {
        return beam;
    }
    let name = name.to_uppercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["COLUMN", "KOLOM"]) {
        ("IFCCOLUMN", "COLUMN")
    } else if has(&["PLATE", "PLAAT"]) || profile.to_uppercase().starts_with("PL") {
        ("IFCPLATE", "NOTDEFINED")
    } else if has(&["BRAC", "VERBAND", "TREK", "STAAF", "ROD", "TIE", "STRUT", "SCHOOR"]) {
        ("IFCMEMBER", "BRACE")
    } else if has(&["BEAM", "RAFTER", "PURLIN", "GIRDER", "JOIST", "LIGGER", "SPANT", "GORDING"]) {
        ("IFCBEAM", "BEAM")
    } else {
        ("IFCMEMBER", "NOTDEFINED")
    }
}

/// Tekla objects Tekla's IFC export leaves out: control points, lines and planes, grid planes
/// (the grids are IfcGrid) and loads.
fn tekla_left_out(kind: &str) -> bool {
    matches!(kind, "Control point" | "Control line" | "Control plane" | "Grid plane") || kind.ends_with(" load") || kind == "Load"
}

/// The colour Tekla's IFC export gives a weld or a bolt group, which the model's object
/// representation does not colour: welds amber, bolts black.
fn tekla_colour(kind: &str) -> Option<[u8; 4]> {
    match kind {
        "Weld" => Some([244, 177, 0, 255]),
        "Bolt group" => Some([0, 0, 0, 255]),
        _ => None,
    }
}

/// The material of a Tekla object as Tekla's IFC export names it: a part's material, a rebar's
/// grade, a bolt group's standard; and its category: the material type (a rebar's steel), else
/// the material's own name.
fn tekla_material(props: &[(String, String)]) -> Option<(String, String)> {
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.trim()).filter(|v| !v.is_empty());
    let (name, category) = match get("Type") {
        Some("Bolt group") => (get("Standard")?, Some("STEEL")),
        Some("Rebar group" | "Single rebar") => (get("Grade").or(get("Material"))?, Some("STEEL")),
        _ => (get("Material")?, None),
    };
    let category = category.or(match get("Material type") {
        Some(t @ ("STEEL" | "CONCRETE" | "TIMBER")) => Some(t),
        Some("REBAR" | "REBAR_MESH") => Some("STEEL"),
        _ => None,
    });
    Some((name.to_string(), category.unwrap_or(name).to_string()))
}

/// The IFC class and predefined type of a Vectorworks object: the entity Vectorworks itself
/// keeps for it in its IFC data (`IfcDoor`, `IfcWallStandardCase`, a type entity for the things
/// of that type), or else by the kind of object the reader names.
fn vectorworks_class(entity: &str, category: &str) -> (&'static str, &'static str) {
    match entity.strip_suffix("Type").unwrap_or(entity) {
        "IfcWall" | "IfcWallStandardCase" => ("IFCWALL", "NOTDEFINED"),
        "IfcSlab" => ("IFCSLAB", "FLOOR"),
        // a roof plane is a slab of the roof in IFC 4
        "IfcRoof" => ("IFCSLAB", "ROOF"),
        "IfcColumn" => ("IFCCOLUMN", "COLUMN"),
        "IfcBeam" => ("IFCBEAM", "BEAM"),
        "IfcMember" => ("IFCMEMBER", "NOTDEFINED"),
        "IfcDoor" => ("IFCDOOR", "DOOR"),
        "IfcWindow" => ("IFCWINDOW", "WINDOW"),
        "IfcStair" => ("IFCSTAIR", "NOTDEFINED"),
        "IfcRamp" => ("IFCRAMP", "NOTDEFINED"),
        "IfcRailing" => ("IFCRAILING", "NOTDEFINED"),
        "IfcSpace" => ("IFCSPACE", "SPACE"),
        "IfcCovering" => ("IFCCOVERING", "CEILING"),
        "IfcCurtainWall" => ("IFCCURTAINWALL", "NOTDEFINED"),
        "IfcFooting" => ("IFCFOOTING", "NOTDEFINED"),
        "IfcPlate" => ("IFCPLATE", "NOTDEFINED"),
        "IfcFurniture" | "IfcFurnishingElement" => ("IFCFURNITURE", "NOTDEFINED"),
        "IfcSanitaryTerminal" => ("IFCSANITARYTERMINAL", "NOTDEFINED"),
        "IfcLightFixture" => ("IFCLIGHTFIXTURE", "NOTDEFINED"),
        "IfcElectricDistributionBoard" => ("IFCELECTRICDISTRIBUTIONBOARD", "NOTDEFINED"),
        _ => match category {
            "wall" => ("IFCWALL", "NOTDEFINED"),
            "slab" => ("IFCSLAB", "FLOOR"),
            "roof" | "roof element" => ("IFCSLAB", "ROOF"),
            "door" => ("IFCDOOR", "DOOR"),
            "window" => ("IFCWINDOW", "WINDOW"),
            "stair" => ("IFCSTAIR", "NOTDEFINED"),
            "space" => ("IFCSPACE", "SPACE"),
            "column" => ("IFCCOLUMN", "COLUMN"),
            "beam" => ("IFCBEAM", "BEAM"),
            "railing" => ("IFCRAILING", "NOTDEFINED"),
            _ => ("IFCBUILDINGELEMENTPROXY", "NOTDEFINED"),
        },
    }
}

/// The IFC class (upper case) of a modelled element of `class` that needs no predefined type of
/// its own; a proxy for what is no element in IFC.
fn modelled_class(class: &str) -> &'static str {
    match class {
        "IfcStair" => "IFCSTAIR",
        "IfcRamp" => "IFCRAMP",
        "IfcPlate" => "IFCPLATE",
        "IfcBuildingElementPart" => "IFCBUILDINGELEMENTPART",
        "IfcReinforcingBar" => "IFCREINFORCINGBAR",
        "IfcDiscreteAccessory" => "IFCDISCRETEACCESSORY",
        "IfcVirtualElement" => "IFCVIRTUALELEMENT",
        "IfcElementAssembly" => "IFCELEMENTASSEMBLY",
        "IfcDuctSegment" => "IFCDUCTSEGMENT",
        "IfcDuctFitting" => "IFCDUCTFITTING",
        "IfcPipeSegment" => "IFCPIPESEGMENT",
        "IfcPipeFitting" => "IFCPIPEFITTING",
        "IfcCableCarrierSegment" => "IFCCABLECARRIERSEGMENT",
        "IfcCableCarrierFitting" => "IFCCABLECARRIERFITTING",
        "IfcSpaceHeater" => "IFCSPACEHEATER",
        "IfcBoiler" => "IFCBOILER",
        "IfcPump" => "IFCPUMP",
        "IfcFan" => "IFCFAN",
        "IfcUnitaryEquipment" => "IFCUNITARYEQUIPMENT",
        "IfcAirTerminal" => "IFCAIRTERMINAL",
        "IfcSanitaryTerminal" => "IFCSANITARYTERMINAL",
        "IfcValve" => "IFCVALVE",
        "IfcFlowMeter" => "IFCFLOWMETER",
        "IfcFireSuppressionTerminal" => "IFCFIRESUPPRESSIONTERMINAL",
        "IfcDamper" => "IFCDAMPER",
        "IfcDuctSilencer" => "IFCDUCTSILENCER",
        "IfcTank" => "IFCTANK",
        "IfcOutlet" => "IFCOUTLET",
        "IfcLightFixture" => "IFCLIGHTFIXTURE",
        "IfcElectricDistributionBoard" => "IFCELECTRICDISTRIBUTIONBOARD",
        "IfcEnergyConversionDevice" => "IFCENERGYCONVERSIONDEVICE",
        "IfcWasteTerminal" => "IFCWASTETERMINAL",
        "IfcSwitchingDevice" => "IFCSWITCHINGDEVICE",
        "IfcUnitaryControlElement" => "IFCUNITARYCONTROLELEMENT",
        "IfcSensor" => "IFCSENSOR",
        "IfcController" => "IFCCONTROLLER",
        _ => "IFCBUILDINGELEMENTPROXY",
    }
}

/// Name, description, object type, tag, IFC class and predefined type (`""` for none) of an
/// element.
struct Identity {
    name: String,
    description: Option<String>,
    object_type: Option<String>,
    tag: Option<String>,
    class: &'static str,
    predefined: &'static str,
}

/// `run`: how the element runs, where its body is known (a Tekla beam's class follows it).
/// `told`: what the IFC file it was read from says of it besides its properties.
fn identity(format: &str, key: &Key, layer: &str, props: &[(String, String)], run: Option<Run>, told: &[(String, String)], x3: bool) -> Identity {
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    if let Some(class) = read::class_of(props) {
        return read::identity(class, props, told, x3);
    }
    let category = get("category").unwrap_or(layer);
    if format == "Tekla Structures" && matches!(key, Key::Element(_)) {
        // as Tekla's own export: the name, the profile as description, the material as tag; a
        // bolt group named after its standard; fasteners and rebars without profile and tag
        let kind = get("Type").unwrap_or("");
        let (class, predefined) = tekla_class(get("Name").unwrap_or(""), kind, get("Part type").unwrap_or(""), get("Profile").unwrap_or(""), run);
        let part = !matches!(class, "IFCFASTENER" | "IFCMECHANICALFASTENER" | "IFCREINFORCINGBAR");
        let name = if kind == "Bolt group" { get("Standard").or(get("Name")) } else { get("Name") };
        return Identity {
            name: name.unwrap_or(category).to_string(),
            description: get("Profile").filter(|_| part).map(str::to_string),
            object_type: None,
            tag: get("Material").filter(|_| part).map(str::to_string),
            class,
            predefined,
        };
    }
    let (class, predefined) = match format {
        "Revit" => revit_class(category).unwrap_or(("IFCBUILDINGELEMENTPROXY", "NOTDEFINED")),
        "Archicad" => match category {
            "Wall" => ("IFCWALL", "NOTDEFINED"),
            "Slab" => ("IFCSLAB", "FLOOR"),
            "Column" => ("IFCCOLUMN", "COLUMN"),
            "Beam" => ("IFCBEAM", "BEAM"),
            "Stair" => ("IFCSTAIR", "NOTDEFINED"),
            "Railing" => ("IFCRAILING", "NOTDEFINED"),
            // a roof plane: IfcRoof is the container of such slabs in IFC 4
            "Roof" => ("IFCSLAB", "ROOF"),
            "Mesh" => ("IFCGEOGRAPHICELEMENT", "TERRAIN"),
            "Zone" => ("IFCSPACE", "SPACE"),
            _ => ("IFCBUILDINGELEMENTPROXY", "NOTDEFINED"),
        },
        // Vectorworks: the IFC entity the file gives the object, else what the object is
        "Vectorworks" => vectorworks_class(get("IFC").unwrap_or(""), category),
        // an element this viewer modelled says its class itself
        _ => match get("class").unwrap_or("") {
            "IfcWall" => ("IFCWALL", "NOTDEFINED"),
            "IfcSlab" => ("IFCSLAB", "FLOOR"),
            // a roof plane is a slab of the roof in IFC 4; a ceiling a covering
            "IfcRoof" => ("IFCSLAB", "ROOF"),
            "IfcCovering" => ("IFCCOVERING", "CEILING"),
            "IfcBeam" => ("IFCBEAM", "BEAM"),
            "IfcColumn" => ("IFCCOLUMN", "COLUMN"),
            "IfcMember" => ("IFCMEMBER", "NOTDEFINED"),
            "IfcCurtainWall" => ("IFCCURTAINWALL", "NOTDEFINED"),
            "IfcDoor" => ("IFCDOOR", "DOOR"),
            "IfcWindow" => ("IFCWINDOW", "WINDOW"),
            "IfcSpace" => ("IFCSPACE", "SPACE"),
            "IfcPile" => ("IFCPILE", "NOTDEFINED"),
            // a driving zone says so in its object type
            "IfcSpatialZone" => ("IFCSPATIALZONE", "USERDEFINED"),
            class => (modelled_class(class), "NOTDEFINED"),
        },
    };
    // a building system says what kind of wall or covering it is, a stair how it turns
    let predefined = get("PredefinedType").and_then(|kind| classes::class(class, x3)?.kind(kind)).unwrap_or(predefined);
    let name = match (get("family"), get("type")) {
        (Some(f), Some(t)) => format!("{f}:{t}"),
        (None, Some(t)) => t.to_string(),
        _ => get("Name").or(get("Definition")).unwrap_or(category).to_string(),
    };
    let (class, predefined) = match (format, get("Type")) {
        // Rhino's drafting: annotations
        ("Rhino", Some("Text" | "Hatch" | "Curve" | "Dimension" | "Leader" | "Center mark" | "Clipping plane" | "Light")) => ("IFCANNOTATION", "NOTDEFINED"),
        _ => (class, predefined),
    };
    let rhino = format == "Rhino";
    let object_type = if rhino { get("Type") } else { ["type", "Profile", "Definition", "Mesh"].iter().find_map(|k| get(k)) }.map(str::to_string);
    let object_type = if class == "IFCSPATIALZONE" { get("Zone type").map(str::to_string).or(object_type) } else { object_type };
    let tag = if rhino { get("Id") } else { ["id", "Tekla id"].iter().find_map(|k| get(k)) }.map(str::to_string);
    Identity { name, description: None, object_type, tag, class, predefined }
}

/// The IFC class (upper case) the export gives an element of `format` with these properties on
/// layer `layer`.
pub fn export_class(format: &str, layer: &str, props: &[(String, String)]) -> &'static str {
    identity(format, &Key::Element(0), layer, props, None, &[], false).class
}

/// The property of an element with its NL-SfB code: written as a classification reference, not
/// as a property.
pub const NLSFB: &str = "NL-SfB";

/// The material names of an element: Revit's "materials" list or a single "Material".
fn materials(props: &[(String, String)]) -> Vec<String> {
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.trim()).filter(|v| !v.is_empty());
    if let Some(list) = get("materials") {
        list.split(", ").filter(|m| !m.is_empty()).map(str::to_string).collect()
    } else {
        get("Material").map(|m| vec![m.to_string()]).unwrap_or_default()
    }
}

/// The build-up of a wall or slab, for its material layer set.
#[derive(Clone, PartialEq)]
pub(super) struct Layered {
    /// Its type's name.
    pub name: String,
    /// Each layer: its material's name, its thickness in metres, and whether it is a cavity,
    /// where that is known.
    pub layers: Vec<(String, f64, Option<bool>)>,
}

/// How the layers of a build-up lie in an element, against its placement.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lies {
    /// Across a wall, half on either side of the x axis of its placement.
    Across,
    /// Down from the placement of a slab.
    Down,
    /// Not known, or askew: the layers alone are told.
    Askew,
}

/// The definition of an element this viewer modelled: the element itself, not its joints.
fn definition(props: &[(String, String)]) -> Option<bim_core::Element> {
    let said = props.iter().find(|(k, _)| k == super::ifcx::DEFINITION)?;
    serde_json::from_str::<Vec<bim_core::Element>>(&said.1).ok()?.into_iter().next()
}

/// Where a modelled wall or slab is placed, so that its layers follow from its placement: a wall
/// at the start of its axis, along it; a slab at its top, above the corner `low` of its body.
/// `None` for one that leans or slopes, and for what has no layers.
fn frame_of(element: &bim_core::Element, low: glam::DVec3) -> Option<(Frame, Lies)> {
    use bim_core::element::PlanarForm;
    let bim_core::Shape::Planar(p) = element.shape_in_project(&bim_core::TileGrid::default()) else { return None };
    if element.tilt.is_some() || element.arc().is_some() {
        return None;
    }
    match p.form {
        PlanarForm::Wall { start, end, base, .. } => Some((Frame { origin: start.extend(base), x: (end - start).try_normalize()? }, Lies::Across)),
        PlanarForm::Slab { top, slope: None, .. } => Some((Frame { origin: low.truncate().extend(top), x: glam::DVec2::X }, Lies::Down)),
        _ => None,
    }
}

/// The build-up of an element read from a file, as its properties say it: "brick 100, wool 140".
pub(super) fn read_layers(props: &[(String, String)]) -> Option<Layered> {
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    let layers: Option<Vec<_>> = get("Layers")?.split(", ").map(|part| part.rsplit_once(' ').and_then(|(name, mm)| Some((name.trim().to_string(), mm.parse::<f64>().ok()? / 1000.0, None)))).collect();
    Some(Layered { name: get("Type").unwrap_or_default().to_string(), layers: layers? })
}

/// The build-up of an element this viewer modelled, from its definition; the names of its type
/// and of its materials from its properties, where those name them.
fn layered(element: &bim_core::Element, props: &[(String, String)]) -> Option<Layered> {
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    let bim_core::Shape::Planar(p) = &element.shape else { return None };
    let b = p.build_up.as_ref()?;
    // "brickwork 100, air cavity 40": each layer's material name before its thickness
    let named: Vec<&str> = get("Layers").map(|l| l.split(", ").map(|part| part.rsplit_once(' ').map_or(part, |(name, _)| name)).collect()).unwrap_or_default();
    let layers = b.layers.iter().enumerate().map(|(i, l)| (named.get(i).filter(|_| named.len() == b.layers.len()).map_or_else(|| l.material.clone(), |n| n.to_string()), l.thickness, Some(l.cavity))).collect();
    Some(Layered { name: get("Type").unwrap_or(&b.id).to_string(), layers })
}

/// Writes the model as an IFC 4 file named `file_name`, with the document's levels as storeys.
pub fn write(model: &Model, document: &Document, file_name: &str, out: &mut impl Write) -> io::Result<()> {
    write_schema(model, document, file_name, Schema::Ifc4, out)
}

/// Writes the model as an IFC file in `schema` named `file_name`, with the document's levels as
/// storeys.
pub fn write_schema(model: &Model, document: &Document, file_name: &str, schema: Schema, out: &mut impl Write) -> io::Result<()> {
    let x3 = schema == Schema::Ifc4x3;
    // a point list's end: IFC 4x3 adds its (empty) TagList
    let list_end = if x3 { "),$)" } else { "))" };
    let units = Units::of(model);
    let app = format!("Open BIM Suite {}", env!("CARGO_PKG_VERSION"));
    let ids = Guids { seed: file_name.to_string(), given: Default::default() };
    // an IFC file that was read says more of its elements than their properties do
    let facts = read::facts(model);
    let mut read_sets = read::Sets::default();
    let in_units = |metres: f64| real(metres * if units.millimetres { 1000.0 } else { 1.0 });
    let q = |metres: f64| fixed(units.quantise(metres), units.decimals);

    writeln!(out, "ISO-10303-21;")?;
    writeln!(out, "HEADER;")?;
    let view = if x3 { "ReferenceView" } else { "ReferenceView_V1.2" };
    writeln!(out, "FILE_DESCRIPTION(('ViewDefinition [{view}]'),'2;1');")?;
    writeln!(out, "FILE_NAME({},{},(''),(''),{},{},'');", text(file_name), text(&timestamp()), text(&app), text(&app))?;
    writeln!(out, "FILE_SCHEMA(('{}'));", schema.step())?;
    writeln!(out, "ENDSEC;")?;
    writeln!(out, "DATA;")?;
    let mut f = Step { out, next: 1 };

    // units and the geometric context
    let length = if units.millimetres {
        f.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)")?
    } else {
        f.add("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)")?
    };
    let area = f.add("IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)")?;
    let volume = f.add("IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)")?;
    let angle = f.add("IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)")?;
    let unit_assignment = f.add(format!("IFCUNITASSIGNMENT({})", refs(&[length, area, volume, angle])))?;
    let origin = f.add("IFCCARTESIANPOINT((0.,0.,0.))")?;
    let world = f.add(format!("IFCAXIS2PLACEMENT3D(#{origin},$,$)"))?;
    // where the north is: as the file read said it, else that of the map the model lies on
    let info = |k: &str| model.project.info.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    let map = map_conversion(model);
    let said = info(crate::loaders::TRUE_NORTH_KEY).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
    let turned = said.map(|degrees| -degrees).or(map.as_ref().map(|m| m.rotation)).unwrap_or(0.0).to_radians();
    let north = f.add(format!("IFCDIRECTION(({},{}))", ratio(turned.sin()), ratio(turned.cos())))?;
    let precision = format!("1.E-{:02}", units.decimals);
    let context = f.add(format!("IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,{precision},#{world},#{north})"))?;
    let body_context = f.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{context},$,.MODEL_VIEW.,$)"))?;
    // the georeference the model's file gave: a map conversion of the scene's origin
    if let Some(map) = &map {
        let crs = f.add(format!("IFCPROJECTEDCRS({},$,$,$,$,$,$)", text(&map.crs)))?;
        let (sin, cos) = map.rotation.to_radians().sin_cos();
        f.add(format!(
            "IFCMAPCONVERSION(#{context},#{crs},{},{},{},{},{},$)",
            in_units(map.east),
            in_units(map.north),
            in_units(map.height),
            ratio(cos),
            ratio(sin)
        ))?;
    }
    // made when the first curve or annotation is written
    let mut annotation_context: Option<u64> = None;
    let mut curve_styles: HashMap<[u8; 4], u64> = HashMap::new();

    // project, site, building
    let tekla = model.format == "Tekla Structures";
    let stem = Path::new(file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // the project, the site and the building of the files that were read, where each has one
    let [read_project, read_site, read_building] = ["IfcProject", "IfcSite", "IfcBuilding"].map(|class| read::Place::of(model, class));
    let given = |of: &read::Place, key: &str| of.guid.as_ref().and_then(|guid| ids.own(guid)).unwrap_or_else(|| ids.get(key));
    let read_name = |of: &read::Place| of.name.clone();
    let project_name = info("name").or(info("Project name")).map(str::to_string).or(read_name(&read_project)).unwrap_or(stem);
    let project = f.add(format!(
        "IFCPROJECT({},$,{},$,$,{},$,(#{context}),#{unit_assignment})",
        text(&given(&read_project, "project")),
        text(&project_name),
        opt(info("number")),
    ))?;
    // (what the reader noted of an IFC file, its schema and its place on the map, is written as
    // what it is)
    let noted = |k: &str| model.format == "IFC" && ["IFC ", "Georeference ", SITE_PLACE, crate::document::SITE_REFERENCE_KEY].iter().any(|n| k.starts_with(n));
    let project_props: Vec<(String, String)> = model.project.info.iter().filter(|(k, v)| !v.is_empty() && !noted(k)).cloned().collect();
    property_set(&mut f, &ids, "project", "Project information", &project_props, project)?;

    // Tekla: as Tekla's own export, site, building and storey are 'Unknown' where the model's
    // locations (its Organizer) do not name them, with the project's address
    let tekla_places = if tekla { TeklaPlaces::of(model, document) } else { TeklaPlaces::default() };
    let address = if tekla { postal_address(&mut f, &info)? } else { None };
    let address = address.map_or("$".to_string(), |a| format!("#{a}"));
    let (site_name, building_name) = if tekla {
        ("Unknown".to_string(), tekla_places.building.clone().unwrap_or("Unknown".to_string()))
    } else {
        (read_name(&read_site).unwrap_or("Site".to_string()), read_name(&read_building).unwrap_or("Building".to_string()))
    };
    // a model that was brought near the origin goes back where it was, by its map conversion or
    // else by its site
    let moved = model.origins.first().and_then(|o| o.anchor).filter(|a| map.is_none() && a.is_finite() && *a != glam::DVec3::ZERO);
    let site_axes = match moved {
        Some(a) => {
            let point = f.add(format!("IFCCARTESIANPOINT(({},{},{}))", in_units(a.x), in_units(a.y), in_units(a.z)))?;
            f.add(format!("IFCAXIS2PLACEMENT3D(#{point},$,$)"))?
        }
        None => world,
    };
    let site_placement = f.add(format!("IFCLOCALPLACEMENT($,#{site_axes})"))?;
    // the site's reference height: where the project's zero lies above NAP
    let site_elevation = document.reference_height().map_or_else(|| "$".to_string(), |h| fixed(units.quantise(h), units.decimals));
    let [latitude, longitude] = info(SITE_PLACE)
        .or_else(|| info("Georeference latitude, longitude"))
        .and_then(|v| v.split_once(','))
        .and_then(|(lat, lon)| Some([lat.trim().parse::<f64>().ok().filter(|v| v.abs() <= 90.0)?, lon.trim().parse::<f64>().ok().filter(|v| v.abs() <= 360.0)?]))
        .map_or(["$".to_string(), "$".to_string()], |at| at.map(plane_angle));
    let site = f.add(format!("IFCSITE({},$,{},$,$,#{site_placement},$,$,.ELEMENT.,{latitude},{longitude},{site_elevation},$,{address})", text(&given(&read_site, "site")), text(&site_name)))?;
    let building_placement = f.add(format!("IFCLOCALPLACEMENT(#{site_placement},#{world})"))?;
    let building = f.add(format!(
        "IFCBUILDING({},$,{},$,$,#{building_placement},$,$,.ELEMENT.,$,$,{address})",
        text(&given(&read_building, "building")),
        text(&building_name)
    ))?;
    for (of, entity) in [(&read_project, project), (&read_site, site), (&read_building, building)] {
        read_sets.of_place(&mut f, &ids, model, &of.records, entity)?;
    }
    f.add(format!("IFCRELAGGREGATES({},$,$,$,#{project},(#{site}))", text(&ids.get("aggregates/project"))))?;
    f.add(format!("IFCRELAGGREGATES({},$,$,$,#{site},(#{building}))", text(&ids.get("aggregates/site"))))?;

    // Tekla: the grids, one per level, in the building
    let mut grid_layers: Vec<(String, Vec<u64>)> = Vec::new();
    if tekla && !model.project.grids.is_empty() {
        let footprint = f.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('FootPrint','Model',*,*,*,*,#{context},$,.MODEL_VIEW.,$)"))?;
        let mut grids = Vec::new();
        for level in document.levels() {
            if let Some((grid, representation)) = grid(&mut f, &ids, schema, units, &model.project.grids, &level.name, level.elevation, building_placement, footprint)? {
                grids.push(grid);
                grid_layers.push((format!("Grid {}", level.name), vec![representation]));
            }
        }
        if !grids.is_empty() {
            f.add(format!("IFCRELCONTAINEDINSPATIALSTRUCTURE({},$,$,$,{},#{building})", text(&ids.get("contained/building")), refs(&grids)))?;
        }
    }

    // storeys: the document's levels (low to high: the model's and those added), else one at
    // zero; Tekla's: those of its locations, else one
    // (each with the path of its level, which stays when another is added below it)
    let mut levels: Vec<(String, f64, String)> = document.levels().iter().map(|l| (l.name.clone(), l.elevation, l.path.clone())).collect();
    let by_location = tekla && (tekla_places.named || levels.is_empty());
    if by_location {
        levels = tekla_places.storeys.iter().map(|(name, z)| (name.clone(), *z, name.clone())).collect();
    }
    if levels.is_empty() {
        levels.push(("Level 0".to_string(), 0.0, "Level 0".to_string()));
    }
    let read_storeys = read::storeys(model);
    let mut storeys: Vec<Storey> = Vec::new();
    for (name, z, path) in &levels {
        let elevation = units.quantise(*z);
        let point = f.add(format!("IFCCARTESIANPOINT((0.,0.,{}))", fixed(elevation, units.decimals)))?;
        let axes = f.add(format!("IFCAXIS2PLACEMENT3D(#{point},$,$)"))?;
        let placement = f.add(format!("IFCLOCALPLACEMENT(#{building_placement},#{axes})"))?;
        let storey = f.add(format!(
            "IFCBUILDINGSTOREY({},$,{},$,$,#{placement},$,$,.ELEMENT.,{})",
            text(&read_storeys.get(path).and_then(|(_, guid)| ids.own(guid)).unwrap_or_else(|| ids.get(&format!("storey/{path}")))),
            text(name),
            fixed(elevation, units.decimals),
        ))?;
        if let Some((records, _)) = read_storeys.get(path) {
            read_sets.of_place(&mut f, &ids, model, records, storey)?;
        }
        storeys.push(Storey { entity: storey, placement, elevation, key: path.clone() });
    }
    let storey_ids: Vec<u64> = storeys.iter().map(|s| s.entity).collect();
    f.add(format!("IFCRELAGGREGATES({},$,$,$,#{building},{})", text(&ids.get("aggregates/building")), refs(&storey_ids)))?;

    // elements
    // a surface style per colour; Tekla's per colour and material, named after the material
    let mut styles: HashMap<([u8; 4], Option<String>), u64> = HashMap::new();
    // the category of each material (Tekla's: steel, concrete, timber, else its name)
    let mut categories: HashMap<String, String> = HashMap::new();
    let mut contained: Vec<Vec<u64>> = vec![Vec::new(); storeys.len()];
    let mut spaces: Vec<Vec<u64>> = vec![Vec::new(); storeys.len()];
    let mut by_material: Vec<(Vec<String>, Vec<u64>)> = Vec::new();
    // the build-ups, and the elements of each by how its layers lie in them
    let mut build_ups: Vec<Layered> = Vec::new();
    let mut by_build_up: Vec<((usize, Lies), Vec<u64>)> = Vec::new();
    // the profiles of a material (the profile's name, the material's), and the elements of each
    let mut profiles: Vec<(String, String)> = Vec::new();
    let mut by_profile: Vec<Vec<u64>> = Vec::new();
    let mut by_type: Vec<(types::Type, Vec<u64>)> = Vec::new();
    let mut by_layer: Vec<(String, Vec<u64>)> = Vec::new();
    // the elements of each NL-SfB code, and of each class of another system
    let mut by_code: Vec<(String, Vec<u64>)> = Vec::new();
    let mut by_class: Vec<(Class, Vec<u64>)> = Vec::new();
    let mut material_ids: HashMap<String, u64> = HashMap::new();
    // the elements written as their assemblies: the assemblies of each, and each one's own entity
    let mut assembled: Vec<(u64, u64, Vec<u64>)> = Vec::new();
    // what the Modeller's definitions tell: the openings of walls, the extrusions elements are
    let modelled = if units.millimetres { None } else { super::ifc_modelled::read(model) };
    let voids = modelled.as_ref().map(|m| m.voids()).unwrap_or_default();
    // the object types of the project's library, by their ids
    let objects: HashMap<String, bim_library::object::ObjectType> =
        model.project.types.iter().filter_map(|node| serde_json::from_value::<bim_library::object::ObjectType>(node["attributes"].get(bim_library::object::OBJECT_TYPE)?.clone()).ok()).map(|o| (o.id.clone(), o)).collect();
    // the property sets of its own of the types of that library and their marks, and its linear
    // types by the name an element has them by (as the pane of an element finds them: the first of
    // a name)
    let own_sets = bim_library::sets::in_nodes(&model.project.types);
    let marks = bim_library::mark::in_nodes(&model.project.types);
    let told_of_types = !own_sets.is_empty() || !marks.is_empty();
    let mut linear_types: HashMap<String, String> = HashMap::new();
    for node in model.project.types.iter().filter(|node| told_of_types && node["attributes"].get(bim_library::ifcx::LINEAR_TYPE).is_some()) {
        if let (Some(name), Some(path)) = (node["attributes"]["bsi::ifc::prop::Name"].as_str(), node["path"].as_str()) {
            linear_types.entry(name.to_string()).or_insert_with(|| path.to_string());
        }
    }
    // each element of the model shown that was written
    let mut written: HashMap<u64, Placed> = HashMap::new();
    // for the labels: the modelled elements by the ids their own project gives them (among other
    // models they have other ids), and the rooms it makes from its walls, with whether each says
    // which level it is on
    let mut modelled_ids: HashMap<u64, u64> = HashMap::new();
    let mut rooms: Vec<(u64, Vec<(usize, u32, u32)>, bool)> = Vec::new();
    // the rooms of each zone
    let mut room_zones: std::collections::BTreeMap<String, Vec<u64>> = Default::default();
    let scale = 10f64.powi(units.decimals as i32);
    // a connection is an assembly of its parts, each an element of its own after it
    let mut pieces: HashMap<u64, Vec<super::ifc_modelled::Piece>> = HashMap::new();
    let mut all = Vec::new();
    for product in products(model) {
        let parts = modelled.as_ref().map_or_else(Vec::new, |m| taken_apart(model, &product, m));
        let of = match product.key { Key::Element(id) => id, _ => 0 };
        let made: Vec<Product> = parts.iter().enumerate().map(|(k, (_, range))| Product { key: Key::Piece(of, k), ranges: vec![*range], lines: Vec::new(), layer: product.layer.clone() }).collect();
        if !made.is_empty() {
            pieces.insert(of, parts.into_iter().map(|(piece, _)| piece).collect());
        }
        all.push(product);
        all.extend(made);
    }
    for product in all {
        let piece = match &product.key {
            Key::Piece(id, k) => pieces.get(id).and_then(|all| all.get(*k)),
            _ => None,
        };
        let unit = match product.key {
            Key::Assembly(id, number) => product.ranges.first().and_then(|r| model.project.assemblies_of(r.0, id).find(|a| a.number == number)),
            _ => None,
        };
        let props = match (&product.key, unit) {
            (Key::Element(id), _) => {
                let mut props = model.element_props(*id);
                // the levels of a pile or a zone against NAP too, where the project says its zero lies
                if let Some(zero) = document.reference_height() {
                    let nap: Vec<_> = bim_core::pile::nap_properties(&props, zero).into_iter().filter(|(key, _)| props.iter().all(|(k, _)| k != key)).collect();
                    props.extend(nap);
                }
                props
            }
            // an assembly: on its element's level, with what it is of that element
            (Key::Assembly(id, _), Some(a)) => {
                let mut props: Vec<(String, String)> = model.element_props(*id).into_iter().filter(|(k, _)| k == "level").collect();
                props.extend([("Name".to_string(), a.mark.clone()), ("Unit".to_string(), format!("{} / {}", a.number, a.of)), ("Length".to_string(), crate::document::metres_text(a.length, 3)), ("Parts".to_string(), a.parts.to_string())]);
                props
            }
            (Key::Bars(id), _) => {
                let of = model.element_props(*id);
                let said = |k: &str| of.iter().find(|(p, _)| p == k).map(|(_, v)| v.clone());
                let mut props = vec![("Name".to_string(), format!("Reinforcement of {}", said("Name").unwrap_or_default())), ("class".to_string(), "IfcReinforcingBar".to_string())];
                props.extend(said("level").map(|level| ("level".to_string(), level)));
                props.extend(said("Reinforcement").map(|bars| ("Reinforcement".to_string(), bars)));
                props
            }
            // the stop is what it is made of and how long it holds
            (Key::Stop(id), _) => {
                let of = model.element_props(*id);
                let said = |k: &str| of.iter().find(|(p, _)| p == k).map(|(_, v)| v.clone());
                let mut props = vec![("Name".to_string(), format!("Fire stop of {}", said("Name").unwrap_or_default())), ("class".to_string(), bim_core::fire_stop::CLASS.to_string())];
                props.extend([("level", "level"), ("FireStop", "Material"), ("FireRating", "FireRating"), ("FireStopVolume", "Volume")].into_iter().filter_map(|(from, to)| Some((to.to_string(), said(from)?))));
                props
            }
            // on the level of its connection
            (Key::Piece(id, _), _) => {
                let mut props: Vec<(String, String)> = model.element_props(*id).into_iter().filter(|(k, _)| k == "level").collect();
                if let Some(piece) = piece {
                    props.push(("Name".to_string(), piece.name.clone()));
                    // (a bolt is of the steel its class names)
                    let steel = piece.bolt.map(|b| b.grade.name());
                    let key = steel.map(|grade| format!("steel-{}", grade.split(' ').next().unwrap_or(grade).replace('.', "-")));
                    let known = key.filter(|key| model.project.types.iter().any(|node| node["attributes"][bim_library::ifcx::MATERIAL]["key"] == key.as_str()));
                    let of = match (known, steel) {
                        (Some(key), _) => Some(material_name(model, &key)),
                        (None, Some(grade)) => Some(format!("Steel {grade}")),
                        (None, None) => piece.material.as_deref().map(|key| material_name(model, key)),
                    };
                    props.extend(of.map(|of| ("Material".to_string(), of)));
                    props.extend(piece.properties());
                }
                props
            }
            _ => Vec::new(),
        };
        // what its file says of it, and its record there when that is an IFC file
        let source = match product.key {
            Key::Element(id) => read::told(model, id),
            _ => None,
        };
        let record = source.filter(|r| r.facts.has_records());
        // an opening is written with what it is in: the file says what that is
        let opening = read::is_opening(&props);
        let (host, filler) = record.filter(|_| opening).map_or((None, None), |r| {
            let (host, filler) = r.facts.opening(r.id);
            let there = |id: Option<u32>| written.get(&r.beside(model, id?)?);
            (there(host), there(filler))
        });
        if opening && host.is_none() {
            continue;
        }
        let made = if modelled.is_some() { definition(&props) } else { None };
        let prop = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
        let kind = if tekla { prop("Type").unwrap_or("") } else { "" };
        if tekla && tekla_left_out(kind) {
            continue;
        }
        let Some(body) = body(model, &product, units, if tekla { tekla_colour(kind) } else { None }) else { continue };
        // its own GlobalId where its file gives one (so the IFC matches the source's own export),
        // or that of its node in the project file; else one derived from the file and the element
        let own = match product.key {
            Key::Element(id) => own_global_id(&props).or_else(|| node_id(model, id)),
            _ => None,
        };
        let of_element = |id: u64| written.get(&id).map(|p| p.key.clone()).or_else(|| node_id(model, id).map(|guid| format!("element/{guid}"))).unwrap_or_else(|| format!("element/{id}"));
        let key = match &product.key {
            Key::Element(id) => own.as_ref().map_or_else(|| format!("element/{id}"), |guid| format!("element/{guid}")),
            Key::Layer(name) => format!("layer/{name}"),
            Key::Assembly(id, number) => format!("{}/assembly/{number}", of_element(*id)),
            Key::Bars(id) => format!("{}/bars", of_element(*id)),
            Key::Stop(id) => format!("{}/stop", of_element(*id)),
            Key::Piece(id, k) => format!("{}/part/{}", of_element(*id), k + 1),
        };
        // (what an IFCX file says of the element itself is among its properties)
        let mut told = source.map_or_else(Vec::new, |r| read::attributes(r.facts, r.id));
        told.retain(|(key, _)| record.is_some() || key.starts_with("Type."));
        let mut who = identity(&model.format, &product.key, &product.layer, &props, if tekla { run(&body) } else { None }, &told, x3);
        let object = made.as_ref().and_then(|e| objects.get(e.object_type.as_ref()?));
        if let (Some(e), None) = (&made, prop("PredefinedType")) {
            let kind = if who.class == "IFCSTAIR" { types::stair_kind(e) } else { object.and_then(|o| classes::class(who.class, x3)?.kind(&o.ifc().2)) };
            who.predefined = kind.unwrap_or(who.predefined);
        }
        if unit.is_some() {
            (who.class, who.predefined) = ("IFCELEMENTASSEMBLY", "NOTDEFINED");
        }
        if let Some(piece) = piece {
            (who.class, who.predefined) = (piece.class, piece.kind);
        }
        // an element written as its assemblies or its parts has no body of its own: they have it
        let whole = matches!(product.key, Key::Element(id) if pieces.contains_key(&id) || product.ranges.iter().any(|r| model.project.assemblies_of(r.0, id).next().is_some()));
        // Tekla: its material as Tekla's export names it, with its category
        let tekla_material = if tekla { tekla_material(&props) } else { None };
        if let Some((name, category)) = &tekla_material {
            categories.entry(name.clone()).or_insert_with(|| category.clone());
        }
        if body.sets.is_empty() {
            // curves only
            who.class = "IFCANNOTATION";
        }
        let annotation = who.class == "IFCANNOTATION";

        // its storey: the level it names, else the highest level at or below its lowest point;
        // Tekla's: the storey of its location, else the one for those without
        let storey = if by_location {
            tekla_places.storey(prop("Storey"))
        } else {
            // (a file that was read may have two storeys of one name: it says which by its path)
            let named = |name: &str| levels.iter().position(|(n, _, _)| n == name);
            // (by the numbers of the one file; in a scene of several they say nothing)
            record
                .filter(|_| facts.is_some())
                .and_then(|r| model.project.spatial_containment.get(&r.id.to_string()))
                .and_then(|path| levels.iter().position(|(_, _, p)| p == path))
                .or_else(|| prop("level").and_then(named))
                .or_else(|| record.and_then(|r| r.facts.storey_of(r.id)).and_then(|name| named(&name)))
                .unwrap_or_else(|| levels.iter().rposition(|(_, z, _)| *z <= body.min_z + 0.01).unwrap_or(0))
        };
        let Storey { placement: storey_placement, elevation, .. } = storeys[storey];

        let mut items = Vec::new();
        let style_name = tekla_material.as_ref().map(|(m, _)| m.clone());
        // the extrusion it is, when its definition is one and it is what its triangles show
        let swept = match (&product.key, &modelled) {
            (Key::Element(id), Some(m)) if !whole && !body.sets.is_empty() => m.extrusion(*id).filter(|e| {
                let voided: f64 = voids.iter().filter(|v| v.host == *id).map(|v| v.volume).sum();
                matches_triangles(e, voided, &body, scale)
            }),
            _ => None,
        };
        // where it reaches and what it measures, before it is taken to its own placement
        let reach = body_bounds(&body, scale);
        let volume = body_volume(&body, scale);
        let corner = glam::DVec3::from_array(body.origin.map(|v| v as f64 / scale));
        // a wall is placed along its axis and a slab at its top, for their layers to follow from
        let (frame, lies) = made.as_ref().and_then(|e| frame_of(e, corner)).unwrap_or((Frame { origin: corner, x: glam::DVec2::X }, Lies::Askew));
        let body = if lies == Lies::Askew { body } else { body.placed(&frame, scale) };
        if let Some(e) = &swept {
            // in the colour most of it has
            let colour = body.sets.iter().max_by_key(|(_, s)| s.triangles.len()).map(|(c, _)| *c).unwrap_or([200, 200, 200, 255]);
            let style = match styles.get(&(colour, style_name.clone())) {
                Some(&s) => s,
                None => {
                    let s = surface_style(&mut f, colour, style_name.as_deref())?;
                    styles.insert((colour, style_name.clone()), s);
                    s
                }
            };
            let item = extruded_solid(&mut f, e, &frame, units.decimals)?;
            f.add(format!("IFCSTYLEDITEM(#{item},(#{style}),$)"))?;
            items.push(item);
        }
        for (colour, set) in body.sets.iter().filter(|_| !whole && swept.is_none()) {
            let style = match styles.get(&(*colour, style_name.clone())) {
                Some(&s) => s,
                None => {
                    let s = surface_style(&mut f, *colour, style_name.as_deref())?;
                    styles.insert((*colour, style_name.clone()), s);
                    s
                }
            };
            let mut coords = String::with_capacity(set.points.len() * 30);
            coords.push_str("IFCCARTESIANPOINTLIST3D((");
            for (i, p) in set.points.iter().enumerate() {
                if i > 0 {
                    coords.push(',');
                }
                let _ = write!(
                    coords,
                    "({},{},{})",
                    fixed(p[0], units.decimals),
                    fixed(p[1], units.decimals),
                    fixed(p[2], units.decimals)
                );
            }
            coords.push_str(list_end);
            let points = f.add(coords)?;
            let mut faces = String::with_capacity(set.triangles.len() * 20);
            let _ = write!(faces, "IFCTRIANGULATEDFACESET(#{points},$,{},(", if set.closed() { ".T." } else { ".F." });
            for (i, t) in set.triangles.iter().enumerate() {
                if i > 0 {
                    faces.push(',');
                }
                let _ = write!(faces, "({},{},{})", t[0] + 1, t[1] + 1, t[2] + 1);
            }
            faces.push_str("),$)");
            let item = f.add(faces)?;
            f.add(format!("IFCSTYLEDITEM(#{item},(#{style}),$)"))?;
            items.push(item);
        }
        let mut curve_items = Vec::new();
        for (colour, points) in &body.curves {
            let style = match curve_styles.get(colour) {
                Some(&s) => s,
                None => {
                    let s = curve_style(&mut f, *colour)?;
                    curve_styles.insert(*colour, s);
                    s
                }
            };
            let mut coords = String::with_capacity(points.len() * 30);
            coords.push_str("IFCCARTESIANPOINTLIST3D((");
            for (i, p) in points.iter().enumerate() {
                if i > 0 {
                    coords.push(',');
                }
                let _ = write!(coords, "({},{},{})", fixed(p[0], units.decimals), fixed(p[1], units.decimals), fixed(p[2], units.decimals));
            }
            coords.push_str(list_end);
            let list = f.add(coords)?;
            let item = f.add(format!("IFCINDEXEDPOLYCURVE(#{list},$,.F.)"))?;
            f.add(format!("IFCSTYLEDITEM(#{item},(#{style}),$)"))?;
            curve_items.push(item);
        }
        if annotation || !curve_items.is_empty() {
            if annotation_context.is_none() {
                annotation_context = Some(f.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Annotation','Model',*,*,*,*,#{context},$,.MODEL_VIEW.,$)"))?);
            }
        }
        let mut representations = Vec::new();
        if !items.is_empty() {
            representations.push(if annotation {
                f.add(format!("IFCSHAPEREPRESENTATION(#{},'Annotation','Tessellation',{})", annotation_context.unwrap_or(body_context), refs(&items)))?
            } else {
                f.add(format!("IFCSHAPEREPRESENTATION(#{body_context},'Body',{},{})", if swept.is_some() { "'SweptSolid'" } else { "'Tessellation'" }, refs(&items)))?
            });
        }
        if !curve_items.is_empty() {
            representations.push(f.add(format!("IFCSHAPEREPRESENTATION(#{},'Annotation','Curve3D',{})", annotation_context.unwrap_or(body_context), refs(&curve_items)))?);
        }
        let shape = if representations.is_empty() { "$".to_string() } else { format!("#{}", f.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,{})", refs(&representations)))?) };
        let placement = match host {
            Some(host) => placed_in(&mut f, units, host, frame.origin, None)?,
            None => {
                let at = [units.quantise(frame.origin.x), units.quantise(frame.origin.y), units.quantise(frame.origin.z) - elevation];
                placed_at(&mut f, units, storey_placement, at, Some(frame.x).filter(|x| *x != glam::DVec2::X))?
            }
        };
        let global_id = own.as_ref().and_then(|guid| ids.own(guid)).unwrap_or_else(|| ids.get(&key));
        if let Some(host) = host {
            // it voids what it is in, and what stands in it fills it; it is on no storey of its own
            let (host, filler) = (host.entity, filler.map(|p| p.entity));
            let kind = told.iter().find(|(k, _)| k == "PredefinedType").map(|(_, v)| v.as_str()).filter(|v| ["OPENING", "RECESS"].contains(v)).unwrap_or("NOTDEFINED");
            let opening = f.add(format!("IFCOPENINGELEMENT({},$,{},{},{},#{placement},{shape},{},.{kind}.)", text(&global_id), text(&who.name), opt(who.description.as_deref()), opt(who.object_type.as_deref().filter(|t| !t.starts_with("IfcOpening"))), opt(who.tag.as_deref())))?;
            if let Some(record) = record {
                read_sets.of_element(&mut f, &ids, record, opening)?;
            }
            f.add(format!("IFCRELVOIDSELEMENT({},$,$,$,#{host},#{opening})", text(&ids.get(&format!("voids/{key}")))))?;
            if let Some(filler) = filler {
                f.add(format!("IFCRELFILLSELEMENT({},$,$,$,#{opening},#{filler})", text(&ids.get(&format!("fills/{key}")))))?;
            }
            continue;
        }
        let head = format!(
            "{}({},$,{},{},{},#{placement},{shape},{}",
            who.class,
            text(&global_id),
            text(&who.name),
            opt(who.description.as_deref()),
            opt(who.object_type.as_deref()),
            opt(who.tag.as_deref()),
        );
        let element = f.add(if annotation {
            // an annotation has no tag; a predefined type in IFC 4x3 only
            format!(
                "IFCANNOTATION({},$,{},$,{},#{placement},{shape}{})",
                text(&global_id),
                text(&who.name),
                opt(who.object_type.as_deref()),
                if x3 { ",.NOTDEFINED." } else { "" },
            )
        } else {
            // how big it is, where its class has room for that: as its definition or its file says
            let metres = |k: &str| prop(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0);
            let overall = made.as_ref().and_then(types::overall).or_else(|| Some([metres("Overall height (m)")?, metres("Overall width (m)")?]));
            let sizes = Sizes { overall, bar: made.as_ref().and_then(types::bar), grade: prop("Grade").map(str::to_string), bolt: piece.and_then(|p| p.bolt_size()) };
            format!("{head}{})", after_tag(who.class, who.predefined, x3, &sizes, &in_units))
        })?;
        // a modelled element's type, by its name, and what of the library has property sets for it
        // or a mark (that of its service type before that of its profile)
        let bare = annotation || matches!(who.class, "IFCSPACE" | "IFCSPATIALZONE" | "IFCVIRTUALELEMENT");
        let made_type = made.as_ref().filter(|_| !bare && !tekla && record.is_none() && types::has_type(who.class, x3)).and_then(|e| types::type_name(e, &props, object));
        let mut sets_of = made.as_ref().filter(|_| told_of_types).map(|e| types::items_of(e, &linear_types)).unwrap_or_default();
        let mark = sets_of.iter().find_map(|item| marks.get(item)).cloned();
        sets_of.retain(|item| own_sets.contains_key(item));
        let typed = made_type.is_some();
        if read::class_of(&props).is_some() {
            // the sets of its file, as they are there; else its properties by the sets they name
            // (those of a site are with the site, where the file written has it)
            if let Some(record) = record.filter(|record| !read_site.is(record)) {
                read_sets.of_element(&mut f, &ids, record, element)?;
            }
            for (set, rows) in read::grouped(&model.format, who.class, &props, record.is_some()) {
                read_set(&mut f, &ids, &format!("{key}/{set}"), &set, &rows, element)?;
            }
        } else {
            // what IFC has a property set of its own for goes there, the rest in the model's
            let (common, mut props_own) = common_properties(who.class, &props);
            // the property sets of its type's own stand on its type; on itself when IFC has no
            // type for it
            for set in sets_of.iter().flat_map(|item| &own_sets[item]) {
                let Some((name, rows)) = set.told() else { continue };
                let named = |key: &str| key.strip_prefix(name).and_then(|k| k.strip_prefix('.')).is_some_and(|k| rows.iter().any(|(row, _)| *row == k));
                let (told, rest): (Vec<_>, Vec<_>) = props_own.into_iter().partition(|(k, _)| named(k));
                props_own = rest;
                if !typed {
                    let rows: Vec<(String, String)> = told.into_iter().map(|(k, v)| (k[name.len() + 1..].to_string(), v)).collect();
                    related_set(&mut f, &ids, &format!("{key}/{name}"), name, &rows, element)?;
                }
            }
            common_set(&mut f, &ids, &key, who.class, &common, element)?;
            property_set(&mut f, &ids, &key, &model.format, &props_own, element)?;
        }
        if let Some(quantities) = made.as_ref().and_then(|e| types::quantities(who.class, e, volume, modelled.as_ref().and_then(|m| m.run_length(e.id)))) {
            types::write_quantities(&mut f, &ids, &key, &quantities, element)?;
        }
        if let (true, Key::Element(id)) = (whole, &product.key) {
            assembled.push((*id, element, Vec::new()));
        }

        // a space is part of its storey (IfcRelAggregates), not contained in it
        if let Key::Assembly(id, _) | Key::Piece(id, _) = product.key {
            // part of its element, which is in the storey
            if let Some((_, _, units)) = assembled.iter_mut().find(|(of, _, _)| *of == id) {
                units.push(element);
            }
        } else if who.class == "IFCSPACE" {
            spaces[storey].push(element);
        } else {
            contained[storey].push(element);
        }
        // a build-up is a layer set, a modelled member a profile of its material; else the
        // materials the properties name (a space is made of nothing)
        let build_up = if bare { None } else { made.as_ref().map_or_else(|| read::class_of(&props).and_then(|_| read_layers(&props)), |e| layered(e, &props)) };
        let profile = made.as_ref().filter(|_| matches!(who.class, "IFCBEAM" | "IFCCOLUMN" | "IFCMEMBER" | "IFCPILE")).and_then(|_| Some((prop("Profile")?.to_string(), prop("Material").or(prop("Grade"))?.to_string())));
        let mats = if build_up.is_some() || profile.is_some() || bare {
            Vec::new()
        } else if tekla {
            tekla_material.iter().map(|(m, _)| m.clone()).collect()
        } else {
            materials(&props)
        };
        let mut of_what = None;
        if let Some(build_up) = build_up {
            let at = build_ups.iter().position(|b| *b == build_up).unwrap_or(build_ups.len());
            if at == build_ups.len() {
                build_ups.push(build_up);
            }
            of_what = Some(types::Made::BuildUp(at));
            match by_build_up.iter_mut().find(|(b, _)| *b == (at, lies)) {
                Some((_, list)) => list.push(element),
                None => by_build_up.push(((at, lies), vec![element])),
            }
        }
        if let Some(profile) = profile {
            let at = profiles.iter().position(|p| *p == profile).unwrap_or(profiles.len());
            if at == profiles.len() {
                profiles.push(profile);
                by_profile.push(Vec::new());
            }
            of_what = Some(types::Made::Profile(at));
            by_profile[at].push(element);
        }
        // its type: that of its file, that of its definition, or the family type it is one of
        let said_type = source.and_then(|r| Some((r, r.facts.type_of(r.id)?)));
        let of_type = if bare || tekla || !types::has_type(who.class, x3) {
            None
        } else if let (Some((r, of)), None) = (said_type, &made) {
            let said = |k: &str| told.iter().find(|(key, _)| key.strip_prefix("Type.") == Some(k)).map(|(_, v)| v.clone());
            let kind = said("PredefinedType").and_then(|k| classes::class(who.class, x3)?.kind(&k)).unwrap_or("NOTDEFINED");
            Some(types::Type { class: who.class, name: said("Name").unwrap_or_default(), kind, record: record.map(|_| (r.file, of)), made: of_what, bolt: None, sets_of: Vec::new(), mark: None })
        } else if record.is_some() {
            None
        } else {
            let name = match &made {
                Some(_) => made_type,
                // (the bolts of one size and class are of one type)
                None if piece.is_some_and(|p| p.bolt.is_some()) => Some(who.name.clone()),
                None => prop("family").zip(prop("type")).map(|(family, ty)| format!("{family}:{ty}")),
            };
            name.map(|name| types::Type { class: who.class, name, kind: who.predefined, record: None, made: of_what, bolt: piece.and_then(|p| p.bolt_size()), sets_of, mark })
        };
        if let Some(ty) = of_type {
            match by_type.iter_mut().find(|(t, _)| *t == ty) {
                Some((_, list)) => list.push(element),
                None => by_type.push((ty, vec![element])),
            }
        }
        // the classes its file gives it
        for class in source.map_or_else(Vec::new, |r| r.facts.codes_of(r.id)) {
            // (a file that has no code apart has it before the name)
            let said = if class.code.is_empty() { &class.name } else { &class.code };
            let code = said.split(' ').next().unwrap_or_default();
            // (one that is described elsewhere than the suite has it is written as its file has it)
            let known = || bim_library::nlsfb::valid(code) && (class.uri.is_empty() || class.uri == bim_library::nlsfb::uri(code));
            if class.system.to_ascii_uppercase().replace(['-', ' '], "").contains("NLSFB") && known() {
                match by_code.iter_mut().find(|(c, _)| c == code) {
                    Some((_, list)) if list.last() == Some(&element) => {}
                    Some((_, list)) => list.push(element),
                    None => by_code.push((code.to_string(), vec![element])),
                }
            } else {
                match by_class.iter_mut().find(|(c, _)| *c == class) {
                    // (of the element and of its type both)
                    Some((_, list)) if list.last() == Some(&element) => {}
                    Some((_, list)) => list.push(element),
                    None => by_class.push((class, vec![element])),
                }
            }
        }
        if !mats.is_empty() {
            match by_material.iter_mut().find(|(m, _)| *m == mats) {
                Some((_, list)) => list.push(element),
                None => by_material.push((mats, vec![element])),
            }
        }
        if let Some(code) = props.iter().find(|(k, _)| k == NLSFB).map(|(_, v)| v.trim()).filter(|code| bim_library::nlsfb::valid(code)) {
            match by_code.iter_mut().find(|(c, _)| c == code) {
                // (of the file and of a property both)
                Some((_, list)) if list.last() == Some(&element) => {}
                Some((_, list)) => list.push(element),
                None => by_code.push((code.to_string(), vec![element])),
            }
        }
        // its presentation layer: the layer it is drawn in; Tekla's export: its phase
        let layer = if tekla { prop("Phase name").unwrap_or(&product.layer) } else { &product.layer };
        match by_layer.iter_mut().find(|(l, _)| l == layer) {
            Some((_, list)) => list.extend(&representations),
            None => by_layer.push((layer.to_string(), representations)),
        }
        if let Key::Element(id) = product.key {
            if made.is_some() {
                modelled_ids.insert(model.element_key(id).source, id);
            }
            if who.class == "IFCSPACE" && prop(super::ifcx::DERIVED).is_some() {
                rooms.push((id, product.ranges.clone(), prop("level").is_some()));
                if let Some(zone) = prop("Zone").map(str::trim).filter(|zone| !zone.is_empty()) {
                    room_zones.entry(zone.to_string()).or_default().push(element);
                }
            }
            written.insert(id, Placed { entity: element, storey, reach, placement, frame, key });
        }
    }
    let gridded = !grid_layers.is_empty();
    by_layer.extend(grid_layers);

    // the openings of the walls: each voids its wall and is filled by what stands in it
    let mut numbers: HashMap<u64, u32> = HashMap::new();
    for v in &voids {
        let Some(host) = written.get(&v.host) else { continue };
        let (wall, (lo, hi)) = (host.entity, host.reach);
        // named after the opening it is, or what stands in it: those stay when another is made
        let own = v.by.and_then(|id| node_id(model, id));
        let key = match (&own, v.filler.and_then(|id| written.get(&id))) {
            (Some(guid), _) => format!("element/{guid}"),
            (None, Some(filler)) => format!("{}/of/{}", host.key, filler.key),
            (None, None) => {
                let number = numbers.entry(v.host).or_insert(0);
                *number += 1;
                format!("{}/{number}", host.key)
            }
        };
        // only where the wall is drawn: else the definition and what is shown went apart
        let middle = v.origin + glam::DVec3::Z * (v.height / 2.0);
        if middle.cmplt(lo - 0.05).any() || middle.cmpgt(hi + 0.05).any() {
            continue;
        }
        let placement = placed_in(&mut f, units, host, v.origin, Some(v.along))?;
        let up = f.add("IFCDIRECTION((0.,0.,1.))")?;
        let tapered = v.own.as_ref().and_then(|o| o.tapered.as_ref());
        let (kind, solid) = if let Some(body) = tapered {
            // one with a draft has flat faces that are not square to each other: they are given
            let across = glam::DVec2::new(-v.along.y, v.along.x);
            let mut points = Vec::new();
            for p in &body.positions {
                let at = *p - v.origin;
                points.push(f.add(format!("IFCCARTESIANPOINT(({},{},{}))", q(at.truncate().dot(v.along)), q(at.truncate().dot(across)), q(at.z)))?);
            }
            let mut faces = Vec::new();
            for ring in body.faces.iter().flat_map(|face| face.rings.first()) {
                let loop_of = f.add(format!("IFCPOLYLOOP({})", refs(&ring.iter().map(|i| points[*i as usize]).collect::<Vec<_>>())))?;
                let bound = f.add(format!("IFCFACEOUTERBOUND(#{loop_of},.T.)"))?;
                faces.push(f.add(format!("IFCFACE((#{bound}))"))?);
            }
            let shell = f.add(format!("IFCCLOSEDSHELL({})", refs(&faces)))?;
            ("Brep", f.add(format!("IFCFACETEDBREP(#{shell})"))?)
        } else {
        // a box from the middle of its bottom: its width along the wall, through the wall, up
        let centre = f.add("IFCCARTESIANPOINT((0.,0.))")?;
        let position = f.add(format!("IFCAXIS2PLACEMENT2D(#{centre},$)"))?;
        let profile = f.add(format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,#{position},{},{})", q(v.width), q(v.depth)))?;
        let solid_at = f.add(format!("IFCAXIS2PLACEMENT3D(#{origin},$,$)"))?;
        ("SweptSolid", f.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{solid_at},#{up},{})", q(v.height)))?)
        };
        let representation = f.add(format!("IFCSHAPEREPRESENTATION(#{body_context},'Body','{kind}',(#{solid}))"))?;
        let shape = f.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{representation}))"))?;
        let opening = f.add(format!(
            "IFCOPENINGELEMENT({},$,{},$,$,#{placement},#{shape},$,.OPENING.)",
            text(&own.as_ref().and_then(|guid| ids.own(guid)).unwrap_or_else(|| ids.get(&format!("opening/{key}")))),
            text(v.own.as_ref().map_or("Opening", |o| o.name.as_str()))
        ))?;
        if let Some(own) = &v.own {
            property_set(&mut f, &ids, &format!("opening/{key}"), "OpenAEC_Opening", &own.properties, opening)?;
        }
        f.add(format!("IFCRELVOIDSELEMENT({},$,$,$,#{wall},#{opening})", text(&ids.get(&format!("voids/{key}")))))?;
        if let Some(filler) = v.filler.and_then(|id| written.get(&id)).map(|p| p.entity) {
            f.add(format!("IFCRELFILLSELEMENT({},$,$,$,#{opening},#{filler})", text(&ids.get(&format!("fills/{key}")))))?;
        }
    }
    // the building services: the ports of each element (nested in it), the connections between
    // them, and a system for all that is connected in one service
    let services = modelled.as_ref().map(|m| m.services()).unwrap_or_default();
    let mut port_ids: Vec<Option<(u64, String)>> = vec![None; services.ports.len()];
    let mut nested: Vec<(u64, u64, Vec<u64>)> = Vec::new();
    for (k, port) in services.ports.iter().enumerate() {
        let Some(of) = written.get(&port.of) else { continue };
        let at = match nested.iter().position(|(of, ..)| *of == port.of) {
            Some(at) => at,
            None => {
                nested.push((port.of, of.entity, Vec::new()));
                nested.len() - 1
            }
        };
        let number = nested[at].2.len() + 1;
        let placement = placed_in(&mut f, units, of, port.at, None)?;
        let key = format!("{}/{number}", of.key);
        let id = f.add(format!(
            "IFCDISTRIBUTIONPORT({},$,'Port {number}',$,$,#{placement},$,.NOTDEFINED.,.{}.,.{}.)",
            text(&ids.get(&format!("port/{key}"))),
            port.kind,
            port.system
        ))?;
        nested[at].2.push(id);
        port_ids[k] = Some((id, key));
    }
    for (of, element, ports) in &nested {
        f.add(format!("IFCRELNESTS({},$,$,$,#{element},{})", text(&ids.get(&format!("ports/{}", written[of].key))), refs(ports)))?;
    }
    for (a, b) in &services.pairs {
        if let (Some((a, one)), Some((b, other))) = (&port_ids[*a], &port_ids[*b]) {
            f.add(format!("IFCRELCONNECTSPORTS({},$,$,$,#{a},#{b},$)", text(&ids.get(&format!("connects/{one}/{other}")))))?;
        }
    }
    for system in &services.systems {
        let members: Vec<u64> = system.members.iter().filter_map(|id| written.get(id)).map(|p| p.entity).collect();
        if members.is_empty() {
            continue;
        }
        let entity = f.add(format!("IFCDISTRIBUTIONSYSTEM({},$,{},$,$,$,.{}.)", text(&ids.get(&format!("system/{}", system.name))), text(&system.name), system.kind))?;
        f.add(format!("IFCRELASSIGNSTOGROUP({},$,$,$,{},$,#{entity})", text(&ids.get(&format!("system/{}/members", system.name))), refs(&members)))?;
    }
    // the rooms of a zone, over all storeys
    for (zone, members) in &room_zones {
        let entity = f.add(format!("IFCZONE({},$,{},$,$,$)", text(&ids.get(&format!("zone/{zone}"))), text(zone)))?;
        f.add(format!("IFCRELASSIGNSTOGROUP({},$,$,$,{},$,#{entity})", text(&ids.get(&format!("zone/{zone}/members"))), refs(members)))?;
    }
    // the piles of a driving zone: in their storey, and referenced in the zone they belong to
    for (zone, piles) in modelled.as_ref().map(|m| m.zones()).unwrap_or_default() {
        let Some(&Placed { entity: zone, ref key, .. }) = written.get(&zone) else { continue };
        let piles: Vec<u64> = piles.iter().filter_map(|id| written.get(id)).map(|p| p.entity).collect();
        if !piles.is_empty() {
            f.add(format!("IFCRELREFERENCEDINSPATIALSTRUCTURE({},$,$,$,{},#{zone})", text(&ids.get(&format!("piles/{key}"))), refs(&piles)))?;
        }
    }
    // the labels of the plans and sections: an IfcAnnotation each, assigned to the element it
    // labels, that of a room to its IfcSpace
    for (view, label) in document.all_labels() {
        let id = match (label.room, &label.read) {
            (Some(at), _) => {
                // (in a section the point is one of its drawing: the level is the one under it)
                let (level, at) = match (document.plan(view), document.section(view)) {
                    (Some(plan), _) => (&plan.level, at),
                    (None, Some(section)) => {
                        let [origin, u, v] = section.frame();
                        let point: [f64; 3] = std::array::from_fn(|i| origin[i] + u[i] * at[0] + v[i] * at[1]);
                        let under = document.levels().iter().filter(|l| l.elevation <= point[2] + 1e-6).max_by(|a, b| a.elevation.total_cmp(&b.elevation));
                        let Some(level) = under else { continue };
                        (&level.path, [point[0], point[1]])
                    }
                    _ => continue,
                };
                let on = |id: &u64| written.get(id).and_then(|p| levels.get(p.storey)).is_some_and(|(_, _, path)| path == level);
                rooms.iter().find(|(id, ranges, says)| (!says || on(id)) && covers(model, ranges, at)).map(|(id, ..)| *id)
            }
            (None, Some(_)) => Some(label.element),
            // (alone in the file the modelled elements have their own ids)
            (None, None) => modelled_ids.get(&label.element).copied().or_else(|| model.keys.is_empty().then_some(label.element)),
        };
        let Some(&Placed { entity: element, storey, key: ref of, .. }) = id.and_then(|id| written.get(&id)) else { continue };
        if label.last.trim().is_empty() {
            continue;
        }
        let key = format!("label/{view}/{of}/{}", label.ty);
        let annotation = f.add(format!("IFCANNOTATION({},$,{},$,'Label',$,${})", text(&ids.get(&key)), text(&label.last), if x3 { ",.NOTDEFINED." } else { "" }))?;
        f.add(format!("IFCRELASSIGNSTOPRODUCT({},$,$,$,(#{annotation}),$,#{element})", text(&ids.get(&format!("assigns/{key}")))))?;
        contained[storey].push(annotation);
    }
    // the grid lines, an IfcGrid of the lowest storey: one set of axes each way (Tekla's are
    // written already, one grid per level)
    let numbered = |g: &crate::model::GridLine| (g.b[1] - g.a[1]).abs() > (g.b[0] - g.a[0]).abs();
    let (u_lines, v_lines): (Vec<&crate::model::GridLine>, Vec<&crate::model::GridLine>) = model.project.grids.iter().partition(|g| numbered(g));
    if !gridded && !u_lines.is_empty() && !v_lines.is_empty() {
        let footprint = f.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('FootPrint','Model',*,*,*,*,#{context},$,.MODEL_VIEW.,$)"))?;
        let Storey { placement: storey_placement, elevation, .. } = storeys[0];
        let q = |x: f32| fixed(units.quantise(x as f64), units.decimals);
        let axes_of = |lines: &[&crate::model::GridLine], f: &mut Step<_>| -> io::Result<(Vec<u64>, Vec<u64>)> {
            let (mut axes, mut curves) = (Vec::new(), Vec::new());
            for g in lines {
                // (a curved one through the points of its arc)
                let mut points = Vec::new();
                for p in g.points() {
                    points.push(f.add(format!("IFCCARTESIANPOINT(({},{}))", q(p[0]), q(p[1])))?);
                }
                let curve = f.add(format!("IFCPOLYLINE({})", refs(&points)))?;
                axes.push(f.add(format!("IFCGRIDAXIS({},#{curve},.T.)", text(&g.name)))?);
                curves.push(curve);
            }
            Ok((axes, curves))
        };
        let (u_axes, mut curves) = axes_of(&u_lines, &mut f)?;
        let (v_axes, more) = axes_of(&v_lines, &mut f)?;
        curves.extend(more);
        let point = f.add(format!("IFCCARTESIANPOINT((0.,0.,{}))", fixed(-elevation, units.decimals)))?;
        let axes = f.add(format!("IFCAXIS2PLACEMENT3D(#{point},$,$)"))?;
        let placement = f.add(format!("IFCLOCALPLACEMENT(#{storey_placement},#{axes})"))?;
        let set = f.add(format!("IFCGEOMETRICCURVESET({})", refs(&curves)))?;
        let representation = f.add(format!("IFCSHAPEREPRESENTATION(#{footprint},'FootPrint','GeometricCurveSet',(#{set}))"))?;
        let shape = f.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{representation}))"))?;
        let grid = f.add(format!(
            "IFCGRID({},$,'Grid',$,$,#{placement},#{shape},{},{},$,.{}.)",
            text(&ids.get("grid")),
            refs(&u_axes),
            refs(&v_axes),
            grid_kind(&u_lines, &v_lines)
        ))?;
        contained[0].push(grid);
    }

    // relations
    for (id, element, units) in assembled.iter().filter(|(_, _, units)| !units.is_empty()) {
        f.add(format!("IFCRELAGGREGATES({},$,$,$,#{element},{})", text(&ids.get(&format!("assemblies/{}", written[id].key))), refs(units)))?;
    }
    for (i, elements) in spaces.iter().enumerate().filter(|(_, e)| !e.is_empty()) {
        f.add(format!("IFCRELAGGREGATES({},$,$,$,#{},{})", text(&ids.get(&format!("spaces/{}", storeys[i].key))), storeys[i].entity, refs(elements)))?;
    }
    for (i, elements) in contained.iter().enumerate().filter(|(_, e)| !e.is_empty()) {
        f.add(format!(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE({},$,$,$,{},#{})",
            text(&ids.get(&format!("contained/{}", storeys[i].key))),
            refs(elements),
            storeys[i].entity
        ))?;
    }
    // NL-SfB: the classification once, a reference per code, and the elements of each code
    if !by_code.is_empty() {
        let classification = f.add("IFCCLASSIFICATION('BNA','2005',$,'NL-SfB',$,'https://identifier.buildingsmart.org/uri/nlsfb/nlsfb2005/2.2',$)".to_string())?;
        for (code, elements) in &by_code {
            let name = bim_library::nlsfb::group_name(code, bim_library::Lang::En).unwrap_or_default();
            let reference = f.add(format!("IFCCLASSIFICATIONREFERENCE({},{},{},#{classification},$,$)", text(&bim_library::nlsfb::uri(code)), text(code), text(name)))?;
            f.add(format!("IFCRELASSOCIATESCLASSIFICATION({},$,$,$,{},#{reference})", text(&ids.get(&format!("nlsfb/{code}"))), refs(elements)))?;
        }
    }
    // the other classifications a file that was read has, by their names
    let mut systems: HashMap<&str, u64> = HashMap::new();
    for (Class { system, code, name, uri }, elements) in &by_class {
        let classification = match systems.get(system.as_str()) {
            Some(&id) => id,
            None => {
                let id = f.add(format!("IFCCLASSIFICATION($,$,$,{},$,$,$)", text(system)))?;
                systems.insert(system, id);
                id
            }
        };
        let given = |of: &str| if of.is_empty() { "$".to_string() } else { text(of) };
        let reference = f.add(format!("IFCCLASSIFICATIONREFERENCE({},{},{},#{classification},$,$)", given(uri), given(code), given(name)))?;
        let class = format!("{code} {name}");
        f.add(format!("IFCRELASSOCIATESCLASSIFICATION({},$,$,$,{},#{reference})", text(&ids.get(&format!("class/{system}/{}", class.trim()))), refs(elements)))?;
    }
    for (mats, elements) in &by_material {
        let mut one = Vec::new();
        for m in mats {
            let id = match material_ids.get(m) {
                Some(&id) => id,
                None => {
                    let id = f.add(format!("IFCMATERIAL({},$,{})", text(m), opt(categories.get(m).map(String::as_str))))?;
                    material_ids.insert(m.clone(), id);
                    id
                }
            };
            one.push(id);
        }
        let material = if one.len() == 1 {
            one[0]
        } else {
            let mut constituents = Vec::new();
            for (m, id) in mats.iter().zip(&one) {
                constituents.push(f.add(format!("IFCMATERIALCONSTITUENT({},$,#{id},$,$)", text(m)))?);
            }
            f.add(format!("IFCMATERIALCONSTITUENTSET({},$,{})", text(&mats.join(", ")), refs(&constituents)))?
        };
        f.add(format!(
            "IFCRELASSOCIATESMATERIAL({},$,$,$,{},#{material})",
            text(&ids.get(&format!("material/{}", mats.join("|")))),
            refs(elements)
        ))?;
    }
    let mut layer_sets = Vec::new();
    for build_up in &build_ups {
        let mut layers = Vec::new();
        for (name, thickness, cavity) in &build_up.layers {
            let material = match material_ids.get(name) {
                Some(&id) => id,
                None => {
                    let id = f.add(format!("IFCMATERIAL({},$,$)", text(name)))?;
                    material_ids.insert(name.clone(), id);
                    id
                }
            };
            let ventilated = match cavity {
                Some(true) => ".T.",
                Some(false) => ".F.",
                None => "$",
            };
            layers.push(f.add(format!("IFCMATERIALLAYER(#{material},{},{ventilated},{},$,$,$)", in_units(*thickness), text(name)))?);
        }
        let name = Some(build_up.name.as_str()).filter(|n| !n.is_empty());
        layer_sets.push(f.add(format!("IFCMATERIALLAYERSET({},{},$)", refs(&layers), opt(name)))?);
    }
    for ((at, lies), elements) in &by_build_up {
        let (set, build_up) = (layer_sets[*at], &build_ups[*at]);
        let total: f64 = build_up.layers.iter().map(|l| l.1).sum();
        let (how, usage) = match lies {
            Lies::Across => ("across", f.add(format!("IFCMATERIALLAYERSETUSAGE(#{set},.AXIS2.,.POSITIVE.,{},$)", in_units(-total / 2.0)))?),
            Lies::Down => ("down", f.add(format!("IFCMATERIALLAYERSETUSAGE(#{set},.AXIS3.,.NEGATIVE.,0.,$)"))?),
            Lies::Askew => ("set", set),
        };
        f.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,{},#{usage})", text(&ids.get(&format!("layers/{}/{how}", build_up.name))), refs(elements)))?;
    }
    let mut profile_sets = Vec::new();
    for ((profile, name), elements) in profiles.iter().zip(&by_profile) {
        let material = match material_ids.get(name) {
            Some(&id) => id,
            None => {
                let id = f.add(format!("IFCMATERIAL({},$,$)", text(name)))?;
                material_ids.insert(name.clone(), id);
                id
            }
        };
        let of = f.add(format!("IFCPROFILEDEF(.AREA.,{})", text(profile)))?;
        let of = f.add(format!("IFCMATERIALPROFILE({},$,#{material},#{of},$,$)", text(profile)))?;
        let set = f.add(format!("IFCMATERIALPROFILESET({},$,(#{of}),$)", text(profile)))?;
        profile_sets.push(set);
        f.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,{},#{set})", text(&ids.get(&format!("profile/{profile}/{name}"))), refs(elements)))?;
    }
    // the types, with what all of a type are made of
    for (ty, elements) in &by_type {
        let sets = match ty.record.and_then(|record| Some((read::of_file(model, record.0)?, record))) {
            Some((facts, record)) => read_sets.of_type(&mut f, &ids, facts, record)?,
            None => {
                let mut sets = Vec::new();
                for (item, set) in ty.sets_of.iter().flat_map(|item| own_sets[item].iter().map(move |set| (item, set))) {
                    let Some((name, rows)) = set.told() else { continue };
                    let rows: Vec<(String, String)> = rows.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                    let key = format!("type/{}/{}/{}/{item}/{name}", ty.class, ty.kind, ty.name);
                    sets.extend(value_set(&mut f, &ids, &key, name, &rows)?);
                }
                sets
            }
        };
        let of_library: String = ty.sets_of.iter().map(|item| format!("/{item}")).collect();
        let key = format!("type/{}/{}/{}/{}{of_library}", ty.class, ty.kind, ty.name, ty.record.map(read::seed).unwrap_or_default());
        let entity = ty.write(&mut f, &ids.get(&key), &sets)?;
        f.add(format!("IFCRELDEFINESBYTYPE({},$,$,$,{},#{entity})", text(&ids.get(&format!("{key}/of"))), refs(elements)))?;
        if let Some(made) = ty.made {
            let set = match made {
                types::Made::BuildUp(at) => layer_sets[at],
                types::Made::Profile(at) => profile_sets[at],
            };
            f.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{entity}),#{set})", text(&ids.get(&format!("{key}/material")))))?;
        }
    }
    read_sets.finish(&mut f, &ids)?;
    material_properties(&mut f, model, &material_ids, x3)?;
    for (name, representations) in by_layer.iter().filter(|(_, r)| !r.is_empty()) {
        f.add(format!("IFCPRESENTATIONLAYERASSIGNMENT({},$,{},$)", text(name), refs(representations)))?;
    }

    writeln!(f.out, "ENDSEC;")?;
    writeln!(f.out, "END-ISO-10303-21;")?;
    Ok(())
}

/// A surface style for a colour (sRGB8, alpha 255 = opaque), named `name` or after its colour
/// (`#RRGGBB`).
fn surface_style(f: &mut Step<impl Write>, c: [u8; 4], name: Option<&str>) -> io::Result<u64> {
    let ratio = |v: u8| real(v as f64 / 255.0);
    let colour = f.add(format!("IFCCOLOURRGB($,{},{},{})", ratio(c[0]), ratio(c[1]), ratio(c[2])))?;
    let shading = f.add(format!("IFCSURFACESTYLESHADING(#{colour},{})", real(1.0 - c[3] as f64 / 255.0)))?;
    let name = name.map_or_else(|| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]), str::to_string);
    f.add(format!("IFCSURFACESTYLE({},.BOTH.,(#{shading}))", text(&name)))
}

/// Where Tekla's export puts things: the storeys of the model's locations (its Organizer) by name
/// and height, the one for objects without, and the building's name where the locations give
/// one. Without locations, one storey 'Unknown' at zero, as Tekla's export without them.
#[derive(Default)]
struct TeklaPlaces {
    storeys: Vec<(String, f64)>,
    /// The storey of objects without a location.
    unplaced: usize,
    /// Whether any object names its storey: without one the levels of the project are the
    /// storeys, each object on the highest at or below it.
    named: bool,
    building: Option<String>,
}

impl TeklaPlaces {
    fn of(model: &Model, document: &Document) -> Self {
        let mut names: Vec<String> = Vec::new();
        let mut buildings: Vec<String> = Vec::new();
        let mut any_unplaced = false;
        let mut ids: Vec<&u64> = model.props.keys().collect();
        ids.sort();
        for id in ids {
            let props = model.element_props(*id);
            let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.trim()).filter(|v| !v.is_empty());
            if get("Type").is_some_and(tekla_left_out) {
                continue;
            }
            match get("Storey") {
                Some(s) if !names.iter().any(|n| n == s) => names.push(s.to_string()),
                Some(_) => {}
                None => any_unplaced = true,
            }
            if let Some(b) = get("Building").filter(|b| !buildings.iter().any(|n| n == b)) {
                buildings.push(b.to_string());
            }
        }
        // a storey's height: the level of its name, else zero
        let height = |name: &str| document.levels().iter().find(|l| l.name == name).map_or(0.0, |l| l.elevation);
        let mut storeys: Vec<(String, f64)> = names.iter().map(|n| (n.clone(), height(n))).collect();
        storeys.sort_by(|a, b| a.1.total_cmp(&b.1));
        if any_unplaced || storeys.is_empty() {
            storeys.push(("Unknown".to_string(), 0.0));
        }
        let unplaced = storeys.len() - 1;
        let building = (buildings.len() == 1).then(|| buildings.remove(0));
        TeklaPlaces { storeys, unplaced, named: !names.is_empty(), building }
    }

    /// The storey of an object in the storey `name` of the locations.
    fn storey(&self, name: Option<&str>) -> usize {
        name.and_then(|n| self.storeys.iter().position(|(s, _)| s == n)).unwrap_or(self.unplaced)
    }
}

/// The project's postal address (Tekla's project information), when it has a town or country.
fn postal_address<'a>(f: &mut Step<impl Write>, info: &impl Fn(&str) -> Option<&'a str>) -> io::Result<Option<u64>> {
    if info("Town").is_none() && info("Country").is_none() {
        return Ok(None);
    }
    let lines = info("Address").map_or("$".to_string(), |a| format!("({})", text(a)));
    Ok(Some(f.add(format!(
        "IFCPOSTALADDRESS($,$,$,$,{lines},{},{},{},{},{})",
        opt(info("Postal box")),
        opt(info("Town")),
        opt(info("Region")),
        opt(info("Postal code")),
        opt(info("Country")),
    ))?))
}

/// What kind of grid these lines make: a rectangular one when all are straight, those of each way
/// parallel and the two ways square to each other.
fn grid_kind(u: &[&crate::model::GridLine], v: &[&crate::model::GridLine]) -> &'static str {
    let way = |g: &crate::model::GridLine| glam::DVec2::new((g.b[0] - g.a[0]) as f64, (g.b[1] - g.a[1]) as f64).normalize_or_zero();
    let Some(first) = u.first().map(|g| way(g)) else { return "IRREGULAR" };
    let straight = u.iter().chain(v).all(|g| g.points().len() == 2);
    let square = u.iter().all(|g| way(g).perp_dot(first).abs() < 1e-3) && v.iter().all(|g| way(g).dot(first).abs() < 1e-3);
    if straight && square { "RECTANGULAR" } else { "IRREGULAR" }
}

/// An IfcGrid at a level, as Tekla's export writes one per level of its grids: the grid lines
/// that run along y as its U axes, those along x as its V axes, each a 2D line in the grid's
/// placement; with its 'FootPrint' representation. `None` without lines both ways.
#[allow(clippy::too_many_arguments)]
fn grid(
    f: &mut Step<impl Write>,
    ids: &Guids,
    schema: Schema,
    units: Units,
    lines: &[crate::model::GridLine],
    name: &str,
    elevation: f64,
    building_placement: u64,
    footprint: u64,
) -> io::Result<Option<(u64, u64)>> {
    let mut u: Vec<&crate::model::GridLine> = Vec::new();
    let mut v: Vec<&crate::model::GridLine> = Vec::new();
    let mut seen: HashSet<(String, [i64; 4])> = HashSet::new();
    for line in lines {
        let ends = [line.a[0], line.a[1], line.b[0], line.b[1]].map(|c| units.quantise(c as f64));
        if !seen.insert((line.name.clone(), ends)) || (ends[0], ends[1]) == (ends[2], ends[3]) {
            continue;
        }
        if (ends[2] - ends[0]).abs() <= (ends[3] - ends[1]).abs() {
            u.push(line);
        } else {
            v.push(line);
        }
    }
    if u.is_empty() || v.is_empty() {
        return Ok(None);
    }
    let list_end = if schema == Schema::Ifc4x3 { "),$)" } else { "))" };
    let mut curves = Vec::new();
    let mut axes = |f: &mut Step<_>, lines: &[&crate::model::GridLine]| -> io::Result<Vec<u64>> {
        let mut out = Vec::new();
        for line in lines {
            let c = |x: f32| fixed(units.quantise(x as f64), units.decimals);
            let points = f.add(format!("IFCCARTESIANPOINTLIST2D((({},{}),({},{})){list_end}", c(line.a[0]), c(line.a[1]), c(line.b[0]), c(line.b[1])))?;
            let curve = f.add(format!("IFCINDEXEDPOLYCURVE(#{points},$,.F.)"))?;
            curves.push(curve);
            out.push(f.add(format!("IFCGRIDAXIS({},#{curve},.T.)", text(&line.name)))?);
        }
        Ok(out)
    };
    let kind = grid_kind(&u, &v);
    let u = axes(f, &u)?;
    let v = axes(f, &v)?;
    let point = f.add(format!("IFCCARTESIANPOINT((0.,0.,{}))", fixed(units.quantise(elevation), units.decimals)))?;
    let placement = f.add(format!("IFCAXIS2PLACEMENT3D(#{point},$,$)"))?;
    let placement = f.add(format!("IFCLOCALPLACEMENT(#{building_placement},#{placement})"))?;
    let set = f.add(format!("IFCGEOMETRICCURVESET({})", refs(&curves)))?;
    let representation = f.add(format!("IFCSHAPEREPRESENTATION(#{footprint},'FootPrint','GeometricCurveSet',(#{set}))"))?;
    let shape = f.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{representation}))"))?;
    let grid = f.add(format!(
        "IFCGRID({},$,{},$,$,#{placement},#{shape},{},{},$,.{kind}.)",
        text(&ids.get(&format!("grid/{name}"))),
        text(name),
        refs(&u),
        refs(&v),
    ))?;
    Ok(Some((grid, representation)))
}

/// A placement at `at` (quantised) in placement `of`, its x axis along `x` in plan (`None`: as
/// that of `of`).
fn placed_at(f: &mut Step<impl Write>, units: Units, of: u64, at: [i64; 3], x: Option<glam::DVec2>) -> io::Result<u64> {
    let point = f.add(format!("IFCCARTESIANPOINT(({},{},{}))", fixed(at[0], units.decimals), fixed(at[1], units.decimals), fixed(at[2], units.decimals)))?;
    let turn = match x {
        Some(x) => {
            let up = f.add("IFCDIRECTION((0.,0.,1.))")?;
            let along = f.add(format!("IFCDIRECTION(({},{},0.))", ratio(x.x), ratio(x.y)))?;
            format!("#{up},#{along}")
        }
        None => "$,$".to_string(),
    };
    let axes = f.add(format!("IFCAXIS2PLACEMENT3D(#{point},{turn})"))?;
    f.add(format!("IFCLOCALPLACEMENT(#{of},#{axes})"))
}

/// A placement at `at` (metres, world) in that of an element, its x axis along `x` in plan (`None`:
/// along that of the world): what is of an element goes with it.
fn placed_in(f: &mut Step<impl Write>, units: Units, of: &Placed, at: glam::DVec3, x: Option<glam::DVec2>) -> io::Result<u64> {
    let x = of.frame.turned(x.unwrap_or(glam::DVec2::X).extend(0.0)).truncate();
    let local = of.frame.local(at).to_array().map(|v| units.quantise(v));
    placed_at(f, units, of.placement, local, Some(x).filter(|x| x.distance(glam::DVec2::X) > 1e-12))
}

/// The sizes some classes have an attribute for.
#[derive(Default)]
struct Sizes {
    /// Height and width over all, of a door or a window (metres).
    overall: Option<[f64; 2]>,
    /// Diameter and length of a bar (metres).
    bar: Option<[f64; 2]>,
    /// The grade of the steel of a bar.
    grade: Option<String>,
    /// Diameter and length of a bolt (metres).
    bolt: Option<[f64; 2]>,
}

/// The attributes of an element of `class` after its tag, each after a comma.
fn after_tag(class: &str, predefined: &str, x3: bool, sizes: &Sizes, in_units: &impl Fn(f64) -> String) -> String {
    let kind = enumeration(predefined);
    let grade = opt(sizes.grade.as_deref());
    match class {
        "IFCDOOR" | "IFCWINDOW" => {
            let [height, width] = sizes.overall.map_or(["$".to_string(), "$".to_string()], |size| size.map(in_units));
            format!(",{height},{width},{kind},.NOTDEFINED.,$")
        }
        "IFCREINFORCINGBAR" => match sizes.bar {
            Some([diameter, length]) => {
                let area = std::f64::consts::PI * diameter * diameter / 4.0;
                format!(",{grade},{},{},{},{kind},$", in_units(diameter), real(area), in_units(length))
            }
            None => format!(",{grade},$,$,$,{kind},$"),
        },
        "IFCREINFORCINGMESH" => format!(",{grade},$,$,$,$,$,$,$,$,{kind}"),
        "IFCMECHANICALFASTENER" => {
            let [diameter, length] = sizes.bolt.map_or(["$".to_string(), "$".to_string()], |size| size.map(in_units));
            format!(",{diameter},{length},{kind}")
        }
        // the tag is the long name; an element of its storey, not a composite
        "IFCSPACE" => format!(",.ELEMENT.,{kind},$"),
        // (its construction type, which both schemas keep though they advise against it)
        "IFCPILE" => format!(",{kind},$"),
        // made in the workshop
        "IFCELEMENTASSEMBLY" => format!(",.FACTORY.,{kind}"),
        "IFCSTAIRFLIGHT" => format!(",$,$,$,$,{kind}"),
        "IFCTENDON" => format!(",{grade},{kind},$,$,$,$,$,$,$"),
        "IFCTENDONANCHOR" | "IFCTENDONCONDUIT" => format!(",{grade},{kind}"),
        // IFC 4x3 gives it a predefined type
        "IFCVIRTUALELEMENT" => if x3 { ",.NOTDEFINED.".to_string() } else { String::new() },
        _ if classes::class(class, x3).is_some_and(|c| c.after == classes::After::Bare) => String::new(),
        _ => format!(",{kind}"),
    }
}

/// An enumeration value: `.VALUE.`, or `$` for none (`""`).
fn enumeration(value: &str) -> String {
    if value.is_empty() {
        "$".to_string()
    } else {
        format!(".{value}.")
    }
}

/// A curve style for a colour (sRGB8; curves are drawn opaque).
fn curve_style(f: &mut Step<impl Write>, c: [u8; 4]) -> io::Result<u64> {
    let ratio = |v: u8| real(v as f64 / 255.0);
    let colour = f.add(format!("IFCCOLOURRGB($,{},{},{})", ratio(c[0]), ratio(c[1]), ratio(c[2])))?;
    let name = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    f.add(format!("IFCCURVESTYLE({},$,$,#{colour},$)", text(&name)))
}

/// The property set IFC has for what elements of `class` have in common, and which of the
/// properties a delivery asks for it holds.
fn common_set_of(class: &str) -> Option<(&'static str, &'static [&'static str])> {
    const ALL: &[&str] = &["Reference", "IsExternal", "LoadBearing", "FireRating"];
    const CLOSING: &[&str] = &["Reference", "IsExternal", "FireRating"];
    Some(match class {
        "IFCWALL" => ("Pset_WallCommon", ALL),
        "IFCSLAB" => ("Pset_SlabCommon", ALL),
        "IFCBEAM" => ("Pset_BeamCommon", ALL),
        "IFCCOLUMN" => ("Pset_ColumnCommon", ALL),
        "IFCMEMBER" => ("Pset_MemberCommon", ALL),
        "IFCPLATE" => ("Pset_PlateCommon", ALL),
        "IFCCOVERING" => ("Pset_CoveringCommon", CLOSING),
        "IFCDOOR" => ("Pset_DoorCommon", CLOSING),
        "IFCWINDOW" => ("Pset_WindowCommon", CLOSING),
        "IFCCURTAINWALL" => ("Pset_CurtainWallCommon", CLOSING),
        "IFCSTAIR" => ("Pset_StairCommon", CLOSING),
        "IFCRAILING" => ("Pset_RailingCommon", &["Reference", "IsExternal"]),
        _ => return None,
    })
}

/// Of the properties of an element of `class`: those of the property set IFC has for the class,
/// each with its value as STEP writes it, and the others. A yes or no that is written otherwise
/// stays with the others, as the text it is.
fn common_properties(class: &str, props: &[(String, String)]) -> (Vec<(String, String)>, Vec<(String, String)>) {
    let names = common_set_of(class).map_or(&[][..], |(_, names)| names);
    let (mut common, mut own) = (Vec::new(), Vec::new());
    for (k, v) in props {
        let value = match k.as_str() {
            _ if !names.contains(&k.as_str()) => None,
            "FireRating" | "Reference" => Some(v.trim()).filter(|v| !v.is_empty() && v.chars().count() <= 255).map(|v| format!("{}({})", if k == "Reference" { "IFCIDENTIFIER" } else { "IFCLABEL" }, text(v))),
            _ if v.trim().eq_ignore_ascii_case("true") => Some("IFCBOOLEAN(.T.)".to_string()),
            _ if v.trim().eq_ignore_ascii_case("false") => Some("IFCBOOLEAN(.F.)".to_string()),
            _ => None,
        };
        match value {
            Some(value) => common.push((k.clone(), value)),
            None => own.push((k.clone(), v.clone())),
        }
    }
    (common, own)
}

/// The property set IFC has for the class of an element, with `values` as STEP writes them (none
/// when there are no values).
fn common_set(f: &mut Step<impl Write>, ids: &Guids, key: &str, class: &str, values: &[(String, String)], object: u64) -> io::Result<()> {
    let Some((name, _)) = common_set_of(class).filter(|_| !values.is_empty()) else { return Ok(()) };
    let mut refs_of = Vec::new();
    for (k, value) in values {
        refs_of.push(f.add(format!("IFCPROPERTYSINGLEVALUE({},$,{value},$)", text(k)))?);
    }
    let set = f.add(format!("IFCPROPERTYSET({},$,{},$,{})", text(&ids.get(&format!("common/{key}"))), text(name), refs(&refs_of)))?;
    f.add(format!("IFCRELDEFINESBYPROPERTIES({},$,$,$,(#{object}),#{set})", text(&ids.get(&format!("defines/common/{key}")))))?;
    Ok(())
}

/// The units the values of a strength class are in, each written when it is first asked for: a
/// file in millimetres has its lengths in those, and a stress is in pascals all the same.
#[derive(Default)]
struct ClassUnits {
    pressure: Option<u64>,
    elasticity: Option<u64>,
    density: Option<u64>,
}

impl ClassUnits {
    /// The entity of the unit of the values of IFC type `measure`.
    fn of(&mut self, measure: &str, f: &mut Step<impl Write>, x3: bool) -> io::Result<u64> {
        // (IFC 4x3 gives a derived unit a name after its type)
        let end = if x3 { ",$,$)" } else { ",$)" };
        let derived = |f: &mut Step<_>, first: &str, power: i32, kind: &str| -> io::Result<u64> {
            let first = f.add(first)?;
            let first = f.add(format!("IFCDERIVEDUNITELEMENT(#{first},1)"))?;
            let metre = f.add("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)")?;
            let per = f.add(format!("IFCDERIVEDUNITELEMENT(#{metre},{power})"))?;
            f.add(format!("IFCDERIVEDUNIT((#{first},#{per}),.{kind}.{end}"))
        };
        let slot = match measure {
            "IFCMASSDENSITYMEASURE" => &mut self.density,
            "IFCMODULUSOFELASTICITYMEASURE" => &mut self.elasticity,
            _ => &mut self.pressure,
        };
        if let Some(unit) = *slot {
            return Ok(unit);
        }
        let unit = match measure {
            "IFCMASSDENSITYMEASURE" => derived(f, "IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.)", -3, "MASSDENSITYUNIT")?,
            "IFCMODULUSOFELASTICITYMEASURE" => derived(f, "IFCSIUNIT(*,.FORCEUNIT.,$,.NEWTON.)", -2, "MODULUSOFELASTICITYUNIT")?,
            _ => f.add("IFCSIUNIT(*,.PRESSUREUNIT.,$,.PASCAL.)")?,
        };
        *slot = Some(unit);
        Ok(unit)
    }
}

/// Writes what the project's library says of the materials that were written (`written`: their
/// entities by name): the strength class a material names, with the standard its values come
/// from, and those values in the property sets IFC has for a material.
fn material_properties(f: &mut Step<impl Write>, model: &Model, written: &HashMap<String, u64>, x3: bool) -> io::Result<()> {
    use bim_library::class::STRENGTH_CLASS;
    let mut units = ClassUnits::default();
    let mut done: HashSet<&str> = HashSet::new();
    for node in &model.project.types {
        let attributes = &node["attributes"];
        let class = &attributes[STRENGTH_CLASS];
        let (Some(name), Some(class_name)) = (attributes["bsi::ifc::prop::Name"].as_str(), class["name"].as_str()) else { continue };
        let Some(&material) = written.get(name) else { continue };
        if !done.insert(name) {
            continue;
        }
        let family = class["family"].as_str().unwrap_or_default();
        // a yield stress of steel, of its bars and bolts too, stands in the set of steel; the
        // strengths of what IFC has no set for stand with the class itself
        let strengths = match family {
            "concrete" => "Pset_MaterialConcrete",
            "steel" | "reinforcement" | "prestressing" | "bolt" => "Pset_MaterialSteel",
            _ => "Strength class",
        };
        let mut sets: Vec<(&str, Vec<u64>)> = Vec::new();
        let mut put = |set: &'static str, property: u64| match sets.iter_mut().find(|(name, _)| *name == set) {
            Some((_, list)) => list.push(property),
            None => sets.push((set, vec![property])),
        };
        put("Strength class", f.add(format!("IFCPROPERTYSINGLEVALUE('StrengthClass',$,IFCLABEL({}),$)", text(class_name)))?);
        if let Some(standard) = class["source"]["standard"].as_str() {
            let of = class["source"]["year"].as_u64().map_or(standard.to_string(), |year| format!("{standard}:{year}"));
            put("Strength class", f.add(format!("IFCPROPERTYSINGLEVALUE('Standard',$,IFCLABEL({}),$)", text(&of)))?);
            if let Some(place) = class["source"]["place"].as_str() {
                put("Strength class", f.add(format!("IFCPROPERTYSINGLEVALUE('Place',$,IFCLABEL({}),$)", text(place)))?);
            }
            // (whether someone checked the values against that standard)
            let checked = if class["source"]["checked"].as_bool() == Some(true) { "T" } else { "F" };
            put("Strength class", f.add(format!("IFCPROPERTYSINGLEVALUE('Checked',$,IFCBOOLEAN(.{checked}.),$)"))?);
        }
        for (property, measure, set) in [
            ("MassDensity", "IFCMASSDENSITYMEASURE", "Pset_MaterialCommon"),
            ("YoungModulus", "IFCMODULUSOFELASTICITYMEASURE", "Pset_MaterialMechanical"),
            ("ShearModulus", "IFCMODULUSOFELASTICITYMEASURE", "Pset_MaterialMechanical"),
            ("CompressiveStrength", "IFCPRESSUREMEASURE", strengths),
            ("YieldStress", "IFCPRESSUREMEASURE", strengths),
            ("UltimateStress", "IFCPRESSUREMEASURE", strengths),
        ] {
            let Some(value) = attributes[format!("bsi::ifc::prop::{property}").as_str()].as_f64() else { continue };
            let unit = units.of(measure, f, x3)?;
            put(set, f.add(format!("IFCPROPERTYSINGLEVALUE('{property}',$,{measure}({}),#{unit})", real(value)))?);
        }
        for (set, properties) in &sets {
            f.add(format!("IFCMATERIALPROPERTIES({},$,{},#{material})", text(set), refs(properties)))?;
        }
    }
    Ok(())
}

/// A property set named `set` of an element read from a file: the yes and no of a set of IFC as
/// such, any other value as text.
fn read_set(f: &mut Step<impl Write>, ids: &Guids, key: &str, set: &str, rows: &[(String, String)], object: u64) -> io::Result<()> {
    if !set.starts_with("Pset_") {
        return property_set(f, ids, key, set, rows, object);
    }
    related_set(f, ids, key, set, rows, object)
}

/// A property set named `set` for one object, with yes and no as such (none when there are no
/// values).
fn related_set(f: &mut Step<impl Write>, ids: &Guids, key: &str, set: &str, rows: &[(String, String)], object: u64) -> io::Result<()> {
    if let Some(entity) = value_set(f, ids, key, set, rows)? {
        f.add(format!("IFCRELDEFINESBYPROPERTIES({},$,$,$,(#{object}),#{entity})", text(&ids.get(&format!("defines/{key}")))))?;
    }
    Ok(())
}

/// A property set named `set` by itself, for the types that have it: the yes and no in it as such,
/// any other value as text. None when there are no values.
fn value_set(f: &mut Step<impl Write>, ids: &Guids, key: &str, set: &str, rows: &[(String, String)]) -> io::Result<Option<u64>> {
    let mut values = Vec::new();
    for (k, v) in rows.iter().filter(|(k, v)| !k.is_empty() && !v.is_empty()) {
        let value = match v.trim().to_ascii_lowercase().as_str() {
            "true" => "IFCBOOLEAN(.T.)".to_string(),
            "false" => "IFCBOOLEAN(.F.)".to_string(),
            _ if v.chars().count() <= 255 => format!("IFCLABEL({})", text(v)),
            _ => format!("IFCTEXT({})", text(v)),
        };
        values.push(f.add(format!("IFCPROPERTYSINGLEVALUE({},$,{value},$)", text(k)))?);
    }
    if values.is_empty() {
        return Ok(None);
    }
    f.add(format!("IFCPROPERTYSET({},$,{},$,{})", text(&ids.get(&format!("pset/{key}"))), text(set), refs(&values))).map(Some)
}

/// A property set of text values for one object (none when there are no values).
fn property_set(
    f: &mut Step<impl Write>,
    ids: &Guids,
    key: &str,
    name: &str,
    props: &[(String, String)],
    object: u64,
) -> io::Result<()> {
    let mut values = Vec::new();
    for (k, v) in props.iter().filter(|(k, v)| !k.is_empty() && !v.is_empty() && k != NLSFB) {
        // IfcLabel holds at most 255 characters
        let value = if v.chars().count() <= 255 { format!("IFCLABEL({})", text(v)) } else { format!("IFCTEXT({})", text(v)) };
        values.push(f.add(format!("IFCPROPERTYSINGLEVALUE({},$,{value},$)", text(k)))?);
    }
    if values.is_empty() {
        return Ok(());
    }
    let set = f.add(format!("IFCPROPERTYSET({},$,{},$,{})", text(&ids.get(&format!("pset/{key}"))), text(name), refs(&values)))?;
    f.add(format!("IFCRELDEFINESBYPROPERTIES({},$,$,$,(#{object}),#{set})", text(&ids.get(&format!("defines/{key}")))))?;
    Ok(())
}

/// The DATA section under construction: numbered entity instances.
struct Step<'w, W: Write> {
    out: &'w mut W,
    next: u64,
}

impl<W: Write> Step<'_, W> {
    fn add(&mut self, entity: impl AsRef<str>) -> io::Result<u64> {
        let id = self.next;
        self.next += 1;
        writeln!(self.out, "#{id}={};", entity.as_ref())?;
        Ok(id)
    }
}

/// The GlobalId an element's source gives it (that of the IFC file it was read from, or
/// `IFC GlobalId`, as the Tekla reader derives it from the object's GUID), when it is one: 22
/// characters of IFC's base-64 alphabet, the first of two bits.
fn own_global_id(props: &[(String, String)]) -> Option<String> {
    let id = ["IFC GlobalId", "GlobalId"].iter().find_map(|key| props.iter().find(|(k, _)| k == key)).map(|(_, v)| v.trim().trim_matches('"'))?;
    (id.len() == 22 && id.starts_with(['0', '1', '2', '3']) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')).then(|| id.to_string())
}

/// The GlobalId of element `id` after its node in the project file, whose path is a UUID that
/// stays the element's however often it is saved.
fn node_id(model: &Model, id: u64) -> Option<String> {
    let path = model.project.authored_paths.get(&id).filter(|p| !p.is_empty())?;
    let number = |path: &str| u128::from_str_radix(&path.replace('-', ""), 16).ok().filter(|_| path.len() == 36);
    number(path).or_else(|| number(&crate::document::uuid(path))).map(compress_guid)
}

/// Stable GlobalIds: a 128-bit hash of the file name and a key, in IFC's base-64 form. None is
/// given twice in a file.
struct Guids {
    seed: String,
    given: std::cell::RefCell<HashSet<String>>,
}

impl Guids {
    /// The GlobalId something already has, unless it was given before or is none: IFC has them of
    /// 22 letters.
    fn own(&self, id: &str) -> Option<String> {
        (id.len() == 22 && self.given.borrow_mut().insert(id.to_string())).then(|| id.to_string())
    }

    /// The GlobalId of `key`; asked for once more, another.
    fn get(&self, key: &str) -> String {
        std::iter::once(self.of(key)).chain((2..).map(|n| self.of(&format!("{key}#{n}")))).find_map(|id| self.own(&id)).unwrap_or_default()
    }

    fn of(&self, key: &str) -> String {
        let hash = |basis: u64| {
            let mut h = basis;
            for b in self.seed.bytes().chain([0]).chain(key.bytes()) {
                h ^= b as u64;
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
            // splitmix64 finaliser: spread the FNV-1a state over all bits
            h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            h ^ (h >> 31)
        };
        let n = ((hash(0xcbf2_9ce4_8422_2325) as u128) << 64) | hash(0x8422_2325_cbf2_9ce4) as u128;
        compress_guid(n)
    }
}

/// A 128-bit number in IFC's 22-character base-64 GlobalId form.
fn compress_guid(n: u128) -> String {
    const DIGITS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    (0..22).map(|i| DIGITS[((n >> (6 * (21 - i))) & 63) as usize] as char).collect()
}

/// A STEP string: quotes and backslashes doubled, characters outside printable ASCII as
/// `\X2\` UTF-16 hex.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    let mut wide = false;
    for c in s.chars() {
        if (' '..='~').contains(&c) {
            if wide {
                out.push_str("\\X0\\");
                wide = false;
            }
            match c {
                '\'' => out.push_str("''"),
                '\\' => out.push_str("\\\\"),
                _ => out.push(c),
            }
        } else {
            if !wide {
                out.push_str("\\X2\\");
                wide = true;
            }
            for u in c.encode_utf16(&mut [0; 2]) {
                let _ = write!(out, "{u:04X}");
            }
        }
    }
    if wide {
        out.push_str("\\X0\\");
    }
    out.push('\'');
    out
}

/// An optional string: the string, or `$`.
fn opt(s: Option<&str>) -> String {
    s.map(text).unwrap_or_else(|| "$".to_string())
}

/// `(#1,#2,...)`
fn refs(ids: &[u64]) -> String {
    let mut out = String::with_capacity(ids.len() * 8 + 2);
    out.push('(');
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "#{id}");
    }
    out.push(')');
    out
}

/// A quantised value as a STEP real with at most `decimals` decimals: 1250 (2) → `12.5`, 0 → `0.`.
fn fixed(v: i64, decimals: u32) -> String {
    let scale = 10u64.pow(decimals);
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    let (int, mut frac) = (a / scale, a % scale);
    if frac == 0 {
        return format!("{sign}{int}.");
    }
    let mut digits = decimals as usize;
    while frac % 10 == 0 {
        frac /= 10;
        digits -= 1;
    }
    format!("{sign}{int}.{frac:0digits$}")
}

/// Where the scene's origin lies on a map, as the model's project information says (the keys
/// the loaders write: coordinate system, eastings and northings, height, rotation), for the
/// origin of the scene: an anchor the loader took off is put back.
struct MapConversion {
    crs: String,
    east: f64,
    north: f64,
    height: f64,
    /// Degrees, counter-clockwise: the model's x axis on the grid.
    rotation: f64,
}

fn map_conversion(model: &Model) -> Option<MapConversion> {
    let info = |k: &str| model.project.info.iter().find(|(key, _)| key == k).map(|(_, v)| v.trim());
    let crs = info("Georeference coordinate system")?.to_string();
    let (e, n) = info("Georeference eastings, northings (m)")?.split_once(',')?;
    let (mut east, mut north): (f64, f64) = (e.trim().parse().ok()?, n.trim().parse().ok()?);
    let mut height: f64 = info("Georeference height (m)").and_then(|h| h.parse().ok()).unwrap_or(0.0);
    let rotation: f64 = info("Georeference rotation (degrees)").and_then(|r| r.parse().ok()).unwrap_or(0.0);
    if let Some(a) = model.origins.first().and_then(|o| o.anchor) {
        let (sin, cos) = rotation.to_radians().sin_cos();
        east += a.x * cos - a.y * sin;
        north += a.x * sin + a.y * cos;
        height += a.z;
    }
    (east.is_finite() && north.is_finite() && height.is_finite()).then_some(MapConversion { crs, east, north, height, rotation })
}

/// Where a body reaches (world, metres): its lowest and highest corner.
fn body_bounds(body: &Body, scale: f64) -> (glam::DVec3, glam::DVec3) {
    let origin = glam::DVec3::from_array(body.origin.map(|v| v as f64));
    let mut lo = glam::DVec3::splat(f64::MAX);
    let mut hi = glam::DVec3::splat(f64::MIN);
    for (_, set) in &body.sets {
        for p in &set.points {
            let w = (origin + glam::DVec3::from_array(p.map(|v| v as f64))) / scale;
            lo = lo.min(w);
            hi = hi.max(w);
        }
    }
    (lo, hi)
}

/// What a body measures (m³); `None` when it is not closed.
fn body_volume(body: &Body, scale: f64) -> Option<f64> {
    if body.sets.is_empty() || body.sets.iter().any(|(_, s)| !s.closed()) {
        return None;
    }
    let corners = body.sets.iter().flat_map(|(_, s)| s.triangles.iter().map(move |t| t.map(|i| glam::DVec3::from_array(s.points[i as usize].map(|v| v as f64)))));
    Some(corners.map(|[a, b, c]| a.dot(b.cross(c))).sum::<f64>() / 6.0 / scale.powi(3))
}

/// Whether extrusion `e`, with `voided` taken out of it by its openings, is what `body` shows:
/// the same volume (to half a percent) and reaching as far (to 2 mm) every way. Any joint, cut or
/// opening it does not know of makes it another body, and the triangles are written instead.
fn matches_triangles(e: &super::ifc_modelled::Extrusion, voided: f64, body: &Body, scale: f64) -> bool {
    let Some(volume) = body_volume(body, scale) else { return false };
    let expected = e.volume() - voided;
    let (lo, hi) = body_bounds(body, scale);
    let (elo, ehi) = e.bounds();
    expected > 0.0 && (volume - expected).abs() <= expected * 0.005 && lo.abs_diff_eq(elo, 0.002) && hi.abs_diff_eq(ehi, 0.002)
}

/// Writes extrusion `e` as an IfcExtrudedAreaSolid relative to the element's placement `frame`:
/// its profile an arbitrary closed one (with voids where it has holes).
fn extruded_solid(f: &mut Step<impl Write>, e: &super::ifc_modelled::Extrusion, frame: &Frame, decimals: u32) -> io::Result<u64> {
    let q = |v: f64| fixed((v * 10f64.powi(decimals as i32)).round() as i64, decimals);
    let ring = |points: &[glam::DVec2], f: &mut Step<_>| -> io::Result<u64> {
        let mut ids = Vec::with_capacity(points.len() + 1);
        for p in points {
            ids.push(f.add(format!("IFCCARTESIANPOINT(({},{}))", q(p.x), q(p.y)))?);
        }
        // closed: back to its first point
        ids.push(ids[0]);
        f.add(format!("IFCPOLYLINE({})", refs(&ids)))
    };
    let outer = ring(&e.outer, f)?;
    let profile = if e.holes.is_empty() {
        f.add(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{outer})"))?
    } else {
        let mut inner = Vec::new();
        for h in &e.holes {
            inner.push(ring(h, f)?);
        }
        f.add(format!("IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#{outer},{})", refs(&inner)))?
    };
    let at = frame.local(e.origin);
    let point = f.add(format!("IFCCARTESIANPOINT(({},{},{}))", q(at.x), q(at.y), q(at.z)))?;
    let (z, x) = (frame.turned(e.z), frame.turned(e.x));
    let z = f.add(format!("IFCDIRECTION(({},{},{}))", ratio(z.x), ratio(z.y), ratio(z.z)))?;
    let x = f.add(format!("IFCDIRECTION(({},{},{}))", ratio(x.x), ratio(x.y), ratio(x.z)))?;
    let position = f.add(format!("IFCAXIS2PLACEMENT3D(#{point},#{z},#{x})"))?;
    let up = f.add("IFCDIRECTION((0.,0.,1.))")?;
    f.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{position},#{up},{})", q(e.depth)))
}

/// A STEP real with up to six decimals.
fn real(v: f64) -> String {
    fixed((if v.is_finite() { v } else { 0.0 } * 1e6).round() as i64, 6)
}

/// Under which the reader of an IFC file notes the latitude and longitude of its site.
const SITE_PLACE: &str = "Site latitude, longitude";

/// Degrees as IFC gives a latitude: whole degrees, minutes, seconds and millionths of a second,
/// all of one sign.
fn plane_angle(degrees: f64) -> String {
    let sign = if degrees < 0.0 { -1 } else { 1 };
    let all = (degrees.abs() * 3600.0 * 1e6).round() as i64;
    let (seconds, millionths) = (all / 1_000_000, all % 1_000_000);
    format!("({},{},{},{})", sign * (seconds / 3600), sign * (seconds / 60 % 60), sign * (seconds % 60), sign * millionths)
}

/// A part of a direction as a STEP real, to twelve decimals: with fewer, a wall of a hundred
/// metres ends beside where it should.
fn ratio(v: f64) -> String {
    fixed((if v.is_finite() { v } else { 0.0 } * 1e12).round() as i64, 12)
}

/// The current time as ISO 8601 (UTC), for the header.
fn timestamp() -> String {
    let secs = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // days since 1970-01-01 to a civil date (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests;
