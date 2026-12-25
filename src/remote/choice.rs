//! What the user chose about AI agents: whether one may use the app, what happens to a command
//! while the app is closed, and the folders it may open from and save to. The app keeps it as
//! `agents.json` in its settings folder and only the user changes it, in the settings under
//! Connect with AI. Is the OpenAEC launcher there, then that decides, in one `agents.json` for all
//! apps that only the launcher writes. Both are read for every command, so a change counts from
//! the next one on. A file that cannot be read lets nobody in: it may have said so.
//!
//! A file of its own, which the MCP program includes beside the link (`link.rs`).

use super::link::settings_dir;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const FILE: &str = "agents.json";
/// The name of this app in the launcher's file: what its tools for an agent begin with.
const APP: &str = "suite";
/// An update takes the launcher's program away for a moment. It writes its file right before, so
/// it is only gone when that was longer ago.
const UPDATE: Duration = Duration::from_secs(600);

/// What happens to a command while the app is closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WhenClosed {
    /// Start the app and wait for it.
    #[default]
    Launch,
    /// Work without a window, until the conversation is done.
    Headless,
    /// Say that the app has to be opened.
    Error,
}

impl WhenClosed {
    #[allow(dead_code)] // the app lists them
    pub const ALL: [WhenClosed; 3] = [WhenClosed::Launch, WhenClosed::Headless, WhenClosed::Error];
}

/// What the user chose, as the file has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Agents {
    pub allow: bool,
    pub when_app_closed: WhenClosed,
    /// The folder an agent opens files from, and the one it writes in; empty is every folder.
    pub read_folder: String,
    pub write_folder: String,
}

impl Default for Agents {
    fn default() -> Self {
        Self { allow: true, when_app_closed: WhenClosed::Launch, read_folder: String::new(), write_folder: String::new() }
    }
}

/// The choice that counts now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub agents: Agents,
    /// The launcher made it: the app shows it and does not change it.
    pub launcher: bool,
}

#[derive(Deserialize)]
struct Launcher {
    version: u32,
    /// The program itself. Once it is gone, so is its say (after [`UPDATE`]).
    launcher: PathBuf,
    apps: HashMap<String, Agents>,
}

/// The commands that only read the files they name; the others write there.
const READERS: [&str; 8] = ["open_file", "validate_ifc", "underlays", "place_model", "ui_press", "ui_button", "collab_rules", "get_state"];
/// With the commands that can save without naming a file: the folder that file has to be in.
const ONLY_IN: &str = "_only_in";
/// The parameters that name a file or a folder.
const PATHS: [&str; 6] = ["path", "paths", "output", "folder", "save_to", "file_path"];

impl Agents {
    fn load(dir: &Path) -> Self {
        match std::fs::read(dir.join(FILE)) {
            Err(e) if e.kind() == ErrorKind::NotFound => Self::default(),
            read => read.ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or(Self { allow: false, ..Self::default() }),
        }
    }

    /// Keeps the choice of the app with its settings in `dir`.
    #[allow(dead_code)] // the app writes it, the MCP program reads
    pub fn save_in(&self, dir: &Path) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        // (whole or not at all: half a file would let nobody in)
        let part = dir.join(format!("{FILE}.{}", std::process::id()));
        std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&part, text)).and_then(|_| std::fs::rename(&part, dir.join(FILE))).map_err(|e| e.to_string())
    }
}

impl Choice {
    pub fn now() -> Self {
        settings_dir().map(|dir| Self::of(&dir)).unwrap_or_default()
    }

    /// For the app with its settings in `dir`.
    pub fn of(dir: &Path) -> Self {
        Self::in_folder(dir, &launcher_files(dir))
    }

