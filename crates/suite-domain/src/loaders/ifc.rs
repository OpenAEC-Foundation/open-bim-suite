//! IFC import through the standalone IFClite processing library, on the desktop and in the browser.
//! The desktop runs the geometry on IFClite's large-stack worker pool; the browser has no threads,
//! so there it runs on the page's own thread (the page waits while a large file converts).
//! Meshes are in metres, Z up. Preserve the model's world rotation while keeping
//! georeferenced positions near the origin; record the removed anchor in project data.
//! A zipped IFC (`.ifczip`, as buildingSMART defines it) opens the first `.ifc` in the archive.

use super::{Loaded, Loader, Phase, Progress, Source};
use crate::model::{GridLine, Layer, ProjectData};
use bim_projection::parallel::{both, stretches};
use ifc_lite_core::{ColumnarEntityIndex, EntityDecoder, EntityScanner};
use ifc_lite_processing::{process, Batching, FrameEvent, MeshData, MeshFrame, ProcessingRequest, ProcessingSink};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

pub struct IfcLoader;

/// The text of a STEP file, and where in it each record stands. The passes that read what a file
/// says besides its shapes share the one list of places: each made its own (24 bytes and more a
/// record) before.
#[derive(Clone)]
pub(super) struct Step<'a> {
    pub content: &'a [u8],
    places: Option<Arc<ColumnarEntityIndex>>,
}

impl<'a> Step<'a> {
    /// `content` with the places of its records looked up. (A file of more than 4 GB has places
    /// that do not fit the list: each pass finds those it needs.)
    fn indexed(content: &'a [u8]) -> Self {
        Self { content, places: ColumnarEntityIndex::from_scan(content).ok().map(Arc::new) }
    }

    pub fn scanner(&self) -> EntityScanner<'a> {
        EntityScanner::new(self.content)
    }

    pub fn decoder(&self) -> EntityDecoder<'a> {
        match &self.places {
            Some(places) => EntityDecoder::with_arc_columnar_index(self.content, places.clone()),
            None => EntityDecoder::new(self.content),
        }
    }
}

impl<'a, T: AsRef<[u8]> + ?Sized> From<&'a T> for Step<'a> {
    fn from(content: &'a T) -> Self {
        Self { content: content.as_ref(), places: None }
    }
}

/// What a file says besides its shapes, each read in a pass of its own over the text.
struct Said {
    materials: ElementProperties,
    frames: HashMap<u32, Vec<(String, String)>>,
    curves: Vec<AnnotationCurves>,
    storeys: Box<dyn FnOnce(f64, &mut ProjectData) + Send>,
    grids: Vec<(String, [f64; 3], [f64; 3], f64)>,
    located: Vec<(String, String)>,
    placed: Vec<(String, String)>,
    facts: super::ifc_facts::IfcFacts,
}

/// Every pass at the same time: together they take as long as the longest.
fn said(content: &[u8]) -> Said {
    let step = &Step::indexed(content);
    // metres per file unit, as the geometry takes it (1 for a unit it refuses)
    let scale = ifc_lite_core::UnitScales::resolve(content, None, &mut step.decoder()).geometry_length_scale();
    let (((materials, frames), (curves, storeys)), ((grids, located), (placed, facts))) = both(
        || {
            both(
                || both(|| element_properties(step.clone(), scale), || super::ifc_frames::frame_facts(step.clone(), scale)),
                || both(|| annotation_curves(step.clone(), scale), || storeys(step.clone(), scale)),
            )
        },
        || {
            both(
                || both(|| grid_lines(step.clone(), scale), || georeference(step.clone(), scale)),
                || both(|| placement_info(step.clone(), scale), || super::ifc_facts::IfcFacts::read(content, scale)),
            )
        },
    );
    let mut placed = placed;
    placed.push((LENGTH_UNIT_KEY.into(), scale.to_string()));
    Said { materials, frames, curves, storeys, grids, located, placed, facts }
}

/// What the geometry says of an element, for its properties.
struct Described {
    id: u32,
    ifc_type: String,
    name: Option<String>,
    global_id: Option<String>,
    material: Option<String>,
    properties: Option<BTreeMap<String, String>>,
}

impl Described {
    /// Its properties as the model keeps them, with what the file says of it besides its shape.
    fn props(&self, materials: &ElementProperties, frames: &HashMap<u32, Vec<(String, String)>>) -> Result<String, String> {
        let mut props = self.properties.clone().unwrap_or_default();
        if let Some(value) = materials.external.get(&self.id) {
            props.insert("IsExternal".into(), value.to_string());
        }
        if let Some(kind) = materials.slab_type.get(&self.id) {
            props.insert("PredefinedType".into(), kind.clone());
        }
        props.insert("IfcType".into(), self.ifc_type.clone());
        props.insert("ExpressId".into(), self.id.to_string());
        if let Some(name) = &self.name {
            props.insert("Name".into(), name.clone());
        }
        if let Some(global_id) = &self.global_id {
            props.insert("GlobalId".into(), global_id.clone());
        }
        // (the name of a surface style stands in for a material, but not one that is a colour)
        let styled = self.material.as_ref().filter(|name| !(name.starts_with('#') && name.len() == 7));
        if let Some(material) = materials.names.get(&self.id).or(styled) {
            props.insert("Material".into(), material.clone());
        }
        if let Some((name, layers)) = materials.layers.get(&self.id) {
            // as a modelled element says them: each material and its thickness in millimetres
            let said: Vec<String> = layers.iter().map(|(material, thickness)| format!("{material} {}", bim_library::millimetres(*thickness, bim_library::Lang::En))).collect();
            props.insert("Layers".into(), said.join(", "));
            if let Some(name) = name {
                props.insert("Type".into(), name.clone());
            }
        }
        for (key, value) in frames.get(&self.id).into_iter().flatten() {
            props.entry(key.clone()).or_insert_with(|| value.clone());
        }
        serde_json::to_string(&props).map_err(|e| format!("IFC properties: {e}"))
    }
}

/// How many elements are meshed before their meshes go into the layers.
const BATCH: usize = 2048;

/// Takes the meshes into the layers while they are made: beside the layers there is a batch of
/// them, where all of them stood there before.
struct Gather<'a> {
    progress: &'a Progress,
    frame: Option<MeshFrame>,
    layers: BTreeMap<(Option<Helper>, String), (Layer, Vec<Described>)>,
    spatial_volume_ids: BTreeSet<u32>,
    opening_ids: BTreeSet<u32>,
    failed: Result<(), String>,
}

impl ProcessingSink for Gather<'_> {
    fn on_frame(&mut self, event: &FrameEvent) {
        self.frame = Some(event.frame);
    }

    fn on_batch(&mut self, meshes: &[MeshData], done: usize, all: usize) {
        if self.failed.is_ok() {
            self.failed = self.take(meshes);
        }
        self.progress.set_part(done, all);
    }
}

impl Gather<'_> {
    fn take(&mut self, meshes: &[MeshData]) -> Result<(), String> {
        let frame = self.frame.ok_or("IFC: the geometry came without its frame")?;
        let world = frame.world_mapper();
        let direction = frame.direction_mapper();
        let anchor = frame.to_world([0.0; 3]);
        for mesh in meshes {
            if mesh.indices.is_empty() || mesh.positions.is_empty() {
                continue;
            }
            let helper = Helper::of(&mesh.ifc_type);
            let base_name = mesh.presentation_layer.as_ref().filter(|s| !s.is_empty()).unwrap_or(&mesh.ifc_type);
            let name = match helper {
                Some(helper) => format!("{}: {base_name}", helper.layer_prefix()),
                None => base_name.clone(),
            };
            match helper {
                Some(Helper::Space) => { self.spatial_volume_ids.insert(mesh.express_id); }
                Some(Helper::Opening | Helper::Virtual) => { self.opening_ids.insert(mesh.express_id); }
                None => {}
            }
            // A presentation layer may mix physical elements with room or opening volumes.
            // Keep those in separate toggleable layers, retaining all source geometry.
            let (layer, described) = self.layers.entry((helper, name.clone())).or_insert_with(|| (Layer {
                name,
                color: [mesh.color[0], mesh.color[1], mesh.color[2]],
                colors: Some(Vec::new()),
                hidden: helper.is_some(),
                ..Layer::default()
            }, Vec::new()));
            let base = u32::try_from(layer.vertex_count()).map_err(|_| "IFC: layer exceeds the mesh index limit")?;
            let first = u32::try_from(layer.indices.len()).map_err(|_| "IFC: layer exceeds the mesh index limit")?;
            let count = u32::try_from(mesh.indices.len()).map_err(|_| "IFC: element exceeds the mesh index limit")?;
            for point in mesh.positions.chunks_exact(3) {
                let p = world(std::array::from_fn(|k| point[k] as f64 + mesh.origin[k]));
                layer.positions.extend((0..3).map(|k| (p[k] - anchor[k]) as f32));
            }
            for normal in mesh.normals.chunks_exact(3) {
                let n = direction([normal[0] as f64, normal[1] as f64, normal[2] as f64]);
                layer.normals.extend(n.map(|v| v as f32));
            }
            let rgba = mesh.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            layer.colors.as_mut().unwrap().extend(std::iter::repeat_n(rgba, mesh.positions.len() / 3));
            for index in &mesh.indices {
                layer.indices.push(base.checked_add(*index).ok_or("IFC: layer exceeds the mesh index limit")?);
            }
            layer.elements.push((u64::from(mesh.express_id), first, count));
            // an element comes as a mesh per colour or part, one after the other: the last says
            // what it is
            if described.last().is_some_and(|d| d.id == mesh.express_id) {
                described.pop();
            }
            described.push(Described {
                id: mesh.express_id,
                ifc_type: mesh.ifc_type.clone(),
                name: mesh.name.clone(),
                global_id: mesh.global_id.clone(),
                material: mesh.material_name.clone(),
                properties: mesh.properties.clone(),
            });
        }
        Ok(())
    }
}

/// Geometry that marks out a volume instead of something built. IfcLite meshes these too
/// (openings in a fixed translucent red), but they start hidden on layers of their own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Helper {
    /// Rooms and zones.
    Space,
    /// Opening and voiding volumes; IfcLite already cuts them from their hosts (IfcRelVoidsElement).
    Opening,
    /// IfcVirtualElement: a boundary without a physical counterpart.
    Virtual,
}

