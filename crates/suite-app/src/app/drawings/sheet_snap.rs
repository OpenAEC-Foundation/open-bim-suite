//! Lining views up on a sheet: a view that is dragged near where it lines up with another view
//! of the sheet takes that place, as views of one thing are laid out on a drawing.
//!
//! - **By what they show**, when both are at one scale: a floor plan under or over another, or
//!   over a section that is cut along the plan's x, so a point of the model stands straight
//!   above itself; and two sections or elevations beside each other on one height, so a level
//!   runs through both.
//! - **By their middles** otherwise: the middle of the one straight above, under or beside the
//!   middle of the other.
//!
//! It takes the nearest such place within [`REACH`] on the paper, each way on its own.

use crate::app::App;

/// How near a view must be to where it lines up to take that place (metres on paper).
pub const REACH: f64 = 0.004;

/// What a placed view shows, for lining it up: the point of its own drawing its place stands
/// for, its scale, and for a section the point in plan it starts at when it runs along x.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    pub at: [f64; 2],
    pub origin: [f64; 2],
    pub scale: f64,
    /// A plan (true) or a section or elevation (false).
    pub plan: bool,
    /// A section along the model's x, from left to right: the x it starts at.
    pub from_x: Option<f64>,
}

/// Where the view `moved`, dragged to `at`, comes to stand among `others`.
pub fn lined_up(moved: &Shown, at: [f64; 2], others: &[Shown]) -> [f64; 2] {
    let mut best: [Option<f64>; 2] = [None, None];
    let mut offer = |axis: usize, value: f64| {
        let off = (value - at[axis]).abs();
        if off <= REACH && best[axis].is_none_or(|b| off < (b - at[axis]).abs()) {
            best[axis] = Some(value);
        }
    };
    for other in others {
        let same = (moved.scale - other.scale).abs() < 1e-9;
        let s = moved.scale;
        // where the model's x 0 stands across the paper in each, from where the view is placed
        let across = |v: &Shown| v.from_x.map(|x| -x - v.origin[0]).or(v.plan.then_some(-v.origin[0]));
        match (same, across(moved), across(other)) {
            (true, Some(mine), Some(theirs)) => offer(0, other.at[0] + (theirs - mine) / s),
            _ => offer(0, other.at[0]),
        }
        match (same, moved.plan, other.plan) {
            // two plans: a point of the model on one line across the paper
            (true, true, true) => offer(1, other.at[1] + (moved.origin[1] - other.origin[1]) / s),
            // two sections: a height on one line across the paper
            (true, false, false) => offer(1, other.at[1] + (moved.origin[1] - other.origin[1]) / s),
            _ => offer(1, other.at[1]),
        }
    }
    [best[0].unwrap_or(at[0]), best[1].unwrap_or(at[1])]
}

impl App {
    /// What the placed view `index` of `sheet` shows, for lining it up.
    fn shown_on_sheet(&mut self, sheet: &str, index: usize) -> Option<Shown> {
        let placed = self.document.sheet(sheet)?.views.get(index)?.clone();
        self.cut_view(&placed.plan);
        let extent = self.cuts.get(&placed.plan).and_then(|c| c.extent).map(|(lo, hi)| [(f64::from(lo[0]) + f64::from(hi[0])) / 2.0, (f64::from(lo[1]) + f64::from(hi[1])) / 2.0]);
        let origin = self.document.view_origin(&placed.plan).or(extent).unwrap_or_default();
        let section = self.document.section(&placed.plan);
        // (an isometric view and a schedule stand anywhere)
        if section.is_some_and(|s| s.is_isometric()) || self.document.view_presentation(&placed.plan)["schedule"].is_object() {
            return None;
        }
        // (along x from left to right: what it shows runs as the plan does)
        let from_x = section.filter(|s| (s.to[1] - s.from[1]).abs() < 1e-6 && s.to[0] > s.from[0]).map(|s| s.from[0]);
        // (a level section has no heights: up the paper it lines up as a plan does)
        Some(Shown { at: placed.at, origin, scale: placed.scale, plan: section.is_none_or(|s| s.level().is_some()), from_x })
    }

    /// Where the view `index` of `sheet`, dragged to `at`, comes to stand: lined up with another
    /// view of the sheet when it is near that.
    pub fn line_up_on_sheet(&mut self, sheet: &str, index: usize, at: [f64; 2]) -> [f64; 2] {
        let count = self.document.sheet(sheet).map_or(0, |s| s.views.len());
        let Some(moved) = self.shown_on_sheet(sheet, index) else { return at };
        let others: Vec<Shown> = (0..count).filter(|k| *k != index).filter_map(|k| self.shown_on_sheet(sheet, k)).collect();
        lined_up(&moved, at, &others)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_dragged_near_where_it_lines_up_takes_that_place() {
        // a plan of a hull from x 0 to 8, placed with its middle (4, 2.5) at 0.2 across the paper
        let plan = Shown { at: [0.2, 0.3], origin: [4.0, 2.5], scale: 50.0, plan: true, from_x: None };
        // its long section starts at x 0 and is 8 long: its middle (4 along, -1.3 high)
        let long = Shown { at: [0.0, 0.0], origin: [4.0, -1.3], scale: 50.0, plan: false, from_x: Some(0.0) };
        // dragged under the plan, 3 mm off: it comes straight under it, and stays as high as dragged
        assert_eq!(lined_up(&long, [0.203, 0.1], &[plan]), [0.2, 0.1]);
        // a section that starts 1 m further stands 20 mm further on the paper at 1:50
        let later = Shown { from_x: Some(1.0), ..long };
        let at = lined_up(&later, [0.221, 0.1], &[plan]);
        assert!((at[0] - 0.22).abs() < 1e-12 && at[1] == 0.1, "{at:?}");
        // too far off it stays where it was dragged
        assert_eq!(lined_up(&long, [0.21, 0.1], &[plan]), [0.21, 0.1]);
        // a cross section beside the long one: the same height on one line (its middle 0.2 m lower
        // in the model stands 4 mm lower on the paper)
        let cross = Shown { at: [0.0, 0.0], origin: [2.5, -1.5], scale: 50.0, plan: false, from_x: None };
        let placed = Shown { at: [0.2, 0.1], ..long };
        let at = lined_up(&cross, [0.4, 0.097], &[placed]);
        assert!((at[1] - 0.096).abs() < 1e-12 && at[0] == 0.4, "{at:?}");
        // at another scale only the middles line up
        let small = Shown { scale: 100.0, ..cross };
        assert_eq!(lined_up(&small, [0.4, 0.101], &[placed]), [0.4, 0.1]);
    }
}
