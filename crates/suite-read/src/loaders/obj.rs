//! Wavefront OBJ (+ MTL diffuse colours); one layer per object/group. Y up, unless it is a mesh
//! the Pointcloud product wrote, which keeps the heights of the survey in Z. A file
//! with vertices and no faces (as scanners and photogrammetry export point clouds) is a point
//! cloud: its `v x y z [r g b]` lines become points in their colour, else coloured by height,
//! thinned out to [`MAX_POINTS`](super::pointcloud::MAX_POINTS) and moved to a local origin when
//! far from zero. Lines (`l`) are not read.

use super::pointcloud::{color_by_height, Cloud, MAX_POINTS};
use super::xyz::lines;
use super::{Loaded, Loader, Phase, Progress, DEFAULT_COLOR, Source};
use crate::model::{flat_shaded, y_up_to_z_up, Layer, ProjectData};

pub struct ObjLoader {
    /// Whether its files have Y up, as OBJ files usually do.
    pub(super) y_up: bool,
}

/// The first line of a mesh the Pointcloud product exports: its coordinates are those of the
/// survey, with Z as the height. Only that exact line counts, so other OBJ files stay as they were.
const SURVEY_HEADER: &[u8] = b"# Mesh exported by Open Pointcloud Studio";

/// Whether `source` is such a mesh.
fn survey_mesh(source: &Source) -> bool {
    use std::io::Read;
    let mut prefix = [0; SURVEY_HEADER.len() + 1];
    let bytes = match source {
        Source::Bytes { data, .. } => data.as_slice(),
        Source::File(path) => {
            if std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut prefix)).is_err() {
                return false;
            }
            &prefix[..]
        }
    };
    bytes.strip_prefix(SURVEY_HEADER).is_some_and(|tail| matches!(tail.first(), Some(b'\n' | b'\r')))
}

impl Loader for ObjLoader {
    fn reader_of(&self, source: &Source) -> Option<&'static dyn Loader> {
        survey_mesh(source).then_some(&ObjLoader { y_up: false } as &'static dyn Loader)
    }
    fn name(&self) -> &'static str {
        "OBJ"
    }

    fn featured(&self) -> Option<u8> {
        Some(4)
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["obj"]
    }

    fn source_y_up(&self) -> bool {
        self.y_up
    }

    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let layers = self.load(source)?;
        if layers.iter().any(|l| !l.indices.is_empty()) {
            return Ok(Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project: ProjectData::default() });
        }
        // no faces: the vertices are a point cloud
        progress.set(Phase::Convert);
        let data = source.read()?;
        let (layers, info) = points(&data, &source.stem(), MAX_POINTS);
        Ok(Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project: ProjectData { info, ..ProjectData::default() } })
    }

    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        let options = options();
        let (models, materials) = match source.path() {
            // as tobj::load_obj, with the material libraries checked as references
            // (`super::check_reference`): one that may not be read leaves the model grey
            Some(path) => {
                let file = std::fs::File::open(path).map_err(|e| format!("OBJ: {e}"))?;
                tobj::load_obj_buf(&mut std::io::BufReader::new(file), &options, |mtl| {
                    let mtl = path.parent().map_or_else(|| mtl.to_path_buf(), |dir| dir.join(mtl));
                    super::check_reference(path, &mtl).map_err(|_| tobj::LoadError::OpenFileFailed)?;
                    tobj::load_mtl(mtl)
                })
            }
            // bytes from the browser: no side files, so no .mtl colours
            None => {
                let data = source.read()?;
                tobj::load_obj_buf(&mut std::io::Cursor::new(data), &options, |_| Err(tobj::LoadError::OpenFileFailed))
            }
        }
        .map_err(|e| format!("OBJ: {e}"))?;
        Ok(layers(models, materials.unwrap_or_default(), self.y_up))
    }
}

