//! What a surface or a cloud of points shows beyond its colours, in an IFCX file: the images on a
//! textured mesh and the splats of a scanned scene. No shared schema has these, so they stand in
//! attributes of the suite beside the mesh (`usd::usdgeom::mesh`) and the points
//! (`points::array`), which every reader shows without them.
//!
//! Each image is a node of its own, once, as a PNG; numbers there are many of are the bytes they
//! have in memory (little-endian), in base64.

use crate::document::uuid;
use crate::model::{Layer, SplatData, TexVertex, TextureImage};
use base64::{engine::general_purpose::STANDARD, Engine};
use glam::{DMat3, Mat3};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What each point of a mesh shows of which image.
pub const TEXTURING: &str = "openaec::obs::texturing";
/// An image a mesh shows.
pub const IMAGE: &str = "openaec::obs::image";
/// The splats of a point cloud, one for each point.
pub const SPLATS: &str = "openaec::obs::splats";

/// Whether an attribute is one of these.
pub fn owns(name: &str) -> bool {
    [TEXTURING, IMAGE, SPLATS].contains(&name)
}

/// The images written so far, by the paths of their nodes.
#[derive(Default)]
pub(super) struct Images {
    nodes: BTreeMap<String, Value>,
    /// The path of each image, by where it is in memory.
    known: Vec<(Arc<TextureImage>, String)>,
}

impl Images {
    fn path(&mut self, image: &Arc<TextureImage>) -> String {
        if let Some((_, path)) = self.known.iter().find(|(known, _)| Arc::ptr_eq(known, image)) {
            return path.clone();
        }
        let mut hash = Sha256::new();
        hash.update(image.name.as_bytes());
        hash.update(image.width.to_le_bytes());
        hash.update(&image.rgba);
        let path = uuid(&format!("image/{:x}", hash.finalize()));
        self.nodes.entry(path.clone()).or_insert_with(|| {
            let png = super::ifcx_beside::png(image.width, image.height, &image.rgba).map(|bytes| STANDARD.encode(bytes));
            json!({ "path": path, "attributes": { IMAGE: { "name": image.name, "png": png } } })
        });
        self.known.push((image.clone(), path.clone()));
        path
    }

    /// What `vertices` show of `images`, as the value of [`TEXTURING`].
    pub fn texturing(&mut self, vertices: &[TexVertex], images: &[Arc<TextureImage>]) -> Value {
        // the images this mesh shows, in their order
        let mut used: Vec<u16> = vertices.iter().flat_map(|v| v.image).filter(|k| *k > 0 && usize::from(*k) <= images.len()).collect();
        used.sort_unstable();
        used.dedup();
        let own: Vec<TexVertex> = vertices.iter().map(|v| TexVertex { image: v.image.map(|k| used.binary_search(&k).map_or(0, |at| at as u16 + 1)), ..*v }).collect();
        let paths: Vec<String> = used.iter().map(|k| self.path(&images[usize::from(*k) - 1])).collect();
        json!({ "images": paths, "vertices": STANDARD.encode(bytemuck::cast_slice::<_, u8>(&own)) })
    }

    pub fn into_nodes(self) -> impl Iterator<Item = Value> {
        self.nodes.into_values()
    }
}

/// The place of `image` in `images` and one, where it is put when it is not there.
pub fn place_of(images: &mut Vec<Arc<TextureImage>>, image: &Arc<TextureImage>) -> u16 {
    let at = images.iter().position(|known| Arc::ptr_eq(known, image)).unwrap_or_else(|| {
        images.push(image.clone());
        images.len() - 1
    });
    u16::try_from(at + 1).unwrap_or(0)
}

/// What the vertices of `layer` show of its images, where they do.
pub(super) fn textured(layer: &Layer) -> Option<&[TexVertex]> {
    layer.texturing.as_ref().filter(|t| t.vertices.len() == layer.vertex_count() && !t.images.is_empty()).map(|t| &t.vertices[..])
}

/// The image a node holds.
pub fn image_of(value: &Value) -> Option<TextureImage> {
    let pixels = image::load_from_memory(&STANDARD.decode(value["png"].as_str()?).ok()?).ok()?.to_rgba8();
    Some(TextureImage { name: value["name"].as_str().unwrap_or_default().into(), width: pixels.width(), height: pixels.height(), rgba: pixels.into_raw() })
}

/// What the points of a mesh show, and the paths of the images they show.
pub fn vertices_of(value: &Value) -> Option<(Vec<TexVertex>, Vec<&str>)> {
    let paths = value["images"].as_array()?.iter().map(Value::as_str).collect::<Option<_>>()?;
    Some((numbers(&value["vertices"])?, paths))
}

/// Numbers written as the bytes they are.
fn numbers<T: bytemuck::AnyBitPattern>(value: &Value) -> Option<Vec<T>> {
    let bytes = STANDARD.decode(value.as_str()?).ok()?;
    (bytes.len() % size_of::<T>() == 0).then(|| bytes.chunks_exact(size_of::<T>()).map(bytemuck::pod_read_unaligned).collect())
}

