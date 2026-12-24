//! Lying systems (floors, ceilings) beyond the plain rectangle: one laid in an outline, with
//! openings in it, and with the steel trimmers that carry the slabs an opening cuts through.
//!
//! - **An outline.** A lying system with an `outline` is laid over the rectangle that holds the
//!   outline, along its line, and then cut to the outline: a slab the outline crosses is cut on
//!   it, one outside it is left out.
//! - **Openings.** `along` is measured along the system's line from its start and `sill` across
//!   it, to its left, as a wall's sill is measured up. A rectangular opening cuts the panels and
//!   the joints it lies in; a round one (its `width` the diameter) is drilled through whatever it
//!   meets.
//! - **Trimmers.** A type with a [`Trimmer`] rule (a hollow-core floor) does not let an opening
//!   wider than the rule's `over` cut a slab lengthwise: the opening is widened to the seams of
//!   the slabs it touches, so whole slabs stop at it, and the ends of those slabs hang in a steel
//!   trimmer either side of it: an angle under the cut ends, with a lug on the next slab at each
//!   end.

use super::{faces, Face};
use crate::precast::{core_ring, Block, Core, Plank};
use crate::boolean::{boolean_whole, BooleanOp};
use crate::element::{Opening, PartSolid, PlanarDef, PlanarForm, SystemDef};
use crate::join::firmly;
use crate::profile::Profile;
use crate::solid::{Axes, Plane, Solid};
use crate::{Refusal, LINEAR_TOLERANCE};
use glam::{DVec2, DVec3};

/// How far past a lying system its cutting solids reach up and down (metres).
const THROUGH: f64 = 5.0;
/// The steepest a system slopes: 86 degrees (radians).
const STEEPEST: f64 = 1.501;
/// How far a cut that removes a joint beside an opening reaches past the joint (metres).
const PAST: f64 = 1e-4;

/// Whether opening `o` is round: drilled, its `width` the diameter.
pub(super) fn round(o: &Opening) -> bool {
    o.framing.is_some_and(|f| f.round)
}

/// A lying system `s` with an outline as the rectangle that holds the outline, laid along its
/// line: that rectangle as a system, its openings measured from the rectangle's corner, and the
/// outline in the rectangle's frame (along it, across it). `None` for one without an outline.
pub(super) fn bounded(s: &SystemDef) -> Result<Option<(SystemDef, Vec<DVec2>)>, Refusal> {
    if s.outline.is_empty() || !s.lies() {
        return Ok(None);
    }
    if s.outline.len() < 3 {
        return Err(Refusal::TooFewPoints);
    }
    let dir = (s.end - s.start).try_normalize().ok_or(Refusal::ZeroLength)?;
    let up = dir.perp();
    let local: Vec<DVec2> = s.outline.iter().map(|p| DVec2::new((*p - s.start).dot(dir), (*p - s.start).dot(up))).collect();
    let (lo, hi) = local.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    if !(hi.x - lo.x > LINEAR_TOLERANCE && hi.y - lo.y > LINEAR_TOLERANCE) {
        return Err(Refusal::Degenerate);
    }
    let start = s.start + dir * lo.x + up * lo.y;
    let openings = s.openings.iter().map(|o| Opening { along: o.along - lo.x, sill: o.sill - lo.y, ..*o }).collect();
    let rectangle = SystemDef { start, end: start + dir * (hi.x - lo.x), height: hi.y - lo.y, openings, outline: Vec::new(), ..s.clone() };
    Ok(Some((rectangle, local.into_iter().map(|p| p - lo).collect())))
}

/// The slabs of lying system `s` as one block: its outline, from the underside to the top of its
/// slabs (its layers left out). None for a standing system.
pub fn deck(s: &SystemDef) -> Option<Block> {
    let mut block = body(s)?;
    if s.system_type.as_ref().is_some_and(|t| t.cores.is_some()) {
        block.cores = planks(s).iter().flat_map(Plank::bores).collect();
    }
    Some(block)
}

/// [`deck`] without the cores in it.
fn body(s: &SystemDef) -> Option<Block> {
    if !s.lies() {
        return None;
    }
    let own = s.member.y.max(s.panel) / 2.0;
    let above = s.system_type.as_ref().map_or(0.0, |t| t.layers.iter().map(|l| l.offset + l.members.as_ref().map_or(0.0, |m| m.depth).max(l.panels.thickness) / 2.0).fold(own, f64::max));
    let middle = s.base - above;
    let outline = if s.outline.len() >= 3 {
        s.outline.clone()
    } else {
        let up = (s.end - s.start).try_normalize()?.perp() * s.height;
        vec![s.start, s.end, s.end + up, s.start + up]
    };
    Some(Block::new(outline, middle - s.panel / 2.0, middle + s.panel / 2.0))
}

impl SystemDef {
    /// How thick a lying system is: the slabs themselves where they are hollow ones, else from the
    /// underside of its slabs to its top. None for a standing one.
    pub fn lying_thickness(&self) -> Option<f64> {
        if self.system_type.as_ref().is_some_and(|t| t.cores.is_some()) && self.lies() {
            return Some(self.panel);
        }
        body(self).map(|b| self.base - b.bottom)
    }
}

/// The openings of lying system `s` in plan, each as the rectangle about it.
pub fn deck_holes(s: &SystemDef) -> Vec<Vec<DVec2>> {
    let Some(dir) = (s.end - s.start).try_normalize().filter(|_| s.lies()) else { return Vec::new() };
    let up = dir.perp();
    let one = |o: &Opening| {
        let at = |x: f64, y: f64| s.start + dir * x + up * y;
        let deep = if round(o) { o.width } else { o.height };
        vec![at(o.along, o.sill), at(o.along + o.width, o.sill), at(o.along + o.width, o.sill + deep), at(o.along, o.sill + deep)]
    };
    s.openings.iter().map(one).collect()
}

/// Lying system `s` with its line along `dir`: what it covers stays, its slabs run square to
/// `dir` and are divided from where it starts that way. Its openings keep their middle.
pub fn turned(s: &SystemDef, dir: DVec2) -> Option<SystemDef> {
    let dir = dir.try_normalize()?;
    let outline = body(s)?.outline;
    let (was, up) = ((s.end - s.start).try_normalize()?, dir.perp());
    let (lo, hi) = outline.iter().map(|p| DVec2::new(p.dot(dir), p.dot(up))).fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let start = dir * lo.x + up * lo.y;
    let openings = s
        .openings
        .iter()
        .map(|o| {
            let deep = if round(o) { o.width } else { o.height };
            let middle = s.start + was * (o.along + o.width / 2.0) + was.perp() * (o.sill + deep / 2.0) - start;
            Opening { along: middle.dot(dir) - o.width / 2.0, sill: middle.dot(up) - deep / 2.0, ..*o }
        })
        .collect();
    Some(SystemDef { start, end: start + dir * (hi.x - lo.x), height: hi.y - lo.y, outline, openings, ..s.clone() })
}

/// The floor `slab` laid with the slabs of lying type `t`, over the same outline and with its top
/// where it was: its line along its longest side, so that the slabs span the short way. `None`
/// where the type does not lie, for a floor that slopes, and for one with a hole that is no
/// rectangle along the slabs.
pub fn in_place_of(slab: &PlanarDef, t: &bim_library::SystemType) -> Option<SystemDef> {
    let PlanarForm::Slab { outline, holes, top, bulges, slope: None, .. } = &slab.form else { return None };
    if !slab.openings.is_empty() || outline.len() < 3 {
        return None;
    }
    let longest = (0..outline.len()).map(|k| outline[(k + 1) % outline.len()] - outline[k]).fold(DVec2::ZERO, |a, b| if b.length() > a.length() + 1e-6 { b } else { a });
    let (start, end) = (outline[0], outline[0] + longest);
    let drawn = SystemDef { start, end, base: *top, height: 1.0, spacing: DVec2::ONE, member: DVec2::splat(0.05), panel: slab.thickness, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: crate::element::bowed(outline, bulges), grid: None, division: None, pitch: 0.0 };
    let mut laid = turned(&drawn.laid(t)?, longest)?;
    let (dir, near) = (longest.normalize(), 1e-3);
    for hole in holes {
        let local: Vec<DVec2> = hole.iter().map(|p| *p - laid.start).map(|p| DVec2::new(p.dot(dir), p.dot(dir.perp()))).collect();
        let (lo, hi) = local.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        if !local.iter().all(|p| ((p.x - lo.x).abs() < near || (p.x - hi.x).abs() < near) && ((p.y - lo.y).abs() < near || (p.y - hi.y).abs() < near)) {
            return None;
        }
        laid.openings.push(Opening { along: lo.x, sill: lo.y, width: hi.x - lo.x, height: hi.y - lo.y, framing: None });
    }
    Some(laid)
}

