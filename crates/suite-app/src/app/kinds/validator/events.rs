use crate::app::kinds::validator::state::{Checked, ClashRow, Decision, GroupChoice, Tab};
use crate::app::kinds::validator::state::Side;
use crate::app::kinds::validator::view::Choice;
use crate::app::kinds::validator::rules::ClashKind;
use crate::section::SectionPlane;
use crate::selection::Pickable;
use bim_bcf::issues::Issues;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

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
    /// A comment on a clash or a group being typed, and it posted.
    ClashComment(crate::app::kinds::validator::state::ClashPart, String),
    AddClashComment(crate::app::kinds::validator::state::ClashPart),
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
    /// Whether the shared folder keeps a summary of each day, and whether the last one is read
    /// here.
    Daily(bool),
    DailyOpen(bool),
    /// The last summary as text on the clipboard, or as a new mail in the person's own program.
    DailyCopy,
    DailyMail,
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
    /// A part of the panel shown in the right pane, beside the one in the panel; or none.
    Beside(Option<crate::app::kinds::validator::state::Tab>),
    /// How high that part is; none: as it is at first.
    BesideHeight(Option<f32>),
    /// A part of the panel shown in a pane under the 3D view; or none.
    Below(Option<crate::app::kinds::validator::state::Tab>),
    /// How high that pane is; none: as it is at first.
    BelowHeight(Option<f32>),
    /// An edge that was dragged is let go: the layout is kept as it is now.
    LayoutKept,
    /// The panel laid out as at first: nothing beside it or under the 3D view, no height dragged.
    LayoutReset,
    /// A part of the panel in a window of its own, for a second screen; or none.
    Apart(Option<crate::app::kinds::validator::state::Tab>),
    /// A part shown in the panel, beside it, under the 3D view or in its own window, and no
    /// longer elsewhere.
    PartTo(crate::app::kinds::validator::state::Tab, crate::app::kinds::validator::layout::Place),
    /// A part dragged by its head out of where it shows, let go at a point of that window.
    PartDropped(crate::app::kinds::validator::layout::Place, crate::app::kinds::validator::state::Tab, [f32; 2]),
    /// The name to keep the layout under, as typed; none: not asked for.
    LayoutTyped(Option<String>),
    LayoutSave,
    /// The layout with this name laid out, or no longer kept.
    LayoutPick(String),
    LayoutDelete(String),
    /// The width of the picked column, as typed.
    MatrixColumnWidth(String),
    MatrixAmount(String),
    /// The most clashes a run keeps, as typed.
    ClashLimit(String),
    MatrixBetween(bool),
    Cancel,
    Dismiss,
}

/// A file a dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum File {
    Bcf,
    Ids,
    Rules,
}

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

/// The view as it was before the pictures of issues made of clashes were taken.
#[derive(Debug, Clone)]
pub struct ShotBack {
    pub camera: crate::viewport::camera::Camera,
    pub selection: Vec<Pickable>,
    pub section: Option<crate::section::SectionBox>,
    pub section_on: bool,
}
