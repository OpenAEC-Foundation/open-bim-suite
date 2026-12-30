//! What the user chose about AI assistants: whether one may use the app, what happens to its
//! commands while the app is closed, and the folders it may open from and save to. It is kept as
//! every OpenAEC tool keeps it (`openaec_command::link`): `agents.json` in the folder
//! `OpenAEC/suite`, and the OpenAEC launcher, when it is there, decides for all apps. Here are the
//! rules of the suite's own commands for it: which parameters name a file, and which commands only
//! read what they name.

pub use openaec_command::link::{Choice, Settings, WhenClosed};
use openaec_command::Folders;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The name of the suite among the OpenAEC tools: of its settings folder and before its tools for
/// an assistant (`suite_command_run`).
pub const APP: &str = "suite";
pub const NAME: &str = "Open BIM Suite";

/// What can happen to a command while the app is closed, in the order the settings show them.
pub const WHEN_CLOSED: [WhenClosed; 3] = [WhenClosed::Launch, WhenClosed::Headless, WhenClosed::Error];

/// The commands that only read the files they name; the others write there.
const READERS: [&str; 6] = ["open_file", "underlays", "place_model", "ui_press", "ui_button", "get_state"];
/// With the commands that can save without naming a file: the folders that file has to be in.
const ONLY_IN: &str = "_only_in";
/// The parameters that name a file or a folder, whatever the command.
const PATHS: [&str; 6] = ["path", "paths", "output", "folder", "save_to", "file_path"];

/// The parameters of command `plain` that name a file or a folder, and whether it writes there.
/// A command that names a file under another name than [`PATHS`] has a line here: without one its
/// files would lie anywhere on the disk.
fn files(plain: &str, args: &Map<String, Value>) -> Vec<(&'static str, bool)> {
    let reads = READERS.contains(&plain)
        || match plain {
            "collab_rules" => args.get("action").is_none_or(|a| a != "save"),
            "collab_bcf" => args.get("action").is_some_and(|a| a == "open"),
            _ => false,
        };
    let mut all: Vec<(&'static str, bool)> = match plain {
        "validate_ifc" => vec![("ids", false), ("reports", true), ("issues", true)],
        "collab_house" => vec![("logo", false), ("brand", false)],
        "show" => vec![("film", true)],
        _ => Vec::new(),
    };
    all.extend(PATHS.map(|key| (key, !reads && !(key == "path" && matches!(plain, "optimize_ifc" | "validate_ifc")))));
    all
}

/// Has `put` rewrite every file and folder that command `plain` names in `args`, told whether the
/// command writes there.
pub fn each_file(plain: &str, args: &mut Value, put: &dyn Fn(&str, bool) -> Result<String, String>) -> Result<(), String> {
    let Some(args) = args.as_object_mut() else { return Ok(()) };
    for (key, writes) in files(plain, args) {
        let named: Vec<&mut Value> = match args.get_mut(key) {
            Some(Value::Array(all)) => all.iter_mut().collect(),
            Some(one) => vec![one],
            None => continue,
        };
        for value in named {
            if let Some(path) = value.as_str().filter(|p| !p.trim().is_empty()) {
                *value = Value::String(put(path, writes)?);
            }
        }
    }
    Ok(())
}

/// Where the choice is kept.
pub fn dir() -> Option<PathBuf> {
    openaec_command::settings_dir(APP)
}

/// The choice that counts now.
pub fn now() -> Choice {
    dir().map(|dir| Choice::now(&dir)).unwrap_or_default()
}

/// Whether an assistant may have a command carried out in the open app: an error when assistants
/// are kept out, or when it names a file outside the folders chosen.
pub fn admit(choice: &Choice, command: &str, args: &mut Value) -> Result<(), String> {
    choice.check()?;
    if crate::managed::confined() {
        return held(crate::managed::work_folder().as_deref(), command, args);
    }
    within(&choice.settings.folders(), command, args)
}

/// [`placed`], and a save that names no file is told which folders it may go to ([`may_save`]).
pub fn within(folders: &Folders, command: &str, args: &mut Value) -> Result<(), String> {
    placed(folders, command, args)?;
    if let Some(args) = args.as_object_mut() {
        args.remove(ONLY_IN);
        if *folders != Folders::everywhere() && (command == "save_file" || command.starts_with("ui_")) {
            args.insert(ONLY_IN.to_string(), serde_json::json!(folders.write));
        }
    }
    Ok(())
}

