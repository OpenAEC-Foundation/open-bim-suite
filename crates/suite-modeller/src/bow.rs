//! A wall along an arc, in the properties pane: how far its axis rises over the line between its
//! two ends is typed there (see [`bim_core::bowed`]). What stands in the wall goes along with it.

use crate::app::kinds::modeller::element_props::ElementField;
use crate::app::App;
use crate::ext::modeller::*;
use bim_core::element::{PlanarForm, PointDef};
use bim_core::{Element, Refusal, Shape};
use glam::DVec2;

/// The line between the ends of a wall.
fn chord(e: &Element) -> Option<(DVec2, DVec2)> {
    match &e.shape {
        Shape::Planar(p) => match p.form {
            PlanarForm::Wall { start, end, .. } => Some((start, end)),
            _ => None,
        },
        _ => None,
    }
}

#[easy_ext::ext(BowExt)]
pub impl App {
    /// What the pane shows of the arc of wall `e`: its rise to the outside in millimetres, nothing
    /// for a straight one. `None` for another field.
    fn bow_field_text(&self, e: &Element, field: ElementField) -> Option<String> {
        let (start, end) = chord(e).filter(|_| field == ElementField::Bow)?;
        Some(e.arc().and(e.bow).map_or(String::new(), |b| crate::document::short_mm(b * start.distance(end) / 2.0)))
    }

    /// Bows wall `e` by the rise `typed` (millimetres, above zero to the outside), or makes it
    /// straight. The doors, windows and openings in it stay as far along it, as a part of its
    /// length, and turn with it: one step to take back.
    fn type_bow(&mut self, e: &Element, typed: &str) {
        let typed = typed.trim();
        let rise = match crate::element_props::number(typed) {
            Some(rise) => rise / 1000.0,
            None if typed.is_empty() => 0.0,
            None => return,
        };
        let Some((start, end)) = chord(e) else { return };
        let mut changed = e.clone();
        changed.bow = (rise.abs() > 1e-6).then(|| bim_core::bowed::bulge_of_rise(rise, start.distance(end)));
        if changed.bow == e.bow {
            return;
        }
        if changed.bow.is_some() && changed.arc().is_none() {
            // (more than half a circle, or tighter than the wall is thick)
            self.modeller.refusal = Some(Refusal::NotPositive);
            return;
        }
        // where a part of its length is, and the way it runs there
        let at = |e: &Element, part: f64| match e.arc() {
            Some(arc) => arc.at(arc.length() * part),
            None => (start + (end - start) * part, (end - start).normalize_or_zero()),
        };
        let long = |e: &Element| e.arc().map_or(start.distance(end), |arc| arc.length());
        let model = &self.modeller.model;
        let mut all = vec![changed.clone()];
        for (id, opening) in model.hosted_openings(e) {
            let Some(mut held) = model.get(id).cloned() else { continue };
            let part = (opening.along + opening.width / 2.0) / long(e);
            let ((from, before), (to, after)) = (at(e, part), at(&changed, part));
            let Shape::Point(p) = &held.shape else { continue };
            let point = PointDef { at: p.at + (to - from).extend(0.0), rotation: p.rotation + before.angle_to(after), ..p.clone() };
            held.shape = Shape::Point(point);
            all.push(held);
        }
        if let Shape::Planar(p) = &mut all[0].shape {
            // (its own openings are counted along it)
            let grown = long(&changed) / long(e);
            for o in &mut p.openings {
                o.along = (o.along + o.width / 2.0) * grown - o.width / 2.0;
            }
        }
        match self.modeller.model.edit_connected(all, &[]) {
            Ok(ids) => {
                self.modeller.refusal = None;
                self.joins_follow(&ids);
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }
}
