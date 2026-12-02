//! Autodesk Inventor parts (`.ipt`) and assemblies (`.iam`) via the OpenAEC Inventor reader
//! ([inventor-dll](https://github.com/OpenAEC-Foundation/inventor-dll)). A part is its exact
//! geometry (B-rep) tessellated: one layer per body. An assembly is the picture Inventor saved
//! in the file (its display cache: one layer, one element per saved mesh) or, when it has none,
//! its part files read from the folders around it and put where the assembly places them: one
//! layer per part file, each placed part an element with its occurrence name, its file and the
//! iProperties of the part. Colours are the ones faces have of their own and the ones the name
//! of an appearance tells; the appearance library of the file is not read. The iProperties are
//! the element properties and the project information; faces and parts that could not be shown
//! are counted there. Millimetres become metres; Inventor's Y up becomes Z up.

use super::{Loaded, Loader, Phase, Progress, Source, DEFAULT_COLOR};
use crate::model::{Layer, ProjectData};
use inventor_read::{Document, DocumentKind, Mesh, MeshSource, Options, Scene};
use serde_json::{Map, Value};

pub struct InventorLoader;

impl Loader for InventorLoader {
    fn name(&self) -> &'static str {
        "Inventor"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["ipt", "iam"]
    }

    fn source_y_up(&self) -> bool {
        true
    }

    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }

    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let doc = Document::from_bytes(source.read()?.into_owned()).map_err(|e| format!("{}: {e}", source.name()))?;
        progress.set(Phase::Convert);
        let scene = scene(&doc, source).map_err(|e| format!("{}: {e}", source.name()))?;
        convert(&doc, scene, &source.stem())
    }
}

/// The meshes of the document; the part files of an assembly without a saved picture are looked
/// for around the assembly (a file that was opened from bytes has no folder to look in).
fn scene(doc: &Document, source: &Source) -> Result<Scene, inventor_read::Error> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut locator = source.path().map(inventor_read::locate::Locator::new);
        doc.scene_with_parts(&Options::default(), &mut |file| locator.as_mut()?.read(file))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = source;
        doc.scene_with_parts(&Options::default(), &mut |_| None)
    }
}

/// The iProperties of the document as a flat JSON object, for the element properties.
fn iproperties(doc: &Document) -> Map<String, Value> {
    let mut props = Map::new();
    props.insert("Inventor document".into(), kind(doc).into());
    for (label, value) in doc.iproperties.rows() {
        props.insert(label.into(), value.into());
    }
    props
}

fn kind(doc: &Document) -> &'static str {
    match doc.kind {
        DocumentKind::Part if doc.sheet_metal => "Sheet metal part",
        k => k.name(),
    }
}

fn convert(doc: &Document, scene: Scene, stem: &str) -> Result<Loaded, String> {
    let mut project = ProjectData::default();
    project.info.push(("Inventor document".into(), kind(doc).into()));
    let version = doc.version();
    if let Some(v) = version.display.clone().or_else(|| version.release.map(|r| r.to_string())) {
        let build = version.build.map(|b| format!(" (build {b})")).unwrap_or_default();
        project.info.push(("Inventor version".into(), format!("{v}{build}")));
    }
    project.info.extend(doc.iproperties.rows().into_iter().map(|(k, v)| (k.to_string(), v)));
    project.info.push((
        "Inventor geometry".into(),
        match scene.source {
            MeshSource::Brep => "Exact geometry of the part, tessellated".into(),
            MeshSource::DisplayCache => "Display cache of the assembly".into(),
            MeshSource::Parts => "Part files of the assembly, tessellated and placed".into(),
        },
    ));
    if let Some(parts) = &scene.parts {
        project.info.push(("Inventor placed parts".into(), format!("{} of {} shown", parts.shown, parts.occurrences)));
    }
    if let Some(s) = scene.brep.as_ref().filter(|s| s.faces > 0) {
        project.info.push(("Inventor faces".into(), format!("{} of {} shown", s.tessellated, s.faces)));
    }
    if !doc.references.is_empty() && scene.source != MeshSource::Parts {
        let names: Vec<&str> = doc.references.iter().map(|r| inventor_read::refs::file_name(r)).collect();
        project.info.push(("Inventor referenced files".into(), names.join(", ")));
    }
    if !scene.warnings.is_empty() {
        project.info.push(("Inventor warnings".into(), scene.warnings.join("; ")));
    }

    let layers = match scene.source {
        MeshSource::Brep => bodies(scene.meshes, &iproperties(doc)),
        MeshSource::Parts => placed_parts(scene.meshes),
        MeshSource::DisplayCache => cached(scene.meshes, doc.iproperties.part_number.clone().unwrap_or_else(|| stem.to_string())),
    };
    if layers.is_empty() {
        let why = if scene.warnings.is_empty() { String::new() } else { format!(" ({})", scene.warnings.join("; ")) };
        return Err(format!("no Inventor geometry that can be shown{why}"));
    }
    Ok(Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project })
}

