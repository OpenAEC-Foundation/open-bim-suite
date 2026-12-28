//! DWG/DXF polygon geometry through Hakan's MPL-2.0 acadrust reader (the codec of the shared
//! OpenCAD drawing model, which the drawing export writes with too).
//!
//! This importer renders the solids, the polygon geometry, the lines, arcs, polylines and splines,
//! the texts, hatches, dimensions and leaders of model space; the layouts become sheets, with what
//! their viewports show. Lines are drawn in the dashes of their line type, on a sheet also as wide
//! as they are on paper. It is not a complete CAD drawing: what is not read is counted. A drawing that is referred to is not read with it: it is named.
//!
//! The objects of AutoCAD Architecture (walls, doors, windows, slabs, roof slabs, curtain walls,
//! members) are custom objects the codec hands over undecoded; the autocad-dll library reads
//! them (see its README for what it reads and what not).

mod expansion;
mod hatches;
mod leaders;
mod letters;
mod sheets;
mod solids;
mod strokes;

use super::{Loaded, Loader, Phase, Progress, Source, DEFAULT_COLOR};
use crate::underlay::metres_per_unit;
use crate::model::{Layer, ProjectData, SavedView};
use opencaddocument::acadrust;
use acadrust::entities::mtext_format::MTextColor;
use acadrust::entities::{AcisData, EntityCommon, ExtendedEntity, ExtendedEntityData, Hatch, Wire};
use acadrust::objects::ObjectType;
use acadrust::types::Transparency;
use acadrust::{CadDocument, Color, DwgReader, DxfReader, EntityType, Handle, Vector3};
use glam::{DMat4, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Cursor;
use std::rc::Rc;

const MAX_ENTITIES: usize = 2_000_000;
const MAX_TRIANGLES: usize = 2_000_000;
const MAX_DEPTH: usize = 32;
const TOO_MANY: &str = "DWG/DXF: expanded entity limit exceeded";
/// The triangles of the letters and hatches together; past that they are left out and counted.
const MAX_FLAT: usize = 3_000_000;
/// The triangles after which round letters are drawn with fewer.
const COARSE: usize = 600_000;
/// The lines of the patterns of the hatches together.
const MAX_PATTERN_LINES: usize = 2_000_000;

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
            .map_err(|error| refused(&data, &error.to_string()))
            // (of a version it does not know the reader may find nothing and say nothing)
            .and_then(|drawing| {
                let known = VERSIONS.iter().any(|(name, _)| data.starts_with(name.as_bytes()));
                if known || drawing.model_space_entities().next().is_some() { Ok(drawing) } else { Err(refused(&data, "nothing was found in it")) }
            });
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
    letters: letters::Letters,
    /// How many of the triangles are flat: letters, hatches and filled quadrangles.
    flat_triangles: usize,
    pattern_lines: usize,
    /// How many dashes the lines in the model are drawn in.
    dashes: usize,
    /// The elements that are only flat.
    flat_elements: HashSet<u64>,
    /// What is drawn flat, kept apart for the sheets when there are any.
    flat: Option<sheets::Flat>,
    /// Whether it lies on the paper of a layout: kept flat only.
    paper: bool,
    /// The drawings that are referred to, with their file and how often they are placed.
    references: BTreeMap<String, (String, usize)>,
}

/// Something in the drawing on its way to its layer.
#[derive(Clone, Copy)]
struct Item<'a> {
    entity: &'a EntityType,
    common: &'a EntityCommon,
    layer: &'a str,
    /// The colour of its layer.
    layer_color: Option<Color>,
    hidden: bool,
    color: [u8; 4],
    stroke: &'a strokes::Stroke,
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
    /// What its lines are drawn with that take that from their block.
    stroke: strokes::Stroke,
}

/// The placement of what lies in model space or on a paper itself.
const OUTERMOST: Placement = Placement { transform: DMat4::IDENTITY, layer: None, color: [184, 184, 189, 255], hidden: false, stroke: strokes::Stroke::PLAIN };

fn convert(document: &CadDocument) -> Result<Loaded, String> {
    let pages = sheets::pages(document);
    if expansion::entities(document, &pages) > MAX_ENTITIES { return Err(TOO_MANY.into()); }
    let mut builder = Builder::new(document);
    if pages.iter().any(sheets::Page::has_viewports) { builder.flat = Some(sheets::Flat::default()); }
    for entity in document.model_space_entities() {
        builder.entity_or_omit(entity, &mut BTreeSet::new(), 0, &OUTERMOST)?;
    }
    builder.layers.retain(|_, layer| !layer.indices.is_empty() || !layer.lines.is_empty());
    // a drawing without units that is larger than a kilometre would be in metres is in millimetres,
    // as an underlay is taken
    if document.header.insertion_units == 0 && builder.triangles == builder.flat_triangles && builder.extent() > 1000.0 {
        builder.scale = 0.001;
        for value in builder.layers.values_mut().flat_map(|layer| &mut layer.positions) {
            *value *= 0.001;
        }
        builder.origin = builder.origin.map(|origin| origin * 0.001);
    }
    let origin = builder.origin.unwrap_or(DVec3::ZERO);
    let mut project = ProjectData::default();
    let views = builder.sheets(&pages, origin, &mut project)?;
    let list = |items: Vec<String>| items.join(", ");
    let omitted = list(builder.omitted.iter().map(|(name, count)| format!("{name}: {count}")).collect());
    let references = list(builder.references.iter().map(|(name, (path, count))| {
        let file = if path.is_empty() { String::new() } else { format!(" ({path})") };
        let times = if *count > 1 { format!(", placed {count} times") } else { String::new() };
        format!("{name}{file}{times}")
    }).collect());
    if builder.layers.is_empty() && project.sheets.is_empty() {
        let referred = if references.is_empty() { String::new() } else { format!(" The drawing refers to other drawings, that are not read with it: {references}. Open those themselves.") };
        return Err(format!("DWG/DXF: nothing to show in model space or on a sheet. Shown are solids, faces and meshes, lines, arcs, circles, polylines and splines, texts, hatches, dimensions and leaders, and AutoCAD Architecture objects.{referred} Omitted: {}", if omitted.is_empty() { "none" } else { &omitted }));
    }
    project.info = vec![
        ("CAD import scope".into(), "Model-space solids, faces, meshes, lines, arcs, polylines, splines, texts, hatches, dimensions, leaders, blocks and AutoCAD Architecture objects; the layouts as sheets; line types, on a sheet also line widths; no external references".into()),
        ("CAD insertion units".into(), document.header.insertion_units.to_string()),
        ("CAD metres per file unit".into(), builder.scale.to_string()),
        ("CAD world origin (metres)".into(), format!("{}, {}, {}", origin.x, origin.y, origin.z)),
        ("CAD omitted entities".into(), if omitted.is_empty() { "0".into() } else { omitted }),
    ];
    if !references.is_empty() {
        project.info.push(("CAD external references, not read with the drawing".into(), references));
    }
    Ok(Loaded { structural: Vec::new(), origin: None, layers: builder.layers.into_values().collect(), views, project })
}

