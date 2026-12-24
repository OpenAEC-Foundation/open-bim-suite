//! `suite-cli`: the commands of the suite on the command line, for scripts and for AI agents. A
//! command does here what it does in the window. `run`, `serve` and `pipe` work without a window
//! (`server.rs`), `send` and `serve --app` in the open app, and `mcp` as the user chose
//! (`remote/choice.rs`). The window itself takes the same after `--cli`.

use super::server::{self, Line};
use crate::mcp;
use crate::remote::choice::WhenClosed;
use crate::remote::client::Viewer;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const HELP: &str = "\
Usage: suite-cli <what> [options]

  commands [--search TEXT] [--json]     the name of every command; with --search those that fit, the best first, with
                                        what they take; --json gives everything, for programs
  run [--in FILE] [--cmd 'ID={JSON}']... [--script FILE] [--out FILE] [--overwrite]
                                        commands on a file, without a window; each result is one line of JSON
  send ID [JSON]                        one command in the open app
  mcp [--headless] [--when-closed launch|headless|error] [--prefixed] [--all-tools]
                                        the MCP server for an AI agent, over the standard input and output
  serve [--in FILE] [--port N] [--folder DIR] | serve --app [--port N]
                                        the API for other programs: HTTP on this computer, without a window; --app is the
                                        open app. The first line has the url and a new key; the SHA-256 of a key of your
                                        own goes in API_KEY_SHA256

A script has one command per line, as ID or ID={JSON}; empty lines and lines that begin with # do not count. With
\"as\": \"walls\" in the JSON of a model command, later commands name what it made as \"$walls\".
Exit status: 0 done, 1 a command failed, 2 a wrong call (nothing was run).";

/// Why a call ends without having done what it was asked.
#[derive(Debug, PartialEq)]
enum Stop {
    /// It was called wrongly.
    Usage(String),
    /// A command failed.
    Failed(String),
}

fn usage(why: impl std::fmt::Display) -> Stop {
    Stop::Usage(why.to_string())
}

/// What `run` is asked to do.
#[derive(Debug, Default, PartialEq)]
struct Work {
    file: Option<PathBuf>,
    commands: Vec<Value>,
    out: Option<PathBuf>,
    overwrite: bool,
}

/// Runs the command line and ends the program with its exit status.
pub fn main(args: impl IntoIterator<Item = String>) -> ! {
    let args: Vec<String> = args.into_iter().collect();
    let done = run(args.iter().map(String::as_str).collect(), &mut std::io::stdout());
    std::process::exit(status(done))
}

fn status(done: Result<(), Stop>) -> i32 {
    match done {
        Ok(()) => 0,
        Err(Stop::Failed(why)) => {
            eprintln!("error: {why}");
            1
        }
        Err(Stop::Usage(why)) => {
            eprintln!("error: {why}\nSee suite-cli --help.");
            2
        }
    }
}

