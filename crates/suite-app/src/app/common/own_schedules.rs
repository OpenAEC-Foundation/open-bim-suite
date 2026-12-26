//! Schedules put together in the project ([`crate::document::own_schedule`]): made on a view, shown
//! as a table like any other, changed in the right pane while that table shows.

use crate::app::{App, Message};
use crate::document::own_schedule::{Only, OwnColumn, OwnSchedule, Test, COUNT, OWN};
use crate::document::PlanKind;
use crate::model::Schedule;
use crate::theme::Palette;
use iced::widget::{column, container, row, text, Column, Row};
use iced::{Center, Element, Fill, Task};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;
use serde_json::json;

/// A field of the pane that is being typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnField {
    Name,
    Heading(usize),
    Says(usize),
    /// What a condition compares with.
    Than(usize),
}

#[derive(Debug, Clone)]
pub enum OwnScheduleMessage {
    /// Makes one, of the kind of what is selected, and shows it.
    New,
    Typed(OwnField, String),
    /// Takes over what was typed.
    Apply,
    /// Lists this kind of element too, or no more.
    Kind(String),
    /// A column more: a property, [`COUNT`] or a formula.
    Add(String),
    Remove(usize),
    /// Puts a column before the one it stands after.
    Forward(usize),
    Group(bool),
    Total(bool),
    /// A condition more on this property; one less; how one compares.
    Only(String),
    Unless(usize),
    Test(usize, Test),
}

/// How a condition compares, in words.
fn test_words(test: Test, l: Language) -> &'static str {
    match test {
        Test::Is => l.text("is", "is"),
        Test::IsNot => l.text("is niet", "is not"),
        Test::Holds => l.text("bevat", "contains"),
        Test::Over => l.text("groter dan", "over"),
        Test::Under => l.text("kleiner dan", "under"),
    }
}

/// The tables of the own schedules as they were last worked out.
#[derive(Debug, Clone, Default)]
pub struct OwnTables {
    /// Of which model (its id) and, per view, what was asked and what came of it.
    model: Option<u64>,
    made: Vec<(String, OwnSchedule, Schedule)>,
    /// What each is called among the schedules.
    listed: Vec<(String, String)>,
    typed: Option<(OwnField, String)>,
}

/// The elements looked at for the properties a column can say.
const LOOKED_AT: usize = 200;

impl App {
    /// Works out the table of every own schedule whose model, name or columns changed.
    pub fn work_out_own_schedules(&mut self) {
        let asked: Vec<(String, String, OwnSchedule)> = self.document.plans().iter().filter_map(|p| Some((p.path.clone(), p.name.clone(), OwnSchedule::read(&p.presentation)?))).collect();
        let now = self.model.as_ref().map(|m| m.id);
        let kept = if self.own_tables.model == now { std::mem::take(&mut self.own_tables.made) } else { Vec::new() };
        self.own_tables.model = now;
        let total = crate::app::widgets::generated_language().text("Totaal", "Total");
        self.own_tables.made = asked
            .into_iter()
            .map(|(path, name, own)| match kept.iter().find(|(p, was, table)| *p == path && *was == own && table.name == name) {
                Some(same) => same.clone(),
                None => {
                    let table = self.own_table(&own, &name, total);
                    (path, own, table)
                }
            })
            .collect();
    }

    fn own_table(&self, own: &OwnSchedule, name: &str, total: &str) -> Schedule {
        let mut seen = std::collections::HashSet::new();
        let elements = self.model.iter().flat_map(|model| {
            model.layers.iter().filter(|layer| own.lists(&layer.name)).flat_map(|layer| layer.elements.iter().map(|e| e.0)).map(move |id| (id, model))
        });
        own.table(name, total, elements.filter(|(id, _)| seen.insert(*id)).map(|(id, model)| (id, model.element_props(id))))
    }

    /// The table of the own schedule on view `path`.
    pub fn own_table_of(&self, path: &str) -> Option<&Schedule> {
        self.own_tables.made.iter().find(|(p, ..)| p == path).map(|(.., table)| table)
    }

