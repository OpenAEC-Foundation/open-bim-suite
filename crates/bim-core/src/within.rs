//! What of a drawing lies within an outline that is no box, as a view with a crop of its own shape
//! shows it. An outline is closed and may be hollow; it does not repeat its first point.

use i_overlay::core::{fill_rule::FillRule, overlay_rule::OverlayRule};
use i_overlay::float::single::SingleFloatOverlay;

/// Whether a point lies within the outline.
pub fn holds(outline: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    for (k, a) in outline.iter().enumerate() {
        let b = outline[(k + 1) % outline.len()];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
            inside = !inside;
        }
    }
    inside
}

/// The parts of the line from `a` to `b` within the outline, in its direction.
pub fn line(outline: &[[f64; 2]], a: [f64; 2], b: [f64; 2]) -> Vec<[[f64; 2]; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let mut stops = vec![0.0, 1.0];
    for (k, p) in outline.iter().enumerate() {
        let q = outline[(k + 1) % outline.len()];
        let e = [q[0] - p[0], q[1] - p[1]];
        let (across, off) = (d[0] * e[1] - d[1] * e[0], [p[0] - a[0], p[1] - a[1]]);
        if across == 0.0 { continue; }
        let (t, s) = ((off[0] * e[1] - off[1] * e[0]) / across, (off[0] * d[1] - off[1] * d[0]) / across);
        if t > 0.0 && t < 1.0 && (-1e-9..=1.0 + 1e-9).contains(&s) { stops.push(t); }
    }
    stops.sort_by(f64::total_cmp);
    let at = |t: f64| [a[0] + t * d[0], a[1] + t * d[1]];
    let mut parts: Vec<[f64; 2]> = Vec::new();
    for pair in stops.windows(2).filter(|pair| pair[1] - pair[0] > 1e-12) {
        if !holds(outline, at((pair[0] + pair[1]) / 2.0)) { continue; }
        match parts.last_mut() {
            Some(last) if pair[0] - last[1] <= 1e-12 => last[1] = pair[1],
            _ => parts.push([pair[0], pair[1]]),
        }
    }
    parts.into_iter().map(|part| part.map(at)).collect()
}

/// The part within the outline of a region between `loops` (one within another a hole), as loops
/// again.
pub fn region(outline: &[[f64; 2]], loops: &[Vec<[f64; 2]>]) -> Vec<Vec<[f64; 2]>> {
    if outline.len() < 3 || loops.is_empty() { return Vec::new(); }
    let (region, frame) = (vec![loops.to_vec()], vec![vec![outline.to_vec()]]);
    region.overlay(&frame, OverlayRule::Intersect, FillRule::EvenOdd).into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An L: a square of 4 without its upper right quarter.
    const L: [[f64; 2]; 6] = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [2.0, 4.0], [0.0, 4.0]];

    fn area(loops: &[Vec<[f64; 2]>]) -> f64 {
        loops.iter().map(|l| (0..l.len()).map(|k| { let (a, b) = (l[k], l[(k + 1) % l.len()]); a[0] * b[1] - a[1] * b[0] }).sum::<f64>() / 2.0).sum::<f64>().abs()
    }

    #[test]
    fn a_line_shows_where_it_runs_within_a_hollow_outline() {
        assert!(holds(&L, [1.0, 3.0]) && holds(&L, [3.0, 1.0]) && !holds(&L, [3.0, 3.0]));
        let near = |parts: Vec<[[f64; 2]; 2]>, wanted: &[[[f64; 2]; 2]]| {
            assert_eq!(parts.len(), wanted.len(), "{parts:?}");
            for (p, w) in parts.iter().flatten().flatten().zip(wanted.iter().flatten().flatten()) { assert!((p - w).abs() < 1e-9, "{parts:?}"); }
        };
        near(line(&L, [-1.0, 1.0], [5.0, 1.0]), &[[[0.0, 1.0], [4.0, 1.0]]]);
        // out of one arm and into the other
        near(line(&L, [1.0, 3.5], [3.5, 1.0]), &[[[1.0, 3.5], [2.0, 2.5]], [[2.5, 2.0], [3.5, 1.0]]]);
        near(line(&L, [1.0, 1.0], [1.5, 1.0]), &[[[1.0, 1.0], [1.5, 1.0]]]);
        near(line(&L, [3.0, 3.0], [5.0, 5.0]), &[]);
    }

    #[test]
    fn a_region_keeps_its_hole_and_loses_what_is_outside() {
        let square = |a: f64, b: f64| vec![[a, a], [b, a], [b, b], [a, b]];
        assert!((area(&region(&L, &[square(-1.0, 5.0)])) - 12.0).abs() < 1e-6);
        // 1 to 3 within the L is 3 of 4, less a hole of a quarter
        assert!((area(&region(&L, &[square(1.0, 3.0), square(1.2, 1.7)])) - 2.75).abs() < 1e-6);
        assert!(region(&L, &[square(2.5, 3.5)]).is_empty());
    }
}
