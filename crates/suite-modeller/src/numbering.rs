//! Numbering in the Modeller: elements get their marks by a rule, in the order they stand (see
//! `bim_core::numbering`).
//!
//! - **The tool** opens in the right pane, on the selection, or on every element when nothing is
//!   selected. It says which classes it takes, in what order it counts and what a mark is made
//!   of, and shows beforehand what every element has and what it would get. Applying it is one
//!   step to take back.
//! - **Equal elements** share a mark where that is asked, as precast pieces do; how many there are
//!   of a mark stands on its drawing.
//! - **A numbering is kept with the project** under its name, among the branches of the explorer,
//!   and is run again from there after a change.
//! - The mark is a property of the element: the labels of a drawing, the schedules and the files
//!   have it.
//!
//! The items are read from what is shown, so the numbers of a file that was only opened can be
//! worked out as well (the command `numbering`).

use crate::app::kinds::modeller::explorer::ExplorerMessage;
use crate::app::kinds::modeller::numbering::{NumberField, NumberingMessage, NumberingPreview, NumberingUi};
use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_core::numbering::{doubles, Along, Digits, Field, Item, Part, Place, Rule, Target};
use bim_core::{Element, ElementId};
use glam::DVec3;
use iced::widget::text::Wrapping;
use iced::widget::{checkbox, column, container, row, text, text_input, Column};
use openaec_ui::design::a11y::menu::pick_list;
use iced::{Center, Element as Widget, Fill, Length};
use openaec_ui::design::a11y;
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;
use std::collections::{BTreeMap, HashMap, HashSet};

/// How many lines of the preview the pane shows.
const LINES: usize = 40;

/// A choice of a list, with its name in the language of the window.
#[derive(Debug, Clone, PartialEq)]
struct Choice<T>(T, String);

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// What a part can be made: its kinds, without what they hold.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PartKind {
    Text,
    Counter,
    Value(Field),
}

impl PartKind {
    fn of(part: &Part) -> Self {
        match part {
            Part::Text { .. } => Self::Text,
            Part::Counter { .. } => Self::Counter,
            Part::Value { field, .. } => Self::Value(*field),
        }
    }

    fn made(self) -> Part {
        match self {
            Self::Text => Part::Text { text: "-".into() },
            Self::Counter => Part::counter(),
            Self::Value(field) => Part::Value { field, keep: None },
        }
    }
}

fn field_name(field: Field, l: Language) -> &'static str {
    let (nl, en) = field.names();
    l.text(nl, en)
}

/// Numbers the items `rule` takes.
fn preview(rule: &Rule, items: &[Item], all: &[Item]) -> NumberingPreview {
    let numbered = rule.number(items);
    let doubles = doubles(rule, all, &numbered);
    NumberingPreview { numbered, doubles }
}

#[easy_ext::ext(NumberingExt)]
pub impl App {
    /// The elements shown, as a numbering sees them: those among `only`, or all; with `in_sight`
    /// without the layers that are switched off. Their ids are those of the scene.
    fn numbering_items(&self, only: Option<&HashSet<u64>>, in_sight: bool) -> Vec<Item> {
        let Some(scene) = self.model.clone() else { return Vec::new() };
        let turn = self.model_matrix();
        let mut boxes: BTreeMap<u64, (DVec3, DVec3)> = BTreeMap::new();
        for (li, layer) in scene.layers.iter().enumerate() {
            if in_sight && !self.visible.get(li).copied().unwrap_or(true) {
                continue;
            }
            for &(id, first, count) in &layer.elements {
                if only.is_some_and(|only| !only.contains(&id)) {
                    continue;
                }
                let at = boxes.entry(id).or_insert((DVec3::INFINITY, DVec3::NEG_INFINITY));
                for index in layer.indices.get(first as usize..(first + count) as usize).into_iter().flatten() {
                    let from = *index as usize * 3;
                    if let Some(&[x, y, z]) = layer.positions.get(from..from + 3) {
                        let p = turn.transform_point3(glam::Vec3::new(x, y, z)).as_dvec3();
                        *at = (at.0.min(p), at.1.max(p));
                    }
                }
            }
        }
        let marks = self.group_marks();
        boxes
            .into_iter()
            .filter(|(_, (low, _))| low.is_finite())
            .map(|(id, (low, high))| {
                let props = scene.element_props(id);
                let of = |keys: &[&str]| keys.iter().find_map(|k| props.iter().find(|(p, v)| p.eq_ignore_ascii_case(k) && !v.is_empty())).map(|(_, v)| v.clone()).unwrap_or_default();
                Item {
                    id,
                    class: of(&["class", "IfcType", "category"]),
                    type_name: of(&["Type", "ObjectType", "Profile"]),
                    level: of(&["level", "Storey"]),
                    name: of(&["Name"]),
                    material: of(&["Material", "materials"]),
                    group: marks.get(&id).cloned().unwrap_or_default(),
                    mark: of(&["Mark", "Tag"]),
                    likeness: String::new(),
                    low,
                    high,
                }
            })
            .collect()
    }

