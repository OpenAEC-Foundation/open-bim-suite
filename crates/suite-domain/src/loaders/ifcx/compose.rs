//! The composition of IFCX, as buildingSMART's IFC5-development defines it. Nodes with one path
//! are laid over each other, the later stronger. A node then takes over the children and the
//! attributes of what it inherits, in the order of the file (the later stronger), and its own go
//! over those; `null` takes a child, an inheritance or an attribute away. A path `a/b` adds to
//! child `b` of `a`, as `a` holds it only.
//!
//! What is wrong in a file costs what is wrong: a node that is not there is passed over, a circle
//! is cut where it closes, and each is noted. Nothing here calls itself along the nodes, so a
//! chain may be as long as it likes.

use super::notes::{self, Notes};
use super::read::{Attribute, Node};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

/// The most steps of a path `a/b/c/..`: no building is held that deep.
const STEPS: usize = 256;

pub const CLASS: &str = "bsi::ifc::class";
pub const MATERIAL: &str = "bsi::ifc::material";
pub const NAME: &str = "bsi::ifc::prop::Name";
const DESCRIPTION: &str = "bsi::ifc::prop::Description";

/// The steps of a path: `a/b` adds to child `b` of `a`. A path that begins with a slash
/// (`/elements/0021…`, as IFCX Explorer writes its nodes) is a name of its own.
fn steps(path: &str) -> impl Iterator<Item = &str> {
    let whole = path.starts_with('/');
    path.split(move |c: char| !whole && c == '/').filter(|step| !step.is_empty())
}

/// The node a path starts from.
fn head(path: &str) -> &str {
    steps(path).next().unwrap_or("")
}

/// The first step of `path` as a text to keep: the path itself where it is all there is.
fn shared(path: &Rc<str>, first: &str) -> Rc<str> {
    if first.len() == path.len() { path.clone() } else { first.into() }
}

/// The data of all nodes with one path, layered.
#[derive(Default)]
pub struct Flat {
    /// `None` takes away the child that is inherited.
    children: BTreeMap<Rc<str>, Option<Rc<str>>>,
    /// Each with its place in the file: the later one wins.
    inherits: BTreeMap<Rc<str>, (usize, Rc<str>)>,
    pub attributes: BTreeMap<Rc<str>, Attribute>,
}

/// A path: what the nodes with it say, and what those with a longer path add to its children.
#[derive(Default)]
struct Entry {
    own: Option<Flat>,
    under: BTreeMap<Rc<str>, Entry>,
}

/// The nodes of the files by their paths, the later laid over the earlier.
#[derive(Default)]
pub struct Graph {
    nodes: HashMap<Rc<str>, Entry>,
    /// The nodes something holds or inherits, or did before a stronger layer took it away: none
    /// of these is a root.
    used: HashSet<Rc<str>>,
    placed: usize,
}

impl Graph {
    /// Lays `node` over what is there.
    pub fn lay(&mut self, node: Node, notes: &mut Notes) {
        let Node { path, children, inherits, attributes } = node;
        for target in children.iter().chain(&inherits).filter_map(|(_, target)| target.as_ref()) {
            self.used.insert(shared(target, head(target)));
        }
        if steps(&path).nth(STEPS).is_some() {
            return notes.say(&notes::LONG_PATH, &path);
        }
        let mut steps = steps(&path);
        let Some(first) = steps.next() else { return notes.say(&notes::NAMELESS, &path) };
        let mut entry = self.nodes.entry(shared(&path, first)).or_default();
        for step in steps {
            entry = entry.under.entry(step.into()).or_default();
        }
        let flat = entry.own.get_or_insert_default();
        flat.children.extend(children);
        for (name, target) in inherits {
            match target {
                Some(target) => {
                    self.placed += 1;
                    let place = flat.inherits.get(&name).map_or(self.placed, |(place, _)| *place);
                    flat.inherits.insert(name, (place, target));
                }
                None => {
                    flat.inherits.remove(&name);
                }
            }
        }
        flat.attributes.extend(attributes);
    }

    /// The data the nodes with `path` give, before anything is inherited.
    pub fn flat(&self, path: &str) -> Option<&Flat> {
        let mut steps = steps(path);
        let mut entry = self.nodes.get(steps.next()?)?;
        for step in steps {
            entry = entry.under.get(step)?;
        }
        entry.own.as_ref()
    }

    /// The nodes nothing holds or inherits, by name.
    pub fn roots(&self) -> Vec<&str> {
        let mut roots: Vec<&str> = self.nodes.iter().filter(|(path, entry)| entry.own.is_some() && !self.used.contains(*path)).map(|(path, _)| &**path).collect();
        roots.sort_unstable();
        roots
    }

    /// How many nodes stand by themselves, and how many there are of each class.
    pub fn count(&self) -> (usize, BTreeMap<String, usize>) {
        let mut classes: BTreeMap<String, usize> = BTreeMap::new();
        let own = self.nodes.values().filter_map(|entry| entry.own.as_ref());
        for class in own.clone().filter_map(|flat| class_in(flat.attributes.get(CLASS)?.value()?)) {
            *classes.entry(class.to_string()).or_default() += 1;
        }
        (own.count(), classes)
    }

