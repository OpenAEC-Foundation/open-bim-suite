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
