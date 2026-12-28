//! `suite-cli`: the commands of the suite on the command line, for scripts, AI assistants and
//! other programs. A command does here what it does in the window. The command line itself, the
//! MCP server and the API are those every OpenAEC tool has (`openaec/crates/openaec-command`,
//! `openaec/GIDS.md`); this gives them the list of commands (`remote/commands.rs`) and the suite
//! without a window (`server.rs`) to carry them out in. The window itself takes the same after
//! `--cli`, and when it is started by the name of the command line: the packages for Linux and
//! macOS have `suite-cli` as a link to the app, the installers for Windows
//! `open-3d-viewer-mcp.exe` as a copy of `suite-cli.exe`.

use super::server::{self, Line};
use crate::remote::{choice, commands, mcp};
use openaec_command::{cli, Folders, Host};
use serde_json::{json, Value};
use std::io::Write;
use std::sync::mpsc;

pub use crate::remote::choice::{APP, NAME};

/// What the suite gives to be an OpenAEC tool.
pub fn tool() -> cli::Tool {
    cli::Tool { app: APP, name: NAME, version: crate::shell::VERSION, commands: commands::list(), headless, program: &["open-bim-suite", "open-3d-viewer"] }
}

/// Set for every program this one starts: the command line of the suite is at work above it.
const INSIDE: &str = "OPENAEC_SUITE_CLI";

/// Whether this program was started by the suite's own `connect` as if it were the OpenAEC
/// launcher: the launcher's file names the suite's command line itself. Asked to connect again
/// it would start itself once more, without end.
fn started_by_itself(args: &[String], inside: bool) -> bool {
    inside && args.iter().find(|a| *a != "--cli").is_some_and(|a| a == "connect")
}

/// What this program was asked on its command line, when it was started by the name of the command
/// line (`suite-cli`) or of the MCP server from before there was one (`open-3d-viewer-mcp`);
/// `all` are its arguments with that name first.
pub fn by_name(all: impl IntoIterator<Item = String>) -> Option<Vec<String>> {
    let mut all = all.into_iter();
    let program = all.next()?;
    match std::path::Path::new(&program).file_stem()?.to_str()? {
        "suite-cli" => Some(all.collect()),
        "open-3d-viewer-mcp" => Some(as_before(all)),
        _ => None,
    }
}

/// The arguments `open-3d-viewer-mcp` took, as the command line has them now: an assistant that
/// was given that program keeps working.
pub fn as_before(args: impl IntoIterator<Item = String>) -> Vec<String> {
    // (what it took before: every tool by its own name is no more)
    let args: Vec<String> = args.into_iter().filter(|a| !matches!(a.as_str(), "--prefixed" | "--all-tools")).collect();
    let what = if args.iter().any(|a| a == "--print-config") { "connect" } else { "mcp" };
    std::iter::once(what.to_string()).chain(args.into_iter().filter(|a| a != "--print-config" && a != "--list-tools")).collect()
}

/// The line with which an assistant connects itself to the suite: the command line beside the
/// app, or the AppImage itself.
pub fn connect_line() -> String {
    let (program, args) = cli::registration(&tool());
    cli::registration_texts("openaec-suite", &program, &args).0
}

/// Runs the command line and ends the program with its exit status.
pub fn main(args: impl IntoIterator<Item = String>) -> ! {
    let args: Vec<String> = args.into_iter().collect();
    if started_by_itself(&args, std::env::var_os(INSIDE).is_some()) {
        // (2: no launcher that can do this, so the one that asked connects the assistant itself)
        eprintln!("error: the launcher named for Open BIM Suite is its own command line, which connects no assistant for itself");
        std::process::exit(2)
    }
    // (no other thread runs yet)
    std::env::set_var(INSIDE, "1");
    crate::app::wiring::install();
    let code = cli::main(&tool(), args);
    let _ = std::io::stdout().flush();
    std::process::exit(code)
}

