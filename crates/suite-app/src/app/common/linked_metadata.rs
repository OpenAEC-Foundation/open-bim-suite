//! What a project says of the objects of its linked files.
//!
//! A project of several files (an architect's model, an engineer's) can say something of an
//! object that is not its own: a field with a name and a value, typed in the right pane. The
//! fields are the project's, not the file's, so they are kept with the file's place in the
//! project ([`super::project_file::Source`]). A new revision of a file numbers its objects anew:
//! a field is therefore kept under what the object is known by in every revision (its GlobalId,
//! its UniqueId, or its path in an IFCX file), never under its number in the file. Where two
//! objects of a file are known by the same, nobody can tell whose a field is: it is not shown
//! and not changed, and stays in the project as it was.

use crate::app::{App, Message, ModelEntry, Status};
use crate::model::Model;
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, row, text, text_input};
use iced::{Center, Element, Length};
use openaec_ui::{design::a11y, Language};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

/// The fields of one object: name and value.
pub type Values = BTreeMap<String, String>;
/// The fields of the objects of one file, by what each object is known by.
pub type Records = BTreeMap<String, Values>;

/// What the project says of the objects of one of its files.
#[derive(Default)]
pub struct State {
    pub records: Records,
    /// The field being typed: the object it is of, its name and its value.
    draft: Option<(String, String, String)>,
    /// What more than one object of the file is known by: found at the first look (the file
    /// of an entry does not change; a new revision is a new entry).
    duplicates: OnceLock<HashSet<String>>,
}

/// What is done to the fields of the picked object.
#[derive(Debug, Clone)]
pub enum Action {
    /// The name typed for a field.
    Name(String),
    /// The value typed for it.
    Value(String),
    /// Keep the field typed (Enter).
    Apply,
    /// Type at the field of this name.
    Edit(String),
    /// Take the field of this name away.
    Remove(String),
}

/// What element `id` of `model` is known by in every revision of its file; none when its file
/// says no such thing of it.
fn identity(model: &Model, id: u64) -> Option<String> {
    let props = model.element_props(id);
    let said = |name: &str| props.iter().find(|(key, value)| key == name && !value.trim().is_empty()).map(|(_, value)| value.trim());
    for name in ["GlobalId", "UniqueId"] {
        if let Some(value) = said(name) {
            return Some(format!("{name}/{value}"));
        }
    }
    // an object of an IFCX file: the id of its node
    said("Path")?;
    said("Id").map(|value| format!("IFCX/{value}"))
}

impl ModelEntry {
    /// Whether more than one object of the file is known by `identity`.
    fn ambiguous(&self, identity_key: &str) -> bool {
        self.metadata
            .duplicates
            .get_or_init(|| {
                let (mut seen, mut twice) = (HashSet::new(), HashSet::new());
                for id in self.model.props.keys() {
                    if let Some(key) = identity(&self.model, *id) {
                        if !seen.insert(key.clone()) {
                            twice.insert(key);
                        }
                    }
                }
                twice
            })
            .contains(identity_key)
    }
}

fn act(action: Action) -> Message {
    Message::Origin(super::origin::Message::Metadata(action))
}

/// The words for two objects known by the same.
fn twice(l: Language) -> &'static str {
    l.text(
        "Meer objecten in dit bestand hebben deze identiteit: de projectgegevens worden niet getoond.",
        "Several objects in this file have this identity: the project data is not shown.",
    )
}

impl App {
    /// The file element `id` of the scene is of (its place in the models) and what it is known
    /// by there; none for an element of the project itself, of a file that is not kept, or
    /// that its file gives nothing lasting to know it by.
    fn linked_identity(&self, id: u64) -> Option<(usize, String)> {
        let key = self.model.as_ref()?.element_key(id);
        let index = key.model as usize;
        let entry = self.models.get(index)?;
        if !entry.model.path.is_absolute() || self.modeller.shown == Some(entry.model.id) {
            return None;
        }
        Some((index, identity(&entry.model, key.source)?))
    }

    /// What the project says of element `id` of the scene; none when it says nothing, or when
    /// more objects of the file are known by the same.
    pub fn project_metadata(&self, id: u64) -> Option<&Values> {
        let (index, key) = self.linked_identity(id)?;
        let entry = &self.models[index];
        let values = entry.metadata.records.get(&key)?;
        (!entry.ambiguous(&key)).then_some(values)
    }

