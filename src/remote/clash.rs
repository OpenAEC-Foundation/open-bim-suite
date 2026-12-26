//! Whether two elements really run through each other, from their triangles.
//!
//! The boxes around two elements say where they may meet; this says whether they do. The surfaces
//! are cut against each other triangle by triangle: where they cross lies a curve, and how far one
//! reaches into the other is read from that curve and the corners of each inside the other: how
//! wide those lie, seen the way they lie closest, square to one of the faces that cross. Faces
//! that lie against each other do not cross. An element wholly inside another, or in one plane with
//! it, has no crossing; it is found by a point just behind a face of one that lies in both.

use glam::Vec3;
use serde_json::{json, Value};

pub type Triangle = [Vec3; 3];

/// What two elements do to each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meeting {
    /// The surfaces cross, or the two run on in each other with their faces in one plane.
    pub crossing: bool,
    /// One lies wholly inside the other.
    pub inside: bool,
    /// How far one reaches into the other, in metres.
    pub depth: f32,
    /// The middle of where they meet.
    pub at: Vec3,
}

const NEAR: f32 = 1e-5;

/// The piece of line two triangles share, where one crosses the other. Triangles in one plane
/// share none: faces lying against each other are no clash.
pub fn crossing(a: &Triangle, b: &Triangle) -> Option<(Vec3, Vec3)> {
    let normal_b = (b[1] - b[0]).cross(b[2] - b[0]);
    let normal_a = (a[1] - a[0]).cross(a[2] - a[0]);
    let (normal_a, normal_b) = (normal_a.try_normalize()?, normal_b.try_normalize()?);
    let side_a = a.map(|p| (p - b[0]).dot(normal_b));
    let side_b = b.map(|p| (p - a[0]).dot(normal_a));
    let apart = |s: &[f32; 3]| s.iter().all(|&d| d > -NEAR) || s.iter().all(|&d| d < NEAR);
    if apart(&side_a) || apart(&side_b) {
        return None;
    }
    let along = normal_a.cross(normal_b).try_normalize()?;
    // where the edges of a triangle pass through the plane of the other, measured along the line
    let span = |t: &Triangle, s: &[f32; 3]| {
        let mut hits = Vec::with_capacity(2);
        for k in 0..3 {
            let (i, j) = (k, (k + 1) % 3);
            if (s[i] > 0.0) != (s[j] > 0.0) {
                let p = t[i] + (t[j] - t[i]) * (s[i] / (s[i] - s[j]));
                hits.push((p.dot(along), p));
            }
        }
        (hits.len() == 2).then(|| if hits[0].0 <= hits[1].0 { (hits[0], hits[1]) } else { (hits[1], hits[0]) })
    };
    let (a0, a1) = span(a, &side_a)?;
    let (b0, b1) = span(b, &side_b)?;
    let from = if a0.0 >= b0.0 { a0 } else { b0 };
    let to = if a1.0 <= b1.0 { a1 } else { b1 };
    (to.0 - from.0 > NEAR).then_some((from.1, to.1))
}

/// Whether `p` lies inside the closed surface of `mesh`: a ray from it passes the surface an odd
/// number of times. The ray runs a little askew, so that it does not slide along an edge.
pub fn inside(p: Vec3, mesh: &[Triangle]) -> bool {
    inside_by(p, mesh, Vec3::new(0.577_215_7, 0.301_029_98, 0.757_872_1))
}

/// As [`inside`], by a ray along `way`.
fn inside_by(p: Vec3, mesh: &[Triangle], way: Vec3) -> bool {
    let dir = way.normalize();
    let mut passes = 0;
    for t in mesh {
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let h = dir.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-9 {
            continue;
        }
        let s = p - t[0];
        let u = s.dot(h) / det;
        let q = s.cross(e1);
        let v = dir.dot(q) / det;
        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && e2.dot(q) / det > NEAR {
            passes += 1;
        }
    }
    passes % 2 == 1
}

fn bounds(mesh: &[Triangle]) -> Option<(Vec3, Vec3)> {
    let mut points = mesh.iter().flatten();
    let first = *points.next()?;
    Some(points.fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p))))
}

/// The ways to look at faces that cross, at most: a round thing has a face every way.
const WAYS: usize = 40;
/// The faces of each of two elements that do not cross, at most, behind which a point is tried.
const TRIED: usize = 24;