fn run(args: Vec<&str>, out: &mut dyn Write) -> Result<(), Stop> {
    let mut say = |text: &str| writeln!(out, "{text}").map_err(|e| Stop::Failed(e.to_string()));
    let (what, rest) = args.split_first().ok_or_else(|| usage("nothing to do"))?;
    match *what {
        "--help" | "-h" | "help" => say(HELP),
        "--version" => say(crate::shell::VERSION),
        "commands" => say(&commands(rest)?),
        "run" => {
            let work = work(rest)?;
            headless(None, move |line| finish(&work, &mut |cmd, args, wait| line.call(cmd, args, wait), &mut std::io::stdout()))
        }
        "send" => {
            let (id, json) = match rest {
                [id] => (*id, "{}"),
                [id, json] => (*id, *json),
                _ => return Err(usage("send ID [JSON]")),
            };
            let command = command(id, json)?;
            let mut viewer = Viewer::new(Some(WhenClosed::Error), false);
            let done = mcp::run_list(&mut |cmd, args, wait| viewer.call(cmd, args, wait), &json!({ "commands": [command] }));
            report(&done, &mut |line| say(line))
        }
        "mcp" => {
            let (mut names, mut closed, mut headless) = (mcp::Names::Commands, None, false);
            let mut rest = rest.iter();
            while let Some(a) = rest.next() {
                match *a {
                    "--headless" => headless = true,
                    "--prefixed" => names = mcp::Names::Prefixed,
                    "--all-tools" => names = mcp::Names::Plain,
                    "--when-closed" => {
                        let name = rest.next().ok_or_else(|| usage("--when-closed needs a value"))?;
                        closed = Some(serde_json::from_value::<WhenClosed>(json!(name)).map_err(|_| usage("--when-closed is launch, headless or error"))?);
                    }
                    other => return Err(usage(format!("unknown option {other}"))),
                }
            }
            let mut viewer = Viewer::new(closed, headless);
            mcp::over_stdio(names, &mut |cmd, args, wait| viewer.call(cmd, args, wait));
            Ok(())
        }
        "serve" if rest.contains(&"--app") => {
            let port = match rest.iter().filter(|a| **a != "--app").copied().collect::<Vec<_>>()[..] {
                [] => 0,
                ["--port", port] => port.parse().map_err(|_| usage("--port is a number up to 65535"))?,
                _ => return Err(usage("serve --app takes only --port: the open app has its own files")),
            };
            let line = Line::to_open_app(Arc::new(Mutex::new(Viewer::new(Some(WhenClosed::Error), false))));
            server::serve_open_app(line, port).map_err(Stop::Failed)
        }
        "serve" => {
            // (a free port, unless one is asked for)
            let mut all = vec!["--port".to_string(), "0".to_string()];
            all.extend(rest.iter().filter(|a| **a != "--in").map(|a| a.to_string()));
            server::options(all.into_iter()).map_err(usage).and_then(|o| server::serve(o).map_err(Stop::Failed))
        }
        "pipe" => headless(None, |line| {
            pipe(&line, std::io::stdin().lock(), &mut std::io::stdout());
            Ok(())
        }),
        other => Err(usage(format!("there is no {other}"))),
    }
}

/// Runs `work` against the suite without a window, which lives on this thread, and ends the
/// program when it is done.
fn headless(file: Option<PathBuf>, work: impl FnOnce(Line) -> Result<(), Stop> + Send + 'static) -> Result<(), Stop> {
    let (runner, line) = server::in_memory(file).map_err(Stop::Failed)?;
    std::thread::Builder::new()
        .name("commands".into())
        .spawn(move || {
            let code = status(work(line));
            let _ = std::io::stdout().flush();
            std::process::exit(code)
        })
        .map_err(|e| Stop::Failed(e.to_string()))?;
    runner.run();
    Ok(())
}

