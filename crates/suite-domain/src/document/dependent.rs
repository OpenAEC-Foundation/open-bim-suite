//! Dependent views: a large plan or section in parts. A dependent view shows what its main view
//! shows, with the same marks, texts and look; only its name and its crop are its own. What is
//! changed on one of them changes on all.

use super::{Document, PlanView, SectionView};
use serde_json::Value;

/// The key of a view's presentation that names its main view, by its path.
pub(super) const DEPENDENT: &str = "dependent";

/// Whether two views look the same, whatever main view either names.
fn looks_same(a: &Value, b: &Value) -> bool {
    let left = |v: &Value| v.as_object().map_or(0, |all| all.keys().filter(|k| *k != DEPENDENT).count());
    left(a) == left(b) && a.as_object().is_none_or(|all| all.iter().all(|(k, v)| k == DEPENDENT || b.get(k) == Some(v)))
}

/// What the kinds of view that can have dependents have in common.
trait Shared: Clone {
    fn path(&self) -> &str;
    fn shown(&self) -> &Value;
    fn shown_mut(&mut self) -> &mut Value;
    /// Whether what they share is alike.
    fn same(&self, other: &Self) -> bool;
    /// Whether the model is cut alike for them.
    fn cut_alike(&self, other: &Self) -> bool;
    /// This view, with everything it shares as `from` has it.
    fn follow(&mut self, from: &Self);
}

macro_rules! shared {
    ($view:ty, [$($cut:ident),*]) => {
        impl Shared for $view {
            fn path(&self) -> &str {
                &self.path
            }
            fn shown(&self) -> &Value {
                &self.presentation
            }
            fn shown_mut(&mut self) -> &mut Value {
                &mut self.presentation
            }
            fn same(&self, o: &Self) -> bool {
                self.cut_alike(o) && self.scale == o.scale && self.dimensions == o.dimensions && self.notes == o.notes && self.labels == o.labels
                    && self.lines == o.lines && self.line_types == o.line_types && self.shapes == o.shapes && self.fills == o.fills
                    && looks_same(&self.presentation, &o.presentation)
            }
            fn cut_alike(&self, o: &Self) -> bool {
                self.drawing == o.drawing && self.layers == o.layers && self.discipline == o.discipline && self.hidden == o.hidden $(&& self.$cut == o.$cut)*
            }
            fn follow(&mut self, from: &Self) {
                let main = self.presentation[DEPENDENT].take();
                *self = Self { path: std::mem::take(&mut self.path), name: std::mem::take(&mut self.name), crop: self.crop, ..from.clone() };
                if !main.is_null() {
                    self.presentation[DEPENDENT] = main;
                } else if let Some(all) = self.presentation.as_object_mut() {
                    all.remove(DEPENDENT);
                }
            }
        }
    };
}
shared!(PlanView, [level, kind, cut, depth, images, orthophoto, pile_symbols, pile_tag_marks, pile_offsets, corner_labels]);
shared!(SectionView, [kind, from, to, depth, ty]);

/// As last agreed between a main view and its dependents; no part of the file.
#[derive(Debug, Clone, Default)]
pub(super) struct Agreed {
    plans: Vec<PlanView>,
    sections: Vec<SectionView>,
}

/// Brings the views of `all` that belong together in line, by the one that is no longer as they
/// last `agreed`; gives the paths of those that changed, and whether they are cut otherwise.
fn agree<V: Shared>(all: &mut [V], agreed: &mut Vec<V>, changed: &mut Vec<(String, bool)>) {
    let main_of = |v: &V| v.shown()[DEPENDENT].as_str().map(str::to_string);
    let mut mains: Vec<String> = Vec::new();
    for i in 0..all.len() {
        let Some(main) = main_of(&all[i]) else { continue };
        if !all.iter().any(|v| v.path() == main && main_of(v).is_none()) {
            // its main view is gone: it stands on its own
            all[i].shown_mut().as_object_mut().map(|all| all.remove(DEPENDENT));
        } else if !mains.contains(&main) {
            mains.push(main);
        }
    }
    agreed.retain(|v| mains.iter().any(|m| m == v.path()));
    for main in mains {
        let of: Vec<usize> = (0..all.len()).filter(|&i| all[i].path() == main || main_of(&all[i]).as_deref() == Some(&main)).collect();
        let Some(&first) = of.iter().find(|&&i| all[i].path() == main) else { continue };
        let was = agreed.iter().position(|v| v.path() == main);
        let alike = of.iter().all(|&i| all[i].same(&all[first]));
        if alike && was.is_some_and(|k| agreed[k].same(&all[first])) {
            continue;
        }
        let from = was.and_then(|k| of.iter().copied().find(|&i| !all[i].same(&agreed[k]))).unwrap_or(first);
        let from = all[from].clone();
        for &i in of.iter().filter(|_| !alike) {
            if !all[i].same(&from) {
                changed.push((all[i].path().to_string(), !all[i].cut_alike(&from)));
                all[i].follow(&from);
            }
        }
        match was {
            Some(k) => agreed[k] = all[first].clone(),
            None => agreed.push(all[first].clone()),
        }
    }
}