/// [`admit`] where the AI connection is held to the work folder (the OpenAEC SuperCloud, and MCP
/// over HTTP): that folder is the one an assistant opens from and saves to. The folders the person
/// chose are those of their own computer, and Documents may not be there at all. Without a work
/// folder no file is reachable.
fn held(work: Option<&Path>, command: &str, args: &mut Value) -> Result<(), String> {
    each_file(command, args, &|path, _| Ok(crate::managed::confine_to(Path::new(path.trim()), work)?.to_string_lossy().into_owned()))?;
    let Some(args) = args.as_object_mut() else { return Ok(()) };
    args.remove(ONLY_IN);
    if command == "save_file" || command.starts_with("ui_") {
        args.insert(ONLY_IN.to_string(), serde_json::json!(work.into_iter().collect::<Vec<_>>()));
    }
    Ok(())
}

/// The folders an assistant has now: the work folder where the AI connection is held to it, else
/// the ones the person chose.
pub fn folders_now(choice: &Choice) -> Folders {
    if crate::managed::confined() {
        let work: Vec<PathBuf> = crate::managed::work_folder().into_iter().collect();
        return Folders::new(work.clone(), work);
    }
    choice.settings.folders()
}

/// The files and folders command `plain` names in `args`, each put where it may be.
pub fn placed(folders: &Folders, plain: &str, args: &mut Value) -> Result<(), String> {
    let replaces = args.get("overwrite").is_some_and(|v| v == true);
    each_file(plain, args, &|path, writes| {
        // a button both opens and saves: a file it makes or replaces is written
        let button = plain.starts_with("ui_") && (replaces || !whole(folders, path, false).exists());
        place(folders, path, writes || button)
    })
}

/// A path as it is given, or, when it names no folder, in the first folder to open from or to
/// save to.
fn whole(folders: &Folders, path: &str, writes: bool) -> PathBuf {
    let given = Path::new(path.trim());
    let first = if writes { folders.write.first() } else { folders.read.first().or(folders.write.first()) };
    match first {
        Some(folder) if given.is_relative() && *folders != Folders::everywhere() => folder.join(given),
        _ => given.to_path_buf(),
    }
}

/// Where a path an assistant gives is, when it may be there.
pub fn place(folders: &Folders, path: &str, writes: bool) -> Result<String, String> {
    // the person at the keyboard opens and saves anywhere
    if *folders == Folders::everywhere() {
        return Ok(path.to_string());
    }
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    let given = whole(folders, path, writes);
    if given.is_dir() || path.ends_with(['/', '\\']) {
        // a folder: where a file in it would be
        let inside = text(given.join("in.openaec"));
        let found = folders.writing(&inside, "openaec", true).or_else(|why| if writes { Err(why) } else { reading_in(folders, &given) });
        return found.map(|p| text(p.parent().map(Path::to_path_buf).unwrap_or(p)));
    }
    if writes {
        let Some(kind) = given.extension().map(|e| e.to_string_lossy().into_owned()) else {
            // a folder that is not there yet: it may be made where a file may
            let beside = given.with_extension("openaec");
            return folders.writing(&text(beside), "openaec", true).map(|p| text(p.with_extension("")));
        };
        // (whether a file that is there is replaced is the command's own to say)
        folders.writing(&text(given), &kind, true).map(text)
    } else {
        folders.reading(&text(given)).map(text)
    }
}

/// A folder to read from: inside one of the folders to open from.
fn reading_in(folders: &Folders, folder: &Path) -> Result<PathBuf, String> {
    let real = folder.canonicalize().map_err(|_| format!("{}: this folder does not exist.", folder.display()))?;
    let within = folders.read.iter().chain(&folders.write).any(|root| root.canonicalize().is_ok_and(|root| real.starts_with(root)));
    if within { Ok(real.join("in.openaec")) } else { Err(format!("{}: outside the folders an assistant may open from.", folder.display())) }
}

