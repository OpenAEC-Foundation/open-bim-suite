//! Clash detection between the elements of the open models, on their meshes.
//!
//! Two elements clash **hard** when their surfaces cross and one reaches further than the
//! tolerance through the other's surface: elements that only touch (a wall on a floor) do not
//! clash. An element that lies wholly inside another clashes too. Two elements clash on
//! **clearance** when they do not cross and come nearer than the clearance asked for.
//!
//! The work is in two steps: the boxes of the elements, looked up in a grid of cells, give the pairs that can
//! clash; for each pair the triangles in the part their boxes share are tested one against one.

use glam::Vec3;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub type Triangle = [Vec3; 3];

/// An element as the clash test sees it: its mesh and its box (metres).
#[derive(Debug, Clone)]
pub struct Solid {
    /// Shared: a side of a test takes its elements without copying their meshes.
    pub triangles: Arc<Vec<Triangle>>,
    pub min: Vec3,
    pub max: Vec3,
}

impl Solid {
    /// An element of these triangles; none without one.
    pub fn new(triangles: Vec<Triangle>) -> Option<Solid> {
        let first = *triangles.first()?;
        let (min, max) = triangles.iter().flatten().fold((first[0], first[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        Some(Solid { triangles: Arc::new(triangles), min, max })
    }
}

/// What is looked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Test {
    /// Elements that cross by more than `tolerance` (metres).
    Hard { tolerance: f32 },
    /// Elements nearer than `distance` (metres) that do not cross.
    Clearance { distance: f32 },
    /// The first element lies above the second, its underside less than `distance` (metres)
    /// over the second's top, the two overlapping in plan (by their boxes). Within one set
    /// either may be the upper.
    Above { distance: f32 },
}

pub use crate::app::kinds::validator::clash::Kind;

/// A clash of element `a` of the first set with element `b` of the second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clash {
    pub a: usize,
    pub b: usize,
    pub kind: Kind,
    /// Where: the middle of where they cross, or between their nearest points.
    pub at: Vec3,
    /// How far they cross, or how far they are apart (metres).
    pub distance: f32,
    /// For a clash on clearance, the two nearest points: on `a`, then on `b`. Their distance is
    /// `distance`. None for the other kinds.
    pub nearest: Option<[Vec3; 2]>,
}

/// The clashes of the elements of `first` with those of `second`; with `within`, the two are the
/// same set and each pair is tested once. Stops early, with what it found, when `cancel` is set.
pub fn clashes(first: &[Solid], second: &[Solid], within: bool, test: Test, cancel: &AtomicBool) -> Vec<Clash> {
    clashes_but(first, second, within, test, &|_, _| false, cancel)
}

/// As [`clashes`], leaving out the pairs `skip` names (by their places in `first` and `second`)
/// before they are tested: elements of one model, say, in a test between models.
pub fn clashes_but(first: &[Solid], second: &[Solid], within: bool, test: Test, skip: &(dyn Fn(usize, usize) -> bool + Sync), cancel: &AtomicBool) -> Vec<Clash> {
    let mut out = Vec::new();
    clashes_in_batches(first, second, within, test, skip, &|_, _| None, cancel, &mut |found| {
        out.extend(found);
        true
    });
    out
}

/// The boxes of a set in a grid of cells: what lies near a box is found from the cells it
/// reaches, so the work for one element does not grow with the size of the project. Boxes that
/// reach many cells (a long wall, a slab) are kept apart and looked at for every question.
pub(crate) struct BoxIndex {
    origin: Vec3,
    cell: f32,
    dims: [usize; 3],
    /// Per cell, from `starts[c]` to `starts[c + 1]`, the elements whose box reaches it.
    starts: Vec<u32>,
    members: Vec<u32>,
    /// The boxes too large for the grid.
    big: Vec<u32>,
    /// Where each element comes in the order of where its box starts along x.
    rank: Vec<u32>,
}

/// The most cells a box may reach to stay in the grid.
const MOST_CELLS: usize = 64;
/// The most cells of the grid.
const GRID_CELLS: usize = 1 << 21;
/// Room added around a question, so rounding never lets a pair slip between two cells.
const SLACK: f32 = 1e-4;

impl BoxIndex {
    pub(crate) fn new(set: &[Solid]) -> BoxIndex {
        let mut order: Vec<u32> = (0..set.len() as u32).collect();
        order.sort_by(|&i, &j| set[i as usize].min.x.total_cmp(&set[j as usize].min.x));
        let mut rank = vec![0u32; set.len()];
        for (r, &j) in order.iter().enumerate() {
            rank[j as usize] = r as u32;
        }
        let finite = |s: &Solid| s.min.is_finite() && s.max.is_finite();
        let (lo, hi) = set.iter().filter(|s| finite(s)).fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), s| (lo.min(s.min), hi.max(s.max)));
        // cells as large as the typical element: it reaches a few of them
        let mut sizes: Vec<f32> = set.iter().filter(|s| finite(s)).map(|s| (s.max - s.min).max_element()).collect();
        sizes.sort_by(f32::total_cmp);
        let empty = sizes.is_empty();
        let mut cell = sizes.get(sizes.len() / 2).copied().unwrap_or(1.0).max(0.05);
        let span = if empty { Vec3::ZERO } else { hi - lo };
        let dims_of = |cell: f32| [0, 1, 2].map(|k| ((span[k] / cell) as usize + 1).min(GRID_CELLS));
        while dims_of(cell).iter().try_fold(1usize, |n, &d| n.checked_mul(d)).is_none_or(|n| n > GRID_CELLS) {
            cell *= 1.5;
        }
        let mut index = BoxIndex { origin: if empty { Vec3::ZERO } else { lo }, cell, dims: dims_of(cell), starts: Vec::new(), members: Vec::new(), big: Vec::new(), rank };
        let cells = index.dims.iter().product::<usize>();
        // two passes: how many per cell, then where they go
        let mut counts = vec![0u32; cells + 1];
        let mut inside: Vec<(u32, [usize; 6])> = Vec::with_capacity(set.len());
        for (j, s) in set.iter().enumerate() {
            if !finite(s) {
                continue;
            }
            let r = index.range(s.min, s.max);
            if (r[3] - r[0] + 1) * (r[4] - r[1] + 1) * (r[5] - r[2] + 1) > MOST_CELLS {
                index.big.push(j as u32);
                continue;
            }
            index.cells(r, |c| counts[c + 1] += 1);
            inside.push((j as u32, r));
        }
        for c in 0..cells {
            counts[c + 1] += counts[c];
        }
        let mut fill = counts.clone();
        index.members = vec![0; counts[cells] as usize];
        for (j, r) in inside {
            let mut put = Vec::new();
            index.cells(r, |c| put.push(c));
            for c in put {
                index.members[fill[c] as usize] = j;
                fill[c] += 1;
            }
        }
        index.starts = counts;
        index
    }

    /// The cells a box reaches: lowest and highest cell along each axis.
    fn range(&self, lo: Vec3, hi: Vec3) -> [usize; 6] {
        let at = |p: Vec3, k: usize| (((p[k] - self.origin[k]) / self.cell).floor().max(0.0) as usize).min(self.dims[k] - 1);
        [at(lo, 0), at(lo, 1), at(lo, 2), at(hi, 0), at(hi, 1), at(hi, 2)]
    }

    fn cells(&self, r: [usize; 6], mut each: impl FnMut(usize)) {
        for z in r[2]..=r[5] {
            for y in r[1]..=r[4] {
                for x in r[0]..=r[3] {
                    each((z * self.dims[1] + y) * self.dims[0] + x);
                }
            }
        }
    }

    /// The elements `j` >= `from` of `set` whose boxes lie within `reach` of the box of `a`,
    /// in the order of where their boxes start along x.
    pub(crate) fn near(&self, set: &[Solid], a: &Solid, reach: f32, from: usize) -> Vec<usize> {
        let close = |b: &Solid| (a.min - b.max).max(b.min - a.max).max_element() <= reach;
        let mut found: Vec<usize> = self.big.iter().map(|&j| j as usize).filter(|&j| j >= from && close(&set[j])).collect();
        if a.min.is_finite() && a.max.is_finite() && !self.members.is_empty() {
            let (lo, hi) = (a.min - Vec3::splat(reach + SLACK), a.max + Vec3::splat(reach + SLACK));
            self.cells(self.range(lo, hi), |c| {
                let here = [c % self.dims[0], (c / self.dims[0]) % self.dims[1], c / (self.dims[0] * self.dims[1])];
                for &j in &self.members[self.starts[c] as usize..self.starts[c + 1] as usize] {
                    let j = j as usize;
                    let b = &set[j];
                    // a pair meets in each cell both reach: it is taken in the one where the overlap of the boxes begins
                    let corner = lo.max(b.min);
                    let start = self.range(corner, corner);
                    if j >= from && start[..3] == here && close(b) {
                        found.push(j);
                    }
                }
            });
        }
        found.sort_by_key(|&j| self.rank[j]);
        found
    }
}

