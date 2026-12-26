//! Drawing less of a large model: only what is in view, and of that only what shows.
//!
//! A layer's triangles go to the GPU in another order than the model has them: by where their
//! element lies (a grid of cells over the model, a chunk per cell), in each chunk the largest
//! elements first, the opaque triangles apart from the transparent ones. A frame then draws,
//! per chunk, nothing when its box is out of view. While the view moves it draws only the start
//! of a chunk's triangles: up to the first element that would be smaller on screen than a pixel
//! or so at the chunk's nearest point. So a town hall turned round leaves out its bolts and
//! brackets until it stands still, and the same model seen from inside a room leaves out the
//! rest of the building.
//!
//! The model itself is not touched: picking, edges and cut faces work from its own order.

use crate::model::Layer;
use super::occlusion::{Face, Occlusion};
use glam::{Mat4, Vec3, Vec4};
use std::collections::BTreeMap;

/// An element narrower than this on screen (pixels) is left out while the view moves.
pub const SMALLEST: f32 = 2.0;
/// How many cells the grid has along the model's longest side.
pub const CELLS: f32 = 16.0;
/// How many cells along the longest side for a model of `triangles`: more for a heavy one, so
/// that a chunk stays small enough to lie behind something as a whole.
pub fn cells(triangles: usize) -> f32 {
    CELLS * (triangles as f32 / 2.0e6).cbrt().clamp(1.0, 2.0)
}
/// Triangles that belong to no element are taken this many indices at a time.
const RUN: usize = 30_000;

/// The triangles of the elements of one cell, opaque or transparent.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub min: Vec3,
    pub max: Vec3,
    /// Its first index in the layer's reordered indices.
    pub start: u32,
    /// Per element, the largest first: its radius, and the indices up to and with it.
    pub steps: Vec<(f32, u32)>,
    /// Per element, where its triangles lie in the layer's own indices.
    pub ranges: Vec<(u32, u32)>,
    pub glass: bool,
    /// All of it lies in the closed bodies of its elements (`Layer::inside`).
    pub inside: bool,
    /// Largest opaque faces of the first element, which survives every detail level.
    pub faces: Vec<Face>,
}

/// A layer's triangles as the GPU gets them.
#[derive(Debug, Default)]
pub struct Chunked {
    pub indices: Vec<u32>,
    pub chunks: Vec<Chunk>,
}

/// What a frame sees: for leaving chunks and small elements out.
#[derive(Debug, Clone, Copy)]
pub struct Sight {
    /// Model to clip space.
    pub clip: Mat4,
    /// The eye, in the model's coordinates.
    pub eye: Vec3,
    /// Pixels a length of 1 takes at distance 1 (or anywhere, with a parallel projection).
    pub scale: f32,
    pub parallel: bool,
    /// Draw everything (the exploded view moves elements out of their chunks).
    pub all: bool,
    /// The camera stands still: every element in view is drawn, however small. A field of tiles
    /// each smaller than a pixel is a surface all the same, so the small is only left out while
    /// the view moves.
    pub still: bool,
    /// Bodies are closed: nothing cuts them, sees through them or leaves them out, so what lies
    /// within them shows nowhere.
    pub closed: bool,
}

/// Puts a layer's triangles in chunks. `origin` and `cell` are the grid of the whole model.
pub fn chunked(layer: &Layer, origin: Vec3, cell: f32) -> Chunked {
    chunked_with_units(layer, origin, cell, &[])
}

/// [`chunked_with_units`] of many layers, each with the unit of its vertices, at the same time.
pub fn chunked_layers(layers: Vec<(&Layer, &[u32])>, origin: Vec3, cell: f32) -> Vec<Chunked> {
    bim_projection::parallel::each(layers, |(layer, _)| layer.indices.len(), 200_000, |(layer, units)| chunked_with_units(layer, origin, cell, units))
}