impl<'a> Builder<'a> {
    fn new(document: &'a CadDocument) -> Self {
        Self {
            document, layers: BTreeMap::new(), origin: None,
            scale: metres_per_unit(document.header.insertion_units), next_id: 1,
            visited: 0, triangles: 0, omitted: BTreeMap::new(), solids: BTreeMap::new(),
            letters: letters::Letters::default(), flat_triangles: 0, pattern_lines: 0, dashes: 0, flat_elements: HashSet::new(),
            flat: None, paper: false, references: BTreeMap::new(),
        }
    }

    /// The layouts as sheets of the project; returned are the saved views of their viewports.
    fn sheets(&mut self, pages: &[sheets::Page], origin: DVec3, project: &mut ProjectData) -> Result<Vec<SavedView>, String> {
        let model = self.flat.take().unwrap_or_default();
        let shown = sheets::Shown { flat: &model, scale: self.scale, origin, bodies: self.triangles > self.flat_triangles };
        let mut views = Vec::new();
        let mut room = sheets::room();
        for page in pages {
            let mut paper = Builder { paper: true, flat: Some(sheets::Flat::default()), visited: self.visited, ..Builder::new(self.document) };
            for entity in page.entities.iter().filter_map(|handle| self.document.get_entity(*handle)).filter(|entity| !matches!(entity, EntityType::Viewport(_))) {
                paper.entity_or_omit(entity, &mut BTreeSet::new(), 0, &OUTERMOST)?;
            }
            self.visited = paper.visited;
            for (kind, count) in paper.omitted { *self.omitted.entry(format!("{kind} on a sheet")).or_default() += count; }
            for (name, (path, count)) in paper.references { self.references.entry(name).or_insert((path, 0)).1 += count; }
            let own = paper.flat.unwrap_or_default();
            project.sheets.extend(sheets::sheet(self.document, page, &own, &shown, &mut views, &mut room, &mut self.omitted));
        }
        Ok(views.into_iter().enumerate().map(|(k, (view, frozen))| {
            // left out of a view are the layers frozen in it, and what its sheet draws flat
            let mut off = self.flat_elements.clone();
            for layer in frozen.iter().filter_map(|name| self.layers.get(name)) {
                off.extend(layer.elements.iter().chain(&layer.line_elements).map(|(id, _, _)| *id));
            }
            if !off.is_empty() { project.switched_off.insert(crate::model::view3d_key(k), off); }
            view
        }).collect())
    }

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
    fn lines(&mut self, lines: Vec<[DVec3; 2]>, item: &Item) -> Result<(), String> {
        if let Some(flat) = self.flat.as_mut().filter(|_| !item.hidden) {
            let layer = flat.layer(item.layer);
            flat.lines.extend(lines.iter().map(|ends| sheets::FlatLine { ends: *ends, color: item.color, layer, width: item.stroke.width }));
        }
        if self.paper { Ok(()) } else { self.modelled(lines, item) }
    }

    /// The lines of an entity in its layer in the model.
    fn modelled(&mut self, lines: Vec<[DVec3; 2]>, item: &Item) -> Result<(), String> {
        let Item { entity, common, layer: layer_name, hidden, color, .. } = *item;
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
        let mut props = serde_json::json!({
            "CAD handle": common.handle.to_string(), "CAD entity": entity.as_entity().entity_type(),
            "Layer": layer_name, "Import": "Lines"
        });
        if let Some((name, _)) = &item.stroke.kind { props["Line type"] = name.as_ref().into(); }
        if let Some(width) = item.stroke.width { props["Line weight (mm)"] = width.into(); }
        layer.props.push((id, props.to_string()));
        Ok(())
    }

