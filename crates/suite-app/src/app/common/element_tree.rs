//! The explorer's Element tree tab: one tree of the elements of every open model, by level, by class,
//! by the groups, systems and zones of their IFC files, or by model. Under each branch the elements
//! lie by class (by model: under their level). A branch and an element are selected with a click,
//! with Ctrl or Shift beside what is selected; the field above the tree finds elements by name,
//! class or branch, or by the numbers or GlobalIds typed. Enter selects all it finds.

use crate::app::{App, Message, FONT_BOLD};
use crate::loaders::ifc_facts::IfcFacts;
use crate::model::Model;
use crate::selection::Pickable;
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, scrollable, text, Column};
use iced::{Center, Element, Fill, Padding};
use openaec_ui::design::a11y::{Node, Role};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// How many elements a branch lists at most; the rest are counted, and found by typing.
const LISTED: usize = 200;

/// What the branches of the tree are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TreeBy {
    #[default]
    Level,
    Class,
    /// The groups, systems and zones the IFC files name.
    Group,
    Model,
}

impl TreeBy {
    pub const ALL: [TreeBy; 4] = [TreeBy::Level, TreeBy::Class, TreeBy::Group, TreeBy::Model];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            TreeBy::Level => l.text("Niveau", "Level"),
            TreeBy::Class => l.text("Klasse", "Class"),
            TreeBy::Group => l.text("Groep", "Group"),
            TreeBy::Model => l.text("Model", "Model"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum TreeMessage {
    By(TreeBy),
    Find(String),
    /// Selects all that the typed words find.
    SelectFound,
    /// Opens or closes a branch, by its number and that of the one under it.
    Toggle(usize, Option<usize>),
    /// Selects what lies under a branch.
    Select(usize, Option<usize>),
    Element(u64),
}

/// A branch of the tree with what lies under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    /// What it is of; empty for the elements that have none.
    pub name: String,
    pub under: Vec<(String, Vec<Leaf>)>,
}

/// An element in the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub id: u64,
    pub name: String,
}

impl Branch {
    fn ids(&self, under: Option<usize>) -> Vec<u64> {
        let mut ids: Vec<u64> = self.under.iter().enumerate().filter(|(k, _)| under.is_none_or(|u| u == *k)).flat_map(|(_, (_, leaves))| leaves.iter().map(|e| e.id)).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    pub fn count(&self) -> usize {
        self.under.iter().map(|(_, leaves)| leaves.len()).sum()
    }
}

/// What a tree was made of: the scene, the branches and the typed words.
type Made = Option<((u64, TreeBy, String), Arc<Vec<Branch>>)>;

#[derive(Debug, Default)]
pub struct TreeState {
    pub by: TreeBy,
    pub find: String,
    /// The branches opened, by their names: a tree made anew keeps them.
    open: HashSet<(String, Option<String>)>,
    made: Mutex<Made>,
}

/// The text of a flat property object under one of `keys`, the first that has any.
fn said(props: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| props.get(k)?.as_str().map(str::trim).filter(|v| !v.is_empty())).map(str::to_string)
}