pub fn chunked_with_units(layer: &Layer, origin: Vec3, cell: f32, units: &[u32]) -> Chunked {
    let point = |i: u32| {
        let k = i as usize * 3;
        layer.positions.get(k..k + 3).map_or(Vec3::ZERO, |p| Vec3::new(p[0], p[1], p[2]))
    };
    let glassy = |i: u32| layer.colors.as_ref().and_then(|c| c.get(i as usize)).is_some_and(|c| c[3] < 253);
    // the elements' ranges, and what lies between them in runs
    let mut ranges: Vec<(usize, usize, bool, bool)> = Vec::new();
    let mut at = 0usize;
    let loose = |from: usize, to: usize, ranges: &mut Vec<(usize, usize, bool, bool)>| {
        let mut from = from;
        while from < to {
            let end = (from + RUN).min(to);
            ranges.push((from, end, false, false));
            from = end;
        }
    };
    for &(_, first, count) in &layer.elements {
        let (first, end) = (first as usize, ((first + count) as usize).min(layer.indices.len()));
        if first > at {
            loose(at, first, &mut ranges);
        }
        if end > first.max(at) {
            ranges.push((first.max(at), end, true, false));
            at = end;
        }
    }
    loose(at, layer.indices.len() / 3 * 3, &mut ranges);

    // what lies within its element apart from the rest of it
    if !layer.inside.is_empty() {
        let mut runs = layer.inside.iter().map(|&(first, count)| (first as usize, (first + count) as usize)).peekable();
        let mut split = Vec::with_capacity(ranges.len());
        for (from, to, element, _) in ranges {
            let mut from = from;
            while let Some(&(first, end)) = runs.peek().filter(|r| r.0 < to) {
                let (first, stop) = (first.max(from), end.min(to));
                if first > from {
                    split.push((from, first, element, false));
                }
                if stop > first {
                    split.push((first, stop, element, true));
                }
                from = from.max(stop);
                if end > to {
                    break;
                }
                runs.next();
            }
            if to > from {
                split.push((from, to, element, false));
            }
        }
        ranges = split;
    }

    struct Part {
        radius: f32,
        min: Vec3,
        max: Vec3,
        range: (u32, u32),
        indices: Vec<u32>,
    }
    // by cell, by within its element or not, and by glass or not
    let mut cells: BTreeMap<([i32; 3], bool, bool), Vec<Part>> = BTreeMap::new();
    for (from, to, element, inside) in ranges {
        let slice = &layer.indices[from..to];
        let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for &i in slice {
            let p = point(i);
            min = min.min(p);
            max = max.max(p);
        }
        let radius = if element { (max - min).length() / 2.0 } else { f32::INFINITY };
        let key = (((min + max) / 2.0 - origin) / cell.max(1e-6)).floor().as_ivec3().to_array();
        let (mut solid, mut glass) = (Vec::new(), Vec::new());
        for t in slice.chunks_exact(3) {
            if glassy(t[0]) || glassy(t[1]) || glassy(t[2]) { &mut glass } else { &mut solid }.extend_from_slice(t);
        }
        for (indices, is_glass) in [(solid, false), (glass, true)] {
            if !indices.is_empty() {
                cells.entry((key, inside, is_glass)).or_default().push(Part { radius, min, max, range: (from as u32, to as u32), indices });
            }
        }
    }
    let mut out = Chunked { indices: Vec::with_capacity(layer.indices.len()), chunks: Vec::with_capacity(cells.len()) };
    for ((_, inside, glass), mut parts) in cells {
        parts.sort_by(|a, b| b.radius.total_cmp(&a.radius));
        let start = out.indices.len() as u32;
        let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let mut steps = Vec::with_capacity(parts.len());
        let mut ranges = Vec::with_capacity(parts.len());
        for part in parts {
            min = min.min(part.min);
            max = max.max(part.max);
            out.indices.extend(part.indices);
            steps.push((part.radius, out.indices.len() as u32 - start));
            ranges.push(part.range);
        }
        let mut faces = Vec::new();
        if !glass {
            // A mixed-unit triangle might be partly hidden. It cannot certify coverage.
            let mut areas = [0.0; 2];
            let end = (start + steps[0].1) as usize;
            for tri in out.indices[start as usize..end].chunks_exact(3) {
                let ids = [tri[0], tri[1], tri[2]];
                let [unit, b, c] = ids.map(|i| units.get(i as usize).copied().unwrap_or(0));
                if unit != b || unit != c { continue; }
                let points = ids.map(point);
                let area = (points[1] - points[0]).cross(points[2] - points[0]).length_squared();
                if !area.is_finite() || area <= areas[1] { continue; }
                let slot = usize::from(area <= areas[0]);
                if slot == 0 { areas[1] = areas[0]; }
                areas[slot] = area;
                if faces.len() == 2 { faces.pop(); }
                faces.insert(slot, Face { points, unit });
            }
        }
        out.chunks.push(Chunk { min, max, start, steps, ranges, glass, inside, faces });
    }
    out
}

