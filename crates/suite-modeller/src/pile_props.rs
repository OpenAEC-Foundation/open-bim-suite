//! The pile and driving-zone rows of the Definition section: a pile's type, its head and tip level on the basis
//! the project shows levels on, and the cone resistance profile it is designed on, typed in.
//!
//! A level is typed against the project zero or against NAP, as the field says; against NAP it
//! goes through the kernel's own conversion. A value is used as soon as it is a number the
//! kernel accepts; a driving zone's values the same, and the piles locked to it follow; until then the field keeps what was typed and the view's banner says why.

use crate::element_props::{field_row, number, ElementField, LevelDatum};
use crate::ext::modeller::*;
use crate::app::{prop_row, App, Message};
use crate::theme::Palette;
use bim_core::{nap, Element, ElementId, LevelBasis};
use iced::widget::{checkbox, column, row, text};
use openaec_ui::design::a11y::menu::pick_list;
use iced::Element as Widget;
use iced::{Center, Length};
use openaec_ui::design::a11y;
use openaec_ui::Language;

/// A zone to choose for a pile: none, or a driving zone by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ZoneChoice(Option<ElementId>, String);

impl std::fmt::Display for ZoneChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// Whether `field` is one of a pile's.
pub fn is_pile_field(field: ElementField) -> bool {
    matches!(field, ElementField::PileKind | ElementField::PileCone | ElementField::PileHead(_) | ElementField::PileTip(_))
}

/// Whether `field` is one of a driving zone's.
pub fn is_zone_field(field: ElementField) -> bool {
    matches!(field, ElementField::ZoneHead(_) | ElementField::ZoneTip(_) | ElementField::ZoneCone)
}

#[easy_ext::ext(PilePropsExt)]
pub impl App {
    /// Where the project zero lies above NAP, when the project says.
    fn zero_above_nap(&self) -> Option<f64> {
        self.document.reference_height().filter(|z| z.is_finite())
    }

    /// What levels are shown and typed against: the zero, NAP, or both; the zero alone when the
    /// project does not say where it lies against NAP.
    fn level_datums(&self) -> Vec<LevelDatum> {
        match (self.zero_above_nap(), self.document.level_basis()) {
            (Some(_), LevelBasis::Nap) => vec![LevelDatum::Nap],
            (Some(_), LevelBasis::Both) => vec![LevelDatum::Zero, LevelDatum::Nap],
            _ => vec![LevelDatum::Zero],
        }
    }

    /// A level (metres against the project zero) as the field of `datum` shows it.
    fn level_text(&self, level: f64, datum: LevelDatum) -> String {
        match (datum, self.zero_above_nap()) {
            (LevelDatum::Nap, Some(zero)) => nap::signed(nap::nap_height(level, zero)),
            _ => nap::signed(level),
        }
    }

    /// What a pile's field shows; none for another field.
    fn pile_field_text(&self, e: &Element, field: ElementField) -> Option<String> {
        if !is_pile_field(field) {
            return None;
        }
        let values = self.modeller.model.pile_values(e.id)?;
        Some(match field {
            ElementField::PileKind => values.kind.unwrap_or_default(),
            ElementField::PileCone => values.cone_resistance.unwrap_or_default(),
            ElementField::PileHead(datum) => self.level_text(values.levels.head, datum),
            ElementField::PileTip(datum) => self.level_text(values.levels.tip, datum),
            _ => return None,
        })
    }

    /// What a driving zone's field shows; none for another field.
    fn zone_field_text(&self, e: &Element, field: ElementField) -> Option<String> {
        if !is_zone_field(field) {
            return None;
        }
        let zone = e.zone.as_ref()?;
        Some(match field {
            ElementField::ZoneHead(datum) => zone.driving_level.map(|v| self.level_text(v, datum)).unwrap_or_default(),
            ElementField::ZoneTip(datum) => zone.tip_level.map(|v| self.level_text(v, datum)).unwrap_or_default(),
            ElementField::ZoneCone => zone.cone_resistance.clone().unwrap_or_default(),
            _ => return None,
        })
    }

