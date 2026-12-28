use crate::model::Model;
use crate::selection::Pickable;
use glam::{DVec3, Vec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileEdit {
    pub moved: Option<Arc<Vec<Vec3>>>,
    /// An instance of the same family in the original file, supplying this type's geometry.
    pub prototype: Option<u64>,
    /// The object is no object of the file: a copy of one of its, made here (mirrored, or put
    /// elsewhere). `moved` is what became of it since.
    pub copy: Option<Arc<Copied>>,
}

/// A copy of an object of a file, by itself: what it was copied from may change or go.
#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub parts: Vec<CopiedPart>,
    /// Its properties, as the model keeps them.
    pub props: Option<String>,
}

/// What a copy has on one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct CopiedPart {
    pub layer: String,
    pub color: [f32; 3],
    pub positions: Vec<Vec3>,
    pub colors: Option<Vec<[u8; 4]>>,
    pub texture: Option<Vec<crate::model::TexVertex>>,
    pub indices: Vec<u32>,
}

impl Copied {
    /// Object `id` of `file` with its corners at `moved` (one per corner of its triangles, in
    /// their order); mirrored (`flips`), its triangles turn the other way, so they still face
    /// outward.
    pub fn of(file: &Model, id: u64, moved: &[Vec3], flips: bool) -> Option<Self> {
        let mut parts = Vec::new();
        let mut at = 0;
        for (k, start, count) in file.element_ranges(id) {
            let layer = &file.layers[k];
            let old = layer.indices.get(start as usize..(start + count) as usize)?;
            let places = moved.get(at..at + old.len())?;
            at += old.len();
            let vertices = layer.positions.len() / 3;
            let mut part = CopiedPart {
                layer: layer.name.clone(),
                color: layer.color,
                positions: Vec::new(),
                colors: layer.colors.as_ref().filter(|c| c.len() == vertices).map(|_| Vec::new()),
                texture: layer.texturing.as_ref().filter(|t| t.vertices.len() == vertices).map(|_| Vec::new()),
                indices: Vec::with_capacity(old.len()),
            };
            let mut shared = HashMap::new();
            for (&i, &place) in old.iter().zip(places) {
                let i = i as usize;
                let next = *shared.entry(i).or_insert_with(|| {
                    part.positions.push(place);
                    if let (Some(to), Some(from)) = (&mut part.colors, &layer.colors) {
                        to.push(from[i]);
                    }
                    if let (Some(to), Some(from)) = (&mut part.texture, &layer.texturing) {
                        to.push(from.vertices[i]);
                    }
                    part.positions.len() as u32 - 1
                });
                part.indices.push(next);
            }
            if flips {
                part.indices.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
            }
            parts.push(part);
        }
        // (what tells one object of the file from every other is not the copy's)
        let props = file.props.get(&id).map(|json| match serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(json) {
            Ok(mut all) => {
                for own in ["GlobalId", "UniqueId", "IfcGuid", "SourceElementId", "id"] {
                    all.remove(own);
                }
                serde_json::Value::Object(all).to_string()
            }
            Err(_) => json.clone(),
        });
        (!parts.is_empty()).then_some(Copied { parts, props })
    }

    /// Puts the copy in `file` as object `id`.
    pub fn put(&self, file: &mut Model, id: u64) {
        for part in &self.parts {
            // on the layer it came from; one that went with its last object comes back
            let there = file.layers.iter().position(|l| l.name == part.layer && l.color == part.color && !l.points);
            let k = there.unwrap_or_else(|| {
                file.layers.push(crate::model::Layer { name: part.layer.clone(), color: part.color, colors: part.colors.as_ref().map(|_| Vec::new()), ..Default::default() });
                file.layers.len() - 1
            });
            let layer = &mut file.layers[k];
            let before = layer.positions.len() / 3;
            let mut normals = vec![Vec3::ZERO; part.positions.len()];
            for t in part.indices.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| part.positions[i as usize]);
                t.iter().for_each(|&i| normals[i as usize] += (b - a).cross(c - a));
            }
            for (k, (place, normal)) in part.positions.iter().zip(&normals).enumerate() {
                layer.positions.extend_from_slice(&place.to_array());
                if layer.normals.len() == 3 * (before + k) {
                    layer.normals.extend_from_slice(&normal.normalize_or_zero().to_array());
                }
                if let Some(colors) = layer.colors.as_mut().filter(|c| c.len() == before + k) {
                    colors.push(part.colors.as_ref().map_or_else(|| { let [r, g, b] = part.color.map(|v| (v * 255.0).round() as u8); [r, g, b, 255] }, |c| c[k]));
                }
                if let Some(t) = layer.texturing.as_mut().filter(|t| t.vertices.len() == before + k) {
                    t.vertices.push(part.texture.as_ref().map(|t| t[k]).unwrap_or_default());
                }
                file.bounds.extend(place.to_array());
            }
            let first = layer.indices.len() as u32;
            layer.indices.extend(part.indices.iter().map(|i| before as u32 + i));
            layer.elements.push((id, first, part.indices.len() as u32));
        }
        if let Some(props) = &self.props {
            file.props.insert(id, props.clone());
        }
    }
}
pub type Changes = Arc<HashMap<(u64, Pickable), FileEdit>>;

