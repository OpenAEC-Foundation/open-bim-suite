//! The phases a project is built in: the fields of a view that say which it stands in and what it
//! shows of it, and how that draws the modelled elements (see [`crate::document::phases`]).

use crate::app::App;
use crate::document::phases::{PhaseLook, PhaseShow, ViewPhase, CUT_OFF};
use crate::model::Model;
use crate::model::ElementKey;
use bim_library::template::Detail;
use openaec_ui::Language;

#[derive(Debug, Clone)]
pub enum PhaseMessage {
    /// The phase the selected elements are made in.
    Made(String),
    /// The one they are demolished in; none: they stay.
    Gone(Option<String>),
    /// The names of the phases as they are typed, with a comma between them.
    Names(String),
    /// Takes over the names typed.
    Apply,
    /// The phase the view shown stands in; none: it shows everything as it is.
    View(Option<String>),
    Show(PhaseShow),
    /// The most a drawing shows of what is made in this phase; none: as much as the drawing asks.
    Detail(String, Option<Detail>),
    /// The phase the piles are driven in ([`DRIVING`]) or their heads cut off in ([`CUT_OFF`]).
    Work(&'static str, String),
}

/// What a view shows of its phase, in words.
pub fn show_words(show: PhaseShow, l: Language) -> &'static str {
    match show {
        PhaseShow::All => l.text("Alles: bestaand licht, sloop gemarkeerd", "All: existing faint, demolition marked"),
        PhaseShow::Before => l.text("Toestand ervoor", "State before"),
        PhaseShow::After => l.text("Toestand erna", "State after"),
        PhaseShow::Demolition => l.text("Sloop", "Demolition"),
        PhaseShow::New => l.text("Nieuw werk", "New work"),
    }
}

impl App {
    /// The phases of the project, or those a project starts with.
    pub fn phase_names(&self) -> Vec<String> {
        if self.document.phases().is_empty() {
            let l = crate::app::widgets::generated_language();
            return vec![l.text("Bestaand", "Existing").to_string(), l.text("Nieuw", "New").to_string()];
        }
        self.document.phases().to_vec()
    }

    /// The project says its phases, now that something names one.
    pub fn settle_phases(&mut self) {
        if self.document.phases().is_empty() {
            let names = self.phase_names();
            self.document.set_phases(names);
        }
    }

    /// The project says in which phases the piles of `model` are driven and their heads cut off,
    /// where it holds such piles and has not said that yet.
    pub(crate) fn settle_pile_phases(&mut self, model: &Model) {
        let cut = model.project.phased.values().any(|said| said.gone.as_deref() == Some(CUT_OFF));
        if cut && !self.document.cuts_off() {
            self.settle_phases();
            self.document.add_pile_phase(crate::app::widgets::generated_language().text("Palen heien", "Pile driving"));
        }
    }

    /// The modelled elements that view `path` draws otherwise than as they are, by their own ids.
    pub fn phased_elements(&self, path: &str) -> Vec<(bim_core::ElementId, PhaseLook)> {
        let Some(view) = self.document.view_phase(path) else { return Vec::new() };
        self.modeller.model.iter().map(|e| (e.id, self.document.phase_look(&view, &e.phase))).filter(|(_, look)| *look != PhaseLook::Plain).collect()
    }

    /// The same by their ids in the scene.
    pub(crate) fn phase_looks(&self, path: &str) -> Vec<(u64, PhaseLook)> {
        let (Some(scene), Some(view)) = (&self.model, self.document.view_phase(path)) else { return Vec::new() };
        let slot = self.models.iter().position(|m| Some(m.model.id) == self.modeller.shown).unwrap_or(0) as u32;
        let modelled = self.phased_elements(path).into_iter().filter_map(|(id, look)| Some((scene.element_with_key(ElementKey { model: slot, source: id.0 })?, look)));
        // and what the elements of a file say of themselves
        let read = scene.project.phased.iter().map(|(id, said)| (*id, self.document.phase_look(&view, said))).filter(|(_, look)| *look != PhaseLook::Plain);
        modelled.chain(read).collect()
    }

    /// The most view `path` shows of an element of `class` that says this of its phases; none where
    /// the view says itself how much it shows, of that class or of all.
    pub fn most_by_phase(&self, path: &str, class: &str, said: &bim_core::Phased) -> Option<Detail> {
        use crate::drawing::view_look::{detail, ClassLook};
        let most = self.document.detail_of_phase(said)?;
        let shown = self.document.view_presentation(path);
        let own = detail(shown).or_else(|| ClassLook::all(shown).get(class).and_then(|look| look.detail));
        own.is_none().then_some(most)
    }

    /// The elements of the scene of which view `path` shows no more than their phase says.
    pub(crate) fn phase_details(&self, path: &str) -> Vec<(u64, Detail)> {
        let Some(scene) = self.model.as_ref().filter(|_| self.document.phases_say_detail()) else { return Vec::new() };
        let slot = self.models.iter().position(|m| Some(m.model.id) == self.modeller.shown).unwrap_or(0) as u32;
        let modelled = self.modeller.model.iter().filter_map(|e| Some((e.id.0, self.most_by_phase(path, e.class(), &e.phase)?)));
        let modelled = modelled.filter_map(|(id, most)| Some((scene.element_with_key(ElementKey { model: slot, source: id })?, most)));
        // (an element of a file that says nothing of its phases is drawn as the drawing asks)
        let phased = &scene.project.phased;
        let read = scene.layers.iter().filter(|_| !phased.is_empty()).flat_map(|layer| {
            let class = crate::app::drawings::templates::class_of(&layer.name);
            layer.elements.iter().filter_map(move |(id, _, _)| Some((*id, self.most_by_phase(path, class, phased.get(id)?)?)))
        });
        modelled.chain(read).collect()
    }

    /// Puts the view shown in a phase, or lets it show everything again.
    pub fn set_shown_view_phase(&mut self, message: PhaseMessage) {
        let Some(path) = self.properties_view().filter(|v| self.document.view_3d(v).is_none()) else { return };
        let now = self.document.view_phase(&path);
        let next = match message {
            PhaseMessage::View(phase) => phase.map(|phase| ViewPhase { phase, show: now.as_ref().map_or(PhaseShow::All, |v| v.show) }),
            PhaseMessage::Show(show) => now.clone().map(|v| ViewPhase { show, ..v }),
            _ => return,
        };
        if next == now {
            return;
        }
        self.settle_phases();
        self.document.set_view_phase(&path, next.as_ref());
        self.tag_plans();
        self.cut_again(&path);
    }
}
