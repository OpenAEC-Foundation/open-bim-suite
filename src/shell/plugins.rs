//! Plug-ins: programs of others that add a tab to the ribbon (`docs/architecture/plugins.md`). A
//! folder with a manifest is installed from the settings; it does nothing until the user switches
//! it on there. Each command runs as a process of its own (`run.rs`) that works in the app through
//! the control port (`remote/pass.rs`). It has the user's rights on this computer, and the page
//! says so. Only the person at the window installs, switches on and starts one: what an assistant
//! or a plug-in presses in the window does not (see [`Studio::ui_command`]).

mod manifest;
mod run;
mod store;
#[cfg(test)]
mod tests;

use super::ribbon_data::RibbonPart;
use super::{Msg, SettingsPage, Studio};
use crate::app::Status;
use crate::b2::{has, large, small};
use crate::product::RibbonPage;
use crate::remote::pass::{self, Pass};
use iced::widget::{column, row};
use iced::{Element, Task};
use manifest::{Entry, Needs};
use openaec_ui::design::command::Command;
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use store::Installed;

#[derive(Debug, Clone)]
pub enum PluginsMsg {
    /// Asks for the folder of a plug-in to install, or of the next version of the one with this id.
    Pick(Option<&'static str>),
    /// The folder chosen.
    Install(PathBuf),
    /// The folder chosen for plug-in (by its id): it takes the place of the one there is.
    Update(&'static str, PathBuf),
    /// Plug-in (by its id) on or off.
    Turn(&'static str, bool),
    /// The button to take it off this computer: asks first, then does.
    Remove(&'static str),
    /// A command of a plug-in: started, or stopped while it runs.
    Run(&'static str, &'static str),
    Ended(run::Ended),
}

/// The plug-ins of this computer.
#[derive(Default)]
pub(super) struct Plugins {
    /// Where they are kept; none without preferences.
    dir: Option<PathBuf>,
    all: Vec<Installed>,
    /// The folders there that hold no plug-in, with why.
    broken: Vec<(String, String)>,
    runs: Vec<run::Run>,
    /// The one that goes when its button is pressed again.
    asked: Option<&'static str>,
    /// What was last done on the page, or why not.
    notice: Option<Result<String, String>>,
}

/// A text that is there as long as the program: the ribbon and the commands take no other. Each
/// is kept once.
fn kept(text: &str) -> &'static str {
    static TEXTS: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut texts = TEXTS.lock().unwrap_or_else(PoisonError::into_inner);
    let texts = texts.get_or_insert_default();
    if let Some(known) = texts.get(text).copied() {
        return known;
    }
    let new: &'static str = Box::leak(text.to_string().into_boxed_str());
    texts.insert(new);
    new
}

fn command_id(plugin: &str, command: &str) -> &'static str {
    kept(&format!("plugin.{plugin}.{command}"))
}

/// Whether plug-ins are for this window: not where the environment manages the program.
fn allowed(l: Language) -> Result<(), String> {
    match crate::managed::managed() || crate::managed::confined() {
        true => Err(l.text("In deze omgeving kunnen geen plug-ins draaien.", "Plug-ins cannot run in this environment.").into()),
        false => Ok(()),
    }
}

impl Plugins {
    /// The plug-ins beside the preferences in `settings`.
    pub fn read(settings: &Path, l: Language) -> Self {
        let mut plugins = Self { dir: Some(settings.join("plugins")), ..Self::default() };
        plugins.again(l);
        plugins
    }

    fn again(&mut self, l: Language) {
        if let Some(dir) = &self.dir {
            (self.all, self.broken) = store::list(dir, l);
        }
    }

    fn one(&self, id: &str) -> Option<&Installed> {
        self.all.iter().find(|p| p.manifest.id == id)
    }

    fn on(&self) -> impl Iterator<Item = &Installed> {
        self.all.iter().filter(|p| p.on && allowed(Language::English).is_ok())
    }

    fn stop(&mut self, id: &str) {
        self.runs.retain(|run| run.plugin != id);
    }
}

impl Studio {
    /// The ribbon tabs of the plug-ins that are on, for the product shown.
    pub(super) fn plugin_pages(&self) -> Vec<RibbonPage> {
        let product = self.product().key();
        self.plugins.on().filter(|p| p.manifest.products.is_empty() || p.manifest.products.iter().any(|k| k == product)).map(|p| RibbonPage::Plugin(kept(&p.manifest.id))).collect()
    }

    pub(super) fn plugin_label(&self, id: &'static str) -> &'static str {
        self.plugins.one(id).map_or(id, |p| kept(p.manifest.tab.label.of(self.l())))
    }

    /// The groups on the tab of a plug-in.
    pub(super) fn plugin_groups(&self, id: &str) -> Vec<(&'static str, Vec<RibbonPart>)> {
        let l = self.l();
        let Some(plugin) = self.plugins.on().find(|p| p.manifest.id == id) else { return Vec::new() };
        let parts = |entries: &[Entry]| {
            let mut parts: Vec<RibbonPart> = Vec::new();
            for entry in entries {
                let id = command_id(id, &entry.id);
                match parts.last_mut() {
                    _ if entry.large => parts.push(RibbonPart::Large(id)),
                    // (small ones in columns of three)
                    Some(RibbonPart::Smalls(ids)) if ids.len() < 3 => ids.push(id),
                    _ => parts.push(RibbonPart::Smalls(vec![id])),
                }
            }
            parts
        };
        plugin.manifest.tab.groups.iter().map(|g| (kept(g.label.of(l)), parts(&g.commands))).collect()
    }

    /// The commands of the plug-ins that are on; one that runs shows so, and its button stops it.
    pub(super) fn plugin_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        for plugin in self.plugins.on() {
            let id = kept(&plugin.manifest.id);
            for entry in plugin.manifest.entries() {
                let command = kept(&entry.id);
                let icon = entry.icon.as_deref().filter(|icon| has(icon)).unwrap_or("project.folder");
                let running = self.plugins.runs.iter().any(|r| r.plugin == id && r.command == command);
                let there = match entry.needs {
                    None => true,
                    Some(Needs::Model) => self.app.model.is_some(),
                    Some(Needs::Selection) => self.has_selection(),
                };
                let made = Command::new(command_id(id, command), kept(entry.label.of(l)), Msg::Plugins(PluginsMsg::Run(id, command))).icon(small(icon), large(icon)).toggle(running).enabled(there || running);
                list.push(match &entry.detail {
                    Some(detail) => made.detail(kept(detail.of(l))),
                    None => made,
                });
            }
        }
    }

    pub(super) fn read_plugins(&mut self) {
        let l = self.l();
        self.plugins.asked = None;
        self.plugins.notice = None;
        self.plugins.again(l);
    }

    pub(super) fn plugins_message(&mut self, message: PluginsMsg) -> Task<Msg> {
        let l = self.l();
        if let PluginsMsg::Ended(end) = message {
            self.plugin_ended(end);
            return Task::none();
        }
        if self.pressed_from_outside {
            self.app.status = Status::Error(l.text("Een plug-in installeren, aanzetten of starten doe je zelf in het venster.", "Installing, switching on and starting a plug-in is for the person at the window.").into());
            return Task::none();
        }
        if let PluginsMsg::Run(plugin, command) = message {
            return self.run_plugin(plugin, command).unwrap_or_else(|why| {
                self.app.status = Status::Error(why);
                Task::none()
            });
        }
        if let PluginsMsg::Pick(of) = message {
            let title = l.text("Map van de plug-in", "Folder of the plug-in");
            return crate::app::ask_path(crate::app::dialog_titled(title), crate::app::Asked::Folder, move |folder| match (folder, of) {
                (Some(folder), Some(id)) => Msg::Plugins(PluginsMsg::Update(id, folder)),
                (Some(folder), None) => Msg::Plugins(PluginsMsg::Install(folder)),
                (None, _) => Msg::SettingsPage(SettingsPage::Plugins),
            });
        }
        // the tab shown stays where it was among those that remain
        let page = self.ribbon_page();
        let asked = self.plugins.asked.take();
        let Some(dir) = self.plugins.dir.clone() else { return Task::none() };
        let done: Result<Option<String>, String> = (|| match message {
            PluginsMsg::Install(from) => {
                allowed(l)?;
                // (its programs cannot be replaced while they run)
                if let Ok((new, _)) = manifest::Manifest::read(&from, l) {
                    self.plugins.stop(&new.id);
                }
                store::install(&dir, &from, l)?;
                Ok(Some(l.text("Geïnstalleerd. De plug-in doet niets tot je hem aanzet.", "Installed. The plug-in does nothing until you switch it on.").into()))
            }
            PluginsMsg::Update(id, from) => {
                allowed(l)?;
                let (new, _) = manifest::Manifest::read(&from, l)?;
                if new.id != id {
                    return Err(format!("{} {}", l.text("In deze map staat een andere plug-in:", "This folder holds another plug-in:"), new.id));
                }
                self.plugins.stop(id);
                store::install(&dir, &from, l)?;
                Ok(Some(l.text("Bijgewerkt. De plug-in staat uit tot je hem weer aanzet.", "Updated. The plug-in is off until you switch it on again.").into()))
            }
            PluginsMsg::Turn(id, on) => {
                if on {
                    allowed(l)?;
                } else {
                    self.plugins.stop(id);
                }
                let one = self.plugins.one(id).ok_or_else(|| id.to_string())?;
                store::turn(&dir, one, on).map(|()| None)
            }
            PluginsMsg::Remove(id) if asked == Some(id) => {
                self.plugins.stop(id);
                let one = self.plugins.one(id).ok_or_else(|| id.to_string())?;
                store::remove(&dir, one).map(|()| Some(l.text("De plug-in is verwijderd.", "The plug-in was removed.").into()))
            }
            PluginsMsg::Remove(id) => {
                self.plugins.asked = Some(id);
                Ok(None)
            }
            PluginsMsg::Pick(_) | PluginsMsg::Run(..) | PluginsMsg::Ended(_) => Ok(None),
        })();
        self.plugins.notice = done.transpose();
        self.plugins.again(l);
        self.show_ribbon_page(page);
        Task::none()
    }

    fn run_plugin(&mut self, plugin: &'static str, command: &'static str) -> Result<Task<Msg>, String> {
        let l = self.l();
        // while it runs its button stops it
        if let Some(run) = self.plugins.runs.iter().find(|r| r.plugin == plugin && r.command == command) {
            run.stop();
            return Ok(Task::none());
        }
        allowed(l)?;
        let one = self.plugins.on().find(|p| p.manifest.id == plugin).ok_or_else(|| l.text("Deze plug-in staat uit.", "This plug-in is off.").to_string())?;
        if !store::same(one) {
            self.plugins.again(l);
            return Err(l.text("Deze plug-in is veranderd sinds je hem aanzette. Zet hem opnieuw aan in de instellingen.", "This plug-in changed since you switched it on. Switch it on again in the settings.").into());
        }
        let port = pass::port().ok_or_else(|| l.text("Dit venster neemt geen opdrachten aan, dus een plug-in kan er niet in werken.", "This window takes no commands, so a plug-in cannot work in it.").to_string())?;
        let program = one.manifest.program(&one.folder, l)?;
        let what = run::Start { program, args: one.manifest.runs().get(1..).unwrap_or_default(), folder: &one.folder, command, language: l.code(), port, pass: Pass::new() };
        let (tell, told) = iced::futures::channel::mpsc::unbounded();
        let run = run::start(what, plugin, command, move |end| {
            let _ = tell.unbounded_send(end);
        })?;
        self.app.status = Status::Loaded(format!("{}: {}", one.manifest.name, l.text("bezig", "running")));
        self.plugins.runs.push(run);
        Ok(Task::run(told, |end| Msg::Plugins(PluginsMsg::Ended(end))))
    }

    fn plugin_ended(&mut self, end: run::Ended) {
        let l = self.l();
        // (stopped with the plug-in switched off or removed: there is nobody to speak of)
        let Some(at) = self.plugins.runs.iter().position(|r| r.number == end.number) else { return };
        let run = self.plugins.runs.remove(at);
        let name = self.plugins.one(run.plugin).map_or(run.plugin.to_string(), |p| p.manifest.name.clone());
        self.app.status = match end.said {
            _ if end.stopped => Status::Loaded(format!("{name}: {}", l.text("gestopt", "stopped"))),
            Ok(said) if said.is_empty() => Status::Loaded(format!("{name}: {}", l.text("klaar", "done"))),
            Ok(said) => Status::Loaded(format!("{name}: {said}")),
            Err(why) => Status::Error(format!("{name}: {why}")),
        };
    }

    pub(super) fn plugins_page(&self, look: Look) -> Element<'_, Msg> {
        let l = self.l();
        let send = Msg::Plugins;
        let mut page = column![
            w::body(look, l.text(
                "Een plug-in is een programma van iemand anders. Het draait met jouw rechten op deze computer: het kan je bestanden lezen, wijzigen en versturen. Zet alleen een plug-in aan van een maker die je vertrouwt.",
                "A plug-in is a program of somebody else. It runs with your rights on this computer: it can read, change and send your files. Only switch on a plug-in of a maker you trust.",
            )),
        ]
        .spacing(10);
        if let Err(why) = allowed(l) {
            return page.push(w::secondary(look, why)).into();
        }
        page = page.push(w::button(look, l.text("Map van een plug-in installeren", "Install the folder of a plug-in"), K::Secondary, D::Compact, None, self.plugins.dir.is_some().then_some(send(PluginsMsg::Pick(None)))));
        if let Some(notice) = &self.plugins.notice {
            let (Ok(text) | Err(text)) = notice;
            page = page.push(match notice {
                Ok(_) => w::secondary(look, text.as_str()),
                Err(_) => w::body(look, text.as_str()).color(look.color.error),
            });
        }
        if self.plugins.all.is_empty() {
            page = page.push(w::secondary(look, l.text("Er zijn nog geen plug-ins geïnstalleerd.", "No plug-ins are installed yet.")));
        }
        for plugin in &self.plugins.all {
            let m = &plugin.manifest;
            let id = kept(&m.id);
            let mut entry = column![w::checkbox(look, &format!("{} {}", m.name, m.version), plugin.on, Some(move |on| Msg::Plugins(PluginsMsg::Turn(id, on))))].spacing(4);
            let about: Vec<&str> = m.publisher.as_deref().into_iter().chain(m.description.as_ref().map(|d| d.of(l))).collect();
            if !about.is_empty() {
                entry = entry.push(w::secondary(look, about.join(" · ")));
            }
            // what it starts, and from where
            entry = entry.push(w::secondary(look, format!("{} {}", l.text("Start:", "Starts:"), m.runs().join(" "))));
            entry = entry.push(w::secondary(look, plugin.folder.display().to_string()));
            let asked = self.plugins.asked == Some(id);
            let label = if asked { l.text("Verwijderen bevestigen", "Confirm removal") } else { l.text("Verwijderen", "Remove") };
            entry = entry.push(
                row![
                    w::button(look, l.text("Bijwerken", "Update"), K::Quiet, D::Compact, None, Some(send(PluginsMsg::Pick(Some(id))))),
                    w::button(look, label, if asked { K::Danger } else { K::Quiet }, D::Compact, None, Some(send(PluginsMsg::Remove(id)))),
                ]
                .spacing(8),
            );
            page = page.push(entry);
        }
        for (folder, why) in &self.plugins.broken {
            let place = self.plugins.dir.as_ref().map_or_else(|| folder.clone(), |dir| dir.join(folder).display().to_string());
            page = page.push(w::secondary(look, format!("{place}: {why}")));
        }
        page.into()
    }
}
