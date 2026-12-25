//! The settings page Connect with AI: whether an AI agent may use the app, what happens to its
//! commands while the app is closed, and the folders it may use (`remote/choice.rs`). What is
//! chosen is kept at once and holds from the next command on. The OpenAEC launcher, when it is
//! there, decides for all apps; the page then only shows it. On top stands the sentence to give an
//! assistant, which connects itself with it.

use super::{Msg, Studio};
use crate::remote::choice::{self, Choice, Settings, WhenClosed};
use iced::widget::{column, row};
use iced::{Element, Task};
use openaec_ui::design::Look;
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum AgentsMsg {
    Allow(bool),
    WhenClosed(WhenClosed),
    /// Asks for the folder to open from, or (`true`) to write in.
    Pick(bool),
    /// The folder chosen; `None` is the folder Documents again.
    Folder(bool, Option<PathBuf>),
    /// Puts the sentence for an assistant on the clipboard.
    Copy,
}

impl Studio {
    /// Where the choice is kept: the folder every OpenAEC tool keeps it in. (In a test, with the
    /// preferences of that test; without preferences what was chosen is only remembered.)
    fn agents_dir(&self) -> Option<PathBuf> {
        let beside = self.prefs_path.as_deref().and_then(Path::parent)?;
        if cfg!(test) { Some(beside.to_path_buf()) } else { choice::dir() }
    }

    /// Reads the choice again: the launcher may have changed it.
    pub(super) fn read_agents(&mut self) {
        if let Some(dir) = self.agents_dir() {
            self.agents = Choice::now(&dir);
        }
        self.agents_sentence = self.connect_sentence();
    }

    /// What an assistant is given to connect itself: the command line of the suite, beside the
    /// app, asked to connect.
    fn connect_sentence(&self) -> String {
        let program = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(format!("suite-cli{}", std::env::consts::EXE_SUFFIX)))).map_or_else(|| "suite-cli".to_string(), |p| p.display().to_string());
        format!("{} \"{program}\" connect", self.l().text("Koppel jezelf aan Open BIM Suite. Voer dit uit:", "Connect yourself to Open BIM Suite. Run this:"))
    }

    pub(super) fn agents_message(&mut self, message: AgentsMsg) -> Task<Msg> {
        self.read_agents();
        if matches!(message, AgentsMsg::Copy) {
            return iced::clipboard::write(self.connect_sentence());
        }
        if self.agents.launcher {
            return Task::none();
        }
        let mut chosen = self.agents.settings.clone();
        match message {
            AgentsMsg::Pick(writes) => {
                let title = if writes { self.l().text("Map om in te schrijven", "Folder to write in") } else { self.l().text("Map om uit te openen", "Folder to open from") };
                return Task::perform(async move { rfd::AsyncFileDialog::new().set_title(title).pick_folder().await.map(|f| f.path().to_path_buf()) }, move |folder| match folder {
                    Some(folder) => Msg::Agents(AgentsMsg::Folder(writes, Some(folder))),
                    None => Msg::SettingsPage(super::SettingsPage::Agents),
                });
            }
            AgentsMsg::Copy => {}
            AgentsMsg::Allow(on) => chosen.allow = on,
            AgentsMsg::WhenClosed(what) => chosen.when_app_closed = what,
            AgentsMsg::Folder(writes, folder) => {
                let folder = folder.map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                *(if writes { &mut chosen.write_folder } else { &mut chosen.read_folder }) = folder;
            }
        }
        self.keep_agents(chosen);
        Task::none()
    }

    fn keep_agents(&mut self, chosen: Settings) {
        let kept = self.agents_dir().map_or(Ok(()), |dir| chosen.save(&dir));
        match kept {
            Ok(()) => self.agents.settings = chosen,
            Err(why) => self.app.status = crate::app::Status::Error(format!("{}: {why}", self.l().text("De keuze is niet bewaard", "The choice was not kept"))),
        }
    }

    pub(super) fn agents_page(&self, look: Look) -> Element<'_, Msg> {
        let l = self.l();
        let (chosen, free) = (&self.agents.settings, !self.agents.launcher);
        let mut page = column![
            w::secondary(look, l.text(
                "Een AI-assistent, zoals Claude, kan in de suite werken. Je ziet wat hij doet en maakt het ongedaan met Ctrl+Z. Geef hem deze zin; hij koppelt zichzelf.",
                "An AI assistant, such as Claude, can work in the suite. You see what it does and take it back with Ctrl+Z. Give it this sentence; it connects itself.",
            )),
            row![
                iced::widget::container(w::text_field(look, l.text("Zin voor je assistent", "Sentence for your assistant"), &self.agents_sentence, None::<fn(String) -> Msg>, D::Compact, None)).width(iced::Length::Fill),
                w::button(look, l.text("Kopiëren", "Copy"), K::Secondary, D::Compact, None, Some(Msg::Agents(AgentsMsg::Copy))),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
            w::checkbox(look, l.text("AI-agents mogen deze app gebruiken", "AI agents may use this app"), chosen.allow, free.then_some(|on| Msg::Agents(AgentsMsg::Allow(on)))),
        ]
        .spacing(8);
        if !free {
            page = page.push(w::secondary(look, l.text("De OpenAEC-launcher bepaalt dit voor alle apps. Wijzig het daar.", "The OpenAEC launcher decides this for all apps. Change it there.")));
        }
        page = page.push(w::mono_label(look, l.text("Als de app dicht is", "While the app is closed")));
        for what in choice::WHEN_CLOSED {
            let label = match what {
                WhenClosed::Launch => l.text("De app starten", "Start the app"),
                WhenClosed::Headless => l.text("Zonder venster werken", "Work without a window"),
                WhenClosed::Error => l.text("Niets doen: de agent vraagt je de app te openen", "Do nothing: the agent asks you to open the app"),
            };
            page = page.push(w::radio(look, label, what, Some(chosen.when_app_closed), |what| Msg::Agents(AgentsMsg::WhenClosed(what))));
        }
        page = page.push(w::mono_label(look, l.text("Mappen", "Folders")));
        for (writes, label, folder) in [(false, l.text("Openen uit", "Open from"), &chosen.read_folder), (true, l.text("Schrijven in", "Write in"), &chosen.write_folder)] {
            // (with none chosen it is the folder Documents, as in every OpenAEC tool)
            let every = folder.trim().is_empty();
            let shown = if every { l.text("Documenten", "Documents") } else { folder.as_str() };
            let pick = w::button(look, l.text("Kiezen", "Choose"), K::Secondary, D::Compact, None, free.then_some(Msg::Agents(AgentsMsg::Pick(writes))));
            let clear = w::button(look, l.text("Documenten", "Documents"), K::Quiet, D::Compact, None, (free && !every).then_some(Msg::Agents(AgentsMsg::Folder(writes, None))));
            page = page.push(w::property_row(look, label, column![w::body(look, shown), row![pick, clear].spacing(6)].spacing(4).into()));
        }
        page.push(w::secondary(look, l.text(
            "Buiten de gekozen mappen kan een agent niets openen of opslaan.",
            "Outside the folders chosen an agent can open and save nothing.",
        )))
        .into()
    }
}