/// What `commands` prints.
fn commands(args: &[&str]) -> Result<String, Stop> {
    let (mut search, mut all) = (None, false);
    let mut args = args.iter();
    while let Some(a) = args.next() {
        match *a {
            "--json" => all = true,
            "--search" => search = Some(*args.next().ok_or_else(|| usage("--search needs a value"))?),
            other => return Err(usage(format!("unknown option {other}"))),
        }
    }
    let found = mcp::catalog(search);
    if all {
        return Ok(json!({ "app": "suite", "name": "Open BIM Suite", "version": crate::shell::VERSION, "commands": found }).to_string());
    }
    Ok(found
        .iter()
        .map(|c| {
            let id = c["id"].as_str().unwrap_or_default();
            if search.is_none() { id.to_string() } else { format!("{id}\n  {}\n  {}", c["description"].as_str().unwrap_or_default(), c["params"]["properties"]) }
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// A command as `run_list` takes it, from its name and the text of its parameters.
fn command(id: &str, params: &str) -> Result<Value, Stop> {
    let id = id.trim();
    if !mcp::is_command(id) {
        return Err(usage(format!("there is no command {id}; suite-cli commands gives them all")));
    }
    let mut params: Value = serde_json::from_str(params).map_err(|e| usage(format!("{id}: {e}")))?;
    let fields = params.as_object_mut().ok_or_else(|| usage(format!("{id}: the parameters are a JSON object")))?;
    if let Some(missing) = mcp::required(id).into_iter().find(|name| !fields.contains_key(name)) {
        return Err(usage(format!("{id}: {missing} is required")));
    }
    let name = fields.remove("as");
    let mut out = json!({ "id": id, "params": params });
    if let Some(name) = name {
        out["as"] = name;
    }
    Ok(out)
}

/// A command written as `ID` or `ID={JSON}`.
fn written(text: &str) -> Result<Value, Stop> {
    let (id, params) = text.split_once('=').unwrap_or((text, "{}"));
    command(id, params)
}

/// What `run` is asked, wholly understood before anything is done.
fn work(args: &[&str]) -> Result<Work, Stop> {
    let mut work = Work::default();
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut value = || args.next().copied().ok_or_else(|| usage(format!("{a} needs a value")));
        let absolute = |p: &str| std::path::absolute(p).map_err(|e| usage(format!("{p}: {e}")));
        let once = |there: &Option<PathBuf>| if there.is_some() { Err(usage(format!("{a} is there twice"))) } else { Ok(()) };
        match *a {
            "--in" => {
                once(&work.file)?;
                work.file = Some(absolute(value()?)?);
            }
            "--out" => {
                once(&work.out)?;
                work.out = Some(absolute(value()?)?);
            }
            "--overwrite" => work.overwrite = true,
            "--cmd" => work.commands.push(written(value()?)?),
            "--script" => {
                let file = value()?;
                let text = std::fs::read_to_string(file).map_err(|e| usage(format!("{file}: {e}")))?;
                for (k, line) in text.trim_start_matches('\u{feff}').lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
                    work.commands.push(written(line.trim()).map_err(|e| match e {
                        Stop::Usage(why) => usage(format!("{file}, line {}: {why}", k + 1)),
                        other => other,
                    })?);
                }
            }
            other => return Err(usage(format!("unknown option {other}"))),
        }
    }
    if work.commands.is_empty() && work.out.is_none() {
        return Err(usage("there is nothing to run: give --cmd, --script or --out"));
    }
    Ok(work)
}

/// Opens the file, runs the commands and saves; a line for the result of each command.
fn finish(work: &Work, call: &mut mcp::Call, out: &mut dyn Write) -> Result<(), Stop> {
    let mut say = |line: &str| writeln!(out, "{line}").map_err(|e| Stop::Failed(e.to_string()));
    match &work.file {
        Some(file) => call("open_file", &json!({ "path": file }), mcp::timeout_of("open_file")),
        None => call("new_project", &json!({ "discard": true }), mcp::timeout_of("new_project")),
    }
    .map_err(Stop::Failed)?;
    if !work.commands.is_empty() {
        report(&mcp::run_list(call, &json!({ "commands": work.commands })), &mut say)?;
    }
    if let Some(file) = &work.out {
        let saved = call("save_file", &json!({ "path": file, "overwrite": work.overwrite }), mcp::timeout_of("save_file")).map_err(Stop::Failed)?;
        say(&saved.to_string())?;
    }
    Ok(())
}

/// Prints what each command gave, and fails when one did.
fn report(done: &Value, say: &mut dyn FnMut(&str) -> Result<(), Stop>) -> Result<(), Stop> {
    for result in done["results"].as_array().into_iter().flatten() {
        say(&result.to_string())?;
    }
    match done["error"].as_str() {
        Some(why) => Err(Stop::Failed(why.to_string())),
        None => Ok(()),
    }
}

/// Takes a command per line and gives an answer per line, until the input ends: how the MCP
/// program works without a window (`remote/client.rs`).
fn pipe(line: &Line, input: impl BufRead, out: &mut dyn Write) {
    for text in input.lines() {
        let Ok(text) = text else { break };
        let answer = match serde_json::from_str::<Value>(&text) {
            Err(e) => Err(format!("bad request: {e}")),
            Ok(asked) => {
                let wait = asked["seconds"].as_u64().map_or(Duration::from_secs(60), Duration::from_secs);
                line.call(asked["cmd"].as_str().unwrap_or_default(), &asked["args"], wait)
            }
        };
        let answer = match answer {
            Ok(result) => json!({ "ok": true, "result": result }),
            Err(why) => json!({ "ok": false, "error": why }),
        };
        if writeln!(out, "{answer}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(args: &[&str]) -> Result<String, Stop> {
        let mut out = Vec::new();
        run(args.to_vec(), &mut out).map(|_| String::from_utf8(out).unwrap())
    }

    #[test]
    fn the_commands_are_listed_searched_and_given_whole() {
        let names = told(&["commands"]).unwrap();
        assert!(names.lines().any(|l| l == "model.add") && names.lines().any(|l| l == "file.save"));
        let found = told(&["commands", "--search", "clash"]).unwrap();
        assert!(found.starts_with("clash_pairs\n  ") && found.contains("collab_clashes\n  "), "{found}");
        let all: Value = serde_json::from_str(&told(&["commands", "--json"]).unwrap()).unwrap();
        assert_eq!((all["app"].as_str(), all["commands"].as_array().unwrap().len()), (Some("suite"), names.lines().count()));
        let undo = all["commands"].as_array().unwrap().iter().find(|c| c["id"] == "edit.undo").unwrap();
        assert!(undo["keywords"].as_array().is_some_and(|k| !k.is_empty()) && undo["params"]["type"] == "object");
    }

    #[test]
    fn a_wrong_call_is_told_before_anything_runs() {
        let script = std::env::temp_dir().join(format!("suite-cli-{}.txt", std::process::id()));
        std::fs::write(&script, "# a comment\n\nmodel.level={\"levels\":[]}\nmodel.nope\n").unwrap();
        let script = script.to_string_lossy().into_owned();
        for (args, why) in [
            (vec!["run"], "nothing to run"),
            (vec!["run", "--cmd"], "needs a value"),
            (vec!["run", "--cmd", "model.nope"], "no command model.nope"),
            (vec!["run", "--cmd", "model.add={"], "EOF"),
            (vec!["run", "--cmd", "model.add=[1]"], "JSON object"),
            (vec!["run", "--cmd", "model.delete"], "elements is required"),
            (vec!["run", "--script", &script], "line 4: there is no command model.nope"),
            (vec!["run", "--out", "a.ifcx", "--out", "b.ifcx"], "twice"),
            (vec!["run", "--nope"], "unknown option"),
            (vec!["mcp", "--when-closed", "later"], "launch, headless or error"),
            (vec!["serve", "--app", "--in", "a.ifcx"], "its own files"),
            (vec!["serve", "--port", "70000"], "up to 65535"),
            (vec!["nope"], "there is no nope"),
            (vec![], "nothing to do"),
        ] {
            match told(&args) {
                Err(Stop::Usage(said)) => assert!(said.contains(why), "{args:?}: {said}"),
                other => panic!("{args:?}: {other:?}"),
            }
        }
        let _ = std::fs::remove_file(script);
    }

    #[test]
    fn a_file_is_opened_changed_and_saved_without_a_window() {
        let dir = std::env::temp_dir().join(format!("suite-cli-{}-run", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (first, second) = (dir.join("a.ifcx"), dir.join("b.ifcx"));
        let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let line = server::started_here();
        let mut done = |args: &[&str]| {
            let mut out = Vec::new();
            finish(&work(args).unwrap(), &mut |cmd, args, wait| line.call(cmd, args, wait), &mut out).map(|_| String::from_utf8(out).unwrap())
        };
        let wall = r#"model.add={"kind":"wall","level":"Ground","at":[[0,0],[8,0]],"width":0.3,"as":"walls"}"#;
        let window = r#"model.add={"kind":"window","in":"$walls.0","at":[2]}"#;
        let said = done(&["--cmd", r#"model.level={"levels":[{"name":"Ground","elevation":0}]}"#, "--cmd", wall, "--cmd", window, "--out", &text(&first)]).unwrap();
        assert!(said.lines().all(|l| serde_json::from_str::<Value>(l).is_ok_and(|v| v.is_object())), "{said}");
        assert!(first.is_file());
        // the file is taken up again, and what is there is only replaced when that is asked
        let listed = done(&["--in", &text(&first), "--cmd", "model.list", "--out", &text(&second)]).unwrap();
        assert!(listed.to_lowercase().contains("window"), "{listed}");
        assert!(matches!(done(&["--in", &text(&first), "--out", &text(&second)]), Err(Stop::Failed(_))));
        done(&["--in", &text(&first), "--out", &text(&second), "--overwrite"]).unwrap();
        assert!(matches!(done(&["--in", &text(&dir.join("none.ifc")), "--out", &text(&second)]), Err(Stop::Failed(_))));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_line_in_is_a_line_out() {
        let line = server::started_here();
        let asked = format!("{}\n{}\n{{\n", json!({ "cmd": "get_state", "args": {} }), json!({ "cmd": "nope", "args": {} }));
        let mut out = Vec::new();
        pipe(&line, asked.as_bytes(), &mut out);
        let answers: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(answers.iter().map(|a| a["ok"].as_bool().unwrap()).collect::<Vec<_>>(), [true, false, false], "{answers:?}");
    }
}
