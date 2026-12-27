//! Standing systems that are not a rectangle: a wall with a corner off, a gable.
//!
//! A standing system with an `outline` has it in its own face: every point along its line from
//! its start and up from its base. The system is made as the rectangle its line and its height
//! make, with its openings framed as its type frames them, and then cut to the outline: a part
//! the outline crosses is cut on it, one outside it is left out. What stands past the ends of the
//! rectangle (a layer that runs on around a corner) is kept as it is. A framed system gets a
//! plate along every cut that is not an edge of the rectangle, and its frame ends under it. A
//! curtain wall and a frame get a member along such a cut, and their members and glass end on it.

use crate::boolean::{boolean, BooleanOp};
use crate::element::{PartSolid, SystemDef};
use bim_library::{system::Pattern, SystemGroup};
use crate::profile::Profile;
use crate::solid::{Axes, Solid};
use crate::{Refusal, LINEAR_TOLERANCE};
use glam::DVec2;

/// How far either side of a standing system the solid it is cut with reaches (metres).
const THROUGH: f64 = 5.0;

/// Standing system `s` with an outline as the rectangle it is made as, and the outline in its
/// face. `None` for one without an outline, and for one whose outline is that rectangle.
pub(super) fn bounded(s: &SystemDef) -> Result<Option<(SystemDef, Vec<DVec2>)>, Refusal> {
    if s.outline.is_empty() || s.lies() {
        return Ok(None);
    }
    if s.outline.len() < 3 {
        return Err(Refusal::TooFewPoints);
    }
    let length = (s.end - s.start).length();
    let tol = LINEAR_TOLERANCE;
    // within the rectangle, and reaching all of it: the line and the height say how large it is
    let (lo, hi) = s.outline.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    if lo.x < -tol || lo.y < -tol || hi.x > length + tol || hi.y > s.height + tol || hi.x - lo.x < length - tol || hi.y - lo.y < s.height - tol {
        return Err(Refusal::Degenerate);
    }
    let rectangle = SystemDef { outline: Vec::new(), ..s.clone() };
    let corner = |p: &DVec2| (p.x.abs() < tol || (p.x - length).abs() < tol) && (p.y.abs() < tol || (p.y - s.height).abs() < tol);
    if s.outline.len() == 4 && s.outline.iter().all(corner) {
        return Ok(Some((rectangle, Vec::new())));
    }
    Ok(Some((rectangle, s.outline.clone())))
}

