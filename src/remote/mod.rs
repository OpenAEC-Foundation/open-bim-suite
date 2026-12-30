//! Remote control: a running viewer takes commands over a local socket (see `remote_link` for the
//! protocol), so an AI agent can do through the MCP server `open-3d-viewer-mcp` what a person does
//! in the window: open files, look around, show and hide layers, select, cut, measure and take
//! screenshots. Every command goes through [`App::remote`] on the UI thread, as a click would.

pub mod clash;
pub mod link;
#[cfg(not(target_arch = "wasm32"))]
pub mod choice;
#[cfg(not(target_arch = "wasm32"))]
pub mod commands;
pub mod structural;
pub mod drawings;
pub mod aids;
pub mod groups;
pub mod openings;
pub mod numbering;
pub mod patterns;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod mcp;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod pass;
#[cfg(not(target_arch = "wasm32"))]
pub mod ui_control;

use crate::app::ext::*;
use crate::annotations::Measurement;
use crate::app::{face_at, pick_triangle, App, Message, Status};
use crate::explode::ExplodeMode;
use crate::model::{value_text, Bounds, Model, ViewKind};
use crate::remote_link::{self, Announcement};
use crate::selection::Pickable;
use crate::section::{SectionBox, SectionPlane};
use crate::viewport::camera::ViewPreset;
use crate::viewport::render::{transform_bounds, RenderMode};
use glam::Vec3;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::{window, Task};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{mpsc, Mutex};

mod files;
pub use files::RemoteFilesExt;
mod state;
pub use state::RemoteStateExt;
mod elements;
pub use elements::RemoteElementsExt;
mod pointer;
pub use pointer::RemotePointerExt;
mod view;
pub use view::RemoteViewExt;

pub use crate::app::kinds::remote::base::Answer;

pub use crate::app::kinds::remote::base::RemoteCall;

/// Beside the one modelling command of a call: its work may be shown together with that of the
/// next ones (see `App::show_waiting`).
pub const LATER: &str = "_later";

// ---- the socket -------------------------------------------------------------------------------

/// The socket listens (set once it is bound).
static LISTENING: AtomicBool = AtomicBool::new(false);
/// Clients connected now (the MCP server keeps one connection while it runs).
static CLIENTS: AtomicUsize = AtomicUsize::new(0);
/// When an assistant last had a command carried out through the link of every OpenAEC tool, in
/// seconds since 1970; 0 before the first.
static LAST_COMMAND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// How long after its last command an assistant still counts as connected (seconds).
const CONNECTED_FOR: u64 = 30;

fn seconds_now() -> u64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What the status bar's lamp shows of the remote control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkStatus {
    /// Remote control is off or the socket could not be bound.
    Off,
    /// Listening, no client.
    Ready,
    /// An MCP server (or another client) is connected.
    Connected,
}

pub fn link_status() -> LinkStatus {
    if !LISTENING.load(Ordering::Relaxed) {
        LinkStatus::Off
    } else if CLIENTS.load(Ordering::Relaxed) > 0 || seconds_now().saturating_sub(LAST_COMMAND.load(Ordering::Relaxed)) < CONNECTED_FOR {
        LinkStatus::Connected
    } else {
        LinkStatus::Ready
    }
}

/// An internal command that only makes the window redraw (the lamp changed).
const LINK_CHANGED: &str = "_link";
/// An internal command that asks which file is in front and whether it has work that is not saved.
const FRONT: &str = "_front";

/// The subscription stream: starts the listener and yields its commands as messages.
pub fn serve() -> impl Stream<Item = Message> {
    iced::stream::channel(16, async |mut output| {
        let (tx, mut rx) = iced::futures::channel::mpsc::unbounded::<RemoteCall>();
        // the HTTP endpoint does not need the control port: it keeps its commands coming when
        // that cannot be bound or announced (no settings folder, port taken)
        let http = start_mcp_http(&tx);
        // the link every OpenAEC tool has for assistants; it is open for as long as this runs
        #[cfg(not(target_arch = "wasm32"))]
        let _link = link_for_assistants(&tx);
        if let Err(e) = listen(tx) {
            eprintln!("remote control: {e}");
            if !http {
                return;
            }
        }
        while let Some(call) = rx.next().await {
            if output.send(Message::Remote(call)).await.is_err() {
                break;
            }
        }
    })
}

/// The MCP endpoint over HTTP to start with the control port (OpenAEC SuperCloud), if any.
#[cfg(not(target_arch = "wasm32"))]
static MCP_HTTP: Mutex<Option<crate::mcp::HttpConfig>> = Mutex::new(None);

/// Serves MCP over HTTP from this viewer, besides the control port: the same tools as
/// `open-3d-viewer-mcp`, with the SuperCloud's names, and every call goes through
/// [`App::remote`] as a call from the MCP server does.
#[cfg(not(target_arch = "wasm32"))]
pub fn serve_mcp_http(config: crate::mcp::HttpConfig) {
    *MCP_HTTP.lock().unwrap_or_else(|e| e.into_inner()) = Some(config);
}

/// Starts the MCP endpoint over HTTP, if one is set; whether it serves.
#[cfg(not(target_arch = "wasm32"))]
fn start_mcp_http(tx: &iced::futures::channel::mpsc::UnboundedSender<RemoteCall>) -> bool {
    let Some(config) = MCP_HTTP.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
    let tx = Mutex::new(tx.clone());
    let served = config.serve(move |body| {
        let tx = tx.lock().unwrap_or_else(|e| e.into_inner()).clone();
        crate::mcp::handle_text(body, crate::mcp::Names::Prefixed, &mut |cmd: &str, args: &Value, timeout| {
            let mut args = args.clone();
            admitted(cmd, &mut args)?;
            let (call, rx) = RemoteCall::new(cmd, args);
            tx.unbounded_send(call).map_err(|_| "the viewer is closing".to_string())?;
            rx.recv_timeout(timeout).unwrap_or_else(|e| match e {
                mpsc::RecvTimeoutError::Timeout => Err(format!("the viewer did not answer within {} s", timeout.as_secs())),
                mpsc::RecvTimeoutError::Disconnected => Err("the viewer dropped the command".to_string()),
            })
        })
    });
    if let Err(e) = &served {
        eprintln!("MCP over HTTP: {e}");
    }
    served.is_ok()
}

#[cfg(target_arch = "wasm32")]
fn start_mcp_http(_: &iced::futures::channel::mpsc::UnboundedSender<RemoteCall>) -> bool {
    false
}