/// The six sides of what a camera sees, as planes of the model: worked out once a frame, after
/// which a box takes one corner a side.
#[derive(Debug, Clone, Copy)]
pub struct Sides([Vec4; 6]);

impl Sides {
    pub fn new(clip: &Mat4) -> Self {
        let [x, y, z, w] = [0, 1, 2, 3].map(|k| clip.row(k));
        Self([w + x, w - x, w + y, w - y, z, w - z])
    }

    /// Whether a box shows in the frame at all: not when every corner lies beyond one side of what
    /// the camera sees (one on the side itself, within what the numbers hold, counts as seen).
    pub fn meet(&self, min: Vec3, max: Vec3) -> bool {
        self.0.iter().all(|side| {
            let n = side.truncate();
            // the corner that lies furthest on the inner side
            let corner = Vec3::select(n.cmpge(Vec3::ZERO), max, min);
            let room = 1e-6 * (n.abs().dot(corner.abs()) + side.w.abs());
            n.dot(corner) + side.w >= -room
        })
    }
}

/// Whether a box shows in the frame at all ([`Sides::meet`]).
pub fn in_view(clip: &Mat4, min: Vec3, max: Vec3) -> bool {
    Sides::new(clip).meet(min, max)
}

/// A chunk in a frame, and how many of its elements are drawn, the largest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub layer: u32,
    pub chunk: u32,
    pub steps: u32,
}

/// The chunks of a layer in view: those to draw in `shown`, and those wholly behind something
/// else (`hidden` says so per chunk, or `mask`) in `behind`.
pub fn parts(chunks: &[Chunk], sight: &Sight, layer: u32, hidden: &[bool], mask: &Occlusion, shown: &mut Vec<Part>, behind: &mut Vec<Part>) {
    let sides = Sides::new(&sight.clip);
    for (k, chunk) in chunks.iter().enumerate() {
        let steps = chunk.steps_within(sight, &sides);
        if steps == 0 {
            continue;
        }
        let part = Part { layer, chunk: k as u32, steps };
        let covered = !sight.all && (hidden.get(k) == Some(&true) || mask.hides(chunk.min, chunk.max));
        if covered { &mut *behind } else { &mut *shown }.push(part);
    }
}

/// Adds the index range of `part` to `out`; one that follows the last is drawn with it as one.
pub fn add_range(out: &mut Vec<(u32, u32, u32)>, layer: u32, from: u32, to: u32) {
    if from == to {
        return;
    }
    match out.last_mut() {
        Some((l, _, end)) if *l == layer && *end == from => *end = to,
        _ => out.push((layer, from, to)),
    }
}

/// The feature edges of a layer (pairs of its vertices) in the order of its chunks, so a frame
/// draws those of the elements it draws and no others.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ChunkedEdges {
    pub lines: Vec<u32>,
    /// Per element, in the order of the chunks and their steps, where its edges end in `lines`.
    ends: Vec<u32>,
    /// Per chunk, its first element in `ends`.
    first: Vec<u32>,
}

