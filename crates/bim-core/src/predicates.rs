//! Exact geometric predicates. Every topological decision of the kernel (which side of a line or a
//! plane, do two edges cross) goes through these, never through a plain floating-point comparison
//! (ADR-0006). They are Shewchuk's adaptive predicates (the `robust` crate): a floating-point
//! filter first, exact expansion arithmetic only when the filter cannot decide, so the sign is
//! always right for the f64 inputs given.

use glam::{DVec2, DVec3, Vec2};
use std::cmp::Ordering;

/// Which side of the directed line `a → b` point `c` lies on: `Greater` left (counter-clockwise),
/// `Less` right, `Equal` on the line. Exact.
pub fn orient2d(a: DVec2, b: DVec2, c: DVec2) -> Ordering {
    let p = |v: DVec2| robust::Coord { x: v.x, y: v.y };
    sign(robust::orient2d(p(a), p(b), p(c)))
}

/// Which side of the plane through `a`, `b`, `c` point `d` lies on: `Greater` on the side the
/// normal `(b − a) × (c − a)` points to, `Less` on the other, `Equal` in the plane. Exact.
pub fn orient3d(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> Ordering {
    let p = |v: DVec3| robust::Coord3D { x: v.x, y: v.y, z: v.z };
    // robust's sign is positive below the plane, where a, b, c turn clockwise
    sign(-robust::orient3d(p(a), p(b), p(c), p(d)))
}

fn sign(v: f64) -> Ordering {
    v.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
}

/// Whether `c` lies on the closed segment `a`–`b`, given that it lies on its line.
fn within(a: DVec2, b: DVec2, c: DVec2) -> bool {
    c.x >= a.x.min(b.x) && c.x <= a.x.max(b.x) && c.y >= a.y.min(b.y) && c.y <= a.y.max(b.y)
}

/// Whether the closed segments `a`–`b` and `c`–`d` share a point (crossing, touching or
/// overlapping). Exact.
pub fn segments_meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    // Disjoint closed intervals cannot intersect. Keep touching intervals for the exact test.
    if a.x.max(b.x) < c.x.min(d.x) || c.x.max(d.x) < a.x.min(b.x)
        || a.y.max(b.y) < c.y.min(d.y) || c.y.max(d.y) < a.y.min(b.y) {
        return false;
    }
    let opposite = |p: Ordering, q: Ordering| p != Ordering::Equal && q != Ordering::Equal && p != q;
    let (d1, d2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (d3, d4) = (orient2d(c, d, a), orient2d(c, d, b));
    if opposite(d1, d2) && opposite(d3, d4) {
        return true;
    }
    (d1 == Ordering::Equal && within(a, b, c))
        || (d2 == Ordering::Equal && within(a, b, d))
        || (d3 == Ordering::Equal && within(c, d, a))
        || (d4 == Ordering::Equal && within(c, d, b))
}

/// Where a point lies against a closed polygon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inside {
    Inside,
    Outside,
    Boundary,
}

/// Whether `p` lies inside, outside or on the boundary of the polygon `ring` (either
/// orientation, not closed by a repeated point). Exact: crossings are counted with `orient2d`.
pub fn point_in_ring(p: DVec2, ring: &[DVec2]) -> Inside {
    let mut winding = 0i32;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let side = orient2d(a, b, p);
        if side == Ordering::Equal && within(a, b, p) {
            return Inside::Boundary;
        }
        if a.y <= p.y {
            if b.y > p.y && side == Ordering::Greater {
                winding += 1;
            }
        } else if b.y <= p.y && side == Ordering::Less {
            winding -= 1;
        }
    }
    if winding == 0 { Inside::Outside } else { Inside::Inside }
}

/// A point as its holder keeps it: flat or in space, a vector or an array, single or double. What is
/// flat lies at height 0.
pub trait Place: Copy {
    fn place(self) -> DVec3;
}

impl Place for DVec3 {
    fn place(self) -> DVec3 {
        self
    }
}