/// The slabs either side of each joint between two bays of lying system `s`, over the length
/// they have there within its outline.
pub fn slab_seams(s: &SystemDef) -> Vec<[Block; 2]> {
    let Some(whole) = body(s) else { return Vec::new() };
    let bores: Vec<Vec<Core>> = planks(s).iter().map(|p| p.bores().collect()).collect();
    let bounded = bounded(s).ok().flatten();
    let s = bounded.as_ref().map_or(s, |(rectangle, _)| rectangle);
    let Some(dir) = (s.end - s.start).try_normalize() else { return Vec::new() };
    let up = dir.perp();
    let face = &faces(s)[0];
    let (lines, half) = (face.lines(s.start.distance(s.end)), face.width() / 2.0);
    // where the joint at `u` runs within the outline
    let run = |u: f64| -> Option<(f64, f64)> {
        let local: Vec<DVec2> = whole.outline.iter().map(|p| DVec2::new((*p - s.start).dot(dir), (*p - s.start).dot(up))).collect();
        let n = local.len();
        let hits = (0..n).filter_map(|i| {
            let (a, b) = (local[i], local[(i + 1) % n]);
            ((a.x > u) != (b.x > u)).then(|| a.y + (u - a.x) / (b.x - a.x) * (b.y - a.y))
        });
        let (lo, hi) = hits.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        (hi - lo > LINEAR_TOLERANCE).then_some((lo, hi))
    };
    let at = |u: f64, v: f64| s.start + dir * u + up * v;
    lines
        .windows(3)
        .enumerate()
        .filter_map(|(k, w)| {
            let (lo, hi) = run(w[1])?;
            let slab = |k: usize, a: f64, b: f64| {
                let block = Block::new(vec![at(a, lo), at(b, lo), at(b, hi), at(a, hi)], whole.bottom, whole.top);
                Block { cores: bores[k].clone(), ..block }
            };
            Some([slab(k, w[0] + half, w[1] - half), slab(k + 1, w[1] + half, w[2] - half)])
        })
        .collect()
}

/// The slabs of lying system `s`, each with where its cores are.
pub fn planks(s: &SystemDef) -> Vec<Plank> {
    let Some(whole) = body(s) else { return Vec::new() };
    let bounded = bounded(s).ok().flatten();
    let s = bounded.as_ref().map_or(s, |(rectangle, _)| rectangle);
    let Some(dir) = (s.end - s.start).try_normalize() else { return Vec::new() };
    let up = dir.perp();
    let ring: Vec<DVec2> = whole.outline.iter().map(|p| DVec2::new((*p - s.start).dot(dir), (*p - s.start).dot(up))).collect();
    let face = &faces(s)[0];
    let (length, half) = (s.start.distance(s.end), face.width() / 2.0);
    let lines = face.lines(length);
    let cores = s.system_type.as_ref().and_then(|t| t.cores);
    let bore = cores.map_or(DVec2::ZERO, |c| DVec2::new(c.width, c.height));
    let cores = cores.map(|c| (f64::from(c.count), c.count));
    let whole_bay = lines.windows(2).map(|u| u[1] - u[0]).fold(face.spacing.x, f64::max);
    lines
        .windows(2)
        .enumerate()
        .map(|(k, w)| {
            // (no joint at the floor's own edges)
            let left = if k == 0 { w[0] } else { w[0] + half };
            let right = if k + 2 == lines.len() { w[1] } else { w[1] - half };
            let cores = cores.map_or(Vec::new(), |(many, count)| {
                let pitch = (whole_bay - 2.0 * half - 2.0 * EDGE) / many;
                let first = core_edge(&lines, whole_bay, 2.0 * half, (w[0] + w[1]) / 2.0);
                (0..count).map(|k| first + (f64::from(k) + 0.5) * pitch).filter(|c| c - bore.x / 2.0 >= left + COVER - LINEAR_TOLERANCE && c + bore.x / 2.0 <= right - COVER + LINEAR_TOLERANCE).collect()
            });
            Plank { origin: s.start, along: up, left, right, cores, bore, ring: ring.clone(), bottom: whole.bottom, top: whole.top }
        })
        .collect()
}

/// Where the cores of the slab at `mid` along a system are spread from: the edge of the whole slab
/// it is (a piece of), from the joint before it, or, a fitting slab at the system's start, up to the
/// joint after it. `lines` are the system's joints, `w` wide, a `whole` slab apart.
fn core_edge(lines: &[f64], whole: f64, w: f64, mid: f64) -> f64 {
    let bay = lines.iter().rposition(|u| *u <= mid).unwrap_or(0).min(lines.len() - 2);
    let from = if bay == 0 && lines[1] - lines[0] < whole - LINEAR_TOLERANCE { lines[1] - whole } else { lines[bay] };
    from + w / 2.0 + EDGE
}

/// The parts of lying system `s` that slopes: it is made level, as long up its slope as its plan
/// asks, tipped about its line (the eave) and cut plumb along its outline, so two planes meet at
/// their ridge, a hip or a valley. At the eave its layers end square to the slope.
pub(super) fn sloped(s: &SystemDef) -> Result<Vec<PartSolid>, Refusal> {
    if !(s.pitch > 0.0 && s.pitch < STEEPEST) {
        return Err(Refusal::NotPositive);
    }
    let dir = (s.end - s.start).try_normalize().ok_or(Refusal::ZeroLength)?;
    let up = dir.perp();
    let (sin, cos) = s.pitch.sin_cos();
    let (plan, ring) = match bounded(s)? {
        Some(bounded) => bounded,
        None => {
            let (length, p) = (s.start.distance(s.end), DVec2::new);
            (s.clone(), vec![p(0.0, 0.0), p(length, 0.0), p(length, s.height), p(0.0, s.height)])
        }
    };
    let stretched = |o: &Opening| match round(o) {
        true => Opening { sill: (o.sill + o.width / 2.0) / cos - o.width / 2.0, ..*o },
        false => Opening { sill: o.sill / cos, height: o.height / cos, ..*o },
    };
    // the foot of its rectangle, as far up the slope as it lies from the line in plan
    let from = up * ((plan.start - s.start).dot(up) * (1.0 / cos - 1.0));
    let level = SystemDef { start: plan.start + from, end: plan.end + from, height: plan.height / cos, openings: plan.openings.iter().map(stretched).collect(), pitch: 0.0, ..plan.clone() };
    let mut parts = super::parts(&level)?;
    let axis = s.start.extend(s.base);
    let (along, across) = (dir.extend(0.0), up.extend(0.0));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in parts.iter_mut().flat_map(|part| &mut part.solid.positions) {
        let q = *p - axis;
        let (u, v, z) = (q.dot(along), q.dot(across), q.z);
        *p = axis + along * u + across * (v * cos - z * sin) + DVec3::Z * (v * sin + z * cos);
        (lo, hi) = (lo.min(p.z), hi.max(p.z));
    }
    let edge = {
        let axes = Axes::new(plan.start.extend(lo - 1.0), along, DVec3::Z)?;
        Solid::extrude(&Profile::new(ring.clone(), Vec::new())?, &axes, hi - lo + 2.0)?
    };
    let mut made = Vec::with_capacity(parts.len());
    for part in parts {
        match lies(footprint(&plan, dir, &part.solid), &ring) {
            Lies::Inside => made.push(part),
            Lies::Outside => {}
            Lies::Across => match firmly(boolean_whole, &part.solid, &edge, BooleanOp::Intersection) {
                Ok(solid) => made.push(PartSolid { solid, ..part }),
                Err(Refusal::Empty) => {}
                Err(refusal) => return Err(refusal),
            },
        }
    }
    Ok(made)
}

/// The slabs' seams either side of opening `o` in a face whose bays lie between `lines`, with
/// joints `w` wide: where the first slab it touches starts and the last one ends, and whether a
/// slab lies beside it at either side.
fn seams(o: &Opening, lines: &[f64], w: f64) -> (f64, f64, bool) {
    let tol = LINEAR_TOLERANCE;
    let bays = lines.len() - 1;
    let first = lines.iter().rposition(|u| *u <= o.along + tol).unwrap_or(0).min(bays - 1);
    let last = lines.iter().position(|u| *u >= o.along + o.width - tol).unwrap_or(bays).max(first + 1);
    (lines[first] + w / 2.0, lines[last] - w / 2.0, first > 0 && last < bays)
}

/// Whether opening `o` of lying system `s` takes whole slabs out and hangs their ends in
/// trimmers: a rectangular one wider than its type's trimmer rule lets a slab be cut.
fn trimmed(s: &SystemDef, o: &Opening) -> bool {
    !round(o) && s.system_type.as_ref().and_then(|t| t.trimmer).is_some_and(|t| o.width > t.over + LINEAR_TOLERANCE)
}

