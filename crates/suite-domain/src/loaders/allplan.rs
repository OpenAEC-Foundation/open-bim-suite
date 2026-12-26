//! Allplan drawing files (`.ndw`, German "Teilbild"): the 3D bodies of one drawing file.
//!
//! Written from the clean-room specification "Allplan-tekenbestand (.ndw) v0.3" only. A drawing
//! file is a 12-byte header and pages of 32760 bytes; the element stream runs from the third page
//! to the end of the last page and holds padding, attribute blocks and element records (§2, §3).
//! Records of class 0xC6 are 3D bodies (§5): a prism (a bottom and a top ring) or an explicit
//! boundary (edges and faces with holes). Coordinates are world coordinates in millimetres, Z up;
//! the viewer shows them in metres without moving them, so drawing files of one project line up.
//! Each body links by key to its element record (class 0xEF or 0x6F, §8) for its name, element
//! type and quantities; visible bodies go in a layer per category (walls, slabs, ...), auxiliary
//! bodies (openings, rooms) in one layer that starts hidden. Macros (§9: furniture, windows,
//! doors, railings) are read once per definition (0x5A, the bodies of its 3D representations)
//! and placed by each placement record (0xEB) with its matrix; a placement is one element.
//!
//! Not read yet: colours and materials, 2D elements, project folders and layouts (`.npl`).

use super::{Loaded, Loader, Phase, Progress, Source, DEFAULT_COLOR};
use crate::model::{Layer, ProjectData};
use std::collections::HashMap;

pub struct AllplanLoader;

impl Loader for AllplanLoader {
    fn name(&self) -> &'static str { "Allplan" }
    fn extensions(&self) -> &'static [&'static str] { &["ndw"] }
    /// A project folder `*.prj` opens as a whole (§11), e.g. dropped on the window.
    fn folder_extensions(&self) -> &'static [&'static str] { &["prj"] }
    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }
    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        if let Some(dir) = source.path().filter(|path| path.is_dir()) {
            let project = read_project(dir)?;
            progress.set(Phase::Convert);
            return build_project(&project);
        }
        let data = source.read()?;
        progress.set(Phase::Convert);
        let drawing = parse(&data)?;
        // Colours come from the project folder: the folder of the drawing file (§10); 2D lines lie
        // on the storey the structure there gives the file, else at 0 (§12.2).
        let painted = source.path().and_then(|path| path.parent()).map(|dir| paint(&drawing, &mut Folder::new(dir)));
        let z = source.path().and_then(file_height).unwrap_or(0.0);
        build_at(&drawing, painted.as_ref(), z)
    }
}

/// Page size of a drawing file (§2).
const PAGE: usize = 0x7FF8;
/// Offset of the drawing file name: page 1 plus a u32 (§2).
const NAME_OFFSET: usize = 12 + PAGE + 4;
/// Length of the name in UTF-16 units.
const NAME_UNITS: usize = 70;
/// Start of the element stream: the third page (§2).
const STREAM_START: usize = 12 + 2 * PAGE;
/// Element record header (§3).
const HEADER: usize = 40;
/// Millimetres to the viewer's metres.
const MM: f64 = 0.001;
/// Form of clip and view volumes, not a building part (§5.5).
const FORM_CLIP: u16 = 0x0701;
/// Form of an open surface (§9.3).
const FORM_OPEN: u16 = 0x0201;
/// Colour of the macro bodies (§9.4).
const MACRO_COLOR: [f32; 3] = [0.78, 0.64, 0.50];
/// Most triangles all macro placements of one file may add (a small file can place a large
/// macro many times).
const MAX_MACRO_TRIANGLES: usize = 4_000_000;
/// How far into a macro definition the first representation is searched (§9.1).
const MACRO_SEARCH: usize = 4096;
/// Start of the nested records in a representation (§9.1).
const REPRESENTATION_BODY: usize = 216;
/// Colour of the auxiliary bodies (openings, rooms).
const AUXILIARY_COLOR: [f32; 3] = [0.60, 0.76, 0.92];
/// Classes a strictly valid header may have (§3, resync rule).
const KNOWN_CLASSES: [u8; 28] = [
    0x02, 0x46, 0x56, 0x5A, 0x62, 0x64, 0x65, 0x6F, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8C, 0x8D,
    0x8E, 0x8F, 0xA6, 0xC6, 0xC7, 0xE4, 0xEB, 0xED, 0xEF,
];

/// What a drawing file holds.
#[derive(Debug, Default)]
struct Drawing {
    /// The name of the drawing file (not the file name), e.g. "Ground floor plan".
    name: String,
    pages: usize,
    bodies: Vec<Body>,
    /// The element records with data that bodies link to (§8).
    elements: Vec<Element>,
    /// The macro definitions that placements use (§9.1).
    macros: Vec<Macro>,
    placements: Vec<Placement>,
    /// The 2D lines and polylines drawn (§12.1).
    lines: Vec<Line2d>,
    /// 2D records left out: part of a 3D element, or unreadable.
    lines_with_3d: usize,
    lines_unreadable: usize,
    skipped_clip: usize,
    skipped_no_faces: usize,
    skipped_unreadable: usize,
}

/// The key that ties the records of one element together: (u32@24, u16@12) of the header (§8).
type Key = (u32, u16);

/// A 2D line (class 0x82) or polyline (0x84) of the drawing file (§12.1): world points in mm.
#[derive(Debug, Clone)]
struct Line2d {
    class: u8,
    key: Key,
    points: Vec<[f64; 2]>,
}

/// Largest coordinate of a 2D point taken (mm, §12.1).
const MAX_COORDINATE: f64 = 1e7;

/// Reads a 2D line or polyline record (§12.1); `None` when its points do not fit or are not
/// finite or too far out.
fn decode_line(r: &[u8]) -> Option<Line2d> {
    let class = *r.get(4)?;
    let n = usize::from(u16_at(r, 14)?);
    if n < 2 || (class == 0x82 && n != 2) || HEADER + 16 * n > r.len() {
        return None;
    }
    let points = (0..n)
        .map(|i| Some([f64_at(r, HEADER + 16 * i)?, f64_at(r, HEADER + 16 * i + 8)?]))
        .collect::<Option<Vec<_>>>()?;
    if points.iter().flatten().any(|v| !v.is_finite() || v.abs() > MAX_COORDINATE) {
        return None;
    }
    Some(Line2d { class, key: key_at(r, 0)?, points })
}

/// A 3D body as triangles: world coordinates in millimetres.
#[derive(Debug)]
struct Body {
    /// Offset of the record in the file: the element id.
    offset: usize,
    record_type: u16,
    form: u16,
    kind: u8,
    /// Form 0x0201: an open surface (§9.3).
    open: bool,
    auxiliary: bool,
    key: Key,
    /// Index into [`Drawing::elements`] when the body is linked (§8.1).
    element: Option<usize>,
    /// Colour number u16@20 of the header, looked up in `animation.cfg` (§10.3).
    color_number: u16,
    /// The `.surf` name in the tail of the record, relative to `design/` (§10.1).
    surface: Option<String>,
    positions: Vec<[f64; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

/// The data of an element record, class 0xEF or 0x6F (§8.2).
#[derive(Debug, Clone)]
struct Element {
    offset: usize,
    class: u8,
    /// Trailing spaces and NUL removed, and a trailing `\` (catalogue code); may be empty.
    name: String,
    /// Height, thickness, length (m), area (m²), volume (m³) (§8.4).
    quantities: [f64; 5],
    /// Group and subtype (§8.3), when the record holds a valid type mark.
    type_code: Option<(u8, u8)>,
}

/// The categories visible bodies are split into (§8.5), in layer order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    Walls,
    Slabs,
    Columns,
    Beams,
    Foundations,
    Stairs,
    Other,
    /// The visible bodies of macro placements (§9.4).
    Macros,
}

impl Category {
    const ALL: [Category; 8] = [
        Category::Walls,
        Category::Slabs,
        Category::Columns,
        Category::Beams,
        Category::Foundations,
        Category::Stairs,
        Category::Other,
        Category::Macros,
    ];

    fn name(self) -> &'static str {
        match self {
            Category::Walls => "Walls",
            Category::Slabs => "Slabs",
            Category::Columns => "Columns",
            Category::Beams => "Beams",
            Category::Foundations => "Foundations",
            Category::Stairs => "Stairs",
            Category::Other => "Other",
            Category::Macros => "Macros",
        }
    }

    /// Fixed colours (the file's colour tables are not in the drawing file, §8.5).
    fn color(self) -> [f32; 3] {
        match self {
            Category::Walls => [0.82, 0.79, 0.74],
            Category::Slabs => [0.66, 0.69, 0.73],
            Category::Columns => [0.60, 0.65, 0.75],
            Category::Beams => [0.72, 0.62, 0.52],
            Category::Foundations => [0.52, 0.52, 0.50],
            Category::Stairs => [0.80, 0.70, 0.55],
            Category::Other => DEFAULT_COLOR,
            Category::Macros => MACRO_COLOR,
        }
    }
}

/// The label and category of an element type (§8.3); `None` for codes not in the table.
fn element_type(group: u8, subtype: u8) -> Option<(&'static str, Category)> {
    use Category::*;
    Some(match (group, subtype) {
        (0x01, 0x01) => ("Wall", Walls),
        (0x01, 0x03) => ("Column", Columns),
        (0x01, 0x04) => ("Slab", Slabs),
        (0x01, 0x06) => ("Beam", Beams),
        (0x01, 0x07) => ("Foundation", Foundations),
        (0x01, 0x0A) => ("Chimney", Other),
        (0x01, 0x0E) => ("Pier", Walls),
        (0x01, 0x3E) => ("Finish", Other),
        (0x01, 0x47) => ("Stair part", Stairs),
        (0x09, 0x01) => ("Profile wall", Other),
        (0x09, 0x3D) => ("Room", Other),
        (0x09, 0x5F) => ("Terrain element", Other),
        (0x59, 0x16) => ("Door opening", Other),
        (0x59, 0x17) => ("Window opening", Other),
        (0x59, 0x18) => ("Niche", Other),
        (0x59, 0x19) => ("Wall opening", Other),
        (0x59, 0x1B) => ("Beam recess", Other),
        (0x59, 0x23) => ("Slab opening", Other),
        (0x59, 0x24) => ("Slab recess", Other),
        (0x59, 0x2A) => ("Door element", Other),
        (0x59, 0x2B) => ("Window element", Other),
        (0x59, 0x2D) => ("Recess element", Other),
        _ => return None,
    })
}

/// The key of the record at `p`.
fn key_at(s: &[u8], p: usize) -> Option<Key> {
    Some((u32_at(s, p + 24)?, u16_at(s, p + 12)?))
}

/// Reads the data of an element record (§8.2); `None` without the `||||` mark or when the name
/// and quantities do not fit the record.
fn decode_element(r: &[u8], offset: usize) -> Option<Element> {
    let q = HEADER + 16 * usize::from(u16_at(r, 14)?);
    if q + 144 > r.len() || r[q + 8..q + 12] != *b"||||" {
        return None;
    }
    let name = utf16_name(r, q + 32, 36);
    let mut quantities = [0.0; 5];
    for (i, value) in quantities.iter_mut().enumerate() {
        *value = f64_at(r, q + 104 + 8 * i)?;
    }
    let type_code = (q + 284 <= r.len() && matches!(r[q + 280], 0x81 | 0x41)).then(|| (r[q + 282], r[q + 283]));
    Some(Element { offset, class: r[4], name, quantities, type_code })
}