    /// Whether no node stands by itself: the files only add to the nodes of another.
    pub fn only_adds(&self) -> bool {
        !self.nodes.is_empty() && self.nodes.values().all(|entry| entry.own.is_none())
    }
}

/// A node after composition: its attributes and its children by name.
#[derive(Clone, Default)]
pub struct Composed {
    /// The path of the node it was made from.
    pub source: Option<Rc<str>>,
    pub attributes: BTreeMap<Rc<str>, Attribute>,
    pub children: BTreeMap<Rc<str>, Rc<Composed>>,
    /// The type it is of: the last one it inherits.
    pub kind: Option<Rc<Composed>>,
    /// The materials it inherits.
    pub materials: Vec<Rc<Composed>>,
}

/// The most materials kept of one node.
const MATERIALS: usize = 16;

impl Composed {
    /// Adds a material, once: by several ways it may be inherited more often than there are nodes.
    fn made_of(&mut self, material: &Rc<Composed>) {
        if self.materials.len() < MATERIALS && !self.materials.iter().any(|m| Rc::ptr_eq(m, material)) {
            self.materials.push(material.clone());
        }
    }

    pub fn attribute(&self, name: &str) -> Option<&Value> {
        self.attributes.get(name)?.value()
    }

    /// Its IFC class.
    pub fn class(&self) -> Option<&str> {
        class_in(self.attribute(CLASS)?)
    }
}

/// The class an attribute [`CLASS`] names: by its code, or as earlier files have it by itself.
fn class_in(class: &Value) -> Option<&str> {
    class.get("code").unwrap_or(class).as_str().map(str::trim).filter(|class| !class.is_empty())
}

/// The class of what is of a type (`IfcWall` of `IfcWallType`, `IfcDoor` of `IfcDoorStyle`); none
/// for a class that is no type's.
fn class_of_type(class: &str) -> Option<&str> {
    let class = class.strip_suffix("Type").or_else(|| class.strip_suffix("Style"))?;
    class.strip_prefix("Ifc").filter(|name| !name.is_empty()).map(|_| class)
}

/// Every node of a graph that can be reached from its roots, composed.
pub struct Tree<'a> {
    graph: &'a Graph,
    nodes: HashMap<&'a str, Rc<Composed>>,
    /// The same in the order they were made: what a node holds or inherits before the node.
    made: Vec<Rc<Composed>>,
}

impl Drop for Tree<'_> {
    /// The holders go before what they hold: then no node takes another along when it goes, down
    /// a chain that may be longer than the stack.
    fn drop(&mut self) {
        self.nodes.clear();
        while self.made.pop().is_some() {}
    }
}

impl<'a> Tree<'a> {
    pub fn of(graph: &'a Graph, notes: &mut Notes) -> Self {
        let mut tree = Tree { graph, nodes: HashMap::new(), made: Vec::new() };
        // whether a node was gone through (`true`) or is being gone through
        let mut state: HashMap<&'a str, bool> = HashMap::new();
        let mut added: Vec<&str> = graph.nodes.iter().filter(|(_, entry)| entry.own.is_none()).map(|(path, _)| &**path).collect();
        added.sort_unstable();
        added.into_iter().for_each(|path| notes.say(&notes::UNKNOWN, path));
        let roots = graph.roots();
        // (the others are gone through for the circles among them, which no root leads to)
        let reached = roots.len();
        let mut others: Vec<&'a str> = graph.nodes.iter().filter(|(path, entry)| entry.own.is_some() && graph.used.contains(*path)).map(|(path, _)| &**path).collect();
        others.sort_unstable();
        for (k, start) in roots.into_iter().chain(others).enumerate() {
            if state.contains_key(start) {
                continue;
            }
            state.insert(start, false);
            let mut trail = vec![(start, needs(&graph.nodes[start]).into_iter())];
            while let Some((path, next)) = trail.last_mut() {
                let path = *path;
                match next.next() {
                    Some(need) => match state.get(need) {
                        Some(true) => {}
                        Some(false) => {
                            let from = trail.iter().position(|(at, _)| *at == need).unwrap_or(0);
                            let mut circle: Vec<&str> = trail[from..].iter().map(|(at, _)| *at).take(4).collect();
                            circle.push(if circle.len() == trail.len() - from { need } else { "…" });
                            notes.say(&notes::CIRCLE, &circle.join(" → "));
                        }
                        None => {
                            // (what is not in the file is noted where it is asked for)
                            if let Some((need, entry)) = graph.nodes.get_key_value(need).filter(|(_, entry)| entry.own.is_some()) {
                                let need: &'a str = need;
                                state.insert(need, false);
                                trail.push((need, needs(entry).into_iter()));
                            }
                        }
                    },
                    None => {
                        trail.pop();
                        state.insert(path, true);
                        if k < reached {
                            let Some((name, entry)) = graph.nodes.get_key_value(path) else { continue };
                            let mut node = Composed { source: Some(name.clone()), ..Composed::default() };
                            tree.apply(entry, &mut node, path, notes);
                            let node = Rc::new(node);
                            tree.made.push(node.clone());
                            tree.nodes.insert(path, node);
                        }
                    }
                }
            }
        }
        tree
    }