impl Place for DVec2 {
    fn place(self) -> DVec3 {
        self.extend(0.0)
    }
}

impl Place for Vec2 {
    fn place(self) -> DVec3 {
        self.as_dvec2().extend(0.0)
    }
}

impl Place for [f64; 3] {
    fn place(self) -> DVec3 {
        DVec3::from_array(self)
    }
}

impl Place for [f64; 2] {
    fn place(self) -> DVec3 {
        DVec3::new(self[0], self[1], 0.0)
    }
}

impl Place for (f32, f32) {
    fn place(self) -> DVec3 {
        DVec3::new(f64::from(self.0), f64::from(self.1), 0.0)
    }
}

impl Place for [f32; 2] {
    fn place(self) -> DVec3 {
        DVec3::new(f64::from(self[0]), f64::from(self[1]), 0.0)
    }
}

/// Whether `p` lies inside the polygon `ring`, both seen from above, by the even-odd rule: an odd
/// number of its sides lie to the right of `p`. In plain floating point, for what is measured or
/// shown; a point on a side may fall either way. A topological decision takes [`point_in_ring`].
pub fn even_odd<P: Place>(ring: &[P], p: impl Place) -> bool {
    even_odd_by(ring.len(), |i| ring[i].place().truncate(), p.place().truncate())
}

/// [`even_odd`] of the polygon of `n` corners that `corner` tells, for one that is kept otherwise.
pub fn even_odd_by(n: usize, corner: impl Fn(usize) -> DVec2, p: DVec2) -> bool {
    (0..n).filter(|&i| {
        let (a, b) = (corner(i), corner((i + 1) % n));
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
    }).count() % 2 == 1
}

/// Whether `p` lies in the face with the outlines `loops`, one within another being a hole.
pub fn in_loops<P: Place>(loops: &[Vec<P>], p: impl Place) -> bool {
    loops.iter().filter(|ring| even_odd(ring.as_slice(), p)).count() % 2 == 1
}

/// The part of the segment `a`–`b` (0 to 1) of its point nearest to `p`; 0 for one without length.
pub fn along_segment(p: impl Place, a: impl Place, b: impl Place) -> f64 {
    let (a, b) = (a.place(), b.place());
    let long = a.distance_squared(b);
    if long > 0.0 { ((p.place() - a).dot(b - a) / long).clamp(0.0, 1.0) } else { 0.0 }
}

/// The distance from `p` to the segment `a`–`b`; to `a` for one without length.
pub fn to_segment(p: impl Place, a: impl Place, b: impl Place) -> f64 {
    let (from, to) = (a.place(), b.place());
    p.place().distance(from + (to - from) * along_segment(p, a, b))
}

