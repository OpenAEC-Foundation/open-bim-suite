//! The pit a floor or a foundation needs: how deep and how large it is, and how much ground comes
//! out of it and goes back beside the building.

use glam::DVec2;

/// How a pit is dug (metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dig {
    /// The height of the ground.
    pub ground: f64,
    /// Room to work beside the floor, at the bottom of the pit.
    pub room: f64,
    /// How far a side goes out per metre it goes up.
    pub batter: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pit {
    pub depth: f64,
    /// Its area at the bottom and at the ground (square metres).
    pub bottom: f64,
    pub top: f64,
    /// What is dug (cubic metres, as it lies in the ground).
    pub dug: f64,
    /// What goes back beside what stands on the floor.
    pub back: f64,
}

impl Pit {
    /// The pit for a floor with the outline `ring` and its underside at `under`; none when that
    /// is not below the ground, or the ring has no area.
    pub fn of(ring: &[DVec2], under: f64, dig: Dig) -> Option<Self> {
        let depth = dig.ground - under;
        if !(depth > 1e-6 && dig.room >= 0.0 && dig.batter >= 0.0) {
            return None;
        }
        let n = ring.len();
        let area = (0..n).map(|i| ring[i].perp_dot(ring[(i + 1) % n])).sum::<f64>() / 2.0;
        if n < 3 || area.abs() < 1e-9 {
            return None;
        }
        // an outline moved out by `d` has the area A + P d + K d²; K is what its corners add
        let round = (0..n).map(|i| ring[i].distance(ring[(i + 1) % n])).sum::<f64>();
        let corners: f64 = (0..n)
            .filter_map(|i| {
                let into = (ring[i] - ring[(i + n - 1) % n]).try_normalize()?;
                let out = (ring[(i + 1) % n] - ring[i]).try_normalize()?;
                let turn = into.perp_dot(out).atan2(into.dot(out)) * area.signum();
                Some((turn / 2.0).tan())
            })
            .sum();
        let (area, w, b, h) = (area.abs(), dig.room, dig.batter, depth);
        let at = |d: f64| area + round * d + corners * d * d;
        let dug = area * h + round * (w * h + b * h * h / 2.0) + corners * (w * w * h + w * b * h * h + b * b * h * h * h / 3.0);
        Some(Self { depth, bottom: at(w), top: at(w + b * h), dug, back: dug - area * h })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(f64, f64)]) -> Vec<DVec2> {
        points.iter().map(|p| DVec2::new(p.0, p.1)).collect()
    }

    #[test]
    fn a_square_pit_with_sloping_sides_is_a_cut_off_pyramid() {
        let mut floor = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)]);
        let dig = Dig { ground: 0.0, room: 0.5, batter: 1.0 };
        let pit = Pit::of(&floor, -2.0, dig).unwrap();
        let (bottom, top): (f64, f64) = (11.0 * 7.0, 15.0 * 11.0);
        // Simpson's rule is exact for it
        let dug = 2.0 / 6.0 * (bottom + 4.0 * 13.0 * 9.0 + top);
        assert!((pit.bottom - bottom).abs() < 1e-9 && (pit.top - top).abs() < 1e-9 && (pit.dug - dug).abs() < 1e-9, "{pit:?}");
        assert!((pit.back - (dug - 120.0)).abs() < 1e-9);
        floor.reverse();
        assert!((Pit::of(&floor, -2.0, dig).unwrap().dug - dug).abs() < 1e-9, "whichever way its outline runs");
    }

    #[test]
    fn an_inner_corner_takes_what_an_outer_one_adds() {
        // an L of two arms, 1 m of room round it, sides upright
        let floor = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (4.0, 4.0), (4.0, 10.0), (0.0, 10.0)]);
        let pit = Pit::of(&floor, -1.0, Dig { ground: 0.0, room: 1.0, batter: 0.0 }).unwrap();
        assert!((pit.dug - (12.0 * 6.0 + 6.0 * 6.0)).abs() < 1e-9, "{pit:?}");
    }

    #[test]
    fn a_floor_on_the_ground_needs_none() {
        let floor = ring(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]);
        assert!(Pit::of(&floor, 0.0, Dig { ground: 0.0, room: 0.5, batter: 1.0 }).is_none());
    }
}