    /// For the app with its settings in `dir`; the launcher's say is in the first of `launcher`
    /// there is. An app it does not name has its own.
    fn in_folder(dir: &Path, launcher: &[PathBuf]) -> Self {
        let own = || Self { agents: Agents::load(dir), launcher: false };
        for path in launcher {
            let file = match std::fs::read(path) {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                read => read.ok().and_then(|bytes| serde_json::from_slice::<Launcher>(&bytes).ok()).filter(|f| f.version == 1),
            };
            let Some(mut file) = file else { return Self { agents: Agents { allow: false, ..Agents::default() }, launcher: true } };
            let lately = || std::fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().map_or(true, |since| since < UPDATE));
            if !file.launcher.exists() && !lately() {
                return own();
            }
            return file.apps.remove(APP).map_or_else(own, |agents| Self { agents, launcher: true });
        }
        own()
    }

    /// Whether a command may be carried out: an error when agents are kept out, or when it names a
    /// file outside the folders chosen. A path that is not absolute is taken from those.
    pub fn admit(&self, command: &str, args: &mut Value) -> Result<(), String> {
        if !self.agents.allow {
            let place = if self.launcher { "in the OpenAEC launcher" } else { "in the app, in the settings under Connect with AI" };
            return Err(format!("The user does not let AI agents use this app. Only the user can change that, {place}."));
        }
        let Some(args) = args.as_object_mut() else { return Ok(()) };
        let replaces = args.get("overwrite").is_some_and(|v| v == true);
        for key in PATHS {
            let saves = command == "collab_rules" && args.get("action").is_some_and(|a| a == "save");
            let writes = (saves || !READERS.contains(&command)) && !(command == "optimize_ifc" && key == "path");
            let named: Vec<&mut Value> = match args.get_mut(key) {
                Some(Value::Array(all)) => all.iter_mut().collect(),
                Some(one) => vec![one],
                None => continue,
            };
            for value in named {
                if let Some(path) = value.as_str().filter(|p| !p.trim().is_empty()) {
                    let mut placed = self.agents.place(Path::new(path), writes)?;
                    // a button both opens and saves: a file it makes or replaces is written
                    if command.starts_with("ui_") && (replaces || !Path::new(&placed).exists()) {
                        placed = self.agents.place(Path::new(path), true)?;
                    }
                    *value = Value::String(placed);
                }
            }
        }
        args.remove(ONLY_IN);
        if (command == "save_file" || command.starts_with("ui_")) && !self.agents.write_folder.trim().is_empty() {
            args.insert(ONLY_IN.to_string(), Value::String(self.agents.write_folder.trim().to_string()));
        }
        Ok(())
    }
}

impl Agents {
    /// Where a path an agent gives is, when it may be there.
    fn place(&self, path: &Path, writes: bool) -> Result<String, String> {
        let folder = |chosen: &str| Some(chosen.trim()).filter(|c| !c.is_empty()).map(PathBuf::from);
        let (read, write) = (folder(&self.read_folder), folder(&self.write_folder));
        let first = if writes { &write } else { &read };
        let Some(first) = first else { return Ok(path.to_string_lossy().into_owned()) };
        let whole = plain(&first.join(path));
        let within = |folder: &Path| real(&whole).starts_with(real(&plain(folder)));
        // what it wrote, it may read again
        if within(first) || (!writes && write.as_deref().is_some_and(within)) {
            return Ok(whole.to_string_lossy().into_owned());
        }
        let what = if writes { "write in" } else { "open files from" };
        Err(format!("{} lies outside the folder an AI agent may {what} ({}). The user chooses it in the settings under Connect with AI.", path.display(), first.display()))
    }
}

/// Refuses a save that names no file and would land outside the folder the user chose, as told
/// with the command by [`Choice::admit`].
pub fn may_save(args: &Value, path: &Path) -> Result<(), String> {
    match args.get(ONLY_IN).and_then(Value::as_str) {
        Some(folder) if !real(&plain(path)).starts_with(real(&plain(Path::new(folder)))) => {
            Err(format!("{} lies outside the folder an AI agent may write in ({folder}); save under another path (file.save with path: a name alone lands in that folder)", path.display()))
        }
        _ => Ok(()),
    }
}

