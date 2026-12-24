//! A line of runs drawn again beside itself: parallel pipes and conduits at one spacing, round
//! every corner.

use glam::{DVec2, DVec3};

/// Points nearer than this are one (metres).
const SAME: f64 = 1e-6;

/// How far the corner of a parallel line may lie from the corner it follows, in times the
/// distance between them: a sharper turn than this has no parallel there.
const FARTHEST: f64 = 4.0;

/// The points of the line through `points` drawn again `distance` to its left in plan (a
/// negative one to its right), each at its own height. Between two pieces the new corner lies
/// where the two new pieces meet; a piece straight up stays so. `None` when nothing of the line
/// runs level enough to have a left side, or it turns back on itself.
pub fn beside(points: &[DVec3], distance: f64) -> Option<Vec<DVec3>> {
    if points.len() < 2 {
        return None;
    }
    // the way to the left of each piece; none of one that goes straight up
    let left: Vec<Option<DVec2>> = points
        .windows(2)
        .map(|w| {
            let way = (w[1] - w[0]).truncate();
            (way.length() > SAME).then(|| way.normalize().perp())
        })
        .collect();
    left.iter().flatten().next()?;
    (0..points.len())
        .map(|k| {
            // the pieces that lie before and after it, past those straight up
            let before = left[..k.min(left.len())].iter().rev().flatten().next();
            let after = left[k.min(left.len())..].iter().flatten().next();
            let shift = match (before, after) {
                (Some(a), Some(b)) => {
                    let sum = *a + *b;
                    // (to both sides of the corner it is the distance away)
                    let shift = sum * (2.0 / sum.length_squared());
                    (sum.length() > SAME && shift.length() <= FARTHEST).then_some(shift)?
                }
                (Some(one), None) | (None, Some(one)) => *one,
                (None, None) => return None,
            };
            Some(points[k] + (shift * distance).extend(0.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_beside_another_keeps_its_distance_round_a_corner_and_up_a_riser() {
        let p = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
        let line = [p(0.0, 0.0, 2.0), p(5.0, 0.0, 2.0), p(5.0, 4.0, 2.0)];
        // to the left, on the inside of the corner; to the right on its outside
        let near = |a: &[DVec3], b: &[DVec3]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) < 1e-9);
        assert!(near(&beside(&line, 0.2).unwrap(), &[p(0.0, 0.2, 2.0), p(4.8, 0.2, 2.0), p(4.8, 4.0, 2.0)]));
        assert!(near(&beside(&line, -0.2).unwrap(), &[p(0.0, -0.2, 2.0), p(5.2, -0.2, 2.0), p(5.2, 4.0, 2.0)]));
        // a riser in the corner stays upright
        let up = [p(0.0, 0.0, 2.0), p(5.0, 0.0, 2.0), p(5.0, 0.0, 3.0), p(5.0, 4.0, 3.0)];
        let beside_up = beside(&up, 0.2).unwrap();
        assert!(near(&beside_up[1..3], &[p(4.8, 0.2, 2.0), p(4.8, 0.2, 3.0)]));
        // what has no left side, or turns back, has none beside it
        assert_eq!(beside(&[p(0.0, 0.0, 0.0), p(0.0, 0.0, 3.0)], 0.2), None);
        assert_eq!(beside(&[p(0.0, 0.0, 0.0), p(3.0, 0.0, 0.0), p(0.0, 0.0, 0.0)], 0.2), None);
    }
}