/// How many elements of the first set each thread takes at a time.
const BATCH: usize = 64;

/// As [`clashes_but`], handing the clashes over a batch of the first set at a time, in the order
/// of that set; `take` answers whether to go on, so a run that keeps only so many clashes stops
/// when it has them. The elements of a batch are tested on all the processor's cores at once:
/// what is handed over and its order are the same as on one. A pair `known` answers for (by its
/// places in the two sets) is not tested again.
#[allow(clippy::too_many_arguments)]
pub fn clashes_in_batches(first: &[Solid], second: &[Solid], within: bool, test: Test, skip: &(dyn Fn(usize, usize) -> bool + Sync), known: &(dyn Fn(usize, usize) -> Option<Option<Answer>> + Sync), cancel: &AtomicBool, take: &mut dyn FnMut(Vec<Clash>) -> bool) {
    let reach = match test {
        Test::Hard { .. } => 0.0,
        Test::Clearance { distance } | Test::Above { distance } => distance.max(0.0),
    };
    let index = BoxIndex::new(second);
    let index = &index;
    let of = move |i: usize| -> Vec<Clash> {
        let a = &first[i];
        let mut out = Vec::new();
        // those whose boxes come within `reach` of the box of `a`, in the order of their start along x
        for j in index.near(second, a, reach, if within { i + 1 } else { 0 }) {
            let b = &second[j];
            if skip(i, j) {
                continue;
            }
            out.extend(known(i, j).unwrap_or_else(|| test_pair(test, a, b, within)).map(|(swap, kind, at, distance, nearest)| if swap { Clash { a: j, b: i, kind, at, distance, nearest } } else { Clash { a: i, b: j, kind, at, distance, nearest } }));
        }
        out
    };
    #[cfg(not(target_arch = "wasm32"))]
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(32);
    #[cfg(target_arch = "wasm32")]
    let threads = 1;
    let mut start = 0;
    while start < first.len() && !cancel.load(Ordering::Relaxed) {
        let end = (start + BATCH * threads).min(first.len());
        let found: Vec<Clash> = if threads > 1 && end - start > BATCH {
            let of = &of;
            // each thread a run of the batch; their answers in the order of the runs
            std::thread::scope(|scope| {
                let runs: Vec<_> = (start..end).step_by(BATCH).map(|from| scope.spawn(move || (from..(from + BATCH).min(end)).flat_map(of).collect::<Vec<Clash>>())).collect();
                runs.into_iter().flat_map(|run| run.join().unwrap_or_default()).collect()
            })
        } else {
            (start..end).flat_map(&of).collect()
        };
        if !take(found) {
            return;
        }
        start = end;
    }
}