/// A name of up to `units` UTF-16 units at `at`: cut at the first NUL, trailing spaces removed,
/// and a trailing `\` (catalogue name) removed (§8.2, §9.1, §9.2).
fn utf16_name(r: &[u8], at: usize, units: usize) -> String {
    let units: Vec<u16> = (0..units).map_while(|i| u16_at(r, at + 2 * i)).take_while(|&u| u != 0).collect();
    let name = String::from_utf16_lossy(&units);
    let name = name.trim_end_matches(' ');
    name.strip_suffix('\\').unwrap_or(name).to_string()
}

/// A macro definition (0x5A, §9.1) with the 3D bodies of its 3D representations, in definition
/// coordinates; read once, however often it is placed.
#[derive(Debug)]
struct Macro {
    number: u32,
    name: String,
    bodies: Vec<Body>,
    triangles: usize,
}

/// What became of a macro placement (§9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placed {
    /// Index into [`Drawing::macros`].
    Resolved(usize),
    /// The macro has no shown 3D body.
    Without3d,
    UnknownMacro,
    /// Too short for its matrix, or a matrix that is not finite.
    Unreadable,
    /// Left out: the file's macro placements reached [`MAX_MACRO_TRIANGLES`].
    OverLimit,
}

/// A macro placement (0xEB, §9.2).
#[derive(Debug)]
struct Placement {
    offset: usize,
    number: u32,
    name: String,
    /// Column-major 3×3 plus translation (§5.2).
    matrix: [f64; 12],
    placed: Placed,
}

/// Reads a placement record (§9.2).
fn decode_placement(r: &[u8], offset: usize) -> Option<Placement> {
    let number = u32_at(r, 28)?;
    let q = HEADER + 16 * usize::from(u16_at(r, 14)?);
    let name = if r.get(q + 8..q + 12) == Some(b"||||") { utf16_name(r, q + 16, 32) } else { String::new() };
    let mut placement = Placement { offset, number, name, matrix: [0.0; 12], placed: Placed::Unreadable };
    if r.len() >= q + 104 {
        let at = r.len() - 104;
        let mut matrix = [0.0; 12];
        for (i, value) in matrix.iter_mut().enumerate() {
            *value = f64_at(r, at + 8 * i)?;
        }
        if matrix.iter().all(|v| v.is_finite()) {
            placement.matrix = matrix;
            placement.placed = Placed::UnknownMacro;
        }
    }
    Some(placement)
}

/// Reads a macro definition (§9.1): its name and the 0xC6 bodies of its 3D representations.
fn decode_macro(d: &[u8], offset: usize) -> Macro {
    let number = u32_at(d, 28).unwrap_or(0);
    let name = if d.get(48..52) == Some(b"||||") { utf16_name(d, 72, 32) } else { String::new() };
    let mut bodies = Vec::new();
    let first = (HEADER..)
        .step_by(8)
        .take_while(|&o| o < HEADER + MACRO_SEARCH && o + HEADER <= d.len())
        .find(|&o| d[o + 4] == 0x50 && d[o + 7] & 0xF0 == 0x50);
    if let Some(first) = first {
        walk(d, first, |r, step| {
            if d[r + 4] == 0x50 && d.get(r + 81) == Some(&1) {
                let representation = &d[r..r + step];
                if REPRESENTATION_BODY <= representation.len() {
                    walk(representation, REPRESENTATION_BODY, |b, step| {
                        if representation[b + 4] == 0xC6 {
                            if let Decoded::Body(body) = decode_body(&representation[b..b + step], offset + r + b) {
                                bodies.push(body);
                            }
                        }
                    });
                }
            }
        });
    }
    let triangles = bodies.iter().map(|b| b.indices.len() / 3).sum();
    Macro { number, name, bodies, triangles }
}

/// Walks the records inside a macro definition (`s`, from `start`) by §3 items 1–3 (padding,
/// attribute blocks, records), calling `record` with the offset and step of each record; stops
/// at an invalid header. Inside a macro byte 0 is not checked: nested records mostly have its
/// low bits set (§9.1).
fn walk(s: &[u8], start: usize, mut record: impl FnMut(usize, usize)) {
    let mut p = start;
    while p + 8 <= s.len() {
        if is_padding(s, p) {
            p += 8;
        } else if is_attribute(s, p) {
            p += 8 + (2 * usize::from(s[p + 2])).div_ceil(8) * 8;
        } else if let Some(step) = (p + HEADER <= s.len() && s[p + 7] & 0xF0 == 0x50).then(|| step_of(s, p)).flatten() {
            record(p, step);
            p += step;
        } else {
            break;
        }
    }
}

/// A placement matrix (§9.2), prepared once per placement: points map by the matrix, normals by
/// its cofactor matrix (det · M⁻ᵀ), and a mirroring matrix turns the triangles round.
struct Transform {
    m: [f64; 12],
    /// Columns of the cofactor matrix, times the sign of the determinant.
    k: [[f64; 3]; 3],
    mirror: bool,
}

impl Transform {
    fn new(m: &[f64; 12]) -> Self {
        let c = [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]];
        let k = [cross(c[1], c[2]), cross(c[2], c[0]), cross(c[0], c[1])];
        let mirror = dot(c[0], k[0]) < 0.0;
        let k = if mirror { k.map(|col| col.map(|v| -v)) } else { k };
        Self { m: *m, k, mirror }
    }

    fn point(&self, p: &[f64; 3]) -> [f64; 3] {
        let m = &self.m;
        [
            m[0] * p[0] + m[3] * p[1] + m[6] * p[2] + m[9],
            m[1] * p[0] + m[4] * p[1] + m[7] * p[2] + m[10],
            m[2] * p[0] + m[5] * p[1] + m[8] * p[2] + m[11],
        ]
    }

    fn normal(&self, n: &[f32; 3]) -> [f32; 3] {
        let k = &self.k;
        let (x, y, z) = (f64::from(n[0]), f64::from(n[1]), f64::from(n[2]));
        let t = [
            k[0][0] * x + k[1][0] * y + k[2][0] * z,
            k[0][1] * x + k[1][1] * y + k[2][1] * z,
            k[0][2] * x + k[1][2] * y + k[2][2] * z,
        ];
        let length = dot(t, t).sqrt();
        if length > 0.0 && length.is_finite() { t.map(|v| (v / length) as f32) } else { *n }
    }

    /// Appends a placed body to a layer (positions to metres).
    fn append(&self, layer: &mut Layer, body: &Body) -> Result<(), String> {
        let base = u32::try_from(layer.vertex_count()).map_err(|_| "Allplan: too many vertices")?;
        u32::try_from(body.positions.len()).ok().and_then(|n| base.checked_add(n)).ok_or("Allplan: too many vertices")?;
        layer.positions.reserve(3 * body.positions.len());
        for p in &body.positions {
            let w = self.point(p);
            layer.positions.extend_from_slice(&[(w[0] * MM) as f32, (w[1] * MM) as f32, (w[2] * MM) as f32]);
        }
        // The vertices of a face share its normal: map each run once.
        layer.normals.reserve(3 * body.normals.len());
        let mut last: Option<([f32; 3], [f32; 3])> = None;
        for n in &body.normals {
            let mapped = match last {
                Some((from, to)) if from == *n => to,
                _ => {
                    let to = self.normal(n);
                    last = Some((*n, to));
                    to
                }
            };
            layer.normals.extend_from_slice(&mapped);
        }
        layer.indices.reserve(body.indices.len());
        for tri in body.indices.chunks_exact(3) {
            let tri = if self.mirror { [tri[0], tri[2], tri[1]] } else { [tri[0], tri[1], tri[2]] };
            layer.indices.extend_from_slice(&[base + tri[0], base + tri[1], base + tri[2]]);
        }
        Ok(())
    }
}

