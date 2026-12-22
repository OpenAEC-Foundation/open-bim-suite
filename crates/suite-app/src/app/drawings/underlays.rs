//! Underlays on the levels: a DWG, DXF, IFCCAD or PDF drawing laid on a level from the Levels tab,
//! listed under its level with a switch and a cross, and drawn as lines in the 3D view and in the
//! floor plans at the level's height.

use crate::app::{App, Message, Status};
use crate::theme::Palette;
use crate::underlay::{Segment2, Underlay};
use openaec_ui::design::a11y::action::button;
use iced::widget::{container, row, svg, text, Column};
use iced::{Center, Element, Fill, Task};
use openaec_ui::Language;
use std::sync::Arc;

/// What reading an underlay gave: its lines and how many entities it left out, or why not.
pub type UnderlayRead = Result<(Vec<Segment2>, usize), String>;

impl App {
    /// Asks for a drawing to lay on `level`, and reads it on a worker thread.
    pub fn add_underlay(&mut self, level: Arc<str>) -> Task<Message> {
        pick_and_read(level, self.model.as_ref().and_then(|m| m.path.parent().map(std::path::PathBuf::from)))
    }

    /// Lays the drawing read (`name`) on `level`, or says why it could not be read.
    pub fn underlay_read(&mut self, level: &str, name: &str, read: UnderlayRead) {
        let (segments, left_out) = match read {
            Ok(read) => read,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        if segments.is_empty() {
            self.status = Status::Error(format!("{name}: no lines in its model space"));
            return;
        }
        // a PDF's lines are in metres of paper: laid at 1:100 first
        let pdf = crate::underlay::is_pdf(name);
        let scale = if pdf { crate::underlay::PDF_SCALES[0] } else { 1.0 };
        let lines = segments.len();
        let mut underlay = Underlay { name: name.to_string(), level: level.to_string(), segments: Arc::new(segments), offset: [0.0, 0.0], shown: true, scale, turned: [0.0; 3], height: 0.0 };
        underlay.offset = self.placed(&underlay);
        let left = if left_out > 0 { format!(", {left_out} left out") } else { String::new() };
        let moved = if underlay.offset != [0.0, 0.0] { ", laid in the middle of the model" } else { "" };
        let at = if pdf { format!(", at 1:{scale}") } else { String::new() };
        self.underlays.push(underlay);
        self.status = Status::Loaded(format!("Underlay {name}: {lines} lines{at}{left}{moved}"));
        self.refresh_underlays();
    }

    /// The lines of the underlays switched on, in the model at their levels' heights.
    pub fn underlay_segments(&self) -> Vec<[[f32; 3]; 2]> {
        self.underlays
            .iter()
            .filter(|u| u.shown)
            // (an underlay of no level lies at the zero of the model: a model without storeys)
            .filter_map(|u| Some(crate::underlay::world(u, if u.level.is_empty() { 0.0 } else { self.document.level(&u.level)?.elevation })))
            .flatten()
            .collect()
    }

    /// The remote command `underlays`: the drawings laid on the levels, as lines in the 3D view.
    /// `list` gives the levels and the underlays (index, name, level, shown, scale, offset);
    /// `add` reads a drawing of this computer (`path`) and lays it on a level; `set` gives one
    /// (`index`, the last without) a level (name or path), a scale (model metres per metre of the
    /// drawing: 100 for a PDF at 1:100), where its origin lies (`offset` [x, y], metres) or
    /// whether it shows; `remove` takes it away.
    pub fn underlays_command(&mut self, a: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let level_of = |app: &App, wanted: Option<&str>| -> String {
            let levels = app.document.levels();
            match wanted {
                Some(wanted) => levels.iter().find(|l| l.path == wanted || l.name.eq_ignore_ascii_case(wanted)).map(|l| l.path.clone()),
                // without one: the lowest level
                None => levels.iter().min_by(|x, y| x.elevation.total_cmp(&y.elevation)).map(|l| l.path.clone()),
            }
            .unwrap_or_default()
        };
        let list = |app: &App| {
            json!({
                "levels": app.document.levels().iter().map(|l| json!({ "name": l.name, "path": l.path, "elevation": l.elevation })).collect::<Vec<_>>(),
                "underlays": app.underlays.iter().enumerate().map(|(k, u)| json!({ "index": k, "name": u.name, "level": u.level, "shown": u.shown, "scale": u.scale, "offset": u.offset, "turned": u.turned, "height": u.height, "lines": u.segments.len() })).collect::<Vec<_>>(),
            })
        };
        match a.get("action").and_then(|v| v.as_str()).unwrap_or("list") {
            "list" => {}
            #[cfg(not(target_arch = "wasm32"))]
            "add" => {
                let path = std::path::PathBuf::from(a.get("path").and_then(|v| v.as_str()).ok_or("path of the drawing required")?);
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let read = std::fs::read(&path).map_err(|e| format!("{name}: {e}")).and_then(|bytes| crate::underlay::read(&name, &bytes));
                let before = self.underlays.len();
                let level = level_of(self, a.get("level").and_then(|v| v.as_str()));
                self.underlay_read(&level, &name, read);
                if self.underlays.len() == before {
                    return Err(match &self.status { Status::Error(e) => e.clone(), _ => format!("{name}: not laid") });
                }
            }
            "set" => {
                let i = a.get("index").and_then(|v| v.as_u64()).map(|n| n as usize).unwrap_or(self.underlays.len().saturating_sub(1));
                let level = a.get("level").and_then(|v| v.as_str()).map(|wanted| level_of(self, Some(wanted)));
                let u = self.underlays.get_mut(i).ok_or_else(|| format!("no underlay {i}"))?;
                if let Some(level) = level {
                    u.level = level;
                }
                if let Some(scale) = a.get("scale").and_then(|v| v.as_f64()).filter(|s| *s > 0.0 && s.is_finite()) {
                    u.scale = scale;
                }
                if let Some(offset) = a.get("offset").and_then(|v| v.as_array()).filter(|p| p.len() == 2) {
                    if let (Some(x), Some(y)) = (offset[0].as_f64(), offset[1].as_f64()) {
                        u.offset = [x, y];
                    }
                }
                // turned in 3D about its origin (degrees about x, y and z), or about the upright axis alone
                if let Some(turned) = a.get("turned").and_then(|v| v.as_array()).filter(|p| p.len() == 3) {
                    if let (Some(x), Some(y), Some(z)) = (turned[0].as_f64(), turned[1].as_f64(), turned[2].as_f64()) {
                        if x.is_finite() && y.is_finite() && z.is_finite() {
                            u.turned = [x, y, z];
                        }
                    }
                }
                if let Some(rotation) = a.get("rotation").and_then(|v| v.as_f64()).filter(|r| r.is_finite()) {
                    u.turned[2] = rotation;
                }
                if let Some(height) = a.get("height").and_then(|v| v.as_f64()).filter(|h| h.is_finite()) {
                    u.height = height;
                }
                if let Some(shown) = a.get("shown").and_then(|v| v.as_bool()) {
                    u.shown = shown;
                }
                self.refresh_underlays();
            }
            "remove" => {
                let i = a.get("index").and_then(|v| v.as_u64()).map(|n| n as usize).ok_or("index required")?;
                if i >= self.underlays.len() {
                    return Err(format!("no underlay {i}"));
                }
                self.underlays.remove(i);
                self.refresh_underlays();
            }
            other => return Err(format!("unknown action {other}: list, add, set or remove")),
        }
        Ok(list(self))
    }

    /// Makes the lines the 3D view draws again, after an underlay changed.
    pub(crate) fn refresh_underlays(&mut self) {
        self.refresh_overlay();
    }

    /// Where an underlay's origin goes in the model at its scale (see [`crate::underlay::offset`]).
    pub fn placed(&self, u: &Underlay) -> [f64; 2] {
        let model = self.world_bounds().map(|b| ([f64::from(b.min[0]), f64::from(b.min[1])], [f64::from(b.max[0]), f64::from(b.max[1])]));
        let scaled: Vec<Segment2> = u.segments.iter().map(|[a, b]| [[a[0] * u.scale, a[1] * u.scale], [b[0] * u.scale, b[1] * u.scale]]).collect();
        crate::underlay::offset(&scaled, model)
    }

    /// Lays PDF underlay `i` at the next scale, and places it again.
    pub fn next_underlay_scale(&mut self, i: usize) {
        let Some(u) = self.underlays.get(i) else { return };
        let scales = crate::underlay::PDF_SCALES;
        let k = scales.iter().position(|s| *s == u.scale).map_or(0, |k| (k + 1) % scales.len());
        let mut u = u.clone();
        u.scale = scales[k];
        u.offset = self.placed(&u);
        self.underlays[i] = u;
        self.refresh_underlays();
    }

    /// Switches underlay `i` on or off.
    pub fn toggle_underlay(&mut self, i: usize) {
        if let Some(u) = self.underlays.get_mut(i) {
            u.shown = !u.shown;
            self.refresh_underlays();
        }
    }

    /// Takes underlay `i` away.
    pub fn remove_underlay(&mut self, i: usize) {
        if i < self.underlays.len() {
            self.underlays.remove(i);
            self.refresh_underlays();
        }
    }

    /// The underlays on `level` under it in the Levels tab: a switch with the file's name, and a
    /// cross; `None` when it has none.
    pub fn underlay_rows(&self, level: &str, p: Palette, _l: Language) -> Option<Element<'static, Message>> {
        let mut rows = Column::new().spacing(1);
        let mut any = false;
        for (i, u) in self.underlays.iter().enumerate().filter(|(_, u)| u.level == level) {
            any = true;
            let shown = u.shown;
            let name = button(text(u.name.clone()).size(11).color(if shown { p.text } else { p.text_muted }))
                .padding([2, 6])
                .width(Fill)
                .style(move |_, s| p.ribbon_button(shown, s))
                .on_press(Message::ToggleUnderlay(i));
            let close = svg(svg::Handle::from_memory(openaec_ui::icons::Icon::Close.bytes()))
                .width(11)
                .height(11)
                .style(move |_, _| svg::Style { color: Some(p.text_secondary) });
            let remove = button(close).padding(3).style(move |_, s| p.row_button(s)).on_press(Message::RemoveUnderlay(i));
            // a PDF is laid at a scale: a click takes the next
            let scale = crate::underlay::is_pdf(&u.name).then(|| {
                button(text(format!("1:{}", u.scale)).size(10).color(p.text_secondary)).padding([2, 4]).style(move |_, s| p.row_button(s)).on_press(Message::UnderlayScale(i))
            });
            rows = rows.push(row![name].push(scale).push(remove).spacing(4).align_y(Center));
        }
        any.then(|| container(rows).padding(iced::Padding { top: 0.0, right: 8.0, bottom: 2.0, left: 20.0 }).width(Fill).into())
    }
}