/// Refuses a save that names no file and would land outside the folders the user chose, as told
/// with the command by [`admit`].
pub fn may_save(args: &Value, path: &Path) -> Result<(), String> {
    let Some(folders) = args.get(ONLY_IN).and_then(Value::as_array) else { return Ok(()) };
    let real = |p: &Path| p.canonicalize().or_else(|_| p.parent().and_then(|d| d.canonicalize().ok()).zip(p.file_name()).map(|(d, n)| d.join(n)).ok_or(())).unwrap_or_else(|_| p.to_path_buf());
    let within = folders.iter().filter_map(Value::as_str).any(|folder| real(path).starts_with(real(Path::new(folder))));
    if within {
        return Ok(());
    }
    let names: Vec<&str> = folders.iter().filter_map(Value::as_str).collect();
    Err(format!("{} lies outside the folders an assistant may save to ({}); save under another path with file.save", path.display(), names.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("o3v-agents-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(APP)).unwrap();
        dir
    }

    #[test]
    fn the_launcher_decides_when_it_is_there_and_a_broken_file_lets_nobody_in() {
        let root = folder("launcher");
        let (app, file) = (root.join(APP), root.join("launcher").join("agents.json"));
        let now = || {
            let c = Choice::now(&app);
            (c.settings.allow, c.launcher)
        };
        assert_eq!(now(), (true, false), "with nothing chosen an assistant may");
        Settings { allow: false, ..Settings::default() }.save(&app).unwrap();
        assert_eq!(now(), (false, false));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let program = std::env::current_exe().unwrap();
        let write = |apps: Value| std::fs::write(&file, json!({ "version": 1, "launcher": program, "apps": apps }).to_string()).unwrap();
        write(json!({ "suite": { "allow": true, "whenAppClosed": "error" } }));
        assert_eq!(now(), (true, true));
        assert_eq!(Choice::now(&app).settings.when_app_closed, WhenClosed::Error);
        write(json!({ "planner": { "allow": true } }));
        assert_eq!(now(), (false, false), "an app it does not name has its own say");
        std::fs::write(&file, "{").unwrap();
        assert_eq!(now(), (false, true));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_assistant_that_is_kept_out_is_told_so_for_every_command() {
        let choice = Choice { settings: Settings { allow: false, ..Settings::default() }, launcher: false };
        assert!(admit(&choice, "get_state", &mut json!({})).unwrap_err().contains("Verbinden met AI"));
        assert!(admit(&Choice { launcher: true, ..choice }, "get_state", &mut json!({})).unwrap_err().contains("launcher"));
    }

    #[test]
    fn files_are_held_to_the_folders_chosen() {
        let root = folder("folders");
        let (read, write) = (root.join("in"), root.join("out"));
        std::fs::create_dir_all(&read).unwrap();
        std::fs::create_dir_all(&write).unwrap();
        let (read, write) = (read.canonicalize().unwrap(), write.canonicalize().unwrap());
        let text = |p: &Path| p.to_string_lossy().into_owned();
        // (as people know a path on Windows, without what the system puts before it)
        let known = |p: &Path| text(p).trim_start_matches(r"\\?\").to_string();
        std::fs::write(read.join("a.ifc"), "").unwrap();
        std::fs::write(write.join("b.ifcx"), "").unwrap();
        let choice = Choice { settings: Settings { read_folder: text(&read), write_folder: text(&write), ..Settings::default() }, launcher: false };
        let ask = |command: &str, mut args: Value| admit(&choice, command, &mut args).map(|_| args);
        assert_eq!(ask("open_file", json!({ "path": "a.ifc" })).unwrap()["path"], known(&read.join("a.ifc")));
        assert_eq!(ask("open_file", json!({ "paths": ["a.ifc", text(&write.join("b.ifcx"))] })).unwrap()["paths"][1], known(&write.join("b.ifcx")));
        assert_eq!(ask("save_file", json!({ "path": "c.ifcx" })).unwrap()["path"], known(&write.join("c.ifcx")));
        // a folder to write in may still have to be made
        assert_eq!(ask("export_sheets", json!({ "folder": "sheets" })).unwrap()["folder"], known(&write.join("sheets")));
        assert_eq!(ask("export_sheets", json!({ "folder": text(&write.join("sheets")) })).unwrap()["folder"], known(&write.join("sheets")));
        for (command, args) in [
            ("save_file", json!({ "path": text(&read.join("a.ifcx")) })),
            ("screenshot", json!({ "save_to": "../x.png" })),
            ("export_sheets", json!({ "folder": "../sheets" })),
            ("export_sheets", json!({ "folder": text(&read.join("sheets")) })),
            ("preview", json!({ "save_to": "../x.png" })),
            ("open_file", json!({ "path": text(&root.join("c.ifc")) })),
            ("open_file", json!({ "paths": ["a.ifc", "../../c.ifc"] })),
            ("optimize_ifc", json!({ "path": "a.ifc", "output": text(&read.join("small.ifc")) })),
            // (the files a command names under a name of its own)
            ("validate_ifc", json!({ "path": "a.ifc", "ids": [text(&root.join("c.ids"))] })),
            ("validate_ifc", json!({ "path": "a.ifc", "reports": ["r.html", text(&read.join("r.html"))] })),
            ("validate_ifc", json!({ "path": "a.ifc", "issues": text(&root.join("i.bcfzip")) })),
            ("collab_house", json!({ "logo": text(&root.join("c.ifc")) })),
            ("collab_house", json!({ "brand": text(&root) })),
            ("show", json!({ "film": text(&root.join("film.mp4")) })),
            ("collab_bcf", json!({ "action": "save", "path": text(&read.join("i.bcfzip")) })),
        ] {
            let why = ask(command, args.clone()).unwrap_err();
            assert!(why.contains("outside") || why.contains("no such") || why.contains("does not exist"), "{command} {args}: {why}");
        }
        let checked = ask("validate_ifc", json!({ "path": "a.ifc", "reports": ["r.html"], "issues": "i.bcfzip" })).unwrap();
        assert_eq!((&checked["path"], &checked["reports"][0], &checked["issues"]), (&json!(known(&read.join("a.ifc"))), &json!(known(&write.join("r.html"))), &json!(known(&write.join("i.bcfzip")))));
        // what the other parties sent is read where it may be read
        std::fs::write(read.join("in.bcfzip"), "").unwrap();
        assert_eq!(ask("collab_bcf", json!({ "action": "open", "path": "in.bcfzip" })).unwrap()["path"], known(&read.join("in.bcfzip")));
        // the ids of elements are no files, nor is the name of a set of rules
        for (command, args) in [("select", json!({ "ids": ["12", "13"] })), ("validate_ifc", json!({ "rules": "../basic" })), ("collab_house", json!({ "logo": null }))] {
            assert_eq!(ask(command, args.clone()).unwrap(), args);
        }
        // a save that names no file is told which folders it has to stay in, whatever it says itself
        let told = ask("save_file", json!({ "_only_in": [text(&read)] })).unwrap();
        assert!(may_save(&told, &read.join("a-viewer.ifcx")).unwrap_err().contains("outside"));
        assert!(may_save(&told, &write.join("a.ifcx")).is_ok() && may_save(&json!({}), &read.join("a.ifcx")).is_ok());
        // a button opens from the one folder and writes in the other
        assert_eq!(ask("ui_button", json!({ "file_path": "a.ifc" })).unwrap()["file_path"], known(&read.join("a.ifc")));
        assert_eq!(ask("ui_press", json!({ "file_path": "new.ifc" })).unwrap()["file_path"], known(&write.join("new.ifc")));
        assert!(ask("ui_press", json!({ "file_path": text(&read.join("a.ifc")), "overwrite": true })).unwrap_err().contains("outside"));
        // the person at the keyboard opens and saves anywhere, as the path is given
        let mut free = json!({ "path": "b.ifcx" });
        placed(&Folders::everywhere(), "save_file", &mut free).unwrap();
        assert_eq!(free["path"], "b.ifcx");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn in_the_supercloud_the_work_folder_is_the_folder_of_an_assistant() {
        // (the folders the person chose are of another computer: the model lies in none of them)
        let root = folder("work");
        let (work, outside) = (root.join("openaec"), root.join("outside"));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let text = |p: &Path| p.to_string_lossy().into_owned();
        std::fs::write(work.join("a.obj"), "").unwrap();
        std::fs::write(outside.join("a.obj"), "").unwrap();
        let ask = |command: &str, mut args: Value| held(Some(work.as_path()), command, &mut args).map(|_| args);
        assert_eq!(ask("open_file", json!({ "path": "a.obj" })).unwrap()["path"], text(&work.join("a.obj")));
        assert_eq!(ask("open_file", json!({ "paths": ["a.obj", text(&work.join("b.ifc"))] })).unwrap()["paths"][0], text(&work.join("a.obj")));
        assert_eq!(ask("save_file", json!({ "path": "new.ifcx" })).unwrap()["path"], text(&work.join("new.ifcx")));
        for (command, args) in [
            ("open_file", json!({ "path": text(&outside.join("a.obj")) })),
            ("open_file", json!({ "path": "../outside/a.obj" })),
            ("open_file", json!({ "paths": ["a.obj", "../outside/a.obj"] })),
            ("save_file", json!({ "path": text(&outside.join("new.ifcx")) })),
            ("screenshot", json!({ "save_to": "../x.png" })),
            ("optimize_ifc", json!({ "path": "a.obj", "output": text(&outside.join("small.ifc")) })),
            ("collab_house", json!({ "logo": text(&outside.join("a.obj")) })),
            ("validate_ifc", json!({ "path": "a.obj", "ids": [text(&outside.join("a.obj"))] })),
        ] {
            let why = ask(command, args.clone()).unwrap_err();
            assert!(why.contains("outside the work folder"), "{command} {args}: {why}");
        }
        // a save that names no file stays in the work folder, whatever the call says itself
        let told = ask("save_file", json!({ "_only_in": [text(&outside)] })).unwrap();
        assert!(may_save(&told, &work.join("a-viewer.ifcx")).is_ok());
        assert!(may_save(&told, &outside.join("a-viewer.ifcx")).unwrap_err().contains("outside"));
        // no work folder: no file at all, and a command that names none goes on
        assert!(held(None, "open_file", &mut json!({ "path": "a.obj" })).unwrap_err().contains("no work folder"));
        assert!(held(None, "get_state", &mut json!({})).is_ok());
        let mut nowhere = json!({});
        held(None, "save_file", &mut nowhere).unwrap();
        assert!(may_save(&nowhere, &work.join("a.ifcx")).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
