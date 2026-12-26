//! The BIM Validator's work on the open project: issues (BCF), information checks (IDS, the
//! built-in model checks, the BIM basis ILS profile) and clash tests, kept together in a rule
//! set. The panel lists what each found; a click goes to it in the model.
//!
//! An issue goes to its viewpoint: the camera, what is selected, what is hidden and where the
//! model is cut. A new issue takes those from the view as it is, with a picture of it. BCF
//! writes its coordinates in metres in the model's own place, so they pass through the model's
//! origin on the way in and out.

mod clash_view;
pub use clash_view::ClashViewExt;
mod commands;
pub use commands::CommandsExt;
#[cfg(not(target_arch = "wasm32"))]
pub mod optimizer;
pub use optimizer::OptimizerExt;
mod events;
pub mod grip;
mod issue_list;
pub use issue_list::IssueListExt;
mod report_jobs;
pub use report_jobs::ReportJobsExt;
mod run;
pub use run::RunExt;
mod dropdown;
mod state;
mod update;
pub use update::ValidatorUpdateExt;
mod view;
pub use view::ValidatorViewExt;
mod viewpoints;
pub use viewpoints::ViewpointsExt;

pub mod packages;
pub use packages::{PackagesExt, PackagesExt2, PackagesExt3};


pub use crate::classify::Event as ClassEvent;
pub use events::*;
pub use run::*;
pub use state::*;
use view::*;

use crate::ext::validator::*;
use crate::app::{App, Message};
use crate::collab::clash::{self, Kind, Solid};
use crate::collab::rules::{ClashKind, ClashRule, Measure, RuleSet, Selector};
use crate::model::Model;
use crate::section::SectionPlane;
use crate::selection::Pickable;
use crate::units::UnitKey;
use bim_bcf::issues::{ClippingPlane, Issues, Lens, Topic, ViewCamera, Viewpoint};
use bim_validator_core::{IlsOptions, Severity, SpecificationResult, ValidationOptions, ValidationReport, ValidationStatus};
use glam::{DVec3, Vec3};
use iced::widget::{button, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D, Tone};
use openaec_ui::design::a11y::{node as named, Node, Role};
use openaec_ui::design::Look;
use openaec_ui::Language;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// The most clashes and findings a list shows; the reports hold all.
const SHOWN: usize = 300;
/// The room the box around a finding leaves around its element, as part of the element's own
/// half diagonal, and no less and no more than these (metres).
const FINDING_ROOM: f32 = 0.75;
const FINDING_ROOM_MIN: f32 = 0.5;
const FINDING_ROOM_MAX: f32 = 3.0;
/// The least and the most a rule set may ask a run to keep: a list of more than this is not
/// looked through, and would fill the memory.
const CLASH_LIMITS: std::ops::RangeInclusive<usize> = 1..=200_000;

pub use crate::app::kinds::validator::collab::State;
use crate::app::kinds::validator::collab::ClashTold;

/// Whether a rule set checks anything on a model (some only hold clash tests, and one's own set
/// starts out empty).
fn asks_checks(set: &RuleSet) -> bool {
    set.model_checks || set.ils || set.rooms.on || !set.ids.is_empty() || set.info_rules.iter().any(|r| r.on && !r.class.trim().is_empty() && !r.property.trim().is_empty()) || set.clashes.iter().any(|r| r.on && !is_clash(r))
}

/// Whether a test looks for clashes: elements in, too near, above or in the way of each other. The others (in
/// sight, steel around frames, a size, something that has to be inside) say how good a model is,
/// and run with the checks.
fn is_clash(rule: &ClashRule) -> bool {
    matches!(rule.kind, ClashKind::Hard | ClashKind::Clearance | ClashKind::Above | ClashKind::Free)
}

/// Whether a rule set holds clash tests: its own, pairs of its matrix or pairs of classes (on or
/// not: one that is off can be ticked).
fn asks_clashes(set: &RuleSet) -> bool {
    set.clashes.iter().any(is_clash) || !set.matrix.is_empty() || !set.class_matrix.is_empty()
}

/// What a side of a clash test takes, in words: the groups the app knows by their name.
fn side_words(side: &Selector, l: Language) -> String {
    use crate::collab::rules::{ARCHITECTURE, SERVICES, STRUCTURE};
    let bare = Selector { found_by: String::new(), ..side.clone() };
    let known = [(&STRUCTURE[..], l.text("constructie", "structure")), (&SERVICES[..], l.text("installaties", "services")), (&ARCHITECTURE[..], l.text("bouwkundig", "architecture"))];
    match known.iter().find(|(classes, _)| Selector::classes(classes) == bare) {
        Some((_, name)) if side.found_by.trim().is_empty() => name.to_string(),
        Some((_, name)) => format!("{name}, ↳ {}", side.found_by.trim()),
        None => side.summary(l.text("alles", "everything")),
    }
}

