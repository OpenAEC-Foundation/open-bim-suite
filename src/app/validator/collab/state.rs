use super::*;

/// A tab of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Issues,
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

/// Compares the elements of open model `old` with those of model `new` (their places among the
/// open models) by their GlobalId: their properties (but the express id, which a new export
/// numbers again) and their place and size, to a millimetre.
pub fn compare_models(model: &Model, old: u32, new: u32) -> Comparison {
    let of = |which: u32| -> HashMap<String, u64> {
        model
            .props
            .iter()
            .filter(|(id, _)| model.element_key(**id).model == which)
            .filter_map(|(&id, p)| Some((field(p, "GlobalId")?.to_string(), id)))
            .collect()
    };
    let (a, b) = (of(old), of(new));
    let props = |id: u64| -> serde_json::Map<String, serde_json::Value> {
        let mut map: serde_json::Map<String, serde_json::Value> = model.props.get(&id).and_then(|p| serde_json::from_str(p).ok()).unwrap_or_default();
        // which file an element came from is not a change of it
        ["ExpressId", "SourceModel", "Discipline", "Party"].iter().for_each(|key| { map.remove(*key); });
        map
    };
    let mut out = Comparison::default();
    out.counts = (a.len(), b.len());
    for (guid, &id) in &b {
        let Some(&before) = a.get(guid) else {
            out.added.push((id, element_name(model, id)));
            continue;
        };
        let (p, q) = (props(before), props(id));
        let mut what: Vec<String> = q.iter().filter(|(k, v)| p.get(*k) != Some(*v)).map(|(k, _)| k.clone()).chain(p.keys().filter(|k| !q.contains_key(*k)).cloned()).collect();
        what.sort();
        what.dedup();
        let moved = match (model.element_bounds(before), model.element_bounds(id)) {
            (Some(x), Some(y)) => (0..3).any(|k| (x.min[k] - y.min[k]).abs() > 0.001 || (x.max[k] - y.max[k]).abs() > 0.001),
            (x, y) => x.is_some() != y.is_some(),
        };
        if moved {
            what.insert(0, "geometry".into());
        }
        if !what.is_empty() {
            let shown: Vec<String> = what.iter().take(4).cloned().collect();
            let more = what.len().saturating_sub(4);
            out.changed.push((id, element_name(model, id), if more > 0 { format!("{} +{more}", shown.join(", ")) } else { shown.join(", ") }));
        }
    }
    out.removed = a.iter().filter(|(guid, _)| !b.contains_key(*guid)).map(|(_, &id)| (id, element_name(model, id))).collect();
    for list in [&mut out.added, &mut out.removed] {
        list.sort_by(|x, y| x.1.cmp(&y.1));
    }
    out.changed.sort_by(|x, y| x.1.cmp(&y.1));
    out
}

/// Where the Validator keeps who you are: beside the preferences.
/// Where the Validator keeps the folder the project is shared through.
pub(super) fn share_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if cfg!(test) {
        return None;
    }
    Some(crate::remote_link::settings_dir()?.join("collaborator-share.txt"))
}

/// Where the Validator keeps the house its reports are in the style of.
pub(super) fn house_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if cfg!(test) {
        return None;
    }
    Some(crate::remote_link::settings_dir()?.join("collaborator-house.json"))
}

/// Where the Validator keeps the BCF server of the project.
pub(super) fn server_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if cfg!(test) {
        return None;
    }
    Some(crate::remote_link::settings_dir()?.join("collaborator-server.json"))
}

pub(super) fn user_file() -> Option<PathBuf> {
    Some(crate::remote_link::settings_dir()?.join("collaborator-user.txt"))
}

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
            Kind::Near => Reach::Near,
            Kind::Hidden | Kind::Unframed => Reach::Partly,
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
    pub severity: crate::collab::rules::Severity,
}

/// What a group of clashes is called: the element most of them have.
pub(in crate::app) fn group_title(rows: &[&ClashRow]) -> String {
    let mut count: Vec<(&str, usize)> = Vec::new();
    for r in rows {
        for name in [r.a_name.as_str(), r.b_name.as_str()] {
            match count.iter_mut().find(|(n, _)| *n == name) {
                Some(c) => c.1 += 1,
                None => count.push((name, 1)),
            }
        }
    }
    // the first of those most named
    count.iter().rev().max_by_key(|(_, c)| *c).map(|(n, _)| n.to_string()).unwrap_or_default()
}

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
}

/// A way to group in a list to choose from.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupChoice(pub(super) Grouping, pub(super) String);

impl std::fmt::Display for GroupChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// The ways to group, in the language of the interface.
pub(super) fn groupings(l: Language) -> Vec<GroupChoice> {
    vec![
        GroupChoice(Grouping::Off, l.text("Niet groeperen", "No groups").to_string()),
        GroupChoice(Grouping::Element, l.text("Per element", "By element").to_string()),
        GroupChoice(Grouping::Place, l.text("Per plek", "By place").to_string()),
    ]
}

/// The size of the cells clashes are grouped by place in (metres).
const PLACE: f32 = 3.0;

/// Puts the clashes of each test in groups, and the rows of a group after each other: the tests
/// keep their order, and so do the groups and the clashes in a group. By element, a clash goes
/// with the one of its two elements that clashes most in its test, so one element with many
/// clashes is one group, not a chain of everything that touches; by place, with the clashes of
/// its test in the same cell of a few metres.
pub fn group_clashes(rows: &mut Vec<ClashRow>, by: Grouping) {
    let mut count: HashMap<(&str, u64), usize> = HashMap::new();
    for r in rows.iter() {
        for id in [r.a, r.b] {
            *count.entry((r.rule.as_str(), id)).or_default() += 1;
        }
    }
    let rule_order: HashMap<&str, usize> = rows.iter().enumerate().rev().map(|(k, r)| (r.rule.as_str(), k)).collect();
    let keys: Vec<(usize, [i64; 3])> = rows
        .iter()
        .enumerate()
        .map(|(k, r)| match by {
            Grouping::Off => (rule_order[r.rule.as_str()], [k as i64, 0, 0]),
            Grouping::Element => {
                let (ca, cb) = (count[&(r.rule.as_str(), r.a)], count[&(r.rule.as_str(), r.b)]);
                (rule_order[r.rule.as_str()], [if cb > ca { r.b } else { r.a } as i64, 0, 0])
            }
            Grouping::Place => (rule_order[r.rule.as_str()], r.at.map(|v| (v / PLACE).floor() as i64)),
        })
        .collect();
    // the groups in the order their first clash comes
    let mut first: HashMap<(usize, [i64; 3]), usize> = HashMap::new();
    for (k, key) in keys.iter().enumerate() {
        first.entry(*key).or_insert(k);
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&k| (keys[k].0, first[&keys[k]], k));
    let mut sorted: Vec<ClashRow> = order.iter().map(|&k| rows[k].clone()).collect();
    let mut group = 0;
    for (n, &k) in order.iter().enumerate() {
        if n > 0 && keys[k] != keys[order[n - 1]] {
            group += 1;
        }
        sorted[n].group = group;
    }
    *rows = sorted;
}

/// What a check of one model gave.
#[derive(Debug, Clone)]
pub struct Checked {
    /// The model's place among the open models, and its file name.
    pub model: usize,
    pub name: String,
    pub report: Result<Arc<ValidationReport>, String>,
}

/// A side of a clash test in a list to choose from: what it is called and what it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub(super) label: String,
    pub(in crate::app) selector: Selector,
}

impl std::fmt::Display for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}