impl ChunkedEdges {
    pub fn new(lines: &[u32], indices: &[u32], vertices: usize, chunks: &[Chunk]) -> Self {
        // which element a vertex is of
        let mut owner = vec![0u32; vertices];
        let mut first = Vec::with_capacity(chunks.len());
        let mut n = 0u32;
        for chunk in chunks {
            first.push(n);
            for &(from, to) in &chunk.ranges {
                for &v in &indices[from as usize..to as usize] {
                    if let Some(o) = owner.get_mut(v as usize) {
                        *o = n;
                    }
                }
                n += 1;
            }
        }
        let of = |line: &[u32]| owner.get(line[0] as usize).copied().unwrap_or(0) as usize;
        let mut ends = vec![0u32; n as usize];
        if n == 0 {
            return Self { lines: Vec::new(), ends, first };
        }
        for line in lines.chunks_exact(2) {
            ends[of(line)] += 2;
        }
        // where each element's edges begin, moving up to where they end as they are laid
        let mut at = 0;
        for end in &mut ends {
            at += std::mem::replace(end, at);
        }
        let mut sorted = vec![0u32; at as usize];
        for line in lines.chunks_exact(2) {
            let place = &mut ends[of(line)];
            sorted[*place as usize..*place as usize + 2].copy_from_slice(line);
            *place += 2;
        }
        Self { lines: sorted, ends, first }
    }

    /// The range of the edges of the first `steps` elements of a chunk.
    pub fn range(&self, chunk: u32, steps: u32) -> (u32, u32) {
        let Some(&first) = self.first.get(chunk as usize) else { return (0, 0) };
        let end = |k: u32| k.checked_sub(1).map_or(0, |k| self.ends[k as usize]);
        (end(first), end(first + steps))
    }
}

impl Chunk {
    /// How many of its indices a frame draws: none out of view, else those of the elements
    /// large enough to show.
    pub fn shown(&self, sight: &Sight) -> u32 {
        self.end_of(self.shown_steps(sight))
    }

    /// How many indices its first `steps` elements have.
    pub fn end_of(&self, steps: u32) -> u32 {
        steps.checked_sub(1).map_or(0, |k| self.steps[k as usize].1)
    }

    /// How many of its elements a frame draws.
    pub fn shown_steps(&self, sight: &Sight) -> u32 {
        self.steps_within(sight, &Sides::new(&sight.clip))
    }

    /// [`Chunk::shown_steps`], with the sides of `sight` worked out before.
    fn steps_within(&self, sight: &Sight, sides: &Sides) -> u32 {
        let all = self.steps.len() as u32;
        if self.inside && sight.closed {
            return 0;
        }
        if sight.all {
            return all;
        }
        if !sides.meet(self.min, self.max) {
            return 0;
        }
        if sight.still {
            return all;
        }
        // the smallest radius that still shows at the chunk's nearest point
        let nearest = (sight.eye.clamp(self.min, self.max) - sight.eye).length();
        let least = SMALLEST / 2.0 / sight.scale.max(1e-6) * if sight.parallel { 1.0 } else { nearest };
        let count = self.steps.partition_point(|s| s.0 >= least);
        // the largest element of a chunk in view always shows, however small
        count.max(1).min(self.steps.len()) as u32
    }
}

