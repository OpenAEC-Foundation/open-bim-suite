use openaec_ui::Language;

/// What a ribbon group is known by in the settings: its first command.
pub(super) fn group_key(group: &(&'static str, Vec<RibbonPart>)) -> &'static str {
    match group.1.first() {
        Some(RibbonPart::Large(id)) => id,
        Some(RibbonPart::Smalls(ids)) => ids.first().copied().unwrap_or(""),
        None => "",
    }
}

/// Whether a group holds the changes to what is selected: it stands at the right of the ribbon,
/// folds last, and grows while something is selected.
pub(super) fn is_modify(group: &(&'static str, Vec<RibbonPart>)) -> bool {
    group.1.iter().any(|p| matches!(p, RibbonPart::Large("model.edit")))
}

/// The changes as large buttons, with the ones used least still small.
pub(super) fn large_modify((label, parts): &(&'static str, Vec<RibbonPart>)) -> (&'static str, Vec<RibbonPart>) {
    let mut big = Vec::new();
    for part in parts {
        match part {
            RibbonPart::Large(id) => big.push(RibbonPart::Large(id)),
            RibbonPart::Smalls(ids) if ids.contains(&"model.array") => big.push(RibbonPart::Large("model.array")),
            RibbonPart::Smalls(ids) if ids.contains(&"model.move") || ids.contains(&"model.rotate") => big.extend(ids.iter().copied().map(RibbonPart::Large)),
            // (the radial array goes with the small ones)
            RibbonPart::Smalls(ids) if ids.contains(&"model.align") => big.push(RibbonPart::Smalls(vec!["model.align", "edit.offset", "model.array-radial"])),
            RibbonPart::Smalls(ids) => big.push(RibbonPart::Smalls(ids.clone())),
        }
    }
    (label, big)
}

/// The field of work the Modeller's ribbon is set for: each a check mark, all on at first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discipline {
    Architecture,
    Structure,
    Mep,
    Fabrication,
}

impl Discipline {
    pub const ALL: [Discipline; 4] = [Discipline::Architecture, Discipline::Structure, Discipline::Mep, Discipline::Fabrication];

    /// What it is kept by in the preferences.
    pub fn key(self) -> &'static str {
        match self {
            Discipline::Architecture => "architecture",
            Discipline::Structure => "structure",
            Discipline::Mep => "mep",
            Discipline::Fabrication => "fabrication",
        }
    }

    pub fn label(self, l: Language) -> &'static str {
        match self {
            Discipline::Architecture => l.text("Bouwkunde", "Architecture"),
            Discipline::Structure => l.text("Constructie", "Structure"),
            Discipline::Mep => "MEP",
            Discipline::Fabrication => l.text("Productie", "Fabrication"),
        }
    }

    /// The fields of work that use the group of the Model tab with this key; empty: every one.
    pub fn of_group(key: &str) -> &'static [Discipline] {
        use Discipline::*;
        match key {
            "model.wall" | "model.column" => &[Architecture, Structure],
            "model.frame" => &[Architecture],
            "model.system" => &[Architecture, Structure, Fabrication],
            "model.zone" => &[Structure],
            "model.butt" | "model.rebar" => &[Structure, Fabrication],
            "model.number" => &[Structure, Fabrication],
            _ => &[],
        }
    }
}

/// `all` in the order `kept`; what `kept` does not name comes after what stands before it in
/// `all`, so a group that is new or only there at times keeps its neighbour.
pub(super) fn in_order<T>(all: Vec<T>, key: impl Fn(&T) -> String, kept: &[String]) -> Vec<T> {
    if kept.is_empty() {
        return all;
    }
    let keys: Vec<String> = all.iter().map(&key).collect();
    let mut order: Vec<&String> = kept.iter().filter(|k| keys.contains(k)).collect();
    for (i, k) in keys.iter().enumerate().filter(|(_, k)| !kept.contains(k)) {
        let at = i.checked_sub(1).and_then(|b| order.iter().position(|o| **o == keys[b])).map_or(0, |p| p + 1);
        order.insert(at, k);
    }
    let mut items: Vec<Option<T>> = all.into_iter().map(Some).collect();
    order.into_iter().filter_map(|k| items[keys.iter().position(|x| x == k)?].take()).collect()
}

/// The order of `all` (keys) once item `from` of those `shown` is put before item `to` of them
/// (past the last: after it).
pub(super) fn reordered(all: &[String], shown: &[String], from: usize, to: usize) -> Vec<String> {
    let Some(moved) = shown.get(from) else { return all.to_vec() };
    let mut order: Vec<String> = all.iter().filter(|k| *k != moved).cloned().collect();
    let at = match shown.get(to) {
        Some(before) => order.iter().position(|k| k == before),
        None => shown.last().and_then(|last| order.iter().position(|k| k == last)).map(|p| p + 1),
    };
    order.insert(at.unwrap_or(order.len()), moved.clone());
    order
}

/// A part of a ribbon group: its main command large, or a column of small ones.
pub(super) enum RibbonPart {
    Large(&'static str),
    Smalls(Vec<&'static str>),
}

/// The side of a small ribbon button that shows its icon only (a narrow window).
pub(super) const RIBBON_ICON: f32 = 22.0;