/// The rectangular openings of lying system `s` (a rectangle `length` by its height) as they are
/// cut in its face `f`: each as it is, or widened to the seams of the slabs it touches where it
/// is trimmed. Round ones are left out: they are drilled afterwards. Refuses an opening that is
/// not inside the system, and a trimmed one with no slab beside it to hang its trimmer on.
pub(super) fn cut(s: &SystemDef, f: &Face, length: f64) -> Result<Vec<Opening>, Refusal> {
    let tol = LINEAR_TOLERANCE;
    let lines = f.lines(length);
    let mut made = Vec::with_capacity(s.openings.len());
    for o in &s.openings {
        let sized = o.width > tol && (round(o) || o.height > tol);
        let (across, deep) = (o.sill, if round(o) { o.width } else { o.height });
        if !sized || o.along < -tol || o.along + o.width > length + tol || across < -tol || across + deep > s.height + tol {
            return Err(Refusal::OpeningOutside);
        }
        if round(o) {
            continue;
        }
        if !trimmed(s, o) {
            made.push(*o);
            continue;
        }
        let (a, b, beside) = seams(o, &lines, f.width());
        if !beside {
            return Err(Refusal::OpeningNotFramed);
        }
        made.push(Opening { along: a, width: b - a, ..*o });
    }
    Ok(made)
}

/// The prism over `ring`, given along and across lying system `s`, through the whole of it.
fn prism(s: &SystemDef, dir: DVec2, ring: Vec<DVec2>) -> Result<Solid, Refusal> {
    let axes = Axes::new(s.start.extend(s.base - THROUGH), dir.extend(0.0), DVec3::Z)?;
    Solid::extrude(&Profile::new(ring, Vec::new())?, &axes, 2.0 * THROUGH)
}

/// A box from (`u0`, `v0`) to (`u1`, `v1`) along and across lying system `s`, from `z0` up to `z1`.
fn slab(s: &SystemDef, dir: DVec2, [u0, v0, u1, v1]: [f64; 4], z0: f64, z1: f64) -> Result<Solid, Refusal> {
    let axes = Axes::new(s.start.extend(z0), dir.extend(0.0), DVec3::Z)?;
    let p = DVec2::new;
    Solid::extrude(&Profile::new(vec![p(u0, v0), p(u1, v0), p(u1, v1), p(u0, v1)], Vec::new())?, &axes, z1 - z0)
}

/// Where a part lies along and across lying system `s`: `[u0, v0, u1, v1]`.
fn footprint(s: &SystemDef, dir: DVec2, solid: &Solid) -> [f64; 4] {
    let up = dir.perp();
    solid.positions.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |r, q| {
        let flat = DVec2::new(q.x, q.y) - s.start;
        let (u, v) = (flat.dot(dir), flat.dot(up));
        [r[0].min(u), r[1].min(v), r[2].max(u), r[3].max(v)]
    })
}

/// How a rectangle lies to an outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lies {
    Inside,
    Outside,
    Across,
}

/// How rectangle `r` lies to `ring`: across it when an edge of the ring runs through its inside,
/// else in it or out of it as its middle is.
fn lies(r: [f64; 4], ring: &[DVec2]) -> Lies {
    let tol = 1e-7;
    let (lo, hi) = (DVec2::new(r[0] + tol, r[1] + tol), DVec2::new(r[2] - tol, r[3] - tol));
    let n = ring.len();
    let through = |a: DVec2, b: DVec2| {
        // the part of the edge inside the rectangle, by its parameter along the edge
        let d = b - a;
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for (p, q) in [(-d.x, a.x - lo.x), (d.x, hi.x - a.x), (-d.y, a.y - lo.y), (d.y, hi.y - a.y)] {
            if p.abs() < 1e-15 {
                if q < 0.0 {
                    return false;
                }
            } else if p < 0.0 {
                t0 = t0.max(q / p);
            } else {
                t1 = t1.min(q / p);
            }
        }
        (t1 - t0) * d.length() > tol
    };
    if hi.x <= lo.x || hi.y <= lo.y {
        return Lies::Outside;
    }
    if (0..n).any(|i| through(ring[i], ring[(i + 1) % n])) {
        return Lies::Across;
    }
    let c = (lo + hi) / 2.0;
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a.y > c.y) != (b.y > c.y) && c.x < a.x + (c.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    if inside {
        Lies::Inside
    } else {
        Lies::Outside
    }
}

/// What is left of rectangle `r` inside `ring` when that is one piece as wide as `r` between two
/// straight ends: the heights of its near and its far end, each at the rectangle's left and right
/// side. `None` when a corner of the ring lies in it, or an edge leaves it through its near or far
/// side, or nothing or more than one piece is left.
fn ends(r: [f64; 4], ring: &[DVec2]) -> Option<[[f64; 2]; 2]> {
    let tol = LINEAR_TOLERANCE;
    let [u0, v0, u1, v1] = r;
    let n = ring.len();
    let mut lines = vec![[v0, v0], [v1, v1]];
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if lies(r, &[a, b]) != Lies::Across {
            continue;
        }
        let (a, b) = if a.x < b.x { (a, b) } else { (b, a) };
        if a.x > u0 + tol || b.x < u1 - tol {
            return None;
        }
        let at = |u: f64| a.y + (u - a.x) / (b.x - a.x) * (b.y - a.y);
        let (l, r) = (at(u0), at(u1));
        if [l, r].iter().any(|v| *v < v0 - tol || *v > v1 + tol) {
            return None;
        }
        lines.push([l.clamp(v0, v1), r.clamp(v0, v1)]);
    }
    lines.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
    let mut left = lines.windows(2).filter(|w| {
        let (lo, hi) = ((w[0][0] + w[0][1]) / 2.0, (w[1][0] + w[1][1]) / 2.0);
        let (mid, thin) = ((u0 + u1) / 2.0, tol.min(u1 - u0) / 4.0);
        hi - lo > tol && lies([mid - thin, (lo + hi) / 2.0 - thin, mid + thin, (lo + hi) / 2.0 + thin], ring) == Lies::Inside
    });
    let one = left.next()?;
    // (a slab that runs out in a point at a side is cut as any other shape is)
    let long = (0..2).all(|k| one[1][k] - one[0][k] > 10.0 * tol);
    (left.next().is_none() && long).then_some([one[0], one[1]])
}

/// `part` less `tool`; `None` when nothing of it is left.
fn less(part: &PartSolid, tool: &Solid) -> Result<Option<PartSolid>, Refusal> {
    match firmly(boolean_whole, &part.solid, tool, BooleanOp::Difference) {
        Ok(solid) => Ok(Some(PartSolid { solid, ..part.clone() })),
        Err(Refusal::Empty) => Ok(None),
        Err(refusal) => Err(refusal),
    }
}

/// The parts of lying system `s` (a rectangle `length` by its height, generated with the
/// rectangular openings of [`cut`]) finished: its joints cut where an opening lies, its round
/// openings drilled, all of it cut to `outline` (in the rectangle's frame) when it has one, and
/// the trimmers of its trimmed openings added. `top` is the height of the top of its own face, a
/// slab `depth` thick with joints `w` wide.
pub(super) fn finish(s: &SystemDef, f: &Face, length: f64, top: f64, outline: Option<&[DVec2]>, parts: Vec<PartSolid>) -> Result<Vec<PartSolid>, Refusal> {
    let parts = cored(s, f, length, outline, parts)?;
    if s.openings.is_empty() && outline.is_none() {
        return Ok(parts.into_iter().map(|(part, _)| part).collect());
    }
    let tol = LINEAR_TOLERANCE;
    let dir = (s.end - s.start).try_normalize().ok_or(Refusal::ZeroLength)?;
    let w = f.width();
    let lines = f.lines(length);
    // what cuts the joints: every rectangular opening, a trimmed one with the joints beside it;
    // and what is drilled through everything
    let mut blocks: Vec<([f64; 4], Solid)> = Vec::new();
    let mut drills: Vec<([f64; 4], Solid)> = Vec::new();
    let mut trimmers: Vec<PartSolid> = Vec::new();
    for o in &s.openings {
        if round(o) {
            let (r, c) = (o.width / 2.0, DVec2::new(o.along + o.width / 2.0, o.sill + o.width / 2.0));
            let axes = Axes::new((s.start + dir * c.x + dir.perp() * c.y).extend(s.base - THROUGH), dir.extend(0.0), DVec3::Z)?;
            drills.push(([c.x - r, c.y - r, c.x + r, c.y + r], Solid::extrude(&Profile::circle(o.width)?, &axes, 2.0 * THROUGH)?));
            continue;
        }
        let (v0, v1) = (o.sill, o.sill + o.height);
        let r = if trimmed(s, o) {
            let (a, b, _) = seams(o, &lines, w);
            trimmers.extend(hung(s, dir, [a, v0, b, v1], top)?);
            [a - w - PAST, v0, b + w + PAST, v1]
        } else {
            [o.along, v0, o.along + o.width, v1]
        };
        blocks.push((r, prism(s, dir, vec![DVec2::new(r[0], r[1]), DVec2::new(r[2], r[1]), DVec2::new(r[2], r[3]), DVec2::new(r[0], r[3])])?));
    }
    let edge = outline.map(|ring| prism(s, dir, ring.to_vec())).transpose()?;
    let meet = |a: [f64; 4], b: [f64; 4]| a[0] < b[2] - tol && b[0] < a[2] - tol && a[1] < b[3] - tol && b[1] < a[3] - tol;
    let mut made = Vec::with_capacity(parts.len() + trimmers.len());
    'parts: for (mut part, trimmed) in parts {
        let at = footprint(s, dir, &part.solid);
        let joint = part.class == "IfcMember";
        let cuts = blocks.iter().filter(|_| joint).chain(drills.iter());
        for (r, tool) in cuts {
            if meet(at, *r) {
                match less(&part, tool)? {
                    Some(left) => part = left,
                    None => continue 'parts,
                }
            }
        }
        if let (Some(ring), Some(edge), false) = (outline, &edge, trimmed) {
            match lies(at, ring) {
                Lies::Inside => {}
                Lies::Outside => continue,
                Lies::Across => match firmly(boolean_whole, &part.solid, edge, BooleanOp::Intersection) {
                    Ok(solid) => part.solid = solid,
                    Err(Refusal::Empty) => continue,
                    Err(refusal) => return Err(refusal),
                },
            }
        }
        made.push(part);
    }
    made.extend(trimmers);
    Ok(made)
}