/// The suite without a window on a thread of its own, and the line to it.
fn started() -> Result<Line, String> {
    let (tell, line) = mpsc::channel();
    std::thread::Builder::new()
        .name("suite".into())
        .stack_size(64 << 20)
        .spawn(move || match server::in_memory(None) {
            Ok((runner, line)) => {
                let _ = tell.send(Ok(line));
                runner.run();
            }
            Err(why) => {
                let _ = tell.send(Err(why));
            }
        })
        .map_err(|e| e.to_string())?;
    line.recv().map_err(|_| "the suite did not start".to_string())?
}

/// A session without a window, with the folders it may use and the file it starts with. The
/// person named that file on the command line, so it may be anywhere.
fn headless(folders: Folders, file: Option<&str>) -> Result<Box<dyn Host>, String> {
    let line = started()?;
    match file {
        Some(file) => {
            let file = std::path::absolute(file).map_err(|e| format!("{file}: {e}"))?;
            line.call("open_file", &json!({ "path": file }), mcp::timeout_of("open_file"))?
        }
        None => line.call("new_project", &json!({ "discard": true }), mcp::timeout_of("new_project"))?,
    };
    Ok(Box::new(Session { line, folders }))
}

/// The suite without a window, as whatever carries out commands sees it.
pub(super) struct Session {
    line: Line,
    folders: Folders,
}

impl Session {
    #[cfg(test)]
    pub(super) fn over(line: Line, folders: Folders) -> Self {
        Self { line, folders }
    }
}