/// A placed macro body in millimetres (tests: extents and orientation).
#[cfg(test)]
fn place(body: &Body, m: &[f64; 12]) -> (Vec<[f64; 3]>, Vec<[f32; 3]>, Vec<u32>) {
    let t = Transform::new(m);
    let positions = body.positions.iter().map(|p| t.point(p)).collect();
    let normals = body.normals.iter().map(|n| t.normal(n)).collect();
    let mut indices = body.indices.clone();
    if t.mirror {
        indices.chunks_exact_mut(3).for_each(|tri| tri.swap(1, 2));
    }
    (positions, normals, indices)
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    d.get(o..o.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    d.get(o..o.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    u32_at(d, o).map(|v| v as i32)
}

fn f64_at(d: &[u8], o: usize) -> Option<f64> {
    d.get(o..o.checked_add(8)?).map(|b| f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

/// A whole number stored as a double (topology of §5.3).
fn whole(value: f64) -> Option<i64> {
    (value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15).then_some(value as i64)
}

/// Reads the header, the name and the element stream.
fn parse(data: &[u8]) -> Result<Drawing, String> {
    if data.len() < 12 || data[0..2] != [0x52, 0x02] {
        return Err("Allplan: not an Allplan drawing file (.ndw)".into());
    }
    if u16_at(data, 2) == Some(0) {
        return Err("Allplan: this is a layout (.npl); only drawing files (.ndw) are supported".into());
    }
    if data[2..4] != [0x02, 0x00] || u16_at(data, 4) != Some(PAGE as u16) || data[10..12] != [0x08, 0x08] {
        return Err("Allplan: unsupported file header; expected an Allplan drawing file (.ndw)".into());
    }
    let pages = usize::from(u16_at(data, 8).unwrap_or(0) / 2);
    let name = data
        .get(NAME_OFFSET..data.len().min(NAME_OFFSET + 2 * NAME_UNITS))
        .map(|bytes| {
            let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units).trim_end_matches([' ', '\0']).to_string()
        })
        .unwrap_or_default();
    let mut drawing = Drawing { name, pages, ..Drawing::default() };
    // The element stream ends at T (or at the end of a truncated file).
    let end = (12 + pages * PAGE).min(data.len());
    let stream = &data[..end];
    let mut p = STREAM_START;
    let mut runs = None;
    // Per key the first element record with data (§8.1); u32@24 = 0 is no key.
    let mut by_key: HashMap<Key, usize> = HashMap::new();
    let mut definitions: HashMap<u32, (usize, usize)> = HashMap::new();
    // Keys of all 3D body records, shown or not: 2D records of such an element are not drawn (§12.1).
    let mut body_keys = std::collections::HashSet::new();
    let mut lines = Vec::new();
    while p + 8 <= stream.len() {
        if is_padding(stream, p) {
            p += 8;
        } else if is_attribute(stream, p) {
            p += 8 + (2 * usize::from(stream[p + 2])).div_ceil(8) * 8;
        } else if let Some(step) = record_step(stream, p) {
            match stream[p + 4] {
                0xC6 => {
                    body_keys.extend(key_at(stream, p));
                    drawing.body(&stream[p..p + step], p);
                }
                0x82 | 0x84 => match decode_line(&stream[p..p + step]) {
                    Some(line) => lines.push(line),
                    None => drawing.lines_unreadable += 1,
                },
                0xEF | 0x6F => {
                    if let Some(key) = key_at(stream, p).filter(|key| key.0 != 0 && !by_key.contains_key(key)) {
                        if let Some(element) = decode_element(&stream[p..p + step], p) {
                            drawing.elements.push(element);
                            by_key.insert(key, drawing.elements.len() - 1);
                        }
                    }
                }
                // The first definition per macro number (§9.1); read when a placement needs it.
                0x5A => {
                    if let Some(number) = u32_at(stream, p + 28) {
                        definitions.entry(number).or_insert((p, step));
                    }
                }
                0xEB => drawing.placements.extend(decode_placement(&stream[p..p + step], p)),
                _ => {}
            }
            p += step;
        } else {
            // Resynchronise on the next strictly valid header, or stop.
            let runs = runs.get_or_insert_with(|| PaddingRuns::new(stream));
            match (p + 8..).step_by(8).take_while(|q| q + HEADER <= stream.len()).find(|&q| strict_resync(stream, q, runs)) {
                Some(q) => p = q,
                None => break,
            }
        }
    }
    // Element records may come before or after their body.
    for body in &mut drawing.bodies {
        body.element = if body.key.0 == 0 { None } else { by_key.get(&body.key).copied() };
    }
    for line in lines {
        if line.key.0 != 0 && body_keys.contains(&line.key) {
            drawing.lines_with_3d += 1;
        } else {
            drawing.lines.push(line);
        }
    }
    // Placements may come before or after their definition; each definition is read once.
    let mut read: HashMap<u32, Option<usize>> = HashMap::new();
    let mut triangles = 0usize;
    for placement in &mut drawing.placements {
        if placement.placed == Placed::Unreadable {
            continue;
        }
        let Some(&(at, step)) = definitions.get(&placement.number) else { continue };
        let index = *read.entry(placement.number).or_insert_with(|| {
            let definition = decode_macro(&stream[at..at + step], at);
            (!definition.bodies.is_empty()).then(|| {
                drawing.macros.push(definition);
                drawing.macros.len() - 1
            })
        });
        placement.placed = match index {
            None => Placed::Without3d,
            Some(i) if triangles + drawing.macros[i].triangles > MAX_MACRO_TRIANGLES => Placed::OverLimit,
            Some(i) => {
                triangles += drawing.macros[i].triangles;
                Placed::Resolved(i)
            }
        };
    }
    Ok(drawing)
}

fn is_padding(s: &[u8], p: usize) -> bool {
    s.get(p..p + 4).is_some_and(|b| b == [0; 4])
}

fn is_attribute(s: &[u8], p: usize) -> bool {
    p + 8 <= s.len() && s[p + 6] == 0xBE && s[p + 7] == 0x00
}

/// The full length of the record at `p` by the formula of §3.
fn record_len(s: &[u8], p: usize) -> Option<u64> {
    let n16 = u64::from(u16_at(s, p + 14)?);
    let n8 = u64::from(u16_at(s, p + 18)?) | u64::from(*s.get(p + 17)?) << 16;
    Some(HEADER as u64 + 16 * n16 + 8 * n8)
}

/// How far the reader moves past the record at `p`: 40 bytes into a container (0x64, 0x65) and
/// past a 0x62 record, the full length otherwise; `None` when the length does not fit the stream.
fn step_of(s: &[u8], p: usize) -> Option<usize> {
    if p + HEADER > s.len() {
        return None;
    }
    if matches!(s[p + 4], 0x62 | 0x64 | 0x65) {
        return Some(HEADER);
    }
    let len = usize::try_from(record_len(s, p)?).ok()?;
    (p.checked_add(len)? <= s.len()).then_some(len)
}

/// An element record as the reader accepts it in sequence (§3 item 3 and 4).
fn record_step(s: &[u8], p: usize) -> Option<usize> {
    if p + HEADER > s.len() || s[p] & 7 != 0 || s[p + 7] & 0xF0 != 0x50 {
        return None;
    }
    step_of(s, p)
}

/// A strictly valid header (§3 item 4), without looking further.
fn strict_header(s: &[u8], q: usize) -> Option<usize> {
    if q + HEADER > s.len() {
        return None;
    }
    let ok = s[q] != 0
        && s[q] & 7 == 0
        && s[q + 7] & 0xF0 == 0x50
        && matches!(s[q + 6], 0x00 | 0x04 | 0x08 | 0x38)
        && KNOWN_CLASSES.contains(&s[q + 4]);
    if ok { step_of(s, q) } else { None }
}

/// Where each run of padding in the stream ends, for the resync lookahead: without it, many
/// candidate headers pointing into one long run would each walk the whole run.
struct PaddingRuns {
    /// Per 8-byte slot from [`STREAM_START`]: the slot where a padding walk from it stops.
    stop: Vec<u32>,
}

impl PaddingRuns {
    fn new(s: &[u8]) -> Self {
        let slots = if s.len() >= STREAM_START + 8 { (s.len() - STREAM_START - 8) / 8 + 1 } else { 0 };
        let mut stop = vec![0u32; slots];
        let mut next = slots as u32;
        for i in (0..slots).rev() {
            if !is_padding(s, STREAM_START + 8 * i) {
                next = i as u32;
            }
            stop[i] = next;
        }
        Self { stop }
    }

    /// The first position from `p` (on the 8-byte grid of the stream) that is not padding.
    fn end(&self, s: &[u8], p: usize) -> usize {
        match p.checked_sub(STREAM_START).filter(|d| d % 8 == 0).and_then(|d| self.stop.get(d / 8)) {
            Some(&slot) => STREAM_START + 8 * slot as usize,
            // Off the grid (records keep it, so this does not happen): walk.
            None => {
                let mut next = p;
                while next + 8 <= s.len() && next - p <= PAGE && is_padding(s, next) {
                    next += 8;
                }
                next
            }
        }
    }
}

/// A strictly valid header that is followed by the stream end, an attribute block or another
/// strictly valid header (§3 item 4). Padding that runs to the stream end is always fine; padding
/// followed by data may be one page long at most.
fn strict_resync(s: &[u8], q: usize, runs: &PaddingRuns) -> bool {
    let Some(step) = strict_header(s, q) else { return false };
    let next = runs.end(s, q + step);
    if next + 8 > s.len() {
        return true;
    }
    if next - (q + step) > PAGE {
        return false;
    }
    is_attribute(s, next) || strict_header(s, next).is_some()
}

/// The outcome of decoding one 0xC6 record.
enum Decoded {
    Body(Body),
    Clip,
    NoFaces,
    Unreadable,
}

impl Drawing {
    fn body(&mut self, record: &[u8], offset: usize) {
        match decode_body(record, offset) {
            Decoded::Body(body) => self.bodies.push(body),
            Decoded::Clip => self.skipped_clip += 1,
            Decoded::NoFaces => self.skipped_no_faces += 1,
            Decoded::Unreadable => self.skipped_unreadable += 1,
        }
    }
}

/// A face: its loops of vertex indices, the first one the outer boundary.
type Face = Vec<Vec<usize>>;

/// Decodes a 3D body record (§5); `record` is the whole record.
fn decode_body(r: &[u8], offset: usize) -> Decoded {
    match decode_body_inner(r, offset) {
        Some(decoded) => decoded,
        None => Decoded::Unreadable,
    }
}

fn decode_body_inner(r: &[u8], offset: usize) -> Option<Decoded> {
    if r.len() < 64 || r[40] != 0x1E || r[42] != 0x03 {
        return None;
    }
    let nm = usize::from(r[41]);
    let kind = r[43];
    if !matches!(nm, 0 | 12) || !matches!(kind, 0 | 1 | 4) {
        return None;
    }
    let mut m = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    for (i, value) in m.iter_mut().enumerate().take(nm) {
        *value = f64_at(r, 64 + 8 * i)?;
    }
    let h = 64 + 8 * nm;
    let form = u16_at(r, h)?;
    if form == FORM_CLIP {
        return Some(Decoded::Clip);
    }
    let v = i64::from(i32_at(r, h + 4)?);
    let e = usize::try_from(u32_at(r, h + 8)?).ok()?;
    let f = usize::try_from(u32_at(r, h + 12)?).ok()?;
    let l = usize::try_from(u32_at(r, h + 16)?).ok()?;
    if f == 0 || v == 0 {
        return Some(Decoded::NoFaces);
    }
    // An open surface (§9.3): explicit faces, drawn as they are, never turned round.
    let open = form == FORM_OPEN;
    // Kind 0 is a prism of form 0x0301 (§5.4) or an open surface; other forms are not known yet.
    if kind == 0 && !(open || form == 0x0301 && v < 0) {
        return None;
    }
    let count = usize::try_from(v.unsigned_abs()).ok()?;
    let stored = if kind == 4 { count.checked_add(1)? } else { count };
    // Kind 0 has no 8 constant bytes before the vertices (§5.1, v0.2.1).
    let vertices_at = h + if kind == 0 { 24 } else { 32 };
    let bbox_at = vertices_at.checked_add(stored.checked_mul(24)?)?;
    let topology_at = bbox_at.checked_add(48)?;
    if topology_at > r.len() {
        return None;
    }
    let mut points = Vec::with_capacity(stored);
    for i in 0..stored {
        let o = vertices_at + 24 * i;
        let (x, y, z) = (f64_at(r, o)?, f64_at(r, o + 8)?, f64_at(r, o + 16)?);
        // Column-major (§5.2, v0.2.1).
        let world = [
            m[0] * x + m[3] * y + m[6] * z + m[9],
            m[1] * x + m[4] * y + m[7] * z + m[10],
            m[2] * x + m[5] * y + m[8] * z + m[11],
        ];
        points.push(world);
    }
    // Slot 0 of an explicit body is unused (1-based indices).
    let used = if kind == 4 { 1 } else { 0 };
    if points[used..].iter().flatten().any(|c| !c.is_finite()) {
        return None;
    }
    // Kind 4 keeps slot 0 unused; an open kind-0 surface indexes its |V| vertices from 1 (§9.3).
    let faces = match (kind, open) {
        (4, _) => explicit_faces(r, topology_at, count, e, f, l, 0)?,
        (0, true) => explicit_faces(r, topology_at, count, e, f, l, 1)?,
        _ => prism_faces(v, count)?,
    };
    // The tail follows the bounding box, or the topology of an explicit body (§10.1).
    let explicit = kind == 4 || (kind == 0 && open);
    let tail_at = if explicit { topology_at.saturating_add(8usize.saturating_mul(e.saturating_add(f).saturating_add(l))) } else { topology_at };
    let surface = r.get(tail_at..).and_then(surface_name);
    if faces.is_empty() {
        return Some(Decoded::NoFaces);
    }
    let loops: Vec<Vec<Vec<[f64; 3]>>> =
        faces.iter().map(|face| face.iter().map(|ring| ring.iter().map(|&i| points[i]).collect()).collect()).collect();
    // One orientation per body (§5.7, answer 6): when the signed volume, a fan over the outer
    // loop of every face, is negative, all faces turn round. Taken about the middle of the
    // bounding box: the same for a closed body, but precise far from the origin.
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &points[used..] {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let center: [f64; 3] = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
    let rel = |p: [f64; 3]| -> [f64; 3] { std::array::from_fn(|k| p[k] - center[k]) };
    let volume: f64 = loops
        .iter()
        .map(|face| {
            let outer = &face[0];
            (1..outer.len().saturating_sub(1))
                .map(|i| dot(rel(outer[0]), cross(rel(outer[i]), rel(outer[i + 1]))) / 6.0)
                .sum::<f64>()
        })
        .sum();
    let flip = !open && volume < 0.0;
    let mut body = Body {
        offset,
        record_type: u16_at(r, 4)?,
        form,
        kind,
        open,
        auxiliary: r[1] & 1 == 1,
        key: key_at(r, 0)?,
        element: None,
        color_number: u16_at(r, 20)?,
        surface,
        positions: Vec::new(),
        normals: Vec::new(),
        indices: Vec::new(),
    };
    for face in &loops {
        triangulate(face, flip, &mut body);
    }
    Some(if body.indices.is_empty() { Decoded::NoFaces } else { Decoded::Body(body) })
}

/// Faces of a prism (§5.4): `count` vertices, the bottom ring then the top ring.
fn prism_faces(v: i64, count: usize) -> Option<Vec<Face>> {
    if count % 2 != 0 || count < 6 {
        return None;
    }
    let h = count / 2;
    let bottom: Vec<usize> = (0..h).rev().collect();
    let top: Vec<usize> = (h..count).collect();
    let mut faces = vec![vec![bottom], vec![top]];
    if v < 0 {
        faces.extend((0..h).map(|i| {
            let j = (i + 1) % h;
            vec![vec![i, j, h + j, h + i]]
        }));
    }
    Some(faces)
}

/// Faces of an explicit body (§5.3): `e` edges, `f` face sizes and `l` loop entries after the
/// bounding box; vertex indices run 1..=`count` and point at the stored vertex `index − shift`.
fn explicit_faces(r: &[u8], at: usize, count: usize, e: usize, f: usize, l: usize, shift: usize) -> Option<Vec<Face>> {
    let sizes_at = at.checked_add(e.checked_mul(8)?)?;
    let entries_at = sizes_at.checked_add(f.checked_mul(8)?)?;
    let end = entries_at.checked_add(l.checked_mul(8)?)?;
    if end > r.len() {
        return None;
    }
    let mut edges = Vec::with_capacity(e);
    for i in 0..e {
        let a = usize::try_from(i32_at(r, at + 8 * i)?).ok()?;
        let b = usize::try_from(i32_at(r, at + 8 * i + 4)?).ok()?;
        if !(1..=count).contains(&a) || !(1..=count).contains(&b) {
            return None;
        }
        edges.push((a - shift, b - shift));
    }
    let mut sizes = Vec::with_capacity(f);
    for i in 0..f {
        sizes.push(usize::try_from(whole(f64_at(r, sizes_at + 8 * i)?)?).ok()?);
    }
    if sizes.iter().try_fold(0usize, |sum, &n| sum.checked_add(n))? != l {
        return None;
    }
    let mut oriented = Vec::with_capacity(l);
    for i in 0..l {
        let k = whole(f64_at(r, entries_at + 8 * i)?)?;
        let edge = *edges.get(usize::try_from(k.unsigned_abs()).ok()?.checked_sub(1)?)?;
        oriented.push(if k > 0 { edge } else { (edge.1, edge.0) });
    }
    let mut faces = Vec::with_capacity(f);
    let mut next = 0;
    for size in sizes {
        let entries = &oriented[next..next + size];
        next += size;
        // A loop closes when an edge ends where its first edge started.
        let mut loops = Vec::new();
        let mut ring = Vec::new();
        let mut start = None;
        for &(a, b) in entries {
            let first = *start.get_or_insert(a);
            ring.push(a);
            if b == first {
                loops.push(std::mem::take(&mut ring));
                start = None;
            }
        }
        // A face with an open loop is left out.
        if ring.is_empty() && !loops.is_empty() {
            faces.push(loops);
        }
    }
    Some(faces)
}

/// Newell normal of a ring.
fn newell(ring: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Triangulates a face (outer loop plus holes) into `body`, facing along the Newell normal of
/// its outer loop, or the other way when `flip`.
fn triangulate(loops: &[Vec<[f64; 3]>], flip: bool, body: &mut Body) {
    let mut rings: Vec<Vec<[f64; 3]>> = Vec::with_capacity(loops.len());
    for (i, ring) in loops.iter().enumerate() {
        let mut clean: Vec<[f64; 3]> = Vec::with_capacity(ring.len());
        for &p in ring {
            if clean.last() != Some(&p) {
                clean.push(p);
            }
        }
        while clean.len() > 1 && clean.first() == clean.last() {
            clean.pop();
        }
        if clean.len() >= 3 {
            rings.push(clean);
        } else if i == 0 {
            return;
        }
    }
    let Some(outer) = rings.first() else { return };
    // Work relative to the first point, for precision far from the origin.
    let anchor = outer[0];
    let local: Vec<Vec<[f64; 3]>> =
        rings.iter().map(|ring| ring.iter().map(|p| std::array::from_fn(|k| p[k] - anchor[k])).collect()).collect();
    let mut normal = newell(&local[0]);
    let length = dot(normal, normal).sqrt();
    if !length.is_finite() || length < 1e-12 {
        return;
    }
    if flip {
        normal = normal.map(|c| -c);
    }
    let unit = normal.map(|c| c / length);
    let axis = (0..3).max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs())).unwrap_or(2);
    let (u, w) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let points: Vec<[f64; 3]> = local.iter().flatten().copied().collect();
    let flat: Vec<f64> = points.iter().flat_map(|p| [p[u], p[w]]).collect();
    let mut holes = Vec::new();
    let mut start = 0;
    for ring in &local[..local.len() - 1] {
        start += ring.len();
        holes.push(start);
    }
    let Ok(triangles) = earcutr::earcut(&flat, &holes, 2) else { return };
    let Some(base) = u32::try_from(body.positions.len()).ok().filter(|b| u32::try_from(points.len()).ok().and_then(|n| b.checked_add(n)).is_some()) else {
        return;
    };
    let mut indices = Vec::with_capacity(triangles.len());
    for tri in triangles.chunks_exact(3) {
        let [a, b, c] = [points[tri[0]], points[tri[1]], points[tri[2]]];
        let ab: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
        let ac: [f64; 3] = std::array::from_fn(|k| c[k] - a[k]);
        let side = dot(cross(ab, ac), normal);
        if side == 0.0 || !side.is_finite() {
            continue;
        }
        let ids = if side > 0.0 { [tri[0], tri[1], tri[2]] } else { [tri[0], tri[2], tri[1]] };
        indices.extend(ids.map(|i| base + i as u32));
    }
    if !indices.is_empty() {
        body.indices.extend(indices);
        body.positions.extend(points.iter().map(|p| std::array::from_fn(|k| p[k] + anchor[k])));
        body.normals.extend(std::iter::repeat_n(unit.map(|c| c as f32), points.len()));
    }
}

/// The first `.surf` name in the tail of a body (§10.1): at an even offset, a run of at least
/// three UTF-16 name characters ending in NUL whose text ends in `.surf`.
fn surface_name(tail: &[u8]) -> Option<String> {
    // Name characters: printable ASCII and Latin letters. A stricter class than "≥ 0x20", so that
    // the high half of a double right before the name does not become part of it.
    let name_char = |u: u16| (0x20..=0x7E).contains(&u) || (0xA0..=0x24F).contains(&u);
    let units: Vec<u16> = tail.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let mut i = 0;
    while i < units.len() {
        if !name_char(units[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < units.len() && name_char(units[i]) {
            i += 1;
        }
        if units.get(i) == Some(&0) && i - start >= 3 {
            let text = String::from_utf16_lossy(&units[start..i]);
            if text.to_lowercase().ends_with(".surf") {
                return Some(text);
            }
        }
    }
    None
}

/// Files of the project folder (§10), found case-insensitively per path component.
trait ProjectFiles {
    /// The bytes of the file at `path` (components below the project folder), if it is there.
    fn read(&mut self, path: &[&str]) -> Option<Vec<u8>>;
}

/// Largest preview side of a `.surf` that is averaged (§10.2; the samples have 120).
const MAX_PREVIEW: usize = 4096;
/// Most pixels read per side of the middle square of a preview (§10.2).
const PREVIEW_SAMPLES: usize = 256;

/// Largest project file read (a `.surf` or `animation.cfg` is a few kB).
const MAX_PROJECT_FILE: u64 = 16 << 20;

/// The project folder on disk: the folder of the drawing file. Each directory is listed once.
struct Folder {
    root: std::path::PathBuf,
    listings: HashMap<std::path::PathBuf, HashMap<String, std::path::PathBuf>>,
}

impl Folder {
    fn new(root: &std::path::Path) -> Self {
        // A drawing file named without a folder lies in the current one.
        let root = if root.as_os_str().is_empty() { std::path::Path::new(".") } else { root };
        Self { root: root.to_path_buf(), listings: HashMap::new() }
    }
}

impl ProjectFiles for Folder {
    fn read(&mut self, path: &[&str]) -> Option<Vec<u8>> {
        let at = self.find(path)?;
        let metadata = std::fs::metadata(&at).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_PROJECT_FILE {
            return None;
        }
        std::fs::read(&at).ok()
    }
}

/// The path components of a `.surf` name below `design/`; `None` for names that would leave it.
fn surface_path(name: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = name.split(['\\', '/']).collect();
    let bad = |part: &&str| part.is_empty() || *part == "." || *part == ".." || part.contains(':');
    (!parts.iter().any(bad)).then_some(parts)
}

/// The colour of a `.surf` file (§10.2) and whether it has a texture.
fn surface_color(data: &[u8]) -> Option<([u8; 3], bool)> {
    let tiff = Tiff::new(data)?;
    let rgb = tiff.bytes(65001).filter(|b| b.len() >= 3).map(|b| [b[0], b[1], b[2]])?;
    let texture = tiff.bytes(65019).is_some_and(|b| {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units).trim_matches(['\0', ' ']).chars().next().is_some()
    });
    if !texture {
        return Some((rgb, false));
    }
    // With a texture, 65001 is only a tint: the middle of the palette preview approximates the
    // colour; other preview kinds keep 65001.
    Some((tiff.preview_middle().unwrap_or(rgb), true))
}

/// The first IFD of a little-endian TIFF, enough for the tags of a `.surf` (§10.2).
struct Tiff<'a> {
    data: &'a [u8],
    /// Tag → (type, count, offset of the value field).
    entries: HashMap<u16, (u16, u32, usize)>,
}

impl<'a> Tiff<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        if data.get(0..4) != Some(b"II*\0") {
            return None;
        }
        let ifd = usize::try_from(u32_at(data, 4)?).ok()?;
        let count = usize::from(u16_at(data, ifd)?);
        let mut entries = HashMap::new();
        for i in 0..count {
            let at = ifd.checked_add(2 + 12 * i)?;
            let (tag, kind, n) = (u16_at(data, at)?, u16_at(data, at + 2)?, u32_at(data, at + 4)?);
            entries.entry(tag).or_insert((kind, n, at + 8));
        }
        Some(Self { data, entries })
    }

    /// The raw value bytes of a tag (inline when they fit in four bytes).
    fn bytes(&self, tag: u16) -> Option<&'a [u8]> {
        let &(kind, n, field) = self.entries.get(&tag)?;
        let size = match kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 => 4,
            _ => return None,
        };
        let len = usize::try_from(n).ok()?.checked_mul(size)?;
        let at = if len <= 4 { field } else { usize::try_from(u32_at(self.data, field)?).ok()? };
        self.data.get(at..at.checked_add(len)?)
    }

    /// The numbers of a SHORT or LONG tag.
    fn numbers(&self, tag: u16) -> Option<Vec<u32>> {
        let bytes = self.bytes(tag)?;
        match self.entries.get(&tag)?.0 {
            3 => Some(bytes.chunks_exact(2).map(|c| u32::from(u16::from_le_bytes([c[0], c[1]]))).collect()),
            4 => Some(bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()),
            _ => None,
        }
    }

    fn number(&self, tag: u16, default: u32) -> Option<u32> {
        match self.entries.contains_key(&tag) {
            true => self.numbers(tag)?.first().copied(),
            false => Some(default),
        }
    }

    /// The mean colour of the middle square of an uncompressed 8-bit palette image: columns
    /// 3w/8 .. 5w/8 − 1 and rows 3h/8 .. 5h/8 − 1 (§10.2). Bounded: no preview above
    /// [`MAX_PREVIEW`] pixels a side, and at most [`PREVIEW_SAMPLES`]² pixels read, at a fixed step.
    fn preview_middle(&self) -> Option<[u8; 3]> {
        let w = usize::try_from(self.number(256, 0)?).ok()?;
        let h = usize::try_from(self.number(257, 0)?).ok()?;
        let supported = self.number(259, 1)? == 1
            && self.number(262, 2)? == 3
            && self.number(277, 1)? == 1
            && self.numbers(258).is_some_and(|bits| !bits.is_empty() && bits.iter().all(|&b| b == 8));
        if !supported || w == 0 || h == 0 || w > MAX_PREVIEW || h > MAX_PREVIEW {
            return None;
        }
        let map = self.numbers(320).filter(|m| m.len() >= 768)?;
        let offsets = self.numbers(273)?;
        let counts = self.numbers(279);
        let rows = usize::try_from(self.number(278, u32::MAX)?).ok()?.clamp(1, h);
        let (x0, x1, y0, y1) = (3 * w / 8, 5 * w / 8, 3 * h / 8, 5 * h / 8);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let step = |from: usize, to: usize| (to - from).div_ceil(PREVIEW_SAMPLES);
        let (dx, dy) = (step(x0, x1), step(y0, y1));
        let mut sum = [0u64; 3];
        let mut n = 0u64;
        for y in (y0..y1).step_by(dy) {
            let strip = y / rows;
            let start = usize::try_from(*offsets.get(strip)?).ok()?;
            let end = match &counts {
                Some(c) => start.checked_add(usize::try_from(*c.get(strip)?).ok()?)?,
                None => self.data.len(),
            };
            for x in (x0..x1).step_by(dx) {
                let at = start.checked_add((y % rows).checked_mul(w)?.checked_add(x)?)?;
                if at >= end {
                    return None;
                }
                let index = usize::from(*self.data.get(at)?);
                for (k, total) in sum.iter_mut().enumerate() {
                    *total += u64::from(map[256 * k + index] >> 8);
                }
                n += 1;
            }
        }
        Some(sum.map(|total| ((total + n / 2) / n) as u8))
    }
}

