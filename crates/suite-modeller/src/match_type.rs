//! Match type (MA): the type of one element given to others. What is selected when the tool goes
//! on, or else the first element picked after that, says the type; every element of its sort
//! picked next, by a click, a box or in the tree, gets it, each pick as one step.

use crate::app::kinds::modeller::base::Matching;
use crate::app::App;
use crate::ext::modeller::*;
use crate::selection::Pickable;
use crate::type_select::{served, Subject, PROVIDERS};
use openaec_ui::Language;

/// The sort of a file's element whose type the project does not know: it has none to give.
const UNKNOWN: &str = "File";

#[easy_ext::ext(MatchTypeExt)]
pub impl App {
    /// Match type on, or off again.
    fn toggle_match_type(&mut self) {
        let on = self.modeller.matching.is_none();
        self.set_model_tool(None);
        self.modeller.transform = None;
        self.modeller.offset = None;
        self.modeller.pair_edit = None;
        self.modeller.refusal = None;
        self.modeller.matching = on.then(Matching::default);
    }

    /// What was picked since the tool last looked: the element that says the type, or those that
    /// get it. The selection goes, so that each pick is a new one. Another tool ends this one.
    fn follow_matching(&mut self) {
        let Some(held) = self.modeller.matching.clone() else { return };
        let m = &self.modeller;
        if !m.in_modeller || m.tool.is_some() || m.transform.is_some() || m.pair_edit.is_some() || m.offset.is_some() || m.edit.is_some() || m.sketch.is_some() || m.split || m.grid_tool {
            self.modeller.matching = None;
            return;
        }
        if self.sel.is_empty() {
            return;
        }
        let next = match held.from {
            None => {
                let from = self.instance_key().filter(|(category, _)| category != UNKNOWN);
                Matching { missed: from.is_none(), from }
            }
            Some((category, id)) => {
                let given = self.give_type(&category, &id);
                Matching { missed: !given, from: Some((category, id)) }
            }
        };
        self.modeller.matching = Some(next);
        self.sel.clear();
        self.selection_changed();
    }

    /// Gives type `id` to what is selected of sort `category`. False when nothing of that sort is.
    fn give_type(&mut self, category: &str, id: &str) -> bool {
        let of_sort: Vec<_> = self
            .selected_modelled()
            .into_iter()
            .filter(|e| self.modeller.model.get(*e).and_then(|e| served(&Subject::Element(e))).is_some_and(|(_, sort)| sort == category))
            .collect();
        if !of_sort.is_empty() {
            self.select_modelled_all(&of_sort);
        } else if self.sel.items().len() != 1 || self.instance_key().is_none_or(|(sort, _)| sort != category) {
            // (an element of an opened file is taken over with its new type, one at a time)
            return false;
        }
        self.retype_selection(id);
        true
    }

    /// What Match type waits for, said over the view while it is on.
    fn match_hint(&self, l: Language) -> Option<String> {
        let held = self.modeller.matching.as_ref()?;
        let word = l.text("Type overnemen", "Match type");
        let dot = if held.missed { " · " } else { "" };
        let Some((category, id)) = &held.from else {
            let missed = if held.missed { l.text("dat onderdeel heeft geen type", "that element has no type") } else { "" };
            return Some(format!("{word}: {missed}{dot}{}", l.text("klik het onderdeel met het type · Esc: stoppen", "click the element that has the type · Esc: stop")));
        };
        let name = PROVIDERS.iter().find_map(|p| p.options(self, category, l).into_iter().find(|c| c.id.as_deref() == Some(id))).map_or_else(|| id.clone(), |c| c.name);
        let missed = if held.missed { l.text("dat onderdeel is van een andere soort", "that element is of another sort") } else { "" };
        Some(format!("{word} · {name}: {missed}{dot}{}", l.text("klik de onderdelen die dit type krijgen · Esc: stoppen", "click the elements that get this type · Esc: stop")))
    }
}