impl Document {
    /// Makes a view that depends on view `path` (or on the main view of that), called after it
    /// with `word` and a number. Its path; `None` when `path` is no plan and no section.
    pub fn add_dependent_view(&mut self, path: &str, word: &str) -> Option<String> {
        let main = self.main_view(path).unwrap_or(path).to_string();
        let base = self.plan(&main).map(|p| &p.name).or_else(|| self.section(&main).map(|s| &s.name))?.clone();
        let name = bim_library::first_free(1, |n| format!("{base} - {word} {n}"), |name| self.view_name_taken(name, ""));
        let new = self.new_path("dependent", &name);
        if let Some(plan) = self.plan(&main) {
            let mut plan = PlanView { path: new.clone(), name, ..plan.clone() };
            plan.presentation = with_main(&plan.presentation, &main);
            self.plans.push(plan);
        } else {
            let section = self.section(&main)?;
            let mut section = SectionView { path: new.clone(), name, ..section.clone() };
            section.presentation = with_main(&section.presentation, &main);
            self.sections.push(section);
        }
        Some(new)
    }

    /// The main view that view `path` depends on.
    pub fn main_view(&self, path: &str) -> Option<&str> {
        self.view_presentation(path)[DEPENDENT].as_str()
    }

    /// Lets a dependent view go on by itself, as it is now.
    pub fn make_independent(&mut self, path: &str) -> bool {
        if self.main_view(path).is_none() {
            return false;
        }
        let mut shown = self.view_presentation(path).clone();
        shown.as_object_mut().map(|all| all.remove(DEPENDENT));
        self.set_view_presentation(path, shown);
        true
    }

    /// What was changed on a view that has dependents, or on one of those, on all of them. The
    /// paths of the others that changed, each with whether it is cut otherwise.
    pub fn share_dependents(&mut self) -> Vec<(String, bool)> {
        let mut changed = Vec::new();
        agree(&mut self.plans, &mut self.agreed.plans, &mut changed);
        agree(&mut self.sections, &mut self.agreed.sections, &mut changed);
        changed
    }
}

fn with_main(shown: &Value, main: &str) -> Value {
    let mut shown = if shown.is_object() { shown.clone() } else { serde_json::json!({}) };
    shown[DEPENDENT] = main.into();
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Note, PlanKind};

    fn note(text: &str) -> Note {
        Note { at: [1.0, 1.0], text: text.into(), size: 2.5, align: Default::default(), angle: 0.0, level: false, ty: None, rule: None, face: Default::default() }
    }

    #[test]
    fn what_changes_on_one_part_changes_on_all_but_for_name_and_crop() {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let main = doc.add_plan_of(&level, PlanKind::Floor, "").unwrap();
        doc.plans.iter_mut().find(|p| p.path == main).unwrap().notes.push(note("main"));
        let a = doc.add_dependent_view(&main, "part").unwrap();
        // a part of a part is one of the same main view
        let b = doc.add_dependent_view(&a, "part").unwrap();
        assert_eq!((doc.main_view(&a), doc.main_view(&b), doc.main_view(&main)), (Some(main.as_str()), Some(main.as_str()), None));
        assert_ne!(doc.view_name(&a), doc.view_name(&b));
        doc.set_crop(&a, Some(([0.0; 2], [5.0; 2])));
        assert!(doc.share_dependents().is_empty());
        let notes = |doc: &Document, path: &str| doc.plan(path).unwrap().notes.iter().map(|n| n.text.clone()).collect::<Vec<_>>();
        // a text on a part is on the main view and on the other part
        doc.plans.iter_mut().find(|p| p.path == b).unwrap().notes.push(note("part"));
        let mut changed = doc.share_dependents();
        changed.sort();
        let mut others = vec![(main.clone(), false), (a.clone(), false)];
        others.sort();
        assert_eq!(changed, others);
        for view in [&main, &a, &b] {
            assert_eq!(notes(&doc, view), ["main", "part"]);
        }
        assert_eq!((doc.plan(&a).unwrap().crop, doc.plan(&b).unwrap().crop), (Some(([0.0; 2], [5.0; 2])), None));
        // cut at another height they are all cut again
        doc.set_view_depth(&main, 3.0);
        assert!(doc.share_dependents().iter().all(|(_, cut)| *cut) && doc.plan(&b).unwrap().depth == 3.0);
        assert!(doc.share_dependents().is_empty());
        // on its own it changes alone, and so it does once its main view is gone
        assert!(doc.make_independent(&a) && !doc.make_independent(&a));
        doc.plans.iter_mut().find(|p| p.path == a).unwrap().notes.clear();
        assert!(doc.share_dependents().is_empty() && notes(&doc, &b).len() == 2);
        doc.remove_plan(&main);
        doc.share_dependents();
        assert_eq!((doc.main_view(&b), notes(&doc, &b).len()), (None, 2));
    }
}