pub fn ranges(model: &Model, target: Pickable) -> Vec<(usize, u32, u32)> {
    match target {
        Pickable::Element(id) => model.element_ranges(id),
        Pickable::Layer(i) => {
            model.layers.get(i).filter(|l| l.elements.is_empty() && !l.indices.is_empty()).map(|l| vec![(i, 0, l.indices.len() as u32)]).unwrap_or_default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub owner: usize,
    pub source: Pickable,
    pub file: u64,
    pub points: Vec<DVec3>,
    pub initial: Vec<DVec3>,
    pub corners: Vec<usize>,
    pub edges: Arc<Vec<[usize; 2]>>,
    pub mode: Mode,
    pub sweep: Option<Arc<Sweep>>,
    pub anchor_pending: bool,
    /// G on an imported object moves every vertex together and commits in one step.
    pub whole: bool,
    /// Tab starts a move immediately after a non-empty box selection.
    pub boxed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Vertex,
    Edge,
    Face,
    Profile,
    Depth,
    Void,
}

/// Topological groups of a verified straight extrusion in viewport coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Sweep {
    pub normal: DVec3,
    pub pairs: Vec<[usize;2]>,
    pub loops: Vec<Vec<usize>>,
}

/// Window selection requires containment. Crossing uses the separating axes of
/// both polygons, so a rectangle entirely inside a triangle counts as well.
impl Mesh {
    pub fn triangles(&self) -> usize {
        self.corners.len() / 3
    }

    pub fn from_scene(scene: &Model, shown: Pickable, owner: usize, source: Pickable, file: u64) -> Option<Self> {
        let mut points = Vec::new();
        let mut lookup = HashMap::new();
        let mut corners = Vec::new();
        for (layer, start, count) in ranges(scene, shown) {
            let layer = &scene.layers[layer];
            for index in layer.indices.get(start as usize..(start + count) as usize)? {
                let v = Vec3::from_slice(layer.positions.get(*index as usize * 3..)?.get(..3)?);
                if !v.is_finite() {
                    return None;
                }
                // A hard edge often duplicates the same position with different normals.
                let bits = v.to_array().map(|x| if x == 0.0 { 0 } else { x.to_bits() });
                corners.push(*lookup.entry(bits).or_insert_with(|| {
                    points.push(v.as_dvec3());
                    points.len() - 1
                }));
            }
        }
        if corners.is_empty() || corners.len() % 3 != 0 {
            return None;
        }
        let mut seen = HashSet::new();
        let mut edges = Vec::new();
        for t in corners.chunks_exact(3) {
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let edge = [a.min(b), a.max(b)];
                if a != b && seen.insert(edge) {
                    edges.push(edge);
                }
            }
        }
        Some(Self { owner, source, file, initial: points.clone(), points, corners, edges: Arc::new(edges), mode: Mode::Vertex, sweep: None, anchor_pending: false, whole: false, boxed: false })
    }

    pub fn moved(&self, source: &Model, angle: f64) -> Option<Vec<Vec3>> {
        let undo_turn = glam::DQuat::from_rotation_z(-angle.to_radians());
        let delta: Vec<_> = self.points.iter().zip(&self.initial).map(|(p, q)| undo_turn * (*p - *q)).collect();
        let mut moved = Vec::with_capacity(self.corners.len());
        for (layer, start, count) in ranges(source, self.source) {
            let layer = &source.layers[layer];
            for &i in &layer.indices[start as usize..(start + count) as usize] {
                let original = Vec3::from_slice(&layer.positions[3 * i as usize..]);
                let d = delta[*self.corners.get(moved.len())?];
                let p = (original.as_dvec3() + d).as_vec3();
                if !p.is_finite() {
                    return None;
                }
                moved.push(p);
            }
        }
        if moved.len() != self.corners.len() {
            return None;
        }
        for (tri, ids) in moved.chunks_exact(3).zip(self.corners.chunks_exact(3)) {
            if ids.iter().any(|&i| delta[i] != DVec3::ZERO) && (tri[1] - tri[0]).cross(tri[2] - tri[0]).length_squared() <= 1e-22 {
                return None;
            }
        }
        Some(moved)
    }
}
