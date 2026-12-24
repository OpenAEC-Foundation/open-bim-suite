//! Design options and variants of the modelled project (see `bim_core::options`) in the Modeller:
//! the elements the variant shown leaves out are parked, so the 3D view, the plans, the schedules
//! and the exports, which all read the model, follow the variant by themselves; a new element goes
//! into the option being edited.
//!
//! - **In the explorer**: a branch of the design options (the base first; a click edits one) and
//!   a branch of the variants ("Base only" first; a click shows one).
//! - **In the right pane**, while nothing is selected: the options with their name and group,
//!   the variants with the options they build, and whether the project is kept in Git with its
//!   history; with modelled elements selected, the option they belong to and what takes them away.
//! - **Saved** in one file (the definitions in an attribute of the project, the elements left out
//!   with them), or kept in Git: a base file, a file per option and a file per variant
//!   (`export::variants`), committed at every save (`project_git`).

use crate::ext::modeller::*;
use crate::app::kinds::modeller::explorer::ExplorerMessage;
use crate::app::kinds::modeller::options::{DesignSaved, OptionField, OptionsMessage};
use crate::app::{prop_row, App, Message, Status, FONT_BOLD};
use crate::explorer::ExplorerRow;
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::options::{DesignOptions, OptionsRefusal};
use bim_core::{ElementId, PlanarDef, Shape};
use glam::DVec2;
use iced::widget::text::Wrapping;
use iced::widget::{button, checkbox, column, container, row, text, text_input, Column};
use iced::{Center, Element as Widget, Fill, Padding, Task};
use openaec_ui::design::a11y;
use openaec_ui::Language;
use serde_json::{json, Value};
use std::path::Path;

/// The path of the project's node that holds the definitions of its options and variants.
const OPTIONS_NODE: &str = "openaec-options";

/// What a variant (or the base) holds: its elements without the joins, and the volume of its walls
/// and of its slabs (m³).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantities {
    pub elements: usize,
    pub walls: f64,
    pub slabs: f64,
}

/// The quantities of `model`.
pub fn quantities(model: &bim_core::Model) -> Quantities {
    counted(model, model.volumes())
}

fn counted(model: &bim_core::Model, (walls, slabs): (f64, f64)) -> Quantities {
    Quantities { elements: model.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).count(), walls, slabs }
}

/// The quantities of `model`, whose elements show as `kept` has them: added up, no body is made
/// for it. The window asks this while it draws.
pub fn quantities_shown(model: &bim_core::Model, kept: &crate::Kept) -> Quantities {
    let known = |e: &bim_core::Element| kept.shown.get(&e.id).map(|s| s.as_ref().and_then(|s| s.first()).map_or(0.0, |s| s.volume));
    counted(model, model.volumes_of(known).unwrap_or_else(|| model.volumes()))
}

/// A refusal of the options, in the interface language.
pub fn refusal_text(r: OptionsRefusal, l: Language) -> &'static str {
    match r {
        OptionsRefusal::EmptyName => l.text("Een naam is nodig.", "A name is needed."),
        OptionsRefusal::NameTaken => l.text("Die naam bestaat al.", "That name is taken."),
        OptionsRefusal::NoOption => l.text("Die ontwerpoptie bestaat niet.", "There is no such design option."),
        OptionsRefusal::NoVariant => l.text("Die variant bestaat niet.", "There is no such variant."),
        OptionsRefusal::ViewOnly => l.text("Dit bestand is een samengestelde variant van het project: alleen bekijken. Bewerk het project vanuit het basisbestand.", "This file is a variant put together from the project's files: it is for viewing only. Edit the project from its base file."),
    }
}

/// What Git said (the fixed English texts of `project_git` and of the browser build), in the
/// interface language; Git's own words for a refusal are left as they are.
fn git_note_text(note: &str, l: Language) -> String {
    match note {
        "Git is not installed: the files are saved, not committed." => l.text("Git is niet geïnstalleerd: de bestanden zijn opgeslagen, niet vastgelegd.", "Git is not installed: the files are saved, not committed.").into(),
        "Git has no user.name or user.email: set them (git config --global) to commit." => l.text("Git heeft geen user.name of user.email: stel ze in (git config --global) om vast te leggen.", "Git has no user.name or user.email: set them (git config --global) to commit.").into(),
        "Git is not available in the browser." => l.text("Git is niet beschikbaar in de browser.", "Git is not available in the browser.").into(),
        other => other.to_string(),
    }
}

/// The project's node with the definitions of `options`.
fn options_node(options: &DesignOptions) -> Value {
    json!({ "path": OPTIONS_NODE, "attributes": { crate::export::ifcx::OPTIONS: options } })
}

/// The files of a project kept in Git, as they are to be written: the base file's name, and each
/// file's path (relative to the base file's folder) with its content.
#[derive(Debug, Clone)]
pub struct DesignPlan {
    pub base_name: String,
    pub files: Vec<(String, Value)>,
}

