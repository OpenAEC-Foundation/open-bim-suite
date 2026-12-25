//! The phases a project is built in, in their order, and what a view shows of them: the state
//! before or after its phase, what goes, what comes, or all of it. An element says itself in which
//! phase it is made and in which it goes ([`bim_core::Phased`]); one that does not say is made in
//! the last phase.

use super::Document;
use crate::phasing::{Phasing, Status};
use serde_json::{json, Value};

/// The key of a view's presentation that says what it shows of the phases.
pub(super) const PHASE: &str = "phase";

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
        let at = |name: &Option<String>| self.phases.iter().position(|p| Some(p) == name.as_ref()).map(|k| k as u16);
        (at(&said.made).unwrap_or((self.phases.len().max(1) - 1) as u16), at(&said.gone))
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::PlanKind;
    use bim_core::Phased;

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