/// The least concrete around a core: above and below it, and between it and a slab's cut edge.
const COVER: f64 = 0.025;
/// How far in from a slab's edges its outermost cores are spread from (metres).
const EDGE: f64 = 0.01;
/// The side of a hollow slab from its foot up, as slabs 200 deep and more have it: how far it lies
/// in from the middle of the joint (metres), at which share of its depth. The slabs all but touch
/// at the foot; the joint widens to a groove that keys its fill in both of them.
const SIDE: [[f64; 2]; 6] = [[0.0015, 0.0], [0.010, 0.54], [0.022, 0.57], [0.022, 0.80], [0.017, 0.83], [0.017, 1.0]];

/// [`SIDE`] of a slab `depth` deep: how far in and how high.
pub(crate) fn slab_side(depth: f64) -> [DVec2; 6] {
    let thin = (depth / 0.2).min(1.0);
    SIDE.map(|[into, high]| DVec2::new(into * thin, high * depth))
}

/// The slabs among `parts` of lying system `s` with the cores of its type in them and the grooved
/// sides such slabs are cast with, and the joints between them filled to those sides: each slab (a
/// box, as it is generated) made again as its section along the system, extruded across it. A
/// side that is sawn (a fitting slab's at the floor's edge, one beside an opening) is flat; one
/// along the floor's own edge has the fill of its groove with it, up to that edge. The
/// cores stand where they are in the whole slab, so a slab cut lengthwise (a fitting slab, one
/// beside an opening) keeps the cores that lie in it with concrete around them and loses the
/// rest. A core that a round opening is drilled through is left out of that slab: it is solid
/// there. Cores the slab is too thin or too narrow for are left out.
///
/// A slab whose ends are cut by straight edges of `outline` (a slab between walls that are not
/// square to it) is made between those edges at once, and says so (the `true` with it): cutting
/// it afterwards gives the same slab with every core's side in splinters.
fn cored(s: &SystemDef, f: &Face, length: f64, outline: Option<&[DVec2]>, parts: Vec<PartSolid>) -> Result<Vec<(PartSolid, bool)>, Refusal> {
    let plain = |parts: Vec<PartSolid>| parts.into_iter().map(|part| (part, false)).collect();
    let Some((t, cores)) = s.system_type.as_ref().and_then(|t| Some((t, t.cores?))) else { return Ok(plain(parts)) };
    let tol = LINEAR_TOLERANCE;
    let dir = (s.end - s.start).try_normalize().ok_or(Refusal::ZeroLength)?;
    let w = f.width();
    let lines = f.lines(length);
    // a whole slab: the grid's bay less a joint, or the bays as they are where they are equal
    let whole = lines.windows(2).map(|u| u[1] - u[0]).fold(f.spacing.x, f64::max);
    let pitch = (whole - w - 2.0 * EDGE) / f64::from(cores.count);
    let r = cores.width / 2.0;
    if cores.height + 2.0 * COVER > s.panel + tol || pitch - cores.width < tol {
        return Ok(plain(parts));
    }
    // the round openings: where they are along and across, and their radius
    let drills: Vec<(f64, f64, f64)> = s.openings.iter().filter(|o| round(o)).map(|o| (o.along + o.width / 2.0, o.sill + o.width / 2.0, o.width / 2.0)).collect();
    let p = DVec2::new;
    // `section` (along the system and up) over `r`, between the straight edges of the outline that
    // cut both its ends, or square from end to end
    let laid = |section: &Profile, [u0, v0, u1, v1]: [f64; 4], z: f64| -> Result<(Solid, bool), Refusal> {
        // from its far side back to the line
        let axes = Axes::new((s.start + dir.perp() * v1).extend(z), dir.extend(0.0), dir.extend(0.0).cross(DVec3::Z))?;
        if let Some([near, far]) = outline.and_then(|ring| ends([u0, v0, u1, v1], ring)) {
            // the upright plane over an end, facing out
            let plane = |[a, b]: [f64; 2], out: f64| {
                let at = |u: f64, v: f64| (s.start + dir * u + dir.perp() * v).extend(z);
                let (from, to) = (at(u0, a), at(u1, b));
                Plane { point: from, normal: (to - from).normalize().cross(DVec3::Z) * -out }
            };
            let made = Solid::sweep_between(section, &axes, plane(far, 1.0), plane(near, -1.0));
            if let Some(solid) = made.ok().filter(|solid| solid.check().is_ok()) {
                return Ok((solid, true));
            }
        }
        Ok((Solid::extrude(section, &axes, v1 - v0)?, false))
    };
    let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let inner = &lines[1..lines.len() - 1];
    let last = lines.len() - 1;
    // (a slab along the floor's edge is a whole one, or sawn there)
    let (first_whole, last_whole) = (lines[1] - lines[0] > whole - w, lines[last] - lines[last - 1] > whole - w);
    let mut made = Vec::with_capacity(parts.len() + 2);
    for part in parts {
        let slab = part.class == "IfcPlate" && part.material.as_deref() == Some(t.panel_material.as_str());
        if !slab && part.class != "IfcMember" {
            made.push((part, false));
            continue;
        }
        let [u0, v0, u1, v1] = footprint(s, dir, &part.solid);
        let (lo, hi) = part.solid.bounds();
        let depth = hi.z - lo.z;
        let side = slab_side(depth);
        if !slab {
            // a joint along the slabs is filled out to their sides
            match inner.iter().find(|l| same(**l - w / 2.0, u0) && same(**l + w / 2.0, u1)) {
                Some(l) => {
                    let ring = side.iter().map(|q| p(l + q.x, q.y)).chain(side.iter().rev().map(|q| p(l - q.x, q.y))).collect();
                    let (solid, cut) = laid(&Profile::new(ring, Vec::new())?, [l - side[2].x, v0, l + side[2].x, v1], lo.z)?;
                    made.push((PartSolid { solid, ..part }, cut));
                }
                None => made.push((part, false)),
            }
            continue;
        }
        // the middle of the joint its left and its right side are cast to
        let edge = |on: bool, whole: bool, l: f64| (on && whole).then_some(l);
        let left = inner.iter().copied().find(|l| same(l + w / 2.0, u0)).or(edge(same(u0, lines[0]), first_whole, lines[0]));
        let right = inner.iter().copied().find(|l| same(l - w / 2.0, u1)).or(edge(same(u1, lines[last]), last_whole, lines[last]));
        let first = core_edge(&lines, whole, w, (u0 + u1) / 2.0);
        let holes: Vec<Vec<DVec2>> = (0..cores.count)
            .map(|k| first + (f64::from(k) + 0.5) * pitch)
            .filter(|c| c - r >= u0 + COVER - tol && c + r <= u1 - COVER + tol)
            .filter(|c| !drills.iter().any(|&(at, v, reach)| (c - at).abs() < reach + r + COVER && v + reach > v0 && v - reach < v1))
            .map(|c| core_ring(p(c, depth / 2.0), cores.width, cores.height))
            .collect();
        if holes.is_empty() && left.is_none() && right.is_none() {
            made.push((part, false));
            continue;
        }
        let mut ring: Vec<DVec2> = right.map_or(vec![p(u1, 0.0), p(u1, depth)], |l| side.iter().map(|q| p(l - q.x, q.y)).collect());
        ring.extend(left.map_or(vec![p(u0, depth), p(u0, 0.0)], |l| side.iter().rev().map(|q| p(l + q.x, q.y)).collect()));
        let (a, b) = (left.map_or(u0, |l| l + side[0].x), right.map_or(u1, |l| l - side[0].x));
        let (solid, cut) = laid(&Profile::new(ring, holes)?, [a, v0, b, v1], lo.z)?;
        // the fill of a groove along the floor's edge
        for (l, into) in [(left, 1.0), (right, -1.0)] {
            let Some(l) = l.filter(|l| same(*l, lines[0]) || same(*l, lines[last])) else { continue };
            let mut ring: Vec<DVec2> = [p(l, 0.0)].into_iter().chain(side.iter().map(|q| p(l + into * q.x, q.y))).chain([p(l, depth)]).collect();
            if into < 0.0 {
                ring.reverse();
            }
            let (from, to) = (l.min(l + into * side[2].x), l.max(l + into * side[2].x));
            let (solid, cut) = laid(&Profile::new(ring, Vec::new())?, [from, v0, to, v1], lo.z)?;
            made.push((PartSolid { class: "IfcMember", solid, material: Some(t.member_material.clone()) }, cut));
        }
        made.push((PartSolid { solid, ..part }, cut));
    }
    Ok(made)
}