/// The definitions of options and variants a base file `file` holds.
fn options_in(file: &Value) -> Option<DesignOptions> {
    file.get("data")?.as_array()?.iter().find_map(|n| n["attributes"].get(crate::export::ifcx::OPTIONS)).and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// `file` without the node of the options' definitions: what is left is the base itself.
fn without_options(file: &Value) -> Value {
    let mut file = file.clone();
    if let Some(data) = file.get_mut("data").and_then(Value::as_array_mut) {
        data.retain(|n| n["attributes"].get(crate::export::ifcx::OPTIONS).is_none());
    }
    file
}

/// What a save changes in the files of the project in `folder`, written as `plan` says, as a
/// commit says it; empty when it changes nothing. `old` reads a file as it is now.
pub fn change_message(plan: &DesignPlan, old: &dyn Fn(&str) -> Option<Vec<u8>>, stale: &[(String, Value)]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let stem = Path::new(&plan.base_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut any = false;
    for (path, file) in &plan.files {
        let before = old(path);
        let changed = before.as_deref().is_none_or(|b| !crate::export::variants::same_content(b, file));
        any |= changed;
        let marker = |key: &str| file["data"].as_array().and_then(|d| d.iter().find_map(|n| n["attributes"].get(key).cloned()));
        if *path == plan.base_name {
            let Some(before) = before else {
                parts.push(format!("project '{stem}' started"));
                continue;
            };
            let base_same = crate::export::variants::same_content(serde_json::to_vec(&without_options(&serde_json::from_slice(&before).unwrap_or(Value::Null))).unwrap_or_default().as_slice(), &without_options(file));
            if !base_same {
                parts.push("base changed".into());
            }
            let was = serde_json::from_slice::<Value>(&before).ok().and_then(|v| options_in(&v));
            let now = options_in(file);
            let shown = |o: &Option<DesignOptions>| o.as_ref().and_then(|o| o.active.clone());
            if was.is_some() && shown(&was) != shown(&now) {
                parts.push(match shown(&now) {
                    Some(v) => format!("variant '{v}' shown"),
                    None => "base shown".into(),
                });
            }
        } else if let Some(m) = marker(crate::export::ifcx::OPTION_LAYER) {
            let name = m["name"].as_str().unwrap_or_default();
            if before.is_none() {
                parts.push(format!("option '{name}' added"));
            } else if changed {
                parts.push(format!("option '{name}' changed"));
            }
        } else if let Some(m) = marker(crate::export::ifcx::VARIANT) {
            let name = m["name"].as_str().unwrap_or_default();
            if before.is_none() {
                parts.push(format!("variant '{name}' added"));
            } else if changed {
                parts.push(format!("variant '{name}' changed"));
            }
        }
    }
    for (_, file) in stale {
        any = true;
        let marker = |key: &str| file["data"].as_array().and_then(|d| d.iter().find_map(|n| n["attributes"].get(key).cloned()));
        if let Some(m) = marker(crate::export::ifcx::OPTION_LAYER) {
            parts.push(format!("option '{}' removed", m["name"].as_str().unwrap_or_default()));
        } else if let Some(m) = marker(crate::export::ifcx::VARIANT) {
            parts.push(format!("variant '{}' removed", m["name"].as_str().unwrap_or_default()));
        }
    }
    if !any {
        return String::new();
    }
    if parts.is_empty() {
        parts.push("options changed".into());
    }
    format!("Save: {}", parts.join(", "))
}

/// The files of the project's options and variants in `folder` that `plan` no longer has: those
/// whose marker says they belong to its base file.
#[cfg(not(target_arch = "wasm32"))]
fn stale_files(folder: &Path, plan: &DesignPlan) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for sub in ["options", "variants"] {
        let Ok(entries) = std::fs::read_dir(folder.join(sub)) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".ifcx") {
                continue;
            }
            let rel = format!("{sub}/{name}");
            if plan.files.iter().any(|(p, _)| *p == rel) {
                continue;
            }
            let Some(file) = std::fs::read(entry.path()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
            if crate::export::variants::layer_of(&file).as_deref() == Some(plan.base_name.as_str()) {
                out.push((rel, file));
            }
        }
    }
    out
}

/// Writes the files of `plan` next to the base file `path` (an unchanged one is left as it is),
/// removes the files of options and variants that are gone, and commits them when `git`.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_design_save(path: &Path, plan: &DesignPlan, git: bool) -> Result<DesignSaved, String> {
    let start = web_time::Instant::now();
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let stale = stale_files(&folder, plan);
    let message = change_message(plan, &|rel| std::fs::read(folder.join(rel)).ok(), &stale);
    let mut written = 0;
    for (rel, file) in &plan.files {
        let target = folder.join(rel);
        if std::fs::read(&target).ok().is_some_and(|b| crate::export::variants::same_content(&b, file)) {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Cannot save {rel}: {e}"))?;
        }
        let text = crate::export::variants::git_text(file);
        crate::export::write_file(&target, true, |out| out.write_all(text.as_bytes())).map_err(|e| format!("Cannot save {rel}: {e}"))?;
        written += 1;
    }
    for (rel, _) in &stale {
        std::fs::remove_file(folder.join(rel)).map_err(|e| format!("Cannot remove {rel}: {e}"))?;
    }
    let commit = if !git {
        Ok(None)
    } else if message.is_empty() {
        Ok(None)
    } else {
        crate::project_git::commit(&folder, &[plan.base_name.as_str(), "options", "variants"], &message).map_err(|p| p.reason())
    };
    Ok(DesignSaved { path: path.to_path_buf(), seconds: start.elapsed().as_secs_f32(), written, message, commit })
}

#[easy_ext::ext(DesignOptionsExt)]
pub impl App {
    /// The elements added since the options last looked go into the option being edited; joins
    /// follow their elements and go into none.
    fn options_take_new(&mut self) {
        let top = self.modeller.options.all(&self.modeller.model).map(|e| e.id.0).max().unwrap_or(0);
        if let Some(editing) = self.modeller.options.editing.clone() {
            let seen = self.modeller.options_seen;
            let options = &self.modeller.options;
            let new: Vec<ElementId> = self.modeller.model.iter().filter(|e| e.id.0 > seen && !matches!(e.shape, Shape::Connection(_)) && options.option_of(e.id).is_none()).map(|e| e.id).collect();
            if !new.is_empty() {
                let _ = self.modeller.options.assign(&new, Some(&editing));
            }
        }
        self.modeller.options_seen = top;
        // an element removed from the project is in no option any more
        self.modeller.options.forget_missing(&self.modeller.model);
    }

    /// The choice of options changed: the model shows it, and is shown again.
    fn options_follow(&mut self) {
        self.modeller.options.apply(&mut self.modeller.model);
        self.show_modelled();
    }

    /// The node with the definitions of the options in the file of the project, with the elements
    /// the variant shown leaves out (a file of its own holds them all); none without options.
    fn options_node_of_file(&self) -> Option<Value> {
        let o = &self.modeller.options;
        (!o.is_empty() || o.git).then(|| options_node(o))
    }

