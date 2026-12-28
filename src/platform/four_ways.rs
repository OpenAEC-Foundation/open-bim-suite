//! The same work done four ways: by hand in the window, on the command line, by an assistant over
//! MCP and by a program over the HTTP API. What each gives is held beside the others.

use super::*;
use crate::app::kinds::validator::events::{Event as Collab, Report};
use crate::app::kinds::validator::inform::{Event as Inform, Key};
use crate::app::kinds::validator::rules::Amount;
use crate::app::ext::*;
use crate::app::{App, Status};
use crate::platform::desktop::cli::Session;
use openaec_command::{Folders, Host};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;

/// The wall that is added to the file, and the number it gets there.
const ENDS: [[f64; 2]; 2] = [[0.0, 2.0], [8.0, 2.0]];
const ADDED: u64 = 3;
const KEY: &str = "a-key-for-this-test-alone";

/// What the work gives: the elements (number, class, name), the quantities by class, the properties
/// of the wall that was added, the model as IFC 4x3, and the report of the check of that file.
#[derive(Debug, PartialEq)]
struct Given {
    elements: Value,
    quantities: Value,
    properties: Value,
    ifc: String,
    report: String,
}

/// The text of a file in which every GlobalId is replaced by which one it is (they are made anew at
/// every export), without the line that says when it was written.
fn lasting(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
    let letter = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut out = String::new();
    for line in text.lines().filter(|line| !line.starts_with("FILE_NAME(")) {
        for part in line.split_inclusive(|c: char| !letter(c)) {
            let word = part.trim_end_matches(|c: char| !letter(c));
            if word.len() == 22 && word.starts_with(['0', '1', '2', '3']) {
                let next = seen.len();
                out += &format!("id {}", seen.entry(word).or_insert(next));
                out += &part[word.len()..];
            } else {
                out += part;
            }
        }
        out.push('\n');
    }
    out
}

/// The work by commands: `run` gives a command by its name with its parameters, whichever way.
fn by_commands(start: &Path, folder: &Path, run: &mut dyn FnMut(&str, Value) -> Value) -> Given {
    let (ifc, report) = (folder.join("house.ifc"), folder.join("report.json"));
    run("file.open", json!({ "path": start }));
    run("model.add", json!({ "kind": "wall", "at": ENDS }));
    let listed = run("model.list", json!({ "elements": format!("1..{ADDED}") }));
    let elements = listed["rows"].as_array().unwrap().iter().map(|row| json!([row[0], row[1], row[2]])).collect();
    let table = run("takeoff.make", json!({ "group_by": ["class"], "shows": "volume" }));
    let properties = run("element.get", json!({ "id": ADDED }))["properties"].take();
    run("file.save", json!({ "path": ifc, "schema": "IFC4X3" }));
    run("file.open", json!({ "path": ifc }));
    run("check.run", json!({}));
    run("report.save", json!({ "kind": "json", "path": report }));
    Given { elements, quantities: json!({ "columns": table["columns"], "rows": table["rows"] }), properties, ifc: lasting(&ifc), report: lasting(&report) }
}

/// The window with a person at it: what a click, a key and the answer of a file window send.
struct Window(Runner);

impl Window {
    fn with(file: &Path) -> Self {
        let mut window = Self(Runner::new(studio(Product::Modeller, Some(Language::English)), Size::new(1600.0, 1000.0)).unwrap().0);
        window.send(Message::Picked(Some(crate::loaders::Source::File(file.into()))));
        window.until("the file is open", |app| app.model.is_some() && !matches!(app.status, Status::Loading { .. }));
        window
    }

    fn app(&mut self) -> &mut App {
        &mut self.0.studio.app
    }

    fn send(&mut self, message: Message) {
        self.0.update(Msg::App(message));
    }

    /// What a click on button `id` sends.
    fn click_of(&self, id: &str) -> Msg {
        let button = self.0.studio.command(id);
        assert!(button.enabled, "{id}");
        button.message
    }

    fn press(&mut self, id: &str) {
        let click = self.click_of(id);
        self.0.update(click);
    }

    /// Lets the tasks go on, frame after frame, until `done`.
    fn until(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !done(&self.0.studio.app) {
            assert!(start.elapsed() < Duration::from_secs(120), "{what}");
            self.0.step(Duration::from_millis(16));
            self.0.frame(Instant::now());
        }
    }
}