/// The trimmers of an opening from (`u0`, `v0`) to (`u1`, `v1`) that whole slabs stop at: at
/// either end of it across the slabs, where a slab is cut (not at the system's own edge), an
/// angle with its upright leg against the cut ends and its seat under them, and a lug on the
/// next slab at each of its ends.
fn hung(s: &SystemDef, dir: DVec2, [u0, v0, u1, v1]: [f64; 4], top: f64) -> Result<Vec<PartSolid>, Refusal> {
    let Some(rule) = s.system_type.as_ref().and_then(|t| t.trimmer) else { return Ok(Vec::new()) };
    let tol = LINEAR_TOLERANCE;
    let depth = s.member.y.max(s.panel);
    let (t, seat, bearing) = (rule.thickness, rule.seat, rule.bearing);
    let steel = |solid: Solid| PartSolid { class: "IfcMember", solid, material: Some("steel".to_string()) };
    let mut parts = Vec::new();
    // at `v`, the opening to the side `into` of it (1 or -1 across)
    for (v, into) in [(v0, 1.0), (v1, -1.0)] {
        if (into > 0.0 && v < tol) || (into < 0.0 && v > s.height - tol) {
            continue;
        }
        // the angle, along the slabs' ends: its section across the system and up
        let (leg, under) = (v + into * t, v - into * seat);
        let p = DVec2::new;
        let section = vec![p(under, top - depth - t), p(leg, top - depth - t), p(leg, top), p(v, top), p(v, top - depth), p(under, top - depth)];
        let axes = Axes::new((s.start + dir * u0).extend(0.0), dir.perp().extend(0.0), dir.extend(0.0))?;
        parts.push(steel(Solid::extrude(&Profile::new(section, Vec::new())?, &axes, u1 - u0)?));
        // the lugs, on the slabs beside the opening
        let (lo, hi) = (under.min(leg), under.max(leg));
        for (a, b) in [(u0 - bearing, u0), (u1, u1 + bearing)] {
            parts.push(steel(slab(s, dir, [a, lo, b, hi], top, top + t)?));
        }
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::ends;
    use super::super::parts;
    use crate::boolean::{boolean, BooleanOp};
    use crate::element::{Opening, OpeningFraming, PartSolid, SystemDef};
    use crate::Refusal;
    use bim_library::Library;
    use glam::DVec2;

    /// A floor of type `id`, `length` along x from the origin and `width` to its left, its top at 3.0.
    fn floor(length: f64, width: f64, id: &str) -> SystemDef {
        let generic = SystemDef { start: DVec2::ZERO, end: DVec2::new(length, 0.0), base: 3.0, height: width, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0, grid: None };
        let mut s = generic.laid(Library::starter().system_type(id).unwrap()).unwrap();
        // solid slabs, so volumes say what was cut; [`hollow`] is the slabs as they are
        s.system_type.as_mut().unwrap().cores = None;
        s
    }

    /// The floor of [`floor`] with its type's cores.
    fn hollow(length: f64, width: f64, id: &str) -> SystemDef {
        let mut s = floor(length, width, id);
        s.system_type.as_mut().unwrap().cores = Library::starter().system_type(id).unwrap().cores;
        s
    }

    #[test]
    fn a_lying_system_is_a_slab_or_a_ceiling_and_a_standing_one_a_curtain_wall() {
        let class = |s: SystemDef| crate::Element::in_project(&crate::TileGrid::default(), "e", None, crate::Shape::System(s)).class();
        assert_eq!(class(hollow(4.8, 6.0, "system.hollow-core-200")), "IfcSlab");
        assert_eq!(class(floor(4.8, 6.0, "system.ceiling-600x600")), "IfcCovering");
        assert_eq!(class(SystemDef { system_type: None, ..floor(4.8, 6.0, "system.hollow-core-200") }), "IfcCurtainWall");
    }

    #[test]
    fn slabs_between_walls_that_are_not_square_to_them_are_cut_clean() {
        // the first and the last slab are cut lengthwise as well, the others only at their ends
        let ring = vec![DVec2::new(0.0, 0.3), DVec2::new(9.6, 0.9), DVec2::new(9.6, 6.6), DVec2::new(0.0, 7.0)];
        let square = hollow(9.6, 7.0, "system.hollow-core-200");
        let edge = super::prism(&square, DVec2::X, ring.clone()).unwrap();
        let skew = SystemDef { outline: ring, ..square.clone() };
        let plates = |s: &SystemDef| super::super::parts(s).unwrap().into_iter().filter(|p| p.class == "IfcPlate").collect::<Vec<_>>();
        let (whole, cut) = (plates(&square), plates(&skew));
        assert_eq!((whole.len(), cut.len()), (8, 8));
        for (w, c) in whole.iter().zip(&cut) {
            c.solid.check().unwrap();
            assert_eq!((c.solid.positions.len(), c.solid.faces.len()), (w.solid.positions.len(), w.solid.faces.len()), "no splinters");
            // the same slab as the whole one cut to the outline
            let same = boolean(&w.solid, &edge, BooleanOp::Intersection).unwrap();
            assert!((c.solid.volume() - same.volume()).abs() < 1e-9, "{} {}", c.solid.volume(), same.volume());
            assert!(2 * same.positions.len() > 3 * c.solid.positions.len(), "{} {}", same.positions.len(), c.solid.positions.len());
        }
    }

    #[test]
    fn a_narrow_floor_askew_to_its_slabs_is_cut_whichever_way_they_run() {
        // floors beside a core of a building on a curve, each laid along each of its sides
        let rings: [&[[f64; 2]]; 5] = [
            &[[60.249, -16.74], [59.792, -19.702], [54.494, -18.89], [54.961, -15.924]],
            &[[63.277, -17.402], [62.883, -19.973], [54.537, -18.694], [54.818, -16.863], [51.665, -16.38], [51.778, -15.639]],
            &[[51.611, -15.411], [63.514, -17.236], [63.06, -20.201], [51.156, -18.376]],
            &[[20.287, -3.965], [19.65, -4.884], [15.826, -3.148], [16.239, -2.237], [17.282, -2.601], [16.189, -2.105], [13.715, -7.8], [17.163, -9.707], [20.78, -11.347], [24.506, -12.919], [27.155, -7.083]],
            &[[136.442, -3.888], [136.979, -5.072], [138.072, -4.576], [139.229, -7.125], [142.052, -5.844], [143.042, -8.025], [139.585, -9.715], [135.984, -11.347], [132.442, -12.841], [131.45, -10.657], [134.0, -9.499], [132.305, -5.766]],
        ];
        let mut refused = Vec::new();
        for (r, ring) in rings.iter().enumerate() {
            let ring: Vec<DVec2> = ring.iter().map(|p| DVec2::from_array(*p)).collect();
            let n = ring.len();
            let area = (0..n).map(|i| ring[i].perp_dot(ring[(i + 1) % n])).sum::<f64>().abs() / 2.0;
            for depth in [200, 260, 320] {
                for i in 0..n {
                    let laid = SystemDef { outline: ring.clone(), ..hollow(4.8, 6.0, &format!("system.hollow-core-{depth}")) };
                    let laid = super::turned(&laid, ring[(i + 1) % n] - ring[i]).unwrap();
                    match parts(&laid) {
                        Ok(made) => {
                            made.iter().for_each(|p| p.solid.check().unwrap());
                            let all: f64 = made.iter().map(|p| p.solid.volume()).sum();
                            let whole = area * f64::from(depth) / 1000.0;
                            assert!(all < whole * 1.001 && all > whole * 0.4, "{r} {depth} {i}: {all} of {whole}");
                        }
                        Err(e) => refused.push((r, depth, i, e)),
                    }
                }
            }
        }
        assert!(refused.is_empty(), "{} {refused:?}", refused.len());
    }

    #[test]
    fn what_is_left_of_a_slab_between_straight_edges() {
        let p = DVec2::new;
        let r = [1.0, 0.0, 2.0, 5.0];
        let near = |a: Option<[[f64; 2]; 2]>, b: [[f64; 2]; 2]| {
            let a = a.unwrap();
            assert!((0..4).all(|k| (a[k / 2][k % 2] - b[k / 2][k % 2]).abs() < 1e-9), "{a:?}");
        };
        // one end cut, and both
        near(ends(r, &[p(0.0, 1.0), p(4.0, 3.0), p(4.0, 9.0), p(0.0, 9.0)]), [[1.5, 2.0], [5.0, 5.0]]);
        near(ends(r, &[p(0.0, 1.0), p(4.0, 3.0), p(4.0, 4.0), p(0.0, 4.4)]), [[1.5, 2.0], [4.3, 4.2]]);
        // a corner in it, an edge out through its end, a side cut, two pieces, nothing left
        assert_eq!(ends(r, &[p(0.0, 1.0), p(1.5, 2.0), p(4.0, 1.0), p(4.0, 9.0), p(0.0, 9.0)]), None);
        assert_eq!(ends(r, &[p(0.0, -4.0), p(4.0, 6.0), p(4.0, 9.0), p(0.0, 9.0)]), None);
        assert_eq!(ends(r, &[p(1.4, -1.0), p(4.0, -1.0), p(4.0, 9.0), p(1.4, 9.0)]), None);
        assert_eq!(ends(r, &[p(0.0, -1.0), p(4.0, -1.0), p(4.0, 1.0), p(0.5, 1.0), p(0.5, 3.0), p(4.0, 3.0), p(4.0, 9.0), p(0.0, 9.0)]), None);
        assert_eq!(ends(r, &[p(5.0, 0.0), p(6.0, 0.0), p(6.0, 5.0)]), None);
    }

    #[test]
    fn hollow_core_slabs_have_their_cores() {
        // 200 deep: seven cores 110 wide and 138 high in a whole slab, from end to end
        let (r, straight) = (0.055, 0.014);
        let n = 16.0_f64;
        let core = n / 2.0 * r * r * (std::f64::consts::TAU / n).sin() + 2.0 * r * 2.0 * straight;
        let made = parts(&hollow(4.8, 6.0, "system.hollow-core-200")).unwrap();
        let slabs = of(&made, "hollow-core-concrete");
        assert_eq!(slabs.len(), 4);
        for slab in &slabs {
            let (lo, hi) = slab.solid.bounds();
            // the slabs all but touch at their feet, and run to the floor's ends
            assert!((hi.x - lo.x - 1.197).abs() < 1e-9 && lo.y.abs() < 1e-9 && (hi.y - 6.0).abs() < 1e-9 && (lo.z - 2.8).abs() < 1e-9 && (hi.z - 3.0).abs() < 1e-9, "{lo} {hi}");
            assert!((slab.solid.volume() - (1.2 * 0.2 - 2.0 * groove(0.2) - 7.0 * core) * 6.0).abs() < 1e-6, "{}", slab.solid.volume());
        }
        // the joints between them and the grooves along the floor's own edges are filled
        let fill = volume(&of(&made, "grout"));
        assert_eq!(of(&made, "grout").len(), 3 + 2);
        assert!((fill - 8.0 * groove(0.2) * 6.0).abs() < 1e-6, "{fill}");
        apart(&made);
        // a fitting slab keeps the cores that lie in it: 390 wide holds two
        let made = parts(&hollow(8.8, 6.0, "system.hollow-core-200")).unwrap();
        let last = of(&made, "hollow-core-concrete").into_iter().find(|s| s.solid.bounds().0.x > 8.4).unwrap();
        assert!((last.solid.volume() - (0.4 * 0.2 - groove(0.2) - 2.0 * core) * 6.0).abs() < 1e-6, "{}", last.solid.volume());
        // four wide cores, wider than high: 290 apart, the first 165 from the joint
        let mut wide = hollow(4.8, 6.0, "system.hollow-core-200");
        wide.system_type.as_mut().unwrap().cores = Some(bim_library::system::Cores::new(4, 0.205, 0.145));
        let at: Vec<f64> = super::planks(&wide)[1].cores.iter().map(|c| ((c - 1.2) * 1000.0).round()).collect();
        assert_eq!(at, [165.0, 455.0, 745.0, 1035.0]);
        let made = parts(&wide).unwrap();
        let core = n / 2.0 * 0.0725_f64.powi(2) * (std::f64::consts::TAU / n).sin() + 0.06 * 0.145;
        assert!(of(&made, "hollow-core-concrete").iter().all(|s| (s.solid.volume() - (0.24 - 2.0 * groove(0.2) - 4.0 * core) * 6.0).abs() < 1e-6));
        apart(&made);
        // in an outline, with a trimmed opening and drilled through, it is still made
        let p = DVec2::new;
        let l = SystemDef {
            outline: vec![p(0.0, 0.0), p(4.8, 0.0), p(4.8, 3.0), p(2.4, 3.0), p(2.4, 6.0), p(0.0, 6.0)],
            openings: vec![rect(1.3, 1.0, 1.0, 1.0), drilled(3.0, 1.0, 0.2), drilled(0.3, 4.0, 0.3)],
            ..hollow(4.8, 6.0, "system.hollow-core-200")
        };
        let made = parts(&l).unwrap();
        assert!(of(&made, "hollow-core-concrete").len() >= 4);
        apart(&made);
        // the thick ones have higher cores; all of the starter's are made
        for depth in [150, 260, 320, 400] {
            let id = format!("system.hollow-core-{depth}");
            let solid = volume(&of(&parts(&floor(2.4, 6.0, &id)).unwrap(), "hollow-core-concrete"));
            let cored = volume(&of(&parts(&hollow(2.4, 6.0, &id)).unwrap(), "hollow-core-concrete"));
            assert!(cored < 0.8 * solid && cored > 0.4 * solid, "{id}: {}", cored / solid);
            // and every slab can be drawn (the cores of the thinnest are round)
            for part in parts(&hollow(2.4, 6.0, &id)).unwrap() {
                assert!(crate::Mesh::of(&part.solid).is_ok(), "{id}");
            }
        }
    }

    /// A plane of roof type `id` over `outline`, its eave from `start` to `end` at 3 m.
    fn plane(id: &str, start: DVec2, end: DVec2, outline: &[DVec2], degrees: f64) -> SystemDef {
        let level = floor(1.0, 1.0, "system.hollow-core-200");
        let s = SystemDef { start, end, height: 1.0, outline: outline.to_vec(), openings: Vec::new(), pitch: degrees.to_radians(), ..level };
        s.laid(Library::starter().system_type(id).unwrap()).unwrap()
    }

    #[test]
    fn a_sloping_plane_rises_from_its_eave_and_is_cut_plumb_at_the_ridge() {
        let p = DVec2::new;
        let base = floor(1.0, 1.0, "system.hollow-core-200").base;
        for (id, degrees) in [("system.roof-tiles-clay", 45.0), ("system.roof-sandwich-steel-pir-100", 30.0)] {
            // 6 long and 3 deep in plan, its eave on y = 0
            let s = plane(id, p(0.0, 0.0), p(6.0, 0.0), &[p(0.0, 0.0), p(6.0, 0.0), p(6.0, 3.0), p(0.0, 3.0)], degrees);
            let made = parts(&s).unwrap();
            let (lo, hi) = made.iter().map(|part| part.solid.bounds()).fold((glam::DVec3::INFINITY, glam::DVec3::NEG_INFINITY), |(lo, hi), b| (lo.min(b.0), hi.max(b.1)));
            let rise = 3.0 * f64::to_radians(degrees).tan();
            assert!(lo.y > -1e-6 && (hi.y - 3.0).abs() < 1e-6, "{id}: from the eave to the ridge: {lo} {hi}");
            assert!(hi.z <= base + rise + 1e-6 && hi.z > base + rise - 0.05, "{id}: {} up to {}", hi.z, base + rise);
            // the underside at the ridge lies its thickness, measured plumb, under the top
            let foot = made.iter().flat_map(|part| &part.solid.positions).filter(|q| q.y > 3.0 - 1e-6).map(|q| q.z).fold(f64::INFINITY, f64::min);
            let deep = s.thickness() / f64::to_radians(degrees).cos();
            assert!((foot - (base + rise - deep)).abs() < 1e-6, "{id}: {foot}");
            assert!(made.iter().all(|part| crate::Mesh::of(&part.solid).is_ok()), "{id}");
        }
        // the outline leaves the volume of what its layers cover in plan, per sheet of insulation
        let s = plane("system.roof-sandwich-steel-pir-100", p(0.0, 0.0), p(5.999, 0.0), &[p(0.0, 0.0), p(6.0, 0.0), p(3.0, 3.0)], 30.0);
        let made = parts(&s).unwrap();
        assert!(made.iter().all(|part| part.solid.volume() > 0.0));
        // too steep, or falling, is refused
        for pitch in [-0.2, 1.55] {
            assert_eq!(parts(&SystemDef { pitch, ..s.clone() }), Err(Refusal::NotPositive));
        }
    }

    #[test]
    fn tiles_lap_and_keep_their_volume() {
        let mut s = floor(3.0, 3.45, "system.hollow-core-200").laid(Library::starter().system_type("system.roof-tiles-clay").unwrap()).unwrap();
        s.openings.clear();
        let lapped = parts(&s).unwrap();
        let tiles = of(&lapped, "roof-tile");
        // ten rows of 345; each tile's foot lies its thickness above its head
        assert_eq!(tiles.len(), 10 * 15);
        let foot = |t: &PartSolid| {
            let (lo, _) = t.solid.bounds();
            t.solid.positions.iter().filter(|q| q.y < lo.y + 1e-6).map(|q| q.z).fold(f64::INFINITY, f64::min)
        };
        let (lo, hi) = tiles[0].solid.bounds();
        assert!((foot(tiles[0]) - lo.z - 0.018).abs() < 1e-9 && (hi.z - lo.z - 0.036).abs() < 1e-9);
        assert!((hi.z - s.base).abs() < 1e-9, "the highest edge is the system's top");
        for layer in &mut s.system_type.as_mut().unwrap().layers {
            layer.lapped = false;
        }
        assert!((volume(&of(&parts(&s).unwrap(), "roof-tile")) - volume(&tiles)).abs() < 1e-9);
    }

    #[test]
    fn an_opening_in_a_slope_is_measured_in_plan() {
        let p = DVec2::new;
        let mut s = plane("system.roof-sandwich-steel-pir-100", p(0.0, 0.0), p(6.0, 0.0), &[p(0.0, 0.0), p(6.0, 0.0), p(6.0, 3.0), p(0.0, 3.0)], 60.0);
        let whole = volume(&of(&parts(&s).unwrap(), "insulation-pir"));
        s.openings = vec![Opening { along: 1.2, sill: 1.0, width: 0.6, height: 0.5, framing: None }];
        let cut = volume(&of(&parts(&s).unwrap(), "insulation-pir"));
        // 0.5 in plan is 1.0 up a slope of 60 degrees
        assert!((whole - cut - 0.6 * 1.0 * 0.1).abs() < 1e-6, "{}", whole - cut);
    }

    /// What the groove in the side of a slab `depth` deep takes out of its section.
    fn groove(depth: f64) -> f64 {
        super::slab_side(depth).windows(2).map(|q| (q[0].x + q[1].x) / 2.0 * (q[1].y - q[0].y)).sum()
    }

    #[test]
    fn hollow_slabs_key_into_the_fill_of_their_joints() {
        for depth in [150, 200, 260, 320, 400] {
            let made = parts(&hollow(2.4, 3.0, &format!("system.hollow-core-{depth}"))).unwrap();
            let depth = f64::from(depth) / 1000.0;
            // the joint is widest in the groove, over half way up, and closes to 3 at the foot
            let joint = of(&made, "grout").into_iter().find(|p| (p.solid.bounds().0.x + p.solid.bounds().1.x - 2.4).abs() < 1e-9).unwrap();
            let wide = |z: f64| {
                let xs = joint.solid.positions.iter().filter(|q| (q.z - z).abs() < 1e-6).map(|q| q.x);
                xs.clone().fold(f64::NEG_INFINITY, f64::max) - xs.fold(f64::INFINITY, f64::min)
            };
            let foot = 3.0 - depth;
            let (low, key, top) = (wide(foot), wide(foot + 0.8 * depth), wide(3.0));
            assert!(low < 0.0031 && key > top + 0.007 && top > low + 0.02, "{depth}: {low} {key} {top}");
            apart(&made);
        }
        // a fitting slab is sawn at the floor's edge: flat there
        let made = parts(&hollow(3.0, 3.0, "system.hollow-core-200")).unwrap();
        let last = of(&made, "hollow-core-concrete").into_iter().find(|s| s.solid.bounds().0.x > 2.3).unwrap();
        assert_eq!(last.solid.positions.iter().filter(|q| (q.x - 3.0).abs() < 1e-9).count(), 4);
        assert_eq!(of(&made, "grout").len(), 2 + 1);
    }

    fn of<'a>(parts: &'a [PartSolid], material: &str) -> Vec<&'a PartSolid> {
        parts.iter().filter(|p| p.material.as_deref() == Some(material)).collect()
    }

    fn volume(parts: &[&PartSolid]) -> f64 {
        parts.iter().map(|p| p.solid.volume()).sum()
    }

    fn rect(along: f64, sill: f64, width: f64, height: f64) -> Opening {
        Opening { along, sill, width, height, framing: None }
    }

    fn drilled(along: f64, sill: f64, diameter: f64) -> Opening {
        Opening { along, sill, width: diameter, height: diameter, framing: Some(OpeningFraming { round: true, ..Default::default() }) }
    }

    /// No two of `parts` share volume.
    fn apart(parts: &[PartSolid]) {
        for (i, a) in parts.iter().enumerate() {
            for b in &parts[i + 1..] {
                let ((alo, ahi), (blo, bhi)) = (a.solid.bounds(), b.solid.bounds());
                if alo.cmplt(bhi - 1e-6).all() && blo.cmplt(ahi - 1e-6).all() {
                    match boolean(&a.solid, &b.solid, BooleanOp::Intersection) {
                        Ok(common) => assert!(common.volume() < 1e-9, "{:?} and {:?} share {}", a.material, b.material, common.volume()),
                        Err(Refusal::Empty) => {}
                        Err(e) => panic!("{e:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn slabs_are_whole_from_the_start_and_the_last_one_is_cut_to_fit() {
        // 8.8 m of slabs 1200 wide: seven whole ones and a fitting slab of 400
        let made = parts(&floor(8.8, 6.0, "system.hollow-core-200")).unwrap();
        let mut widths: Vec<f64> = of(&made, "hollow-core-concrete").iter().map(|s| s.solid.bounds().1.x - s.solid.bounds().0.x).collect();
        assert_eq!(widths.len(), 8);
        // (joints 20 wide between them, none at the floor's edges)
        let (first, last) = (widths.remove(0), widths.pop().unwrap());
        assert!(widths.iter().all(|w| (w - 1.18).abs() < 1e-9), "{widths:?}");
        assert!((first - 1.19).abs() < 1e-9 && (last - 0.39).abs() < 1e-9, "{first} {last}");
        apart(&made);
        // a whole number of slabs has no fitting slab; a sliver narrower than a joint goes with the last
        assert_eq!(of(&parts(&floor(4.8, 6.0, "system.hollow-core-200")).unwrap(), "hollow-core-concrete").len(), 4);
        let wider = parts(&floor(4.81, 6.0, "system.hollow-core-200")).unwrap();
        let slabs = of(&wider, "hollow-core-concrete");
        assert_eq!(slabs.len(), 4);
        assert!(slabs.iter().any(|s| (s.solid.bounds().1.x - s.solid.bounds().0.x - 1.2).abs() < 1e-9));
        // nor is a strip too narrow for a slab's grooved side a slab of its own: a floor 7220 wide,
        // cut askew, is six slabs with all their cores
        let askew = |x: f64, y: f64| DVec2::new(x - 0.28 * y, y);
        let strip = SystemDef { outline: vec![askew(0.0, 0.0), DVec2::new(7.2215, 0.0), askew(7.2215, 10.0), askew(0.0, 10.0)], ..hollow(7.2215, 10.0, "system.hollow-core-260") };
        assert!(parts(&strip).is_ok(), "{:?}", parts(&strip).err());
        for width in [7.215, 7.2215, 7.23, 7.245] {
            assert_eq!(of(&parts(&hollow(width, 6.0, "system.hollow-core-260")).unwrap(), "hollow-core-concrete").len(), 6, "{width}");
        }
        // an opening by the fitting slab is hung on it; one that takes it out has nothing to hang on
        let hung = SystemDef { openings: vec![rect(7.3, 2.0, 1.0, 1.0)], ..floor(8.8, 6.0, "system.hollow-core-200") };
        assert_eq!(of(&parts(&hung).unwrap(), "steel").len(), 6);
        let end = SystemDef { openings: vec![rect(8.0, 2.0, 0.7, 1.0)], ..floor(8.8, 6.0, "system.hollow-core-200") };
        assert_eq!(parts(&end), Err(Refusal::OpeningNotFramed));
    }

    #[test]
    fn a_floor_in_an_outline_is_cut_to_it() {
        // four slabs 1200 wide: an L, two of them 6 m long and two 3 m
        let p = DVec2::new;
        let plain = floor(4.8, 6.0, "system.hollow-core-200");
        let whole = parts(&plain).unwrap();
        let l = SystemDef { outline: vec![p(0.0, 0.0), p(4.8, 0.0), p(4.8, 3.0), p(2.4, 3.0), p(2.4, 6.0), p(0.0, 6.0)], ..plain.clone() };
        let made = parts(&l).unwrap();
        let slabs = of(&made, "hollow-core-concrete");
        assert_eq!(slabs.len(), 4);
        let long = slabs.iter().filter(|s| s.solid.bounds().1.y > 5.9).count();
        assert_eq!(long, 2, "{:?}", slabs.iter().map(|s| s.solid.bounds()).collect::<Vec<_>>());
        assert!(slabs.iter().all(|s| s.solid.bounds().0.x > 2.4 || s.solid.bounds().1.y > 5.9 || s.solid.bounds().1.y < 3.0 + 1e-9));
        // nothing of it outside the outline: slabs and joints fill it, the joints half outside
        let all: Vec<&PartSolid> = made.iter().collect();
        let area = 4.8 * 3.0 + 2.4 * 3.0;
        assert!(volume(&all) > (area - 0.3) * 0.2 && volume(&all) < (area + 0.3) * 0.2, "{}", volume(&all));
        assert!(made.iter().all(|q| q.solid.bounds().1.x < 2.4 + 0.011 || q.solid.bounds().1.y < 3.0 + 0.011), "the corner is left out");
        apart(&made);
        // the rectangle as an outline is the rectangle, wherever the outline starts
        let same = SystemDef { outline: vec![p(4.8, 6.0), p(0.0, 6.0), p(0.0, 0.0), p(4.8, 0.0)], ..plain.clone() };
        let again = parts(&same).unwrap();
        assert_eq!(again.len(), whole.len());
        let less = volume(&whole.iter().collect::<Vec<_>>()) - volume(&again.iter().collect::<Vec<_>>());
        assert!(less.abs() < 1e-9, "{less}");
        assert_eq!(of(&again, "hollow-core-concrete").len(), 4);
        // an outline that is none is refused
        assert_eq!(parts(&SystemDef { outline: vec![p(0.0, 0.0), p(1.0, 0.0)], ..plain.clone() }), Err(Refusal::TooFewPoints));
        assert_eq!(parts(&SystemDef { outline: vec![p(0.0, 0.0), p(4.0, 0.0), p(0.0, 4.0), p(4.0, 4.0)], ..plain }), Err(Refusal::SelfIntersecting));
    }

    #[test]
    fn a_small_opening_is_cut_in_its_slab_and_a_round_one_drilled() {
        let plain = floor(4.8, 6.0, "system.hollow-core-200");
        let whole = volume(&of(&parts(&plain).unwrap(), "hollow-core-concrete"));
        // 300 by 300 in the second slab: no trimmer
        let notched = SystemDef { openings: vec![rect(1.6, 2.0, 0.3, 0.3)], ..plain.clone() };
        let made = parts(&notched).unwrap();
        assert!(of(&made, "steel").is_empty());
        assert!((whole - volume(&of(&made, "hollow-core-concrete")) - 0.3 * 0.3 * 0.2).abs() < 1e-9);
        // a core of 150 drilled through a slab, and one of 200 through a joint between two
        let cored = SystemDef { openings: vec![drilled(0.5, 1.0, 0.15), drilled(2.3, 4.0, 0.2)], ..plain.clone() };
        let made = parts(&cored).unwrap();
        let (a, b) = (std::f64::consts::PI * 0.075 * 0.075, std::f64::consts::PI * 0.1 * 0.1);
        let all: Vec<&PartSolid> = made.iter().collect();
        let before: f64 = parts(&plain).unwrap().iter().map(|p| p.solid.volume()).sum();
        let gone = before - volume(&all);
        assert!((gone - (a + b) * 0.2).abs() < 0.002 * 0.2, "{gone} of {}", (a + b) * 0.2);
        assert_eq!(of(&made, "hollow-core-concrete").len(), 4);
        // an opening outside the floor is refused
        assert_eq!(parts(&SystemDef { openings: vec![rect(4.6, 2.0, 0.3, 0.3)], ..plain.clone() }), Err(Refusal::OpeningOutside));
        assert_eq!(parts(&SystemDef { openings: vec![drilled(1.0, 5.9, 0.2)], ..plain }), Err(Refusal::OpeningOutside));
    }

    #[test]
    fn a_wide_opening_takes_whole_slabs_out_and_hangs_their_ends_in_trimmers() {
        // 800 wide from 1.5 along: wider than a slab may be cut, so the second slab (1210 to
        // 2390) stops either side of it
        let plain = floor(4.8, 6.0, "system.hollow-core-200");
        let opened = SystemDef { openings: vec![rect(1.5, 2.0, 0.8, 1.0)], ..plain.clone() };
        let made = parts(&opened).unwrap();
        let slabs: Vec<_> = of(&made, "hollow-core-concrete").iter().map(|p| p.solid.bounds()).collect();
        assert_eq!(slabs.len(), 5, "the second slab in two");
        let cut: Vec<_> = slabs.iter().filter(|(lo, hi)| lo.x > 1.2 && hi.x < 2.4).collect();
        assert_eq!(cut.len(), 2);
        assert!(cut.iter().any(|(lo, hi)| lo.y.abs() < 1e-9 + 0.011 && (hi.y - 2.0).abs() < 1e-9) && cut.iter().any(|(lo, hi)| (lo.y - 3.0).abs() < 1e-9 && hi.y > 5.9), "{cut:?}");
        // two angles as long as the slab is wide, their seat under the cut ends, and four lugs on
        // the slabs beside it
        let steel: Vec<_> = of(&made, "steel").iter().map(|p| p.solid.bounds()).collect();
        assert_eq!(steel.len(), 6);
        let angles: Vec<_> = steel.iter().filter(|(lo, hi)| (hi.x - lo.x - 1.18).abs() < 1e-9).collect();
        assert_eq!(angles.len(), 2, "{steel:?}");
        for (lo, hi) in &angles {
            assert!((lo.z - (2.8 - 0.008)).abs() < 1e-9 && (hi.z - 3.0).abs() < 1e-9 && (hi.y - lo.y - 0.088).abs() < 1e-9, "{lo} {hi}");
        }
        let lugs: Vec<_> = steel.iter().filter(|(lo, hi)| (hi.x - lo.x - 0.15).abs() < 1e-9).collect();
        assert_eq!(lugs.len(), 4);
        assert!(lugs.iter().all(|(lo, hi)| (lo.z - 3.0).abs() < 1e-9 && (hi.z - 3.008).abs() < 1e-9 && (hi.x < 1.21 + 1e-9 || lo.x > 2.39 - 1e-9)));
        // the joints beside the opening stop at it, and nothing shares volume
        let grout = volume(&of(&parts(&plain).unwrap(), "grout")) - volume(&of(&made, "grout"));
        assert!((grout - 2.0 * 1.0 * 0.02 * 0.2).abs() < 1e-9, "{grout}");
        apart(&made);
        // against the floor's side there is no slab to hang it on
        assert_eq!(parts(&SystemDef { openings: vec![rect(0.2, 2.0, 0.8, 1.0)], ..plain.clone() }), Err(Refusal::OpeningNotFramed));
        // at the floor's end only the far side of it has a trimmer
        let at_end = SystemDef { openings: vec![rect(1.5, 0.0, 0.8, 1.0)], ..plain };
        assert_eq!(of(&parts(&at_end).unwrap(), "steel").len(), 3);
    }

    #[test]
    fn a_wide_slab_floor_has_its_topping_on_its_planks_under_its_top() {
        let plain = floor(4.8, 6.0, "system.wide-slab-200");
        let made = parts(&plain).unwrap();
        let planks: Vec<_> = of(&made, "wide-slab").iter().map(|p| p.solid.bounds()).collect();
        assert_eq!(planks.len(), 2, "two planks 2400 wide");
        assert!(planks.iter().all(|(lo, hi)| (lo.z - 2.8).abs() < 1e-9 && (hi.z - 2.86).abs() < 1e-9), "{planks:?}");
        // the topping is one piece over them, its top the floor's
        let topping: Vec<_> = of(&made, "topping-concrete").iter().map(|p| p.solid.bounds()).filter(|(lo, _)| lo.z > 2.85).collect();
        assert_eq!(topping.len(), 1);
        assert!((topping[0].0.z - 2.86).abs() < 1e-9 && (topping[0].1.z - 3.0).abs() < 1e-9 && topping[0].1.x - topping[0].0.x > 4.79);
        apart(&made);
        // an opening goes through both, with no trimmer; a core too
        let opened = SystemDef { openings: vec![rect(1.0, 2.0, 0.9, 0.6), drilled(3.5, 1.0, 0.2)], ..plain.clone() };
        let cut = parts(&opened).unwrap();
        assert!(of(&cut, "steel").is_empty());
        let (before, after): (f64, f64) = (made.iter().map(|p| p.solid.volume()).sum(), cut.iter().map(|p| p.solid.volume()).sum());
        let gone = (0.9 * 0.6 + std::f64::consts::PI * 0.01) * 0.2;
        assert!((before - after - gone).abs() < 0.001, "{} of {gone}", before - after);
        // and it is laid in an outline as any floor
        let p = DVec2::new;
        let l = SystemDef { outline: vec![p(0.0, 0.0), p(4.8, 0.0), p(4.8, 3.0), p(2.0, 3.0), p(2.0, 6.0), p(0.0, 6.0)], ..plain };
        let made = parts(&l).unwrap();
        let all: f64 = made.iter().map(|p| p.solid.volume()).sum();
        let area = 4.8 * 3.0 + 2.0 * 3.0;
        assert!((all - area * 0.2).abs() < 0.02, "{all} of {}", area * 0.2);
    }
}
