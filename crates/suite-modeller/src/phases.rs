//! The phases of the modelled elements: the ones selected are given the phase they are made in and
//! the one they are demolished in, and the project its list of phases.

use crate::app::common::phases::{show_words, PhaseMessage};
use crate::app::{App, Message};
use crate::theme::Palette;
use bim_core::Element;
use iced::widget::column;
use iced::{Element as Widget, Task};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;

/// A row of the pane: what it is and a list to pick from.
fn pick(p: Palette, label: &'static str, choices: Vec<String>, now: Option<String>, various: &'static str, message: impl Fn(usize) -> PhaseMessage + 'static) -> Widget<'static, Message> {
    let all = choices.clone();
    let send = move |c: String| Message::Phase(message(all.iter().position(|a| *a == c).unwrap_or(0)));
    w::control_row(p.look, label, w::select_of(p.look, label, Some(various), choices, now, send, w::Density::Compact))
}

#[easy_ext::ext(PhasesExt)]
pub impl App {
    fn phase_update(&mut self, message: PhaseMessage) -> Task<Message> {
        match message {
            PhaseMessage::Made(name) => self.phase_selected(|e, names| {
                e.phase.made = Some(name.clone());
                // what goes before it is made does not go
                let at = |n: &Option<String>| names.iter().position(|p| Some(p) == n.as_ref());
                if at(&e.phase.gone) < at(&e.phase.made) {
                    e.phase.gone = None;
                }
            }),
            PhaseMessage::Gone(name) => self.phase_selected(|e, names| {
                e.phase.gone = name.clone();
                let at = |n: &Option<String>| names.iter().position(|p| Some(p) == n.as_ref());
                // demolished in the last phase, and nothing said of when it was made: it was there
                if name.is_some() && e.phase.made.is_none() {
                    e.phase.made = names.first().cloned();
                }
                if name.is_some() && at(&e.phase.gone) < at(&e.phase.made) {
                    e.phase.made = name.clone();
                }
            }),
            PhaseMessage::Names(typed) => self.modeller.phases_typed = Some(typed),
            PhaseMessage::Apply => self.name_phases(),
            PhaseMessage::Work(work, name) => {
                if self.document.set_phase_of_work(work, &name) {
                    self.cuts.clear();
                    self.cut_epoch += 1;
                    self.tag_plans();
                }
            }
            PhaseMessage::Detail(name, most) => {
                self.settle_phases();
                if self.document.set_phase_detail(&name, most) {
                    self.cuts.clear();
                    self.cut_epoch += 1;
                    self.tag_plans();
                }
            }
            view => self.set_shown_view_phase(view),
        }
        Task::none()
    }

    /// Changes the phases of the elements selected: one step.
    fn phase_selected(&mut self, change: impl Fn(&mut Element, &[String])) {
        self.settle_phases();
        let names = self.phase_names();
        let selected = self.selected_modelled();
        let changed: Vec<Element> = selected
            .iter()
            .filter_map(|id| {
                let was = self.modeller.model.get(*id)?;
                let mut e = was.clone();
                change(&mut e, &names);
                (e != *was).then_some(e)
            })
            .collect();
        self.phases_changed(changed);
    }

    fn phases_changed(&mut self, changed: Vec<Element>) {
        if changed.is_empty() {
            return;
        }
        let selected = self.selected_modelled();
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.show_modelled();
                crate::groups::GroupsExt::select_modelled_group(self, &selected);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Takes over the names typed: one name changed is that phase called otherwise, with the
    /// elements and views that name it; a phase no longer there is no longer named by any.
    fn name_phases(&mut self) {
        let Some(typed) = self.modeller.phases_typed.take() else { return };
        self.settle_phases();
        let before = self.phase_names();
        self.document.set_phases(typed.split(',').map(str::to_string).collect());
        if self.document.phases().is_empty() {
            self.document.set_phases(before);
            return;
        }
        let now = self.phase_names();
        let other: Vec<usize> = if now.len() == before.len() { (0..now.len()).filter(|&k| now[k] != before[k]).collect() } else { Vec::new() };
        let renamed = match other[..] {
            [k] if !before.contains(&now[k]) => Some((before[k].clone(), now[k].clone())),
            _ => None,
        };
        if let Some((from, to)) = &renamed {
            self.document.rename_phase_of_work(from, to);
        }
        let follow = |name: Option<String>| match (name, &renamed) {
            (Some(name), Some((from, to))) if name == *from => Some(to.clone()),
            (name, _) => name.filter(|n| now.contains(n)),
        };
        let views: Vec<String> = self.document.plans().iter().map(|p| p.path.clone()).chain(self.document.sections().iter().map(|s| s.path.clone())).collect();
        for path in views {
            if let Some(view) = self.document.view_phase(&path) {
                let next = follow(Some(view.phase.clone())).map(|phase| crate::document::phases::ViewPhase { phase, show: view.show });
                self.document.set_view_phase(&path, next.as_ref());
            }
        }
        let changed: Vec<Element> = self
            .modeller
            .model
            .iter()
            .filter_map(|e| {
                let phase = bim_core::Phased { made: follow(e.phase.made.clone()), gone: follow(e.phase.gone.clone()) };
                (phase != e.phase).then(|| Element { phase, ..e.clone() })
            })
            .collect();
        // (a view may show other elements now, with all of them as they were)
        self.cuts.clear();
        self.cut_epoch += 1;
        self.tag_plans();
        if !changed.is_empty() {
            self.phases_changed(changed);
        }
    }

    /// The phase new elements are made in while the view shown stands in an earlier one than the
    /// last.
    fn phase_drawn_in(&self) -> Option<String> {
        let phase = self.document.view_phase(self.shown_view()?)?.phase;
        (self.document.phases().last() != Some(&phase) && self.document.phases().contains(&phase)).then_some(phase)
    }

    /// The phases of the elements selected, to pick.
    fn phase_rows(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let selected = self.selected_modelled();
        let first = self.modeller.model.get(*selected.first()?)?;
        if !self.annotates || matches!(first.shape, bim_core::Shape::Connection(_)) {
            return None;
        }
        let names = self.phase_names();
        let said = |e: &Element| (e.phase.made.clone().or_else(|| names.last().cloned()), e.phase.gone.clone());
        let (made, gone) = said(first);
        let alike = |same: &dyn Fn(&Element) -> bool| selected.iter().filter_map(|id| self.modeller.model.get(*id)).all(same);
        let (one_made, one_gone) = (alike(&|e| said(e).0 == made), alike(&|e| said(e).1 == gone));
        let stays = l.text("Blijft", "Stays").to_string();
        let goes: Vec<String> = std::iter::once(stays.clone()).chain(names.iter().cloned()).collect();
        let various = l.text("Verschillend", "Various");
        let (for_made, for_gone) = (names.clone(), names.clone());
        Some(
            column![
                pick(p, l.text("Gemaakt in", "Made in"), names, made.filter(|_| one_made), various, move |k| PhaseMessage::Made(for_made[k].clone())),
                pick(p, l.text("Gesloopt in", "Demolished in"), goes, one_gone.then(|| gone.unwrap_or(stays)), various, move |k| PhaseMessage::Gone(k.checked_sub(1).map(|k| for_gone[k].clone()))),
            ]
            .spacing(5)
            .into(),
        )
    }

    /// The phase of view `path` and what it shows of it, and once it stands in one the phases of
    /// the project.
    fn view_phase_rows(&self, path: &str, p: Palette, l: Language) -> Widget<'static, Message> {
        let names = self.phase_names();
        let now = self.document.view_phase(path);
        let none = l.text("Alles, zonder fase", "Everything, without a phase").to_string();
        let phases: Vec<String> = std::iter::once(none.clone()).chain(names.iter().cloned()).collect();
        let of = names.clone();
        let mut rows = column![pick(p, l.text("Fase", "Phase"), phases, Some(now.as_ref().map_or(none, |v| v.phase.clone())), "", move |k| PhaseMessage::View(k.checked_sub(1).map(|k| of[k].clone())))].spacing(5);
        if let Some(view) = now {
            use crate::document::phases::PhaseShow;
            let shows: Vec<String> = PhaseShow::ALL.map(|s| show_words(s, l).to_string()).to_vec();
            rows = rows.push(pick(p, l.text("Toont", "Shows"), shows, Some(show_words(view.show, l).to_string()), "", |k| PhaseMessage::Show(PhaseShow::ALL[k])));
            // how far what is made in it is worked out
            use bim_library::template::Detail;
            let levels = [
                (None, l.text("Zoals de weergave", "As the view")),
                (Some(Detail::Outline), l.text("Omtrek (LOD 200)", "Outline (LOD 200)")),
                (Some(Detail::Coarse), l.text("Eén arcering", "One hatch")),
                (Some(Detail::Layers), l.text("Lagen (LOD 350)", "Layers (LOD 350)")),
            ];
            let said = self.document.phase_detail(&view.phase);
            let now_said = levels.iter().find(|(of, _)| *of == said).map(|(_, name)| name.to_string());
            let phase = view.phase.clone();
            rows = rows.push(pick(p, l.text("Fase uitgewerkt tot", "Phase worked out to"), levels.iter().map(|(_, name)| name.to_string()).collect(), now_said, "", move |k| PhaseMessage::Detail(phase.clone(), levels[k].0)));
            // the piles of the library: when they are driven and when their heads are cut off
            if self.document.cuts_off() {
                use crate::document::phases::{CUT_OFF, DRIVING};
                for (label, work) in [(l.text("Palen geheid in", "Piles driven in"), DRIVING), (l.text("Koppen gesneld in", "Pile heads cut off in"), CUT_OFF)] {
                    let of = names.clone();
                    rows = rows.push(pick(p, label, names.clone(), self.document.phase_of_work(work).map(str::to_string), "", move |k| PhaseMessage::Work(work, of[k].clone())));
                }
            }
            let label = l.text("Fasen van het project", "Phases of the project");
            let typed = self.modeller.phases_typed.clone().unwrap_or_else(|| names.join(", "));
            rows = rows.push(w::text_row(p.look, label, "", &typed, |t| Message::Phase(PhaseMessage::Names(t)), Some(Message::Phase(PhaseMessage::Apply))));
        }
        rows.into()
    }
}
