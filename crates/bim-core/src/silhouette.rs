//! The outline of a body as it is seen on a drawing: its triangles laid flat and made one shape.

use glam::DVec2;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::{simplify::SimplifyShape, single::SingleFloatOverlay},
};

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

/// What two faces share, both filled even-odd: its shapes, each its outline and its holes.
pub fn shared(a: &[Vec<[f64; 2]>], b: &[Vec<[f64; 2]>]) -> Vec<Vec<Vec<[f64; 2]>>> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    vec![a.to_vec()].overlay(&vec![b.to_vec()], OverlayRule::Intersect, FillRule::EvenOdd)
}

/// How much of the face within `outline` the faces within `over` cover together, where they lie
/// over each other counted once.
pub fn covered(outline: &[DVec2], over: &[Vec<DVec2>]) -> f64 {
    // (all the same way round, so that one never takes away what another covers)
    let turned = |ring: &[DVec2]| -> Vec<[f64; 2]> {
        let mut ring: Vec<[f64; 2]> = ring.iter().map(|p| p.to_array()).collect();
        if signed(&ring) < 0.0 {
            ring.reverse();
        }
        ring
    };
    if over.is_empty() {
        return 0.0;
    }
    let all: Vec<Vec<[f64; 2]>> = over.iter().map(|ring| turned(ring)).collect();
    let shapes: Vec<Vec<Vec<[f64; 2]>>> = vec![turned(outline)].overlay(&all, OverlayRule::Intersect, FillRule::NonZero);
    shapes.iter().flatten().map(|ring| signed(ring)).sum::<f64>().abs()
}

/// The area within `ring`, below zero where it runs clockwise.
fn signed(ring: &[[f64; 2]]) -> f64 {
    let at = |i: usize| DVec2::from_array(ring[i % ring.len()]);
    (0..ring.len()).map(|i| at(i).perp_dot(at(i + 1))).sum::<f64>() / 2.0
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
    fn two_faces_share_what_lies_in_both_and_a_hole_stays_open() {
        let square = |lo: f64, hi: f64| vec![[lo, lo], [hi, lo], [hi, hi], [lo, hi]];
        let size = |shapes: &[Vec<Vec<[f64; 2]>>]| shapes.iter().map(|rings| area(&rings.iter().map(|r| r.iter().copied().map(DVec2::from_array).collect()).collect::<Vec<_>>())).sum::<f64>();
        // a square with a hole, and one over its corner and part of the hole
        let ring = [square(0.0, 4.0), square(1.0, 3.0)];
        let both = shared(&ring, &[square(2.0, 6.0)]);
        assert!((size(&both) - 3.0).abs() < 1e-6, "{both:?}");
        assert!(shared(&ring, &[square(1.5, 2.5)]).is_empty() && shared(&ring, &[]).is_empty());
    }

    #[test]
    fn a_face_is_covered_by_others_once_where_they_overlap() {
        let square = |lo: f64, hi: f64| [[lo, 0.0], [hi, 0.0], [hi, 2.0], [lo, 2.0]].map(DVec2::from_array).to_vec();
        let floor = square(0.0, 5.0);
        assert_eq!(covered(&floor, &[]), 0.0);
        // from 1 to 3 and from 2 to 4, the second the other way round, and one past its end
        let mut second = square(2.0, 4.0);
        second.reverse();
        assert!((covered(&floor, &[square(1.0, 3.0), second.clone()]) - 6.0).abs() < 1e-6);
        assert!((covered(&floor, &[square(1.0, 3.0), second, square(4.5, 9.0)]) - 7.0).abs() < 1e-6);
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