/// An OBJ file's layers from its bytes and those of its material library, when there is one
/// (an OBJ handed over inside another file, such as a DICOM document).
pub fn from_bytes(obj: &[u8], mtl: Option<&[u8]>) -> Result<Vec<Layer>, String> {
    let (models, materials) = tobj::load_obj_buf(&mut std::io::Cursor::new(obj), &options(), |_| match mtl {
        Some(mtl) => tobj::load_mtl_buf(&mut std::io::Cursor::new(mtl)),
        None => Err(tobj::LoadError::OpenFileFailed),
    })
    .map_err(|e| format!("OBJ: {e}"))?;
    Ok(layers(models, materials.unwrap_or_default(), true))
}

/// Faces stay polygons: [`triangulated`] cuts them.
fn options() -> tobj::LoadOptions {
    tobj::LoadOptions { single_index: true, ignore_points: true, ignore_lines: true, ..Default::default() }
}

/// The triangles of a mesh, as indices of its vertices.
fn triangulated(mesh: &mut tobj::Mesh) -> Vec<u32> {
    // (no counts: all are triangles)
    if mesh.face_arities.is_empty() {
        return std::mem::take(&mut mesh.indices);
    }
    let mut out = Vec::with_capacity(mesh.indices.len());
    let mut at = 0;
    for &count in &mesh.face_arities {
        let Some(face) = mesh.indices.get(at..at + count as usize) else { break };
        at += face.len();
        let point = |&i: &u32| mesh.positions.get(3 * i as usize..3 * i as usize + 3).map(|p| glam::DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64));
        let Some(p) = face.iter().map(point).collect::<Option<Vec<_>>>() else { continue };
        out.extend(super::polygon::triangles(&p).into_iter().flatten().map(|k| face[k]));
    }
    out
}

/// The layers of OBJ models in the colours of their materials, Y up turned to Z up.
fn layers(models: Vec<tobj::Model>, materials: Vec<tobj::Material>, y_up: bool) -> Vec<Layer> {
    {
        models
            .into_iter()
            .map(|m| {
                let mut mesh = m.mesh;
                mesh.indices = triangulated(&mut mesh);
                let color = mesh
                    .material_id
                    .and_then(|i| materials.get(i))
                    .and_then(|mat| mat.diffuse)
                    .unwrap_or(DEFAULT_COLOR);
                // `d`: 1 is opaque
                let alpha = mesh.material_id.and_then(|i| materials.get(i)).and_then(|mat| mat.dissolve).map_or(255, |d| (d.clamp(0.0, 1.0) * 255.0).round() as u8);
                let has_normals = mesh.normals.len() == mesh.positions.len();
                let has_colors = mesh.vertex_color.len() == mesh.positions.len();
                let (positions, normals, indices, colors) = if has_normals {
                    let colors = has_colors.then(|| to_rgba8(&mesh.vertex_color));
                    (mesh.positions, mesh.normals, mesh.indices, colors)
                } else {
                    // Faceted look for files without normals, like the three.js loader
                    let (p, n, i) = flat_shaded(&mesh.positions, &mesh.indices);
                    let colors = has_colors.then(|| {
                        let c = to_rgba8(&mesh.vertex_color);
                        mesh.indices.iter().map(|&i| c[i as usize]).collect()
                    });
                    (p, n, i, colors)
                };
                let (mut positions, mut normals) = (positions, normals);
                let colors = match colors {
                    None if alpha < 255 => {
                        let [r, g, b] = color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                        Some(vec![[r, g, b, alpha]; positions.len() / 3])
                    }
                    Some(mut colors) => {
                        colors.iter_mut().for_each(|c: &mut [u8; 4]| c[3] = alpha);
                        Some(colors)
                    }
                    none => none,
                };
                // OBJ is Y up by convention (Blender, 3ds Max and most exporters)
                if y_up {
                    y_up_to_z_up(&mut positions);
                    y_up_to_z_up(&mut normals);
                }
                Layer { name: m.name, color, positions, normals, colors, indices, ..Layer::default() }
            })
            .collect()
    }
}

fn to_rgba8(rgb: &[f32]) -> Vec<[u8; 4]> {
    rgb.chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
        .map(|[r, g, b]| [r, g, b, 255])
        .collect()
}

