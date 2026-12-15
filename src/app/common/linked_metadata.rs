//! User properties on a link live in the federation. A revision may renumber
//! every element, so a file-local number must never own saved properties.
use crate::app::{origin, App, Message, ModelEntry, Status};
use crate::theme::Palette;
use iced::widget::{button, column, row, text, text_input};
use iced::{Element, Length};
use openaec_ui::{design::a11y, Language};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

pub type Values = BTreeMap<String, String>;
pub type Records = BTreeMap<String, Values>;

#[derive(Default)]
pub struct State {
    pub records: Records,
    // Discard the draft and the ambiguity index whenever the source is replaced.
    draft: Option<(String, String, String)>,
    duplicates: OnceLock<HashSet<String>>,
}

#[derive(Clone, Debug)]
pub enum Action {
    Name(String),
    Value(String),
    Apply,
    Edit(String),
    Remove(String),
}

fn identity(model: &crate::model::Model, id: u64) -> Option<String> {
    let props = model.element_props(id);
    let get = |name: &str| props.iter().find(|(k, v)| k == name && !v.trim().is_empty()).map(|(_, v)| v.trim());
    for name in ["GlobalId", "UniqueId"] {
        if let Some(value) = get(name) {
            return Some(format!("{name}/{value}"));
        }
    }
    get("Path")?;
    get("Id").map(|value| format!("IFCX/{value}"))
}

impl ModelEntry {
    fn ambiguous(&self, identity_key: &str) -> bool {
        self.metadata
            .duplicates
            .get_or_init(|| {
                let mut seen = HashSet::new();
                let mut duplicates = HashSet::new();
                for id in self.model.props.keys() {
                    if let Some(key) = identity(&self.model, *id) {
                        if !seen.insert(key.clone()) {
                            duplicates.insert(key);
                        }
                    }
                }
                duplicates
            })
            .contains(identity_key)
    }
}

fn action(a: Action) -> Message {
    Message::Origin(origin::Message::Metadata(a))
}

impl App {
    fn linked_identity(&self, id: u64) -> Option<(usize, String)> {
        let key = self.model.as_ref()?.element_key(id);
        let index = key.model as usize;
        let entry = self.models.get(index)?;
        if !entry.model.path.is_absolute() || self.modeller.shown == Some(entry.model.id) {
            return None;
        }
        Some((index, identity(&entry.model, key.source)?))
    }

    pub(crate) fn project_metadata(&self, id: u64) -> Option<&Values> {
        let (index, key) = self.linked_identity(id)?;
        let entry = &self.models[index];
        let values = entry.metadata.records.get(&key)?;
        (!entry.ambiguous(&key)).then_some(values)
    }

    pub(in crate::app) fn edit_metadata(&mut self, a: Action) {
        if !self.annotates || self.sel.len() > 1 {
            return;
        }
        let Some((_, Some(id))) = self.selected else { return };
        let Some((index, key)) = self.linked_identity(id) else { return };
        let entry = &mut self.models[index];
        if matches!(a, Action::Apply | Action::Remove(_)) && entry.ambiguous(&key) {
            self.status = Status::Error("Duplicate object identity in this source. Metadata was left unchanged.".into());
            return;
        }
        let state = &mut entry.metadata;
        if state.draft.as_ref().is_none_or(|d| d.0 != key) {
            state.draft = Some((key.clone(), String::new(), String::new()));
        }
        let Some((_, name, value)) = state.draft.as_mut() else { return };
        match a {
            Action::Name(s) => *name = s,
            Action::Value(s) => *value = s,
            Action::Edit(field) => {
                if let Some(v) = state.records.get(&key).and_then(|r| r.get(&field)) {
                    *name = field;
                    *value = v.clone();
                }
            }
            Action::Remove(field) => {
                if let Some(row) = state.records.get_mut(&key) {
                    row.remove(&field);
                    if row.is_empty() {
                        state.records.remove(&key);
                    }
                }
                if *name == field {
                    state.draft = None;
                }
                self.status = Status::Loaded("Metadata removed. Save the federated project to keep this change.".into());
            }
            Action::Apply => {
                if name.trim().is_empty() || value.trim().is_empty() {
                    return;
                }
                state
                    .records
                    .entry(key)
                    .or_default()
                    .insert(name.trim().into(), value.trim().into());
                state.draft = None;
                self.status = Status::Loaded("Metadata applied. Save the federated project to keep this change.".into());
            }
        }
    }

    pub(in crate::app) fn metadata_panel(&self, id: u64, p: Palette, l: Language) -> Option<Element<'_, Message>> {
        if self.sel.len() > 1 {
            return None;
        }
        let (index, key) = self.linked_identity(id)?;
        let entry = &self.models[index];
        let state = &entry.metadata;
        let values = state.records.get(&key);
        if values.is_none() && !self.annotates {
            return None;
        }
        if values.is_some() && entry.ambiguous(&key) {
            return Some(text("Duplicate object identity. Project metadata is unassigned.").size(12).into());
        }
        let mut rows = column![].spacing(5);
        let control = |title: String, label: String, a: Action| {
            a11y::named(
                button(text(title).size(12)).padding([3, 6]).on_press(action(a)),
                a11y::Role::Button,
                label,
            )
        };
        for (field, contents) in values.into_iter().flatten() {
            let label = format!("{field} · {contents}");
            let mut line = row![a11y::node(
                text(label.clone()).size(12).width(Length::Fill),
                a11y::Node::new(a11y::Role::Label, label)
            )]
            .spacing(4);
            if self.annotates {
                line = line
                    .push(control(
                        l.text("Wijzig", "Edit").into(),
                        format!("Edit metadata {field}"),
                        Action::Edit(field.clone()),
                    ))
                    .push(control(
                        "×".into(),
                        format!("Remove metadata {field}"),
                        Action::Remove(field.clone()),
                    ));
            }
            rows = rows.push(line);
        }
        if self.annotates {
            let (name, value) = state
                .draft
                .as_ref()
                .filter(|d| d.0 == key)
                .map_or(("", ""), |d| (d.1.as_str(), d.2.as_str()));
            let field = |label: &'static str, current: &str, change: fn(String) -> Action, submit: bool| {
                let mut input = text_input(label, current)
                    .size(12)
                    .padding([4, 6])
                    .on_input(move |s| action(change(s)));
                if submit {
                    input = input.on_submit(action(Action::Apply));
                }
                a11y::node(input, a11y::Node::new(a11y::Role::TextField, label).value(current.to_string()))
            };
            let mut apply = button(text(l.text("Toepassen", "Apply")).size(12)).padding([4, 8]);
            if !name.trim().is_empty() && !value.trim().is_empty() {
                apply = apply.on_press(action(Action::Apply));
            }
            rows = rows
                .push(field("Metadata name", name, Action::Name, false))
                .push(
                    row![
                        field("Metadata value", value, Action::Value, true),
                        a11y::named(apply, a11y::Role::Button, "Apply metadata")
                    ]
                    .spacing(4),
                )
                .push(
                    text("Save as federated project to keep metadata across revisions.")
                        .size(11)
                        .color(p.text_secondary),
                );
        }
        Some(rows.into())
    }
}