/// The colour table of `animation.cfg` (§10.3): colour number → RGB. The u32 with the number
/// follows each name after 2 or 4 bytes, by file layout, not by the version field: the gap that
/// matches for most names in the file comes first (an entry like `*0` can match at both).
fn color_table(data: &[u8]) -> HashMap<u16, [u8; 3]> {
    let digit = |at: usize| data.get(at..at + 2).is_some_and(|u| u[0].is_ascii_digit() && u[1] == 0);
    let mut names = Vec::new();
    for name in 2..data.len().saturating_sub(3) {
        if data[name] != b'*' || data[name + 1] != 0 || !digit(name + 2) {
            continue;
        }
        let Some(len) = u16_at(data, name - 2).map(usize::from) else { continue };
        if len < 4 || len % 2 != 0 || len > 14 {
            continue;
        }
        let end = name + len;
        if !(name + 2..end).step_by(2).all(digit) {
            continue;
        }
        let number = (name + 2..end).step_by(2).fold(0u32, |n, at| n * 10 + u32::from(data[at] - b'0'));
        names.push((end, number));
    }
    let matches = |gap: usize| names.iter().filter(|&&(end, n)| u32_at(data, end + gap) == Some(n)).count();
    let gaps: [usize; 2] = if matches(4) > matches(2) { [4, 2] } else { [2, 4] };
    let mut table = HashMap::new();
    for (end, number) in names {
        let Ok(key) = u16::try_from(number) else { continue };
        for gap in gaps {
            if u32_at(data, end + gap) == Some(number) {
                if let Some(rgb) = data.get(end + gap + 4..end + gap + 7) {
                    table.entry(key).or_insert([rgb[0], rgb[1], rgb[2]]);
                }
                break;
            }
        }
    }
    table
}

