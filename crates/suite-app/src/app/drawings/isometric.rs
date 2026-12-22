//! Isometric views: the model, or an assembly of it, from a corner and from above in hidden
//! lines, as a view of the document like a section: with a scale, layers of its own, a drawing
//! template and a place on a sheet. The bars in the concrete are drawn as lines through it; their
//! layer switched off in the view leaves them out.

use crate::app::App;
use crate::document::{SectionKind, SectionView};

/// The line an isometric view of what lies between `lo` and `hi` (plan) stands on, seen from
/// corner `corner`: 0 south-west, 1 south-east, 2 north-east, 3 north-west.
pub(crate) fn isometric_line(lo: [f64; 2], hi: [f64; 2], corner: usize) -> ([f64; 2], [f64; 2]) {
    let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    // it looks to the left of its line: from the south-west the line runs to the south-east
    let along = glam::DVec2::from_angle(std::f64::consts::FRAC_PI_2 * (corner % 4) as f64 - std::f64::consts::FRAC_PI_4);
    ([middle[0] - along.x, middle[1] - along.y], [middle[0] + along.x, middle[1] + along.y])
}

/// The corner isometric view `s` is seen from (see [`isometric_line`]); none for another way.
pub fn isometric_corner(s: &SectionView) -> Option<usize> {
    let (along, _) = s.axes();
    (0..4).find(|k| {
        let (a, b) = isometric_line([0.0; 2], [0.0; 2], *k);
        ((b[0] - a[0]) / 2.0 * along[0] + (b[1] - a[1]) / 2.0 * along[1] - 1.0).abs() < 1e-6
    })
}

impl App {
    /// Makes an isometric view of the model, seen from the south-west and from above, and opens it.
    pub fn new_isometric(&mut self, word: &str) {
        let Some(b) = self.world_bounds() else { return };
        let (lo, hi) = (b.min.map(f64::from), b.max.map(f64::from));
        let (from, to) = isometric_line([lo[0], lo[1]], [hi[0], hi[1]], 0);
        let mut n = 1;
        let mut name = format!("{word} {n}");
        while self.document.sections().iter().any(|s| s.name == name) {
            n += 1;
            name = format!("{word} {n}");
        }
        if let Some(path) = self.document.add_section_of(SectionKind::Isometric, &name, from, to, 1.0) {
            self.view_made(&path);
            self.open_plan(&path);
        }
    }

    /// Turns isometric view `path` so that it looks from corner `corner` (0 south-west, 1
    /// south-east, 2 north-east, 3 north-west) of what it stands around. Its crop goes: what it
    /// shows lies elsewhere on the drawing.
    pub fn isometric_from(&mut self, path: &str, corner: usize) {
        let Some(s) = self.document.section(path).filter(|s| s.is_isometric()) else { return };
        let middle = std::array::from_fn(|k| (s.from[k] + s.to[k]) / 2.0);
        let (from, to) = isometric_line(middle, middle, corner);
        if self.document.set_section_line(path, from, to) {
            self.document.set_crop(path, None);
            self.view_changed(path);
            if self.active_plan.as_deref() == Some(path) {
                if let Some(view) = self.saved_view_of(path) {
                    self.show_view(&view);
                }
            }
        }
    }
}
