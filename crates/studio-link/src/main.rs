//! Standalone local editor. Only the launching model receives the design.
#![windows_subsystem = "windows"]
use std::{
    io::{self, BufRead, Write},
    sync::Arc,
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};
use wry::{WebContext, WebView, WebViewBuilder};

fn studio_asset(
    root: &std::path::Path,
    path: &str,
) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    use wry::http::Response;
    let path = path.trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let read = || {
        if path.contains([':', char::from(92)]) || path.split('/').any(|p| p.starts_with('.')) {
            return None;
        }
        let file = root.join(path).canonicalize().ok()?;
        if !file.starts_with(root.canonicalize().ok()?) {
            return None;
        }
        std::fs::read(file).ok()
    };
    let Some(bytes) = read() else {
        return Response::builder()
            .status(404)
            .body(Vec::new().into())
            .unwrap();
    };
    let mime = match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    };
    Response::builder()
        .header("Content-Type", mime)
        .body(bytes.into())
        .unwrap()
}

enum Event {
    Answer(String),
    Close,
}
struct Editor {
    view: Option<WebView>,
    window: Option<Arc<Window>>,
    context: WebContext,
    key: &'static str,
    selection: String,
    proxy: EventLoopProxy<Event>,
}
impl ApplicationHandler<Event> for Editor {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let key = self.key;
        let name = if key == "stair" {
            "Open Stair Studio"
        } else {
            "Open Frame Studio"
        };
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title(format!("{name} · BIM Modeller"))
                        .with_inner_size(winit::dpi::LogicalSize::new(1360., 870.))
                        .with_maximized(true),
                )
                .unwrap(),
        );
        let root = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("studios")
            .join(key);
        let proxy = self.proxy.clone();
        let init = format!("if(window===window.top && location.origin==='https://studio.{key}') window.modellerSelection=JSON.parse({});", serde_json::Value::String(self.selection.clone()));
        use wry::WebViewBuilderExtWindows;
        let view = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_https_scheme(true)
            .with_custom_protocol("studio".into(), move |_, r| {
                studio_asset(&root, r.uri().path())
            })
            .with_navigation_handler(move |uri| {
                uri.starts_with(&format!("https://studio.{key}/"))
                    || uri.starts_with(&format!("studio://{key}/"))
            })
            .with_url(format!("studio://{key}/index.html"))
            .with_initialization_script(init)
            .with_ipc_handler(move |r| {
                let host = r.uri().host().unwrap_or_default();
                if host != format!("studio.{key}") && host != key {
                    return;
                }
                let Ok(msg) = serde_json::from_str::<serde_json::Value>(r.body()) else {
                    return;
                };
                if msg["action"] == "close" {
                    let _ = proxy.send_event(Event::Close);
                    return;
                }
                let mut out = io::stdout().lock();
                if writeln!(out, "{msg}").and_then(|_| out.flush()).is_err() {
                    let _ = proxy.send_event(Event::Close);
                }
            })
            .build(&window)
            .unwrap();
        self.window = Some(window);
        self.view = Some(view);
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            events.exit();
        }
    }
    fn user_event(&mut self, events: &ActiveEventLoop, event: Event) {
        match event {
            Event::Close => events.exit(),
            Event::Answer(data) => {
                if let Some(view) = &self.view {
                    let _ = view.evaluate_script(&format!("window.modellerReply({data})"));
                }
            }
        }
    }
}

fn main() {
    let key = match std::env::args().nth(1).as_deref() {
        Some("--frame") => "frame",
        Some("--stair") => "stair",
        _ => return,
    };
    let mut line = String::new();
    if io::stdin().read_line(&mut line).unwrap_or_default() == 0 {
        return;
    }
    let Ok(data) = serde_json::from_str::<serde_json::Value>(&line) else {
        return;
    };
    let events = EventLoop::<Event>::with_user_event().build().unwrap();
    let proxy = events.create_proxy();
    let path = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("OpenBIMSuite").join("linked").join(key));
    let mut editor = Editor {
        window: None,
        view: None,
        key,
        selection: data.to_string(),
        context: WebContext::new(path),
        proxy: proxy.clone(),
    };
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if line == "ok" {
                break;
            }
            if let Ok(msg) = serde_json::from_str::<serde_json::Value>(&line) {
                let _ = proxy.send_event(Event::Answer(msg.to_string()));
            }
        }
        let _ = proxy.send_event(Event::Close);
    });
    events.run_app(&mut editor).unwrap();
}