    /// The mark or the name of the group each modelled element shown is in, by its id in the scene.
    fn group_marks(&self) -> HashMap<u64, String> {
        self.modeller.model.groups().iter().flat_map(|g| {
            let said = g.mark.clone().unwrap_or_else(|| g.name.clone());
            g.members.iter().filter_map(|m| self.shown_id(*m)).map(move |id| (id, said.clone())).collect::<Vec<_>>()
        }).collect()
    }

    /// The id in the scene of a modelled element that is shown.
    fn shown_id(&self, id: ElementId) -> Option<u64> {
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown)? as u32 };
        self.model.as_ref()?.element_with_key(crate::model::ElementKey { model: entry, source: id.0 })
    }

    /// The modelled elements as items, their ids those of the model: all of them, and those the
    /// numbering is for (the selection, or all without one).
    fn modelled_items(&self) -> (Vec<Item>, HashSet<u64>) {
        let ids: HashMap<u64, u64> = self.modeller.model.iter().filter_map(|e| Some((self.shown_id(e.id)?, e.id.0))).collect();
        let only: HashSet<u64> = ids.keys().copied().collect();
        let mut all = self.numbering_items(Some(&only), false);
        for item in &mut all {
            item.id = ids[&item.id];
        }
        let picked: HashSet<u64> = self.selected_modelled().into_iter().map(|id| id.0).collect();
        let scope = if picked.is_empty() { all.iter().map(|i| i.id).collect() } else { picked };
        (all, scope)
    }

    /// Says of the items the numbering in the pane takes which are equal, where it asks that.
    fn liken(&self, all: &mut [Item], scope: &HashSet<u64>) {
        let Some(rule) = self.modeller.numbering.as_ref().map(|ui| &ui.rule).filter(|r| r.equal) else { return };
        let taken = || all.iter().filter(|i| rule.takes(i)).map(|i| i.id);
        let alike = self.modeller.model.alike(taken().filter(|id| scope.contains(id)).map(ElementId), taken().map(ElementId));
        for item in all.iter_mut() {
            item.likeness = alike.get(&ElementId(item.id)).cloned().unwrap_or_default();
        }
    }

    /// Works out what the numbering in the pane would give, when the rule, the selection or the
    /// model is another than it was worked out for.
    fn refresh_numbering(&mut self) {
        let Some(ui) = &self.modeller.numbering else { return };
        let key = (self.model.as_ref().map_or(0, |m| m.id), self.selected_modelled());
        if ui.key.as_ref() == Some(&key) {
            return;
        }
        let (all, scope) = self.modelled_items();
        let mut all = all;
        self.liken(&mut all, &scope);
        let items: Vec<Item> = all.iter().filter(|i| scope.contains(&i.id)).cloned().collect();
        let mut classes: Vec<String> = items.iter().map(|i| i.class.clone()).collect();
        classes.sort();
        classes.dedup();
        let Some(ui) = &mut self.modeller.numbering else { return };
        ui.preview = preview(&ui.rule, &items, &all);
        ui.classes = classes;
        ui.key = Some(key);
    }

    fn numbering_message(&mut self, message: NumberingMessage) {
        match message {
            NumberingMessage::Open(name) => {
                // the button again closes it
                if name.is_none() && self.modeller.numbering.is_some() {
                    self.modeller.numbering = None;
                    return;
                }
                let rule = name.and_then(|n| self.modeller.model.numberings().iter().find(|r| r.name == n).cloned());
                let saved = rule.as_ref().map(|r| r.name.clone());
                let rule = rule.unwrap_or_else(|| Rule { name: self.modeller.model.next_numbering_name(), ..Rule::default() });
                self.modeller.numbering = Some(NumberingUi { rule, saved, ..NumberingUi::default() });
            }
            NumberingMessage::Close => self.modeller.numbering = None,
            NumberingMessage::Set(rule) => {
                if let Some(ui) = &mut self.modeller.numbering {
                    ui.rule = *rule;
                    ui.typing = None;
                    ui.key = None;
                }
            }
            NumberingMessage::Typed(field, said) => {
                if let Some(ui) = &mut self.modeller.numbering {
                    type_into(&mut ui.rule, field, &said);
                    ui.typing = Some((field, said));
                    ui.key = None;
                }
            }
            NumberingMessage::Apply => {
                let Some(rule) = self.modeller.numbering.as_ref().map(|ui| ui.rule.clone()) else { return };
                let (mut all, scope) = self.modelled_items();
                self.liken(&mut all, &scope);
                let items: Vec<Item> = all.into_iter().filter(|i| scope.contains(&i.id)).collect();
                let _ = self.apply_numbering(&rule, &items);
                if let Some(ui) = &mut self.modeller.numbering {
                    ui.key = None;
                }
            }
            NumberingMessage::Save => {
                let Some(ui) = &self.modeller.numbering else { return };
                let (rule, was) = (ui.rule.clone(), ui.saved.clone());
                let name = self.modeller.model.keep_numbering(rule, was.as_deref());
                if let Some(ui) = &mut self.modeller.numbering {
                    ui.rule.name = name.clone();
                    ui.saved = Some(name);
                    ui.typing = None;
                }
                self.show_modelled();
            }
            NumberingMessage::Delete => {
                let Some(name) = self.modeller.numbering.take().and_then(|ui| ui.saved) else { return };
                self.modeller.model.remove_numbering(&name);
                self.show_modelled();
            }
        }
    }

    /// Writes what `rule` gives `items` (ids of the model) into the modelled elements, in one
    /// step; answers how many changed.
    fn apply_numbering(&mut self, rule: &Rule, items: &[Item]) -> Result<usize, bim_core::Refusal> {
        let changed: Vec<Element> = rule
            .number(items)
            .into_iter()
            .filter(|n| n.before != n.after)
            .filter_map(|n| {
                let mut e = self.modeller.model.get(ElementId(n.id))?.clone();
                match rule.target {
                    // a pile has its own mark, which its schedule and its symbol follow
                    Target::Mark if e.pile_number().is_some() => e.kind_data.pile_mut().mark = (!n.after.is_empty()).then_some(n.after),
                    Target::Mark => e.mark = (!n.after.is_empty()).then_some(n.after),
                    Target::Name if n.after.is_empty() => return None,
                    Target::Name => e.name = n.after,
                }
                Some(e)
            })
            .collect();
        let count = changed.len();
        if count > 0 {
            self.modeller.model.edit_connected(changed, &[])?;
            self.show_modelled();
        }
        Ok(count)
    }

    /// The numbering that is open, for the window it has of its own: its rule, scrolling in
    /// `height`, and under it what can be done with it.
    fn numbering_card(&self, p: Palette, l: Language, height: f32) -> Option<Widget<'static, Message>> {
        let ui = self.modeller.numbering.as_ref().filter(|_| self.modeller.in_modeller)?;
        let rule = &ui.rule;
        let send = |m: NumberingMessage| Message::Explorer(ExplorerMessage::Numbering(m));
        let set = move |change: Rule| send(NumberingMessage::Set(Box::new(change)));
        let press = move |label: &'static str, message: Option<Message>| -> Widget<'_, Message> {
            a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press_maybe(message), a11y::Role::Button, label)
        };
        let small = |s: String| text(s).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph);
        let heading = |s: &'static str| text(s).size(12).font(FONT_BOLD).color(p.text);
        let typed = |field: NumberField, now: String| ui.typing.as_ref().filter(|(f, _)| *f == field).map_or(now, |(_, said)| said.clone());
        let entry = move |name: &'static str, hint: &str, field: NumberField, now: String, width: Length| a11y::named(text_input(hint, &typed(field, now)).on_input(move |said| send(NumberingMessage::Typed(field, said))).size(12).padding([2, 6]).width(width), a11y::Role::TextField, name);

        let mut rows = Column::new().spacing(5);
        rows = rows.push(entry(l.text("Naam", "Name"), l.text("Naam", "Name"), NumberField::Name, rule.name.clone(), Fill));
        let picked = self.selected_modelled().len();
        rows = rows.push(small(if picked > 0 { format!("{picked} {}", l.text("elementen geselecteerd", "elements selected")) } else { l.text("Alle elementen van het model", "Every element of the model").into() }));

        // which classes
        rows = rows.push(heading(l.text("Welke elementen", "Which elements")));
        let mut classes = ui.classes.clone();
        classes.extend(rule.classes.iter().filter(|c| !ui.classes.contains(c)).cloned());
        for class in classes {
            let mut with = rule.clone();
            let on = rule.classes.contains(&class);
            if on { with.classes.retain(|c| *c != class) } else { with.classes.push(class.clone()) }
            let label = crate::browser::class_label(&class, l).to_string();
            rows = rows.push(checkbox(on).label(label).on_toggle(move |_| set(with.clone())).size(14).text_size(12));
        }
        if rule.classes.is_empty() {
            rows = rows.push(small(l.text("Niets aangevinkt: alle klassen.", "Nothing ticked: every class.").into()));
        }

        // the order
        rows = rows.push(heading(l.text("Volgorde", "Order")));
        let ways = |axis: usize| -> [Choice<(usize, bool)>; 2] {
            let (up, down) = match axis {
                0 => (l.text("Links naar rechts (X)", "Left to right (X)"), l.text("Rechts naar links (X)", "Right to left (X)")),
                1 => (l.text("Onder naar boven (Y)", "Bottom to top (Y)"), l.text("Boven naar onder (Y)", "Top to bottom (Y)")),
                _ => (l.text("Laag naar hoog (Z)", "Low to high (Z)"), l.text("Hoog naar laag (Z)", "High to low (Z)")),
            };
            [Choice((axis, false), up.into()), Choice((axis, true), down.into())]
        };
        for (k, along) in rule.order.iter().enumerate() {
            let choices: Vec<Choice<(usize, bool)>> = (0..3).flat_map(ways).collect();
            let now = choices.iter().find(|c| c.0 == (along.axis, along.down)).cloned();
            let from = rule.clone();
            let pick = pick_list(choices, now, move |c: Choice<(usize, bool)>| {
                let mut with = from.clone();
                // the axis that was here goes where the new one was
                if let Some(other) = with.order.iter().position(|a| a.axis == c.0.0) {
                    with.order.swap(k, other);
                }
                with.order[k].axis = c.0.0;
                with.order[k].down = c.0.1;
                set(with)
            }).text_size(12).padding([2, 6]).width(Fill);
            rows = rows.push(row![pick, entry(l.text("Op één rij binnen", "On one row within"), "mm", NumberField::Tolerance(k), format!("{:.0}", along.tolerance * 1000.0), Length::Fixed(62.0)), small("mm".into())].spacing(4).align_y(Center));
        }
        rows = rows.push(small(l.text("Binnen de maat achter een richting staan elementen op één rij.", "Within the size behind a direction elements are on one row.").into()));
        let places = [(Place::Middle, l.text("Midden van het element", "Middle of the element")), (Place::Low, l.text("Laagste hoek", "Lowest corner")), (Place::High, l.text("Hoogste hoek", "Highest corner"))].map(|(v, name)| Choice(v, name.to_string()));
        let from = rule.clone();
        rows = rows.push(pick_list(places.to_vec(), places.iter().find(|c| c.0 == rule.place).cloned(), move |c| set(Rule { place: c.0, ..from.clone() })).text_size(12).padding([2, 6]).width(Fill));

        // what a mark is made of
        rows = rows.push(heading(l.text("Opbouw van het nummer", "What the number is made of")));
        let kinds: Vec<Choice<PartKind>> = [Choice(PartKind::Text, l.text("Tekst", "Text").into()), Choice(PartKind::Counter, l.text("Teller", "Counter").into())].into_iter().chain(Field::ALL.map(|f| Choice(PartKind::Value(f), field_name(f, l).to_string()))).collect();
        for (k, part) in rule.parts.iter().enumerate() {
            let from = rule.clone();
            let kind = pick_list(kinds.clone(), kinds.iter().find(|c| c.0 == PartKind::of(part)).cloned(), move |c| {
                let mut with = from.clone();
                with.parts[k] = c.0.made();
                set(with)
            }).text_size(12).padding([2, 6]).width(Fill);
            let mut without = rule.clone();
            without.parts.remove(k);
            let mut line = row![kind].spacing(4).align_y(Center);
            match part {
                Part::Text { text } => line = line.push(entry(l.text("Tekst", "Text"), "", NumberField::Text(k), text.clone(), Fill)),
                Part::Value { keep, .. } => line = line.push(entry(l.text("Aantal tekens", "Number of characters"), l.text("Hele waarde", "Whole value"), NumberField::Keep(k), keep.map_or(String::new(), |n| n.to_string()), Fill)),
                Part::Counter { .. } => {}
            }
            rows = rows.push(line.push(press("×", Some(set(without)))));
            if let Part::Counter { start, step, width, digits, per } = part {
                let ways = [(Digits::Number, "1, 2, 3"), (Digits::Capitals, "A, B, C"), (Digits::Letters, "a, b, c")].map(|(v, name)| Choice(v, name.to_string()));
                let change = move |from: &Rule, f: &dyn Fn(&mut Digits, &mut Vec<Field>)| {
                    let mut with = from.clone();
                    if let Some(Part::Counter { digits, per, .. }) = with.parts.get_mut(k) { f(digits, per) }
                    with
                };
                let from = rule.clone();
                let write = pick_list(ways.to_vec(), ways.iter().find(|c| c.0 == *digits).cloned(), move |c| set(change(&from, &|d, _| *d = c.0))).text_size(12).padding([2, 6]).width(Fill);
                let part_entry = |name: &'static str, field: NumberField, now: String| column![small(name.into()), entry(name, "", field, now, Fill)].spacing(1).width(Fill);
                rows = rows.push(row![
                    part_entry(l.text("Begin", "Start"), NumberField::Start(k), start.to_string()),
                    part_entry(l.text("Stap", "Step"), NumberField::Step(k), step.to_string()),
                    part_entry(l.text("Cijfers", "Digits"), NumberField::Width(k), width.to_string()),
                ].spacing(4)).push(write);
                let mut again = vec![Choice(None, l.text("Telt door", "Counts through").to_string())];
                again.extend(Field::ALL.map(|f| Choice(Some(f), format!("{}: {}", l.text("Opnieuw per", "Again for every"), field_name(f, l).to_lowercase()))));
                let now = again.iter().find(|c| c.0 == per.first().copied()).cloned();
                let from = rule.clone();
                rows = rows.push(pick_list(again, now, move |c| set(change(&from, &|_, per| *per = c.0.into_iter().collect()))).text_size(12).padding([2, 6]).width(Fill));
            }
        }
        let from = rule.clone();
        rows = rows.push(checkbox(rule.equal).label(l.text("Gelijke elementen hetzelfde nummer", "Equal elements the same number")).on_toggle(move |on| set(Rule { equal: on, ..from.clone() })).size(14).text_size(12));
        let mut with = rule.clone();
        with.parts.push(Part::Text { text: "-".into() });
        rows = rows.push(press(l.text("Onderdeel toevoegen", "Add part"), Some(set(with))));

        // where it is written
        let targets = [(Target::Mark, l.text("Schrijven naar: merk", "Write to: mark")), (Target::Name, l.text("Schrijven naar: naam", "Write to: name"))].map(|(v, name)| Choice(v, name.to_string()));
        let from = rule.clone();
        rows = rows.push(pick_list(targets.to_vec(), targets.iter().find(|c| c.0 == rule.target).cloned(), move |c| set(Rule { target: c.0, ..from.clone() })).text_size(12).padding([2, 6]).width(Fill));
        if rule.target == Target::Mark {
            let from = rule.clone();
            rows = rows.push(checkbox(rule.clear_others).label(l.text("Merk van de andere elementen wissen", "Take the mark off the other elements")).on_toggle(move |on| set(Rule { clear_others: on, ..from.clone() })).size(14).text_size(12));
        }

        // what it gives
        let numbered = &ui.preview.numbered;
        let changes = numbered.iter().filter(|n| n.before != n.after).count();
        rows = rows.push(heading(l.text("Voorbeeld", "Preview"))).push(small(format!("{} {} · {changes} {}", numbered.len(), l.text("elementen", "elements"), l.text("krijgen een ander nummer", "get another number"))));
        for n in numbered.iter().take(LINES) {
            let shown = |s: &str| if s.is_empty() { "–".to_string() } else { s.to_string() };
            let line = row![text(shown(&n.before)).size(12).color(p.text_secondary).width(Fill), text("→").size(12).color(p.text_secondary), text(shown(&n.after)).size(12).color(p.text).width(Fill)].spacing(4);
            rows = rows.push(line);
        }
        if numbered.len() > LINES {
            rows = rows.push(small(format!("+ {}", numbered.len() - LINES)));
        }
        if !ui.preview.doubles.is_empty() {
            let first: Vec<&str> = ui.preview.doubles.iter().take(5).map(String::as_str).collect();
            rows = rows.push(text(format!("{}: {}", l.text("Komt meer dan één keer voor", "Occurs more than once"), first.join(", "))).size(12).color(p.accent).wrapping(Wrapping::WordOrGlyph));
        }
        let actions = row![
            press(l.text("Toepassen", "Apply"), (changes > 0).then(|| send(NumberingMessage::Apply))),
            press(l.text("Bewaren in project", "Keep in project"), (!rule.name.trim().is_empty()).then(|| send(NumberingMessage::Save))),
            press(l.text("Verwijderen", "Delete"), ui.saved.is_some().then(|| send(NumberingMessage::Delete))),
            press(l.text("Sluiten", "Close"), Some(send(NumberingMessage::Close))),
        ].spacing(4).wrap();
        // (room at the right for the scroll bar)
        let rule = iced::widget::scrollable(container(rows).padding(iced::Padding::ZERO.right(14))).width(Fill);
        Some(Column::new().spacing(12).push(container(rule).max_height(height)).push(actions).into())
    }
}

