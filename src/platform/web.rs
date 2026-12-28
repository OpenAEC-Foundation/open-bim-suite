//! The web app: the same viewer in the browser (wasm32, WebGPU), built with `trunk build`.
//!
//! What differs from the desktop: files come from the browser's file picker, from drag and drop
//! onto the page or from a `?file=URL` link, as bytes; "Save as" becomes a download; the
//! preferences are not kept; there is no remote control. In an OpenAEC SuperCloud environment the
//! file comes from Docs and "Save as" stores it there, and the preferences are kept where it keeps
//! settings ([`crate::host`]).

use crate::app::{App, Message};
use crate::loaders::Source;
use crate::shell;
use crate::ui::host_contract::may_steer;
use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream};
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// Starts the app in the page.
pub fn main() {
    main_as(crate::product::Edition::Studio)
}

/// Starts `edition` in the page: the Studio or one product alone.
pub fn main_as(edition: crate::product::Edition) {
    crate::app::wiring::install();
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async move {
        // the overlay is smoothed with WebGPU only: on WebGL2 (most phones) iced's multisampled
        // overlay pass keeps stale pixels, so a view cube stays behind after the layout moves
        let antialiasing = webgpu().await.unwrap_or(false);
        let mut studio = shell::Studio::new(App::default()).with_edition(edition);
        // `?product=modeller` starts in that product
        if let Some(product) = named_product() {
            studio.set_product(product);
        }
        // `?embed=1`: the view alone, for a page that brings its own interface (see [`listen_for_page`])
        if embedded() {
            studio.embedded = true;
            // the models of the page are each their own: none layers over the one before
            studio.app.models_apart = true;
            studio.app.independent_links = studio.product() == crate::product::Product::Platform;
        }
        // the language and the look of the environment the page runs in
        let (language, theme) = crate::host::preferences(None);
        studio.set_look(theme, language);
        if let Err(e) = shell::run(studio, None, antialiasing) {
            web_sys::console::error_1(&format!("Open 3D Viewer: {e}").into());
        }
    });
}

/// The product the page address names (`?product=modeller`).
pub fn named_product() -> Option<crate::product::Product> {
    url_param("product").and_then(|p| crate::product::Product::parse(&p))
}

/// Whether the browser offers a WebGPU adapter, which wgpu then draws with; without one it falls
/// back to WebGL2.
async fn webgpu() -> Option<bool> {
    let navigator = js_sys::Reflect::get(&js_sys::global(), &"navigator".into()).ok()?;
    let gpu = js_sys::Reflect::get(&navigator, &"gpu".into()).ok().filter(|gpu| gpu.is_object())?;
    let request: js_sys::Function = js_sys::Reflect::get(&gpu, &"requestAdapter".into()).ok()?.dyn_into().ok()?;
    let adapter = request.call0(&gpu).ok()?.dyn_into::<js_sys::Promise>().ok()?;
    Some(JsFuture::from(adapter).await.ok()?.is_object())
}

/// The origin of this page: "null" in a frame that is given none, as that of the workplace (its
/// address still names the site).
fn own_origin() -> String {
    js_sys::Reflect::get(&js_sys::global(), &"origin".into()).ok().and_then(|o| o.as_string()).unwrap_or_default()
}

/// Opens `url` in a new browser tab (in the installed Android app: in Chrome).
pub fn open_url(url: &str) -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    // a page that may open no other (the frame of the workplace) says the address instead
    let refused = || Err(format!("This page cannot open another one: {url}"));
    if own_origin() == "null" || crate::host::host().is_some() {
        return refused();
    }
    match window.open_with_url_and_target(url, "_blank") {
        Ok(Some(_)) => Ok(()),
        Ok(None) => refused(),
        Err(e) => Err(format!("Open {url}: {e:?}")),
    }
}

/// Files that arrive from the page: the one in `?file=URL` at start, then every file dropped
/// onto the page.
pub fn files() -> impl Stream<Item = Message> {
    let (tx, rx) = mpsc::unbounded::<Message>();
    if let Some(url) = start_url() {
        let mut tx = tx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let message = match fetch(&url).await {
                Ok(source) => Message::Picked(Some(source)),
                Err(e) => Message::Loaded(Err(e)),
            };
            let _ = tx.send(message).await;
        });
    }
    // in an environment: the file from Docs the page was opened for, and those it opens later
    crate::host::listen(tx.clone());
    if embedded() {
        listen_for_page(tx.clone());
    }
    listen_for_drops(tx);
    rx
}

