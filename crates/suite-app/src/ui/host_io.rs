//! Leaf functions of the host (files and folders of the machine) that the core needs, kept here
//! so the core does not depend on the top layer.

use serde_json::Value;

pub use super::settings_dir::settings_dir;

#[cfg(target_arch = "wasm32")]
mod browser {
    use js_sys::{Function, Object, Promise, Reflect, Uint8Array};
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

    /// Whether the app runs in an environment that stores its files.
    pub fn present() -> bool {
        host().is_some()
    }

    /// Stores `bytes` as `name` in Docs: a new version of the file with that name, or a new file next
    /// to the one opened (without one, the environment asks where).
    pub async fn save(name: &str, bytes: &[u8]) -> Result<(), String> {
        let host = host().ok_or("No environment to save in")?;
        let options = Object::new();
        Reflect::set(&options, &"name".into(), &name.into()).map_err(said)?;
        call(&host, "save", &[Uint8Array::from(bytes).into(), options.into()]).await.map(|_| ())
    }
}
#[cfg(target_arch = "wasm32")]
pub use browser::*;

#[cfg(not(target_arch = "wasm32"))]
pub use suite_domain::managed::{dialog_folder, work_folder};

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

