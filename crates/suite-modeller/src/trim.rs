//! Trim and Extend (TR, EX) on modelled walls and linear elements in a floor plan, as on drawn
//! lines (`crate::app::drawn_edit`): a click on the first, then on the second.
//!
//! - **Trim** brings the two together at a corner: of each the side clicked stays, and its other
//!   end goes to where their axes cross. Two in one line meet end to end.
//! - **Extend** takes the nearest end of the second to the axis of the first, which stays.
//!
//! Two walls or two members that meet so are joined, and that join is what is selected after: the
//! right pane says how it is made (mitre, butt, half lap, with a gap).

use crate::app::drawn_edit::{crossing, PairKind};
use crate::app::App;
use crate::edit::{edit_points, with_points};
use crate::ext::modeller::*;
use crate::grips::{half_width, has_grips};
use crate::GroupsExt;
use bim_core::{ConnectionDef, ConnectionKind, ElementId, Refusal, Shape};
use glam::{DVec2, DVec3};

/// How far beside each other two axes lie at most to be one line (metres).
const IN_LINE: f64 = 1e-3;

/// The two axes as Trim or Extend leaves them; each was clicked at its `at`. `None` when they run
/// beside each other, or one would be left with no length.
pub fn brought_together(kind: PairKind, a: [DVec3; 2], at_a: DVec2, b: [DVec3; 2], at_b: DVec2) -> Option<[[DVec3; 2]; 2]> {
    let flat = |l: [DVec3; 2]| l.map(|p| p.truncate().to_array());
    let far = |l: [DVec3; 2], p: DVec2| usize::from(l[1].truncate().distance(p) > l[0].truncate().distance(p));
    // the point of a line in space above `x`
    let above = |l: [DVec3; 2], x: DVec2| {
        let run = (l[1] - l[0]).truncate();
        l[0] + (l[1] - l[0]) * ((x - l[0].truncate()).dot(run) / run.length_squared())
    };
    let moved = |l: [DVec3; 2], keep: usize, x: DVec2| {
        let mut out = l;
        out[1 - keep] = above(l, x);
        (out[0].distance(out[1]) > 0.01).then_some(out)
    };
    // the end on the side of the click, seen from the corner
    let kept = |l: [DVec3; 2], click: DVec2, x: DVec2| {
        let on = |e: DVec3| (click - x).dot(e.truncate() - x);
        usize::from(on(l[1]) > on(l[0]))
    };
    match crossing(&flat(a), &flat(b)).map(DVec2::from_array) {
        Some(x) if kind == PairKind::Extend => Some([a, moved(b, far(b, x), x)?]),
        Some(x) => Some([moved(a, kept(a, at_a, x), x)?, moved(b, kept(b, at_b, x), x)?]),
        None => {
            // one line: the second comes to the end of the first on its side
            let along = (a[1] - a[0]).truncate().try_normalize()?;
            if (b[0] - a[0]).truncate().perp_dot(along).abs() > IN_LINE {
                return None;
            }
            let x = a[1 - far(a, at_b)].truncate();
            Some([a, moved(b, far(b, x), x)?])
        }
    }
}