/// The tree of the elements drawn in `scene`, of the open `files` (their names and their facts),
/// held to those `find` finds.
pub fn tree(scene: &Model, files: &[(String, Option<Arc<IfcFacts>>)], by: TreeBy, find: &str) -> Vec<Branch> {
    // (a GlobalId tells capitals from small letters)
    let wanted: HashSet<&str> = find.split([' ', ',', ';', '\t', '\n']).filter(|w| !w.is_empty()).collect();
    let find = find.trim().to_lowercase();
    let mut seen = HashSet::new();
    let mut branches: BTreeMap<String, BTreeMap<String, Vec<Leaf>>> = BTreeMap::new();
    for layer in &scene.layers {
        for &(id, ..) in &layer.elements {
            if !seen.insert(id) {
                continue;
            }
            let props: serde_json::Value = scene.props.get(&id).and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default();
            let key = scene.element_key(id);
            let file = files.get(key.model as usize).or(files.first());
            let facts = file.and_then(|f| f.1.as_deref()).zip(u32::try_from(key.source).ok());
            let class = said(&props, &["IfcType", "class", "category"]).unwrap_or_else(|| layer.name.clone());
            let name = said(&props, &["Name", "name", "type", "Type"]).unwrap_or_else(|| format!("{class} {}", key.source));
            let level = || said(&props, &["level", "Level", "Storey", "Building Storey"]).or_else(|| facts.and_then(|(facts, id)| facts.storey_of(id))).unwrap_or_default();
            let (tops, under) = match by {
                TreeBy::Level => (vec![level()], class.clone()),
                TreeBy::Class => (vec![class.clone()], said(&props, &["type", "Type", "ObjectType", "family"]).unwrap_or_default()),
                TreeBy::Group => (facts.map(|(facts, id)| facts.groups_of(id)).filter(|g| !g.is_empty()).unwrap_or_else(|| vec![String::new()]), class.clone()),
                TreeBy::Model => (vec![file.map(|f| f.0.clone()).unwrap_or_default()], level()),
            };
            let by_id = wanted.contains(key.source.to_string().as_str()) || said(&props, &["GlobalId", "IFC GlobalId"]).is_some_and(|id| wanted.contains(id.as_str()));
            for top in tops {
                let found = find.is_empty() || by_id || [&name, &class, &top, &under].iter().any(|t| t.to_lowercase().contains(&find));
                if found {
                    branches.entry(top).or_default().entry(under.clone()).or_default().push(Leaf { id, name: name.clone() });
                }
            }
        }
    }
    let heights: HashMap<&str, f32> = scene.project.levels.iter().map(|(name, z)| (name.as_str(), *z)).collect();
    // levels from the ground up, the rest by name; what has none comes last
    let order = |name: &str| (name.is_empty(), heights.get(name).copied().unwrap_or(f32::MAX), name.to_lowercase());
    let compare = |a: &(bool, f32, String), b: &(bool, f32, String)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then_with(|| a.2.cmp(&b.2));
    let mut all: Vec<Branch> = branches
        .into_iter()
        .map(|(name, under)| {
            let mut under: Vec<(String, Vec<Leaf>)> = under.into_iter().collect();
            under.sort_by(|a, b| compare(&order(&a.0), &order(&b.0)));
            under.iter_mut().for_each(|(_, leaves)| leaves.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id))));
            Branch { name, under }
        })
        .collect();
    all.sort_by(|a, b| compare(&order(&a.name), &order(&b.name)));
    all
}