/// Whether the straight line from `p` to `q` goes through the surface of a solid: something
/// standing between an eye and what it looks at.
pub fn segment_hits(solid: &Solid, p: Vec3, q: Vec3) -> bool {
    let (lo, hi) = (p.min(q), p.max(q));
    if lo.cmpgt(solid.max).any() || hi.cmplt(solid.min).any() {
        return false;
    }
    let dir = q - p;
    solid.triangles.iter().any(|t| {
        // Möller–Trumbore, for 0 < s < 1 along the line
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let h = dir.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-12 {
            return false;
        }
        let w = p - t[0];
        let u = w.dot(h) / det;
        let k = w.cross(e1);
        let v = dir.dot(k) / det;
        let s = e2.dot(k) / det;
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && s > 1e-6 && s < 1.0 - 1e-6
    })
}

/// The triangles of a solid that reach into a box.
fn within(solid: &Solid, lo: Vec3, hi: Vec3) -> Vec<Triangle> {
    let reaches = |t: &Triangle| {
        let (min, max) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        min.cmple(hi).all() && max.cmpge(lo).all()
    };
    solid.triangles.iter().filter(|t| reaches(t)).copied().collect()
}

fn normal(t: &Triangle) -> Vec3 {
    (t[1] - t[0]).cross(t[2] - t[0])
}

/// Where triangle `t` crosses the plane through `origin` with unit normal `n`: the two points on
/// the plane, and how far `t` reaches to each side of it.
fn across(t: &Triangle, origin: Vec3, n: Vec3) -> Option<([Vec3; 2], f32)> {
    let d = t.map(|p| (p - origin).dot(n));
    let (above, below) = (d.iter().fold(0.0f32, |m, &x| m.max(x)), d.iter().fold(0.0f32, |m, &x| m.max(-x)));
    if above <= 0.0 || below <= 0.0 {
        return None;
    }
    let mut points = Vec::with_capacity(2);
    for k in 0..3 {
        let (i, j) = (k, (k + 1) % 3);
        if (d[i] > 0.0) != (d[j] > 0.0) && d[i] != d[j] {
            points.push(t[i] + (t[j] - t[i]) * (d[i] / (d[i] - d[j])));
        }
    }
    (points.len() == 2).then(|| ([points[0], points[1]], above.min(below)))
}