/// Where the colour of a body comes from (§10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Paint {
    Surface { rgb: [u8; 3], textured: bool },
    Number([u8; 3]),
    /// The category colour.
    Fallback,
}

impl Paint {
    fn rgba(self, fallback: [f32; 3]) -> [u8; 4] {
        let [r, g, b] = match self {
            Paint::Surface { rgb, .. } | Paint::Number(rgb) => rgb,
            Paint::Fallback => fallback.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8),
        };
        [r, g, b, 255]
    }
}

/// How many bodies took their colour from which source.
#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    textured: usize,
    plain: usize,
    number: usize,
    fallback: usize,
}

impl Tally {
    fn add(&mut self, paint: Paint) {
        match paint {
            Paint::Surface { textured: true, .. } => self.textured += 1,
            Paint::Surface { .. } => self.plain += 1,
            Paint::Number(_) => self.number += 1,
            Paint::Fallback => self.fallback += 1,
        }
    }

    fn merge(&mut self, other: Tally) {
        self.textured += other.textured;
        self.plain += other.plain;
        self.number += other.number;
        self.fallback += other.fallback;
    }

    fn text(&self) -> String {
        format!(
            "surface {} (textured {}), colour number {}, category colour {}",
            self.textured + self.plain,
            self.textured,
            self.number,
            self.fallback
        )
    }
}

/// The colours of the bodies of a drawing file from its project folder (§10).
struct Painted {
    /// Per drawing body.
    bodies: Vec<Paint>,
    /// Per macro, per body.
    macros: Vec<Vec<Paint>>,
    /// Some colour came from the project files: the layers get vertex colours.
    active: bool,
    /// The visible bodies of the drawing file, and the macro bodies.
    visible: Tally,
    macro_bodies: Tally,
    info: Vec<(String, String)>,
}

/// Colours from a project folder (§10): `animation.cfg` is read once, each surface once, for any
/// number of drawing files.
struct Painter<'a> {
    files: &'a mut dyn ProjectFiles,
    /// Version field and size of `animation.cfg`, when there is one.
    config: Option<(u16, usize)>,
    table: HashMap<u16, [u8; 3]>,
    surfaces: HashMap<String, Option<([u8; 3], bool)>>,
}

impl<'a> Painter<'a> {
    fn new(files: &'a mut dyn ProjectFiles) -> Self {
        let config = files.read(&["animation.cfg"]);
        let table = config.as_deref().map(color_table).unwrap_or_default();
        let config = config.map(|data| (u16_at(&data, 2).unwrap_or(0), table.len()));
        Self { files, config, table, surfaces: HashMap::new() }
    }

    /// The colour of a body: its surface, else its colour number, else the category colour.
    fn body(&mut self, body: &Body) -> Paint {
        if let Some(name) = &body.surface {
            let files = &mut *self.files;
            let found = *self.surfaces.entry(name.to_lowercase()).or_insert_with(|| {
                let parts = surface_path(name)?;
                let path: Vec<&str> = std::iter::once("design").chain(parts).collect();
                surface_color(&files.read(&path)?)
            });
            if let Some((rgb, textured)) = found {
                return Paint::Surface { rgb, textured };
            }
        }
        self.table.get(&body.color_number).map_or(Paint::Fallback, |&rgb| Paint::Number(rgb))
    }

    fn paint(&mut self, drawing: &Drawing) -> Painted {
        let bodies: Vec<Paint> = drawing.bodies.iter().map(|b| self.body(b)).collect();
        let macros: Vec<Vec<Paint>> = drawing.macros.iter().map(|m| m.bodies.iter().map(|b| self.body(b)).collect()).collect();
        let active = bodies.iter().chain(macros.iter().flatten()).any(|p| *p != Paint::Fallback);
        let mut visible = Tally::default();
        drawing.bodies.iter().zip(&bodies).filter(|(b, _)| !b.auxiliary).for_each(|(_, p)| visible.add(*p));
        let mut macro_bodies = Tally::default();
        macros.iter().flatten().for_each(|p| macro_bodies.add(*p));
        let info = vec![
            ("Allplan colours (visible bodies)".into(), visible.text()),
            ("Allplan colours (macro bodies)".into(), macro_bodies.text()),
            ("Allplan project files".into(), self.files_line()),
        ];
        Painted { bodies, macros, active, visible, macro_bodies, info }
    }

    fn files_line(&self) -> String {
        let found = self.surfaces.values().filter(|s| s.is_some()).count();
        format!(
            "animation.cfg: {}; surfaces found: {found} of {}",
            match self.config {
                Some((version, colours)) => format!("version {version} ({colours} colours)"),
                None => "not found".into(),
            },
            self.surfaces.len()
        )
    }
}

/// Looks up the colour of every body of one drawing file (§10).
fn paint(drawing: &Drawing, files: &mut dyn ProjectFiles) -> Painted {
    Painter::new(files).paint(drawing)
}

/// Appends a colour for the last `count` vertices of a layer that has vertex colours.
fn paint_vertices(layer: &mut Layer, count: usize, paint: Paint, fallback: [f32; 3]) {
    if let Some(colors) = layer.colors.as_mut() {
        colors.extend(std::iter::repeat_n(paint.rgba(fallback), count));
    }
}

/// Rounds a quantity for display (§8.4).
fn rounded(value: f64) -> serde_json::Value {
    if value.is_finite() { serde_json::json!((value * 1000.0).round() / 1000.0) } else { serde_json::Value::Null }
}

/// Extra properties every element of a drawing file gets (in a project: file and storey).
type Extra = serde_json::Map<String, serde_json::Value>;

/// The properties of a body: the record (v0.1) and its element (§8.5).
fn body_props(drawing: &Drawing, body: &Body, extra: &Extra) -> String {
    let mut props = serde_json::json!({
        "Allplan drawing file": drawing.name,
        "Record offset": format!("0x{:X}", body.offset),
        "Record class": format!("0x{:02X}", body.record_type & 0xFF),
        "Record type": format!("0x{:04X}", body.record_type),
        "Form": format!("0x{:04X}", body.form),
        "Kind": match body.kind { 4 => "explicit topology (4)".to_string(), k => format!("prism ({k})") },
        "Auxiliary": body.auxiliary,
    });
    if !body.auxiliary {
        props["Category"] = category(drawing, body).name().into();
    }
    if body.open {
        props["Open surface"] = true.into();
    }
    if let Some(surface) = &body.surface {
        props["Surface"] = surface.clone().into();
    }
    if let (Some(element), Some(map)) = (body.element.map(|i| &drawing.elements[i]), props.as_object_mut()) {
        if !element.name.is_empty() {
            map.insert("Name".into(), element.name.clone().into());
        }
        if let Some((group, subtype)) = element.type_code {
            let label = element_type(group, subtype)
                .map(|(label, _)| label.to_string())
                .unwrap_or_else(|| format!("Element {group:02X} {subtype:02X}"));
            map.insert("Element type".into(), label.into());
            map.insert("Type code".into(), format!("{group:02X} {subtype:02X}").into());
        }
        let labels = ["Height (m)", "Thickness (m)", "Length (m)", "Area (m²)", "Volume (m³)"];
        for (label, &value) in labels.iter().zip(&element.quantities) {
            map.insert((*label).into(), rounded(value));
        }
        map.insert("Element record".into(), format!("0x{:02X} at 0x{:X}", element.class, element.offset).into());
    }
    if let Some(map) = props.as_object_mut() {
        map.extend(extra.clone());
    }
    props.to_string()
}

