//! The web frame of the Planner: the web version of Open Planner Studio in the system's web view,
//! a child of the app's own window that lies over the workspace.
//!
//! The web view is made the first time the Planner is shown and is kept on the thread that made
//! it (the window's own); it is hidden, not closed, when another product is shown, so the page
//! keeps its state. A window of the system lies over all the app draws itself: the shell hides
//! the frame for a dialog and for File, and keeps it out of the way of what hangs into the
//! workspace (see `Studio::planner_area`).

use std::cell::RefCell;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, RECT};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use wry::{Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};


/// How far the frame stays from the window's left, top, right and bottom, in pixels before the
/// display's scale.
pub type Insets = [f32; 4];

/// The frame's left, top, width and height in the window, in the display's pixels.
type Bounds = [i32; 4];

fn rect([x, y, width, height]: Bounds) -> Rect {
    Rect { position: PhysicalPosition::new(x, y).into(), size: PhysicalSize::new(width, height).into() }
}

fn handle(window: &impl HasWindowHandle) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut core::ffi::c_void)),
        _ => None,
    }
}

/// Where the frame lies in `window` as it is now: the window's own size and display scale are
/// asked of the system here, so the frame is right whatever the app last heard of them.
fn bounds(window: &impl HasWindowHandle, [left, top, right, bottom]: Insets) -> Option<Bounds> {
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let parent = handle(window)?;
    let mut client = RECT::default();
    // SAFETY: the handle is the live window's, and this runs on its thread
    let scale = unsafe {
        GetClientRect(parent, &mut client).ok()?;
        GetDpiForWindow(parent) as f32 / 96.0
    };
    let px = |v: f32| (v * scale).round() as i32;
    Some([px(left), px(top), (client.right - px(left) - px(right)).max(1), (client.bottom - px(top) - px(bottom)).max(1)])
}

thread_local! {
    /// The web view of this thread's window, the context that holds its data folder, and where
    /// the frame was last laid (`None`: hidden).
    static VIEW: RefCell<[Option<(WebView, WebContext, Option<Bounds>)>; 2]> = const { RefCell::new([None, None]) };
    /// The page each web view shows: the product's whose frame was laid last.
    static SHOWN: RefCell<[String; 2]> = const { RefCell::new([String::new(), String::new()]) };
    /// The theme each page was last told: dark or light.
    static THEMED: RefCell<[Option<bool>; 2]> = const { RefCell::new([None, None]) };
}

/// Lays the frame in `window`, `insets` from its edges, and shows it, or hides it (`None`); a
/// frame that already lies so is left alone. The first frame makes the web view and loads the
/// page; an error then says the web view could not be made (its runtime is missing, or its data
/// folder cannot be written). To be called on the thread of the window.
///
/// There are two frames: `slot` 0 is the product's page, 1 the tool beside it.
///
/// The page follows the app's theme, light or dark (`dark`): the tools of the house set their
/// colours by `data-theme` and `data-oa-theme` on the page, which a script of the frame keeps at
/// the app's, and the web view tells pages that follow the system the same. The Planner starts in
/// the app's language (its code, `language`).
pub fn place(window: &impl HasWindowHandle, slot: usize, insets: Option<Insets>, url: &str, dark: bool, language: &str) -> Result<(), String> {
    use wry::WebViewExtWindows;
    let frame = match insets {
        Some(insets) => Some(bounds(window, insets).ok_or("the window has no handle")?),
        None => None,
    };
    VIEW.with_borrow_mut(|views| {
        let alone = views.iter().all(Option::is_none);
        let view = &mut views[slot];
        // another product's page: the one web view goes there (the page left starts again when
        // its product is shown again)
        if frame.is_some() {
            let other = SHOWN.with_borrow(|shown| shown[slot] != url);
            if other {
                if let Some((view, _, _)) = view.as_ref() {
                    view.load_url(url).map_err(|e| e.to_string())?;
                }
                SHOWN.with_borrow_mut(|shown| shown[slot] = url.to_string());
            }
        }
        match (view.as_mut(), frame) {
            (None, None) => {}
            (Some((view, _, laid)), None) => {
                if laid.take().is_some() {
                    // a hidden frame that kept the keyboard would swallow the app's shortcuts
                    let _ = view.focus_parent();
                    view.set_visible(false).map_err(|e| e.to_string())?;
                }
            }
            (Some((view, _, laid)), Some(frame)) => {
                if THEMED.with_borrow(|themed| themed[slot] != Some(dark)) {
                    let _ = view.set_theme(theme(dark));
                    let _ = view.evaluate_script(&format!("window.__o3vTheme && window.__o3vTheme('{}')", name(dark)));
                    THEMED.with_borrow_mut(|themed| themed[slot] = Some(dark));
                }
                if *laid != Some(frame) {
                    view.set_bounds(rect(frame)).map_err(|e| e.to_string())?;
                    if laid.is_none() {
                        view.set_visible(true).map_err(|e| e.to_string())?;
                    }
                    *laid = Some(frame);
                }
            }
            (None, Some(frame)) => {
                // the web view's own files (cache, sign-in) go with the app's other data, not
                // beside the program, where an installed app may not write
                let mut context = WebContext::new(data_folder());
                let made = WebViewBuilder::new_with_web_context(&mut context)
                    .with_url(url)
                    .with_theme(theme(dark))
                    // what a page asks of the app (`window.ipc.postMessage`): heard by the shell
                    .with_ipc_handler(|request| {
                        let _ = asked_channel().0.unbounded_send(request.body().clone());
                    })
                    .with_initialization_script(follow_theme(dark))
                    .with_initialization_script(follow_language(language))
                    .with_bounds(rect(frame))
                    // the app keeps the keyboard until the page is clicked
                    .with_focused(false)
                    .build_as_child(window);
                match made {
                    Ok(made) => {
                        *view = Some((made, context, Some(frame)));
                        THEMED.with_borrow_mut(|themed| themed[slot] = Some(dark));
                    }
                    Err(e) => {
                        // (the leftover is found by its kind: only when no other frame is there)
                        if alone {
                            remove_leftover(window);
                        }
                        return Err(e.to_string());
                    }
                }
            }
        }
        Ok(())
    })
}

