//! What a click of a tool lands on, each kind switched on or off at the right of the status bar:
//! the ends and corners of elements, the middles of their lines, the grid lines' ends and
//! crossings, the nearest point on a line, straight on from the last point, and whole
//! centimetres.

use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use glam::DVec2;

pub use crate::app::kinds::modeller::snaps::Snap;

pub use crate::app::kinds::modeller::snaps::{parse_angle, parse_step, squared, AngleSettings, AxisHold};

pub use crate::app::kinds::modeller::snaps::Snaps;

#[easy_ext::ext(SnapsExt)]
pub impl App {
    /// The lines a click can land on (in plan): the axes of walls, members and curtain walls, the
    /// edges of slabs and the grid lines.
    fn snap_lines(&self) -> Vec<(DVec2, DVec2)> {
        self.snap_lines_except(bim_core::ElementId(0))
    }

    fn snap_lines_except(&self, except: bim_core::ElementId) -> Vec<(DVec2, DVec2)> {
        let grid = self.modeller.model.grid;
        let mut lines = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            match e.shape_in_project(&grid) {
                Shape::Linear(l) => lines.push((l.start.truncate(), l.end.truncate())),
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => lines.push((start, end)),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) => {
                    let n = outline.len();
                    lines.extend((0..n).map(|k| (outline[k], outline[(k + 1) % n])));
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape, .. }, .. }) => match shape {
                    bim_core::StairShape::Run { path, .. } => lines.extend(path.windows(2).map(|w| (w[0], w[1]))),
                    bim_core::StairShape::Outline { outline, .. } => {
                        let n = outline.len();
                        lines.extend((0..n).map(|k| (outline[k], outline[(k + 1) % n])));
                    }
                },
                Shape::System(s) => lines.push((s.start, s.end)),
                Shape::Point(_) | Shape::Connection(_) => {}
            }
        }
        lines.extend(self.modeller.model.grids().iter().map(|g| (g.start, g.end)));
        lines.retain(|(a, b)| (*b - *a).length_squared() > 1e-12);
        lines
    }
}

/// Two snaps whose points lie within this many pixels of the cursor's distance to the nearer are
/// told apart by their priority, not by which is a hair nearer.
pub const TIE_PIXELS: f32 = 1.0;

/// The snap to take of the candidates within reach: the one nearest the cursor (the pixels it lies
/// off); of those within [`TIE_PIXELS`] of the nearest, the one of the highest priority.
pub fn best_snap<T: Copy>(candidates: impl IntoIterator<Item = (T, Snap, f32)>) -> Option<(T, Snap, f32)> {
    let all: Vec<(T, Snap, f32)> = candidates.into_iter().collect();
    let nearest = all.iter().map(|c| c.2).min_by(f32::total_cmp)?;
    // (the first of equals stays: `min_by_key` keeps the first it finds)
    all.into_iter().filter(|c| c.2 <= nearest + TIE_PIXELS).min_by(|a, b| a.1.priority().cmp(&b.1.priority()).then(a.2.total_cmp(&b.2)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_candidate_wins_and_the_priority_settles_a_tie() {
        assert_eq!(best_snap::<u8>([]), None);
        // clearly nearer wins, whatever its kind
        assert_eq!(best_snap([(1, Snap::Grid, 2.0), (2, Snap::End, 6.0)]).map(|c| c.0), Some(1));
        // within a pixel of each other: the end goes before the nearest point of a line
        assert_eq!(best_snap([(1, Snap::Line, 3.0), (2, Snap::End, 3.6)]).map(|c| c.0), Some(2));
        // and the crossing before the grid, however the candidates are listed
        assert_eq!(best_snap([(1, Snap::Grid, 4.0), (2, Snap::Intersection, 4.0)]).map(|c| c.0), Some(2));
        assert_eq!(best_snap([(2, Snap::Intersection, 4.0), (1, Snap::Grid, 4.0)]).map(|c| c.0), Some(2));
        // a tie is of the nearest and what lies within a pixel of it, not a chain of near ones
        assert_eq!(best_snap([(1, Snap::Grid, 4.0), (2, Snap::Middle, 4.9), (3, Snap::End, 5.8)]).map(|c| c.0), Some(2));
    }

    #[test]
    fn the_priorities_follow_the_order_of_the_kinds_of_point() {
        let order = [Snap::End, Snap::Middle, Snap::Center, Snap::Intersection, Snap::Perpendicular, Snap::Line, Snap::Grid];
        assert!(order.windows(2).all(|w| w[0].priority() < w[1].priority()), "{order:?}");
        // the labels of the switches, and so of the marks, differ
        let names: std::collections::HashSet<_> = Snap::ALL.iter().map(|s| s.label(openaec_ui::Language::Dutch)).collect();
        assert_eq!(names.len(), Snap::ALL.len());
    }
}
