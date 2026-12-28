//! The drawing template of a view: what it shows and how that is drawn, set once for every
//! drawing of its kind (`bim_library::template`).
//!
//! - A floor plan, a section or an elevation names a template (`template` in its presentation).
//!   The template builds on others, each saying only what is different: general, a discipline or
//!   fabrication, a trade, a drawing.
//! - **What shows**: the layers of the view start as the template says; a switch in the view's
//!   own Layers tab stands over it. A rule that takes only some elements of a class (by type,
//!   code or property) shows or leaves out those.
//! - **How**: the pens of what is cut and seen, a colour, hatched or not, or faint, each where
//!   the template says it; the view's own line weights stand over the template's.
//! - **How much**: a template of outlines alone draws what is cut in one tone, without a line
//!   between what touches; one of one hatch gives an element of several materials that of its
//!   main one; a rule says that of its own elements, and the view stands over both. Whether dimensions and levels are written is said by the uppermost
//!   template for one kind of drawing; the view's own switches stand over it.
//! - A template for one kind of drawing gives the view that kind and its scale when it is picked.
//!
//! A change of a template changes every view that follows it.

use crate::app::App;
use crate::drawing::Ink;
use crate::hatching::Look as Drawn;
use bim_library::annotate::{Described, Filter};
use bim_library::template::{layered_look, ViewTemplate};
use bim_library::Lang;
use std::collections::HashMap;

/// Whether a filter asks more of an element than its class.
fn by_more_than_class(filter: &Filter) -> bool {
    !filter.codes.is_empty() || filter.type_contains.is_some() || filter.property.is_some()
}

/// The class of what layer `name` holds: "house.ifc / IfcCurtainWall › IfcPlate" holds plates.
pub(crate) fn class_of(name: &str) -> &str {
    let own = name.rsplit(" / ").next().unwrap_or(name);
    crate::app::layer_group(own).1
}

impl App {
    /// The key of the drawing template view `path` follows.
    pub fn view_template_of(&self, path: &str) -> Option<&str> {
        self.document.view_presentation(path)["template"].as_str()
    }

    /// The templates view `path` is drawn by, the uppermost first; empty without one.
    pub(crate) fn view_pile(&self, path: &str) -> Vec<&ViewTemplate> {
        self.view_template_of(path).map_or(Vec::new(), |key| self.library.template_pile(key))
    }

    /// The level of detail the template of view `path` asks for; `None` where it says nothing.
    pub fn template_detail(&self, path: &str) -> Option<bim_library::template::Detail> {
        self.view_pile(path).iter().find_map(|t| t.otherwise.detail)
    }

    /// How much of an element view `path` shows: as it says itself, else as its template does.
    pub fn view_detail(&self, path: &str) -> Option<bim_library::template::Detail> {
        crate::drawing::view_look::detail(self.document.view_presentation(path)).or_else(|| self.template_detail(path))
    }

    /// The level of detail view `path` shows the elements of `class` at: as it says itself, of that
    /// class or of all, else as its template does, else as the project does.
    pub fn class_level(&self, path: &str, class: &str) -> bim_library::detail::Detail {
        use crate::drawing::view_look::{detail, ClassLook};
        let shown = self.document.view_presentation(path);
        let own = ClassLook::all(shown).get(class).and_then(|look| look.detail).or_else(|| detail(shown));
        let by_template = || layered_look(&self.view_pile(path), &Described { class: class.to_string(), ..Described::default() }).detail;
        own.or_else(by_template).map_or_else(|| self.library.shown_detail(), |d| d.level())
    }

