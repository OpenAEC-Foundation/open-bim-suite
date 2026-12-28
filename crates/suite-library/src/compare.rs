//! What stands under the editor of an item of the project's library: its price, the types made
//! of a material, and the item beside another of its kind, row by row
//! (`bim_library::compare`). What differs is in the accent colour.

use crate::app::{App, Message, FONT_BOLD};
use crate::prices::PricesExt;
use crate::sets::SetsExt;
use crate::theme::Palette;
use bim_library::compare::Kind;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Column};
use iced::{Element, Fill, Length};
use openaec_ui::design::a11y::menu::pick_list;
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

use crate::LibrariesMessage;

/// An item to compare with in the list; without a key: none.
#[derive(Debug, Clone, PartialEq)]
struct Other(Option<String>, String);

impl std::fmt::Display for Other {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// The names shown of the types made of a material; of more only how many.
const NAMED: usize = 12;

#[easy_ext::ext(CompareExt)]
pub impl App {
    /// The picked item of the project's library that can be compared: its kind and its key.
    fn compared(&self) -> Option<(Kind, String)> {
        let library = &self.library;
        let material = self.material_view.picked.as_ref().filter(|key| library.material(key).is_some()).map(|key| (Kind::Material, key.clone()));
        let linear = || self.profile_view.picked.as_ref().filter(|id| library.linear_type(id).is_some()).map(|id| (Kind::Linear, id.clone()));
        let buildup = || self.buildup_view.picked.as_ref().filter(|id| library.buildup(id).is_some()).map(|id| (Kind::BuildUp, id.clone()));
        let system = || self.system_view.picked.as_ref().filter(|id| library.system_type(id).is_some()).map(|id| (Kind::System, id.clone()));
        material.or_else(linear).or_else(buildup).or_else(system)
    }

    /// Where the picked material is used, and the picked item beside another.
    fn compare_pane(&self, p: Palette, l: Language) -> Element<'_, Message> {
        self.compare_pane_of(p, l, self.compared())
    }

    /// As [`CompareExt::compare_pane`], of an item of the project by its kind and its key.
    fn compare_pane_of(&self, p: Palette, l: Language, item: Option<(Kind, String)>) -> Element<'_, Message> {
        let Some((kind, id)) = item else { return Column::new().into() };
        let lang = crate::explorer_tab::lang(l);
        let mut pane = Column::new().spacing(6);
        if kind == Kind::Material {
            let used = self.library.types_of_material(&id, lang);
            pane = pane.push(text(format!("{}: {}", l.text("Typen van dit materiaal", "Types of this material"), used.len())).size(11).color(p.text_muted));
            for (_, _, name) in used.iter().take(NAMED) {
                pane = pane.push(text(name.clone()).size(12).color(p.text).wrapping(Wrapping::Word));
            }
            if used.len() > NAMED {
                pane = pane.push(text(format!("{} {}", l.text("en nog", "and more:"), used.len() - NAMED)).size(11).color(p.text_muted));
            }
        }
        let label = l.text("Vergelijken met", "Compare with");
        let others: Vec<Other> = std::iter::once(Other(None, l.text("niets", "nothing").to_string())).chain(self.library.comparable(kind, &id, lang).into_iter().map(|(id, name)| Other(Some(id), name))).collect();
        // (one of another kind, chosen for an item picked before, is not in the list)
        let now = others.iter().find(|o| o.0 == self.libraries.beside).or(others.first()).cloned();
        let beside = now.as_ref().and_then(|o| o.0.clone());
        let pick = pick_list(others, now, |o: Other| Message::Libraries(LibrariesMessage::Beside(o.0))).text_size(12).padding([2, 6]).width(Fill);
        pane = pane.push(text(label).size(11).color(p.text_muted)).push(a11y::named(pick, Aria::ComboBox, label));
        if let Some(other) = beside {
            let rows = self.library.compare(kind, &id, &other, lang);
            let differ = rows.iter().filter(|r| !r.same()).count();
            for r in rows {
                let colour = if r.same() { p.text } else { p.accent };
                let same = r.same();
                let cell = move |value: Option<String>| {
                    let said = text(value.unwrap_or_else(|| "–".to_string())).size(11).color(colour).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(3));
                    // (not by colour alone)
                    if same { said } else { said.font(FONT_BOLD) }
                };
                let [a, b] = r.values;
                pane = pane.push(row![text(r.label).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), cell(a), cell(b)].spacing(6));
            }
            pane = pane.push(text(format!("{}: {differ}", l.text("Verschillen", "Differences"))).size(11).color(p.text_muted));
        }
        container(pane).padding(8).into()
    }

    /// `pane` with the mark, the price, the property sets and the comparison under it.
    fn with_more<'a>(&'a self, p: Palette, l: Language, pane: Element<'a, Message>) -> Element<'a, Message> {
        let item = self.edited_item();
        column![pane, self.mark_pane(p, l, item.as_deref()), self.price_pane(p, l), self.sets_pane(p, l, item), self.compare_pane(p, l)].into()
    }
}