    /// The project file of `elements` in the place of the modelled elements, as the view shows it.
    fn built_project_of(&mut self, elements: bim_core::Model) -> crate::model::Model {
        let kept = std::mem::replace(&mut self.modeller.model, elements);
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let made = viewer_layers_of(&self.modeller.model, &levels, &self.library);
        let built = self.built_project(made, &levels);
        self.modeller.model = kept;
        built
    }

    /// The files of the project kept in Git with its base file named `base_name`: the base, a file
    /// per option and a file per variant.
    fn design_plan(&mut self, base_name: &str) -> DesignPlan {
        use crate::export::ifcx::write_value;
        use crate::export::variants::{option_file, option_layer, variant_file, variant_layer};
        let options = self.modeller.options.clone();
        let document = self.document_now();
        let shown = self.modeller.model.clone();
        // the base: every element of no option, also those an option takes away
        let base_view = self.built_project_of(options.model_of(&shown, &[]));
        let mut base = write_value(&base_view, &document, base_name, true);
        // its options without the elements left out: the files of the options hold them
        let lean = DesignOptions { parked: Vec::new(), ..options.clone() };
        if let Some(data) = base.get_mut("data").and_then(Value::as_array_mut) {
            data.retain(|n| n["attributes"].get(crate::export::ifcx::OPTIONS).is_none());
            data.push(options_node(&lean));
        }
        let mut files = Vec::new();
        for o in &options.options {
            let full_model = options.model_of(&shown, std::slice::from_ref(&o.id));
            // the joins of its elements to base elements, which a base element holds
            let joins: Vec<u64> = full_model
                .iter()
                .filter_map(|e| match &e.shape {
                    Shape::Connection(c) if options.option_of(c.primary).is_none() && options.option_of(c.secondary) == Some(o.id.as_str()) => Some(e.id.0),
                    _ => None,
                })
                .collect();
            let full_view = self.built_project_of(full_model);
            let full = write_value(&full_view, &document, base_name, true);
            let elements: Vec<u64> = o.elements.iter().map(|e| e.0).collect();
            let removed: Vec<u64> = o.removes.iter().map(|e| e.0).collect();
            files.push((option_file(&o.id), option_layer(base_name, &o.id, &o.name, &full, &base, &elements, &removed, &joins)));
        }
        for v in &options.variants {
            files.push((variant_file(&v.name), variant_layer(base_name, &v.name, &options.choice_of(Some(&v.name)))));
        }
        files.insert(0, (base_name.to_string(), base));
        DesignPlan { base_name: base_name.to_string(), files }
    }

