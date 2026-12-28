//! Leaf functions of the host (files and folders of the machine) that the core needs, kept here
//! so the core does not depend on the top layer.

use serde_json::Value;

pub use super::settings_dir::settings_dir;

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::super::host_contract::{kind_of, refusal, save_options, stored, HostFile, Refused, Rights};
    use js_sys::{Function, Promise, Reflect, Uint8Array};
    use openaec_ui::Language;
    use serde_json::{json, Value};
    use std::cell::RefCell;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    /// Waits until the browser has drawn the next frame, so a status change shows before a long,
    /// blocking step (the browser has no worker threads here).
    pub async fn next_frame() {
        /// How long a frame is waited for (milliseconds).
        const NO_FRAME_MS: i32 = 250;
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            if let Some(window) = web_sys::window() {
                // a page that is not drawn (a tab behind another, a window covered) gives no
                // frames: what waits for one goes on after a moment all the same
                let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, NO_FRAME_MS);
                // two animation frames: the first runs before paint, the second after it
                let inner = Closure::once_into_js(move || {
                    let _ = web_sys::window().map(|w| w.request_animation_frame(resolve.unchecked_ref()));
                });
                let _ = window.request_animation_frame(inner.unchecked_ref());
            }
        });
        let _ = JsFuture::from(promise).await;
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

    pub fn host() -> Option<JsValue> {
        Reflect::get(&js_sys::global(), &"openaecHost".into()).ok().filter(JsValue::is_object)
    }

    /// A member of `of` that is there.
    pub fn member(of: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(of, &name.into()).ok().filter(|v| !v.is_undefined() && !v.is_null())
    }

    /// What an error from the environment says.
    pub fn said(e: JsValue) -> String {
        member(&e, "message").and_then(|m| m.as_string()).or_else(|| e.as_string()).unwrap_or_else(|| format!("{e:?}"))
    }

    /// Calls `of.name(args)` and waits for its answer.
    pub async fn call(of: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, String> {
        let function: Function = member(of, name).and_then(|f| f.dyn_into().ok()).ok_or_else(|| format!("The environment has no {name}"))?;
        let answer = function.apply(of, &args.iter().collect::<js_sys::Array>()).map_err(said)?;
        match answer.dyn_into::<Promise>() {
            Ok(promise) => JsFuture::from(promise).await.map_err(said),
            Err(value) => Ok(value),
        }
    }

    /// How long an answer about a setting is waited for (milliseconds).
    const SETTING_MS: i32 = 5000;

    /// Where the environment keeps settings of the user, when it does.
    fn settings() -> Option<JsValue> {
        member(&host()?, "settings").filter(JsValue::is_object)
    }

    /// Whether the environment keeps settings.
    pub fn keeps_settings() -> bool {
        settings().is_some()
    }

    /// Calls `openaecHost.settings.name(args)`; one that gives no answer in time is an error.
    async fn ask_settings(name: &str, args: &[JsValue]) -> Result<JsValue, String> {
        let of = settings().ok_or("The environment keeps no settings")?;
        let function: Function = member(&of, name).and_then(|f| f.dyn_into().ok()).ok_or_else(|| format!("The environment has no settings.{name}"))?;
        let answer = function.apply(&of, &args.iter().collect::<js_sys::Array>()).map_err(said)?;
        let late = Promise::new(&mut |_, reject| {
            if let Some(window) = web_sys::window() {
                let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&reject, SETTING_MS);
            }
        });
        JsFuture::from(Promise::race(&js_sys::Array::of2(&answer, &late))).await.map_err(|e| if e.is_undefined() { format!("The environment gave no answer to settings.{name}") } else { said(e) })
    }

    /// The setting `key` as the environment keeps it; none when it has none yet.
    pub async fn setting(key: &str) -> Result<Option<String>, String> {
        Ok(ask_settings("get", &[key.into()]).await?.as_string())
    }

    /// Hands the setting `key` to the environment.
    pub async fn set_setting(key: &str, text: &str) -> Result<(), String> {
        ask_settings("set", &[key.into(), text.into()]).await.map(|_| ())
    }

    thread_local! {
        /// The file of the environment that is open, and whether the app has still to take it.
        static OPEN: RefCell<(Option<HostFile>, bool)> = const { RefCell::new((None, false)) };
    }

    /// What `value` says besides its bytes, as JSON.
    fn json_of(value: &JsValue, names: &[&str]) -> Value {
        let mut out = serde_json::Map::new();
        for name in names {
            let text = member(value, name).and_then(|v| js_sys::JSON::stringify(&v).ok()).and_then(|v| v.as_string());
            if let Some(v) = text.and_then(|text| serde_json::from_str(&text).ok()) {
                out.insert(name.to_string(), v);
            }
        }
        Value::Object(out)
    }

    fn js_of(value: &Value) -> Result<JsValue, String> {
        js_sys::JSON::parse(&value.to_string()).map_err(said)
    }

    fn rights() -> Rights {
        host().and_then(|host| member(&host, "permissions")).map_or(Rights::ALL, |p| Rights::from_json(&json_of(&p, &["save", "saveAs", "export"])))
    }

    /// Whether the model can be stored: always, unless the environment allows neither a new
    /// version nor a new file.
    pub fn may_save() -> bool {
        rights().save || rights().save_as
    }

    /// Whether a file in another format may be handed to the user.
    pub fn may_export() -> bool {
        rights().export
    }

    /// The file of the environment by its id (`version`: an older one), with its bytes. From now
    /// on it is the one a save makes a new version of.
    pub async fn open(id: &JsValue, version: Option<JsValue>, l: Language) -> Result<(String, Vec<u8>), String> {
        let host = host().ok_or("No environment to open from")?;
        let args: Vec<JsValue> = std::iter::once(id.clone()).chain(version).collect();
        let file = ask(&host, "open", &args, l).await?;
        let mut about = json_of(&file, &["id", "name", "version", "readOnly"]);
        if about.get("id").is_none() {
            about["id"] = id.as_string().unwrap_or_default().into();
        }
        let name = about["name"].as_str().unwrap_or("model").to_string();
        let bytes = member(&file, "bytes").ok_or_else(|| format!("Cannot open {name}: the environment gave no file"))?;
        let bytes = Uint8Array::new(&bytes).to_vec();
        OPEN.with(|open| *open.borrow_mut() = (HostFile::from_json(&about), true));
        Ok((name, bytes))
    }

    /// Whether a file of the environment is open.
    pub fn is_open() -> bool {
        OPEN.with(|open| open.borrow().0.is_some())
    }

    /// The app takes a file or starts a new one: unless it is the one the environment just gave
    /// ([`open`]), a save no longer goes to that of the environment.
    pub fn taken() {
        OPEN.with(|open| {
            let mut open = open.borrow_mut();
            if !std::mem::take(&mut open.1) {
                open.0 = None;
            }
        });
    }

    /// Calls the environment; what it refuses is said in the user's language.
    async fn ask(of: &JsValue, name: &str, args: &[JsValue], l: Language) -> Result<JsValue, String> {
        let function: Function = member(of, name).and_then(|f| f.dyn_into().ok()).ok_or_else(|| format!("The environment has no {name}"))?;
        let refused = |e: JsValue| {
            let code = member(&e, "code").and_then(|c| c.as_string()).unwrap_or_default();
            refusal(&code, &said(e), l)
        };
        let answer = function.apply(of, &args.iter().collect::<js_sys::Array>()).map_err(refused)?;
        match answer.dyn_into::<Promise>() {
            Ok(promise) => JsFuture::from(promise).await.map_err(refused),
            Err(value) => Ok(value),
        }
    }

    /// Stores the project `bytes` as `name`: in the environment where there is one, as a new
    /// version of the file that is open or as a new file next to it, else as a download. Gives the
    /// name it has now.
    pub async fn save(name: String, bytes: Vec<u8>, mime: &'static str, l: Language) -> Result<String, String> {
        let Some(host) = host() else { return download(&name, &bytes, mime).map(|()| name) };
        let open = OPEN.with(|open| open.borrow().0.clone());
        let options = save_options(open.as_ref(), rights(), &name).map_err(|refused| refused.text(l))?;
        let asked = options["name"].as_str().unwrap_or(&name).to_string();
        let answer = ask(&host, "save", &[Uint8Array::from(&bytes[..]).into(), js_of(&options)?], l).await?;
        let (open, name) = stored(&json_of(&answer, &["id", "name", "version"]), &asked);
        OPEN.with(|kept| kept.borrow_mut().0 = open);
        Ok(name)
    }

    /// Hands a file in another format to the user: through the environment where it takes them
    /// (`openaecHost.export`), else as a download. Gives its name.
    pub async fn deliver(name: String, bytes: Vec<u8>, mime: &'static str, l: Language) -> Result<String, String> {
        if !may_export() {
            return Err(Refused::Export.text(l));
        }
        match host().filter(|host| member(host, "export").is_some()) {
            None => download(&name, &bytes, mime).map(|()| name),
            Some(host) => {
                let source = OPEN.with(|open| open.borrow().0.as_ref().map(|file| json!({ "id": file.id, "version": file.version })));
                let about = json!({ "name": name, "kind": kind_of(&name), "mime": mime, "source": source });
                let answer = ask(&host, "export", &[Uint8Array::from(&bytes[..]).into(), js_of(&about)?], l).await?;
                Ok(member(&answer, "name").and_then(|n| n.as_string()).filter(|n| !n.is_empty()).unwrap_or(name))
            }
        }
    }

    /// The language and the theme the environment asks for, in what it says of a change
    /// (`changed`) or else on its own object.
    pub fn preferences(changed: Option<JsValue>) -> (Option<Language>, Option<String>) {
        let from: Vec<JsValue> = changed.into_iter().chain(host()).collect();
        let either = |one: &str, other: &str| from.iter().find_map(|of| member(of, one).or_else(|| member(of, other)).and_then(|v| v.as_string()));
        (either("language", "taal").and_then(|code| Language::from_code(&code)), either("theme", "thema"))
    }
}
#[cfg(target_arch = "wasm32")]
pub use browser::*;

#[cfg(not(target_arch = "wasm32"))]
pub use suite_domain::managed::{dialog_folder, work_folder};

/// On the desktop a file goes where the user says.
#[cfg(not(target_arch = "wasm32"))]
pub fn may_save() -> bool {
    true
}

#[cfg(not(target_arch = "wasm32"))]
pub fn may_export() -> bool {
    true
}

/// There is no environment to leave on the desktop.
#[cfg(not(target_arch = "wasm32"))]
pub fn taken() {}

/// `offset` and `limit` of a listing: `limit` defaults to `default` and is at most `max`, so an
/// answer stays small for the assistant (the SuperCloud contract asks for at most about 30,000
/// characters); the rest comes with a next `offset`.
pub fn page(a: &Value, default: usize, max: usize) -> (usize, usize) {
    let offset = a.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let limit = a.get("limit").and_then(Value::as_u64).map_or(default, |l| l as usize).min(max);
    (offset, limit)
}

pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(png)
}

pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

