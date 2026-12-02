//! The BIM Validator's work on the open project: issues (BCF), information checks (IDS, the
//! built-in model checks, the BIM basis ILS profile) and clash tests, kept together in a rule
//! set. The panel lists what each found; a click goes to it in the model.
//!
//! An issue goes to its viewpoint: the camera, what is selected, what is hidden and where the
//! model is cut. A new issue takes those from the view as it is, with a picture of it. BCF
//! writes its coordinates in metres in the model's own place, so they pass through the model's
//! origin on the way in and out.

mod commands;
pub use commands::CommandsExt;
mod events;
mod report_jobs;
pub use report_jobs::ReportJobsExt;
mod run;
pub use run::RunExt;
mod state;
mod update;
pub use update::ValidatorUpdateExt;
mod view;
pub use view::ValidatorViewExt;
mod viewpoints;
pub use viewpoints::ViewpointsExt;

pub mod packages;
pub use packages::{PackagesExt, PackagesExt2, PackagesExt3};

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod timing;

pub use events::*;
pub use run::*;
pub use state::*;
use view::*;

use crate::app::ext::validator::*;
use crate::app::{App, Message};
use crate::collab::clash::{self, Kind, Solid};
use crate::collab::rules::{ClashKind, ClashRule, RuleSet, Selector};
use crate::model::Model;
use crate::section::SectionPlane;
use crate::selection::Pickable;
use crate::units::UnitKey;
use bim_bcf::issues::{ClippingPlane, Issues, Lens, Topic, ViewCamera, Viewpoint};
use bim_validator_core::{IlsOptions, Severity, SpecificationResult, ValidationOptions, ValidationReport, ValidationStatus};
use glam::{DVec3, Vec3};
use iced::widget::{button, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D, Tone};
use openaec_ui::design::a11y::{node as named, Node, Role};
use openaec_ui::design::{site, Look};
use openaec_ui::Language;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// The most clashes and findings a list shows; the reports hold all.
const SHOWN: usize = 300;
/// The most clashes a run keeps.
const MOST_CLASHES: usize = 5000;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use crate::app::kinds::validator::collab::State;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[easy_ext::ext(StateExt)]
pub impl State {
    /// Pictures are being taken, for a report or for issues made of clashes.
    fn picturing(&self) -> bool {
        self.report_job.is_some() || self.clash_shot_back.is_some()
    }

    /// The rule set in use.
    fn rules(&self) -> Option<&RuleSet> {
        self.rule_sets.get(self.rule_set)
    }

    fn rules_mut(&mut self) -> Option<&mut RuleSet> {
        self.rule_sets.get_mut(self.rule_set)
    }

    /// Reads the pictures of the viewpoints that were not read yet, and forgets those of
    /// viewpoints that are gone.
    fn refresh_pictures(&mut self) {
        let wanted = || self.issues.topics.iter().flat_map(|t| &t.viewpoints).filter_map(|v| v.snapshot.as_ref().map(|(_, bytes)| ((v.guid.clone(), bytes.len()), bytes)));
        let count = wanted().count();
        if count == self.pictures.len() && wanted().all(|(key, _)| self.pictures.contains_key(&key)) {
            return;
        }
        let mut pictures = HashMap::with_capacity(count);
        for (key, bytes) in wanted() {
            let kept = self.pictures.get(&key).cloned();
            let picture = kept.unwrap_or_else(|| {
                let whole = iced::widget::image::Handle::from_bytes(bytes.clone());
                // small for the list: a few thousand pixels instead of the whole screenshot
                let small = image::load_from_memory(bytes).ok().map(|picture| {
                    let small = picture.thumbnail(168, 126).to_rgba8();
                    iced::widget::image::Handle::from_rgba(small.width(), small.height(), small.into_raw())
                });
                (small.unwrap_or_else(|| whole.clone()), whole)
            });
            pictures.insert(key, picture);
        }
        self.pictures = pictures;
    }

