//! DWG/DXF polygon geometry through Hakan's MPL-2.0 acadrust reader (the codec of the shared
//! OpenCAD drawing model, which the drawing export writes with too).
//!
//! This importer renders the solids, the polygon geometry and the lines, arcs, polylines and
//! splines of model space, not a complete CAD drawing. Texts, hatches and external references are
//! counted as omitted.
//!
//! The objects of AutoCAD Architecture (walls, doors, windows, slabs, roof slabs, curtain walls,
//! members) are custom objects the codec hands over undecoded; the autocad-dll library reads
//! them (see its README for what it reads and what not).

mod solids;

use super::{Loaded, Loader, Phase, Progress, Source, DEFAULT_COLOR};
use crate::model::{Layer, ProjectData};
use opencaddocument::acadrust;
use acadrust::entities::{AcisData, EntityCommon, ExtendedEntity, ExtendedEntityData, Wire};
use acadrust::objects::ObjectType;
use acadrust::types::Transparency;
use acadrust::{CadDocument, Color, DwgReader, DxfReader, EntityType, Handle, Vector3};
use glam::{DMat4, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::rc::Rc;

const MAX_ENTITIES: usize = 2_000_000;
const MAX_TRIANGLES: usize = 2_000_000;
const MAX_DEPTH: usize = 32;

pub struct CadLoader;

impl Loader for CadLoader {
    fn name(&self) -> &'static str { "DWG/DXF" }
    fn extensions(&self) -> &'static [&'static str] { &["dwg", "dxf"] }
    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }
    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let document = read(source.read()?.into_owned())?;
        progress.set(Phase::Convert);
        convert(&document)
    }
}

/// The versions of a DWG file by the name it begins with. A newer program keeps writing the
/// newest of these.
const VERSIONS: [(&str, &str); 9] = [
    ("AC1009", "R11/R12"), ("AC1012", "R13"), ("AC1014", "R14"), ("AC1015", "2000"), ("AC1018", "2004"),
    ("AC1021", "2007"), ("AC1024", "2010"), ("AC1027", "2013"), ("AC1032", "2018"),
];

/// What the bytes of a drawing are, whatever its file is called: a DWG and a DXF are often given
/// each other's extension.
enum Form { Dwg, Dxf }

fn form(data: &[u8]) -> Result<Form, String> {
    let text = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data).trim_ascii_start();
    let version = |head: &[u8]| head.len() >= 6 && (head.starts_with(b"AC") || head.starts_with(b"AD")) && head[2..6].iter().all(u8::is_ascii_digit);
    let other = [
        (&b"PK\x03\x04"[..], "a ZIP archive: unpack it and open the drawing inside"),
        (b"%PDF", "a PDF"), (b"\xd0\xcf\x11\xe0", "another kind of document"), (b"<", "a web page or an XML file, perhaps a download that went wrong"),
    ];
    if data.is_empty() {
        Err("DWG/DXF: the file is empty; when it comes from a cloud folder it may not be on this computer yet".into())
    } else if version(data) || data.starts_with(b"AC") || data.starts_with(b"MC0.0") {
        Ok(Form::Dwg)
    } else if data.iter().take(4096).all(|byte| *byte == 0) {
        Err("DWG/DXF: the file holds nothing but zeros, so its contents were lost when it was saved or copied; open the backup (.bak) of the drawing instead".into())
    } else if let Some((_, what)) = other.iter().find(|(head, _)| text.starts_with(head)) {
        Err(format!("DWG/DXF: this is not a drawing but {what}"))
    } else {
        Ok(Form::Dxf)
    }
}

fn read(data: Vec<u8>) -> Result<CadDocument, String> {
    if let Form::Dwg = form(&data)? {
        // a drawing with a record the reader stumbles over is read again without that record
        return DwgReader::from_stream(Cursor::new(&data[..])).read()
            .or_else(|_| DwgReader::from_stream_with_options(Cursor::new(&data[..]), acadrust::DwgReadOptions::failsafe()).read())
            .map_err(|error| refused(&data, &error.to_string()));
    }
    // (the reader keeps what it reads from)
    let data: std::sync::Arc<[u8]> = data.into();
    DxfReader::from_reader(Cursor::new(data.clone())).and_then(DxfReader::read).or_else(|_| {
        let tolerant = acadrust::DxfReaderConfiguration { failsafe: true, ..Default::default() };
        DxfReader::from_reader(Cursor::new(data)).and_then(|reader| reader.with_configuration(tolerant).read())
    }).map_err(|error| format!("DXF: the drawing cannot be read ({error}). Open it in the program it was made with and save it again as DXF or DWG"))
}

/// Why a DWG does not open, with its version in words and what helps.
fn refused(data: &[u8], error: &str) -> String {
    let version = String::from_utf8_lossy(&data[..data.len().min(6)]).into_owned();
    let help = "open it in the program it was made with and save it as a DWG of version 2018 or 2013, or as DXF";
    match VERSIONS.iter().find(|(name, _)| *name == version) {
        Some((_, year)) => format!("DWG: this drawing of version {year} cannot be read ({error}). It may be damaged: {help}"),
        None if version.as_str() > "AC1032" && version.starts_with("AC1") => format!("DWG: this drawing is of a version ({version}) newer than 2018, which is not read yet: {help}"),
        None => format!("DWG: this drawing is of a version ({version}) that is not read; read are R11 to 2018 and newer programs that save as 2018: {help}"),
    }
}

struct Builder<'a> {
    document: &'a CadDocument,
    layers: BTreeMap<String, Layer>,
    origin: Option<DVec3>,
    scale: f64,
    next_id: u64,
    visited: usize,
    triangles: usize,
    omitted: BTreeMap<String, usize>,
    /// The solids by their handle: one in a block is made once, however often it is inserted.
    solids: BTreeMap<Handle, Rc<solids::Solid>>,
}

/// A triangle in metres, with a normal for each corner when its face is round.
struct Facet {
    corners: [DVec3; 3],
    normals: Option<[DVec3; 3]>,
    color: [u8; 4],
}

struct Placement {
    transform: DMat4,
    layer: Option<String>,
    color: [u8; 4],
    hidden: bool,
}