/// Appends triangles (millimetres) to a layer; returns the first index.
fn append(layer: &mut Layer, positions: &[[f64; 3]], normals: &[[f32; 3]], indices: &[u32]) -> Result<u32, String> {
    let base = u32::try_from(layer.vertex_count()).map_err(|_| "Allplan: too many vertices")?;
    let first = u32::try_from(layer.indices.len()).map_err(|_| "Allplan: too many triangles")?;
    layer.positions.extend(positions.iter().flat_map(|p| p.map(|c| (c * MM) as f32)));
    layer.normals.extend(normals.iter().flatten());
    for &i in indices {
        layer.indices.push(base.checked_add(i).ok_or("Allplan: too many vertices")?);
    }
    Ok(first)
}

/// The properties of a macro placement (§9.4).
fn placement_props(drawing: &Drawing, placement: &Placement, definition: &Macro, extra: &Extra) -> String {
    let mut props = serde_json::json!({
        "Allplan drawing file": drawing.name,
        "Record offset": format!("0x{:X}", placement.offset),
        "Record class": "0xEB",
        "Macro": definition.name,
        "Macro number": definition.number,
        "Bodies": definition.bodies.len(),
    });
    let name = if placement.name.is_empty() { &definition.name } else { &placement.name };
    if let Some(map) = props.as_object_mut() {
        if !name.is_empty() {
            map.insert("Name".into(), name.clone().into());
        }
        map.extend(extra.clone());
    }
    props.to_string()
}

/// How many placements there are and what became of them.
fn placement_summary(drawing: &Drawing) -> String {
    let count = |want: fn(&Placed) -> bool| drawing.placements.iter().filter(|p| want(&p.placed)).count();
    format!(
        "{} (shown {}, without 3D {}, unknown macro {}, unreadable {}, over the triangle limit {})",
        drawing.placements.len(),
        count(|p| matches!(p, Placed::Resolved(_))),
        count(|p| *p == Placed::Without3d),
        count(|p| *p == Placed::UnknownMacro),
        count(|p| *p == Placed::Unreadable),
        count(|p| *p == Placed::OverLimit),
    )
}

/// The layer of a visible body: the category of its element type, `Other` without one (§8.5).
fn category(drawing: &Drawing, body: &Body) -> Category {
    body.element
        .and_then(|i| drawing.elements[i].type_code)
        .and_then(|(group, subtype)| element_type(group, subtype))
        .map_or(Category::Other, |(_, category)| category)
}

/// What a body of a drawing file is, for choosing its layer and fallback colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// A visible body of the drawing file.
    Body(Category),
    /// A visible body of a macro placement.
    Macro,
    Auxiliary,
}

impl Slot {
    fn color(self) -> [f32; 3] {
        match self {
            Slot::Body(category) => category.color(),
            Slot::Macro => MACRO_COLOR,
            Slot::Auxiliary => AUXILIARY_COLOR,
        }
    }
}

/// Where the bodies of one drawing file go: the layers, which layer per slot, the element id per
/// record offset, and extra properties.
struct Target<'a> {
    layers: &'a mut [Layer],
    layer_of: &'a dyn Fn(Slot) -> usize,
    id_of: &'a dyn Fn(usize) -> u64,
    extra: &'a Extra,
}

/// Appends the bodies and macro placements of a drawing file to layers. A placement is one
/// element: its visible bodies and its auxiliary ones, under the id of the placement record (§9.4).
fn emit(drawing: &Drawing, painted: Option<&Painted>, target: Target) -> Result<(), String> {
    let paint_of = |paints: Option<&Vec<Paint>>, i: usize| paints.and_then(|p| p.get(i)).copied().unwrap_or(Paint::Fallback);
    for (i, body) in drawing.bodies.iter().enumerate() {
        let slot = if body.auxiliary { Slot::Auxiliary } else { Slot::Body(category(drawing, body)) };
        let Some(layer) = target.layers.get_mut((target.layer_of)(slot)) else { continue };
        let id = (target.id_of)(body.offset);
        let first = append(layer, &body.positions, &body.normals, &body.indices)?;
        paint_vertices(layer, body.positions.len(), paint_of(painted.map(|p| &p.bodies), i), slot.color());
        let count = u32::try_from(body.indices.len()).map_err(|_| "Allplan: too many triangles")?;
        layer.elements.push((id, first, count));
        layer.props.push((id, body_props(drawing, body, target.extra)));
    }
    for placement in &drawing.placements {
        let Placed::Resolved(index) = placement.placed else { continue };
        let definition = &drawing.macros[index];
        let id = (target.id_of)(placement.offset);
        let transform = Transform::new(&placement.matrix);
        let mut props = Some(placement_props(drawing, placement, definition, target.extra));
        for (auxiliary, slot) in [(false, Slot::Macro), (true, Slot::Auxiliary)] {
            let Some(layer) = target.layers.get_mut((target.layer_of)(slot)) else { continue };
            let first = u32::try_from(layer.indices.len()).map_err(|_| "Allplan: too many triangles")?;
            for (i, body) in definition.bodies.iter().enumerate().filter(|(_, b)| b.auxiliary == auxiliary) {
                transform.append(layer, body)?;
                paint_vertices(layer, body.positions.len(), paint_of(painted.and_then(|p| p.macros.get(index)), i), slot.color());
            }
            let end = u32::try_from(layer.indices.len()).map_err(|_| "Allplan: too many triangles")?;
            if end > first {
                layer.elements.push((id, first, end - first));
                layer.props.extend(props.take().map(|p| (id, p)));
            }
        }
    }
    Ok(())
}

/// [`build_at`] at height 0 (tests).
#[cfg(test)]
fn build(drawing: &Drawing, painted: Option<&Painted>) -> Result<Loaded, String> {
    build_at(drawing, painted, 0.0)
}

/// Colour of the 2D lines: dark, like ink (§12.3).
const LINE_COLOR: [f32; 3] = [0.20, 0.20, 0.22];
/// How far above their storey the 2D lines are drawn (mm, §12.2).
const LINE_LIFT: f64 = 10.0;

/// Half the width of the 2D line ribbons: a share of the extent of the lines (between the 2nd
/// and 98th percentile, so a few far-off lines do not widen them all), at least 5 mm.
fn line_half_width<'a>(lines: impl Iterator<Item = &'a Line2d>) -> f64 {
    let points: Vec<[f64; 2]> = lines.flat_map(|l| l.points.iter().copied()).collect();
    if points.is_empty() {
        return 5.0;
    }
    let step = (points.len() / 100_000).max(1);
    let mut extent = [0.0f64; 2];
    for (axis, e) in extent.iter_mut().enumerate() {
        let mut values: Vec<f64> = points.iter().step_by(step).map(|p| p[axis]).collect();
        values.sort_by(f64::total_cmp);
        let at = |f: f64| values[((values.len() - 1) as f64 * f).round() as usize];
        *e = at(0.98) - at(0.02);
    }
    (extent[0].hypot(extent[1]) / 3000.0).max(5.0)
}

/// Appends 2D lines to a layer as flat ribbons facing up at height `z` (mm), with square ends;
/// a polyline as its segments, not closed (§12.1). Returns the number of segments drawn.
fn emit_lines(layer: &mut Layer, lines: &[Line2d], z: f64, half: f64) -> Result<usize, String> {
    let mut segments = 0;
    for line in lines {
        for pair in line.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = dx.hypot(dy);
            if !(length > 1e-9) {
                continue;
            }
            let (ux, uy) = (dx / length * half, dy / length * half);
            let (start, end) = ([a[0] - ux, a[1] - uy], [b[0] + ux, b[1] + uy]);
            // Counter-clockwise seen from above: start right, end right, end left, start left.
            let quad = [
                [start[0] + uy, start[1] - ux, z],
                [end[0] + uy, end[1] - ux, z],
                [end[0] - uy, end[1] + ux, z],
                [start[0] - uy, start[1] + ux, z],
            ];
            append(layer, &quad, &[[0.0, 0.0, 1.0]; 4], &[0, 1, 2, 0, 2, 3])?;
            paint_vertices(layer, 4, Paint::Fallback, LINE_COLOR);
            segments += 1;
        }
    }
    Ok(segments)
}

/// What became of the 2D records of drawing files.
fn lines_summary<'a>(drawings: impl Iterator<Item = &'a Drawing>, segments: usize) -> String {
    let (mut lines, mut polylines, mut with_3d, mut unreadable) = (0, 0, 0, 0);
    for d in drawings {
        lines += d.lines.iter().filter(|l| l.class == 0x82).count();
        polylines += d.lines.iter().filter(|l| l.class == 0x84).count();
        with_3d += d.lines_with_3d;
        unreadable += d.lines_unreadable;
    }
    format!(
        "{lines} lines and {polylines} polylines ({segments} segments drawn); {with_3d} part of a 3D element and \
         {unreadable} unreadable, not drawn"
    )
}

/// The layers of one drawing file: visible bodies per category, macros, 2D lines at height `z`
/// (mm), and the auxiliary bodies in one hidden layer.
fn build_at(drawing: &Drawing, painted: Option<&Painted>, z: f64) -> Result<Loaded, String> {
    let resolved = drawing.placements.iter().filter(|p| matches!(p.placed, Placed::Resolved(_))).count();
    if drawing.bodies.is_empty() && resolved == 0 && drawing.lines.is_empty() {
        let name = if drawing.name.is_empty() { String::new() } else { format!(" \"{}\"", drawing.name) };
        return Err(format!(
            "Allplan: the drawing file{name} has no 3D bodies and no 2D lines. This reader shows 3D bodies, macros \
             and 2D lines; texts, hatchings, arcs and layouts are not read yet."
        ));
    }
    let mut layers: Vec<Layer> =
        Category::ALL.iter().map(|&c| Layer { name: c.name().into(), color: c.color(), ..Layer::default() }).collect();
    layers.push(Layer { name: "2D lines".into(), color: LINE_COLOR, ..Layer::default() });
    layers.push(Layer { name: "Auxiliary bodies (openings, rooms)".into(), color: AUXILIARY_COLOR, hidden: true, ..Layer::default() });
    // Colours from the project folder become vertex colours; the category colour fills in (§10).
    let painted = painted.filter(|p| p.active);
    if painted.is_some() {
        layers.iter_mut().for_each(|layer| layer.colors = Some(Vec::new()));
    }
    let index_of = |c: Category| Category::ALL.iter().position(|&x| x == c).unwrap_or(0);
    let layer_of = |slot: Slot| match slot {
        Slot::Body(c) => index_of(c),
        Slot::Macro => index_of(Category::Macros),
        Slot::Auxiliary => Category::ALL.len() + 1,
    };
    let target = Target { layers: &mut layers, layer_of: &layer_of, id_of: &|offset| offset as u64, extra: &Extra::new() };
    emit(drawing, painted, target)?;
    let half = line_half_width(drawing.lines.iter());
    let segments = emit_lines(&mut layers[Category::ALL.len()], &drawing.lines, z + LINE_LIFT, half)?;
    let visible = drawing.bodies.iter().filter(|b| !b.auxiliary).count();
    let hidden = drawing.bodies.len() - visible;
    let linked = drawing.bodies.iter().filter(|b| b.element.is_some()).count();
    let mut project = ProjectData::default();
    project.info = vec![
        ("Allplan drawing file".into(), drawing.name.clone()),
        ("Allplan pages".into(), drawing.pages.to_string()),
        ("Allplan 3D bodies".into(), visible.to_string()),
        ("Allplan auxiliary bodies (hidden)".into(), hidden.to_string()),
        ("Allplan bodies linked to an element".into(), linked.to_string()),
        ("Allplan macro placements".into(), placement_summary(drawing)),
        ("Allplan 2D lines".into(), format!("{} at z {z} mm", lines_summary(std::iter::once(drawing), segments))),
        (
            "Allplan colours".into(),
            match painted {
                Some(_) => "from the project folder (surfaces and animation.cfg)".into(),
                None => "category colours (no project files found next to the drawing file)".into(),
            },
        ),
        (
            "Allplan skipped bodies".into(),
            format!(
                "clip volumes: {}, without faces: {}, unreadable: {}",
                drawing.skipped_clip, drawing.skipped_no_faces, drawing.skipped_unreadable
            ),
        ),
        ("Allplan import scope".into(), IMPORT_SCOPE.into()),
    ];
    project.info.extend(painted.iter().flat_map(|p| p.info.iter().cloned()));
    // Empty layers are left out.
    let layers = layers.into_iter().filter(|layer| !layer.indices.is_empty()).collect();
    Ok(Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project })
}