/// The `file` parameter of the page address, e.g. `?file=samples/house.skp`.
fn start_url() -> Option<String> {
    url_param("file")
}

/// A parameter of the page address, when it is there and not empty.
fn url_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    params.get(name).filter(|f| !f.is_empty())
}

/// Downloads a model file, or asks the page for it when the page serves the files.
async fn fetch(url: &str) -> Result<Source, String> {
    let buffer = if page_serves_files() {
        ask_page_for_file(url).await.map_err(|e| format!("Cannot open {url}: {e}"))?.into()
    } else {
        let fail = |e: JsValue| format!("Cannot open {url}: {}", e.as_string().unwrap_or_else(|| format!("{e:?}")));
        let window = web_sys::window().ok_or("no window")?;
        let response: web_sys::Response = JsFuture::from(window.fetch_with_str(url)).await.map_err(fail)?.unchecked_into();
        if !response.ok() {
            return Err(format!("Cannot open {url}: HTTP {}", response.status()));
        }
        JsFuture::from(response.array_buffer().map_err(fail)?).await.map_err(fail)?
    };
    // the name as it is written, not as an address spells it (%20 for a space)
    let name = url.rsplit('/').next().unwrap_or(url).split(['?', '#']).next().unwrap_or_default();
    let name = js_sys::decode_uri_component(name).ok().and_then(|n| n.as_string()).unwrap_or_else(|| name.to_string());
    Ok(Source::Bytes { name, data: Arc::new(js_sys::Uint8Array::new(&buffer).to_vec()) })
}

/// Opens files dropped onto the page (the browser gives the window no file drop events).
fn listen_for_drops(tx: mpsc::UnboundedSender<Message>) {
    let Some(window) = web_sys::window() else { return };
    // without this the browser opens the file itself
    let over = Closure::<dyn FnMut(web_sys::DragEvent)>::new(|e: web_sys::DragEvent| e.prevent_default());
    let drop = Closure::<dyn FnMut(web_sys::DragEvent)>::new(move |e: web_sys::DragEvent| {
        e.prevent_default();
        let Some(file) = e.data_transfer().and_then(|d| d.files()).and_then(|f| f.get(0)) else { return };
        let mut tx = tx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let name = file.name();
            let message = match JsFuture::from(file.array_buffer()).await {
                Ok(buffer) => Message::Picked(Some(Source::Bytes { name, data: Arc::new(js_sys::Uint8Array::new(&buffer).to_vec()) })),
                Err(e) => Message::Loaded(Err(format!("Cannot read {name}: {e:?}"))),
            };
            let _ = tx.send(message).await;
        });
    });
    let _ = window.add_event_listener_with_callback("dragover", over.as_ref().unchecked_ref());
    let _ = window.add_event_listener_with_callback("drop", drop.as_ref().unchecked_ref());
    // the listeners live as long as the page
    over.forget();
    drop.forget();
}

/// Whether the page address says the viewer is embedded in a page of its own (`?embed=1`).
fn embedded() -> bool {
    url_param("embed").is_some_and(|v| v != "0")
}

/// Whether the page holding the frame serves the model files (`?embed=1&files=page`): a viewer in
/// a sandboxed frame may not fetch them itself.
fn page_serves_files() -> bool {
    embedded() && url_param("files").as_deref() == Some("page")
}

type FileAnswer = Result<js_sys::ArrayBuffer, String>;

thread_local! {
    /// The files asked of the page and not yet given, by number; and the last number given out.
    static ASKED: std::cell::RefCell<(u32, std::collections::HashMap<u32, iced::futures::channel::oneshot::Sender<FileAnswer>>)> = Default::default();
}

/// Asks the page for the bytes behind `url`: `{"o3v": 1, "want": n, "url": ..}` (JSON text); the
/// page answers with the object `{o3v: 1, file: n, bytes: ArrayBuffer}`, or with `error`.
async fn ask_page_for_file(url: &str) -> FileAnswer {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    let n = ASKED.with(|asked| {
        let mut asked = asked.borrow_mut();
        asked.0 += 1;
        let n = asked.0;
        asked.1.insert(n, tx);
        n
    });
    post_to_page(&serde_json::json!({ "o3v": 1, "want": n, "url": url }));
    rx.await.unwrap_or_else(|_| Err("the page did not answer".to_string()))
}

