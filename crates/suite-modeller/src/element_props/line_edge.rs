//! How two planar elements are made into each other where they meet along a line: whether the one
//! that stops goes on into the one that runs through (by a depth, or core to core), and the
//! profile that lies along their edge.

use super::*;
use crate::app::kinds::modeller::element_props::JoinInto;
use bim_core::EdgePiece;
use bim_library::HatchKind;
use iced::widget::column;

/// How deep one is let into the other to begin with (metres).
const REBATE: f64 = 0.05;
/// The side of the profile along an edge to begin with (metres).
const POST: f64 = 0.1;

/// The layer of `p` that carries, by what `library` says of its materials: of the layers that are
/// no insulation, no board and no cavity the thickest, brickwork (a facing) after the others. The
/// one layer of an element without a build-up.
pub fn core_layer(library: &bim_library::Library, p: &PlanarDef) -> Option<u8> {
    let Some(b) = &p.build_up else { return Some(0) };
    let rank = |l: &bim_core::LayerDef| match library.material(&l.material).map(|m| m.hatch) {
        _ if l.cavity => None,
        Some(HatchKind::Insulation | HatchKind::Gypsum | HatchKind::Air) => None,
        Some(HatchKind::Brick) => Some(1),
        None | Some(HatchKind::Generic) => Some(2),
        Some(_) => Some(0),
    };
    let ranked = b.layers.iter().enumerate().filter_map(|(k, l)| Some((rank(l)?, l.thickness, k)));
    let best = ranked.min_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)))?;
    u8::try_from(best.2).ok()
}

#[easy_ext::ext(JoinEdgeExt)]
pub impl App {
    /// The planar element `id` is, for one of a join.
    fn planar_of(&self, id: ElementId) -> Option<&PlanarDef> {
        match &self.modeller.model.get(id)?.shape {
            Shape::Planar(p) => Some(p),
            _ => None,
        }
    }

    /// Lets the one that stops into the other in the selected join of two planar elements, or no
    /// longer; a gap goes with it. One step.
    fn set_join_into(&mut self, into: JoinInto) {
        let Some(Shape::Connection(c)) = self.defined().map(|e| e.shape.clone()) else { return };
        let cores = [c.primary, c.secondary].map(|id| self.planar_of(id).and_then(|p| core_layer(&self.library, p)));
        self.set_join_line(|line| {
            (line.rebate, line.core) = match (into, cores) {
                (JoinInto::Face, _) => (None, None),
                (JoinInto::Depth, _) => (Some(line.rebate.unwrap_or(REBATE)), None),
                (JoinInto::Core, [Some(a), Some(b)]) => (None, Some([a, b])),
                (JoinInto::Core, _) => return,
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
            a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(message), a11y::Role::Button, label)
        };
        let mut rows = column![].spacing(5);
        if c.finish() == bim_core::EdgeFinish::Square {
            let line = &c.line;
            rows = rows.push(text(l.text("Hoe diep het erin gaat", "How far it goes in")).size(12).color(p.text_secondary)).push(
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
            .push(text(l.text("Profiel langs de rand", "Profile along the edge")).size(12).color(p.text_secondary))
            .push(row![set(l.text("Geen profiel", "No profile"), !on, Message::JoinEdge(false)), set(l.text("Profiel", "Profile"), on, Message::JoinEdge(true))].spacing(6));
        match c.edge.as_ref().map(|e| &e.profile) {
            Some(ProfileDef::Rectangle { .. }) => rows = rows.push(field(l.text("Breedte (m)", "Width (m)"), F::EdgeWidth)).push(field(l.text("Hoogte (m)", "Height (m)"), F::EdgeHeight)),
            Some(other) => rows = rows.push(prop_row(p, l.text("Profiel", "Profile").to_string(), other.name())),
            None => {}
        }
        Some(rows.into())
    }
}