impl Helper {
    fn of(ifc_type: &str) -> Option<Self> {
        let is = |types: &[&str]| types.iter().any(|t| t.eq_ignore_ascii_case(ifc_type));
        if is(&["IfcSpace", "IfcSpatialZone", "IfcExternalSpatialElement"]) {
            Some(Self::Space)
        } else if is(&["IfcOpeningElement", "IfcOpeningStandardCase", "IfcVoidingFeature"]) {
            Some(Self::Opening)
        } else if is(&["IfcVirtualElement"]) {
            Some(Self::Virtual)
        } else {
            None
        }
    }

    fn layer_prefix(self) -> &'static str {
        match self {
            Self::Space => "Spaces",
            Self::Opening => "Openings",
            Self::Virtual => "Virtual elements",
        }
    }
}

impl Loader for IfcLoader {
    fn name(&self) -> &'static str {
        "IFC"
    }

    fn featured(&self) -> Option<u8> {
        Some(0)
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["ifc", "ifczip"]
    }

    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }

    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        self.read(source, progress, false)
    }
}

impl IfcLoader {
    /// Reads an IFC file; `bare` lets a file without shapes through for its grids and storeys
    /// (a grid model of a project package), otherwise such a file is an error.
    pub fn read(&self, source: &Source, progress: &Progress, bare: bool) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let data = source.read()?;
        let data = if data.starts_with(b"PK\x03\x04") { std::borrow::Cow::Owned(unzip_ifc(&data)?) } else { data };
        let mut header = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
        while header.first().is_some_and(u8::is_ascii_whitespace) {
            header = &header[1..];
        }
        if !header.starts_with(b"ISO-10303-21;") {
            return Err("IFC: expected an ISO-10303-21 STEP file".into());
        }
        progress.set(Phase::Convert);
        // Disable GPU instancing because this viewer consumes flat triangle meshes.
        let request = ProcessingRequest::full_pass()
            .instancing(false)
            .batching(Batching::new(BATCH, BATCH))
            .retain_meshes(false)
            .cancel(progress.stop_mark());
        let mut gather = Gather {
            progress,
            frame: None,
            layers: BTreeMap::new(),
            spatial_volume_ids: BTreeSet::new(),
            opening_ids: BTreeSet::new(),
            failed: Ok(()),
        };
        // what the file says besides its shapes is read while the shapes are made
        let (said, result) = both(|| said(header), || {
            // IFClite supplies a large-stack worker pool for nested placements/CSG.
            #[cfg(not(target_arch = "wasm32"))]
            let result = ifc_lite_processing::run_on_geometry_pool(|| process(header, &request, &mut gather))
                .map_err(|error| format!("IFC: cannot start geometry processing: {error}"));
            // The browser cannot start threads: IFClite's parallel steps fall back to this thread.
            #[cfg(target_arch = "wasm32")]
            let result = Ok::<_, String>(process(header, &request, &mut gather));
            result
        });
        // (what is meshed of a cancelled file is a part of it)
        progress.go_on()?;
        let result = result?;
        let Gather { layers: gathered, spatial_volume_ids, opening_ids, failed, .. } = gather;
        failed?;
        drop(data);
        let Said { materials, frames, curves, storeys, grids, located, placed, facts } = said;
        let anchor = result.frame.to_world([0.0; 3]);
        let mut layers = BTreeMap::<(Option<Helper>, String), Layer>::new();
        for (key, (mut layer, described)) in gathered {
            layer.props.reserve_exact(described.len());
            for part in stretches(&described, 2000, |part| part.iter().map(|d| d.props(&materials, &frames).map(|props| (u64::from(d.id), props))).collect::<Result<Vec<_>, String>>()) {
                layer.props.extend(part?);
            }
            layers.insert(key, layer);
        }
        // the curves of annotations (IfcAnnotation: Rhino's curves, dimensions and leaders, plan
        // symbols): lines of their element, beside its triangles where it has them
        let with_props: BTreeSet<u64> = layers.values().flat_map(|l| l.props.iter().map(|p| p.0)).collect();
        for curve in curves {
            let name = curve.layer.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "IfcAnnotation".to_string());
            let layer = layers.entry((None, name.clone())).or_insert_with(|| Layer { name, color: [0.15, 0.15, 0.15], colors: Some(Vec::new()), ..Layer::default() });
            let rgba = curve.color.unwrap_or([38, 38, 38, 255]);
            let first = u32::try_from(layer.lines.len()).map_err(|_| "IFC: layer exceeds the line index limit")?;
            for polyline in &curve.polylines {
                let base = u32::try_from(layer.vertex_count()).map_err(|_| "IFC: layer exceeds the mesh index limit")?;
                for p in polyline {
                    let w = *p;
                    layer.positions.extend((0..3).map(|k| (w[k] - anchor[k]) as f32));
                    layer.normals.extend([0.0; 3]);
                }
                if let Some(colors) = layer.colors.as_mut() {
                    colors.extend(std::iter::repeat_n(rgba, polyline.len()));
                }
                layer.lines.extend((0..polyline.len() as u32 - 1).flat_map(|k| [base + k, base + k + 1]));
            }
            let count = u32::try_from(layer.lines.len()).map_err(|_| "IFC: layer exceeds the line index limit")? - first;
            if count == 0 {
                continue;
            }
            let id = u64::from(curve.id);
            layer.line_elements.push((id, first, count));
            if !with_props.contains(&id) {
                let mut props = std::collections::HashMap::new();
                props.insert("IfcType".to_string(), "IfcAnnotation".to_string());
                props.insert("ExpressId".to_string(), curve.id.to_string());
                if let Some(name) = curve.name {
                    props.insert("Name".into(), name);
                }
                if let Some(global_id) = curve.global_id {
                    props.insert("GlobalId".into(), global_id);
                }
                layer.props.push((id, serde_json::to_string(&props).map_err(|e| format!("IFC properties: {e}"))?));
            }
        }
        if layers.is_empty() && !bare {
            return Err(format!("IFC: no supported geometry found ({})", result.metadata.schema_version));
        }
        let has_other_geometry = layers.values().any(|layer| !layer.hidden);
        if !has_other_geometry {
            // A file of only spaces or openings is still a useful model; do not open a blank scene.
            for layer in layers.values_mut() { layer.hidden = false; }
        }
        // the storeys, in the frame of the meshes: above the building's placement, less the anchor
        let building_z = result.building_transform.as_ref().and_then(|m| m.get(14)).copied().unwrap_or(0.0);
        let mut spatial = ProjectData::default();
        storeys(building_z - anchor[2], &mut spatial);
        let mut levels = std::mem::take(&mut spatial.levels);
        levels.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        levels.dedup();
        // the grids, as Revit's: at the level nearest the building's zero (peil 0)
        let zero = building_z - anchor[2];
        let ground = levels.iter().map(|l| l.1 as f64).min_by(|a, b| (a - zero).abs().total_cmp(&(b - zero).abs())).unwrap_or(zero);
        let to_scene = |p: [f64; 3]| [(p[0] - anchor[0]) as f32, (p[1] - anchor[1]) as f32, ground as f32];
        let mut grids: Vec<GridLine> = grids.into_iter().map(|(name, a, b, rise)| GridLine { name, a: to_scene(a), b: to_scene(b), rise: rise as f32, bare: [false; 2] }).collect();
        // one grid per storey (as Revit writes them) is the same grid: once, to the millimetre
        let mut seen = std::collections::HashSet::new();
        let mm = |p: [f32; 3]| [(p[0] * 1000.0).round() as i64, (p[1] * 1000.0).round() as i64];
        grids.retain(|g| seen.insert((g.name.clone(), mm(g.a), mm(g.b))));
        grids.sort_by(|a, b| a.name.cmp(&b.name));
        let mut project = ProjectData {
            levels,
            grids,
            info: vec![
                ("IFC schema".into(), result.metadata.schema_version),
                ("IFC world origin (metres)".into(), format!("{}, {}, {}", anchor[0], anchor[1], anchor[2])),
                ("IFC space/zone elements".into(), spatial_volume_ids.len().to_string()),
                ("IFC hidden space/zone elements".into(), if has_other_geometry { spatial_volume_ids.len() } else { 0 }.to_string()),
                ("IFC space visibility".into(), if has_other_geometry {
                    "Spaces and spatial zones start hidden; enable their layers to inspect them."
                } else { "Only spatial volumes found; their layers start visible." }.into()),
                ("IFC opening/virtual elements".into(), opening_ids.len().to_string()),
                ("IFC hidden opening/virtual elements".into(), if has_other_geometry { opening_ids.len() } else { 0 }.to_string()),
            ],
            ..ProjectData::default()
        };
        project.facts = (!facts.is_empty()).then(|| std::sync::Arc::new(facts));
        project.level_branches = spatial.level_branches;
        project.spatial_containment = spatial.spatial_containment;
        project.info.extend(located);
        project.info.extend(placed);
        // the anchor subtracted above: it places this model when models are combined
        let origin = Some(glam::DVec3::from_array(anchor));
        Ok(Loaded { structural: Vec::new(), origin, layers: layers.into_values().collect(), views: Vec::new(), project })
    }
}

/// The first `.ifc` file in an `.ifczip` archive (the archive holds one, sometimes in a folder).
pub fn unzip_ifc(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|e| format!("IFC zip: {e}"))?;
    let index = (0..archive.len())
        .find(|&i| archive.name_for_index(i).and_then(Result::ok).is_some_and(|name| name.to_lowercase().ends_with(".ifc")))
        .ok_or("IFC zip: the archive holds no .ifc file")?;
    let mut file = archive.by_index(index).map_err(|e| format!("IFC zip: {e}"))?;
    // (the size an archive says its file has is no promise: no more than this is set aside at once)
    let mut out = Vec::with_capacity(file.size().min(64 * 1024 * 1024) as usize);
    std::io::Read::read_to_end(&mut file, &mut out).map_err(|e| format!("IFC zip: {e}"))?;
    Ok(out)
}

