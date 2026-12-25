//! Laying views out on sheets. A sheet's views get one scale, the largest drawing of the scales
//! a view can have at which they all fit, and stand in rows from the top, each row and the rows
//! together centred in the part of the paper views go on; a view stands on the bottom of its
//! row, so the names under them line up. Views that are on no sheet yet fill new sheets: the
//! scale at which each of them fits on a sheet of its own, then as many in their order as fit
//! on a sheet before the next one starts.
//!
//! Sizes are paper metres; a view's drawing is given in model metres around the point its place
//! on the paper stands for (the middle of its whole cut). What stands around it at a size of its
//! own on paper (grid bubbles, the names of levels, dimension lines, the marks of sections) takes
//! room too, and the view's name goes under it.

/// Space between two views side by side or above each other (paper metres).
pub const GAP: f64 = 0.012;
/// Space around a view's drawing for its frame and dimension lines (paper metres).
pub const PAD: f64 = 0.010;
/// Space under a view for its name and scale (paper metres).
pub const LABEL: f64 = 0.010;
/// How far under a view's frame its name stands (paper metres), and how high its letters are.
pub const TITLE_UNDER: f64 = 0.009;
const NAME: f64 = 0.004;
/// The band at the bottom of the frame kept for the sheet's number and name, which stand at
/// its lower right (paper metres).
pub const TITLE: f64 = 0.014;

/// A view's drawing: its box in model metres around the point its place stands for.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub lo: [f64; 2],
    pub hi: [f64; 2],
    /// The underside of its frame, under which its name stands (model metres).
    pub foot: f64,
    /// What stands around it at a size of its own on paper.
    pub reaches: Vec<Reach>,
    /// Set on a table, which is as large on paper at every scale: the scale its box is given at.
    pub sized_at: Option<f64>,
}

/// Something on a view whose size is that on paper at every scale: a point of the view (model
/// metres, as an [`Item`]'s box) and how far it reaches from there to the left, down, to the right
/// and up (paper metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    pub at: [f64; 2],
    pub paper: [f64; 4],
}

impl Item {
    pub fn new(lo: [f64; 2], hi: [f64; 2]) -> Self {
        Self { lo, hi, foot: lo[1], reaches: Vec::new(), sized_at: None }
    }

    /// Its box around its place on the paper at 1 : `scale`, without its name.
    fn bounds(&self, scale: f64) -> ([f64; 2], [f64; 2]) {
        let scale = self.sized_at.unwrap_or(scale);
        let mut lo = self.lo.map(|x| x / scale - PAD);
        let mut hi = self.hi.map(|x| x / scale + PAD);
        for r in &self.reaches {
            for k in 0..2 {
                lo[k] = lo[k].min(r.at[k] / scale - r.paper[k]);
                hi[k] = hi[k].max(r.at[k] / scale + r.paper[k + 2]);
            }
        }
        (lo, hi)
    }

    /// The room it takes on the paper at 1 : `scale`, with its frame and name.
    fn size(&self, scale: f64) -> [f64; 2] {
        let (lo, hi) = self.bounds(scale);
        [hi[0] - lo[0], hi[1] - lo[1] + LABEL]
    }

    /// Where its place is when its room's lower left corner is at `corner`.
    fn place(&self, scale: f64, corner: [f64; 2]) -> [f64; 2] {
        let (lo, _) = self.bounds(scale);
        [corner[0] - lo[0], corner[1] + LABEL - lo[1]]
    }

    /// The box it takes on the paper at 1 : `scale` where its place is `at`, with its name.
    pub fn room(&self, scale: f64, at: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let (lo, hi) = self.bounds(scale);
        ([at[0] + lo[0], at[1] + lo[1] - LABEL], [at[0] + hi[0], at[1] + hi[1]])
    }

    /// How far its name goes down from its place under the frame, to stand clear of what reaches
    /// under the view (paper metres): the top of its letters under the lowest of it.
    pub fn name_drop(&self, scale: f64) -> f64 {
        let scale = self.sized_at.unwrap_or(scale);
        let low = self.reaches.iter().map(|r| r.at[1] / scale - r.paper[1]).fold(self.lo[1] / scale, f64::min);
        (self.foot / scale - low + NAME - TITLE_UNDER).max(0.0)
    }
}

/// The part of a paper views go on: inside its frame (20 mm on the binding side, 10 mm
/// elsewhere) with 5 mm to spare, above the title band.
pub fn area(paper: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    ([0.025, 0.015 + TITLE], [paper[0] - 0.015, paper[1] - 0.015])
}

/// Whether two boxes on the paper lie over each other.
pub fn overlap(a: ([f64; 2], [f64; 2]), b: ([f64; 2], [f64; 2])) -> bool {
    (0..2).all(|k| a.0[k] < b.1[k] - 1e-9 && b.0[k] < a.1[k] - 1e-9)
}

