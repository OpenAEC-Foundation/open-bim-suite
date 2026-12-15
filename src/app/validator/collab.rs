//! The BIM Validator's work on the open project: issues (BCF), information checks (IDS, the
//! built-in model checks, the BIM basis ILS profile) and clash tests, kept together in a rule
//! set. The panel lists what each found; a click goes to it in the model.
//!
//! An issue goes to its viewpoint: the camera, what is selected, what is hidden and where the
//! model is cut. A new issue takes those from the view as it is, with a picture of it. BCF
//! writes its coordinates in metres in the model's own place, so they pass through the model's
//! origin on the way in and out.

mod commands;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod optimizer;
mod events;
mod report_jobs;
mod run;
mod state;
mod update;
mod view;
mod viewpoints;

pub mod packages;

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod timing;

pub(crate) use crate::app::classify::Event as ClassEvent;
pub use events::*;
pub use run::*;
pub use state::*;
use view::*;

use crate::app::{App, Message};
use crate::collab::clash::{self, Kind, Solid};
use crate::collab::rules::{ClashKind, ClashRule, RuleSet, Selector};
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
use openaec_ui::design::{site, Look};
use openaec_ui::Language;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// The most clashes and findings a list shows; the reports hold all.
const SHOWN: usize = 300;
/// The most clashes a run keeps.
const MOST_CLASHES: usize = 5000;

