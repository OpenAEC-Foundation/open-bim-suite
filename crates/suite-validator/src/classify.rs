//! Classification by rules, the Validator's Classification tab: the project's own classes
//! (NL-SfB, or its own), each with rules that say which elements it takes, kept in the rule set
//! and applied to every model that is open, also one added or replaced later. Nothing is written
//! into the files: an element's class is a property the Validator reads
//! (`@classification:<name>`), so colouring, takeoffs, sets and views by rules all take it.

use crate::ext::validator::*;
use crate::panel::{ask_file, Side};
use crate::inform::Key;
use crate::rule_views::Pick;
use crate::app::{App, Message};
use crate::collab::rules::{fits, BETWEEN_CLASSES, ClashRule, ClassDef, ClassPair, ClassRule, Classification, Condition, RuleSet, Selector, Severity};
use crate::selection::Pickable;
use iced::widget::{button, column, container, row, Space};
use iced::{Alignment, Element, Length, Task};
use openaec_ui::design::a11y::{node as named, Node, Role};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D, Tone};
use openaec_ui::design::site;
use openaec_ui::design::Look;
use openaec_ui::Language;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// How a classification's class reads as a property of an element.
pub const CLASSIFICATION: &str = "@classification:";

/// The property key of classification `name`.
pub fn key_of(name: &str) -> String {
    format!("{CLASSIFICATION}{name}")
}

pub use crate::app::kinds::validator::classify::Sorted;

/// How far the elements of a pair of classes may cross, to choose from (millimetres).
const TOLERANCES: [u32; 7] = [0, 2, 10, 25, 50, 100, 200];

/// The lists a pair's choices are made from, per language, made once.
struct PairLists {
    severities: Vec<Pick<Severity>>,
    tolerances: Vec<Pick<u32>>,
}

fn pair_lists(l: Language) -> &'static PairLists {
    static MADE: std::sync::OnceLock<Vec<PairLists>> = std::sync::OnceLock::new();
    let made = MADE.get_or_init(|| {
        Language::ALL
            .iter()
            .map(|&l| PairLists {
                severities: vec![
                    Pick::new(Severity::Critical, l.text("Kritiek", "Critical").to_string()),
                    Pick::new(Severity::Moderate, l.text("Matig", "Moderate").to_string()),
                    Pick::new(Severity::Low, l.text("Laag", "Low").to_string()),
                ],
                tolerances: TOLERANCES.iter().map(|&t| Pick::new(t, format!("{t} mm"))).collect(),
            })
            .collect()
    });
    &made[Language::ALL.iter().position(|&x| x == l).unwrap_or(0)]
}

/// How a severity reads beside a clash.
pub fn severity_word(severity: Severity, l: Language) -> &'static str {
    match severity {
        Severity::Critical => l.text("kritiek", "critical"),
        Severity::Moderate => l.text("matig", "moderate"),
        Severity::Low => l.text("laag", "low"),
    }
}

pub use crate::app::kinds::validator::classify::Event;


#[easy_ext::ext(ClassifyExt)]
pub impl App {
    /// The classification of the rule set named `name`.
    fn classification(&self, name: &str) -> Option<&Classification> {
        self.collab.rules()?.classifications.iter().find(|c| c.name == name)
    }

    /// Whether `rule` takes element `id` (drawn in `layer`): its class, model or layer, and every
    /// condition on its properties (a classification's own class is not one of them).
    fn class_rule_takes(&self, model: &crate::model::Model, id: u64, layer: usize, rule: &ClassRule) -> bool {
        let value = |key: &str| self.inform_value(model, id, layer, key).unwrap_or_default();
        rule.take.takes_element(id, &value(crate::inform::MODEL), &model.layers[layer].name, &value(crate::inform::CLASS))
            && rule.conditions.iter().all(|c| {
                c.property.is_empty()
                    || (!c.property.starts_with(CLASSIFICATION)
                        // of the classes and groups its file gives it, any
                        && if [crate::inform::IN_FILE, crate::inform::GROUPS].contains(&c.property.as_str()) { value(&c.property).split(BETWEEN_CLASSES).any(|class| fits(&c.value, class)) } else { fits(&c.value, &value(&c.property)) })
            })
    }

    /// The elements the lists of clashes and findings are held to: those of a class whose code or
    /// name fits the filter, in any classification of the rule set. None: no filter.
    fn class_filter(&self) -> Option<Arc<HashSet<u64>>> {
        let state = &self.collab.classify;
        let pattern = state.filter.trim();
        if pattern.is_empty() {
            return None;
        }
        let stamp = (self.model.as_ref()?.id, state.generation, self.collab.rule_set, pattern.to_string());
        if let Some((of, ids)) = state.filtered.lock().ok()?.as_ref() {
            if *of == stamp {
                return Some(ids.clone());
            }
        }
        let mut ids = HashSet::new();
        for classification in self.collab.rules().map(|r| r.classifications.as_slice()).unwrap_or(&[]) {
            let wanted: Vec<bool> = classification.classes.iter().map(|c| fits(pattern, &c.code) || fits(pattern, &c.name) || fits(pattern, &c.label())).collect();
            let Some(sorted) = self.sorted_by(&classification.name) else { continue };
            ids.extend(sorted.iter().filter(|(_, took)| took.iter().any(|&(c, _)| wanted[c])).map(|(&id, _)| id));
        }
        let ids = Arc::new(ids);
        if let Ok(mut kept) = state.filtered.lock() {
            *kept = Some((stamp, ids.clone()));
        }
        Some(ids)
    }