/// How much of a box on the paper lies over another (square metres).
fn covered(a: ([f64; 2], [f64; 2]), b: ([f64; 2], [f64; 2])) -> f64 {
    (0..2).map(|k| (a.1[k].min(b.1[k]) - a.0[k].max(b.0[k])).max(0.0)).product()
}

/// Where `item` at 1 : `scale` lies within the area and clear of the boxes `taken` on the paper, as
/// near its middle as can be: beside one of them or at an edge. Where it cannot lie clear, it
/// covers as little of them as it can. `None` when it is too large for the area.
pub fn free(item: &Item, scale: f64, (lo, hi): ([f64; 2], [f64; 2]), taken: &[([f64; 2], [f64; 2])]) -> Option<[f64; 2]> {
    let size = item.size(scale);
    let middle: [f64; 2] = std::array::from_fn(|k| (lo[k] + hi[k] - size[k]) / 2.0);
    let along = |k: usize| -> Vec<f64> {
        let beside = taken.iter().flat_map(|(a, b)| [b[k] + GAP, a[k] - GAP - size[k]]);
        [middle[k], lo[k], hi[k] - size[k]].into_iter().chain(beside).filter(|x| *x >= lo[k] - 1e-9 && x + size[k] <= hi[k] + 1e-9).collect()
    };
    let (across, up) = (along(0), along(1));
    let far = |c: &[f64; 2]| (c[0] - middle[0]).hypot(c[1] - middle[1]);
    across
        .iter()
        .flat_map(|&x| up.iter().map(move |&y| [x, y]))
        .map(|c| (taken.iter().map(|t| covered((c, [c[0] + size[0], c[1] + size[1]]), *t)).sum::<f64>(), c))
        // (less than a square millimetre covers nothing)
        .min_by(|(a, p), (b, q)| if (a - b).abs() < 1e-6 { far(p).total_cmp(&far(q)) } else { a.total_cmp(b) })
        .map(|(_, corner)| item.place(scale, corner))
}

/// The places of the items at 1 : `scale` within the area, or `None` when they do not fit.
pub fn fit(items: &[Item], scale: f64, (lo, hi): ([f64; 2], [f64; 2])) -> Option<Vec<[f64; 2]>> {
    let (width, height) = (hi[0] - lo[0], hi[1] - lo[1]);
    let sizes: Vec<[f64; 2]> = items.iter().map(|i| i.size(scale)).collect();
    if sizes.iter().any(|s| s[0] > width + 1e-9) {
        return None;
    }
    // rows, in the items' order: a row ends where the next would stick out
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut used = f64::INFINITY;
    for (k, s) in sizes.iter().enumerate() {
        match rows.last_mut() {
            Some(row) if used + GAP + s[0] <= width + 1e-9 => {
                row.push(k);
                used += GAP + s[0];
            }
            _ => {
                rows.push(vec![k]);
                used = s[0];
            }
        }
    }
    let row_height = |row: &[usize]| row.iter().map(|&k| sizes[k][1]).fold(0.0, f64::max);
    let total = rows.iter().map(|r| row_height(r)).sum::<f64>() + GAP * rows.len().saturating_sub(1) as f64;
    if total > height + 1e-9 {
        return None;
    }
    let mut places = vec![[0.0; 2]; items.len()];
    let mut top = hi[1] - (height - total) / 2.0;
    for row in &rows {
        let h = row_height(row);
        let w = row.iter().map(|&k| sizes[k][0]).sum::<f64>() + GAP * (row.len() - 1) as f64;
        let mut x = lo[0] + (width - w) / 2.0;
        for &k in row {
            places[k] = items[k].place(scale, [x, top - h]);
            x += sizes[k][0] + GAP;
        }
        top -= h + GAP;
    }
    Some(places)
}

/// One scale for all the items (the first of `scales`, largest drawing first, at which they
/// fit) and their places; when none fits, the last scale, its places as far as they go. Tables
/// alone keep the scale they have: no other makes them fit better.
pub fn arrange(items: &[Item], area: ([f64; 2], [f64; 2]), scales: &[f64]) -> (f64, Vec<[f64; 2]>) {
    let kept: Option<Vec<f64>> = items.iter().map(|i| i.sized_at).collect();
    let kept = kept.and_then(|s| s.first().copied()).map(|s| [s]);
    let scales = kept.as_ref().map_or(scales, |s| &s[..]);
    for &scale in scales {
        if let Some(places) = fit(items, scale, area) {
            return (scale, places);
        }
    }
    let scale = scales.last().copied().unwrap_or(100.0);
    (scale, squeeze(items, scale, area))
}