/// Opens the link of every OpenAEC tool (`openaec_command::link`): `suite-cli`, and through it an
/// assistant or another program, finds the open app by a file in the folder `OpenAEC/suite` and has
/// commands carried out here under their fixed names, as a click would. None when there is no
/// settings folder or no port to listen on.
#[cfg(not(target_arch = "wasm32"))]
fn link_for_assistants(tx: &iced::futures::channel::mpsc::UnboundedSender<RemoteCall>) -> Option<Arc<openaec_command::link::Server>> {
    use openaec_command::link::{Front, Request, Server, CONTINUE};
    let dir = choice::dir()?;
    fn ask(tx: &iced::futures::channel::mpsc::UnboundedSender<RemoteCall>, cmd: &str, args: Value) -> Result<Value, String> {
        let (call, answer) = RemoteCall::new(cmd, args);
        tx.unbounded_send(call).map_err(|_| "the app is closing".to_string())?;
        answer.recv().map_err(|_| "the app dropped the command".to_string())?
    }
    let carry = {
        let tx = tx.clone();
        move |request: Request| {
            LAST_COMMAND.store(seconds_now(), Ordering::Relaxed);
            let _ = tx.unbounded_send(RemoteCall::new(LINK_CHANGED, Value::Null).0);
            let result = if request.command == CONTINUE {
                // to go on with a document: a file that is not in front is opened, unless work
                // that is not saved would be lost; work that is in no file cannot be taken over
                match request.params["path"].as_str() {
                    None => Err("Open BIM Suite cannot take over a document that is in no file.".to_string()),
                    Some(path) => ask(&tx, FRONT, Value::Null).and_then(|front| {
                        let same = |a: &str, b: &str| std::path::Path::new(a).canonicalize().ok().zip(std::path::Path::new(b).canonicalize().ok()).is_some_and(|(a, b)| a == b);
                        if front["path"].as_str().is_some_and(|open| same(open, path)) {
                            Ok(json!({}))
                        } else if front["unsaved"] == true {
                            Err("Open BIM Suite has work that is not saved in another document.".to_string())
                        } else {
                            ask(&tx, "open_file", json!({ "path": path }))
                        }
                    }),
                }
            } else {
                commands::carry(&request.command, &request.params, &admitted, &mut |plain, args| ask(&tx, plain, args.clone()))
            };
            request.answer(result);
        }
    };
    let server = match Server::start(&dir, crate::shell::VERSION, carry) {
        Ok(server) => Arc::new(server),
        Err(e) => {
            eprintln!("the link for assistants: {e}");
            return None;
        }
    };
    // which document is in front, said whenever it is another one or is saved or not any more
    let (watched, tx) = (Arc::downgrade(&server), tx.clone());
    std::thread::spawn(move || {
        let mut before = None;
        while let Some(server) = watched.upgrade() {
            let Ok(now) = ask(&tx, FRONT, Value::Null) else { break };
            let front = Front { path: now["path"].as_str().map(PathBuf::from), chosen: true, elsewhere: false, unsaved: now["unsaved"] == true };
            if before.as_ref() != Some(&front) && server.front(&front).is_ok() {
                before = Some(front);
            }
            drop(server);
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
    Some(server)
}

fn listen(tx: iced::futures::channel::mpsc::UnboundedSender<RemoteCall>) -> std::io::Result<()> {
    let port = std::env::var("O3V_REMOTE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(0);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let announcement = Announcement { port: listener.local_addr()?.port(), token: new_token(), pid: std::process::id() };
    remote_link::announce(&announcement)?;
    #[cfg(not(target_arch = "wasm32"))]
    pass::listens(announcement.port);
    LISTENING.store(true, Ordering::Relaxed);
    let _ = tx.unbounded_send(RemoteCall::new(LINK_CHANGED, Value::Null).0);
    let token = announcement.token;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (tx, token) = (tx.clone(), token.clone());
            std::thread::spawn(move || connection(stream, &tx, &token));
        }
    });
    Ok(())
}

/// One client: a request per line, an answer per line.
fn connection(stream: TcpStream, tx: &iced::futures::channel::mpsc::UnboundedSender<RemoteCall>, token: &str) {
    let Ok(read) = stream.try_clone() else { return };
    CLIENTS.fetch_add(1, Ordering::Relaxed);
    let _ = tx.unbounded_send(RemoteCall::new(LINK_CHANGED, Value::Null).0);
    serve_client(read, stream, tx, token);
    CLIENTS.fetch_sub(1, Ordering::Relaxed);
    let _ = tx.unbounded_send(RemoteCall::new(LINK_CHANGED, Value::Null).0);
}

fn serve_client(read: TcpStream, stream: TcpStream, tx: &iced::futures::channel::mpsc::UnboundedSender<RemoteCall>, token: &str) {
    // an answer goes at once, whole: not in as many pieces as it has values, each waited for
    let _ = stream.set_nodelay(true);
    let mut write = stream;
    let mut read = BufReader::new(read);
    while let Some(line) = next_line(&mut read, LONGEST) {
        if line.as_ref().is_ok_and(|line| line.trim().is_empty()) {
            continue;
        }
        let (answer, close) = match line.map(|line| serde_json::from_str::<Value>(&line)) {
            Err(why) => (Err(why), true),
            Ok(Err(e)) => (Err(format!("bad request: {e}")), false),
            #[cfg(not(target_arch = "wasm32"))]
            Ok(Ok(req)) if req["token"].as_str().is_some_and(pass::lets_in) => (pass::carry(&req, tx), false),
            Ok(Ok(req)) if req["token"].as_str() != Some(token) => (Err("wrong token".to_string()), true),
            Ok(Ok(mut req)) => {
                let cmd = req["cmd"].as_str().unwrap_or("").to_string();
                let mut args = req["args"].take();
                let admitted = admitted(&cmd, &mut args);
                let (call, rx) = RemoteCall::new(&cmd, args);
                if let Err(why) = admitted {
                    (Err(why), false)
                } else if tx.unbounded_send(call).is_err() {
                    (Err("the viewer is closing".to_string()), true)
                } else {
                    (rx.recv().unwrap_or_else(|_| Err("the viewer dropped the command".to_string())), false)
                }
            }
        };
        let out = match answer {
            Ok(result) => json!({ "ok": true, "result": result }),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        if write.write_all(format!("{out}\n").as_bytes()).is_err() || close {
            break;
        }
    }
}

/// Whether the user lets an agent do this, and where its files are then.
fn admitted(cmd: &str, args: &mut Value) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    return choice::admit(&choice::now(), cmd, args);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (cmd, args);
        Ok(())
    }
}

/// 128 random bits from the standard library's hasher keys.
pub(crate) fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    (0..2u64)
        .map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(nanos ^ ((std::process::id() as u128) << 64) ^ i as u128);
            format!("{:016x}", h.finish())
        })
        .collect()
}

// ---- argument helpers -------------------------------------------------------------------------

fn num(a: &Value, key: &str) -> Option<f32> {
    a.get(key)?.as_f64().map(|v| v as f32)
}

