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
