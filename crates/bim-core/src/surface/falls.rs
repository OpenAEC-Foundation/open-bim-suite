//! A slab whose top falls to drains: a flat roof, the floor of a wet room or a garage. Its edges
//! stay level; every edge falls to the drain nearest to it in a plane of its own, and between two
//! drains a level ridge runs.

use super::{Grade, Polygons};
use crate::Refusal;
use glam::DVec2;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
use serde::{Deserialize, Serialize};

/// Where the top falls to, and how much.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Falls {
    /// The drains, from the first point of the outline.
    pub drains: Vec<DVec2>,
    /// The least fall of any of its planes (metres per metre).
    pub fall: f64,
    /// The underside falls along, so it is as thick everywhere; else the underside is level and
    /// the slab is thinnest at its drains.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub even: bool,
}

/// One plane: the edge it falls from, the drain it falls to, and its grade from the edge.
pub(super) struct Fall {
    pub corners: [DVec2; 3],
    pub grade: Grade,
}

impl Falls {
    /// The planes of a slab with the outline `ring` (its arcs in chords).
    pub(super) fn planes(&self, ring: &[DVec2]) -> Result<Vec<Fall>, Refusal> {
        let origin = *ring.first().ok_or(Refusal::TooFewPoints)?;
        if !(self.fall.is_finite() && self.fall > 0.0) {
            return Err(Refusal::NotPositive);
        }
        let drains: Vec<DVec2> = self.drains.iter().map(|d| origin + *d).collect();
        if drains.iter().enumerate().any(|(i, a)| !a.is_finite() || drains[..i].iter().any(|b| a.distance(*b) < 1e-3)) {
            return Err(Refusal::Degenerate);
        }
        let reach = 4.0 * ring.iter().chain(&drains).map(|p| p.distance(origin)).fold(1.0, f64::max);
        let mut planes = Vec::new();
        for (i, at) in drains.iter().enumerate() {
            for cell in cell(ring, &drains, i, reach) {
                planes.extend(falls_to(&cell, *at, self.fall, self.even)?);
            }
        }
        Ok(planes)
    }
}

/// The part of `ring` nearer to drain `i` than to any other.
fn cell(ring: &[DVec2], drains: &[DVec2], i: usize, reach: f64) -> Vec<Vec<DVec2>> {
    let mut left: Polygons = vec![vec![ring.iter().map(|p| p.to_array()).collect()]];
    for (_, other) in drains.iter().enumerate().filter(|(j, _)| *j != i) {
        let (middle, away) = ((drains[i] + *other) / 2.0, (drains[i] - *other).normalize());
        let side = away.perp() * reach;
        let near = vec![vec![[middle - side, middle + side, middle + side + away * reach, middle - side + away * reach].map(|p| p.to_array()).to_vec()]];
        left = left.overlay(&near, OverlayRule::Intersect, FillRule::EvenOdd);
    }
    left.into_iter().filter_map(|polygon| polygon.into_iter().next()).map(|ring| ring.into_iter().map(DVec2::from_array).collect()).collect()
}