/// The orientation of a simple polygon whose consecutive points are distinct and never three on
/// one line (see [`crate::profile::Profile::new`]): `Greater` counter-clockwise, `Less`
/// clockwise, `Equal` for fewer than three points. Exact: decided at its lowest-leftmost point,
/// which is a convex corner.
pub fn ring_orientation(ring: &[DVec2]) -> Ordering {
    let n = ring.len();
    if n < 3 {
        return Ordering::Equal;
    }
    let lowest = (0..n).min_by(|&i, &j| (ring[i].y, ring[i].x).partial_cmp(&(ring[j].y, ring[j].x)).unwrap_or(Ordering::Equal)).unwrap();
    orient2d(ring[(lowest + n - 1) % n], ring[lowest], ring[(lowest + 1) % n])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_odd_says_what_the_exact_test_says_away_from_the_sides() {
        // a U, either way round: in its legs, in its bottom, between its legs and beside it
        let u = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (4.0, 4.0), (4.0, 1.0), (2.0, 1.0), (2.0, 4.0), (0.0, 4.0)].map(DVec2::from);
        let back: Vec<DVec2> = u.iter().rev().copied().collect();
        for (at, inside) in [((1.0, 3.0), true), ((5.0, 3.0), true), ((3.0, 0.5), true), ((3.0, 3.0), false), ((7.0, 0.5), false), ((-1.0, 1.0), false)] {
            let p = DVec2::from(at);
            assert_eq!((even_odd(&u, p), even_odd(&back, p), point_in_ring(p, &u) == Inside::Inside), (inside, inside, inside), "{at:?}");
        }
        assert!(!even_odd::<DVec2>(&[], DVec2::ZERO) && !even_odd(&u[..2], DVec2::new(1.0, 0.5)));
    }

    #[test]
    fn a_polygon_says_the_same_however_its_points_are_kept() {
        let u = [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [4.0, 4.0], [4.0, 1.0], [2.0, 1.0], [2.0, 4.0], [0.0, 4.0f64]];
        let (vectors, single) = (u.map(DVec2::from), u.map(|p| p.map(|v| v as f32)));
        let high = u.map(|[x, y]| [x, y, 7.5]);
        // on a raster that also meets corners and sides: none of the forms decides those otherwise
        for i in -2..=14 {
            for j in -2..=10 {
                let p = [f64::from(i) * 0.5, f64::from(j) * 0.5];
                let said = even_odd(&u, p);
                assert_eq!(
                    [even_odd(&vectors, DVec2::from(p)), even_odd(&single, p.map(|v| v as f32)), even_odd(&high, p), even_odd_by(8, |k| vectors[k], p.into())],
                    [said; 4],
                    "{p:?}"
                );
            }
        }
        // a face with a hole, and an island in the hole
        let square = |half: f64| vec![[-half, -half], [half, -half], [half, half], [-half, half]];
        let face = [square(1.0), square(3.0), square(2.0)];
        assert_eq!([0.5, 1.5, 2.5, 3.5].map(|x| in_loops(&face, [x, 0.25])), [true, false, true, false]);
        assert!(!in_loops::<DVec2>(&[], DVec2::ZERO));
    }

    #[test]
    fn a_segment_is_measured_to_its_nearest_point_and_one_without_length_to_its_start() {
        let (a, b) = ([1.0f64, 1.0], [5.0f64, 1.0]);
        assert_eq!([[3.0f64, 4.0], [-2.0, 5.0], [9.0, 1.0]].map(|p| (along_segment(p, a, b), to_segment(p, a, b))), [(0.5, 3.0), (0.0, 5.0), (1.0, 4.0)]);
        assert_eq!(to_segment(DVec3::new(1.0, 0.0, 2.0), DVec3::ZERO, DVec3::X * 4.0), 2.0);
        assert_eq!(to_segment(Vec2::new(0.0, 2.0), Vec2::ZERO, Vec2::X), 2.0);
        // two ends on one place, and two a hair apart: a distance, not `NaN`
        assert_eq!((along_segment([4.0f64, 5.0], a, a), to_segment([4.0f64, 5.0], a, a)), (0.0, 5.0));
        assert!((to_segment([3.0f64, 4.0], [0.0f64, 0.0], [1e-170f64, 0.0]) - 5.0).abs() < 1e-12);
    }

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn orient2d_is_exact_where_plain_doubles_are_not() {
        // points on the line y = x, far out, nudged by one unit in the last place: the plain
        // determinant loses the sign, the adaptive predicate does not
        let a = v(0.5, 0.5);
        let b = v(12.0, 12.0);
        let c = v(24.0, 24.0);
        assert_eq!(orient2d(a, b, c), Ordering::Equal);
        let above = v(24.0, f64::from_bits(24.0f64.to_bits() + 1));
        assert_eq!(orient2d(a, b, above), Ordering::Greater);
        let below = v(24.0, f64::from_bits(24.0f64.to_bits() - 1));
        assert_eq!(orient2d(a, b, below), Ordering::Less);
    }

    #[test]
    fn orient2d_on_a_fine_grid_agrees_with_exact_rationals() {
        // Shewchuk's classic failure case for the plain determinant: a grid of tiny steps around a
        // point on a line, compared with the exact answer computed in i128 on scaled integers
        let scale = 2f64.powi(-53);
        let (a, b) = (v(12.0, 12.0), v(24.0, 24.0));
        for i in 0..64 {
            for j in 0..64 {
                let c = v(0.5 + i as f64 * scale, 0.5 + j as f64 * scale);
                // exact: sign of (b - a) x (c - a) with c = 0.5 + k·2⁻⁵³, all values multiples of 2⁻⁵³
                let unit = |x: f64| (x / scale) as i128;
                let (ax, ay, bx, by) = (unit(a.x), unit(a.y), unit(b.x), unit(b.y));
                let (cx, cy) = (unit(0.5) + i as i128, unit(0.5) + j as i128);
                let exact = ((bx - ax) * (cy - ay) - (by - ay) * (cx - ax)).cmp(&0);
                assert_eq!(orient2d(a, b, c), exact, "i {i}, j {j}");
            }
        }
    }

    #[test]
    fn orient3d_follows_the_right_hand_normal() {
        let (a, b, c) = (DVec3::ZERO, DVec3::X, DVec3::Y);
        assert_eq!(orient3d(a, b, c, DVec3::Z), Ordering::Greater);
        assert_eq!(orient3d(a, b, c, -DVec3::Z), Ordering::Less);
        assert_eq!(orient3d(a, b, c, DVec3::new(5.0, -3.0, 0.0)), Ordering::Equal);
    }

    #[test]
    fn segments_meet_when_they_cross_touch_or_overlap() {
        assert!(segments_meet(v(0.0, 0.0), v(2.0, 2.0), v(0.0, 2.0), v(2.0, 0.0)));
        assert!(segments_meet(v(0.0, 0.0), v(2.0, 0.0), v(2.0, 0.0), v(3.0, 1.0)), "touch at an end");
        assert!(segments_meet(v(0.0, 0.0), v(2.0, 0.0), v(1.0, 0.0), v(3.0, 0.0)), "overlap");
        assert!(!segments_meet(v(0.0, 0.0), v(2.0, 0.0), v(3.0, 0.0), v(4.0, 0.0)), "in line, apart");
        assert!(!segments_meet(v(0.0, 0.0), v(2.0, 0.0), v(0.0, 1.0), v(2.0, 1.0)), "parallel");
        assert!(!segments_meet(v(0.0, 0.0), v(1.0, 1.0), v(2.0, 0.0), v(1.5, 1.0)));
    }

    #[test]
    fn points_against_a_ring() {
        let square = [v(0.0, 0.0), v(2.0, 0.0), v(2.0, 2.0), v(0.0, 2.0)];
        assert_eq!(point_in_ring(v(1.0, 1.0), &square), Inside::Inside);
        assert_eq!(point_in_ring(v(3.0, 1.0), &square), Inside::Outside);
        assert_eq!(point_in_ring(v(2.0, 1.0), &square), Inside::Boundary);
        assert_eq!(point_in_ring(v(0.0, 0.0), &square), Inside::Boundary);
        let mut reversed = square;
        reversed.reverse();
        assert_eq!(point_in_ring(v(1.0, 1.0), &reversed), Inside::Inside);
    }

    #[test]
    fn ring_orientation_is_decided_exactly() {
        let ccw = [v(0.0, 0.0), v(2.0, 0.0), v(2.0, 2.0), v(0.0, 2.0)];
        assert_eq!(ring_orientation(&ccw), Ordering::Greater);
        let mut cw = ccw;
        cw.reverse();
        assert_eq!(ring_orientation(&cw), Ordering::Less);
        assert_eq!(ring_orientation(&[v(0.0, 0.0), v(1.0, 1.0)]), Ordering::Equal);
        // an L whose lowest-leftmost corner is not the first point
        let l = [v(2.0, 0.0), v(2.0, 1.0), v(1.0, 1.0), v(1.0, 2.0), v(0.0, 2.0), v(0.0, 0.0)];
        assert_eq!(ring_orientation(&l), Ordering::Greater);
    }
}
