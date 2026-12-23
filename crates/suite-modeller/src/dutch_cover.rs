//! The extension for the Netherlands in the Modeller: the concrete cover of a slab or a wall by
//! the exposure class of its faces (`bim_nl::cover`). A face that names a class is told the
//! cover that asks, with the concrete, the bars and the conditions of the project as they are;
//! a cover under it is said, and can be taken over. Nothing of it shows while the extension is
//! switched off; the classes named stay with the element.

use crate::app::{App, Message};
use crate::element_props::shown_cover;
use bim_core::reinforcement::CoverFace;
use bim_core::Element;
use bim_nl::cover::{asked, Asked, Conditions, CLASSES};
use openaec_ui::Language;

/// The name of a face in the properties.
fn face_name(face: CoverFace, wall: bool, l: Language) -> String {
    match (face, wall) {
        (CoverFace::Top, false) => l.text("Boven", "Top").into(),
        (CoverFace::Top, true) => l.text("Rechts", "Right").into(),
        (CoverFace::Bottom, false) => l.text("Onder", "Bottom").into(),
        (CoverFace::Bottom, true) => l.text("Links", "Left").into(),
        (CoverFace::Sides, _) => l.text("Zijkant", "Sides").into(),
        (CoverFace::Side(k), _) => format!("{} {}", l.text("Zijde", "Side"), k + 1),
    }
}

#[easy_ext::ext(DutchCoverExt)]
pub impl App {
    /// The cover the Dutch rules ask of `face` of slab or wall `e` in exposure class `class`:
    /// with the concrete of the element (else of the project) and the bars that lie there.
    fn dutch_cover(&self, e: &Element, face: CoverFace, class: &str) -> Option<Asked> {
        let rules = self.document.bar_rules().in_concrete(e.grade.as_deref());
        let (below, above) = e.nets.map_or((0.0, 0.0), |n| (n.bottom.diameter, n.top.map_or(0.0, |t| t.diameter)));
        // (area reinforcement may have thicker bars)
        let thickest = |start: f64, net: fn(&bim_core::reinforcement::BarArea) -> Option<bim_core::reinforcement::Net>| e.bar_areas.iter().filter(|a| a.cover.is_none()).filter_map(net).map(|n| n.diameter).fold(start, f64::max);
        let (below, above) = (thickest(below, |a| a.bottom), thickest(above, |a| a.top));
        let diameter = match face {
            CoverFace::Top => above,
            CoverFace::Bottom => below,
            CoverFace::Sides | CoverFace::Side(_) => above.max(below),
        };
        asked(class, diameter, &Conditions { life: rules.life, fck: rules.fck, plate: rules.plate, controlled: rules.controlled })
    }

    /// The faces of `e` that name an exposure class: the class, the cover that asks, and
    /// whether the face has less.
    fn dutch_covers(&self, e: &Element) -> Vec<(CoverFace, String, Asked, bool)> {
        let cover = shown_cover(e);
        let own = e.nets.and_then(|n| n.cover).filter(|_| e.cover.is_some());
        cover
            .classes
            .iter()
            .filter_map(|(face, class)| {
                let asked = self.dutch_cover(e, *face, class)?;
                // (nets with a cover of their own lie at that)
                let has = own.unwrap_or_else(|| cover.at(*face));
                Some((*face, class.clone(), asked, has * 1000.0 < asked.nominal - 1e-6))
            })
            .collect()
    }

    /// Every face of the selected slab or wall that names an exposure class gets the cover that
    /// asks; the nets lie inside that again.
    fn take_dutch_covers(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let found = self.dutch_covers(&e);
        self.modeller.typing = None;
        let mut free = e.clone();
        if let Some(nets) = free.nets.as_mut().filter(|_| e.cover.is_some()) {
            nets.cover = None;
        }
        crate::element_props::ElementPropsExt::change_cover(self, &free, |c| {
            for (face, _, asked, _) in &found {
                c.set(*face, asked.nominal / 1000.0);
            }
        });
    }

    /// The rows of the properties: of every face that names a class, what it asks.
    fn dutch_cover_rows(&self, e: &Element, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'static, Message> {
        use iced::widget::{column, text};
        use openaec_ui::design::a11y::{self, action::button};
        let mut rows = column![].spacing(5);
        if !self.modeller.netherlands {
            return rows;
        }
        let wall = matches!(&e.shape, bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { .. }, .. }));
        let found = self.dutch_covers(e);
        for (face, class, asked, short) in &found {
            let says = format!("{class} · S{} · {:.0} mm", asked.structural_class, asked.nominal);
            rows = rows.push(crate::app::prop_row(p, face_name(*face, wall, l), says));
            if *short {
                rows = rows.push(text(l.text("Dekking kleiner dan de milieuklasse vraagt", "Cover less than the exposure class asks")).size(12).color(p.accent));
            }
        }
        if found.iter().any(|f| f.3) {
            let label = l.text("Dekking naar milieuklasse", "Cover by exposure class");
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::CoverByClass), a11y::Role::Button, label));
        }
        rows
    }

    /// The Dutch part of the Cover tool's choice: an exposure class, which gives the face that
    /// is clicked the cover it asks, and what the structural class goes by in this project.
    fn dutch_cover_bar(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'static, Message>> {
        use iced::widget::{column, row, text};
        use openaec_ui::design::a11y::action::button;
        if !self.modeller.netherlands {
            return None;
        }
        let rules = self.document.bar_rules();
        let named = |words: &'static str| text(words).size(12).color(p.text_secondary);
        let press = move |label: String, on: bool, message: Message| button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(message);
        let chosen = self.modeller.cover_class.as_deref();
        let classes = CLASSES.chunks(4).fold(column![].spacing(4), |rows, four| {
            rows.push(four.iter().fold(row![].spacing(4), |line, class| line.push(press(class.to_string(), chosen == Some(*class), Message::CoverClass(class.to_string())))))
        });
        let mut rows = column![named(l.text("Milieuklasse (Nederland)", "Exposure class (Netherlands)")), classes].spacing(6);
        if let Some(class) = chosen {
            let conditions = Conditions { life: rules.life, fck: rules.fck, plate: rules.plate, controlled: rules.controlled };
            if let Some(a) = asked(class, 0.0, &conditions) {
                rows = rows.push(text(format!("{class} · S{} · C{:.0}: {:.0} mm", a.structural_class, rules.fck, a.nominal)).size(12));
            }
        }
        let life = [50.0, 75.0, 100.0].into_iter().fold(row![].spacing(4), |line, years| line.push(press(format!("{years:.0}"), rules.life == years, Message::BarRules(bim_core::reinforcement::detailing::Detailing { life: years, ..rules }))));
        rows = rows
            .push(named(l.text("Levensduur (jaar)", "Design life (years)")))
            .push(life)
            .push(press(l.text("Plaatvorm: klasse lager", "Plate: a class lower").into(), rules.plate, Message::BarRules(bim_core::reinforcement::detailing::Detailing { plate: !rules.plate, ..rules })))
            .push(press(l.text("Productie gewaarborgd: klasse lager", "Production assured: a class lower").into(), rules.controlled, Message::BarRules(bim_core::reinforcement::detailing::Detailing { controlled: !rules.controlled, ..rules })));
        Some(rows.into())
    }
}
