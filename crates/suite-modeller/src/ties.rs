//! Faces kept flush: of two elements selected that have faces in one plane, the second follows
//! the first from then on, in the same step as what moves it.

use crate::align_faces::{faces, Face};
use crate::app::{App, Message};
use crate::ext::modeller::*;
use crate::theme::Palette;
use crate::transform::Map;
use bim_core::ties::Tie;
use bim_core::{Element, ElementId};
use glam::DVec3;
use iced::widget::{column, row, text};
use iced::{Center, Element as Widget, Length};
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;

/// Faces this near to one plane lie in it (metres).
const FLUSH: f64 = 1e-3;
/// Two ways this alike are one.
const ALIKE: f64 = 1.0 - 1e-6;

/// The ties that keep the faces `mine` flush with those of `theirs` they lie in one plane with:
/// the upright ones, or, where there are none, the level ones.
fn flush(mine: &[Face], to: ElementId, theirs: &[Face]) -> Vec<Tie> {
    let mut out: Vec<Tie> = Vec::new();
    for upright in [true, false] {
        for (face, m) in mine.iter().enumerate() {
            for (to_face, t) in theirs.iter().enumerate() {
                let one_plane = m.normal.dot(t.normal).abs() > ALIKE && (m.corners[0] - t.corners[0]).dot(t.normal).abs() < FLUSH;
                // one tie a way is enough
                if one_plane && (m.normal.z.abs() < 0.5) == upright && !out.iter().any(|o| o.normal.dot(m.normal).abs() > ALIKE) {
                    out.push(Tie { to, face, normal: m.normal, to_face, to_normal: t.normal });
                }
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

#[easy_ext::ext(TiesExt)]
pub impl App {
    /// The faces of a modelled element, project coordinates.
    fn faces_of(&self, id: ElementId) -> Vec<Face> {
        let grid = self.modeller.model.grid;
        self.modeller.model.get(id).filter(|e| e.tilt.is_none()).map_or(Vec::new(), |e| faces(e.id, &e.shape_in_project(&grid)))
    }

    /// The first and the second of two elements selected and what would keep the second flush
    /// with the first; none when no faces of theirs lie in one plane.
    fn tie_wanted(&self) -> Option<(ElementId, Vec<Tie>)> {
        let picked = self.selected_modelled();
        let [first, second] = picked[..] else { return None };
        let ties = flush(&self.faces_of(second), first, &self.faces_of(first));
        (!ties.is_empty() && !self.follows(first, second)).then_some((second, ties))
    }

    /// Whether `id` follows `other`, also through others.
    fn follows(&self, id: ElementId, other: ElementId) -> bool {
        let (mut seen, mut next) = (vec![id], vec![id]);
        while let Some(id) = next.pop() {
            for tie in self.modeller.model.get(id).map_or(&[][..], |e| &e.ties) {
                if tie.to == other {
                    return true;
                }
                if !seen.contains(&tie.to) {
                    seen.push(tie.to);
                    next.push(tie.to);
                }
            }
        }
        false
    }

    /// Keeps the second element selected flush with the first.
    fn tie_selected(&mut self) {
        let Some((id, ties)) = self.tie_wanted() else { return };
        self.change_ties(id, |now| {
            now.retain(|t| t.to != ties[0].to);
            now.extend(ties);
        });
    }

    /// Lets the element selected no longer follow `to`.
    fn untie(&mut self, to: ElementId) {
        if let Some(id) = self.defined().map(|e| e.id) {
            self.change_ties(id, |now| now.retain(|t| t.to != to));
        }
    }

    fn change_ties(&mut self, id: ElementId, change: impl FnOnce(&mut Vec<Tie>)) {
        let Some(mut e) = self.modeller.model.get(id).cloned() else { return };
        change(&mut e.ties);
        match self.modeller.model.replace(e) {
            Ok(()) => {
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// How far `e` has to go to be flush again with what it follows.
    fn tie_step(&self, e: &Element) -> DVec3 {
        let mine = self.faces_of(e.id);
        let mut step = DVec3::ZERO;
        for tie in &e.ties {
            let theirs = self.faces_of(tie.to);
            let (Some(m), Some(t)) = (mine.get(tie.face), theirs.get(tie.to_face)) else { continue };
            if m.normal.dot(tie.normal) < ALIKE || t.normal.dot(tie.to_normal) < ALIKE {
                continue;
            }
            step += t.normal * (t.corners[0] - m.corners[0]).dot(t.normal);
        }
        step
    }

    /// Brings what is tied back to what it follows: after a change, in the same step.
    fn keep_ties(&mut self) {
        const ROUNDS: usize = 8;
        if self.modeller.model.iter().all(|e| e.ties.is_empty()) {
            return;
        }
        let (picked, mark, refusal) = (self.selected_modelled(), self.mark_pick, self.modeller.refusal);
        let mut any = false;
        for _ in 0..ROUNDS {
            let steps: Vec<(ElementId, DVec3)> = self.modeller.model.iter().filter(|e| !e.ties.is_empty()).map(|e| (e.id, self.tie_step(e))).filter(|(_, by)| by.length() > 1e-6).collect();
            let mut moved = false;
            for (id, by) in steps {
                moved |= !self.transform_elements(&[id], &Map::Shift(by), false).is_empty();
            }
            any |= moved;
            if !moved {
                break;
            }
        }
        if any {
            if picked.is_empty() {
                self.sel.clear();
                self.selection_changed();
            } else {
                self.select_modelled_all(&picked);
            }
            (self.mark_pick, self.modeller.refusal) = (mark, refusal);
        }
    }

    /// What `e` follows, each to be let go.
    fn tie_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let mut to: Vec<ElementId> = e.ties.iter().map(|t| t.to).collect();
        to.dedup();
        let names: Vec<(ElementId, String)> = to.into_iter().filter_map(|id| Some((id, self.modeller.model.get(id)?.name.clone()))).collect();
        if names.is_empty() {
            return None;
        }
        Some(names.into_iter().fold(column![text(l.text("Gelijk gehouden met", "Kept flush with")).size(12).color(p.text_secondary)].spacing(4), |rows, (id, name)| {
            let free = button(text("×").size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::Untie(id));
            rows.push(row![text(name).size(12).color(p.text).width(Length::Fill), free].spacing(4).align_y(Center))
        }).into())
    }
}