/// Puts what is typed in `field` into the rule, as far as it says something.
fn type_into(rule: &mut Rule, field: NumberField, said: &str) {
    let said_number = said.trim().replace(',', ".");
    match field {
        NumberField::Name => rule.name = said.to_string(),
        NumberField::Tolerance(k) => {
            if let (Some(Along { tolerance, .. }), Some(mm)) = (rule.order.get_mut(k), said_number.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)) {
                *tolerance = mm / 1000.0;
            }
        }
        NumberField::Text(k) => {
            if let Some(Part::Text { text }) = rule.parts.get_mut(k) {
                *text = said.to_string();
            }
        }
        NumberField::Keep(k) => {
            if let Some(Part::Value { keep, .. }) = rule.parts.get_mut(k) {
                *keep = said_number.parse().ok().filter(|n| *n > 0);
            }
        }
        NumberField::Start(k) | NumberField::Step(k) => {
            if let (Some(Part::Counter { start, step, .. }), Ok(n)) = (rule.parts.get_mut(k), said_number.parse::<i64>()) {
                if matches!(field, NumberField::Start(_)) { *start = n } else { *step = n }
            }
        }
        NumberField::Width(k) => {
            if let (Some(Part::Counter { width, .. }), Ok(n)) = (rule.parts.get_mut(k), said_number.parse::<usize>()) {
                *width = n.clamp(1, 12);
            }
        }
    }
}
