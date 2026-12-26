//! The model explorer of the Modeller: the modelled project as a tree, above the properties in
//! the right pane, as in the reference modeller.
//!
//! - **Project**
//!   - **Storeys**, from the lowest, each with its elevation; a click opens its floor plan. Under a
//!     storey each kind of element on it with its count, under a kind each element by its name; a
//!     click on an element selects it.
//!   - **No level**: the elements that have none, by kind, only when there are such.
//!   - **Grid lines**, each with its length; a click picks it.
//!   - **Types**: each type the elements use, with how many use it; a click selects them.
//!   - **Design options**, the base first, and **Variants**, the base alone first: a click edits
//!     an option or shows a variant (see `options`).
//!   - **Views and sheets**, by kind: floor plans, sections, elevations, 3D views (the model itself
//!     first) and sheets; the drawings of an assembly stand apart, under **Assemblies**, each
//!     with its sheets and its views. A click opens one.
//!
//! A branch shows what it holds while it is open, at most [`MOST`] rows, then a row "More" with how
//! many more there are, which selects them.
//! The tree is worked out from the project each time it is drawn, so it is never behind; which
//! branches are open is kept, and selecting an element opens the branches that hold it.

use crate::ext::modeller::*;
use super::browser::{class_label, BrowserMessage, CLASSES};
use crate::app::{App, Message, FONT_BOLD};
use crate::selection::Pickable;
use crate::theme::Palette;
use bim_core::{Element, ElementId, ProfileDef, Shape};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use iced::widget::{container, row, scrollable, text, Column, Space};
use iced::{Center, Element as Widget, Fill, Padding};
use openaec_ui::Language;
use std::sync::Arc;

/// A branch lists at most this many rows, then how many more there are.
pub const MOST: usize = 400;

/// A row of the explorer.
#[derive(Debug, Clone, PartialEq)]
pub struct ExplorerRow {
    /// How deep in the tree (the project is 0).
    pub depth: u8,
    /// The key that opens and closes it (a branch), else empty.
    pub key: String,
    pub label: String,
    /// What stands beside the label: a level's elevation, a grid line's length.
    pub beside: String,
    /// How many it holds (a branch), or for a type how many use it.
    pub count: Option<usize>,
    /// Open or closed (a branch); `None`: no branch.
    pub open: Option<bool>,
    /// It is the element selected, or the grid line picked.
    pub picked: bool,
    pub on_click: ExplorerMessage,
}

pub use crate::app::kinds::modeller::explorer::ExplorerMessage;

/// The kinds the tree lists: the building components (a connection has no body and is listed by
/// the elements it joins).
fn listed(class: &str) -> bool {
    !matches!(class, "IfcElementAssembly" | "IfcRelConnectsElements")
}

/// The branch a kind of element hangs under, by its parent's key.
fn kind_key(parent: &str, class: &str) -> String {
    format!("{parent}/{class}")
}

#[easy_ext::ext(ExplorerExt)]
pub impl App {
    /// The key of the branch that holds element `e`'s kind: its level's, or that of no level.
    fn level_key(&self, e: &Element) -> String {
        match e.level.as_deref().filter(|p| self.document.level(p).is_some()) {
            Some(path) => format!("level:{path}"),
            None => "nolevel".to_string(),
        }
    }

    /// The modelled elements selected.
    fn explorer_picked(&self) -> std::collections::HashSet<ElementId> {
        self.selected_modelled().into_iter().collect()
    }