/// The splats of `layer`, as the value of [`SPLATS`].
pub(super) fn splats(layer: &Layer) -> Option<Value> {
    let splats = layer.splats.as_deref()?;
    let bytes = |numbers: &[f32]| STANDARD.encode(bytemuck::cast_slice::<f32, u8>(numbers));
    // (the colours of a cloud are written without it)
    let opacity: Option<Vec<u8>> = layer.colors.as_ref().map(|colours| colours.iter().map(|c| c[3]).collect());
    Some(json!({
        "covariances": bytes(splats.covariances.as_flattened()),
        "opacity": opacity.map(|all| STANDARD.encode(all)),
        "degree": splats.sh_degree,
        "coefficients": bytes(&splats.sh),
        "frame": splats.sh_frame,
        "linear": splats.linear,
    }))
}

/// The splats a node holds and how opaque each is, turned as `placed` turns the points they are
/// of; none where they do not fit `points` points.
pub fn splats_of(value: &Value, points: usize, placed: DMat3) -> Option<(SplatData, Vec<u8>)> {
    let covariances: Vec<[f32; 6]> = numbers(&value["covariances"])?;
    let sh_degree = u8::try_from(value["degree"].as_u64()?).ok().filter(|degree| *degree <= 3)?;
    let sh: Vec<f32> = numbers(&value["coefficients"])?;
    let opacity = value["opacity"].as_str().map_or(Some(vec![255; points]), |text| STANDARD.decode(text).ok())?;
    let each = ((usize::from(sh_degree) + 1).pow(2) - 1) * 3;
    if covariances.len() != points || opacity.len() != points || sh.len() != each * points {
        return None;
    }
    let sh_frame = serde_json::from_value(value["frame"].clone()).ok()?;
    let mut splats = SplatData { covariances, sh_degree, sh, sh_frame, linear: value["linear"].as_bool().unwrap_or(false) };
    if placed != DMat3::IDENTITY {
        let turn = placed.as_mat3();
        for c in &mut splats.covariances {
            let of = Mat3::from_cols_array(&[c[0], c[1], c[2], c[1], c[3], c[4], c[2], c[4], c[5]]);
            let m = (turn * of * turn.transpose()).to_cols_array_2d();
            *c = [m[0][0], m[0][1], m[0][2], m[1][1], m[1][2], m[2][2]];
        }
        // (a direction of the placed cloud is turned back before the old frame)
        let frame = Mat3::from_cols_array_2d(&splats.sh_frame).transpose() * turn.inverse();
        splats.sh_frame = frame.transpose().to_cols_array_2d();
    }
    Some((splats, opacity))
}

#[cfg(test)]
mod tests {
    use crate::document::Document;
    use crate::loaders::{load_with, Progress, Source};
    use crate::model::{Layer, Model, SplatData, TexVertex, TextureImage, Texturing};
    use std::sync::Arc;

    fn again(model: &Model) -> Model {
        let bytes = crate::export::to_bytes(model, &Document::from_model(model), "scan.ifcx").unwrap();
        load_with(&Source::Bytes { name: "scan.ifcx".into(), data: Arc::new(bytes) }, &Progress::default()).expect("IFCX")
    }

    /// What each corner of the triangles of element `name` shows: where it is, its place in the
    /// images, and the names and pixels of these.
    #[allow(clippy::type_complexity)]
    fn shown(model: &Model, name: &str) -> Vec<([f32; 3], [f32; 4], [u8; 4], [Option<(String, Vec<u8>)>; 2])> {
        let id = *model.props.iter().find(|(_, props)| props.contains(&format!("\"Name\":\"{name}\""))).unwrap().0;
        let (li, first, count) = model.element_ranges(id)[0];
        let layer = &model.layers[li];
        let texturing = layer.texturing.as_ref().expect("images");
        assert_eq!(texturing.vertices.len(), layer.vertex_count());
        layer.indices[first as usize..(first + count) as usize].iter().map(|k| {
            let k = *k as usize;
            let v = texturing.vertices[k];
            let image = |at: u16| at.checked_sub(1).map(|at| (texturing.images[at as usize].name.clone(), texturing.images[at as usize].rgba.clone()));
            ([0, 1, 2].map(|a| layer.positions[3 * k + a]), v.uv, v.amount, v.image.map(image))
        }).collect()
    }