fn convert(document: &CadDocument) -> Result<Loaded, String> {
    let mut builder = Builder {
        document, layers: BTreeMap::new(), origin: None,
        scale: metres_per_unit(document.header.insertion_units), next_id: 1,
        visited: 0, triangles: 0, omitted: BTreeMap::new(), solids: BTreeMap::new(),
    };
    for entity in document.model_space_entities() {
        builder.entity_or_omit(entity, &mut BTreeSet::new(), 0, &Placement {
            transform: DMat4::IDENTITY, layer: None, color: [184, 184, 189, 255], hidden: false,
        })?;
    }
    builder.layers.retain(|_, layer| !layer.indices.is_empty() || !layer.lines.is_empty());
    let omitted = builder.omitted.iter().map(|(name, count)| format!("{name}: {count}")).collect::<Vec<_>>().join(", ");
    if builder.layers.is_empty() {
        // what stands on the sheets, the frame of a view aside
        let on_sheets = document.block_records.iter().filter(|block| block.name.to_ascii_uppercase().starts_with("*PAPER_SPACE"))
            .flat_map(|block| &block.entity_handles)
            .filter(|handle| document.get_entity(**handle).is_some_and(|entity| !matches!(entity, EntityType::Viewport(_))))
            .count();
        let sheets = if on_sheets > 0 { format!(" What the drawing has on its sheets (paper space, {on_sheets} in number) is not shown: move it to model space.") } else { String::new() };
        return Err(format!("DWG/DXF: nothing to show in model space. Shown are solids, faces and meshes, lines, arcs, circles, polylines and splines, and AutoCAD Architecture objects; texts, hatches and external references are not.{sheets} Omitted: {}", if omitted.is_empty() { "none" } else { &omitted }));
    }
    // a drawing without units that is larger than a kilometre would be in metres is in millimetres,
    // as an underlay is taken
    if document.header.insertion_units == 0 && builder.triangles == 0 && builder.extent() > 1000.0 {
        builder.scale = 0.001;
        for value in builder.layers.values_mut().flat_map(|layer| &mut layer.positions) {
            *value *= 0.001;
        }
        builder.origin = builder.origin.map(|origin| origin * 0.001);
    }
    let origin = builder.origin.unwrap_or(DVec3::ZERO);
    let mut project = ProjectData::default();
    project.info = vec![
        ("CAD import scope".into(), "Model-space solids, faces, meshes, lines, arcs, polylines, splines, blocks and AutoCAD Architecture objects; no texts, hatches or external references".into()),
        ("CAD insertion units".into(), document.header.insertion_units.to_string()),
        ("CAD metres per file unit".into(), builder.scale.to_string()),
        ("CAD world origin (metres)".into(), format!("{}, {}, {}", origin.x, origin.y, origin.z)),
        ("CAD omitted entities".into(), if omitted.is_empty() { "0".into() } else { omitted }),
    ];
    Ok(Loaded { structural: Vec::new(), origin: None, layers: builder.layers.into_values().collect(), views: Vec::new(), project })
}