    /// The element of the scene a finding on `express_id` of open model `model` is about.
    fn finding_element(&self, model: usize, express_id: u32) -> Option<u64> {
        self.model.as_ref()?.element_with_key(crate::model::ElementKey { model: model as u32, source: u64::from(express_id) })
    }

    /// The field of that filter, over a list; nothing when the rule set has no classification.
    fn class_filter_field<'a>(&'a self, look: Look, l: Language) -> Option<Element<'a, Message>> {
        self.collab.rules().filter(|r| !r.classifications.is_empty())?;
        let filter = &self.collab.classify.filter;
        Some(
            row![
                w::secondary(look, l.text("Alleen klasse", "Only class")).width(90),
                container(w::text_field(look, l.text("alle; bijv. 21 of 5*", "all; e.g. 21 or 5*"), filter, Some(|t| Message::Collab(crate::panel::Event::Classes(Event::Filter(t)))), D::Compact, None)).width(Length::Fill),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
        )
    }

    /// The elements of the model sorted by classification `name`: for each, the first class one
    /// of whose rules takes it, or every such class where the classification says so. Worked out
    /// again when the model, the rule set or the classifications changed.
    fn sorted_by(&self, name: &str) -> Option<Sorted> {
        let model = self.model.clone()?;
        let classification = self.classification(name)?;
        let stamp = (model.id, self.collab.classify.generation, self.collab.rule_set);
        if let Some((m, g, r, sorted)) = self.collab.classify.sorted.lock().ok()?.get(name) {
            if (*m, *g, *r) == stamp {
                return Some(sorted.clone());
            }
        }
        let mut sorted = HashMap::new();
        for (id, layer) in App::inform_elements(&model) {
            let mut took = classification.classes.iter().enumerate().filter_map(|(c, class)| Some((c, class.rules.iter().position(|rule| self.class_rule_takes(&model, id, layer, rule))?)));
            let took: Vec<(usize, usize)> = if classification.all { took.collect() } else { took.next().into_iter().collect() };
            if !took.is_empty() {
                sorted.insert(id, took);
            }
        }
        let sorted: Sorted = Arc::new(sorted);
        if let Ok(mut cache) = self.collab.classify.sorted.lock() {
            cache.insert(name.to_string(), (stamp.0, stamp.1, stamp.2, sorted.clone()));
        }
        Some(sorted)
    }

    /// The clash tests of the matrix of classes of the rule set at place `k`: read with its own
    /// classifications, also when another is in use.
    fn class_clash_tests_of(&mut self, k: usize) -> Vec<ClashRule> {
        let Some(rules) = self.collab.rule_sets.get(k).filter(|r| r.class_matrix.iter().any(|p| p.on)).cloned() else { return Vec::new() };
        let (used, edited) = (std::mem::replace(&mut self.collab.rule_set, k), std::mem::replace(&mut self.collab.show_clash_advanced, false));
        let tests = self.class_clash_tests(&rules);
        (self.collab.rule_set, self.collab.show_clash_advanced) = (used, edited);
        tests
    }

    /// The clash tests of the matrix of classes, for the models open: each pair on whose two
    /// sides take elements, as a test of those elements against each other.
    fn class_clash_tests(&self, rules: &RuleSet) -> Vec<ClashRule> {
        let Some(model) = self.model.clone() else { return Vec::new() };
        let elements = App::inform_elements(&model);
        let mut tests = Vec::new();
        for pair in rules.class_matrix.iter().filter(|p| p.on && !p.a.trim().is_empty() && !p.b.trim().is_empty()) {
            let Some(classification) = rules.classifications.iter().find(|c| c.name == pair.classification) else { continue };
            let Some(sorted) = self.sorted_by(&pair.classification) else { continue };
            let side = |pattern: &str| -> Vec<u64> {
                let wanted: Vec<bool> = classification.classes.iter().map(|c| fits(pattern, &c.code)).collect();
                let mut ids: Vec<u64> = elements.iter().filter(|(id, _)| sorted.get(id).is_some_and(|took| took.iter().any(|&(c, _)| wanted[c]))).map(|&(id, _)| id).collect();
                ids.sort_unstable();
                ids
            };
            let (a, b) = (side(&pair.a), side(&pair.b));
            if a.is_empty() || b.is_empty() {
                continue;
            }
            tests.push(ClashRule {
                name: pair.name(),
                a: Selector { only: a, ..Selector::default() },
                b: Selector { only: b, ..Selector::default() },
                tolerance_mm: pair.tolerance_mm,
                between_models: rules.matrix_between_models,
                severity: pair.severity,
                accept: pair.accept,
                ..ClashRule::default()
            });
        }
        tests
    }

    /// The labels a clash's issue carries: the class of each of its elements, in every
    /// classification of the rule set.
    fn class_labels(&self, ids: &[u64]) -> Vec<String> {
        let mut labels: Vec<String> = Vec::new();
        for c in self.collab.rules().map(|r| r.classifications.clone()).unwrap_or_default() {
            let Some(sorted) = self.sorted_by(&c.name) else { continue };
            for &(class, _) in ids.iter().filter_map(|id| sorted.get(id)).flatten() {
                let class = c.classes[class].label();
                if !labels.contains(&class) {
                    labels.push(class);
                }
            }
        }
        labels
    }

    fn pair_mut(&mut self, k: usize) -> Option<&mut ClassPair> {
        self.collab.rules_mut()?.class_matrix.get_mut(k)
    }

    /// Element `id`'s class in the classification of property `key` (`@classification:<name>`);
    /// all of them where it has more.
    fn class_value(&self, id: u64, key: &str) -> Option<String> {
        let name = key.strip_prefix(CLASSIFICATION)?;
        let sorted = self.sorted_by(name)?;
        let classes = &self.classification(name)?.classes;
        let labels: Vec<String> = sorted.get(&id)?.iter().filter_map(|&(c, _)| Some(classes.get(c)?.label())).collect();
        (!labels.is_empty()).then(|| labels.join(BETWEEN_CLASSES))
    }

    /// The classifications changed: the elements are sorted again, and what shows them is
    /// drawn again (the properties to choose from, the colours, a view by rules).
    fn classes_changed(&mut self) {
        self.collab.classify.generation += 1;
        self.collab.inform.forget_keys();
        let colour_by = self.collab.inform.colour_by.clone();
        if colour_by.starts_with(CLASSIFICATION) {
            self.colour_by(&colour_by);
        }
        self.collab.views.forget_taken();
        self.update_units();
    }

    fn classification_mut(&mut self) -> Option<&mut Classification> {
        let k = self.collab.classify.picked;
        self.collab.rules_mut()?.classifications.get_mut(k)
    }

    fn class_mut(&mut self, c: usize) -> Option<&mut ClassDef> {
        self.classification_mut()?.classes.get_mut(c)
    }

    fn class_rule_mut(&mut self, c: usize, r: usize) -> Option<&mut ClassRule> {
        self.class_mut(c)?.rules.get_mut(r)
    }

    /// Adds `classification` to the rule set (a name of its own) and shows it.
    fn add_classification(&mut self, mut classification: Classification) -> Result<usize, String> {
        let rules = self.collab.rules_mut().ok_or("no rule set")?;
        let base = if classification.name.trim().is_empty() { "Classificatie".to_string() } else { classification.name.trim().to_string() };
        let mut name = base.clone();
        let mut n = 2;
        while rules.classifications.iter().any(|c| c.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        classification.name = name;
        rules.classifications.push(classification);
        let k = rules.classifications.len() - 1;
        self.collab.classify.picked = k;
        self.collab.classify.open = None;
        Ok(k)
    }

    fn classify_handle(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        let changes = !matches!(
            event,
            Event::Pick(_) | Event::Filter(_) | Event::Open(_) | Event::Select(_) | Event::ColourBy | Event::Import | Event::Export | Event::Exported(_)
                | Event::AddPair | Event::RemovePair(_) | Event::PairA(..) | Event::PairB(..) | Event::PairTolerance(..) | Event::PairSeverity(..) | Event::PairAccept(..) | Event::PairOn(..)
        );
        match event {
            Event::Pick(k) => {
                self.collab.classify.picked = k;
                self.collab.classify.open = None;
            }
            Event::New => {
                let blank = Classification { all: false, name: l.text("Classificatie", "Classification").to_string(), classes: vec![ClassDef { code: "1".into(), name: l.text("Klasse", "Class").to_string(), colour: Some([214, 40, 40]), rules: vec![ClassRule::default()] }] };
                if let Err(e) = self.add_classification(blank) {
                    self.collab_note(Tone::Warning, e);
                }
                self.collab.classify.open = Some(0);
            }
            Event::Example => {
                if let Err(e) = self.add_classification(Classification::nl_sfb()) {
                    self.collab_note(Tone::Warning, e);
                }
            }
            Event::Remove => {
                let k = self.collab.classify.picked;
                let key = self.collab.rules().and_then(|r| r.classifications.get(k)).map(|c| key_of(&c.name));
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.classifications.len()) {
                    rules.classifications.remove(k);
                }
                self.collab.classify.picked = k.saturating_sub(1);
                if key.is_some_and(|key| key == self.collab.inform.colour_by) {
                    self.colour_by("");
                }
            }
            Event::Name(name) => {
                // what was coloured by its old name follows it
                let was = self.classification_mut().map(|c| std::mem::replace(&mut c.name, name.clone()));
                if was.is_some_and(|was| key_of(&was) == self.collab.inform.colour_by) {
                    self.collab.inform.colour_by = key_of(&name);
                }
            }
            Event::Open(c) => self.collab.classify.open = c,
            Event::AddClass => {
                if let Some(cl) = self.classification_mut() {
                    let colour = crate::inform::colour(cl.classes.len());
                    cl.classes.push(ClassDef { code: (cl.classes.len() + 1).to_string(), colour: Some(colour), rules: vec![ClassRule::default()], ..ClassDef::default() });
                    let k = cl.classes.len() - 1;
                    self.collab.classify.open = Some(k);
                }
            }
            Event::RemoveClass(c) => {
                if let Some(cl) = self.classification_mut().filter(|cl| c < cl.classes.len()) {
                    cl.classes.remove(c);
                }
                self.collab.classify.open = None;
            }
            Event::MoveClass(c, by) => {
                if let Some(cl) = self.classification_mut() {
                    let to = c as i32 + by;
                    if c < cl.classes.len() && to >= 0 && (to as usize) < cl.classes.len() {
                        cl.classes.swap(c, to as usize);
                        self.collab.classify.open = Some(to as usize);
                    }
                }
            }
            Event::All(on) => {
                if let Some(cl) = self.classification_mut() {
                    cl.all = on;
                }
            }
            Event::Filter(filter) => {
                self.collab.classify.filter = filter;
                self.collab.finding_page = 0;
            }
            Event::Code(c, code) => {
                if let Some(class) = self.class_mut(c) {
                    class.code = code;
                }
            }
            Event::ClassName(c, name) => {
                if let Some(class) = self.class_mut(c) {
                    class.name = name;
                }
            }
            Event::Colour(c, pick) => {
                if let Some(class) = self.class_mut(c) {
                    class.colour = pick.value;
                }
            }
            Event::AddRule(c) => {
                if let Some(class) = self.class_mut(c) {
                    class.rules.push(ClassRule::default());
                }
            }
            Event::RemoveRule(c, r) => {
                if let Some(class) = self.class_mut(c).filter(|class| r < class.rules.len()) {
                    class.rules.remove(r);
                }
            }
            Event::RuleSide(c, r, side) => {
                if let Some(rule) = self.class_rule_mut(c, r) {
                    rule.take = side.selector;
                }
            }
            Event::AddCondition(c, r) => {
                if let Some(rule) = self.class_rule_mut(c, r) {
                    rule.conditions.push(Condition { property: String::new(), value: "*".into() });
                }
            }
            Event::RemoveCondition(c, r, k) => {
                if let Some(rule) = self.class_rule_mut(c, r).filter(|rule| k < rule.conditions.len()) {
                    rule.conditions.remove(k);
                }
            }
            Event::ConditionKey(c, r, k, key) => {
                if let Some(condition) = self.class_rule_mut(c, r).and_then(|rule| rule.conditions.get_mut(k)) {
                    condition.property = key.key;
                }
            }
            Event::ConditionValue(c, r, k, value) => {
                if let Some(condition) = self.class_rule_mut(c, r).and_then(|rule| rule.conditions.get_mut(k)) {
                    condition.value = value;
                }
            }
            Event::Select(class) => {
                let Some(name) = self.collab.rules().and_then(|r| r.classifications.get(self.collab.classify.picked)).map(|c| c.name.clone()) else { return Task::none() };
                let Some(model) = self.model.clone() else { return Task::none() };
                let sorted = self.sorted_by(&name).unwrap_or_default();
                let ids: Vec<u64> = App::inform_elements(&model).into_iter().map(|(id, _)| id).filter(|id| match class {
                    Some(class) => sorted.get(id).is_some_and(|took| took.iter().any(|&(c, _)| c == class)),
                    None => !sorted.contains_key(id),
                }).collect();
                if self.collab.isolate {
                    self.collab_go_to(ids);
                } else {
                    self.sel.clear();
                    self.sel.extend(ids.into_iter().map(Pickable::Element));
                    self.selection_changed();
                }
            }
            Event::ColourBy => {
                if let Some(name) = self.collab.rules().and_then(|r| r.classifications.get(self.collab.classify.picked)).map(|c| c.name.clone()) {
                    self.collab.views.shown = None;
                    self.show_rule_view(None);
                    self.colour_by(&key_of(&name));
                }
            }
            Event::Import => {
                return ask_file(|| rfd::AsyncFileDialog::new().add_filter("JSON", &["json"]), false, |path| Message::Collab(crate::panel::Event::Classes(Event::Imported(path))));
            }
            Event::Imported(None) | Event::Exported(None) => {}
            Event::Imported(Some(path)) => match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| Classification::read(&text)) {
                Ok(classification) => {
                    let count = classification.classes.len();
                    match self.add_classification(classification) {
                        Ok(_) => self.collab_note(Tone::Success, format!("{count} {}", l.text("klassen ingelezen", "classes read"))),
                        Err(e) => self.collab_note(Tone::Warning, e),
                    }
                }
                Err(e) => self.collab_note(Tone::Error, e),
            },
            Event::Export => {
                let name = self.collab.rules().and_then(|r| r.classifications.get(self.collab.classify.picked)).map(|c| format!("{}.json", c.name)).unwrap_or_else(|| "classification.json".into());
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("JSON", &["json"]).set_file_name(name.clone()), true, |path| Message::Collab(crate::panel::Event::Classes(Event::Exported(path))));
            }
            Event::AddPair => {
                let Some(name) = self.collab.rules().and_then(|r| r.classifications.get(self.collab.classify.picked)).map(|c| c.name.clone()) else { return Task::none() };
                if let Some(rules) = self.collab.rules_mut() {
                    rules.class_matrix.push(ClassPair { classification: name, a: "5*".into(), b: "2*".into(), ..ClassPair::default() });
                }
            }
            Event::RemovePair(k) => {
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.class_matrix.len()) {
                    rules.class_matrix.remove(k);
                }
            }
            Event::PairA(k, text) => {
                if let Some(pair) = self.pair_mut(k) {
                    pair.a = text;
                }
            }
            Event::PairB(k, text) => {
                if let Some(pair) = self.pair_mut(k) {
                    pair.b = text;
                }
            }
            Event::PairTolerance(k, pick) => {
                if let Some(pair) = self.pair_mut(k) {
                    pair.tolerance_mm = pick.value as f32;
                }
            }
            Event::PairSeverity(k, pick) => {
                if let Some(pair) = self.pair_mut(k) {
                    pair.severity = pick.value;
                }
            }
            Event::PairAccept(k, on) => {
                if let Some(pair) = self.pair_mut(k) {
                    pair.accept = on;
                }
            }
            Event::PairOn(k, on) => {
                if let Some(pair) = self.pair_mut(k) {
                    pair.on = on;
                }
            }
            Event::Exported(Some(path)) => {
                let Some(classification) = self.collab.rules().and_then(|r| r.classifications.get(self.collab.classify.picked)).cloned() else { return Task::none() };
                match std::fs::write(&path, classification.write()) {
                    Ok(()) => self.collab_note(Tone::Success, format!("{} {}", l.text("Classificatie bewaard in", "Classification saved in"), path.display())),
                    Err(e) => self.collab_note(Tone::Error, format!("{}: {e}", path.display())),
                }
            }
        }
        if changes {
            self.classes_changed();
        }
        Task::none()
    }

    /// The remote's `collab_classification`: list, add the NL-SfB start, save one given as JSON,
    /// remove one, report how many elements each class has per model and which have none, and
    /// colour the model by one.
    fn classify_command(&mut self, a: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let index = a.get("index").and_then(|v| v.as_u64()).map(|v| v as usize);
        let list = |app: &App| json!(app.collab.rules().map(|r| r.classifications.iter().enumerate().map(|(k, c)| json!({ "index": k, "name": c.name, "classes": c.classes.len() })).collect::<Vec<_>>()));
        let pick = |app: &mut App| -> Result<String, String> {
            let k = index.unwrap_or(app.collab.classify.picked);
            app.collab.classify.picked = k;
            app.collab.rules().and_then(|r| r.classifications.get(k)).map(|c| c.name.clone()).ok_or_else(|| format!("no classification {k}"))
        };
        match a.get("action").and_then(|v| v.as_str()).unwrap_or("list") {
            "list" => {
                // what the project file keeps of them: all of the rule set in use, written with the project
                let kept = self.project_classes();
                Ok(json!({ "classifications": list(self), "kept_in_project": { "classifications": kept.classifications.len(), "pairs": kept.matrix.len() } }))
            }
            "example" => {
                let k = self.add_classification(Classification::nl_sfb())?;
                self.classes_changed();
                Ok(json!({ "index": k, "classifications": list(self) }))
            }
            "save" => {
                let classification: Classification = serde_json::from_value(a.get("classification").cloned().ok_or("give the classification: {name, classes: [{code, name, colour: [r,g,b], rules: [{take: {classes: [\"IfcWall*\"]}, conditions: [{property, value}]}]}]}")?).map_err(|e| format!("classification: {e}"))?;
                let k = match index {
                    Some(k) => {
                        let rules = self.collab.rules_mut().ok_or("no rule set")?;
                        let slot = rules.classifications.get_mut(k).ok_or_else(|| format!("no classification {k}"))?;
                        *slot = classification;
                        k
                    }
                    None => self.add_classification(classification)?,
                };
                self.classes_changed();
                Ok(json!({ "index": k, "classifications": list(self) }))
            }
            "remove" => {
                self.collab.classify.picked = index.ok_or("give the classification's index")?;
                let _ = self.classify_handle(Event::Remove);
                Ok(json!({ "classifications": list(self) }))
            }
            "colour" => {
                let name = pick(self)?;
                let _ = self.classify_handle(Event::ColourBy);
                Ok(json!({ "coloured_by": name }))
            }
            "report" => {
                let name = pick(self)?;
                let model = self.model.clone().ok_or("open a model first")?;
                let classification = self.classification(&name).cloned().ok_or("no classification")?;
                let sorted = self.sorted_by(&name).unwrap_or_default();
                let file = |id: u64, layer: usize| self.inform_value(&model, id, layer, crate::inform::MODEL).unwrap_or_default();
                let mut per_class: Vec<HashMap<String, usize>> = vec![HashMap::new(); classification.classes.len()];
                let mut unclassified = Vec::new();
                for (id, layer) in App::inform_elements(&model) {
                    match sorted.get(&id) {
                        Some(took) => took.iter().for_each(|&(c, _)| *per_class[c].entry(file(id, layer)).or_default() += 1),
                        None => unclassified.push((id, layer)),
                    }
                }
                let field = |id: u64, key: &str| model.props.get(&id).and_then(|p| crate::panel::field(p, key)).unwrap_or_default().to_string();
                Ok(json!({
                    "classification": name,
                    "classes": classification.classes.iter().zip(&per_class).map(|(c, models)| json!({ "code": c.code, "name": c.name, "elements": models.values().sum::<usize>(), "per_model": models })).collect::<Vec<_>>(),
                    "unclassified": unclassified.len(),
                    "unclassified_first": unclassified.iter().take(100).map(|&(id, layer)| json!({ "id": id, "class": self.inform_value(&model, id, layer, crate::inform::CLASS), "name": field(id, "Name"), "global_id": field(id, "GlobalId"), "model": file(id, layer) })).collect::<Vec<_>>(),
                }))
            }
            "matrix" => Ok(json!({ "pairs": self.collab.rules().map(|r| r.class_matrix.iter().enumerate().map(|(k, p)| json!({ "index": k, "pair": p })).collect::<Vec<_>>()) })),
            "pair" => {
                let pair: ClassPair = serde_json::from_value(a.get("pair").cloned().ok_or("give the pair: {classification, a: \"5*\", b: \"2*\", tolerance_mm, severity: critical|moderate|low, accept, on}")?).map_err(|e| format!("pair: {e}"))?;
                let rules = self.collab.rules_mut().ok_or("no rule set")?;
                let k = match index.filter(|&k| k < rules.class_matrix.len()) {
                    Some(k) => {
                        rules.class_matrix[k] = pair;
                        k
                    }
                    None => {
                        rules.class_matrix.push(pair);
                        rules.class_matrix.len() - 1
                    }
                };
                Ok(json!({ "index": k }))
            }
            "pair_remove" => {
                let _ = self.classify_handle(Event::RemovePair(index.ok_or("give the pair's index")?));
                Ok(json!({ "pairs": self.collab.rules().map(|r| r.class_matrix.len()) }))
            }
            other => Err(format!("collab_classification: unknown action {other} (list, example, save, remove, colour, report, matrix, pair, pair_remove)")),
        }
    }

    /// The Classification tab: the classifications of the rule set, the classes of the one
    /// picked with how many elements each takes, a class opened with its rules and conditions,
    /// and what no class takes.
    fn classify_panel<'a>(&'a self, look: Look, l: Language, sides: &'a [Side]) -> Element<'a, Message> {
        let state = &self.collab.classify;
        let p = self.theme.palette();
        let go = |e: Event| Message::Collab(crate::panel::Event::Classes(e));
        let all = self.collab.rules().map(|r| r.classifications.as_slice()).unwrap_or(&[]);
        let mut out = column![w::heading(look, l.text("Classificatie op regels", "Classification by rules"), 13.0)].spacing(4);
        let tools = row![
            w::button(look, l.text("Nieuw", "New"), K::Secondary, D::Compact, None, Some(go(Event::New))),
            w::button(look, l.text("NL-SfB-voorbeeld", "NL-SfB example"), K::Quiet, D::Compact, None, Some(go(Event::Example))),
            w::button(look, l.text("Importeren…", "Import…"), K::Quiet, D::Compact, None, Some(go(Event::Import))),
        ]
        .spacing(4)
        .wrap();
        let Some(classification) = all.get(state.picked) else {
            return out
                .push(w::secondary(look, l.text(
                    "Een classificatie deelt elk element van elk model in volgens regels (klasse, type, laag, eigenschappen), zonder de bestanden te veranderen. De klasse wordt een eigenschap om op te kleuren, te tellen en te selecteren. Ze gaat mee met de regelset.",
                    "A classification puts every element of every model in a class by rules (class, type, layer, properties), without changing the files. The class becomes a property to colour, count and select by. It goes with the rule set.",
                )))
                .push(tools)
                .into();
        };
        // the classifications of the rule set, one picked (a project has one or a few)
        let mut picks = row![].spacing(4);
        for (k, c) in all.iter().enumerate() {
            let on = k == state.picked;
            picks = picks.push(named(button(iced::widget::text(c.name.clone()).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(go(Event::Pick(k))), Node::new(Role::Tab, c.name.clone()).selected(on)));
        }
        out = out
            .push(row![picks.wrap(), Space::new().width(Length::Fill), w::button(look, l.text("Weg", "Remove"), K::Danger, D::Compact, None, Some(go(Event::Remove)))].spacing(4).align_y(Alignment::Center))
            .push(tools)
            .push(row![w::secondary(look, l.text("Naam", "Name")).width(90), container(w::text_field(look, l.text("Naam", "Name"), &classification.name, Some(move |t: String| go(Event::Name(t))), D::Compact, None)).width(Length::Fill)].spacing(4).align_y(Alignment::Center));
        let sorted = self.sorted_by(&classification.name).unwrap_or_default();
        // how many elements each class has per open model, and those without one
        let which = |id: u64| self.model.as_ref().map_or(0, |m| m.element_key(id).model);
        let mut per_model: Vec<BTreeMap<u32, usize>> = vec![BTreeMap::new(); classification.classes.len()];
        for (&id, took) in sorted.iter() {
            took.iter().for_each(|&(c, _)| *per_model[c].entry(which(id)).or_default() += 1);
        }
        let counts: Vec<usize> = per_model.iter().map(|m| m.values().sum()).collect();
        let (mut total, mut none_per_model) = (0usize, BTreeMap::<u32, usize>::new());
        for (id, _) in self.model.as_ref().map(|m| App::inform_elements(m)).unwrap_or_default() {
            total += 1;
            if !sorted.contains_key(&id) {
                *none_per_model.entry(which(id)).or_default() += 1;
            }
        }
        // the totals per model, said under a class where more models are open
        let models = |totals: &BTreeMap<u32, usize>| -> Vec<String> {
            if self.models.len() < 2 {
                return Vec::new();
            }
            let name = |k: u32| self.models.get(k as usize).and_then(|e| e.model.path.file_name()).map_or_else(|| (k + 1).to_string(), |n| n.to_string_lossy().into_owned());
            totals.iter().map(|(&k, n)| format!("{} · {n}", name(k))).collect()
        };
        out = out.push(
            row![
                w::secondary(look, format!("{} {} · {} {}", sorted.len(), l.text("ingedeeld", "classified"), total.saturating_sub(sorted.len()), l.text("niet", "not"))).width(Length::Fill),
                w::button(look, l.text("Inkleuren", "Colour"), K::Secondary, D::Compact, None, self.model.is_some().then(|| go(Event::ColourBy))),
                w::button(look, l.text("Exporteren…", "Export…"), K::Quiet, D::Compact, None, Some(go(Event::Export))),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
        out = out.push(w::checkbox(look, l.text("Alle treffers: een element mag in meer klassen", "All matches: an element may be in more classes"), classification.all, Some(move |on| go(Event::All(on)))));
        // the element selected: which class took it, and by which rule
        if let [Pickable::Element(id)] = self.sel.items() {
            let said = match sorted.get(id) {
                Some(took) => format!("{}: {}", l.text("Selectie", "Selection"), took.iter().map(|&(c, r)| format!("{} · {} {}", classification.classes[c].label(), l.text("regel", "rule"), r + 1)).collect::<Vec<_>>().join(", ")),
                None => format!("{}: {}", l.text("Selectie", "Selection"), l.text("niet ingedeeld", "not classified")),
            };
            out = out.push(w::secondary(look, said));
        }
        out = out.push(w::divider(look));
        let colour_list = crate::rule_views::colour_choices(l);
        for (c, class) in classification.classes.iter().enumerate() {
            let open = state.open == Some(c);
            let [r, g, b] = class.colour.unwrap_or(crate::inform::colour(c));
            let swatch = container(Space::new().width(14).height(14)).style(move |_| container::Style {
                background: Some(iced::Background::Color(iced::Color::from_rgb8(r, g, b))),
                border: iced::Border { color: p.border, width: 1.0, radius: 2.0.into() },
                ..Default::default()
            });
            let line = row![swatch, w::body(look, class.label()).width(Length::Fill), w::secondary(look, counts[c].to_string())].spacing(6).align_y(Alignment::Center);
            out = out.push(
                row![
                    named(button(line).width(Length::Fill).padding([3, 6]).style(move |_, s| p.ribbon_button(open, s)).on_press(go(Event::Open((!open).then_some(c)))), Node::new(Role::Row, format!("{}: {}", class.label(), counts[c])).selected(open)),
                    w::button(look, l.text("Selecteren", "Select"), K::Quiet, D::Compact, None, (counts[c] > 0).then(|| go(Event::Select(Some(c))))),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            );
            if !open {
                continue;
            }
            for line in models(&per_model[c]) {
                out = out.push(container(w::secondary(look, line)).padding(iced::Padding { left: 26.0, ..iced::Padding::ZERO }));
            }
            let colour_now = colour_list.iter().find(|p| p.value == class.colour).cloned();
            let mut detail = column![
                row![
                    container(w::text_field(look, l.text("Code", "Code"), &class.code, Some(move |t: String| go(Event::Code(c, t))), D::Compact, None)).width(70),
                    container(w::text_field(look, l.text("Naam", "Name"), &class.name, Some(move |t: String| go(Event::ClassName(c, t))), D::Compact, None)).width(Length::Fill),
                ]
                .spacing(4),
                row![
                    {
                        // a colour of the class's own (one read from a file) under the list, as its code
                        let own = class.colour.filter(|_| colour_now.is_none()).map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
                        let mut choice = column![container(w::select_named(look, l.text("Kleur", "Colour"), colour_list, colour_now, move |p: Pick<Option<[u8; 3]>>| go(Event::Colour(c, p)), D::Compact)).width(Length::Fill)].spacing(1).width(Length::Fill);
                        if let Some(own) = own {
                            choice = choice.push(w::secondary(look, own));
                        }
                        choice
                    },
                    w::button(look, "↑", K::Quiet, D::Compact, None, (c > 0).then(|| go(Event::MoveClass(c, -1)))),
                    w::button(look, "↓", K::Quiet, D::Compact, None, (c + 1 < classification.classes.len()).then(|| go(Event::MoveClass(c, 1)))),
                    w::button(look, l.text("Klasse weg", "Remove class"), K::Danger, D::Compact, None, Some(go(Event::RemoveClass(c)))),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            ]
            .spacing(4);
            let keys = &self.collab.inform.keys;
            for (r, rule) in class.rules.iter().enumerate() {
                let side = sides.iter().find(|s| s.selector == rule.take).cloned();
                let mut choice = column![container(w::select_named(look, l.text("Elementen", "Elements"), sides, side.clone(), move |s: Side| go(Event::RuleSide(c, r, s)), D::Compact)).width(Length::Fill)].spacing(1).width(Length::Fill);
                if side.is_none() {
                    choice = choice.push(w::secondary(look, rule.take.summary(l.text("alles", "everything"))));
                }
                detail = detail.push(
                    row![w::body(look, format!("{} {}", l.text("Regel", "Rule"), r + 1)).width(Length::Fill), w::button(look, l.text("Weg", "Remove"), K::Danger, D::Compact, None, Some(go(Event::RemoveRule(c, r))))].spacing(4).align_y(Alignment::Center),
                );
                detail = detail.push(row![w::secondary(look, l.text("Elementen", "Elements")).width(70), choice].spacing(4).align_y(Alignment::Center));
                for (k, condition) in rule.conditions.iter().enumerate() {
                    let now = keys.iter().find(|key| key.key == condition.property).cloned();
                    // a property these models do not have stays, said under the list
                    let missing = now.is_none() && !condition.property.is_empty();
                    let mut property = column![container(w::select_named(look, l.text("Eigenschap", "Property"), keys.as_slice(), now, move |key: Key| go(Event::ConditionKey(c, r, k, key)), D::Compact)).width(Length::Fill)].spacing(1).width(Length::FillPortion(3));
                    if missing {
                        property = property.push(w::secondary(look, condition.property.clone()));
                    }
                    detail = detail.push(
                        row![
                            w::secondary(look, l.text("en", "and")).width(70),
                            property,
                            container(w::text_field(look, l.text("waarde, * ? |", "value, * ? |"), &condition.value, Some(move |t: String| go(Event::ConditionValue(c, r, k, t))), D::Compact, None)).width(Length::FillPortion(2)),
                            w::button(look, "×", K::Quiet, D::Compact, None, Some(go(Event::RemoveCondition(c, r, k)))),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    );
                    if let Some(wrong) = crate::collab::rules::pattern_error(&condition.value) {
                        detail = detail.push(site::chip(look, &format!("{}: {wrong}", l.text("Geen geldige reguliere expressie", "Not a valid regular expression")), Some(Tone::Error)));
                    }
                }
                detail = detail.push(w::button(look, l.text("Voorwaarde toevoegen", "Add condition"), K::Quiet, D::Compact, None, Some(go(Event::AddCondition(c, r)))));
            }
            detail = detail.push(w::button(look, l.text("Regel toevoegen", "Add rule"), K::Quiet, D::Compact, None, Some(go(Event::AddRule(c)))));
            out = out.push(container(detail).padding([4, 0]));
        }
        let unclassified = total.saturating_sub(sorted.len());
        out = out.push(
            row![
                w::body(look, l.text("Niet ingedeeld", "Not classified")).width(Length::Fill),
                w::secondary(look, unclassified.to_string()),
                w::button(look, l.text("Selecteren", "Select"), K::Quiet, D::Compact, None, (unclassified > 0).then(|| go(Event::Select(None)))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        for line in models(&none_per_model) {
            out = out.push(container(w::secondary(look, line)).padding(iced::Padding { left: 26.0, ..iced::Padding::ZERO }));
        }
        out.push(w::button(look, l.text("Klasse toevoegen", "Add class"), K::Secondary, D::Compact, None, Some(go(Event::AddClass))))
        .push(w::secondary(look, l.text(
            "De eerste klasse die een element neemt, wint: zet de nauwste bovenaan. Waarden: * voor alles, ? voor één teken, | tussen keuzes, hoofdletters maken niet uit. Tussen schuine strepen staat een reguliere expressie: /^W-\\d{3}/.",
            "The first class that takes an element wins: put the narrowest on top. Values: * for anything, ? for one character, | between choices, any case. Between slashes stands a regular expression: /^W-\\d{3}/.",
        )))
        .push(self.class_matrix_panel(look, l, &classification.name))
        .into()
    }

    /// The matrix of classes of the classification shown: its pairs, each two codes (`5*`),
    /// how far they may cross, how much a clash weighs, whether it is agreed to at once.
    fn class_matrix_panel<'a>(&'a self, look: Look, l: Language, name: &str) -> Element<'a, Message> {
        let go = |e: Event| Message::Collab(crate::panel::Event::Classes(e));
        let lists = pair_lists(l);
        let mut out = column![w::divider(look), w::heading(look, l.text("Clashmatrix per klasse", "Clash matrix by class"), 13.0)].spacing(4);
        let pairs = self.collab.rules().map(|r| r.class_matrix.as_slice()).unwrap_or(&[]);
        let tests = self.collab.rules().map(|r| self.class_clash_tests(r)).unwrap_or_default();
        let ours: Vec<(usize, &ClassPair)> = pairs.iter().enumerate().filter(|(_, p)| p.classification == name).collect();
        if ours.is_empty() {
            out = out.push(w::secondary(look, l.text(
                "Test klassen tegen elkaar, met codes of groepen (5* tegen 2*): per paar een tolerantie, hoe zwaar een clash weegt en of hij meteen akkoord is (een wandcontactdoos in een wand). De paren lopen mee met Clashes zoeken.",
                "Test classes against each other, by codes or groups (5* against 2*): per pair a tolerance, how much a clash weighs and whether it is agreed to at once (a socket box in a wall). The pairs run with Find clashes.",
            )));
        }
        for (k, pair) in ours {
            let runs = tests.iter().find(|t| t.name == pair.name()).map_or(0, |t| t.a.only.len() + t.b.only.len());
            let tolerance = lists.tolerances.iter().find(|p| p.value as f32 == pair.tolerance_mm).cloned();
            let severity = lists.severities.iter().find(|p| p.value == pair.severity).cloned();
            out = out.push(
                column![
                    row![
                        container(w::text_field(look, "5*", &pair.a, Some(move |t: String| go(Event::PairA(k, t))), D::Compact, None)).width(Length::FillPortion(2)),
                        w::secondary(look, "×"),
                        container(w::text_field(look, "2*", &pair.b, Some(move |t: String| go(Event::PairB(k, t))), D::Compact, None)).width(Length::FillPortion(2)),
                        container(w::select_named(look, l.text("Tolerantie", "Tolerance"), lists.tolerances.as_slice(), tolerance, move |p: Pick<u32>| go(Event::PairTolerance(k, p)), D::Compact)).width(Length::FillPortion(2)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    row![
                        container(w::select_named(look, l.text("Ernst", "Severity"), lists.severities.as_slice(), severity, move |p: Pick<Severity>| go(Event::PairSeverity(k, p)), D::Compact)).width(Length::FillPortion(2)),
                        named(w::checkbox(look, l.text("Meteen akkoord", "Agreed at once"), pair.accept, Some(move |on| go(Event::PairAccept(k, on)))), Node::new(Role::CheckBox, l.text("Meteen akkoord", "Agreed at once")).checked(pair.accept)),
                        named(w::checkbox(look, l.text("Aan", "On"), pair.on, Some(move |on| go(Event::PairOn(k, on)))), Node::new(Role::CheckBox, l.text("Aan", "On")).checked(pair.on)),
                        Space::new().width(Length::Fill),
                        w::button(look, l.text("Weg", "Remove"), K::Danger, D::Compact, None, Some(go(Event::RemovePair(k)))),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    w::secondary(look, if runs == 0 { l.text("geen elementen aan een van beide kanten", "no elements on one of the sides").to_string() } else { format!("{runs} {}", l.text("elementen in de test", "elements in the test")) }),
                ]
                .spacing(3),
            );
        }
        out.push(w::button(look, l.text("Paar toevoegen", "Add pair"), K::Quiet, D::Compact, None, Some(go(Event::AddPair)))).into()
    }
}