/// Places at `scale` when they do not fit: rows as wide as the area, from its top down.
fn squeeze(items: &[Item], scale: f64, (lo, hi): ([f64; 2], [f64; 2])) -> Vec<[f64; 2]> {
    let mut places = Vec::with_capacity(items.len());
    let (mut x, mut top, mut row) = (lo[0], hi[1], 0.0_f64);
    for item in items {
        let s = item.size(scale);
        if x > lo[0] && x + s[0] > hi[0] {
            x = lo[0];
            top -= row + GAP;
            row = 0.0;
        }
        places.push(item.place(scale, [x, top - s[1]]));
        x += s[0] + GAP;
        row = row.max(s[1]);
    }
    places
}

/// New sheets for the items: the scale at which each fits on a sheet of its own (the last of
/// `scales` when one does not), then per sheet as many items in their order as fit, with
/// their places.
pub fn fill(items: &[Item], area: ([f64; 2], [f64; 2]), scales: &[f64]) -> (f64, Vec<Vec<(usize, [f64; 2])>>) {
    let scale = scales.iter().copied().find(|&s| items.iter().all(|i| fit(std::slice::from_ref(i), s, area).is_some())).or(scales.last().copied()).unwrap_or(100.0);
    let mut sheets = Vec::new();
    let mut start = 0;
    while start < items.len() {
        // the most that fit from here, at least one
        let mut end = start + 1;
        while end < items.len() && fit(&items[start..=end], scale, area).is_some() {
            end += 1;
        }
        let places = fit(&items[start..end], scale, area).unwrap_or_else(|| squeeze(&items[start..end], scale, area));
        sheets.push((start..end).zip(places).collect());
        start = end;
    }
    (scale, sheets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{A3_LANDSCAPE, SCALES};

    /// A floor plan of a room of 8 x 5 m, its place standing for its middle.
    fn room() -> Item {
        Item::new([-4.0, -2.5], [4.0, 2.5])
    }

    #[test]
    fn a_view_added_goes_beside_those_that_lie_there() {
        let (a3, item) = (area(A3_LANDSCAPE), room());
        let mut taken = Vec::new();
        // 8 x 5 m at 1:100 is 80 x 50 mm: they go on until the paper is full, none over another
        while let Some(at) = free(&item, 100.0, a3, &taken) {
            let there = item.room(100.0, at);
            assert!((0..2).all(|k| there.0[k] >= a3.0[k] - 1e-9 && there.1[k] <= a3.1[k] + 1e-9), "{there:?}");
            if taken.iter().any(|t| overlap(*t, there)) {
                break;
            }
            taken.push(there);
            assert!(taken.len() < 40);
        }
        assert!(taken.len() >= 6, "{}", taken.len());
        // the first is in the middle
        let middle = (taken[0].0[0] + taken[0].1[0]) / 2.0;
        assert!((middle - (a3.0[0] + a3.1[0]) / 2.0).abs() < 1e-9);
        assert_eq!(free(&item, 10.0, a3, &[]), None, "too large for the paper");
        // one in the middle that leaves no room beside it: the next covers less than all of it
        let first = item.room(40.0, free(&item, 40.0, a3, &[]).unwrap());
        let next = item.room(40.0, free(&item, 40.0, a3, &[first]).unwrap());
        assert!(overlap(first, next) && covered(first, next) < 0.6 * covered(first, first), "{first:?} {next:?}");
    }

    #[test]
    fn what_stands_around_a_view_takes_room_and_its_name_goes_under_it() {
        // a bubble 3 m under the room and a level's name 40 mm long beside it
        let mut marked = room();
        marked.reaches = vec![Reach { at: [0.0, -5.5], paper: [0.004, 0.008, 0.004, 0.0] }, Reach { at: [5.0, 2.5], paper: [0.0, 0.002, 0.040, 0.002] }];
        assert_eq!(room().name_drop(50.0), 0.0);
        // 3 m at 1:50 is 60 mm, and the bubble 8 mm more; the name, 4 mm high, stands 9 mm under
        // the frame of itself
        assert!((marked.name_drop(50.0) - 0.063).abs() < 1e-9);
        let top = marked.foot / 50.0 - TITLE_UNDER - marked.name_drop(50.0) + NAME;
        assert!(top <= -5.5 / 50.0 - 0.008 + 1e-9, "its letters touch nothing above them");
        let a3 = area(A3_LANDSCAPE);
        let (scale, at) = arrange(&[marked.clone(), room()], a3, &SCALES);
        let right = at[0][0] + 5.0 / scale + 0.040;
        assert!(at[0][1] - 5.5 / scale - 0.008 - LABEL >= a3.0[1] - 1e-9, "inside the paper: {at:?}");
        assert!((at[0][1] - at[1][1]).abs() > 1e-9 || right + GAP <= at[1][0] - 4.0 / scale - PAD + 1e-9, "beside each other: {at:?}");
    }

    /// The room an item takes at its place.
    fn bounds(item: &Item, scale: f64, at: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let s = item.size(scale);
        let lo = [at[0] + item.lo[0] / scale - PAD, at[1] + item.lo[1] / scale - PAD - LABEL];
        (lo, [lo[0] + s[0], lo[1] + s[1]])
    }

    fn inside((lo, hi): ([f64; 2], [f64; 2]), (alo, ahi): ([f64; 2], [f64; 2])) -> bool {
        lo[0] >= alo[0] - 1e-9 && lo[1] >= alo[1] - 1e-9 && hi[0] <= ahi[0] + 1e-9 && hi[1] <= ahi[1] + 1e-9
    }

    #[test]
    fn a_table_is_as_large_on_paper_at_every_scale() {
        // 200 x 150 mm on paper, given at 1:200, beside a room and alone
        let table = Item { sized_at: Some(200.0), ..Item::new([0.0, -30.0], [40.0, 0.0]) };
        let a3 = area(A3_LANDSCAPE);
        let (scale, at) = arrange(&[room(), table.clone()], a3, &SCALES);
        assert_eq!(scale, 100.0, "beside a table that wide the room fits at 1:100");
        assert!(at[1][0] + 0.2 <= a3.1[0] && at[1][1] - 0.15 >= a3.0[1], "inside the paper: {at:?}");
        assert_eq!(arrange(std::slice::from_ref(&table), a3, &SCALES).0, 200.0);
        assert_eq!(table.name_drop(50.0), 0.0);
        // one too high for any sheet begins at the top of it
        let long = Item { sized_at: Some(200.0), ..Item::new([0.0, -200.0], [40.0, 0.0]) };
        let (scale, at) = arrange(&[long], a3, &SCALES);
        assert!(scale == 200.0 && (at[0][1] - (a3.1[1] - PAD)).abs() < 1e-9, "{at:?}");
    }

    #[test]
    fn two_rooms_side_by_side_at_the_largest_scale_that_fits() {
        let a3 = area(A3_LANDSCAPE);
        let (scale, at) = arrange(&[room(), room()], a3, &SCALES);
        // 1:20 is 0.42 m wide for one, more than the 0.38 m there is; at 1:50 they stand side by side
        assert_eq!(scale, 50.0);
        assert!((at[0][1] - at[1][1]).abs() < 1e-9, "on one row: {at:?}");
        let middle = (a3.0[0] + a3.1[0]) / 2.0;
        assert!(((at[0][0] + at[1][0]) / 2.0 - middle).abs() < 1e-9, "the row centred: {at:?}");
        let (b0, b1) = (bounds(&room(), scale, at[0]), bounds(&room(), scale, at[1]));
        assert!(inside(b0, a3) && inside(b1, a3));
        assert!((b1.0[0] - b0.1[0] - GAP).abs() < 1e-9, "a gap between them");
    }

    #[test]
    fn a_drawing_off_its_middle_is_placed_by_its_own_box() {
        // a crop to the right of the cut's middle: the place moves left so the drawing is centred
        let cropped = Item::new([2.0, -1.0], [6.0, 1.0]);
        let a3 = area(A3_LANDSCAPE);
        let (scale, at) = arrange(std::slice::from_ref(&cropped), a3, &SCALES);
        assert_eq!(scale, 20.0);
        let (lo, hi) = bounds(&cropped, scale, at[0]);
        assert!(((lo[0] + hi[0]) / 2.0 - (a3.0[0] + a3.1[0]) / 2.0).abs() < 1e-9);
        assert!(at[0][0] < (lo[0] + hi[0]) / 2.0);
    }

    #[test]
    fn a_large_building_gets_a_smaller_scale_and_too_large_the_smallest() {
        let a3 = area(A3_LANDSCAPE);
        let tower = Item::new([-58.0, -15.0], [58.0, 15.0]);
        assert_eq!(arrange(&[tower], a3, &SCALES).0, 500.0);
        let city = Item::new([-1000.0, -1000.0], [1000.0, 1000.0]);
        let (scale, at) = arrange(&[city, room()], a3, &SCALES);
        assert_eq!((scale, at.len()), (1000.0, 2));
    }

    #[test]
    fn views_on_no_sheet_fill_as_few_sheets_as_they_need() {
        let a3 = area(A3_LANDSCAPE);
        // five rooms: two fit side by side at 1:50, a second row does not fit under them
        let (scale, sheets) = fill(&vec![room(); 5], a3, &SCALES);
        assert_eq!(scale, 50.0);
        assert_eq!(sheets.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
        assert_eq!(sheets.concat().iter().map(|(k, _)| *k).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        for (k, at) in sheets.concat() {
            assert!(inside(bounds(&room(), scale, at), a3), "{k}");
        }
        assert!(fill(&[], a3, &SCALES).1.is_empty());
    }
}