/// A file the page gives for one asked of it.
fn file_from_page(data: &JsValue) {
    let get = |key: &str| js_sys::Reflect::get(data, &key.into()).ok().filter(|v| !v.is_undefined());
    let Some(n) = get("o3v").and(get("file")).and_then(|n| n.as_f64()) else { return };
    let Some(tx) = ASKED.with(|asked| asked.borrow_mut().1.remove(&(n as u32))) else { return };
    let answer = match get("bytes").and_then(|b| b.dyn_into::<js_sys::ArrayBuffer>().ok()) {
        Some(bytes) => Ok(bytes),
        None => Err(get("error").and_then(|e| e.as_string()).unwrap_or_else(|| "no file".to_string())),
    };
    let _ = tx.send(answer);
}

/// The other sites that may hold the viewer and steer it: `<meta name="openaec-host-origins">` of
/// the page the viewer is served as, which is not for the page around it to say.
fn named_origins() -> String {
    let meta = web_sys::window().and_then(|w| w.document()).and_then(|d| d.query_selector("meta[name=openaec-host-origins]").ok().flatten());
    meta.and_then(|m| m.get_attribute("content")).unwrap_or_default()
}

thread_local! {
    /// The origin of the page that steers the viewer, once it did: what it is sent goes there
    /// and nowhere else.
    static STEERED_FROM: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Where a message to the page goes: to its origin where that is known, to this site before (its
/// own pages), and to any page only from a frame without an origin, which has no other address.
fn page_origin() -> String {
    let own = own_origin();
    let known = STEERED_FROM.with(|from| from.borrow().clone()).filter(|from| from != "null");
    known.unwrap_or(if own == "null" { "*".to_string() } else { own })
}

/// Sends `message` (JSON text) to the page the viewer is embedded in.
fn post_to_page(message: &serde_json::Value) {
    let Some(window) = web_sys::window() else { return };
    let Ok(parent) = js_sys::Reflect::get(&window, &"parent".into()) else { return };
    let Ok(post) = js_sys::Reflect::get(&parent, &"postMessage".into()).and_then(|f| f.dyn_into::<js_sys::Function>()) else { return };
    let _ = post.call2(&parent, &message.to_string().into(), &page_origin().into());
}

/// The page the viewer is embedded in steers it with the commands of the remote control, and
/// hears what is selected.
///
/// - **A command.** The page posts the text of `{"o3v": 1, "id": n, "cmd": "select", "args": {..}}`
///   to the frame; the command runs as one from the remote control does ([`App::remote`]) and the
///   answer goes back as `{"o3v": 1, "id": n, "ok": true, "result": ..}` or with `"error"`.
///   Only the page that holds the frame is listened to, and only when it is of this site or of
///   one named in `<meta name="openaec-host-origins">` ([`may_steer`]).
/// - **A file.** With `?files=page` the viewer fetches no model itself but asks the page for its
///   bytes ([`ask_page_for_file`]).
/// - **The selection.** Whenever what is selected changes, the page gets
///   `{"o3v": 1, "event": "selection", "selection": ..}`; once at the start too, with
///   `"event": "ready"` before it.
fn listen_for_page(tx: mpsc::UnboundedSender<Message>) {
    use crate::remote::RemoteCall;
    use serde_json::{json, Value};
    let Some(window) = web_sys::window() else { return };
    // a command, its answer awaited frame by frame (the app answers on its own thread: this one)
    fn ask(tx: &mpsc::UnboundedSender<Message>, cmd: &str, args: Value) -> impl std::future::Future<Output = Result<Value, String>> {
        let (call, rx) = RemoteCall::new(cmd, args);
        let sent = tx.unbounded_send(Message::Remote(call)).is_ok();
        async move {
            if !sent {
                return Err("the viewer is closing".to_string());
            }
            // the app answers most commands at once, in the tasks that follow this one: those are
            // let run first, without waiting for a frame (a page in the background draws few)
            let mut turns = 0;
            loop {
                match rx.try_recv() {
                    Ok(answer) => return answer,
                    Err(std::sync::mpsc::TryRecvError::Empty) if turns < 200 => {
                        turns += 1;
                        let _ = JsFuture::from(js_sys::Promise::resolve(&JsValue::NULL)).await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => next_frame().await,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return Err("the viewer dropped the command".to_string()),
                }
            }
        }
    }
    let commands = tx.clone();
    let (own, named) = (own_origin(), named_origins());
    let parent = js_sys::Reflect::get(&window, &"parent".into()).ok();
    let on_message = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
        // only the page that holds this frame
        let source = js_sys::Reflect::get(&event, &"source".into()).ok();
        if source.is_none() || source != parent {
            return;
        }
        let origin = js_sys::Reflect::get(&event, &"origin".into()).ok().and_then(|o| o.as_string()).unwrap_or_default();
        if !may_steer(&own, &origin, &named) {
            return;
        }
        // a page of another site heard nothing until now
        let greeted = STEERED_FROM.with(|from| from.replace(Some(origin.clone()))).is_some();
        if !greeted && own != "null" && origin != own {
            post_to_page(&json!({ "o3v": 1, "event": "ready" }));
        }
        let Some(data) = js_sys::Reflect::get(&event, &"data".into()).ok() else { return };
        // a file asked of the page comes as an object, with its bytes handed over
        let Some(text) = data.as_string() else { return file_from_page(&data) };
        let Ok(asked) = serde_json::from_str::<Value>(&text) else { return };
        let (Some(_), Some(cmd)) = (asked.get("o3v"), asked.get("cmd").and_then(Value::as_str)) else { return };
        let id = asked.get("id").cloned().unwrap_or(Value::Null);
        // the models of the page, by their addresses: the first opened, the others added to it
        if cmd == "open_urls" {
            let urls: Vec<String> = asked["args"]["urls"].as_array().map(|list| list.iter().filter_map(|u| u.as_str().map(String::from)).collect()).unwrap_or_default();
            let add = asked["args"]["add"].as_bool().unwrap_or(false);
            let placed = asked["args"].get("placed").cloned();
            let hidden = asked["args"].get("hidden").cloned().unwrap_or(Value::Null);
            let mut tx = commands.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let mut sources = Vec::new();
                for url in &urls {
                    match fetch(url).await {
                        Ok(source) => sources.push(source),
                        Err(error) => return post_to_page(&json!({ "o3v": 1, "id": id, "ok": false, "error": error })),
                    }
                }
                let count = sources.len();
                if !sources.is_empty() {
                    let message = if add {
                        // where each stands, when the page says so: at its place as the scene is built
                        if let Some(placed) = placed.filter(|p| p.is_array()) {
                            let _ = ask(&tx, "place_model", json!({ "action": "next", "placed": placed, "hidden": hidden })).await;
                        }
                        Message::AddSeveral(sources)
                    } else {
                        let first = sources.remove(0);
                        // the others wait in line until the first is there
                        let _ = tx.send(Message::Picked(Some(first))).await;
                        loop {
                            for _ in 0..10 {
                                next_frame().await;
                            }
                            match ask(&tx, "get_state", json!({})).await {
                                Ok(state) if state["status"] == "loading" => continue,
                                _ => break,
                            }
                        }
                        Message::AddSeveral(sources)
                    };
                    let _ = tx.send(message).await;
                }
                post_to_page(&json!({ "o3v": 1, "id": id, "ok": true, "result": { "opened": count } }));
            });
            return;
        }
        // a drawing of the page, by its address, laid on a level as an underlay: read here, then
        // placed with what the page says of it (level, scale, offset)
        // a drawing of the page (a PDF, a DWG, a DXF), by its address, as an IFCX drawing: its lines
        // at full size (a PDF at `scale`, 100 without), given back as text for the page to keep
        if cmd == "convert_drawing" {
            let args = asked.get("args").cloned().unwrap_or_else(|| json!({}));
            wasm_bindgen_futures::spawn_local(async move {
                let fail = |error: String| post_to_page(&json!({ "o3v": 1, "id": id, "ok": false, "error": error }));
                let Some(url) = args["url"].as_str() else { return fail("url of the drawing required".into()) };
                let (name, data) = match fetch(url).await {
                    Ok(Source::Bytes { name, data }) => (name, data),
                    Ok(_) => return fail("the drawing came as no bytes".into()),
                    Err(error) => return fail(error),
                };
                next_frame().await;
                let scale = args["scale"].as_f64().filter(|s| *s > 0.0 && s.is_finite()).unwrap_or(if crate::underlay::is_pdf(&name) { 100.0 } else { 1.0 });
                let made = crate::underlay::read(&name, &data).and_then(|(lines, left_out)| Ok((crate::underlay::to_ifccad(&lines, scale)?, lines.len(), left_out)));
                match made.and_then(|(bytes, lines, left_out)| Ok((String::from_utf8(bytes).map_err(|_| "the IFCX drawing is no text".to_string())?, lines, left_out))) {
                    Ok((text, lines, left_out)) => post_to_page(&json!({ "o3v": 1, "id": id, "ok": true, "result": { "name": name, "scale": scale, "lines": lines, "left_out": left_out, "text": text } })),
                    Err(error) => fail(error),
                }
            });
            return;
        }
        if cmd == "open_underlay" {
            let args = asked.get("args").cloned().unwrap_or_else(|| json!({}));
            let mut tx = commands.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let fail = |error: String| post_to_page(&json!({ "o3v": 1, "id": id, "ok": false, "error": error }));
                let Some(url) = args["url"].as_str() else { return fail("url of the drawing required".into()) };
                let (name, data) = match fetch(url).await {
                    Ok(Source::Bytes { name, data }) => (name, data),
                    Ok(_) => return fail("the drawing came as no bytes".into()),
                    Err(error) => return fail(error),
                };
                let listed = match ask(&tx, "underlays", json!({ "action": "list" })).await {
                    Ok(listed) => listed,
                    Err(error) => return fail(error),
                };
                let before = listed["underlays"].as_array().map_or(0, Vec::len);
                let levels = listed["levels"].as_array().cloned().unwrap_or_default();
                let wanted = args["level"].as_str();
                let level = match wanted {
                    Some(wanted) => levels.iter().find(|l| l["path"] == wanted || l["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(wanted))),
                    None => levels.iter().min_by(|x, y| x["elevation"].as_f64().unwrap_or(0.0).total_cmp(&y["elevation"].as_f64().unwrap_or(0.0))),
                }
                .and_then(|l| l["path"].as_str())
                .unwrap_or_default()
                .to_string();
                next_frame().await;
                // a later page of a PDF of more pages: named by its page (the name still ends as a PDF does)
                let page = args["page"].as_u64().unwrap_or(1).max(1) as usize;
                let read = crate::underlay::read_page(&name, &data, page);
                if let Err(error) = &read {
                    return fail(error.clone());
                }
                let name = if page > 1 { format!("p. {page} of {name}") } else { name };
                let _ = tx.send(Message::UnderlayRead(Arc::from(level.as_str()), name, read)).await;
                // laid once the app has taken it; then its scale and its place
                let mut laid = Err("the drawing was not laid".to_string());
                for _ in 0..200 {
                    next_frame().await;
                    match ask(&tx, "underlays", json!({ "action": "list" })).await {
                        Ok(now) if now["underlays"].as_array().map_or(0, Vec::len) > before => {
                            laid = Ok(now);
                            break;
                        }
                        _ => {}
                    }
                }
                // not laid: why, as the app says it (a PDF without lines, a file it cannot read)
                if laid.is_err() {
                    if let Ok(state) = ask(&tx, "get_state", json!({})).await {
                        if let Some(why) = state["message"].as_str().filter(|m| !m.is_empty()) {
                            laid = Err(why.to_string());
                        }
                    }
                }
                if laid.is_ok() && ["scale", "offset", "turned", "height"].iter().any(|key| args.get(key).is_some()) {
                    let mut set = json!({ "action": "set", "index": before });
                    for key in ["scale", "offset", "turned", "height"] {
                        if let Some(value) = args.get(key) {
                            set[key] = value.clone();
                        }
                    }
                    laid = ask(&tx, "underlays", set).await;
                }
                post_to_page(&match laid {
                    Ok(result) => json!({ "o3v": 1, "id": id, "ok": true, "result": { "index": before, "underlays": result["underlays"], "levels": result["levels"] } }),
                    Err(error) => json!({ "o3v": 1, "id": id, "ok": false, "error": error }),
                });
            });
            return;
        }
        let answer = ask(&commands, cmd, asked.get("args").cloned().unwrap_or_else(|| json!({})));
        wasm_bindgen_futures::spawn_local(async move {
            post_to_page(&match answer.await {
                Ok(result) => json!({ "o3v": 1, "id": id, "ok": true, "result": result }),
                Err(error) => json!({ "o3v": 1, "id": id, "ok": false, "error": error }),
            });
        });
    });
    let _ = window.add_event_listener_with_callback("message", on_message.as_ref().unchecked_ref());
    on_message.forget();
    // what is selected, told when it changes
    wasm_bindgen_futures::spawn_local(async move {
        post_to_page(&json!({ "o3v": 1, "event": "ready" }));
        let mut last = None;
        loop {
            // a few frames between two looks
            for _ in 0..6 {
                next_frame().await;
            }
            let Ok(now) = ask(&tx, "get_selection", json!({})).await else { continue };
            if last.as_ref() != Some(&now) {
                post_to_page(&json!({ "o3v": 1, "event": "selection", "selection": now["selection"] }));
                last = Some(now);
            }
        }
    });
}

/// The subscription of the web app (see [`files`]).
pub fn subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(files)
}

pub use crate::ui::host_io::{download, next_frame};
