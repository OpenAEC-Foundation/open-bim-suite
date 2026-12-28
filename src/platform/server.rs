//! Open BIM Suite without a window: the same program, driven over HTTP. For scripts, web services
//! and AI agents that make a model, lay drawings on sheets and write them out, on a computer or a
//! server where nobody looks at a screen.
//!
//! Usage:
//!   open-bim-headless [FILE] [--port 8765] [--host 127.0.0.1] [--folder DIR]
//!                     [--product modeller] [--language en|nl] [--size 1600x1000]
//!
//! What it serves (every request but those that say so with `Authorization: Bearer <key>`). The
//! addresses under `/v1` are those of every calculation service of the SuperCloud, the others
//! those this program had before; `docs/api.md` says the whole of the former:
//!
//! | Request | What |
//! |---------|------|
//! | `GET /v1/health` | Whether it runs, and its version; without a key. |
//! | `GET /v1/openapi.json` | The commands as an OpenAPI description; without a key. |
//! | `GET /v1/tools` | The commands, each with what it takes. |
//! | `POST /v1/tools/<command>` | Runs one command; the body holds its parameters. |
//! | `GET`, `PUT`, `DELETE /v1/files/<path>` | The work folder: a listing, a file out, in or away. |
//! | `GET /health` | The same as `/v1/health`. |
//! | `GET /api` | The commands, each with what it takes. |
//! | `GET /openapi.json` | The same as an OpenAPI description. |
//! | `POST /api/<command>` | Runs one command; the body holds its parameters. |
//! | `POST /api/run` | Runs `{"commands": [{"id", "params", "as"}]}` one after another. |
//! | `GET /files/<folder>` | What is in a folder of the work folder. |
//! | `GET /files/<file>` | A file of it, such as a drawing just written. |
//! | `PUT /files/<file>` | Puts a file there (`?overwrite=true` replaces one). |
//! | `POST /mcp` | MCP, for AI agents. |
//!
//! The key is one made at the start, or your own: its SHA-256 in `API_KEY_SHA256`, or itself in
//! `OPEN_BIM_TOKEN`. The program keeps only the SHA-256. The first line on the standard output
//! says where the server listens, with the key when it was made here. Commands reach only files
//! in `--folder` (the current folder without it). One process holds one project: run one per
//! project, each on a port of its own.
//!
//! The app itself runs here, with its own update function and the tasks and subscriptions it asks
//! for ([`Runner`]): a command does what it does in the window. Only a picture needs a graphics
//! adapter (a software one will do); modelling and drawings need none.

use crate::app::kinds::remote::base::RemoteCall;
use crate::app::Message;
use crate::export::source::sha256_hex;
use crate::mcp::{self, Reply};
use crate::product::{Edition, Product};
use crate::shell::{Msg, Studio};
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::{clipboard, widget};
use iced::{mouse, window, Rectangle, Size};
use iced_test::futures::futures::channel::mpsc as stream;
use iced_test::futures::futures::StreamExt;
use iced_test::futures::{subscription, Executor, Runtime};
use iced_test::runtime::{self, task, user_interface, UserInterface};
use openaec_ui::Language;
use serde_json::{json, Value};
use std::io::IsTerminal;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// Finds where the view under its tabs lies.
#[derive(Default)]
struct Workspace(Option<Rectangle>);

impl widget::Operation for Workspace {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&widget::Id>, bounds: Rectangle) {
        if id == Some(&crate::shell::view::WORKSPACE) {
            self.0 = Some(bounds);
        }
    }
}

/// What reaches the thread the app lives on.
enum Event {
    /// Something a task or a subscription of the app wants done.
    Action(runtime::Action<Msg>),
    /// A command of a client.
    Call(RemoteCall),
}

/// Where commands go.
/// Sends commands to the app and waits for their answers.
#[derive(Clone)]
pub(super) struct Line {
    /// To the app without a window, in this process.
    to: stream::UnboundedSender<Event>,
    /// How many commands asked for under `/v1` are being done.
    busy: Arc<AtomicUsize>,
}

/// The most of them at once; the app does one after another, so more would only wait.
const AT_ONCE: usize = 2;

/// A command's place among the [`AT_ONCE`], given back when it is answered.
struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Line {
    fn place(&self) -> Option<Place> {
        // (taken first: a place that was one too many is given back by its drop)
        let before = self.busy.fetch_add(1, Ordering::AcqRel);
        let place = Place(self.busy.clone());
        (before < AT_ONCE).then_some(place)
    }

    pub(super) fn call(&self, cmd: &str, args: &Value, timeout: Duration) -> Result<Value, String> {
        let events = &self.to;
        let (call, answer) = RemoteCall::new(cmd, args.clone());
        events.unbounded_send(Event::Call(call)).map_err(|_| "the program is closing".to_string())?;
        answer.recv_timeout(timeout).unwrap_or_else(|e| match e {
            mpsc::RecvTimeoutError::Timeout => {
                // the app is still at it: its place stays taken until it is done, else those who
                // ask after this one would wait behind it in a longer and longer row
                self.busy.fetch_add(1, Ordering::AcqRel);
                let place = Place(self.busy.clone());
                std::thread::spawn(move || {
                    let _ = answer.recv();
                    drop(place);
                });
                Err(format!("{TOO_LONG} {} s", timeout.as_secs()))
            }
            mpsc::RecvTimeoutError::Disconnected => Err("the command was dropped".to_string()),
        })
    }
}

const TOO_LONG: &str = "no answer within";

/// The app without a window: it runs the app's update function, what its tasks and subscriptions
/// bring, and draws a frame only when a picture is asked for.
pub(super) struct Runner {
    studio: Studio,
    size: Size,
    window: window::Id,
    runtime: Runtime<iced::executor::Default, stream::UnboundedSender<Event>, Event>,
    events: mpsc::Receiver<Event>,
    cache: Option<user_interface::Cache>,
    /// Draws the pictures; made when the first is asked for.
    renderer: Option<iced::Renderer>,
}

