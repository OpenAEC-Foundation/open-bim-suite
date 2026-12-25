//! Drawing an element in a section: it lands in the model at the section's plane.
//!
//! In a section a beam or a run of a service goes from one point clicked to the next, each as high
//! as it was clicked; a wall, a column, a pile or an object stands where it was clicked along the
//! section, on the level at or under that point. A click lands on the ends and centres of the
//! elements the section shows, on the levels, straight on from the last point, and else on whole
//! centimetres. What needs an area in plan (a floor, a stair) is drawn in a floor plan, and in an
//! elevation, which stands clear of the building, nothing is drawn: the tool then says so.

use crate::ext::modeller::*;
use crate::app::App;
use crate::document::{SectionKind, SectionView};
use crate::snaps::{best_snap, Snap};
use crate::{ModelTool, SNAP_PIXELS, STOREY};
use bim_core::{ElementId, Shape};
use glam::{DVec2, DVec3, Vec2};

/// Whether `tool` draws in a section.
fn draws(tool: ModelTool) -> bool {
    matches!(tool, ModelTool::Linear(_) | ModelTool::Wall | ModelTool::Point | ModelTool::Appliance)
}

#[easy_ext::ext(InSectionExt)]
pub impl App {
    /// The upright view shown (a section or an elevation), where the work plane is seen on edge.
    fn upright_shown(&self) -> Option<&SectionView> {
        self.document.section(self.shown_view()?).filter(|s| s.is_upright())
    }

    /// The section shown, when `tool` draws in it.
    fn section_drawn(&self, tool: ModelTool) -> Option<&SectionView> {
        self.upright_shown().filter(|s| s.kind == SectionKind::Section && draws(tool))
    }

    /// The level something drawn at height `z` stands on (the highest at or under it, else the
    /// lowest), with how high its storey is, as `work_plane` says them.
    fn plane_under(&self, z: f64) -> (f64, f64, Option<String>) {
        let levels = self.document.levels();
        let under = levels.iter().filter(|l| l.elevation <= z + 0.05).max_by(|a, b| a.elevation.total_cmp(&b.elevation));
        let Some(level) = under.or_else(|| levels.iter().min_by(|a, b| a.elevation.total_cmp(&b.elevation))) else { return (0.0, STOREY, None) };
        let above = levels.iter().map(|l| l.elevation).filter(|&e| e > level.elevation + 0.1).fold(f64::INFINITY, f64::min);
        (level.elevation, if above.is_finite() { above - level.elevation } else { STOREY }, Some(level.path.clone()))
    }

    /// The point of the section shown under the cursor (scene coordinates), and what it landed on.
    fn section_point(&self, tool: ModelTool, x: f32, y: f32, width: f32, height: f32) -> Option<(DVec3, Option<Snap>)> {
        let s = self.section_drawn(tool)?;
        let q = self.drawing_frame(&s.path)?.drawing(self.screen(width, height).ray(Vec2::new(x, y)))?;
        let (along, ahead) = s.axes();
        let (from, along, ahead) = (DVec2::from(s.from), DVec2::from(along), DVec2::from(ahead));
        let at = |u: f64, z: f64| (from + along * u).extend(z);
        let away = |p: DVec3| self.on_screen(p, width, height).map(|q| (q.0 - x).hypot(q.1 - y));
        let snaps = self.modeller.snaps;
        if !self.modeller.snaps_off_once {
            // the ends and centres of what the section shows, put on its plane
            let shown = -0.05..=s.depth;
            let near = best_snap(self.snap_marks_except(ElementId(0)).into_iter().filter_map(|(p, kind)| {
                let off = p.truncate() - from;
                shown.contains(&off.dot(ahead)).then(|| at(off.dot(along), p.z)).and_then(|p| Some((p, kind, away(p)?))).filter(|(_, _, d)| *d <= SNAP_PIXELS)
            }));
            if let Some((p, kind, _)) = near {
                return Some((p, Some(kind)));
            }
        }
        let whole = |v: f64| if snaps.round { (v * 100.0).round() / 100.0 } else { v };
        let (mut u, mut z, mut kind) = (whole(q[0]), whole(q[1]), None);
        if self.modeller.snaps_off_once {
            return Some((at(q[0], q[1]), None));
        }
        // a level it is about at
        let level = self.document.levels().iter().map(|l| l.elevation).min_by(|a, b| (a - q[1]).abs().total_cmp(&(b - q[1]).abs()));
        if let Some(level) = level.filter(|e| snaps.grid && away(at(q[0], *e)).is_some_and(|d| d <= SNAP_PIXELS)) {
            (z, kind) = (level, Some(Snap::Grid));
        }
        // straight on from the last point, level or upright
        if let Some(last) = self.modeller.points.last() {
            let (u0, z0) = ((last.truncate() - from).dot(along), last.z);
            let flat = (q[1] - z0).abs() <= (q[0] - u0).abs();
            if snaps.square || snaps.ortho && away(if flat { at(q[0], z0) } else { at(u0, q[1]) }).is_some_and(|d| d <= SNAP_PIXELS) {
                if flat { z = z0 } else { u = u0 }
                kind = Some(if snaps.square { Snap::Square } else { Snap::Ortho });
            }
        }
        Some((at(u, z), kind))
    }

    /// A click of `tool` in the upright view shown; false when none is shown.
    fn section_click(&mut self, tool: ModelTool, name: &'static str, x: f32, y: f32, width: f32, height: f32) -> bool {
        if self.upright_shown().is_none() {
            return false;
        }
        let Some((p, _)) = self.section_point(tool, x, y, width, height) else {
            self.modeller.refusal = Some(bim_core::Refusal::InPlan);
            return true;
        };
        self.modeller.snaps_off_once = false;
        let foot = self.modeller.points.first().map_or(p.z, |first| first.z);
        let (_, _, level) = self.plane_under(foot);
        self.model_point(tool, name, level, p);
        true
    }

    /// A run or a beam drawn in a section lies as high as its ends were clicked.
    fn at_section_heights(&self, tool: ModelTool, mut shape: Shape, a: DVec3, b: DVec3) -> Shape {
        if let (Shape::Linear(l), 2, Some(_)) = (&mut shape, tool.clicks(), self.section_drawn(tool)) {
            (l.start.z, l.end.z) = (a.z, b.z);
        }
        shape
    }
}