impl Builder<'_> {
    fn omit(&mut self, kind: &str) { *self.omitted.entry(kind.to_string()).or_default() += 1; }

    /// How far the vertices of the layers reach along x or y.
    fn extent(&self) -> f32 {
        let (mut low, mut high) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        for p in self.layers.values().flat_map(|layer| layer.positions.chunks_exact(3)) {
            for k in 0..2 { low[k] = low[k].min(p[k]); high[k] = high[k].max(p[k]); }
        }
        (high[0] - low[0]).max(high[1] - low[1])
    }

    /// As [`Builder::entity`], an entity whose own record is wrong left out and counted, so that
    /// one of them does not keep the whole drawing from opening. Its limits still end the reading.
    fn entity_or_omit(&mut self, entity: &EntityType, stack: &mut BTreeSet<String>, depth: usize, parent: &Placement) -> Result<(), String> {
        match self.entity(entity, stack, depth, parent) {
            Err(why) if why.contains("mesh") || why.contains("polyface index") || why.contains("vertex") && !why.contains("limit") => {
                self.omit(&format!("faulty {}", entity.as_entity().entity_type()));
                Ok(())
            }
            other => other,
        }
    }

    /// The lines of an entity in its layer, an element of their own.
    fn lines(&mut self, lines: Vec<[DVec3; 2]>, entity: &EntityType, common: &EntityCommon, layer_name: &str, hidden: bool, color: [u8; 4]) -> Result<(), String> {
        let lines: Vec<[DVec3; 2]> = lines.into_iter().map(|l| l.map(|p| p * self.scale)).filter(|[a, b]| a.is_finite() && b.is_finite() && a != b).collect();
        let Some(first) = lines.first() else { self.omit("empty line"); return Ok(()) };
        let origin = *self.origin.get_or_insert(first[0]);
        let id = self.next_id;
        self.next_id += 1;
        let name = if hidden { format!("{layer_name} [hidden]") } else { layer_name.to_owned() };
        let layer = self.layers.entry(name.clone()).or_insert_with(|| Layer {
            name, color: DEFAULT_COLOR, colors: Some(Vec::new()), hidden, ..Layer::default()
        });
        let from = u32::try_from(layer.lines.len()).map_err(|_| "DWG/DXF: layer line limit exceeded")?;
        // a corner two lines share is one vertex
        let mut last: Option<(DVec3, u32)> = None;
        for [a, b] in lines {
            for p in [a, b] {
                let index = match last { Some((at, index)) if at == p => index, _ => {
                    let index = u32::try_from(layer.vertex_count()).map_err(|_| "DWG/DXF: layer vertex limit exceeded")?;
                    layer.positions.extend((p - origin).as_vec3().to_array());
                    layer.normals.extend([0.0; 3]);
                    layer.colors.as_mut().unwrap().push(color);
                    index
                }};
                layer.lines.push(index);
                last = Some((p, index));
            }
        }
        let count = u32::try_from(layer.lines.len()).map_err(|_| "DWG/DXF: layer line limit exceeded")? - from;
        layer.line_elements.push((id, from, count));
        layer.props.push((id, serde_json::json!({
            "CAD handle": common.handle.to_string(), "CAD entity": entity.as_entity().entity_type(),
            "Layer": layer_name, "Import": "Lines"
        }).to_string()));
        Ok(())
    }

    fn entity(&mut self, entity: &EntityType, stack: &mut BTreeSet<String>, depth: usize, parent: &Placement) -> Result<(), String> {
        self.visited += 1;
        if self.visited > MAX_ENTITIES { return Err("DWG/DXF: expanded entity limit exceeded".into()); }
        let common = entity.as_entity().common();
        if common.invisible { self.omit("invisible entity"); return Ok(()); }
        let layer_name = if common.layer == "0" { parent.layer.as_deref().unwrap_or("0") } else { &common.layer };
        let layer_record = self.document.layers.get(layer_name);
        let hidden = parent.hidden || layer_record.is_some_and(|layer| layer.flags.off || layer.flags.frozen);
        let mut color = if common.color == Color::ByBlock { parent.color }
            else { resolve_color(common.color, layer_record.map(|layer| layer.color)) };
        color[3] = match common.transparency {
            Transparency::ByBlock => parent.color[3],
            own => 255 - own.explicit_alpha().or_else(|| layer_record?.transparency.explicit_alpha()).unwrap_or(0),
        };
        if let EntityType::Insert(insert) = entity {
            let key = insert.block_name.to_uppercase();
            if depth >= MAX_DEPTH || !stack.insert(key.clone()) {
                self.omit("INSERT of a block within itself or too deep");
                return Ok(());
            }
            // Traverse definitions without EXPLODE: explodability is an editing flag,
            // and decomposing a transformed child INSERT loses shear. Compose full f64
            // affine transforms, and transform only leaf vertices.
            let document = self.document;
            let Some(block) = document.block_records.get(&insert.block_name) else {
                self.omit("INSERT with missing block definition");
                stack.remove(&key);
                return Ok(());
            };
            if block.flags.is_xref || block.flags.is_xref_overlay || block.flags.is_external || !block.xref_path.is_empty() {
                self.omit("external reference");
                stack.remove(&key);
                return Ok(());
            }
            let base = document.get_entity(block.block_entity_handle).and_then(|entity| match entity {
                EntityType::Block(value) => Some(value.base_point), _ => None,
            }).unwrap_or(block.base_point);
            if block.entity_handles.is_empty() { self.omit("empty INSERT block"); }
            // an array places the block in rows and columns along the turned axes of the insert
            let (sin, cos) = insert.rotation.sin_cos();
            let cells = (0..insert.row_count.max(1)).flat_map(|row| (0..insert.column_count.max(1)).map(move |column| (row, column)));
            for (row, column) in cells.take(if block.entity_handles.is_empty() { 0 } else { usize::MAX }) {
                self.visited += 1;
                if self.visited > MAX_ENTITIES { return Err("DWG/DXF: expanded entity limit exceeded".into()); }
                let (along, up) = (f64::from(column) * insert.column_spacing, f64::from(row) * insert.row_spacing);
                let mut placed = acadrust::entities::Insert::new("", insert.insert_point);
                placed.set_scale_unchecked(insert.x_scale(), insert.y_scale(), insert.z_scale());
                (placed.rotation, placed.normal) = (insert.rotation, insert.normal);
                placed.insert_point.x += along * cos - up * sin;
                placed.insert_point.y += along * sin + up * cos;
                let local = DMat4::from_cols_array_2d(&placed.get_transform().matrix.m).transpose()
                    * DMat4::from_translation(-DVec3::new(base.x, base.y, base.z));
                let placement = Placement {
                    transform: parent.transform * local, layer: Some(layer_name.to_owned()), color, hidden,
                };
                for handle in &block.entity_handles {
                    if let Some(child) = document.get_entity(*handle) {
                        self.entity_or_omit(child, stack, depth + 1, &placement)?;
                    } else { self.omit("missing block entity"); }
                }
            }
            stack.remove(&key);
            return Ok(());
        }
        let body: Option<(&AcisData, &[Wire])> = match entity {
            EntityType::Solid3D(solid) => Some((&solid.acis_data, &solid.wires[..])),
            EntityType::Region(region) => Some((&region.acis_data, &region.wires[..])),
            EntityType::Body(body) => Some((&body.acis_data, &body.wires[..])),
            EntityType::Surface(surface) => Some((&surface.acis_data, &surface.wires[..])),
            _ => None,
        };
        if let Some((data, wires)) = body {
            return self.solid(data, wires, entity, common, layer_name, hidden, color, &parent.transform);
        }
        if let EntityType::Extended(extended) = entity {
            if let Some(object) = aec_object(extended) {
                let layer_color = layer_record.map(|layer| layer.color);
                return self.aec(&object, extended, common, layer_name, hidden, color, layer_color, parent);
            }
        }
        if let Some(lines) = crate::underlay::curves(entity, &parent.transform) {
            return self.lines(lines, entity, common, layer_name, hidden, color);
        }
        let mut faces = Vec::<(Vec<Vector3>, [u8; 4])>::new();
        match entity {
            EntityType::Face3D(face) => {
                let mut points = vec![face.first_corner, face.second_corner, face.third_corner];
                if face.fourth_corner != face.third_corner && face.fourth_corner != face.first_corner {
                    points.push(face.fourth_corner);
                }
                faces.push((points, color));
            }
            // a filled triangle or quadrangle in its own plane, its corners in the order of a
            // bow tie, that may have a thickness
            EntityType::Solid(solid) => {
                let plane = crate::underlay::ocs(&DMat4::IDENTITY, solid.normal);
                let ring = [solid.first_corner, solid.second_corner, solid.fourth_corner, solid.third_corner];
                let at = |k: usize, up: f64| {
                    let p = plane.transform_point3(DVec3::new(ring[k].x, ring[k].y, ring[k].z + up));
                    Vector3::new(p.x, p.y, p.z)
                };
                faces.push(((0..4).map(|k| at(k, solid.thickness)).collect(), color));
                if solid.thickness != 0.0 {
                    faces.push(((0..4).rev().map(|k| at(k, 0.0)).collect(), color));
                    faces.extend((0..4).map(|k| (vec![at(k, 0.0), at((k + 1) % 4, 0.0), at((k + 1) % 4, solid.thickness), at(k, solid.thickness)], color)));
                }
            }
            EntityType::Mesh(mesh) => {
                for face in &mesh.faces {
                    let points = face.vertices.iter().map(|&index| mesh.vertices.get(index).copied().ok_or("DWG/DXF: mesh index out of range"))
                        .collect::<Result<Vec<_>, _>>()?;
                    faces.push((points, color));
                }
                if mesh.subdivision_level > 0 { self.omit("MESH subdivision (base cage displayed)"); }
            }
            EntityType::PolyfaceMesh(mesh) => {
                for face in &mesh.faces {
                    let mut points = Vec::new();
                    for index in [face.index1, face.index2, face.index3, face.index4] {
                        if index == 0 { continue; }
                        let index = usize::from(index.unsigned_abs()) - 1;
                        points.push(mesh.vertices.get(index).ok_or("DWG/DXF: polyface index out of range")?.location);
                    }
                    let face_color = match face.color {
                        None => color,
                        Some(Color::ByBlock) => with_alpha(parent.color, color[3]),
                        Some(value) => with_alpha(resolve_color(value, layer_record.map(|layer| layer.color)), color[3]),
                    };
                    faces.push((points, face_color));
                }
            }
            EntityType::PolygonMesh(mesh) => {
                let m = usize::try_from(mesh.m_vertex_count).map_err(|_| "DWG/DXF: invalid polygon mesh dimensions")?;
                let n = usize::try_from(mesh.n_vertex_count).map_err(|_| "DWG/DXF: invalid polygon mesh dimensions")?;
                if m.checked_mul(n) != Some(mesh.vertices.len()) { return Err("DWG/DXF: incomplete polygon mesh grid".into()); }
                if m >= 2 && n >= 2 {
                    let rows = if mesh.is_closed_m() { m } else { m - 1 };
                    let columns = if mesh.is_closed_n() { n } else { n - 1 };
                    for row in 0..rows { for column in 0..columns {
                        let at = |r: usize, c: usize| mesh.vertices[(r % m) * n + c % n].location;
                        faces.push((vec![at(row, column), at(row + 1, column), at(row + 1, column + 1), at(row, column + 1)], color));
                    }}
                }
            }
            _ => { self.omit(entity.as_entity().entity_type()); return Ok(()); }
        }
        let mut facets = Vec::new();
        for (face, color) in faces {
            let points = face.into_iter().map(|p| parent.transform.transform_point3(DVec3::new(p.x, p.y, p.z)) * self.scale).collect::<Vec<_>>();
            if points.iter().any(|p| !p.is_finite()) { return Err("DWG/DXF: non-finite vertex".into()); }
            facets.extend(triangulate(&points)?.into_iter().map(|corners| Facet { corners, normals: None, color }));
        }
        self.facets(facets, entity, common, layer_name, hidden, &parent.transform, "Polygon geometry")
    }

    /// The faces of a solid, a region or a surface as an element; the edges the drawing keeps for
    /// showing it when none of its faces can be made.
    #[allow(clippy::too_many_arguments)]
    fn solid(&mut self, data: &AcisData, wires: &[Wire], entity: &EntityType, common: &EntityCommon, layer_name: &str, hidden: bool, color: [u8; 4], transform: &DMat4) -> Result<(), String> {
        let made = match self.solids.get(&common.handle) {
            Some(made) if !common.handle.is_null() => made.clone(),
            _ => {
                let made = Rc::new(data.parse().map(|document| solids::solid(&document)).unwrap_or_default());
                self.solids.insert(common.handle, made.clone());
                made
            }
        };
        if made.triangles.is_empty() {
            let lines: Vec<[DVec3; 2]> = wires.iter().filter(|wire| !wire.has_transform)
                .flat_map(|wire| wire.points.windows(2))
                .map(|pair| [0, 1].map(|k| transform.transform_point3(DVec3::new(pair[k].x, pair[k].y, pair[k].z))))
                .collect();
            if !lines.is_empty() {
                self.omit(&format!("faces of a {} (its edges displayed)", entity.as_entity().entity_type()));
                return self.lines(lines, entity, common, layer_name, hidden, color);
            }
            self.omit(entity.as_entity().entity_type());
            return Ok(());
        }
        if made.missing > 0 {
            *self.omitted.entry("faces of solids".into()).or_default() += made.missing;
        }
        if self.triangles + made.triangles.len() > MAX_TRIANGLES { return Err("DWG/DXF: triangle limit exceeded".into()); }
        let points: Vec<DVec3> = made.points.iter().map(|p| transform.transform_point3(*p) * self.scale).collect();
        if points.iter().any(|p| !p.is_finite()) { return Err("DWG/DXF: non-finite vertex".into()); }
        // (a normal stays square to its face when the block is stretched)
        let turn = glam::DMat3::from_mat4(*transform).inverse().transpose();
        let normals: Vec<DVec3> = made.normals.iter().map(|n| (turn * *n).normalize_or_zero()).collect();
        let facets = made.triangles.iter().map(|t| {
            let normals = t.map(|k| normals[k as usize]);
            let sound = normals.iter().all(|n| n.is_finite() && *n != DVec3::ZERO);
            Facet { corners: t.map(|k| points[k as usize]), normals: sound.then_some(normals), color }
        }).collect();
        self.facets(facets, entity, common, layer_name, hidden, transform, "Solid")
    }

    /// Triangles in its layer, an element of their own. Those of a mirrored block are turned, so
    /// that they keep looking out.
    #[allow(clippy::too_many_arguments)]
    fn facets(&mut self, facets: Vec<Facet>, entity: &EntityType, common: &EntityCommon, layer_name: &str, hidden: bool, transform: &DMat4, import: &str) -> Result<(), String> {
        let mirrored = transform.determinant() < 0.0;
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut colors = Vec::new();
        for Facet { mut corners, normals: mut rounded, color } in facets {
            if mirrored {
                corners.swap(1, 2);
                rounded = rounded.map(|[a, b, c]| [a, c, b]);
            }
            let [a, b, c] = corners;
            let normal = (b - a).cross(c - a);
            if normal.length_squared() <= 1e-24 { continue; }
            self.triangles += 1;
            if self.triangles > MAX_TRIANGLES { return Err("DWG/DXF: triangle limit exceeded".into()); }
            let origin = *self.origin.get_or_insert(a);
            for (p, normal) in corners.into_iter().zip(rounded.unwrap_or([normal.normalize(); 3])) {
                let local = (p - origin).as_vec3();
                if !local.is_finite() { return Err("DWG/DXF: model extent exceeds supported coordinates".into()); }
                positions.extend(local.to_array());
                normals.extend(normal.as_vec3().to_array());
                colors.push(color);
            }
        }
        if positions.is_empty() { self.omit("empty or degenerate polygon entity"); return Ok(()); }
        let id = self.next_id;
        self.next_id += 1;
        // A source layer may occur through both visible and hidden block instances. Split
        // hidden instances into a separately toggleable layer instead of hiding both.
        let name = if hidden { format!("{layer_name} [hidden]") } else { layer_name.to_owned() };
        let layer = self.layers.entry(name.clone()).or_insert_with(|| Layer {
            name, color: DEFAULT_COLOR, colors: Some(Vec::new()), hidden, ..Layer::default()
        });
        let first = u32::try_from(layer.indices.len()).map_err(|_| "DWG/DXF: layer index limit exceeded")?;
        let base = u32::try_from(layer.vertex_count()).map_err(|_| "DWG/DXF: layer vertex limit exceeded")?;
        let count = u32::try_from(positions.len() / 3).map_err(|_| "DWG/DXF: entity index limit exceeded")?;
        layer.indices.extend((0..count).map(|index| base + index));
        layer.positions.extend(positions);
        layer.normals.extend(normals);
        layer.colors.as_mut().unwrap().extend(colors);
        layer.elements.push((id, first, count));
        layer.props.push((id, serde_json::json!({
            "CAD handle": common.handle.to_string(), "CAD entity": entity.as_entity().entity_type(),
            "Layer": layer_name, "Import": import
        }).to_string()));
        Ok(())
    }
}