    #[test]
    fn the_images_on_its_surfaces_are_there_when_a_model_is_opened_again() {
        let image = |name: &str, shade: u8| Arc::new(TextureImage { name: name.into(), width: 2, height: 1, rgba: vec![shade, 0, 0, 255, 0, shade, 0, 100] });
        // two triangles of a textured wall with a seam: one corner has another place in the image
        // in each; one of a door that shows a picture; and one without images
        let corner = |u: f32, v: f32, image: [u16; 2]| TexVertex { uv: [u, v, 0.25, 0.5], image, amount: [255, 40, 1, 0] };
        let vertices = vec![
            corner(0.0, 0.0, [2, 0]), corner(1.0, 0.0, [2, 0]), corner(1.0, 1.0, [2, 0]),
            corner(0.5, 0.0, [2, 0]), corner(1.0, 1.0, [2, 0]), corner(0.0, 1.0, [2, 0]),
            corner(0.0, 0.0, [0, 3]), corner(1.0, 0.0, [0, 3]), corner(1.0, 1.0, [1, 3]),
            TexVertex::default(), TexVertex::default(), TexVertex::default(),
        ];
        let positions: Vec<f32> = [
            [0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 0.0, 3.0], [0.0, 0.0, 0.0], [4.0, 0.0, 3.0], [0.0, 0.0, 3.0],
            [6.0, 0.0, 0.0], [7.0, 0.0, 0.0], [7.0, 0.0, 2.0], [9.0, 0.0, 0.0], [9.5, 0.0, 0.0], [9.5, 0.0, 2.0],
        ].concat();
        let layer = Layer {
            name: "Parts".into(),
            positions,
            normals: [0.0, -1.0, 0.0].repeat(12),
            indices: (0..12).collect(),
            elements: vec![(1, 0, 6), (2, 6, 3), (3, 9, 3)],
            props: [(1, "Wall"), (2, "Door"), (3, "Bare")].map(|(id, name)| (id, format!(r#"{{"Name":"{name}"}}"#))).to_vec(),
            texturing: Some(Box::new(Texturing { vertices, images: vec![image("glass.png", 9), image("brick.png", 200), image("sign.png", 77)] })),
            ..Layer::default()
        };
        let model = Model::new("scan.obj".into(), "OBJ", vec![layer]);
        let back = again(&model);
        for name in ["Wall", "Door"] {
            assert_eq!(shown(&back, name), shown(&model, name), "{name}");
        }
        assert!(shown(&back, "Bare").iter().all(|(_, _, _, images)| *images == [None, None]));
        let layer = &back.layers[0];
        assert_eq!(layer.texturing.as_ref().unwrap().images.len(), 3, "each image once");
        assert!(!back.props.values().any(|props| props.contains("texturing")), "no property of the element: {:?}", back.props);
        // and once more from there
        assert_eq!(shown(&again(&back), "Wall"), shown(&model, "Wall"));
    }

    #[test]
    fn the_splats_of_a_scene_are_there_when_it_is_opened_again() {
        let splats = SplatData {
            covariances: vec![[0.1, 0.02, 0.0, 0.3, -0.01, 0.2], [1.5, 0.0, 0.0, 2.5, 0.0, 3.5]],
            sh_degree: 1,
            sh: (0..18).map(|k| k as f32 / 7.0).collect(),
            sh_frame: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            linear: true,
        };
        let layer = Layer {
            name: "garden".into(),
            points: true,
            positions: vec![0.5, 1.0, 2.0, 3.0, 4.0, 5.0],
            colors: Some(vec![[10, 20, 30, 128], [255, 0, 7, 3]]),
            splats: Some(Arc::new(splats.clone())),
            ..Layer::default()
        };
        // beside a cloud of plain points of the same name, which stays one of its own
        let dots = Layer { splats: None, positions: vec![9.0; 6], ..layer.clone() };
        let model = Model::new("garden.ply".into(), "PLY", vec![layer, dots]);
        let back = again(&model);
        assert_eq!(back.layers.len(), 2);
        let scene = back.layers.iter().find(|l| l.splats.is_some()).expect("the splats");
        assert_eq!((scene.name.as_str(), &scene.positions, &scene.colors), ("Point cloud: garden", &model.layers[0].positions, &model.layers[0].colors));
        assert_eq!(**scene.splats.as_ref().unwrap(), splats);
        assert_eq!(back.layers.iter().find(|l| l.splats.is_none()).unwrap().vertex_count(), 2);
    }

    #[test]
    fn splats_turn_with_the_node_they_stand_in() {
        let layer = Layer {
            points: true,
            positions: vec![1.0, 0.0, 0.0],
            colors: Some(vec![[1, 2, 3, 4]]),
            splats: Some(Arc::new(SplatData { covariances: vec![[1.0, 0.0, 0.0, 4.0, 0.0, 9.0]], sh_degree: 0, sh: Vec::new(), sh_frame: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], linear: false })),
            ..Layer::default()
        };
        let value = super::splats(&layer).unwrap();
        let (turned, opacity) = super::splats_of(&value, 1, glam::DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2)).unwrap();
        // as turning the layer itself does
        let mut own = (**layer.splats.as_ref().unwrap()).clone();
        own.turn_z(1.0, 0.0);
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(near(&turned.covariances[0], &own.covariances[0]), "{turned:?}");
        assert!(near(turned.sh_frame.as_flattened(), own.sh_frame.as_flattened()), "{turned:?} {own:?}");
        assert_eq!(opacity, [4]);
        assert!(super::splats_of(&value, 2, glam::DMat3::IDENTITY).is_none(), "of other points");
    }
}