    /// The node at `path`, or at the child a path of more steps names.
    pub fn node(&self, path: &str) -> Option<&Rc<Composed>> {
        let mut steps = steps(path);
        let mut node = self.nodes.get(steps.next()?)?;
        for step in steps {
            node = node.children.get(step)?;
        }
        Some(node)
    }

    fn target(&self, path: &str, from: &str, notes: &mut Notes) -> Option<Rc<Composed>> {
        let node = self.node(path).cloned();
        // (one that is there but not made yet closes a circle, noted already)
        if node.is_none() && (self.nodes.contains_key(head(path)) || !self.graph.nodes.contains_key(head(path))) {
            notes.say(&notes::UNKNOWN, &format!("{path} ({from})"));
        }
        node
    }

    /// Lays what `entry` says over `node`, and what stands under it over the children.
    fn apply(&self, entry: &Entry, node: &mut Composed, path: &str, notes: &mut Notes) {
        if let Some(own) = &entry.own {
            self.add(own, node, path, notes);
        }
        for (name, under) in &entry.under {
            let path = format!("{path}/{name}");
            match node.children.get_mut(name) {
                Some(child) => self.apply(under, Rc::make_mut(child), &path, notes),
                None => notes.say(&notes::NO_CHILD, &path),
            }
        }
    }

    /// What is inherited, then the node's own children and attributes.
    fn add(&self, flat: &Flat, node: &mut Composed, path: &str, notes: &mut Notes) {
        let mut inherits: Vec<_> = flat.inherits.iter().collect();
        inherits.sort_unstable_by_key(|(_, (place, _))| *place);
        for (slot, (_, target)) in inherits {
            let Some(base) = self.target(target, path, notes) else { continue };
            let slot = slot.to_ascii_lowercase();
            // a material gives its colour and its code, not its name: that is not what a wall is
            // called. (A type of the material has a class.)
            let material = base.class().is_none() && (base.attributes.contains_key(MATERIAL) || slot.contains("material"));
            let of_type = base.class().and_then(class_of_type);
            node.children.extend(base.children.iter().map(|(name, child)| (name.clone(), child.clone())));
            for (key, value) in &base.attributes {
                if material && matches!(&**key, NAME | DESCRIPTION) {
                    continue;
                }
                let value = match of_type {
                    Some(class) if &**key == CLASS => Attribute::Value(Rc::new(serde_json::json!({ "code": class }))),
                    _ => value.clone(),
                };
                node.attributes.insert(key.clone(), value);
            }
            if material {
                node.made_of(&base);
            } else if of_type.is_some() || slot.contains("type") || slot.contains("style") {
                node.kind = Some(base);
            } else {
                node.kind = base.kind.clone().or(node.kind.take());
                base.materials.iter().for_each(|material| node.made_of(material));
            }
        }
        for (name, target) in &flat.children {
            match target {
                Some(target) => {
                    if let Some(child) = self.target(target, path, notes) {
                        node.children.insert(name.clone(), child);
                    }
                }
                None => {
                    node.children.remove(name);
                }
            }
        }
        for (key, value) in &flat.attributes {
            if value.is_null() {
                node.attributes.remove(key);
            } else {
                node.attributes.insert(key.clone(), value.clone());
            }
        }
    }
}

/// The nodes `entry` holds or inherits, itself or by what is added to its children.
fn needs(entry: &Entry) -> Vec<&str> {
    let mut all = Vec::new();
    let mut entries = vec![entry];
    while let Some(entry) = entries.pop() {
        if let Some(own) = &entry.own {
            all.extend(own.inherits.values().map(|(_, target)| head(target)));
            all.extend(own.children.values().flatten().map(|target| head(target)));
        }
        entries.extend(entry.under.values());
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_that_begins_with_a_slash_is_one_name() {
        let of = |path: &'static str| steps(path).collect::<Vec<_>>();
        assert_eq!(of("a/b"), ["a", "b"]);
        assert_eq!(of("a//b/"), ["a", "b"]);
        assert_eq!(of("/elements/a"), ["/elements/a"]);
        assert_eq!((head("a/b"), head("/elements/a"), head("")), ("a", "/elements/a", ""));
    }

    #[test]
    fn what_is_of_a_type_has_the_class_without_type() {
        assert_eq!(class_of_type("IfcWallType"), Some("IfcWall"));
        assert_eq!(class_of_type("IfcDoorStyle"), Some("IfcDoor"));
        assert_eq!((class_of_type("IfcWall"), class_of_type("Type"), class_of_type("IfcType")), (None, None, None));
    }
}
