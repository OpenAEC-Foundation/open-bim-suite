//! Picking in the model: where a ray meets its triangles, and how far an element reaches.

use crate::model::Model;
use glam::{DVec2, Vec3};

/// Where the ray `origin + t·dir` meets triangle `t` of `layer`, and the triangle's normal
/// (model space, not oriented).
pub fn face_at(layer: &crate::model::Layer, t: usize, origin: Vec3, dir: Vec3) -> Option<(Vec3, Vec3)> {
    let tri = layer.indices.get(3 * t..3 * t + 3)?;
    let at = |i: u32| layer.positions.get(3 * i as usize..3 * i as usize + 3).map(|p| Vec3::new(p[0], p[1], p[2]));
    let (a, b, c) = (at(tri[0])?, at(tri[1])?, at(tri[2])?);
    let normal = (b - a).cross(c - a).try_normalize()?;
    let along = normal.dot(dir);
    if along.abs() < 1e-12 {
        return None;
    }
    Some((origin + dir * (normal.dot(a - origin) / along), normal))
}

/// Triangles per block of a [`PickIndex`].
pub const TRI_BLOCK: usize = 256;

/// The bounding box (model space) of every [`TRI_BLOCK`] triangles of each layer, so a ray skips
/// the blocks it misses. Triangles of one element or face follow each other, so the boxes are
/// small. Only for the model at rest: the exploded view moves the triangles.
pub struct PickIndex {
    pub model: u64,
    pub layers: Vec<Vec<(Vec3, Vec3)>>,
}

impl PickIndex {
    pub fn new(model: &Model) -> Self {
        let layers = model
            .layers
            .iter()
            .map(|layer| {
                let pos = &layer.positions;
                let at = |i: u32| pos.get(3 * i as usize..3 * i as usize + 3).map(|p| Vec3::new(p[0], p[1], p[2]));
                layer
                    .indices
                    .chunks(3 * TRI_BLOCK)
                    .map(|block| bounds_of(block.iter().filter_map(|&i| at(i))))
                    .collect()
            })
            .collect();
        Self { model: model.id, layers }
    }
}

/// Whether the ray `origin + t·dir` meets the box `lo`..`hi` for some 0 < t < `max`.
fn ray_meets_box(origin: Vec3, dir: Vec3, (lo, hi): (Vec3, Vec3), max: f32) -> bool {
    let (mut near, mut far) = (0.0f32, max);
    for a in 0..3 {
        // a little room for flat boxes and rounding
        let pad = 1e-5 * (1.0 + hi[a].abs().max(lo[a].abs()));
        let (lo, hi) = (lo[a] - pad, hi[a] + pad);
        if dir[a].abs() < 1e-20 {
            if origin[a] < lo || origin[a] > hi {
                return false;
            }
            continue;
        }
        let (t0, t1) = ((lo - origin[a]) / dir[a], (hi - origin[a]) / dir[a]);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
        if near > far {
            return false;
        }
    }
    true
}

/// The nearest triangle hit by the ray `origin + t·dir` (t > 0) among the visible layers:
/// (layer, triangle), skipping hits that `keep` rejects (the section box). A triangle is where
/// `shift` (layer, vertex) moves its first vertex: the exploded view, whose units never share a
/// vertex. With `index` (the model at rest), blocks of triangles the ray misses are skipped.
/// Möller–Trumbore, two-sided.
pub fn pick_triangle(
    model: &Model,
    visible: &[bool],
    origin: Vec3,
    dir: Vec3,
    shift: &dyn Fn(usize, u32) -> Vec3,
    keep: &dyn Fn(Vec3) -> bool,
    hidden: &dyn Fn(usize, u32) -> bool,
    index: Option<&PickIndex>,
) -> Option<(usize, usize)> {
    let mut best: Option<(f32, usize, usize)> = None;
    for (l, layer) in model.layers.iter().enumerate() {
        if !visible.get(l).copied().unwrap_or(true) {
            continue;
        }
        let pos = &layer.positions;
        let at = |i: u32| {
            let i = 3 * i as usize;
            Vec3::new(pos[i], pos[i + 1], pos[i + 2])
        };
        let blocks = index.filter(|ix| ix.model == model.id).and_then(|ix| ix.layers.get(l));
        for (b, block) in layer.indices.chunks(3 * TRI_BLOCK).enumerate() {
            // a block the ray misses, or meets only beyond the nearest hit so far: skipped
            let far = best.map_or(f32::INFINITY, |(d, _, _)| d);
            if blocks.and_then(|bx| bx.get(b)).is_some_and(|&bx| !ray_meets_box(origin, dir, bx, far)) {
                continue;
            }
            for (i, tri) in block.chunks_exact(3).enumerate() {
                let t = b * TRI_BLOCK + i;
                if tri.iter().any(|&i| 3 * i as usize + 2 >= pos.len()) || hidden(l, tri[0]) {
                    continue;
                }
                let (a, b, c) = (at(tri[0]), at(tri[1]), at(tri[2]));
                let (e1, e2) = (b - a, c - a);
                let h = dir.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-12 {
                    continue;
                }
                let f = 1.0 / det;
                // the ray moved back instead of the triangle
                let s = origin - shift(l, tri[0]) - a;
                let u = f * s.dot(h);
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let q = s.cross(e1);
                let v = f * dir.dot(q);
                if v < 0.0 || u + v > 1.0 {
                    continue;
                }
                let d = f * e2.dot(q);
                if d > 0.0 && best.is_none_or(|(bd, _, _)| d < bd) && keep(origin + dir * d) {
                    best = Some((d, l, t));
                }
            }
        }
    }
    best.map(|(_, l, t)| (l, t))
}

/// How far element `id` of `model` reaches across the line from `start` to `end`, in plan: the
/// least and the greatest distance of its mesh's corners from the line, positive to its left.
/// `None` when the element has no mesh.
pub fn across_mesh(model: &Model, id: u64, start: DVec2, end: DVec2) -> Option<(f64, f64)> {
    let left = (end - start).normalize_or_zero().perp();
    let mut range: Option<(f64, f64)> = None;
    for (layer, first, count) in model.element_ranges(id) {
        let layer = &model.layers[layer];
        for &i in &layer.indices[first as usize..(first + count) as usize] {
            let p = &layer.positions[3 * i as usize..3 * i as usize + 2];
            let d = (DVec2::new(p[0] as f64, p[1] as f64) - start).dot(left);
            range = Some(range.map_or((d, d), |(lo, hi)| (lo.min(d), hi.max(d))));
        }
    }
    range
}

/// The bounding box (min, max) of points.
pub fn bounds_of(points: impl IntoIterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.into_iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)))
}