#[easy_ext::ext(TrimExt)]
pub impl App {
    /// A click with Trim or Extend on: the wall or member of the plan under it is the first of the
    /// two, or the second. False when none lies there, or a drawn line is what is worked on.
    fn trim_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some(edit) = self.modeller.pair_edit.clone().filter(|e| matches!(e.kind, PairKind::Trim | PairKind::Extend) && e.first.is_none()) else { return false };
        let (z, ..) = self.work_plane();
        let (Some(p), Some(aside)) = (self.plane_point(x, y, width, height, z), self.plane_point(x + 8.0, y, width, height, z)) else { return false };
        let (p, aside) = (p.truncate(), aside.truncate());
        // (a drawn line lies over the model)
        if edit.element.is_none() && self.drawn_line_at([p.x, p.y], p.distance(aside)).is_some() {
            return false;
        }
        let Some(id) = self.runs_at(p, p.distance(aside)) else { return edit.element.is_some() };
        self.modeller.refusal = None;
        match edit.element.filter(|(first, _)| *first != id) {
            None => {
                self.select_modelled(id);
                if let Some(e) = self.modeller.pair_edit.as_mut() {
                    e.element = Some((id, p.to_array()));
                }
            }
            Some((first, at)) => {
                if let Some(e) = self.modeller.pair_edit.as_mut() {
                    e.element = None;
                }
                self.bring_together(edit.kind, (first, DVec2::from_array(at)), (id, p));
            }
        }
        true
    }

    /// A click with Offset on and a wall or a member selected: a copy of it on that side, the
    /// distance typed from it. The copy is selected, so the next click offsets on from that.
    /// False when a drawn line is what is offset.
    fn offset_run_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some((id, line)) = self.run_picked().filter(|_| self.drawn_picked().is_none()) else { return false };
        let (z, ..) = self.work_plane();
        let (Some(p), Some(distance)) = (self.plane_point(x, y, width, height, z), self.offset_distance()) else { return true };
        let [a, b] = line.map(DVec2::from_array);
        let left = (b - a).normalize().perp();
        let side = (p.truncate() - a).dot(left);
        if side.abs() > 1e-6 {
            self.modeller.refusal = None;
            self.transform_elements(&[id], &crate::transform::Map::Shift((left * distance * side.signum()).extend(0.0)), true);
        }
        true
    }

    /// The wall or linear element the plan shows at `p`: the one whose axis lies nearest, `reach`
    /// past its sides at most.
    fn runs_at(&self, p: DVec2, reach: f64) -> Option<ElementId> {
        let range = self.shown_view().and_then(|view| self.document.plan(view)).and_then(|plan| self.document.plan_range(plan));
        let services_top = self.shown_view().and_then(|view| self.document.services_top(self.document.plan(view)?));
        let grid = self.modeller.model.grid;
        self.modeller
            .model
            .iter()
            .filter(|e| has_grips(e))
            .filter_map(|e| {
                let shape = e.shape_in_project(&grid);
                let (ends, _) = edit_points(&shape);
                let (a, b) = (ends.first()?, ends.get(1)?);
                let top = match &shape {
                    Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { base, height, .. }, .. }) => base + height,
                    _ => a.z.max(b.z),
                };
                let up_to = |high: f64| services_top.filter(|_| e.linear_kind().is_some_and(bim_core::LinearKind::is_service)).unwrap_or(high);
                if range.is_some_and(|(low, high)| a.z.min(b.z) > up_to(high) || top < low) {
                    return None;
                }
                let (a, b) = (a.truncate(), b.truncate());
                let away = bim_core::predicates::to_segment(p, a, b);
                let half = half_width(&shape).unwrap_or(0.1);
                // (one that stands upright has no line in a plan to trim to)
                (a != b && away <= half + reach).then_some((e.id, away))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// Trims or extends the two elements clicked, and joins them.
    fn bring_together(&mut self, kind: PairKind, (a, at_a): (ElementId, DVec2), (b, at_b): (ElementId, DVec2)) {
        let grid = self.modeller.model.grid;
        let (Some(first), Some(second)) = (self.modeller.model.get(a).cloned(), self.modeller.model.get(b).cloned()) else { return };
        let shapes = [first.shape_in_project(&grid), second.shape_in_project(&grid)];
        let ends = |s: &Shape| {
            let (p, _) = edit_points(s);
            [p[0], p[1]]
        };
        let Some(lines) = brought_together(kind, ends(&shapes[0]), at_a, ends(&shapes[1]), at_b) else {
            // two runs the same way beside each other: one fitting goes from the one to the other
            if [&first, &second].iter().all(|e| e.linear_kind().is_some_and(bim_core::LinearKind::is_service)) {
                self.select_modelled_group(&[a, b]);
                self.offset_runs();
            } else {
                self.modeller.refusal = Some(Refusal::Parallel);
            }
            return;
        };
        let changed = [&first, &second].into_iter().zip(&shapes).zip(lines).map(|((e, s), line)| {
            let mut out = e.reshaped(&grid, with_points(s, &line));
            out.id = e.id;
            out
        });
        match self.modeller.model.edit_connected(changed.collect(), &[]) {
            Ok(ids) => {
                self.joins_follow(&ids);
                self.show_modelled();
            }
            Err(refusal) => {
                self.modeller.refusal = Some(refusal);
                return;
            }
        }
        // joined already (by hand, or by the joins that follow): that join is what is shown
        let joined = self.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if c.kind != ConnectionKind::Cut && c.joins(a) && c.joins(b))).map(|e| e.id);
        if let Some(id) = joined {
            return self.select_modelled(id);
        }
        self.select_modelled(b);
        let walls = shapes.iter().all(Shape::is_wall);
        let members = [&first, &second].iter().all(|e| e.linear_kind().is_some_and(|k| !k.is_service()));
        if walls || members {
            let made = if kind == PairKind::Extend { ConnectionKind::Butt } else { ConnectionKind::Mitre };
            self.put_join("Connection", ConnectionDef::new(made, a, b));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: (f64, f64), b: (f64, f64)) -> [DVec3; 2] {
        [DVec3::new(a.0, a.1, 0.0), DVec3::new(b.0, b.1, 0.0)]
    }

    #[test]
    fn two_axes_come_together_on_the_sides_clicked() {
        let (level, upright) = (line((0.0, 0.0), (5.0, 0.0)), line((4.0, -1.0), (4.0, 3.0)));
        let v = DVec2::new;
        // the side clicked stays, whichever way each is drawn
        assert_eq!(brought_together(PairKind::Trim, level, v(1.0, 0.0), upright, v(4.0, 2.0)), Some([line((0.0, 0.0), (4.0, 0.0)), line((4.0, 0.0), (4.0, 3.0))]));
        assert_eq!(brought_together(PairKind::Trim, level, v(4.5, 0.0), upright, v(4.0, -0.5)), Some([line((4.0, 0.0), (5.0, 0.0)), line((4.0, -1.0), (4.0, 0.0))]));
        // short of each other they reach on
        let short = line((8.0, 1.0), (8.0, 3.0));
        assert_eq!(brought_together(PairKind::Trim, level, v(1.0, 0.0), short, v(8.0, 2.0)), Some([line((0.0, 0.0), (8.0, 0.0)), line((8.0, 0.0), (8.0, 3.0))]));
        // extend moves the second only
        assert_eq!(brought_together(PairKind::Extend, level, v(1.0, 0.0), line((2.0, 1.0), (2.0, 3.0)), v(2.0, 2.0)), Some([level, line((2.0, 0.0), (2.0, 3.0))]));
        // in one line they meet end to end; beside each other not at all
        assert_eq!(brought_together(PairKind::Trim, level, v(1.0, 0.0), line((7.0, 0.0), (9.0, 0.0)), v(8.0, 0.0)), Some([level, line((5.0, 0.0), (9.0, 0.0))]));
        assert_eq!(brought_together(PairKind::Trim, level, v(1.0, 0.0), line((7.0, 1.0), (9.0, 1.0)), v(8.0, 1.0)), None);
    }
}