fn flag(a: &Value, key: &str) -> Option<bool> {
    a.get(key)?.as_bool()
}

/// The elements of the modelled project that `key` lists by id. Refused when it holds something
/// else, which would be left out in silence.
fn modelled_ids(a: &Value, key: &str) -> Result<Vec<bim_core::ElementId>, String> {
    let list = match a.get(key) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(v) => v.as_array().ok_or_else(|| format!("{key}: a list of ids"))?,
    };
    list.iter().map(|id| id.as_u64().map(bim_core::ElementId).ok_or_else(|| format!("{key}: {id} is no id of an element"))).collect()
}

/// The most entries a listing gives in one answer.
const MAX_LIST: usize = 200;

pub(crate) use crate::ui::host_io::{base64, encode_png, page};

/// One page of `items` as `{total, offset, returned, truncated, <key>: [...]}`.
pub(crate) fn paged(key: &str, items: Vec<Value>, (offset, limit): (usize, usize)) -> Value {
    let total = items.len();
    let shown: Vec<Value> = items.into_iter().skip(offset).take(limit).collect();
    let mut out = json!({ "total": total, "offset": offset, "returned": shown.len(), "truncated": offset.saturating_add(shown.len()) < total });
    out[key] = Value::Array(shown);
    out
}

/// The list `key` of answer `whole` a page at a time (`offset`, `limit`), for an assistant that
/// keeps all it gets. The page around the viewer in a browser takes it whole.
fn paged_in(mut whole: Value, key: &str, a: &Value) -> Value {
    if cfg!(target_arch = "wasm32") {
        return whole;
    }
    if let Some(Value::Array(all)) = whole.get_mut(key).map(Value::take) {
        for (name, value) in paged(key, all, page(a, MAX_LIST, 1000)).as_object_mut().into_iter().flatten() {
            whole[name.as_str()] = value.take();
        }
    }
    whole
}

/// The longest line a client may send: longer than any command, and no more than the program holds
/// for one client.
const LONGEST: u64 = 16 << 20;

/// The next line of `reader`, without its end; none when there are no more. An error when it goes
/// on for longer than `most` bytes: what comes after it cannot be told from it.
fn next_line(reader: &mut impl BufRead, most: u64) -> Option<Result<String, String>> {
    let mut line = Vec::new();
    match std::io::Read::take(&mut *reader, most + 1).read_until(b'\n', &mut line) {
        Err(_) | Ok(0) => None,
        Ok(_) if line.len() as u64 > most => Some(Err(format!("a request is at most {} MB", most >> 20))),
        Ok(_) => Some(String::from_utf8(line).map_err(|_| "a request is a line of JSON in UTF-8".to_string())),
    }
}

/// A path from a remote client: in the work folder of the SuperCloud (`managed::confine`).
fn confine(path: &str) -> Result<PathBuf, String> {
    #[cfg(not(target_arch = "wasm32"))]
    return crate::managed::confine(std::path::Path::new(path));
    #[cfg(target_arch = "wasm32")]
    Ok(PathBuf::from(path))
}

/// Holds a command to the work folder where the program is held to it: every file it names, for
/// whatever command, is taken from that folder and lies in it.
pub fn hold_to_work_folder(command: &str, args: &mut Value) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    if crate::managed::confined() {
        return choice::each_file(command, args, &|path, _| confine(path).map(|p| p.to_string_lossy().into_owned()));
    }
    let _ = (command, args);
    Ok(())
}

/// Where a film is written: an .mp4 in the folder this window may write in.
pub fn film_target(path: &str, overwrite: bool) -> Result<PathBuf, String> {
    let path = confine(path)?;
    if !crate::loaders::has_extension(&path, &["mp4"]) {
        return Err(format!("film {}: a film is saved as .mp4", path.display()));
    }
    if path.exists() && !overwrite {
        return Err(format!("{} exists: pass overwrite: true to replace it", path.display()));
    }
    Ok(path)
}

/// Where a screenshot's `save_to` writes: a `.png` in the work folder, and an existing file only
/// with `overwrite`, as `save_file` (so a screenshot never replaces a model).
fn shot_target(path: &Value, a: &Value) -> Result<PathBuf, String> {
    let path = confine(path.as_str().ok_or("save_to must be a path")?)?;
    if !crate::loaders::has_extension(&path, &["png"]) {
        return Err(format!("save_to {}: a screenshot is saved as .png", path.display()));
    }
    if path.symlink_metadata().is_ok() && !flag(a, "overwrite").unwrap_or(false) {
        return Err(format!("{} exists; pass overwrite: true to replace it, or another path", path.display()));
    }
    Ok(path)
}

fn vec3(v: &Value) -> Option<Vec3> {
    match v {
        Value::Array(a) if a.len() == 3 => Some(Vec3::new(a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32)),
        Value::Object(o) => Some(Vec3::new(o.get("x")?.as_f64()? as f32, o.get("y")?.as_f64()? as f32, o.get("z")?.as_f64()? as f32)),
        _ => None,
    }
}

/// [x, y, z] where a null or missing entry keeps `current`.
fn partial_vec3(v: &Value, current: Vec3) -> Option<Vec3> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    let at = |i: usize, c: f32| a[i].as_f64().map_or(c, |x| x as f32);
    Some(Vec3::new(at(0, current.x), at(1, current.y), at(2, current.z)))
}

fn id_of(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn round(v: f32) -> f64 {
    (v as f64 * 1e4).round() / 1e4
}

fn jv(v: Vec3) -> Value {
    json!([round(v.x), round(v.y), round(v.z)])
}

fn jbounds(b: &Bounds) -> Value {
    let (min, max) = (Vec3::from_array(b.min), Vec3::from_array(b.max));
    json!({ "min": jv(min), "max": jv(max), "size": jv(max - min), "center": jv((min + max) * 0.5) })
}

fn mode_name(m: RenderMode) -> &'static str {
    match m {
        RenderMode::Solid => "solid",
        RenderMode::Wireframe => "wireframe",
        RenderMode::SolidEdges => "edges",
        RenderMode::HiddenLine => "hidden",
        RenderMode::Rendered => "rendered",
    }
}

fn kind_name(k: ViewKind) -> &'static str {
    match k {
        ViewKind::ThreeD => "3d",
        ViewKind::Plan => "plan",
        ViewKind::Section => "section",
        ViewKind::Elevation => "elevation",
        ViewKind::Detail => "detail",
    }
}

/// What the IFC file of an element says of it, a group with its rows each.
fn facts_json(facts: Vec<crate::loaders::ifc_facts::Facts>) -> Value {
    facts.into_iter().map(|f| json!({ "of": format!("{:?}", f.facet), "name": f.name, "values": props_json(f.rows) })).collect()
}