/// The building storeys in file order: name (else long name) and elevation in metres above the
/// building (`Elevation`, else the Z of the storey's own placement, which is relative to the
/// building as `Elevation` is). What it gives puts them in the project, once the shapes are made
/// and tell where the building's `zero` lies.
fn storeys(step: Step, scale: f64) -> Box<dyn FnOnce(f64, &mut ProjectData) + Send> {
    use ifc_lite_core::decode_ifc_string;
    let mut scanner = step.scanner();
    let mut decoder = step.decoder();
    let mut sites = BTreeMap::new();
    let mut buildings = BTreeMap::new();
    let mut parents = BTreeMap::new();
    let mut contents = Vec::new();
    let mut levels = Vec::new();
    while let Some((id, keyword, start, end)) = scanner.next_entity() {
        if keyword.eq_ignore_ascii_case("IFCRELAGGREGATES") || keyword.eq_ignore_ascii_case("IFCRELCONTAINEDINSPATIALSTRUCTURE") {
            let Ok(rel) = decoder.decode_at_uncached(start,end) else { continue };
            if keyword.eq_ignore_ascii_case("IFCRELAGGREGATES") {
                if let Some(parent) = rel.get_ref(4) {
                    for child in rel.get_refs(5).unwrap_or_default() { parents.insert(child,parent); }
                }
            } else if let Some(owner) = rel.get_ref(5) {
                contents.push((owner,rel.get_refs(4).unwrap_or_default()));
            }
            continue;
        }
        let site = keyword.eq_ignore_ascii_case("IFCSITE");
        if site || keyword.eq_ignore_ascii_case("IFCBUILDING") {
            let Ok(node) = decoder.decode_at_uncached(start,end) else { continue };
            let name = node.get_string(2).map(|s| decode_ifc_string(s).trim().to_string()).filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{} #{id}",if site {"Site"} else {"Building"}));
            let path = crate::document::uuid(&format!("spatial/{id}/{}",node.get_string(0).unwrap_or_default()));
            if site { sites.insert(id,(path,name)); } else { buildings.insert(id,(path,name)); }
            continue;
        }
        if !keyword.eq_ignore_ascii_case("IFCBUILDINGSTOREY") {
            continue;
        }
        let Ok(storey) = decoder.decode_at_uncached(start, end) else { continue };
        let text = |i: usize| storey.get_string(i).map(|s| decode_ifc_string(s).trim().to_string()).filter(|s| !s.is_empty());
        let name = text(2).or_else(|| text(7)).unwrap_or_else(|| format!("Storey #{id}"));
        let z = storey.get_float(9).or_else(|| placement_z(&mut decoder, storey.get_ref(5)?));
        if let Some(z) = z.map(|z| z * scale).filter(|z| z.is_finite()) {
            let path = crate::document::uuid(&format!("storey/{id}/{}",storey.get_string(0).unwrap_or_default()));
            levels.push((id,path,name,z));
        }
    }
    Box::new(move |zero: f64, project: &mut ProjectData| {
        let mut paths = BTreeMap::new();
        for (id,path,name,z) in levels {
            let elevation = (z+zero) as f32;
            let building = parents.get(&id).and_then(|b| buildings.get(b)).cloned();
            let site = parents.get(&id).and_then(|b| sites.get(b).or_else(|| parents.get(b).and_then(|s| sites.get(s)))).cloned();
            project.levels.push((name.clone(),elevation));
            paths.insert(id,path.clone());
            project.level_branches.insert(path,crate::model::LevelBranch {site,building,name,elevation});
        }
        for (owner,items) in contents {
            if let Some(path) = paths.get(&owner) {
                for id in items { project.spatial_containment.insert(id.to_string(),path.clone()); }
            }
        }
    })
}

/// Where the file says its model lies on the map, as project information: the map conversion
/// (`IfcMapConversion`: eastings, northings and height in metres, and how far the model's x axis
/// is turned from east) with the name of its coordinate system (`IfcProjectedCRS`), and the
/// latitude and longitude of the site (`IfcSite`, degrees). For the Dutch national grid
/// (EPSG:28992) the latitude and longitude of the map conversion are worked out as well.
fn georeference<'a>(step: impl Into<Step<'a>>, scale: f64) -> Vec<(String, String)> {
    use ifc_lite_core::decode_ifc_string;
    let step = step.into();
    let mut scanner = step.scanner();
    let mut decoder = step.decoder();
    let mut out = Vec::new();
    let (mut conversion, mut site, mut reference) = (false, false, false);
    while let Some((_, keyword, start, end)) = scanner.next_entity() {
        if keyword.eq_ignore_ascii_case("IFCMAPCONVERSION") && !conversion {
            let Ok(map) = decoder.decode_at_uncached(start, end) else { continue };
            let (Some(east), Some(north)) = (map.get_float(2), map.get_float(3)) else { continue };
            conversion = true;
            // the map unit is the file's length unit unless the system names its own
            let crs = map.get_ref(1).and_then(|id| decoder.decode_by_id(id).ok());
            let name = crs.as_ref().and_then(|c| c.get_string(0)).map(|s| decode_ifc_string(s).trim().to_string()).filter(|s| !s.is_empty());
            let (east, north, height) = (east * scale, north * scale, map.get_float(4).unwrap_or(0.0) * scale);
            if let Some(name) = &name {
                out.push(("Georeference coordinate system".into(), name.clone()));
            }
            out.push(("Georeference eastings, northings (m)".into(), format!("{east:.3}, {north:.3}")));
            out.push(("Georeference height (m)".into(), format!("{height:.3}")));
            if let (Some(a), Some(o)) = (map.get_float(5), map.get_float(6)) {
                out.push(("Georeference rotation (degrees)".into(), format!("{:.4}", o.atan2(a).to_degrees())));
            }
            if name.as_deref().is_some_and(|n| n.replace(' ', "").eq_ignore_ascii_case("EPSG:28992")) {
                let (lat, lon) = rd_to_wgs84(east, north);
                out.push(("Georeference latitude, longitude".into(), format!("{lat:.6}, {lon:.6}")));
            }
        } else if keyword.eq_ignore_ascii_case("IFCSITE") && !site {
            let Ok(entity) = decoder.decode_at_uncached(start, end) else { continue };
            // degrees, minutes, seconds and millionths of a second
            let angle = |i: usize| {
                let parts: Vec<f64> = entity.get_list(i)?.iter().filter_map(|v| v.as_float().or_else(|| v.as_int().map(|n| n as f64))).collect();
                (parts.len() >= 3).then(|| parts[0] + parts[1] / 60.0 + parts[2] / 3600.0 + parts.get(3).copied().unwrap_or(0.0) / 3.6e9)
            };
            // where the zero lies against NAP: the site's reference height, in the file's unit
            if let Some(height) = entity.get_float(11).filter(|h| h.is_finite() && !reference) {
                reference = true;
                out.push((crate::document::SITE_REFERENCE_KEY.into(), format!("{:.3}", height * scale)));
            }
            let (Some(lat), Some(lon)) = (angle(9), angle(10)) else { continue };
            // a site left at zero, zero is not placed
            if lat == 0.0 && lon == 0.0 {
                continue;
            }
            site = true;
            out.push(("Site latitude, longitude".into(), format!("{lat:.6}, {lon:.6}")));
        }
    }
    out
}

/// A point of the Dutch national grid (EPSG:28992, metres) as latitude and longitude (WGS 84,
/// degrees), by the usual series around Amersfoort: good to about a metre within the Netherlands.
fn rd_to_wgs84(x: f64, y: f64) -> (f64, f64) {
    let (dx, dy) = ((x - 155_000.0) * 1e-5, (y - 463_000.0) * 1e-5);
    let lat = 52.155_174_40
        + (3235.653_89 * dy - 32.582_97 * dx * dx - 0.247_50 * dy * dy - 0.849_78 * dx * dx * dy - 0.065_50 * dy * dy * dy - 0.017_09 * dx * dx * dy * dy
            - 0.007_38 * dx
            + 0.005_30 * dx.powi(4)
            - 0.000_39 * dx * dx * dy.powi(3)
            + 0.000_33 * dx.powi(4) * dy
            - 0.000_12 * dx * dy)
            / 3600.0;
    let lon = 5.387_206_21
        + (5260.529_16 * dx + 105.946_84 * dx * dy + 2.455_09 * dx * dy * dy - 0.819_41 * dx.powi(3) + 0.055_94 * dx * dy.powi(3) - 0.055_60 * dx.powi(3) * dy
            + 0.001_99 * dy
            - 0.001_27 * dx.powi(3) * dy * dy
            + 0.000_44 * dy * dy
            + 0.000_22 * dx * dy.powi(4)
            + 0.000_26 * dx.powi(5))
            / 3600.0;
    (lat, lon)
}

/// The axes of the file's grids (`IfcGrid`): each its tag and the two ends of its curve in the
/// IFC world (metres), the grid's placement applied. An axis is a polyline (first to last point)
/// or a line trimmed by points or parameters; other curves are left out.
/// The curves of an `IfcAnnotation`: its polylines (IFC world metres, as the grids), name, id,
/// presentation layer and colour (its curve style), from the `IfcIndexedPolyCurve` and
/// `IfcPolyline` items of its representations, placed by its object placement.
struct AnnotationCurves {
    id: u32,
    name: Option<String>,
    global_id: Option<String>,
    layer: Option<String>,
    color: Option<[u8; 4]>,
    polylines: Vec<Vec<[f64; 3]>>,
}

/// At most this many points of annotation curves are read from a file.
const MAX_CURVE_POINTS: usize = 10_000_000;

