//! One connection given to every meeting like it: the same members (of one profile, or one build-up
//! and thickness) that meet at the same angle and in the same way.

use crate::app::{App, Message};
use crate::ext::modeller::*;
use crate::edit::edit_points;
use bim_core::{ConnectionDef, ConnectionKind, Element, ElementId, Shape};
use glam::DVec3;
use iced::widget::{button, text};
use crate::theme::Palette;
use openaec_ui::design::a11y;
use openaec_ui::Language;

/// How far two sizes, or two directions, may be apart that count as the same.
const SAME: f64 = 1e-3;

#[easy_ext::ext(JoinAlikeExt)]
pub impl App {
    /// The connections of members like those of `c`, that are made otherwise than it is.
    fn joins_alike(&self, c: &ConnectionDef) -> Vec<ElementId> {
        let model = &self.modeller.model;
        let is_of_members = |c: &ConnectionDef| !matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Cap(_) | ConnectionKind::Joint(_)) && c.primary != c.secondary;
        if !is_of_members(c) {
            return Vec::new();
        }
        let Some(mine) = self.meets(c) else { return Vec::new() };
        let member = |a: ElementId, b: ElementId| model.get(a).zip(model.get(b)).is_some_and(|(a, b)| same_make(a, b));
        model
            .iter()
            .filter(|e| match &e.shape {
                Shape::Connection(o) => {
                    is_of_members(o)
                        && (o.kind != c.kind || o.line != c.line || o.stiffness != c.stiffness)
                        && o.others.len() == c.others.len()
                        && o.members().zip(c.members()).all(|(a, b)| member(a, b))
                        && self.meets(o).is_some_and(|theirs| theirs.0 == mine.0 && (theirs.1 - mine.1).abs() < SAME)
                }
                _ => false,
            })
            .map(|e| e.id)
            .collect()
    }

    /// How the second member of a connection meets the first: whether on its side (or else at its
    /// end), and the cosine of the angle between them. A floor has no direction: it meets as any.
    fn meets(&self, c: &ConnectionDef) -> Option<(bool, f64)> {
        let grid = &self.modeller.model.grid;
        let line = |id: ElementId| -> Option<(DVec3, DVec3)> {
            let (ends, outline) = edit_points(&self.modeller.model.get(id)?.shape_in_project(grid));
            Some((*ends.first()?, *ends.get(1)?)).filter(|(a, b)| !outline && a.distance(*b) > SAME)
        };
        let Some((a, b)) = line(c.primary).zip(line(c.secondary)) else { return Some((false, 1.0)) };
        let end = if bim_core::join::to_segment(b.0, a.0, a.1) <= bim_core::join::to_segment(b.1, a.0, a.1) { b.0 } else { b.1 };
        let along = (a.1 - a.0).normalize();
        let at = (end - a.0).dot(along);
        // (on its side: farther from both ends than either member is thick)
        let thick = 0.25_f64.min(a.0.distance(a.1) / 4.0);
        Some((at > thick && at < a.0.distance(a.1) - thick, along.dot((b.1 - b.0).normalize()).abs()))
    }

    /// Gives every meeting like that of the selected connection what it is, in one step. One it
    /// does not fit keeps its own, and the status says how many did.
    fn join_all_alike(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let alike = self.joins_alike(c);
        if alike.is_empty() {
            return;
        }
        self.modeller.refusal = None;
        let mut model = self.modeller.model.clone();
        let mut left = 0;
        for id in &alike {
            let Some(mut other) = model.get(*id).cloned() else { continue };
            let Shape::Connection(o) = &mut other.shape else { continue };
            let members: Vec<ElementId> = o.members().collect();
            *o = ConnectionDef { kind: c.kind, line: c.line, stiffness: c.stiffness, ..o.clone() };
            let before = model.get(*id).cloned();
            let made = model.replace(other).is_ok() && members.iter().all(|m| model.evaluate(*m).is_ok_and(|parts| !parts.is_empty()));
            if !made {
                left += 1;
                if let Some(before) = before {
                    let _ = model.replace(before);
                }
            }
        }
        self.modeller.model = model;
        self.show_modelled();
        self.select_modelled(e.id);
        let l = crate::app::generated_language();
        let mut said = l.text("{n} verbindingen aangepast", "{n} connections changed").replace("{n}", &(alike.len() - left).to_string());
        if left > 0 {
            said += &l.text(", {n} pasten niet", ", {n} did not fit").replace("{n}", &left.to_string());
        }
        self.status = crate::app::Status::Loaded(said);
    }

    /// The button that does so; none where no other is made otherwise.
    fn join_alike_row<'a>(&self, c: &ConnectionDef, p: Palette, l: Language) -> Option<iced::Element<'a, Message>> {
        let count = self.joins_alike(c).len();
        if count == 0 {
            return None;
        }
        let word = l.text("Zo ook op {n} gelijke knopen", "Same on {n} meetings alike").replace("{n}", &count.to_string());
        Some(a11y::named(button(text(word.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::JoinAlike), a11y::Role::Button, word))
    }
}

/// Whether two members are made alike, wherever they stand and however long they are.
fn same_make(a: &Element, b: &Element) -> bool {
    match (&a.shape, &b.shape) {
        (Shape::Linear(l), Shape::Linear(m)) => a.linear_kind() == b.linear_kind() && l.profile == m.profile,
        (Shape::Planar(p), Shape::Planar(q)) => {
            let of = |d: &bim_core::PlanarDef| (std::mem::discriminant(&d.form), d.build_up.as_ref().map(|b| b.id.clone()));
            (p.total_thickness() - q.total_thickness()).abs() < SAME && of(p) == of(q)
        }
        _ => false,
    }
}
