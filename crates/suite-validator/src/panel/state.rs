use super::*;

pub use crate::app::kinds::validator::state::Tab;

pub use crate::app::kinds::validator::state::OnClick;

pub use crate::app::kinds::validator::state::Decision;

pub use crate::app::kinds::validator::state::ClashPart;

pub use crate::app::kinds::validator::state::Comparison;

/// The elements of two versions that are the same though their GlobalId is not, as when a tool
/// wrote the version anew: of one name and class, with the same number in the tool they were
/// made in, else those standing nearest each other within half a metre. `old` and `new` are what
/// only one version has; answers the pairs, old and new.
fn renamed_elements(model: &Model, old: &[u64], new: &[u64]) -> Vec<(u64, u64)> {
    /// How far the middle of an element may have moved to be taken for the same (metres).
    const MOVED: f32 = 0.5;
    let mut pairs = Vec::new();
    let mut taken: std::collections::HashSet<u64> = Default::default();
    // the number in the tool, where one element of each version has it
    let tagged = |ids: &[u64]| {
        let mut of: HashMap<(String, String), Vec<u64>> = HashMap::new();
        for &id in ids {
            let props = model.props.get(&id);
            if let Some(tag) = props.and_then(|p| field(p, "Tag")).filter(|t| !t.trim().is_empty()) {
                of.entry((props.and_then(|p| field(p, "IfcType")).unwrap_or_default().to_string(), tag.to_string())).or_default().push(id);
            }
        }
        of
    };
    let after = tagged(new);
    for (key, before) in tagged(old) {
        if let ([a], Some([b])) = (before.as_slice(), after.get(&key).map(Vec::as_slice)) {
            pairs.push((*a, *b));
            taken.extend([*a, *b]);
        }
    }
    // the nearest of the same name; looked up by where they stand, as there may be thousands
    let middle = |id: u64| model.element_bounds(id).map(|b| [0, 1, 2].map(|k| (b.min[k] + b.max[k]) / 2.0));
    let cell = |at: [f32; 3]| at.map(|v| (v / MOVED).floor() as i64);
    let mut there: HashMap<(String, [i64; 3]), Vec<(u64, [f32; 3])>> = HashMap::new();
    for &id in old.iter().filter(|id| !taken.contains(id)) {
        if let Some(at) = middle(id) {
            there.entry((element_name(model, id), cell(at))).or_default().push((id, at));
        }
    }
    let mut near: Vec<(f32, u64, u64)> = Vec::new();
    for &id in new.iter().filter(|id| !taken.contains(id)) {
        let Some(at) = middle(id) else { continue };
        let (name, [x, y, z]) = (element_name(model, id), cell(at));
        for (dx, dy, dz) in (-1..=1).flat_map(|dx| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| (dx, dy, dz)))) {
            for &(was, from) in there.get(&(name.clone(), [x + dx, y + dy, z + dz])).into_iter().flatten() {
                let apart = (0..3).map(|k| (at[k] - from[k]).powi(2)).sum::<f32>().sqrt();
                if apart <= MOVED {
                    near.push((apart, was, id));
                }
            }
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    for (_, was, id) in near {
        if !taken.contains(&was) && !taken.contains(&id) {
            pairs.push((was, id));
            taken.extend([was, id]);
        }
    }
    pairs
}

/// Compares the elements of open model `old` with those of model `new` (their places among the
/// open models) by their GlobalId, or else by [`renamed_elements`]: their properties (but the
/// express id, which a new export numbers again) and their place and size, to a millimetre.
pub fn compare_models(model: &Model, old: u32, new: u32) -> Comparison {
    let of = |which: u32| -> HashMap<String, u64> {
        model
            .props
            .iter()
            .filter(|(id, _)| model.element_key(**id).model == which)
            .filter_map(|(&id, p)| Some((field(p, "GlobalId")?.into_owned(), id)))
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
    let only = |one: &HashMap<String, u64>, other: &HashMap<String, u64>| -> Vec<u64> { one.iter().filter(|(guid, _)| !other.contains_key(*guid)).map(|(_, &id)| id).collect() };
    let (gone, come) = (only(&a, &b), only(&b, &a));
    let renamed = renamed_elements(model, &gone, &come);
    let (was, is): (std::collections::HashSet<u64>, std::collections::HashSet<u64>) = renamed.iter().copied().unzip();
    let named = |ids: Vec<u64>, found: std::collections::HashSet<u64>| -> Vec<(u64, String)> { ids.into_iter().filter(|id| !found.contains(id)).map(|id| (id, element_name(model, id))).collect() };
    (out.added, out.removed) = (named(come, is), named(gone, was));
    for (before, id) in b.iter().filter_map(|(guid, &id)| Some((*a.get(guid)?, id))).chain(renamed) {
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
    for list in [&mut out.added, &mut out.removed] {
        list.sort_by(|x, y| (&x.1, x.0).cmp(&(&y.1, y.0)));
    }
    out.changed.sort_by(|x, y| (&x.1, x.0).cmp(&(&y.1, y.0)));
    out
}

pub use crate::app::kinds::validator::state::share_file;

pub use crate::app::kinds::validator::state::house_file;

pub use crate::app::kinds::validator::state::server_file;

pub use crate::app::kinds::validator::state::user_file;

pub use crate::app::kinds::validator::state::Reach;

pub use crate::app::kinds::validator::state::ClashRow;

/// What a group of clashes is called: the element most of them have.
pub(crate) fn group_title(rows: &[&ClashRow]) -> String {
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

pub use crate::app::kinds::validator::state::Grouping;

pub use crate::app::kinds::validator::state::GroupChoice;

/// The ways to group, in the language of the interface.
pub(crate) fn groupings(l: Language) -> Vec<GroupChoice> {
    vec![
        GroupChoice(Grouping::Off, l.text("Niet groeperen", "No groups").to_string()),
        GroupChoice(Grouping::Element, l.text("Per element", "By element").to_string()),
        GroupChoice(Grouping::Place, l.text("Per plek", "By place").to_string()),
        GroupChoice(Grouping::Property, l.text("Per eigenschap", "By property").to_string()),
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
    group_clashes_with(rows, by, &|_| String::new());
}

/// As [`group_clashes`], with `property` giving the value a clash is grouped by when that is by
/// property (that of its first element): the clashes of a test with one value are a group, the
/// groups in the order of their first clash.
pub fn group_clashes_with(rows: &mut Vec<ClashRow>, by: Grouping, property: &dyn Fn(&ClashRow) -> String) {
    let mut values: HashMap<(usize, String), i64> = HashMap::new();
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
            Grouping::Property => {
                let rule = rule_order[r.rule.as_str()];
                let next = values.len() as i64;
                (rule, [*values.entry((rule, property(r))).or_insert(next), 0, 0])
            }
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

pub use crate::app::kinds::validator::state::Checked;

pub use crate::app::kinds::validator::state::Side;

