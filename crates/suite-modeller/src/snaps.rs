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
        let grid = self.modeller.model.grid;
        let mut lines = Vec::new();
        for e in self.modeller.model.iter() {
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