/// What the reader shows, for the project info.
const IMPORT_SCOPE: &str = "3D bodies with element name, type and quantities, 3D macros, colours from the project folder, \
     whole project folders, 2D lines and polylines (spec v0.6); no textures, texts, hatchings or arcs";

/// A node of the building structure (§11.2).
#[derive(Debug, Clone, PartialEq)]
struct ProjectNode {
    name: String,
    /// Local name of the node element: `Storey`, `Site`, `Construction`, `UserDefinedStructureChildNode` …
    kind: String,
    files: Vec<u32>,
    children: Vec<ProjectNode>,
    /// Of a storey: the level model (ObjectGuid) and the number of its bottom plane (§12.2).
    bottom: Option<(String, i64)>,
}

/// Attribute keys of a storey (§12.2): the level model, and the number of its bottom plane.
const LEVEL_MODEL_KEY: &str = "325ADB67-B049-4781-A41A-877EADA7D218";
const BOTTOM_PLANE_KEY: &str = "39C9F321-882F-11D3-BD97-00E0294907AD";

/// The level model and bottom plane number in the `Attributes` of a node (§12.2): an
/// `InternalAttribute` holds its key (in an attribute or a text) and a `String` or `Integer` with
/// a `Value`.
fn storey_plane(node: roxmltree::Node) -> Option<(String, i64)> {
    let named = |n: &roxmltree::Node, name: &str| n.is_element() && n.tag_name().name() == name;
    let (mut model, mut bottom) = (None, None);
    for attribute in node.children().filter(|n| named(n, "Attributes")).flat_map(|a| a.children().filter(|n| named(n, "InternalAttribute"))) {
        let has = |key: &str| {
            attribute.descendants().any(|n| n.attributes().any(|a| a.value().trim().eq_ignore_ascii_case(key)) || n.text().is_some_and(|t| t.trim().eq_ignore_ascii_case(key)))
        };
        let value = |kind: &str| {
            let n = attribute.descendants().find(|n| named(n, kind))?;
            n.attribute("Value").or(n.text()).map(|v| v.trim().to_string())
        };
        if has(LEVEL_MODEL_KEY) {
            model = value("String").or(model);
        }
        if has(BOTTOM_PLANE_KEY) {
            bottom = value("Integer").and_then(|v| v.parse().ok()).or(bottom);
        }
    }
    Some((model?, bottom?))
}

/// The plane heights of the level models of a project (§12.2): model ObjectGuid (lower case) →
/// plane number → height (mm).
type Levels = HashMap<String, HashMap<i64, f64>>;

/// Adds the planes of one `Allplan_BIM_LevMo_*.xml`: `BottomPlane` and `TopPlane` elements with an
/// `ObjectGuid` (its first part, hexadecimal, is the plane number) and a `HeightLevel`.
fn read_levels(text: &str, levels: &mut Levels) {
    if super::bounds::nesting(text, "Allplan").is_err() {
        return;
    }
    let Ok(document) = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')) else { return };
    let root = document.root_element();
    let Some(model) = root.attribute("ObjectGuid").filter(|_| root.tag_name().name() == "Levelmodel") else { return };
    let planes = levels.entry(model.trim().to_lowercase()).or_default();
    for plane in root.descendants().filter(|n| n.is_element() && matches!(n.tag_name().name(), "BottomPlane" | "TopPlane")) {
        let number = plane.attribute("ObjectGuid").and_then(|id| i64::from_str_radix(id.trim().split('-').next()?, 16).ok());
        let height = plane
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "HeightLevel")
            .and_then(|n| n.text()?.trim().parse::<f64>().ok())
            .filter(|h| h.is_finite());
        if let (Some(number), Some(height)) = (number, height) {
            planes.entry(number).or_insert(height);
        }
    }
}

/// Deepest node nesting read from a building structure.
const MAX_NODE_DEPTH: usize = 64;

/// The top-level nodes of `BIM/Allplan_BIM_BuildingStructure.xml` (§11.2), read by local name.
fn read_structure(text: &str) -> Option<Vec<ProjectNode>> {
    super::bounds::nesting(text, "Allplan").ok()?;
    let document = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).ok()?;
    Some(child_nodes(document.root_element(), 0))
}

/// The nodes under `parent`: `BuildingStructureNodes` → `BuildingStructureChildNode` or
/// `ConstructionNodes` → `ConstructionChildNode`, each holding one node element.
fn child_nodes(parent: roxmltree::Node, depth: usize) -> Vec<ProjectNode> {
    const NOT_NODES: [&str; 7] =
        ["Attributes", "InternalAttribute", "Integer", "String", "Files", "BuildingStructureNodes", "ConstructionNodes"];
    if depth > MAX_NODE_DEPTH {
        return Vec::new();
    }
    let named = |node: &roxmltree::Node, names: &[&str]| node.is_element() && names.contains(&node.tag_name().name());
    let mut nodes = Vec::new();
    for list in parent.children().filter(|n| named(n, &["BuildingStructureNodes", "ConstructionNodes"])) {
        for item in list.children().filter(|n| named(n, &["BuildingStructureChildNode", "ConstructionChildNode"])) {
            if let Some(node) = item.children().find(|n| n.is_element() && !NOT_NODES.contains(&n.tag_name().name())) {
                let files = node
                    .children()
                    .filter(|n| named(n, &["Files"]))
                    .flat_map(|list| list.children().filter(|n| named(n, &["File"])))
                    .filter_map(|file| file.attribute("ID")?.trim().parse().ok())
                    .collect();
                nodes.push(ProjectNode {
                    name: node.attribute("Name").unwrap_or("").trim().to_string(),
                    kind: node.tag_name().name().to_string(),
                    files,
                    children: child_nodes(node, depth + 1),
                    bottom: storey_plane(node),
                });
            }
        }
    }
    nodes
}

/// A group of drawing files, one layer (§11.2): a storey, site or construction, or the files
/// right under a top-level node.
#[derive(Debug, Clone, PartialEq)]
struct Group {
    /// Index of its top-level node.
    top: usize,
    /// `<top> / <group>`, or `<top>` for files right under the top-level node.
    label: String,
    name: String,
    /// Height of the 2D lines: the bottom plane of a storey, else 0 (mm, §12.2).
    z: f64,
}

/// The drawing files of a project folder in their groups (§11.2).
#[derive(Debug, Default)]
struct ProjectPlan {
    tops: Vec<String>,
    groups: Vec<Group>,
    /// Drawing file number, group, and file name in the project folder.
    files: Vec<(u32, usize, String)>,
    /// `File` references in the structure (duplicates included).
    references: usize,
    /// Read from a building structure (else: all `tb*.ndw` of the folder).
    structure: bool,
}

/// The groups and files of a building structure: each file in the group of its nearest storey,
/// site or construction node; a file referenced twice is loaded once (§11.2).
fn plan_structure(tops: &[ProjectNode], levels: &Levels) -> ProjectPlan {
    struct Walk<'a> {
        plan: ProjectPlan,
        seen: std::collections::HashSet<u32>,
        levels: &'a Levels,
    }
    fn walk(node: &ProjectNode, top: usize, group: (String, String, f64), depth: usize, w: &mut Walk) {
        // A storey's lines lie on its bottom plane; other groups at 0 (§12.2).
        let z = || {
            let (model, plane) = node.bottom.as_ref()?;
            w.levels.get(&model.to_lowercase())?.get(plane).copied()
        };
        let group = if depth > 0 && matches!(node.kind.as_str(), "Storey" | "Site" | "Construction") {
            let z = if node.kind == "Storey" { z().unwrap_or(0.0) } else { 0.0 };
            (format!("{} / {}", w.plan.tops[top], node.name), node.name.clone(), z)
        } else if depth == 0 && node.kind == "Storey" {
            (group.0, group.1, z().unwrap_or(0.0))
        } else {
            group
        };
        let plan = &mut w.plan;
        if !node.files.is_empty() {
            let index = match plan.groups.iter().position(|g| g.top == top && g.label == group.0) {
                Some(index) => index,
                None => {
                    plan.groups.push(Group { top, label: group.0.clone(), name: group.1.clone(), z: group.2 });
                    plan.groups.len() - 1
                }
            };
            for &number in &node.files {
                plan.references += 1;
                if w.seen.insert(number) {
                    plan.files.push((number, index, format!("tb{number:06}.ndw")));
                }
            }
        }
        for child in &node.children {
            walk(child, top, group.clone(), depth + 1, w);
        }
    }
    let plan = ProjectPlan { tops: tops.iter().map(|t| t.name.clone()).collect(), structure: true, ..ProjectPlan::default() };
    let mut w = Walk { plan, seen: std::collections::HashSet::new(), levels };
    for (index, top) in tops.iter().enumerate() {
        walk(top, index, (top.name.clone(), top.name.clone(), 0.0), 0, &mut w);
    }
    w.plan
}

/// Without a building structure: every `tb*.ndw` of the folder, by number, in one group named
/// after the folder (§11.2).
fn plan_folder(name: &str, entries: &[String]) -> ProjectPlan {
    let mut files: Vec<(u32, usize, String)> = entries
        .iter()
        .filter_map(|entry| {
            let digits = entry.strip_prefix("tb")?.strip_suffix(".ndw")?;
            let number = (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok())??;
            Some((number, 0, entry.clone()))
        })
        .collect();
    files.sort();
    files.dedup_by_key(|f| f.0);
    let groups = if files.is_empty() { Vec::new() } else { vec![Group { top: 0, label: name.into(), name: name.into(), z: 0.0 }] };
    ProjectPlan { tops: vec![name.into()], groups, files, references: 0, structure: false }
}

/// A drawing file of a project.
struct ProjectDrawing {
    number: u32,
    group: usize,
    drawing: Drawing,
    painted: Painted,
}

/// A project folder read (§11).
struct Project {
    name: String,
    plan: ProjectPlan,
    /// Referenced drawing files that are not in the folder.
    missing: Vec<u32>,
    /// Drawing files that could not be read, with the reason.
    unreadable: Vec<(u32, String)>,
    drawings: Vec<ProjectDrawing>,
    files_line: String,
}

impl Folder {
    /// The path of `path` below the folder, found case-insensitively per component.
    fn find(&mut self, path: &[&str]) -> Option<std::path::PathBuf> {
        let mut at = self.root.clone();
        for part in path {
            at = self.listing(&at).get(&part.to_lowercase())?.clone();
        }
        Some(at)
    }