    /// Writes with view `path` whether its template has dimensions and levels.
    fn template_writes(&mut self, path: &str) {
        let says = self.view_pile(path).into_iter().find(|t| !t.kind.is_empty()).map(|t| (t.dimensions, t.levels));
        let mut all = self.document.view_presentation(path).clone();
        let key = crate::drawing::view_look::BY_TEMPLATE;
        if says.is_none() && all[key].is_null() {
            return;
        }
        if let Some(all) = all.as_object_mut() {
            match says {
                Some((dimensions, levels)) => drop(all.insert(key.into(), serde_json::json!({"dimensions": dimensions, "levels": levels}))),
                None => drop(all.remove(key)),
            }
        }
        self.document.set_view_presentation(path, all);
    }

    /// Whether the template of view `path` shows layer `name`; `None` without a template, or
    /// when it says nothing of it.
    pub fn template_shows(&self, path: &str, name: &str) -> Option<bool> {
        Self::pile_shows(&self.view_pile(path), name)
    }

    /// Whether the templates `pile`, the uppermost first, show layer `name`; `None` when they
    /// say nothing of it.
    pub(crate) fn pile_shows(pile: &[&ViewTemplate], name: &str) -> Option<bool> {
        let class = class_of(name);
        for template in pile {
            for rule in &template.rules {
                let filter = &rule.filter;
                if !filter.classes.is_empty() && !filter.classes.iter().any(|c| c.eq_ignore_ascii_case(class)) {
                    continue;
                }
                // a rule for some elements of the class: the layer is on when it shows them, and
                // the others are left out one by one
                if by_more_than_class(filter) {
                    if !rule.look.hidden {
                        return Some(true);
                    }
                    continue;
                }
                return Some(!rule.look.hidden);
            }
            if template.otherwise.hidden {
                return Some(false);
            }
        }
        None
    }

    /// How the template of view `path` draws the elements of the model otherwise than the view
    /// draws by itself, and which it leaves out though their layer is on.
    pub(crate) fn template_looks(&self, path: &str, scale: f64) -> (HashMap<u64, Drawn>, Vec<u64>) {
        let pile = self.view_pile(path);
        let Some(model) = self.model.as_ref().filter(|_| !pile.is_empty()) else { return Default::default() };
        let own = crate::drawing::view_look::detail(self.document.view_presentation(path));
        let as_view = self.view_detail(path).map_or_else(Default::default, Into::into);
        self.pile_looks(&pile, model, scale, self.view_rules_at(path, scale).hatched, own, as_view)
    }