/// The Validator's state of a project.
pub struct State {
    pub packages: packages::Panel,
    pub tab: Tab,
    pub issues: Issues,
    /// The pictures of the viewpoints, read once: by the viewpoint's guid and the picture's size
    /// in bytes, the picture small (for the list) and whole. Drawing a list must not unpack its
    /// pictures again every frame.
    pub pictures: HashMap<(String, usize), (iced::widget::image::Handle, iced::widget::image::Handle)>,
    /// What the clashes looked at look like, by the key of each: the tiles of the list.
    pub clash_tiles: HashMap<String, iced::widget::image::Handle>,
    /// Where the issues were read from or last saved.
    pub issues_path: Option<PathBuf>,
    pub issues_changed: bool,
    /// The topic shown, by its guid.
    pub topic: Option<String>,
    pub comment: String,
    pub author: String,
    /// The rule sets to choose from: the built-in ones, then those opened; and the one in use.
    pub rule_sets: Vec<RuleSet>,
    pub rule_set: usize,
    pub checked: Vec<Checked>,
    pub checking: bool,
    pub show_check_settings: bool,
    finding_group: Option<(Option<String>, String)>,
    finding_page: usize,
    /// The specification opened in the list: the checked model and its place in the report.
    pub open_spec: Option<(usize, usize)>,
    pub clashes: Vec<ClashRow>,
    pub clash: Option<usize>,
    /// The automatic box of the last clash, independent of later camera moves.
    clash_cut: Option<crate::section::SectionBox>,
    /// How the clashes are grouped, and the group opened in the list.
    pub grouping: Grouping,
    /// Whether the clash tests and the matrix show above the clashes.
    pub show_tests: bool,
    pub open_group: Option<usize>,
    /// Colours, sets and takeoffs.
    pub inform: crate::app::inform::State,
    /// The views made of rules, of the Colours tab.
    pub views: crate::app::rule_views::State,
    /// The classifications by rules, of the Classification tab.
    pub classify: crate::app::classify::State,
    /// A point cloud against the model.
    pub cloud: crate::app::cloud::State,
    /// The PDF report being made.
    pub report_job: Option<ReportJob>,
    /// A model changed and the rule set asks for the clash tests to run again.
    rerun: bool,
    clashing: bool,
    pub(in crate::app) redrawing_cloud: bool,
    /// The folder the project is shared through; the issues removed here since the last sync;
    /// what the folder said of the clashes then; and the issues as they were then.
    pub share_folder: Option<PathBuf>,
    share_removed: Vec<String>,
    share_known: HashMap<String, String>,
    share_seen: u64,
    /// The house the reports are in the style of, and only the issues given to the person shown.
    pub house: crate::export::report::House,
    pub only_mine: bool,
    /// Sharing and the house style are folded open.
    pub setup_open: bool,
    /// The BCF server of the project, the projects it offers to choose from, and the issues
    /// removed here since it was last brought to the same.
    pub server: crate::collab::bcf_api::Server,
    pub server_projects: Vec<(String, String)>,
    server_removed: Vec<String>,
    server_seen: crate::collab::bcf_api::Seen,
    /// The walk of each room to its way out (by the room's element), and the room whose walk
    /// the 3D view draws.
    pub routes: HashMap<u64, Vec<[f32; 3]>>,
    pub route_shown: Option<u64>,
    /// The issues are written as BCF 3.0, not 2.1.
    pub bcf3: bool,
    /// The BCF files taken in and sent out, the last first; and who the next one goes to.
    pub exchanges: Vec<Exchange>,
    pub party: String,
    /// Whether a file sent holds the open issues only.
    pub send_open: bool,
    /// The clashes of the run before that this run no longer found, and whether the list shows
    /// them; whether this run was compared with one before; whether it is of a selection only.
    pub resolved: Vec<crate::collab::rules::ClashMemo>,
    pub show_resolved: bool,
    pub compared: bool,
    partial_run: bool,
    /// The clashing elements a picture shows: the first of each clash and the second.
    pub clash_shown: Option<(std::collections::HashSet<u64>, std::collections::HashSet<u64>)>,
    /// With them: the elements near enough to show as their surroundings, and the element most
    /// of the clashes share (a floor many pipes go through), drawn lighter.
    clash_near: std::collections::HashSet<u64>,
    clash_shared: Option<u64>,
    /// The issues made of clashes still to get their picture: the issue, and the clashes it
    /// shows; with the view as it was before the first, to come back to.
    clash_shots: Vec<(String, Vec<ClashRow>)>,
    clash_shot_back: Option<ShotBack>,
    /// The boxes of the elements, for the model with this id: worked out once for a report.
    boxes: Option<(u64, Arc<HashMap<u64, crate::model::Bounds>>)>,
    /// The amounts of the room checks as typed.
    room_amounts: Vec<String>,
    /// Per clash test, the share of places that may be without sight, as typed.
    sight_shares: Vec<String>,
    /// The tolerance of the matrix as typed, and the ways to group in the list to choose from.
    matrix_amount: String,
    groupings: Vec<GroupChoice>,
    pub running: bool,
    /// What the list of issues is narrowed to, and whether closed ones show.
    pub search: String,
    pub show_closed: bool,
    /// What a clash test can take as a side: everything, a model, a layer, a class; for the
    /// model with this id.
    sides: Vec<Side>,
    sides_for: Option<(u64, Language)>,
    /// The labels of the issue shown, as typed.
    labels_text: String,
    /// The people an issue can be assigned to: you and everyone the issues name.
    team: Vec<Choice>,
    /// Whether the list of clashes shows the accepted ones too.
    pub show_accepted: bool,
    /// The two open models compared (their places), and what changed.
    pub compare_pair: (usize, usize),
    pub comparison: Option<Comparison>,
    /// The open models to choose from, by name.
    model_names: Vec<Choice>,
    /// Whether what a click in a list goes to shows alone, the rest of the model hidden.
    pub isolate: bool,
    /// Whether the checks list only what does not pass.
    pub only_failed: bool,
    /// Index into the class menu and the matching non-passing findings per file and rule.
    /// The full report remains available to exporters.
    finding_filter: Option<(usize, HashMap<(usize, usize), Vec<usize>>)>,
    /// What the lists to choose from offer, in the language of the interface, and the amounts of
    /// the clash tests as typed: the panel shows them as they are kept here.
    rule_names: Vec<Choice>,
    statuses: Vec<Label>,
    priorities: Vec<Label>,
    amounts: Vec<String>,
    labelled: Option<Language>,
    pub notice: Option<(Tone, String)>,
    /// A file dialog was asked for and has not answered: Windows can take seconds to show the
    /// first one, so the panel says it is coming.
    pub dialog_open: bool,
    /// The language of the interface: what the panel reports is said in it.
    pub language: Language,
    cancel: Arc<AtomicBool>,
    run: u64,
    /// The elements of the model by GlobalId, for the model with this id.
    guids: Option<(u64, Arc<HashMap<String, u64>>)>,
    /// The topic a picture of the view is being taken for.
    shot_for: Option<String>,
    /// The dimensions and remarks drawn in the view came from an issue's viewpoint: they go
    /// when another issue is shown, the issue is removed or other issues come in.
    markup: bool,
}

