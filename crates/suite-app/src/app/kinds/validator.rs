//! Data types of the validator product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod work_packages {
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Register {
    pub packages: Vec<Package>,
    pub interfaces: Vec<Interface>,
}

impl Register {
    pub fn is_empty(&self) -> bool {
        self.packages.is_empty()
    }

    pub fn map_sources(&mut self, map: impl Fn(&Path) -> PathBuf) {
        for p in &mut self.packages {
            for members in [&mut p.members, &mut p.superseded, &mut p.replacements] {
                *members = std::mem::take(members)
                    .into_iter()
                    .map(|mut m| {
                        m.source = map(&m.source);
                        m
                    })
                    .collect();
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    #[serde(default)]
    pub steel: bool,
    pub status: Stage,
    pub members: BTreeSet<Member>,
    #[serde(default)]
    pub superseded: BTreeSet<Member>,
    #[serde(default)]
    pub replacements: BTreeSet<Member>,
    pub inputs: Vec<Input>,
    /// The elements it is made of by a filter: what they are, and a property with a value.
    #[serde(default)]
    pub group: Group,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interface {
    pub packages: [usize; 2],
    pub subject: String,
    pub agreed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Draft,
    Review,
    Final,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Member {
    pub source: PathBuf,
    pub identity: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub label: String,
    pub reference: String,
    pub status: InputStatus,
}

/// A filter of elements: what they are (their models, layers, classes and names, as a selector
/// of the Validator takes them), and a property with a value when `property` is set (`*` at an
/// end for anything, `|` between choices).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub models: Vec<String>,
    pub layers: Vec<String>,
    pub classes: Vec<String>,
    pub names: Vec<String>,
    pub property: String,
    pub value: String,
}

impl Group {
    /// Whether it takes every element: nothing set.
    pub fn is_all(&self) -> bool {
        self.models.is_empty() && self.layers.is_empty() && self.classes.is_empty() && self.names.is_empty() && self.property.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InputStatus {
    #[default]
    Requested,
    Received,
    Accepted,
}
}

pub mod collab {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Tab;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Checked;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::ClashRow;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Grouping;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::events::ReportJob;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::events::Exchange;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::events::Overview;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::events::ShotBack;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::GroupChoice;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::view::Choice;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Comparison;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::view::Label;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::user_file;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::share_file;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::house_file;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::server_file;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::RuleSet;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use bim_bcf::issues::Issues;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use openaec_ui::design::widgets::Tone;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use openaec_ui::Language;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::path::PathBuf;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::atomic::AtomicBool;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a clash test said of itself beside its clashes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClashTold {
    /// Pairs it crossed that an earlier test had found: they stay with that one.
    pub elsewhere: usize,
    /// It looked at everything: it was not cut short by the most clashes a run keeps.
    pub whole: bool,
}

/// What a clash run was asked: with other answers now, what is shown is of the time before.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClashAsked {
    pub tests: Vec<crate::app::kinds::validator::rules::ClashRule>,
    pub pairs: Vec<crate::app::kinds::validator::rules::ClassPair>,
    pub models: Vec<PathBuf>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// The rule sets and what was ticked, as they were when the advanced clash settings opened.
#[derive(Debug, Clone, Default)]
pub struct ClashBefore {
    pub rule_sets: Vec<RuleSet>,
    pub rule_set: usize,
    pub check_sets: (Vec<usize>, bool),
    pub clash_sets: (Vec<usize>, bool),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// The Validator's state of a project.
pub struct State {
    pub packages: crate::app::kinds::validator::packages::Panel,
    pub tab: Tab,
    pub issues: Issues,
    /// The pictures of the viewpoints, read once: by the viewpoint's guid and the picture's size
    /// in bytes, the picture small (for the list) and whole. Drawing a list must not unpack its
    /// pictures again every frame.
    pub pictures: HashMap<(String, usize), (iced::widget::image::Handle, iced::widget::image::Handle)>,
    /// Where the issues were read from or last saved.
    pub issues_path: Option<PathBuf>,
    pub issues_changed: bool,
    /// The topic shown, by its guid.
    pub topic: Option<String>,
    /// The issues ticked in the list, by their guids: what is saved or sent together.
    pub ticked: std::collections::HashSet<String>,
    /// How the list of issues is ordered and grouped, and what those are chosen from.
    pub issue_order: crate::app::kinds::validator::state::IssueOrder,
    pub issue_grouping: crate::app::kinds::validator::state::IssueGrouping,
    /// What an issue made of failed checks holds: a rule, one element, or a rule on a storey.
    pub issues_per: crate::app::kinds::validator::state::IssuesPer,
    pub issue_orders: Vec<Choice>,
    pub issue_groupings: Vec<Choice>,
    pub comment: String,
    pub author: String,
    /// The rule sets to choose from: the built-in ones, then those opened; and the one in use.
    pub rule_sets: Vec<RuleSet>,
    pub rule_set: usize,
    /// The rule sets the app comes with, as they came: to tell which were changed since.
    pub built_in_sets: Vec<RuleSet>,
    /// The rule sets whose checks run together, by place in `rule_sets`, and whether they were
    /// ticked by hand (until then: the one in use).
    pub check_sets: Vec<usize>,
    pub check_sets_ticked: bool,
    /// One's own set and the ticks as they were when the advanced settings opened, to go back
    /// to when those are closed without keeping them.
    pub custom_before: Option<(Option<RuleSet>, Vec<usize>, bool)>,
    /// Whether the list of checks to tick is open.
    pub check_sets_open: bool,
    /// The rule sets the results are of, by place: as they were ticked when the check began.
    pub checked_sets: Vec<usize>,
    /// The open models left out of the checks, by their file, and the results they had: those
    /// come back when the model is ticked again.
    pub unchecked_models: std::collections::HashSet<std::path::PathBuf>,
    pub checked_aside: Vec<Checked>,
    /// The models (by place) whose results are folded away.
    pub folded_results: std::collections::HashSet<usize>,
    /// Whether the list of report formats of the check results is open.
    pub export_open: bool,
    /// The IDS files loaded, each a rule set of its own, by place in `rule_sets`.
    pub loaded_ids: Vec<usize>,
    /// Whether the check results take the whole panel.
    pub results_full: bool,
    /// The rule set of one's own measures, rules and IDS files (Custom), made by the advanced
    /// settings, by place in `rule_sets`.
    pub custom_set: Option<usize>,
    pub checked: Vec<Checked>,
    /// The reports of the check before the last, by model name: the summary sets the last against them.
    pub checked_before: Vec<(String, Arc<bim_validator_core::ValidationReport>)>,
    /// The specification opened in the list: the checked model and its place in the report.
    pub open_spec: Option<(usize, usize)>,
    pub clashes: Vec<ClashRow>,
    pub clash: Option<usize>,
    /// How the clashes are grouped, and the group opened in the list.
    pub grouping: Grouping,
    /// The property of the first element of a clash that clashes are grouped by, when `grouping`
    /// is by property.
    pub group_property: String,
    /// The rule sets whose clash tests run together, by place, and whether they were ticked by
    /// hand (until then: the one in use); and whether the list to tick them in is open.
    pub clash_sets: Vec<usize>,
    pub clash_sets_ticked: bool,
    pub clash_sets_open: bool,
    /// The rule sets the clashes are of, by place, and the tests that ran: what each is called
    /// in the list, the place of its rule set and its name there. No tests: not known.
    pub clashed_sets: Vec<usize>,
    pub clash_tests: Vec<(String, usize, String)>,
    /// What each test of the last run said beside its clashes, by its name in the list.
    pub clash_told: Arc<std::sync::Mutex<HashMap<String, ClashTold>>>,
    /// What the clashes shown were asked with; none: not looked for yet.
    pub clash_ran: Option<ClashAsked>,
    /// The open models left out of the clash tests, by their file; the clashes that go with
    /// them (they come back with the model); and the keys of their elements at the last run.
    pub unclashed_models: std::collections::HashSet<std::path::PathBuf>,
    pub clashes_aside: Vec<ClashRow>,
    pub clash_left: std::collections::HashSet<String>,
    /// Whether the advanced settings of the clash tests show, which rule set they change, and
    /// how all was when they opened, to go back to when they are closed without keeping them.
    pub show_clash_advanced: bool,
    pub clash_edit: usize,
    pub clash_before: Option<ClashBefore>,
    /// In those settings: the test opened, whether what narrows it down shows, and whether the
    /// matrix of disciplines shows.
    pub clash_rule_open: Option<usize>,
    pub clash_rule_more: bool,
    pub clash_matrix_open: bool,
    /// In the list of clashes: the test opened, the rule sets folded away, the page of the
    /// test's groups and of the open group's clashes, and whether the earlier runs show.
    pub open_test: Option<String>,
    pub folded_clash_sets: std::collections::HashSet<usize>,
    pub clash_page: usize,
    pub clash_group_page: usize,
    pub show_runs: bool,
    /// Whether the advanced settings of the checks (own rules, IDS) show, or are folded away.
    pub show_advanced: bool,
    pub open_group: Option<usize>,
    /// Colours, sets and takeoffs.
    pub inform: crate::app::kinds::validator::inform::State,
    /// The views made of rules, of the Colours tab.
    pub views: crate::app::kinds::validator::rule_views::State,
    /// The classifications by rules, of the Classification tab.
    pub classify: crate::app::kinds::validator::classify::State,
    /// A point cloud against the model.
    pub cloud: crate::app::kinds::validator::cloud::State,
    /// The PDF report being made.
    pub report_job: Option<ReportJob>,
    /// A model changed and the rule set asks for the clash tests to run again.
    pub rerun: bool,
    /// The folder the project is shared through; the issues removed here since the last sync;
    /// what the folder said of the clashes then; and the issues as they were then.
    pub share_folder: Option<PathBuf>,
    pub share_removed: Vec<String>,
    pub share_known: HashMap<String, String>,
    pub share_seen: u64,
    /// The house the reports are in the style of, and only the issues given to the person shown.
    pub house: crate::export::report::House,
    pub only_mine: bool,
    /// Sharing and the house style are folded open.
    pub setup_open: bool,
    /// The BCF server of the project, the projects it offers to choose from, and the issues
    /// removed here since it was last brought to the same.
    pub server: crate::app::kinds::validator::bcf_api::Server,
    pub server_projects: Vec<(String, String)>,
    pub server_removed: Vec<String>,
    pub server_seen: crate::app::kinds::validator::bcf_api::Seen,
    /// The walk of each room to its way out (by the room's element), and the room whose walk
    /// the 3D view draws.
    pub routes: HashMap<u64, Vec<[f32; 3]>>,
    pub route_shown: Option<u64>,
    /// The issues are written as BCF 3.0, not 2.1.
    pub bcf3: bool,
    /// The BCF files taken in and sent out, the last first; and who the next one goes to.
    pub exchanges: Vec<Exchange>,
    /// What the last BCF file taken in or sync with a server changed in the issues.
    pub overview: Option<Overview>,
    pub party: String,
    /// Whether a file sent holds the open issues only.
    pub send_open: bool,
    /// The clashes of the run before that this run no longer found, and whether the list shows
    /// them; whether this run was compared with one before; whether it is of a selection only.
    pub resolved: Vec<crate::app::kinds::validator::rules::ClashMemo>,
    pub show_resolved: bool,
    pub compared: bool,
    pub partial_run: bool,
    /// The elements of the clash or the finding picked, and whether each is the second of a
    /// clash: drawn wholly in soft red (the second blue) as long as they are what is selected.
    pub pointed: Vec<(u64, bool)>,
    /// The clashing elements a picture shows: the first of each clash and the second.
    pub clash_shown: Option<(std::collections::HashSet<u64>, std::collections::HashSet<u64>)>,
    /// With them: the elements near enough to show as their surroundings, and the element most
    /// of the clashes share (a floor many pipes go through), drawn lighter.
    pub clash_near: std::collections::HashSet<u64>,
    pub clash_shared: Option<u64>,
    /// The issues made of clashes still to get their picture: the issue, and the clashes it
    /// shows; with the view as it was before the first, to come back to.
    pub clash_shots: Vec<(String, Vec<ClashRow>)>,
    pub clash_shot_back: Option<ShotBack>,
    /// The boxes of the elements, for the model with this id: worked out once for a report.
    pub boxes: Option<(u64, Arc<HashMap<u64, crate::model::Bounds>>)>,
    /// The amounts of the room checks as typed.
    pub room_amounts: Vec<String>,
    /// Per clash test, the share of places that may be without sight, as typed.
    pub sight_shares: Vec<String>,
    /// Per clash test, the lower and upper bound of a measure or a count, as typed.
    pub bounds: Vec<[String; 2]>,
    /// The tolerance of the matrix as typed, and the ways to group in the list to choose from.
    pub matrix_amount: String,
    /// The most clashes a run keeps: the number the text is of, and the text as typed.
    pub clash_limit: (usize, String),
    /// What the last run made of the model and found per test, for the next run to begin with.
    pub clash_kept: crate::app::kinds::validator::state::KeptRun,
    /// The column of the matrix picked (by its discipline), and its width as typed.
    pub matrix_column: Option<usize>,
    pub matrix_column_width: String,
    pub groupings: Vec<GroupChoice>,
    pub checking: bool,
    pub show_check_settings: bool,
    pub finding_group: Option<(Option<String>, String)>,
    /// How high the list of models over the tabs was dragged; none: as many rows as it needs.
    pub models_height: Option<f32>,
    pub finding_page: usize,
    pub clash_cut: Option<crate::section::SectionBox>,
    pub clashing: bool,
    pub redrawing_cloud: bool,
    pub running: bool,
    /// What the list of issues is narrowed to, and whether closed ones show.
    pub search: String,
    pub show_closed: bool,
    /// The status and the assignee the list is narrowed to; empty is all.
    pub status_filter: String,
    pub assignee_filter: String,
    /// What those two are chosen from, in the language of the interface: all first.
    pub filter_statuses: Vec<Choice>,
    pub filter_people: Vec<Choice>,
    /// What a clash test can take as a side: everything, a model, a layer, a class; for the
    /// model with this id.
    pub sides: Vec<Side>,
    pub sides_for: Option<(u64, Language)>,
    /// The labels of the issue shown, as typed.
    pub labels_text: String,
    /// The people an issue can be assigned to: you and everyone the issues name.
    pub team: Vec<Choice>,
    /// Whether the list of clashes shows the accepted ones too.
    pub show_accepted: bool,
    /// The two open models compared (their places), and what changed.
    pub compare_pair: (usize, usize),
    pub comparison: Option<Comparison>,
    /// The open models to choose from, by name.
    pub model_names: Vec<Choice>,
    /// Whether what a click in a list goes to shows alone, the rest of the model hidden.
    /// Kept as `on_click == OnClick::Isolate`.
    pub isolate: bool,
    /// What a click on a finding does in the 3D view.
    pub on_click: crate::app::kinds::validator::state::OnClick,
    /// Whether the checks list only what does not pass.
    pub only_failed: bool,
    /// What the lists to choose from offer, in the language of the interface, and the amounts of
    /// the clash tests as typed: the panel shows them as they are kept here.
    pub statuses: Vec<Label>,
    pub priorities: Vec<Label>,
    pub amounts: Vec<String>,
    pub labelled: Option<Language>,
    pub notice: Option<(Tone, String)>,
    /// A file dialog was asked for and has not answered: Windows can take seconds to show the
    /// first one, so the panel says it is coming.
    pub dialog_open: bool,
    /// The language of the interface: what the panel reports is said in it.
    pub language: Language,
    pub cancel: Arc<AtomicBool>,
    pub run: u64,
    /// The elements of the model by GlobalId, for the model with this id.
    pub guids: Option<(u64, Arc<HashMap<String, u64>>)>,
    /// The topic a picture of the view is being taken for.
    pub shot_for: Option<String>,
    /// The dimensions and remarks drawn in the view came from an issue's viewpoint: they go
    /// when another issue is shown, the issue is removed or other issues come in.
    pub markup: bool,
    /// The picker of an own rule that is open: the rule, and its class (1) or property (3); with
    /// what its search has typed.
    pub info_pick: Option<(usize, u8)>,
    /// Whether the class picker open searches IFC 4.3 in bSDD too (asked for on purpose).
    pub info_bsdd: bool,
    pub info_search: String,
    /// The classes of the open model with how many elements each has: counted when a class
    /// picker opens, not every frame.
    pub info_classes: Vec<(String, usize)>,
    /// What bSDD gave: its IFC 4.3 classes (none: not asked yet), the properties per class (by
    /// the class in lower case), and what is being asked of it now ("" for the classes).
    pub bsdd_classes: Option<Result<Vec<crate::app::kinds::validator::bsdd::Class>, String>>,
    pub bsdd_properties: HashMap<String, Result<Vec<crate::app::kinds::validator::bsdd::Property>, String>>,
    pub bsdd_asking: std::collections::HashSet<String>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for State {
    fn default() -> Self {
        // who you are, as you set it, else the name you log in with
        let kept = user_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let author = kept.unwrap_or_else(|| std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into()));
        State {
            packages: Default::default(),
            pictures: HashMap::new(),
            tab: Tab::default(),
            issues: Issues::new(),
            issues_path: None,
            issues_changed: false,
            topic: None,
            ticked: Default::default(),
            issue_order: Default::default(),
            issue_grouping: Default::default(),
            issues_per: Default::default(),
            issue_orders: Vec::new(),
            issue_groupings: Vec::new(),
            comment: String::new(),
            author,
            rule_sets: Vec::new(),
            rule_set: 0,
            built_in_sets: Vec::new(),
            check_sets: Vec::new(),
            check_sets_ticked: false,
            custom_before: None,
            check_sets_open: false,
            checked_sets: Vec::new(),
            unchecked_models: Default::default(),
            checked_aside: Vec::new(),
            folded_results: Default::default(),
            export_open: false,
            loaded_ids: Vec::new(),
            results_full: false,
            custom_set: None,
            checked: Vec::new(),
            checked_before: Vec::new(),
            open_spec: None,
            clashes: Vec::new(),
            clash: None,
            grouping: Grouping::default(),
            group_property: String::new(),
            clash_sets: Vec::new(),
            clash_sets_ticked: false,
            clash_sets_open: false,
            clashed_sets: Vec::new(),
            clash_tests: Vec::new(),
            clash_told: Default::default(),
            clash_ran: None,
            unclashed_models: Default::default(),
            clashes_aside: Vec::new(),
            clash_left: Default::default(),
            show_clash_advanced: false,
            clash_edit: 0,
            clash_before: None,
            clash_rule_open: None,
            clash_rule_more: false,
            clash_matrix_open: false,
            open_test: None,
            folded_clash_sets: Default::default(),
            clash_page: 0,
            clash_group_page: 0,
            show_runs: false,
            show_advanced: false,
            open_group: None,
            matrix_amount: String::new(),
            clash_limit: Default::default(),
            clash_kept: Default::default(),
            matrix_column: None,
            matrix_column_width: String::new(),
            inform: Default::default(),
            views: Default::default(),
            classify: Default::default(),
            cloud: Default::default(),
            report_job: None,
            rerun: false,
            share_folder: share_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| PathBuf::from(s.trim())).filter(|p| p.is_dir()),
            share_removed: Vec::new(),
            share_known: HashMap::new(),
            share_seen: 0,
            house: house_file().and_then(|f| std::fs::read(f).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default(),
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
            overview: None,
            party: String::new(),
            send_open: true,
            resolved: Vec::new(),
            show_resolved: false,
            compared: false,
            partial_run: false,
            pointed: Vec::new(),
            clash_shown: None,
            clash_near: Default::default(),
            clash_shared: None,
            clash_shots: Vec::new(),
            clash_shot_back: None,
            boxes: None,
            room_amounts: Vec::new(),
            sight_shares: Vec::new(),
            bounds: Vec::new(),
            groupings: Vec::new(),
            checking: false,
            show_check_settings: true,
            finding_group: None,
            models_height: None,
            finding_page: 0,
            clash_cut: None,
            clashing: false,
            redrawing_cloud: false,
            running: false,
            search: String::new(),
            show_closed: true,
            status_filter: String::new(),
            assignee_filter: String::new(),
            filter_statuses: Vec::new(),
            filter_people: Vec::new(),
            team: Vec::new(),
            labels_text: String::new(),
            show_accepted: true,
            compare_pair: (0, 1),
            comparison: None,
            model_names: Vec::new(),
            sides: Vec::new(),
            sides_for: None,
            isolate: false,
            on_click: Default::default(),
            only_failed: true,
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
            info_pick: None,
            info_bsdd: false,
            info_search: String::new(),
            info_classes: Vec::new(),
            bsdd_classes: None,
            bsdd_properties: HashMap::new(),
            bsdd_asking: Default::default(),
        }
    }
}

}

pub mod events {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::{Checked, ClashRow, Decision, GroupChoice, Tab};
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::view::Choice;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::ClashKind;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::section::SectionPlane;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::selection::Pickable;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use bim_bcf::issues::Issues;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::path::PathBuf;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::time::Instant;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    Package(crate::app::kinds::validator::packages::Action),
    Tab(Tab),
    Open(File),
    Opened(File, Option<PathBuf>),
    SaveIssues,
    SaveIssuesTo(Option<PathBuf>),
    /// Put away the overview of what the last exchange of issues changed.
    ChangesClose,
    /// An issue ticked in the list or not any more, and all the list shows ticked or none.
    TickIssue(String, bool),
    TickShown(bool),
    /// How the list of issues is ordered and grouped.
    OrderIssues(crate::app::kinds::validator::state::IssueOrder),
    GroupIssues(crate::app::kinds::validator::state::IssueGrouping),
    /// What an issue made of failed checks holds.
    IssuesPer(crate::app::kinds::validator::state::IssuesPer),
    /// The issues ticked, else the one picked, as a BCF file of their own: asks where, then writes.
    SaveSelection,
    SaveSelectionTo(Option<PathBuf>),
    SaveRules,
    SaveRulesTo(Option<PathBuf>),
    Topic(Option<String>),
    Viewpoint(String, usize),
    NewIssue,
    Shot(Arc<iced::window::Screenshot>),
    /// The picture of the clashes of an issue made of them.
    ClashShot(Arc<iced::window::Screenshot>),
    Title(String),
    Description(String),
    Status(&'static str),
    Priority(&'static str),
    Assigned(String),
    Comment(String),
    AddComment,
    /// Who you are: the author of what you make.
    User(String),
    Due(String),
    Labels(String),
    KindOf(&'static str),
    AssignTo(Choice),
    Decide(usize, Decision),
    /// Who a clash is for, and what is said of it.
    ClashFor(usize, Choice),
    ClashNote(usize, String),
    /// Who all the clashes of a group (by its number) are for, and what is said of the group: each clash of it takes it.
    GroupFor(usize, Choice),
    GroupNote(usize, String),
    ShowAccepted(bool),
    /// A section box around what is selected.
    SectionAround,
    CompareOld(Choice),
    CompareNew(Choice),
    Compare,
    /// An element of the comparison: 0 added, 1 removed, 2 changed, and its place in that list.
    ComparePick(u8, usize),
    /// The issues as a report: a page with each issue, its picture and its comments.
    ExportIssues,
    Isolate(bool),
    OnClick(crate::app::kinds::validator::state::OnClick),
    /// To the clash before (−1) or after (1) the one picked.
    Step(i32),
    Search(String),
    ShowClosed(bool),
    /// Narrow the list to a status, or to an assignee; empty lifts it.
    FilterStatus(String),
    FilterAssignee(String),
    OnlyFailed(bool),
    RemoveTopic,
    /// Take away the dimensions and remarks of the viewpoint shown.
    ClearMarkup,
    RuleSet(usize),
    ModelChecks(bool),
    ShowCheckSettings(bool),
    FindingGroup(Option<(Option<String>, String)>),
    FindingPage(usize),
    Optimize,
    OptimizeTo(Option<PathBuf>),
    Optimized(Result<(u64, u64, PathBuf), String>),
    Ils(bool),
    /// The checks of rooms, doors, escape routes and fire separations.
    Rooms(bool),
    /// One of their amounts as typed: room height, door width, door height, escape distance.
    RoomAmount(usize, String),
    /// A loaded IDS file (its place among the rule sets) taken out again.
    RemoveIds(usize),
    Check,
    Checked(u64, Vec<Checked>),
    Spec(Option<(usize, usize)>),
    Finding(usize, u32),
    IssuesFromChecks,
    Export(Report),
    ExportTo(Report, Option<PathBuf>),
    ClashOn(usize, bool),
    /// Whether a clash test is only between models.
    ClashBetween(usize, bool),
    /// The storeys a clash test is of, and its tolerances per pair of classes, as typed.
    ClashStoreys(usize, String),
    ClashPairs(usize, String),
    /// Its property and the value it asks, the names a sight-line test wants seen, and the
    /// share of places that may be without sight, as typed.
    ClashProperty(usize, String),
    ClashValue(usize, String),
    ClashSightNames(usize, String),
    /// The walls a frame test takes, by type or name, as typed.
    ClashFrameWalls(usize, String),
    /// Whether a test for room to work asks it before and behind the device.
    ClashBothSides(usize, bool),
    ClashSightShare(usize, String),
    ClashKindOf(usize, ClashKind),
    ClashAmount(usize, String),
    /// What a measure test measures, and its bounds (the upper one when true), as typed.
    ClashMeasure(usize, crate::app::kinds::validator::rules::Measure),
    ClashBound(usize, bool, String),
    /// The earlier test whose clashes a side takes its elements from (the first side when true), as typed.
    ClashFoundBy(usize, bool, String),
    /// The exceptions of a test, as typed.
    ClashExcept(usize, String),
    /// The first (true) or second side of a clash test.
    ClashSide(usize, bool, Side),
    /// The selected elements against the rest of the model.
    ClashSelection,
    AddClashRule,
    RemoveClashRule(usize),
    /// All clash tests of the rule set being changed.
    RemoveAllClashRules,
    Clash,
    Clashed(u64, Vec<ClashRow>),
    PickClash(usize),
    /// A picture of the view for the report being made.
    ReportShot(Instant, Arc<iced::window::Screenshot>),
    /// Colours, sets and takeoffs.
    Inform(crate::app::kinds::validator::inform::Event),
    Views(crate::app::kinds::validator::rule_views::Event),
    Classes(crate::app::kinds::validator::classify::Event),
    /// A point cloud against the model.
    Cloud(crate::app::kinds::validator::cloud::Event),
    IssueFromClash(usize),
    IssuesFromClashes,
    GroupBy(GroupChoice),
    /// The property the clashes are grouped by (when grouping by property), as typed.
    GroupProperty(String),
    ShowResolved(bool),
    /// The rule set's own rules: one more, one less, switched, a field of one typed (0 its
    /// name, 1 its class, 2 its property set, 3 its property, 4 its value).
    AddInfoRule,
    /// The properties the data dictionary has for the class of a rule: asked for, and given.
    Bsdd(usize),
    /// The class asked, the property set typed with it (empty for all), and what the bSDD gave.
    BsddGave(String, String, Result<Vec<crate::app::kinds::validator::bsdd::Property>, String>),
    /// The picker of a rule's class (1) or property (3) opened, or closed (none); what its
    /// search has typed; a class picked (its properties are then asked of bSDD), a property
    /// picked with its set.
    InfoPick(Option<(usize, u8)>),
    InfoSearch(String),
    InfoClass(usize, String),
    InfoProperty(usize, crate::app::kinds::validator::bsdd::Property),
    /// What an own rule asks of its value.
    InfoCondition(usize, crate::app::kinds::validator::rules::ValueCondition),
    /// The class picker asked to search IFC 4.3 in bSDD (only then is bSDD asked for classes).
    InfoBsdd,
    /// What bSDD gave: its IFC 4.3 classes, the properties of a class.
    BsddClasses(Result<Vec<crate::app::kinds::validator::bsdd::Class>, String>),
    BsddProperties(String, Result<Vec<crate::app::kinds::validator::bsdd::Property>, String>),
    RemoveInfoRule(usize),
    InfoRuleOn(usize, bool),
    InfoRuleField(usize, u8, String),
    /// Whether the clash tests run again when a model changes.
    AutoRerun(bool),
    /// The folder the project is shared through: asked for, chosen (none: not shared), synced.
    /// The house of the reports: its name (0) or colour (1) typed, a logo asked for, chosen, taken off.
    House(u8, String),
    HouseLogo,
    HouseLogoIs(Option<PathBuf>),
    HouseLogoOff,
    /// Only the issues given to the person.
    OnlyMine(bool),
    Setup(bool),
    /// The BCF server: its address (0) or token (1) typed, asked for its projects, what it
    /// answered (the version it speaks and its projects), a project chosen, brought to the same,
    /// what that gave (the issues as they are now), and let go.
    Server(u8, String),
    ServerConnect,
    ServerSaid(Result<(String, Vec<(String, String)>), String>),
    ServerProject(String, String),
    ServerSync,
    ServerSynced(Box<Result<(Issues, crate::app::kinds::validator::share::Synced, crate::app::kinds::validator::bcf_api::Seen), String>>),
    ServerOff,
    ShareFolder,
    ShareFolderIs(Option<PathBuf>),
    Unshare,
    Sync,
    /// Whether the issues are written as BCF 3.0 (else 2.1).
    Bcf3(bool),
    /// Who the next BCF file goes to, as typed.
    Party(String),
    SendOpen(bool),
    /// Send the issues to the party as a BCF file: asks where, then writes.
    Send,
    SendTo(Option<PathBuf>),
    /// The clash picked, or else the group open: decided on, or made an issue of.
    DecidePicked(Decision),
    IssueFromPicked,
    /// The advanced settings of the clash tests (the tests, the matrix) shown, or closed and kept.
    ShowClashAdvanced(bool),
    /// Those closed without keeping what was changed in them.
    DropClashAdvanced,
    /// Those shown on the clash tests of the rule set at a place, instead of on one's own.
    EditClashSet(usize),
    /// In those: a test opened, or none; what narrows it down shown or folded away; the matrix
    /// of disciplines shown or folded away.
    ClashRuleOpen(Option<usize>),
    ClashRuleMore(bool),
    ClashMatrixOpen(bool),
    /// What a clash test is called, as typed.
    ClashName(usize, String),
    /// A rule set ticked (true) or not among the clash tests that run together.
    ClashSet(usize, bool),
    /// The list of clash tests to tick opened (true) or closed.
    ClashSetsOpen(bool),
    /// Of the rule set at a place, one of its tests (its own, then its pairs of classes) on or off.
    ClashTestOn(usize, usize, bool),
    /// An open model ticked (true) or not to be clashed.
    ClashModel(usize, bool),
    /// A test opened in the list of clashes; none: closed.
    OpenTest(Option<String>),
    /// The clashes of a rule set unfolded (true) or folded away.
    ResultsClashSet(usize, bool),
    /// The page of the open test's groups, and of the open group's clashes.
    ClashPage(usize),
    ClashGroupPage(usize),
    /// The earlier clash runs shown or folded away.
    ShowRuns(bool),
    /// The advanced settings of the checks shown (true) or folded away.
    ShowAdvanced(bool),
    /// The advanced settings closed without keeping what was changed in them.
    DropAdvanced,
    /// A rule set ticked (true) or not among the checks that run together.
    CheckSet(usize, bool),
    /// The list of checks to tick opened (true) or closed.
    CheckSetsOpen(bool),
    /// An open model ticked (true) or not to be checked.
    CheckModel(usize, bool),
    /// The results of a model unfolded (true) or folded away.
    ResultsModel(usize, bool),
    /// All of one's own rules taken out at once.
    RemoveAllInfoRules,
    /// The list of report formats of the check results opened (true) or closed.
    ExportOpen(bool),
    /// The check results over the whole panel (true) or under the settings.
    ResultsFull(bool),
    /// A group of clashes: opens it in the list (or closes it) and selects its elements.
    PickGroup(usize),
    DecideGroup(usize, Decision),
    IssueFromGroup(usize),
    /// The pair of disciplines (by their places) ticked in the matrix, or taken out.
    MatrixCell(usize, usize),
    AddDiscipline,
    RemoveDiscipline(usize),
    DisciplineName(usize, String),
    DisciplineSide(usize, Side),
    /// The column of the matrix (by its discipline) picked to move or widen, or none.
    MatrixColumnPick(Option<usize>),
    /// The picked column one place to the left (-1) or right (1).
    MatrixColumnMove(i32),
    /// The head of a column dragged so many places, its edge to this width.
    MatrixColumnDrop(usize, i32),
    MatrixColumnSize(usize, f32),
    /// How high the list of models is, dragged; none: as many rows as it needs.
    ModelsHeight(Option<f32>),
    /// The width of the picked column, as typed.
    MatrixColumnWidth(String),
    MatrixAmount(String),
    /// The most clashes a run keeps, as typed.
    ClashLimit(String),
    MatrixBetween(bool),
    Cancel,
    Dismiss,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A file a dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum File {
    Bcf,
    Ids,
    Rules,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A picture a report takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    /// The view as it is, for the cover.
    Cover,
    /// A group of clashes, shown.
    Group(usize),
    /// An issue without a picture of its own, from its viewpoint.
    Issue(usize),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A report to save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Html,
    Csv,
    Json,
    /// What passed, failed and changed since the check before, as plain text.
    Summary,
    ClashesCsv,
    IssuesHtml,
    /// The checks and the clashes as a PDF to read, and as an Excel workbook.
    Pdf,
    Xlsx,
    /// The issues alone as a PDF.
    IssuesPdf,
    /// The rule set's own rules as an IDS file.
    OwnIds,
}
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Report {
    pub fn destination(self) -> (&'static str, &'static str) {
        match self {
            Report::Summary => ("summary", "txt"),
            Report::Html => ("check", "html"),
            Report::Csv => ("check", "csv"),
            Report::Json => ("check", "json"),
            Report::ClashesCsv => ("clashes", "csv"),
            Report::IssuesHtml => ("issues", "html"),
            Report::Pdf => ("report", "pdf"),
            Report::IssuesPdf => ("issues", "pdf"),
            Report::OwnIds => ("rules", "ids"),
            Report::Xlsx => ("report", "xlsx"),
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A PDF report being made: the pictures still to take and those taken, and the view as it
/// was, to come back to.
pub struct ReportJob {
    pub section: Option<crate::section::SectionBox>,
    pub section_on: bool,
    pub path: PathBuf,
    pub scope: crate::app::kinds::validator::reports::Scope,
    pub todo: Vec<Shot>,
    pub pictures: HashMap<usize, crate::export::report::Jpeg>,
    pub issue_pictures: HashMap<usize, crate::export::report::Jpeg>,
    pub cover: Option<crate::export::report::Jpeg>,
    pub camera: crate::viewport::camera::Camera,
    pub selection: Vec<Pickable>,
    pub hidden: Arc<crate::units::UnitKeySet>,
    pub plane: Option<SectionPlane>,
    pub measured: Vec<crate::measure::Measurement>,
    pub open_group: Option<usize>,
    pub clash: Option<usize>,
    pub started: Instant,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A BCF file that went between this project and another party.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Exchange {
    /// Taken in from the party (true) or sent to it.
    pub incoming: bool,
    pub file: String,
    /// Who sent it or whom it went to.
    pub party: String,
    pub date: String,
    /// Issues in the file; of one taken in, those new here and those changed here.
    pub issues: usize,
    pub added: usize,
    pub updated: usize,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the last exchange of issues (a BCF file taken in, a sync with a server) changed here:
/// the issues new, changed, closed by it and gone, each as its id and its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overview {
    /// Where it came from: the file's name, or the server's project.
    pub from: String,
    pub date: String,
    pub new: Vec<(String, String)>,
    pub changed: Vec<(String, String)>,
    pub closed: Vec<(String, String)>,
    pub gone: Vec<(String, String)>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Overview {
    /// What `now` differs from `before` by.
    pub fn of(from: &str, before: &Issues, now: &Issues) -> Overview {
        let changes = now.changes_since(before);
        let titled = |issues: &Issues, ids: &[String]| -> Vec<(String, String)> { ids.iter().map(|id| (id.clone(), issues.topics.iter().find(|t| &t.guid == id).map(|t| t.title.clone()).unwrap_or_default())).collect() };
        Overview {
            from: from.to_string(),
            date: bim_bcf::issues::now(),
            new: titled(now, &changes.new),
            changed: titled(now, &changes.changed),
            closed: titled(now, &changes.closed),
            gone: titled(before, &changes.removed),
        }
    }

    /// How many issues it names.
    pub fn total(&self) -> usize {
        self.new.len() + self.changed.len() + self.closed.len() + self.gone.len()
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// The view as it was before the pictures of issues made of clashes were taken.
#[derive(Debug, Clone)]
pub struct ShotBack {
    pub camera: crate::viewport::camera::Camera,
    pub selection: Vec<Pickable>,
    pub section: Option<crate::section::SectionBox>,
    pub section_on: bool,
}
}

pub mod rules {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use serde::{Deserialize, Serialize};
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::path::PathBuf;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleSet {
    pub name: String,
    pub description: String,
    /// IDS files, as paths beside the rule set's file or absolute.
    pub ids: Vec<PathBuf>,
    /// The built-in model checks: project, spatial structure, GlobalIds, units, proxies, materials.
    pub model_checks: bool,
    /// The BIM basis ILS profile: file name, storeys, NL-SfB, load bearing, external, fire rating.
    pub ils: bool,
    /// The pattern storey names must fit for the ILS profile; empty: the profile's own.
    pub storey_pattern: String,
    pub clashes: Vec<ClashRule>,
    /// The disciplines of the matrix, and which of them are tested against which: each pair by
    /// the names of its two disciplines, a discipline against itself too.
    pub disciplines: Vec<Discipline>,
    pub matrix: Vec<[String; 2]>,
    /// How far the elements of the matrix may cross (millimetres), and whether a pair of the
    /// matrix is only tested between models.
    pub matrix_tolerance_mm: f32,
    pub matrix_between_models: bool,
    /// The columns of the matrix as the project has them: in this order, each with its width
    /// (pixels). A discipline not named here follows the ones that are, in its own order, at the
    /// usual width; a name that is no discipline is left out.
    pub matrix_columns: Vec<MatrixColumn>,
    /// The most clashes a run keeps: one that finds as many stops there.
    pub clash_limit: usize,
    pub selection_sets: Vec<SelectionSet>,
    pub takeoffs: Vec<Takeoff>,
    /// Views made of rules: what to hide, colour and make see-through.
    pub views: Vec<RuleView>,
    /// The project's own classifications of its elements, by rules.
    pub classifications: Vec<Classification>,
    /// The matrix of classes: pairs of classes tested against each other.
    pub class_matrix: Vec<ClassPair>,
    /// The clashes of the last run, with what was decided on them: the next run takes the
    /// decisions over and tells what is new and what is solved. And the runs so far.
    pub clash_memory: Vec<ClashMemo>,
    pub clash_runs: Vec<ClashRun>,
    /// The project's own rules on properties.
    pub info_rules: Vec<InfoRule>,
    /// Whether the clash tests run again when a model changes.
    pub auto_rerun: bool,
    /// The room checks: what they ask, in the units the rules give them.
    pub rooms: RoomRules,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for RuleSet {
    fn default() -> Self {
        RuleSet {
            name: String::new(),
            description: String::new(),
            ids: Vec::new(),
            model_checks: true,
            ils: false,
            storey_pattern: String::new(),
            clashes: Vec::new(),
            disciplines: Vec::new(),
            matrix: Vec::new(),
            matrix_tolerance_mm: 2.0,
            matrix_between_models: true,
            matrix_columns: Vec::new(),
            clash_limit: 5000,
            selection_sets: Vec::new(),
            takeoffs: Vec::new(),
            views: Vec::new(),
            classifications: Vec::new(),
            class_matrix: Vec::new(),
            clash_memory: Vec::new(),
            clash_runs: Vec::new(),
            info_rules: Vec::new(),
            auto_rerun: false,
            rooms: RoomRules::default(),
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a clash test looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClashKind {
    /// Elements that cross.
    #[default]
    Hard,
    /// Elements that come too near.
    Clearance,
    /// Elements that have to be seen (signs, or what a camera watches from: the camera) with
    /// something standing in the line of sight to them.
    Sight,
    /// Openings (the first side) that lack steel (the second side) around them: a post at each
    /// side, a lintel above and, a window, a sill member below.
    Frame,
    /// The first side lies above the second, within the clearance distance asked: a pipe over a
    /// switch cabinet. (Below: the sides the other way round.)
    Above,
    /// A rule on one element: what the first side's elements measure (volume, area, height)
    /// has to stay within the bounds. The second side is not used.
    Measure,
    /// A rule that something has to be there: each element of the first side (a room) has to
    /// hold, of the elements of the second side (a smoke detector), a count or a sum of their
    /// measure within the bounds ("at least one per room").
    Must,
    /// Room to work at a device (the first side): the space before it or behind it, or both,
    /// as wide and high as it is and as deep as the clearance, has to be free of the second side.
    Free,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A clash as the rule set remembers it from the last run: the two elements by the keys they
/// keep from one version of a model to the next, what was decided on it, and what it was called.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClashMemo {
    pub key: String,
    /// open, accepted or rejected.
    pub decision: String,
    pub rule: String,
    pub a: String,
    pub b: String,
    /// Where it is (metres): an element modelled anew has another key, but its clash is still
    /// between elements of the same names in the same place.
    pub at: [f32; 3],
    /// Who it is for, and what was said of it.
    pub assigned: String,
    pub note: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A clash test: the elements of `a` against those of `b`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClashRule {
    pub name: String,
    pub a: Selector,
    pub b: Selector,
    pub kind: ClashKind,
    /// How far elements may cross (millimetres).
    pub tolerance_mm: f32,
    /// How near elements may come (millimetres), for a clearance test.
    pub clearance_mm: f32,
    /// Whether the test runs with the rule set.
    pub on: bool,
    /// Only between models: with several models open, the elements of one model are not tested
    /// against each other (the parts of one supplier's assembly touch by design).
    pub between_models: bool,
    /// Only the elements of these storeys, by name (`00*, 01*`; several with a comma between;
    /// empty: all). An element is of the highest storey that begins at or under its foot.
    pub storeys: String,
    /// Only the elements whose property `property` has the value `value` (`*` at an end
    /// stands for anything); no property: all.
    pub property: String,
    pub value: String,
    /// How far two classes may cross, where that is more than the test allows:
    /// `IfcPipe* x IfcWall* = 25; IfcCovering x IfcDuct* = 40` (millimetres).
    pub pair_tolerances: String,
    /// A sight-line test: from how far the element has to be seen (metres), and the share of
    /// the places looked from that may be without sight of it (percent).
    pub sight_m: f32,
    pub sight_blocked_pct: f32,
    /// A sight-line test: only the elements whose name fits one of these have to be seen
    /// (`*exit*, *vlucht*`; several with a comma between; empty: all the first side takes).
    pub sight_names: String,
    /// A frame test: how far steel may stand from the edge of the opening (millimetres), and
    /// the walls whose openings are tested, by their type or name (`*sandwich*`; empty: all).
    pub frame_reach_mm: f32,
    pub frame_walls: String,
    /// A test for room to work: the space before and the one behind both have to be free,
    /// not only one of them.
    pub both_sides: bool,
    /// A measure test: what is measured of each element of the first side, and the bounds it
    /// has to stay within (0: not asked): metres cubed, squared or plain, as the measure says.
    pub measure: Measure,
    pub bound_min: f32,
    pub bound_max: f32,
    /// Elements both sides leave out, as an expression of terms (`class:IfcWall* & !name:*buiten*;
    /// layer:Temp*`: `;` between alternatives (or), `&` between terms (and), `!` for not); see
    /// `collab::except`. Empty: none.
    pub except: String,
    /// How much its clashes weigh, and whether they are agreed to as they are found.
    pub severity: Severity,
    pub accept: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a test measures of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Measure {
    /// The volume its mesh holds.
    #[default]
    Volume,
    /// The area of all its faces.
    Area,
    /// The height of its box.
    Height,
    /// How many elements (of the second side, inside each of the first side's).
    Count,
    /// The way it looks: the bearing of its largest upright face, in degrees from the model's
    /// north, clockwise.
    Orientation,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for ClashRule {
    fn default() -> Self {
        ClashRule { name: String::new(), a: Selector::default(), b: Selector::default(), kind: ClashKind::Hard, tolerance_mm: 2.0, clearance_mm: 50.0, on: true, between_models: false, storeys: String::new(), property: String::new(), value: String::new(), pair_tolerances: String::new(), sight_m: 20.0, sight_blocked_pct: 50.0, sight_names: String::new(), frame_reach_mm: 250.0, frame_walls: String::new(), both_sides: false, measure: Measure::Volume, bound_min: 0.0, bound_max: 0.0, except: String::new(), severity: Severity::Moderate, accept: false }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A discipline of the project: what it is called and which elements are its own (its model, its
/// layers or its classes).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Discipline {
    pub name: String,
    pub take: Selector,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A column of the discipline matrix: whose it is, and how wide it is drawn.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatrixColumn {
    pub discipline: String,
    pub width: f32,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A set of elements kept under a name: those of a selection, by the keys they keep from one
/// version of a model to the next (GlobalId, else the file's own id), or those whose property
/// `property` has the value `value` (`*` at an end stands for anything).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SelectionSet {
    pub name: String,
    pub keys: Vec<String>,
    pub property: String,
    pub value: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// An information takeoff: which elements (what they are, and a property with a value when
/// `property` is set), grouped by up to two properties, with how many there are and their
/// length, area and volume.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Takeoff {
    pub name: String,
    pub take: Selector,
    pub property: String,
    pub value: String,
    /// The properties the rows are grouped by; none: a row for each element.
    pub group_by: Vec<String>,
    /// A property whose values each get a column, with `shows` summed for every row and value;
    /// empty: the columns are the number and the quantities.
    pub across: String,
    pub shows: Amount,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the cells of a takeoff with a property across say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Amount {
    #[default]
    Count,
    Length,
    Area,
    Volume,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A view made of rules, kept to look at the models for one purpose (the structure in colours,
/// what has no fire rating, the services alone): every element as the first of its rules that
/// takes it says, the others as `others` says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleView {
    pub name: String,
    pub rules: Vec<ViewRule>,
    pub others: Others,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A classification the project agrees on (NL-SfB, its own): every element of every model in
/// the first class one of whose rules takes it, whatever its file calls it. Nothing is written
/// into the files; the class is a property the Validator reads.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Classification {
    pub name: String,
    pub classes: Vec<ClassDef>,
    /// Every class that takes an element is one of its classes, not only the first.
    pub all: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A pair of the matrix of classes: the elements of the classes whose code fits `a` (`5*`, a
/// group of classes) against those that fit `b`, in classification `classification`, how far
/// they may cross, how much a clash weighs, and whether its clashes are agreed to at once (an
/// electrical box in a wall).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassPair {
    pub classification: String,
    pub a: String,
    pub b: String,
    pub tolerance_mm: f32,
    pub severity: Severity,
    pub accept: bool,
    pub on: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl RuleSet {
    /// Takes in the classifications and pairs of the matrix of a project: a classification of the
    /// same name is replaced, a new one added; a pair of the same classification and sides the same.
    pub fn adopt_classes(&mut self, classifications: Vec<Classification>, matrix: Vec<ClassPair>) {
        for c in classifications {
            match self.classifications.iter_mut().find(|own| own.name == c.name) {
                Some(own) => *own = c,
                None => self.classifications.push(c),
            }
        }
        for pair in matrix {
            match self.class_matrix.iter_mut().find(|own| (&own.classification, &own.a, &own.b) == (&pair.classification, &pair.a, &pair.b)) {
                Some(own) => *own = pair,
                None => self.class_matrix.push(pair),
            }
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl RuleSet {
    /// Takes in what a project brings: the classes as `adopt_classes`, and each selection set,
    /// takeoff and view by its name (one of the same name is replaced, a new one added).
    pub fn adopt_project(&mut self, adopting: crate::app::kinds::validator::classify::Adopting) {
        fn by_name<T>(own: &mut Vec<T>, new: Vec<T>, name: impl Fn(&T) -> &str) {
            for item in new {
                match own.iter().position(|o| name(o) == name(&item)) {
                    Some(at) => own[at] = item,
                    None => own.push(item),
                }
            }
        }
        self.adopt_classes(adopting.classifications, adopting.matrix);
        by_name(&mut self.selection_sets, adopting.selection_sets, |s| &s.name);
        by_name(&mut self.takeoffs, adopting.takeoffs, |t| &t.name);
        by_name(&mut self.views, adopting.views, |v| &v.name);
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for ClassPair {
    fn default() -> Self {
        ClassPair { classification: String::new(), a: String::new(), b: String::new(), tolerance_mm: 2.0, severity: Severity::Moderate, accept: false, on: true }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl ClassPair {
    /// What its test is called: `NL-SfB: 5* × 2*`.
    pub fn name(&self) -> String {
        format!("{}: {} × {}", self.classification, self.a.trim(), self.b.trim())
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A run of the clash tests: when, how many clashes it found, how many of them the run before
/// did not have, how many of that run's it no longer found, and how many are not accepted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClashRun {
    pub date: String,
    pub total: usize,
    pub new: usize,
    pub resolved: usize,
    pub open: usize,
    /// How many are open per test (a pair of disciplines of the matrix is a test).
    pub per_test: Vec<(String, usize)>,
    /// The models it was run on: the name of each file and when it was last written.
    pub models: Vec<(String, String)>,
    /// The tests of the rule set that ran (none: a run of before this was kept), and, when it
    /// ran together with others, the names of all of them: only runs of the same ones compare.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<String>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule of the project's own on what its elements say: the elements of a class have a
/// property, with a value when one is asked. The rules are checked as an IDS made of them
/// ([`RuleSet::own_ids`]), so they hold for every model the IDS check reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InfoRule {
    pub name: String,
    /// The IFC class its elements are of (`IfcWall`).
    pub class: String,
    /// The property set (empty: any) and the property.
    pub set: String,
    pub property: String,
    /// The value asked: empty for any, a text for that value, with `*` for a pattern.
    pub value: String,
    pub on: bool,
    /// What the value has to be ([`ValueCondition`]); `value` is what it is held to, `upto` the
    /// upper bound of a range.
    pub condition: ValueCondition,
    pub upto: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What an own rule asks of its property's value. The rules are written as an IDS, so each is
/// one of the restrictions an IDS has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ValueCondition {
    /// The value typed, or any value when nothing is typed (`*` in it for a pattern).
    #[default]
    Is,
    /// Present, whatever its value.
    Exists,
    /// One of a few values, apart by `|` or `;`.
    OneOf,
    /// Has the text in it.
    Contains,
    /// Begins with the text.
    StartsWith,
    /// A number at least, at most, or between two (both included).
    AtLeast,
    AtMost,
    Between,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl ValueCondition {
    pub const ALL: [ValueCondition; 8] = [ValueCondition::Exists, ValueCondition::Is, ValueCondition::OneOf, ValueCondition::Contains, ValueCondition::StartsWith, ValueCondition::AtLeast, ValueCondition::AtMost, ValueCondition::Between];
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for InfoRule {
    fn default() -> Self {
        InfoRule { name: String::new(), class: "IfcWall".into(), set: String::new(), property: String::new(), value: String::new(), on: true, condition: ValueCondition::Is, upto: String::new() }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the checks of rooms, doors, escape routes and fire separations ask. The values are those
/// the Dutch building regulations ask of a dwelling or a building of most uses; a project sets
/// its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomRules {
    pub on: bool,
    /// The least free height of a room (metres).
    pub room_height: f32,
    /// The least free width and height of a door (metres).
    pub door_width: f32,
    pub door_height: f32,
    /// The longest walk from a point of a room to a way out of its storey: a door to outside or
    /// a stair (metres).
    pub escape_distance: f32,
    /// The highest threshold of a door (metres), the steepest ramp (the run for a rise of one)
    /// and the circle a wheelchair turns in, that each room has to hold (metres).
    pub threshold: f32,
    pub ramp_run: f32,
    pub turning_circle: f32,
    /// (Each of these: 0 for not asked.)
    /// The circle that fits at each side of a door, to open it from a wheelchair (metres; 0: not
    /// asked), and the most floor rooms may have together through doors that do not hold back
    /// fire (square metres; 0: not asked).
    pub door_space: f32,
    pub compartment_area: f32,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for RoomRules {
    fn default() -> Self {
        RoomRules { on: false, room_height: 2.6, door_width: 0.85, door_height: 2.3, escape_distance: 30.0, threshold: 0.02, ramp_run: 12.0, turning_circle: 1.5, door_space: 1.5, compartment_area: 1000.0 }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// Which elements a clash test takes: those of the models, layers and classes named. An empty
/// list takes all; a name matches when the model's, layer's or class's name holds it, in any
/// case, and `*` at an end stands for anything (`IfcWall*`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Selector {
    pub models: Vec<String>,
    pub layers: Vec<String>,
    pub classes: Vec<String>,
    /// Elements whose name fits one of these (`*exit*`): a sign has no class of its own.
    pub names: Vec<String>,
    /// The name of an earlier test of the rule set: the side takes only the elements that
    /// test found clashing (either side of its clashes), whatever else it says. A test that
    /// comes after the one it names, or a name that is none, takes nothing.
    pub found_by: String,
    /// For a test of the moment, not kept in a file: only these elements, and all but these
    /// (both sorted, so a large class is looked through fast).
    #[serde(skip)]
    pub only: Vec<u64>,
    #[serde(skip)]
    pub except: Vec<u64>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// How much a clash of a test weighs, to sort out what comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    #[default]
    Moderate,
    Low,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule of a view: the elements it takes (what they are, and a property with a value when
/// `property` is set, `*` at an end for anything), hidden or shown in a colour (none: their own)
/// and as see-through as `transparency` says (per cent).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewRule {
    pub take: Selector,
    pub property: String,
    pub value: String,
    pub hide: bool,
    pub colour: Option<[u8; 3]>,
    pub transparency: u8,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a view does with the elements none of its rules takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Others {
    /// Shown as they are.
    #[default]
    AsTheyAre,
    /// Grey and see-through, for the context.
    SeeThrough,
    Hidden,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A class of a classification: its code, its name, the colour it is shown in, and the rules
/// that put elements in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassDef {
    pub code: String,
    pub name: String,
    pub colour: Option<[u8; 3]>,
    pub rules: Vec<ClassRule>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl ClassDef {
    /// The class as its elements say it: its code and its name.
    pub fn label(&self) -> String {
        match (self.code.trim(), self.name.trim()) {
            ("", name) => name.to_string(),
            (code, "") => code.to_string(),
            (code, name) => format!("{code} {name}"),
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule that puts elements in a class: those `take` takes (their IFC class, model or layer)
/// whose conditions all hold.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassRule {
    pub take: Selector,
    pub conditions: Vec<Condition>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A condition of a classification rule: property `property` of the element (a key as the
/// Colours tab lists them: model, layer, class, type or a property of the element) fits `value`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Condition {
    pub property: String,
    pub value: String,
}
}

pub mod inform {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::Takeoff;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use openaec_ui::Language;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the panel keeps of it.
#[derive(Debug, Default)]
pub struct State {
    /// The properties to choose from (the first: none), for the model with this id.
    pub keys: Vec<Key>,
    pub keys_for: Option<(u64, Language)>,
    /// The property coloured by, its values, and the colour of each element.
    pub colour_by: String,
    pub legend: Vec<LegendRow>,
    pub painted: Arc<HashMap<u64, [u8; 3]>>,
    /// Those colours are those of an issue's viewpoint: what it does not name looks as it does.
    pub of_viewpoint: bool,
    pub set_name: String,
    /// The takeoff being set up.
    pub draft: Takeoff,
    /// The amount the bars beside its settings are of.
    pub bars_of: crate::app::kinds::validator::rules::Amount,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl State {
    /// The properties to choose from are worked out again (a classification came or went).
    pub fn forget_keys(&mut self) {
        self.keys_for = None;
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    ColourBy(Key),
    /// The elements of a value of the legend: selected.
    LegendPick(usize),
    /// A value of the legend kept as a set.
    LegendSet(usize),
    SetName(String),
    /// The selection kept as a set under the name typed.
    SaveSet,
    /// A set: selected (0), shown alone (1) or hidden (2).
    ApplySet(usize, u8),
    RemoveSet(usize),
    TakeoffName(String),
    TakeoffSide(Side),
    TakeoffFilter(Key),
    TakeoffValue(String),
    TakeoffGroup(usize, Key),
    /// The property whose values become columns, and what is summed under them.
    TakeoffAcross(Key),
    TakeoffShows(crate::app::kinds::validator::rules::Amount),
    /// The amount the bars of the takeoff are of.
    TakeoffBars(crate::app::kinds::validator::rules::Amount),
    MakeTakeoff,
    KeepTakeoff,
    RunTakeoff(usize),
    RemoveTakeoff(usize),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A property to colour, filter or group by, as a list to choose from shows it; the empty key
/// is none.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub key: String,
    pub label: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A value of the property coloured by: its colour and its elements.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendRow {
    pub value: String,
    pub color: [u8; 3],
    pub ids: Vec<u64>,
}
}

pub mod rule_views {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::inform::Key;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::Others;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::RuleView;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the Colours tab keeps of its views.
#[derive(Debug, Default)]
pub struct State {
    /// The view being edited, and which of the rule set it is (none: a new one).
    pub draft: Option<RuleView>,
    pub editing: Option<usize>,
    /// The view shown now: which of the rule set (none while a draft or a remote's view shows),
    /// the view, the model its elements were sorted for, and per element the rule that takes it.
    pub shown: Option<usize>,
    pub view: Option<RuleView>,
    pub taken_for: Option<u64>,
    pub taken: Arc<HashMap<u64, usize>>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl State {
    /// The elements are sorted again by the rules of the view shown, the next time it is drawn
    /// (a property its rules read changed).
    pub fn forget_taken(&mut self) {
        self.taken_for = None;
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    /// A view of the rule set shown, or none.
    Show(Option<usize>),
    /// A view of the rule set to edit, or a new one (`None`).
    Edit(Option<usize>),
    Name(String),
    Others(Pick<Others>),
    RuleSide(usize, Side),
    RuleFilter(usize, Key),
    RuleValue(usize, String),
    RuleHide(usize, Pick<bool>),
    RuleColour(usize, Pick<Option<[u8; 3]>>),
    RuleTransparency(usize, Pick<u8>),
    AddRule,
    RemoveRule(usize),
    /// The view edited kept in the rule set (in its place, or as a new one).
    Keep,
    /// Editing stopped without keeping.
    Cancel,
    Remove(usize),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A value in a list to choose from, with what the list shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick<T> {
    pub value: T,
    pub label: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl<T> Pick<T> {
    pub fn new(value: T, label: String) -> Self {
        Pick { value, label }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl<T> std::fmt::Display for Pick<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}
}

pub mod classify {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::inform::Key;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rule_views::Pick;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::Severity;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::path::PathBuf;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::{Arc, Mutex};

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the tab keeps.
#[derive(Debug, Default)]
pub struct State {
    pub picked: usize,
    pub open: Option<usize>,
    /// Counts every change of the classifications, so the elements are sorted again.
    pub generation: u64,
    /// The elements sorted per classification: for which model, change and rule set.
    pub sorted: Mutex<HashMap<String, (u64, u64, usize, Sorted)>>,
    /// The classes the lists of clashes and findings are held to, as codes (`2*`); empty: all.
    pub filter: String,
    /// The elements of those classes, for which model, change, rule set and filter.
    pub filtered: Mutex<Option<((u64, u64, usize, String), Arc<std::collections::HashSet<u64>>)>>,
    /// The classifications and class pairs of a project that was opened, until they are put in
    /// the rule set in use.
    pub pending: Option<Adopting>,
}

/// What a project that was opened brings of the rule set: put in the rule set in use by name.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Default)]
pub struct Adopting {
    pub classifications: Vec<crate::app::kinds::validator::rules::Classification>,
    pub matrix: Vec<crate::app::kinds::validator::rules::ClassPair>,
    pub selection_sets: Vec<crate::app::kinds::validator::rules::SelectionSet>,
    pub takeoffs: Vec<crate::app::kinds::validator::rules::Takeoff>,
    pub views: Vec<crate::app::kinds::validator::rules::RuleView>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    /// Which classification of the rule set the tab shows.
    Pick(usize),
    New,
    /// The NL-SfB start added.
    Example,
    Remove,
    Name(String),
    /// A class opened to edit, or none.
    Open(Option<usize>),
    AddClass,
    RemoveClass(usize),
    /// A class a place up (-1) or down (1): the first class that takes an element wins.
    MoveClass(usize, i32),
    /// Whether every class that takes an element counts.
    All(bool),
    /// The classes the lists of clashes and findings are held to.
    Filter(String),
    Code(usize, String),
    ClassName(usize, String),
    Colour(usize, Pick<Option<[u8; 3]>>),
    AddRule(usize),
    RemoveRule(usize, usize),
    RuleSide(usize, usize, Side),
    AddCondition(usize, usize),
    RemoveCondition(usize, usize, usize),
    ConditionKey(usize, usize, usize, Key),
    ConditionValue(usize, usize, usize, String),
    /// The elements of a class selected (none: those no class takes).
    Select(Option<usize>),
    /// The model coloured by the classification, in its classes' colours.
    ColourBy,
    Import,
    Imported(Option<PathBuf>),
    Export,
    Exported(Option<PathBuf>),
    /// A pair of the matrix of classes added for the classification shown, or one of the
    /// rule set's pairs changed.
    AddPair,
    RemovePair(usize),
    PairA(usize, String),
    PairB(usize, String),
    PairTolerance(usize, Pick<u32>),
    PairSeverity(usize, Pick<Severity>),
    PairAccept(usize, bool),
    PairOn(usize, bool),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// Per element, the classes that took it and the rule of each that did, in the order of the
/// classes: one, unless the classification lets every class count.
pub type Sorted = Arc<HashMap<u64, Vec<(usize, usize)>>>;
}

pub mod cloud {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::deviation::Summary;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the panel keeps of it.
#[derive(Debug)]
pub struct State {
    /// The tolerance as typed (millimetres).
    pub tolerance: String,
    pub summary: Option<Summary>,
    pub running: bool,
    pub run: u64,
    /// The clouds' own colours, to give back: the open model's place, its layer, its colours.
    pub own: Vec<(usize, usize, Option<Vec<[u8; 4]>>)>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for State {
    fn default() -> Self {
        State { tolerance: "20".into(), summary: None, running: false, run: 0, own: Vec::new() }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    Tolerance(String),
    Compare,
    /// Moves the scan onto the model, then compares.
    Align,
    /// The colours of the points per layer of the scene, and the summary.
    Done(u64, Arc<Vec<(usize, Vec<[u8; 4]>)>>, Summary),
    Off,
    Pick(usize),
    Issues,
}
}

pub mod bcf_api {

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A server and the project on it.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Server {
    /// Its address, up to and without `/bcf`.
    pub base: String,
    pub token: String,
    /// The project's identifier on the server, and its name there.
    pub project: String,
    pub project_name: String,
    /// The version of the interface the server speaks (`3.0` or `2.1`); found at the first call.
    pub version: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Server {
    pub fn ready(&self) -> bool {
        !self.base.trim().is_empty() && !self.project.trim().is_empty()
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}/bcf/{}/{path}", self.base.trim().trim_end_matches('/'), if self.version.is_empty() { "3.0" } else { &self.version })
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What each issue said at the last time, on the server and here (see [`stamp`]): a server sets
/// its own dates, so what changed is told by what differs from then, not by whose clock is later.
pub type Seen = std::collections::HashMap<String, (String, String)>;
}

pub mod bsdd {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A property of a class: its property set, its name as IFC writes it, and what it is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub set: String,
    pub code: String,
    pub name: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A class of the dictionary: its code as IFC writes it (`IfcWall`), and what it is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub code: String,
    pub name: String,
}
}

pub mod share {

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a sync did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Synced {
    /// Issues taken over from the folder (new or newer there) and written to it.
    pub pulled: usize,
    pub pushed: usize,
    /// Issues removed here because another removed them.
    pub removed: usize,
    /// Decisions on clashes taken over and written.
    pub decisions_pulled: usize,
    pub decisions_pushed: usize,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Synced {
    pub fn nothing(&self) -> bool {
        *self == Synced::default()
    }
}
}

pub mod deviation {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use glam::Vec3;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the comparison of a cloud with a model gave.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub points: usize,
    /// Within the tolerance; further than it but near a surface; with no surface within reach.
    pub within: usize,
    pub off: usize,
    pub far: usize,
    /// Of the points near a surface: the mean distance and the largest (metres).
    pub mean: f32,
    pub worst: f32,
    /// How many points lie in each fifth of the tolerance, up to twice the tolerance, and beyond.
    pub histogram: [usize; 11],
    pub hot_spots: Vec<HotSpot>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A place where many points lie further from the model than allowed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotSpot {
    /// The middle of its points.
    pub at: Vec3,
    pub points: usize,
    /// The furthest of them (metres).
    pub worst: f32,
}
}

pub mod state {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::clash::Kind;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::Selector;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use bim_validator_core::ValidationReport;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use glam::Vec3;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::path::PathBuf;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A tab of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// The Collaborator's, as the work packages are.
    Issues,
    /// The Validator opens on them.
    #[default]
    Checks,
    Clashes,
    /// Two versions of a model side by side: what was added, removed and changed.
    Compare,
    /// The model coloured by a property, and the sets of elements kept.
    Colours,
    /// Takeoffs of the elements' information and quantities.
    Takeoff,
    Packages,
    /// The project's classifications by rules.
    Classes,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a click on a finding in a list does in the 3D view: one of four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnClick {
    /// It is selected, the view stays where it is.
    Nothing,
    /// The camera closes on it, with room around it for what stands beside it.
    Zoom,
    /// It shows alone, the rest of the model hidden.
    Isolate,
    /// A section box around it with that room, the camera on the box.
    #[default]
    Box,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl OnClick {
    pub const ALL: [OnClick; 4] = [OnClick::Nothing, OnClick::Zoom, OnClick::Isolate, OnClick::Box];
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a run of the clash tests keeps for the next one: the elements as solids while the model
/// is the same, and what each test found, also for the model as it is after a change. The Validator knows what is in it; it is shared with the
/// thread the tests run on.
pub type KeptRun = Arc<std::sync::Mutex<Option<Arc<dyn std::any::Any + Send + Sync>>>>;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// How the list of issues is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IssueOrder {
    #[default]
    AsKept,
    Title,
    Status,
    Priority,
    Assigned,
    Due,
    /// The last changed first.
    Changed,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl IssueOrder {
    pub const ALL: [IssueOrder; 7] = [IssueOrder::AsKept, IssueOrder::Title, IssueOrder::Status, IssueOrder::Priority, IssueOrder::Assigned, IssueOrder::Due, IssueOrder::Changed];

    pub fn key(self) -> &'static str {
        match self {
            IssueOrder::AsKept => "none",
            IssueOrder::Title => "title",
            IssueOrder::Status => "status",
            IssueOrder::Priority => "priority",
            IssueOrder::Assigned => "assigned_to",
            IssueOrder::Due => "due_date",
            IssueOrder::Changed => "changed",
        }
    }

    pub fn parse(s: &str) -> Option<IssueOrder> {
        IssueOrder::ALL.into_iter().find(|o| o.key() == s.trim())
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the issues of the list are put together by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IssueGrouping {
    #[default]
    Off,
    Status,
    Priority,
    Kind,
    Assigned,
    Label,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl IssueGrouping {
    pub const ALL: [IssueGrouping; 6] = [IssueGrouping::Off, IssueGrouping::Status, IssueGrouping::Priority, IssueGrouping::Kind, IssueGrouping::Assigned, IssueGrouping::Label];

    pub fn key(self) -> &'static str {
        match self {
            IssueGrouping::Off => "none",
            IssueGrouping::Status => "status",
            IssueGrouping::Priority => "priority",
            IssueGrouping::Kind => "type",
            IssueGrouping::Assigned => "assigned_to",
            IssueGrouping::Label => "label",
        }
    }

    pub fn parse(s: &str) -> Option<IssueGrouping> {
        IssueGrouping::ALL.into_iter().find(|g| g.key() == s.trim())
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What an issue made of failed checks holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IssuesPer {
    /// A failed rule of a model, with every element that fails it.
    #[default]
    Rule,
    /// One element that fails a rule.
    Finding,
    /// A failed rule on one storey, with the elements of that storey.
    RuleStorey,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl IssuesPer {
    pub const ALL: [IssuesPer; 3] = [IssuesPer::Rule, IssuesPer::Finding, IssuesPer::RuleStorey];

    pub fn key(self) -> &'static str {
        match self {
            IssuesPer::Rule => "rule",
            IssuesPer::Finding => "finding",
            IssuesPer::RuleStorey => "rule-storey",
        }
    }

    pub fn parse(s: &str) -> Option<IssuesPer> {
        IssuesPer::ALL.into_iter().find(|p| p.key() == s.trim())
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a check of one model gave.
#[derive(Debug, Clone)]
pub struct Checked {
    /// The model's place among the open models, and its file name.
    pub model: usize,
    pub name: String,
    pub report: Result<Arc<ValidationReport>, String>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A clash as the list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ClashRow {
    /// Who it is for, and what was said of it: kept with the decision from run to run, and
    /// taken over by the issue made of it.
    pub assigned: String,
    pub note: String,
    pub rule: String,
    pub a: u64,
    pub b: u64,
    pub a_name: String,
    pub b_name: String,
    pub kind: Kind,
    pub at: [f32; 3],
    /// How far they cross or are apart (metres).
    pub distance: f32,
    /// For a clearance clash, where the two are nearest: the point on the first, then on the second.
    pub nearest: Option<[[f32; 3]; 2]>,
    pub decision: Decision,
    /// The group it is in (see [`group_clashes`]): the rows of a group follow each other.
    pub group: usize,
    /// The two are one element twice: of one class, in one place, of one size.
    pub copy: bool,
    /// Its two elements by the keys they keep between versions (see [`App::collab_take_clashes`]).
    pub key: String,
    /// The run before did not have it.
    pub fresh: bool,
    /// How far it goes.
    pub reach: Reach,
    /// How much it weighs, as its test says.
    pub severity: crate::app::kinds::validator::rules::Severity,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// How the clashes of a test are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Grouping {
    /// Each clash on its own.
    Off,
    /// By the element they share: a duct through ten beams is one group.
    #[default]
    Element,
    /// By where they are: the clashes within a few metres of each other.
    Place,
    /// By the value of a property of the first element (a discipline, a system, a phase): the
    /// clashes of a test with the same value are one group.
    Property,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A way to group in a list to choose from.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupChoice(pub Grouping, pub String);

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl std::fmt::Display for GroupChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A side of a clash test in a list to choose from: what it is called and what it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub label: String,
    pub selector: Selector,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl std::fmt::Display for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What changed between two versions of a model, element by element (by GlobalId).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comparison {
    pub old: String,
    pub new: String,
    /// In the new version only: its element and name.
    pub added: Vec<(u64, String)>,
    /// In the old version only.
    pub removed: Vec<(u64, String)>,
    /// In both, otherwise: the new version's element, its name and what changed.
    pub changed: Vec<(u64, String, String)>,
    /// How many elements with a GlobalId each version has.
    pub counts: (usize, usize),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a person decided on a clash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Decision {
    /// Not looked at yet.
    #[default]
    Open,
    /// Accepted: it may stay as it is.
    Accepted,
    /// Rejected: it has to be solved (an issue made of it is rejected too).
    Rejected,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Decision {
    pub fn key(self) -> &'static str {
        match self {
            Decision::Open => "open",
            Decision::Accepted => "accepted",
            Decision::Rejected => "rejected",
        }
    }

    pub fn parse(s: &str) -> Option<Decision> {
        match s.trim().to_ascii_lowercase().as_str() {
            "open" | "undefined" => Some(Decision::Open),
            "accepted" | "accept" | "akkoord" => Some(Decision::Accepted),
            "rejected" | "reject" | "afgewezen" => Some(Decision::Rejected),
            _ => None,
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// How far a hard clash goes: the one only scrapes the other, goes partly into it, or goes
/// right through it (a pipe through a wall). The worst sorts first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Reach {
    /// Elements too near (a clearance test): nothing crosses.
    #[default]
    Near,
    Graze,
    Partly,
    Through,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Reach {
    pub fn key(self) -> &'static str {
        match self {
            Reach::Near => "clearance",
            Reach::Graze => "graze",
            Reach::Partly => "partly",
            Reach::Through => "through",
        }
    }

    /// How far a clash of this kind goes: `depth` is how far the elements cross, the boxes are
    /// those of the two elements (min, max).
    pub fn of(kind: Kind, depth: f32, a: (Vec3, Vec3), b: (Vec3, Vec3)) -> Reach {
        match kind {
            Kind::Near | Kind::Above | Kind::Blocked => Reach::Near,
            Kind::Hidden | Kind::Unframed | Kind::Measured(_) | Kind::Counted(_) => Reach::Partly,
            Kind::Inside => Reach::Through,
            Kind::Crossing => {
                let size = |x: (Vec3, Vec3)| x.1 - x.0;
                let (small, large) = if size(a).length_squared() <= size(b).length_squared() { (a, b) } else { (b, a) };
                // the thinnest side of the smaller one: a clash less deep than a little of it scrapes
                let thin = size(small).min_element().max(0.001);
                if depth < 0.01 || depth < 0.15 * thin {
                    return Reach::Graze;
                }
                // through: along some axis the smaller one sticks out of the larger on both sides
                let through = (0..3).any(|k| small.0[k] < large.0[k] - 0.005 && small.1[k] > large.1[k] + 0.005);
                if through { Reach::Through } else { Reach::Partly }
            }
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub fn user_file() -> Option<PathBuf> {
    Some(crate::ui::host_io::settings_dir()?.join("collaborator-user.txt"))
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// Where the Validator keeps who you are: beside the preferences.
/// Where the Validator keeps the folder the project is shared through.
pub fn share_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("collaborator-share.txt"))
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// Where the Validator keeps the house its reports are in the style of.
pub fn house_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("collaborator-house.json"))
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// Where the Validator keeps the BCF server of the project.
pub fn server_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("collaborator-server.json"))
}
}

pub mod view {

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule set in the list to choose from.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice(pub usize, pub String);

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A status or a priority in a list to choose from: as BCF names it, and as the interface says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Label(pub &'static str, pub String);

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl std::fmt::Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
}

pub mod packages {
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::inform::Key;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::work_packages::InputStatus;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::work_packages::Member;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::work_packages::Stage;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::{BTreeMap, HashSet};

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Default)]
pub struct Panel {
    pub active: Option<usize>,
    pub name: String,
    pub label: String,
    pub reference: String,
    pub subject: String,
    pub indexed: Option<u64>,
    pub items: BTreeMap<u64, Item>,
    pub resolved: BTreeMap<Member, u64>,
    pub candidates: Vec<u64>,
    pub page: usize,
    pub hidden: HashSet<u64>,
    /// The group of the package open lies over the 3D view.
    pub group_shown: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub struct Item {
    pub key: Member,
    pub name: String,
    pub steel: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Action {
    Name(String),
    Create,
    Open(usize),
    Steel(bool),
    Page(usize),
    AddSelection,
    RemoveSelection,
    Preview(u64),
    Confirm(u64),
    ShowMembers,
    Label(String),
    Reference(String),
    AddInput,
    InputStatus(usize, InputStatus),
    Subject(String),
    Link(usize),
    Agree(usize, bool),
    Status(Stage),
    Supersede,
    Replace,
    ClearSwap,
    /// The group: what it takes, by which property and value; the steel of the models.
    GroupSide(Side),
    GroupKey(Key),
    GroupValue(String),
    GroupSteel,
    /// Over the view, or off again.
    GroupShow,
    /// Its elements into the package.
    GroupAdd,
    /// Kept as a view of the rule set.
    GroupKeep,
    /// The package's elements by type, with how many and their quantities, for buying them.
    Quantities,
}
}

pub mod reports {

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a report takes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The checks, the clashes and the issues.
    All,
    /// The issues alone.
    Issues,
}
}

pub mod clash {

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// How two elements clash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Their surfaces cross.
    Crossing,
    /// The first lies inside the second, or the second inside the first.
    Inside,
    /// They are nearer than the clearance.
    Near,
    /// The second stands in the line of sight to the first (a sight-line test).
    Hidden,
    /// The opening `a` lacks steel around it (a frame test): which sides, as the bits of
    /// [`frame`], is in the clash's distance.
    Unframed,
    /// The first lies above the second within the distance asked (an above test): its distance
    /// is the gap.
    Above,
    /// An element outside the bounds of a measure test: the element is both `a` and `b`, and
    /// the distance is the value measured (m³, m² or m).
    Measured(crate::app::kinds::validator::rules::Measure),
    /// An element (a room) that holds too few or too many (a must-rule): it is both `a` and
    /// `b`, and the distance is the count or sum it holds.
    Counted(crate::app::kinds::validator::rules::Measure),
    /// The second stands in the space to work at the first (a test for room): how far from it is
    /// the distance.
    Blocked,
}
}
