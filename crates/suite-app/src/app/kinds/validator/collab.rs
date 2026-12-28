use crate::app::kinds::validator::state::Tab;
use crate::app::kinds::validator::state::Checked;
use crate::app::kinds::validator::state::ClashRow;
use crate::app::kinds::validator::state::Grouping;
use crate::app::kinds::validator::events::ReportJob;
use crate::app::kinds::validator::events::Exchange;
use crate::app::kinds::validator::events::Overview;
use crate::app::kinds::validator::events::ShotBack;
use crate::app::kinds::validator::state::GroupChoice;
use crate::app::kinds::validator::state::Side;
use crate::app::kinds::validator::view::Choice;
use crate::app::kinds::validator::state::Comparison;
use crate::app::kinds::validator::view::Label;
use crate::app::kinds::validator::state::user_file;
use crate::app::kinds::validator::state::share_file;
use crate::app::kinds::validator::state::house_file;
use crate::app::kinds::validator::state::server_file;
use crate::app::kinds::validator::layout::{layout_file, Layout};
use crate::app::kinds::validator::rules::RuleSet;
use bim_bcf::issues::Issues;
use openaec_ui::design::widgets::Tone;
use openaec_ui::Language;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// What a clash test said of itself beside its clashes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClashTold {
    /// Pairs it crossed that an earlier test had found: they stay with that one.
    pub elsewhere: usize,
    /// It looked at everything: it was not cut short by the most clashes a run keeps.
    pub whole: bool,
}

/// What a clash run was asked: with other answers now, what is shown is of the time before.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClashAsked {
    pub tests: Vec<crate::app::kinds::validator::rules::ClashRule>,
    pub pairs: Vec<crate::app::kinds::validator::rules::ClassPair>,
    pub models: Vec<PathBuf>,
}

/// The rule sets and what was ticked, as they were when the advanced clash settings opened.
#[derive(Debug, Clone, Default)]
pub struct ClashBefore {
    pub rule_sets: Vec<RuleSet>,
    pub rule_set: usize,
    pub check_sets: (Vec<usize>, bool),
    pub clash_sets: (Vec<usize>, bool),
}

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
    /// The comment being typed, and the clash or the group it is on.
    pub clash_comment: Option<(crate::app::kinds::validator::state::ClashPart, String)>,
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
    /// Whether that folder keeps a summary of each day, the last one (its day and its text), and
    /// whether that is folded open; as they were at the last sync or run.
    pub daily: bool,
    pub daily_last: Option<(String, String)>,
    pub daily_open: bool,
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
    /// The part shown in the right pane beside the one in the panel, how high it was dragged, and
    /// whether that pane is there to show it (the window says so).
    pub beside: Option<Tab>,
    pub beside_height: Option<f32>,
    pub beside_seen: bool,
    /// The part shown in a pane under the 3D view, how high it was dragged, and whether that pane
    /// is there to show it (the window says so).
    pub below: Option<Tab>,
    pub below_height: Option<f32>,
    pub below_seen: bool,
    /// The layout as it was last kept, and the file it is kept in.
    pub layout_kept: Layout,
    pub layout_path: Option<PathBuf>,
    /// The part in a window of its own, and where that window is (left, top, width, height).
    pub apart: Option<Tab>,
    pub apart_at: Option<[f32; 4]>,
    /// Whether the app can open such a window, and where its main window is (the shell says so).
    pub windows: bool,
    pub window: [f32; 4],
    /// The layouts kept under a name, and the name being typed for the one there is now.
    pub layouts: Vec<crate::app::kinds::validator::layout::Named>,
    pub layout_name: Option<String>,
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

impl Default for State {
    fn default() -> Self {
        // who you are, as you set it, else the name you log in with
        let kept = user_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let author = kept.unwrap_or_else(|| std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into()));
        let mut state = State {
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
            clash_comment: None,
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
            daily: false,
            daily_last: None,
            daily_open: false,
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
            beside: None,
            beside_height: None,
            beside_seen: false,
            below: None,
            below_height: None,
            below_seen: false,
            layout_kept: Default::default(),
            layout_path: layout_file(),
            apart: None,
            apart_at: None,
            windows: false,
            window: [0.0, 0.0, 1280.0, 800.0],
            layouts: Vec::new(),
            layout_name: None,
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
        };
        if let Some(path) = &state.layout_path {
            let kept = Layout::load(path);
            state.lay_out(kept);
            state.read_layouts();
        }
        state
    }
}