impl Default for State {
    fn default() -> Self {
        // who you are, as you set it, else the name you log in with
        let kept = user_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let author = kept.unwrap_or_else(|| std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into()));
        State {
            packages: Default::default(),
            pictures: HashMap::new(),
            clash_tiles: HashMap::new(),
            tab: Tab::default(),
            issues: Issues::new(),
            issues_path: None,
            issues_changed: false,
            topic: None,
            comment: String::new(),
            author,
            rule_sets: Vec::new(),
            rule_set: 0,
            checked: Vec::new(),
            checking: false,
            show_check_settings: true,
            finding_group: None,
            finding_page: 0,
            open_spec: None,
            clashes: Vec::new(),
            clash: None,
            clash_cut: None,
            grouping: Grouping::default(),
            show_tests: true,
            open_group: None,
            matrix_amount: String::new(),
            inform: Default::default(),
            views: Default::default(),
            classify: Default::default(),
            cloud: Default::default(),
            report_job: None,
            rerun: false,
            clashing: false,
            redrawing_cloud: false,
            share_folder: share_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| PathBuf::from(s.trim())).filter(|p| p.is_dir()),
            share_removed: Vec::new(),
            share_known: HashMap::new(),
            share_seen: 0,
            house: {
                let house: crate::export::report::House = house_file().and_then(|f| std::fs::read(f).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
                crate::export::report::set_house(house.clone());
                house
            },
            only_mine: false,
            setup_open: false,
            server: server_file().and_then(|f| std::fs::read(f).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default(),
            server_projects: Vec::new(),
            server_removed: Vec::new(),
            server_seen: Default::default(),
            routes: HashMap::new(),
            route_shown: None,
            bcf3: false,
            exchanges: Vec::new(),
            party: String::new(),
            send_open: true,
            resolved: Vec::new(),
            show_resolved: false,
            compared: false,
            partial_run: false,
            clash_shown: None,
            clash_near: Default::default(),
            clash_shared: None,
            clash_shots: Vec::new(),
            clash_shot_back: None,
            boxes: None,
            room_amounts: Vec::new(),
            sight_shares: Vec::new(),
            groupings: Vec::new(),
            running: false,
            search: String::new(),
            show_closed: true,
            team: Vec::new(),
            labels_text: String::new(),
            show_accepted: true,
            compare_pair: (0, 1),
            comparison: None,
            model_names: Vec::new(),
            sides: Vec::new(),
            sides_for: None,
            isolate: false,
            only_failed: true,
            finding_filter: None,
            rule_names: Vec::new(),
            statuses: Vec::new(),
            priorities: Vec::new(),
            amounts: Vec::new(),
            labelled: None,
            notice: None,
            dialog_open: false,
            language: Language::English,
            cancel: Arc::default(),
            run: 0,
            guids: None,
            shot_for: None,
            markup: false,
        }
    }
}

impl State {
    /// Pictures are being taken, for a report or for issues made of clashes.
    pub fn picturing(&self) -> bool {
        self.report_job.is_some() || self.clash_shot_back.is_some()
    }

    /// The rule set in use.
    pub fn rules(&self) -> Option<&RuleSet> {
        self.rule_sets.get(self.rule_set)
    }