/// The `v` lines of an OBJ file as a point cloud (Y up turned to Z up), keeping at most `max`.
fn points(data: &[u8], stem: &str, max: usize) -> (Vec<Layer>, Vec<(String, String)>) {
    let vertex = |l: &&[u8]| l.starts_with(b"v ") || l.starts_with(b"v	");
    let total = lines(data).filter(vertex).count() as u64;
    let mut cloud = Cloud::new(total, max);
    let mut colored = false;
    for line in lines(data).filter(vertex) {
        if !cloud.keep() {
            continue;
        }
        let text = std::str::from_utf8(&line[2..]).unwrap_or("");
        let v: Vec<f64> = text.split_ascii_whitespace().map_while(|w| w.parse().ok()).collect();
        if v.len() < 3 {
            continue;
        }
        // `v x y z r g b`: colours 0..1 (or 0..255)
        let color = if v.len() >= 6 {
            colored = true;
            let scale = if v[3..6].iter().any(|&c| c > 1.0) { 1.0 } else { 255.0 };
            [v[3], v[4], v[5]].map(|c| (c * scale).round().clamp(0.0, 255.0) as u8)
        } else {
            [0; 3]
        };
        let layer = cloud.layer(0, || Layer { name: stem.to_string(), color: [0.80, 0.80, 0.82], ..Layer::default() });
        cloud.push(layer, [v[0], -v[2], v[1]], color);
    }
    let mut info = cloud.info("OBJ", total);
    let mut layers = cloud.into_layers(false);
    if !colored {
        color_by_height(&mut layers);
        info.push(("Point colours".into(), "By height (the file has no colours)".into()));
    }
    (layers, info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_mesh_of_a_survey_keeps_its_heights_and_another_mesh_is_still_turned() {
        for (header, y_up) in [("", true), ("# Mesh exported by Open Pointcloud Studio\r\n", false)] {
            let text = format!("{header}v 0 0 0\nv 2 0 0\nv 0 3 1\nf 1 2 3\n");
            let source = Source::Bytes { name: "mesh.obj".into(), data: Arc::new(text.into_bytes()) };
            let model = crate::loaders::load_with(&source, &Progress::default()).unwrap();
            assert_eq!(model.source_y_up, y_up);
            let layer = &model.layers[0];
            assert_eq!(&layer.positions[6..9], if y_up { &[0., -1., 3.] } else { &[0., 3., 1.] });
            assert!(if y_up { layer.normals[1] < -0.9 } else { layer.normals[2] > 0.9 });
        }
    }

    #[test]
    fn the_materials_of_a_library_give_their_colour_and_glass_is_see_through() {
        let obj = b"mtllib a.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\no pane\nusemtl glass\nf 1 2 3\nusemtl frame\nf 3 2 1\n";
        let mtl = b"newmtl glass\nKd 0 0 1\nd 0.2\nnewmtl frame\nKd 1 0 0\n";
        let layers = from_bytes(obj, Some(mtl)).unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].colors.as_ref().unwrap(), &vec![[0, 0, 255, 51]; 3]);
        assert_eq!((layers[1].color, layers[1].colors.is_none()), ([1.0, 0.0, 0.0], true));
    }

    #[test]
    fn vertices_without_faces_are_a_point_cloud() {
        let text = "# points
v 0 0 0 1 0 0
v 1 2 3 0 1 0
vn 0 1 0
";
        let source = Source::Bytes { name: "scan.obj".into(), data: Arc::new(text.as_bytes().to_vec()) };
        let model = crate::loaders::load_with(&source, &Progress::default()).expect("OBJ points");
        assert_eq!((model.point_count(), model.triangle_count()), (2, 0));
        let layer = &model.layers[0];
        assert_eq!(layer.name, "scan");
        // Y up: (1, 2, 3) becomes (1, -3, 2)
        assert_eq!(&layer.positions[3..], &[1.0, -3.0, 2.0]);
        assert_eq!(layer.colors.as_ref().unwrap(), &[[255, 0, 0, 255], [0, 255, 0, 255]]);
    }
}
