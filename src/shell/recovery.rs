//! A copy of the work not saved, kept against a crash.
//!
//! Every minute each open project with modelled work not saved is written as an IFCX file into
//! `recovery` beside the preferences, named `<process>-<project>-<name>.ifcx`; a project with
//! nothing unsaved has its copy removed. Closing the window (saved, or Don't save) removes the
//! copies of this run. Copies left by a run that ended otherwise (a crash, a power cut) are
//! offered at the next start: recovered, each is copied into the Documents folder under its name
//! with "(recovered …)" and opened in a tab of its own; or thrown away, when that is chosen. The
//! offer closed without an answer keeps them for the next start.

use super::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A copy older than this whose run is not this one is left over: its run would have written it
/// again by now.
const LEFT_OVER: Duration = Duration::from_secs(150);

/// The copies in `dir` that a run other than this one left, older than `age`.
pub(super) fn left_over(dir: &Path, age: Duration) -> Vec<PathBuf> {
    let mine = format!("{}-", std::process::id());
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| crate::loaders::has_extension(p, &["ifcx"]))
        .filter(|p| !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&mine)))
        .filter(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e >= age))
        .collect();
    out.sort();
    out
}

/// The name a copy was written under: what follows its process and project.
pub(super) fn name_of(copy: &Path) -> String {
    let file = copy.file_stem().and_then(|n| n.to_str()).unwrap_or("model");
    file.splitn(3, '-').nth(2).filter(|n| !n.is_empty()).unwrap_or(file).to_string()
}

/// The Documents folder of the user, else the home folder.
fn documents() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)?;
    let documents = home.join("Documents");
    Some(if documents.is_dir() { documents } else { home })
}

/// One background writer at a time. Closing the window cancels publication
/// without waiting for a large model to finish serialising.
pub(super) struct Worker {
    pub(super) handle: std::thread::JoinHandle<()>,
    cancelled: std::sync::Arc<std::sync::Mutex<bool>>,
}

fn write_whole(path: &Path, bytes: &[u8], cancelled: &std::sync::Mutex<bool>) -> std::io::Result<()> {
    let part = path.with_extension("ifcx.part");
    let result = std::fs::write(&part, bytes).and_then(|()| {
        let stop = cancelled.lock().unwrap_or_else(|e| e.into_inner());
        if *stop {
            return Ok(());
        }
        std::fs::rename(&part, path)
    });
    let _ = std::fs::remove_file(part);
    result
}

impl Studio {
    /// Where the copies are kept: beside the preferences; none on the web and in tests.
    pub(super) fn recovery_dir(&self) -> Option<PathBuf> {
        self.recovery_dir_set.clone().or_else(|| self.prefs_path.as_ref()?.parent().map(|d| d.join("recovery")))
    }