    pub(in crate::app) fn rules_mut(&mut self) -> Option<&mut RuleSet> {
        self.rule_sets.get_mut(self.rule_set)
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

    /// Brings what the panel chooses from up to date: the rule sets the app comes with, their
    /// names, the statuses and priorities in the language of the interface, the amounts of the
    /// clash tests.
    pub fn refresh(&mut self) {
        let l = self.language;
        self.refresh_pictures();
        if self.rule_sets.is_empty() {
            self.rule_sets = RuleSet::built_in(l == Language::Dutch);
        }
        if self.labelled != Some(l) {
            self.statuses = STATUSES.iter().map(|&s| Label(s, status_label(s, l))).collect();
            self.priorities = PRIORITIES.iter().map(|&s| Label(s, priority_label(s, l))).collect();
            self.groupings = groupings(l);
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
        let names: Vec<Choice> = self.rule_sets.iter().enumerate().map(|(k, r)| Choice(k, r.name.clone())).collect();
        if names != self.rule_names {
            self.rule_names = names;
        }
        let amounts: Vec<f32> = self.rules().map(|r| r.clashes.iter().map(|c| match c.kind { ClashKind::Hard => c.tolerance_mm, ClashKind::Clearance => c.clearance_mm, ClashKind::Sight => c.sight_m, ClashKind::Frame => c.frame_reach_mm }).collect()).unwrap_or_default();
        // what is typed stays as typed while it says the same amount
        let same = |typed: &String, amount: f32| typed.trim().replace(',', ".").parse::<f32>().ok() == Some(amount);
        if amounts.len() != self.amounts.len() || !self.amounts.iter().zip(&amounts).all(|(t, a)| same(t, *a) || t.trim().is_empty() || t.ends_with(['.', ','])) {
            self.amounts = amounts.iter().map(|a| a.to_string()).collect();
        }
        let shares: Vec<f32> = self.rules().map(|r| r.clashes.iter().map(|c| c.sight_blocked_pct).collect()).unwrap_or_default();
        if shares.len() != self.sight_shares.len() || !self.sight_shares.iter().zip(&shares).all(|(t, v)| same(t, *v) || t.trim().is_empty() || t.ends_with(['.', ','])) {
            self.sight_shares = shares.iter().map(|v| v.to_string()).collect();
        }
        if let Some(r) = self.rules().map(|r| r.rooms.clone()) {
            let values = [r.room_height, r.door_width, r.door_height, r.escape_distance, r.threshold, r.ramp_run, r.turning_circle, r.door_space, r.compartment_area];
            if self.room_amounts.len() != 9 || !self.room_amounts.iter().zip(values).all(|(t, v)| same(t, v) || t.trim().is_empty() || t.ends_with(['.', ','])) {
                self.room_amounts = values.iter().map(|v| v.to_string()).collect();
            }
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
        self.finding_filter = None;
        self.finding_group = None;
        self.finding_page = 0;
        self.open_spec = None;
        self.routes.clear();
        self.route_shown = None;
        self.show_check_settings = true;
    }

    /// Rows and pending jobs use the element indices of the previous scene.
    fn model_changed(&mut self) {
        self.clash_cut = None;
        self.discard_checks();
        self.rerun = (self.clashing || !self.clashes.is_empty()) && self.rules().is_some_and(|r| r.auto_rerun);
        if self.clashing {
            self.cancel.store(true, Ordering::Relaxed);
            self.run += 1;
            self.running = false;
            self.clashing = false;
        }
        self.clashes.clear();
        self.clash = None;
        self.open_group = None;
        self.clash_tiles.clear();
        self.clash_shown = None;
        self.clash_shot_back = None;
        self.show_tests = true;
        self.resolved.clear();
        self.compared = false;
    }

    /// Whether the clash tests are to run again; asked once.
    pub fn rerun_due(&mut self) -> bool {
        std::mem::take(&mut self.rerun)
    }

    /// How many issues are not closed.
    pub fn open_issues(&self) -> usize {
        self.issues.topics.iter().filter(|t| !closed(&t.status)).count()
    }
}

impl App {
    pub(in crate::app) fn collab_before_scene_change(&mut self) {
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
