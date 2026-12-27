//! Property sets of a type's own: names and values an office gives a type beside what the library
//! knows of it, in sets that have a name, as IFC has them.
//!
//! The sets of an item are one aspect of it ([`crate::aspect::Kind::Sets`]), so they are kept with
//! it, copied, taken over and removed with it as its other aspects are, and are in its file as an
//! attribute on its node. Unlike the others this aspect needs no source and no day: who gives a
//! type a property says so of his own type.
//!
//! What is being filled in may be blank: a set without a name, a property without a name or a
//! value. Such a one is kept and told to nobody ([`PropertySet::told`]).

use crate::aspect::{Aspect, Kind, Origin};
use crate::{Library, LibraryError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// A property: its name and its value, as they were typed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Property {
    pub name: String,
    #[serde(default)]
    pub value: String,
}

/// A set of properties under a name ("Office_Maintenance").
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PropertySet {
    pub name: String,
    #[serde(default)]
    pub properties: Vec<Property>,
}

impl PropertySet {
    /// Its name and its properties that say something, without the blanks around them; none when
    /// it has no name or nothing to say.
    pub fn told(&self) -> Option<(&str, Vec<(&str, &str)>)> {
        let rows: Vec<(&str, &str)> = self.properties.iter().map(|p| (p.name.trim(), p.value.trim())).filter(|(name, value)| !name.is_empty() && !value.is_empty()).collect();
        Some((self.name.trim(), rows)).filter(|(name, rows)| !name.is_empty() && !rows.is_empty())
    }
}

/// Refused when two sets have one name, a set has two properties of one name, or a set's name has
/// a point: an element names a property by its set and itself with a point between them.
pub fn check(sets: &[PropertySet]) -> Result<(), LibraryError> {
    fn twice<'a>(names: impl Iterator<Item = &'a str>) -> bool {
        let mut seen = std::collections::HashSet::new();
        names.map(str::trim).filter(|name| !name.is_empty()).any(|name| !seen.insert(name))
    }
    let bad = |what: &str| Err(LibraryError::BadAspect(what.into()));
    if twice(sets.iter().map(|s| s.name.as_str())) {
        return bad("property sets that each have a name of their own");
    }
    if sets.iter().any(|s| s.name.contains('.')) {
        return bad("the name of a property set without a point in it");
    }
    if sets.iter().any(|s| twice(s.properties.iter().map(|p| p.name.as_str()))) {
        return bad("properties that each have a name of their own in their set");
    }
    Ok(())
}

/// The sets an aspect of [`Kind::Sets`] holds; none for another aspect or one that does not read.
pub fn of(aspect: &Aspect) -> Vec<PropertySet> {
    aspect.properties.get("sets").filter(|_| aspect.kind == Kind::Sets).and_then(|sets| serde_json::from_value(sets.clone()).ok()).unwrap_or_default()
}

/// The property sets on the nodes of a file or a project (`nodes`), by the path of their item.
pub fn in_nodes<'a>(nodes: impl IntoIterator<Item = &'a Value>) -> BTreeMap<String, Vec<PropertySet>> {
    let attribute = Kind::Sets.attribute();
    let read = |node: &Value| {
        let path = node.get("path")?.as_str()?;
        let aspect = Aspect::read(path, Kind::Sets, node.get("attributes")?.get(&attribute)?).ok()?;
        Some((path.to_string(), of(&aspect)))
    };
    nodes.into_iter().filter_map(read).filter(|(_, sets)| !sets.is_empty()).collect()
}

impl Library {
    /// The property sets of its own of the item at `item` ([`crate::link::LinkKind::path`],
    /// [`crate::ifcx::material_path`]).
    pub fn property_sets(&self, item: &str) -> Vec<PropertySet> {
        self.aspect(item, Kind::Sets).map(of).unwrap_or_default()
    }

    /// Gives the item at `item` its property sets, in the place of those it had; none takes them
    /// away. Refused when they do not hold together ([`check`]) or the library has no such item.
    pub fn set_property_sets(&mut self, item: &str, sets: &[PropertySet]) -> Result<(), LibraryError> {
        check(sets)?;
        if sets.is_empty() {
            self.remove_aspect(item, Kind::Sets);
            return Ok(());
        }
        self.set_aspect(Aspect { item: item.into(), kind: Kind::Sets, origin: Origin::default(), properties: BTreeMap::from([("sets".to_string(), json!(sets))]) })
    }