fn annotation_curves<'a>(step: impl Into<Step<'a>>, scale: f64) -> Vec<AnnotationCurves> {
    use ifc_lite_core::{decode_ifc_string, IfcType};
    let step = step.into();
    let mut scanner = step.scanner();
    let mut decoder = step.decoder();
    let (mut assigned, mut styled, mut annotations) = (Vec::new(), Vec::new(), Vec::new());
    while let Some((id, keyword, start, end)) = scanner.next_entity() {
        if keyword.eq_ignore_ascii_case("IFCPRESENTATIONLAYERASSIGNMENT") {
            assigned.push((start, end));
        } else if keyword.eq_ignore_ascii_case("IFCSTYLEDITEM") {
            styled.push((start, end));
        } else if keyword.eq_ignore_ascii_case("IFCANNOTATION") {
            annotations.push((id, start, end));
        }
    }
    // a file without annotations has no use for the colour of every shape in it
    if annotations.is_empty() {
        return Vec::new();
    }
    // first the presentation layers and curve colours, by the representations and items
    let mut layer_of = std::collections::HashMap::<u32, String>::new();
    let mut color_of = std::collections::HashMap::<u32, [u8; 4]>::new();
    for (start, end) in assigned {
        let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
        let name = e.get_string(0).map(|s| decode_ifc_string(s).to_string()).unwrap_or_default();
        for item in e.get_refs(2).unwrap_or_default() {
            layer_of.insert(item, name.clone());
        }
    }
    for (start, end) in styled {
        let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
        let Some(item) = e.get_ref(0) else { continue };
        for style in e.get_refs(1).unwrap_or_default() {
            if let Some(c) = curve_colour(&mut decoder, style) {
                color_of.insert(item, c);
            }
        }
    }
    let mut out = Vec::new();
    let mut budget = MAX_CURVE_POINTS;
    for (id, start, end) in annotations {
        let Ok(a) = decoder.decode_at_uncached(start, end) else { continue };
        let placement = match ifc_lite_geometry::placement::resolve_object_placement(&a, &mut decoder) {
            Ok(Some(m)) => glam::DMat4::from_cols_slice(m.as_slice()),
            Ok(None) => glam::DMat4::IDENTITY,
            Err(_) => continue,
        };
        let place = |p: [f64; 3]| (placement.transform_point3(glam::DVec3::from_array(p)) * scale).to_array();
        let mut curves = AnnotationCurves {
            id,
            name: a.get_string(2).map(|s| decode_ifc_string(s).to_string()).filter(|s| !s.is_empty()),
            global_id: a.get_string(0).map(|s| s.to_string()),
            layer: None,
            color: None,
            polylines: Vec::new(),
        };
        let Some(shape) = a.get_ref(6).and_then(|r| decoder.decode_by_id(r).ok()) else { continue };
        for rep_id in shape.get_refs(2).unwrap_or_default() {
            let Ok(rep) = decoder.decode_by_id(rep_id) else { continue };
            if curves.layer.is_none() {
                curves.layer = layer_of.get(&rep_id).cloned();
            }
            for item_id in rep.get_refs(3).unwrap_or_default() {
                let Ok(item) = decoder.decode_by_id(item_id) else { continue };
                let points: Vec<[f64; 3]> = match item.ifc_type {
                    IfcType::IfcIndexedPolyCurve => {
                        let Some(list) = item.get_ref(0).and_then(|r| decoder.decode_by_id(r).ok()) else { continue };
                        list.get_list(0).unwrap_or_default().iter().filter_map(|v| coords(v.as_list()?)).collect()
                    }
                    IfcType::IfcPolyline => item.get_refs(0).unwrap_or_default().into_iter().filter_map(|r| decoder.get_cartesian_point_fast(r)).map(|(x, y, z)| [x, y, z]).collect(),
                    _ => continue,
                };
                if points.len() < 2 || points.len() > budget {
                    continue;
                }
                budget -= points.len();
                if curves.color.is_none() {
                    curves.color = color_of.get(&item_id).copied();
                }
                curves.polylines.push(points.into_iter().map(place).collect());
            }
        }
        if !curves.polylines.is_empty() {
            out.push(curves);
        }
    }
    out
}

/// A point of a coordinate list: two or three numbers.
fn coords(c: &[ifc_lite_core::AttributeValue]) -> Option<[f64; 3]> {
    Some([c.first()?.as_float()?, c.get(1)?.as_float()?, c.get(2).and_then(|v| v.as_float()).unwrap_or(0.0)])
}

/// The colour of an `IfcCurveStyle` (or of one inside a style assignment), as sRGB.
fn curve_colour(decoder: &mut ifc_lite_core::EntityDecoder, style: u32) -> Option<[u8; 4]> {
    use ifc_lite_core::IfcType;
    let s = decoder.decode_by_id(style).ok()?;
    match s.ifc_type {
        IfcType::IfcCurveStyle => {
            let c = decoder.decode_by_id(s.get_ref(3)?).ok()?;
            let v = |k: usize| (c.get_float(k).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            Some([v(1), v(2), v(3), 255])
        }
        IfcType::IfcPresentationStyleAssignment => s.get_refs(0)?.into_iter().find_map(|r| curve_colour(decoder, r)),
        _ => None,
    }
}

fn grid_lines<'a>(step: impl Into<Step<'a>>, scale: f64) -> Vec<(String, [f64; 3], [f64; 3], f64)> {
    use ifc_lite_core::decode_ifc_string;
    let step = step.into();
    let mut scanner = step.scanner();
    let mut decoder = step.decoder();
    let mut out = Vec::new();
    while let Some((_, keyword, start, end)) = scanner.next_entity() {
        if !keyword.eq_ignore_ascii_case("IFCGRID") {
            continue;
        }
        let Ok(grid) = decoder.decode_at_uncached(start, end) else { continue };
        let placement = match ifc_lite_geometry::placement::resolve_object_placement(&grid, &mut decoder) {
            Ok(Some(m)) => glam::DMat4::from_cols_slice(m.as_slice()),
            Ok(None) => glam::DMat4::IDENTITY,
            Err(_) => continue,
        };
        let world = |p: [f64; 3]| (placement.transform_point3(glam::DVec3::from_array(p)) * scale).to_array();
        // the U, V and W axes
        for list in 7..=9 {
            for id in grid.get_refs(list).unwrap_or_default() {
                let Ok(axis) = decoder.decode_by_id(id) else { continue };
                let tag = axis.get_string(0).map(|s| decode_ifc_string(s).trim().to_string()).unwrap_or_default();
                let Some((a, b, via)) = axis.get_ref(1).and_then(|curve| curve_ends(&mut decoder, curve)) else { continue };
                let (a, b) = (world(a), world(b));
                let flat = |p: [f64; 3]| glam::DVec2::new(p[0], p[1]);
                let rise = via.and_then(|v| bim_core::Course::through(flat(a), flat(world(v)), flat(b))).map_or(0.0, |c| c.rise);
                out.push((tag, a, b, rise));
            }
        }
    }
    out
}

/// The two ends of a grid axis's curve in its grid's frame (file units): a polyline's first and
/// last point, or a trimmed line's trims (points, or parameters along its vector); and for a
/// polyline of an arc the point in its middle.
#[allow(clippy::type_complexity)]
fn curve_ends(decoder: &mut ifc_lite_core::EntityDecoder, curve: u32) -> Option<([f64; 3], [f64; 3], Option<[f64; 3]>)> {
    use ifc_lite_core::IfcType;
    let point = |decoder: &mut ifc_lite_core::EntityDecoder, id: u32| -> Option<[f64; 3]> {
        let p = decoder.decode_by_id(id).ok()?;
        let c = p.get_list(0)?;
        Some([c.first()?.as_float()?, c.get(1)?.as_float()?, c.get(2).and_then(|v| v.as_float()).unwrap_or(0.0)])
    };
    let curve = decoder.decode_by_id(curve).ok()?;
    match curve.ifc_type {
        IfcType::IfcPolyline => {
            let points = curve.get_refs(0)?;
            let via = if points.len() > 4 { point(decoder, points[points.len() / 2]) } else { None };
            Some((point(decoder, *points.first()?)?, point(decoder, *points.last()?)?, via))
        }
        IfcType::IfcTrimmedCurve => {
            let line = decoder.decode_by_id(curve.get_ref(0)?).ok()?;
            if line.ifc_type != IfcType::IfcLine {
                return None;
            }
            let origin = glam::DVec3::from_array(point(decoder, line.get_ref(0)?)?);
            let vector = decoder.decode_by_id(line.get_ref(1)?).ok()?;
            let ratios = decoder.decode_by_id(vector.get_ref(0)?).ok()?;
            let r = ratios.get_list(0)?;
            let direction = glam::DVec3::new(r.first()?.as_float()?, r.get(1)?.as_float()?, r.get(2).and_then(|v| v.as_float()).unwrap_or(0.0));
            let along = direction.normalize_or_zero() * vector.get_float(1).unwrap_or(1.0);
            let mut trim = |list: usize| -> Option<[f64; 3]> {
                let items = curve.get_list(list)?.to_vec();
                // a point where there is one, else the parameter
                if let Some(id) = items.iter().find_map(|v| v.as_entity_ref()) {
                    return point(decoder, id);
                }
                let t = items.iter().find_map(|v| v.as_float())?;
                Some((origin + along * t).to_array())
            };
            Some((trim(1)?, trim(2)?, None))
        }
        _ => None,
    }
}

#[derive(Default)]
struct ElementProperties {
    external: std::collections::HashMap<u32, bool>,
    slab_type: std::collections::HashMap<u32, String>,
    names: std::collections::HashMap<u32, String>,
    layers: std::collections::HashMap<u32, (Option<String>, Vec<(String, f64)>)>,
}

/// Direct materials and the profiles of a steel section, in IFC attribute order.
fn assigned_names(decoder: &mut ifc_lite_core::EntityDecoder, id: u32) -> Option<String> {
    use ifc_lite_core::{decode_ifc_string, IfcType};
    let material = decoder.decode_by_id(id).ok()?;
    let ids = match material.ifc_type {
        IfcType::IfcMaterial => return material.get_string(0).map(|s| decode_ifc_string(s).trim().to_owned()),
        IfcType::IfcMaterialList => material.get_refs(0)?,
        // the parts of an element, each its own material (a window's frame and glazing)
        IfcType::IfcMaterialConstituentSet => material.get_refs(2)?.into_iter().filter_map(|id| decoder.decode_by_id(id).ok()?.get_ref(2)).collect(),
        IfcType::IfcMaterialProfileSet | IfcType::IfcMaterialProfileSetUsage | IfcType::IfcMaterialProfileSetUsageTapering => {
            let set = if material.ifc_type == IfcType::IfcMaterialProfileSet { material } else { decoder.decode_by_id(material.get_ref(0)?).ok()? };
            set.get_refs(2)?.into_iter().filter_map(|id| decoder.decode_by_id(id).ok()?.get_ref(2)).collect()
        }
        _ => return None,
    };
    let names: std::collections::BTreeSet<_> = ids.into_iter().filter_map(|id| {
        let material = decoder.decode_by_id(id).ok()?;
        material.get_string(0).map(|s| decode_ifc_string(s).trim().to_owned()).filter(|s| !s.is_empty())
    }).collect();
    (!names.is_empty()).then(|| names.into_iter().collect::<Vec<_>>().join(", "))
}