    /// The own schedules among the schedules of the project, in place where they already were.
    pub fn list_own_schedules(&mut self) {
        self.work_out_own_schedules();
        let was = std::mem::take(&mut self.own_tables.listed);
        for (path, _, table) in &self.own_tables.made {
            let named = was.iter().find(|(p, _)| p == path).map_or(table.name.as_str(), |(_, name)| name);
            match self.schedules.iter_mut().find(|s| s.name == named) {
                Some(there) => *there = table.clone(),
                None => self.schedules.push(table.clone()),
            }
            self.own_tables.listed.push((path.clone(), table.name.clone()));
        }
        // one whose view is gone goes with its tab, and the others move up
        for (path, name) in was {
            if self.own_tables.made.iter().any(|(p, ..)| *p == path) {
                continue;
            }
            let Some(at) = self.schedules.iter().position(|s| s.name == name) else { continue };
            self.schedules.remove(at);
            self.open_schedules.retain(|i| *i != at);
            for i in self.open_schedules.iter_mut().chain(&mut self.active_schedule).filter(|i| **i > at) {
                *i -= 1;
            }
            self.active_schedule = self.active_schedule.filter(|i| self.open_schedules.contains(i));
        }
    }

    /// The view of the own schedule whose table shows, with what it asks.
    pub fn shown_own_schedule(&self) -> Option<(String, OwnSchedule)> {
        let name = &self.schedules.get(self.active_schedule?)?.name;
        let (path, _) = self.own_tables.listed.iter().find(|(_, n)| n == name)?;
        Some((path.clone(), OwnSchedule::read(self.document.view_presentation(path))?))
    }

    /// The kinds of element of the model, with how many there are.
    fn kinds_listed(&self) -> Vec<(String, usize)> {
        let mut kinds: Vec<(String, usize)> = Vec::new();
        for layer in self.model.iter().flat_map(|m| m.layers.iter()).filter(|l| !l.elements.is_empty()) {
            match kinds.iter_mut().find(|(name, _)| *name == layer.name) {
                Some((_, n)) => *n += layer.elements.len(),
                None => kinds.push((layer.name.clone(), layer.elements.len())),
            }
        }
        kinds
    }

