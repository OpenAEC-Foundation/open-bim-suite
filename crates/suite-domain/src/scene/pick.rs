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

/// Triangles per block of a [`PickIndex`]: some elements. More of them are spread over the
/// building, and a ray would have to look into their box from far away; fewer make the index,
/// which every change of the model makes anew, take longer to build.
pub const TRI_BLOCK: usize = 128;

/// The bounding box (model space) of every [`TRI_BLOCK`] triangles of each layer, so a ray skips
/// the blocks it misses. Triangles of one element or face follow each other, so the boxes are
/// small. Only for the model at rest: the exploded view moves the triangles.
pub struct PickIndex {
    pub model: u64,
    pub layers: Vec<Vec<(Vec3, Vec3)>>,
    /// The blocks of all layers as a tree of boxes in boxes: a ray looks only into the boxes on
    /// its way, the nearest first, instead of at every block of the model.
    nodes: Vec<Node>,
    /// The blocks (layer, block) in the order of the tree's leaves.
    blocks: Vec<(u32, u32)>,
}

/// A box of the tree: a leaf holds `count` blocks from `first`; another (`count` 0) has its two
/// halves at `first` and `first + 1`.
struct Node {
    bounds: (Vec3, Vec3),
    first: u32,
    count: u32,
}

/// Blocks per leaf of the tree.
const LEAF: usize = 4;

impl PickIndex {
    pub fn new(model: &Model) -> Self {
        let layers: Vec<Vec<(Vec3, Vec3)>> = model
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
        let (nodes, blocks) = tree(&layers);
        Self { model: model.id, layers, nodes, blocks }
    }

    /// Runs `look` on every block (layer, block) whose box the ray may meet before the nearest
    /// hit so far, which `look` returns, or before `far`; the nearest boxes first.
    fn along(&self, origin: Vec3, dir: Vec3, mut far: f32, mut look: impl FnMut(usize, usize) -> f32) {
        let mut open: Vec<(f32, u32)> = Vec::with_capacity(64);
        if let Some(root) = self.nodes.first() {
            open.extend(ray_enters_box(origin, dir, root.bounds, far).map(|t| (t, 0)));
        }
        while let Some((near, i)) = open.pop() {
            if near > far {
                continue;
            }
            let node = &self.nodes[i as usize];
            if node.count > 0 {
                for &(l, b) in &self.blocks[node.first as usize..(node.first + node.count) as usize] {
                    if ray_enters_box(origin, dir, self.layers[l as usize][b as usize], far).is_some() {
                        far = look(l as usize, b as usize).min(far);
                    }
                }
                continue;
            }
            let half = |i: u32| ray_enters_box(origin, dir, self.nodes[i as usize].bounds, far).map(|t| (t, i));
            match (half(node.first), half(node.first + 1)) {
                // the nearer one is taken first
                (Some(a), Some(b)) => open.extend(if a.0 <= b.0 { [b, a] } else { [a, b] }),
                (a, b) => open.extend(a.or(b)),
            }
        }
    }
}

/// The tree over the boxes of `layers`: halved at the middle block along the longest side until
/// [`LEAF`] are left.
fn tree(layers: &[Vec<(Vec3, Vec3)>]) -> (Vec<Node>, Vec<(u32, u32)>) {
    let mut blocks: Vec<(u32, u32)> = layers.iter().enumerate().flat_map(|(l, all)| (0..all.len()).map(move |b| (l as u32, b as u32))).collect();
    // (a block without a corner that counts has no box: no ray meets it)
    blocks.retain(|&(l, b)| { let (lo, hi) = layers[l as usize][b as usize]; lo.cmple(hi).all() });
    if blocks.is_empty() {
        return (Vec::new(), blocks);
    }
    let bounds = |of: &[(u32, u32)]| of.iter().map(|&(l, b)| layers[l as usize][b as usize]).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let mut nodes = vec![Node { bounds: bounds(&blocks), first: 0, count: blocks.len() as u32 }];
    let mut i = 0;
    while i < nodes.len() {
        let (first, count) = (nodes[i].first as usize, nodes[i].count as usize);
        if count > LEAF {
            let part = &mut blocks[first..first + count];
            let middle = |&(l, b): &(u32, u32)| { let (lo, hi) = layers[l as usize][b as usize]; lo + hi };
            let (lo, hi) = part.iter().map(middle).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, m| (a.0.min(m), a.1.max(m)));
            let side = (hi - lo).max_position();
            let half = count / 2;
            part.select_nth_unstable_by(half, |a, b| middle(a)[side].total_cmp(&middle(b)[side]));
            let halves = [(first, half), (first + half, count - half)];
            (nodes[i].first, nodes[i].count) = (nodes.len() as u32, 0);
            nodes.extend(halves.map(|(first, count)| Node { bounds: bounds(&blocks[first..first + count]), first: first as u32, count: count as u32 }));
        }
        i += 1;
    }
    (nodes, blocks)
}