/// The index ranges of a layer a frame draws, of its opaque or its transparent chunks; ranges
/// that follow each other are drawn as one.
pub fn draws(chunks: &[Chunk], sight: &Sight, glass: bool, layer: u32, out: &mut Vec<(u32, u32, u32)>) {
    let sides = Sides::new(&sight.clip);
    for chunk in chunks.iter().filter(|c| c.glass == glass) {
        add_range(out, layer, chunk.start, chunk.start + chunk.end_of(chunk.steps_within(sight, &sides)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layer of boxes: each an element of one triangle of `size` at `at`.
    fn layer(parts: &[(Vec3, f32, u8)]) -> Layer {
        let mut layer = Layer { colors: Some(Vec::new()), ..Layer::default() };
        for (k, (at, size, alpha)) in parts.iter().enumerate() {
            for corner in [Vec3::ZERO, Vec3::X * *size, Vec3::Y * *size] {
                layer.positions.extend((*at + corner).to_array());
                layer.normals.extend([0.0, 0.0, 1.0]);
                layer.colors.as_mut().unwrap().push([200, 200, 200, *alpha]);
            }
            let first = k as u32 * 3;
            layer.indices.extend([first, first + 1, first + 2]);
            layer.elements.push((k as u64 + 1, first, 3));
        }
        layer
    }

    fn sight(eye: Vec3, target: Vec3) -> Sight {
        let clip = Mat4::perspective_rh(1.0, 1.0, 0.1, 10_000.0) * Mat4::look_at_rh(eye, target, Vec3::Y);
        // 1000 pixels high, 1 radian: a length of 1 at distance 1 is some 915 pixels
        Sight { clip, eye, scale: 500.0 / (0.5f32).tan(), parallel: false, all: false, still: false, closed: false }
    }

    #[test]
    fn layers_put_in_chunks_at_the_same_time_are_what_each_is_alone() {
        // (enough for several threads)
        let of = |n: usize| layer(&(0..n).map(|k| (Vec3::new((k % 200) as f32, (k / 200) as f32, 0.0), 0.5 + (k % 7) as f32, if k % 9 == 0 { 100 } else { 255 })).collect::<Vec<_>>());
        let layers = [of(60_000), of(10), of(90_000), Layer::default(), of(50_000)];
        let units: Vec<Vec<u32>> = layers.iter().map(|l| (0..l.vertex_count() as u32).map(|v| v / 3 + 1).collect()).collect();
        let together = chunked_layers(layers.iter().zip(&units).map(|(l, u)| (l, &u[..])).collect(), Vec3::ZERO, 10.0);
        assert_eq!(together.len(), layers.len());
        for ((layer, units), made) in layers.iter().zip(&units).zip(&together) {
            let alone = chunked_with_units(layer, Vec3::ZERO, 10.0, units);
            assert!(made.indices == alone.indices && made.chunks == alone.chunks, "{} elements", layer.elements.len());
        }
    }

    #[test]
    fn what_lies_in_a_closed_body_is_left_out_until_that_opens() {
        let mut bars = layer(&[(Vec3::ZERO, 1.0, 255), (Vec3::X * 0.2, 1.0, 255), (Vec3::X * 0.4, 1.0, 255)]);
        bars.inside = vec![(3, 3)];
        let made = chunked(&bars, Vec3::ZERO, 10.0);
        assert_eq!(made.indices.len(), 9);
        let open = sight(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        let drawn = |sight: &Sight| made.chunks.iter().map(|c| c.shown(sight)).sum::<u32>();
        assert_eq!(drawn(&open), 9);
        assert_eq!(drawn(&Sight { closed: true, ..open }), 6);
        // one element in part within, over the border of two: every triangle once
        bars.elements = vec![(1, 0, 9)];
        bars.inside = vec![(0, 3), (6, 3)];
        let made = chunked(&bars, Vec3::ZERO, 10.0);
        assert_eq!(made.indices.len(), 9);
        assert_eq!(made.chunks.iter().map(|c| c.shown(&Sight { closed: true, ..open })).sum::<u32>(), 3);
    }

    #[test]
    fn every_triangle_is_kept_once_and_glass_lies_apart() {
        let l = layer(&[(Vec3::ZERO, 1.0, 255), (Vec3::new(50.0, 0.0, 0.0), 2.0, 255), (Vec3::new(1.0, 1.0, 0.0), 0.5, 80)]);
        let c = chunked(&l, Vec3::ZERO, 10.0);
        let mut all = c.indices.clone();
        all.sort_unstable();
        assert_eq!(all, (0..9).collect::<Vec<u32>>());
        // two cells, and the glass of the first in a chunk of its own
        assert_eq!(c.chunks.len(), 3);
        assert_eq!(c.chunks.iter().filter(|k| k.glass).map(|k| k.steps.len()).collect::<Vec<_>>(), [1]);
        // triangles that belong to no element are kept too
        let mut bare = l.clone();
        bare.elements.remove(1);
        let c = chunked(&bare, Vec3::ZERO, 10.0);
        assert_eq!(c.indices.len(), 9);
    }

    #[test]
    fn a_glass_or_hidden_surface_does_not_obscure_the_next_batch() {
        let sight = sight(Vec3::new(1.0, 1.0, 6.0), Vec3::new(1.0, 1.0, 0.0));
        for (alpha, hidden, expected) in [(255, false, 1), (255, true, 0), (100, false, 0)] {
            let wall = layer(&[(Vec3::ZERO, 4.0, alpha)]);
            let wall = chunked_with_units(&wall, Vec3::ZERO, 1.0, &[1,1,1]);
            let mut mask = Occlusion::default();
            let offsets = [[0.0;4], [0.0,0.0,0.0, if hidden { 1.0 } else { 0.0 }]];
            for face in &wall.chunks[0].faces {
                mask.consider(face, sight.clip, &offsets);
            }
            let items = layer(&[(Vec3::new(1.,1.,-1.),0.5,255), (Vec3::new(2.,2.,-1.),0.5,255)]);
            let parts = chunked(&items, Vec3::ZERO, 0.5);
            let (mut shown, mut behind) = (Vec::new(), Vec::new());
            super::parts(&parts.chunks, &sight, 1, &[], &mask, &mut shown, &mut behind);
            assert_eq!((shown.len(), behind.len()), (2 - expected, expected));
        }
    }

    #[test]
    fn a_chunk_known_to_be_hidden_is_left_out_with_its_edges() {
        // two walls and a bolt on the first, far enough apart for a chunk each
        let l = layer(&[(Vec3::ZERO, 3.0, 255), (Vec3::new(0.5, 0.5, 0.0), 0.01, 255), (Vec3::new(20.0, 0.0, 0.0), 3.0, 255)]);
        let c = chunked(&l, Vec3::ZERO, 10.0);
        assert_eq!(c.chunks.len(), 2);
        // each triangle has its three edges, given in no order at all
        let lines = [6, 7, 0, 1, 3, 4, 7, 8, 1, 2, 4, 5, 8, 6, 2, 0, 5, 3];
        let edges = ChunkedEdges::new(&lines, &l.indices, 9, &c.chunks);
        let drawn = |hidden: &[bool], still: bool, eye: f32| {
            let s = Sight { still, ..sight(Vec3::new(10.0, 1.0, eye), Vec3::new(10.0, 1.01, 0.0)) };
            let (mut shown, mut behind) = (Vec::new(), Vec::new());
            super::parts(&c.chunks, &s, 0, hidden, &Occlusion::default(), &mut shown, &mut behind);
            let mut vertices: Vec<u32> = shown.iter().flat_map(|p| {
                let (a, b) = edges.range(p.chunk, p.steps);
                edges.lines[a as usize..b as usize].to_vec()
            }).collect();
            vertices.sort_unstable();
            vertices.dedup();
            (vertices, behind.len())
        };
        assert_eq!(drawn(&[], true, 400.0), ((0..9).collect(), 0));
        assert_eq!(drawn(&[], false, 400.0), (vec![0, 1, 2, 6, 7, 8], 0), "moving, the edges of the bolt go with it");
        assert_eq!(drawn(&[true, false], true, 400.0), (vec![6, 7, 8], 1));
    }

    #[test]
    fn a_box_with_a_corner_within_every_side_is_in_view_as_when_all_its_corners_are_looked_at() {
        // the plain way: every corner, against every side
        let corners = |clip: &Mat4, min: Vec3, max: Vec3| {
            let mut beyond = [true; 6];
            for k in 0..8 {
                let c = *clip * Vec3::select(glam::BVec3::new(k & 1 == 0, k & 2 == 0, k & 4 == 0), min, max).extend(1.0);
                let inside = [c.x >= -c.w, c.x <= c.w, c.y >= -c.w, c.y <= c.w, c.z >= 0.0, c.z <= c.w];
                beyond.iter_mut().zip(inside).for_each(|(side, ok)| *side &= !ok);
            }
            !beyond.contains(&true)
        };
        let clips = [
            sight(Vec3::new(30.0, 20.0, 15.0), Vec3::new(3.0, 1.0, 0.0)).clip,
            sight(Vec3::new(3.0, 2.0, 1.0), Vec3::new(-9.0, 4.0, 2.0)).clip,
            Mat4::orthographic_rh(-12.0, 12.0, -8.0, 8.0, -50.0, 50.0) * Mat4::look_at_rh(Vec3::new(5.0, 9.0, 4.0), Vec3::ZERO, Vec3::Z),
        ];
        let (mut seen, mut unseen, mut more) = (0, 0, 0);
        for clip in &clips {
            for k in 0..8000 {
                let min = (Vec3::new((k % 20) as f32, (k / 20 % 20) as f32, (k / 400) as f32) - 10.0) * 4.0;
                let max = min + Vec3::new(3.0, 1.0 + (k % 3) as f32, 2.0);
                let shows = corners(clip, min, max);
                let counts = in_view(clip, min, max);
                assert!(counts || !shows, "{min} {max} is left out");
                more += usize::from(counts && !shows);
                *if shows { &mut seen } else { &mut unseen } += 1;
            }
        }
        assert!(seen > 500 && unseen > 5000, "{seen} {unseen}");
        assert!(more < 10, "{more} on the very border");
    }

    #[test]
    fn what_is_out_of_view_or_too_small_is_not_drawn() {
        // a wall and a bolt beside it, and a second wall far to the side
        let l = layer(&[(Vec3::ZERO, 3.0, 255), (Vec3::new(0.5, 0.5, 0.0), 0.01, 255), (Vec3::new(500.0, 0.0, 0.0), 3.0, 255)]);
        let c = chunked(&l, Vec3::ZERO, 10.0);
        let count = |s: &Sight| {
            let mut out = Vec::new();
            draws(&c.chunks, s, false, 0, &mut out);
            out.iter().map(|(_, from, to)| to - from).sum::<u32>()
        };
        // near: the wall and its bolt, not the wall out of view
        assert_eq!(count(&sight(Vec3::new(1.0, 1.0, 5.0), Vec3::new(1.0, 1.0, 0.0))), 6);
        // from 400 m the bolt is a fiftieth of a pixel: the wall alone
        assert_eq!(count(&sight(Vec3::new(1.0, 1.0, 400.0), Vec3::new(1.0, 1.01, 0.0))), 3);
        // standing still, the bolt is drawn again; what is out of view is not
        assert_eq!(count(&Sight { still: true, ..sight(Vec3::new(1.0, 1.0, 400.0), Vec3::new(1.0, 1.01, 0.0)) }), 6);
        // the exploded view draws everything
        assert_eq!(count(&Sight { all: true, ..sight(Vec3::new(1.0, 1.0, 400.0), Vec3::new(1.0, 1.01, 0.0)) }), 9);
        // a chunk in view shows its largest element however small it is
        let far = sight(Vec3::new(1.0, 1.0, 9000.0), Vec3::new(1.0, 1.01, 0.0));
        assert!(count(&far) >= 3);
    }
}
