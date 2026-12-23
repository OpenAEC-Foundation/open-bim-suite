//! Openings (sparingen) as elements of their own (see `bim_core::void`): what the properties show
//! of one and take typed, and the opening made for a door or a window, which follows it.

use crate::app::kinds::modeller::voids::VoidMessage;
use crate::app::{prop_row, App};
use crate::element_props::{field_row, number, ElementField};
use crate::ext::modeller::*;
use crate::app::Message;
use crate::theme::Palette;
use bim_core::{Element, ElementId, OpeningKind, PointDef, Refusal, Shape, VoidForm};
use glam::{DVec2, DVec3};
use iced::widget::{text, Column};
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;

/// The space an opening keeps around its door or window when none is given (metres).
pub const CLEARANCE: f64 = 0.01;

/// Whether `field` is one of an opening element alone.
pub fn is_void_field(field: ElementField) -> bool {
    matches!(field, ElementField::VoidSill | ElementField::VoidDraft | ElementField::VoidAngle | ElementField::VoidClearance)
}

/// Whether `e` is a door or a window.
fn is_frame(e: &Element) -> bool {
    matches!(e.shape, Shape::Point(PointDef { opening: Some(OpeningKind::Door | OpeningKind::Window), .. }))
}

/// Opening `e` with `field` at `v` (in what the field shows), its level at `floor`; `None` for a
/// value it cannot take.
fn with_field(e: &Element, field: ElementField, v: f64, floor: f64, grid: &bim_core::TileGrid) -> Option<Element> {
    let mut form = e.void_form()?;
    let Shape::Point(mut p) = e.shape_in_project(grid) else { return None };
    let thick = p.size.y;
    match field {
        ElementField::VoidSill => p.at.z = floor + v,
        ElementField::VoidDraft if v >= 0.0 => form.draft = v / 1000.0,
        ElementField::VoidAngle if (0.0..60.0).contains(&v) => form.draft = thick * v.to_radians().tan(),
        ElementField::VoidClearance if v >= 0.0 => form.clearance = v / 1000.0,
        _ => return None,
    }
    let mut changed = e.reshaped(grid, Shape::Point(p));
    changed.void = Some(form);
    Some(changed)
}

#[easy_ext::ext(VoidsExt)]
pub impl App {
    /// How high the level of `e` lies; 0 for one on no level.
    fn floor_of(&self, e: &Element) -> f64 {
        e.level.as_deref().and_then(|path| self.document.levels().iter().find(|l| l.path == path)).map_or(0.0, |l| l.elevation)
    }