/// The AutoCAD Architecture object behind a custom entity, read by autocad-dll from the graphics
/// the entity carries and its record. `None` for any other custom entity.
fn aec_object(extended: &ExtendedEntity) -> Option<aec_read::Object> {
    let (class_name, record) = match &extended.data {
        ExtendedEntityData::Arch(arch) => (arch.dxf_name.as_str(), arch.raw_dwg_data.as_deref()),
        ExtendedEntityData::Proxy(proxy) => (proxy.dxf_subclass.as_str(), None),
        ExtendedEntityData::RegisteredClass(class) => (class.dxf_name.as_str(), None),
        _ => return None,
    };
    aec_read::read_object(&aec_read::Source { class_name, graphics: extended.common.graphic_data.as_deref(), record })
}

/// The name of the style an AutoCAD Architecture object refers to: the key under which the
/// dictionary of styles keeps the style object. `None` when the object names no style object.
fn aec_style(document: &CadDocument, extended: &ExtendedEntity) -> Option<String> {
    let ExtendedEntityData::Arch(arch) = &extended.data else { return None };
    arch.decode().handles.into_iter().find_map(|handle| {
        let handle = Handle::new(handle);
        let Some(ObjectType::Arch(style)) = document.objects.get(&handle) else { return None };
        if !style.dxf_name.to_ascii_uppercase().contains("STYLE") { return None; }
        let Some(ObjectType::Dictionary(dictionary)) = document.objects.get(&style.owner) else { return None };
        dictionary.entries.iter().find(|(_, entry)| *entry == handle).map(|(name, _)| name.clone())
    })
}