impl App {
    /// The tree shown, made once for the scene, the branches chosen and the words typed.
    pub fn element_tree(&self) -> Arc<Vec<Branch>> {
        let Some(scene) = &self.model else { return Arc::default() };
        let state = &self.element_tree;
        let of = (scene.id, state.by, state.find.clone());
        let mut made = state.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, tree)) = made.as_ref().filter(|(was, _)| *was == of) {
            return tree.clone();
        }
        let mut files: Vec<_> = self.models.iter().map(|e| (e.model.file_name(), e.model.project.facts.clone())).collect();
        if files.is_empty() {
            files.push((scene.file_name(), scene.project.facts.clone()));
        }
        let tree = Arc::new(tree(scene, &files, state.by, &state.find));
        *made = Some((of, tree.clone()));
        tree
    }

    pub fn element_tree_update(&mut self, message: TreeMessage) {
        let tree = self.element_tree();
        // a branch by its name, so that it stays open when the tree is made anew
        let path = |top: usize, under: Option<usize>| -> Option<(String, Option<String>)> {
            let branch = tree.get(top)?;
            Some((branch.name.clone(), match under {
                Some(k) => Some(branch.under.get(k)?.0.clone()),
                None => None,
            }))
        };
        match message {
            TreeMessage::By(by) => self.element_tree.by = by,
            TreeMessage::Find(typed) => self.element_tree.find = typed,
            TreeMessage::Toggle(top, under) => {
                if let Some(path) = path(top, under) {
                    if !self.element_tree.open.remove(&path) {
                        self.element_tree.open.insert(path);
                    }
                }
            }
            TreeMessage::Select(top, under) => {
                if let Some(branch) = tree.get(top) {
                    self.select_in_tree(branch.ids(under));
                }
            }
            TreeMessage::Element(id) => self.select_in_tree(vec![id]),
            TreeMessage::SelectFound if self.element_tree.find.trim().is_empty() => {}
            TreeMessage::SelectFound => {
                let mut ids: Vec<u64> = tree.iter().flat_map(|b| b.ids(None)).collect();
                ids.sort_unstable();
                ids.dedup();
                if !ids.is_empty() {
                    self.select_in_tree(ids);
                }
            }
        }
    }

    /// Selects elements picked in the tree; with Ctrl or Shift beside what is selected.
    fn select_in_tree(&mut self, ids: Vec<u64>) {
        if !(self.modifiers.control() || self.modifiers.shift()) {
            self.sel.clear();
        }
        self.sel.extend(ids.into_iter().map(Pickable::Element));
        self.selection_changed();
    }

    /// The Element tree tab.
    pub fn elements_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        if self.model.is_none() {
            return w::empty_note(p.look, l.text("Geen model geopend", "No model loaded"));
        }
        let look = p.look;
        let state = &self.element_tree;
        let press = |message| Message::ElementTree(message);
        let by = row(TreeBy::ALL.map(|by| w::toggle_chip(look, by.label(l), state.by == by, Some(press(TreeMessage::By(by)))))).spacing(4);
        let find_label = l.text("Zoek op naam, klasse of id", "Find by name, class or id");
        let find = w::text_field_submit(look, find_label, &state.find, Some(move |typed| press(TreeMessage::Find(typed))), press(TreeMessage::SelectFound), w::Density::Regular);
        let body: Column<'static, Message> = column![find, by.wrap()].spacing(4);
        let none = |kind: TreeBy| match kind {
            TreeBy::Level => l.text("Zonder niveau", "No level"),
            TreeBy::Group => l.text("In geen groep, systeem of zone", "In no group, system or zone"),
            TreeBy::Class | TreeBy::Model => l.text("Overig", "Other"),
        };
        let tree = self.element_tree();
        if tree.is_empty() {
            return body.push(w::empty_note(look, l.text("Niets gevonden", "Nothing found"))).into();
        }
        // what is found shows at once, as long as it is not much
        let found = !state.find.trim().is_empty() && tree.iter().map(Branch::count).sum::<usize>() <= LISTED;
        let line = |label: String, count: usize, open: bool, depth: f32, at: (usize, Option<usize>)| -> Element<'static, Message> {
            // the arrow unfolds the branch, its row selects what is in it
            let does = if open { l.text("Inklappen", "Collapse") } else { l.text("Uitklappen", "Expand") };
            let node = Node::new(Role::Button, format!("{does}: {label}")).expanded(open);
            let arrow = w::icon_button_with(look, if open { FOLDED_OUT } else { FOLDED_IN }, 20.0, false, node, Some(press(TreeMessage::Toggle(at.0, at.1))));
            let face = if at.1.is_none() { FONT_BOLD } else { crate::app::FONT };
            let words = row![text(label.clone()).size(look.text.body).font(face).color(p.text).width(Fill).wrapping(Wrapping::WordOrGlyph), text(count.to_string()).size(look.text.label).color(p.text_secondary)].spacing(6).align_y(Center);
            let name = w::content_row(look, &label, words, false, Some(press(TreeMessage::Select(at.0, at.1))));
            container(row![arrow, name].align_y(Center)).padding(Padding { left: depth, ..Padding::ZERO }).width(Fill).into()
        };
        let under_kind = match state.by {
            TreeBy::Model => TreeBy::Level,
            _ => TreeBy::Class,
        };
        let mut rows: Column<'static, Message> = Column::new().spacing(1);
        for (t, branch) in tree.iter().enumerate() {
            let open = found || state.open.contains(&(branch.name.clone(), None));
            rows = rows.push(line(if branch.name.is_empty() { none(state.by).to_string() } else { branch.name.clone() }, branch.count(), open, 0.0, (t, None)));
            if !open {
                continue;
            }
            for (u, (name, leaves)) in branch.under.iter().enumerate() {
                let open = found || state.open.contains(&(branch.name.clone(), Some(name.clone())));
                rows = rows.push(line(if name.is_empty() { none(under_kind).to_string() } else { name.clone() }, leaves.len(), open, 14.0, (t, Some(u))));
                if !open {
                    continue;
                }
                for leaf in leaves.iter().take(LISTED) {
                    let on = self.sel.contains(Pickable::Element(leaf.id));
                    let one = w::list_row(look, &leaf.name, on, Some(press(TreeMessage::Element(leaf.id))));
                    rows = rows.push(container(one).padding(Padding { left: 44.0, ..Padding::ZERO }).width(Fill));
                }
                if leaves.len() > LISTED {
                    let more = l.text("… en nog {n}: zoek op naam", "… and {n} more: find them by name").replace("{n}", &(leaves.len() - LISTED).to_string());
                    rows = rows.push(container(w::note(look, &more)).padding(Padding { left: 50.0, ..Padding::ZERO }));
                }
            }
        }
        let id = iced::widget::Id::new("explorer-elements");
        let list = scrollable(rows.padding(Padding { right: 4.0, bottom: 8.0, ..Padding::ZERO })).id(id.clone()).height(Fill).spacing(4);
        body.push(crate::swipe::swipe(id, false, list)).into()
    }
}