type Asked = (iced::futures::channel::mpsc::UnboundedSender<String>, std::sync::Mutex<Option<iced::futures::channel::mpsc::UnboundedReceiver<String>>>);

fn asked_channel() -> &'static Asked {
    static CHANNEL: std::sync::OnceLock<Asked> = std::sync::OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
        (sender, std::sync::Mutex::new(Some(receiver)))
    })
}

/// What the pages in the frames ask of the app, as they ask it: a page of the house that wants
/// another tool shown posts `{"o3v":"tool","tool":"planner","beside":true}`. One listener has it.
pub fn asked() -> iced::futures::stream::BoxStream<'static, String> {
    use iced::futures::StreamExt;
    match asked_channel().1.lock().ok().and_then(|mut receiver| receiver.take()) {
        Some(receiver) => receiver.boxed(),
        None => iced::futures::stream::pending().boxed(),
    }
}

fn theme(dark: bool) -> wry::Theme {
    if dark { wry::Theme::Dark } else { wry::Theme::Light }
}

fn name(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

/// The script every page of the frame starts with: it keeps the page's theme at the app's (the one
/// last told on this site, else the one the frame was made with), also when the page sets its own.
fn follow_theme(dark: bool) -> String {
    format!(
        "(function(){{var t='{}';try{{t=localStorage.getItem('o3v.theme')||t}}catch(e){{}}function a(){{var e=document.documentElement;if(!e)return;['data-theme','data-oa-theme'].forEach(function(k){{if(e.getAttribute(k)!==t)e.setAttribute(k,t)}});e.style.colorScheme=t}}a();try{{new MutationObserver(a).observe(document.documentElement,{{attributes:true,attributeFilter:['data-theme','data-oa-theme']}})}}catch(e){{}}window.__o3vTheme=function(n){{t=n;try{{localStorage.setItem('o3v.theme',n)}}catch(e){{}}a()}}}})();",
        name(dark)
    )
}

/// The script that starts the Planner in the app's language. A language chosen in the page itself
/// stays: only what the app set before, or nothing, gives way.
fn follow_language(language: &str) -> String {
    let home = crate::shell::PLANNER_URL.trim_end_matches('/');
    format!(
        "(function(){{if(window!==window.top||location.origin!=='{home}')return;try{{var s=localStorage,now=s.getItem('ops-locale');if(!now||now===s.getItem('suite-locale')){{s.setItem('ops-locale','{language}');s.setItem('suite-locale','{language}')}}}}catch(e){{}}}})();"
    )
}

/// Loads the page again, when the frame is there.
pub fn reload() -> Result<(), String> {
    VIEW.with_borrow(|views| views.iter().flatten().try_for_each(|(view, _, _)| view.reload().map_err(|e| e.to_string())))
}

/// Gives the keyboard back to the app's window: the page keeps it after a click in it, and a
/// click on the app's own controls does not take it away by itself.
pub fn release_keyboard() -> Result<(), String> {
    VIEW.with_borrow(|views| views.iter().flatten().try_for_each(|(view, _, _)| view.focus_parent().map_err(|e| e.to_string())))
}

/// The web view's data folder: `webview` in the app's settings folder, or the folder
/// `O3V_WEBVIEW_DATA` names (a test gives one that cannot be made, to see the tab without a web
/// view).
fn data_folder() -> Option<PathBuf> {
    std::env::var_os("O3V_WEBVIEW_DATA").map(PathBuf::from).or_else(|| Some(crate::remote_link::settings_dir()?.join("webview")))
}

/// Takes away the window a web view that could not be made leaves in `window`: the library makes
/// that window first and does not close it when the web view fails, so it would lie, empty, over
/// the page that says the web view is missing. Only called while this thread has no web view.
fn remove_leftover(window: &impl HasWindowHandle) {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, FindWindowExW};
    let Some(parent) = handle(window) else {
        return;
    };
    // SAFETY: the handle is the live window's, and this runs on its thread
    unsafe {
        while let Ok(child) = FindWindowExW(parent, HWND::default(), w!("WRY_WEBVIEW"), None) {
            if child.is_invalid() || DestroyWindow(child).is_err() {
                break;
            }
        }
    }
}
