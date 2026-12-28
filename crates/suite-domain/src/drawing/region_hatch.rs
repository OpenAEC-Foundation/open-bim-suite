//! The lines a filled region drawn on a view is hatched with: sized on paper, so they lie as far
//! apart at every scale, and measured from the origin of the view, so two regions beside each
//! other are hatched on.

use crate::document::Hatch;

/// How far apart the lines lie (metres on paper).
const APART: f64 = 0.002;

/// The most lines one direction of a hatch has: a larger region has them wider apart.
const MOST: f64 = 4000.0;

/// The lines of `hatch` within the closed `outline`, on a view at 1 : `scale`.
pub fn lines(outline: &[[f64; 2]], hatch: Hatch, scale: f64) -> Vec<[[f64; 2]; 2]> {
    let mut made = Vec::new();
    if outline.len() < 3 {
        return made;
    }
    for &degrees in hatch.directions() {
        let (sin, cos) = degrees.to_radians().sin_cos();
        // along the lines, and across them
        let turned: Vec<[f64; 2]> = outline.iter().map(|p| [p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin]).collect();
        let (lo, hi) = turned.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
        let usual = APART * hatch.spacing() * scale;
        if !(usual > 0.0 && (hi - lo).is_finite()) {
            return made;
        }
        let apart = usual * ((hi - lo) / usual / MOST).ceil().max(1.0);
        let mut at = Vec::new();
        for k in (lo / apart).ceil() as i64..=(hi / apart).floor() as i64 {
            let row = k as f64 * apart;
            at.clear();
            for (i, a) in turned.iter().enumerate() {
                let b = turned[(i + 1) % turned.len()];
                if (a[1] <= row) != (b[1] <= row) {
                    at.push(a[0] + (row - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
            at.sort_by(f64::total_cmp);
            made.extend(at.chunks_exact(2).filter(|s| s[1] - s[0] > 1e-9).map(|s| [s[0], s[1]].map(|x| [x * cos - row * sin, x * sin + row * cos])));
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hatch_stays_within_its_outline_and_keeps_its_distance_on_paper() {
        // an L of 2 by 2 with a corner of 1 by 1 out of it, at 1 : 50: a line every 100 mm
        let outline = [[0.05, 0.05], [2.05, 0.05], [2.05, 1.05], [1.05, 1.05], [1.05, 2.05], [0.05, 2.05]];
        let length = |lines: &[[[f64; 2]; 2]]| lines.iter().map(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1])).sum::<f64>();
        let flat = lines(&outline, Hatch::Horizontal, 50.0);
        assert_eq!(flat.len(), 20);
        assert!((length(&flat) - 30.0).abs() < 1e-9);
        assert!(flat.iter().flatten().all(|p| p[0] < 1.05 + 1e-9 || p[1] < 1.05 + 1e-9));
        // as much ink in any direction, and twice of it crossed
        let slanting = length(&lines(&outline, Hatch::Diagonal, 50.0));
        assert!((slanting - 30.0).abs() < 1.0, "{slanting}");
        assert!((length(&lines(&outline, Hatch::Crossed, 50.0)) - 2.0 * slanting).abs() < 1.0);
        // at 1 : 100 half of them
        assert_eq!(lines(&outline, Hatch::Horizontal, 100.0).len(), 10);
        assert!(lines(&outline[..2], Hatch::Diagonal, 50.0).is_empty());
    }
}
