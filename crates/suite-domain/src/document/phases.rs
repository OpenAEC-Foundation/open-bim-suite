//! The phases a project is built in, in their order, and what a view shows of them: the state
//! before or after its phase, what goes, what comes, or all of it. An element says itself in which
//! phase it is made and in which it goes ([`bim_core::Phased`]); one that does not say is made in
//! the last phase.

use super::Document;
use crate::phasing::{Phasing, Status};
use bim_library::template::Detail;
use serde_json::{json, Value};

/// The key of a view's presentation that says what it shows of the phases.
pub(super) const PHASE: &str = "phase";

/// The work of driving the piles, and of cutting off their heads: what a part of the library names
/// instead of a phase of the project. The project says in which of its phases each is done.
pub const DRIVING: &str = "driving";
pub const CUT_OFF: &str = "cut-off";

/// What a view shows of the elements by their phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhaseShow {
    /// What is there faint, what goes marked, what comes as it is.
    #[default]
    All,
    /// As it is before the work of the phase.
    Before,
    /// As it is once that is done.
    After,
    /// What goes, with what stays faint.
    Demolition,
    /// What comes, with what is there faint.
    New,
}

impl PhaseShow {
    pub const ALL: [PhaseShow; 5] = [PhaseShow::All, PhaseShow::Before, PhaseShow::After, PhaseShow::Demolition, PhaseShow::New];

    pub fn key(self) -> &'static str {
        match self {
            PhaseShow::All => "all",
            PhaseShow::Before => "before",
            PhaseShow::After => "after",
            PhaseShow::Demolition => "demolition",
            PhaseShow::New => "new",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// How an element of `status` in the view's phase is drawn.
    pub fn look(self, status: Status) -> PhaseLook {
        use PhaseLook::*;
        match (self, status) {
            (_, Status::Past | Status::Future) => Hidden,
            (PhaseShow::All, Status::Existing) => Faint,
            (PhaseShow::All, Status::New) => Plain,
            (PhaseShow::All, Status::Demolished | Status::Temporary) => Goes,
            (PhaseShow::Before, Status::Existing | Status::Demolished) => Plain,
            (PhaseShow::After, Status::Existing | Status::New) => Plain,
            (PhaseShow::Demolition | PhaseShow::New, Status::Existing) => Faint,
            (PhaseShow::Demolition, Status::Demolished) => Goes,
            (PhaseShow::New, Status::New) => Plain,
            _ => Hidden,
        }
    }
}

/// How a view draws an element by its phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseLook {
    Hidden,
    Plain,
    Faint,
    /// Marked as what is demolished.
    Goes,
}

/// The colour of what is demolished.
pub const DEMOLISHED: [u8; 3] = [208, 132, 0];

/// The phase a view stands in and what it shows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewPhase {
    pub phase: String,
    pub show: PhaseShow,
}

impl Document {
    /// The phases of the project, the first first; none while it has not said any.
    pub fn phases(&self) -> &[String] {
        &self.phases
    }