fn element_properties<'a>(step: impl Into<Step<'a>>, scale: f64) -> ElementProperties {
    use ifc_lite_core::decode_ifc_string;
    let step = step.into();
    let content = step.content;
    let mut scanner = step.scanner();
    let mut decoder = step.decoder();
    let mut out = ElementProperties::default();
    let mut types = Vec::new();
    // The classification rules need these attributes even when the tessellator
    // returns only mesh metadata. Resolve references after scanning, in any STEP order.
    let mut flags = BTreeMap::new();
    let mut sets = Vec::new();
    let mut assignments = Vec::new();
    // the types with property sets of their own (`HasPropertySets`)
    let mut with_sets: Vec<(u32, Vec<u32>)> = Vec::new();
    while let Some((id, keyword, start, end)) = scanner.next_entity() {
        if keyword.len() > 7 && keyword.as_bytes()[keyword.len() - 4..].eq_ignore_ascii_case(b"TYPE") && !keyword.as_bytes()[..6].eq_ignore_ascii_case(b"IFCREL") {
            if let Some(sets) = decoder.decode_at(start, end).ok().and_then(|ty| ty.get_refs(5)) {
                with_sets.push((id, sets));
            }
            continue;
        }
        if keyword.eq_ignore_ascii_case("IFCSLAB") || keyword.eq_ignore_ascii_case("IFCSLABSTANDARDCASE") {
            if let Ok(slab) = decoder.decode_at_uncached(start, end) {
                if let Some(kind) = slab.get_enum(8) {
                    out.slab_type.insert(id, kind.trim_matches('.').to_ascii_uppercase());
                }
            }
            continue;
        }
        if keyword.eq_ignore_ascii_case("IFCPROPERTYSINGLEVALUE") {
            if content[start..end].windows(10).any(|s| s.eq_ignore_ascii_case(b"IsExternal")) {
                if let Ok(prop) = decoder.decode_at_uncached(start, end) {
                    if prop.get_string(0).is_some_and(|s| s.eq_ignore_ascii_case("IsExternal")) {
                        if let Some(value) = prop.get_bool(2) {
                            flags.insert(id, value);
                        }
                    }
                }
            }
            continue;
        }
        if keyword.eq_ignore_ascii_case("IFCPROPERTYSET") {
            sets.push((id, start, end));
            continue;
        }
        if keyword.eq_ignore_ascii_case("IFCRELDEFINESBYPROPERTIES") {
            assignments.push((start, end));
            continue;
        }
        if keyword.eq_ignore_ascii_case("IFCRELDEFINESBYTYPE") {
            if let Ok(rel) = decoder.decode_at_uncached(start, end) {
                if let (Some(ty), Some(ids)) = (rel.get_ref(5), rel.get_refs(4)) {
                    types.extend(ids.into_iter().map(|id| (id, ty)));
                }
            }
            continue;
        }
        if !keyword.eq_ignore_ascii_case("IFCRELASSOCIATESMATERIAL") {
            continue;
        }
        let Ok(relation) = decoder.decode_at_uncached(start, end) else { continue };
        let Some(material) = relation.get_ref(5) else { continue };
        if let Some(name) = assigned_names(&mut decoder, material).filter(|s| !s.is_empty()) {
            for id in relation.get_refs(4).unwrap_or_default() { out.names.insert(id, name.clone()); }
            continue;
        }
        let Some(set) = layer_set(&mut decoder, material) else { continue };
        let name = set.get_string(1).map(|s| decode_ifc_string(s).trim().to_string()).filter(|s| !s.is_empty());
        let mut layers = Vec::new();
        for id in set.get_refs(0).unwrap_or_default() {
            let Ok(layer) = decoder.decode_by_id(id) else { continue };
            let Some(thickness) = layer.get_float(1) else { continue };
            let material = layer.get_ref(0).and_then(|m| decoder.decode_by_id(m).ok()).and_then(|m| m.get_string(0).map(|s| decode_ifc_string(s).trim().to_string()));
            layers.push((material.unwrap_or_default(), thickness * scale));
        }
        if layers.is_empty() {
            continue;
        }
        for element in relation.get_refs(4).unwrap_or_default() {
            out.layers.insert(element, (name.clone(), layers.clone()));
        }
    }
    if !flags.is_empty() {
        let mut external = BTreeMap::new();
        for (id, start, end) in sets {
            let Ok(set) = decoder.decode_at_uncached(start, end) else { continue };
            if let Some(value) = set.get_refs(4).unwrap_or_default().iter().find_map(|k| flags.get(k)) {
                external.insert(id, *value);
            }
        }
        for (start, end) in assignments {
            let Ok(rel) = decoder.decode_at_uncached(start, end) else { continue };
            if let Some(value) = rel.get_ref(5).and_then(|k| external.get(&k)) {
                for id in rel.get_refs(4).unwrap_or_default() {
                    out.external.insert(id, *value);
                }
            }
        }
        for (ty, sets) in with_sets {
            if let Some(value) = sets.iter().find_map(|set| external.get(set)) {
                out.external.entry(ty).or_insert(*value);
            }
        }
    }
    // what a type says, its elements say, unless they say otherwise themselves
    for (id, ty) in types {
        if let Some(value) = out.external.get(&ty).copied() { out.external.entry(id).or_insert(value); }
        // (a material of its own, one or a build-up, goes before that of the type)
        if out.names.contains_key(&id) || out.layers.contains_key(&id) {
            continue;
        }
        if let Some(name) = out.names.get(&ty).cloned() { out.names.insert(id, name); }
        if let Some(layers) = out.layers.get(&ty).cloned() { out.layers.insert(id, layers); }
    }
    out
}

/// The layer set `material` is or uses: an entity whose first attribute lists its layers, itself
/// or the one its first attribute points to (a usage's `ForLayerSet`).
fn layer_set(decoder: &mut ifc_lite_core::EntityDecoder, material: u32) -> Option<ifc_lite_core::DecodedEntity> {
    let entity = decoder.decode_by_id(material).ok()?;
    // a usage points to its set with one reference; a set lists its layers
    let set = match entity.get_ref(0) {
        Some(set) => decoder.decode_by_id(set).ok()?,
        None => entity,
    };
    set.get_list(0).is_some().then_some(set)
}

/// The key of the site's place among a model's project information.
pub const SITE_PLACEMENT_KEY: &str = "IFC site placement (metres)";
/// The key of the length unit of the file (metres per unit) among a model's project information.
pub const LENGTH_UNIT_KEY: &str = "IFC length unit (metres)";
/// The key of the angle of true north among a model's project information.
pub const TRUE_NORTH_KEY: &str = "IFC true north (degrees)";

/// Where the file puts its site and which way its north points, as project information: the
/// place of the site in metres, including rotations in its parent placement chain, and the
/// angle of true north (`IfcGeometricRepresentationContext`, degrees anticlockwise from the
/// y axis). They tell which coordinate base a model is best placed by.
fn placement_info<'a>(step: impl Into<Step<'a>>, scale: f64) -> Vec<(String, String)> {
    let step = step.into();
    let mut scanner = step.scanner();
    let mut decoder = step.decoder();
    let mut out = Vec::new();
    let (mut site, mut north) = (false, false);
    while let Some((_, keyword, start, end)) = scanner.next_entity() {
        if keyword.eq_ignore_ascii_case("IFCSITE") && !site {
            let Ok(entity) = decoder.decode_at_uncached(start, end) else { continue };
            let Ok(Some(transform)) = ifc_lite_geometry::placement::resolve_object_placement(&entity, &mut decoder) else { continue };
            let at = glam::DMat4::from_cols_slice(transform.as_slice()).w_axis;
            site = true;
            out.push((SITE_PLACEMENT_KEY.into(), format!("{}, {}, {}", at[0] * scale, at[1] * scale, at[2] * scale)));
        } else if keyword.eq_ignore_ascii_case("IFCGEOMETRICREPRESENTATIONCONTEXT") && !north {
            let Ok(context) = decoder.decode_at_uncached(start, end) else { continue };
            let Some(direction) = context.get_ref(5).and_then(|d| decoder.decode_by_id(d).ok()) else { continue };
            let ratios: Vec<f64> = direction.get_list(0).map(|l| l.iter().filter_map(|v| v.as_float().or_else(|| v.as_int().map(|n| n as f64))).collect()).unwrap_or_default();
            if let [x, y, ..] = ratios[..] {
                north = true;
                out.push((TRUE_NORTH_KEY.into(), format!("{:.4}", (-x).atan2(y).to_degrees())));
            }
        }
    }
    out
}