    /// The properties the item at `item` has in sets of its own, each named by its set and itself
    /// ("Office_Maintenance.Cycle"), those that say something alone.
    pub fn own_properties(&self, item: &str) -> Vec<(String, String)> {
        let sets = self.property_sets(item);
        sets.iter().filter_map(PropertySet::told).flat_map(|(set, rows)| rows.into_iter().map(move |(name, value)| (format!("{set}.{name}"), value.to_string())).collect::<Vec<_>>()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkKind;

    fn set(name: &str, rows: &[(&str, &str)]) -> PropertySet {
        PropertySet { name: name.into(), properties: rows.iter().map(|(name, value)| Property { name: (*name).into(), value: (*value).into() }).collect() }
    }

    #[test]
    fn a_type_of_every_kind_and_a_material_keeps_sets_of_its_own_through_a_file() {
        let mut library = Library::starter();
        let mut items: Vec<String> = LinkKind::ALL.into_iter().map(|kind| kind.path(&library.ids(kind)[0])).collect();
        items.push(crate::ifcx::material_path("brick"));
        let sets = [set("Office_Maintenance", &[("Cycle", "10 years"), ("Reachable", "true")]), set("Office_Order", &[("Phase", "2")])];
        for item in &items {
            library.set_property_sets(item, &sets).unwrap();
        }
        let file = crate::ifcx::file(&library, "test", "test", "2026-12-27T00:00:00Z");
        let read = crate::ifcx::read(&file).expect("the file reads");
        assert_eq!(read.aspects.len(), items.len());
        for item in &items {
            assert_eq!(read.property_sets(item), sets, "{item}");
        }
        // the order of the sets and of their properties is the one they were given in
        assert_eq!(read.own_properties(&items[0]).into_iter().map(|(name, _)| name).collect::<Vec<_>>(), ["Office_Maintenance.Cycle", "Office_Maintenance.Reachable", "Office_Order.Phase"]);
        // the nodes say the same without the library
        let nodes = crate::ifcx::nodes(&library);
        assert_eq!(in_nodes(&nodes).get(&items[1]).map(Vec::as_slice), Some(&sets[..]));
        assert_eq!(in_nodes(&nodes).len(), items.len());
        // no source and no day are asked, and none is written
        let node = nodes.iter().find_map(|n| n["attributes"].get("openaec::aspect::propertysets")).expect("the attribute");
        assert_eq!(node.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), Some(vec!["sets".to_string()]));
    }

    #[test]
    fn sets_go_with_a_copy_and_with_a_removed_type_and_break_no_link() {
        let general = Library::starter();
        let mut library = Library::starter();
        library.link_all(crate::link::GENERAL, &general);
        let id = library.buildups[0].id.clone();
        let item = LinkKind::BuildUp.path(&id);
        library.set_property_sets(&item, &[set("Office", &[("A", "1")])]).unwrap();
        // the type itself is as the general library has it: it follows that library still
        let link = library.link_of(&id).expect("a link");
        assert_eq!(library.fingerprint(LinkKind::BuildUp, &id).as_ref(), Some(&link.state));
        let other = LinkKind::BuildUp.path(&library.buildups[1].id);
        library.copy_aspects(&item, &other);
        assert_eq!(library.property_sets(&other), library.property_sets(&item));
        library.remove_type(LinkKind::BuildUp, &id);
        assert!(library.property_sets(&item).is_empty() && !library.property_sets(&other).is_empty());
        library.set_property_sets(&other, &[]).unwrap();
        assert!(library.aspects.is_empty(), "no sets, no aspect");
    }

    #[test]
    fn what_says_nothing_is_kept_and_not_told_and_one_name_is_used_once() {
        let mut library = Library::starter();
        let item = crate::ifcx::material_path("brick");
        library.set_property_sets(&item, &[set("", &[("A", "1")]), set("", &[]), set(" Office ", &[("", "x"), ("B", " "), (" C ", " 3 "), ("", "")])]).unwrap();
        assert_eq!(library.own_properties(&item), [("Office.C".to_string(), "3".to_string())]);
        let before = library.clone();
        for bad in [vec![set("A", &[]), set("A ", &[])], vec![set("A", &[("x", "1"), ("x", "2")])], vec![set("A.B", &[])]] {
            assert!(matches!(library.set_property_sets(&item, &bad), Err(LibraryError::BadAspect(_))), "{bad:?}");
        }
        assert!(library.set_property_sets("no-such-node", &[set("A", &[])]).is_err());
        assert_eq!(library, before);
    }
}