/// Adds a mesh to a layer in its colour (the colour of the layer when it has none) and returns
/// its first index and index count. Millimetres become metres, Y up becomes Z up.
fn add(layer: &mut Layer, mesh: &Mesh) -> (u32, u32) {
    let (base, first) = (layer.vertex_count() as u32, layer.indices.len() as u32);
    layer.positions.extend(mesh.positions.chunks_exact(3).flat_map(|v| [v[0] / 1000.0, -v[2] / 1000.0, v[1] / 1000.0]));
    layer.normals.extend(mesh.normals.chunks_exact(3).flat_map(|v| [v[0], -v[2], v[1]]));
    let [r, g, b] = mesh.color.unwrap_or(layer.color).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    layer.colors.get_or_insert_default().resize(layer.positions.len() / 3, [r, g, b, 255]);
    layer.indices.extend(mesh.indices.iter().map(|i| base + i));
    (first, mesh.indices.len() as u32)
}

/// A part: one layer and one element per body; a body with faces in several colours comes as a
/// mesh per colour.
fn bodies(meshes: Vec<Mesh>, props: &Map<String, Value>) -> Vec<Layer> {
    let mut layers: Vec<(u32, Layer)> = Vec::new();
    for mesh in meshes {
        let at = match layers.iter().position(|(body, _)| *body == mesh.body) {
            Some(at) => at,
            None => {
                let id = layers.len() as u64 + 1;
                let mut p = props.clone();
                p.insert("Name".into(), mesh.name.clone().into());
                layers.push((mesh.body, Layer { name: mesh.name.clone(), color: DEFAULT_COLOR, elements: vec![(id, 0, 0)], props: vec![(id, Value::Object(p).to_string())], ..Layer::default() }));
                layers.len() - 1
            }
        };
        let layer = &mut layers[at].1;
        let (_, count) = add(layer, &mesh);
        layer.elements[0].2 += count;
    }
    layers.into_iter().map(|(_, layer)| layer).filter(|l| !l.indices.is_empty()).collect()
}

/// An assembly from its part files: one layer per part file, each placed part one element (its
/// bodies and colours together) with its occurrence name, its file and the part's iProperties.
fn placed_parts(meshes: Vec<Mesh>) -> Vec<Layer> {
    let mut layers: Vec<Layer> = Vec::new();
    for mesh in meshes {
        let file = mesh.part.as_deref().unwrap_or("Assembly");
        let name = file.rsplit_once('.').map_or(file, |f| f.0);
        let layer = match layers.iter().position(|l| l.name == name) {
            Some(k) => &mut layers[k],
            None => {
                layers.push(Layer { name: name.to_string(), color: DEFAULT_COLOR, ..Layer::default() });
                layers.last_mut().expect("just added")
            }
        };
        let (first, count) = add(layer, &mesh);
        // the next body or colour of the same placed part goes on in the same element
        let id = u64::from(mesh.instance.unwrap_or(0)) + 1;
        match layer.elements.last_mut() {
            Some(last) if last.0 == id => last.2 += count,
            _ => {
                let mut p = Map::new();
                p.insert("Name".into(), mesh.name.clone().into());
                p.insert("Part file".into(), file.into());
                for (label, value) in &mesh.properties {
                    p.insert((*label).into(), value.clone().into());
                }
                layer.elements.push((id, first, count));
                layer.props.push((id, Value::Object(p).to_string()));
            }
        }
    }
    layers.retain(|l| !l.indices.is_empty());
    layers
}