/// The least t with 0 <= t <= `max` at which the ray `origin + t·dir` is in the box `lo`..`hi`.
fn ray_enters_box(origin: Vec3, dir: Vec3, (lo, hi): (Vec3, Vec3), max: f32) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, max);
    for a in 0..3 {
        // a little room for flat boxes and rounding
        let pad = 1e-5 * (1.0 + hi[a].abs().max(lo[a].abs()));
        let (lo, hi) = (lo[a] - pad, hi[a] + pad);
        if dir[a].abs() < 1e-20 {
            if origin[a] < lo || origin[a] > hi {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((lo - origin[a]) / dir[a], (hi - origin[a]) / dir[a]);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
        if near > far {
            return None;
        }
    }
    Some(near)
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
    search(model, visible, origin, dir, shift, keep, hidden, index, None)
}

/// A triangle the ray of [`pick_triangle`] hits before t = `until`, whichever is found first:
/// whether something stands before a place, without looking for what is nearest or behind it.
pub fn blocks_ray(
    model: &Model,
    visible: &[bool],
    origin: Vec3,
    dir: Vec3,
    shift: &dyn Fn(usize, u32) -> Vec3,
    keep: &dyn Fn(Vec3) -> bool,
    hidden: &dyn Fn(usize, u32) -> bool,
    index: Option<&PickIndex>,
    until: f32,
) -> Option<(usize, usize)> {
    search(model, visible, origin, dir, shift, keep, hidden, index, Some(until))
}

/// [`pick_triangle`], or with `until` [`blocks_ray`].
fn search(
    model: &Model,
    visible: &[bool],
    origin: Vec3,
    dir: Vec3,
    shift: &dyn Fn(usize, u32) -> Vec3,
    keep: &dyn Fn(Vec3) -> bool,
    hidden: &dyn Fn(usize, u32) -> bool,
    index: Option<&PickIndex>,
    until: Option<f32>,
) -> Option<(usize, usize)> {
    let end = until.unwrap_or(f32::INFINITY);
    let mut best: Option<(f32, usize, usize)> = None;
    // the nearest hit in block `b` of layer `l`, kept when it is nearer than those so far
    let mut look = |l: usize, b: usize, block: &[u32]| -> f32 {
        let layer = &model.layers[l];
        let pos = &layer.positions;
        let at = |i: u32| {
            let i = 3 * i as usize;
            Vec3::new(pos[i], pos[i + 1], pos[i + 2])
        };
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
            // (of faces at one place the first of the model, in whatever order they come)
            if d > 0.0 && d < end && best.is_none_or(|(bd, bl, bt)| d < bd || d == bd && (l, t) < (bl, bt)) && keep(origin + dir * d) {
                best = Some((d, l, t));
                if until.is_some() {
                    return f32::NEG_INFINITY;
                }
            }
        }
        best.map_or(end, |(d, _, _)| d)
    };
    let shown = |l: usize| visible.get(l).copied().unwrap_or(true);
    match index.filter(|ix| ix.model == model.id && ix.layers.len() == model.layers.len()) {
        Some(ix) => ix.along(origin, dir, end, |l, b| {
            let all = &model.layers[l].indices;
            let block = all.get(3 * TRI_BLOCK * b..(3 * TRI_BLOCK * (b + 1)).min(all.len())).filter(|_| shown(l));
            block.map_or(f32::INFINITY, |block| look(l, b, block))
        }),
        None => for l in (0..model.layers.len()).filter(|&l| shown(l)) {
            for (b, block) in model.layers[l].indices.chunks(3 * TRI_BLOCK).enumerate() {
                if look(l, b, block) == f32::NEG_INFINITY {
                    break;
                }
            }
        },
    }
    best.map(|(_, l, t)| (l, t))
}

/// Every triangle of the visible layers the ray `origin + t·dir` (t > 0) goes through, with
/// where along it: (t, layer, triangle), the nearest first. Unlike [`pick_triangle`] it keeps
/// what lies behind the first hit, so a view that cuts the model can tell what its cut goes
/// through at the cursor. With `index` (the model at rest), blocks the ray misses are skipped.
pub fn hits_along(
    model: &Model,
    visible: &[bool],
    origin: Vec3,
    dir: Vec3,
    hidden: &dyn Fn(usize, u32) -> bool,
    index: Option<&PickIndex>,
) -> Vec<(f32, usize, usize)> {
    let mut hits = Vec::new();
    let mut look = |l: usize, b: usize, block: &[u32]| {
        let pos = &model.layers[l].positions;
        let at = |i: u32| {
            let i = 3 * i as usize;
            Vec3::new(pos[i], pos[i + 1], pos[i + 2])
        };
        for (i, tri) in block.chunks_exact(3).enumerate() {
            if tri.iter().any(|&i| 3 * i as usize + 2 >= pos.len()) || hidden(l, tri[0]) {
                continue;
            }
            let (a, b2, c) = (at(tri[0]), at(tri[1]), at(tri[2]));
            let (e1, e2) = (b2 - a, c - a);
            let h = dir.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let f = 1.0 / det;
            let s = origin - a;
            let u = f * s.dot(h);
            let q = s.cross(e1);
            let v = f * dir.dot(q);
            if !(0.0..=1.0).contains(&u) || v < 0.0 || u + v > 1.0 {
                continue;
            }
            let d = f * e2.dot(q);
            if d > 0.0 {
                hits.push((d, l, b * TRI_BLOCK + i));
            }
        }
    };
    let shown = |l: usize| visible.get(l).copied().unwrap_or(true);
    match index.filter(|ix| ix.model == model.id && ix.layers.len() == model.layers.len()) {
        Some(ix) => ix.along(origin, dir, f32::INFINITY, |l, b| {
            let all = &model.layers[l].indices;
            if let Some(block) = all.get(3 * TRI_BLOCK * b..(3 * TRI_BLOCK * (b + 1)).min(all.len())).filter(|_| shown(l)) {
                look(l, b, block);
            }
            f32::INFINITY
        }),
        None => for l in (0..model.layers.len()).filter(|&l| shown(l)) {
            for (b, block) in model.layers[l].indices.chunks(3 * TRI_BLOCK).enumerate() {
                look(l, b, block);
            }
        },
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    hits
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
