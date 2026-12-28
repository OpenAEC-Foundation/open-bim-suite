//! Stretch: a box over a floor plan takes the ends of the drawn lines in it, and two clicks (or a
//! distance typed) say how far those go. The ends outside the box stay, so a rectangle gets longer
//! and what lies whole in the box moves.

use crate::app::App;
use crate::ext::modeller::*;
use crate::transform::{Transform, TransformKind};
use glam::{DVec3, Vec2};

#[easy_ext::ext(StretchExt)]
pub impl App {
    /// Stretch on, waiting for its box; only a floor plan has lines to take.
    fn begin_stretch(&mut self) {
        if self.shown_view().is_none_or(|v| self.document.plan(v).is_none()) {
            return;
        }
        if self.modeller.tool.is_some() {
            self.set_model_tool(None);
        }
        (self.modeller.pair_edit, self.modeller.offset, self.draw_tool) = (None, None, None);
        (self.modeller.edit, self.modeller.refusal, self.modeller.cursor, self.modeller.snap_mark) = (None, None, None, None);
        self.modeller.length_typed.clear();
        self.modeller.axis_hold = None;
        self.modeller.transform = Some(Transform {
            kind: TransformKind::Stretch, elements: Vec::new(), grids: Vec::new(), line: None, plane: None, points: Vec::new(),
            copy_component: None, copy_faces: Vec::new(), drawn: None, mark: None, upright: None, along: None, imported: Vec::new(), origin: None, ends: Vec::new(),
        });
    }

    /// Whether Stretch is on and has no base point yet, so a box is its.
    fn stretch_boxes(&self) -> bool {
        self.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::Stretch && t.points.is_empty())
    }

    /// The box drawn while Stretch is on: the ends in it are what it takes (none: another box).
    fn stretch_box(&mut self, (a, b): (Vec2, Vec2), width: f32, height: f32) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        let (z, ..) = self.work_plane();
        let (lo, hi) = (a.min(b), a.max(b));
        let within = |p: [f64; 2]| {
            let at = self.on_screen(DVec3::new(p[0], p[1], z), width.max(1.0), height.max(1.0));
            at.is_some_and(|(x, y)| x >= lo.x && x <= hi.x && y >= lo.y && y <= hi.y)
        };
        let ends = self.document.ends_to_stretch(&view, &within);
        if let Some(t) = self.modeller.transform.as_mut() {
            t.ends = ends;
        }
    }

    /// The lines a stretch by `by` changes, as they would come; none when no stretch is on.
    fn stretched_faces(&self, by: DVec3) -> Option<crate::app::kinds::modeller::placing::Faces> {
        let t = self.modeller.transform.as_ref().filter(|t| t.kind == TransformKind::Stretch)?;
        let lines = self.document.view_lines(self.shown_view()?);
        let (z, ..) = self.work_plane();
        let mut taken: Vec<usize> = t.ends.iter().map(|(k, _)| *k).collect();
        taken.dedup();
        let at = |k: usize, end: usize| {
            let p = DVec3::new(lines[k][end][0], lines[k][end][1], z);
            (if t.ends.contains(&(k, end)) { p + by.truncate().extend(0.0) } else { p }).as_vec3()
        };
        Some(taken.into_iter().filter(|k| *k < lines.len()).map(|k| vec![vec![at(k, 0), at(k, 1)]]).collect())
    }

    /// The ends taken go `by` far, as one step to take back.
    fn finish_stretch(&mut self, ends: &[(usize, usize)], by: DVec3) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        self.document.stretch_view_lines(&view, ends, [by.x, by.y]);
    }

    /// What Stretch waits for while it has no ends yet.
    fn stretch_hint(&self, l: openaec_ui::Language) -> Option<&'static str> {
        let waits = self.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::Stretch && t.ends.is_empty());
        waits.then(|| l.text("Trek een kader over de uiteinden die meegaan · Esc: stoppen", "Draw a box over the ends that go along · Esc: stop"))
    }
}
