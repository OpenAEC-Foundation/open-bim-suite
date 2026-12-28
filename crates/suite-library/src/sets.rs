//! The property sets of its own of what is picked in the project: of a type of any kind, or of a
//! material (`bim_library::sets`).
//!
//! They stand under the editor of the item. A set has a name, and rows of a property and its
//! value; a set and a row more are added blank, to be filled in. What does not hold together (two
//! sets of one name) stays in its field, and the pane says why it is not taken. What is filled in
//! is told by the elements made of the type, and stands on the type in an IFC file.
//!
//! Above them stands the mark of the type (`bim_library::mark`), its tag in an IFC file.

use crate::app::{App, Message};
use crate::compare::CompareExt;
use crate::theme::Palette;
use bim_library::link::LinkKind;
use bim_library::sets::{Property, PropertySet};
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Column, Space};
use iced::{Center, Element, Fill};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;

pub use crate::app::kinds::library::sets::{Field, SetsMessage, SetsView};

/// `typed` put into `field` of `sets`; false when there is no such field.
fn put(sets: &mut [PropertySet], field: Field, typed: &str) -> bool {
    let place = match field {
        // (no part of a set)
        Field::Mark => None,
        Field::Set(at) => sets.get_mut(at).map(|s| &mut s.name),
        Field::Property(at, row) => sets.get_mut(at).and_then(|s| s.properties.get_mut(row)).map(|p| &mut p.name),
        Field::Value(at, row) => sets.get_mut(at).and_then(|s| s.properties.get_mut(row)).map(|p| &mut p.value),
    };
    place.map(|place| *place = typed.to_string()).is_some()
}

#[easy_ext::ext(SetsExt)]
pub impl App {
    fn sets_update(&mut self, message: SetsMessage) {
        let (SetsMessage::Typed(item, ..) | SetsMessage::AddSet(item) | SetsMessage::RemoveSet(item, _) | SetsMessage::AddProperty(item, _) | SetsMessage::RemoveProperty(item, ..)) = &message;
        let item = item.clone();
        if let SetsMessage::Typed(_, Field::Mark, typed) = &message {
            return self.set_type_mark(&item, typed);
        }
        let mut sets = self.library.property_sets(&item);
        let there = match &message {
            SetsMessage::Typed(_, field, typed) => put(&mut sets, *field, typed),
            SetsMessage::AddSet(_) => {
                sets.push(PropertySet { properties: vec![Property::default()], ..PropertySet::default() });
                true
            }
            SetsMessage::RemoveSet(_, at) => *at < sets.len() && { sets.remove(*at); true },
            SetsMessage::AddProperty(_, at) => sets.get_mut(*at).map(|s| s.properties.push(Property::default())).is_some(),
            SetsMessage::RemoveProperty(_, at, row) => sets.get_mut(*at).filter(|s| *row < s.properties.len()).map(|s| s.properties.remove(*row)).is_some(),
        };
        if !there {
            return;
        }
        let told = self.library.own_properties(&item);
        self.sets_view = match (self.library.set_property_sets(&item, &sets), message) {
            (Ok(()), _) => SetsView::default(),
            // (what is typed stays in its field, the sets as they were)
            (Err(why), SetsMessage::Typed(_, field, typed)) => SetsView { draft: Some((item.clone(), field, typed)), refused: Some(why.to_string()) },
            (Err(why), _) => SetsView { draft: None, refused: Some(why.to_string()) },
        };
        // the elements tell what their type says
        if self.library.own_properties(&item) != told && self.modeller.shown.is_some() && self.modeller.model.iter().next().is_some() {
            self.show_modelled();
        }
    }

    /// Gives the type at `item` its mark; its elements stay as they are, the file's types have it.
    fn set_type_mark(&mut self, item: &str, typed: &str) {
        if self.library.set_mark(item, typed).is_ok() && self.modeller.shown.is_some() && self.modeller.model.iter().next().is_some() {
            self.show_modelled();
        }
    }