/// The Z of a local placement's own offset (`IfcLocalPlacement` → `IfcAxis2Placement3D` →
/// `IfcCartesianPoint`), in file units.
fn placement_z(decoder: &mut ifc_lite_core::EntityDecoder, placement: u32) -> Option<f64> {
    let placement = decoder.decode_by_id(placement).ok()?;
    let axes = decoder.decode_by_id(placement.get_ref(1)?).ok()?;
    let point = decoder.decode_by_id(axes.get_ref(0)?).ok()?;
    point.get_list(0)?.get(2)?.as_float()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use std::sync::Arc;

    fn exported_box() -> Vec<u8> {
        let positions = vec![0.,0.,0., 2.,0.,0., 2.,3.,0., 0.,3.,0., 0.,0.,4., 2.,0.,4., 2.,3.,4., 0.,3.,4.];
        let indices = vec![0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let layer = Layer { name: "Box".into(), color: [0.8, 0.2, 0.1], positions, indices, ..Layer::default() };
        let model = Model::new("box.skp".into(), "SketchUp", vec![layer]);
        crate::export::to_bytes(&model, &crate::document::Document::from_model(&model), "box.ifc").unwrap()
    }

    #[test]
    fn the_site_placement_and_true_north_of_a_file_are_told() {
        // the site stands 15.867 / 23.452 from its parent placement, which stands 1 m on in x;
        // north lies 30 degrees west of the y axis
        let step = b"ISO-10303-21;
DATA;
#1=IFCCARTESIANPOINT((1.,0.,0.));
#2=IFCAXIS2PLACEMENT3D(#1,$,$);
#3=IFCLOCALPLACEMENT($,#2);
#4=IFCCARTESIANPOINT((15.867,23.452,0.));
#5=IFCAXIS2PLACEMENT3D(#4,$,$);
#6=IFCLOCALPLACEMENT(#3,#5);
#7=IFCSITE('g',$,'Site',$,$,#6,$,$,.ELEMENT.,$,$,$,$,$);
#8=IFCDIRECTION((-0.5,0.8660254));
#9=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#2,#8);
ENDSEC;
END-ISO-10303-21;";
        let info = placement_info(step, 1.0);
        assert_eq!(info[0], (SITE_PLACEMENT_KEY.to_string(), "16.867, 23.452, 0".to_string()));
        assert_eq!(info[1], (TRUE_NORTH_KEY.to_string(), "30.0000".to_string()));
        // a file in millimetres: the offsets are told in metres
        assert_eq!(placement_info(step, 0.001)[0].1, "0.016867, 0.023452, 0");
        let rotated = std::str::from_utf8(step).unwrap().replace("#2=IFCAXIS2PLACEMENT3D(#1,$,$);",
            "#10=IFCDIRECTION((0.,1.,0.));\n#11=IFCDIRECTION((0.,0.,1.));\n#2=IFCAXIS2PLACEMENT3D(#1,#11,#10);");
        let rotated_info = placement_info(rotated.as_bytes(), 1.0);
        let xyz: Vec<f64> = rotated_info[0].1.split(", ").map(|part| part.parse().unwrap()).collect();
        assert!((xyz[0] + 22.452).abs() < 1e-8 && (xyz[1] - 15.867).abs() < 1e-8);
        assert!(placement_info(b"ISO-10303-21;\nDATA;\nENDSEC;", 1.0).is_empty());
    }

    #[test]
    fn steel_materials_follow_the_profile_type_and_allow_an_occurrence_override() {
        let step = b"ISO-10303-21;
DATA;
#1=IFCMATERIAL('S355J2',$,$);
#2=IFCMATERIALPROFILE($,$,#1,$,$,$);
#3=IFCMATERIALPROFILESET($,$,(#2),$);
#4=IFCMATERIALPROFILESETUSAGE(#3,$,$);
#5=IFCRELASSOCIATESMATERIAL('a',$,$,$,(#80),#4);
#6=IFCRELDEFINESBYTYPE('b',$,$,$,(#70,#71),#80);
#7=IFCMATERIAL('S235',$,$);
#8=IFCRELASSOCIATESMATERIAL('c',$,$,$,(#71),#7);
ENDSEC;
END-ISO-10303-21;";
        let materials = element_properties(step, 1.0);
        assert_eq!(materials.names[&70], "S355J2");
        assert_eq!(materials.names[&71], "S235");
    }

    #[test]
    fn what_a_type_says_its_elements_say_unless_they_say_otherwise() {
        // a wall type of two layers that is external; the second wall has a material and a
        // property set of its own; a window of a frame and glazing
        let step = b"ISO-10303-21;
DATA;
#1=IFCMATERIAL('Brick',$,$);
#2=IFCMATERIAL('Wool',$,$);
#3=IFCMATERIALLAYER(#1,100.,$,$,$,$,$);
#4=IFCMATERIALLAYER(#2,140.,$,$,$,$,$);
#5=IFCMATERIALLAYERSET((#3,#4),'Outer 240',$);
#6=IFCRELASSOCIATESMATERIAL('a',$,$,$,(#80),#5);
#7=IFCRELDEFINESBYTYPE('b',$,$,$,(#70,#71),#80);
#8=IFCRELASSOCIATESMATERIAL('c',$,$,$,(#71),#1);
#9=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$);
#10=IFCPROPERTYSET('d',$,'Pset_WallCommon',$,(#9));
#11=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.F.),$);
#12=IFCPROPERTYSET('e',$,'Pset_WallCommon',$,(#11));
#13=IFCRELDEFINESBYPROPERTIES('f',$,$,$,(#71),#12);
#20=IFCMATERIALCONSTITUENT('Frame',$,#1,$,$);
#21=IFCMATERIALCONSTITUENT('Glazing',$,#2,$,$);
#22=IFCMATERIALCONSTITUENTSET('Window',$,(#20,#21));
#23=IFCRELASSOCIATESMATERIAL('g',$,$,$,(#72),#22);
#80=IFCWALLTYPE('h',$,'Outer 240',$,$,(#10),$,$,$,.STANDARD.);
ENDSEC;
END-ISO-10303-21;";
        let read = element_properties(step, 0.001);
        assert_eq!(read.layers[&70], (Some("Outer 240".to_string()), vec![("Brick".to_string(), 0.1), ("Wool".to_string(), 0.14)]));
        assert_eq!(read.external.get(&70), Some(&true));
        assert!(!read.layers.contains_key(&71) && read.names[&71] == "Brick");
        assert_eq!(read.external.get(&71), Some(&false));
        assert_eq!(read.names[&72], "Brick, Wool");
    }

    #[test]
    fn imports_exported_mesh_with_units_colors_and_element_identity() {
        let source = Source::Bytes { name: "box.IFC".into(), data: Arc::new(exported_box()) };
        let model = crate::loaders::load_with(&source, &Progress::default()).expect("IFC import");
        assert_eq!(model.format, "IFC");
        assert!(!model.source_y_up);
        assert_eq!(model.triangle_count(), 12);
        for (got, expected) in model.bounds.size().into_iter().zip([2., 3., 4.]) {
            assert!((got - expected).abs() < 0.001, "size {:?}", model.bounds.size());
        }
        assert!(model.props.values().any(|p| p.contains("GlobalId") && p.contains("IfcType")));
        assert!(model.layers.iter().any(|l| l.colors.as_ref().is_some_and(|c| c.iter().any(|v| v[0] > v[1]))));
        // the anchor the loader subtracted is kept as the model's origin, for combining
        let anchor = model.origins[0].anchor.expect("an IFC keeps its anchor");
        let text = format!("{}, {}, {}", anchor.x, anchor.y, anchor.z);
        assert!(model.project.info.iter().any(|(k, v)| k == "IFC world origin (metres)" && *v == text), "{text}");
        assert!(crate::loaders::supported_extensions().contains(&"ifc"));
    }

    #[test]
    fn converts_ifc_millimetres_to_metres() {
        let text = String::from_utf8(exported_box()).unwrap().replace(
            "IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)", "IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)",
        );
        let source = Source::Bytes { name: "millimetres.ifc".into(), data: Arc::new(text.into_bytes()) };
        let model = crate::loaders::load_with(&source, &Progress::default()).expect("IFC millimetres");
        for (got, expected) in model.bounds.size().into_iter().zip([0.002, 0.003, 0.004]) {
            assert!((got - expected).abs() < 0.00001, "size {:?}", model.bounds.size());
        }
    }

    #[test]
    fn opens_the_ifc_inside_an_ifczip() {
        let mut zipped = std::io::Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut zipped);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("readme.txt", options).unwrap();
        std::io::Write::write_all(&mut writer, b"not the model").unwrap();
        writer.start_file("model/box.ifc", options).unwrap();
        std::io::Write::write_all(&mut writer, &exported_box()).unwrap();
        writer.finish().unwrap();
        let source = Source::Bytes { name: "box.IFCZIP".into(), data: Arc::new(zipped.into_inner()) };
        let model = crate::loaders::load_with(&source, &Progress::default()).expect("ifcZIP import");
        assert_eq!(model.format, "IFC");
        assert_eq!(model.triangle_count(), 12);
        assert!(crate::loaders::supported_extensions().contains(&"ifczip"));
        let mut no_ifc = std::io::Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut no_ifc);
        writer.start_file("readme.txt", options).unwrap();
        writer.finish().unwrap();
        let source = Source::Bytes { name: "empty.ifczip".into(), data: Arc::new(no_ifc.into_inner()) };
        assert!(IfcLoader.load(&source).unwrap_err().contains("no .ifc file"));
    }

    #[test]
    fn rejects_non_ifc_data() {
        let source = Source::Bytes { name: "wrong.ifc".into(), data: Arc::new(b"not IFC".to_vec()) };
        assert!(IfcLoader.load(&source).unwrap_err().contains("STEP file"));
    }

    #[test]
    fn hides_spaces_without_hiding_physical_elements_on_the_same_presentation_layer() {
        let data = include_bytes!("../../../../test-models/ifc-shared-space-layer.ifc");
        let source = Source::Bytes { name: "shared-space-layer.ifc".into(), data: Arc::new(data.to_vec()) };
        let loaded = IfcLoader.load_with(&source, &Progress::default()).expect("IFC wall and room");
        assert_eq!(loaded.layers.len(), 2);
        let wall = loaded.layers.iter().find(|layer| !layer.hidden).expect("visible physical wall");
        let room = loaded.layers.iter().find(|layer| layer.hidden).expect("hidden room volume");
        assert_eq!(wall.name, "Shared");
        assert_eq!(room.name, "Spaces: Shared");
        assert_eq!(wall.triangle_count(), 12);
        assert_eq!(room.triangle_count(), 12);
        assert!(wall.props.iter().any(|(id, props)| *id == 16 && props.contains("IfcWall")));
        assert!(room.props.iter().any(|(id, props)| *id == 17 && props.contains("IfcSpace")));
        assert_eq!(wall.positions, room.positions);
        assert!(loaded.project.info.iter().any(|(key, value)| key == "IFC hidden space/zone elements" && value == "1"));
    }

    /// Volume enclosed by a closed triangle list (divergence theorem).
    fn enclosed_volume(layer: &Layer) -> f64 {
        let p = |i: u32| std::array::from_fn::<f64, 3, _>(|k| layer.positions[3 * i as usize + k] as f64);
        layer.indices.chunks_exact(3).map(|t| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        }).sum::<f64>() / 6.0
    }

    #[test]
    fn classification_properties_resolve_shared_sets_in_either_step_order() {
        let data = b"ISO-10303-21;
HEADER;
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCRELDEFINESBYPROPERTIES('0YvctVUKr0kugbFTf53O9N',$,$,$,(#11,#12),#2);
#2=IFCPROPERTYSET('0YvctVUKr0kugbFTf53O9M',$,'Pset_WallCommon',$,(#3));
#3=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.F.),$);
#4=IFCSLAB('0YvctVUKr0kugbFTf53O9B',$,$,$,$,$,$,$,.BASESLAB.);
ENDSEC;
END-ISO-10303-21;";
        let props = super::element_properties(data, 1.0);
        assert_eq!(props.external.get(&11), Some(&false));
        assert_eq!(props.external.get(&12), Some(&false));
        assert_eq!(props.slab_type[&4], "BASESLAB");
        assert!(!props.external.contains_key(&4));
    }

    #[test]
    fn hides_opening_volumes_while_their_voids_stay_cut_from_the_host() {
        // Issue #29: openings drew as IfcLite's translucent red overlay on top of their walls.
        let data = include_bytes!("../../../../test-models/ifc-wall-opening.ifc");
        let source = Source::Bytes { name: "wall-opening.ifc".into(), data: Arc::new(data.to_vec()) };
        let loaded = IfcLoader.load_with(&source, &Progress::default()).expect("IFC wall with opening");
        assert_eq!(loaded.layers.len(), 2);
        let wall = loaded.layers.iter().find(|layer| !layer.hidden).expect("visible physical wall");
        let opening = loaded.layers.iter().find(|layer| layer.hidden).expect("hidden opening volume");
        assert_eq!(wall.name, "Shared");
        assert_eq!(opening.name, "Openings: Shared");
        assert!(wall.props.iter().any(|(id, props)| *id == 16 && props.contains("IfcWall")));
        assert!(opening.props.iter().any(|(id, props)| *id == 24 && props.contains("IfcOpeningElement")));
        // 4 x 0.2 x 3 m wall minus the 1 x 0.2 x 2 m hole; the 1 x 0.4 x 2 m opening itself stays whole.
        assert!((enclosed_volume(wall) - 2.0).abs() < 1e-3, "wall volume {}", enclosed_volume(wall));
        assert!((enclosed_volume(opening) - 0.8).abs() < 1e-3, "opening volume {}", enclosed_volume(opening));
        assert!(loaded.project.info.iter().any(|(key, value)| key == "IFC hidden opening/virtual elements" && value == "1"));
    }

    #[test]
    fn space_only_files_start_visible_instead_of_opening_a_blank_scene() {
        let text = include_str!("../../../../test-models/ifc-shared-space-layer.ifc")
            .lines().filter(|line| !line.starts_with("#16=IFCWALL(")).collect::<Vec<_>>().join("\n");
        let source = Source::Bytes { name: "spaces-only.ifc".into(), data: Arc::new(text.into_bytes()) };
        let loaded = IfcLoader.load_with(&source, &Progress::default()).expect("space-only IFC");
        assert_eq!(loaded.layers.len(), 1);
        assert!(!loaded.layers[0].hidden);
        assert_eq!(loaded.layers[0].triangle_count(), 12);
        assert!(loaded.layers[0].props.iter().any(|(id, _)| *id == 17));
        assert!(loaded.project.info.iter().any(|(key,value)| key == "IFC hidden space/zone elements" && value == "0"));
    }

    #[test]
    fn tessellates_an_extruded_wall_at_its_ifc_placement() {
        // Independent SPF fixture: a 2 x 3 rectangle extruded 4 m at (10,20,30).
        // This exercises IfcLite's solid/placement path, beyond our own tessellated export.
        let data = br#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');
FILE_NAME('wall.ifc','2026-10-29T00:00:00',('OpenAEC'),('OpenAEC'),'test','test','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCDIRECTION((0.,0.,1.));
#3=IFCDIRECTION((1.,0.,0.));
#4=IFCAXIS2PLACEMENT3D(#1,#2,#3);
#5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);
#6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#7=IFCUNITASSIGNMENT((#6));
#8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Test',$,$,$,$,(#5),#7);
#9=IFCCARTESIANPOINT((10.,20.,30.));
#10=IFCAXIS2PLACEMENT3D(#9,#2,#3);
#11=IFCLOCALPLACEMENT($,#10);
#12=IFCCARTESIANPOINT((0.,0.));
#13=IFCAXIS2PLACEMENT2D(#12,$);
#14=IFCRECTANGLEPROFILEDEF(.AREA.,'Rectangle',#13,2.,3.);
#15=IFCEXTRUDEDAREASOLID(#14,#4,#2,4.);
#16=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#15));
#17=IFCPRODUCTDEFINITIONSHAPE($,$,(#16));
#18=IFCWALL('1YvctVUKr0kugbFTf53O9L',$,'Extruded wall',$,$,#11,#17,$,.NOTDEFINED.);
ENDSEC;
END-ISO-10303-21;"#;
        let source = Source::Bytes { name: "wall.ifc".into(), data: Arc::new(data.to_vec()) };
        let model = crate::loaders::load_with(&source, &Progress::default()).expect("IFC extrusion");
        assert!(model.triangle_count() >= 12);
        for (got, expected) in model.bounds.min.into_iter().zip([9., 18.5, 30.]) {
            assert!((got - expected).abs() < 0.001, "bounds {:?}", model.bounds);
        }
        for (got, expected) in model.bounds.max.into_iter().zip([11., 21.5, 34.]) {
            assert!((got - expected).abs() < 0.001, "bounds {:?}", model.bounds);
        }
        let props = model.props.get(&18).expect("pickable IFC wall");
        assert!(props.contains("Extruded wall") && props.contains("IfcWall"), "{props}");
    }

    /// `count` walls of 1 x 0.2 x 3 m, one every 2 m, each with a mark of its own.
    fn row_of_walls(count: usize) -> Vec<u8> {
        let mut step = String::from("ISO-10303-21;
HEADER;
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCCARTESIANPOINT((0.,0.,0.));
#4=IFCAXIS2PLACEMENT3D(#1,$,$);
#2=IFCDIRECTION((0.,0.,1.));
#5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);
#6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#7=IFCUNITASSIGNMENT((#6));
#8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Row',$,$,$,$,(#5),#7);
#9=IFCCARTESIANPOINT((0.,0.));
#10=IFCAXIS2PLACEMENT2D(#9,$);
#11=IFCRECTANGLEPROFILEDEF(.AREA.,$,#10,1.,0.2);
#12=IFCEXTRUDEDAREASOLID(#11,#4,#2,3.);
#13=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#12));
#14=IFCPRODUCTDEFINITIONSHAPE($,$,(#13));
#15=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$);
#16=IFCPROPERTYSET('0set',$,'Pset_WallCommon',$,(#15));
");
        for k in 0..count {
            let id = 100 + 10 * k;
            step += &format!("#{id}=IFCCARTESIANPOINT(({}.,0.,0.));\n#{}=IFCAXIS2PLACEMENT3D(#{id},$,$);\n#{}=IFCLOCALPLACEMENT($,#{});\n#{}=IFCWALL('wall{k:018}',$,'W{k}',$,$,#{},#14,'{k}',.NOTDEFINED.);\n#{}=IFCRELDEFINESBYPROPERTIES('rel{k:019}',$,$,$,(#{}),#16);\n",
                2 * k, id + 1, id + 2, id + 1, id + 3, id + 2, id + 4, id + 3);
        }
        (step + "ENDSEC;\nEND-ISO-10303-21;\n").into_bytes()
    }

    #[test]
    fn more_elements_than_a_batch_come_in_whole_and_in_the_order_of_the_file() {
        let count = 2 * BATCH + 100;
        let source = Source::Bytes { name: "row.ifc".into(), data: Arc::new(row_of_walls(count)) };
        let progress = Progress::default();
        let loaded = IfcLoader.load_with(&source, &progress).expect("the walls");
        assert_eq!(progress.part(), Some(1.0), "the bar goes with the elements");
        let [layer] = &loaded.layers[..] else { panic!("{} layers", loaded.layers.len()) };
        assert_eq!(layer.elements.len(), count);
        assert_eq!(layer.triangle_count(), 12 * count);
        assert_eq!(layer.props.len(), count);
        let anchor = loaded.origin.unwrap().x as f32;
        for (k, ((id, first, _), (of, props))) in layer.elements.iter().zip(&layer.props).enumerate() {
            assert_eq!((*id, *of), (103 + 10 * k as u64, 103 + 10 * k as u64));
            assert!(props.contains(&format!("\"W{k}\"")) && props.contains("\"IsExternal\":\"true\""), "{props}");
            // the triangles of the range are its own: within half a metre of where it stands
            let corner = layer.indices[*first as usize] as usize;
            let x = layer.positions[3 * corner] + anchor;
            assert!((x - 2.0 * k as f32).abs() < 0.51, "element {k} at {x}");
        }
    }

    #[test]
    fn a_cancelled_file_gives_no_part_of_it() {
        let source = Source::Bytes { name: "row.ifc".into(), data: Arc::new(row_of_walls(10)) };
        let progress = Progress::default();
        assert!(progress.cancel());
        assert_eq!(IfcLoader.load_with(&source, &progress).err().as_deref(), Some(crate::loaders::CANCELLED));
    }

    /// A building placed 10 m up its site with two storeys: the ground floor without an
    /// `Elevation` (so its placement's 0 counts) and the first floor at 3 with a wall standing on
    /// it, 3 high, and a grid placed 1 m east of the building: axes 1 and 2 at its x = 0 and 4
    /// (polylines from y = -1 to 6), axis A at its y = 0 (a line trimmed by parameters, x = -1 to
    /// 5), and the same grid again on the first floor, as Revit writes one per storey. Lengths are
    /// given in `unit` (`$` metres, `.MILLI.` millimetres) times `scale`.
    fn storeys_ifc(unit: &str, scale: f64) -> Vec<u8> {
        let l = |v: f64| format!("{:.1}", v * scale);
        format!(
            r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');
FILE_NAME('storeys.ifc','2026-11-07T00:00:00',('OpenAEC'),('OpenAEC'),'test','test','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCDIRECTION((0.,0.,1.));
#3=IFCDIRECTION((1.,0.,0.));
#4=IFCAXIS2PLACEMENT3D(#1,#2,#3);
#5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);
#6=IFCSIUNIT(*,.LENGTHUNIT.,{unit},.METRE.);
#7=IFCUNITASSIGNMENT((#6));
#8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Storeys',$,$,$,$,(#5),#7);
#30=IFCLOCALPLACEMENT($,#4);
#31=IFCSITE('2YvctVUKr0kugbFTf53O9L',$,'Site',$,$,#30,$,$,.ELEMENT.,$,$,$,$,$);
#32=IFCCARTESIANPOINT((0.,0.,{building}));
#33=IFCAXIS2PLACEMENT3D(#32,$,$);
#34=IFCLOCALPLACEMENT(#30,#33);
#35=IFCBUILDING('3YvctVUKr0kugbFTf53O9L',$,'Building',$,$,#34,$,$,.ELEMENT.,$,$,$);
#36=IFCLOCALPLACEMENT(#34,#4);
#37=IFCBUILDINGSTOREY('4YvctVUKr0kugbFTf53O9L',$,'00 Begane grond',$,$,#36,$,$,.ELEMENT.,$);
#38=IFCCARTESIANPOINT((0.,0.,{first}));
#39=IFCAXIS2PLACEMENT3D(#38,$,$);
#40=IFCLOCALPLACEMENT(#34,#39);
#41=IFCBUILDINGSTOREY('5YvctVUKr0kugbFTf53O9L',$,'01 Eerste verdieping \X2\00E9\X0\',$,$,#40,$,$,.ELEMENT.,{first});
#42=IFCRELAGGREGATES('6YvctVUKr0kugbFTf53O9L',$,$,$,#8,(#31));
#43=IFCRELAGGREGATES('7YvctVUKr0kugbFTf53O9L',$,$,$,#31,(#35));
#44=IFCRELAGGREGATES('8YvctVUKr0kugbFTf53O9L',$,$,$,#35,(#41,#37));
#9=IFCLOCALPLACEMENT(#40,#4);
#10=IFCCARTESIANPOINT((0.,0.));
#11=IFCAXIS2PLACEMENT2D(#10,$);
#12=IFCRECTANGLEPROFILEDEF(.AREA.,'Wall',#11,{length},{thickness});
#13=IFCEXTRUDEDAREASOLID(#12,#4,#2,{height});
#14=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#13));
#15=IFCPRODUCTDEFINITIONSHAPE($,$,(#14));
#16=IFCWALL('1YvctVUKr0kugbFTf53O9L',$,'Wall',$,$,#9,#15,$,.NOTDEFINED.);
#45=IFCRELCONTAINEDINSPATIALSTRUCTURE('9YvctVUKr0kugbFTf53O9L',$,$,$,(#16),#41);
#50=IFCCARTESIANPOINT(({one},0.,0.));
#51=IFCAXIS2PLACEMENT3D(#50,$,$);
#52=IFCLOCALPLACEMENT(#34,#51);
#53=IFCCARTESIANPOINT((0.,{minus_one}));
#54=IFCCARTESIANPOINT((0.,{six}));
#55=IFCPOLYLINE((#53,#54));
#56=IFCCARTESIANPOINT(({four},{minus_one}));
#57=IFCCARTESIANPOINT(({four},{six}));
#58=IFCPOLYLINE((#56,#57));
#59=IFCCARTESIANPOINT((0.,0.));
#60=IFCDIRECTION((2.,0.));
#61=IFCVECTOR(#60,{one});
#62=IFCLINE(#59,#61);
#63=IFCTRIMMEDCURVE(#62,(IFCPARAMETERVALUE(-1.)),(IFCPARAMETERVALUE(5.)),.T.,.PARAMETER.);
#64=IFCGRIDAXIS('1',#55,.T.);
#65=IFCGRIDAXIS('2',#58,.T.);
#66=IFCGRIDAXIS('A',#63,.T.);
#67=IFCGRID('AYvctVUKr0kugbFTf53O9L',$,'Grid',$,$,#52,$,(#64,#65),(#66),$,.RECTANGULAR.);
#68=IFCLOCALPLACEMENT(#40,#51);
#69=IFCGRID('BYvctVUKr0kugbFTf53O9L',$,'Grid',$,$,#68,$,(#64,#65),(#66),$,.RECTANGULAR.);
ENDSEC;
END-ISO-10303-21;"#,
            building = l(10.0),
            first = l(3.0),
            one = l(1.0),
            minus_one = l(-1.0),
            four = l(4.0),
            six = l(6.0),
            length = l(4.0),
            thickness = l(0.2),
            height = l(3.0),
        )
        .into_bytes()
    }

    fn load_bytes(name: &str, data: Vec<u8>) -> crate::model::Model {
        let source = Source::Bytes { name: name.into(), data: Arc::new(data) };
        crate::loaders::load_with(&source, &Progress::default()).expect("IFC import")
    }

    fn assert_levels(model: &crate::model::Model, expected: &[(&str, f32)]) {
        let got = &model.project.levels;
        assert_eq!(got.len(), expected.len(), "{got:?}");
        for ((name, z), (want_name, want_z)) in got.iter().zip(expected) {
            assert_eq!(name, want_name, "{got:?}");
            assert!((z - want_z).abs() < 0.001, "{got:?}");
        }
    }

    /// A window of 1.2 x 1.5 m, 0.1 deep, in a wall that runs at 30 degrees, 0.9 m above the
    /// first floor at 3 m.
    const WINDOW_IN_A_TURNED_WALL: &str = "ISO-10303-21;
HEADER;FILE_DESCRIPTION((''),'2;1');FILE_NAME('','',(''),(''),'','','');FILE_SCHEMA(('IFC4'));ENDSEC;
DATA;
#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCDIRECTION((0.,0.,1.));
#3=IFCDIRECTION((1.,0.,0.));
#4=IFCAXIS2PLACEMENT3D(#1,#2,#3);
#5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);
#6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#7=IFCUNITASSIGNMENT((#6));
#8=IFCPROJECT('0project',$,'Frames',$,$,$,$,(#5),#7);
#9=IFCLOCALPLACEMENT($,#4);
#10=IFCBUILDINGSTOREY('0storey',$,'01 Eerste verdieping',$,$,#9,$,$,.ELEMENT.,3.);
#20=IFCCARTESIANPOINT((5.,2.,3.9));
#21=IFCDIRECTION((0.8660254037844387,0.5,0.));
#22=IFCAXIS2PLACEMENT3D(#20,#2,#21);
#23=IFCLOCALPLACEMENT($,#22);
#24=IFCCARTESIANPOINT((0.6,0.05));
#25=IFCAXIS2PLACEMENT2D(#24,$);
#26=IFCRECTANGLEPROFILEDEF(.AREA.,'Frame',#25,1.2,0.1);
#27=IFCEXTRUDEDAREASOLID(#26,#4,#2,1.5);
#28=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#27));
#29=IFCPRODUCTDEFINITIONSHAPE($,$,(#28));
#30=IFCWINDOW('0window',$,'Kozijn A',$,$,#23,#29,$,1.5,1.2,.WINDOW.,$,$);
#31=IFCRELCONTAINEDINSPATIALSTRUCTURE('0contained',$,$,$,(#30),#10);
#40=IFCPROPERTYSINGLEVALUE('Reference',$,IFCIDENTIFIER('K01'),$);
#41=IFCPROPERTYSET('0pset',$,'Pset_WindowCommon',$,(#40));
#42=IFCRELDEFINESBYPROPERTIES('0defines',$,$,$,(#30),#41);
ENDSEC;
END-ISO-10303-21;
";

    #[test]
    fn a_window_of_the_file_is_a_frame_in_the_plane_of_its_wall() {
        let model = load_bytes("frames.ifc", WINDOW_IN_A_TURNED_WALL.as_bytes().to_vec());
        let props: serde_json::Value = serde_json::from_str(&model.props[&30]).unwrap();
        assert_eq!(props["IfcType"], "IfcWindow");
        assert_eq!(props["Overall width (m)"], "1.2");
        assert_eq!(props["Overall height (m)"], "1.5");
        assert_eq!(props["level"], "01 Eerste verdieping");
        assert_eq!(props["Pset_WindowCommon.Reference"], "K01");
        // Its box along the model's axes is 1.09 wide and 0.69 deep; the frame is not.
        let size = model.element_bounds(30).unwrap().size();
        assert!((size[0] - 1.2).abs() > 0.1, "{size:?}");
        let frame = model.frame_candidate(30, None).expect("a frame");
        assert!((frame.width - 1.2).abs() < 1e-3, "{frame:?}");
        assert!((frame.depth - 0.1).abs() < 1e-3, "{frame:?}");
        assert!((frame.height - 1.5).abs() < 1e-3, "{frame:?}");
        assert!((frame.rotation_degrees() - 30.0).abs() < 0.05, "{frame:?}");
        let (level, sill) = frame.on_level(&model.project.levels, 0.05).expect("a level under it");
        assert_eq!(level, "01 Eerste verdieping");
        assert!((sill - 0.9).abs() < 1e-3, "{sill}");
    }

    #[test]
    fn reads_building_storeys_as_levels_in_the_frame_of_the_meshes() {
        let model = load_bytes("storeys.ifc", storeys_ifc("$", 1.0));
        // the building's 10 m counts; the wall stands on the first floor
        assert_levels(&model, &[("00 Begane grond", 10.0), ("01 Eerste verdieping é", 13.0)]);
        assert!((model.bounds.min[2] - 13.0).abs() < 0.001, "{:?}", model.bounds);
    }

    #[test]
    fn reads_storey_elevations_in_millimetre_files_as_metres() {
        let model = load_bytes("storeys-mm.ifc", storeys_ifc(".MILLI.", 1000.0));
        assert_levels(&model, &[("00 Begane grond", 10.0), ("01 Eerste verdieping é", 13.0)]);
    }

    /// Grids are shown at the level nearest the building's zero (peil 0), as Revit's are.
    #[test]
    fn reads_grids_at_the_level_of_the_buildings_zero_in_metres_and_millimetres() {
        for (name, unit, scale) in [("grids.ifc", "$", 1.0), ("grids-mm.ifc", ".MILLI.", 1000.0)] {
            let model = load_bytes(name, storeys_ifc(unit, scale));
            let grids = &model.project.grids;
            let names: Vec<&str> = grids.iter().map(|g| g.name.as_str()).collect();
            assert_eq!(names, ["1", "2", "A"], "{name}: the first floor's copy is the same grid");
            let close = |p: [f32; 3], q: [f32; 3]| p.iter().zip(q).all(|(a, b)| (a - b).abs() < 0.001);
            let ends = |i: usize| (grids[i].a, grids[i].b);
            assert!(close(ends(0).0, [1.0, -1.0, 10.0]) && close(ends(0).1, [1.0, 6.0, 10.0]), "{name}: {grids:?}");
            assert!(close(ends(1).0, [5.0, -1.0, 10.0]) && close(ends(1).1, [5.0, 6.0, 10.0]), "{name}: {grids:?}");
            assert!(close(ends(2).0, [0.0, 0.0, 10.0]) && close(ends(2).1, [6.0, 0.0, 10.0]), "{name}: {grids:?}");
        }
    }

    #[test]
    fn levels_saved_as_ifc_read_back_as_the_same_levels() {
        let positions = vec![0.,0.,3., 2.,0.,3., 2.,3.,3., 0.,3.,3., 0.,0.,6., 2.,0.,6., 2.,3.,6., 0.,3.,6.];
        let indices = vec![0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let layer = Layer { name: "Box".into(), positions, indices, ..Layer::default() };
        let mut model = Model::new("levels.skp".into(), "SketchUp", vec![layer]);
        model.project.levels = vec![("Level 0".into(), 0.0), ("Level 1".into(), 3.0), ("Roof".into(), 6.5)];
        let document = crate::document::Document::from_model(&model);
        let bytes = crate::export::to_bytes(&model, &document, "levels.ifc").unwrap();
        let model = load_bytes("levels.ifc", bytes);
        assert_levels(&model, &[("Level 0", 0.0), ("Level 1", 3.0), ("Roof", 6.5)]);
    }

    #[test]
    fn damaged_files_do_not_panic() {
        crate::loaders::damage::assert_robust("IFC", &exported_box(), |bytes| {
            let source = Source::Bytes { name: "box.ifc".into(), data: Arc::new(bytes.to_vec()) };
            let _ = IfcLoader.load_with(&source, &Progress::default());
        });
    }
}