/// The planes from the edges of `cell` to the drain at `at`. An edge the drain does not see (round
/// an inner corner) cannot fall to it.
fn falls_to(cell: &[DVec2], at: DVec2, fall: f64, even: bool) -> Result<Vec<Fall>, Refusal> {
    let n = cell.len();
    let turn = (0..n).map(|k| cell[k].perp_dot(cell[(k + 1) % n])).sum::<f64>().signum();
    // of each edge the way in from it, and how far in the drain lies
    let edges: Vec<(DVec2, DVec2, DVec2, f64)> = (0..n)
        .filter_map(|k| {
            let (a, b) = (cell[k], cell[(k + 1) % n]);
            let inward = (b - a).try_normalize()?.perp() * turn;
            Some((a, b, inward, (at - a).dot(inward)))
        })
        .collect();
    if edges.iter().any(|e| e.3 < -1e-4) {
        return Err(Refusal::HoleOutside);
    }
    let drop = fall * edges.iter().map(|e| e.3).fold(0.0, f64::max);
    Ok(edges
        .into_iter()
        // (the drain lies on this edge)
        .filter(|e| e.3 > 1e-4)
        .map(|(a, b, inward, far)| {
            let gradient = -inward * (drop / far);
            Fall { corners: [a, b, at], grade: Grade { gradient, extra: 0.0, taper: if even { DVec2::ZERO } else { gradient }, normal: false } }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use crate::element::PlanarForm;
    use crate::surface::{Falls, Surface};
    use crate::{PlanarDef, Refusal, Solid};
    use glam::DVec2;

    fn slab(outline: &[(f64, f64)]) -> PlanarDef {
        let outline = outline.iter().map(|p| DVec2::new(p.0, p.1)).collect();
        PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.3, openings: Vec::new(), build_up: None }
    }

    fn made(slab: &PlanarDef, drains: &[(f64, f64)], even: bool) -> Result<Vec<Solid>, Refusal> {
        let falls = Falls { drains: drains.iter().map(|p| DVec2::new(p.0, p.1)).collect(), fall: 0.02, even };
        Ok(Surface { falls: Some(falls), ..Default::default() }.parts(slab)?.into_iter().map(|p| p.1).collect())
    }

    fn lowest_top(solids: &[Solid]) -> f64 {
        let tops = solids.iter().flat_map(|s| s.positions.iter()).filter(|p| p.z > 2.75);
        tops.map(|p| p.z).fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn a_roof_falls_to_its_drain_and_is_level_along_its_edges_and_underneath() {
        let roof = slab(&[(1.0, 1.0), (11.0, 1.0), (11.0, 7.0), (1.0, 7.0)]);
        let solids = made(&roof, &[(5.0, 3.0)], false).unwrap();
        assert_eq!(solids.len(), 4, "a plane from each edge");
        // the farthest edge is 5 m away: 2 % of that, a pyramid out of the slab
        assert!((lowest_top(&solids) - 2.9).abs() < 1e-6, "{}", lowest_top(&solids));
        let volume: f64 = solids.iter().map(Solid::volume).sum();
        assert!((volume - (60.0 * 0.3 - 60.0 * 0.1 / 3.0)).abs() < 1e-6, "{volume}");
        assert!(solids.iter().flat_map(|s| &s.positions).all(|p| p.z > 2.7 - 1e-9));
        // as thick everywhere: the underside falls along
        let even: f64 = made(&roof, &[(5.0, 3.0)], true).unwrap().iter().map(Solid::volume).sum();
        assert!((even - 18.0).abs() < 1e-6, "{even}");
    }

    #[test]
    fn two_drains_have_a_level_ridge_between_them_and_one_may_lie_on_an_edge() {
        let roof = slab(&[(0.0, 0.0), (0.0, 6.0), (12.0, 6.0), (12.0, 0.0)]);
        let two = made(&roof, &[(3.0, 3.0), (9.0, 3.0)], true).unwrap();
        let volume: f64 = two.iter().map(Solid::volume).sum();
        assert!((volume - 72.0 * 0.3).abs() < 1e-5, "{volume}");
        assert!((lowest_top(&two) - 2.94).abs() < 1e-6);
        assert_eq!(made(&roof, &[(6.0, 0.0)], false).unwrap().len(), 3);
    }

    #[test]
    fn an_edge_round_a_corner_is_refused_until_it_has_a_drain_of_its_own() {
        let l = slab(&[(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (4.0, 4.0), (4.0, 10.0), (0.0, 10.0)]);
        assert!(made(&l, &[(8.0, 2.0)], false).is_err());
        assert!(made(&l, &[(2.0, 2.0)], false).is_ok(), "the corner sees both wings");
        // thinner at the drain than nothing
        let deep = slab(&[(0.0, 0.0), (60.0, 0.0), (60.0, 60.0), (0.0, 60.0)]);
        assert!(made(&deep, &[(30.0, 30.0)], false).is_err());
    }
}