    /// The copy of project `id` named after `stem`, of this run.
    fn copy_path(dir: &Path, id: u64, stem: &str) -> PathBuf {
        let safe: String = stem.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '_' || c == '.' { c } else { '_' }).collect();
        dir.join(format!("{}-{id}-{safe}.ifcx", std::process::id()))
    }

    /// Says in the status bar that little memory is left, with what is open: before a file or a
    /// run asks for more than there is. (Those say so themselves when they know what they need.)
    pub(super) fn warn_of_little_memory(&mut self, free: Option<u64>) {
        let open = self.app.busy() || self.parked.iter().any(|(_, app)| app.busy());
        // what loads or is saved keeps its line; it is told a minute later
        if !open || matches!(self.app.status, Status::Loading { .. } | Status::Saving { .. }) || !self.memory_watch.low(free) {
            return;
        }
        let megabytes = free.unwrap_or_default() / 1_000_000;
        self.app.status = Status::Loaded(self.l().text(
            "Weinig geheugen over ({n} MB). Bewaar uw werk en sluit projecten of andere programma's die u niet nodig hebt.",
            "Little memory left ({n} MB). Save your work, and close projects or other programs you do not need.",
        ).replace("{n}", &megabytes.to_string()));
    }

    /// Writes a copy of each open project with work not saved, and removes the copy of each that
    /// has none (any more).
    pub(super) fn autosave(&mut self) {
        let Some(dir) = self.recovery_dir() else { return };
        if self.recovery_worker.as_ref().is_some_and(|job| !job.handle.is_finished()) {
            return;
        }
        let snapshots: Vec<_> = std::iter::once((self.project, &self.app))
            .chain(self.parked.iter().map(|(id, app)| (*id, app)))
            .map(|(id, app)| {
                let stem = app.model.as_ref().and_then(|m| m.path.file_stem()).and_then(|s| s.to_str()).unwrap_or("model");
                (id, Self::copy_path(&dir, id, stem), app.recovery_snapshot())
            }).collect();
        let cancelled = std::sync::Arc::new(std::sync::Mutex::new(false));
        let stop = cancelled.clone();
        let handle = std::thread::spawn(move || {
            for (id, path, snapshot) in snapshots {
                if *stop.lock().unwrap_or_else(|e| e.into_inner()) {
                    break;
                }
                if let Some(encode) = snapshot {
                    let result = encode().and_then(|bytes| {
                        std::fs::create_dir_all(&dir).and_then(|()| write_whole(&path, &bytes, &stop)).map_err(|e| e.to_string())
                    });
                    if let Err(e) = result {
                        eprintln!("recovery copy {}: {e}", path.display());
                        continue;
                    }
                } else {
                    let _ = std::fs::remove_file(&path);
                }
                // Only retire a renamed backup once its successor is safe.
                let mine = format!("{}-{id}-", std::process::id());
                if let Ok(entries) = std::fs::read_dir(&dir) {
                    for old in entries.flatten().map(|e| e.path()).filter(|p| *p != path && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&mine))) {
                        let _ = std::fs::remove_file(old);
                    }
                }
            }
        });
        self.recovery_worker = Some(Worker { handle, cancelled });
    }

    /// Removes the copies of this run: the window closes with its work saved or thrown away.
    pub(super) fn clear_recovery(&self) {
        if let Some(job) = &self.recovery_worker {
            *job.cancelled.lock().unwrap_or_else(|e| e.into_inner()) = true;
        }
        let Some(dir) = self.recovery_dir() else { return };
        let mine = format!("{}-", std::process::id());
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for p in entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&mine))) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// At the start: the copies another run left are offered.
    pub(super) fn offer_recovery(&mut self) {
        let Some(dir) = self.recovery_dir() else { return };
        self.recovered = left_over(&dir, LEFT_OVER);
        if !self.recovered.is_empty() && self.dialog.is_none() {
            self.dialog = Some(Dialog::Recover);
        }
    }

    /// The answer to the offer: recovered (each copied into Documents and opened in a tab of its
    /// own) or thrown away; either way the copies go.
    pub(super) fn recover(&mut self, recover: bool) -> Task<Msg> {
        self.dialog = None;
        let copies = std::mem::take(&mut self.recovered);
        let mut tasks = Vec::new();
        if recover {
            let stamp = crate::export::ifcx::timestamp().get(..16).unwrap_or_default().replace(['T', ':'], "-");
            for copy in &copies {
                let Some(folder) = documents() else { break };
                let to = folder.join(format!("{} (recovered {stamp}).ifcx", name_of(copy)));
                if std::fs::copy(copy, &to).is_err() {
                    continue;
                }
                // each in a tab of its own, the first in this one when it holds nothing
                if self.app.model.is_some() || !tasks.is_empty() {
                    self.new_project();
                }
                tasks.push(self.update(Msg::App(Message::Open(to))));
            }
        }
        for copy in &copies {
            let _ = std::fs::remove_file(copy);
        }
        Task::batch(tasks)
    }
}