    /// The mark of the type at `item` of the project; a material has none.
    fn mark_pane(&self, p: Palette, l: Language, item: Option<&str>) -> Element<'_, Message> {
        let material = |item: &str| self.library.materials.iter().any(|m| bim_library::ifcx::material_path(&m.key) == item);
        let Some(item) = item.filter(|item| !material(item)) else { return Column::new().into() };
        let of = item.to_string();
        let typed = move |typed: String| Message::Sets(SetsMessage::Typed(of.clone(), Field::Mark, typed));
        container(w::text_row(p.look, l.text("Merk van het type", "Type mark"), "", self.library.mark(item).unwrap_or_default(), typed, None)).padding(8).into()
    }

    /// The item of the project whose editor stands under the tiles of a material, a build-up, a
    /// linear type or a system type.
    fn edited_item(&self) -> Option<String> {
        let material = self.material_view.picked.as_deref().filter(|key| self.library.material(key).is_some()).map(bim_library::ifcx::material_path);
        material.or_else(|| self.priced_type())
    }

    /// The property sets of the item at `item` (the path of its node) of the project.
    fn sets_pane(&self, p: Palette, l: Language, item: Option<String>) -> Element<'_, Message> {
        let Some(item) = item else { return Column::new().into() };
        let look = p.look;
        let view = &self.sets_view;
        let input = |name: String, hint: &'static str, value: &str, field: Field| {
            let draft = view.draft.as_ref().filter(|(of, at, _)| *of == item && *at == field).map(|(_, _, typed)| typed.as_str());
            let of = item.clone();
            let error = draft.is_some().then(|| l.text("Niet overgenomen.", "Not taken."));
            w::text_field_named(look, &name, hint, draft.unwrap_or(value), Some(move |typed| Message::Sets(SetsMessage::Typed(of.clone(), field, typed))), None, w::Density::Compact, error)
        };
        let act = |label: &'static str, message: SetsMessage| w::button(look, label, w::ButtonKind::Quiet, w::Density::Compact, None, Some(Message::Sets(message)));
        let away = |name: String, message: SetsMessage| w::button_named(look, "×", &name, w::ButtonKind::Quiet, w::Density::Compact, None, Some(Message::Sets(message)));
        let (set_word, property_word, value_word) = (l.text("naam van de set", "name of the set"), l.text("eigenschap", "property"), l.text("waarde", "value"));
        let mut pane = Column::new().spacing(4).push(w::section_title(look, l.text("Eigenschappensets", "Property sets")));
        for (at, set) in self.library.property_sets(&item).iter().enumerate() {
            let n = at + 1;
            let mut rows = Column::new().spacing(4).push(
                row![container(input(format!("{set_word} {n}"), set_word, &set.name, Field::Set(at))).width(Fill), away(format!("{} {n}", l.text("Set verwijderen", "Remove set")), SetsMessage::RemoveSet(item.clone(), at))].spacing(4).align_y(Center),
            );
            for (k, property) in set.properties.iter().enumerate() {
                let name = |word: &str| format!("{word} {n}.{}", k + 1);
                rows = rows.push(
                    row![
                        Space::new().width(8),
                        container(input(name(property_word), property_word, &property.name, Field::Property(at, k))).width(Fill),
                        container(input(name(value_word), value_word, &property.value, Field::Value(at, k))).width(Fill),
                        away(name(l.text("Eigenschap verwijderen", "Remove property")), SetsMessage::RemoveProperty(item.clone(), at, k)),
                    ]
                    .spacing(4)
                    .align_y(Center),
                );
            }
            pane = pane.push(rows.push(row![Space::new().width(8), act(l.text("+ Eigenschap", "+ Property"), SetsMessage::AddProperty(item.clone(), at))]));
        }
        pane = pane.push(act(l.text("+ Eigenschappenset", "+ Property set"), SetsMessage::AddSet(item.clone())));
        if let Some(why) = &view.refused {
            pane = pane.push(text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(look.text.label).color(p.accent).wrapping(Wrapping::Word));
        }
        container(pane).padding(8).into()
    }

    /// `pane`, the editor of a type of `kind`, with the mark and the property sets of the
    /// `picked` one of the project under it, and that one beside another.
    fn with_sets<'a>(&'a self, p: Palette, l: Language, kind: LinkKind, picked: Option<&str>, pane: Element<'a, Message>) -> Element<'a, Message> {
        let id = picked.filter(|id| self.libraries.source == crate::Source::Project && self.library.ids(kind).iter().any(|have| have == id));
        let item = id.map(|id| kind.path(id));
        column![pane, self.mark_pane(p, l, item.as_deref()), self.sets_pane(p, l, item), self.compare_pane_of(p, l, id.map(|id| (kind.into(), id.to_string())))].into()
    }
}
