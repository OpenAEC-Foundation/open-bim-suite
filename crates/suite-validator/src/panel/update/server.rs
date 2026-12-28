//! What is shared: the BCF server and the folder of the project.

use super::*;

#[easy_ext::ext(ServerEventsExt)]
pub(super) impl App {
    fn on_server(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
            Event::Setup(open) => self.collab.setup_open = open,
            Event::Server(0, typed) => self.collab.server.base = typed,
            Event::Server(_, typed) => self.collab.server.token = typed,
            Event::ServerConnect => {
                let (base, token) = (self.collab.server.base.clone(), self.collab.server.token.clone());
                if base.trim().is_empty() {
                    return Task::none();
                }
                self.collab.running = true;
                return job(move || {
                    Event::ServerSaid(crate::collab::bcf_api::version(&base, &token).and_then(|version| {
                        let server = crate::collab::bcf_api::Server { base, token, version: version.clone(), ..Default::default() };
                        Ok((version, crate::collab::bcf_api::projects(&server)?))
                    }))
                });
            }
            Event::ServerSaid(said) => {
                self.collab.running = false;
                match said {
                    Ok((version, projects)) => {
                        self.collab.server.version = version;
                        if projects.is_empty() {
                            self.collab_note(Tone::Warning, l.text("De server heeft geen projecten voor dit token.", "The server has no projects for this token."));
                        }
                        self.collab.server_projects = projects;
                    }
                    Err(e) => self.collab_note(Tone::Error, format!("{}: {e}", l.text("BCF-server", "BCF server"))),
                }
            }
            Event::ServerProject(id, name) => {
                self.collab.server.project = id;
                self.collab.server.project_name = name;
                self.collab.server_projects.clear();
                self.collab.server_removed.clear();
                self.collab.server_seen.clear();
                if let (Some(file), Ok(bytes)) = (server_file(), serde_json::to_vec_pretty(&self.collab.server)) {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(file, bytes);
                }
                return self.collab_handle(Event::ServerSync);
            }
            Event::ServerSync => {
                if !self.collab.server.ready() || self.collab.running {
                    return Task::none();
                }
                self.collab.running = true;
                let (server, mut issues, removed, mut seen) = (self.collab.server.clone(), self.collab.issues.clone(), std::mem::take(&mut self.collab.server_removed), self.collab.server_seen.clone());
                // with issues ticked, those are the ones that go; the rest waits
                let ticked = self.collab.issues_ticked();
                return job(move || Event::ServerSynced(Box::new(crate::collab::bcf_api::sync(&server, &mut issues, &removed, &mut seen, &ticked).map(|done| (issues, done, seen)))));
            }
            Event::ServerSynced(done) => {
                self.collab.running = false;
                match *done {
                    Ok((issues, done, seen)) => {
                        self.collab.server_seen = seen;
                        // what was written here while it ran stays: the next time brings it over
                        let mut issues = issues;
                        for mine in &self.collab.issues.topics {
                            match issues.topics.iter_mut().find(|t| t.guid == mine.guid) {
                                Some(theirs) if mine.modified_date > theirs.modified_date => *theirs = mine.clone(),
                                None => issues.topics.push(mine.clone()),
                                _ => {}
                            }
                        }
                        let before = std::mem::replace(&mut self.collab.issues, issues);
                        let from = if self.collab.server.project_name.is_empty() { self.collab.server.base.clone() } else { self.collab.server.project_name.clone() };
                        self.collab.overview = Some(Overview::of(&from, &before, &self.collab.issues));
                        if self.collab.topic.as_ref().is_some_and(|g| !self.collab.issues.topics.iter().any(|t| &t.guid == g)) {
                            self.collab.topic = None;
                        }
                        self.collab.issues_changed |= done.pulled > 0;
                        self.collab_note(Tone::Success, format!("{}: {} {} · {} {}", l.text("BCF-server", "BCF server"), done.pulled, l.text("opgehaald", "taken over"), done.pushed, if self.collab.issues_ticked().is_empty() { l.text("weggeschreven", "written") } else { l.text("weggeschreven (alleen wat is aangevinkt)", "written (only what is ticked)") }));
                    }
                    Err(e) => self.collab_note(Tone::Error, format!("{}: {e}", l.text("BCF-server", "BCF server"))),
                }
            }
            Event::ServerOff => {
                self.collab.server = Default::default();
                self.collab.server_projects.clear();
                if let Some(file) = server_file() {
                    let _ = std::fs::remove_file(file);
                }
            }
            Event::ShareFolder => {
                self.collab.dialog_open = true;
                return Task::perform(async { rfd::AsyncFileDialog::new().pick_folder().await.map(|f| f.path().to_path_buf()) }, |folder| Message::Collab(Event::ShareFolderIs(folder)));
            }
            Event::ShareFolderIs(folder) => {
                self.collab.dialog_open = false;
                if let Some(folder) = folder {
                    if let Some(file) = share_file() {
                        let _ = std::fs::write(file, folder.display().to_string());
                    }
                    self.collab.share_folder = Some(folder);
                    self.collab.share_known.clear();
                    self.collab_sync(true);
                }
            }
            Event::Unshare => {
                self.collab.share_folder = None;
                self.collab_daily_look();
                if let Some(file) = share_file() {
                    let _ = std::fs::remove_file(file);
                }
            }
            Event::Sync => self.collab_sync(true),
            Event::Daily(on) => {
                let Some(folder) = self.collab.share_folder.clone() else { return Task::none() };
                if let Err(e) = crate::collab::daily::want(&folder, on) {
                    self.collab_note(Tone::Error, format!("{}: {e}", l.text("Delen lukt niet", "Sharing failed")));
                }
                self.collab_daily_look();
                // what was checked already today is in it at once
                self.collab_daily(true, self.collab.clash_ran.is_some());
            }
            Event::DailyOpen(open) => self.collab.daily_open = open,
            Event::DailyCopy => {
                let Some((_, text)) = self.collab.daily_last.clone() else { return Task::none() };
                self.collab_note(Tone::Info, l.text("De samenvatting staat op het klembord.", "The summary is on the clipboard."));
                return iced::clipboard::write(text);
            }
            Event::DailyMail => {
                if let Some(address) = self.collab_daily_mail() {
                    if let Err(e) = suite_app::app::common::visit::visit(&address) {
                        self.collab_note(Tone::Error, format!("{}: {e}", l.text("Er opent geen mailprogramma", "No mail program opens")));
                    }
                }
            }
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
    }
}
