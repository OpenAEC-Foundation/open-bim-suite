//! The outline of a body as it is seen on a drawing: its triangles laid flat and made one shape.

use glam::DVec2;
use i_overlay::{core::fill_rule::FillRule, float::simplify::SimplifyShape};

/// With more triangles than this the outline is only the hull about them.
const MANY: usize = 20_000;

/// The loops about `triangles` as one shape, its holes included (to be filled even-odd).
pub fn silhouette(triangles: &[[DVec2; 3]]) -> Vec<Vec<DVec2>> {
    if triangles.len() > MANY {
        let points: Vec<DVec2> = triangles.iter().flatten().copied().collect();
        return vec![crate::element::hull(&points)];
    }
    // turned the same way round, so that one face never takes away what another covers
    let flat: Vec<Vec<[f64; 2]>> = triangles
        .iter()
        .filter_map(|&[a, b, c]| {
            let area = (b - a).perp_dot(c - a);
            let turned = if area > 0.0 { [a, b, c] } else { [a, c, b] };
            (area.abs() > 1e-10).then(|| turned.iter().map(|p| p.to_array()).collect())
        })
        .collect();
    flat.simplify_shape(FillRule::NonZero).into_iter().flatten().map(|ring| ring.into_iter().map(DVec2::from_array).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(lo: [f64; 2], hi: [f64; 2]) -> [[DVec2; 3]; 2] {
        let [a, b, c, d] = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]].map(DVec2::from_array);
        // the second the other way round, as the faces of a body are
        [[a, b, c], [a, d, c]]
    }

    fn area(rings: &[Vec<DVec2>]) -> f64 {
        rings.iter().map(|r| (0..r.len()).map(|i| r[i].perp_dot(r[(i + 1) % r.len()])).sum::<f64>() / 2.0).sum::<f64>().abs()
    }

    #[test]
    fn overlapping_faces_make_one_outline_and_a_hole_stays_open() {
        // the flange of a beam over its web, and the web seen on edge
        let mut beam = rectangle([0.0, 0.0], [5.0, 0.2]).to_vec();
        beam.extend(rectangle([0.0, 0.09], [5.0, 0.11]));
        beam.extend(rectangle([0.0, 0.1], [5.0, 0.1]));
        let outline = silhouette(&beam);
        assert_eq!(outline.len(), 1, "{outline:?}");
        assert!((area(&outline) - 1.0).abs() < 1e-6);
        // four strips about an opening
        let frame: Vec<_> = [([0.0, 0.0], [4.0, 1.0]), ([0.0, 3.0], [4.0, 4.0]), ([0.0, 1.0], [1.0, 3.0]), ([3.0, 1.0], [4.0, 3.0])].into_iter().flat_map(|(a, b)| rectangle(a, b)).collect();
        let outline = silhouette(&frame);
        assert_eq!(outline.len(), 2, "{outline:?}");
        assert!((area(&outline) - 12.0).abs() < 1e-6);
        assert!(silhouette(&[]).is_empty());
    }
}
