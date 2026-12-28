//! The fire stop of a sleeve or an opening (see `bim_core::fire_stop`): what the properties show of
//! it and take typed. Its material comes from the library; how long it holds is what is typed.

use crate::app::kinds::modeller::voids::VoidMessage;
use crate::app::{App, Message};
use crate::element_props::{field_row, number, ElementField};
use crate::ext::modeller::*;
use crate::placement::Choice;
use crate::theme::Palette;
use bim_core::fire_stop::FireStop;
use bim_core::{Element, Shape};
use glam::DVec3;
use iced::widget::Column;
use openaec_ui::Language;

/// How far the room made anew for a run may lie from the one it replaces and keep its fire stop
/// (metres).
const SAME: f64 = 1.0;

#[easy_ext::ext(StoppingExt)]
pub impl App {
    /// What `field` of the fire stop in `e` shows; `None` for another field, or without one.
    fn stop_field_text(&self, e: &Element, field: ElementField) -> Option<String> {
        let stop = e.fire_stop.as_deref()?;
        match field {
            ElementField::StopDepth => Some(stop.depth.map_or(String::new(), crate::document::short_mm)),
            ElementField::StopRating => Some(stop.rating.clone().unwrap_or_default()),
            _ => None,
        }
    }

    fn type_stop_field(&mut self, e: &Element, field: ElementField, typed: &str) {
        let mut changed = e.clone();
        let Some(stop) = changed.fire_stop.as_deref_mut() else { return };
        let typed = typed.trim();
        match field {
            ElementField::StopRating => stop.rating = Some(typed.to_string()).filter(|t| !t.is_empty()),
            _ if typed.is_empty() => stop.depth = None,
            _ => match number(typed).filter(|mm| *mm >= 1.0) {
                Some(mm) => stop.depth = Some(mm / 1000.0),
                None => return,
            },
        }
        if changed != *e {
            self.change_element(changed);
        }
    }

    /// Closes every sleeve and opening selected with a fire stop of `material`, or takes it out of
    /// them; one step.
    fn set_stop(&mut self, material: Option<String>) {
        let selected = self.selected_modelled();
        let changed: Vec<Element> = selected
            .iter()
            .filter_map(|id| self.modeller.model.get(*id))
            .filter(|e| e.takes_stop() && e.fire_stop.as_ref().map(|s| &s.material) != material.as_ref())
            .map(|e| {
                let mut e = e.clone();
                e.fire_stop = material.clone().map(|material| Box::new(FireStop { material, ..e.fire_stop.as_deref().cloned().unwrap_or_default() }));
                e
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled_all(&selected);
            }
            Err(why) => self.modeller.refusal = Some(why),
        }
    }

    /// The fire stops of `rooms`, each with where it is (project coordinates).
    fn stops_of(&self, rooms: &[bim_core::ElementId]) -> Vec<(DVec3, Box<FireStop>)> {
        let model = &self.modeller.model;
        rooms
            .iter()
            .filter_map(|id| model.get(*id))
            .filter_map(|e| match e.shape_in_project(&model.grid) {
                Shape::Point(p) => Some((p.at, e.fire_stop.clone()?)),
                _ => None,
            })
            .collect()
    }

    /// Gives room `id`, made at `at` in place of one of those `stops` are of, the fire stop that had.
    fn keep_stop(&mut self, id: bim_core::ElementId, at: DVec3, stops: &[(DVec3, Box<FireStop>)]) {
        let was = stops.iter().filter(|(q, _)| q.distance(at) < SAME).min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)));
        let (Some((_, stop)), Some(e)) = (was, self.modeller.model.get(id)) else { return };
        let stopped = Element { fire_stop: Some(stop.clone()), ..e.clone() };
        if let Err(why) = self.modeller.model.edit_connected(vec![stopped], &[]) {
            self.modeller.refusal = Some(why);
        }
    }

    /// The rows of the fire stop of `e`, a sleeve or an opening.
    fn stop_rows<'a>(&self, e: &Element, rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        if !e.takes_stop() {
            return rows;
        }
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let none = Choice { id: None, name: l.text("Geen", "None").to_string() };
        let mut options = vec![none.clone()];
        options.extend(self.library.materials.iter().map(|m| Choice { id: Some(m.key.clone()), name: m.name(lang).to_string() }));
        let stop = e.fire_stop.as_deref();
        let now = stop.map_or(none, |s| {
            options.iter().find(|c| c.id.as_deref() == Some(&s.material)).cloned().unwrap_or_else(|| Choice { id: Some(s.material.clone()), name: s.material.clone() })
        });
        let rows = rows.push(openaec_ui::design::widgets::select_row(p.look, l.text("Brandwerende afdichting", "Fire stopping"), options, Some(now), |c: Choice| Message::Void(VoidMessage::Stop(c.id))));
        if stop.is_none() {
            return rows;
        }
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        rows.push(field(l.text("Diepte per zijde (mm), leeg: geheel", "Depth from each face (mm), empty: all"), ElementField::StopDepth))
            .push(field(l.text("Brandwerendheid", "Fire rating"), ElementField::StopRating))
    }
}
