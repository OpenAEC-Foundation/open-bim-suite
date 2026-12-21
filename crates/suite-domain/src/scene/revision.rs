//! Two revisions of one model set side by side: which elements are new, which are gone and
//! which changed, matched by their `GlobalId` (the number of an element in a file changes from
//! one revision to the next, its `GlobalId` does not).

use super::model::Model;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What differs between an old revision of a model and a new one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparison {
    /// `GlobalId`s only the new revision has.
    pub added: Vec<String>,
    /// `GlobalId`s only the old revision has.
    pub removed: Vec<String>,
    /// `GlobalId`s of both whose properties or shape differ (properties first, then shape).
    pub changed: Vec<String>,
    /// How many elements of both are the same.
    pub same: usize,
    /// Elements without a `GlobalId` in either revision: they cannot be matched.
    pub unmatched: usize,
}

impl Comparison {
    /// Whether the two revisions hold the same elements, unchanged.
    pub fn is_same(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// The properties that follow from where an element lies in a file or in the federation, not
/// from what it is: they are left out when two revisions are compared.
const LOCAL: [&str; 4] = ["ExpressId", "SourceModel", "Discipline", "Party"];

/// What identifies an element's content: its properties and the shape of its triangles (the
/// corners to the millimetre, whatever the order of the vertices).
fn signature(model: &Model, ranges: &Ranges, id: u64) -> (String, Vec<[i64; 9]>) {
    let props: BTreeMap<String, String> = model.element_props(id).into_iter().filter(|(k, _)| !LOCAL.contains(&k.as_str())).collect();
    let props = props.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n");
    let mut triangles = Vec::new();
    for &(layer, first, count) in &ranges[&id] {
        let layer = &model.layers[layer];
        let corner = |i: u32| {
            let at = i as usize * 3;
            let mm = |k: usize| (layer.positions.get(at + k).copied().unwrap_or(0.0) as f64 * 1000.0).round() as i64;
            [mm(0), mm(1), mm(2)]
        };
        for t in layer.indices[first as usize..(first + count) as usize].chunks_exact(3) {
            let mut corners = [corner(t[0]), corner(t[1]), corner(t[2])];
            corners.sort();
            triangles.push([corners[0][0], corners[0][1], corners[0][2], corners[1][0], corners[1][1], corners[1][2], corners[2][0], corners[2][1], corners[2][2]]);
        }
    }
    triangles.sort();
    (props, triangles)
}

/// The `GlobalId` of each element of `model`, with its id in the model.
fn by_global_id(model: &Model) -> (BTreeMap<String, u64>, usize) {
    let (mut found, mut without) = (BTreeMap::new(), 0);
    let ids: BTreeSet<u64> = model.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
    for id in ids {
        match model.element_props(id).into_iter().find(|(k, v)| k == "GlobalId" && !v.is_empty()) {
            Some((_, guid)) => {
                found.insert(guid, id);
            }
            None => without += 1,
        }
    }
    (found, without)
}

// Index once per revision. Scanning the complete model for each matched ID is quadratic.
type Ranges = HashMap<u64, Vec<(usize, u32, u32)>>;

fn index(model: &Model) -> Ranges {
    let mut ranges = Ranges::new();
    for (layer, part) in model.layers.iter().enumerate() {
        for &(id, first, count) in &part.elements {
            ranges.entry(id).or_default().push((layer, first, count));
        }
    }
    ranges
}

/// What changed from `old` to `new`.
pub fn compare(old: &Model, new: &Model) -> Comparison {
    let ((before, lost_before), (after, lost_after)) = (by_global_id(old), by_global_id(new));
    let (old_ranges, new_ranges) = (index(old), index(new));
    let mut out = Comparison { unmatched: lost_before + lost_after, ..Comparison::default() };
    for (guid, &id) in &after {
        match before.get(guid) {
            None => out.added.push(guid.clone()),
            Some(&was) if signature(old, &old_ranges, was) == signature(new, &new_ranges, id) => out.same += 1,
            Some(_) => out.changed.push(guid.clone()),
        }
    }
    out.removed = before.keys().filter(|g| !after.contains_key(*g)).cloned().collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::model::Layer;
    use std::path::PathBuf;

    /// A model of squares: (element id, GlobalId, x of its left edge, a property value).
    fn squares(items: &[(u64, &str, f32, &str)]) -> Model {
        let mut layer = Layer { name: "Walls".into(), ..Layer::default() };
        for (k, (id, guid, x, fire)) in items.iter().enumerate() {
            let base = (k * 4) as u32;
            layer.positions.extend([*x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, *x, 1.0, 0.0]);
            let first = layer.indices.len() as u32;
            layer.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            layer.elements.push((*id, first, 6));
            let guid = if guid.is_empty() { String::new() } else { format!(r#""GlobalId":"{guid}","#) };
            layer.props.push((*id, format!(r#"{{{guid}"FireRating":"{fire}","ExpressId":"{id}"}}"#)));
        }
        Model::new(PathBuf::from("a.ifc"), "IFC", vec![layer])
    }

    #[test]
    fn two_revisions_tell_what_is_new_gone_and_changed_by_global_id_not_by_file_number() {
        let old = squares(&[(1, "g-wall", 0.0, "60"), (2, "g-door", 3.0, ""), (3, "g-slab", 6.0, ""), (4, "g-gone", 9.0, "")]);
        // the file numbers moved up by 100; the wall's fire rating changed, the slab moved a metre,
        // the door is as it was, one element is gone and one is new
        let new = squares(&[(101, "g-wall", 0.0, "90"), (102, "g-door", 3.0, ""), (103, "g-slab", 7.0, ""), (105, "g-new", 12.0, "")]);
        let c = compare(&old, &new);
        assert_eq!(c.added, ["g-new"]);
        assert_eq!(c.removed, ["g-gone"]);
        assert_eq!(c.changed, ["g-slab", "g-wall"]);
        assert_eq!((c.same, c.unmatched), (1, 0));
        assert!(!c.is_same());
    }

    #[test]
    fn a_revision_equal_to_the_old_one_is_the_same_and_elements_without_global_id_are_counted_apart() {
        let old = squares(&[(1, "g-a", 0.0, ""), (2, "", 3.0, "")]);
        let new = squares(&[(7, "g-a", 0.0, ""), (8, "", 3.0, "")]);
        let c = compare(&old, &new);
        assert!(c.is_same());
        assert_eq!((c.same, c.unmatched), (1, 2));
    }
}