fn props_json(props: Vec<(String, String)>) -> Value {
    Value::Object(props.into_iter().map(|(k, v)| (k, Value::String(v))).collect())
}

/// What a ray hit: layer, triangle, element, the point and the face normal (world, towards the
/// viewer).
pub struct Hit {
    layer: usize,
    triangle: usize,
    element: Option<u64>,
    point: Vec3,
    normal: Vec3,
}

// ---- commands ---------------------------------------------------------------------------------

#[easy_ext::ext(RemoteExt)]
pub impl App {
    /// Runs a remote command. Most answer at once; `open_file` answers when the model is in and
    /// `screenshot` when the window is captured.
    fn remote(&mut self, call: RemoteCall) -> Task<Message> {
        if !self.annotates && (matches!(call.cmd.as_str(), "save_file" | "new_project" | "place_service_points" | "place_service_runs" | "pressure_report" | "energy_model" | "model_run" | "place_model_point" | "drag_handle" | "tool_type" | "click_drawing" | "element_drawings" | "modeller_options") || call.cmd.starts_with("collab_")) {
            call.answer(Err("The Viewer is read-only.".into()));
            return Task::none();
        }
        match call.cmd.as_str() {
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            "validate_ifc" | "optimize_ifc" => {
                std::thread::spawn(move || {
                    let result = crate::desktop::headless::execute(&call.cmd, call.args.clone());
                    call.answer(result);
                });
                return Task::none();
            }
            #[cfg(not(target_arch = "wasm32"))]
            "folders" => {
                let chosen = choice::now();
                let folders = choice::folders_now(&chosen);
                call.answer(Ok(json!({ "read": folders.read, "write": folders.write, "work_folder": crate::managed::work_folder(), "chosen_by_launcher": chosen.launcher })));
                return Task::none();
            }
            "load_map" | "load_surroundings" => {
                let map = call.cmd == "load_map";
                if self.gis_center().is_none() {
                    call.answer(Err("Choose a GIS location or open a georeferenced model first".into()));
                    return Task::none();
                }
                if (map && self.gis.map.working) || (!map && self.gis.fetching) {
                    call.answer(Err("This GIS request is already running".into()));
                    return Task::none();
                }
                let l = crate::app::generated_language();
                let msg = if map {
                    crate::app::GisMessage::Map(crate::app::MapMessage::Fetch(l))
                } else {
                    crate::app::GisMessage::Fetch(l)
                };
                let task = self.update(Message::Gis(msg));
                if map && !self.gis.map.working {
                    call.answer(Err("Check the map service and layer settings".into()));
                } else if !map && !self.gis.fetching {
                    call.answer(Err("Select at least one surroundings layer".into()));
                } else {
                    call.answer(Ok(json!({ "asked": if map { "map" } else { "surroundings" } })));
                }
                return task;
            }
            "open_file" => return self.remote_open(call),
            "save_file" => return self.remote_save(call),
            "get_schedule" => {
                let (answer, task) = self.remote_schedule(&call.args);
                call.answer(answer);
                return task;
            }
            "get_sheet" => {
                let (answer, task) = self.remote_sheet(&call.args);
                call.answer(answer);
                return task;
            }
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            "collab_export" if matches!(call.args.get("kind").and_then(|v| v.as_str()), Some("pdf" | "issues_pdf")) => {
                let (answer, task) = self.collab_pdf_remote(&call.args);
                call.answer(answer);
                return task;
            }
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            "collab_clashes" if matches!(call.args.get("action").and_then(|v| v.as_str()), None | Some("run" | "")) && flag(&call.args, "selection") == Some(true) => {
                let (answer, task) = self.collab_selection_run();
                call.answer(answer);
                return task;
            }
            // an issue made of clashes takes its picture after the answer
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            "collab_clashes" if matches!(call.args.get("action").and_then(|v| v.as_str()), Some("issue" | "issues")) => {
                let (answer, task) = self.collab_clash_issue_remote(&call.args);
                call.answer(answer);
                return task;
            }
            "screenshot" => {
                // a wrong save_to is refused before the capture
                if let Some(Err(e)) = call.args.get("save_to").map(|p| shot_target(p, &call.args)) {
                    call.answer(Err(e));
                    return Task::none();
                }
                self.finish_animation();
                self.remote.pending_shots.push(call);
                if self.remote.pending_shots.len() > 1 {
                    return Task::none(); // one capture answers all
                }
                // give the window a few frames to show the last changes, then capture it
                return Task::perform(async { std::thread::sleep(std::time::Duration::from_millis(200)) }, |_| ())
                    .then(|_| crate::app::window_picture())
                    .map(Message::RemoteShot);
            }
            _ => {}
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(why) = mcp::mistyped(&call.cmd, &call.args) {
            call.answer(Err(format!("{}: {why}", commands::said(&call.cmd))));
            return Task::none();
        }
        // (what was changed before it is no part of its step)
        self.keep_model_history();
        let mark = self.step_mark();
        // (a browser has no clock to show it by: there each is shown at once)
        self.remote.shows_later = !cfg!(target_arch = "wasm32") && call.cmd == "model_run" && call.args[LATER] == true;
        let answer = self.command(&call.cmd, &call.args);
        self.remote.shows_later = false;
        // one command is one step to take back, also when it did its work in several, and one
        // that is refused halfway leaves nothing of what it had done
        match &answer {
            Err(_) => self.back_to(mark),
            // (a redo puts back a step there was, and makes none)
            Ok(_) if self.step_mark().0 > mark.0 && !matches!(call.cmd.as_str(), "undo" | "redo") => {
                if self.modeller.touched && !self.moving() {
                    self.keep_ties();
                    self.keep_dimensions();
                }
                self.keep_model_history();
                self.one_step_since(mark);
            }
            Ok(_) => {}
        }
        // a remote command shows its end state at once: no camera transition
        self.finish_animation();
        call.answer(answer);
        Task::none()
    }

    fn command(&mut self, cmd: &str, a: &Value) -> Answer {
        match cmd {
            // the lamp changed: nobody waits for the answer, the window just redraws
            LINK_CHANGED => Ok(Value::Null),
            // (asked every other second by the link for assistants, which says it to them)
            FRONT => Ok(json!({ "path": self.save_target.as_ref().map(|target| match target { crate::app::SaveTarget::Model(path, _) | crate::app::SaveTarget::Project(path) => path.display().to_string() }), "unsaved": self.unsaved() })),
            "get_state" => Ok(self.state_json()),
            // what is selected alone: what a page around the view asks often
            "get_selection" => Ok(json!({ "selection": self.selection_json() })),
            // the last click in the view: its number (one more with every click), the ray under it
            // and where that ray meets the level `z` (0 without): for whoever asked to put
            // something down where the user points
            "clicked" => Ok(match self.clicked {
                Some((n, origin, dir)) => {
                    let z = a.get("z").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    let t = (z - origin.z) / dir.z;
                    let on_level = (dir.z.abs() > 1e-6 && t > 0.0).then(|| (origin + dir * t).to_array());
                    json!({ "n": n, "origin": origin.to_array(), "direction": dir.to_array(), "on_level": on_level })
                }
                None => json!({ "n": 0 }),
            }),
            "list_layers" => self.list_layers(a),
            "set_layer_visibility" => self.set_layer_visibility(a),
            "list_views" => self.list_views(a),
            // the models open together: which there are, and each shown or not
            "list_models" => Ok(self.models_json()),
            "set_model_visibility" => {
                let i = a.get("model").and_then(Value::as_u64).ok_or("model (its index) is required")? as usize;
                let visible = flag(a, "visible").ok_or("visible (true or false) is required")?;
                if i >= self.models.len().max(1) {
                    return Err(format!("no model {i}"));
                }
                let _ = self.update(Message::ModelVisible(i, visible));
                Ok(self.models_json())
            }
            "set_gis_location" => {
                let query = a["coordinates"].as_str().ok_or("coordinates are required")?;
                let rd = bim_gis::rd::typed(query).ok_or("Expected RD x y or latitude, longitude inside the grid")?;
                if self.gis.searching { return Err("A location search is already running".into()); }
                let _ = self.update(Message::Gis(crate::app::GisMessage::Query(query.into())));
                let _ = self.update(Message::Gis(crate::app::GisMessage::Search));
                Ok(json!({ "rd": [rd.x, rd.y], "distance_from_origin_m": self.gis_frame(rd).0.origin.distance(rd) }))
            }
            "apply_view" => self.remote_apply_view(a),
            "get_project_info" => self.project_info(a),
            "list_schedules" => Ok(paged_in(self.schedules_json()?, "schedules", a)),
            "list_sheets" => Ok(paged_in(self.sheets_json()?, "sheets", a)),
            "find_elements" => self.find_elements(a),
            "clash_pairs" => self.clash_pairs(a),
            "list_structural" => crate::remote::structural::list(&*self.require_model()?),
            "get_structural_issues" => crate::remote::structural::issues(&*self.require_model()?, a),
            "get_structural_element" => crate::remote::structural::element(&*self.require_model()?, a, &self.model_matrix()),
            "find_structural" => crate::remote::structural::find(&*self.require_model()?, a, &self.model_matrix()),
            "get_element" => {
                let id = a.get("id").and_then(id_of).ok_or("id is required")?;
                self.element_json(id)
            }
            "element_mesh" => self.element_mesh(a),
            "select" => self.remote_select(a),
            "hide_elements" => self.remote_hide(a, Message::HideSelection),
            "isolate_elements" => self.remote_hide(a, Message::IsolateSelection),
            "show_all_elements" => {
                let _ = self.update(Message::ShowAllElements);
                Ok(self.visibility_json())
            }
            "undo" | "redo" => {
                let undo = cmd == "undo";
                let done = if undo { self.can_undo() } else { self.can_redo() };
                let _ = self.update(if undo { Message::Undo } else { Message::Redo });
                let mut out = self.visibility_json();
                out[if undo { "undone" } else { "redone" }] = json!(done);
                Ok(out)
            }
            "modeller_options" => self.options_command(a),
            "place_service_points" => self.place_service_points(a),
            "place_service_runs" => self.place_service_runs(a),
            "pressure_report" => self.pressure_command(a),
            "energy_model" => self.energy_command(a),
            "new_project" => {
                if self.unsaved() && !flag(a, "discard").unwrap_or(false) {
                    return Err("The open project has changes that are not saved: save it (file.save), or pass discard: true if the user says they may go".into());
                }
                let level = a.get("level").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or(crate::app::generated_language().text("Niveau 0", "Level 0")).to_string();
                self.new_model(&level);
                Ok(json!({ "levels": self.document.levels().iter().map(|l| json!([l.name, l.elevation])).collect::<Vec<_>>() }))
            }
            "model_run" => self.run_model_commands(&a["commands"], flag(a, "dry").unwrap_or(false)),
            "place_model_point" => self.place_model_point(a.get("x").and_then(Value::as_f64).ok_or("x in metres required")?, a.get("y").and_then(Value::as_f64).ok_or("y in metres required")?, a.get("rotation").and_then(Value::as_f64), flag(a, "mirrored")),
            "sketch_line" => {
                let index = a.get("index").and_then(Value::as_u64).ok_or("index: the line's place in the sketch, from 0")? as usize;
                let lines = self.sketch_pick_line(index, a.get("slope").and_then(Value::as_f64))?;
                Ok(json!({ "picked": index, "lines": lines }))
            }
            "pick" => self.remote_pick(a),
            "place_cursor" => {
                let (x, y) = (num(a, "x").ok_or("x is required")?, num(a, "y").ok_or("y is required")?);
                if !self.has_cursor3d() {
                    return Err("the 3D cursor is the Modeller's, on a modelled project".into());
                }
                let (vx, vy) = self.to_viewport(x, y);
                let (w, h) = self.viewport_size;
                let _ = self.update(Message::Navigate(crate::viewport::Navigate::Cursor3d { x: vx, y: vy, width: w, height: h }));
                Ok(json!({ "cursor": self.modeller.cursor3d.at.to_array() }))
            }
            "click_drawing" => {
                let given = a.get("points").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or("points: [[x, y], ...] is required")?;
                let points: Vec<(f32, f32)> = given.iter().map(|p| Self::screen_xy(p).map(|(x, y)| self.to_viewport(x, y))).collect::<Option<_>>().ok_or("points: [[x, y], ...], each two numbers; nothing was clicked")?;
                let sent = self.click_marks(&points).ok_or("no drawing is shown: open a floor plan, a section or an elevation first (open_drawing)")?;
                Ok(json!({ "clicks": points.len(), "messages": sent }))
            }
            "drag_handle" => self.remote_drag_handle(a),
            "edit_points" => self.edit_points_command(a),
            "drag" => {
                let ((x0, y0), (x1, y1)) = self.drag_ends(a)?;
                if self.cloud_picking() {
                    return self.edit_points_command(&json!({ "action": "pick_box", "from": a["from"], "to": a["to"], "add": a["add"] }));
                }
                if !self.drag_selects() && (!self.editing_mesh() || self.edit_follows_cursor()) {
                    return Err("a drag selects only in the Modeller with the Select tool on, or over a point cloud with Drag a box on: switch the tool that is on off first".into());
                }
                let add = flag(a, "add").unwrap_or(false);
                let (width, height) = self.viewport_size;
                let grids_before = self.modeller.model.grids().to_vec();
                for done in [false, true] {
                    let _ = self.update(Message::Navigate(crate::viewport::Navigate::Box { x0, y0, x1, y1, width, height, done, add }));
                }
                let moved = self.modeller.model.grids() != grids_before.as_slice();
                Ok(json!({ "mesh_vertices": self.mesh_selection_count(), "moved_grid_lines": moved, "selected_elements": self.sel.items().len(), "picked_grid_lines": self.grids_picked() }))
            }
            "open_drawing" => {
                // the project's own drawings: its floor plans, sections and elevations, and sheets
                let plans = self.document.plans().iter().map(|p| ("plan", p.name.clone(), p.path.clone()));
                let sections = self.document.sections().iter().map(|s| ("section", s.name.clone(), s.path.clone()));
                let sheets = self.document.sheets().iter().map(|s| ("sheet", s.title.clone(), s.path.clone()));
                let all: Vec<(&str, String, String)> = plans.chain(sections).chain(sheets).collect();
                let Some(name) = a.get("name").and_then(|v| v.as_str()) else {
                    let drafts = self.model.as_ref().map(|m| m.project.drafts.iter().map(|d| json!({ "kind": "2d drawing", "name": d.name })).collect::<Vec<_>>()).unwrap_or_default();
                    return Ok(json!({ "drawings": all.iter().map(|(kind, name, _)| json!({ "kind": kind, "name": name })).chain(drafts).collect::<Vec<_>>() }));
                };
                let wanted = name.to_lowercase();
                let found = all.iter().find(|d| d.1.to_lowercase() == wanted).or_else(|| all.iter().find(|d| d.1.to_lowercase().contains(&wanted)));
                // else a drawing the model's file holds without a model: a legend, a drafting
                // view, a 2D drawing
                if found.is_none() {
                    let drafts = self.model.as_ref().map(|m| m.project.drafts.iter().map(|d| d.name.to_lowercase()).collect::<Vec<_>>()).unwrap_or_default();
                    if let Some(i) = drafts.iter().position(|d| *d == wanted).or_else(|| drafts.iter().position(|d| d.contains(&wanted))) {
                        let _ = self.update(Message::OpenDraft(i));
                        return Ok(json!({ "opened": drafts[i], "kind": "2d drawing" }));
                    }
                }
                let (kind, name, path) = found.ok_or_else(|| format!("no drawing named '{name}'; call open_drawing without a name to list them"))?.clone();
                let message = if kind == "sheet" { Message::OpenDocSheet(path.as_str().into()) } else { Message::OpenPlan(path.as_str().into()) };
                let _ = self.update(message);
                Ok(json!({ "opened": name, "kind": kind }))
            }
            "place_view" => {
                let named = |all: Vec<(String, String)>, key: &str, what: &str| -> Result<(String, String), String> {
                    let wanted = a.get(key).and_then(|v| v.as_str()).ok_or_else(|| format!("{key} is required"))?.to_lowercase();
                    all.iter().find(|d| d.0.to_lowercase() == wanted).or_else(|| all.iter().find(|d| d.0.to_lowercase().contains(&wanted))).cloned().ok_or_else(|| format!("no {what} named '{wanted}'; call open_drawing without a name to list them"))
                };
                let (sheet, sheet_path) = named(self.document.sheets().iter().map(|s| (s.title.clone(), s.path.clone())).collect(), "sheet", "sheet")?;
                let views = self.document.plans().iter().map(|p| (p.name.clone(), p.path.clone())).chain(self.document.sections().iter().map(|s| (s.name.clone(), s.path.clone()))).collect();
                let (view, view_path) = named(views, "view", "view")?;
                let at = match a.get("at") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(at) => Some([0, 1].map(|i| at[i].as_f64().filter(|v| v.is_finite()).map(|v| v / 1000.0))).and_then(|[x, y]| Some([x?, y?])).ok_or("at is [x, y] in millimetres from the lower left corner of the paper").map(Some)?,
                };
                let scale = a.get("scale").and_then(|v| v.as_f64());
                if scale.is_some_and(|s| !s.is_finite() || s <= 0.0) {
                    return Err("scale is the 100 of 1 : 100".into());
                }
                // one that is there already is moved, when it says where or how large
                let placed = |app: &Self| app.document.sheet(&sheet_path).and_then(|s| s.views.iter().rposition(|v| v.plan == view_path));
                if placed(self).is_none() || (at.is_none() && scale.is_none()) {
                    let before = self.document.sheet(&sheet_path).map_or(0, |s| s.views.len());
                    let _ = self.update(Message::PlaceOnSheet(sheet_path.as_str().into(), view_path.as_str().into()));
                    if self.document.sheet(&sheet_path).map_or(0, |s| s.views.len()) <= before {
                        return Err(format!("'{view}' was not placed on '{sheet}'"));
                    }
                }
                if let Some(k) = placed(self) {
                    if let Some(scale) = scale {
                        let _ = self.update(Message::SetScale(sheet_path.as_str().into(), k, scale));
                    }
                    if let Some(at) = at {
                        // the place of a view is that of its middle before it was cropped
                        let scale = self.document.sheet(&sheet_path).map_or(1.0, |s| s.views[k].scale);
                        let delta = self.crop_offset(&view_path);
                        let at = [at[0] - delta[0] / scale, at[1] - delta[1] / scale];
                        let _ = self.update(Message::MoveOnSheet(sheet_path.as_str().into(), k, at));
                    }
                }
                let now = self.document.sheet(&sheet_path);
                let delta = self.crop_offset(&view_path);
                let own = now.and_then(|s| s.views.iter().rfind(|v| v.plan == view_path)).map(|v| {
                    let at = [0, 1].map(|i| ((v.at[i] + delta[i] / v.scale) * 1000.0).round());
                    json!({ "at": at, "scale": v.scale })
                });
                Ok(json!({ "sheet": sheet, "placed": view, "views_on_sheet": now.map_or(0, |s| s.views.len()), "view": own }))
            }
            #[cfg(not(target_arch = "wasm32"))]
            "export_drawing" => {
                let path = a.get("path").and_then(|v| v.as_str()).ok_or("path is required")?;
                let bytes = self.export_shown_to(std::path::Path::new(path))?;
                Ok(json!({ "saved": path, "bytes": bytes }))
            }
            "tool_type" => {
                let language = a.get("language").and_then(|v| v.as_str()).and_then(openaec_ui::Language::from_code).unwrap_or(openaec_ui::Language::English);
                let (types, picked) = self.tool_types(language).ok_or("no tool with types is on: press a tool of the Modeller first (Wall, Slab, Column, Beam, Curtain wall)")?;
                let listed = |picked: &Option<String>| json!({ "picked": picked, "types": types.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>() });
                let Some(wanted) = a.get("type").and_then(|v| v.as_str()).map(str::to_lowercase) else { return Ok(listed(&picked)) };
                let is = |t: &&(Option<String>, String)| t.0.as_deref().is_some_and(|id| id.to_lowercase() == wanted) || t.1.to_lowercase() == wanted;
                let holds = |t: &&(Option<String>, String)| t.0.as_deref().is_some_and(|id| id.to_lowercase().contains(&wanted)) || t.1.to_lowercase().contains(&wanted);
                let found = types.iter().find(is).or_else(|| types.iter().find(holds)).ok_or_else(|| format!("no type '{wanted}'; call tool_type without a type to list them"))?.clone();
                self.pick_tool_type(found.0.clone());
                Ok(json!({ "picked": found.0, "name": found.1 }))
            }
            "hatch_standard" => {
                // the hatch standard the project's drawings hatch by: listed, or chosen as the
                // house style's list does
                if let Some(wanted) = a.get("standard").and_then(|v| v.as_str()) {
                    let key = self.library.hatch_choices().iter().find(|s| s.key.eq_ignore_ascii_case(wanted) || s.name(bim_library::Lang::En).eq_ignore_ascii_case(wanted)).map(|s| s.key.clone())
                        .ok_or_else(|| format!("no hatch standard '{wanted}'; call hatch_standard without one to list them"))?;
                    let _ = self.update(Message::House(crate::app::house::HouseMessage::HatchStandard(Some(key))));
                }
                let chosen = self.library.hatch_standard().map(|s| s.key.clone());
                let standards: Vec<_> = self.library.hatch_choices().iter().map(|s| json!({ "key": s.key, "name": s.name(bim_library::Lang::En) })).collect();
                Ok(json!({ "chosen": chosen, "standards": standards }))
            }
            "tool_option" => {
                let language = a.get("language").and_then(|v| v.as_str()).and_then(openaec_ui::Language::from_code).unwrap_or(openaec_ui::Language::English);
                let lists = self.tool_options(language);
                if lists.is_empty() {
                    return Err("the tool that is on has no such list: press Wall or Slab (material), or a tool of the MEP tab (Duct, Pipe, Cable tray, Appliance) or the Cast-in tool first".into());
                }
                if let (Some(list), Some(value)) = (a.get("list").and_then(|v| v.as_str()), a.get("value").and_then(|v| v.as_str())) {
                    if !self.pick_tool_option(list, value, language) {
                        return Err(format!("no '{value}' in list '{list}'; call tool_option without a value to see the lists"));
                    }
                }
                let lists: Vec<_> = self.tool_options(language).into_iter().map(|(name, options, picked)| json!({ "list": name, "picked": picked, "options": options.iter().map(|(en, own)| json!({ "name": en, "shown": own })).collect::<Vec<_>>() })).collect();
                Ok(json!({ "lists": lists }))
            }
            #[cfg(not(target_arch = "wasm32"))]
            "element_drawings" if flag(a, "sheets").unwrap_or(false) => {
                let language = a.get("language").and_then(|v| v.as_str()).and_then(openaec_ui::Language::from_code).unwrap_or(openaec_ui::Language::English);
                let selection = flag(a, "selection").unwrap_or(false);
                let only = if selection { self.selected_modelled() } else { Vec::new() };
                if selection && only.is_empty() {
                    return Err("nothing modelled is selected".into());
                }
                let whole = flag(a, "set").unwrap_or(false);
                let sheets = if whole { self.framed_set(language) } else { self.element_sheets(&only, language) };
                if sheets.is_empty() {
                    return Err("nothing to draw: element drawings are of framed systems, systems on a grid, floors, ceilings and roofs".into());
                }
                Ok(json!({ "sheets": sheets.iter().filter_map(|s| self.document.sheet(s)).map(|s| format!("{} {}", s.number, s.name)).collect::<Vec<_>>() }))
            }
            "element_drawings" => {
                let folder = a.get("folder").and_then(|v| v.as_str()).ok_or("folder is required")?;
                let wanted = a.get("format").and_then(|v| v.as_str()).unwrap_or("pdf").to_ascii_lowercase();
                let format = crate::export::drawing::DrawingFormat::ALL.into_iter().find(|f| f.extension() == wanted).ok_or_else(|| format!("format is pdf, svg, dxf, dwg, png or ifccad, not '{wanted}'"))?;
                let language = a.get("language").and_then(|v| v.as_str()).and_then(openaec_ui::Language::from_code).unwrap_or(openaec_ui::Language::English);
                let only = if flag(a, "selection").unwrap_or(false) { self.selected_modelled() } else { Vec::new() };
                if flag(a, "selection").unwrap_or(false) && only.is_empty() {
                    return Err("nothing modelled is selected".into());
                }
                let w = self.write_element_drawings(std::path::Path::new(folder), format, &only, language)?;
                Ok(json!({ "folder": folder, "systems": w.systems, "drawings": w.drawings, "files": w.files.iter().map(|f| f.file_name().map(|n| n.to_string_lossy().to_string())).collect::<Vec<_>>() }))
            }
            "hover" => {
                let (x, y) = (num(a, "x").ok_or("x is required")?, num(a, "y").ok_or("y is required")?);
                let (vx, vy) = self.to_viewport(x, y);
                let (w, h) = self.viewport_size;
                let _ = self.update(Message::Navigate(crate::viewport::Navigate::Hover { x: vx, y: vy, width: w, height: h }));
                Ok(json!({ "hovering": [x, y] }))
            }
            "right_click" => {
                let (x, y) = (num(a, "x").ok_or("x is required")?, num(a, "y").ok_or("y is required")?);
                let (vx, vy) = self.to_viewport(x, y);
                let (w, h) = self.viewport_size;
                let _ = self.update(Message::Navigate(crate::viewport::Navigate::Context { x: vx, y: vy, width: w, height: h }));
                Ok(json!({ "clicked": [x, y], "menu_open": self.context_menu.is_some() }))
            }
            "set_view" => self.remote_set_view(a),
            "set_camera" => self.set_camera(a),
            "navigate" => self.navigate(a),
            "zoom_to" => {
                if a["target"] == "visible" {
                    self.require_model()?;
                    self.fit();
                } else {
                    let b = self.target_bounds(a.get("target").unwrap_or(&Value::Null))?;
                    self.frame(&b);
                }
                Ok(self.camera_json())
            }
            "set_display" => self.set_display(a),
            "explode" => self.remote_explode(a),
            "section_box" => self.remote_section_box(a),
            "section_plane" => self.remote_section_plane(a),
            "measure_distance" => self.measure_distance(a),
            "place_model" => self.place_model_command(a),
            "model_opacity" => self.model_opacity_command(a),
            "color_elements" => {
                // a ghost without elements named keeps the selection
                let mut a = a.clone();
                if let Some(ghost) = a.get_mut("ghost").filter(|g| g.is_object() && g.get("keep").is_none()) {
                    ghost["keep"] = json!(self.sel.items().iter().filter_map(|p| match p { Pickable::Element(id) => Some(*id), _ => None }).collect::<Vec<u64>>());
                }
                self.color_elements_command(&a)
            }
            "underlays" => self.underlays_command(a),
            "remarks" => self.remarks_command(a),
            "drawings" => crate::remote::drawings::command(self, a),
            "surface_patterns" => crate::remote::patterns::command(self, a),
            "construction_aids" => crate::remote::aids::command(self, a),
            "groups" => crate::remote::groups::groups(self, a),
            "openings" => crate::remote::openings::openings(self, a),
            "reinforce" => crate::remote::groups::reinforce(self, a),
            "numbering" => crate::remote::numbering::numbering(self, a),
            "analysis" => crate::remote::structural::analysis(self, a),
            #[cfg(not(target_arch = "wasm32"))]
            "export_sheets" => self.export_sheets_command(a),
            "measure_angle" => self.measure_angle(a),
            "measure_between_elements" => self.measure_between_elements(a),
            "clear_measurements" => {
                // the saved ones and those drawn (also an issue's dimensions), as "Clear all" does
                let n = self.measurements.len() + self.measure.results.len();
                let _ = self.update(Message::MeasureClear);
                Ok(json!({ "cleared": n }))
            }
            // the house style of an office from outside, for the project and what is made of it
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            "collab_house" if a.get("brand").is_some_and(|b| !b.is_null()) => {
                let taken = self.take_brand_file(a["brand"].as_str().unwrap_or_default())?;
                let mut out = self.collab_command(cmd, a)?;
                out["taken"] = json!(taken);
                out["project_style"] = json!({ "company": self.house.company.name, "colours": self.house.colours.len(), "logo": self.house.logo.is_some(), "letterhead": self.house.letterhead.is_some(), "fonts": [self.house.fonts.heading, self.house.fonts.text] });
                Ok(out)
            }
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            "collab_issue" if a.get("action").is_none_or(|action| action == "list") => Ok(paged_in(self.collab_command(cmd, a)?, "issues", a)),
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            cmd if cmd.starts_with("collab_") => self.collab_command(cmd, a),
            "cancel" => {
                let _ = self.update(Message::Escape);
                Ok(json!({ "placing_section_plane": self.plane_picking, "selection": self.selection_json() }))
            }
            _ => Err(format!("unknown command '{cmd}'")),
        }
    }

}