/// Where two triangles cross: the middle of the line they share, its length, and how far the
/// one that reaches furthest goes through the other's plane. None when they do not cross, also
/// when they lie in one plane.
fn crossing(s: &Triangle, t: &Triangle) -> Option<(Vec3, f32, f32)> {
    let (ns, nt) = (normal(s).try_normalize()?, normal(t).try_normalize()?);
    let (ps, through_t) = across(s, t[0], nt)?;
    let (pt, through_s) = across(t, s[0], ns)?;
    // both pairs lie on the line the planes share: the part of it in both triangles
    let line = ns.cross(nt).try_normalize()?;
    let along = |p: Vec3| p.dot(line);
    let (s0, s1) = (along(ps[0]).min(along(ps[1])), along(ps[0]).max(along(ps[1])));
    let (t0, t1) = (along(pt[0]).min(along(pt[1])), along(pt[0]).max(along(pt[1])));
    let (from, to) = (s0.max(t0), s1.min(t1));
    if to <= from {
        return None;
    }
    // a point of the line: one of the crossing points, moved along it
    let base = ps[0] + line * ((from + to) / 2.0 - along(ps[0]));
    Some((base, to - from, through_t.max(through_s)))
}

/// Whether a point lies inside a closed mesh: a ray from it crosses the mesh an odd number of
/// times. The ray's direction is skew, so it seldom runs along an edge.
pub(crate) fn inside(p: Vec3, solid: &Solid) -> bool {
    if p.cmplt(solid.min).any() || p.cmpgt(solid.max).any() {
        return false;
    }
    let dir = Vec3::new(0.577_215_7, 0.301_029_99, 0.757_872_1).normalize();
    let mut hits = 0;
    for t in solid.triangles.iter() {
        // Möller–Trumbore
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let h = dir.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-12 {
            continue;
        }
        let s = p - t[0];
        let u = s.dot(h) / det;
        let q = s.cross(e1);
        let v = dir.dot(q) / det;
        if u < 0.0 || v < 0.0 || u + v > 1.0 {
            continue;
        }
        if e2.dot(q) / det > 1e-7 {
            hits += 1;
        }
    }
    hits % 2 == 1
}

/// How two solids clash hard, where, and by how much.
fn hard(a: &Solid, b: &Solid, tolerance: f32) -> Option<(Kind, Vec3, f32, Option<[Vec3; 2]>)> {
    let (lo, hi) = (a.min.max(b.min), a.max.min(b.max));
    // how far the boxes share: no more than that can cross
    let shared = (hi - lo).min_element();
    if shared <= tolerance {
        return None;
    }
    let (ta, tb) = (within(a, lo - Vec3::splat(1e-4), hi + Vec3::splat(1e-4)), within(b, lo - Vec3::splat(1e-4), hi + Vec3::splat(1e-4)));
    let (mut sum, mut weight, mut deepest) = (Vec3::ZERO, 0.0f32, 0.0f32);
    for s in &ta {
        let (smin, smax) = (s[0].min(s[1]).min(s[2]), s[0].max(s[1]).max(s[2]));
        for t in &tb {
            let (tmin, tmax) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if smin.cmpgt(tmax).any() || tmin.cmpgt(smax).any() {
                continue;
            }
            if let Some((at, length, through)) = crossing(s, t) {
                if through > tolerance && length > 1e-6 {
                    sum += at * length;
                    weight += length;
                    deepest = deepest.max(through);
                }
            }
        }
    }
    if weight > 0.0 {
        return Some((Kind::Crossing, sum / weight, deepest.min(shared), None));
    }
    // no surface crosses: one may lie inside the other
    let middle = |s: &Solid| s.triangles.first().map(|t| (t[0] + t[1] + t[2]) / 3.0);
    for (inner, outer) in [(a, b), (b, a)] {
        let fits = inner.min.cmpge(outer.min - Vec3::splat(1e-4)).all() && inner.max.cmple(outer.max + Vec3::splat(1e-4)).all();
        if middle(inner).is_some_and(|p| fits && inside(p, outer)) {
            let size = (inner.max - inner.min).min_element();
            return (size > tolerance).then_some((Kind::Inside, (inner.min + inner.max) / 2.0, size, None));
        }
    }
    None
}

/// How two elements clash: whether the clash lies the other way round (the second element of the
/// pair is the first of the clash), its kind, its place, its distance and its nearest points.
pub type Answer = (bool, Kind, Vec3, f32, Option<[Vec3; 2]>);

/// What a test finds of two elements, from their shapes alone.
fn test_pair(test: Test, a: &Solid, b: &Solid, within: bool) -> Option<Answer> {
    let plain = |found: Option<(Kind, Vec3, f32, Option<[Vec3; 2]>)>| found.map(|(kind, at, d, n)| (false, kind, at, d, n));
    match test {
        Test::Hard { tolerance } => plain(hard(a, b, tolerance.max(0.0))),
        Test::Clearance { distance } => plain(near(a, b, distance)),
        // the upper one comes first: within one set it may be either
        Test::Above { distance } => plain(above(a, b, distance)).or_else(|| if within { above(b, a, distance).map(|(kind, at, d, n)| (true, kind, at, d, n)) } else { None }),
    }
}