    /// Gives the project these phases; an empty name and one there already are left out.
    pub fn set_phases(&mut self, names: Vec<String>) {
        self.phases.clear();
        for name in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
            if !self.phases.iter().any(|p| p == name) {
                self.phases.push(name.to_string());
            }
        }
    }

    pub fn view_phase(&self, path: &str) -> Option<ViewPhase> {
        let said = &self.view_presentation(path)[PHASE];
        Some(ViewPhase { phase: said["in"].as_str()?.to_string(), show: said["show"].as_str().and_then(PhaseShow::from_key).unwrap_or_default() })
    }

    pub fn set_view_phase(&mut self, path: &str, phase: Option<&ViewPhase>) -> bool {
        let mut shown = self.view_presentation(path).clone();
        match phase {
            Some(p) => {
                if !shown.is_object() {
                    shown = json!({});
                }
                shown[PHASE] = json!({ "in": p.phase, "show": p.show.key() });
            }
            None => {
                shown.as_object_mut().map(|all| all.remove(PHASE));
            }
        }
        self.set_view_presentation(path, shown)
    }

    /// The places in the order of phases in which an element is made and goes.
    pub fn phase_of(&self, said: &bim_core::Phased) -> (u16, Option<u16>) {
        let at = |name: &Option<String>| {
            let name = name.as_deref()?;
            let name = self.phase_of_work(name).unwrap_or(name);
            self.phases.iter().position(|p| p == name).map(|k| k as u16)
        };
        let gone = at(&said.gone);
        // what goes, and does not say when it was made, was there
        let unsaid = if gone.is_some() { 0 } else { (self.phases.len().max(1) - 1) as u16 };
        (at(&said.made).unwrap_or(unsaid), gone)
    }

    /// The phase that work ([`DRIVING`], [`CUT_OFF`]) is done in: the one said, and where that is
    /// no longer there the last for cutting off, the one before it for driving.
    pub fn phase_of_work(&self, work: &str) -> Option<&str> {
        let back = match work {
            CUT_OFF => 1,
            DRIVING => 2,
            _ => return None,
        };
        let said = self.phase_work.get(work).filter(|name| self.phases.contains(name));
        said.or_else(|| self.phases.get(self.phases.len().saturating_sub(back))).map(String::as_str)
    }

    /// Whether the project has piles whose heads are cut off in a phase of it.
    pub fn cuts_off(&self) -> bool {
        self.phase_work.contains_key(CUT_OFF)
    }

    /// Says that `work` is done in phase `name`. No head is cut off before its pile is driven: the
    /// other goes along where it would come out so.
    pub fn set_phase_of_work(&mut self, work: &str, name: &str) -> bool {
        let at = |doc: &Self, name: &str| doc.phases.iter().position(|p| p == name);
        let Some(place) = at(self, name) else { return false };
        let other = match work {
            CUT_OFF => DRIVING,
            DRIVING => CUT_OFF,
            _ => return false,
        };
        let now = self.phase_of_work(other).and_then(|name| at(self, name)).unwrap_or(place);
        let follows = if work == CUT_OFF { now.min(place) } else { now.max(place) };
        self.phase_work.insert(work.into(), name.into());
        self.phase_work.insert(other.into(), self.phases[follows].clone());
        true
    }

    /// Gives the piles a phase to be driven in, called `driving`, right before the last one, in
    /// which their heads are cut off; nothing where the project has said that already. What is
    /// drawn of the other elements stays as it is.
    pub fn add_pile_phase(&mut self, driving: &str) {
        if self.cuts_off() || self.phases.is_empty() {
            return;
        }
        let last = self.phases.len() - 1;
        if !self.phases.iter().any(|p| p == driving) {
            self.phases.insert(last, driving.to_string());
        }
        let last = self.phases[self.phases.len() - 1].clone();
        self.set_phase_of_work(DRIVING, driving);
        self.set_phase_of_work(CUT_OFF, &last);
    }

    /// How far what is made in phase `name` is worked out: the most a drawing shows of it. None:
    /// as much as the drawing asks.
    pub fn phase_detail(&self, name: &str) -> Option<Detail> {
        self.phase_detail.get(name).copied()
    }

    pub fn set_phase_detail(&mut self, name: &str, most: Option<Detail>) -> bool {
        if !self.phases.iter().any(|p| p == name) || self.phase_detail(name) == most {
            return false;
        }
        match most {
            Some(most) => drop(self.phase_detail.insert(name.into(), most)),
            None => drop(self.phase_detail.remove(name)),
        }
        true
    }

    /// Whether a phase says how far its elements are worked out.
    pub fn phases_say_detail(&self) -> bool {
        self.phases.iter().any(|p| self.phase_detail.contains_key(p))
    }

    /// The most a drawing shows of an element that says this of its phases, by the one it is made
    /// in.
    pub fn detail_of_phase(&self, said: &bim_core::Phased) -> Option<Detail> {
        if self.phase_detail.is_empty() {
            return None;
        }
        self.phase_detail(self.phases.get(usize::from(self.phase_of(said).0))?)
    }

    /// Phase `from` is called `to` now: the work done in it is done in that, and what it says of
    /// its elements goes along.
    pub fn rename_phase_of_work(&mut self, from: &str, to: &str) {
        if let Some(most) = self.phase_detail.remove(from) {
            self.phase_detail.insert(to.to_string(), most);
        }
        self.phase_work.values_mut().filter(|name| *name == from).for_each(|name| *name = to.to_string());
    }

    /// How view `path` draws an element that says this of its phases.
    pub fn phase_look(&self, view: &ViewPhase, said: &bim_core::Phased) -> PhaseLook {
        let Some(phase) = self.phases.iter().position(|p| *p == view.phase) else { return PhaseLook::Plain };
        let (made, gone) = self.phase_of(said);
        view.show.look(Phasing::status(phase as u16, made, gone))
    }

    pub(super) fn phases_from(&mut self, root: &Value) {
        if let Some(names) = root["phases"].as_array().filter(|_| self.phases.is_empty()) {
            self.set_phases(names.iter().filter_map(|n| Some(n.as_str()?.to_string())).collect());
            self.phase_work = root["phase_work"].as_object().into_iter().flatten().filter_map(|(work, name)| Some((work.clone(), name.as_str()?.to_string()))).collect();
            // (a level this version does not know is left out, and the others stay)
            self.phase_detail = root["phase_detail"].as_object().into_iter().flatten().filter_map(|(phase, most)| Some((phase.clone(), serde_json::from_value(most.clone()).ok()?))).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::PlanKind;
    use bim_core::Phased;

    #[test]
    fn the_project_says_in_which_phase_the_pile_heads_are_cut_off() {
        let mut doc = Document::default();
        doc.set_phases(["Existing", "New", "Finish"].map(String::from).to_vec());
        doc.add_pile_phase("Pile driving");
        assert_eq!(doc.phases(), ["Existing", "New", "Pile driving", "Finish"]);
        let head = Phased { made: Some(DRIVING.into()), gone: Some(CUT_OFF.into()) };
        assert_eq!(doc.phase_of(&head), (2, Some(3)));
        // asked again: what was said stays
        doc.add_pile_phase("Another");
        assert_eq!(doc.phases().len(), 4);
        // no head is cut off before the pile is driven
        assert!(doc.set_phase_of_work(CUT_OFF, "New"));
        assert_eq!(doc.phase_of(&head), (1, Some(1)));
        assert!(doc.set_phase_of_work(DRIVING, "Finish"));
        assert_eq!(doc.phase_of(&head), (3, Some(3)));
        assert!(!doc.set_phase_of_work(CUT_OFF, "Never") && !doc.set_phase_of_work("paint", "New"));
        // a phase called otherwise, and one taken out
        doc.set_phase_of_work(DRIVING, "Pile driving");
        doc.set_phases(["Existing", "New", "Piling", "Finish"].map(String::from).to_vec());
        doc.rename_phase_of_work("Pile driving", "Piling");
        assert_eq!(doc.phase_of(&head), (2, Some(3)));
        doc.set_phases(["Existing", "Finish"].map(String::from).to_vec());
        assert_eq!(doc.phase_of(&head), (0, Some(1)));
        // what goes and does not say when it was made was there
        assert_eq!(doc.phase_of(&Phased { made: None, gone: Some("Finish".into()) }), (0, Some(1)));
    }

    #[test]
    fn a_phase_says_how_far_what_is_made_in_it_is_worked_out() {
        let mut doc = Document::default();
        doc.set_phases(["Existing", "New"].map(String::from).to_vec());
        let [was, comes, unsaid, goes] = [(Some("Existing"), None), (Some("New"), None), (None, None), (None, Some("New"))].map(|(made, gone): (Option<&str>, Option<&str>)| Phased { made: made.map(String::from), gone: gone.map(String::from) });
        let all = |doc: &Document| [&was, &comes, &unsaid, &goes].map(|e| doc.detail_of_phase(e));
        assert!(all(&doc) == [None; 4] && !doc.phases_say_detail());
        assert!(doc.set_phase_detail("Existing", Some(Detail::Outline)) && !doc.set_phase_detail("Never", Some(Detail::Outline)));
        let outline = Some(Detail::Outline);
        assert_eq!(all(&doc), [outline, None, None, outline]);
        // the phase is called otherwise
        doc.set_phases(["There", "New"].map(String::from).to_vec());
        doc.rename_phase_of_work("Existing", "There");
        assert_eq!((doc.phase_detail("There"), doc.phase_detail("Existing")), (outline, None));
        assert!(doc.set_phase_detail("There", None) && !doc.phases_say_detail());
    }

    #[test]
    fn a_view_shows_a_state_of_the_building() {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan_of(&level, PlanKind::Floor, "").unwrap();
        doc.set_phases(["Existing", " New ", "", "New"].map(String::from).to_vec());
        assert_eq!(doc.phases(), ["Existing", "New"]);
        let said = |made: Option<&str>, gone: Option<&str>| Phased { made: made.map(String::from), gone: gone.map(String::from) };
        let [stays, goes, comes, unsaid] = [said(Some("Existing"), None), said(Some("Existing"), Some("New")), said(Some("New"), None), Phased::default()];
        let look = |show: PhaseShow, phase: &str| {
            let view = ViewPhase { phase: phase.into(), show };
            [&stays, &goes, &comes, &unsaid].map(|e| doc.phase_look(&view, e))
        };
        use PhaseLook::*;
        assert_eq!(look(PhaseShow::All, "New"), [Faint, Goes, Plain, Plain]);
        assert_eq!(look(PhaseShow::Before, "New"), [Plain, Plain, Hidden, Hidden]);
        assert_eq!(look(PhaseShow::After, "New"), [Plain, Hidden, Plain, Plain]);
        assert_eq!(look(PhaseShow::Demolition, "New"), [Faint, Goes, Hidden, Hidden]);
        assert_eq!(look(PhaseShow::New, "New"), [Faint, Hidden, Plain, Plain]);
        assert_eq!(look(PhaseShow::After, "Existing"), [Plain, Plain, Hidden, Hidden]);
        assert_eq!(look(PhaseShow::After, "Gone from the list"), [Plain; 4]);
        // kept with the view and the project
        let view = ViewPhase { phase: "New".into(), show: PhaseShow::Demolition };
        assert!(doc.set_view_phase(&plan, Some(&view)));
        let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        let mut back = Document::default();
        back.add_level("Ground", 0.0).unwrap();
        back.adopt_ifcx(&nodes);
        assert_eq!((back.phases(), back.view_phase(&plan)), (doc.phases(), Some(view)));
        doc.set_view_phase(&plan, None);
        assert_eq!(doc.view_phase(&plan), None);
    }
}