/// Where the launcher's file may be: beside the settings of the apps.
fn launcher_files(dir: &Path) -> Vec<PathBuf> {
    let mut all = vec![dir.with_file_name("launcher")];
    if let Some(base) = dir.parent().and_then(Path::parent).filter(|_| !cfg!(windows)) {
        all.push(base.join("openaec").join("launcher"));
        all.extend(std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support/OpenAEC/launcher")));
    }
    all.into_iter().map(|folder| folder.join(FILE)).collect()
}

/// `path` without `.` and `..`.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `path` with its links followed, as far as it is there: a link does not lead out of a folder.
fn real(path: &Path) -> PathBuf {
    let mut there = path;
    let mut rest = Vec::new();
    loop {
        if let Ok(found) = there.canonicalize() {
            return rest.iter().rev().fold(found, |p, part| p.join(part));
        }
        match (there.parent(), there.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                there = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("o3v-agents-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        dir
    }

    #[test]
    fn the_launcher_decides_when_it_is_there_and_a_broken_file_lets_nobody_in() {
        let root = folder("launcher");
        let (app, file) = (root.join("app"), root.join("launcher").join(FILE));
        let now = || {
            let c = Choice::in_folder(&app, std::slice::from_ref(&file));
            (c.agents.allow, c.launcher)
        };
        assert_eq!(now(), (true, false), "with nothing chosen an agent may");
        Agents { allow: false, ..Agents::default() }.save_in(&app).unwrap();
        assert_eq!(now(), (false, false));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let program = std::env::current_exe().unwrap();
        let write = |version: u32, program: &Path, apps: Value| std::fs::write(&file, json!({ "version": version, "launcher": program, "apps": apps }).to_string()).unwrap();
        write(1, &program, json!({ "suite": { "allow": true, "whenAppClosed": "error" } }));
        assert_eq!(now(), (true, true));
        assert_eq!(Choice::in_folder(&app, std::slice::from_ref(&file)).agents.when_app_closed, WhenClosed::Error);
        write(1, &program, json!({ "planner": { "allow": true } }));
        assert_eq!(now(), (false, false), "an app it does not name has its own say");
        // a launcher that is gone may be updating for a while
        write(1, &root.join("gone"), json!({ "suite": { "allow": true } }));
        assert_eq!(now(), (true, true));
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() - UPDATE).unwrap();
        assert_eq!(now(), (false, false));
        std::fs::write(&file, "{").unwrap();
        assert_eq!(now(), (false, true));
        std::fs::remove_file(&file).unwrap();
        std::fs::write(app.join(FILE), "{").unwrap();
        assert_eq!(now(), (false, false));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_agent_that_is_kept_out_is_told_so_for_every_command() {
        let choice = Choice { agents: Agents { allow: false, ..Agents::default() }, launcher: false };
        assert!(choice.admit("get_state", &mut json!({})).unwrap_err().contains("Connect with AI"));
        assert!(Choice { launcher: true, ..choice }.admit("get_state", &mut json!({})).unwrap_err().contains("launcher"));
    }

    #[test]
    fn files_are_held_to_the_folders_chosen() {
        let root = folder("folders");
        let (read, write) = (root.join("in"), root.join("out"));
        std::fs::create_dir_all(&read).unwrap();
        std::fs::create_dir_all(&write).unwrap();
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let choice = Choice { agents: Agents { read_folder: text(&read), write_folder: text(&write), ..Agents::default() }, launcher: false };
        let ask = |command: &str, mut args: Value| choice.admit(command, &mut args).map(|_| args);
        assert_eq!(ask("open_file", json!({ "path": "a.ifc" })).unwrap()["path"], text(&read.join("a.ifc")));
        assert_eq!(ask("open_file", json!({ "paths": ["a.ifc", text(&write.join("b.ifcx"))] })).unwrap()["paths"][1], text(&write.join("b.ifcx")));
        assert_eq!(ask("save_file", json!({ "path": "b.ifcx" })).unwrap()["path"], text(&write.join("b.ifcx")));
        for (command, args) in [
            ("save_file", json!({ "path": text(&read.join("a.ifcx")) })),
            ("screenshot", json!({ "save_to": "../x.png" })),
            ("preview", json!({ "save_to": "../x.png" })),
            ("open_file", json!({ "path": text(&root.join("c.ifc")) })),
            ("open_file", json!({ "paths": ["a.ifc", "../../c.ifc"] })),
            ("optimize_ifc", json!({ "path": "a.ifc", "output": text(&read.join("small.ifc")) })),
        ] {
            assert!(ask(command, args.clone()).unwrap_err().contains("outside"), "{command} {args}");
        }
        // a save that names no file is told which folder it has to stay in, whatever it says itself
        let told = ask("save_file", json!({ "_only_in": text(&read) })).unwrap();
        assert!(may_save(&told, &read.join("a-viewer.ifcx")).unwrap_err().contains("outside"));
        assert!(may_save(&told, &write.join("a.ifcx")).is_ok() && may_save(&json!({}), &read.join("a.ifcx")).is_ok());
        // a button opens from the one folder and writes in the other
        std::fs::write(read.join("a.ifc"), "").unwrap();
        assert_eq!(ask("ui_button", json!({ "file_path": "a.ifc" })).unwrap()["file_path"], text(&read.join("a.ifc")));
        assert_eq!(ask("ui_press", json!({ "file_path": "new.ifc" })).unwrap()["file_path"], text(&write.join("new.ifc")));
        assert!(ask("ui_press", json!({ "file_path": text(&read.join("a.ifc")), "overwrite": true })).unwrap_err().contains("outside"));
        // with no folder chosen every one will do, as it is given
        let free = |mut args: Value| Choice::default().admit("save_file", &mut args).map(|_| args);
        assert_eq!(free(json!({ "path": "b.ifcx" })).unwrap()["path"], "b.ifcx");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