impl Builder<'_> {
    /// Adds an AutoCAD Architecture object as an element on its layer: its triangles, or the
    /// lines of its extents when the library could not make a body of a part of the building.
    #[allow(clippy::too_many_arguments)]
    fn aec(&mut self, object: &aec_read::Object, extended: &ExtendedEntity, common: &EntityCommon, layer_name: &str, hidden: bool, color: [u8; 4], layer_color: Option<Color>, parent: &Placement) -> Result<(), String> {
        use aec_read::{Paint, Shape};
        let label = object.class.label();
        let lines_only = object.geometry.triangle_count() == 0;
        if object.geometry.is_empty() { self.omit(&format!("AEC {label} without graphics")); return Ok(()); }
        // Extents of annotation, symbols and spaces are no part of the building.
        if lines_only && !(object.shape == Shape::Graphics || object.class.is_building_part()) {
            self.omit(&format!("AEC {label}"));
            return Ok(());
        }
        let rgba = |paint: Paint| with_alpha(match paint {
            Paint::Object => color,
            Paint::ByLayer => resolve_color(Color::ByLayer, layer_color),
            Paint::ByBlock => parent.color,
            Paint::Index(index) => resolve_color(Color::from_index(i16::from(index)), layer_color),
            Paint::Rgb([r, g, b]) => [r, g, b, 255],
        }, color[3]);
        let (transform, scale) = (parent.transform, self.scale);
        let world = |p: &[f64; 3]| transform.transform_point3(DVec3::from_array(*p)) * scale;
        let first_point = object.geometry.corners.first().or_else(|| object.geometry.lines.first().and_then(|line| line.points.first())).map(world);
        let Some(first_point) = first_point.filter(|p| p.is_finite()) else { self.omit(&format!("AEC {label} with non-finite coordinates")); return Ok(()); };
        let origin = *self.origin.get_or_insert(first_point);
        let mirrored = transform.determinant() < 0.0;
        let triangles = object.geometry.triangle_count();
        self.triangles += triangles;
        if self.triangles > MAX_TRIANGLES { return Err("DWG/DXF: triangle limit exceeded".into()); }
        let id = self.next_id;
        self.next_id += 1;
        let name = if hidden { format!("{layer_name} [hidden]") } else { layer_name.to_owned() };
        let layer = self.layers.entry(name.clone()).or_insert_with(|| Layer {
            name, color: DEFAULT_COLOR, colors: Some(Vec::new()), hidden, ..Layer::default()
        });
        let limit = |count: usize| u32::try_from(count).map_err(|_| "DWG/DXF: layer index limit exceeded".to_string());
        let first = limit(layer.indices.len())?;
        for (corners, paint) in object.geometry.corners.chunks_exact(3).zip(&object.geometry.paints) {
            let mut points = [world(&corners[0]), world(&corners[1]), world(&corners[2])];
            if mirrored { points.swap(1, 2); }
            let normal = (points[1] - points[0]).cross(points[2] - points[0]);
            if !normal.is_finite() || normal.length_squared() <= 1e-24 { continue; }
            let normal = normal.normalize().as_vec3().to_array();
            let base = limit(layer.vertex_count())?;
            for p in points {
                let local = (p - origin).as_vec3();
                if !local.is_finite() { return Err("DWG/DXF: model extent exceeds supported coordinates".into()); }
                layer.positions.extend(local.to_array());
                layer.normals.extend(normal);
                layer.colors.as_mut().unwrap().push(rgba(*paint));
            }
            layer.indices.extend([base, base + 1, base + 2]);
        }
        let count = limit(layer.indices.len())? - first;
        if count > 0 { layer.elements.push((id, first, count)); }
        let first_line = limit(layer.lines.len())?;
        for line in &object.geometry.lines {
            let points = line.points.iter().map(|p| (world(p) - origin).as_vec3()).collect::<Vec<_>>();
            if points.len() < 2 || points.iter().any(|p| !p.is_finite()) { continue; }
            let base = limit(layer.vertex_count())?;
            for p in &points {
                layer.positions.extend(p.to_array());
                layer.normals.extend([0.0; 3]);
                layer.colors.as_mut().unwrap().push(rgba(line.paint));
            }
            layer.lines.extend((0..limit(points.len())? - 1).flat_map(|k| [base + k, base + k + 1]));
        }
        let line_count = limit(layer.lines.len())? - first_line;
        if line_count > 0 { layer.line_elements.push((id, first_line, line_count)); }
        if count == 0 && line_count == 0 { return Ok(()); }
        let mut props = serde_json::json!({
            "CAD handle": common.handle.to_string(), "CAD entity": extended.class_name(),
            "Layer": layer_name, "AEC class": label, "Import": format!("AutoCAD Architecture object: {}", object.shape.label())
        });
        if let Some(style) = aec_style(self.document, extended) { props["AEC style"] = style.into(); }
        if let Some([along, across, up]) = object.sizes {
            // Along the object's own axes: for a wall its length, thickness and height.
            for (key, size) in [("AEC size along (m)", along), ("AEC size across (m)", across), ("AEC size up (m)", up)] {
                props[key] = ((size * scale * 1e4).round() / 1e4).into();
            }
        }
        layer.props.push((id, props.to_string()));
        Ok(())
    }
}

fn with_alpha([r, g, b, _]: [u8; 4], alpha: u8) -> [u8; 4] {
    [r, g, b, alpha]
}

fn resolve_color(color: Color, layer: Option<Color>) -> [u8; 4] {
    let (r, g, b) = color.rgb().or_else(|| layer.and_then(|value| value.rgb())).unwrap_or((184, 184, 189));
    [r, g, b, 255]
}

fn triangulate(points: &[DVec3]) -> Result<Vec<[DVec3; 3]>, String> {
    let mut points = points.to_vec();
    points.dedup();
    if points.len() > 1 && points.first() == points.last() { points.pop(); }
    if points.len() < 3 { return Ok(Vec::new()); }
    if points.len() == 3 { return Ok(vec![[points[0], points[1], points[2]]]); }
    // Project in double precision relative to the first corner, before narrowing to GPU floats.
    let origin = points[0];
    let normal = (0..points.len()).fold(DVec3::ZERO, |sum, i| sum + (points[i] - origin).cross(points[(i + 1) % points.len()] - origin));
    if normal.length_squared() <= 1e-24 { return Ok(Vec::new()); }
    let axis = if normal.x.abs() >= normal.y.abs() && normal.x.abs() >= normal.z.abs() { 0 }
        else if normal.y.abs() >= normal.z.abs() { 1 } else { 2 };
    let coords = points.iter().flat_map(|p| {
        let p = *p - origin;
        match axis { 0 => [p.y, p.z], 1 => [p.x, p.z], _ => [p.x, p.y] }
    }).collect::<Vec<_>>();
    let indices = earcutr::earcut(&coords, &[], 2).map_err(|error| format!("DWG/DXF: cannot triangulate mesh face: {error}"))?;
    Ok(indices.chunks_exact(3).map(|t| {
        let mut triangle = [points[t[0]], points[t[1]], points[t[2]]];
        if (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]).dot(normal) < 0.0 { triangle.swap(1, 2); }
        triangle
    }).collect())
}