impl Runner {
    fn new(studio: Studio, size: Size) -> Result<(Self, Line), String> {
        let (sender, mut receiver) = stream::unbounded();
        // the app waits for events with a time-out, which a channel of the standard library has
        let (pass, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("events".into())
            .spawn(move || {
                iced_test::futures::futures::executor::block_on(async {
                    while let Some(event) = receiver.next().await {
                        if pass.send(event).is_err() {
                            break;
                        }
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        let executor = <iced::executor::Default as Executor>::new().map_err(|e| e.to_string())?;
        let mut runner = Self {
            studio,
            size,
            window: window::Id::unique(),
            runtime: Runtime::new(executor, sender.clone()),
            events,
            cache: Some(user_interface::Cache::default()),
            renderer: None,
        };
        runner.studio.app.viewport_size = runner.studio.viewport_in(size.width, size.height);
        runner.update(Msg::Sized(size));
        Ok((runner, Line { to: sender, busy: Arc::default() }))
    }

    fn update(&mut self, message: Msg) {
        let studio = &mut self.studio;
        let task = self.runtime.enter(|| studio.update(message));
        let studio = &self.studio;
        let recipes = self.runtime.enter(|| studio.subscription()).map(|m| Event::Action(runtime::Action::Output(m)));
        self.runtime.track(subscription::into_recipes(recipes));
        if let Some(actions) = task::into_stream(task) {
            self.runtime.run(actions.map(Event::Action).boxed());
        }
    }

    /// Handles what comes in within `wait`; false when the program is to stop.
    fn step(&mut self, wait: Duration) -> bool {
        match self.events.recv_timeout(wait) {
            Ok(Event::Call(call)) => self.update(Msg::App(Message::Remote(call))),
            Ok(Event::Action(action)) => return self.perform(action),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return false,
        }
        true
    }

    pub(super) fn run(mut self) {
        // the frames a window would draw: they carry the steps of a load or an animation. Close
        // together while something happens, and far apart at rest
        let (mut frame, mut busy) = (Instant::now(), Instant::now());
        loop {
            let every = if busy.elapsed() < Duration::from_secs(2) { Duration::from_millis(16) } else { Duration::from_millis(250) };
            let wait = every.saturating_sub(frame.elapsed());
            if !wait.is_zero() {
                let before = Instant::now();
                if !self.step(wait) {
                    return;
                }
                if before.elapsed() < wait {
                    busy = Instant::now();
                    continue;
                }
            }
            frame = Instant::now();
            self.frame(frame);
        }
    }

    /// Tells the app that a frame is due, as a window does.
    fn frame(&mut self, at: Instant) {
        self.runtime.broadcast(subscription::Event::Interaction {
            window: self.window,
            event: iced::Event::Window(window::Event::RedrawRequested(at)),
            status: iced::event::Status::Ignored,
        });
    }

    fn perform(&mut self, action: runtime::Action<Msg>) -> bool {
        use runtime::window::Action as Window;
        match action {
            runtime::Action::Output(message) => self.update(message),
            runtime::Action::Widget(operation) => self.operate(operation),
            runtime::Action::Window(action) => match action {
                Window::GetOldest(reply) | Window::GetLatest(reply) => {
                    let _ = reply.send(Some(self.window));
                }
                Window::GetSize(_, reply) => {
                    let _ = reply.send(self.size);
                }
                Window::Resize(_, size) => {
                    self.size = size;
                    self.update(Msg::Sized(size));
                }
                Window::GetMaximized(_, reply) => {
                    let _ = reply.send(false);
                }
                Window::GetScaleFactor(_, reply) => {
                    let _ = reply.send(1.0);
                }
                Window::Screenshot(_, reply) => match self.picture() {
                    Ok(shot) => {
                        let _ = reply.send(shot);
                    }
                    // (without a picture the task just ends: who asked is told why here)
                    Err(why) => {
                        for call in std::mem::take(&mut self.studio.app.remote.pending_shots) {
                            call.answer(Err(why.clone()));
                        }
                    }
                },
                // the rest is about a window on a screen
                _ => {}
            },
            runtime::Action::Exit => return false,
            _ => {}
        }
        true
    }

    fn operate(&mut self, operation: Box<dyn widget::Operation>) {
        let mut renderer = crate::remote::ui_control::renderer();
        let mut ui = UserInterface::build(self.studio.view(), self.size, self.cache.take().unwrap_or_default(), &mut renderer);
        let mut next = Some(operation);
        while let Some(mut current) = next.take() {
            ui.operate(&renderer, current.as_mut());
            if let widget::operation::Outcome::Chain(chained) = current.finish() {
                next = Some(chained);
            }
        }
        self.cache = Some(ui.into_cache());
    }

    /// The window as it would show now.
    fn picture(&mut self) -> Result<window::Screenshot, String> {
        let mut renderer = match self.renderer.take() {
            Some(renderer) => renderer,
            None => self
                .runtime
                .block_on(<iced::Renderer as Headless>::new(openaec_ui::fonts::BODY, iced::Pixels(16.0), Some("wgpu")))
                .ok_or("a picture needs a graphics adapter, and this computer has none (on Linux, Mesa's lavapipe is one in software); modelling and writing drawings work without")?,
        };
        // the first pass may tell the app how large its view is, which the next one shows
        for last in [false, false, true] {
            let mut messages = Vec::new();
            let mut ui = UserInterface::build(self.studio.view(), self.size, self.cache.take().unwrap_or_default(), &mut renderer);
            let _ = ui.update(
                &[iced::Event::Window(window::Event::RedrawRequested(Instant::now()))],
                mouse::Cursor::Unavailable,
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            let mut workspace = Workspace::default();
            ui.operate(&renderer, &mut workspace);
            if last || messages.is_empty() {
                let theme = self.studio.window_theme();
                let style = iced::theme::Base::base(&theme);
                ui.draw(&mut renderer, &theme, &Style { text_color: style.text_color }, mouse::Cursor::Unavailable);
                self.cache = Some(ui.into_cache());
                // (the 3D view tells where it lies itself, a drawing does not)
                let app = &mut self.studio.app;
                if let Some(at) = workspace.0.filter(|_| app.viewport_origin == (0.0, 0.0) || app.active_sheet.is_some() || app.shown_view().is_some()) {
                    app.viewport_origin = (at.x, at.y);
                    app.viewport_size = (at.width, at.height);
                }
                let size = Size::new(self.size.width.round() as u32, self.size.height.round() as u32);
                let rgba = renderer.screenshot(size, 1.0, style.background_color);
                self.renderer = Some(renderer);
                return Ok(window::Screenshot { rgba: rgba.into(), size, scale_factor: 1.0 });
            }
            self.cache = Some(ui.into_cache());
            for message in messages {
                self.update(message);
            }
        }
        unreachable!("the last pass gives the picture")
    }
}

// ---- the requests -------------------------------------------------------------------------------

/// The part of a path or a query as it was before a client encoded it (`%20`).
fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn error(status: u16, why: impl std::fmt::Display) -> Reply {
    Reply::refusal("", status, &why.to_string())
}

/// Runs one command and gives what it gives, or the status and the reason of its refusal.
fn run_one(call: &mut mcp::Call, command: &str, args: Value) -> Result<Value, (u16, String)> {
    let mut done = mcp::run_list(call, &json!({ "commands": [{ "id": command, "params": args }] }));
    if let Some(why) = done["error"].as_str() {
        // (which command of the list it was says nothing of a list of one)
        let why = why.strip_prefix(&format!("command 1 ({command}): ")).unwrap_or(why);
        return Err((if why.contains(TOO_LONG) { 504 } else { 422 }, why.to_string()));
    }
    let mut results = done["results"].as_array_mut().map(std::mem::take).unwrap_or_default().into_iter();
    let mut result = results.next().unwrap_or_else(|| json!({}));
    // the connections made where the elements meet
    if let (Some(out), Some(Value::Object(more))) = (result.as_object_mut(), results.next()) {
        out.extend(more);
    }
    Ok(result)
}

/// The addresses under `/v1`, as every calculation service of the SuperCloud has them.
fn answer_v1(line: &Line, method: &str, path: &str, query: &str, body: &[u8]) -> Reply {
    let refuse = |status: u16, why: &str| Reply::refusal(path, status, why);
    match (method, path) {
        ("GET", "/v1/health") => Reply::json(200, &json!({ "status": "ok", "name": "Open BIM Suite", "version": crate::shell::VERSION, "api": "v1", "ifcx_schema": bim_library::schema::RELEASE })),
        (_, p) if p == "/v1/files" || p.starts_with("/v1/files/") => work_files(path, "/v1/files", method, query, body),
        ("GET", "/v1/openapi.json") => Reply::json(200, &openapi_v1()),
        ("GET", "/v1/tools") => {
            let tools: Vec<Value> = mcp::described()
                .into_iter()
                .map(|c| json!({ "name": c["id"], "description": c["about"], "inputSchema": { "type": "object", "properties": c["params"], "required": c["required"] } }))
                .collect();
            Reply::json(200, &json!({ "tools": tools }))
        }
        (_, "/v1/openapi.json" | "/v1/tools") => refuse(405, "only GET"),
        (_, p) if p.starts_with("/v1/tools/") => {
            let command = &p["/v1/tools/".len()..];
            if !mcp::is_command(command) {
                return refuse(404, &format!("there is no command {command}"));
            }
            if method != "POST" {
                return refuse(405, "only POST");
            }
            let args = if body.iter().all(u8::is_ascii_whitespace) { Ok(json!({})) } else { serde_json::from_slice::<Value>(body) };
            let args = match args {
                Ok(args) if args.is_object() => args,
                Ok(_) => return refuse(422, "the body is a JSON object with the parameters"),
                Err(e) => return refuse(422, &format!("the body is not JSON: {e}")),
            };
            let Some(_place) = line.place() else { return refuse(503, &format!("{AT_ONCE} commands are being done already")) };
            match run_one(&mut |cmd: &str, args: &Value, timeout: Duration| line.call(cmd, args, timeout), command, args) {
                Ok(result) => Reply::json(200, &result),
                Err((status, why)) => refuse(status, &why),
            }
        }
        _ => refuse(404, "there is /v1/health, /v1/openapi.json, /v1/tools, /v1/tools/<command> and /v1/files/<path>"),
    }
}

fn answer(line: &Line, method: &str, target: &str, body: &[u8]) -> Reply {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let Some(path) = decoded(path) else { return Reply::refusal(path, 400, "the path is not well encoded") };
    if path == "/v1" || path.starts_with("/v1/") {
        return answer_v1(line, method, path.trim_end_matches('/'), query, body);
    }
    let mut call = |cmd: &str, args: &Value, timeout: Duration| line.call(cmd, args, timeout);
    let params = || -> Result<Value, Reply> {
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(json!({}));
        }
        match serde_json::from_slice::<Value>(body) {
            Ok(v) if v.is_object() => Ok(v),
            Ok(_) => Err(error(400, "the body is a JSON object with the parameters")),
            Err(e) => Err(error(400, format!("the body is not JSON: {e}"))),
        }
    };
    match (method, path.trim_end_matches('/')) {
        ("GET", "/api") => Reply::json(200, &json!({ "name": "Open BIM Suite", "version": crate::shell::VERSION, "commands": mcp::described() })),
        ("GET", "/openapi.json") => Reply::json(200, &openapi()),
        ("POST", "/api/run") => match params() {
            Err(refused) => refused,
            Ok(args) => {
                let done = mcp::run_list(&mut call, &args);
                Reply::json(if done.get("error").is_some() { 422 } else { 200 }, &done)
            }
        },
        ("POST", p) if p.starts_with("/api/") => {
            let command = &p["/api/".len()..];
            if !mcp::is_command(command) {
                return error(404, format!("there is no command {command}; GET /api lists them"));
            }
            match params() {
                Err(refused) => refused,
                Ok(args) => match run_one(&mut call, command, args) {
                    Ok(result) => Reply::json(200, &result),
                    Err((status, why)) => error(status, why),
                },
            }
        }
        (_, p) if p == "/files" || p.starts_with("/files/") => work_files(p, "/files", method, query, body),
        (_, "/api" | "/openapi.json") => error(405, "only GET"),
        (_, p) if p.starts_with("/api/") => error(405, "only POST"),
        _ => error(404, "there is /v1/tools, /v1/tools/<command>, /v1/openapi.json, /v1/health, /api, /api/<command>, /api/run, /files/<path>, /openapi.json, /mcp and /health"),
    }
}

/// A request for a file of the work folder: the part of `path` after `under`.
fn work_files(path: &str, under: &str, method: &str, query: &str, body: &[u8]) -> Reply {
    files_in(crate::managed::work_folder().as_deref(), &crate::managed::confine, path, under, method, query, body)
}

/// [`work_files`] in the folder `work`, with `confine` to say which file a name in it is.
fn files_in(work: Option<&Path>, confine: &dyn Fn(&Path) -> Result<PathBuf, String>, path: &str, under: &str, method: &str, query: &str, body: &[u8]) -> Reply {
    let name = path.strip_prefix(under).unwrap_or_default().trim_start_matches('/');
    let overwrite = query.split('&').any(|q| q == "overwrite=true");
    // (on Windows a name with a colon is a hidden part of a file, or another disk)
    if name.contains(':') {
        return Reply::refusal(path, 400, "a name in the work folder has no colon");
    }
    let reach = |name: &str| confine(Path::new(if name.is_empty() { "." } else { name }));
    // the folders a new file stands in come with it, each looked at before it is made
    let made = match name.rsplit_once('/').filter(|_| method == "PUT") {
        Some((folders, _)) => make_folders(folders, &reach),
        None => Ok(()),
    };
    match made.and_then(|()| reach(name)) {
        Err(why) => Reply::refusal(path, 403, &without_folder(&why, work)),
        // (`.` and `a/..` are names of the work folder too)
        Ok(file) if method == "DELETE" && work.is_some_and(|work| same_place(&file, work)) => Reply::refusal(path, 403, "the work folder itself stays"),
        Ok(file) => files(path, method, name, &file, body, overwrite),
    }
}

/// Whether two paths lead to one place, however they are written.
fn same_place(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn make_folders(folders: &str, reach: &dyn Fn(&str) -> Result<PathBuf, String>) -> Result<(), String> {
    let ends = folders.match_indices('/').map(|(at, _)| at).chain([folders.len()]);
    for end in ends {
        let part = &folders[..end];
        let folder = reach(part)?;
        if !folder.is_dir() {
            std::fs::create_dir(&folder).map_err(|e| format!("the folder {part}: {e}"))?;
        }
    }
    Ok(())
}

/// Why a file is not reached, without where the work folder is on this computer.
fn without_folder(why: &str, work: Option<&Path>) -> String {
    work.map_or_else(|| why.to_string(), |work| why.replace(&format!(" {}", work.display()), ""))
}

/// The work folder over HTTP: a listing, a file out, in or away.
fn files(path: &str, method: &str, name: &str, file: &Path, body: &[u8], overwrite: bool) -> Reply {
    let error = |status: u16, why: String| Reply::refusal(path, status, &why);
    match method {
        "GET" if file.is_dir() => {
            let mut list: Vec<Value> = std::fs::read_dir(file)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    let name = e.file_name().to_string_lossy().into_owned();
                    Some(if meta.is_dir() { json!({ "name": name, "folder": true }) } else { json!({ "name": name, "size": meta.len() }) })
                })
                .collect();
            list.sort_by_key(|e| e["name"].as_str().unwrap_or_default().to_lowercase());
            Reply::json(200, &json!({ "files": list }))
        }
        "GET" => match std::fs::read(file) {
            Ok(body) => Reply { status: 200, content_type: content_type(file), body },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => error(404, format!("there is no file {name}")),
            Err(e) => error(500, format!("{name}: {e}")),
        },
        "PUT" if file.is_dir() => error(400, "give the file a name".into()),
        "PUT" if file.exists() && !overwrite => error(409, format!("{name} exists; ?overwrite=true replaces it")),
        "PUT" => match crate::export::write_file(file, overwrite, |out| std::io::Write::write_all(out, body)) {
            Ok(_) => Reply::json(200, &json!({ "file": name, "size": body.len() })),
            // (made by another while this one came in; the reason names the whole path)
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => error(409, format!("{name} exists; ?overwrite=true replaces it")),
            Err(e) => error(500, format!("{name}: {e}")),
        },
        "DELETE" if name.is_empty() => error(403, "the work folder itself stays".into()),
        "DELETE" => match if file.is_dir() { std::fs::remove_dir(file) } else { std::fs::remove_file(file) } {
            Ok(()) => Reply::json(200, &json!({ "deleted": name })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => error(404, format!("there is no file {name}")),
            Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => error(409, format!("the folder {name} is not empty")),
            Err(e) => error(500, format!("{name}: {e}")),
        },
        _ => error(405, "GET, PUT or DELETE".into()),
    }
}

fn content_type(file: &Path) -> &'static str {
    match crate::loaders::extension(file).as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "json" | "ifcx" => "application/json",
        "html" => "text/html; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn openapi() -> Value {
    let said = |about: &str| json!({ "200": { "description": about, "content": { "application/json": { "schema": { "type": "object" } } } }, "422": { "description": "The command was refused; error says why" } });
    let mut paths = serde_json::Map::new();
    for c in mcp::described() {
        let id = c["id"].as_str().unwrap_or_default();
        paths.insert(
            format!("/api/{id}"),
            json!({ "post": {
                "operationId": id, "summary": c["about"],
                "requestBody": { "content": { "application/json": { "schema": { "type": "object", "properties": c["params"], "required": c["required"] } } } },
                "responses": said("What the command gives"),
            } }),
        );
    }
    paths.insert("/api/run".into(), json!({ "post": {
        "operationId": "run", "summary": "Runs commands one after another until the first that fails; model.* commands that follow one another are one step to take back",
        "requestBody": { "content": { "application/json": { "schema": { "type": "object", "required": ["commands"], "properties": { "commands": { "type": "array", "items": {
            "type": "object", "required": ["id"], "properties": { "id": { "type": "string" }, "params": { "type": "object" }, "as": { "type": "string" } } } } } } } } },
        "responses": said("results: what each command gives"),
    } }));
    let path = json!([{ "name": "path", "in": "path", "required": true, "schema": { "type": "string" } }]);
    paths.insert("/files/{path}".into(), json!({
        "get": { "operationId": "getFile", "summary": "A file of the work folder, or what is in a folder of it", "parameters": path, "responses": { "200": { "description": "The file" } } },
        "put": { "operationId": "putFile", "summary": "Puts a file in the work folder", "parameters": path, "requestBody": { "content": { "application/octet-stream": {} } }, "responses": { "200": { "description": "Written" }, "409": { "description": "It exists" } } },
        "delete": { "operationId": "deleteFile", "summary": "Takes a file, or an empty folder, out of the work folder", "parameters": path, "responses": { "200": { "description": "Gone" }, "404": { "description": "There is no such file" } } },
    }));
    json!({
        "openapi": "3.1.0",
        "info": { "title": "Open BIM Suite", "version": crate::shell::VERSION },
        "security": [{ "token": [] }],
        "components": { "securitySchemes": { "token": { "type": "http", "scheme": "bearer" } } },
        "paths": paths,
    })
}

/// The description of the addresses under `/v1`, made from the list of commands.
fn openapi_v1() -> Value {
    let whole = |about: &str| json!({ "description": about, "content": { "application/json": { "schema": { "type": "object" } } } });
    let refused = |about: &str| json!({ "description": about, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Refusal" } } } });
    let mut paths = serde_json::Map::new();
    paths.insert("/v1/health".into(), json!({ "get": { "operationId": "health", "summary": "Whether the service runs, and its version", "security": [], "responses": { "200": whole("status, name, version, api, and ifcx_schema: the release of the shared schema IFCX is written by") } } }));
    paths.insert("/v1/openapi.json".into(), json!({ "get": { "operationId": "description", "summary": "This description", "security": [], "responses": { "200": whole("An OpenAPI 3.1 description") } } }));
    paths.insert("/v1/tools".into(), json!({ "get": { "operationId": "tools", "summary": "Every command with what it takes", "responses": { "200": whole("tools: name, description and inputSchema of each"), "401": refused("No key, or a wrong one") } } }));
    for c in mcp::described() {
        let id = c["id"].as_str().unwrap_or_default();
        paths.insert(
            format!("/v1/tools/{id}"),
            json!({ "post": {
                "operationId": id, "summary": c["about"],
                "requestBody": { "content": { "application/json": { "schema": { "type": "object", "properties": c["params"], "required": c["required"] } } } },
                "responses": {
                    "200": whole("What the command gives"),
                    "401": refused("No key, or a wrong one"),
                    "413": refused("The body is larger than 2 MB"),
                    "422": refused("The input is not right, or the command was refused"),
                    "503": refused("Two commands are being done already"),
                    "504": refused("The command took too long"),
                },
            } }),
        );
    }
    let text = json!({ "type": "string" });
    let at = json!({ "name": "path", "in": "path", "required": true, "schema": text });
    let replace = json!({ "name": "overwrite", "in": "query", "schema": { "type": "boolean" }, "description": "Replaces a file that is there" });
    paths.insert("/v1/files".into(), json!({ "get": { "operationId": "listFiles", "summary": "What is in the work folder", "responses": { "200": whole("files: name and size, or folder"), "401": refused("No key, or a wrong one") } } }));
    paths.insert("/v1/files/{path}".into(), json!({
        "get": { "operationId": "getFile", "summary": "A file of the work folder, or what is in a folder of it", "parameters": [at], "responses": { "200": { "description": "The file", "content": { "application/octet-stream": {} } }, "403": refused("Outside the work folder"), "404": refused("There is no such file") } },
        "put": { "operationId": "putFile", "summary": "Puts a file in the work folder, with the folders it stands in", "parameters": [at, replace], "requestBody": { "required": true, "content": { "application/octet-stream": {} } }, "responses": { "200": whole("file and size"), "403": refused("Outside the work folder"), "409": refused("It exists"), "413": refused("Larger than this service takes") } },
        "delete": { "operationId": "deleteFile", "summary": "Takes a file, or an empty folder, out of the work folder", "parameters": [at], "responses": { "200": whole("deleted: its path"), "404": refused("There is no such file"), "409": refused("The folder is not empty") } },
    }));
    json!({
        "openapi": "3.1.0",
        "info": { "title": "Open BIM Suite", "version": crate::shell::VERSION },
        "security": [{ "key": [] }],
        "components": {
            "securitySchemes": { "key": { "type": "http", "scheme": "bearer" } },
            "schemas": { "Refusal": { "type": "object", "required": ["error_code", "melding", "remedie"], "properties": { "error_code": text, "melding": text, "remedie": text } } },
        },
        "paths": paths,
    })
}

// ---- the program --------------------------------------------------------------------------------

pub(super) struct Options {
    file: Option<PathBuf>,
    host: IpAddr,
    port: u16,
    folder: PathBuf,
    product: Product,
    language: Option<Language>,
    size: Size,
    /// The largest file a client may put (bytes); without it that of the server.
    max_file: Option<usize>,
}

const USAGE: &str = "open-bim-headless [FILE] [--port 8765] [--host 127.0.0.1] [--folder DIR] [--product modeller] [--language en|nl] [--size 1600x1000] [--max-file MB]\n\
The key clients send is one made at the start, or your own: its SHA-256 in API_KEY_SHA256 (two with a comma while you change it), or itself in OPEN_BIM_TOKEN.";

pub(super) fn options(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options {
        file: None,
        host: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 8765,
        folder: PathBuf::from("."),
        product: Product::Modeller,
        language: None,
        size: Size::new(1600.0, 1000.0),
        max_file: None,
    };
    let mut args = args;
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--port" => o.port = value()?.parse().map_err(|_| "--port is a number up to 65535 (0: a free one)")?,
            "--host" => o.host = value()?.parse().map_err(|_| "--host is an IP address, such as 0.0.0.0")?,
            "--folder" => o.folder = PathBuf::from(value()?),
            "--max-file" => o.max_file = Some(value()?.parse::<usize>().ok().filter(|mb| (1..=1024).contains(mb)).ok_or("--max-file is a number of megabytes from 1 to 1024")? << 20),
            "--product" => o.product = value().map(|v| Product::parse(&v))?.filter(|p| p.built()).ok_or("this build has no such product")?,
            "--language" => o.language = Some(value().map(|v| Language::from_code(&v))?.ok_or("--language en|nl")?),
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').and_then(|(w, h)| Some((w.parse::<u16>().ok()?, h.parse::<u16>().ok()?))).filter(|(w, h)| (640..=8192).contains(w) && (400..=8192).contains(h)).ok_or("--size is WIDTHxHEIGHT, from 640x400 to 8192x8192")?;
                o.size = Size::new(w.into(), h.into());
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}\n{USAGE}")),
            file => o.file = Some(PathBuf::from(file)),
        }
    }
    if !o.folder.is_dir() {
        return Err(format!("--folder {}: there is no such folder", o.folder.display()));
    }
    Ok(o)
}

/// The app as it starts here: its product shown, and in the Modeller a project to work in.
fn studio(product: Product, language: Option<Language>) -> Studio {
    let mut studio = Studio::new(crate::app::App::default()).with_edition(Edition::Studio);
    studio.set_look(None, language);
    studio.set_product(product);
    studio
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("{}", crate::shell::VERSION);
        return;
    }
    let by_hand = args.is_empty() && std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    if let Err(e) = options(args.into_iter()).and_then(serve) {
        eprintln!("error: {e}");
        // started with a double click its console closes with it, and nobody reads why
        if by_hand && cfg!(windows) {
            eprintln!("Press Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(2);
    }
}

/// What the app has at its start in a window: its parts joined and its fonts.
fn ready() -> Result<(), String> {
    crate::app::wiring::install();
    openaec_ui::fonts::install_fallback();
    for font in [crate::INTER_REGULAR, crate::INTER_SEMIBOLD].into_iter().chain(openaec_ui::fonts::FILES.iter().copied()) {
        iced::advanced::graphics::text::font_system().write().map_err(|e| e.to_string())?.load_font(std::borrow::Cow::Borrowed(font));
    }
    Ok(())
}

/// The suite without a window for the command line. The person at the keyboard named its files,
/// so they may be anywhere.
pub(super) fn in_memory(file: Option<PathBuf>) -> Result<(Runner, Line), String> {
    ready()?;
    crate::managed::fix_work_folder(false);
    let mut app = studio(Product::Modeller, None);
    app.app.pending_open = file;
    Runner::new(app, Size::new(1600.0, 1000.0))
}

/// Answers the requests that come in for `line`; the port they come in at.
fn listen(config: mcp::HttpConfig, line: Line) -> Result<u16, String> {
    let api = line.clone();
    config
        .serve_with(
            move |body| mcp::handle_text(body, mcp::Names::Commands, &mut |cmd: &str, args: &Value, timeout| line.call(cmd, args, timeout)),
            Some(std::sync::Arc::new(move |method: &str, target: &str, body: &[u8]| answer(&api, method, target, body))),
        )
        .map_err(|e| e.to_string())
}

/// What a person reads who started it by hand: it has no window, so nothing else shows it runs.
fn waiting(port: u16) -> String {
    format!(
        "\nOpen BIM Suite runs without a window and waits for commands on port {port}.\n\
         It is meant for scripts, web services and AI agents; to work with a window, start Open BIM Suite.\n\
         Leave this window open while it is used. Close it, or press Ctrl+C, to stop.\n\
         How to use it: headless.md beside this program."
    )
}

pub(super) fn serve(o: Options) -> Result<(), String> {
    ready()?;
    // the token leaves the environment before a child process can read it
    let set = |name: &str| std::env::var(name).ok().filter(|t| !t.trim().is_empty());
    let (given, hash) = (set("OPEN_BIM_TOKEN"), set("API_KEY_SHA256"));
    if given.is_some() && hash.is_some() {
        return Err("set API_KEY_SHA256 or OPEN_BIM_TOKEN, not both".into());
    }
    let file = o.file.as_ref().map(|f| std::path::absolute(f).map_err(|e| e.to_string())).transpose()?;
    // (no other thread runs yet)
    std::env::remove_var("OPEN_BIM_TOKEN");
    std::env::remove_var("API_KEY_SHA256");
    std::env::set_var("OPENAEC_MAP", &o.folder);
    crate::managed::fix_work_folder(true);
    let made = (given.is_none() && hash.is_none()).then(crate::remote::new_token);
    let config = match (hash, given.or_else(|| made.clone())) {
        (Some(hash), _) => mcp::HttpConfig::of_hash(o.host, o.port, &hash, sha256_hex).map_err(|e| format!("API_KEY_SHA256: {e}"))?,
        (None, key) => mcp::HttpConfig::new(o.host, o.port, key.unwrap_or_default())?.hashed(sha256_hex),
    };
    let config = match o.max_file {
        Some(most) => config.with_files_of(most),
        None => config,
    };
    let mut app = studio(o.product, o.language);
    app.app.pending_open = file;
    let (runner, line) = Runner::new(app, o.size)?;
    #[cfg(unix)]
    super::stop_on_sigterm();
    let port = listen(config, line).map_err(|e| format!("{}:{}: {e}\nIs it running already? --port 0 takes a free port.", o.host, o.port))?;
    let mut started = json!({ "url": format!("http://{}", std::net::SocketAddr::new(o.host, port)), "folder": crate::managed::work_folder() });
    if let Some(key) = made {
        // (`token` is what this line called it before)
        started["token"] = json!(key);
        started["key"] = json!(key);
    }
    println!("{started}");
    if std::io::stderr().is_terminal() {
        eprintln!("{}", waiting(port));
    }
    runner.run();
    Ok(())
}

/// A server in this process: the app on a thread of its own, as `main` has it.
#[cfg(test)]
pub(super) fn started_here() -> Line {
    let (tell, line) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let (runner, line) = Runner::new(studio(Product::Modeller, Some(Language::English)), Size::new(1200.0, 800.0)).unwrap();
            tell.send(line).unwrap();
            runner.run();
        })
        .unwrap();
    line.recv_timeout(Duration::from_secs(60)).unwrap()
}

#[cfg(all(test, feature = "validator"))]
#[path = "four_ways.rs"]
mod four_ways;

#[cfg(test)]
mod tests {
    use super::started_here as started;
    use super::*;

    fn post(line: &Line, target: &str, body: Value) -> (u16, Value) {
        let reply = answer(line, "POST", target, body.to_string().as_bytes());
        (reply.status, serde_json::from_slice(&reply.body).unwrap())
    }

    #[test]
    fn a_model_and_its_drawing_are_made_over_http_without_a_window() {
        let line = started();
        assert_eq!(post(&line, "/api/file.new", json!({ "level": "Ground" })).0, 200);
        let (status, added) = post(&line, "/api/model.add", json!({ "kind": "wall", "at": [[0, 0], [8, 0], [8, 6], [0, 6]], "closed": true, "width": 0.3 }));
        assert_eq!(status, 200, "{added}");
        let (status, done) = post(&line, "/api/run", json!({ "commands": [
            { "id": "model.list", "params": {} },
            { "id": "drawings", "params": { "action": "new_sheet", "name": "Plans" } },
            { "id": "drawings", "params": { "action": "list" } },
        ] }));
        assert_eq!((status, done["results"].as_array().unwrap().len()), (200, 3), "{done}");
        let plan = done["results"][2]["plans"][0]["name"].as_str().unwrap().to_string();
        let (status, placed) = post(&line, "/api/drawings", json!({ "action": "place", "sheet": "Plans", "view": plan }));
        assert_eq!(status, 200, "{placed}");
        let file = std::env::temp_dir().join(format!("headless-{}.pdf", std::process::id()));
        let (status, written) = post(&line, "/api/export_sheets", json!({ "action": "export", "format": "pdf", "path": file.display().to_string() }));
        let bytes = std::fs::read(&file);
        let _ = std::fs::remove_file(&file);
        assert_eq!(status, 200, "{written}");
        assert!(bytes.unwrap().starts_with(b"%PDF"));
    }

    #[test]
    fn a_wrong_request_is_told_what_is_wrong() {
        let line = started();
        let (status, said) = post(&line, "/api/model.nothing", json!({}));
        assert_eq!(status, 404, "{said}");
        let (status, said) = post(&line, "/api/model.add", json!({ "kind": "wall" }));
        assert_eq!(status, 422);
        assert!(!said["error"].as_str().unwrap().is_empty());
        assert_eq!(answer(&line, "POST", "/api/model.add", b"[1]").status, 400);
        assert_eq!(answer(&line, "POST", "/api/model.add", b"{").status, 400);
        assert_eq!(answer(&line, "GET", "/api/model.add", b"").status, 405);
        assert_eq!(answer(&line, "GET", "/elsewhere", b"").status, 404);
        assert_eq!(answer(&line, "GET", "/files/%zz", b"").status, 400);
    }

    #[test]
    fn the_addresses_of_v1_give_what_the_older_ones_give() {
        let line = started();
        let get = |target: &str| {
            let reply = answer(&line, "GET", target, b"");
            (reply.status, serde_json::from_slice::<Value>(&reply.body).unwrap())
        };
        assert_eq!(post(&line, "/v1/tools/file.new", json!({ "level": "Ground" })).0, 200);
        let (status, added) = post(&line, "/v1/tools/model.add", json!({ "kind": "wall", "at": [0, 0, 8, 0], "width": 0.3 }));
        assert_eq!(status, 200, "{added}");
        assert_eq!(post(&line, "/v1/tools/model.list", json!({})), post(&line, "/api/model.list", json!({})));
        let (status, tools) = get("/v1/tools");
        let tools = tools["tools"].as_array().unwrap().clone();
        assert_eq!((status, tools.len()), (200, mcp::described().len()));
        assert!(tools.iter().any(|t| t["name"] == "model.add" && t["inputSchema"]["required"][0] == "kind"));
        // every refusal has the same three parts
        let wrong = [
            (post(&line, "/v1/tools/model.nothing", json!({})), 404),
            (post(&line, "/v1/tools/model.add", json!({ "kind": "wall" })), 422),
            (post(&line, "/v1/tools/model.add", json!([1])), 422),
            (get("/v1/tools/model.add"), 405),
            (get("/v1/elsewhere"), 404),
        ];
        for ((status, said), expected) in wrong {
            assert_eq!(status, expected, "{said}");
            assert!(["error_code", "melding", "remedie"].iter().all(|k| said[k].as_str().is_some_and(|t| !t.is_empty())) && said.as_object().unwrap().len() == 3, "{said}");
        }
        assert_eq!(answer(&line, "POST", "/v1/tools/model.add", b"{").status, 422);
        // two at once and no more; a place comes free when its command is answered
        let (one, two) = (line.place(), line.place());
        assert!(one.is_some() && two.is_some());
        assert_eq!(post(&line, "/v1/tools/model.list", json!({})).0, 503);
        assert_eq!(post(&line, "/api/model.list", json!({})).0, 200, "the older addresses wait as before");
        drop(one);
        assert_eq!(post(&line, "/v1/tools/model.list", json!({})).0, 200);
    }

    #[test]
    fn a_command_that_takes_too_long_keeps_its_place_until_it_is_done() {
        let (to, mut events) = stream::unbounded();
        let line = Line { to, busy: Arc::default() };
        assert!(line.call("slow", &json!({}), Duration::from_millis(1)).unwrap_err().contains(TOO_LONG));
        let _one = line.place().unwrap();
        assert!(line.place().is_none(), "the slow one and this one");
        // the app is done with it
        match events.try_recv() {
            Ok(Event::Call(call)) => call.answer(Ok(json!({}))),
            _ => panic!("the command did not come in"),
        }
        assert!((0..500).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            line.place().is_some()
        }));
    }

    #[test]
    fn a_refused_path_does_not_say_where_the_work_folder_is() {
        let work: PathBuf = std::env::temp_dir().components().collect();
        let why = crate::managed::confine_to(Path::new("../x"), Some(&work)).unwrap_err();
        assert!(why.contains(&*work.display().to_string()), "{why}");
        assert_eq!(without_folder(&why, Some(&work)), "../x lies outside the work folder; give a path in it");
        assert_eq!(answer(&started(), "GET", "/files/a.txt:hidden", b"").status, 400);
    }

    #[test]
    fn a_key_is_known_by_its_hash() {
        // of "abc", as the standard gives it
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn every_command_is_in_the_description_and_can_be_called() {
        let v1 = openapi_v1();
        assert_eq!(v1["openapi"], "3.1.0");
        assert!(v1["paths"]["/v1/tools/file.open"]["post"]["requestBody"].is_object() && v1["paths"]["/v1/health"].is_object());
        let description = openapi();
        let paths = description["paths"].as_object().unwrap();
        for id in ["model.add", "file.new", "file.open", "file.save", "drawing.manage", "sheet.export", "edit.undo"] {
            assert!(paths.contains_key(&format!("/api/{id}")) && mcp::is_command(id), "{id}");
        }
        // the names commands had before are still taken
        assert!(mcp::is_command("drawings") && mcp::is_command("export_sheets"));
        assert!(!mcp::is_command("model.nothing") && !mcp::is_command("command_run"));
    }

    #[test]
    fn files_go_in_and_out_and_none_is_replaced_unasked() {
        let dir = std::env::temp_dir().join(format!("headless-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a b.txt");
        assert_eq!(files("/files", "GET", "a b.txt", &file, b"", false).status, 404);
        assert_eq!(files("/files", "PUT", "a b.txt", &file, b"one", false).status, 200);
        assert_eq!(files("/files", "PUT", "a b.txt", &file, b"two", false).status, 409);
        assert_eq!(files("/files", "GET", "a b.txt", &file, b"", false).body, b"one");
        assert_eq!(files("/files", "PUT", "a b.txt", &file, b"two", true).status, 200);
        assert_eq!(files("/files", "GET", "a b.txt", &file, b"", false).body, b"two");
        assert_eq!(files("/files", "POST", "a b.txt", &file, b"", false).status, 405);
        let list: Value = serde_json::from_slice(&files("/files", "GET", "", &dir, b"", false).body).unwrap();
        assert_eq!(list["files"], json!([{ "name": "a b.txt", "size": 3 }]));
        // away: a file, then the empty folder; never the work folder itself
        assert_eq!(files("/v1/files", "DELETE", "x", &dir, b"", false).status, 409);
        assert_eq!(files("/v1/files", "DELETE", "a b.txt", &file, b"", false).status, 200);
        let gone = files("/v1/files/a b.txt", "DELETE", "a b.txt", &file, b"", false);
        let said: Value = serde_json::from_slice(&gone.body).unwrap();
        assert_eq!((gone.status, said["error_code"].as_str(), said.as_object().unwrap().len()), (404, Some("not_found"), 3));
        assert_eq!(files("/v1/files", "DELETE", "", &dir, b"", false).status, 403);
        assert_eq!(files("/v1/files", "DELETE", "x", &dir, b"", false).status, 200);
        assert!(!dir.exists());
        assert_eq!(decoded("/files/a%20b.txt").as_deref(), Some("/files/a b.txt"));
    }

    #[test]
    fn the_folders_of_a_file_come_with_it_and_none_outside() {
        // (in a folder of its own: what is beside the work folder is this test's too)
        let whole = std::env::temp_dir().join(format!("headless-folders-{}", std::process::id()));
        let dir = whole.join("work");
        std::fs::create_dir_all(&dir).unwrap();
        let reach = |name: &str| crate::managed::confine_to(Path::new(name), Some(&dir));
        assert_eq!(make_folders("a/b", &reach), Ok(()));
        assert_eq!(make_folders("a/b", &reach), Ok(()), "they are there");
        assert!(dir.join("a/b").is_dir());
        for outside in ["../x", "a/../../x"] {
            assert!(make_folders(outside, &reach).is_err(), "{outside}");
        }
        assert!(!dir.with_file_name("x").exists());
        // the work folder itself is not taken away, whatever it is called and however empty it is
        let confine = |path: &Path| crate::managed::confine_to(path, Some(&dir));
        let delete = |name: &str| files_in(Some(&dir), &confine, &format!("/v1/files/{name}"), "/v1/files", "DELETE", "", b"").status;
        assert_eq!((delete("a/b"), delete("a")), (200, 200));
        for itself in ["", ".", "./", "a/..", "a/../."] {
            assert_eq!(delete(itself), 403, "{itself}");
            assert!(dir.is_dir(), "{itself}");
        }
        assert_eq!(delete("../x"), 403);
        std::fs::remove_dir_all(&whole).unwrap();
    }

    #[test]
    fn health_says_which_schema_the_service_writes() {
        let reply = answer(&started(), "GET", "/v1/health", b"");
        let said: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!((reply.status, &said["status"], &said["version"], &said["ifcx_schema"]), (200, &json!("ok"), &json!(crate::shell::VERSION), &json!(bim_library::schema::RELEASE)));
    }

    #[test]
    fn options_are_read_and_wrong_ones_refused() {
        let read = |list: &[&str]| options(list.iter().map(|s| s.to_string()));
        let o = read(&["--port", "0", "--host", "0.0.0.0", "--size", "800x600", "--language", "nl", "house.ifcx"]).unwrap();
        assert_eq!((o.port, o.host.to_string(), o.size, o.file), (0, "0.0.0.0".into(), Size::new(800.0, 600.0), Some(PathBuf::from("house.ifcx"))));
        for bad in [&["--port", "x"][..], &["--size", "9x9"], &["--folder", "/no/such/folder"], &["--what"], &["--port"], &["--max-file", "0"], &["--max-file", "9999"]] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
    }
}
