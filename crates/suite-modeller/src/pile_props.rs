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
use bim_core::{nap, Element, LevelBasis};
use iced::widget::column;
use iced::Element as Widget;
use openaec_ui::Language;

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
        let text = Some(typed.trim().to_string()).filter(|t| !t.is_empty());
        let mut changed = e.clone();
        match field {
            ElementField::PileKind => changed.pile.get_or_insert_with(Default::default).kind = text,
            ElementField::PileCone => changed.pile.get_or_insert_with(Default::default).cone_resistance = text,
            _ => return self.type_pile_level(e, field, typed),
        }
        if changed != *e {
            self.change_element(changed);
        }
        true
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
    fn pile_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'_, Message>> {
        use ElementField as F;
        let values = self.modeller.model.pile_values(e.id).filter(|_| e.is_pile())?;
        let field = |label: &str, f: F| field_row(p, label, self.element_field_text(e, f), f);
        let mut rows = column![field(l.text("Paaltype", "Pile type"), F::PileKind)].spacing(5);
        for datum in self.level_datums() {
            let (head, tip) = match datum {
                LevelDatum::Zero => (l.text("Paalkopniveau (m)", "Head level (m)"), l.text("Paalpuntniveau (m)", "Tip level (m)")),
                LevelDatum::Nap => (l.text("Paalkopniveau (m NAP)", "Head level (m NAP)"), l.text("Paalpuntniveau (m NAP)", "Tip level (m NAP)")),
            };
            rows = rows.push(field(head, F::PileHead(datum))).push(field(tip, F::PileTip(datum)));
        }
        rows = rows.push(prop_row(p, l.text("Paallengte (m)", "Pile length (m)").to_string(), format!("{:.3}", values.levels.length())));
        rows = rows.push(field(l.text("Conusweerstand (sondering)", "Cone resistance (sounding)"), F::PileCone));
        Some(rows.into())
    }
}

#[easy_ext::ext(ZonePropsExt)]
pub impl App {
    /// The rows of a driving zone: its driving level and tip level on the basis the project
    /// shows, its cone resistance profile, and how many piles it has and how many of them are
    /// locked to it. None for what is not a zone.
    fn zone_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'_, Message>> {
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