/// The `parts` of standing system `s` (made as its rectangle) cut to `outline` in its face. A
/// framed system gets a plate along every edge of the outline that is not an edge of the
/// rectangle (a sloping cut, a lowered head), as wide and as deep as its members: the members
/// of its frame end under it, everything else on the outline. A plate is cut at the `joints`
/// between the system's prefab units, so each unit has its own. A curtain wall gets a member
/// there too, and all that lies between its members ends on it.
pub(super) fn cut(s: &SystemDef, outline: &[DVec2], joints: &[f64], parts: Vec<PartSolid>) -> Result<Vec<PartSolid>, Refusal> {
    if outline.is_empty() {
        return Ok(parts);
    }
    let dir = (s.end - s.start).try_normalize().ok_or(Refusal::ZeroLength)?;
    let length = (s.end - s.start).length();
    let left = dir.perp();
    let tol = LINEAR_TOLERANCE;
    // the outline through the whole of the system: along its line, up, and across it
    let axes = Axes::new((s.start + left * THROUGH).extend(s.base), dir.extend(0.0), (-left).extend(0.0))?;
    let drawn: Vec<DVec2> = if area2(outline) < 0.0 { outline.iter().rev().copied().collect() } else { outline.to_vec() };
    let n = drawn.len();
    let framing = s.system_type.as_ref().is_some_and(|t| t.framing.is_some());
    // members on a grid with glass between them
    let glazed = !framing && matches!(s.group(), SystemGroup::CurtainWall | SystemGroup::Frame) && s.system_type.as_ref().is_none_or(|t| t.pattern == Pattern::Stack && !t.whole);
    let material = s.system_type.as_ref().map(|t| t.member_material.clone());
    let on_rectangle = |a: DVec2, b: DVec2| {
        let both = |at: &dyn Fn(DVec2) -> f64, to: f64| (at(a) - to).abs() < tol && (at(b) - to).abs() < tol;
        both(&|p| p.x, 0.0) || both(&|p| p.x, length) || both(&|p| p.y, 0.0) || both(&|p| p.y, s.height)
    };
    let plated: Vec<bool> = (0..n).map(|i| (framing || glazed) && !on_rectangle(drawn[i], drawn[(i + 1) % n])).collect();
    // the outline with its plated edges `plate` in and its other edges `rest` in, every corner
    // where its two edges meet
    let inset = |plate: f64, rest: f64| -> Vec<DVec2> {
        let edge = |i: usize| {
            let (a, b) = (drawn[i], drawn[(i + 1) % n]);
            let along = (b - a).try_normalize().unwrap_or(DVec2::X);
            (a + along.perp() * if plated[i] { plate } else { rest }, along)
        };
        (0..n)
            .map(|i| {
                let ((p, t), (q, u)) = (edge((i + n - 1) % n), edge(i));
                let cross = t.perp_dot(u);
                if cross.abs() < 1e-9 {
                    q
                } else {
                    p + t * ((q - p).perp_dot(u) / cross)
                }
            })
            .collect()
    };
    // the members on the edges of a curtain wall stand half outside its rectangle
    let w = s.member.x;
    let past = if glazed { -w / 2.0 } else { 0.0 };
    let ring = if glazed { inset(0.0, past) } else { drawn.clone() };
    let tool = Solid::extrude(&Profile::new(ring.clone(), Vec::new())?, &axes, 2.0 * THROUGH)?;
    // the plates: along the edges that are not the rectangle's, a member's width in from them
    let within: Option<(Vec<DVec2>, Solid)> = if plated.iter().any(|p| *p) {
        let inner = inset(w, past);
        Some((inner.clone(), Solid::extrude(&Profile::new(inner, Vec::new())?, &axes, 2.0 * THROUGH)?))
    } else {
        None
    };
    let half = s.member.y / 2.0;
    let mut kept = Vec::with_capacity(parts.len() + n);
    for part in parts {
        // where it lies in the face, as far as the rectangle goes, and across the system
        let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
        let mut across = (f64::INFINITY, f64::NEG_INFINITY);
        for q in &part.solid.positions {
            let flat = DVec2::new(q.x, q.y) - s.start;
            let at = DVec2::new(flat.dot(dir), q.z - s.base);
            (lo, hi) = (lo.min(at), hi.max(at));
            across = (across.0.min(flat.dot(left)), across.1.max(flat.dot(left)));
        }
        // a member of the frame itself ends under the plates, and so does the glass between them
        let own = across.0 >= -half - tol && across.1 <= half + tol;
        let framed = own && (glazed || framing && part.class == "IfcMember" && part.material == material);
        let (ring, tool) = match &within {
            Some((inner, tool)) if framed => (inner.as_slice(), tool),
            _ => (ring.as_slice(), &tool),
        };
        let (a, b) = (DVec2::new(lo.x.max(0.0), lo.y.max(0.0)), DVec2::new(hi.x.min(length), hi.y.min(s.height)));
        match lies(a, b, ring) {
            Lies::Inside => kept.push(part),
            Lies::Outside => {}
            Lies::Across => match boolean(&part.solid, tool, BooleanOp::Intersection) {
                Ok(solid) => kept.push(PartSolid { solid, ..part }),
                Err(Refusal::Empty) => {}
                Err(refusal) => return Err(refusal),
            },
        }
    }
    if let Some((inner, _)) = &within {
        let across = Axes::new((s.start + left * half).extend(s.base), dir.extend(0.0), (-left).extend(0.0))?;
        for i in (0..n).filter(|i| plated[*i]) {
            let k = (i + 1) % n;
            let mut rest = vec![ring[i], ring[k], inner[k], inner[i]];
            let mut pieces = Vec::new();
            for &u in joints {
                let before = beside(&rest, u, -1.0);
                let after = beside(&rest, u, 1.0);
                // (a sliver is no piece)
                if area2(&before).abs() > 1e-6 && area2(&after).abs() > 1e-6 {
                    pieces.push(before);
                    rest = after;
                }
            }
            pieces.push(rest);
            for piece in pieces {
                kept.push(PartSolid { class: "IfcMember", solid: Solid::extrude(&Profile::new(piece, Vec::new())?, &across, s.member.y)?, material: material.clone() });
            }
        }
    }
    Ok(kept)
}