/// The same work by hand.
fn by_hand(start: &Path, folder: &Path) -> Given {
    let (ifc, report) = (folder.join("house.ifc"), folder.join("report.json"));
    let mut window = Window::with(start);
    // the wall drawn from above with its tool: two clicks, and Escape
    window.press("camera.top");
    window.app().finish_animation();
    window.press("model.wall");
    for [x, y] in ENDS {
        window.app().place_model_point(x, y, None, None).unwrap();
    }
    window.send(Message::Escape);
    window.send(Message::Escape);
    let elements = window.app().modeller.model.iter().map(|e| json!([e.id.0, e.class(), e.name])).collect();
    // the quantities set up in the panel and made into a table
    let class = Key { key: suite_validator::inform::CLASS.into(), label: "Class".into() };
    for event in [Inform::TakeoffGroup(0, class), Inform::TakeoffShows(Amount::Volume), Inform::MakeTakeoff] {
        window.send(Message::Collab(Collab::Inform(event)));
    }
    let table = window.app().schedules.last().expect("the table under the view");
    let rows: Vec<Vec<String>> = table.rows.iter().map(|row| row.cells.iter().map(|cell| cell.clone().unwrap_or_default()).collect()).collect();
    let quantities = json!({ "columns": table.columns, "rows": rows });
    let properties = window.app().model.as_ref().unwrap().element_props(ADDED).into_iter().map(|(name, value)| (name, Value::String(value))).collect();
    // the button asks for a file in a window of the system: here is what it is asked for, and its answer
    let Msg::App(Message::SaveIfcDialog(schema)) = window.click_of("file.export-ifc4x3") else { panic!("the export asks where") };
    window.app().save_schema = schema;
    window.send(Message::SavePicked(Some(ifc.clone())));
    window.until("the export is written", |app| !matches!(app.status, Status::Saving { .. }));
    // the file opened, checked with the button and the report saved
    let mut window = Window::with(&ifc);
    window.press("collaborate.check");
    window.until("the check is done", |app| !app.collab.running && !app.collab.checked.is_empty());
    window.send(Message::Collab(Collab::ExportTo(Report::Json, Some(report.clone()))));
    Given { elements, quantities, properties: Value::Object(properties), ifc: lasting(&ifc), report: lasting(&report) }
}

/// Sends `body` to the service on `port` of this computer and gives its answer.
fn post(port: u16, path: &str, body: &Value) -> Value {
    let body = body.to_string();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    write!(stream, "POST {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {KEY}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, said) = answer.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 200"), "{path} {body}: {answer}");
    serde_json::from_str(said).unwrap()
}

/// A service of its own on a free port of this computer.
fn served() -> u16 {
    listen(mcp::HttpConfig::new(Ipv4Addr::LOCALHOST.into(), 0, KEY.into()).unwrap(), started_here()).unwrap()
}

#[test]
fn the_window_the_command_line_an_assistant_and_a_program_give_the_same() {
    let dir = std::env::temp_dir().join(format!("suite-four-ways-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let folder = |name: &str| {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    // the file each of them opens: a wall with a door
    let start = folder("start").join("house.ifcx");
    let session = || Session::over(started_here(), Folders::everywhere());
    let mut suite = session();
    for (id, params) in [
        ("file.new", json!({ "level": "Ground", "discard": true })),
        ("model.level", json!({ "levels": [{ "name": "First", "elevation": 3 }] })),
        ("model.add", json!({ "kind": "wall", "level": "Ground", "at": [[0, 0], [8, 0]], "width": 0.3, "as": "front" })),
        ("model.add", json!({ "kind": "door", "in": "$front.0", "at": [6] })),
        ("file.save", json!({ "path": start })),
    ] {
        suite.execute(id, &params).unwrap_or_else(|why| panic!("{id}: {why}"));
    }

    // (on a stack as large as that of the window)
    let (from, to) = (start.clone(), folder("window"));
    let hand = std::thread::Builder::new().stack_size(16 << 20).spawn(move || by_hand(&from, &to)).unwrap().join().expect("the work by hand");

    let mut suite = session();
    let line = by_commands(&start, &folder("line"), &mut |id, params| suite.execute(id, &params).unwrap_or_else(|why| panic!("{id}: {why}")));

    let port = served();
    let assistant = by_commands(&start, &folder("assistant"), &mut |id, params| {
        let call = json!({ "name": "suite_command_run", "arguments": { "commands": [{ "command": id, "params": params }] } });
        let mut answer = post(port, "/mcp", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": call }));
        assert_eq!(answer["result"]["isError"], false, "{id}: {answer}");
        let mut said: Value = serde_json::from_str(answer["result"]["content"][0]["text"].take().as_str().unwrap()).unwrap();
        said["results"][0].take()
    });

    let port = served();
    let program = by_commands(&start, &folder("program"), &mut |id, params| post(port, &format!("/v1/tools/{id}"), &params));

    // the work was done
    assert_eq!(hand.elements, json!([[1, "IfcWall", "Wall 1"], [2, "IfcDoor", "Door 1"], [ADDED, "IfcWall", "Wall 2"]]));
    assert_eq!(hand.quantities["rows"].as_array().map(Vec::len), Some(3), "doors, walls and the total: {}", hand.quantities);
    assert_eq!(hand.properties["Length"], "8.000 m");
    assert_eq!(hand.ifc.matches("=IFCWALL(").count(), 2);
    assert!(hand.report.contains("IfcRoot.UR1") && hand.report.contains("id 0"), "the file was checked: {}", hand.report);
    // and gives the same, whichever way
    for (way, given) in [("the command line", line), ("an assistant", assistant), ("a program", program)] {
        assert_eq!(given.elements, hand.elements, "{way}");
        assert_eq!(given.quantities, hand.quantities, "{way}");
        assert_eq!(given.properties, hand.properties, "{way}");
        for (what, given, by_hand) in [("the export", &given.ifc, &hand.ifc), ("the report", &given.report, &hand.report)] {
            let differs = given.lines().zip(by_hand.lines()).find(|(a, b)| a != b);
            assert!(given == by_hand, "{way}, {what}: {} and {} lines, {differs:?}", given.lines().count(), by_hand.lines().count());
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