    /// Does `action` to the fields of the one object picked.
    pub fn edit_metadata(&mut self, action: Action) {
        if !self.annotates || self.sel.len() > 1 {
            return;
        }
        let Some((_, Some(id))) = self.selected else { return };
        let Some((index, key)) = self.linked_identity(id) else { return };
        let entry = &mut self.models[index];
        if matches!(action, Action::Apply | Action::Remove(_)) && entry.ambiguous(&key) {
            self.status = Status::Error(twice(crate::app::widgets::generated_language()).to_string());
            return;
        }
        let state = &mut entry.metadata;
        // (what was typed for another object is let go)
        if state.draft.as_ref().is_none_or(|draft| draft.0 != key) {
            state.draft = Some((key.clone(), String::new(), String::new()));
        }
        let Some((_, name, value)) = state.draft.as_mut() else { return };
        match action {
            Action::Name(typed) => *name = typed,
            Action::Value(typed) => *value = typed,
            Action::Edit(field) => {
                if let Some(now) = state.records.get(&key).and_then(|fields| fields.get(&field)) {
                    (*name, *value) = (field, now.clone());
                }
            }
            Action::Remove(field) => {
                let typed_at = *name == field;
                if let Some(fields) = state.records.get_mut(&key) {
                    fields.remove(&field);
                    if fields.is_empty() {
                        state.records.remove(&key);
                    }
                }
                if typed_at {
                    state.draft = None;
                }
            }
            Action::Apply => {
                let (field, said) = (name.trim().to_string(), value.trim().to_string());
                if field.is_empty() || said.is_empty() {
                    return;
                }
                state.records.entry(key).or_default().insert(field, said);
                state.draft = None;
            }
        }
    }

    /// The rows of the right pane for what the project says of element `id`: its fields, and
    /// where the product writes, a line to type one more. None for an element the project
    /// keeps no fields of.
    pub fn metadata_panel(&self, id: u64, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        if self.sel.len() > 1 {
            return None;
        }
        let (index, key) = self.linked_identity(id)?;
        let entry = &self.models[index];
        let state = &entry.metadata;
        let fields = state.records.get(&key);
        if fields.is_none() && !self.annotates {
            return None;
        }
        if fields.is_some() && entry.ambiguous(&key) {
            return Some(text(twice(l)).size(11).color(p.text_muted).wrapping(Wrapping::WordOrGlyph).into());
        }
        let title = l.text("Projectgegevens", "Project data");
        let small = |label: String, spoken: String, action: Action| {
            a11y::named(button(text(label).size(11)).padding([2, 6]).style(move |_, status| p.ribbon_button(false, status)).on_press(act(action)), a11y::Role::Button, spoken)
        };
        let mut rows = column![].spacing(4);
        for (field, said) in fields.into_iter().flatten() {
            let mut line = row![
                text(field.clone()).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)),
                a11y::node(text(said.clone()).size(12).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(3)), a11y::Node::new(a11y::Role::Label, format!("{title} · {field}")).value(said.clone())),
            ]
            .spacing(8)
            .align_y(Center);
            if self.annotates {
                let edit = l.text("Bewerken", "Edit");
                let remove = l.text("Verwijderen", "Remove");
                line = line
                    .push(small(edit.to_string(), format!("{edit} · {field}"), Action::Edit(field.clone())))
                    .push(small("×".to_string(), format!("{remove} · {field}"), Action::Remove(field.clone())));
            }
            rows = rows.push(line);
        }
        if self.annotates {
            let (name, value) = state.draft.as_ref().filter(|draft| draft.0 == key).map_or((String::new(), String::new()), |draft| (draft.1.clone(), draft.2.clone()));
            let ready = !name.trim().is_empty() && !value.trim().is_empty();
            let (name_label, value_label) = (l.text("Naam", "Name"), l.text("Waarde", "Value"));
            let apply = l.text("Toepassen", "Apply");
            let mut add = button(text(apply).size(11)).padding([2, 6]).style(move |_, status| p.ribbon_button(false, status));
            if ready {
                add = add.on_press(act(Action::Apply));
            }
            rows = rows
                .push(
                    row![
                        a11y::node(
                            text_input(name_label, &name).on_input(|typed| act(Action::Name(typed))).size(12).padding([2, 4]).width(Length::FillPortion(2)),
                            a11y::Node::new(a11y::Role::TextField, format!("{title} · {name_label}")).value(name.clone()),
                        ),
                        a11y::node(
                            text_input(value_label, &value).on_input(|typed| act(Action::Value(typed))).on_submit(act(Action::Apply)).size(12).padding([2, 4]).width(Length::FillPortion(3)),
                            a11y::Node::new(a11y::Role::TextField, format!("{title} · {value_label}")).value(value.clone()),
                        ),
                        a11y::named(add, a11y::Role::Button, format!("{title} · {apply}")),
                    ]
                    .spacing(4)
                    .align_y(Center),
                )
                .push(
                    text(l.text(
                        "Bewaard in het project, bij dit object in elke revisie van het bestand.",
                        "Kept in the project, with this object in every revision of the file.",
                    ))
                    .size(11)
                    .color(p.text_muted)
                    .wrapping(Wrapping::WordOrGlyph),
                );
        }
        Some(rows.into())
    }
}