impl Host for Session {
    fn execute(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        if id == "app.folders" && self.folders != Folders::everywhere() {
            return Ok(json!({ "read": self.folders.read, "write": self.folders.write }));
        }
        let (folders, line) = (&self.folders, &self.line);
        commands::carry(id, params, &|plain, args| choice::within(folders, plain, args), &mut |plain, args| line.call(plain, args, mcp::timeout_of(plain)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Duration;

    fn session(folders: Folders) -> Session {
        let line = server::started_here();
        line.call("new_project", &json!({ "discard": true }), Duration::from_secs(60)).unwrap();
        Session::over(line, folders)
    }

    #[test]
    fn a_file_is_made_changed_and_saved_without_a_window_by_the_fixed_names() {
        let dir = std::env::temp_dir().join(format!("suite-cli-{}-run", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (first, second) = (dir.join("a.ifcx"), dir.join("b.ifcx"));
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let mut suite = session(Folders::everywhere());
        suite.execute("model.level", &json!({ "levels": [{ "name": "Ground", "elevation": 0 }] })).unwrap();
        let wall = suite.execute("model.add", &json!({ "kind": "wall", "level": "Ground", "at": [[0, 0], [8, 0]], "width": 0.3, "as": "front" })).unwrap();
        assert!(wall.is_object(), "{wall}");
        // a later command names what an earlier one made
        suite.execute("model.add", &json!({ "kind": "door", "in": "$front.0", "at": [6] })).unwrap();
        // several that follow one another, and name each other, are one list
        let both = suite.execute("model.run", &json!({ "commands": [
            { "id": "model.add", "as": "walls", "params": { "kind": "wall", "level": "Ground", "at": [[0, 4], [8, 4]], "width": 0.3 } },
            { "id": "model.add", "params": { "kind": "window", "in": "$walls.0", "at": [2] } },
        ] })).unwrap();
        assert_eq!(both["results"].as_array().map(Vec::len), Some(2), "{both}");
        assert!(suite.execute("model.list", &json!({})).unwrap().to_string().to_lowercase().contains("window"));
        assert!(suite.execute("document.inspect", &json!({})).unwrap().is_object());
        suite.execute("file.save", &json!({ "path": text(&first) })).unwrap();
        assert!(first.is_file());
        // what is there is only replaced when that is asked, and a file that is not there does not open
        assert!(suite.execute("file.save", &json!({ "path": text(&first) })).is_err());
        suite.execute("file.save", &json!({ "path": text(&first), "overwrite": true })).unwrap();
        suite.execute("file.save", &json!({ "path": text(&second) })).unwrap();
        // a button that writes a file is done when the file is there: the next command can go on
        let ifc = dir.join("a.ifc");
        let exported = suite.execute("file.exportIfc4x3", &json!({ "file_path": text(&ifc) })).unwrap();
        assert!(ifc.is_file() && std::fs::read_to_string(&ifc).unwrap().contains("IFCWALL"), "{exported}");
        suite.execute("file.save", &json!({ "path": text(&dir.join("c.ifcx")) })).unwrap();
        // and a saved file opens again, with what was made in it
        suite.execute("file.open", &json!({ "path": text(&second) })).unwrap();
        assert!(suite.execute("model.list", &json!({})).unwrap().to_string().to_lowercase().contains("window"));
        assert!(suite.execute("file.open", &json!({ "path": text(&dir.join("none.ifcx")) })).is_err());
        assert!(suite.execute("no.such", &json!({})).is_err());
        // a picture is one for an assistant; a computer without a graphics adapter makes none, and says so
        match suite.execute("document.preview", &json!({})) {
            Ok(shot) => assert!(shot.get("png_base64").is_none(), "{shot}"),
            Err(why) => assert!(why.contains("graphics adapter"), "{why}"),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_save_without_a_path_goes_into_the_open_file_beside_what_someone_else_saved() {
        let dir = std::env::temp_dir().join(format!("suite-cli-{}-into", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("shared.ifcx");
        let whole = include_str!("../../openaec/check/shared.ifcx");
        std::fs::write(&file, whole).unwrap();
        let read = || std::fs::read_to_string(&file).unwrap();
        let mut suite = session(Folders::everywhere());
        let unsaved = |suite: &mut Session| suite.execute("document.inspect", &json!({})).unwrap()["unsaved"].clone();
        suite.execute("file.open", &json!({ "path": file.to_string_lossy() })).unwrap();
        // without a change every byte stays
        suite.execute("file.save", &json!({})).unwrap();
        assert!(read() == whole && unsaved(&mut suite) == false);
        // someone else puts a node in the file, and a sheet is made here
        let theirs = r#"{"path": "of-someone-else", "attributes": {"other::work": 1.50}},"#;
        std::fs::write(&file, whole.replacen(r#""data": ["#, &format!(r#""data": [{theirs}"#), 1)).unwrap();
        assert!(read().contains(theirs), "the node is in the file");
        suite.execute("drawing.manage", &json!({ "action": "new_sheet", "name": "Plans" })).unwrap();
        assert_eq!(unsaved(&mut suite), true);
        let saved = suite.execute("file.save", &json!({})).unwrap();
        assert_eq!(saved["saved"], json!(file.to_string_lossy()));
        assert!(read().contains("of-someone-else") && read().contains("Plans"));
        assert_eq!((unsaved(&mut suite), std::fs::read_dir(&dir).unwrap().count()), (json!(false), 1));
        // and again, now that it was saved before
        suite.execute("drawing.manage", &json!({ "action": "new_sheet", "name": "Facades" })).unwrap();
        suite.execute("file.save", &json!({})).unwrap();
        assert!(read().contains("of-someone-else") && read().contains("Plans") && read().contains("Facades") && unsaved(&mut suite) == false);
        suite.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(unsaved(&mut suite), true);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn commands_about_the_screen_work_without_one() {
        let mut suite = session(Folders::everywhere());
        let shown = suite.execute("ui.controls", &json!({})).unwrap();
        assert!(shown["count"].as_u64().unwrap() > 10, "{shown}");
        suite.execute("model.add", &json!({ "kind": "wall", "at": [[0, 0], [8, 0]], "width": 0.3 })).unwrap();
        suite.execute("view.fit", &json!({})).unwrap();
        for id in ["app.show", "app.cancel", "document.inspect"] {
            suite.execute(id, &json!({})).unwrap_or_else(|why| panic!("{id}: {why}"));
        }
        // a value of the wrong kind is said, whichever way the command comes
        assert!(suite.execute("element.select", &json!({ "ids": 5 })).unwrap_err().contains("ids"));
    }

    #[test]
    fn an_assistant_stays_inside_the_folders_it_is_given() {
        let dir = std::env::temp_dir().join(format!("suite-cli-{}-folders", std::process::id()));
        let (inside, outside) = (dir.join("inside"), dir.join("outside.ifcx"));
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(&outside, "{}").unwrap();
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let mut suite = session(Folders::new(vec![inside.clone()], vec![inside.clone()]));
        for (id, path) in [("file.open", outside.clone()), ("file.save", dir.join("b.ifcx")), ("file.open", inside.join("..").join("outside.ifcx"))] {
            let why = suite.execute(id, &json!({ "path": text(&path) })).unwrap_err();
            assert!(why.to_lowercase().contains("folder"), "{id}: {why}");
        }
        suite.execute("file.save", &json!({ "path": text(&inside.join("huis.ifcx")) })).unwrap();
        assert!(inside.join("huis.ifcx").is_file() && !dir.join("b.ifcx").exists());
        let folders = suite.execute("app.folders", &json!({})).unwrap();
        assert_eq!(folders["write"][0], json!(inside));
        // a file it may read alone is not written by a save that names no file
        let (reads, writes) = (dir.join("reads"), dir.join("writes"));
        for folder in [&reads, &writes] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let theirs = reads.join("theirs.ifcx");
        std::fs::copy(inside.join("huis.ifcx"), &theirs).unwrap();
        let before = std::fs::read(&theirs).unwrap();
        let mut suite = session(Folders::new(vec![reads.clone()], vec![writes]));
        suite.execute("file.open", &json!({ "path": text(&theirs) })).unwrap();
        suite.execute("model.level", &json!({ "levels": [{ "name": "First", "elevation": 3 }] })).unwrap();
        let why = suite.execute("file.save", &json!({})).unwrap_err();
        assert!(why.contains("outside the folders"), "{why}");
        assert!(std::fs::read(&theirs).unwrap() == before && std::fs::read_dir(&reads).unwrap().count() == 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_app_is_its_command_line_when_it_is_started_by_that_name() {
        let asked = |all: &[&str]| by_name(all.iter().map(|a| a.to_string()));
        assert_eq!(asked(&["/usr/bin/suite-cli", "run", "--in", "a.ifcx"]).unwrap(), ["run", "--in", "a.ifcx"]);
        assert_eq!(asked(&["suite-cli"]).unwrap(), Vec::<String>::new());
        // the server under the name from before, with what it took then
        assert_eq!(asked(&["/usr/bin/open-3d-viewer-mcp", "--all-tools", "--headless"]).unwrap(), ["mcp", "--headless"]);
        assert_eq!(asked(&["open-3d-viewer-mcp.exe", "--print-config"]).unwrap(), ["connect"]);
        // the window, whatever it opens
        assert_eq!((asked(&["/usr/bin/open-3d-viewer", "suite-cli"]), asked(&["AppRun"]), asked(&[])), (None, None, None));
        let line = connect_line();
        assert!(line.contains("suite-cli") && line.ends_with(" connect"), "{line}");
    }

    #[test]
    fn a_launcher_that_is_the_command_line_itself_is_not_asked_again() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        // started by its own connect, as the launcher: it stops, also after --cli
        assert!(started_by_itself(&args(&["connect"]), true) && started_by_itself(&args(&["--cli", "connect", "claude"]), true));
        // by a person or an assistant, or for anything else, it goes on
        assert!(!started_by_itself(&args(&["connect"]), false) && !started_by_itself(&args(&["mcp"]), true) && !started_by_itself(&args(&[]), true));
    }

    #[test]
    fn the_command_line_is_that_of_every_openaec_tool() {
        let tool = tool();
        assert_eq!((tool.app, tool.name), ("suite", "Open BIM Suite"));
        // a wrong call is told before anything runs: 2, and nothing started
        for args in [vec!["run"], vec!["run", "--cmd", "no.such"], vec!["run", "--cmd", r#"document.inspect={"nonsense":1}"#], vec!["run", "--nonsense"], vec!["nope"], vec!["connect", "a", "b"]] {
            assert_eq!(cli::main(&tool, args.iter().map(|a| a.to_string())), 2, "{args:?}");
        }
        assert_eq!(cli::main(&tool, ["commands".to_string()]), 0);
    }
}
