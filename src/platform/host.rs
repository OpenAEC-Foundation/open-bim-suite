//! The environment around the web app: `window.openaecHost`, which the page that serves it sets
//! (the OpenAEC SuperCloud, or another place that keeps files; see `docs/host.md`).
//!
//! With it the model comes from there and goes back: the file the page was opened for is opened
//! at start, "Save" makes a new version of it and "Save as" a new file next to it. The
//! environment can also offer Blender (`openaecHost.blender`), which renders the file as it is
//! stored in Docs and puts the picture next to it. Where it keeps settings (`openaecHost.settings`)
//! the preferences of the user come from there and go back at each change. Without the object the
//! web app works on its own.

use crate::app::Message;
use crate::loaders::Source;
use crate::ui::host_contract::{self, Newest};
use crate::ui::host_io;
use iced::futures::channel::mpsc::{unbounded, UnboundedSender};
use iced::futures::Stream;
use js_sys::{Object, Reflect};
use openaec_ui::design::tokens::ThemeId;
use openaec_ui::Language;
use std::cell::RefCell;
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};

/// Said on the window when an environment that comes later than the app is there.
const READY: &str = "openaec-host-ready";
/// Said on the window when the user chose another language or theme around the app.
const PREFERENCES: &str = "openaec-host-preferences";
/// Said on the window, with `detail` `{id, version}`, to open another file or version.
const OPEN: &str = "openaec-host-open";

/// The size of a picture asked from Blender (pixels).
const RENDER_SIZE: (u32, u32) = (1920, 1080);

fn blender() -> Option<JsValue> {
    member(&host()?, "blender").filter(JsValue::is_object)
}

/// Whether the environment offers Blender.
pub fn renders() -> bool {
    blender().is_some()
}

/// Whether Blender can render now: it works with the file opened from Docs.
pub fn can_render() -> bool {
    renders() && host_io::is_open()
}

/// The language and the theme of the interface, where the environment has a wish.
pub type HostLook = (Option<Language>, Option<ThemeId>);

/// The language and the theme the environment asks for; `changed` is what it says of a change.
pub fn preferences(changed: Option<JsValue>) -> HostLook {
    let (language, theme) = host_io::preferences(changed);
    (language, theme.and_then(|theme| ThemeId::from_key(&theme)))
}

/// The same, each time the user changes them around the app.
pub fn looks() -> impl Stream<Item = HostLook> {
    let (tx, rx) = unbounded();
    for event in [READY, PREFERENCES] {
        let tx = tx.clone();
        on(event, move |event| {
            let _ = tx.unbounded_send(preferences(member(&event, "detail").filter(JsValue::is_object)));
        });
    }
    rx
}

/// The preferences as the environment keeps them (`None`: none yet), once it answers: asked for at
/// the start, or when the environment is there. The app does not wait for them. Nothing comes from
/// an environment that keeps no settings, does not answer in time or refuses; it is not handed any
/// then, as they would be stored over what it has.
pub fn kept() -> impl Stream<Item = Option<String>> {
    let (tx, rx) = unbounded();
    let mut asked = ask_kept(&tx);
    on(READY, move |_| {
        if !asked {
            asked = ask_kept(&tx);
        }
    });
    rx
}

/// Asks for the preferences; whether there is an environment that keeps settings.
fn ask_kept(tx: &UnboundedSender<Option<String>>) -> bool {
    if !host_io::keeps_settings() {
        return false;
    }
    let tx = tx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        match host_io::setting(host_contract::PREFERENCES).await {
            Ok(text) => {
                let _ = tx.unbounded_send(text);
            }
            Err(e) => warn(&e),
        }
    });
    true
}

thread_local! {
    static KEEPING: RefCell<Newest> = RefCell::new(Newest::default());
}

/// Hands the preferences to the environment, which keeps them for the next start.
pub fn keep(text: String) {
    let Some(mut text) = KEEPING.with(|kept| kept.borrow_mut().give(text)) else { return };
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            if let Err(e) = host_io::set_setting(host_contract::PREFERENCES, &text).await {
                warn(&e);
            }
            match KEEPING.with(|kept| kept.borrow_mut().done()) {
                Some(next) => text = next,
                None => break,
            }
        }
    });
}

fn warn(what: &str) {
    web_sys::console::warn_1(&format!("preferences: {what}").into());
}

/// Opens the file the page was opened for (`initialFileId`), now or once the environment is there,
/// and every other one it asks for later.
pub fn listen(tx: UnboundedSender<Message>) {
    match host() {
        Some(host) => open(&tx, member(&host, "initialFileId"), None),
        None => {
            let tx = tx.clone();
            on(READY, move |_| open(&tx, host().and_then(|host| member(&host, "initialFileId")), None));
        }
    }
    on(OPEN, move |event| {
        let Some(asked) = member(&event, "detail") else { return };
        open(&tx, member(&asked, "id"), member(&asked, "version"));
    });
}

/// Hears an event of the page itself (one of another page never comes here).
fn on(event: &str, mut heard: impl FnMut(JsValue) + 'static) {
    let Some(window) = web_sys::window() else { return };
    let heard = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| heard(event));
    let _ = window.add_event_listener_with_callback(event, heard.as_ref().unchecked_ref());
    // it listens as long as the page is there
    heard.forget();
}

fn open(tx: &UnboundedSender<Message>, id: Option<JsValue>, version: Option<JsValue>) {
    let Some(id) = id.filter(|id| id.as_string() != Some(String::new())) else { return };
    let tx = tx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let message = match host_io::open(&id, version, crate::app::generated_language()).await {
            Ok((name, bytes)) => Message::Picked(Some(Source::Bytes { name, data: Arc::new(bytes) })),
            Err(e) => Message::Loaded(Err(e)),
        };
        let _ = tx.unbounded_send(message);
    });
}

/// Lets Blender render the file opened from Docs, as it is stored there; the name of the picture,
/// which stands next to the model in Docs.
pub async fn render() -> Result<String, String> {
    let blender = blender().ok_or("This environment has no Blender")?;
    let options = Object::new();
    Reflect::set(&options, &"width".into(), &RENDER_SIZE.0.into()).map_err(said)?;
    Reflect::set(&options, &"height".into(), &RENDER_SIZE.1.into()).map_err(said)?;
    let task = call(&blender, "run", &["render".into(), options.into()]).await?;
    Ok(member(&task, "name").and_then(|n| n.as_string()).unwrap_or_default())
}

pub(crate) use crate::ui::host_io::{call, host, member, said};
