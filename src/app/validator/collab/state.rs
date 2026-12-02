use super::*;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::Tab;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::Decision;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::Comparison;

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

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::share_file;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::house_file;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::server_file;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::user_file;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::Reach;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::ClashRow;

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

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::Grouping;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::GroupChoice;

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

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::Checked;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::state::Side;