/// Whether every one of `ids` can be hidden: an element with triangles, or a structural node,
/// member or surface (a unit of its own in `index`, which Hide and Isolate reach through the
/// units texture). Else why not.
fn hideable(model: &Model, index: Option<&crate::explode::ExplodeIndex>, ids: &[u64]) -> Result<(), String> {
    let drawn: std::collections::HashSet<u64> = model.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
    for &id in ids.iter().filter(|id| !drawn.contains(id)) {
        if index.is_some_and(|index| index.structural_unit(id).is_some()) {
            continue;
        }
        return Err(match model.structural_item(id) {
            Some(item) => format!(
                "{id} is a structural {}: only nodes, members and surfaces can be hidden; get_element and get_structural_element take its id",
                crate::structural::kind_name(item.kind())
            ),
            None => format!("no element {id}"),
        });
    }
    Ok(())
}

/// Why an element without triangles cannot be measured: a structural object is drawn from its
/// document (measuring between those is not supported yet), anything else does not exist.
fn not_drawn(model: &Model, id: u64, what: &str) -> String {
    match model.structural_item(id) {
        Some(item) => format!(
            "{id} is a structural object ({}): {what} structural objects is not supported yet; get_element and get_structural_element take its id",
            crate::structural::kind_name(item.kind())
        ),
        None => format!("no element {id}"),
    }
}