    /// The name of the type element `e` uses, in the interface language; `None` without one.
    fn type_name(&self, e: &Element, l: Language) -> Option<String> {
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        match &e.shape {
            Shape::Planar(p) => p.build_up.as_ref().map(|b| self.library.name(&b.id, lang).unwrap_or_else(|| b.id.clone())),
            Shape::System(s) => s.system_type.as_ref().map(|t| self.library.system_name(&t.id, lang).unwrap_or_else(|| t.id.clone())),
            Shape::Linear(m) => match &m.profile {
                ProfileDef::Catalogue { designation, .. } => Some(designation.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The rows of a parent's kinds and their elements (`depth` the kinds'), for `elements`.
    fn kind_rows(&self, rows: &mut Vec<ExplorerRow>, parent: &str, depth: u8, elements: &[&Element], picked: &std::collections::HashSet<ElementId>, l: Language) {
        for class in CLASSES.iter().copied().filter(|c| listed(c)) {
            let of_kind: Vec<&&Element> = elements.iter().filter(|e| e.class() == class).collect();
            if of_kind.is_empty() {
                continue;
            }
            let key = kind_key(parent, class);
            let open = self.modeller.explorer_open.contains(&key);
            rows.push(ExplorerRow { depth, key: key.clone(), label: class_label(class, l).to_string(), beside: String::new(), count: Some(of_kind.len()), open: Some(open), picked: false, on_click: ExplorerMessage::Toggle(key) });
            if !open {
                continue;
            }
            for e in of_kind.iter().take(MOST) {
                rows.push(ExplorerRow { depth: depth + 1, key: String::new(), label: e.name.clone(), beside: String::new(), count: None, open: None, picked: picked.contains(&e.id), on_click: ExplorerMessage::Select(vec![e.id]) });
                // its area reinforcement, each an object of its own
                for (k, area) in e.bar_areas.iter().enumerate() {
                    let on = self.modeller.area_on == Some((e.id, k)) && self.picked_area().is_some();
                    rows.push(ExplorerRow { depth: depth + 2, key: String::new(), label: area.name.clone(), beside: crate::bar_areas::area_text(area, l.text("o", "b"), l.text("b", "t")), count: None, open: None, picked: on, on_click: ExplorerMessage::Area(e.id, k) });
                }
            }
            if of_kind.len() > MOST {
                let rest: Vec<ElementId> = of_kind.iter().skip(MOST).map(|e| e.id).collect();
                rows.push(ExplorerRow { depth: depth + 1, key: String::new(), label: l.text("Meer", "More").to_string(), beside: String::new(), count: Some(rest.len()), open: None, picked: false, on_click: ExplorerMessage::Select(rest) });
            }
        }
    }

    /// The rows of the explorer as it stands: the branches that are open show what they hold.
    fn explorer_rows(&self, l: Language) -> Vec<ExplorerRow> {
        let open = |key: &str| self.modeller.explorer_open.contains(key);
        let branch = |depth: u8, key: &str, label: &str, count: usize| ExplorerRow {
            depth,
            key: key.to_string(),
            label: label.to_string(),
            beside: String::new(),
            count: Some(count),
            open: Some(open(key)),
            picked: false,
            on_click: ExplorerMessage::Toggle(key.to_string()),
        };
        let picked = self.explorer_picked();
        let elements: Vec<&Element> = self.modeller.model.iter().filter(|e| listed(e.class())).collect();
        let levels = self.document.levels();
        // what stands on each level (by its path), and on none there is
        let mut on_level: std::collections::HashMap<&str, Vec<&Element>> = levels.iter().map(|level| (level.path.as_str(), Vec::new())).collect();
        let mut loose: Vec<&Element> = Vec::new();
        for e in &elements {
            e.level.as_deref().and_then(|path| on_level.get_mut(path)).unwrap_or(&mut loose).push(*e);
        }
        let project_picked = self.modeller.options_ui.shown && self.selected.is_none() && self.picked_grid.is_none();
        let mut rows = vec![ExplorerRow { depth: 0, key: "project".into(), label: l.text("Project", "Project").into(), beside: String::new(), count: None, open: Some(true), picked: project_picked, on_click: ExplorerMessage::Project }];

        // the storeys, from the lowest, with what stands on them
        rows.push(branch(1, "storeys", l.text("Bouwlagen", "Storeys"), levels.len()));
        if open("storeys") {
            for level in levels {
                let key = format!("level:{}", level.path);
                let on = on_level.get(level.path.as_str()).map_or(&[][..], |on| &on[..]);
                rows.push(ExplorerRow {
                    depth: 2,
                    key: key.clone(),
                    label: level.name.clone(),
                    beside: format!("{:+.3} m", level.elevation),
                    count: Some(on.len()),
                    open: Some(open(&key)),
                    picked: false,
                    on_click: ExplorerMessage::Level(Arc::from(level.path.as_str())),
                });
                if open(&key) {
                    self.kind_rows(&mut rows, &key, 3, on, &picked, l);
                }
            }
        }
        // what stands on no level
        if !loose.is_empty() {
            rows.push(branch(1, "nolevel", l.text("Zonder niveau", "No level"), loose.len()));
            if open("nolevel") {
                self.kind_rows(&mut rows, "nolevel", 2, &loose, &picked, l);
            }
        }
        // the grid lines
        let grids = self.modeller.model.grids();
        rows.push(branch(1, "grids", l.text("Stramienen", "Grid lines"), grids.len()));
        if open("grids") {
            let picked_grids = self.picked_modelled_grids();
            // as they are counted: 2 before 10
            let mut named: Vec<_> = grids.iter().enumerate().collect();
            named.sort_by_key(|(_, g)| counted(&g.name));
            for (i, g) in named.into_iter().take(MOST) {
                rows.push(ExplorerRow { depth: 2, key: String::new(), label: g.name.clone(), beside: if g.locked { format!("{:.3} m · {}", (g.end - g.start).length(), l.text("Vergrendeld", "Locked")) } else { crate::document::metres_text((g.end - g.start).length(), 3) }, count: None, open: None, picked: picked_grids.contains(&i), on_click: ExplorerMessage::Grid(i) });
            }
        }
        // the systems of the building services, and the runs that are of none
        let systems = &self.modeller.systems;
        let served: Vec<ElementId> = elements.iter().filter(|e| e.linear_kind().is_some_and(bim_core::LinearKind::is_service)).map(|e| e.id).collect();
        if !served.is_empty() {
            rows.push(branch(1, "systems", l.text("Installatiesystemen", "Service systems"), systems.len()));
            if open("systems") {
                for (k, (service, members)) in systems.iter().enumerate().take(MOST) {
                    let label = crate::services::ModellerServicesExt::system_label(self, k, l);
                    let kind = crate::placement::service_label(*service, l);
                    let beside = if label.starts_with(kind) { members.len().to_string() } else { format!("{kind} · {}", members.len()) };
                    let picked = !members.is_empty() && members.iter().all(|id| picked.contains(id));
                    rows.push(ExplorerRow { depth: 2, key: String::new(), label, beside, count: None, open: None, picked, on_click: ExplorerMessage::Select(members.clone()) });
                }
                let loose: Vec<ElementId> = served.into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.service.is_none())).collect();
                if !loose.is_empty() {
                    rows.push(ExplorerRow { depth: 2, key: String::new(), label: l.text("Zonder systeem", "Of no system").to_string(), beside: loose.len().to_string(), count: None, open: None, picked: false, on_click: ExplorerMessage::Select(loose) });
                }
            }
        }
        // the groups and assemblies: a row each, with its mark and how many elements it has
        let groups = self.modeller.model.groups();
        if !groups.is_empty() {
            rows.push(branch(1, "groups", l.text("Groepen", "Groups"), groups.len()));
            if open("groups") {
                let mine = crate::groups::GroupsExt::selected_group(self);
                for g in groups.iter().take(MOST) {
                    let beside = match &g.mark {
                        Some(mark) => format!("{mark} · {}", g.members.len()),
                        None => g.members.len().to_string(),
                    };
                    rows.push(ExplorerRow { depth: 2, key: String::new(), label: g.name.clone(), beside, count: None, open: None, picked: mine == Some(g.id), on_click: ExplorerMessage::Select(g.members.clone()) });
                }
            }
        }
        // the numberings kept with the project
        let rules = self.modeller.model.numberings();
        if !rules.is_empty() {
            rows.push(branch(1, "numberings", l.text("Nummeringen", "Numberings"), rules.len()));
            if open("numberings") {
                let mine = self.modeller.numbering.as_ref().and_then(|ui| ui.saved.as_deref());
                for rule in rules.iter().take(MOST) {
                    let message = crate::app::kinds::modeller::numbering::NumberingMessage::Open(Some(rule.name.clone()));
                    rows.push(ExplorerRow { depth: 2, key: String::new(), label: rule.name.clone(), beside: String::new(), count: None, open: None, picked: mine == Some(rule.name.as_str()), on_click: ExplorerMessage::Numbering(message) });
                }
            }
        }
        // the types the elements use, by name
        // (a build-up's name follows from all those of its role: they are named once a role,
        // not once an element, or a large model would take its time at every frame)
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let mut named: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
        let mut roles = Vec::new();
        // (those made of one type together first: named once a type too)
        let mut used: Vec<(&Element, Vec<ElementId>)> = Vec::new();
        let mut first: std::collections::HashMap<(u8, &str), usize> = std::collections::HashMap::new();
        for e in &elements {
            let of = match &e.shape {
                Shape::Planar(p) => p.build_up.as_ref().map(|b| (0, b.id.as_str())),
                Shape::System(s) => s.system_type.as_ref().map(|t| (1, t.id.as_str())),
                Shape::Linear(bim_core::LinearDef { profile: ProfileDef::Catalogue { designation, .. }, .. }) => Some((2, designation.as_str())),
                _ => None,
            };
            let Some(of) = of else { continue };
            let k = *first.entry(of).or_insert_with(|| {
                used.push((*e, Vec::new()));
                used.len() - 1
            });
            used[k].1.push(e.id);
        }
        let mut types: Vec<(String, Vec<ElementId>)> = Vec::new();
        let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (e, ids) in used {
            let name = match &e.shape {
                Shape::Planar(bim_core::PlanarDef { build_up: Some(b), .. }) => {
                    if !named.contains_key(b.id.as_str()) {
                        if let Some(role) = self.library.buildup(&b.id).map(|b| b.role).filter(|role| !roles.contains(role)) {
                            roles.push(role);
                            named.extend(self.library.names(role, lang));
                        }
                    }
                    Some(named.get(b.id.as_str()).cloned().unwrap_or_else(|| b.id.clone()))
                }
                _ => self.type_name(e, l),
            };
            if let Some(name) = name {
                match at.get(&name) {
                    // (two types of one name are one row)
                    Some(&i) => {
                        types[i].1.extend(ids);
                        types[i].1.sort_unstable();
                    }
                    None => {
                        at.insert(name.clone(), types.len());
                        types.push((name, ids));
                    }
                }
            }
        }
        // File ids and authored ids have different scopes. Read each source once
        // per scene, including the current state of any replacements and undo.
        let mut cache = self.modeller.source_groups.borrow_mut();
        let mut source_count = 0;
        if let Some(scene) = self.model.as_ref() {
            if cache.as_ref().is_none_or(|(id, _)| *id != scene.id) {
                let mut groups = std::collections::BTreeMap::new();
                for &id in scene.props.keys() {
                    let owner = scene.element_key(id).model;
                    if self.modeller.shown.is_some_and(|shown| self.models.get(owner as usize).is_some_and(|m| m.model.id == shown)) {
                        continue;
                    }
                    if let Some(t) = crate::scene::members::SourceType::read(&scene.element_props(id)) {
                        groups.entry((t.name, t.category, t.family, t.symbol, owner)).or_insert_with(Vec::new).push(id);
                    }
                }
                let rows = groups.into_iter().map(|((name, _, _, _, _), mut ids)| {
                    ids.sort_unstable();
                    (name, Arc::from(ids))
                }).collect();
                *cache = Some((scene.id, rows));
            }
            source_count = cache.as_ref().map_or(0, |(_, rows)| rows.len());
        } else {
            *cache = None;
        }
        rows.push(branch(1, "types", l.text("Types", "Types"), types.len() + source_count));
        if open("types") {
            for (name, ids) in types.into_iter().take(MOST) {
                rows.push(ExplorerRow { depth: 2, key: String::new(), label: name, beside: String::new(), count: Some(ids.len()), open: None, picked: false, on_click: ExplorerMessage::Select(ids) });
            }
            if let Some((scene, groups)) = cache.as_ref() {
                for (i, (name, ids)) in groups.iter().take(MOST).enumerate() {
                    let key = format!("source:{scene}:{i}");
                    let expanded = open(&key);
                    let selected = |id| self.sel.contains(Pickable::Element(id));
                    let select = |ids| ExplorerMessage::SourceElements { scene: *scene, ids };
                    rows.push(ExplorerRow {
                        depth: 2, key, label: name.clone(), beside: String::new(), count: Some(ids.len()),
                        open: (ids.len() > 1).then_some(expanded), picked: ids.iter().any(|id| selected(*id)),
                        on_click: select(ids.clone()),
                    });
                    if expanded {
                        for &id in ids.iter().take(MOST) {
                            let number = self.model.as_ref().and_then(|m| m.element_props(id).into_iter()
                                .find(|(k, _)| k == "id").map(|(_, v)| v)).unwrap_or_else(|| id.to_string());
                            rows.push(ExplorerRow {
                                depth: 3, key: String::new(), label: format!("#{number}"), beside: String::new(),
                                count: None, open: None, picked: selected(id), on_click: select(Arc::from([id])),
                            });
                        }
                    }
                }
            }
        }
        // the design options and the variants
        self.options_rows(&mut rows, l);
        // the views and the sheets
        use crate::document::SectionKind;
        let d = &self.document;
        let shown = |path: &str| self.active_plan.as_deref() == Some(path) && self.active_doc_sheet.is_none();
        let view = |depth: u8, path: &str, name: &str| ExplorerRow { depth, key: String::new(), label: name.to_string(), beside: String::new(), count: None, open: None, picked: shown(path), on_click: ExplorerMessage::View(Arc::from(path)) };
        let sheet = |depth: u8, path: &str, name: String| ExplorerRow { depth, key: String::new(), label: name, beside: String::new(), count: None, open: None, picked: self.active_doc_sheet.as_deref() == Some(path), on_click: ExplorerMessage::Sheet(Arc::from(path)) };
        let of_model = |path: &str| self.assembly_of_view(path).is_none() && !self.is_workshop_view(path);
        let plans: Vec<_> = d.plans().iter().filter(|v| of_model(&v.path)).map(|v| view(3, &v.path, &v.name)).collect();
        let sections = |kind: SectionKind| -> Vec<_> { d.sections().iter().filter(|v| v.kind == kind && of_model(&v.path)).map(|v| view(3, &v.path, &v.name)).collect() };
        // the model in 3D is always there, before the 3D views that were kept
        let model = ExplorerRow { depth: 3, key: String::new(), label: l.text("Model in 3D", "Model in 3D").to_string(), beside: String::new(), count: None, open: None, picked: self.active_plan.is_none() && self.active_doc_sheet.is_none(), on_click: ExplorerMessage::Model3d };
        let views_3d: Vec<_> = std::iter::once(model).chain(d.views_3d().iter().map(|v| view(3, &v.path, &v.name))).collect();
        let sheets: Vec<_> = d.sheets().iter().filter(|s| self.assembly_of_sheet(&s.path).is_none()).map(|s| sheet(3, &s.path, format!("{}  {}", s.number, s.name))).collect();
        let kinds = [
            ("views-plans", l.text("Plattegronden", "Floor plans"), plans),
            ("views-sections", l.text("Doorsneden", "Sections"), sections(SectionKind::Section)),
            ("views-elevations", l.text("Aanzichten", "Elevations"), sections(SectionKind::Elevation)),
            ("views-isometric", l.text("Isometrieën", "Isometric views"), sections(SectionKind::Isometric)),
            ("views-3d", l.text("3D-weergaven", "3D views"), views_3d),
            ("views-sheets", l.text("Tekenbladen", "Sheets"), sheets),
        ];
        rows.push(branch(1, "views", l.text("Weergaven en tekeningen", "Views and sheets"), kinds.iter().map(|(_, _, of)| of.len()).sum()));
        if open("views") {
            for (key, label, of) in kinds {
                rows.push(branch(2, key, label, of.len()));
                if open(key) {
                    rows.extend(of.into_iter().take(MOST));
                }
            }
        }
        // the drawings of the assemblies, apart from those of the model
        let assemblies = self.assembly_drawings();
        rows.push(branch(1, "assemblies", l.text("Assemblies", "Assemblies"), assemblies.len()));
        if open("assemblies") {
            for of in assemblies {
                let key = format!("assembly:{}", of.group);
                rows.push(branch(2, &key, &of.title, of.sheets.len() + of.views.len()));
                if open(&key) {
                    rows.extend(of.sheets.iter().map(|(path, name)| sheet(3, path, name.clone())));
                    rows.extend(of.views.iter().map(|(path, name)| view(3, path, name)));
                }
            }
        }
        rows
    }

    /// A message of the explorer.
    fn explorer_message(&mut self, message: ExplorerMessage) {
        match message {
            ExplorerMessage::Toggle(key) if key == "project" => {}
            ExplorerMessage::Toggle(key) => {
                if !self.modeller.explorer_open.remove(&key) {
                    self.modeller.explorer_open.insert(key);
                }
            }
            ExplorerMessage::Project => {
                // the project itself: no element, no grid line; its panel shows in the right pane
                self.sel.clear();
                self.selection_changed();
                self.modeller.options_ui.shown = true;
            }
            ExplorerMessage::Select(ids) => {
                self.modeller.area_on = None;
                self.select_elements(&ids);
            }
            ExplorerMessage::Area(id, k) => self.area_message(crate::app::kinds::modeller::rebar::AreaMessage::Pick(id, k), Language::Dutch),
            ExplorerMessage::SourceElements { scene, ids } => {
                if self.model.as_ref().is_some_and(|m| m.id == scene) {
                    self.pick_grid(None);
                    self.sel.extend(ids.iter().copied().map(Pickable::Element));
                    self.selection_changed();
                }
            }
            ExplorerMessage::Level(path) => self.browser_message(BrowserMessage::Level(path)),
            ExplorerMessage::Grid(i) => self.browser_message(BrowserMessage::Grid(i)),
            ExplorerMessage::View(path) => {
                let _ = self.update(Message::OpenPlan(path));
            }
            ExplorerMessage::Numbering(m) => crate::NumberingExt::numbering_message(self, m),
            ExplorerMessage::Model3d => {
                let _ = self.select_tab(0);
            }
            ExplorerMessage::Sheet(path) => {
                let _ = self.update(Message::OpenDocSheet(path));
            }
            ExplorerMessage::Options(message) => self.options_message(message),
            ExplorerMessage::Group(message) => {
                use crate::app::kinds::modeller::explorer::GroupMessage;
                use crate::groups::GroupsExt;
                match message {
                    GroupMessage::Typed { id, mark, text } => self.modeller.group_typing = Some((id, mark, text)),
                    GroupMessage::Done => {
                        if let Some((id, mark, text)) = self.modeller.group_typing.take() {
                            if mark { self.set_group_mark(id, &text) } else { self.rename_group(id, &text) }
                        }
                    }
                    GroupMessage::Assembly(id, on) => self.set_group_assembly(id, on),
                    GroupMessage::MoveOrigin(id) => self.move_group_origin(id),
                    GroupMessage::ResetOrigin(id) => self.set_group_origin(id, None),
                }
            }
        }
    }

    /// Selects modelled elements `ids` in place of the selection.
    fn select_elements(&mut self, ids: &[ElementId]) {
        let Some(scene) = self.model.clone() else { return };
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        self.pick_grid(None);
        for id in ids {
            if let Some(shown) = scene.element_with_key(crate::model::ElementKey { model: entry, source: id.0 }) {
                self.sel.toggle(Pickable::Element(shown));
            }
        }
        self.selection_changed();
    }

    /// The selection changed: in the Modeller the branches that hold the elements selected open,
    /// so their rows are seen.
    fn explorer_follow_selection_impl(&mut self) {
        if !self.modeller.in_modeller {
            return;
        }
        let keys: Vec<String> = self
            .selected_modelled()
            .into_iter()
            .filter_map(|id| self.modeller.model.get(id))
            .filter(|e| listed(e.class()))
            .flat_map(|e| {
                let parent = self.level_key(e);
                let top = if parent == "nolevel" { None } else { Some("storeys".to_string()) };
                top.into_iter().chain([kind_key(&parent, e.class()), parent])
            })
            .collect();
        self.modeller.explorer_open.extend(keys);
    }

    /// The explorer, drawn: a row per row of [`App::explorer_rows`], indented by its depth, a
    /// branch with its chevron to open or close it.
    fn model_explorer(&self, p: Palette, l: Language) -> Widget<'static, Message> {
        let mut list = Column::new().spacing(0);
        for r in self.explorer_rows(l) {
            let indent = Space::new().width(f32::from(r.depth) * 12.0);
            let chevron: Widget<'_, Message> = match r.open {
                Some(open) if r.depth > 0 => button(text(if open { "▾" } else { "▸" }).size(11).color(p.text_secondary))
                    .padding([1, 4])
                    .style(move |_, s| p.row_button(s))
                    .on_press(Message::Explorer(ExplorerMessage::Toggle(r.key.clone())))
                    .into(),
                _ => Space::new().width(17).into(),
            };
            let font = if r.depth <= 1 { FONT_BOLD } else { crate::app::FONT };
            let label = text(r.label.clone()).size(12).font(font).color(if r.picked { p.accent } else { p.text }).wrapping(Wrapping::WordOrGlyph).width(Fill);
            let beside = text(match r.count {
                Some(n) if r.beside.is_empty() => n.to_string(),
                _ => r.beside.clone(),
            })
            .size(11)
            .color(p.text_secondary);
            let picked = r.picked;
            let body = button(row![label, beside].spacing(6).align_y(Center))
                .padding([2, 6])
                .width(Fill)
                .style(move |_, s| if picked { p.ribbon_button(true, s) } else { p.row_button(s) })
                .on_press(Message::Explorer(r.on_click.clone()));
            list = list.push(row![indent, chevron, body].align_y(Center));
        }
        scrollable(container(list).padding(Padding { top: 2.0, right: 4.0, bottom: 6.0, left: 2.0 })).height(Fill).into()
    }
}

/// What a list of names is sorted by, so that 2 comes before 10: its stretches of digits as
/// numbers, before the letters.
fn counted(name: &str) -> Vec<(bool, u64, String)> {
    let mut found: Vec<(bool, u64, String)> = Vec::new();
    for c in name.chars() {
        match (c.to_digit(10), found.last_mut()) {
            (Some(d), Some((false, n, _))) => *n = n.saturating_mul(10).saturating_add(u64::from(d)),
            (Some(d), _) => found.push((false, u64::from(d), String::new())),
            (None, Some((true, _, text))) => text.push(c),
            (None, _) => found.push((true, 0, c.to_string())),
        }
    }
    found
}

#[cfg(test)]
mod counted_tests {
    #[test]
    fn names_are_listed_as_they_are_counted() {
        let mut names = vec!["10", "A", "2a", "1", "2", "B", "11"];
        names.sort_by_key(|n| super::counted(n));
        assert_eq!(names, ["1", "2", "2a", "10", "11", "A", "B"]);
    }
}