    /// The entries of a directory by lower-case name, listed once.
    fn listing(&mut self, dir: &std::path::Path) -> &HashMap<String, std::path::PathBuf> {
        self.listings.entry(dir.to_path_buf()).or_insert_with(|| {
            std::fs::read_dir(dir)
                .map(|entries| {
                    entries.flatten().map(|entry| (entry.file_name().to_string_lossy().to_lowercase(), entry.path())).collect()
                })
                .unwrap_or_default()
        })
    }
}

/// Reads drawing files, in parallel where threads are available.
fn read_drawings(paths: &[std::path::PathBuf]) -> Vec<Result<Drawing, String>> {
    let one = |path: &std::path::PathBuf| std::fs::read(path).map_err(|e| e.to_string()).and_then(|data| parse(&data));
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(paths.len());
        if threads > 1 {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let results: Vec<std::sync::Mutex<Option<Result<Drawing, String>>>> = paths.iter().map(|_| std::sync::Mutex::new(None)).collect();
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(path) = paths.get(i) else { break };
                        let result = one(path);
                        if let Ok(mut slot) = results[i].lock() {
                            *slot = Some(result);
                        }
                    });
                }
            });
            return results
                .into_iter()
                .map(|slot| slot.into_inner().ok().flatten().unwrap_or_else(|| Err("not read".into())))
                .collect();
        }
    }
    paths.iter().map(one).collect()
}

/// The plan of the building structure of a project folder, with the storey heights from its
/// level models (§11.2, §12.2); `None` without a (readable) structure.
fn structure_plan(folder: &mut Folder) -> Option<ProjectPlan> {
    let text = String::from_utf8(folder.read(&["BIM", "Allplan_BIM_BuildingStructure.xml"])?).ok()?;
    let tops = read_structure(&text)?;
    let mut levels = Levels::new();
    if let Some(bim) = folder.find(&["BIM"]) {
        let mut models: Vec<String> =
            folder.listing(&bim).keys().filter(|n| n.starts_with("allplan_bim_levmo_") && n.ends_with(".xml")).cloned().collect();
        models.sort();
        for model in models {
            if let Some(text) = folder.read(&["BIM", &model]).and_then(|b| String::from_utf8(b).ok()) {
                read_levels(&text, &mut levels);
            }
        }
    }
    Some(plan_structure(&tops, &levels))
}

/// The storey height of a drawing file `tbNNNNNN.ndw` opened on its own from its project folder
/// (§12.2): the height its group has in the building structure.
fn file_height(path: &std::path::Path) -> Option<f64> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let digits = name.strip_prefix("tb")?.strip_suffix(".ndw")?;
    let number: u32 = digits.bytes().all(|b| b.is_ascii_digit()).then(|| digits.parse().ok())??;
    let plan = structure_plan(&mut Folder::new(path.parent()?))?;
    let &(_, group, _) = plan.files.iter().find(|f| f.0 == number)?;
    Some(plan.groups[group].z)
}

/// Reads a project folder (§11): its building structure (or all `tb*.ndw`), every drawing file
/// once, and the colours from the same folder, read once.
fn read_project(dir: &std::path::Path) -> Result<Project, String> {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dir.display().to_string());
    let mut folder = Folder::new(dir);
    let plan = match structure_plan(&mut folder) {
        Some(plan) => plan,
        None => {
            let root = folder.root.clone();
            let entries: Vec<String> = folder.listing(&root).keys().cloned().collect();
            plan_folder(&name, &entries)
        }
    };
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for (number, group, file) in &plan.files {
        match folder.find(&[file]) {
            Some(path) => found.push((*number, *group, path)),
            None => missing.push(*number),
        }
    }
    if found.is_empty() {
        return Err(format!("Allplan: the project folder \"{name}\" has no drawing files (tb*.ndw)"));
    }
    let paths: Vec<std::path::PathBuf> = found.iter().map(|(_, _, path)| path.clone()).collect();
    let read = read_drawings(&paths);
    let mut painter = Painter::new(&mut folder);
    let mut drawings = Vec::new();
    let mut unreadable = Vec::new();
    for ((number, group, _), result) in found.into_iter().zip(read) {
        match result {
            Ok(drawing) => {
                let painted = painter.paint(&drawing);
                drawings.push(ProjectDrawing { number, group, drawing, painted });
            }
            Err(error) => unreadable.push((number, error)),
        }
    }
    let files_line = painter.files_line();
    Ok(Project { name, plan, missing, unreadable, drawings, files_line })
}

/// What a drawing file holds, counted for a project.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counts {
    files: usize,
    visible: usize,
    auxiliary: usize,
    placements: usize,
    /// 2D lines and polylines drawn.
    lines: usize,
}

impl Counts {
    fn of(drawing: &Drawing) -> Self {
        let visible = drawing.bodies.iter().filter(|b| !b.auxiliary).count();
        let placements = drawing.placements.iter().filter(|p| matches!(p.placed, Placed::Resolved(_))).count();
        Self { files: 1, visible, auxiliary: drawing.bodies.len() - visible, placements, lines: drawing.lines.len() }
    }

    fn add(&mut self, other: Counts) {
        self.files += other.files;
        self.visible += other.visible;
        self.auxiliary += other.auxiliary;
        self.placements += other.placements;
        self.lines += other.lines;
    }
}

impl Project {
    /// Counts per group.
    fn group_counts(&self) -> Vec<Counts> {
        let mut counts = vec![Counts::default(); self.plan.groups.len()];
        for d in &self.drawings {
            counts[d.group].add(Counts::of(&d.drawing));
        }
        counts
    }

    /// Counts per top-level node.
    fn top_counts(&self) -> Vec<Counts> {
        let mut counts = vec![Counts::default(); self.plan.tops.len()];
        for d in &self.drawings {
            counts[self.plan.groups[d.group].top].add(Counts::of(&d.drawing));
        }
        counts
    }

    /// The first top-level node (in document order) with visible bodies or placements: the only
    /// one that starts visible (§11.3).
    fn shown_top(&self) -> usize {
        self.top_counts().iter().position(|c| c.visible + c.placements > 0).unwrap_or(0)
    }
}

/// The layers of a project (§11.3): one per group with the visible bodies and macros of its
/// drawing files, one hidden auxiliary layer per top-level node; only the first top-level node
/// with visible bodies starts visible.
fn build_project(project: &Project) -> Result<Loaded, String> {
    let groups = &project.plan.groups;
    let tops = &project.plan.tops;
    let shown = project.shown_top();
    // Layers: the groups, then their 2D lines, then the auxiliary bodies per top-level node.
    let mut layers: Vec<Layer> = groups
        .iter()
        .map(|g| Layer { name: g.label.clone(), color: DEFAULT_COLOR, colors: Some(Vec::new()), hidden: g.top != shown, ..Layer::default() })
        .chain(groups.iter().map(|g| Layer {
            name: format!("{} / 2D lines", g.label),
            color: LINE_COLOR,
            colors: Some(Vec::new()),
            hidden: g.top != shown,
            ..Layer::default()
        }))
        .chain(tops.iter().map(|t| Layer {
            name: format!("{t} / Auxiliary bodies"),
            color: AUXILIARY_COLOR,
            colors: Some(Vec::new()),
            hidden: true,
            ..Layer::default()
        }))
        .collect();
    let half = line_half_width(project.drawings.iter().flat_map(|d| &d.drawing.lines));
    let mut segments = 0;
    for d in &project.drawings {
        let group = &groups[d.group];
        let (body_layer, auxiliary_layer) = (d.group, 2 * groups.len() + group.top);
        let layer_of = |slot: Slot| if slot == Slot::Auxiliary { auxiliary_layer } else { body_layer };
        // Ids unique over the project: file number and record offset (§11.3).
        let number = u64::from(d.number);
        let id_of = |offset: usize| number << 32 | (offset as u64 & 0xFFFF_FFFF);
        let mut extra = Extra::new();
        let file = if d.drawing.name.is_empty() { format!("{:06}", d.number) } else { format!("{:06} {}", d.number, d.drawing.name) };
        extra.insert("Drawing file".into(), file.into());
        extra.insert("Storey".into(), group.name.clone().into());
        let target = Target { layers: &mut layers, layer_of: &layer_of, id_of: &id_of, extra: &extra };
        emit(&d.drawing, Some(&d.painted), target)?;
        segments += emit_lines(&mut layers[groups.len() + d.group], &d.drawing.lines, group.z + LINE_LIFT, half)?;
    }
    if layers.iter().all(|l| l.indices.is_empty()) {
        return Err(format!("Allplan: the project \"{}\" has no 3D bodies or 2D lines in its drawing files", project.name));
    }
    let total = project.top_counts().into_iter().fold(Counts::default(), |mut a, c| {
        a.add(c);
        a
    });
    let (mut visible, mut macro_bodies) = (Tally::default(), Tally::default());
    for d in &project.drawings {
        visible.merge(d.painted.visible);
        macro_bodies.merge(d.painted.macro_bodies);
    }
    let structure = if project.plan.structure {
        format!(
            "{} top-level nodes, {} references to drawing files, {} missing, {} unreadable",
            tops.len(),
            project.plan.references,
            project.missing.len(),
            project.unreadable.len()
        )
    } else {
        format!("no building structure: all {} tb*.ndw files of the folder", project.plan.files.len())
    };
    let mut info = vec![
        ("Allplan project".into(), project.name.clone()),
        ("Allplan building structure".into(), structure),
        ("Allplan shown node".into(), format!("{} (the other top-level nodes start hidden)", tops.get(shown).cloned().unwrap_or_default())),
        ("Allplan drawing files".into(), total.files.to_string()),
        ("Allplan 3D bodies".into(), total.visible.to_string()),
        ("Allplan auxiliary bodies (hidden)".into(), total.auxiliary.to_string()),
        ("Allplan macro placements shown".into(), total.placements.to_string()),
        ("Allplan 2D lines".into(), lines_summary(project.drawings.iter().map(|d| &d.drawing), segments)),
        ("Allplan colours (visible bodies)".into(), visible.text()),
        ("Allplan colours (macro bodies)".into(), macro_bodies.text()),
        ("Allplan project files".into(), project.files_line.clone()),
        ("Allplan import scope".into(), IMPORT_SCOPE.into()),
    ];
    if !project.missing.is_empty() {
        let list: Vec<String> = project.missing.iter().take(20).map(|n| format!("tb{n:06}.ndw")).collect();
        info.push(("Allplan missing drawing files".into(), list.join(", ")));
    }
    if !project.unreadable.is_empty() {
        let list: Vec<String> = project.unreadable.iter().take(20).map(|(n, e)| format!("tb{n:06}.ndw: {e}")).collect();
        info.push(("Allplan unreadable drawing files".into(), list.join("; ")));
    }
    for (group, counts) in groups.iter().zip(project.group_counts()) {
        info.push((
            format!("Allplan group {}", group.label),
            format!(
                "{} drawing files, {} bodies, {} auxiliary, {} macro placements, {} 2D lines at z {} mm",
                counts.files, counts.visible, counts.auxiliary, counts.placements, counts.lines, group.z
            ),
        ));
    }
    let mut data = ProjectData::default();
    data.info = info;
    let layers = layers.into_iter().filter(|layer| !layer.indices.is_empty()).collect();
    Ok(Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project: data })
}

#[cfg(test)]
pub(super) mod tests;