/// Whether `a` lies above `b` within `distance`: their boxes overlap in plan and the underside
/// of `a` is no more than `distance` over the top of `b` (no less than none: an element that
/// goes into the other is a crossing). Where: halfway the gap, in the middle of the overlap;
/// how far: the gap.
fn above(a: &Solid, b: &Solid, distance: f32) -> Option<(Kind, Vec3, f32, Option<[Vec3; 2]>)> {
    let (lo, hi) = (a.min.max(b.min), a.max.min(b.max));
    if hi.x - lo.x <= 1e-4 || hi.y - lo.y <= 1e-4 {
        return None;
    }
    let gap = a.min.z - b.max.z;
    if gap < -1e-4 || gap >= distance {
        return None;
    }
    let gap = gap.max(0.0);
    let (x, y) = ((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let (p, q) = (Vec3::new(x, y, a.min.z), Vec3::new(x, y, b.max.z));
    Some((Kind::Above, (p + q) / 2.0, gap, Some([p, q])))
}

/// The nearest points of a point and a triangle.
pub(crate) fn nearest_on(p: Vec3, t: &Triangle) -> Vec3 {
    // Ericson, Real-Time Collision Detection 5.1.5
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// The nearest points of two segments.
fn nearest_between(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    // Ericson, Real-Time Collision Detection 5.1.9
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let (s, t);
    if a <= 1e-12 && e <= 1e-12 {
        return (p1, p2);
    }
    if a <= 1e-12 {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e <= 1e-12 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s0 = if denom > 1e-12 { ((b * f - c * e) / denom).clamp(0.0, 1.0) } else { 0.0 };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    (p1 + d1 * s, p2 + d2 * t)
}

/// The nearest points of two triangles that do not cross: a corner of one and the other, or two
/// of their edges.
fn nearest(s: &Triangle, t: &Triangle) -> (Vec3, Vec3) {
    let mut best = (s[0], nearest_on(s[0], t));
    let mut least = best.0.distance_squared(best.1);
    let mut take = |p: Vec3, q: Vec3| {
        let d = p.distance_squared(q);
        if d < least {
            least = d;
            best = (p, q);
        }
    };
    for k in 0..3 {
        take(s[k], nearest_on(s[k], t));
        let on_s = nearest_on(t[k], s);
        take(on_s, t[k]);
        for m in 0..3 {
            let (p, q) = nearest_between(s[k], s[(k + 1) % 3], t[m], t[(m + 1) % 3]);
            take(p, q);
        }
    }
    best
}

/// Whether two solids that do not cross are nearer than `distance`: where, and how far apart.
fn near(a: &Solid, b: &Solid, distance: f32) -> Option<(Kind, Vec3, f32, Option<[Vec3; 2]>)> {
    let grow = Vec3::splat(distance.max(0.0));
    let (lo, hi) = (a.min.max(b.min) - grow, a.max.min(b.max) + grow);
    let (ta, tb) = (within(a, lo, hi), within(b, lo, hi));
    let mut best: Option<([Vec3; 2], f32)> = None;
    for s in &ta {
        let (smin, smax) = (s[0].min(s[1]).min(s[2]) - grow, s[0].max(s[1]).max(s[2]) + grow);
        for t in &tb {
            let (tmin, tmax) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if smin.cmpgt(tmax).any() || tmin.cmpgt(smax).any() {
                continue;
            }
            // crossing elements are a hard clash, not one on clearance
            if crossing(s, t).is_some_and(|(_, length, through)| length > 1e-6 && through > 1e-5) {
                return None;
            }
            let (p, q) = nearest(s, t);
            let d = p.distance(q);
            if d < distance && best.is_none_or(|(_, least)| d < least) {
                best = Some(([p, q], d));
            }
        }
    }
    best.map(|(points, d)| (Kind::Near, (points[0] + points[1]) / 2.0, d, Some(points)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box from `lo` to `hi` as twelve triangles, facing out.
    pub(crate) fn block(lo: [f32; 3], hi: [f32; 3]) -> Solid {
        let p = |i: usize| Vec3::new(if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] });
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let triangles = quads.iter().flat_map(|q| [[p(q[0]), p(q[1]), p(q[2])], [p(q[0]), p(q[2]), p(q[3])]]).collect();
        Solid::new(triangles).unwrap()
    }

    fn run(a: Solid, b: Solid, test: Test) -> Vec<Clash> {
        clashes(&[a], &[b], false, test, &AtomicBool::new(false))
    }

    #[test]
    fn many_elements_clash_as_one_by_one_and_a_run_stops_when_it_has_enough() {
        // 5000 posts in a row, each through the next: more than the cores take in one go
        // (every other one a little aside and higher, so their faces cross instead of lying in one plane)
        let posts: Vec<Solid> = (0..5000)
            .map(|k| {
                let (x, off) = (k as f32 * 0.5, (k % 2) as f32 * 0.1);
                block([x, off, off], [x + 0.7, off + 0.3, off + 3.0])
            })
            .collect();
        let hard = Test::Hard { tolerance: 0.002 };
        let found = clashes(&posts, &posts, true, hard, &AtomicBool::new(false));
        // each with the one after it, in the order of the row
        assert_eq!(found.len(), 4999);
        assert!(found.iter().enumerate().all(|(k, c)| (c.a, c.b) == (k, k + 1)), "{:?}", &found[..3]);
        // asked to stop at a hundred: no more than the batch that reached it is tested
        let (mut kept, mut batches) = (0, 0);
        clashes_in_batches(&posts, &posts, true, hard, &|_, _| false, &|_, _| None, &AtomicBool::new(false), &mut |found| {
            kept += found.len();
            batches += 1;
            kept < 100
        });
        assert!(kept >= 100 && kept < 4999 && batches >= 1, "{kept} in {batches}");
    }

    #[test]
    fn a_wall_standing_on_a_floor_does_not_clash_and_one_sunk_into_it_does() {
        let floor = || block([0.0, 0.0, -0.2], [5.0, 5.0, 0.0]);
        let hard = Test::Hard { tolerance: 0.002 };
        assert!(run(block([1.0, 1.0, 0.0], [1.2, 4.0, 3.0]), floor(), hard).is_empty(), "touching");
        // sunk 1 mm: within the tolerance
        assert!(run(block([1.0, 1.0, -0.001], [1.2, 4.0, 3.0]), floor(), hard).is_empty(), "within tolerance");
        let found = run(block([1.0, 1.0, -0.05], [1.2, 4.0, 3.0]), floor(), hard);
        assert_eq!(found.len(), 1);
        let c = found[0];
        assert_eq!(c.kind, Kind::Crossing);
        assert!((c.distance - 0.05).abs() < 1e-3, "{c:?}");
        assert!(c.at.x > 0.9 && c.at.x < 1.3 && c.at.y > 0.9 && c.at.y < 4.1 && c.at.z.abs() < 0.06, "{c:?}");
    }

    #[test]
    fn a_duct_through_a_beam_clashes_and_one_inside_a_wall_too() {
        let beam = block([0.0, 0.0, 2.6], [6.0, 0.3, 3.0]);
        let duct = block([2.0, -1.0, 2.7], [2.4, 2.0, 2.9]);
        let found = run(duct, beam, Test::Hard { tolerance: 0.002 });
        assert_eq!((found.len(), found[0].kind), (1, Kind::Crossing));
        // a pipe cast wholly into a wall: no surface crosses
        let found = run(block([1.0, 0.05, 1.0], [2.0, 0.15, 1.1]), block([0.0, 0.0, 0.0], [5.0, 0.2, 3.0]), Test::Hard { tolerance: 0.002 });
        assert_eq!((found.len(), found[0].kind), (1, Kind::Inside));
    }

    #[test]
    fn elements_nearer_than_the_clearance_are_found_with_their_distance() {
        let (pipe, wall) = (|| block([0.0, 0.03, 0.0], [3.0, 0.08, 0.05]), || block([0.0, -0.2, 0.0], [3.0, 0.0, 3.0]));
        let found = run(pipe(), wall(), Test::Clearance { distance: 0.05 });
        assert_eq!((found.len(), found[0].kind), (1, Kind::Near));
        assert!((found[0].distance - 0.03).abs() < 1e-4, "{:?}", found[0]);
        assert!(run(pipe(), wall(), Test::Clearance { distance: 0.02 }).is_empty());
        // far apart: no hard clash either
        assert!(run(pipe(), wall(), Test::Hard { tolerance: 0.002 }).is_empty());
    }

    #[test]
    fn a_clearance_clash_names_its_two_nearest_points() {
        // facing sides 30 mm apart in y: the point on the pipe lies at y = 0.03, the one on the wall at y = 0
        let found = run(block([0.0, 0.03, 0.0], [3.0, 0.08, 0.05]), block([0.0, -0.2, 0.0], [3.0, 0.0, 3.0]), Test::Clearance { distance: 0.05 });
        let [p, q] = found[0].nearest.expect("points");
        assert!((p.y - 0.03).abs() < 1e-5 && q.y.abs() < 1e-5, "{p:?} {q:?}");
        assert!((p.x - q.x).abs() < 1e-5 && (p.z - q.z).abs() < 1e-5, "straight across: {p:?} {q:?}");
        assert!((p.distance(q) - found[0].distance).abs() < 1e-6);
        // two blocks diagonal to each other: edge to edge, 0.3 across in x and 0.4 across in y, so 0.5 apart
        let found = run(block([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), block([1.3, 1.4, 0.0], [2.0, 2.0, 1.0]), Test::Clearance { distance: 0.6 });
        let [p, q] = found[0].nearest.expect("points");
        assert!((p.x - 1.0).abs() < 1e-5 && (p.y - 1.0).abs() < 1e-5, "{p:?}");
        assert!((q.x - 1.3).abs() < 1e-5 && (q.y - 1.4).abs() < 1e-5, "{q:?}");
        assert!((found[0].distance - 0.5).abs() < 1e-5 && (p.distance(q) - 0.5).abs() < 1e-5, "{:?}", found[0]);
        // a block over a floor, its underside 0.12 up: the nearest points lie 0.12 apart in z
        let found = run(block([0.5, 0.5, 0.12], [1.0, 1.0, 1.0]), block([-5.0, -5.0, -1.0], [5.0, 5.0, 0.0]), Test::Clearance { distance: 0.2 });
        let [p, q] = found[0].nearest.unwrap();
        assert!((p.z - 0.12).abs() < 1e-5 && q.z.abs() < 1e-5, "{p:?} {q:?}");
        // a hard clash has none
        assert!(run(block([0.0, 0.0, -0.1], [1.0, 1.0, 1.0]), block([-5.0, -5.0, -1.0], [5.0, 5.0, 0.0]), Test::Hard { tolerance: 0.002 })[0].nearest.is_none());
    }

    #[test]
    fn a_pipe_over_a_cabinet_is_found_within_the_distance_asked() {
        // a cabinet of 1 × 0.6 m, 2 m high; a pipe over it 0.3 m up, then 0.5 m, then one beside it
        let cabinet = || block([0.0, 0.0, 0.0], [1.0, 0.6, 2.0]);
        let pipe = |z: f32| block([0.2, -1.0, z], [0.35, 2.0, z + 0.15]);
        let test = Test::Above { distance: 0.4 };
        let found = run(pipe(2.3), cabinet(), test);
        assert_eq!((found.len(), found[0].kind), (1, Kind::Above), "{found:?}");
        // the gap is 0.3 m: from the top of the cabinet to the underside of the pipe
        assert!((found[0].distance - 0.3).abs() < 1e-5 && (found[0].at.z - 2.15).abs() < 1e-5, "{:?}", found[0]);
        let [p, q] = found[0].nearest.expect("points");
        assert!((p.z - 2.3).abs() < 1e-5 && (q.z - 2.0).abs() < 1e-5 && (p.x - q.x).abs() < 1e-5 && (p.y - q.y).abs() < 1e-5, "{p:?} {q:?}");
        // too far up, beside the cabinet, and under it (the first side has to be the upper one)
        assert!(run(pipe(2.5), cabinet(), test).is_empty(), "0.5 m is too far");
        assert!(run(block([1.2, -1.0, 2.3], [1.35, 2.0, 2.45]), cabinet(), test).is_empty(), "beside");
        assert!(run(cabinet(), pipe(2.3), test).is_empty(), "under");
        // resting on it counts; one that goes into it does not (that is a crossing)
        assert_eq!(run(pipe(2.0), cabinet(), test).len(), 1);
        assert!(run(pipe(1.9), cabinet(), test).is_empty());
    }

    #[test]
    fn within_one_set_either_one_may_be_the_upper() {
        let set = [block([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), block([0.2, 0.2, 1.2], [0.8, 0.8, 1.5])];
        let found = clashes(&set, &set, true, Test::Above { distance: 0.5 }, &AtomicBool::new(false));
        assert_eq!(found.iter().map(|c| (c.a, c.b, c.kind)).collect::<Vec<_>>(), [(1, 0, Kind::Above)]);
        assert!((found[0].distance - 0.2).abs() < 1e-5);
    }

    #[test]
    fn a_wall_between_an_eye_and_a_sign_stands_in_the_line_of_sight() {
        let wall = block([2.0, -2.0, 0.0], [2.2, 2.0, 3.0]);
        assert!(segment_hits(&wall, Vec3::new(0.0, 0.0, 1.6), Vec3::new(5.0, 0.0, 2.4)));
        // over the wall, beside it, and a line that ends before it
        assert!(!segment_hits(&wall, Vec3::new(0.0, 0.0, 3.5), Vec3::new(5.0, 0.0, 3.5)));
        assert!(!segment_hits(&wall, Vec3::new(0.0, 3.0, 1.6), Vec3::new(5.0, 3.0, 2.4)));
        assert!(!segment_hits(&wall, Vec3::new(0.0, 0.0, 1.6), Vec3::new(1.5, 0.0, 1.6)));
    }

    #[test]
    fn pairs_left_out_are_not_found() {
        let set = [block([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), block([0.5, 0.5, 0.5], [1.5, 1.5, 1.5]), block([0.8, 0.8, 0.8], [2.0, 2.0, 2.0])];
        let test = Test::Hard { tolerance: 0.002 };
        assert_eq!(clashes(&set, &set, true, test, &AtomicBool::new(false)).len(), 3);
        // the first two are of one model
        let found = clashes_but(&set, &set, true, test, &|i, j| i.max(j) < 2, &AtomicBool::new(false));
        assert_eq!(found.iter().map(|c| (c.a, c.b)).collect::<Vec<_>>(), [(0, 2), (1, 2)]);
    }

    #[test]
    fn a_set_against_itself_gives_each_pair_once() {
        let set = [block([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), block([0.5, 0.5, 0.5], [1.5, 1.5, 1.5]), block([5.0, 5.0, 5.0], [6.0, 6.0, 6.0])];
        let found = clashes(&set, &set, true, Test::Hard { tolerance: 0.002 }, &AtomicBool::new(false));
        assert_eq!(found.iter().map(|c| (c.a, c.b)).collect::<Vec<_>>(), [(0, 1)]);
    }
}

#[cfg(test)]
mod scale_tests {
    use super::tests::block;
    use super::*;
    use std::time::Instant;

    /// A synthetic project of `n` elements in `disciplines` models, laid out like a building
    /// site: mostly small elements spread over `extent` metres, now and then one long (a wall
    /// or beam running the whole length). Repeatable: the same `n` gives the same set.
    pub(crate) fn project(n: usize, extent: f32, disciplines: usize) -> (Vec<Solid>, Vec<usize>) {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f32 / (1u64 << 53) as f32
        };
        let (mut solids, mut model) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for k in 0..n {
            let (x, y, z) = (next() * extent, next() * extent, next() * 30.0);
            let long = k % 500 == 0;
            let size = if long { [extent * 0.6, 0.3, 0.4] } else { [0.2 + next() * 2.5, 0.2 + next() * 2.5, 0.2 + next() * 1.5] };
            solids.push(block([x, y, z], [x + size[0], y + size[1], z + size[2]]));
            model.push(k % disciplines);
        }
        (solids, model)
    }

    /// Every pair, one by one on one thread, with the same narrow phase.
    fn reference(first: &[Solid], second: &[Solid], within: bool, test: Test, skip: &dyn Fn(usize, usize) -> bool) -> Vec<Clash> {
        let reach = match test {
            Test::Hard { .. } => 0.0,
            Test::Clearance { distance } | Test::Above { distance } => distance.max(0.0),
        };
        let mut out = Vec::new();
        for (i, a) in first.iter().enumerate() {
            for (j, b) in second.iter().enumerate() {
                if within && j <= i {
                    continue;
                }
                if (a.min - b.max).max(b.min - a.max).max_element() > reach || skip(i, j) {
                    continue;
                }
                out.extend(test_pair(test, a, b, within).map(|(swap, kind, at, distance, nearest)| if swap { Clash { a: j, b: i, kind, at, distance, nearest } } else { Clash { a: i, b: j, kind, at, distance, nearest } }));
            }
        }
        out
    }

    fn sorted(mut v: Vec<Clash>) -> Vec<Clash> {
        v.sort_by_key(|c| (c.a, c.b));
        v
    }

    #[test]
    fn a_mid_size_project_gives_the_clashes_of_testing_every_pair() {
        let (solids, model) = project(1500, 60.0, 4);
        let skip = |i: usize, j: usize| model[i] == model[j];
        for test in [Test::Hard { tolerance: 0.002 }, Test::Clearance { distance: 0.05 }, Test::Above { distance: 0.8 }] {
            let want = sorted(reference(&solids, &solids, true, test, &skip));
            let got = sorted(clashes_but(&solids, &solids, true, test, &skip, &AtomicBool::new(false)));
            assert!(!want.is_empty());
            assert_eq!(got, want, "{test:?}");
            // the order is that of the first set (an above test may turn a pair round), the same at each run
            let again = clashes_but(&solids, &solids, true, test, &skip, &AtomicBool::new(false));
            if !matches!(test, Test::Above { .. }) {
                assert!(again.windows(2).all(|w| w[0].a <= w[1].a));
            }
            assert_eq!(again, clashes_but(&solids, &solids, true, test, &skip, &AtomicBool::new(false)));
        }
    }

    /// `cargo test -p suite-validator --release a_large_project_clashes_in_good_time -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn a_large_project_clashes_in_good_time() {
        for (n, extent) in [(5_000, 100.0), (20_000, 200.0), (50_000, 300.0), (100_000, 400.0)] {
            let (solids, model) = project(n, extent, 6);
            let skip = |i: usize, j: usize| model[i] == model[j];
            let start = Instant::now();
            let found = clashes_but(&solids, &solids, true, Test::Hard { tolerance: 0.002 }, &skip, &AtomicBool::new(false));
            let hard = start.elapsed();
            let start = Instant::now();
            let near = clashes_but(&solids, &solids, true, Test::Clearance { distance: 0.05 }, &skip, &AtomicBool::new(false));
            println!("{n:>7} elements: hard {:>8.2?} ({} clashes), clearance {:>8.2?} ({} clashes)", hard, found.len(), start.elapsed(), near.len());
        }
    }
}
