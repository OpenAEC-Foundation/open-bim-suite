//! The dimensions of the walls of a structural plan that stand together as a core (about a stair,
//! a lift or a shaft): along each side a chain over the faces of the walls that reach it and the
//! ends of those that run along it, so the openings between them too.

use super::super::common::grids::GridRow;
use glam::DVec2;

/// A wall as a plan shows it: its axis, half its thickness, and from where to where along the
/// axis it is open.
#[derive(Debug, Clone)]
pub struct PlanWall {
    pub start: DVec2,
    pub end: DVec2,
    pub half: f64,
    pub open: Vec<[f64; 2]>,
}

impl PlanWall {
    fn way(&self) -> DVec2 {
        (self.end - self.start).normalize_or_zero()
    }

    fn length(&self) -> f64 {
        self.start.distance(self.end)
    }

    /// How far `p` is from its axis.
    fn far(&self, p: DVec2) -> f64 {
        let t = (p - self.start).dot(self.way()).clamp(0.0, self.length());
        p.distance(self.start + self.way() * t)
    }
}

/// Walls make a core with one another when they run the same way or square to it, no farther off
/// than this (the sine of the angle).
const ASKEW: f64 = 0.009;
/// How far apart walls that stand against one another may be drawn (metres).
const JOINT: f64 = 0.05;
/// Two walls in line with an opening no wider than this between them belong together, unless one
/// is shorter than the least (a pier of a front) or longer than the most.
const PASSAGE: f64 = 5.0;
const PIER: f64 = 0.5;
const FRONT: f64 = 13.0;
/// A core has at least so many walls, and is at least so wide.
const WALLS: usize = 4;
const LEAST: f64 = 1.5;
/// A wall no farther than this from the side of its core is on that side.
const ON_SIDE: f64 = 0.35;
/// What is smaller than this has no dimension of its own.
const SMALL: f64 = 0.06;
/// How far a chain stands off its side (metres on paper).
const CLEAR: f64 = 0.007;

/// Whether two walls belong to one core.
fn together(a: &PlanWall, b: &PlanWall) -> bool {
    let angle = a.way().perp_dot(b.way()).abs();
    if angle > ASKEW && a.way().dot(b.way()).abs() > ASKEW {
        return false;
    }
    let apart = a.far(b.start).min(a.far(b.end)).min(b.far(a.start)).min(b.far(a.end));
    if apart <= a.half + b.half + JOINT {
        return true;
    }
    if angle > ASKEW {
        return false;
    }
    let along = |p: DVec2| (p - a.start).dot(a.way());
    let gap = (along(b.start).min(along(b.end)) - a.length()).max(-along(b.start).max(along(b.end)));
    let lengths = PIER..=FRONT;
    a.way().perp_dot(b.start - a.start).abs() < JOINT && gap > 0.0 && gap < PASSAGE && lengths.contains(&a.length()) && lengths.contains(&b.length())
}

/// The chains along the cores among `walls`. A core that takes up most of the plan (`size`, how
/// wide and high it is) is the building itself, which has its own dimensions.
pub fn core_dimensions(walls: &[PlanWall], size: [f64; 2]) -> Vec<GridRow> {
    let walls: Vec<&PlanWall> = walls.iter().filter(|w| w.length() > 1e-6).collect();
    // the walls that hang together
    let mut left: Vec<usize> = (0..walls.len()).collect();
    let mut rows = Vec::new();
    while let Some(first) = left.first().copied() {
        left.remove(0);
        let mut core = vec![first];
        let mut k = 0;
        while k < core.len() {
            let (near, far): (Vec<usize>, Vec<usize>) = left.iter().partition(|o| together(walls[core[k]], walls[**o]));
            core.extend(near);
            left = far;
            k += 1;
        }
        if core.len() >= WALLS {
            let core: Vec<&PlanWall> = core.into_iter().map(|k| walls[k]).collect();
            rows.extend(sides(&core, size));
        }
    }
    rows
}