    /// What `field` of opening `e` shows; `None` for another field or element.
    fn void_field_text(&self, e: &Element, field: ElementField) -> Option<String> {
        let form = e.void_form().filter(|_| is_void_field(field))?;
        let Shape::Point(p) = e.shape_in_project(&self.modeller.model.grid) else { return None };
        // whole millimetres, or with a decimal where there is one
        let mm = |v: f64| { let v = (v * 10_000.0).round() / 10.0; if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") } };
        Some(match field {
            ElementField::VoidSill => format!("{:.3}", p.at.z - self.floor_of(e)),
            ElementField::VoidDraft => mm(form.draft),
            ElementField::VoidAngle => format!("{:.1}", form.angle(p.size.y).to_degrees()),
            _ => mm(form.clearance),
        })
    }

    fn type_void_field(&mut self, e: &Element, field: ElementField, typed: &str) {
        let grid = self.modeller.model.grid;
        let floor = self.floor_of(e);
        if let Some(changed) = number(typed).and_then(|v| with_field(e, field, v, floor, &grid)).filter(|c| c != e) {
            self.change_element(changed);
        }
    }

    fn void_message(&mut self, message: VoidMessage) {
        match message {
            VoidMessage::Around => {
                let frames = self.selected_modelled();
                let s = self.modeller.placement.of(crate::ModelTool::Void);
                match self.voids_around(&frames, VoidForm { draft: s.depth, left: s.mirrored, clearance: CLEARANCE, around: None }) {
                    Ok(made) => {
                        self.modeller.refusal = None;
                        self.show_modelled();
                        self.sel.clear();
                        self.select_modelled_all(&made);
                    }
                    Err(refusal) => self.modeller.refusal = Some(refusal),
                }
            }
            VoidMessage::Select(id) => {
                self.sel.clear();
                self.select_modelled_all(&[id]);
            }
            VoidMessage::WideLeft(left) => self.change_void(|form| form.left = left),
            VoidMessage::LetGo => self.change_void(|form| form.around = None),
        }
    }

    /// The opening selected with another form.
    fn change_void(&mut self, change: impl FnOnce(&mut VoidForm)) {
        let Some(mut e) = self.defined().cloned() else { return };
        let Some(mut form) = e.void_form() else { return };
        change(&mut form);
        e.void = Some(form);
        self.change_element(e);
    }

    /// Makes an opening with `form` for each door and window of `frames` that has none, which
    /// follows it; the openings made. Nothing is made when one cannot be.
    fn voids_around(&mut self, frames: &[ElementId], form: VoidForm) -> Result<Vec<ElementId>, Refusal> {
        let name = crate::app::generated_language().text("Sparing", "Opening");
        let mut next = self.modeller.model.clone();
        let mut made = Vec::new();
        for id in frames {
            let Some(frame) = next.get(*id).filter(|e| is_frame(e)).cloned() else { continue };
            if next.void_around(*id).is_some() { continue }
            let Shape::Point(p) = frame.shape_in_project(&next.grid) else { continue };
            let number = next.iter().filter(|e| e.void_form().is_some()).count() + 1;
            // (its place and its size are those of the frame: see `Model::fit_voids`)
            let mut void = Element::in_project(&next.grid, format!("{name} {number}"), frame.level.clone(), Shape::Point(PointDef { opening: Some(OpeningKind::Void), mirrored: false, ..p }));
            void.void = Some(VoidForm { around: Some(*id), ..form });
            made.push(next.add(void)?);
        }
        if made.is_empty() { return Err(Refusal::Missing) }
        next.fit_voids();
        self.modeller.model = next;
        Ok(made)
    }

    /// The rows of opening `e`.
    fn void_rows<'a>(&self, e: & Element, mut rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        use ElementField as F;
        let Some(form) = e.void_form() else { return rows };
        let field = |label: &str, f: F| field_row(p, label, self.element_field_text(e, f), f);
        let press = |label: &'static str, message: VoidMessage| button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Void(message));
        let frame = form.around.and_then(|id| self.modeller.model.get(id));
        let sizes = [(l.text("Breedte (m)", "Width (m)"), F::Width), (l.text("Hoogte (m)", "Height (m)"), F::Height), (l.text("Borstwering (m)", "Sill (m)"), F::VoidSill)];
        for (label, f) in sizes {
            // around a door or a window it has the sizes that gives
            rows = rows.push(if frame.is_some() { crate::element_props::given_row(p, label, self.element_field_text(e, f)) } else { field(label, f) });
        }
        if let Shape::Point(point) = &e.shape {
            rows = rows.push(crate::element_props::given_row(p, l.text("Lengte door de wand (m)", "Length through the wall (m)"), format!("{:.4}", point.size.y)));
        }
        rows = rows
            .push(field(l.text("Lossing (mm)", "Draft (mm)"), F::VoidDraft))
            .push(field(l.text("Lossing (°)", "Draft (°)"), F::VoidAngle));
        let mut sides = iced::widget::Row::new().spacing(4);
        for (left, name) in [(false, l.text("Buiten", "Outside")), (true, l.text("Binnen", "Inside"))] {
            let on = form.left == left;
            sides = sides.push(button(text(name).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Void(VoidMessage::WideLeft(left))));
        }
        rows = rows.push(prop_row(p, l.text("Wijde kant", "Wide side").into(), String::new())).push(sides);
        if let Some(frame) = frame {
            rows = rows
                .push(field(l.text("Stelruimte (mm)", "Clearance (mm)"), F::VoidClearance))
                .push(prop_row(p, l.text("Volgt", "Follows").into(), frame.name.clone()))
                .push(press(l.text("Kozijn selecteren", "Select the frame"), VoidMessage::Select(frame.id)))
                .push(press(l.text("Losmaken van het kozijn", "Let go of the frame"), VoidMessage::LetGo));
        }
        rows
    }

    /// For a door or a window: the opening made for it, or the button that makes one.
    fn frame_void_row<'a>(&self, e: & Element, rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        if !is_frame(e) { return rows }
        let (label, message) = match self.modeller.model.void_around(e.id) {
            Some(id) => (l.text("Sparing selecteren", "Select the opening"), VoidMessage::Select(id)),
            None => (l.text("Sparing maken", "Make an opening"), VoidMessage::Around),
        };
        rows.push(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Void(message)))
    }

    /// An opening in wall `wall`, the middle of its foot `along` from the start of the wall and
    /// `sill` above its base.
    fn void_in(&mut self, wall: ElementId, along: f64, sill: f64, width: f64, height: f64, form: VoidForm) -> Result<ElementId, Refusal> {
        let grid = self.modeller.model.grid;
        let host = self.modeller.model.get(wall).ok_or(Refusal::Missing)?;
        let (start, end, base, thick) = match host.shape_in_project(&grid) {
            Shape::Planar(p) => match p.form {
                bim_core::element::PlanarForm::Wall { start, end, base, .. } => (start, end, base, p.total_thickness()),
                _ => return Err(Refusal::NotTouching),
            },
            Shape::System(s) if !s.lies() => (s.start, s.end, s.base, s.member.max_element()),
            _ => return Err(Refusal::NotTouching),
        };
        let run: DVec2 = (end - start).try_normalize().ok_or(Refusal::ZeroLength)?;
        let number = self.modeller.model.iter().filter(|e| e.void_form().is_some()).count() + 1;
        let shape = Shape::Point(PointDef { at: (start + run * along).extend(base + sill), rotation: run.y.atan2(run.x), size: DVec3::new(width, thick, height), opening: Some(OpeningKind::Void), mirrored: false, role: Default::default() });
        let mut e = Element::in_project(&grid, format!("{} {number}", crate::app::generated_language().text("Sparing", "Opening")), host.level.clone(), shape);
        e.void = Some(form);
        self.modeller.model.add(e)
    }
}