/// What the elements with triangles `a` and `b` do to each other.
pub fn meeting(a: &[Triangle], b: &[Triangle]) -> Option<Meeting> {
    let ((a_lo, a_hi), (b_lo, b_hi)) = (bounds(a)?, bounds(b)?);
    let (lo, hi) = (a_lo.max(b_lo) - Vec3::splat(NEAR), a_hi.min(b_hi) + Vec3::splat(NEAR));
    if lo.cmpgt(hi).any() {
        return None;
    }
    // only the triangles that reach into the box the two share can cross
    let reach = |t: &Triangle| {
        let (t_lo, t_hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        (!(t_lo.cmpgt(hi).any() || t_hi.cmplt(lo).any())).then_some((*t, t_lo, t_hi))
    };
    let near_a: Vec<_> = a.iter().filter_map(reach).collect();
    let near_b: Vec<_> = b.iter().filter_map(reach).collect();
    let mut shared: Vec<Vec3> = Vec::new();
    // along the axes and square to the faces that cross
    let mut ways = vec![Vec3::X, Vec3::Y, Vec3::Z];
    for (ta, a_lo, a_hi) in &near_a {
        for (tb, b_lo, b_hi) in &near_b {
            if a_lo.cmpgt(*b_hi).any() || b_lo.cmpgt(*a_hi).any() {
                continue;
            }
            if let Some((p, q)) = crossing(ta, tb) {
                shared.extend([p, q]);
                for t in [ta, tb] {
                    let way = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                    if ways.len() < WAYS && way != Vec3::ZERO && ways.iter().all(|w| w.dot(way).abs() < 0.999_9) {
                        ways.push(way);
                    }
                }
            }
        }
    }
    if !shared.is_empty() {
        // what the two share is bounded by the curve and by the corners of each that lie inside
        // the other
        for (near, other) in [(&near_a, b), (&near_b, a)] {
            for (t, ..) in near {
                for &p in t {
                    if !(p.cmplt(lo).any() || p.cmpgt(hi).any() || shared.contains(&p)) && inside(p, other) {
                        shared.push(p);
                    }
                }
            }
        }
        // (from one of them: far from the origin the way there would eat the millimetres)
        let first = shared[0];
        let wide = |way: &Vec3| {
            let (low, high) = shared.iter().map(|p| (*p - first).dot(*way)).fold((0.0f32, 0.0f32), |(low, high), d| (low.min(d), high.max(d)));
            high - low
        };
        let depth = ways.iter().map(wide).fold(f32::INFINITY, f32::min);
        let (c_lo, c_hi) = shared.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        return Some(Meeting { crossing: true, inside: false, depth, at: (c_lo + c_hi) * 0.5 });
    }
    // no crossing: apart, or one wholly inside the other, or in one plane with it. A point a
    // little behind a face of one of them lies in both then (a ray along an edge may miscount:
    // two that say the same do not)
    let lies_in = |p: Vec3, mesh: &[Triangle]| inside(p, mesh) && inside_by(p, mesh, Vec3::new(-0.541_196_1, -0.324_919_7, -0.775_990_3));
    let behind = |near: &[(Triangle, Vec3, Vec3)]| {
        near.iter().step_by(near.len().div_ceil(TRIED).max(1)).any(|(t, ..)| {
            let (at, way) = ((t[0] + t[1] + t[2]) / 3.0, (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero() * 1e-4);
            [at - way, at + way].into_iter().any(|p| lies_in(p, a) && lies_in(p, b))
        })
    };
    if !behind(&near_a) && !behind(&near_b) {
        return None;
    }
    let fits = |(i_lo, i_hi): (Vec3, Vec3), (o_lo, o_hi): (Vec3, Vec3)| i_lo.cmpge(o_lo - Vec3::splat(1e-4)).all() && i_hi.cmple(o_hi + Vec3::splat(1e-4)).all();
    let inside = fits((a_lo, a_hi), (b_lo, b_hi)) || fits((b_lo, b_hi), (a_lo, a_hi));
    let (lo, hi) = (a_lo.max(b_lo), a_hi.min(b_hi));
    Some(Meeting { crossing: !inside, inside, depth: (hi - lo).min_element(), at: (lo + hi) * 0.5 })
}

/// The answer for one pair, as the command gives it.
pub fn answer(a: Value, b: Value, met: Option<Meeting>) -> Value {
    match met {
        Some(m) => json!({ "a": a, "b": b, "crossing": m.crossing, "inside": m.inside, "depth": (m.depth as f64 * 1e4).round() / 1e4, "at": [m.at.x, m.at.y, m.at.z] }),
        None => json!({ "a": a, "b": b, "crossing": false, "inside": false, "depth": 0.0 }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box from `lo` to `hi`, wound outward.
    fn block(lo: [f32; 3], hi: [f32; 3]) -> Vec<Triangle> {
        let p = |x: usize, y: usize, z: usize| Vec3::new([lo[0], hi[0]][x], [lo[1], hi[1]][y], [lo[2], hi[2]][z]);
        let quad = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| [[a, b, c], [a, c, d]];
        [
            quad(p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)),
            quad(p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)),
            quad(p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)),
            quad(p(0, 1, 0), p(0, 1, 1), p(1, 1, 1), p(1, 1, 0)),
            quad(p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)),
            quad(p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)),
        ]
        .concat()
    }

    #[test]
    fn a_beam_through_a_wall_reaches_in_by_the_wall() {
        let wall = block([0.0, -2.0, 0.0], [0.2, 2.0, 3.0]);
        let beam = block([-1.0, -0.1, 1.0], [1.0, 0.1, 1.3]);
        let m = meeting(&beam, &wall).expect("they meet");
        assert!(m.crossing && !m.inside);
        assert!((m.depth - 0.2).abs() < 1e-3, "depth {}", m.depth);
    }

    #[test]
    fn a_beam_let_into_a_wall_by_a_little_is_a_shallow_meeting() {
        let wall = block([0.0, -2.0, 0.0], [0.2, 2.0, 3.0]);
        let beam = block([-1.0, -0.1, 1.0], [0.005, 0.1, 1.3]);
        let m = meeting(&beam, &wall).expect("they meet");
        assert!(m.crossing);
        assert!((m.depth - 0.005).abs() < 1e-3, "depth {}", m.depth);
    }

    #[test]
    fn how_far_one_reaches_into_another_does_not_depend_on_how_they_stand() {
        // the ends of two beams in line a centimetre into each other, laid askew
        let turned = |mesh: Vec<Triangle>| -> Vec<Triangle> { mesh.into_iter().map(|t| t.map(|p| glam::Quat::from_rotation_z(0.6) * p + Vec3::new(80.0, -12.0, 3.0))).collect() };
        let (first, second) = (turned(block([0.0, 0.0, 0.0], [5.0, 0.6, 0.65])), turned(block([4.99, 0.01, 0.1], [9.0, 0.59, 0.64])));
        let m = meeting(&first, &second).expect("they meet");
        assert!(m.crossing && (m.depth - 0.01).abs() < 1e-3, "depth {}", m.depth);
    }

    #[test]
    fn faces_lying_against_each_other_do_not_meet() {
        let wall = block([0.0, -2.0, 0.0], [0.2, 2.0, 3.0]);
        let beam = block([-1.0, -0.1, 1.0], [0.0, 0.1, 1.3]);
        assert_eq!(meeting(&beam, &wall), None);
    }

    #[test]
    fn a_beam_that_runs_on_in_line_with_another_does_not_lie_inside_it() {
        // their end faces a hair into each other, as rounding leaves them
        let first = block([0.0, 0.0, 0.0], [5.0, 0.4, 0.6]);
        let mut second = block([4.999_98, 0.0, 0.0], [9.0, 0.4, 0.6]);
        // (whichever of its faces is tried first)
        for _ in 0..second.len() {
            second.rotate_left(1);
            assert_eq!(meeting(&first, &second), None);
            assert_eq!(meeting(&second, &first), None);
        }
    }

    #[test]
    fn beams_in_line_that_run_a_metre_into_each_other_meet_though_no_face_crosses() {
        let (first, second) = (block([0.0, 0.0, 0.0], [5.0, 0.4, 0.6]), block([4.0, 0.0, 0.0], [9.0, 0.4, 0.6]));
        let m = meeting(&first, &second).expect("they meet");
        assert!(m.crossing && !m.inside && (m.depth - 0.4).abs() < 1e-3, "{m:?}");
        assert!(m.at.x > 4.0 && m.at.x < 5.0, "{m:?}");
        // end to end they only touch, and one drawn twice lies in itself
        assert_eq!(meeting(&first, &block([5.0, 0.0, 0.0], [9.0, 0.4, 0.6])), None);
        assert!(meeting(&first, &first).is_some_and(|m| m.inside));
    }

    #[test]
    fn a_brace_under_a_roof_whose_boxes_overlap_does_not_meet() {
        // the box around the sloping brace reaches into the roof's; the brace itself stays under it
        let roof = block([0.0, 0.0, 3.0], [6.0, 6.0, 3.3]);
        let brace: Vec<Triangle> = vec![[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1, 0.0, 0.0), Vec3::new(3.0, 3.0, 2.9)], [Vec3::new(3.0, 3.0, 2.9), Vec3::new(6.0, 6.0, 3.2), Vec3::new(6.0, 5.9, 3.2)]];
        let roof_far = block([0.0, 0.0, 3.25], [2.0, 2.0, 3.5]);
        assert!(meeting(&brace, &roof).is_some_and(|m| m.crossing));
        assert_eq!(meeting(&brace, &roof_far), None);
    }

    #[test]
    fn an_element_wholly_inside_another_is_found() {
        let slab = block([0.0, 0.0, 0.0], [5.0, 5.0, 0.4]);
        let pipe = block([1.0, 1.0, 0.1], [4.0, 1.1, 0.2]);
        let m = meeting(&pipe, &slab).expect("inside");
        assert!(m.inside && !m.crossing);
        assert!((m.depth - 0.1).abs() < 1e-3);
        assert_eq!(meeting(&pipe, &block([10.0, 0.0, 0.0], [11.0, 1.0, 1.0])), None);
    }
}
