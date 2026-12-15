use super::*;

pub(super) fn go(event: Event) -> Message {
    Message::Collab(event)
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

/// The name most of `names` are (the first of those most named); empty without names.
pub(super) fn most<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut count: Vec<(&str, usize)> = Vec::new();
    for name in names.filter(|n| !n.is_empty()) {
        match count.iter_mut().find(|(n, _)| *n == name) {
            Some(c) => c.1 += 1,
            None => count.push((name, 1)),
        }
    }
    count.iter().rev().max_by_key(|(_, c)| *c).map(|(n, _)| n.to_string()).unwrap_or_default()
}

/// A file a dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum File {
    Bcf,
    Ids,
    Rules,
}

/// A report to save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Html,
    Csv,
    Json,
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
    pub(crate) fn destination(self) -> (&'static str, &'static str) {
        match self {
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

/// The view as it was before the pictures of issues made of clashes were taken.
#[derive(Debug, Clone)]
pub(super) struct ShotBack {
    pub(super) camera: crate::viewport::camera::Camera,
    pub(super) selection: Vec<Pickable>,
    pub(super) section: Option<crate::section::SectionBox>,
    pub(super) section_on: bool,
}

/// A picture a report takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shot {
    /// The view as it is, for the cover.
    Cover,
    /// A group of clashes, shown.
    Group(usize),
    /// An issue without a picture of its own, from its viewpoint.
    Issue(usize),
}

/// A PDF report being made: the pictures still to take and those taken, and the view as it
/// was, to come back to.
pub struct ReportJob {
    pub(super) path: PathBuf,
    pub(super) scope: crate::app::reports::Scope,
    pub(super) section: Option<crate::section::SectionBox>,
    pub(super) section_on: bool,
    pub(super) todo: Vec<Shot>,
    pub(super) pictures: HashMap<usize, crate::export::report::Jpeg>,
    pub(super) issue_pictures: HashMap<usize, crate::export::report::Jpeg>,
    pub(super) cover: Option<crate::export::report::Jpeg>,
    pub(super) camera: crate::viewport::camera::Camera,
    pub(super) selection: Vec<Pickable>,
    pub(super) hidden: Arc<crate::units::UnitKeySet>,
    pub(super) plane: Option<SectionPlane>,
    pub(super) measured: Vec<crate::measure::Measurement>,
    pub(super) open_group: Option<usize>,
    pub(super) clash: Option<usize>,
    pub(super) started: Instant,
}

#[derive(Debug, Clone)]
pub enum Event {
    Package(packages::Action),
    Tab(Tab),
    Open(File),
    Opened(File, Option<PathBuf>),
    SaveIssues,
    SaveIssuesTo(Option<PathBuf>),
    SaveRules,
    SaveRulesTo(Option<PathBuf>),
    Topic(Option<String>),
    Viewpoint(String, usize),
    NewIssue,
    Shot(Arc<iced::window::Screenshot>),
    /// The picture of the clashes of an issue made of them.
    ClashShot(Arc<iced::window::Screenshot>),
    /// The window as it shows the clash of this key, for its tile in the list.
    ClashTile(String, Arc<iced::window::Screenshot>),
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
    /// To the clash before (−1) or after (1) the one picked.
    Step(i32),
    Search(String),
    ShowClosed(bool),
    OnlyFailed(bool),
    FindingClass(usize),
    RemoveTopic,
    /// Take away the dimensions and remarks of the viewpoint shown.
    ClearMarkup,
    RuleSet(usize),
    ModelChecks(bool),
    Ils(bool),
    /// The checks of rooms, doors, escape routes and fire separations.
    Rooms(bool),
    /// One of their amounts as typed: room height, door width, door height, escape distance.
    RoomAmount(usize, String),
    RemoveIds(usize),
    Check,
    ShowCheckSettings(bool),
    Checked(u64, Vec<Checked>),
    Spec(Option<(usize, usize)>),
    Finding(usize, u32),
    FindingGroup(Option<(Option<String>, String)>),
    FindingPage(usize),
    IssuesFromChecks,
    Export(Report),
    ExportTo(Report, Option<PathBuf>),
    Optimize,
    OptimizeTo(Option<PathBuf>),
    Optimized(Result<(u64, u64, PathBuf), String>),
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
    ClashSightShare(usize, String),
    ClashKindOf(usize, ClashKind),
    ClashAmount(usize, String),
    /// The first (true) or second side of a clash test.
    ClashSide(usize, bool, Side),
    /// The selected elements against the rest of the model.
    ClashSelection,
    AddClashRule,
    RemoveClashRule(usize),
    Clash,
    Clashed(u64, Vec<ClashRow>),
    PickClash(usize),
    /// A picture of the view for the report being made.
    ReportShot(Instant, Arc<iced::window::Screenshot>),
    /// Colours, sets and takeoffs.
    Inform(crate::app::inform::Event),
    Views(crate::app::rule_views::Event),
    Classes(crate::app::classify::Event),
    /// A point cloud against the model.
    Cloud(crate::app::cloud::Event),
    IssueFromClash(usize),
    IssuesFromClashes,
    GroupBy(GroupChoice),
    ShowResolved(bool),
    /// The rule set's own rules: one more, one less, switched, a field of one typed (0 its
    /// name, 1 its class, 2 its property set, 3 its property, 4 its value).
    AddInfoRule,
    /// The properties the data dictionary has for the class of a rule: asked for, and given.
    Bsdd(usize),
    BsddGave(String, Result<Vec<crate::collab::bsdd::Property>, String>),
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
    ServerSynced(Box<Result<(Issues, crate::collab::share::Synced, crate::collab::bcf_api::Seen), String>>),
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
    /// The clash tests and the matrix shown (true) or folded away.
    ShowTests(bool),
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
    MatrixAmount(String),
    MatrixBetween(bool),
    Cancel,
    Dismiss,
}

/// Asks for a file to open (or, with `save`, where to save one) in a dialog that belongs to the
/// window, so it opens in front of it, and then the message `then` makes of the answer.
pub(in crate::app) fn ask_file(
    make: impl Fn() -> rfd::AsyncFileDialog + Send + Sync + Clone + 'static,
    save: bool,
    then: impl Fn(Option<PathBuf>) -> Message + Send + Sync + Clone + 'static,
) -> Task<Message> {
    let alone = make.clone();
    iced::window::latest()
        .then(move |id| match id {
            Some(id) => {
                let make = make.clone();
                iced::window::run(id, move |window| make().set_parent(window))
            }
            None => Task::done(alone()),
        })
        .then(move |dialog| {
            let then = then.clone();
            Task::perform(
                async move {
                    let file = if save { dialog.save_file().await } else { dialog.pick_file().await };
                    file.map(|f| f.path().to_path_buf())
                },
                then,
            )
        })
}