/// The chains along the sides of one core.
fn sides(core: &[&PlanWall], size: [f64; 2]) -> Vec<GridRow> {
    // it lies the way most of its walls run
    let runs = |way: DVec2| core.iter().filter(|w| w.way().perp_dot(way).abs() <= ASKEW).map(|w| w.length()).sum::<f64>();
    let Some(along) = core.iter().map(|w| w.way()).max_by(|a, b| runs(*a).total_cmp(&runs(*b))) else { return Vec::new() };
    let ways = [along, along.perp()];
    // from where to where it reaches along each way, with the thickness of its walls
    let reach = ways.map(|way| {
        let ends = core.iter().flat_map(|w| {
            let half = w.half * w.way().perp_dot(way).abs();
            [w.start, w.end].into_iter().flat_map(move |p| [p.dot(way) - half, p.dot(way) + half])
        });
        ends.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], t| [lo.min(t), hi.max(t)])
    });
    let wide = reach.map(|[lo, hi]| hi - lo);
    if wide.iter().any(|w| *w < LEAST) || wide[0] * wide[1] * 2.0 > size[0] * size[1] {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for i in 0..2 {
        let (u, v) = (ways[i], ways[1 - i]);
        let mut said: Option<Vec<f64>> = None;
        for (side, edge) in reach[1 - i].into_iter().enumerate() {
            let mut faces: Vec<[f64; 2]> = Vec::new();
            let mut ends: Vec<f64> = Vec::new();
            for w in core {
                let (us, vs) = ([w.start.dot(u), w.end.dot(u)], [w.start.dot(v), w.end.dot(v)]);
                if w.way().perp_dot(u).abs() <= ASKEW {
                    if (vs[0] - edge).abs() < ON_SIDE {
                        ends.extend(us);
                        let to = (us[1] - us[0]).signum();
                        ends.extend(w.open.iter().flatten().map(|t| us[0] + to * t));
                    }
                } else if (if side == 0 { vs[0].min(vs[1]) } else { vs[0].max(vs[1]) } - edge).abs() < ON_SIDE {
                    faces.push([us[0] - w.half, us[0] + w.half]);
                }
            }
            // a wall that runs into another ends at its face
            ends.retain(|t| !faces.iter().any(|[a, b]| (a - JOINT..=b + JOINT).contains(t)));
            let [lo, hi] = reach[i];
            let mut at: Vec<f64> = ends.into_iter().chain(faces.into_iter().flatten()).filter(|t| *t > lo + SMALL && *t < hi - SMALL).collect();
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < SMALL);
            at.insert(0, lo);
            at.push(hi);
            // the other side says it already
            if said.as_ref().is_some_and(|s| s.len() == at.len() && s.iter().zip(&at).all(|(a, b)| (a - b).abs() < JOINT / 2.0)) {
                continue;
            }
            said = Some(at.clone());
            // it stands to the left of the way it runs: outside the core
            let mut points: Vec<[f64; 2]> = at.iter().map(|t| (u * *t + v * edge).to_array()).collect();
            if (u.perp().dot(v) > 0.0) != (side == 1) {
                points.reverse();
            }
            rows.push((points, CLEAR));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall of 200 on its axis, with where it is open.
    fn wall(a: [f64; 2], b: [f64; 2], open: &[[f64; 2]]) -> PlanWall {
        PlanWall { start: a.into(), end: b.into(), half: 0.1, open: open.to_vec() }
    }

    fn lengths((points, _): &GridRow) -> Vec<i64> {
        points.windows(2).map(|w| (DVec2::from(w[0]).distance(w[1].into()) * 1000.0).round() as i64).collect()
    }

    /// A stair and a lift with a passage between them, 8.2 x 4.2 m over all, and a door to the lift.
    fn core() -> Vec<PlanWall> {
        vec![
            wall([0.0, 0.0], [2.8, 0.0], &[]),
            wall([0.0, 4.0], [2.8, 4.0], &[]),
            wall([0.0, 0.0], [0.0, 4.0], &[]),
            wall([2.8, 0.0], [2.8, 4.0], &[]),
            wall([5.2, 0.0], [8.0, 0.0], &[[1.0, 1.9]]),
            wall([5.2, 4.0], [8.0, 4.0], &[]),
            wall([5.2, 0.0], [5.2, 4.0], &[]),
            wall([8.0, 0.0], [8.0, 4.0], &[]),
        ]
    }

    #[test]
    fn a_core_is_measured_along_its_sides_with_its_openings() {
        let rows = core_dimensions(&core(), [60.0, 30.0]);
        assert_eq!(
            rows.iter().map(lengths).collect::<Vec<_>>(),
            [vec![200, 3800, 200], vec![200, 800, 900, 900, 200, 2200, 200, 2600, 200], vec![200, 2600, 200, 2200, 200, 2600, 200]],
            "one short side for both, the side with the door (from the right) and the other long side"
        );
        // each outside the core, to the left of the way it runs
        for (points, _) in &rows {
            let (a, b) = (DVec2::from(points[0]), DVec2::from(points[1]));
            let beside = a.midpoint(b) + (b - a).perp().normalize() * 0.5;
            assert!(!(-0.1..=8.1).contains(&beside.x) || !(-0.1..=4.1).contains(&beside.y), "{beside:?}");
        }
    }

    #[test]
    fn a_core_lies_as_it_will_and_a_building_or_a_loose_wall_is_none() {
        let turned: Vec<PlanWall> = core().into_iter().map(|w| PlanWall { start: DVec2::from_angle(0.3).rotate(w.start), end: DVec2::from_angle(0.3).rotate(w.end), ..w }).collect();
        let of = |walls: &[PlanWall], size| core_dimensions(walls, size).iter().map(lengths).collect::<Vec<_>>();
        assert_eq!(of(&turned, [60.0, 30.0]), of(&core(), [60.0, 30.0]));
        assert!(of(&core(), [9.0, 6.0]).is_empty(), "the building itself");
        assert!(of(&core()[..3], [60.0, 30.0]).is_empty());
        // a piece of a front that bends away is no part of it
        let mut fronted = core();
        fronted.push(wall([8.0, 0.0], [12.0, 0.4], &[]));
        assert_eq!(of(&fronted, [60.0, 30.0]), of(&core(), [60.0, 30.0]));
    }
}