/// The two sides of a clash test in words, or the one of a test that has no second.
fn sides_words(rule: &ClashRule, l: Language) -> String {
    let words = match rule.kind {
        ClashKind::Measure => side_words(&rule.a, l),
        ClashKind::Must => format!("{} ∋ {}", side_words(&rule.a, l), side_words(&rule.b, l)),
        _ => format!("{} × {}", side_words(&rule.a, l), side_words(&rule.b, l)),
    };
    let mut letters = words.chars();
    letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

/// What a clash test is called as long as nobody named it: after what it takes.
fn auto_name(rule: &ClashRule, l: Language) -> String {
    if rule.within() && rule.a.is_all() {
        l.text("Alle elementen onderling", "All elements with each other").to_string()
    } else {
        sides_words(&ClashRule { kind: ClashKind::Hard, ..rule.clone() }, l)
    }
}

/// What a clash test looks for, in one line: between what, and when it is a clash.
fn test_says(rule: &ClashRule, l: Language) -> String {
    let n = |v: f32| v.to_string();
    let when = match rule.kind {
        ClashKind::Hard => format!("{} {} mm {}", l.text("meer dan", "more than"), n(rule.tolerance_mm), l.text("in elkaar", "into each other")),
        ClashKind::Clearance => format!("{} {} mm {}", l.text("minder dan", "less than"), n(rule.clearance_mm), l.text("ertussen", "apart")),
        ClashKind::Above => format!("{} {} mm {}", l.text("binnen", "within"), n(rule.clearance_mm), l.text("erboven", "above it")),
        ClashKind::Free => format!("{} {} mm {}", l.text("minder dan", "less than"), n(rule.clearance_mm), l.text("vrij", "free")),
        ClashKind::Sight => format!("{} {} m", l.text("niet te zien vanaf", "out of sight from"), n(rule.sight_m)),
        ClashKind::Frame => format!("{} {} mm", l.text("geen staal binnen", "no steel within"), n(rule.frame_reach_mm)),
        ClashKind::Measure | ClashKind::Must => {
            let mut said = crate::collab::measure::measure_name(rule.measure, l == Language::Dutch).to_string();
            for (bound, words) in [(rule.bound_min, l.text("minstens", "at least")), (rule.bound_max, l.text("hooguit", "at most"))] {
                if bound > 0.0 {
                    said += &format!(" {words} {} {}", n(bound), rule.measure.unit());
                }
            }
            said.trim_end().to_string()
        }
    };
    let mut says = format!("{} · {when}", sides_words(rule, l));
    if rule.between_models {
        says += l.text(" · tussen modellen", " · between models");
    }
    says
}

#[easy_ext::ext(StateExt)]
pub impl State {
    /// Whether the rule set at place `k` goes by its tests among the clash tests: it is one of
    /// the app's own that is named after the checks it holds as well.
    fn named_by_tests(&self, k: usize) -> bool {
        self.rule_sets.get(k).is_some_and(|set| set.clashes.iter().any(is_clash) && self.built_in_sets.iter().any(|b| b.name == set.name && asks_checks(b)))
    }

    /// What the rule set at place `k` is called among the clash tests.
    fn clash_set_name(&self, k: usize) -> String {
        let Some(set) = self.rule_sets.get(k) else { return String::new() };
        if self.named_by_tests(k) {
            set.clashes.iter().filter(|r| is_clash(r)).map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ")
        } else {
            set.name.clone()
        }
    }

    /// What the clash tests of the rule set at place `k` look for, in a line under its name.
    fn clash_set_says(&self, k: usize) -> String {
        let l = self.language;
        let Some(set) = self.rule_sets.get(k) else { return String::new() };
        let tests: Vec<&ClashRule> = set.clashes.iter().filter(|r| is_clash(r)).collect();
        match tests[..] {
            [test] if set.matrix.is_empty() => test_says(test, l),
            _ if Some(k) == self.custom_set => l.text("Je eigen clashtests.", "Your own clash tests.").to_string(),
            _ if self.named_by_tests(k) => format!("{} {}", tests.len(), l.text("tests", "tests")),
            _ => set.description.clone(),
        }
    }

    /// The tests of the checks ticked that look at the elements as they are drawn (escape route
    /// signs in sight, steel around frames), each named after its rule set as well when that is
    /// called otherwise.
    fn element_tests(&self) -> Vec<ClashRule> {
        let sets = self.check_set_places().into_iter().filter_map(|k| self.rule_sets.get(k));
        sets.flat_map(|set| {
            set.clashes.iter().filter(|r| r.on && !is_clash(r)).map(|r| ClashRule { name: if r.name == set.name { r.name.clone() } else { format!("{} · {}", set.name, r.name) }, ..r.clone() })
        })
        .collect()
    }

    /// The names that were not typed by anyone: those a test has by itself, and those of the
    /// tests the app comes with. A test keeps any other name when what it takes changes.
    fn nobody_named(&self, rule: &ClashRule) -> bool {
        rule.name.trim().is_empty() || rule.name == auto_name(rule, self.language) || self.built_in_sets.iter().flat_map(|s| &s.clashes).any(|r| r.name == rule.name)
    }

    /// Pictures are being taken, for a report or for issues made of clashes.
    fn picturing(&self) -> bool {
        self.report_job.is_some() || self.clash_shot_back.is_some()
    }

    /// The rule set in use; while the advanced clash settings show, the one they change.
    fn rules(&self) -> Option<&RuleSet> {
        self.rule_sets.get(if self.show_clash_advanced { self.clash_edit } else { self.rule_set })
    }

    fn rules_mut(&mut self) -> Option<&mut RuleSet> {
        self.rule_sets.get_mut(if self.show_clash_advanced { self.clash_edit } else { self.rule_set })
    }

    /// The rule sets ticked to clash, by place, as [`State::check_set_places`] for the checks.
    fn clash_set_places(&self) -> Vec<usize> {
        if !self.clash_sets_ticked {
            return if self.rule_sets.get(self.rule_set).is_some_and(asks_clashes) { vec![self.rule_set] } else { Vec::new() };
        }
        self.clash_sets.iter().copied().filter(|&k| self.rule_sets.get(k).is_some_and(asks_clashes)).collect()
    }

    /// The rule sets the clashes shown are of; before the first run the one in use.
    fn clash_memory_sets(&self) -> Vec<usize> {
        if self.clashed_sets.is_empty() { vec![self.rule_set] } else { self.clashed_sets.clone() }
    }

    /// The rule set a test of the last run is of, by its name in the list, and its name there.
    fn clash_test_of(&self, shown: &str) -> (usize, String) {
        let set = || self.clash_memory_sets().first().copied().unwrap_or(0);
        self.clash_tests.iter().find(|t| t.0 == shown).map_or_else(|| (set(), shown.to_string()), |t| (t.1, t.2.clone()))
    }

    /// The runs so far that compare with each other: those of the same rule sets together.
    fn clash_history(&self) -> Vec<&crate::collab::rules::ClashRun> {
        let sets = self.clash_memory_sets();
        let names: Vec<&str> = if sets.len() > 1 { sets.iter().filter_map(|&k| self.rule_sets.get(k)).map(|r| r.name.as_str()).collect() } else { Vec::new() };
        sets.first().and_then(|&k| self.rule_sets.get(k)).map(|r| r.clash_runs.iter().filter(|run| run.sets.iter().map(String::as_str).eq(names.iter().copied())).collect()).unwrap_or_default()
    }

    /// Everything ticked as one rule set, to write to a file: the checks as they run together,
    /// the clash tests of all the sets ticked, and of the one in use what else it has (its
    /// classifications, selection sets, takeoffs and views).
    fn rules_together(&self) -> Option<RuleSet> {
        let mut all = self.rule_sets.get(self.rule_set)?.clone();
        let (checks, clashes) = (self.check_set_places(), self.clash_set_places());
        let mut names: Vec<usize> = checks.clone();
        names.extend(clashes.iter().filter(|k| !checks.contains(k)));
        if checks != [self.rule_set] {
            let asked = self.check_rules().unwrap_or_else(|| RuleSet { model_checks: false, ..RuleSet::default() });
            (all.model_checks, all.ils, all.storey_pattern) = (asked.model_checks, asked.ils, asked.storey_pattern);
            (all.ids, all.info_rules, all.rooms) = (asked.ids, asked.info_rules, asked.rooms);
        }
        if clashes != [self.rule_set] {
            if !clashes.contains(&self.rule_set) {
                (all.clashes, all.matrix) = (Vec::new(), Vec::new());
                all.class_matrix.iter_mut().for_each(|p| p.on = false);
                (all.clash_memory, all.clash_runs) = (Vec::new(), Vec::new());
            }
            for set in clashes.iter().filter(|&&k| k != self.rule_set).filter_map(|&k| self.rule_sets.get(k)) {
                // the matrix of the first that has one stays a matrix; the pairs of another (its
                // disciplines and its tolerance are its own) go along as tests
                if all.matrix.is_empty() {
                    all.clashes.extend(set.clashes.iter().cloned());
                    (all.disciplines, all.matrix, all.matrix_columns) = (set.disciplines.clone(), set.matrix.clone(), set.matrix_columns.clone());
                    (all.matrix_tolerance_mm, all.matrix_between_models) = (set.matrix_tolerance_mm, set.matrix_between_models);
                } else {
                    all.clashes.extend(set.clashes.iter().filter(|r| !r.on).cloned());
                    all.clashes.extend(set.clash_rules());
                }
                all.auto_rerun |= set.auto_rerun;
                for c in &set.classifications {
                    if !all.classifications.iter().any(|own| own.name == c.name) {
                        all.classifications.push(c.clone());
                    }
                }
                all.class_matrix.extend(set.class_matrix.iter().cloned());
                for memo in &set.clash_memory {
                    if !all.clash_memory.iter().any(|m| m.key == memo.key) {
                        all.clash_memory.push(memo.clone());
                    }
                }
            }
        }
        // the tests that are checks go with the checks ticked, not with the clash tests
        if checks != [self.rule_set] || clashes != [self.rule_set] {
            all.clashes.retain(is_clash);
            all.clashes.extend(checks.iter().filter_map(|&k| self.rule_sets.get(k)).flat_map(|set| set.clashes.iter().filter(|r| !is_clash(r)).cloned()));
        }
        if names != [self.rule_set] && !names.is_empty() {
            all.name = names.iter().filter_map(|&k| self.rule_sets.get(k)).map(|r| r.name.as_str()).collect::<Vec<_>>().join(" + ");
            if names.len() > 1 {
                all.description = all.name.clone();
            }
        }
        Some(all)
    }

    /// The rule set Save writes: the one being changed while the advanced settings show, else
    /// everything ticked.
    fn rules_to_save(&self) -> Option<RuleSet> {
        if self.show_clash_advanced {
            self.rules().cloned()
        } else {
            self.rules_together()
        }
    }

    /// The rule sets ticked to check, by place: the one in use until one was ticked or unticked.
    /// A set that asks nothing (any more) does not count: it is not in the list to untick either.
    fn check_set_places(&self) -> Vec<usize> {
        if !self.check_sets_ticked {
            return vec![self.rule_set];
        }
        self.check_sets.iter().copied().filter(|&k| self.rule_sets.get(k).is_some_and(asks_checks)).collect()
    }

    /// What a check runs: the rule sets ticked taken together. A check that one of them asks is
    /// asked; their IDS files and own rules all count; of the room rules each measure comes from
    /// the first set that asks it, but one's own (Custom) set, taken last, overrules them all.
    fn check_rules(&self) -> Option<RuleSet> {
        let mut places = self.check_set_places();
        // one's own set last, to overrule
        places.sort_by_key(|&k| Some(k) == self.custom_set);
        let mut sets = places.iter().filter_map(|&k| Some((Some(k) == self.custom_set, self.rule_sets.get(k)?)));
        let (_, first) = sets.next()?;
        let mut all = first.clone();
        for (own, set) in sets {
            all.model_checks |= set.model_checks;
            all.ils |= set.ils;
            for ids in &set.ids {
                if !all.ids.contains(ids) {
                    all.ids.push(ids.clone());
                }
            }
            all.info_rules.extend(set.info_rules.iter().cloned());
            if set.rooms.on && !all.rooms.on {
                all.rooms = set.rooms.clone();
            } else if set.rooms.on {
                let (a, b) = (&mut all.rooms, &set.rooms);
                for (mine, theirs) in [
                    (&mut a.room_height, b.room_height), (&mut a.door_width, b.door_width), (&mut a.door_height, b.door_height),
                    (&mut a.escape_distance, b.escape_distance), (&mut a.threshold, b.threshold), (&mut a.ramp_run, b.ramp_run),
                    (&mut a.turning_circle, b.turning_circle), (&mut a.door_space, b.door_space), (&mut a.compartment_area, b.compartment_area),
                ] {
                    if *mine == 0.0 || (own && theirs != 0.0) {
                        *mine = theirs;
                    }
                }
            }
        }
        all.name = places.iter().filter_map(|&k| self.rule_sets.get(k)).map(|r| r.name.as_str()).collect::<Vec<_>>().join(" + ");
        Some(all)
    }

    /// What a check runs, split: what has no measures (model checks, the ILS profile, IDS files,
    /// own rules) of all ticked sets together, once; and for each ticked set that checks rooms,
    /// its room checks alone with its own measures and its name, so a room is held to each set
    /// and a finding says whose it is.
    fn check_plan(&self) -> Option<(RuleSet, Vec<RuleSet>)> {
        let mut base = self.check_rules()?;
        base.rooms.on = false;
        let rooms = self
            .check_set_places()
            .into_iter()
            .filter_map(|k| self.rule_sets.get(k))
            .filter(|set| set.rooms.on)
            .map(|set| RuleSet { name: set.name.clone(), rooms: set.rooms.clone(), model_checks: false, ils: false, ..RuleSet::default() })
            .collect();
        Some((base, rooms))
    }

    /// One's own rule set (Custom), which the advanced settings change: its place, made the
    /// first time it is asked for, with nothing in it yet.
    fn custom(&mut self) -> usize {
        if let Some(k) = self.custom_set.filter(|&k| k < self.rule_sets.len()) {
            return k;
        }
        let dutch = self.language == Language::Dutch;
        let t = |nl: &str, en: &str| if dutch { nl.to_string() } else { en.to_string() };
        self.rule_sets.push(RuleSet {
            name: t("Aangepast", "Custom"),
            description: t("Je eigen maten, regels en IDS-bestanden, gecontroleerd naast de andere controles.", "Your own measures, rules and IDS files, checked beside the other checks."),
            model_checks: false,
            ..RuleSet::default()
        });
        let k = self.rule_sets.len() - 1;
        self.custom_set = Some(k);
        k
    }

    /// One's own rule set, to change.
    fn custom_mut(&mut self) -> &mut RuleSet {
        let k = self.custom();
        &mut self.rule_sets[k]
    }

    /// One's own rule set, when it was made.
    fn custom_rules(&self) -> Option<&RuleSet> {
        self.custom_set.and_then(|k| self.rule_sets.get(k))
    }

    /// Ticks one's own set among the checks, when it asks anything.
    fn tick_custom(&mut self) {
        let Some(k) = self.custom_set else { return };
        if self.rule_sets.get(k).is_some_and(asks_checks) {
            let mut ticked = self.check_set_places();
            if !ticked.contains(&k) {
                ticked.push(k);
                ticked.sort_unstable();
            }
            self.check_sets = ticked;
            self.check_sets_ticked = true;
        }
    }

    /// The most clashes a run keeps, as the rule set says.
    fn most_clashes(&self) -> usize {
        self.rules().map_or(RuleSet::default().clash_limit, |r| r.clash_limit).clamp(*CLASH_LIMITS.start(), *CLASH_LIMITS.end())
    }

    /// Reads the pictures of the viewpoints that were not read yet, and forgets those of
    /// viewpoints that are gone.
    fn refresh_pictures(&mut self) {
        let wanted = || self.issues.topics.iter().flat_map(|t| &t.viewpoints).filter_map(|v| v.snapshot.as_ref().map(|(_, bytes)| ((v.guid.clone(), bytes.len()), bytes)));
        let count = wanted().count();
        if count == self.pictures.len() && wanted().all(|(key, _)| self.pictures.contains_key(&key)) {
            return;
        }
        let mut pictures = HashMap::with_capacity(count);
        for (key, bytes) in wanted() {
            let kept = self.pictures.get(&key).cloned();
            let picture = kept.unwrap_or_else(|| {
                let whole = iced::widget::image::Handle::from_bytes(bytes.clone());
                // small for the list: a few thousand pixels instead of the whole screenshot
                let small = image::load_from_memory(bytes).ok().map(|picture| {
                    let small = picture.thumbnail(168, 126).to_rgba8();
                    iced::widget::image::Handle::from_rgba(small.width(), small.height(), small.into_raw())
                });
                (small.unwrap_or_else(|| whole.clone()), whole)
            });
            pictures.insert(key, picture);
        }
        self.pictures = pictures;
    }

    /// The rule sets the app comes with, when there are none yet.
    fn bring_built_in(&mut self) {
        if self.rule_sets.is_empty() {
            self.rule_sets = RuleSet::built_in(self.language == Language::Dutch);
            self.built_in_sets = self.rule_sets.clone();
        }
    }

    /// Brings what the panel chooses from up to date: the rule sets the app comes with, their
    /// names, the statuses and priorities in the language of the interface, the amounts of the
    /// clash tests.
    fn refresh(&mut self) {
        let l = self.language;
        self.refresh_pictures();
        self.bring_built_in();
        // the classifications of a project that was opened before the rule sets were there
        self.apply_pending_classes();
        if self.labelled != Some(l) {
            self.statuses = STATUSES.iter().map(|&s| Label(s, status_label(s, l))).collect();
            self.priorities = PRIORITIES.iter().map(|&s| Label(s, priority_label(s, l))).collect();
            self.groupings = groupings(l);
            self.issue_orders = issue_list::issue_orders(l);
            self.issue_groupings = issue_list::issue_groupings(l);
            self.labelled = Some(l);
        }
        let mut people: Vec<String> = std::iter::once(self.author.clone())
            .chain(self.issues.topics.iter().flat_map(|t| [t.creation_author.clone(), t.assigned_to.clone(), t.modified_author.clone()].into_iter().chain(t.comments.iter().map(|c| c.author.clone()))))
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        people.sort_by_key(|p| p.to_lowercase());
        people.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let team: Vec<Choice> = people.into_iter().enumerate().map(|(k, p)| Choice(k, p)).collect();
        if team != self.team {
            self.team = team;
        }
        let statuses: Vec<Choice> = std::iter::once(Choice(0, l.text("Alle statussen", "All statuses").to_string())).chain(STATUSES.iter().enumerate().map(|(k, s)| Choice(k + 1, status_label(s, l)))).collect();
        if statuses != self.filter_statuses {
            self.filter_statuses = statuses;
        }
        let mut assigned: Vec<&str> = self.issues.topics.iter().map(|t| t.assigned_to.trim()).filter(|n| !n.is_empty()).collect();
        assigned.sort_by_key(|p| p.to_lowercase());
        assigned.dedup();
        let who: Vec<Choice> = std::iter::once(Choice(0, l.text("Iedereen", "Everyone").to_string())).chain(assigned.into_iter().enumerate().map(|(k, p)| Choice(k + 1, p.to_string()))).collect();
        if who != self.filter_people {
            self.filter_people = who;
        }
        let amounts: Vec<f32> = self.rules().map(|r| r.clashes.iter().map(|c| match c.kind { ClashKind::Hard => c.tolerance_mm, ClashKind::Clearance | ClashKind::Above | ClashKind::Free => c.clearance_mm, ClashKind::Sight => c.sight_m, ClashKind::Frame => c.frame_reach_mm, ClashKind::Measure | ClashKind::Must => 0.0 }).collect()).unwrap_or_default();
        // what is typed stays as typed while it says the same amount
        let same = |typed: &String, amount: f32| typed.trim().replace(',', ".").parse::<f32>().ok() == Some(amount);
        if amounts.len() != self.amounts.len() || !self.amounts.iter().zip(&amounts).all(|(t, a)| same(t, *a) || t.trim().is_empty() || t.ends_with(['.', ','])) {
            self.amounts = amounts.iter().map(|a| a.to_string()).collect();
        }
        let shares: Vec<f32> = self.rules().map(|r| r.clashes.iter().map(|c| c.sight_blocked_pct).collect()).unwrap_or_default();
        if shares.len() != self.sight_shares.len() || !self.sight_shares.iter().zip(&shares).all(|(t, v)| same(t, *v) || t.trim().is_empty() || t.ends_with(['.', ','])) {
            self.sight_shares = shares.iter().map(|v| v.to_string()).collect();
        }
        // the bounds of the measure tests: nothing typed when none is asked
        let bounds: Vec<[f32; 2]> = self.rules().map(|r| r.clashes.iter().map(|c| [c.bound_min, c.bound_max]).collect()).unwrap_or_default();
        let kept = |typed: &[String; 2], v: [f32; 2]| (0..2).all(|i| same(&typed[i], v[i]) || typed[i].trim().is_empty() || typed[i].ends_with(['.', ',']));
        if bounds.len() != self.bounds.len() || !self.bounds.iter().zip(&bounds).all(|(t, v)| kept(t, *v)) {
            self.bounds = bounds.iter().map(|v| v.map(|x| if x == 0.0 { String::new() } else { x.to_string() })).collect();
        }
        // the measures typed in the advanced settings are one's own set's (as new: the usual ones)
        {
            let r = self.custom_rules().map(|r| r.rooms.clone()).unwrap_or_default();
            let values = [r.room_height, r.door_width, r.door_height, r.escape_distance, r.threshold, r.ramp_run, r.turning_circle, r.door_space, r.compartment_area];
            if self.room_amounts.len() != 9 || !self.room_amounts.iter().zip(values).all(|(t, v)| same(t, v) || t.trim().is_empty() || t.ends_with(['.', ','])) {
                self.room_amounts = values.iter().map(|v| v.to_string()).collect();
            }
        }
        let limit = self.most_clashes();
        if self.clash_limit.0 != limit {
            self.clash_limit = (limit, limit.to_string());
        }
        if let Some(mm) = self.rules().map(|r| r.matrix_tolerance_mm) {
            let typed = &self.matrix_amount;
            if !(same(typed, mm) || (!typed.is_empty() && typed.ends_with(['.', ',']))) {
                self.matrix_amount = mm.to_string();
            }
        }
    }

    /// Findings refer to a particular set of model indices and rule definitions.
    fn discard_checks(&mut self) {
        if self.checking {
            self.cancel.store(true, Ordering::Relaxed);
            self.run += 1;
            self.checking = false;
            self.running = false;
        }
        self.checked.clear();
        self.checked_aside.clear();
        self.finding_group = None;
        self.finding_page = 0;
        self.open_spec = None;
        self.routes.clear();
        self.route_shown = None;
        self.show_check_settings = true;
    }

    /// Rows and pending jobs use the element indices of the previous scene.
    fn model_changed_impl(&mut self) {
        self.clash_cut = None;
        // the solids of the model before are let go, what the tests found between its elements stays
        // for those that did not change; a run still going keeps its own until it stops
        self.clash_kept = run::without_solids(&self.clash_kept);
        self.discard_checks();
        self.rerun = (self.clashing || !self.clashes.is_empty() || !self.clashes_aside.is_empty()) && self.clash_set_places().iter().any(|&k| self.rule_sets[k].auto_rerun);
        if self.clashing {
            self.cancel.store(true, Ordering::Relaxed);
            self.run += 1;
            self.running = false;
            self.clashing = false;
        }
        self.clashes.clear();
        self.clashes_aside.clear();
        self.clash_ran = None;
        self.clash = None;
        self.open_group = None;
        self.open_test = None;
        self.clash_shown = None;
        self.clash_shot_back = None;
        self.resolved.clear();
        self.compared = false;
    }

    /// Whether the clash tests are to run again; asked once.
    fn rerun_due(&mut self) -> bool {
        std::mem::take(&mut self.rerun)
    }

    /// The model was only drawn again (its points recoloured): no new run.
    fn same_model(&mut self) {
        self.rerun = false;
    }

    /// How many issues are not closed.
    fn open_issues(&self) -> usize {
        self.issues.topics.iter().filter(|t| !closed(&t.status)).count()
    }
}

#[easy_ext::ext(SceneChangeExt)]
pub impl App {
    fn collab_before_scene_change_impl(&mut self) {
        if !self.collab.redrawing_cloud {
            self.report_restore();
            self.collab_remember();
            self.collab.model_changed();
        }
    }
}

fn closed(status: &str) -> bool {
    matches!(status.to_ascii_lowercase().as_str(), "closed" | "resolved" | "done")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layer;

    /// Two boxes as elements 1 and 2 of one layer, the second sunk into the first.
    pub(crate) fn two_blocks() -> Model {
        let mut layer = Layer { name: "Walls".into(), color: [0.8; 3], positions: Vec::new(), normals: Vec::new(), colors: None, indices: Vec::new(), elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), inside: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None };
        for (id, lo, hi) in [(1u64, [0.0f32, 0.0, 0.0], [4.0f32, 0.2, 3.0]), (2, [1.0, -1.0, 1.0], [1.3, 1.0, 1.3])] {
            let first = layer.indices.len() as u32;
            let base = (layer.positions.len() / 3) as u32;
            for i in 0..8 {
                layer.positions.extend([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
                layer.normals.extend([0.0, 0.0, 1.0]);
            }
            for quad in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
                layer.indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]].map(|i: u32| base + i));
            }
            layer.elements.push((id, first, 36));
            let class = if id == 1 { "IfcWall" } else { "IfcPipeSegment" };
            layer.props.push((id, format!("{{\"IfcType\":\"{class}\",\"Name\":\"E{id}\",\"GlobalId\":\"guid-{id}\"}}")));
        }
        Model::new(PathBuf::from("house.ifc"), "IFC", vec![layer])
    }

    #[test]
    fn two_versions_tell_what_was_added_removed_and_changed() {
        let old = two_blocks();
        // the new version: the pipe renamed and moved, the wall as it was, and a third element
        let mut new = two_blocks();
        new.path = PathBuf::from("house-2.ifc");
        let renamed = new.props[&2].replace("\"E2\"", "\"E2 moved\"");
        new.props.insert(2, renamed);
        for p in new.layers[0].positions.chunks_exact_mut(3).skip(8) {
            p[0] += 0.5;
        }
        new.props.insert(3, "{\"IfcType\":\"IfcSlab\",\"Name\":\"E3\",\"GlobalId\":\"guid-3\"}".into());
        new.props.insert(1, "{\"IfcType\":\"IfcWall\",\"Name\":\"E1\",\"GlobalId\":\"guid-1\",\"ExpressId\":\"99\"}".into());
        let both = Model::combine(&[Arc::new(old), Arc::new(new)]);
        let c = compare_models(&both, 0, 1);
        assert_eq!((c.added.len(), c.removed.len(), c.counts), (1, 0, (2, 3)), "{c:?}");
        assert_eq!(c.added[0].1, "E3 (IfcSlab)");
        // the pipe changed in name and place; the wall's new express id is no change
        assert_eq!(c.changed.len(), 1, "{c:?}");
        assert!(c.changed[0].2.contains("geometry") && c.changed[0].2.contains("Name"), "{c:?}");
    }

    #[test]
    fn an_element_with_a_new_global_id_is_the_same_element_when_it_stands_where_it_stood() {
        let old = two_blocks();
        // the tool wrote the version anew: other GlobalIds, the pipe 10 cm further
        let mut new = two_blocks();
        new.path = PathBuf::from("house-2.ifc");
        for id in [1, 2] {
            let other = new.props[&id].replace("guid-", "other-");
            new.props.insert(id, other);
        }
        for p in new.layers[0].positions.chunks_exact_mut(3).skip(8) {
            p[0] += 0.1;
        }
        let c = compare_models(&Model::combine(&[Arc::new(old.clone()), Arc::new(new.clone())]), 0, 1);
        assert_eq!((c.added.len(), c.removed.len()), (0, 0), "{c:?}");
        assert_eq!(c.changed.iter().map(|x| (x.1.as_str(), x.2.as_str())).collect::<Vec<_>>(), [("E1 (IfcWall)", "GlobalId"), ("E2 (IfcPipeSegment)", "geometry, GlobalId")]);
        // two metres further it is another, unless it has the number of the tool it was made in
        for p in new.layers[0].positions.chunks_exact_mut(3).skip(8) {
            p[0] += 2.0;
        }
        let both = Model::combine(&[Arc::new(old.clone()), Arc::new(new.clone())]);
        let c = compare_models(&both, 0, 1);
        assert_eq!((c.added.len(), c.removed.len(), c.changed.len()), (1, 1, 1), "{c:?}");
        let mut old = old;
        for of in [&mut old, &mut new] {
            let tagged = of.props[&2].replace("\"Name\"", "\"Tag\":\"4711\",\"Name\"");
            of.props.insert(2, tagged);
        }
        let c = compare_models(&Model::combine(&[Arc::new(old), Arc::new(new)]), 0, 1);
        assert_eq!((c.added.len(), c.removed.len(), c.changed.len()), (0, 0, 2), "{c:?}");
    }

    fn row(rule: &str, a: u64, b: u64, at: [f32; 3]) -> ClashRow {
        ClashRow { rule: rule.into(), a, b, a_name: format!("E{a}"), b_name: format!("E{b}"), kind: Kind::Crossing, at, distance: 0.01, decision: Decision::Open, group: 0, copy: false, key: String::new(), assigned: String::new(), note: String::new(), fresh: false, reach: Reach::Partly, nearest: None, severity: Default::default() }
    }

    #[test]
    fn a_bcf_from_another_party_is_taken_in_with_the_issues_here_and_one_is_sent_back() {
        let dir = std::env::temp_dir().join(format!("o3v-bcf-exchange-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::default();
        app.collab.author = "an".into();
        // two issues of our own
        let mut ours = Issues::new();
        let mut duct = Topic::new("Duct through beam", "an");
        duct.creation_date = "2026-11-01T09:00:00Z".into();
        duct.modified_date = duct.creation_date.clone();
        let mut door = Topic::new("Door too narrow", "an");
        door.status = "Closed".into();
        ours.topics = vec![duct.clone(), door];
        std::fs::write(dir.join("ours.bcf"), ours.write().unwrap()).unwrap();
        let _ = app.collab_handle(Event::Opened(File::Bcf, Some(dir.join("ours.bcf"))));
        assert_eq!((app.collab.issues.topics.len(), app.collab.exchanges.len()), (2, 1));
        // the installer answers the duct and sends an issue of its own
        let mut reply = duct.clone();
        reply.status = "Resolved".into();
        reply.comment("Moved 150 mm down", "bo", None);
        let mut theirs = Issues::new();
        theirs.topics = vec![reply, Topic::new("Sprinkler under duct", "bo")];
        std::fs::write(dir.join("from-installer.bcf"), theirs.write().unwrap()).unwrap();
        let _ = app.collab_handle(Event::Opened(File::Bcf, Some(dir.join("from-installer.bcf"))));
        assert_eq!(app.collab.issues.topics.len(), 3, "taken in with ours, not in their place");
        let taken = &app.collab.exchanges[0];
        assert_eq!((taken.incoming, taken.file.as_str(), taken.party.as_str(), taken.issues, taken.added, taken.updated), (true, "from-installer.bcf", "bo", 2, 1, 1));
        assert_eq!(app.collab.issues.topics[0].status, "Resolved");
        assert!(app.collab.issues_changed);
        // and the open issues go back to them
        app.collab.party = "Installer".into();
        let _ = app.collab_handle(Event::SendTo(Some(dir.join("to-installer.bcf"))));
        let sent = Issues::read(&std::fs::read(dir.join("to-installer.bcf")).unwrap()).unwrap();
        assert_eq!(sent.topics.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Sprinkler under duct"], "the open ones only");
        let out = &app.collab.exchanges[0];
        assert_eq!((out.incoming, out.party.as_str(), out.issues), (false, "Installer", 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clashes_group_by_the_element_they_share_or_by_where_they_are() {
        // a duct (9) through three beams, a pipe (7) through one of them, and another test
        let found = vec![row("S×I", 1, 9, [0.0; 3]), row("S×I", 7, 2, [40.0, 0.0, 0.0]), row("other", 1, 9, [0.0; 3]), row("S×I", 2, 9, [1.0, 0.0, 0.0]), row("S×I", 3, 9, [2.0, 0.0, 0.0])];
        let mut rows = found.clone();
        group_clashes(&mut rows, Grouping::Element);
        let seen: Vec<(&str, u64, u64, usize)> = rows.iter().map(|r| (r.rule.as_str(), r.a, r.b, r.group)).collect();
        // the duct's three clashes together, then the pipe's (its beam clashes twice, the pipe once,
        // but the duct took that beam's other clash), each test apart, in their order
        assert_eq!(seen, [("S×I", 1, 9, 0), ("S×I", 2, 9, 0), ("S×I", 3, 9, 0), ("S×I", 7, 2, 1), ("other", 1, 9, 2)]);
        let title = group_title(&rows[..3].iter().collect::<Vec<_>>());
        assert_eq!(title, "E9");
        // by place: the three near each other, the one far away apart
        let mut rows = found.clone();
        group_clashes(&mut rows, Grouping::Place);
        assert_eq!(rows.iter().map(|r| r.group).collect::<Vec<_>>(), [0, 0, 0, 1, 2]);
        // not grouped: each on its own, the tests still together
        let mut rows = found;
        group_clashes(&mut rows, Grouping::Off);
        assert_eq!(rows.iter().map(|r| (r.a, r.group)).collect::<Vec<_>>(), [(1, 0), (7, 1), (2, 2), (3, 3), (1, 4)]);
    }


    #[test]
    fn clashes_group_by_a_property_of_their_first_element() {
        // the first elements of four clashes of one test, two on heating and two on water, and one of another test
        let found = vec![row("S×I", 1, 9, [0.0; 3]), row("S×I", 7, 2, [40.0, 0.0, 0.0]), row("other", 1, 9, [0.0; 3]), row("S×I", 2, 9, [1.0, 0.0, 0.0]), row("S×I", 3, 9, [2.0, 0.0, 0.0])];
        let system = |r: &ClashRow| match r.a {
            1 | 2 => "Heating".to_string(),
            7 | 3 => "Water".to_string(),
            _ => String::new(),
        };
        let mut rows = found.clone();
        group_clashes_with(&mut rows, Grouping::Property, &system);
        let seen: Vec<(&str, u64, u64, usize)> = rows.iter().map(|r| (r.rule.as_str(), r.a, r.b, r.group)).collect();
        // the groups in the order their first clash comes; a test never shares a group with another
        assert_eq!(seen, [("S×I", 1, 9, 0), ("S×I", 2, 9, 0), ("S×I", 7, 2, 1), ("S×I", 3, 9, 1), ("other", 1, 9, 2)]);
        // an element without the property is a group of its own kind (no value), not lost
        let mut rows = vec![row("S×I", 1, 9, [0.0; 3]), row("S×I", 5, 9, [0.0; 3]), row("S×I", 6, 9, [0.0; 3])];
        group_clashes_with(&mut rows, Grouping::Property, &system);
        assert_eq!(rows.iter().map(|r| (r.a, r.group)).collect::<Vec<_>>(), [(1, 0), (5, 1), (6, 1)]);
    }
    #[test]
    fn a_sign_behind_a_wall_is_out_of_sight() {
        // a room of 8 × 6 m; a wall across it at x = 4; a sign at x = 7 on the far side wall
        let mut layer = Layer { name: "L".into(), color: [0.8; 3], positions: Vec::new(), normals: Vec::new(), colors: None, indices: Vec::new(), elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), inside: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None };
        let boxes: [(u64, &str, &str, [f32; 3], [f32; 3]); 3] = [(1, "IfcSpace", "0.01", [0.0, 0.0, 0.0], [8.0, 6.0, 3.0]), (2, "IfcWall", "Wand", [4.0, 0.0, 0.0], [4.1, 6.0, 3.0]), (3, "IfcBuildingElementProxy", "Vluchtwegbord", [7.9, 2.8, 2.2], [7.95, 3.2, 2.4])];
        for (id, class, name, lo, hi) in boxes {
            let first = layer.indices.len() as u32;
            let base = (layer.positions.len() / 3) as u32;
            for i in 0..8 {
                layer.positions.extend([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
                layer.normals.extend([0.0, 0.0, 1.0]);
            }
            for q in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
                layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i: u32| base + i));
            }
            layer.elements.push((id, first, layer.indices.len() as u32 - first));
            layer.props.push((id, format!("{{\"IfcType\":\"{class}\",\"Name\":\"{name}\",\"GlobalId\":\"g{id}\"}}")));
        }
        let model = Model::new(PathBuf::from("room.ifc"), "IFC", vec![layer]);
        let models = vec![("room.ifc".to_string(), 0..1)];
        let rule = ClashRule { name: "signs".into(), kind: ClashKind::Sight, sight_names: "*exit*, *vlucht*".into(), sight_blocked_pct: 40.0, ..ClashRule::default() };
        let found = run_clashes(&model, &models, std::slice::from_ref(&rule), &AtomicBool::new(false));
        // from the half of the room before the wall the sign is not seen
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].a, found[0].b, found[0].kind), (3, 2, Kind::Hidden));
        assert!((found[0].distance - 0.5).abs() < 0.01, "{}", found[0].distance);
        // half may be without sight of it: then it passes; and without the wall too
        let lenient = ClashRule { sight_blocked_pct: 60.0, ..rule.clone() };
        assert!(run_clashes(&model, &models, &[lenient], &AtomicBool::new(false)).is_empty());
    }

    #[test]
    fn a_frame_test_finds_the_steel_missing_around_windows_and_doors() {
        // a sandwich wall along x with a window (posts and a lintel, no sill) and a door (nothing
        // around it); a window in a brick wall is not tested
        let mut layer = Layer { name: "L".into(), color: [0.8; 3], positions: Vec::new(), normals: Vec::new(), colors: None, indices: Vec::new(), elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), inside: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None };
        let boxes: [(u64, &str, &str, [f32; 3], [f32; 3]); 8] = [
            (1, "IfcWall", "Sandwichpaneel 120", [0.0, 0.0, 0.0], [6.0, 0.135, 3.0]),
            (2, "IfcWindow", "Raam", [1.0, 0.03, 1.0], [1.9, 0.1, 2.8]),
            (3, "IfcColumn", "Stijl", [0.9, -0.12, 0.0], [0.96, 0.0, 3.0]),
            (4, "IfcColumn", "Stijl", [1.94, -0.12, 0.0], [2.0, 0.0, 3.0]),
            (5, "IfcBeam", "Latei", [0.9, -0.1, 2.8], [2.0, 0.0, 2.88]),
            (6, "IfcDoor", "Deur", [3.0, 0.03, 0.0], [4.0, 0.1, 2.4]),
            (7, "IfcWall", "Metselwerk", [0.0, 10.0, 0.0], [6.0, 10.2, 3.0]),
            (8, "IfcWindow", "Raam", [1.0, 10.05, 1.0], [1.9, 10.15, 2.8]),
        ];
        for (id, class, name, lo, hi) in boxes {
            let first = layer.indices.len() as u32;
            let base = (layer.positions.len() / 3) as u32;
            for i in 0..8 {
                layer.positions.extend([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
                layer.normals.extend([0.0, 0.0, 1.0]);
            }
            for q in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
                layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i: u32| base + i));
            }
            layer.elements.push((id, first, layer.indices.len() as u32 - first));
            layer.props.push((id, format!("{{\"IfcType\":\"{class}\",\"Name\":\"{name}\",\"GlobalId\":\"g{id}\"}}")));
        }
        let model = Model::new(PathBuf::from("frames.ifc"), "IFC", vec![layer]);
        let models = vec![("frames.ifc".to_string(), 0..1)];
        let rule = ClashRule {
            name: "frames".into(),
            kind: ClashKind::Frame,
            a: Selector { classes: vec!["IfcWindow*".into(), "IfcDoor*".into()], ..Selector::default() },
            b: Selector { classes: vec!["IfcBeam*".into(), "IfcColumn*".into()], ..Selector::default() },
            frame_reach_mm: 250.0,
            frame_walls: "*sandwich*".into(),
            ..ClashRule::default()
        };
        let mut found = run_clashes(&model, &models, std::slice::from_ref(&rule), &AtomicBool::new(false));
        found.sort_by_key(|c| c.a);
        use crate::collab::frame::{BOTTOM, LEFT, RIGHT, TOP};
        assert_eq!(found.iter().map(|c| (c.a, c.b, c.kind, c.distance as u8)).collect::<Vec<_>>(), [(2, 1, Kind::Unframed, BOTTOM), (6, 1, Kind::Unframed, LEFT | RIGHT | TOP)], "{found:?}");
        // all walls: the window in brickwork lacks everything
        let all = ClashRule { frame_walls: String::new(), ..rule.clone() };
        assert_eq!(run_clashes(&model, &models, &[all], &AtomicBool::new(false)).len(), 3);
        // it is no clash but a check: a rule of the model's report, with what is missing
        let set = RuleSet { name: "Frames".into(), model_checks: false, clashes: vec![rule.clone()], ..RuleSet::default() };
        assert!(asks_checks(&set) && !asks_clashes(&set));
        // (as the panel asks them of the open models; the app itself is not needed for it)
        let checks = ElementChecks { model: Some(Arc::new(model)), models: models.clone(), formats: vec!["IFC".into()], left: Vec::new(), tests: vec![rule], language: Language::English };
        let mut checked = Vec::new();
        checks.add_to(&mut checked, &AtomicBool::new(false));
        let report = checked[0].report.as_ref().unwrap();
        let spec = &report.specifications[0];
        assert_eq!((spec.name.as_str(), spec.failed_count, spec.applicable_count, spec.status), ("frames", 2, spec.passed_count + 2, ValidationStatus::Failed));
        assert_eq!(spec.findings.iter().map(|f| f.express_id).collect::<Vec<_>>(), [2, 6]);
    }

    #[test]
    fn own_rules_are_checked_by_the_ids_check() {
        use crate::collab::rules::InfoRule;
        // two walls: one rated 60, one without a rating
        let ifc = [
            "ISO-10303-21;",
            "HEADER;",
            "FILE_SCHEMA(('IFC4'));",
            "ENDSEC;",
            "DATA;",
            "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);",
            "#30=IFCWALL('0000000000000000000030',$,'Rated',$,$,$,$,$,.NOTDEFINED.);",
            "#31=IFCWALL('0000000000000000000031',$,'Bare',$,$,$,$,$,.NOTDEFINED.);",
            "#40=IFCPROPERTYSET('0000000000000000000040',$,'Pset_WallCommon',$,(#41));",
            "#41=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('60'),$);",
            "#42=IFCRELDEFINESBYPROPERTIES('0000000000000000000042',$,$,$,(#30),#40);",
            "ENDSEC;",
            "END-ISO-10303-21;",
        ]
        .join("\n");
        let mut set = RuleSet { name: "Project".into(), model_checks: false, ..RuleSet::default() };
        set.info_rules.push(InfoRule { class: "IfcWall".into(), set: "Pset_WallCommon".into(), property: "FireRating".into(), value: "6*".into(), ..InfoRule::default() });
        let folder = std::env::temp_dir().join(format!("o3v-own-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("walls.ifc");
        std::fs::write(&path, ifc).unwrap();
        let report = check_file(&path, &set, &AtomicBool::new(false)).unwrap();
        let spec = &report.specifications[0];
        assert_eq!((spec.applicable_count, spec.passed_count, spec.failed_count), (2, 1, 1), "{spec:?}");
        assert_eq!(spec.findings.iter().filter(|f| f.status == ValidationStatus::Failed).map(|f| f.express_id).collect::<Vec<_>>(), [31]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_field_reads_from_flat_properties() {
        let props = r#"{"IfcType":"IfcWall","Name":"W \"1\"","GlobalId":"0LV8Pid0X3IA3jJLVDPidY"}"#;
        assert_eq!((field(props, "GlobalId"), field(props, "IfcType"), field(props, "Name"), field(props, "Tag")), (Some("0LV8Pid0X3IA3jJLVDPidY"), Some("IfcWall"), Some(r#"W \"1\""#), None));
    }

    #[test]
    fn a_rule_finds_the_pipe_through_the_wall_by_class() {
        let model = two_blocks();
        let models = vec![("house.ifc".to_string(), 0..1)];
        let rule = |a: &[&str], b: &[&str]| ClashRule { name: "test".into(), a: Selector::classes(a), b: Selector::classes(b), ..ClashRule::default() };
        let found = run_clashes(&model, &models, &[rule(&["IfcWall*"], &["IfcPipe*"])], &AtomicBool::new(false));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].a, found[0].b, found[0].kind, found[0].a_name.as_str()), (1, 2, Kind::Crossing, "E1 (IfcWall)"));
        // all against all: the pair once; walls against walls: nothing
        assert_eq!(run_clashes(&model, &models, &[rule(&[], &[])], &AtomicBool::new(false)).len(), 1);
        assert!(run_clashes(&model, &models, &[rule(&["IfcWall*"], &["IfcWall*"])], &AtomicBool::new(false)).is_empty());
        // only between models: in one model the test is as it was; with the wall and the pipe in
        // one of two models, they are left alone
        let between = ClashRule { between_models: true, ..rule(&[], &[]) };
        assert_eq!(run_clashes(&model, &models, std::slice::from_ref(&between), &AtomicBool::new(false)).len(), 1);
        let two = vec![("house.ifc".to_string(), 0..model.layers.len()), ("pipes.ifc".to_string(), model.layers.len()..model.layers.len() + 1)];
        assert!(run_clashes(&model, &two, std::slice::from_ref(&between), &AtomicBool::new(false)).is_empty());
        assert_eq!(run_clashes(&model, &two, &[rule(&[], &[])], &AtomicBool::new(false)).len(), 1);
        // one file of several models (a coordination file, a project package): each element
        // names its model, and those are the models the test is between
        let mut package = two_blocks();
        for (id, of) in [(1u64, "Structure"), (2, "Services")] {
            let props = package.props.get(&id).unwrap().replacen('{', &format!("{{\"Model\":\"{of}\","), 1);
            package.props.insert(id, props.into());
        }
        assert_eq!(run_clashes(&package, &models, std::slice::from_ref(&between), &AtomicBool::new(false)).len(), 1);
        // a side takes the elements of a model by that name too
        let named = ClashRule { a: Selector { models: vec!["Structure".into()], ..Selector::default() }, b: Selector { models: vec!["Services".into()], ..Selector::default() }, ..rule(&[], &[]) };
        assert_eq!(run_clashes(&package, &models, &[named], &AtomicBool::new(false)).len(), 1);
        // with a second file beside it, the pair is left alone once both are of one model
        assert_eq!(run_clashes(&package, &two, std::slice::from_ref(&between), &AtomicBool::new(false)).len(), 1);
        let same = package.props.get(&2).unwrap().replace("Services", "Structure");
        package.props.insert(2, same.into());
        assert!(run_clashes(&package, &two, &[between], &AtomicBool::new(false)).is_empty());
    }

}
