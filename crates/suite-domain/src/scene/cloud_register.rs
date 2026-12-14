//! Laying one cloud over another: a rigid move (a turn and a shift) that takes the points of one
//! cloud onto the other, picking the points to pair up, and taking a sample of a cloud for the
//! fine fit.
//!
//! The pairs are picked in the scene, in the coordinates the 3D view draws the points in. The fit
//! itself is the library's; here are the move it gives and the steps around it.

use super::model::Layer;
use crate::views3d::Colored;
use std::ops::Range;

/// A turn and a shift: a point `p` goes to `rotation · p + translation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rigid {
    pub rotation: [[f64; 3]; 3],
    pub translation: [f64; 3],
}

impl Rigid {
    pub const IDENTITY: Rigid = Rigid { rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], translation: [0.0; 3] };

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|row| self.translation[row] + (0..3).map(|col| self.rotation[row][col] * p[col]).sum::<f64>())
    }

    /// The same for a point drawn in single precision.
    pub fn apply_f32(&self, p: [f32; 3]) -> [f32; 3] {
        self.apply(p.map(f64::from)).map(|v| v as f32)
    }
}

/// The point of the layers in `range` whose place on screen (`screen`: `None` for a point that is
/// not to be picked: hidden, cut away or behind the eye) lies nearest to `at`, within `radius`
/// pixels. Of two at the same distance the first wins.
pub fn nearest_on_screen<'a>(
    layers: impl IntoIterator<Item = &'a Layer>,
    range: Range<usize>,
    mut screen: impl FnMut(usize, [f32; 3]) -> Option<[f32; 2]>,
    at: [f32; 2],
    radius: f32,
) -> Option<[f32; 3]> {
    let mut best: Option<(f32, [f32; 3])> = None;
    for (l, layer) in layers.into_iter().enumerate().take(range.end).skip(range.start) {
        if !layer.points {
            continue;
        }
        for p in layer.positions.chunks_exact(3) {
            let p = [p[0], p[1], p[2]];
            let Some(s) = screen(l, p) else { continue };
            let d = ((s[0] - at[0]).powi(2) + (s[1] - at[1]).powi(2)).sqrt();
            if d <= radius && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// At most `most` points of the layers in `range`, taken at an even step: what the fine fit is
/// given of a cloud that holds millions.
pub fn sample<'a>(layers: impl IntoIterator<Item = &'a Layer>, range: Range<usize>, most: usize) -> Vec<[f64; 3]> {
    let layers: Vec<_> = layers.into_iter().take(range.end).skip(range.start).filter(|l| l.points).collect();
    let total: usize = layers.iter().map(|l| l.vertex_count()).sum();
    let step = total.div_ceil(most.max(1)).max(1);
    layers
        .into_iter()
        .flat_map(|l| l.positions.chunks_exact(3))
        .step_by(step)
        .map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
        .collect()
}

/// The colour of the marks on the cloud that moves, and of those on the one that stays.
pub const MOVING_MARK: [u8; 4] = [217, 119, 6, 255];
pub const FIXED_MARK: [u8; 4] = [0, 150, 160, 255];

/// The marks of the pairs picked: a cross of three arms of `size` at each point, and the number of
/// the pair beside it. `pending` is the point of a pair that has no partner yet.
pub fn marks(pairs: &[([f32; 3], [f32; 3])], pending: Option<[f32; 3]>, size: f32) -> (Vec<Colored>, Vec<(String, [f32; 3])>) {
    let mut lines = Vec::new();
    let mut names = Vec::new();
    let mut cross = |at: [f32; 3], color: [u8; 4]| {
        for k in 0..3 {
            let (mut a, mut b) = (at, at);
            a[k] -= size;
            b[k] += size;
            lines.push(([a, b], color));
        }
    };
    for (i, (moving, fixed)) in pairs.iter().enumerate() {
        cross(*moving, MOVING_MARK);
        cross(*fixed, FIXED_MARK);
        for at in [moving, fixed] {
            names.push(((i + 1).to_string(), [at[0], at[1], at[2] + size * 1.5]));
        }
    }
    if let Some(at) = pending {
        cross(at, MOVING_MARK);
        names.push(((pairs.len() + 1).to_string(), [at[0], at[1], at[2] + size * 1.5]));
    }
    (lines, names)
}

/// The size of a mark in a cloud of which the biggest side is `extent` metres: a hundredth of it,
/// not less than 0.05 m and not more than 2 m.
pub fn mark_size(extent: f32) -> f32 {
    (extent * 0.01).clamp(0.05, 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(points: &[[f32; 3]]) -> Layer {
        Layer { name: "Scan".into(), points: true, positions: points.iter().flatten().copied().collect(), ..Layer::default() }
    }

    fn flat(_: usize, p: [f32; 3]) -> Option<[f32; 2]> {
        Some([p[0], p[1]])
    }

    #[test]
    fn the_nearest_point_on_screen_is_picked_within_the_radius() {
        let layers = [layer(&[[0.0, 0.0, 5.0], [10.0, 0.0, 1.0], [10.5, 0.0, 2.0]])];
        assert_eq!(nearest_on_screen(&layers, 0..1, flat, [10.4, 0.2], 3.0), Some([10.5, 0.0, 2.0]));
        assert_eq!(nearest_on_screen(&layers, 0..1, flat, [10.0, 0.1], 3.0), Some([10.0, 0.0, 1.0]));
        // too far from every point
        assert_eq!(nearest_on_screen(&layers, 0..1, flat, [5.0, 5.0], 3.0), None);
    }

    #[test]
    fn only_the_layers_asked_for_and_the_points_shown_are_picked() {
        let layers = [layer(&[[1.0, 1.0, 0.0]]), layer(&[[1.2, 1.0, 0.0], [3.0, 3.0, 0.0]])];
        assert_eq!(nearest_on_screen(&layers, 1..2, flat, [1.0, 1.0], 2.0), Some([1.2, 1.0, 0.0]));
        // a point the screen leaves out is passed over
        let cut = |_: usize, p: [f32; 3]| (p[0] > 1.1).then_some([p[0], p[1]]);
        assert_eq!(nearest_on_screen(&layers, 0..2, cut, [1.0, 1.0], 0.5), Some([1.2, 1.0, 0.0]));
        assert_eq!(nearest_on_screen(&layers, 0..1, |_, _| None, [1.0, 1.0], 5.0), None);
    }

    #[test]
    fn a_sample_keeps_to_its_size_and_to_the_layers_asked_for() {
        let many: Vec<[f32; 3]> = (0..1000).map(|i| [i as f32, 0.0, 0.0]).collect();
        let layers = [layer(&many), layer(&[[-1.0, 0.0, 0.0]])];
        let s = sample(&layers, 0..1, 100);
        assert!(s.len() <= 100 && s.len() >= 90, "{}", s.len());
        assert!(s.iter().all(|p| p[0] >= 0.0));
        assert_eq!(sample(&layers, 0..2, 5000).len(), 1001);
        assert!(sample(&layers, 2..3, 10).is_empty());
    }

    #[test]
    fn the_pairs_are_marked_with_crosses_and_numbers() {
        let pairs = [([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), ([2.0, 0.0, 0.0], [3.0, 1.0, 1.0])];
        let (lines, names) = marks(&pairs, Some([5.0, 5.0, 5.0]), 0.1);
        // three arms for each of the four points of the pairs and for the pending one
        assert_eq!(lines.len(), 3 * 5);
        assert_eq!(names.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["1", "1", "2", "2", "3"]);
        assert_eq!(lines[0].1, MOVING_MARK);
        assert_eq!(lines[3].1, FIXED_MARK);
        assert!((mark_size(10.0) - 0.1).abs() < 1e-6);
        assert_eq!(mark_size(0.1), 0.05);
        assert_eq!(mark_size(1e6), 2.0);
    }

    #[test]
    fn a_rigid_move_turns_then_shifts() {
        let quarter = Rigid { rotation: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], translation: [10.0, 0.0, 1.0] };
        assert_eq!(quarter.apply([1.0, 0.0, 0.0]), [10.0, 1.0, 1.0]);
        assert_eq!(Rigid::IDENTITY.apply_f32([1.5, 2.5, 3.5]), [1.5, 2.5, 3.5]);
    }
}