pub fn metres_per_unit(unit: i16) -> f64 {
    match unit {
        1 => 0.0254, 2 => 0.3048, 3 => 1609.344, 4 => 0.001, 5 => 0.01, 6 => 1.0,
        7 => 1000.0, 8 => 0.0000000254, 9 => 0.0000254, 10 => 0.9144, 11 => 1e-10,
        12 => 1e-9, 13 => 1e-6, 14 => 0.1, 15 => 10.0, 16 => 100.0,
        17 => 1e9, 18 => 149_597_870_700.0, 19 => 9.4607304725808e15,
        20 => 3.085677581491367e16, 21 => 1200.0 / 3937.0,
        22 => 100.0 / 3937.0, 23 => 3600.0 / 3937.0, 24 => 6336000.0 / 3937.0,
        _ => 1.0, // Unitless drawings keep their coordinates; the unit code is reported.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acadrust::{DwgWriter, DxfWriter};
    use acadrust::entities::{Face3D, Insert, Mesh, PolyfaceFace, PolyfaceMesh, PolyfaceVertex, MeshFace};
    use std::sync::Arc;

    fn face(x: f64) -> Face3D {
        Face3D::new(Vector3::new(x, 0.0, 0.0), Vector3::new(x + 1000.0, 0.0, 0.0), Vector3::new(x + 1000.0, 1000.0, 0.0), Vector3::new(x, 1000.0, 0.0))
    }
    fn total(loaded: &Loaded) -> usize { loaded.layers.iter().map(Layer::triangle_count).sum() }

    #[test]
    fn reads_independent_hand_authored_dxf_fixture() {
        let bytes = include_bytes!("../../../../test-models/cad-faces.dxf");
        let loaded = CadLoader.load_with(&Source::Bytes {
            name: "cad-faces.dxf".into(), data: Arc::new(bytes.to_vec())
        }, &Progress::default()).unwrap();
        assert_eq!(total(&loaded), 2);
        assert_eq!(loaded.layers[0].name, "Panel");
        assert!(loaded.layers[0].colors.as_ref().unwrap().iter().all(|color| *color == [0, 255, 0, 255]));
        assert!(loaded.layers[0].positions.iter().all(|coordinate| coordinate.abs() <= 1.0));
    }

    #[test]
    fn reads_ascii_and_binary_dxf_in_metres_with_color_and_identity() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        let mut geometry = face(120_000_000.0);
        geometry.common.color = Color::from_rgb(210, 40, 60);
        doc.add_entity(EntityType::Face3D(geometry)).unwrap();
        for binary in [false, true] {
            let writer = if binary { DxfWriter::new_binary(&doc) } else { DxfWriter::new(&doc) };
            let mut bytes = Vec::new();
            writer.write_to_writer(&mut bytes).unwrap();
            let loaded = CadLoader.load_with(&Source::Bytes { name: "surface.dxf".into(), data: Arc::new(bytes) }, &Progress::default()).unwrap();
            assert_eq!(total(&loaded), 2);
            let layer = &loaded.layers[0];
            assert!(layer.positions.iter().all(|p| p.abs() <= 1.0));
            assert_eq!(layer.colors.as_ref().unwrap()[0], [210, 40, 60, 255]);
            assert_eq!(layer.elements.len(), 1);
            assert!(loaded.project.info.iter().any(|(k, v)| k.contains("origin") && v.contains("120000")));
        }
    }

    #[test]
    fn glass_is_see_through_by_itself_and_through_its_layer() {
        let mut doc = CadDocument::new();
        let mut glazing = acadrust::tables::Layer::new("Glazing");
        glazing.transparency = Transparency::new(191);
        doc.layers.add(glazing).unwrap();
        for (x, layer, transparency) in [(0.0, "0", Transparency::new(128)), (2000.0, "Glazing", Transparency::ByLayer), (4000.0, "0", Transparency::ByLayer)] {
            let mut pane = face(x);
            (pane.common.layer, pane.common.transparency) = (layer.into(), transparency);
            doc.add_entity(EntityType::Face3D(pane)).unwrap();
        }
        let loaded = CadLoader.load_with(&Source::Bytes { name: "glass.dwg".into(), data: Arc::new(DwgWriter::write_to_vec(&doc).unwrap()) }, &Progress::default()).unwrap();
        let mut alphas: Vec<u8> = loaded.layers.iter().flat_map(|l| l.colors.as_ref().unwrap()).map(|c| c[3]).collect();
        alphas.sort_unstable();
        alphas.dedup();
        assert_eq!(alphas, [64, 127, 255]);
    }

    #[test]
    fn reads_native_dwg_polygon_faces() {
        let mut doc = CadDocument::new();
        doc.add_entity(EntityType::Face3D(face(0.0))).unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let loaded = CadLoader.load_with(&Source::Bytes { name: "surface.dwg".into(), data: Arc::new(bytes) }, &Progress::default()).unwrap();
        assert_eq!(total(&loaded), 2);
    }

    #[test]
    fn an_autocad_architecture_wall_is_a_box_on_its_layer() {
        // 5 m long from (0, 0) to (3, 4), 200 mm thick, 2.7 m high, written and read back as DWG.
        let mut doc = acadrust::classes::arch::wall(Vector3::ZERO, Vector3::new(3000.0, 4000.0, 0.0), 200.0, 2700.0, None).unwrap();
        doc.header.insertion_units = 4;
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let loaded = CadLoader.load_with(&Source::Bytes { name: "wall.dwg".into(), data: Arc::new(bytes) }, &Progress::default()).unwrap();
        assert_eq!(total(&loaded), 12);
        let layer = &loaded.layers[0];
        assert_eq!((layer.name.as_str(), layer.elements.len()), ("A-Wall", 1));
        let props: serde_json::Value = serde_json::from_str(&layer.props[0].1).unwrap();
        assert_eq!(props["AEC class"], "wall");
        assert_eq!(props["CAD entity"], "AEC_WALL");
        assert_eq!((props["AEC size along (m)"].as_f64(), props["AEC size across (m)"].as_f64(), props["AEC size up (m)"].as_f64()), (Some(5.0), Some(0.2), Some(2.7)));
        let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in layer.positions.chunks_exact(3) { for k in 0..3 { low[k] = low[k].min(p[k]); high[k] = high[k].max(p[k]); } }
        // The base line is the diagonal of a 3 by 4 m rectangle; the thickness adds 0.16 and 0.12 m.
        for (size, expected) in (0..3).map(|k| high[k] - low[k]).zip([3.16, 4.12, 2.7]) { assert!((size - expected).abs() < 1e-4, "{size} {expected}"); }
    }

    #[test]
    fn a_drawing_of_lines_opens_with_its_layers_and_colours() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        let mut line = acadrust::Line::from_coords(5000., 1000., 0., 8000., 1000., 0.);
        line.common.color = Color::from_rgb(255, 0, 0);
        doc.add_entity(EntityType::Line(line)).unwrap();
        doc.add_entity(EntityType::Circle(acadrust::entities::Circle::from_center_radius(Vector3::new(5000., 1000., 0.), 500.))).unwrap();
        let loaded = convert(&doc).unwrap();
        let [layer] = loaded.layers.as_slice() else { panic!("{}", loaded.layers.len()) };
        assert_eq!((layer.triangle_count(), layer.line_elements.len()), (0, 2));
        // the line: three metres along x from the first point, in its own colour
        assert_eq!(layer.positions[..6], [0., 0., 0., 3., 0., 0.]);
        assert_eq!(layer.colors.as_ref().unwrap()[0], [255, 0, 0, 255]);
        // the circle is closed and shares the corners between its pieces
        let (_, first, count) = layer.line_elements[1];
        let circle = &layer.lines[first as usize..(first + count) as usize];
        assert_eq!(circle.len(), 2 * 48);
        assert_eq!(layer.vertex_count(), 2 + 49);
        let far = layer.positions[6..].chunks_exact(3).map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt()).fold(0.0f32, f32::max);
        assert!((far - 0.5).abs() < 1e-5, "{far}");
    }

    #[test]
    fn a_large_drawing_without_units_is_taken_in_millimetres_and_a_text_is_reported() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 0;
        doc.add_entity(EntityType::Line(acadrust::Line::from_coords(0., 0., 0., 12000., 0., 0.))).unwrap();
        doc.add_entity(EntityType::Text(acadrust::entities::Text::with_value("A", Vector3::new(0., 0., 0.)))).unwrap();
        let loaded = convert(&doc).unwrap();
        assert!((loaded.layers[0].positions[3] - 12.0).abs() < 1e-5);
        assert!(loaded.project.info.iter().any(|(k, v)| k == "CAD omitted entities" && v.contains("TEXT: 1")));
        // one with nothing to draw says so
        let mut empty = CadDocument::new();
        empty.add_entity(EntityType::Text(acadrust::entities::Text::with_value("A", Vector3::new(0., 0., 0.)))).unwrap();
        assert!(convert(&empty).err().unwrap().contains("nothing to show"));
    }

    #[test]
    fn concave_mesh_and_negative_polyface_indices_are_supported() {
        let mut doc = CadDocument::new();
        let vertices = vec![Vector3::new(0.,0.,0.), Vector3::new(2.,0.,0.), Vector3::new(2.,2.,0.), Vector3::new(1.,1.,0.), Vector3::new(0.,2.,0.)];
        let mut mesh = Mesh::new();
        mesh.vertices = vertices.clone();
        mesh.faces.push(MeshFace::new(vec![0,1,2,3,4]));
        doc.add_entity(EntityType::Mesh(mesh)).unwrap();
        let polyface = PolyfaceMesh::from_data(vertices.into_iter().map(PolyfaceVertex::new).collect(), vec![PolyfaceFace::triangle(-1,2,4)]);
        doc.add_entity(EntityType::PolyfaceMesh(polyface)).unwrap();
        let loaded = convert(&doc).unwrap();
        assert_eq!(total(&loaded), 4);
    }

    /// The volume the triangles hold (positive when they look out) and the size of their box.
    fn volume(loaded: &Loaded) -> (f32, [f32; 3]) {
        let (mut volume, mut low, mut high) = (0.0, [f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for layer in &loaded.layers {
            let at = |k: u32| glam::Vec3::from_slice(&layer.positions[3 * k as usize..]);
            for t in layer.indices.chunks_exact(3) { volume += at(t[0]).dot(at(t[1]).cross(at(t[2]))) / 6.0; }
            for p in layer.positions.chunks_exact(3) { for k in 0..3 { low[k] = low[k].min(p[k]); high[k] = high[k].max(p[k]); } }
        }
        (volume, [0, 1, 2].map(|k| high[k] - low[k]))
    }

    fn block(size: [f64; 3]) -> EntityType {
        let mut solid = acadrust::entities::Solid3D::new();
        solid.set_sat_document(&acadrust::entities::acis::primitives::build_box([0.0; 3], size[0], size[1], size[2]));
        EntityType::Solid3D(solid)
    }

    fn open(name: &str, data: Vec<u8>) -> Result<Loaded, String> {
        CadLoader.load_with(&Source::Bytes { name: name.into(), data: Arc::new(data) }, &Progress::default())
    }

    #[test]
    fn a_drawing_of_solids_opens_from_dwg_and_dxf_and_a_mirrored_one_stays_closed() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        add_block(&mut doc, "beam", block([4000.0, 200.0, 300.0]));
        let mut mirrored = Insert::new("beam", Vector3::new(0.0, 5000.0, 0.0));
        mirrored.set_x_scale(-1.0);
        doc.add_entity(EntityType::Insert(mirrored)).unwrap();
        let mut dxf = Vec::new();
        DxfWriter::new(&doc).write_to_writer(&mut dxf).unwrap();
        for (name, data) in [("beam.dwg", DwgWriter::write_to_vec(&doc).unwrap()), ("beam.dxf", dxf)] {
            let loaded = open(name, data).unwrap();
            let (volume, size) = volume(&loaded);
            assert!((volume - 0.24).abs() < 1e-4, "{name}: {volume}");
            for (size, expected) in size.into_iter().zip([4.0, 0.2, 0.3]) { assert!((size - expected).abs() < 1e-4, "{name}: {size}"); }
        }
    }

    #[test]
    fn a_drawing_with_the_wrong_extension_opens_and_what_is_no_drawing_says_what_it_is() {
        let mut doc = CadDocument::new();
        doc.add_entity(EntityType::Face3D(face(0.0))).unwrap();
        let dwg = DwgWriter::write_to_vec(&doc).unwrap();
        let mut dxf = Vec::new();
        DxfWriter::new(&doc).write_to_writer(&mut dxf).unwrap();
        assert_eq!(total(&open("a.dxf", dwg.clone()).unwrap()), 2);
        assert_eq!(total(&open("a.dwg", dxf).unwrap()), 2);
        let mut newer = dwg.clone();
        newer[..6].copy_from_slice(b"AC1036");
        let mut older = dwg;
        older[..6].copy_from_slice(b"AC1002");
        for (data, word) in [
            (newer, "newer than 2018"), (older, "AC1002"), (vec![0; 9000], "zeros"), (Vec::new(), "empty"),
            (b"PK\x03\x04rest".to_vec(), "ZIP"), (b"%PDF-1.7".to_vec(), "PDF"), (b"<!DOCTYPE html>".to_vec(), "web page"),
        ] {
            let why = open("a.dwg", data).err().unwrap();
            assert!(why.contains(word), "{why}");
        }
    }

    #[test]
    fn a_drawing_with_its_lines_on_a_sheet_only_says_so() {
        let mut doc = CadDocument::new();
        let mut line = acadrust::Line::from_coords(0., 0., 0., 100., 0., 0.);
        line.common.owner_handle = doc.block_records.get("*Paper_Space").unwrap().handle;
        doc.add_entity(EntityType::Line(line)).unwrap();
        let why = convert(&doc).err().unwrap();
        assert!(why.contains("(paper space, 1 in number)"), "{why}");
    }

    #[test]
    fn an_array_places_its_block_in_turned_rows_and_columns_and_a_block_in_itself_is_left_out() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 6;
        add_block(&mut doc, "tile", EntityType::Face3D(Face3D::new(Vector3::ZERO, Vector3::new(1., 0., 0.), Vector3::new(1., 1., 0.), Vector3::new(0., 1., 0.))));
        let mut array = Insert::new("tile", Vector3::ZERO).with_array(3, 2, 2.0, 5.0);
        array.rotation = std::f64::consts::FRAC_PI_2;
        doc.add_entity(EntityType::Insert(array)).unwrap();
        add_block(&mut doc, "loop", EntityType::Insert(Insert::new("loop", Vector3::ZERO)));
        doc.add_entity(EntityType::Insert(Insert::new("loop", Vector3::ZERO))).unwrap();
        let loaded = convert(&doc).unwrap();
        assert_eq!(total(&loaded), 12);
        // three columns 2 apart go up, two rows 5 apart go left
        let size = volume(&loaded).1;
        for (size, expected) in size.into_iter().zip([6.0, 5.0, 0.0]) { assert!((size - expected).abs() < 1e-5, "{size} {expected}"); }
        assert!(loaded.project.info.iter().any(|(k, v)| k == "CAD omitted entities" && v.contains("within itself")));
    }

    #[test]
    fn a_filled_quadrangle_with_a_thickness_is_a_prism() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 6;
        // its corners in the order of a bow tie
        let mut solid = acadrust::entities::Solid::new(Vector3::ZERO, Vector3::new(2., 0., 0.), Vector3::new(0., 1., 0.), Vector3::new(2., 1., 0.));
        solid.thickness = 3.0;
        doc.add_entity(EntityType::Solid(solid)).unwrap();
        let (held, size) = volume(&convert(&doc).unwrap());
        assert!((held - 6.0).abs() < 1e-5, "{held}");
        assert_eq!(size, [2.0, 1.0, 3.0]);
    }

    #[test]
    fn a_spline_and_a_polyline_in_space_are_drawn() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 6;
        let mut spline = acadrust::entities::Spline::new();
        spline.degree = 2;
        spline.knots = vec![0., 0., 0., 1., 1., 1.];
        spline.control_points = vec![Vector3::ZERO, Vector3::new(1., 2., 0.), Vector3::new(2., 0., 0.)];
        doc.add_entity(EntityType::Spline(spline)).unwrap();
        let mut path = acadrust::entities::Polyline3D::new();
        path.vertices = [[0., 0., 0.], [0., 0., 3.], [4., 0., 3.]].map(|[x, y, z]| acadrust::entities::Vertex3DPolyline::new(Vector3::new(x, y, z))).to_vec();
        doc.add_entity(EntityType::Polyline3D(path)).unwrap();
        let loaded = convert(&doc).unwrap();
        let layer = &loaded.layers[0];
        assert_eq!(layer.line_elements.len(), 2);
        assert_eq!(layer.line_elements[1].2, 4);
        let highest = layer.positions.chunks_exact(3).map(|p| p[1]).fold(0.0f32, f32::max);
        assert!((highest - 1.0).abs() < 1e-3, "{highest}");
    }

    fn add_block(doc: &mut CadDocument, name: &str, geometry: EntityType) {
        let mut record = acadrust::tables::BlockRecord::new(name);
        record.handle = doc.allocate_handle();
        let owner = record.handle;
        doc.block_records.add(record).unwrap();
        let mut geometry = geometry;
        geometry.as_entity_mut().common_mut().owner_handle = owner;
        doc.add_entity(geometry).unwrap();
    }

    #[test]
    fn excludes_unused_definitions_and_expands_nested_insert_transforms() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        add_block(&mut doc, "unused", EntityType::Face3D(face(10_000.0)));
        add_block(&mut doc, "panel", EntityType::Face3D(face(0.0)));
        let mut inner = Insert::new("panel", Vector3::new(2000., 0., 0.));
        inner.set_x_scale(2.0);
        add_block(&mut doc, "nested", EntityType::Insert(inner));
        let mut outer = Insert::new("nested", Vector3::new(50_000., 60_000., 7000.));
        outer.rotation = std::f64::consts::FRAC_PI_2;
        doc.add_entity(EntityType::Insert(outer)).unwrap();
        let loaded = convert(&doc).unwrap();
        assert_eq!(total(&loaded), 2);
        let positions = &loaded.layers[0].positions;
        let min = positions.chunks_exact(3).fold([f32::INFINITY;3], |mut a,p| { for k in 0..3 { a[k] = a[k].min(p[k]); } a });
        let max = positions.chunks_exact(3).fold([f32::NEG_INFINITY;3], |mut a,p| { for k in 0..3 { a[k] = a[k].max(p[k]); } a });
        assert!((max[0] - min[0] - 1.0).abs() < 1e-5);
        assert!((max[1] - min[1] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn polyface_bylayer_color_uses_resolved_entity_layer_color() {
        let mut doc = CadDocument::new();
        doc.layers.get_mut("0").unwrap().color = Color::GREEN;
        let mut face = PolyfaceFace::triangle(1, 2, 3);
        face.color = Some(Color::ByLayer);
        let mut mesh = PolyfaceMesh::from_data(vec![
            PolyfaceVertex::new(Vector3::ZERO), PolyfaceVertex::new(Vector3::UNIT_X), PolyfaceVertex::new(Vector3::UNIT_Y),
        ], vec![face]);
        // A per-face ByLayer override must also beat an explicit mesh-level colour.
        mesh.common.color = Color::RED;
        doc.add_entity(EntityType::PolyfaceMesh(mesh)).unwrap();
        let loaded = convert(&doc).unwrap();
        assert!(loaded.layers[0].colors.as_ref().unwrap().iter().all(|color| *color == [0, 255, 0, 255]));
    }

    #[test]
    fn non_explodable_blocks_are_visible_and_nested_shear_is_preserved() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        add_block(&mut doc, "panel", EntityType::Face3D(face(0.0)));
        doc.block_records.get_mut("panel").unwrap().explodable = false;
        let mut inner = Insert::new("panel", Vector3::ZERO);
        inner.rotation = std::f64::consts::FRAC_PI_4;
        add_block(&mut doc, "nested", EntityType::Insert(inner));
        let mut outer = Insert::new("nested", Vector3::ZERO);
        outer.set_x_scale(2.0);
        doc.add_entity(EntityType::Insert(outer)).unwrap();
        let loaded = convert(&doc).unwrap();
        assert_eq!(total(&loaded), 2);
        let points = loaded.layers[0].positions.chunks_exact(3).collect::<Vec<_>>();
        let s = std::f32::consts::FRAC_1_SQRT_2;
        for expected in [[0., 0., 0.], [2.*s, s, 0.], [0., 2.*s, 0.], [-2.*s, s, 0.]] {
            assert!(points.iter().any(|p| (0..3).all(|k| (p[k] - expected[k]).abs() < 1e-5)), "Missing transformed corner {expected:?}: {points:?}");
        }
    }

    #[test]
    fn a_malformed_mesh_and_a_face_without_finite_coordinates_are_left_out_and_said() {
        let mut doc = CadDocument::new();
        let mut mesh = Mesh::new();
        mesh.vertices.push(Vector3::ZERO);
        mesh.faces.push(MeshFace::new(vec![0, 1, 2]));
        doc.add_entity(EntityType::Mesh(mesh)).unwrap();
        // with nothing else to show it is why the drawing does not open
        let why = convert(&doc).err().unwrap();
        assert!(why.contains("nothing to show") && why.contains("faulty") && why.contains("MESH"), "{why}");
        let mut doc = CadDocument::new();
        let mut geometry = face(0.0);
        geometry.first_corner.x = f64::NAN;
        doc.add_entity(EntityType::Face3D(geometry)).unwrap();
        let why = convert(&doc).err().unwrap();
        assert!(why.contains("faulty") && why.contains("3DFACE"), "{why}");
    }
}
