//! Taking out of a project's library what the project does not use: the types and materials that
//! files and trials left behind.
//!
//! What counts as used is told broadly: whatever text the project holds that is the id or a name
//! of an item uses it, and what a used item names is used too. What the starter library has
//! stays, so the tools keep what they start with.

use crate::{Lang, Library};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

/// Every text in `what`, and the last part of those that are paths.
pub fn texts(what: &impl Serialize) -> HashSet<String> {
    fn walk(v: Value, into: &mut HashSet<String>) {
        match v {
            Value::String(s) => {
                if let Some((_, last)) = s.rsplit_once('/') {
                    into.insert(last.to_string());
                }
                into.insert(s);
            }
            Value::Array(list) => list.into_iter().for_each(|v| walk(v, into)),
            Value::Object(map) => map.into_iter().for_each(|(k, v)| {
                into.insert(k);
                walk(v, into);
            }),
            _ => {}
        }
    }
    let mut out = HashSet::new();
    walk(serde_json::to_value(what).unwrap_or_default(), &mut out);
    out
}

/// An item: which list it is in and its id there, by what else it goes, and what it names.
struct Entry {
    list: usize,
    id: String,
    names: Vec<String>,
    says: HashSet<String>,
}

impl Library {
    fn entries(&self) -> Vec<Entry> {
        let mut all = Vec::new();
        let mut add = |list: usize, id: &str, names: Vec<String>, says: HashSet<String>| all.push(Entry { list, id: id.to_string(), names, says });
        for m in &self.materials {
            add(0, &m.key, Lang::ALL.map(|l| m.names.get(l).to_string()).to_vec(), texts(m));
        }
        for t in &self.buildups {
            add(1, &t.id, Vec::new(), texts(t));
        }
        for t in &self.linear_types {
            // (a member holds its type by the type's English name)
            add(2, &t.id, self.linear_name(&t.id, Lang::En).into_iter().chain(t.designation.clone()).collect(), texts(t));
        }
        for t in &self.system_types {
            add(3, &t.id, Vec::new(), texts(t));
        }
        for t in &self.object_types {
            add(4, &t.id, Vec::new(), texts(t));
        }
        for t in &self.connection_types {
            add(5, &t.id, Vec::new(), texts(t));
        }
        for t in &self.service_types {
            add(6, &t.id, Vec::new(), texts(t));
        }
        for t in &self.cover_types {
            add(7, &t.id, Vec::new(), texts(t));
        }
        all
    }

    /// Takes out the types and materials that nothing uses: none of the texts `used` of the
    /// project names them, and nothing that stays does. How many went.
    pub fn purge(&mut self, mut used: HashSet<String>) -> usize {
        let starter: HashSet<(usize, String)> = Library::starter().entries().into_iter().map(|e| (e.list, e.id)).collect();
        used.extend(texts(&self.drawing_sets));
        used.extend(texts(&self.view_templates));
        used.extend(texts(&self.hatch_standards));
        let (mut keep, mut rest) = (HashSet::new(), self.entries());
        loop {
            let (now, left): (Vec<Entry>, Vec<Entry>) =
                rest.into_iter().partition(|e| used.contains(&e.id) || e.names.iter().any(|n| used.contains(n)) || starter.contains(&(e.list, e.id.clone())));
            rest = left;
            if now.is_empty() {
                break;
            }
            for e in now {
                used.extend(e.says);
                keep.insert((e.list, e.id));
            }
        }
        if rest.is_empty() {
            return 0;
        }
        let stays = |list: usize, id: &str| keep.contains(&(list, id.to_string()));
        self.materials.retain(|m| stays(0, &m.key));
        self.buildups.retain(|t| stays(1, &t.id));
        self.linear_types.retain(|t| stays(2, &t.id));
        self.system_types.retain(|t| stays(3, &t.id));
        self.object_types.retain(|t| stays(4, &t.id));
        self.connection_types.retain(|t| stays(5, &t.id));
        self.service_types.retain(|t| stays(6, &t.id));
        self.cover_types.retain(|t| stays(7, &t.id));
        // what was known of what went goes with it
        let gone: HashSet<String> = rest.iter().map(|e| e.id.clone()).collect();
        let there = self.item_paths();
        self.aspects.retain(|a| there.contains(&a.item));
        let ids: HashSet<String> = self.entries().into_iter().map(|e| e.id).collect();
        self.links.retain(|l| !gone.contains(&l.id) || ids.contains(&l.id));
        rest.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BuildUp, HatchKind, Layer, Material, Names, Role};

    #[test]
    fn what_nothing_names_goes_and_what_a_used_type_is_made_of_stays() {
        let mut library = Library::starter();
        let before = library.clone();
        assert_eq!(library.purge(HashSet::new()), 0, "the starter library stays");
        assert_eq!(library, before);
        for key in ["own-clay", "own-straw", "own-loose"] {
            library.add_material(Material::new(key, Names::new(key, key, key, key), HatchKind::Generic, [1, 2, 3])).unwrap();
        }
        for (id, material) in [("own.wall.1", "own-clay"), ("own.wall.2", "own-straw")] {
            library.add_buildup(BuildUp::new(id, Role::Wall, vec![Layer::new(material, 0.1)])).unwrap();
        }
        // the first wall type is used, and so is its material; of the second neither is
        assert_eq!(library.purge(texts(&serde_json::json!({ "build_up": { "id": "own.wall.1" } }))), 3);
        assert!(library.buildup("own.wall.1").is_some() && library.material("own-clay").is_some());
        assert!(library.buildup("own.wall.2").is_none() && library.material("own-straw").is_none() && library.material("own-loose").is_none());
        assert_eq!(library.purge(HashSet::new()), 2);
        assert_eq!(library, before);
    }

    #[test]
    fn a_member_type_is_used_by_its_english_name() {
        let mut library = Library::starter();
        let mut own = library.linear_types[0].clone();
        own.id = "own.linear.1".into();
        library.add_linear_type(own).unwrap();
        let name = library.linear_name("own.linear.1", Lang::En).unwrap();
        assert_eq!(library.clone().purge(HashSet::from([name])), 0);
        assert_eq!(library.purge(HashSet::new()), 1);
    }
}
