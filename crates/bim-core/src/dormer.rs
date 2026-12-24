//! A dormer on a sloping roof: where its walls, its flat roof and the hole under it lie.

use crate::Slope;
use glam::DVec2;

/// The roof plane a dormer stands on, as its slab has it.
#[derive(Clone, Copy, Debug)]
pub struct Plane<'a> {
    pub outline: &'a [DVec2],
    pub top: f64,
    pub slope: Slope,
}

/// The sizes of a dormer: how wide it is outside, how high its front stands above the roof to
/// the top of its own roof, how thick its walls and that roof are, and how far that roof reaches
/// past the walls (metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub width: f64,
    pub height: f64,
    pub wall: f64,
    pub roof: f64,
    pub over: f64,
}

/// A wall of a dormer on its axis, its outside on the right of its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub start: DVec2,
    pub end: DVec2,
    pub base: f64,
    pub height: f64,
    /// Its elevation in fractions of its length and height, when it is no rectangle.
    pub profile: Vec<DVec2>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dormer {
    /// The front, then the sides.
    pub walls: [Wall; 3],
    /// Its flat roof: the outline and the height of its top.
    pub roof: Vec<DVec2>,
    pub top: f64,
    /// What goes out of the roof below, within its walls.
    pub hole: Vec<DVec2>,
}

impl Dormer {
    /// The dormer with the middle of its front at `at` (in plan); none where it does not fit on
    /// the roof.
    pub fn on(plane: Plane, at: DVec2, s: Sizes) -> Option<Self> {
        let n = plane.outline.len();
        let (a, b) = (*plane.outline.get(plane.slope.edge)?, plane.outline[(plane.slope.edge + 1) % n]);
        let along = (b - a).try_normalize()?;
        let area: f64 = (0..n).map(|i| plane.outline[i].perp_dot(plane.outline[(i + 1) % n])).sum();
        let into = if area >= 0.0 { along.perp() } else { -along.perp() };
        let rise = plane.slope.angle.tan();
        let walls_high = s.height - s.roof;
        if !(rise > 0.05 && s.wall > 0.0 && s.roof > 0.0 && walls_high > 0.2 && s.width > 4.0 * s.wall) {
            return None;
        }
        let depth = (at - a).dot(into);
        let foot = plane.top + depth * rise;
        // a point beside the middle of the front, and further into the roof
        let p = |side: f64, deep: f64| at + along * side + into * deep;
        let (half, back, deep) = (s.width / 2.0, s.height / rise, walls_high / rise);
        let holds = |q: DVec2| (0..n).filter(|&i| {
            let (a, b) = (plane.outline[i], plane.outline[(i + 1) % n]);
            (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x)
        }).count() % 2 == 1;
        if ![p(-half, 0.0), p(half, 0.0), p(half, back - 1e-6), p(-half, back - 1e-6)].into_iter().all(holds) {
            return None;
        }
        // the outside of a wall is on the right of its way: the front looks out of the roof
        let turned = area < 0.0;
        let way = |from: DVec2, to: DVec2| if turned { (to, from) } else { (from, to) };
        let m = s.wall / 2.0;
        let (start, end) = way(p(-half, m), p(half, m));
        let front = Wall { start, end, base: foot, height: walls_high, profile: Vec::new() };
        // a side: whole at the front, gone where its top meets the roof
        let side = |side: f64| {
            let (inner, front, back) = (side * (half - m), s.wall, deep);
            let low = front * rise;
            let out_right = (side > 0.0) != turned;
            let (start, end) = if out_right { (p(inner, front), p(inner, back)) } else { (p(inner, back), p(inner, front)) };
            let ring = [(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            // from the front: its foot rises with the roof up to its level top
            let profile = if out_right { ring.map(|(x, y)| DVec2::new(x, y)) } else { [ring[0], ring[2], ring[1]].map(|(x, y)| DVec2::new(1.0 - x, y)) };
            Wall { start, end, base: foot + low, height: walls_high - low, profile: profile.to_vec() }
        };
        let roof = vec![p(-half - s.over, -s.over), p(half + s.over, -s.over), p(half + s.over, back), p(-half - s.over, back)];
        let hole = vec![p(-half + s.wall, s.wall), p(half - s.wall, s.wall), p(half - s.wall, deep), p(-half + s.wall, deep)];
        (deep > 2.0 * s.wall && walls_high > s.wall * rise).then(|| Self { walls: [front, side(1.0), side(-1.0)], roof, top: foot + s.height, hole })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: Sizes = Sizes { width: 3.0, height: 1.75, wall: 0.15, roof: 0.25, over: 0.1 };

    fn roof(turned: bool) -> Vec<DVec2> {
        // 10 m along the eave (y = 0), 5 m deep
        let mut ring = vec![DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(10.0, 5.0), DVec2::new(0.0, 5.0)];
        if turned {
            ring.reverse();
        }
        ring
    }

    #[test]
    fn a_dormer_stands_on_its_roof_with_its_outside_out() {
        for turned in [false, true] {
            let outline = roof(turned);
            let edge = if turned { 2 } else { 0 };
            let plane = Plane { outline: &outline, top: 3.0, slope: Slope { edge, angle: std::f64::consts::FRAC_PI_4 } };
            let d = Dormer::on(plane, DVec2::new(5.0, 1.0), SIZES).unwrap();
            // the roof is at 4 m there; the front stands on it and its roof on the front
            assert!((d.walls[0].base - 4.0).abs() < 1e-9 && (d.walls[0].height - 1.5).abs() < 1e-9 && (d.top - 5.75).abs() < 1e-9);
            let middle = DVec2::new(5.0, 2.0);
            for w in &d.walls {
                let right = -(w.end - w.start).perp();
                assert!(right.dot((w.start + w.end) / 2.0 - middle) > 0.0, "{turned} {w:?}");
            }
            // a side is as high as the front at the front, and nothing where it ends in the roof
            for w in &d.walls[1..] {
                let at = |f: DVec2| (w.start.lerp(w.end, f.x), w.base + f.y * w.height);
                for f in &w.profile {
                    let (p, z) = at(*f);
                    let on_roof = 3.0 + p.y;
                    assert!((z - on_roof).abs() < 1e-9 || (z - 5.5).abs() < 1e-9, "{p} {z}");
                }
                assert!((w.start.y.min(w.end.y) - 1.15).abs() < 1e-9 && (w.start.y.max(w.end.y) - 2.5).abs() < 1e-9);
            }
            assert!(d.hole.iter().all(|p| p.x > 3.6 && p.x < 6.4 && p.y > 1.1 && p.y < 2.51));
        }
    }

    #[test]
    fn a_dormer_that_does_not_fit_is_none() {
        let outline = roof(false);
        let plane = |angle: f64| Plane { outline: &outline, top: 3.0, slope: Slope { edge: 0, angle } };
        assert!(Dormer::on(plane(0.8), DVec2::new(1.0, 1.0), SIZES).is_none(), "past the gable");
        assert!(Dormer::on(plane(0.8), DVec2::new(5.0, 4.5), SIZES).is_none(), "past the ridge");
        assert!(Dormer::on(plane(0.1), DVec2::new(5.0, 1.0), SIZES).is_none(), "the roof is too flat");
        assert!(Dormer::on(plane(0.8), DVec2::new(5.0, 1.0), SIZES).is_some());
    }
}
