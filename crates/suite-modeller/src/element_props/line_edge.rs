//! How two planar elements are made into each other where they meet along a line: whether the one
//! that stops goes on into the one that runs through (by a depth, or core to core), and the
//! profile that lies along their edge.

use super::*;
use crate::app::kinds::modeller::element_props::JoinInto;
use crate::app::joined;
use bim_core::EdgePiece;
use iced::widget::column;
use openaec_ui::design::widgets as w;

/// How deep one is let into the other to begin with (metres).
const REBATE: f64 = 0.05;
/// The side of the profile along an edge to begin with (metres).
const POST: f64 = 0.1;

#[easy_ext::ext(JoinEdgeExt)]
pub impl App {
    /// Lets the one that stops into the other in the selected join of two planar elements, or no
    /// longer; a gap goes with it. One step.
    fn set_join_into(&mut self, into: JoinInto) {
        let Some(Shape::Connection(c)) = self.defined().map(|e| e.shape.clone()) else { return };
        let cores = joined::cores(&self.modeller.model, &self.library, &c);
        self.set_join_line(|line| {
            (line.rebate, line.core) = match (into, cores) {
                (JoinInto::Face, _) => (None, None),
                (JoinInto::Depth, _) => (Some(line.rebate.unwrap_or(REBATE)), None),
                (JoinInto::Core, Some(cores)) => (None, Some(cores)),
                (JoinInto::Core, None) => return,
            };
            if into != JoinInto::Face {
                line.gap = None;
            }
        });
    }

    /// Gives the selected join of two planar elements a profile along its edge, or takes it away;
    /// one step.
    fn set_join_edge(&mut self, on: bool) {
        let Some(mut e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &mut e.shape else { return };
        if c.edge.is_some() == on {
            return;
        }
        c.edge = on.then(|| EdgePiece { profile: ProfileDef::Rectangle { width: POST, height: POST }, material: None });
        self.modeller.refusal = None;
        self.change_element(e);
    }

    /// The rows of a selected join of two planar elements `c`: how the one goes into the other, and
    /// the profile along their edge.
    fn join_edge_rows(&self, c: &ConnectionDef, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        use ElementField as F;
        if !c.others.is_empty() || !matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre) {
            return None;
        }
        let e = self.defined()?;
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        let set = |label: &'static str, on: bool, message: Message| {
            w::button(p.look, label, if on { w::ButtonKind::Primary } else { w::ButtonKind::Quiet }, w::Density::Compact, None, Some(message))
        };
        let mut rows = column![].spacing(5);
        if c.finish() == bim_core::EdgeFinish::Square {
            let line = &c.line;
            rows = rows.push(w::secondary(p.look, l.text("Hoe diep het erin gaat", "How far it goes in"))).push(
                row![
                    set(l.text("Tegen het vlak", "Against the face"), !line.enters(), Message::JoinInto(JoinInto::Face)),
                    set(l.text("Ingelaten", "Let in"), line.rebate.is_some(), Message::JoinInto(JoinInto::Depth)),
                    set(l.text("Kern op kern", "Core to core"), line.core.is_some(), Message::JoinInto(JoinInto::Core)),
                ]
                .spacing(6)
                .wrap(),
            );
            if line.rebate.is_some() {
                rows = rows.push(field(l.text("Diepte (m)", "Depth (m)"), F::Rebate));
            }
            if line.core.is_some() {
                rows = rows.push(field(l.text("Kernlaag, loopt door", "Core layer, runs through"), F::CoreLayer(0))).push(field(l.text("Kernlaag, stopt", "Core layer, stops"), F::CoreLayer(1)));
            }
        }
        let on = c.edge.is_some();
        rows = rows
            .push(w::secondary(p.look, l.text("Profiel langs de rand", "Profile along the edge")))
            .push(row![set(l.text("Geen profiel", "No profile"), !on, Message::JoinEdge(false)), set(l.text("Profiel", "Profile"), on, Message::JoinEdge(true))].spacing(6));
        match c.edge.as_ref().map(|e| &e.profile) {
            Some(ProfileDef::Rectangle { .. }) => rows = rows.push(field(l.text("Breedte (m)", "Width (m)"), F::EdgeWidth)).push(field(l.text("Hoogte (m)", "Height (m)"), F::EdgeHeight)),
            Some(other) => rows = rows.push(prop_row(p, l.text("Profiel", "Profile").to_string(), other.name())),
            None => {}
        }
        Some(rows.into())
    }
}
