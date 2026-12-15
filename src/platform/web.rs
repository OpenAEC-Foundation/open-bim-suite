//! The web app: the same viewer in the browser (wasm32, WebGPU), built with `trunk build`.
//!
//! What differs from the desktop: files come from the browser's file picker, from drag and drop
//! onto the page or from a `?file=URL` link, as bytes; "Save as" becomes a download; the
//! preferences are not kept; there is no remote control. In an OpenAEC SuperCloud environment the
//! file comes from Docs and "Save as" stores it there ([`crate::host`]).

use crate::app::{App, Message};
use crate::loaders::Source;
use crate::shell;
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
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async move {
        // the overlay is smoothed with WebGPU only: on WebGL2 (most phones) iced's multisampled
        // overlay pass keeps stale pixels, so a view cube stays behind after the layout moves
        let antialiasing = webgpu().await.unwrap_or(false);
        let mut studio = shell::Studio::new(App::default()).with_edition(edition);
        // `?product=modeller` starts in that product
        if let Some(product) = url_param("product").and_then(|p| crate::product::Product::parse(&p)) {
            studio.set_product(product);
        }
        if embedded() {
            studio.embed();
        }
        if let Err(e) = shell::run(studio, None, antialiasing) {
            web_sys::console::error_1(&format!("Open 3D Viewer: {e}").into());
        }
    });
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

/// Waits until the browser has drawn the next frame, so a status change shows before a long,
/// blocking step (the browser has no worker threads here).
pub async fn next_frame() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            // two animation frames: the first runs before paint, the second after it
            let inner = Closure::once_into_js(move || {
                let _ = web_sys::window().map(|w| w.request_animation_frame(resolve.unchecked_ref()));
            });
            let _ = window.request_animation_frame(inner.unchecked_ref());
        }
    });
    let _ = JsFuture::from(promise).await;
}

/// Opens `url` in a new browser tab (in the installed Android app: in Chrome).
pub fn open_url(url: &str) -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    window.open_with_url_and_target(url, "_blank").map(|_| ()).map_err(|e| format!("Open {url}: {e:?}"))
}

/// Hands `bytes` to the browser as a download named `name`.
pub fn download(name: &str, bytes: &[u8], mime: &str) -> Result<(), String> {
    let js = |e: JsValue| format!("Download {name}: {e:?}");
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(js)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;
    let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let link: web_sys::HtmlAnchorElement = document.create_element("a").map_err(js)?.unchecked_into();
    link.set_href(&url);
    link.set_download(name);
    link.click();
    web_sys::Url::revoke_object_url(&url).map_err(js)
}

/// Whether the page is shown inside another one that has its own menus (`?embed=1`): then only the
/// 3D view shows, and the other page opens files and runs commands with messages ([`asked`]).
pub fn embedded() -> bool {
    url_param("embed").is_some_and(|v| v == "1")
}

/// What the page around an embedded viewer asks for.
#[derive(Debug, Clone)]
pub enum Asked {
    Open(Source),
    /// A command of the shell by its name, such as `camera.fit`.
    Command(String),
    /// Dutch, or else English.
    Language(bool),
    Dark(bool),
    /// Only these elements, by their GlobalId: selected, the rest hidden, and in view; none: all
    /// shown again.
    Show(Vec<String>),
}

/// The messages of the page around this one: `{open: name, bytes: ArrayBuffer}`, `{command: id}`,
/// `{language: "nl"}` and `{dark: true}`. It is told `{viewer: "ready"}` once it can send them.
pub fn asked() -> impl Stream<Item = Asked> {
    let (tx, rx) = mpsc::unbounded::<Asked>();
    if let Some(window) = web_sys::window() {
        let parent = js_sys::Reflect::get(&window, &"parent".into()).unwrap_or(JsValue::NULL);
        let from = parent.clone();
        let heard = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
            // only the page around this one is listened to
            let source = js_sys::Reflect::get(&e, &"source".into()).unwrap_or(JsValue::NULL);
            if !js_sys::Object::is(&source, &from) {
                return;
            }
            let data = e.data();
            let get = |key: &str| js_sys::Reflect::get(&data, &key.into()).ok().filter(|v| !v.is_undefined() && !v.is_null());
            if let (Some(name), Some(bytes)) = (get("open").and_then(|v| v.as_string()), get("bytes")) {
                let data = Arc::new(js_sys::Uint8Array::new(&bytes).to_vec());
                let _ = tx.unbounded_send(Asked::Open(Source::Bytes { name, data }));
            }
            if let Some(id) = get("command").and_then(|v| v.as_string()) {
                let _ = tx.unbounded_send(Asked::Command(id));
            }
            if let Some(language) = get("language").and_then(|v| v.as_string()) {
                let _ = tx.unbounded_send(Asked::Language(language.starts_with("nl")));
            }
            if let Some(list) = get("show").and_then(|v| v.dyn_into::<js_sys::Array>().ok()) {
                let _ = tx.unbounded_send(Asked::Show(list.iter().filter_map(|v| v.as_string()).collect()));
            }
            if let Some(dark) = get("dark").and_then(|v| v.as_bool()) {
                let _ = tx.unbounded_send(Asked::Dark(dark));
            }
        });
        let _ = window.add_event_listener_with_callback("message", heard.as_ref().unchecked_ref());
        heard.forget();
        let ready = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&ready, &"viewer".into(), &"ready".into());
        if let Ok(post) = js_sys::Reflect::get(&parent, &"postMessage".into()).and_then(|f| f.dyn_into::<js_sys::Function>().map_err(Into::into)) {
            let _ = post.call2(&parent, &ready, &"*".into());
        }
    }
    rx
}

/// Tells the page around this one which commands are on (a mode or a switch) and which cannot run
/// now: `{state: {on: [id], off: [id]}}`.
pub fn tell_state(on: &[String], off: &[String]) {
    let Some(window) = web_sys::window() else { return };
    let parent = js_sys::Reflect::get(&window, &"parent".into()).unwrap_or(JsValue::NULL);
    let list = |ids: &[String]| ids.iter().map(|id| JsValue::from_str(id)).collect::<js_sys::Array>();
    let state = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&state, &"on".into(), &list(on));
    let _ = js_sys::Reflect::set(&state, &"off".into(), &list(off));
    let told = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&told, &"state".into(), &state);
    if let Ok(post) = js_sys::Reflect::get(&parent, &"postMessage".into()).and_then(|f| f.dyn_into::<js_sys::Function>().map_err(Into::into)) {
        let _ = post.call2(&parent, &told, &"*".into());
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
    // in an environment: the file from Docs the page was opened for
    let mut from_docs = tx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(opened) = crate::host::open_start().await {
            let message = match opened {
                Ok(source) => Message::Picked(Some(source)),
                Err(e) => Message::Loaded(Err(e)),
            };
            let _ = from_docs.send(message).await;
        }
    });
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

/// Downloads a model file.
async fn fetch(url: &str) -> Result<Source, String> {
    let fail = |e: JsValue| format!("Cannot open {url}: {}", e.as_string().unwrap_or_else(|| format!("{e:?}")));
    let window = web_sys::window().ok_or("no window")?;
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str(url)).await.map_err(fail)?.unchecked_into();
    if !response.ok() {
        return Err(format!("Cannot open {url}: HTTP {}", response.status()));
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(fail)?).await.map_err(fail)?;
    let name = url.rsplit('/').next().unwrap_or(url).split(['?', '#']).next().unwrap_or_default().to_string();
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

/// The subscription of the web app (see [`files`]).
pub fn subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(files)
}