/// Element id → the layers that draw it, for every element in the model.
fn element_layers(model: &Model) -> BTreeMap<u64, Vec<usize>> {
    let mut out: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (l, layer) in model.layers.iter().enumerate() {
        for &(id, ..) in &layer.elements {
            let v = out.entry(id).or_default();
            if v.last() != Some(&l) {
                v.push(l);
            }
        }
    }
    out
}

/// The closest point to `p` on triangle abc (Ericson, Real-Time Collision Detection 5.1.5).
pub fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// Shortest distance between two triangle sets, corners of each against the faces of the other:
/// (distance, point on the first, point on the second). Big pairs take every n-th corner.
pub fn closest_between(ta: &[[Vec3; 3]], tb: &[[Vec3; 3]]) -> (f32, Vec3, Vec3) {
    const BUDGET: usize = 40_000_000;
    let mut best = (f32::MAX, Vec3::ZERO, Vec3::ZERO);
    for (from, to, swap) in [(ta, tb, false), (tb, ta, true)] {
        let mut corners: Vec<Vec3> = from.iter().flatten().copied().collect();
        corners.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).unwrap_or(std::cmp::Ordering::Equal));
        corners.dedup();
        let step = (corners.len() * to.len() / BUDGET).max(1);
        for &p in corners.iter().step_by(step) {
            for t in to {
                let q = closest_on_triangle(p, t[0], t[1], t[2]);
                let d = p.distance(q);
                if d < best.0 {
                    best = if swap { (d, q, p) } else { (d, p, q) };
                }
            }
        }
    }
    best
}