    /// Saving a project kept in Git to `path`: its files are written and committed beside the
    /// window, and the answer comes as a message. None when the project is not kept in Git (it is
    /// saved as one file, as any).
    fn save_design_options_impl(&mut self, path: &Path) -> Option<Task<Message>> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = path;
            None
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let ifcx = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ifcx"));
            if !self.modeller.options.git || !ifcx || self.modeller.shown.is_none() || self.modeller.options_ui.composed {
                return None;
            }
            let base_name = path.file_name()?.to_string_lossy().into_owned();
            let plan = self.design_plan(&base_name);
            self.status = Status::Saving { file: base_name, since: web_time::Instant::now() };
            let path = path.to_path_buf();
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(run_design_save(&path, &plan, true));
            });
            Some(Task::perform(async move { rx.await.unwrap_or_else(|_| Err("save thread stopped".to_string())) }, |r| Message::Explorer(ExplorerMessage::Options(OptionsMessage::Saved(r)))))
        }
    }

    /// As a save to `path` does, at once (the tests and the remote control wait for it).
    #[cfg(not(target_arch = "wasm32"))]
    fn save_design_now(&mut self, path: &Path) -> Result<DesignSaved, String> {
        let base_name = path.file_name().ok_or("a file name is needed")?.to_string_lossy().into_owned();
        let plan = self.design_plan(&base_name);
        let saved = run_design_save(path, &plan, self.modeller.options.git);
        let _ = self.design_saved(saved.clone());
        saved
    }

    /// A save of a project kept in Git is done: it is the project's file from now on, and the
    /// status says what was committed, or why not.
    fn design_saved(&mut self, result: Result<DesignSaved, String>) -> Task<Message> {
        match result {
            Ok(saved) => {
                self.modeller.file = Some(saved.path.clone());
                // its files are of its own making: nothing of the opened one is kept in them
                self.opened = Default::default();
                if !matches!(self.save_target, Some(crate::app::SaveTarget::Model(..))) {
                    self.save_target = Some(crate::app::SaveTarget::Model(saved.path.clone(), self.save_schema));
                }
                let task = self.update(Message::Saved(Ok((saved.path.clone(), saved.seconds))));
                self.modeller.options_ui.git_note = saved.commit.as_ref().err().cloned();
                let said = match &saved.commit {
                    Ok(Some(hash)) => format!("; committed {}: {}", hash.get(..7).unwrap_or(hash), saved.message),
                    Ok(None) => "; nothing changed to commit".to_string(),
                    Err(e) => format!("; {e}"),
                };
                if let Status::Loaded(s) = &mut self.status {
                    s.push_str(&said);
                }
                self.refresh_history();
                task
            }
            Err(e) => self.update(Message::Saved(Err(e))),
        }
    }

    /// The history of the project's files in Git, newest first, read again.
    fn refresh_history(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(file) = self.modeller.file.clone().filter(|_| self.modeller.options.git) else {
                self.modeller.options_ui.history.clear();
                return;
            };
            let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.modeller.options_ui.history = crate::project_git::history(&folder, &[name.as_str(), "options", "variants"], 20).unwrap_or_default();
        }
    }

    /// Keeping the project in Git switched on: a checkout is made of its folder when it is none,
    /// and what stands in the way of a commit is said.
    fn git_switched_on(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.modeller.options_ui.git_note = Some("Git is not available in the browser.".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use crate::project_git as git;
            if !git::installed() {
                self.modeller.options_ui.git_note = Some(git::GitProblem::NotInstalled.reason());
                return;
            }
            let Some(folder) = self.modeller.file.as_ref().and_then(|f| f.parent()).map(Path::to_path_buf) else {
                self.modeller.options_ui.git_note = None;
                return;
            };
            self.modeller.options_ui.git_note = git::init(&folder).and_then(|_| git::identity(&folder)).err().map(|p| p.reason());
            self.refresh_history();
        }
    }

    /// Takes over the options and variants a file defines (`definition`, when it has them), and
    /// for a project kept in Git the elements of the files of its options beside `path`. A file
    /// that is a variant's or an option's own (`composed`) shows what it composes and keeps no
    /// options. Shows the choice of the options.
    fn adopt_options(&mut self, definition: Option<&Value>, path: &Path, composed: bool) {
        self.modeller.options_ui = Default::default();
        self.modeller.options_ui.composed = composed;
        if composed {
            self.modeller.options_ui.viewed = Some(path.to_path_buf());
            // the joins of elements its options take away
            let gone: Vec<ElementId> = self
                .modeller
                .model
                .iter()
                .filter(|e| matches!(&e.shape, Shape::Connection(c) if self.modeller.model.get(c.primary).is_none() || self.modeller.model.get(c.secondary).is_none()))
                .map(|e| e.id)
                .collect();
            for id in gone {
                self.modeller.model.remove(id);
            }
            self.modeller.options = DesignOptions::default();
        } else if let Some(options) = definition.and_then(|d| serde_json::from_value::<DesignOptions>(d.clone()).ok()) {
            self.modeller.options = options;
            if self.modeller.options.git {
                let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
                let ids: Vec<String> = self.modeller.options.options.iter().map(|o| o.id.clone()).collect();
                for id in ids {
                    let Some(file) = std::fs::read(folder.join(crate::export::variants::option_file(&id))).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
                    for d in crate::export::variants::definitions_of(&file) {
                        if let Ok(element) = serde_json::from_value::<bim_core::Element>(d) {
                            if self.modeller.model.get(element.id).is_none() && !self.modeller.options.parked.iter().any(|p| p.id == element.id) {
                                self.modeller.model.insert(element);
                            }
                        }
                    }
                }
            }
            self.modeller.options.apply(&mut self.modeller.model);
        }
        self.modeller.options_seen = self.modeller.options.all(&self.modeller.model).map(|e| e.id.0).max().unwrap_or(0);
    }

    /// A message of the design options and variants.
    fn options_message(&mut self, message: OptionsMessage) {
        let ui = &mut self.modeller.options_ui;
        ui.refusal = None;
        let done = |app: &mut App, r: Result<(), OptionsRefusal>| {
            if let Err(r) = r {
                app.modeller.options_ui.refusal = Some(r);
            }
            app.modeller.touched = true;
        };
        match message {
            OptionsMessage::Show(on) => ui.shown = on,
            OptionsMessage::NewOptionName(t) => ui.new_option = t,
            OptionsMessage::NewOptionGroup(t) => ui.new_group = t,
            OptionsMessage::NewVariantName(t) => ui.new_variant = t,
            OptionsMessage::AddOption => {
                let name = ui.new_option.clone();
                let group = Some(ui.new_group.trim().to_string()).filter(|g| !g.is_empty());
                match self.modeller.options.add_option(&name, group.as_deref()) {
                    Ok(_) => {
                        self.modeller.options_ui.new_option.clear();
                        self.modeller.options_ui.new_group.clear();
                        done(self, Ok(()));
                    }
                    Err(r) => done(self, Err(r)),
                }
            }
            OptionsMessage::AddVariant => {
                let name = ui.new_variant.clone();
                let choice = self.modeller.options.choice();
                let choice: Vec<&str> = choice.iter().map(String::as_str).collect();
                match self.modeller.options.add_variant(&name, &choice) {
                    Ok(()) => {
                        self.modeller.options_ui.new_variant.clear();
                        let _ = self.modeller.options.activate(Some(name.trim()));
                        done(self, Ok(()));
                        self.options_follow();
                    }
                    Err(r) => done(self, Err(r)),
                }
            }
            OptionsMessage::Typed(id, field, t) => ui.typing = Some((id, field, t)),
            OptionsMessage::TypedDone => {
                if let Some((id, field, t)) = ui.typing.take() {
                    let r = match field {
                        OptionField::Name => self.modeller.options.rename_option(&id, &t),
                        OptionField::Group => {
                            let g = t.trim();
                            self.modeller.options.set_group(&id, (!g.is_empty()).then_some(g))
                        }
                    };
                    done(self, r);
                    self.options_follow();
                }
            }
            OptionsMessage::DeleteOption(id) => {
                // an option with elements asks what becomes of them first
                if self.modeller.options.option(&id).is_some_and(|o| !o.elements.is_empty()) {
                    self.modeller.options_ui.deleting = Some(id);
                } else {
                    let r = self.modeller.options.delete_option(&id, &mut self.modeller.model).map(|_| ());
                    done(self, r);
                    self.options_follow();
                }
            }
            OptionsMessage::ConfirmDelete(id, keep) => {
                ui.deleting = None;
                let r = if keep { self.modeller.options.dissolve_option(&id).map(|_| ()) } else { self.modeller.options.delete_option(&id, &mut self.modeller.model).map(|_| ()) };
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::CancelDelete => ui.deleting = None,
            OptionsMessage::Edit(id) => {
                let r = self.modeller.options.edit(id.as_deref());
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::Activate(name) => {
                let r = self.modeller.options.activate(name.as_deref());
                // what is shown is the variant, not an option edited apart from it
                if r.is_ok() {
                    self.modeller.options.editing = None;
                }
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::InVariant(variant, option, on) => {
                let r = self.modeller.options.set_in_variant(&variant, &option, on);
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::DeleteVariant(name) => {
                let r = self.modeller.options.delete_variant(&name);
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::AssignSelected(to) => {
                let ids: Vec<ElementId> = self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| !matches!(e.shape, Shape::Connection(_)))).collect();
                let r = self.modeller.options.assign(&ids, to.as_deref());
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::RemoveSelected(option, removed) => {
                let ids = self.selected_modelled();
                let r = self.modeller.options.set_removed(&option, &ids, removed).map(|_| ());
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::RestoreAll(option) => {
                let all: Vec<ElementId> = self.modeller.options.option(&option).map(|o| o.removes.iter().copied().collect()).unwrap_or_default();
                let r = self.modeller.options.set_removed(&option, &all, false).map(|_| ());
                done(self, r);
                self.options_follow();
            }
            OptionsMessage::Git(on) => {
                self.modeller.options.git = on;
                self.modeller.touched = true;
                if on {
                    self.git_switched_on();
                } else {
                    self.modeller.options_ui.git_note = None;
                    self.modeller.options_ui.history.clear();
                }
                // the project file says it
                self.show_modelled();
            }
            // answered in the update, which can give a task
            OptionsMessage::Saved(_) => {}
        }
    }

    /// The rows of the design options and the variants in the explorer.
    fn options_rows(&self, rows: &mut Vec<ExplorerRow>, l: Language) {
        let o = &self.modeller.options;
        let open = |key: &str| self.modeller.explorer_open.contains(key);
        let mark = |on: bool, word: &str| if on { word.to_string() } else { String::new() };
        let editing = l.text("in bewerking", "editing");
        rows.push(ExplorerRow { depth: 1, key: "options".into(), label: l.text("Ontwerpopties", "Design options").into(), beside: String::new(), count: Some(o.options.len()), open: Some(open("options")), picked: false, on_click: ExplorerMessage::Toggle("options".into()) });
        if open("options") {
            rows.push(ExplorerRow { depth: 2, key: String::new(), label: l.text("Basis", "Base").into(), beside: mark(o.editing.is_none(), editing), count: None, open: None, picked: o.editing.is_none(), on_click: ExplorerMessage::Options(OptionsMessage::Edit(None)) });
            for option in &o.options {
                let on = o.editing.as_deref() == Some(option.id.as_str());
                let beside = match (&option.group, on) {
                    (Some(g), true) => format!("{g} · {editing}"),
                    (Some(g), false) => g.clone(),
                    (None, on) => mark(on, editing),
                };
                rows.push(ExplorerRow { depth: 2, key: String::new(), label: option.name.clone(), beside, count: None, open: None, picked: on, on_click: ExplorerMessage::Options(OptionsMessage::Edit(Some(option.id.clone()))) });
            }
        }
        let shown = l.text("getoond", "shown");
        rows.push(ExplorerRow { depth: 1, key: "variants".into(), label: l.text("Varianten", "Variants").into(), beside: String::new(), count: Some(o.variants.len()), open: Some(open("variants")), picked: false, on_click: ExplorerMessage::Toggle("variants".into()) });
        if open("variants") {
            rows.push(ExplorerRow { depth: 2, key: String::new(), label: l.text("Alleen de basis", "Base only").into(), beside: mark(o.active.is_none(), shown), count: None, open: None, picked: o.active.is_none(), on_click: ExplorerMessage::Options(OptionsMessage::Activate(None)) });
            for v in &o.variants {
                let on = o.active.as_deref() == Some(v.name.as_str());
                rows.push(ExplorerRow { depth: 2, key: String::new(), label: v.name.clone(), beside: mark(on, shown), count: None, open: None, picked: on, on_click: ExplorerMessage::Options(OptionsMessage::Activate(Some(v.name.clone()))) });
            }
        }
    }

    /// The design options and variants in the right pane, while nothing is selected in the
    /// Modeller.
    fn options_panel(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        if !self.annotates || self.modeller.shown.is_none() {
            return None;
        }
        let o = &self.modeller.options;
        let ui = &self.modeller.options_ui;
        let send = |m: OptionsMessage| Message::Explorer(ExplorerMessage::Options(m));
        let press = |label: String, m: OptionsMessage| -> Widget<'_, Message> { a11y::named(button(text(label.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(send(m)), a11y::Role::Button, label) };
        let small = |s: String| text(s).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph);
        let heading = |s: &str| text(s.to_string()).size(12).font(FONT_BOLD).color(p.text);
        let mut rows = Column::new().spacing(5);
        if ui.composed {
            rows = rows.push(small(l.text("Dit bestand is een samengestelde variant: alleen bekijken.", "This file is a composed variant: for viewing only.").into()));
        }
        // Git
        rows = rows.push(checkbox(o.git).label(l.text("In Git bijhouden", "Keep in Git")).on_toggle(move |on| send(OptionsMessage::Git(on))).size(14).text_size(12));
        if let Some(note) = &ui.git_note {
            rows = rows.push(small(git_note_text(note, l)));
        }
        if o.git && self.modeller.file.is_none() {
            rows = rows.push(small(l.text("Sla het project op als IFCX om de eerste versie vast te leggen.", "Save the project as IFCX to commit its first version.").into()));
        }
        if o.git && !ui.history.is_empty() {
            rows = rows.push(heading(l.text("Geschiedenis", "History")));
            for c in ui.history.iter().take(12) {
                let date = c.date.get(..16).unwrap_or(&c.date).replace('T', " ");
                rows = rows.push(column![text(c.subject.clone()).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph), small(format!("{} · {} · {date}", c.short(), c.by))].spacing(1));
            }
        }
        // the options
        rows = rows.push(heading(l.text("Ontwerpopties", "Design options")));
        let typed = |id: &str, f: OptionField, now: &str| ui.typing.as_ref().filter(|(i, g, _)| i == id && *g == f).map_or(now.to_string(), |t| t.2.clone());
        for option in &o.options {
            let id = option.id.clone();
            let editing = o.editing.as_deref() == Some(id.as_str());
            let (i1, i2) = (id.clone(), id.clone());
            let name = text_input("", &typed(&id, OptionField::Name, &option.name)).on_input(move |t| send(OptionsMessage::Typed(i1.clone(), OptionField::Name, t))).on_submit(send(OptionsMessage::TypedDone)).size(12).padding([2, 6]);
            let group = text_input(l.text("Groep", "Group"), &typed(&id, OptionField::Group, option.group.as_deref().unwrap_or(""))).on_input(move |t| send(OptionsMessage::Typed(i2.clone(), OptionField::Group, t))).on_submit(send(OptionsMessage::TypedDone)).size(12).padding([2, 6]).width(90);
            let count = format!("{} {} · {} {}", option.elements.len(), l.text("elementen", "elements"), option.removes.len(), l.text("weggehaald", "taken away"));
            rows = rows.push(row![name, group].spacing(4).align_y(Center)).push(small(count));
            let edit = if editing { press(l.text("Stop bewerken", "Stop editing").into(), OptionsMessage::Edit(None)) } else { press(l.text("Bewerken", "Edit").into(), OptionsMessage::Edit(Some(id.clone()))) };
            let mut buttons = row![edit, press(l.text("Verwijderen", "Delete").into(), OptionsMessage::DeleteOption(id.clone()))].spacing(4);
            if !option.removes.is_empty() {
                buttons = buttons.push(press(l.text("Niets weghalen", "Take nothing away").into(), OptionsMessage::RestoreAll(id.clone())));
            }
            rows = rows.push(buttons.wrap());
            // the option to be removed has elements: what becomes of them
            if ui.deleting.as_deref() == Some(id.as_str()) {
                let question = l.text("Wat gebeurt er met de elementen van '{name}' ({n})?", "What becomes of the elements of '{name}' ({n})?").replace("{name}", &option.name).replace("{n}", &option.elements.len().to_string());
                rows = rows.push(text(question).size(12).color(p.accent).wrapping(Wrapping::WordOrGlyph));
                rows = rows.push(row![
                    press(l.text("Naar de basis verplaatsen", "Move to the base").into(), OptionsMessage::ConfirmDelete(id.clone(), true)),
                    press(l.text("Mee verwijderen", "Delete them").into(), OptionsMessage::ConfirmDelete(id.clone(), false)),
                    press(l.text("Annuleren", "Cancel").into(), OptionsMessage::CancelDelete),
                ].spacing(4).wrap());
            }
        }
        let new_name = text_input(l.text("Nieuwe optie", "New option"), &ui.new_option).on_input(move |t| send(OptionsMessage::NewOptionName(t))).on_submit(send(OptionsMessage::AddOption)).size(12).padding([2, 6]);
        let new_group = text_input(l.text("Groep", "Group"), &ui.new_group).on_input(move |t| send(OptionsMessage::NewOptionGroup(t))).on_submit(send(OptionsMessage::AddOption)).size(12).padding([2, 6]).width(90);
        rows = rows.push(row![new_name, new_group].spacing(4).align_y(Center)).push(press(l.text("Optie toevoegen", "Add option").into(), OptionsMessage::AddOption));
        if !o.options.is_empty() {
            rows = rows.push(small(l.text("Opties in één groep sluiten elkaar uit.", "Options in one group exclude each other.").into()));
        }
        // the variants
        rows = rows.push(heading(l.text("Varianten", "Variants")));
        let shown = |name: Option<&str>| o.active.as_deref() == name;
        rows = rows.push(checkbox(shown(None)).label(l.text("Alleen de basis", "Base only")).on_toggle(move |_| send(OptionsMessage::Activate(None))).size(14).text_size(12));
        for v in &o.variants {
            let name = v.name.clone();
            let n1 = name.clone();
            rows = rows.push(row![
                container(checkbox(shown(Some(&name))).label(name.clone()).on_toggle(move |_| send(OptionsMessage::Activate(Some(n1.clone())))).size(14).text_size(12)).width(Fill),
                press(l.text("Verwijderen", "Delete").into(), OptionsMessage::DeleteVariant(name.clone())),
            ].spacing(4).align_y(Center));
            let mut built = Column::new().spacing(2).padding(Padding { top: 0.0, right: 0.0, bottom: 2.0, left: 22.0 });
            for option in &o.options {
                let (vn, oid) = (name.clone(), option.id.clone());
                built = built.push(checkbox(v.options.contains(&option.id)).label(option.name.clone()).on_toggle(move |on| send(OptionsMessage::InVariant(vn.clone(), oid.clone(), on))).size(13).text_size(11));
            }
            rows = rows.push(built);
        }
        let new_variant = text_input(l.text("Nieuwe variant", "New variant"), &ui.new_variant).on_input(move |t| send(OptionsMessage::NewVariantName(t))).on_submit(send(OptionsMessage::AddVariant)).size(12).padding([2, 6]);
        rows = rows.push(new_variant).push(press(l.text("Variant van het getoonde toevoegen", "Add variant of what is shown").into(), OptionsMessage::AddVariant));
        // what the variant shown holds
        let q = quantities_shown(&self.modeller.model, &self.modeller.kept);
        rows = rows.push(prop_row(p, l.text("Elementen", "Elements").into(), q.elements.to_string()))
            .push(prop_row(p, l.text("Wanden (m³)", "Walls (m³)").into(), format!("{:.2}", q.walls)))
            .push(prop_row(p, l.text("Vloeren (m³)", "Slabs (m³)").into(), format!("{:.2}", q.slabs)));
        if let Some(r) = ui.refusal {
            rows = rows.push(text(refusal_text(r, l)).size(12).color(p.accent));
        }
        Some(container(rows).padding([2, 8]).into())
    }

    /// The option the selected modelled elements belong to, and the options that take them away.
    fn option_of_selection(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        if !self.annotates {
            return None;
        }
        let o = &self.modeller.options;
        if o.options.is_empty() {
            return None;
        }
        let ids: Vec<ElementId> = self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| !matches!(e.shape, Shape::Connection(_)))).collect();
        let first = *ids.first()?;
        let send = |m: OptionsMessage| Message::Explorer(ExplorerMessage::Options(m));
        let press = |label: String, m: OptionsMessage| -> Widget<'_, Message> { a11y::named(button(text(label.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(send(m)), a11y::Role::Button, label) };
        let belongs = |id: ElementId| o.option_of(id).and_then(|i| o.option(i)).map_or(l.text("Basis", "Base").to_string(), |o| o.name.clone());
        let all_same = ids.iter().all(|id| o.option_of(*id) == o.option_of(first));
        let mut rows = Column::new().spacing(5);
        rows = rows.push(prop_row(p, l.text("Hoort bij", "Belongs to").into(), if all_same { belongs(first) } else { "…".into() }));
        rows = rows.push(text(l.text("Verplaatsen naar", "Move to")).size(12).color(p.text_secondary));
        let mut to = row![press(l.text("Basis", "Base").into(), OptionsMessage::AssignSelected(None))].spacing(4);
        for option in &o.options {
            to = to.push(press(option.name.clone(), OptionsMessage::AssignSelected(Some(option.id.clone()))));
        }
        rows = rows.push(to.wrap());
        // base elements an option takes away
        if ids.iter().all(|id| o.option_of(*id).is_none()) {
            rows = rows.push(text(l.text("Weggehaald door", "Taken away by")).size(12).color(p.text_secondary));
            for option in &o.options {
                let on = ids.iter().all(|id| option.removes.contains(id));
                let oid = option.id.clone();
                rows = rows.push(checkbox(on).label(option.name.clone()).on_toggle(move |v| send(OptionsMessage::RemoveSelected(oid.clone(), v))).size(14).text_size(12));
            }
        }
        Some(container(rows).padding([2, 8]).into())
    }

    /// The design options and variants for the remote control: `action` list (the default),
    /// add_option (name, group), add_variant (name, options), assign (ids, option: none for the
    /// base), take_away (option, ids, removed), edit (option), activate (variant), git (on),
    /// delete_option (option), delete_variant (variant), housing_demo, quantities (variant).
    fn options_command(&mut self, a: &Value) -> Result<Value, String> {
        let s = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
        let ids = || -> Vec<ElementId> { a.get("ids").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_u64).map(ElementId).collect()).unwrap_or_default() };
        let refused = |r: OptionsRefusal| r.reason().to_string();
        match a.get("action").and_then(Value::as_str).unwrap_or("list") {
            "list" => {}
            "add_option" => {
                let id = self.modeller.options.add_option(&s("name").unwrap_or_default(), s("group").as_deref()).map_err(refused)?;
                self.modeller.touched = true;
                return Ok(json!({ "id": id }));
            }
            "add_variant" => {
                let options: Vec<String> = a.get("options").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
                let options: Vec<&str> = options.iter().map(String::as_str).collect();
                self.modeller.options.add_variant(&s("name").unwrap_or_default(), &options).map_err(refused)?;
                self.modeller.touched = true;
            }
            "assign" => {
                self.modeller.options.assign(&ids(), s("option").as_deref()).map_err(refused)?;
                self.modeller.touched = true;
                self.options_follow();
            }
            "take_away" => {
                let option = s("option").ok_or("option: the id of the option")?;
                let removed = a.get("removed").and_then(Value::as_bool).unwrap_or(true);
                self.modeller.options.set_removed(&option, &ids(), removed).map_err(refused)?;
                self.modeller.touched = true;
                self.options_follow();
            }
            "edit" => self.options_message(OptionsMessage::Edit(s("option"))),
            "activate" => {
                self.modeller.options.activate(s("variant").as_deref()).map_err(refused)?;
                self.options_message(OptionsMessage::Activate(s("variant")));
            }
            "git" => self.options_message(OptionsMessage::Git(a.get("on").and_then(Value::as_bool).unwrap_or(true))),
            "delete_option" => {
                let id = s("option").ok_or("option: the id of the option")?;
                // an option with elements: `elements` says what becomes of them, "base" or "delete"
                if self.modeller.options.option(&id).is_some_and(|o| !o.elements.is_empty()) {
                    let keep = match s("elements").as_deref() {
                        Some("base") => true,
                        Some("delete") => false,
                        _ => return Err("the option has elements: elements is \"base\" (move them to the base) or \"delete\"".into()),
                    };
                    self.options_message(OptionsMessage::ConfirmDelete(id, keep));
                } else {
                    self.options_message(OptionsMessage::DeleteOption(id));
                }
            }
            "delete_variant" => self.options_message(OptionsMessage::DeleteVariant(s("variant").ok_or("variant: its name")?)),
            "housing_demo" => self.add_housing_demo(),
            "quantities" => {
                let choice = self.modeller.options.choice_of(s("variant").as_deref());
                let q = quantities(&self.modeller.options.model_of(&self.modeller.model, &choice));
                return Ok(json!({ "elements": q.elements, "walls_m3": q.walls, "slabs_m3": q.slabs }));
            }
            other => return Err(format!("unknown action '{other}': list, add_option, add_variant, assign, take_away, edit, activate, git, delete_option, delete_variant, housing_demo, quantities")),
        }
        if let Some(r) = self.modeller.options_ui.refusal {
            return Err(r.reason().into());
        }
        let o = &self.modeller.options;
        let q = quantities_shown(&self.modeller.model, &self.modeller.kept);
        Ok(json!({
            "options": o.options.iter().map(|x| json!({ "id": x.id, "name": x.name, "group": x.group, "elements": x.elements.iter().map(|e| e.0).collect::<Vec<_>>(), "takes_away": x.removes.iter().map(|e| e.0).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "variants": o.variants.iter().map(|v| json!({ "name": v.name, "options": v.options })).collect::<Vec<_>>(),
            "active": o.active,
            "editing": o.editing,
            "git": o.git,
            "git_note": self.modeller.options_ui.git_note,
            "shown": { "elements": q.elements, "walls_m3": q.walls, "slabs_m3": q.slabs },
        }))
    }

    /// A terraced house with design options, to try them on: the base two storeys of 5.4 by 9 m
    /// (walls on the centre line, 3 m a storey), and the options a dormer, an extension at the rear
    /// of 1.2 m or of 2.4 m (one group: one or the other; each takes the rear wall of the ground
    /// floor away) and a garage; the variants Basis, Comfort (dormer and the extension of 1.2 m)
    /// and Maximaal (dormer, the extension of 2.4 m and the garage). Basis is shown.
    fn add_housing_demo(&mut self) {
        // what the demo names follows the language of the window, as it is when it is made
        let l = crate::app::generated_language();
        let (ground_name, first_name) = (l.text("Begane grond", "Ground floor"), l.text("Eerste verdieping", "First floor"));
        let (wall_name, slab_name) = (l.text("Wand", "Wall"), l.text("Vloer", "Slab"));
        let group = l.text("uitbouw", "extension");
        self.new_model(ground_name);
        if let Ok(index) = self.document.add_level(first_name, 3.0) {
            if let Some(path) = self.document.levels().get(index).map(|l| l.path.clone()) {
                self.level_added(&path);
            }
        }
        let level = |app: &App, name: &str| app.document.levels().iter().find(|l| l.name == name).map(|l| l.path.clone());
        let (ground, first) = (level(self, ground_name), level(self, first_name));
        let p = DVec2::new;
        let wall = move |app: &mut App, on: &Option<String>, a: DVec2, b: DVec2, base: f64, height: f64| {
            let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base, height }, thickness: crate::WALL_THICKNESS, openings: Vec::new(), build_up: None });
            app.add_element(wall_name, on.clone(), shape).expect("the demo evaluates")
        };
        let slab = move |app: &mut App, on: &Option<String>, lo: DVec2, hi: DVec2, top: f64| {
            let outline = vec![lo, p(hi.x, lo.y), hi, p(lo.x, hi.y)];
            let form = PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None };
            app.add_element(slab_name, on.clone(), Shape::Planar(PlanarDef { form, thickness: crate::SLAB_THICKNESS, openings: Vec::new(), build_up: None })).expect("the demo evaluates")
        };
        let ring = |app: &mut App, on: &Option<String>, corners: &[DVec2], base: f64, height: f64| {
            for (k, a) in corners.iter().enumerate() {
                wall(app, on, *a, corners[(k + 1) % corners.len()], base, height);
            }
        };
        let (w, d) = (5.4, 9.0);
        // the base: two storeys of walls, and the ground floor, the first floor and the roof
        wall(self, &ground, p(0.0, 0.0), p(w, 0.0), 0.0, 3.0);
        wall(self, &ground, p(w, 0.0), p(w, d), 0.0, 3.0);
        let rear = wall(self, &ground, p(w, d), p(0.0, d), 0.0, 3.0);
        wall(self, &ground, p(0.0, d), p(0.0, 0.0), 0.0, 3.0);
        ring(self, &first, &[p(0.0, 0.0), p(w, 0.0), p(w, d), p(0.0, d)], 3.0, 3.0);
        let (lo, hi) = (p(-0.1, -0.1), p(w + 0.1, d + 0.1));
        slab(self, &ground, lo, hi, 0.0);
        slab(self, &first, lo, hi, 3.0);
        slab(self, &first, lo, hi, 6.25);
        let option = |app: &mut App, name: &str, group: Option<&str>| -> String {
            let id = app.modeller.options.add_option(name, group).expect("a new name");
            app.options_message(OptionsMessage::Edit(Some(id.clone())));
            id
        };
        // a dormer on the roof
        let dormer = option(self, l.text("Dakkapel", "Dormer"), None);
        ring(self, &first, &[p(1.2, 3.0), p(4.2, 3.0), p(4.2, 5.0), p(1.2, 5.0)], 6.25, 2.5);
        slab(self, &first, p(1.1, 2.9), p(4.3, 5.1), 9.0);
        // the extensions at the rear, one or the other, each in the place of the rear wall
        let extension = |app: &mut App, name: &str, depth: f64| -> String {
            let id = option(app, name, Some(group));
            let back = d + depth;
            wall(app, &ground, p(w, d), p(w, back), 0.0, 3.0);
            wall(app, &ground, p(w, back), p(0.0, back), 0.0, 3.0);
            wall(app, &ground, p(0.0, back), p(0.0, d), 0.0, 3.0);
            slab(app, &ground, p(-0.1, d + 0.1), p(w + 0.1, back + 0.1), 0.0);
            slab(app, &ground, p(-0.1, d + 0.1), p(w + 0.1, back + 0.1), 3.25);
            let _ = app.modeller.options.set_removed(&id, &[rear], true);
            id
        };
        let short = extension(self, l.text("Uitbouw 1,2 m", "Extension 1.2 m"), 1.2);
        let long = extension(self, l.text("Uitbouw 2,4 m", "Extension 2.4 m"), 2.4);
        // a garage apart, behind the garden
        let garage = option(self, l.text("Garage", "Garage"), None);
        ring(self, &ground, &[p(0.0, 14.0), p(3.0, 14.0), p(3.0, 20.0), p(0.0, 20.0)], 0.0, 2.7);
        slab(self, &ground, p(-0.1, 13.9), p(3.1, 20.1), 0.0);
        slab(self, &ground, p(-0.1, 13.9), p(3.1, 20.1), 2.95);
        self.options_message(OptionsMessage::Edit(None));
        let o = &mut self.modeller.options;
        let _ = o.add_variant("Basis", &[]);
        let _ = o.add_variant("Comfort", &[&dormer, &short]);
        let _ = o.add_variant("Maximaal", &[&dormer, &long, &garage]);
        self.options_message(OptionsMessage::Activate(Some("Basis".into())));
        self.settle_modelled();
    }
}

/// The layers of `model` made anew, as the view shows them.
fn viewer_layers_of(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library) -> crate::ViewerLayers {
    crate::viewer_layers(model, levels, library)
}