/// What of convex `ring` lies past `u` along (`way` 1) or before it (`way` -1).
fn beside(ring: &[DVec2], u: f64, way: f64) -> Vec<DVec2> {
    let past = |p: DVec2| (p.x - u) * way;
    let mut kept = Vec::with_capacity(ring.len() + 2);
    for i in 0..ring.len() {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        let (a, b) = (past(p), past(q));
        if a >= -1e-9 {
            kept.push(p);
        }
        if (a > 1e-9 && b < -1e-9) || (a < -1e-9 && b > 1e-9) {
            kept.push(p + (q - p) * (a / (a - b)));
        }
    }
    kept
}

/// Twice the area of `ring`, above zero when it runs counter-clockwise.
fn area2(ring: &[DVec2]) -> f64 {
    (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum()
}

/// How a rectangle lies to an outline.
enum Lies {
    Inside,
    Outside,
    Across,
}

/// How the rectangle from `a` to `b` lies to `ring`: across it when an edge of the ring runs
/// through its inside, else in it or out of it as its middle is. A rectangle with no inside (a
/// part past the system's end) counts as in it.
fn lies(a: DVec2, b: DVec2, ring: &[DVec2]) -> Lies {
    let tol = 1e-7;
    let (lo, hi) = (a + DVec2::splat(tol), b - DVec2::splat(tol));
    if hi.x <= lo.x || hi.y <= lo.y {
        return Lies::Inside;
    }
    let n = ring.len();
    let through = |p: DVec2, q: DVec2| {
        // the part of the edge inside the rectangle, by its parameter along the edge
        let d = q - p;
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for (k, m) in [(-d.x, p.x - lo.x), (d.x, hi.x - p.x), (-d.y, p.y - lo.y), (d.y, hi.y - p.y)] {
            if k.abs() < 1e-15 {
                if m < 0.0 {
                    return false;
                }
            } else if k < 0.0 {
                t0 = t0.max(m / k);
            } else {
                t1 = t1.min(m / k);
            }
        }
        (t1 - t0) * d.length() > tol
    };
    if (0..n).any(|i| through(ring[i], ring[(i + 1) % n])) {
        return Lies::Across;
    }
    let c = (lo + hi) / 2.0;
    if crate::predicates::even_odd(ring, c) {
        Lies::Inside
    } else {
        Lies::Outside
    }
}

#[cfg(test)]
mod tests {
    use super::super::parts;
    use crate::element::{Opening, SystemDef};
    use crate::Refusal;
    use bim_library::Library;
    use glam::DVec2;

    fn frame(outline: Vec<DVec2>, openings: Vec<Opening>) -> SystemDef {
        let generic = SystemDef { grid: None, start: DVec2::new(2.0, 1.0), end: DVec2::new(2.0, 5.8), base: 0.5, height: 2.7, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings, breaks: Vec::new(), outline, division: None, pitch: 0.0 };
        generic.typed_from(&Library::starter(), "system.timber-frame-140").unwrap()
    }

    fn volume(s: &SystemDef) -> f64 {
        parts(s).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    #[test]
    fn a_sloping_plate_is_cut_at_the_joint_between_two_units() {
        let p = DVec2::new;
        let mut s = frame(vec![p(0.0, 0.0), p(4.8, 0.0), p(4.8, 0.9), p(1.2, 2.7), p(0.0, 2.7)], Vec::new());
        let sloping = |s: &SystemDef| {
            let made = parts(s).unwrap();
            // the members that lie along the slope: no stud, which only ends on it
            let on = |q: &glam::DVec3| (q.z - 0.5 - (0.9 + (4.8 - (q.y - 1.0)) * 0.5)).abs() < 1e-6;
            let plates: Vec<(f64, f64, f64)> = made.iter().filter(|m| m.class == "IfcMember" && { let (from, to) = m.solid.positions.iter().filter(|q| on(q)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q.y), b.max(q.y))); to - from > 0.5 }).map(|m| { let (lo, hi) = m.solid.bounds(); (lo.y - 1.0, hi.y - 1.0, m.solid.volume()) }).collect();
            (made, plates)
        };
        s.breaks = vec![2.4];
        let (made, plates) = sloping(&s);
        assert_eq!(plates.len(), 2, "{plates:?}");
        assert!(plates.iter().all(|x| x.1 <= 2.4 + 1e-6 || x.0 >= 2.4 - 1e-6), "{plates:?}");
        // (the battens of its service zone are put on over the joint)
        for m in made.iter().filter(|m| m.class == "IfcMember" && m.solid.bounds().0.x > 1.92) {
            let (lo, hi) = m.solid.bounds();
            assert!(hi.y - 1.0 <= 2.4 + 1e-6 || lo.y - 1.0 >= 2.4 - 1e-6, "over the joint: {lo} {hi}");
        }
        // the two are as much as one through
        s.breaks.clear();
        s.system_type.as_mut().unwrap().framing.as_mut().unwrap().unit = None;
        let (_, through) = sloping(&s);
        assert!(through.len() == 1 && (through[0].2 - plates.iter().map(|x| x.2).sum::<f64>()).abs() < 1e-9, "{through:?} {plates:?}");
    }

    #[test]
    fn a_frame_with_a_corner_off_is_cut_on_its_outline() {
        let p = DVec2::new;
        let whole = frame(Vec::new(), Vec::new());
        // the rectangle as an outline is the rectangle
        let same = frame(vec![p(0.0, 0.0), p(4.8, 0.0), p(4.8, 2.7), p(0.0, 2.7)], Vec::new());
        assert_eq!(parts(&same).unwrap().len(), parts(&whole).unwrap().len());
        // a corner of 1.2 by 0.9 off its top at its end: nothing reaches into it, and what is
        // left weighs less by about the corner's share of the wall
        let cut = frame(vec![p(0.0, 0.0), p(4.8, 0.0), p(4.8, 1.8), p(3.6, 2.7), p(0.0, 2.7)], Vec::new());
        let made = parts(&cut).unwrap();
        for part in &made {
            for q in &part.solid.positions {
                let (u, v) = (q.y - 1.0, q.z - 0.5);
                // above the line from (4.8, 1.8) to (3.6, 2.7): v > 1.8 + (4.8 - u) * 0.75
                assert!(u > 4.8 + 1e-6 || v <= 1.8 + (4.8 - u) * 0.75 + 1e-6, "{u} {v}");
            }
        }
        // along the cut a plate 38 wide, from corner to corner of it
        let plate = made.iter().filter(|p| p.class == "IfcMember").find(|p| {
            let at = |u: f64, v: f64| p.solid.positions.iter().any(|q| (q.y - 1.0 - u).abs() < 1e-6 && (q.z - 0.5 - v).abs() < 1e-6);
            at(4.8, 1.8) && at(3.6, 2.7)
        });
        assert!(plate.is_some_and(|p| (p.solid.volume() - 1.5 * 0.038 * 0.14).abs() < 0.002), "{:?}", plate.map(|p| p.solid.volume()));
        let share = volume(&cut) / volume(&whole);
        let corner = 1.0 - 0.5 * 1.2 * 0.9 / (4.8 * 2.7);
        assert!((share - corner).abs() < 0.03, "{share} {corner}");
        // an opening in it is framed as in any frame
        let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
        let with = frame(vec![p(0.0, 0.0), p(4.8, 0.0), p(4.8, 1.8), p(3.6, 2.7), p(0.0, 2.7)], vec![window]);
        assert!(parts(&with).unwrap().len() > made.len());
        // an outline that does not fill its rectangle, or leaves it, is refused
        assert_eq!(parts(&frame(vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 2.7), p(0.0, 2.7)], Vec::new())).map(|p| p.len()), Err(Refusal::Degenerate));
        assert_eq!(parts(&frame(vec![p(0.0, 0.0), p(4.8, 0.0)], Vec::new())).map(|p| p.len()), Err(Refusal::TooFewPoints));
    }
}