// ---- images -----------------------------------------------------------------------------------

fn crop(rgba: &[u8], width: u32, x: u32, y: u32, w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * width + x) * 4) as usize;
        out.extend_from_slice(&rgba[start..start + (w * 4) as usize]);
    }
    out
}

/// Box-filter downscale of RGBA8.
fn downscale(rgba: &[u8], w: u32, h: u32, nw: u32, nh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for oy in 0..nh {
        let (y0, y1) = (oy * h / nh, ((oy + 1) * h / nh).max(oy * h / nh + 1).min(h));
        for ox in 0..nw {
            let (x0, x1) = (ox * w / nw, ((ox + 1) * w / nw).max(ox * w / nw + 1).min(w));
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += rgba[i + c] as u32;
                    }
                }
            }
            let n = (y1 - y0) * (x1 - x0);
            let o = ((oy * nw + ox) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (sum[c] / n) as u8;
            }
        }
    }
    out
}

/// A grid line: its name and the ends of its line (world, metres).
fn grid_json(grid: &crate::model::GridLine) -> Value {
    let mut out = json!({ "grid": grid.name, "start": jv(Vec3::from_array(grid.a)), "end": jv(Vec3::from_array(grid.b)) });
    if let Some((centre, radius)) = grid.course().circle() {
        out["centre"] = json!([centre.x, centre.y]);
        out["radius"] = radius.into();
    }
    out
}

#[cfg(test)]
mod tests;