    /// The properties the elements of `own` say, in their order.
    fn properties_of(&self, own: &OwnSchedule) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        let Some(model) = &self.model else { return keys };
        for layer in model.layers.iter().filter(|l| own.lists(&l.name)) {
            for (id, ..) in layer.elements.iter().take(LOOKED_AT) {
                for (key, value) in model.element_props(*id) {
                    // (what an element is made of, as a file keeps it, is nothing to read)
                    if value.len() < 200 && !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
        }
        keys
    }

    pub fn own_schedule_update(&mut self, message: OwnScheduleMessage) -> Task<Message> {
        use OwnScheduleMessage as M;
        let l = crate::app::widgets::generated_language();
        if let M::Typed(field, typed) = message {
            // what stood in another field is taken over first
            if self.own_tables.typed.as_ref().is_some_and(|(f, _)| *f != field) {
                self.apply_own_typed();
            }
            self.own_tables.typed = Some((field, typed));
            return Task::none();
        }
        self.apply_own_typed();
        if let M::New = message {
            let Some(level) = self.document.levels().first().map(|l| l.path.clone()) else { return Task::none() };
            let selected = self.selected.and_then(|(_, id)| id);
            let kinds = self.kinds_listed();
            let kind = selected.and_then(|id| self.model.as_ref()?.layers.iter().find(|layer| layer.elements.iter().any(|e| e.0 == id)).map(|layer| layer.name.clone())).or_else(|| kinds.first().map(|k| k.0.clone()));
            let mut own = OwnSchedule { kinds: kind.into_iter().collect(), columns: Vec::new(), group: true, total: true, only: Vec::new() };
            let says = self.properties_of(&own);
            own.columns = ["Type", "Profile", "Name"].into_iter().find(|k| says.iter().any(|s| s == k)).into_iter().chain([COUNT]).map(OwnColumn::new).collect();
            return self.add_own_schedule(&level, &own, l.text("Staat", "Schedule"));
        }
        let Some((path, mut own)) = self.shown_own_schedule() else { return Task::none() };
        match message {
            M::Kind(kind) => match own.kinds.iter().position(|k| *k == kind) {
                Some(at) => {
                    own.kinds.remove(at);
                }
                None => own.kinds.push(kind),
            },
            M::Add(says) => own.columns.push(OwnColumn::new(&says)),
            M::Remove(i) if i < own.columns.len() && own.columns.len() > 1 => {
                own.columns.remove(i);
            }
            M::Forward(i) if i > 0 && i < own.columns.len() => own.columns.swap(i - 1, i),
            M::Group(on) => own.group = on,
            M::Total(on) => own.total = on,
            M::Only(says) => own.only.push(Only { says, ..Default::default() }),
            M::Unless(i) if i < own.only.len() => {
                own.only.remove(i);
            }
            M::Test(i, test) => {
                if let Some(only) = own.only.get_mut(i) {
                    only.test = test;
                }
            }
            _ => return Task::none(),
        }
        self.set_own_schedule(&path, &own);
        Task::none()
    }

    /// Makes an own schedule asking `own`, called `word` and a number, and shows its table.
    pub fn add_own_schedule(&mut self, level: &str, own: &OwnSchedule, word: &str) -> Task<Message> {
        let Some(view) = self.document.add_plan_of(level, PlanKind::Floor, word) else { return Task::none() };
        let name = (1..).map(|n| format!("{word} {n}")).find(|name| !self.document.view_name_taken(name, &view) && self.schedules.iter().all(|s| s.name != *name)).unwrap_or_default();
        self.document.set_view_name(&view, &name);
        self.document.set_view_presentation(&view, json!({ "schedule": own.value(), "grids": false, "section_marks": false, "sheet_caption": false }));
        self.tag_plans();
        self.list_own_schedules();
        let at = self.schedules.iter().position(|s| s.name == name);
        at.map_or(Task::none(), |i| self.open_schedule(i))
    }

    fn set_own_schedule(&mut self, path: &str, own: &OwnSchedule) {
        let mut shown = self.document.view_presentation(path).clone();
        shown["schedule"] = own.value();
        self.document.set_view_presentation(path, shown);
        self.tag_plans();
        self.list_own_schedules();
    }

    /// Takes over what was typed in the pane, if anything was.
    fn apply_own_typed(&mut self) {
        let Some((field, typed)) = self.own_tables.typed.take() else { return };
        let Some((path, mut own)) = self.shown_own_schedule() else { return };
        match field {
            OwnField::Name => {
                let name = typed.trim();
                // (a schedule is found by its name: no two have the same)
                if self.schedules.iter().all(|s| s.name != name) && self.document.set_view_name(&path, name) {
                    self.tag_plans();
                    self.list_own_schedules();
                }
            }
            OwnField::Heading(i) => {
                if let Some(column) = own.columns.get_mut(i) {
                    column.heading = typed.trim().to_string();
                    self.set_own_schedule(&path, &own);
                }
            }
            OwnField::Than(i) => {
                if let Some(only) = own.only.get_mut(i) {
                    only.than = typed.trim().to_string();
                    self.set_own_schedule(&path, &own);
                }
            }
            OwnField::Says(i) => {
                if let Some(column) = own.columns.get_mut(i).filter(|_| !typed.trim().is_empty()) {
                    column.says = typed.trim().to_string();
                    self.set_own_schedule(&path, &own);
                }
            }
        }
    }

    /// The rows of the right pane for the own schedule whose table shows.
    pub fn own_schedule_pane(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        use OwnScheduleMessage as M;
        let (_, own) = self.shown_own_schedule()?;
        let send = Message::OwnSchedule;
        let name = &self.schedules.get(self.active_schedule?)?.name;
        let look = p.look;
        let chip = |label: &str, on: bool, message: M| w::toggle_chip(look, label, on, Some(send(message)));
        // the rows' own fields all say what they are of: a list has as many as it has rows
        let head = |words: &str| w::note(look, words);
        let pick = |label: &'static str, list: Vec<String>, now: Option<String>, to: fn(String) -> M| w::select_of(look, label, Some(label), list, now, move |key| send(to(key)), w::Density::Compact);
        let field = |field: OwnField, now: &str, label: &str| {
            let shown = self.own_tables.typed.as_ref().filter(|(f, _)| *f == field).map_or(now, |(_, typed)| typed).to_string();
            w::text_field_submit(look, label, &shown, Some(move |typed| send(M::Typed(field, typed))), send(M::Apply), w::Density::Compact)
        };
        let mut rows = Column::new().spacing(6).push(field(OwnField::Name, name, l.text("Naam", "Name")));
        let mut kinds = Row::new().spacing(4);
        for (kind, n) in self.kinds_listed() {
            let on = own.kinds.contains(&kind);
            kinds = kinds.push(chip(&format!("{kind} ({n})"), on, M::Kind(kind)));
        }
        rows = rows.push(head(l.text("Elementen (geen gekozen: alles)", "Elements (none chosen: all)"))).push(kinds.wrap());
        let says = self.properties_of(&own);
        rows = rows.push(head(l.text("Alleen waar", "Only where")));
        for (i, only) in own.only.iter().enumerate() {
            let tests: Vec<String> = Test::ALL.map(|t| test_words(t, l).to_string()).to_vec();
            let label = l.text("Vergelijking", "Comparison");
            let now = Some(test_words(only.test, l).to_string());
            let tested = move |word: String| send(M::Test(i, Test::ALL.into_iter().find(|t| test_words(*t, l) == word).unwrap_or_default()));
            let test = container(w::select_of(look, label, None, tests, now, tested, w::Density::Compact)).width(Fill);
            let than = container(field(OwnField::Than(i), &only.than, l.text("Waarde", "Value"))).width(Fill);
            let says = text(only.says.clone()).size(look.text.body).color(p.text).width(Fill).wrapping(text::Wrapping::WordOrGlyph);
            rows = rows.push(row![says, test, than, crate::app::remove_button(p, l, &only.says, Some(send(M::Unless(i))))].spacing(4).align_y(Center));
        }
        let label = l.text("Voorwaarde erbij", "Add a condition");
        rows = rows.push(pick(label, says.clone(), None, M::Only));
        rows = rows.push(head(l.text("Kolommen: kop en eigenschap, of een formule", "Columns: heading and property, or a formula")));
        let wrong = own.wrong();
        for (i, c) in own.columns.iter().enumerate() {
            let heading = field(OwnField::Heading(i), &c.heading, l.text("Kop", "Heading"));
            let says = field(OwnField::Says(i), &c.says, l.text("Eigenschap of formule", "Property or formula"));
            let forward = w::button_named(look, "↑", &format!("{}: {}", l.text("Naar voren", "Move forward"), c.heading), w::ButtonKind::Quiet, w::Density::Compact, None, Some(send(M::Forward(i))));
            rows = rows.push(row![container(heading).width(Fill), container(says).width(Fill), forward, crate::app::remove_button(p, l, &c.heading, Some(send(M::Remove(i))))].spacing(4).align_y(Center));
            if let Some((_, rest)) = wrong.as_ref().filter(|w| w.0 == i) {
                rows = rows.push(w::note(look, &l.text("De formule klopt niet bij: {rest}", "The formula goes wrong at: {rest}").replace("{rest}", rest)).color(look.color.error));
            }
        }
        let label = l.text("Kolom erbij", "Add a column");
        let mut more: Vec<String> = vec![COUNT.to_string()];
        more.extend(says);
        rows = rows.push(pick(label, more, None, M::Add));
        rows = rows.push(
            row![w::button(look, l.text("Formule erbij", "Add a formula"), w::ButtonKind::Secondary, w::Density::Compact, None, Some(send(M::Add("=[Length]*[Height]".into())))), chip(l.text("Gelijke rijen samen", "Group equal rows"), own.group, M::Group(!own.group)), chip(l.text("Totaal", "Total"), own.total, M::Total(!own.total))].spacing(4).wrap(),
        );
        rows = rows.push(w::note(look, l.text("Een formule rekent met [Eigenschap], + - * / ( ) en round, ceil, floor, abs, sqrt, min en max; lengten zijn in meters.", "A formula works with [Property], + - * / ( ) and round, ceil, floor, abs, sqrt, min and max; lengths are in metres.")));
        Some(column![rows].padding([2, 8]).into())
    }

    /// Whether the view at `path` holds an own schedule.
    pub fn is_own_schedule(&self, path: &str) -> bool {
        self.document.view_presentation(path)["schedule"]["of"] == OWN
    }
}