    /// Takes what is typed in a field of driving zone `e`: a number is the level, nothing is
    /// no level (the zone gives none), a half-typed number waits. The piles locked to the zone
    /// follow its values.
    fn type_zone_field(&mut self, e: &Element, field: ElementField, typed: &str) {
        let Some(mut values) = e.zone.clone() else { return };
        let level = |datum: LevelDatum, typed: &str| -> Option<Option<f64>> {
            if typed.trim().is_empty() {
                return Some(None);
            }
            let v = number(typed)?;
            Some(Some(match (datum, self.zero_above_nap()) {
                (LevelDatum::Nap, Some(zero)) => nap::peil_height(v, zero),
                _ => v,
            }))
        };
        match field {
            ElementField::ZoneHead(datum) => match level(datum, typed) {
                Some(v) => values.driving_level = v,
                None => return,
            },
            ElementField::ZoneTip(datum) => match level(datum, typed) {
                Some(v) => values.tip_level = v,
                None => return,
            },
            ElementField::ZoneCone => values.cone_resistance = Some(typed.trim().to_string()).filter(|t| !t.is_empty()),
            _ => return,
        }
        if e.zone.as_ref() == Some(&values) {
            return;
        }
        match self.modeller.model.set_zone_values(e.id, values) {
            Ok(followed) => {
                self.joins_follow(&followed.into_iter().chain([e.id]).collect::<Vec<_>>());
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Takes what is typed in a field of pile `e`; false when `field` is not a pile's.
    fn type_pile_field(&mut self, e: &Element, field: ElementField, typed: &str) -> bool {
        if !is_pile_field(field) {
            return false;
        }
        // what a zone gives a pile locked to it is the zone's to change
        let (head, tip, cone) = self.zone_gives(e.id);
        if matches!(field, ElementField::PileHead(_)) && head || matches!(field, ElementField::PileTip(_)) && tip || field == ElementField::PileCone && cone {
            return true;
        }
        let text = Some(typed.trim().to_string()).filter(|t| !t.is_empty());
        let mut changed = e.clone();
        match field {
            ElementField::PileKind => changed.kind_data.pile_data_mut().kind = text,
            ElementField::PileCone => changed.kind_data.pile_data_mut().cone_resistance = text,
            _ => return self.type_pile_level(e, field, typed),
        }
        if changed != *e {
            self.change_element(changed);
        }
        true
    }

    /// Which of its head level, tip level and cone resistance profile the driving zone pile `id`
    /// is locked to gives it; none when it is not locked to one.
    fn zone_gives(&self, id: ElementId) -> (bool, bool, bool) {
        let values = self.modeller.model.pile_values(id).and_then(|v| v.zone).filter(|link| link.locked);
        match values.and_then(|link| self.modeller.model.get(link.zone)).and_then(|z| z.zone.as_ref()) {
            Some(z) => (z.driving_level.is_some(), z.tip_level.is_some(), z.cone_resistance.is_some()),
            None => (false, false, false),
        }
    }

    /// The zones a pile can be given, with none first.
    fn pile_zone_choices(&self, l: Language) -> Vec<(Option<ElementId>, String)> {
        let zones = self.modeller.model.iter().filter(|e| e.is_zone()).map(|e| (Some(e.id), e.name.clone()));
        std::iter::once((None, l.text("Geen", "None").to_string())).chain(zones).collect()
    }

    /// Puts the selected pile in a driving zone, or takes it out of its zone (it keeps its
    /// values). It stays locked, or not, as it was.
    fn set_pile_zone(&mut self, zone: Option<ElementId>) {
        let Some(e) = self.defined().filter(|e| e.is_pile()).cloned() else { return };
        self.modeller.refusal = None;
        let locked = self.modeller.model.pile_values(e.id).and_then(|v| v.zone).is_some_and(|link| link.locked);
        let result = match zone {
            Some(zone) => self.modeller.model.assign_to_zone(e.id, zone, locked),
            None => self.modeller.model.leave_zone(e.id),
        };
        self.piles_changed(&[e.id], result);
    }

    /// Locks the selected pile to its zone, or lets it go: locked, it takes the zone's values
    /// at once. A pile with no zone has nothing to lock to.
    fn lock_pile_to_zone(&mut self, locked: bool) {
        let Some(e) = self.defined().filter(|e| e.is_pile()).cloned() else { return };
        self.modeller.refusal = None;
        if self.modeller.model.pile_values(e.id).and_then(|v| v.zone).is_none() {
            return;
        }
        let result = self.modeller.model.lock_to_zone(e.id, locked);
        self.piles_changed(&[e.id], result);
    }

    /// Whether the selection is piles and one driving zone: what the Assign to zone button needs.
    fn can_assign_to_zone(&self) -> bool {
        let (piles, zones) = self.piles_and_zone_selected();
        !piles.is_empty() && zones.len() == 1
    }

    /// The piles and the driving zones among the modelled elements selected.
    fn piles_and_zone_selected(&self) -> (Vec<ElementId>, Vec<ElementId>) {
        let selected: Vec<&Element> = self.selected_modelled().into_iter().filter_map(|id| self.modeller.model.get(id)).collect();
        (selected.iter().filter(|e| e.is_pile()).map(|e| e.id).collect(), selected.iter().filter(|e| e.is_zone()).map(|e| e.id).collect())
    }

    /// Assigns the selected piles to the driving zone selected with them; each stays locked, or
    /// not, as it was. Nothing happens without piles and exactly one zone.
    fn assign_selected_to_zone(&mut self) {
        let (piles, zones) = self.piles_and_zone_selected();
        let [zone] = zones[..] else { return };
        self.modeller.refusal = None;
        for &pile in &piles {
            let locked = self.modeller.model.pile_values(pile).and_then(|v| v.zone).is_some_and(|link| link.locked);
            if let Err(refusal) = self.modeller.model.assign_to_zone(pile, zone, locked) {
                self.modeller.refusal = Some(refusal);
                break;
            }
        }
        self.piles_changed(&piles, Ok(()));
    }

    /// Shows what a change to piles made, or why the kernel refused it.
    fn piles_changed(&mut self, ids: &[ElementId], result: Result<(), bim_core::Refusal>) {
        match result {
            Ok(()) => {
                // what was selected stays selected
                let selected = self.selected_modelled();
                self.joins_follow(ids);
                self.show_modelled();
                self.select_modelled_all(&selected);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// A pile's head or tip level typed: used when it is a number and the kernel can make the
    /// pile with it (its head above its tip).
    fn type_pile_level(&mut self, e: &Element, field: ElementField, typed: &str) -> bool {
        let Some(typed) = number(typed) else { return true };
        let Some(now) = self.modeller.model.pile_values(e.id).map(|v| v.levels) else { return true };
        let (datum, head) = match field {
            ElementField::PileHead(d) => (d, true),
            ElementField::PileTip(d) => (d, false),
            _ => return false,
        };
        let model = &mut self.modeller.model;
        let result = match (datum, self.document.reference_height().filter(|z| z.is_finite())) {
            (LevelDatum::Nap, Some(zero)) => {
                let (h, t) = (nap::nap_height(now.head, zero), nap::nap_height(now.tip, zero));
                let (h, t) = if head { (typed, t) } else { (h, typed) };
                model.set_pile_levels_nap(e.id, h, t, zero)
            }
            _ => {
                let (h, t) = if head { (typed, now.tip) } else { (now.head, typed) };
                model.set_pile_levels(e.id, h, t)
            }
        };
        match result {
            Ok(()) => {
                self.joins_follow(&[e.id]);
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        true
    }

    /// The rows of a pile: its type, head and tip level on the basis the project shows, and its
    /// cone resistance profile. None for what is not a pile.
    fn pile_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        use ElementField as F;
        let values = self.modeller.model.pile_values(e.id).filter(|_| e.is_pile())?;
        let field = |label: &str, f: F| field_row(p, label, self.element_field_text(e, f), f);
        let mut rows = column![field(l.text("Paaltype", "Pile type"), F::PileKind)].spacing(5);
        // its zone, and whether it takes the zone's values
        let choices: Vec<ZoneChoice> = self.pile_zone_choices(l).into_iter().map(|(id, name)| ZoneChoice(id, name)).collect();
        let picked = choices.iter().find(|c| c.0 == values.zone.map(|link| link.zone)).cloned();
        rows = rows.push(
            row![
                text(l.text("Heizone", "Driving zone")).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                pick_list(choices, picked, |c: ZoneChoice| Message::PileZone(c.0)).text_size(12).padding([2, 6]).width(Length::FillPortion(3)),
            ]
            .spacing(8)
            .align_y(Center),
        );
        let (locked, label) = (values.zone.is_some_and(|link| link.locked), l.text("Vergrendeld aan zone", "Locked to zone"));
        let lock = checkbox(locked).label(label).size(14).text_size(12);
        let lock = if values.zone.is_some() { lock.on_toggle(Message::PileLock) } else { lock };
        rows = rows.push(a11y::node(lock, a11y::Node::new(a11y::Role::CheckBox, label).checked(locked)));
        // what the zone gives a locked pile is shown, not typed
        let (head_given, tip_given, cone_given) = self.zone_gives(e.id);
        let value = |label: &str, f: F, given: bool| if given { prop_row(p, label.to_string(), self.element_field_text(e, f)) } else { field(label, f) };
        for datum in self.level_datums() {
            let (head, tip) = match datum {
                LevelDatum::Zero => (l.text("Paalkopniveau (m)", "Head level (m)"), l.text("Paalpuntniveau (m)", "Tip level (m)")),
                LevelDatum::Nap => (l.text("Paalkopniveau (m NAP)", "Head level (m NAP)"), l.text("Paalpuntniveau (m NAP)", "Tip level (m NAP)")),
            };
            rows = rows.push(value(head, F::PileHead(datum), head_given)).push(value(tip, F::PileTip(datum), tip_given));
        }
        rows = rows.push(crate::element_props::given_row(p, l.text("Paallengte (m)", "Pile length (m)"), format!("{:.4}", values.levels.length())));
        rows = rows.push(value(l.text("Conusweerstand (sondering)", "Cone resistance (sounding)"), F::PileCone, cone_given));
        if head_given || tip_given || cone_given {
            rows = rows.push(text(l.text("Vergrendeld aan de zone: deze waarde komt van de zone.", "Locked to the zone: this value comes from the zone.")).size(11).color(p.text_secondary));
        }
        Some(rows.into())
    }
}

#[easy_ext::ext(ZonePropsExt)]
pub impl App {
    /// The rows of a driving zone: its driving level and tip level on the basis the project
    /// shows, its cone resistance profile, and how many piles it has and how many of them are
    /// locked to it. None for what is not a zone.
    fn zone_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        use ElementField as F;
        if !e.is_zone() {
            return None;
        }
        let field = |label: &str, f: F| field_row(p, label, self.element_field_text(e, f), f);
        let mut rows = column![].spacing(5);
        for datum in self.level_datums() {
            let (head, tip) = match datum {
                LevelDatum::Zero => (l.text("Kopniveau (m)", "Driving level (m)"), l.text("Paalpuntniveau (m)", "Tip level (m)")),
                LevelDatum::Nap => (l.text("Kopniveau (m NAP)", "Driving level (m NAP)"), l.text("Paalpuntniveau (m NAP)", "Tip level (m NAP)")),
            };
            rows = rows.push(field(head, F::ZoneHead(datum))).push(field(tip, F::ZoneTip(datum)));
        }
        rows = rows.push(field(l.text("Conusweerstand (sondering)", "Cone resistance (sounding)"), F::ZoneCone));
        let piles = self.modeller.model.piles_of_zone(e.id);
        rows = rows
            .push(prop_row(p, l.text("Palen in zone", "Piles in zone").to_string(), piles.len().to_string()))
            .push(prop_row(p, l.text("Vergrendelde palen", "Locked piles").to_string(), piles.iter().filter(|(_, locked)| *locked).count().to_string()));
        Some(rows.into())
    }
}
