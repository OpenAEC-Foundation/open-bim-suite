//! A floor or a flat roof that falls to drains (see [`bim_core::surface::Falls`]): drains placed
//! with a click, the fall typed, and whether the underside falls along.

use crate::app::kinds::modeller::falls::FallMessage;
use crate::app::{App, Message};
use crate::element_props::number;
use crate::ext::modeller::*;
use crate::theme::Palette;
use crate::ModelTool;
use bim_core::surface::{Falls, Surface};
use bim_core::{Element, ElementId, PlanarDef, PlanarForm, Shape};
use glam::DVec2;
use iced::widget::{checkbox, column, row, text, text_input};
use iced::{Center, Element as Widget, Length};
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;

/// The fall a slab begins with (metres per metre), to be typed over.
const FALL: f64 = 0.016;

/// The slab an element is that can fall to drains: the first point of its outline and its top, in
/// project coordinates.
fn drained(e: &Element, grid: &bim_core::TileGrid) -> Option<(DVec2, f64)> {
    if !crate::voids::is_level_slab(e) || e.zone.is_some() || e.surface.as_ref().is_some_and(|s| !s.regions.is_empty() || s.base != Default::default()) {
        return None;
    }
    let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) = e.shape_in_project(grid) else { return None };
    Some((*outline.first()?, top))
}

/// What the falls of a slab are among its properties.
pub fn properties(e: &Element) -> Vec<(&'static str, String)> {
    let Some(falls) = e.surface.as_ref().and_then(|s| s.falls.as_ref()).filter(|f| !f.drains.is_empty()) else { return Vec::new() };
    vec![("Fall", format!("{} %", percent(falls.fall))), ("Drains", falls.drains.len().to_string())]
}

fn percent(fall: f64) -> String {
    let v = (fall * 1e4).round() / 100.0;
    format!("{v}")
}

#[easy_ext::ext(FallsExt)]
pub impl App {
    fn falls_update(&mut self, message: FallMessage) {
        use FallMessage as M;
        if let M::Typed(typed) = message {
            self.modeller.fall_typed = Some(typed);
            return;
        }
        let typed = self.modeller.fall_typed.take();
        let typed = typed.and_then(|t| number(t.trim().trim_end_matches('%'))).filter(|v| *v > 0.0 && *v < 100.0);
        let Some(id) = self.defined().filter(|e| drained(e, &self.modeller.model.grid).is_some()).map(|e| e.id) else { return };
        if let Some(fall) = typed {
            self.change_falls(id, |f| f.fall = fall / 100.0);
        }
        match message {
            M::Place => {
                let on = self.modeller.draining.is_none();
                self.set_model_tool(None);
                if on {
                    self.set_model_tool(Some((ModelTool::Void, "Drain")));
                    self.modeller.draining = self.modeller.tool.map(|_| id);
                }
            }
            M::Remove(k) => self.change_falls(id, |f| {
                if k < f.drains.len() {
                    f.drains.remove(k);
                }
            }),
            M::Even(on) => self.change_falls(id, |f| f.even = on),
            M::Apply | M::Typed(_) => {}
        }
    }

    /// Changes how slab `id` falls: one step.
    fn change_falls(&mut self, id: ElementId, change: impl FnOnce(&mut Falls)) {
        let Some(mut e) = self.modeller.model.get(id).cloned() else { return };
        let mut falls = e.surface.take().and_then(|s| s.falls).unwrap_or(Falls { fall: FALL, ..Default::default() });
        change(&mut falls);
        e.surface = (!falls.drains.is_empty()).then(|| Box::new(Surface { falls: Some(falls), ..Default::default() }));
        if self.modeller.model.get(id) == Some(&e) {
            return;
        }
        match self.modeller.model.edit_connected(vec![e], &[]) {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// A click while drains are placed: one more in slab `id`, there. The next click places the
    /// next.
    fn place_drain(&mut self, id: ElementId, x: f32, y: f32, width: f32, height: f32) {
        let grid = self.modeller.model.grid;
        let Some((origin, top)) = self.modeller.model.get(id).and_then(|e| drained(e, &grid)) else { return };
        let Some(p) = self.plane_point(x, y, width, height, top) else { return };
        let p = self.snapped(p, x, y, width, height).truncate();
        let at = DVec2::new((p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3) - origin;
        self.change_falls(id, |f| f.drains.push(at));
    }

    /// The drains of the slab selected.
    fn fall_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        drained(e, &self.modeller.model.grid)?;
        let send = Message::Falls;
        let falls = e.surface.as_ref().and_then(|s| s.falls.clone()).unwrap_or(Falls { fall: FALL, ..Default::default() });
        let press = move |label: String, on: bool, message: FallMessage| button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(send(message));
        let placing = self.modeller.draining.is_some();
        let place = if placing { l.text("Klik waar de put komt", "Click where the drain goes") } else { l.text("+ Put", "+ Drain") };
        let mut rows = column![row![text(l.text("Afschot naar putten", "Falls to drains")).size(12).color(p.text_secondary).width(Length::Fill), press(place.into(), placing, FallMessage::Place)].spacing(8).align_y(Center)].spacing(5);
        if falls.drains.is_empty() {
            return Some(rows.into());
        }
        let label = l.text("Afschot (%)", "Fall (%)");
        let shown = self.modeller.fall_typed.clone().unwrap_or_else(|| percent(falls.fall));
        let input = crate::app::common::view_props::said_field(text_input(label, &shown).on_input(move |t| send(FallMessage::Typed(t))).on_submit(send(FallMessage::Apply)).size(12).padding([2, 6]), label, &shown);
        rows = rows.push(row![text(label).size(12).color(p.text_secondary).width(Length::FillPortion(2)), iced::widget::container(input).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        rows = rows.push(checkbox(!falls.even).label(l.text("Onderkant vlak", "Level underside")).on_toggle(move |on| send(FallMessage::Even(!on))).size(14).text_size(12));
        for (k, at) in falls.drains.iter().enumerate() {
            let says = format!("{} {} · {:.3}, {:.3} m", l.text("Put", "Drain"), k + 1, at.x, at.y);
            rows = rows.push(row![text(says).size(12).color(p.text).width(Length::Fill), press("×".into(), false, FallMessage::Remove(k))].spacing(4).align_y(Center));
        }
        Some(rows.into())
    }
}