/// Asks for a drawing (the native dialog), then reads it on a worker thread; nothing when the
/// dialog is cancelled.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pick_and_read(level: Arc<str>, folder: Option<std::path::PathBuf>) -> Task<Message> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Underlay").add_filter("DWG, DXF, IFCCAD, PDF", &["dwg", "dxf", "ifccad", "ifcx", "pdf"]);
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    Task::perform(
        async move {
            let file = dialog.pick_file().await?;
            let (name, path) = (file.file_name(), file.path().to_path_buf());
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            let reading = name.clone();
            std::thread::spawn(move || {
                let read = std::fs::read(&path).map_err(|e| format!("{reading}: {e}")).and_then(|bytes| crate::underlay::read(&reading, &bytes));
                let _ = tx.send(read);
            });
            let read = rx.await.unwrap_or_else(|_| Err("reading stopped".to_string()));
            Some(Message::UnderlayRead(level, name, read))
        },
        std::convert::identity,
    )
    .and_then(Task::done)
}

/// In the browser: the browser's file picker, which hands over the bytes, read on the page.
#[cfg(target_arch = "wasm32")]
pub(crate) fn pick_and_read(level: Arc<str>, _folder: Option<std::path::PathBuf>) -> Task<Message> {
    let dialog = rfd::AsyncFileDialog::new().set_title("Underlay").add_filter("DWG, DXF, IFCCAD, PDF", &["dwg", "dxf", "ifccad", "ifcx", "pdf"]);
    Task::perform(
        async move {
            let file = dialog.pick_file().await?;
            let name = file.file_name();
            let bytes = file.read().await;
            crate::ui::host_io::next_frame().await;
            let read = crate::underlay::read(&name, &bytes);
            Some(Message::UnderlayRead(level, name, read))
        },
        std::convert::identity,
    )
    .and_then(Task::done)
}