    /// [`App::template_looks`] of the elements of `model` by the templates `pile`, the uppermost
    /// first, in a drawing at 1 : `scale` that is `hatched` or not. `own`: how much the view says
    /// itself it shows of an element, over what a rule says; `as_view`: how much it shows.
    pub(crate) fn pile_looks(&self, pile: &[&ViewTemplate], model: &crate::model::Model, scale: f64, hatched: bool, own: Option<bim_library::template::Detail>, as_view: crate::hatching::Whole) -> (HashMap<u64, Drawn>, Vec<u64>) {
        let (mut looks, mut out) = (HashMap::new(), Vec::new());
        let deep = pile.iter().flat_map(|t| &t.rules).any(|rule| by_more_than_class(&rule.filter));
        let own = own.is_some();
        let width = |key: &Option<String>| key.as_deref().and_then(|key| self.standard.pen(key)).map(|pen| pen.width_at(scale as u32) as f32);
        let drawn = |described: &Described| {
            let look = layered_look(pile, described);
            let ink = |pen: &Option<String>| Ink { color: look.colour, width: width(pen) };
            let drawn = Drawn { halftone: look.faint, color: look.colour, no_pattern: hatched && look.hatched == Some(false), cut_line: ink(&look.cut), seen_line: ink(&look.beyond), whole: look.detail.filter(|_| !own).map(Into::into).filter(|whole| *whole != as_view), ..Drawn::default() };
            (look.hidden, drawn)
        };
        for layer in &model.layers {
            let class = class_of(&layer.name);
            // (a layer that is off as a whole takes nothing else with it: a wall whose bars are left
            // out is still a wall)
            let on = Self::pile_shows(pile, &layer.name) != Some(false);
            let whole = (!deep).then(|| drawn(&Described { class: class.to_string(), ..Described::default() }));
            for &(id, _, _) in &layer.elements {
                let (hidden, look) = whole.clone().unwrap_or_else(|| {
                    let props = model.element_props(id);
                    let of = |keys: &[&str]| keys.iter().find_map(|key| props.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))).map(|(_, v)| v.clone()).unwrap_or_default();
                    drawn(&Described { class: class.to_string(), name: of(&["Name"]), type_name: of(&["Type", "ObjectType"]), code: of(&["NL-SfB", "Code"]), props })
                });
                if hidden && deep && on {
                    out.push(id);
                }
                // (an element on two layers is drawn as on its own one, the first)
                if !look.is_empty() {
                    looks.entry(id).or_insert(look);
                }
            }
        }
        (looks, out)
    }

    /// The templates view `path` can follow, by key with what they are called: those for every
    /// kind of drawing and those of a kind it can be, each after the names of those it builds on.
    pub fn view_template_choices(&self, path: &str, lang: Lang) -> Vec<(String, String)> {
        let kinds: Vec<&str> = self.view_kinds(path).iter().map(|kind| kind.key.as_str()).collect();
        self.template_choices(lang).into_iter().filter(|(key, _)| self.library.template_known(key).is_some_and(|t| t.kind.is_empty() || kinds.contains(&t.kind.as_str()))).collect()
    }

    /// Every template there is, those of the project and those every project has, as a tree is
    /// read: each after the one it builds on.
    pub fn template_choices(&self, lang: Lang) -> Vec<(String, String)> {
        let starter = bim_library::template::starter();
        let own = self.library.view_templates.iter();
        let all: Vec<&ViewTemplate> = own.chain(starter.iter().filter(|t| self.library.view_template(&t.key).is_none())).collect();
        let place = |key: &str| all.iter().position(|t| t.key == key).unwrap_or(all.len());
        let mut out: Vec<(Vec<usize>, String, String)> = all
            .iter()
            .map(|t| {
                let mut pile = self.library.template_pile(&t.key);
                pile.reverse();
                let at = pile.iter().map(|p| place(&p.key)).collect();
                // (all build on the general one: it is not said each time)
                let named: Vec<&str> = pile.iter().enumerate().filter(|(i, p)| *i > 0 || pile.len() == 1 || p.key != "general").map(|(_, p)| p.name(lang)).collect();
                (at, t.key.clone(), named.join(" › "))
            })
            .collect();
        out.sort();
        out.into_iter().map(|(_, key, name)| (key, name)).collect()
    }

    /// View `path` follows template `key` from now on, or none. The kind of drawing and the scale
    /// the template is for are given to the view. False when there is no such view or template.
    pub fn set_view_template(&mut self, path: &str, key: Option<&str>) -> bool {
        if self.view_sort(path).is_none() || key.is_some_and(|key| self.library.template_known(key).is_none()) {
            return false;
        }
        self.follow_template(path, key);
        let kinds: Vec<String> = self.view_kinds(path).iter().map(|kind| kind.key.clone()).collect();
        let pile = self.view_pile(path);
        let kind = pile.iter().find(|t| kinds.contains(&t.kind)).map(|t| t.kind.clone());
        let scale = pile.iter().find(|t| t.scale > 0).map(|t| t.scale);
        if let Some(kind) = kind {
            self.document.set_view_drawing(path, Some(kind));
        }
        if let Some(scale) = scale {
            self.document.set_view_scale(path, f64::from(scale));
        }
        self.refresh_discipline(path);
        // (the components it draws objects by go with its level of detail)
        self.tag_plans();
        true
    }

    /// Writes with view `path` which template it follows, and leaves its scale and kind.
    pub(crate) fn follow_template(&mut self, path: &str, key: Option<&str>) {
        let mut all = self.document.view_presentation(path).clone();
        if !all.is_object() {
            all = serde_json::json!({});
        }
        match (key, all.as_object_mut()) {
            (Some(key), Some(all)) => drop(all.insert("template".into(), key.into())),
            (None, Some(all)) => drop(all.remove("template")),
            _ => {}
        }
        self.document.set_view_presentation(path, all);
        self.template_writes(path);
    }

    /// A template was changed: the views that follow one are drawn again.
    pub fn templates_changed(&mut self) {
        let views: Vec<String> = self.document.plans().iter().map(|v| v.path.clone()).chain(self.document.sections().iter().map(|v| v.path.clone())).collect();
        for path in views {
            if self.view_template_of(&path).is_some() {
                self.template_writes(&path);
                self.refresh_discipline(&path);
            }
        }
        self.tag_plans();
    }

    /// The group or assembly view `path` is a drawing of (see `assembly_drawing`): as it says
    /// itself, else, for one made before views said it, as its name begins with the group's.
    pub fn assembly_of_view(&self, path: &str) -> Option<u64> {
        let groups = self.modeller.model.groups();
        if let Some(id) = self.document.view_presentation(path)["assembly"].as_u64() {
            return groups.iter().any(|g| g.id == id).then_some(id);
        }
        let name = self.document.view_name(path)?;
        groups.iter().find(|g| name.strip_prefix(&group_title(g)).is_some_and(|rest| rest.starts_with(" · "))).map(|g| g.id)
    }

    /// Whether view `path` is a drawing the workshop makes an element from: it stands on its sheet
    /// and not between the floor plans.
    pub fn is_workshop_view(&self, path: &str) -> bool {
        matches!(self.document.view_presentation(path)["schedule"]["of"].as_str(), Some("element" | "timber" | "sheets" | "base" | "totals" | "cover"))
    }

    /// The group or assembly sheet `path` is a drawing of: the one all its views are of.
    pub fn assembly_of_sheet(&self, path: &str) -> Option<u64> {
        let sheet = self.document.sheet(path)?;
        let first = self.assembly_of_view(&sheet.views.first()?.plan)?;
        sheet.views.iter().all(|v| self.assembly_of_view(&v.plan) == Some(first)).then_some(first)
    }

    /// The groups and assemblies that have drawings, each with its title, its views (by path and
    /// name) and its sheets (by path and title).
    pub fn assembly_drawings(&self) -> Vec<AssemblyDrawings> {
        let d = &self.document;
        let views: Vec<(String, String)> = d.plans().iter().map(|v| (v.path.clone(), v.name.clone())).chain(d.sections().iter().map(|v| (v.path.clone(), v.name.clone()))).collect();
        let mut out: Vec<AssemblyDrawings> = Vec::new();
        for g in self.modeller.model.groups() {
            let views: Vec<_> = views.iter().filter(|(path, _)| self.assembly_of_view(path) == Some(g.id)).cloned().collect();
            let sheets: Vec<_> = d.sheets().iter().filter(|s| self.assembly_of_sheet(&s.path) == Some(g.id)).map(|s| (s.path.clone(), format!("{}  {}", s.number, s.name))).collect();
            if !views.is_empty() || !sheets.is_empty() {
                out.push(AssemblyDrawings { group: g.id, title: group_title(g), views, sheets });
            }
        }
        out
    }
}

/// The drawings of one group or assembly.
#[derive(Debug, Clone, PartialEq)]
pub struct AssemblyDrawings {
    pub group: u64,
    pub title: String,
    pub views: Vec<(String, String)>,
    pub sheets: Vec<(String, String)>,
}

/// What the drawings of a group are named after: its mark and its name.
pub(crate) fn group_title(group: &bim_core::Group) -> String {
    match &group.mark {
        Some(mark) => format!("{mark} {}", group.name),
        None => group.name.clone(),
    }
}