/// An assembly from its display cache: the saved meshes in one layer, each mesh an element.
fn cached(meshes: Vec<Mesh>, name: String) -> Vec<Layer> {
    let mut layer = Layer { name, color: DEFAULT_COLOR, ..Layer::default() };
    for (k, mesh) in meshes.iter().enumerate() {
        let id = k as u64 + 1;
        let (first, count) = add(&mut layer, mesh);
        if count == 0 {
            continue;
        }
        layer.elements.push((id, first, count));
        let mut p = Map::new();
        p.insert("Name".into(), mesh.name.clone().into());
        p.insert("Assembly".into(), layer.name.clone().into());
        p.insert("Source".into(), "Inventor display cache".into());
        layer.props.push((id, Value::Object(p).to_string()));
    }
    if layer.indices.is_empty() {
        Vec::new()
    } else {
        vec![layer]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loaders::load_with;
    use inventor_read::synth::{self, Cache, Ending, Solid};
    use std::sync::Arc;

    fn bytes(name: &str, data: Vec<u8>) -> Source {
        Source::Bytes { name: name.into(), data: Arc::new(data) }
    }

    #[test]
    fn opens_a_part_with_its_iproperties() {
        let source = bytes("Bracket.IPT", synth::part(&Solid::plate_with_hole(4.0, 0.5, 1.0), 2, 230, Ending::EndRecord));
        let model = load_with(&source, &Progress::default()).expect("Inventor part");
        assert_eq!(model.format, "Inventor");
        assert_eq!(model.layers.len(), 1);
        // 4 × 4 × 0.5 cm → 0.04 × 0.04 × 0.005 m
        let size = model.bounds.size();
        let mut size = [size[0], size[1], size[2]];
        size.sort_by(f32::total_cmp);
        assert!((size[2] - 0.04).abs() < 1e-6 && (size[0] - 0.005).abs() < 1e-6, "{size:?}");
        let layer = &model.layers[0];
        assert_eq!(layer.name, "Bracket-01");
        assert_eq!(layer.normals.len(), layer.positions.len());
        assert_eq!(layer.elements, vec![(1, 0, layer.indices.len() as u32)]);
        let props = model.props.values().next().expect("element properties");
        assert!(props.contains("Aluminium 6061") && props.contains("Bracket-01"), "{props}");
        let info = &model.project.info;
        assert!(info.iter().any(|(k, v)| k == "Inventor document" && v == "Part"));
        assert!(info.iter().any(|(k, v)| k == "Inventor version" && v.starts_with("2026")));
        assert!(info.iter().any(|(k, v)| k == "Material" && v == "Aluminium 6061"));
        assert!(info.iter().any(|(k, v)| k == "Inventor faces" && v == "7 of 7 shown"));
        assert!(!info.iter().any(|(k, _)| k == "Inventor warnings"));
    }

    #[test]
    fn reports_skipped_faces() {
        let mut solid = Solid::cube(1.0);
        solid.set_surface(0, synth::SurfaceSpec::Other("offset-surface"));
        let source = bytes("cube.ipt", synth::part(&solid, 1, 228, Ending::EndRecord));
        let model = load_with(&source, &Progress::default()).unwrap();
        assert_eq!(model.triangle_count(), 10);
        assert!(model.project.info.iter().any(|(k, v)| k == "Inventor warnings" && v.contains("1 faces skipped (unsupported surface: offset-surface 1)")), "{:?}", model.project.info);
    }

    #[test]
    fn opens_an_assembly_from_its_display_cache() {
        let mut cache = Cache::default();
        cache.boxed([0.0; 3], [1.0, 1.0, 1.0]).boxed([2.0, 0.0, 0.0], [3.0, 1.0, 1.0]);
        let source = bytes("frame.iam", synth::assembly(Some(&cache), &["Pin.ipt"]));
        let model = load_with(&source, &Progress::default()).expect("Inventor assembly");
        assert_eq!(model.layers.len(), 1);
        assert_eq!(model.layers[0].elements.len(), 2);
        assert_eq!(model.triangle_count(), 24);
        assert!((model.bounds.size()[0] - 0.03).abs() < 1e-6);
        assert!(model.project.info.iter().any(|(k, v)| k == "Inventor referenced files" && v == "Pin.ipt"));
    }

    #[test]
    fn an_assembly_without_display_cache_needs_its_part_files() {
        let source = bytes("old.iam", synth::assembly(None, &["Pin.ipt", "Plate.ipt"]));
        let error = load_with(&source, &Progress::default()).unwrap_err();
        assert!(error.starts_with("old.iam:"), "{error}");
    }

    #[test]
    fn placed_parts_are_elements_of_the_layer_of_their_part() {
        let triangle = |name: &str, instance: u32, color: Option<[f32; 3]>, x: f32| Mesh {
            name: name.into(),
            positions: vec![x, 0.0, 0.0, x + 1000.0, 0.0, 0.0, x, 1000.0, 0.0],
            normals: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
            indices: vec![0, 1, 2],
            color,
            part: Some("Plate.ipt".into()),
            instance: Some(instance),
            properties: vec![("Material", "Steel".to_string())],
            ..Mesh::default()
        };
        let blue = Some([0.0, 0.0, 1.0]);
        let layers = placed_parts(vec![triangle("Plate:1", 1, blue, 0.0), triangle("Plate:1", 1, None, 0.0), triangle("Sub:1/Plate:2", 2, blue, 5000.0)]);
        assert_eq!(layers.len(), 1);
        let layer = &layers[0];
        assert_eq!((layer.name.as_str(), layer.triangle_count()), ("Plate", 3));
        assert_eq!(layer.elements, vec![(2, 0, 6), (3, 6, 3)]);
        assert!(layer.props[1].1.contains(r#""Name":"Sub:1/Plate:2""#) && layer.props[1].1.contains(r#""Part file":"Plate.ipt""#) && layer.props[1].1.contains(r#""Material":"Steel""#), "{}", layer.props[1].1);
        let colors = layer.colors.as_ref().unwrap();
        let grey = DEFAULT_COLOR.map(|v| (v * 255.0).round() as u8);
        assert_eq!((colors[0], colors[3], colors.len()), ([0, 0, 255, 255], [grey[0], grey[1], grey[2], 255], 9));
        // millimetres to metres, Y up to Z up: the point (5000, 1000, 0) mm of the second plate
        assert_eq!(&layer.positions[24..27], [5.0, 0.0, 1.0]);
        assert_eq!(&layer.normals[..3], [0.0, -1.0, 0.0]);
    }
}