    /// Brings what the panel chooses from up to date: the rule sets the app comes with, their
    /// names, the statuses and priorities in the language of the interface, the amounts of the
    /// clash tests.
    fn refresh(&mut self) {
        let l = self.language;
        self.refresh_pictures();
        if self.rule_sets.is_empty() {
            self.rule_sets = RuleSet::built_in(l == Language::Dutch);
        }
        if self.labelled != Some(l) {
            self.statuses = STATUSES.iter().map(|&s| Label(s, status_label(s, l))).collect();
            self.priorities = PRIORITIES.iter().map(|&s| Label(s, priority_label(s, l))).collect();
            self.groupings = groupings(l);
            self.labelled = Some(l);
        }
        let mut people: Vec<String> = std::iter::once(self.author.clone())
            .chain(self.issues.topics.iter().flat_map(|t| [t.creation_author.clone(), t.assigned_to.clone(), t.modified_author.clone()].into_iter().chain(t.comments.iter().map(|c| c.author.clone()))))
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        people.sort_by_key(|p| p.to_lowercase());
        people.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let team: Vec<Choice> = people.into_iter().enumerate().map(|(k, p)| Choice(k, p)).collect();
        if team != self.team {
            self.team = team;
        }
        let names: Vec<Choice> = self.rule_sets.iter().enumerate().map(|(k, r)| Choice(k, r.name.clone())).collect();
        if names != self.rule_names {
            self.rule_names = names;
        }
        let amounts: Vec<f32> = self.rules().map(|r| r.clashes.iter().map(|c| match c.kind { ClashKind::Hard => c.tolerance_mm, ClashKind::Clearance => c.clearance_mm, ClashKind::Sight => c.sight_m, ClashKind::Frame => c.frame_reach_mm }).collect()).unwrap_or_default();
        // what is typed stays as typed while it says the same amount
        let same = |typed: &String, amount: f32| typed.trim().replace(',', ".").parse::<f32>().ok() == Some(amount);
        if amounts.len() != self.amounts.len() || !self.amounts.iter().zip(&amounts).all(|(t, a)| same(t, *a) || t.trim().is_empty() || t.ends_with(['.', ','])) {
            self.amounts = amounts.iter().map(|a| a.to_string()).collect();
        }
        let shares: Vec<f32> = self.rules().map(|r| r.clashes.iter().map(|c| c.sight_blocked_pct).collect()).unwrap_or_default();
        if shares.len() != self.sight_shares.len() || !self.sight_shares.iter().zip(&shares).all(|(t, v)| same(t, *v) || t.trim().is_empty() || t.ends_with(['.', ','])) {
            self.sight_shares = shares.iter().map(|v| v.to_string()).collect();
        }
        if let Some(r) = self.rules().map(|r| r.rooms.clone()) {
            let values = [r.room_height, r.door_width, r.door_height, r.escape_distance, r.threshold, r.ramp_run, r.turning_circle, r.door_space, r.compartment_area];
            if self.room_amounts.len() != 9 || !self.room_amounts.iter().zip(values).all(|(t, v)| same(t, v) || t.trim().is_empty() || t.ends_with(['.', ','])) {
                self.room_amounts = values.iter().map(|v| v.to_string()).collect();
            }
        }
        if let Some(mm) = self.rules().map(|r| r.matrix_tolerance_mm) {
            let typed = &self.matrix_amount;
            if !(same(typed, mm) || (!typed.is_empty() && typed.ends_with(['.', ',']))) {
                self.matrix_amount = mm.to_string();
            }
        }
    }

    /// A model changed: the clash tests run again when the rule set asks for it and there are
    /// clashes of the models as they were.
    fn model_changed_impl(&mut self) {
        if !self.clashes.is_empty() && self.rules().is_some_and(|r| r.auto_rerun) {
            self.rerun = true;
        }
    }

    /// Whether the clash tests are to run again; asked once.
    fn rerun_due(&mut self) -> bool {
        std::mem::take(&mut self.rerun)
    }

    /// The model was only drawn again (its points recoloured): no new run.
    fn same_model(&mut self) {
        self.rerun = false;
    }

    /// How many issues are not closed.
    fn open_issues(&self) -> usize {
        self.issues.topics.iter().filter(|t| !closed(&t.status)).count()
    }
}

fn closed(status: &str) -> bool {
    matches!(status.to_ascii_lowercase().as_str(), "closed" | "resolved" | "done")
}