    fn entity(&mut self, entity: &EntityType, stack: &mut BTreeSet<String>, depth: usize, parent: &Placement) -> Result<(), String> {
        self.visited += 1;
        if self.visited > MAX_ENTITIES { return Err(TOO_MANY.into()); }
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
        let layer_color = layer_record.map(|layer| layer.color);
        let stroke = strokes::Stroke::of(self.document, common, layer_record, &parent.stroke);
        let item = Item { entity, common, layer: layer_name, layer_color, hidden, color, stroke: &stroke };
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
                self.references.entry(block.name.clone()).or_insert_with(|| (block.xref_path.clone(), 0)).1 += 1;
                stack.remove(&key);
                return Ok(());
            }
            let base = base_point(document, block);
            if block.entity_handles.is_empty() { self.omit("empty INSERT block"); }
            // an array places the block in rows and columns along the turned axes of the insert
            let (sin, cos) = insert.rotation.sin_cos();
            let cells = (0..insert.row_count.max(1)).flat_map(|row| (0..insert.column_count.max(1)).map(move |column| (row, column)));
            for (row, column) in cells.take(if block.entity_handles.is_empty() { 0 } else { usize::MAX }) {
                self.visited += 1;
                if self.visited > MAX_ENTITIES { return Err(TOO_MANY.into()); }
                let (along, up) = (f64::from(column) * insert.column_spacing, f64::from(row) * insert.row_spacing);
                let placement = self.beneath(parent.transform * placed(insert, [along * cos - up * sin, along * sin + up * cos], base), &item);
                for handle in &block.entity_handles {
                    if let Some(child) = document.get_entity(*handle) {
                        self.entity_or_omit(child, stack, depth + 1, &placement)?;
                    } else { self.omit("missing block entity"); }
                }
            }
            stack.remove(&key);
            // the texts filled in where it stands lie beside it, not in the block
            let beside = self.beneath(parent.transform, &item);
            for attribute in &insert.attributes {
                self.entity_or_omit(&EntityType::AttributeEntity(attribute.clone()), stack, depth + 1, &beside)?;
            }
            return Ok(());
        }
        match entity {
            EntityType::Text(text) => return self.lettering(letters::text(self.document, text), &parent.transform, parent.color, &item),
            EntityType::MText(text) => return self.lettering(letters::mtext(self.document, text), &parent.transform, parent.color, &item),
            EntityType::AttributeEntity(text) if text.flags.invisible => return Ok(()),
            EntityType::AttributeEntity(text) => return self.lettering(letters::attribute(self.document, text), &parent.transform, parent.color, &item),
            // in a block it tells what is asked for, unless its text is always the same
            EntityType::AttributeDefinition(text) if text.flags.constant && !text.flags.invisible => {
                return self.lettering(letters::definition(self.document, text), &parent.transform, parent.color, &item);
            }
            EntityType::AttributeDefinition(_) if depth > 0 => return Ok(()),
            EntityType::Hatch(hatch) => return self.hatch(hatch, &parent.transform, &item),
            EntityType::Leader(leader) => return self.leader(leader, stack, depth, parent, &item),
            EntityType::MultiLeader(leader) => return self.multileader(leader, stack, depth, parent, &item),
            // a dimension and a table are drawn by a block the drawing keeps for them
            EntityType::Dimension(dimension) if !dimension.base().block_name.is_empty() => {
                let inside = self.beneath(parent.transform, &item);
                return self.drawn_by(&dimension.base().block_name, stack, depth, &inside, &item);
            }
            EntityType::Table(table) if !table.block_name.is_empty() => {
                let vector = |v: Vector3| DVec3::new(v.x, v.y, v.z);
                let up = vector(table.normal).normalize_or(DVec3::Z);
                let along = vector(table.horizontal_direction).normalize_or(DVec3::X);
                let place = DMat4::from_cols(along.extend(0.0), up.cross(along).extend(0.0), up.extend(0.0), vector(table.insertion_point).extend(1.0));
                let inside = self.beneath(parent.transform * place, &item);
                return self.drawn_by(&table.block_name, stack, depth, &inside, &item);
            }
            // (the points a dimension measures between)
            EntityType::Point(_) if common.layer.eq_ignore_ascii_case("defpoints") => return Ok(()),
            _ => {}
        }
        let body: Option<(&AcisData, &[Wire])> = match entity {
            EntityType::Solid3D(solid) => Some((&solid.acis_data, &solid.wires[..])),
            EntityType::Region(region) => Some((&region.acis_data, &region.wires[..])),
            EntityType::Body(body) => Some((&body.acis_data, &body.wires[..])),
            EntityType::Surface(surface) => Some((&surface.acis_data, &surface.wires[..])),
            _ => None,
        };
        if let Some((data, wires)) = body {
            if self.paper { self.omit(entity.as_entity().entity_type()); return Ok(()); }
            return self.solid(data, wires, &item, &parent.transform);
        }
        if let EntityType::Extended(extended) = entity {
            if let Some(object) = aec_object(extended) {
                if self.paper { self.omit(entity.as_entity().entity_type()); return Ok(()); }
                return self.aec(&object, extended, common, layer_name, hidden, color, layer_color, parent);
            }
        }
        if self.stroked(entity, &parent.transform, &item)? { return Ok(()); }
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
                if let Some(flat) = self.flat.as_mut().filter(|_| !hidden) {
                    let layer = flat.layer(layer_name);
                    let outline = faces[0].0.iter().map(|p| parent.transform.transform_point3(DVec3::new(p.x, p.y, p.z))).collect();
                    flat.fills.push(sheets::FlatFill { loops: vec![outline], color, layer });
                }
                if self.paper { return Ok(()); }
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
        if self.paper { self.omit(entity.as_entity().entity_type()); return Ok(()); }
        let mut facets = Vec::new();
        for (face, color) in faces {
            let points = face.into_iter().map(|p| parent.transform.transform_point3(DVec3::new(p.x, p.y, p.z)) * self.scale).collect::<Vec<_>>();
            if points.iter().any(|p| !p.is_finite()) { return Err("DWG/DXF: non-finite vertex".into()); }
            facets.extend(triangulate(points).into_iter().map(|corners| Facet { corners, normals: None, color }));
        }
        let (before, id) = (self.triangles, self.next_id);
        self.facets(facets, &item, &parent.transform, "Polygon geometry")?;
        // a filled quadrangle is part of the drawing, as the head of an arrow, not a body
        if self.triangles > before && matches!(entity, EntityType::Solid(solid) if solid.thickness == 0.0) {
            self.flat_triangles += self.triangles - before;
            self.flat_elements.insert(id);
        }
        Ok(())
    }

    /// What a dimension or a table looks like: the entities of the block kept for it.
    fn drawn_by(&mut self, block: &str, stack: &mut BTreeSet<String>, depth: usize, inside: &Placement, item: &Item) -> Result<(), String> {
        let document = self.document;
        let key = block.to_uppercase();
        let Some(record) = document.block_records.get(block).filter(|record| !record.entity_handles.is_empty()) else {
            self.omit(item.entity.as_entity().entity_type());
            return Ok(());
        };
        if depth >= MAX_DEPTH || !stack.insert(key.clone()) {
            self.omit("INSERT of a block within itself or too deep");
            return Ok(());
        }
        for child in record.entity_handles.iter().filter_map(|handle| document.get_entity(*handle)) {
            self.entity_or_omit(child, stack, depth + 1, inside)?;
        }
        stack.remove(&key);
        Ok(())
    }

    /// The letters of a text as an element that says it.
    fn lettering(&mut self, text: Option<letters::Lettering>, transform: &DMat4, block_color: [u8; 4], item: &Item) -> Result<(), String> {
        // (one without a word)
        let Some(text) = text else { return Ok(()) };
        let place = *transform * text.place;
        if !place.is_finite() { self.omit(&format!("faulty {}", item.entity.as_entity().entity_type())); return Ok(()); }
        let fine = self.flat_triangles < COARSE;
        let (mut points, mut colors, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
        for piece in &text.pieces {
            let color = with_alpha(match piece.look.color {
                None => item.color,
                Some(MTextColor::ByBlock) => block_color,
                Some(MTextColor::Index(index)) => resolve_color(Color::from_index(index as i16), item.layer_color),
                Some(MTextColor::TrueColor(rgb)) => [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255],
                Some(_) => resolve_color(Color::ByLayer, item.layer_color),
            }, item.color[3]);
            if let Some(flat) = self.flat.as_mut().filter(|_| !item.hidden) {
                let layer = flat.layer(item.layer);
                flat.texts.push(sheets::FlatText {
                    at: place.transform_point3(DVec3::new(piece.at[0], piece.at[1], 0.0)), along: place.transform_vector3(DVec3::X), up: place.transform_vector3(DVec3::Y),
                    piece: piece.clone(), color, layer,
                });
            }
            if self.paper { continue; }
            let shape = self.letters.piece(piece, fine);
            // a hair above its plane, so that a hatch in that plane does not show through it
            let above = 0.02 * piece.look.em;
            let first = points.len() as u32;
            colors.resize(points.len() + shape.points.len(), color);
            points.extend(shape.points.iter().map(|p| place.transform_point3(DVec3::new(p[0], p[1], above))));
            triangles.extend(shape.triangles.iter().map(|t| t.map(|k| first + k)));
        }
        if self.paper { return Ok(()); }
        self.flats(points, triangles, colors, item, "Text", ("Text", text.plain.as_str()))
    }

    /// The regions a hatch fills, or the lines of its pattern within them.
    fn hatch(&mut self, hatch: &Hatch, transform: &DMat4, item: &Item) -> Result<(), String> {
        let outlines = hatches::outlines(hatch);
        let plane = crate::underlay::ocs(transform, hatch.normal);
        let at = |p: &[f64; 2]| plane.transform_point3(DVec3::new(p[0], p[1], hatch.elevation));
        if outlines.is_empty() || !plane.is_finite() || !hatch.elevation.is_finite() { self.omit("HATCH without an outline"); return Ok(()); }
        if !hatch.is_solid && !hatch.gradient_color.is_enabled() {
            let lines = hatches::pattern(&outlines, &hatch.pattern.lines).filter(|lines| {
                self.pattern_lines += lines.len();
                self.pattern_lines <= MAX_PATTERN_LINES
            });
            let lines = match lines {
                Some(lines) if !lines.is_empty() => lines,
                _ => {
                    self.omit("pattern of a HATCH (its outline displayed)");
                    outlines.iter().flat_map(|o| (0..o.len()).map(|k| [o[k], o[(k + 1) % o.len()]])).collect()
                }
            };
            return self.lines(lines.iter().map(|[a, b]| [at(a), at(b)]).collect(), item);
        }
        let color = hatch.gradient_color.colors.first().filter(|_| hatch.gradient_color.is_enabled())
            .map_or(item.color, |entry| with_alpha(resolve_color(entry.color, item.layer_color), item.color[3]));
        if let Some(flat) = self.flat.as_mut().filter(|_| !item.hidden) {
            let layer = flat.layer(item.layer);
            flat.fills.push(sheets::FlatFill { loops: outlines.iter().map(|o| o.iter().map(at).collect()).collect(), color, layer });
        }
        if self.paper { return Ok(()); }
        let (points, triangles) = super::polygon::region(&outlines);
        let colors = vec![color; points.len()];
        self.flats(points.iter().map(at).collect(), triangles, colors, item, "Hatch", ("Pattern", hatch.pattern.name.as_str()))
    }

    /// Flat triangles between shared corners (units of the drawing) in their layer, an element of
    /// their own that looks up.
    fn flats(&mut self, points: Vec<DVec3>, mut triangles: Vec<[u32; 3]>, colors: Vec<[u8; 4]>, item: &Item, import: &str, says: (&str, &str)) -> Result<(), String> {
        let kind = item.entity.as_entity().entity_type();
        let points: Vec<DVec3> = points.into_iter().map(|p| p * self.scale).collect();
        if points.iter().any(|p| !p.is_finite()) { self.omit(&format!("faulty {kind}")); return Ok(()); }
        let normal = triangles.iter().map(|t| t.map(|k| points[k as usize])).map(|[a, b, c]| (b - a).cross(c - a)).fold(DVec3::ZERO, |sum, n| sum + n);
        let Some(mut normal) = normal.try_normalize() else { self.omit(&format!("empty {kind}")); return Ok(()) };
        if normal.z < -1e-9 {
            normal = -normal;
            for t in &mut triangles { t.swap(1, 2); }
        }
        if self.flat_triangles + triangles.len() > MAX_FLAT { self.omit(&format!("{kind} past the limit")); return Ok(()); }
        self.flat_triangles += triangles.len();
        self.triangles += triangles.len();
        let origin = *self.origin.get_or_insert(points[0]);
        let id = self.next_id;
        self.next_id += 1;
        self.flat_elements.insert(id);
        let layer = self.layer(item);
        let first = u32::try_from(layer.indices.len()).map_err(|_| "DWG/DXF: layer index limit exceeded")?;
        let base = u32::try_from(layer.vertex_count()).map_err(|_| "DWG/DXF: layer vertex limit exceeded")?;
        let count = u32::try_from(3 * triangles.len()).map_err(|_| "DWG/DXF: entity index limit exceeded")?;
        layer.indices.extend(triangles.iter().flatten().map(|k| base + k));
        for p in &points {
            layer.positions.extend((*p - origin).as_vec3().to_array());
            layer.normals.extend(normal.as_vec3().to_array());
        }
        layer.colors.as_mut().unwrap().extend(colors);
        layer.elements.push((id, first, count));
        let mut props = serde_json::json!({
            "CAD handle": item.common.handle.to_string(), "CAD entity": kind, "Layer": item.layer, "Import": import
        });
        if !says.1.is_empty() { props[says.0] = says.1.into(); }
        layer.props.push((id, props.to_string()));
        Ok(())
    }

    /// The layer something goes to. A source layer may occur through both visible and hidden block
    /// instances: the hidden ones get a layer of their own, instead of hiding both.
    fn layer(&mut self, item: &Item) -> &mut Layer {
        let name = if item.hidden { format!("{} [hidden]", item.layer) } else { item.layer.to_owned() };
        self.layers.entry(name.clone()).or_insert_with(|| Layer {
            name, color: DEFAULT_COLOR, colors: Some(Vec::new()), hidden: item.hidden, ..Layer::default()
        })
    }

    /// The faces of a solid, a region or a surface as an element; the edges the drawing keeps for
    /// showing it when none of its faces can be made.
    fn solid(&mut self, data: &AcisData, wires: &[Wire], item: &Item, transform: &DMat4) -> Result<(), String> {
        let Item { entity, common, color, .. } = *item;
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
                return self.lines(lines, item);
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
        self.facets(facets, item, transform, "Solid")
    }

    /// Triangles in its layer, an element of their own. Those of a mirrored block are turned, so
    /// that they keep looking out.
    fn facets(&mut self, facets: Vec<Facet>, item: &Item, transform: &DMat4, import: &str) -> Result<(), String> {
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
        let layer = self.layer(item);
        let first = u32::try_from(layer.indices.len()).map_err(|_| "DWG/DXF: layer index limit exceeded")?;
        let base = u32::try_from(layer.vertex_count()).map_err(|_| "DWG/DXF: layer vertex limit exceeded")?;
        let count = u32::try_from(positions.len() / 3).map_err(|_| "DWG/DXF: entity index limit exceeded")?;
        layer.indices.extend((0..count).map(|index| base + index));
        layer.positions.extend(positions);
        layer.normals.extend(normals);
        layer.colors.as_mut().unwrap().extend(colors);
        layer.elements.push((id, first, count));
        layer.props.push((id, serde_json::json!({
            "CAD handle": item.common.handle.to_string(), "CAD entity": item.entity.as_entity().entity_type(),
            "Layer": item.layer, "Import": import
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

/// The point of a block that comes where it is inserted.
fn base_point(document: &CadDocument, block: &acadrust::tables::BlockRecord) -> Vector3 {
    document.get_entity(block.block_entity_handle).and_then(|entity| match entity {
        EntityType::Block(value) => Some(value.base_point), _ => None,
    }).unwrap_or(block.base_point)
}

/// From a block with its base point at `base` to where `insert` places it, moved by `by`.
fn placed(insert: &acadrust::entities::Insert, by: [f64; 2], base: Vector3) -> DMat4 {
    let mut placed = acadrust::entities::Insert::new("", insert.insert_point);
    placed.set_scale_unchecked(insert.x_scale(), insert.y_scale(), insert.z_scale());
    (placed.rotation, placed.normal) = (insert.rotation, insert.normal);
    placed.insert_point.x += by[0];
    placed.insert_point.y += by[1];
    DMat4::from_cols_array_2d(&placed.get_transform().matrix.m).transpose() * DMat4::from_translation(-DVec3::new(base.x, base.y, base.z))
}

fn with_alpha([r, g, b, _]: [u8; 4], alpha: u8) -> [u8; 4] {
    [r, g, b, alpha]
}

fn resolve_color(color: Color, layer: Option<Color>) -> [u8; 4] {
    let (r, g, b) = color.rgb().or_else(|| layer.and_then(|value| value.rgb())).unwrap_or((184, 184, 189));
    [r, g, b, 255]
}

fn triangulate(mut points: Vec<DVec3>) -> Vec<[DVec3; 3]> {
    points.dedup();
    if points.len() > 1 && points.first() == points.last() { points.pop(); }
    super::polygon::triangles(&points).into_iter().map(|t| t.map(|k| points[k])).collect()
}

#[cfg(test)]
mod tests {
    mod drawn;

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
    fn a_large_drawing_without_units_is_taken_in_millimetres_and_what_is_not_read_is_reported() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 0;
        doc.add_entity(EntityType::Line(acadrust::Line::from_coords(0., 0., 0., 12000., 0., 0.))).unwrap();
        // (the triangles of a text and a hatch are no bodies in metres)
        doc.add_entity(EntityType::Text(acadrust::entities::Text::with_value("A", Vector3::new(0., 0., 0.)))).unwrap();
        doc.add_entity(EntityType::Hatch(Box::new(filled(&[(0., 100.)])))).unwrap();
        doc.add_entity(EntityType::Point(acadrust::entities::Point::new())).unwrap();
        let loaded = convert(&doc).unwrap();
        assert!((loaded.layers[0].positions[3] - 12.0).abs() < 1e-5);
        assert!(total(&loaded) > 2);
        assert_eq!(info(&loaded, "CAD omitted entities"), "POINT: 1");
        // one with nothing to draw says so
        let mut empty = CadDocument::new();
        empty.add_entity(EntityType::Point(acadrust::entities::Point::new())).unwrap();
        assert!(convert(&empty).err().unwrap().contains("nothing to show"));
    }

    fn info<'a>(loaded: &'a Loaded, key: &str) -> &'a str {
        loaded.project.info.iter().find(|(k, _)| k.starts_with(key)).map_or("", |(_, v)| v)
    }

    /// A hatch filled between squares, each from a corner to the one across.
    fn filled(squares: &[(f64, f64)]) -> Hatch {
        let mut hatch = Hatch::solid();
        for &(low, high) in squares {
            let mut path = acadrust::entities::hatch::BoundaryPath::external();
            path.add_edge(acadrust::entities::hatch::BoundaryEdge::Polyline(acadrust::entities::hatch::PolylineEdge::new(
                [[low, low], [high, low], [high, high], [low, high]].map(|[x, y]| acadrust::Vector2::new(x, y)).to_vec(), true)));
            hatch.paths.push(path);
        }
        hatch
    }

    /// The drawing written as DWG and as DXF, and read again.
    fn both(doc: &CadDocument) -> [Loaded; 2] {
        let mut dxf = Vec::new();
        DxfWriter::new(doc).write_to_writer(&mut dxf).unwrap();
        [("a.dwg", DwgWriter::write_to_vec(doc).unwrap()), ("a.dxf", dxf)].map(|(name, data)| open(name, data).unwrap_or_else(|why| panic!("{name}: {why}")))
    }

    /// What an element says, and the box of its triangles in the coordinates of the drawing (m).
    fn element(loaded: &Loaded, key: &str, value: &str) -> Option<([f64; 2], [f64; 2])> {
        let origin: Vec<f64> = info(loaded, "CAD world origin").split(", ").map(|v| v.parse().unwrap()).collect();
        loaded.layers.iter().find_map(|layer| {
            let (id, _) = layer.props.iter().find(|(_, props)| serde_json::from_str::<serde_json::Value>(props).unwrap()[key] == value)?;
            let (_, first, count) = layer.elements.iter().find(|(own, _, _)| own == id)?;
            let points = layer.indices[*first as usize..(*first + *count) as usize].iter().map(|k| [0, 1].map(|i| f64::from(layer.positions[3 * *k as usize + i]) + origin[i]));
            Some(points.fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(low, high), p| ([0, 1].map(|k| low[k].min(p[k])), [0, 1].map(|k| high[k].max(p[k])))))
        })
    }

    #[test]
    fn a_text_is_drawn_at_its_height_where_its_alignment_puts_it() {
        use acadrust::entities::{Text, TextHorizontalAlignment, TextVerticalAlignment};
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        // letters of 250 mm: one from its foot, one hung by its middle, one a quarter turned
        let text = |value: &str, x: f64| Text::with_value(value, Vector3::new(x, 1000., 0.)).with_height(250.);
        let mut middle = text("HEH", 0.);
        (middle.horizontal_alignment, middle.vertical_alignment) = (TextHorizontalAlignment::Center, TextVerticalAlignment::Middle);
        middle.alignment_point = Some(Vector3::new(5000., 1000., 0.));
        let standing = text("HIH", 9000.).with_rotation(std::f64::consts::FRAC_PI_2);
        for text in [text("HAH", 1000.), middle, standing, text("  ", 0.)] { doc.add_entity(EntityType::Text(text)).unwrap(); }
        for loaded in both(&doc) {
            assert_eq!(info(&loaded, "CAD omitted entities"), "0");
            let (low, high) = element(&loaded, "Text", "HAH").unwrap();
            assert!((low[1] - 1.0).abs() < 1e-4 && (high[1] - 1.25).abs() < 1e-3 && low[0] > 1.0 && low[0] < 1.05 && high[0] < 1.8, "{low:?} {high:?}");
            let (low, high) = element(&loaded, "Text", "HEH").unwrap();
            assert!((low[1] + high[1] - 2.0).abs() < 1e-3 && (low[0] + high[0] - 10.0).abs() < 0.01, "{low:?} {high:?}");
            let (low, high) = element(&loaded, "Text", "HIH").unwrap();
            assert!((high[0] - 9.0).abs() < 1e-3 && (low[0] - 8.75).abs() < 1e-3 && low[1] > 1.0 && high[1] > 1.4, "{low:?} {high:?}");
        }
    }

    #[test]
    fn a_text_of_several_lines_loses_its_codes_and_breaks_at_its_width() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 6;
        let mut text = acadrust::entities::MText::new();
        text.value = "{\\fArial|b1;Begane}\\Pgrond \\C1;H H".into();
        (text.insertion_point, text.height, text.rectangle_width) = (Vector3::new(10., 20., 0.), 0.5, 100.);
        let red = |loaded: &Loaded| loaded.layers.iter().flat_map(|l| l.colors.iter().flatten()).filter(|c| **c == [255, 0, 0, 255]).count();
        doc.add_entity(EntityType::MText(Box::new(text.clone()))).unwrap();
        // the same between narrow sides
        text.value = "HHHH HHHH HHHH".into();
        (text.insertion_point.x, text.rectangle_width) = (200., 2.5);
        doc.add_entity(EntityType::MText(Box::new(text))).unwrap();
        for loaded in both(&doc) {
            let (low, high) = element(&loaded, "Text", "Begane\ngrond H H").unwrap();
            // hung from its top left corner: two lines, 5/3 of the height apart
            assert!((high[1] - 20.0).abs() < 0.02 && low[1] < 20.0 - 0.5 - 0.5 * 5.0 / 3.0 && low[1] > 18.4 && low[0] >= 10.0, "{low:?} {high:?}");
            assert!(red(&loaded) > 0);
            let (low, high) = element(&loaded, "Text", "HHHH HHHH HHHH").unwrap();
            assert!((high[1] - low[1] - (0.5 + 2.0 * 0.5 * 5.0 / 3.0)).abs() < 1e-3, "{low:?} {high:?}");
            assert!(high[0] - low[0] <= 2.5);
        }
    }

    #[test]
    fn a_hatch_is_filled_round_its_holes_or_drawn_as_its_pattern() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 6;
        let mut solid = filled(&[(0., 10.), (2., 4.)]);
        solid.common.color = Color::from_rgb(10, 20, 30);
        doc.add_entity(EntityType::Hatch(Box::new(solid))).unwrap();
        let mut lined = filled(&[(100., 110.)]);
        (lined.is_solid, lined.pattern) = (false, acadrust::entities::HatchPattern::new("LINE"));
        lined.pattern.lines.push(acadrust::entities::HatchPatternLine { angle: 0., base_point: acadrust::Vector2::new(0., 0.5), offset: acadrust::Vector2::new(0., 1.), dash_lengths: Vec::new() });
        lined.common.layer = "0".into();
        doc.add_entity(EntityType::Hatch(Box::new(lined))).unwrap();
        for loaded in both(&doc) {
            let area: f32 = loaded.layers.iter().flat_map(|l| {
                let at = |i: u32| glam::Vec3::from_slice(&l.positions[3 * i as usize..]);
                l.indices.chunks_exact(3).map(move |t| (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0])).z / 2.0)
            }).sum();
            assert!((area - 96.0).abs() < 1e-3, "{area}");
            assert!(loaded.layers.iter().flat_map(|l| l.colors.iter().flatten()).any(|c| *c == [10, 20, 30, 255]));
            let lines: usize = loaded.layers.iter().map(|l| l.lines.len() / 2).sum();
            assert_eq!(lines, 10);
            assert_eq!(info(&loaded, "CAD omitted entities"), "0");
        }
    }

    #[test]
    fn a_dimension_is_drawn_by_its_block_and_an_insert_has_its_filled_in_texts() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        add_block(&mut doc, "*D1", EntityType::Text(acadrust::entities::Text::with_value("3000", Vector3::new(1000., 100., 0.)).with_height(200.)));
        let mut dimension = acadrust::entities::DimensionAligned::new(Vector3::ZERO, Vector3::new(3000., 0., 0.));
        dimension.base.block_name = "*D1".into();
        doc.add_entity(EntityType::Dimension(Box::new(acadrust::entities::Dimension::Aligned(dimension)))).unwrap();
        // a room tag: what it asks for stands in its block, what was filled in beside it
        let mut asks = acadrust::entities::AttributeDefinition::new("ROOM".into(), "Room?".into(), "ASKED".into());
        asks.height = 200.;
        add_block(&mut doc, "tag", EntityType::AttributeDefinition(asks));
        let mut insert = Insert::new("tag", Vector3::new(5000., 0., 0.));
        let mut filled_in = acadrust::entities::AttributeEntity::new("ROOM".into(), "HAL".into());
        (filled_in.insertion_point, filled_in.height) = (Vector3::new(5000., 0., 0.), 200.);
        let mut secret = filled_in.clone();
        (secret.value, secret.flags.invisible) = ("SECRET".into(), true);
        insert.attributes = vec![filled_in, secret];
        doc.add_entity(EntityType::Insert(insert)).unwrap();
        let loaded = convert(&doc).unwrap();
        let (low, high) = element(&loaded, "Text", "3000").unwrap();
        assert!((low[1] - 0.1).abs() < 0.01 && (high[1] - 0.3).abs() < 0.01, "{low:?} {high:?}");
        assert!(element(&loaded, "Text", "HAL").is_some_and(|(low, _)| low[0] >= 5.0));
        assert!(element(&loaded, "Text", "ASKED").is_none() && element(&loaded, "Text", "SECRET").is_none());
    }

    #[test]
    fn a_drawing_that_refers_to_another_names_it() {
        let mut doc = CadDocument::new();
        add_block(&mut doc, "ground-floor", EntityType::Face3D(face(0.0)));
        let block = doc.block_records.get_mut("ground-floor").unwrap();
        (block.flags.is_xref, block.xref_path) = (true, "refs\\ground-floor.dwg".into());
        for x in [0., 10.] { doc.add_entity(EntityType::Insert(Insert::new("ground-floor", Vector3::new(x, 0., 0.)))).unwrap(); }
        let why = convert(&doc).err().unwrap();
        assert!(why.contains("ground-floor (refs\\ground-floor.dwg), placed 2 times"), "{why}");
        // one with something of its own opens, and says it in its data
        doc.add_entity(EntityType::Face3D(face(0.0))).unwrap();
        let loaded = convert(&doc).unwrap();
        assert_eq!((total(&loaded), info(&loaded, "CAD external references")), (2, "ground-floor (refs\\ground-floor.dwg), placed 2 times"));
    }

    /// Sets the paper of the drawing's layout: A3 lying, in millimetres.
    fn a3(doc: &mut CadDocument) {
        for object in doc.objects.values_mut() {
            if let ObjectType::Layout(layout) = object {
                if layout.name == "Layout1" {
                    (layout.name, layout.paper_width, layout.paper_height, layout.plot_paper_units) = ("A-101".into(), 420., 297., 1);
                    (layout.min_limits, layout.max_limits) = ((-5., -5.), (415., 292.));
                }
            }
        }
    }

    fn viewport(center: [f64; 2], size: [f64; 2], looks_at: [f64; 2], height: f64) -> acadrust::entities::Viewport {
        let mut v = acadrust::entities::Viewport::new();
        (v.id, v.center, v.width, v.height) = (2, Vector3::new(center[0], center[1], 0.), size[0], size[1]);
        (v.view_center, v.view_height) = (Vector3::new(looks_at[0], looks_at[1], 0.), height);
        v
    }

    fn near(a: [f32; 2], b: [f32; 2]) -> bool { (0..2).all(|k| (a[k] - b[k]).abs() < 1e-5) }

    #[test]
    fn a_layout_is_a_sheet_with_the_model_at_scale_within_its_viewport() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 4;
        // in the model: a line of 20 m far from the origin, red, one on a layer frozen in the
        // viewport and a text; on the paper a line and a text
        let mut far = acadrust::Line::from_coords(100_000., 50_000., 0., 120_000., 50_000., 0.);
        far.common.color = Color::from_rgb(200, 0, 0);
        doc.add_entity(EntityType::Line(far)).unwrap();
        let mut cold = acadrust::tables::Layer::new("Cold");
        cold.handle = doc.allocate_handle();
        let handle = cold.handle;
        doc.layers.add(cold).unwrap();
        let mut line = acadrust::Line::from_coords(100_000., 51_000., 0., 120_000., 51_000., 0.);
        line.common.layer = "Cold".into();
        doc.add_entity(EntityType::Line(line)).unwrap();
        doc.add_entity(EntityType::Text(acadrust::entities::Text::with_value("HAL", Vector3::new(105_000., 50_000., 0.)).with_height(250.))).unwrap();
        a3(&mut doc);
        doc.add_paper_space_entity(EntityType::Viewport(Box::new({ let mut paper = viewport([205., 143.5], [420., 297.], [205., 143.5], 297.); paper.id = 1; paper }))).unwrap();
        // 200 by 100 mm at 1:50, with (105, 50) m in its middle
        let mut v = viewport([150., 150.], [200., 100.], [105_000., 50_000.], 5_000.);
        v.frozen_layers = vec![handle];
        doc.add_paper_space_entity(EntityType::Viewport(Box::new(v))).unwrap();
        doc.add_paper_space_entity(EntityType::Line(acadrust::Line::from_coords(0., 0., 0., 400., 0., 0.))).unwrap();
        doc.add_paper_space_entity(EntityType::Text(acadrust::entities::Text::with_value("BLAD", Vector3::new(300., 10., 0.)).with_height(5.))).unwrap();
        for loaded in both(&doc) {
            let [sheet] = &loaded.project.sheets[..] else { panic!("{}", loaded.project.sheets.len()) };
            assert_eq!(sheet.name, "A-101");
            let paper = sheet.paper.unwrap();
            assert!(near(paper.min, [0., 0.]) && near(paper.max, [0.42, 0.297]), "{paper:?}");
            let [v] = &sheet.viewports[..] else { panic!("{}", sheet.viewports.len()) };
            assert_eq!((v.scale.as_str(), v.view), ("1:50", None));
            assert!(near(v.rect.min, [0.055, 0.105]) && near(v.rect.max, [0.255, 0.205]), "{:?}", v.rect);
            // the line of the model from the left side of the box (100 m) to its right (110 m):
            // cut there, in its colour
            assert_eq!((sheet.lines.len(), sheet.line_colors.len()), (2, 2));
            let k = sheet.line_colors.iter().position(|c| *c == Some([200, 0, 0])).unwrap();
            assert!(near(sheet.lines[k][0], [0.055, 0.155]) && near(sheet.lines[k][1], [0.255, 0.155]), "{:?}", sheet.lines[k]);
            assert!(near(sheet.lines[1 - k][0], [0.005, 0.005]) && near(sheet.lines[1 - k][1], [0.405, 0.005]));
            // 250 mm at 1:50 is 5 mm: as large as the text on the paper
            let text = |says: &str| sheet.texts.iter().find(|t| t.text == says).unwrap();
            assert!((text("HAL").size - text("BLAD").size).abs() < 1e-6 && (text("HAL").size - 0.005 / 0.727).abs() < 1e-4, "{}", text("HAL").size);
            assert!((text("HAL").at[0] - 0.155).abs() < 1e-5 && (text("BLAD").at[0] - 0.305).abs() < 1e-5);
            assert!(text("BLAD").at[1] < 0.015 && text("BLAD").at[1] + text("BLAD").height > 0.02);
        }
    }

    #[test]
    fn a_viewport_that_is_turned_or_looks_from_the_side_shows_that() {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 6;
        // a line of 4 m along y and one of 3 m up
        doc.add_entity(EntityType::Line(acadrust::Line::from_coords(0., 0., 0., 0., 4., 0.))).unwrap();
        doc.add_entity(EntityType::Line(acadrust::Line::from_coords(0., 0., 0., 0., 0., 3.))).unwrap();
        a3(&mut doc);
        // from above, turned a quarter; then along y, from the front. Both 1:100
        let mut turned = viewport([100., 100.], [100., 100.], [0., 0.], 10.);
        turned.twist_angle = std::f64::consts::FRAC_PI_2;
        let mut front = viewport([300., 100.], [100., 100.], [0., 0.], 10.);
        (front.id, front.view_direction) = (3, Vector3::new(0., -1., 0.));
        for v in [turned, front] { doc.add_paper_space_entity(EntityType::Viewport(Box::new(v))).unwrap(); }
        let loaded = convert(&doc).unwrap();
        let sheet = &loaded.project.sheets[0];
        assert!(sheet.viewports.iter().all(|v| v.scale == "1:100"));
        assert_eq!(sheet.lines.len(), 2);
        // what goes up in the drawing goes to the left; from the front the height goes up
        assert!(near(sheet.lines[0][0], [0.105, 0.105]) && near(sheet.lines[0][1], [0.065, 0.105]), "{:?}", sheet.lines);
        assert!(near(sheet.lines[1][0], [0.305, 0.105]) && near(sheet.lines[1][1], [0.305, 0.135]), "{:?}", sheet.lines);
        assert!(loaded.views.is_empty());
        // with a body in the model each viewport has a view of it, at the point in its middle
        doc.add_entity(EntityType::Face3D(Face3D::new(Vector3::new(1., 2., 0.), Vector3::new(2., 2., 0.), Vector3::new(2., 3., 0.), Vector3::new(1., 3., 0.)))).unwrap();
        doc.add_entity(EntityType::Text(acadrust::entities::Text::with_value("H", Vector3::ZERO))).unwrap();
        let loaded = convert(&doc).unwrap();
        let sheet = &loaded.project.sheets[0];
        assert_eq!((loaded.views.len(), sheet.viewports[0].view, sheet.viewports[1].view), (2, Some(0), Some(1)));
        assert_eq!(loaded.views[1].camera.unwrap().forward, [0., 1., 0.]);
        let origin: Vec<f64> = info(&loaded, "CAD world origin").split(", ").map(|v| v.parse().unwrap()).collect();
        let anchor = sheet.viewports[0].anchor.unwrap();
        assert!((anchor[0] + origin[0]).abs() < 1e-9 && (anchor[1] + origin[1]).abs() < 1e-9);
        assert!((sheet.viewports[0].turn[0]).abs() < 1e-9 && (sheet.viewports[0].turn[1] + 1.0).abs() < 1e-9);
        // the text is on the sheet itself and left out of the views
        assert_eq!(loaded.project.switched_off.len(), 2);
        assert!(loaded.project.switched_off.values().all(|off| off.len() == 1));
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
    fn a_drawing_with_its_lines_on_a_sheet_only_opens_with_that_sheet() {
        let mut doc = CadDocument::new();
        let mut line = acadrust::Line::from_coords(0., 0., 0., 100., 0., 0.);
        line.common.owner_handle = doc.block_records.get("*Paper_Space").unwrap().handle;
        doc.add_entity(EntityType::Line(line)).unwrap();
        let loaded = convert(&doc).unwrap();
        assert!(loaded.layers.is_empty());
        let [sheet] = &loaded.project.sheets[..] else { panic!("{}", loaded.project.sheets.len()) };
        assert_eq!((sheet.name.as_str(), sheet.lines.len()), ("Layout1", 1));
        // through the whole of opening a file too
        let data = Arc::new(DwgWriter::write_to_vec(&doc).unwrap());
        let model = crate::loaders::load_with(&Source::Bytes { name: "a.dwg".into(), data }, &Progress::default()).unwrap();
        assert_eq!((model.layers.len(), model.project.sheets.len()), (0, 1));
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
    fn what_blocks_come_to_is_counted_as_it_is_read() {
        let insert = |name: &str| EntityType::Insert(Insert::new(name, Vector3::ZERO));
        let more = |doc: &mut CadDocument, name: &str, geometry: EntityType| {
            let mut geometry = geometry;
            geometry.as_entity_mut().common_mut().owner_handle = doc.block_records.get(name).unwrap().handle;
            doc.add_entity(geometry).unwrap();
        };
        let visited = |doc: &CadDocument| {
            let mut builder = Builder::new(doc);
            for entity in doc.model_space_entities() { builder.entity_or_omit(entity, &mut BTreeSet::new(), 0, &OUTERMOST).unwrap(); }
            builder.visited
        };
        let counted = |doc: &CadDocument| expansion::entities(doc, &[]);
        // a block with a face and three rows of two of a block with a face; placed twice, beside a
        // block that is not there
        let mut doc = CadDocument::new();
        add_block(&mut doc, "leaf", EntityType::Face3D(face(0.0)));
        add_block(&mut doc, "row", EntityType::Face3D(face(0.0)));
        let mut array = Insert::new("LEAF", Vector3::ZERO);
        (array.row_count, array.column_count) = (3, 2);
        more(&mut doc, "row", EntityType::Insert(array));
        for name in ["row", "row", "none"] { doc.add_entity(insert(name)).unwrap(); }
        assert_eq!((counted(&doc), visited(&doc)), (2 * (2 + 1 + 1 + 6 * 2) + 1, 2 * (2 + 1 + 1 + 6 * 2) + 1));
        // blocks within themselves, and more of them within each other than are read
        add_block(&mut doc, "a", insert("b"));
        add_block(&mut doc, "b", insert("a"));
        more(&mut doc, "b", EntityType::Face3D(face(0.0)));
        add_block(&mut doc, "0", EntityType::Face3D(face(0.0)));
        for k in 1..60 { add_block(&mut doc, &k.to_string(), insert(&(k - 1).to_string())); }
        for name in ["a", "b", "20", "59"] { doc.add_entity(insert(name)).unwrap(); }
        assert!(counted(&doc) <= visited(&doc), "{} {}", counted(&doc), visited(&doc));
        convert(&doc).unwrap();
        // each twice in the next: more than can be read, and said without reading them
        for k in 1..30 { more(&mut doc, &k.to_string(), insert(&(k - 1).to_string())); }
        doc.add_entity(insert("29")).unwrap();
        assert!(counted(&doc) > 1 << 29);
        assert_eq!(convert(&doc).err().as_deref(), Some(TOO_MANY));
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
