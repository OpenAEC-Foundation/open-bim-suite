//! Sheets (Revit, beta): the explorer group, the document tabs and the sheet drawn in the
//! workspace: the paper, the title block's frame and the placed views with their title, scale and
//! detail number. A click on a view shows it in 3D.

use crate::app::{group_header, App, Message};
use crate::document::{Dimension, DimensionStyle, Note, Tick};
use crate::drawing::Cut;
use crate::model::{Model, Sheet, SheetRect};
use std::sync::Arc;
use crate::pen::{Line, Pen};
use crate::theme::Palette;
use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::{canvas as canvas_widget, container, text, Column};
use iced::{Color, Element, Fill, Point, Rectangle, Size, Task, Vector};
use openaec_ui::Language;
use serde_json::{json, Value};

/// Margin around the sheet in the workspace (logical pixels).
pub const MARGIN: f32 = 24.0;
/// The smallest letters worth drawing (logical pixels).
pub const SMALLEST: f32 = 1.5;
/// The letters of a view's title on the sheet, and of the scale under it (metres on paper).
pub const TITLE: f32 = 0.0035;
pub(crate) const TITLE_SCALE: f32 = 0.0025;

impl App {
    /// The sheets of the model.
    pub fn sheets(&self) -> &[Sheet] {
        self.model.as_ref().map_or(&[], |m| &m.project.sheets)
    }

    /// Opens a sheet in its own tab, or shows its tab when it is open.
    pub fn open_sheet(&mut self, i: usize) -> Task<Message> {
        if !self.open_sheets.contains(&i) {
            self.open_sheets.push(i);
        }
        self.show_sheet(Some(i))
    }

    /// Shows a sheet's tab (`None`: the 3D view, or the schedule that was shown).
    pub fn show_sheet(&mut self, i: Option<usize>) -> Task<Message> {
        self.active_sheet = i;
        if i.is_some() {
            self.active_schedule = None;
            self.ifc.shown = false;
            self.docs.shown = false;
            self.active_doc_sheet = None; self.booklet.shown = false;
            self.active_draft = None;
        }
        // the plans and sections on it are cut once, to be drawn in their viewports
        let views: Vec<String> = i.and_then(|i| self.sheets().get(i)).into_iter().flat_map(|s| s.viewports.iter().filter_map(|v| v.drawing.clone())).collect();
        // in the window on worker threads, these first: the drawing shows its views as they come
        let ahead = if self.background_cuts {
            self.cut_first(views)
        } else {
            for view in views {
                self.cut_view(&view);
            }
            Task::none()
        };
        // the 3D views on it, in hidden lines
        let threes: Vec<usize> = i.and_then(|i| self.sheets().get(i)).into_iter().flat_map(|s| s.viewports.iter().filter(|v| v.drawing.is_none() && v.draft.is_none()).filter_map(|v| v.view)).collect();
        for view in threes {
            self.cut_view_3d(view);
        }
        ahead
    }

    /// Draws a 3D view of the file in hidden lines when it is not drawn yet: looked at along its
    /// camera's direction, within its section box. A view in perspective is left as its frame.
    pub(crate) fn cut_view_3d(&mut self, view: usize) {
        let Some(model) = self.model.clone() else { return };
        let key = view3d_key(view);
        let Some(saved) = model.views.get(view).filter(|v| v.kind == crate::model::ViewKind::ThreeD) else { return };
        let Some(camera) = saved.camera.as_ref().filter(|c| !c.perspective) else { return };
        if self.cuts.contains_key(&key) {
            return;
        }
        let layers: Vec<_> = (0..model.layers.len()).map(|i| self.model_on(i)).collect();
        // what the view leaves out, by the unit of a triangle's first vertex
        let mut units: Vec<bool> = Vec::new();
        if let (Some(off), Some(index)) = (model.project.switched_off.get(&key), self.explode_index.as_deref()) {
            units.resize(index.len(), false);
            for unit in 1..index.len() {
                if matches!(index.owner(unit), Some(crate::explode::UnitOwner::Element(id)) if off.contains(&id)) {
                    units[unit] = true;
                }
            }
        }
        let index = self.explode_index.clone().filter(|_| units.iter().any(|u| *u));
        let hidden = |l: usize, v: u32| index.as_ref().is_some_and(|ix| units.get(ix.unit(l, v)).copied().unwrap_or(false));
        let shown = crate::drawing::Shown { layers: &layers, hidden: &hidden, ..crate::drawing::Shown::all() };
        let mut cut = crate::drawing::view_at(&model, shown, camera.forward, saved.clip.as_ref());
        cut.stamp = crate::drawing::Stamp::new();
        self.cuts.insert(key, Arc::new(cut));
    }

    /// Closes a sheet's tab; when it was shown, the sheet before it (or the 3D view) shows.
    pub fn close_sheet(&mut self, i: usize) -> Task<Message> {
        let Some(k) = self.open_sheets.iter().position(|&s| s == i) else { return Task::none() };
        self.open_sheets.remove(k);
        if self.active_sheet != Some(i) {
            return Task::none();
        }
        let next = k.checked_sub(1).or((!self.open_sheets.is_empty()).then_some(0)).map(|k| self.open_sheets[k]);
        self.show_sheet(next)
    }

    /// A view on a sheet clicked: the 3D view shows it.
    pub fn sheet_view(&mut self, view: usize) -> Task<Message> {
        self.active_sheet = None; self.active_draft = None;
        self.apply_view(view);
        Task::none()
    }

    /// The explorer group of the sheets, by number (Revit's "Sheets").
    pub fn sheets_group<'a>(&self, p: Palette, l: Language, query: &str, of: std::ops::Range<usize>, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let sheets = self.sheets();
        let of = of.start.min(sheets.len())..of.end.min(sheets.len());
        if of.is_empty() {
            return body;
        }
        let shown: Vec<usize> = of.filter(|&i| query.is_empty() || sheets[i].title.to_lowercase().contains(query)).collect();
        let open = self.explorer_open[4] || !query.is_empty();
        body = body.push(group_header(p, l.text("Tekenbladen", "Sheets"), Some("beta"), shown.len(), open, Message::ToggleExplorer(4)));
        if !open {
            return body;
        }
        for i in shown {
            // sheets without placed views are faint
            body = body.push(crate::app::explorer_entry(p, &sheets[i].title, self.active_sheet == Some(i), sheets[i].viewports.is_empty(), Message::OpenSheet(i)));
        }
        body
    }

    /// The shown sheet, drawn to fit the workspace.
    pub fn sheet_view_element(&self, p: Palette, l: Language, sheet: &Sheet) -> Element<'_, Message> {
        let empty = l.text("Geen geplaatste views", "No placed views").to_string();
        let (Some(model), Some(index)) = (self.model.clone(), self.active_sheet) else {
            return container(text(empty).size(p.look.text.panel_heading).color(p.text_muted)).center(Fill).style(move |_| p.panel()).into();
        };
        // what each viewport shows: a legend or drafting view, or a view of the document
        let placed = sheet
            .viewports
            .iter()
            .map(|v| match (v.draft, v.drawing.as_deref().and_then(|path| Some((path, self.document.view_marks(path)?)))) {
                (Some(k), _) => Placed::Draft(k),
                (None, Some((path, (_, crop)))) => Placed::View {
                    cut: self.cuts.get(path).cloned(),
                    crop,
                    dimensions: self.document.view_dimensions(path).to_vec(),
                    notes: self.document.view_notes(path).unwrap_or(&[]).iter().chain(self.document.view_tags(path)).cloned().collect(),
                    lines: self.document.view_lines(path).iter().chain(self.document.view_symbols(path)).copied().collect(),
                    fills: self.document.view_fills(path).cloned().collect(),
                },
                // a 3D view: its hidden lines, once they are made, within its crop where it has
                // one: the viewport's box, measured from the point of the drawing at its position
                (None, None) => match v.view.and_then(|i| self.cuts.get(&view3d_key(i))) {
                    Some(cut) => {
                        Placed::View { cut: Some(cut.clone()), crop: box_crop(v), dimensions: Vec::new(), notes: Vec::new(), lines: Vec::new(), fills: Vec::new() }
                    }
                    None => Placed::Frame,
                },
            })
            .collect();
        // the schedules on it, with what the computed ones add to what the file stores
        let tables = sheet.tables.iter().map(|t| t.filled(self.schedules.iter().find(|s| s.name == t.schedule))).collect();
        let schedule_indices = sheet.tables.iter().map(|t| self.schedules.iter().position(|s| s.name == t.schedule)).collect();
        let drawing = SheetDrawing { model, sheet: index, placed, tables, schedule_indices, styles: self.document.dimension_styles().to_vec(), palette: p, empty };
        // its lines and faces in a layer kept while it moves, under the canvas of its texts
        let drawing = std::rc::Rc::new(drawing);
        let under = { let drawing = drawing.clone(); move |state: &DrawingState| SheetUnder { drawing: drawing.clone(), zoom: state.zoom, pan: state.pan } };
        container(crate::clip::clip(crate::kept_canvas::over(under, canvas_widget(SheetTop(drawing)).width(Fill).height(Fill)))).width(Fill).height(Fill).style(move |_| p.panel()).into()
    }
}

// ---- remote control ----

impl App {
    /// Remote `list_sheets`: every sheet with its number, name and placed views.
    pub fn sheets_json(&self) -> Result<Value, String> {
        self.model.as_ref().ok_or("no model is open: call open_file first")?;
        let list: Vec<Value> = self
            .sheets()
            .iter()
            .enumerate()
            .map(|(i, s)| {
                json!({
                    "index": i,
                    "number": s.number,
                    "name": s.name,
                    "views": s.viewports.iter().map(|v| v.title.clone()).collect::<Vec<_>>(),
                    "shown": self.active_sheet == Some(i),
                })
            })
            .collect();
        Ok(json!({ "count": list.len(), "sheets": list }))
    }

    /// Remote `get_sheet`: a sheet's paper and placed views (sheet millimetres, x right, y up;
    /// `view` is the index for apply_view); with `show`, it opens in its document tab.
    pub fn remote_sheet(&mut self, a: &Value) -> (Result<Value, String>, Task<Message>) {
        let i = match self.find_sheet(a.get("sheet")) {
            Ok(i) => i,
            Err(e) => return (Err(e), Task::none()),
        };
        let s = &self.sheets()[i];
        let mm = |r: &SheetRect| json!({ "min": r.min.map(|v| (v * 1000.0).round()), "max": r.max.map(|v| (v * 1000.0).round()) });
        let answer = json!({
            "index": i,
            "number": s.number,
            "name": s.name,
            "paper_mm": s.paper.as_ref().map(mm),
            "views": s.viewports.iter().map(|v| json!({
                "title": v.title,
                "view": v.view,
                "detail_number": v.detail,
                "scale": v.scale,
                "box_mm": mm(&v.rect),
                "box_estimated": v.estimated,
            })).collect::<Vec<_>>(),
            "note": "beta: the boxes of the placed views and the paper; the drawing itself (lines, text, title block) is not read yet",
        });
        let show = a.get("show").and_then(Value::as_bool).unwrap_or(false);
        (Ok(answer), if show { self.open_sheet(i) } else { Task::none() })
    }

    /// A sheet by index, number or name (exact, else the first containing it, ignoring case).
    pub(crate) fn find_sheet(&self, spec: Option<&Value>) -> Result<usize, String> {
        self.model.as_ref().ok_or("no model is open: call open_file first")?;
        let spec = spec.ok_or("sheet (index, number or name) is required")?;
        let sheets = self.sheets();
        if let Some(i) = spec.as_u64() {
            return (i < sheets.len() as u64).then_some(i as usize).ok_or(format!("no sheet {i}"));
        }
        let want = spec.as_str().ok_or("sheet must be an index, a number or a name")?.to_lowercase();
        let exact = |s: &Sheet| [&s.number, &s.name, &s.title].iter().any(|t| t.to_lowercase() == want);
        sheets
            .iter()
            .position(exact)
            .or_else(|| sheets.iter().position(|s| s.title.to_lowercase().contains(&want)))
            .ok_or(format!("no sheet '{want}'"))
    }
}

use crate::model::view3d_key;

/// What a placed view shows on its sheet.
pub enum Placed {
    /// Its frame only: a view the viewer cannot draw.
    Frame,
    /// A legend or drafting view of the model.
    Draft(usize),
    /// A plan, section or elevation of the document: what it cuts and sees, its dimensions, texts
    /// and the lines of its tags, the regions it fills in one colour, and what it shows of its
    /// drawing (lower left, upper right).
    View { cut: Option<Arc<Cut>>, crop: Option<([f64; 2], [f64; 2])>, dimensions: Vec<Dimension>, notes: Vec<Note>, lines: Vec<[[f64; 2]; 2]>, fills: Vec<crate::document::Fill> },
}

/// A sheet on a canvas.
pub struct SheetDrawing {
    pub model: Arc<Model>,
    pub sheet: usize,
    /// What each of its viewports shows.
    pub placed: Vec<Placed>,
    /// The schedules placed on it.
    pub tables: Vec<crate::model::SheetTable>,
    pub schedule_indices: Vec<Option<usize>>,
    /// The document's dimension styles: a dimension names one by its place.
    pub styles: Vec<DimensionStyle>,
    pub palette: Palette,
    pub empty: String,
}

/// The mapping from sheet metres to canvas pixels.
pub struct Fit {
    pub scale: f32,
    pub origin: Point,
    pub top: f32,
}

/// The hovered viewport, and how the pointer moved the sheet: zoomed in by `zoom` about the fit,
/// moved by `pan`.
pub struct DrawingState {
    pub hover: Option<usize>,
    pub zoom: f32,
    pub pan: Vector,
    /// Where a drag started, the pan then and whether the pointer has moved since.
    pub drag: Option<(Point, Vector, bool)>,
}

impl Default for DrawingState {
    fn default() -> Self {
        Self { hover: None, zoom: 1.0, pan: Vector::ZERO, drag: None }
    }
}

impl SheetDrawing {
    pub fn sheet(&self) -> Option<&Sheet> {
        self.model.project.sheets.get(self.sheet)
    }

    /// Sheet metres to canvas pixels: the sheet's extent centred, y up, then zoomed and moved as
    /// `state` says.
    pub fn fit(&self, state: &DrawingState, size: Size) -> Option<Fit> {
        let e = self.sheet()?.extent()?;
        let (w, h) = (e.max[0] - e.min[0], e.max[1] - e.min[1]);
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let fitted = ((size.width - 2.0 * MARGIN) / w).min((size.height - 2.0 * MARGIN) / h).max(1e-3);
        let scale = fitted * state.zoom;
        // the middle of the sheet, at the middle of the canvas moved by the pan
        let (cx, cy) = ((e.min[0] + e.max[0]) / 2.0, (e.min[1] + e.max[1]) / 2.0);
        let origin = Point::new(size.width / 2.0 + state.pan.x - cx * scale, 0.0);
        let top = size.height / 2.0 + state.pan.y + cy * scale;
        Some(Fit { scale, origin, top })
    }

    /// The viewport under a canvas point, the topmost (last placed) first.
    pub fn viewport_at(&self, state: &DrawingState, size: Size, at: Point) -> Option<usize> {
        let fit = self.fit(state, size)?;
        let sheet = [(at.x - fit.origin.x) / fit.scale, (fit.top - at.y) / fit.scale];
        self.sheet()?.viewports.iter().rposition(|v| v.view.is_some() && v.rect.contains(sheet))
    }
}

impl Fit {
    pub fn point(&self, p: [f32; 2]) -> Point {
        Point::new(self.origin.x + p[0] * self.scale, self.top - p[1] * self.scale)
    }

    pub fn rect(&self, r: &SheetRect) -> (Point, Size) {
        let a = self.point([r.min[0], r.max[1]]);
        (a, Size::new((r.max[0] - r.min[0]) * self.scale, (r.max[1] - r.min[1]) * self.scale))
    }
}

/// A text of a drawing on the canvas: `on` places its points, `scale` is what a metre of the
/// drawing is on screen. Left out when its letters are too small to see or it lies off the canvas.
/// An outline cut to the box `lo`..`hi` (Sutherland-Hodgman): what of the region lies in it.
pub(crate) fn clip_outline(outline: &[[f64; 2]], lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
    let mut out = outline.to_vec();
    // each side of the box in turn: the axis, the bound, and whether inside is above it
    for (k, bound, above) in [(0, lo[0], true), (0, hi[0], false), (1, lo[1], true), (1, hi[1], false)] {
        let inside = |p: &[f64; 2]| if above { p[k] >= bound } else { p[k] <= bound };
        let points = std::mem::take(&mut out);
        for (i, p) in points.iter().enumerate() {
            let q = points[(i + 1) % points.len()];
            if inside(p) {
                out.push(*p);
            }
            if inside(p) != inside(&q) {
                let t = (bound - p[k]) / (q[k] - p[k]);
                out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

pub(crate) fn draw_text(frame: &mut Frame, t: &crate::model::DraftText, on: &dyn Fn([f32; 2]) -> Point, scale: f32, color: Color, canvas: Size) {
    let size = t.size * scale;
    let x = [t.at[0], t.at[0] + t.width / 2.0, t.at[0] + t.width][t.align.min(2) as usize];
    let (top, foot) = (on([x, t.at[1] + t.height]), on([x, t.at[1]]));
    let reach = size * 60.0;
    if size < SMALLEST || top.x < -reach || top.x > canvas.width + reach || top.y < -reach || top.y > canvas.height + reach {
        return;
    }
    let text = |position: Point| canvas::Text {
        content: t.text.clone(),
        position,
        align_x: [alignment::Horizontal::Left, alignment::Horizontal::Center, alignment::Horizontal::Right][t.align.min(2) as usize].into(),
        align_y: alignment::Vertical::Top,
        size: crate::kept_canvas::text_size(size),
        line_height: iced::widget::text::LineHeight::Relative(1.3),
        color,
        font: openaec_ui::fonts::MEDIUM,
        ..canvas::Text::default()
    };
    if t.angle == 0.0 {
        t.face.fill(frame, text(top));
    } else {
        // turned about the foot of its box, under where its lines start
        frame.with_save(|frame| {
            frame.translate(Vector::new(foot.x, foot.y));
            frame.rotate(-t.angle);
            t.face.fill(frame, text(Point::new(0.0, -(foot.y - top.y).abs())));
        });
    }
}

/// The sheet's canvas as its tab shows it, over its [`SheetUnder`].
struct SheetTop(std::rc::Rc<SheetDrawing>);

impl canvas::Program<Message> for SheetTop {
    type State = DrawingState;

    fn update(&self, state: &mut DrawingState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        self.0.update(state, event, bounds, cursor)
    }
    fn draw(&self, state: &DrawingState, renderer: &iced::Renderer, theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        self.0.draw(state, renderer, theme, bounds, cursor)
    }
    fn mouse_interaction(&self, state: &DrawingState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        self.0.mouse_interaction(state, bounds, cursor)
    }
}

/// The paper of a sheet, and the lines and faces on it: what takes time to draw. Kept while the
/// sheet is moved or zoomed.
struct SheetUnder {
    drawing: std::rc::Rc<SheetDrawing>,
    zoom: f32,
    pan: Vector,
}

impl SheetUnder {
    fn fit(&self, size: Size) -> Option<Fit> {
        self.drawing.fit(&DrawingState { zoom: self.zoom, pan: self.pan, ..DrawingState::default() }, size)
    }
}

impl crate::kept_canvas::Drawing for SheetUnder {
    fn name(&self) -> &'static str {
        "SheetUnder"
    }

    fn key(&self, _size: Size) -> u64 {
        use std::hash::{Hash, Hasher};
        let d = &self.drawing;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (Arc::as_ptr(&d.model) as usize, d.sheet, d.palette.dark, d.placed.len(), d.tables.len(), crate::pen::is_thin()).hash(&mut hasher);
        for p in &d.placed {
            match p {
                Placed::Frame => 0.hash(&mut hasher),
                Placed::Draft(k) => (1, k).hash(&mut hasher),
                Placed::View { cut, crop, lines, fills, .. } => {
                    (cut.as_ref().map(|c| c.stamp.0), fills.len(), lines.len()).hash(&mut hasher);
                    crop.iter().flat_map(|(lo, hi)| [lo, hi]).chain(lines.iter().flatten()).flatten().for_each(|v| v.to_bits().hash(&mut hasher));
                    fills.iter().for_each(|f| {
                        f.color.hash(&mut hasher);
                        f.loops.iter().flatten().flatten().for_each(|v| v.to_bits().hash(&mut hasher));
                    });
                }
            }
        }
        for t in &d.tables {
            t.columns.iter().chain(&t.origin).chain(t.rows.iter().map(|r| &r.height)).for_each(|v| v.to_bits().hash(&mut hasher));
        }
        hasher.finish()
    }

    fn lie(&self, size: Size) -> Option<[f32; 3]> {
        // a sheet with nothing on it says so on its canvas
        Some(self.fit(size).map_or([1.0, 0.0, 0.0], |fit| [fit.scale, fit.origin.x, fit.top]))
    }

    fn draw(&self, pen: &mut dyn Pen, size: Size) {
        if let Some(fit) = self.fit(size) {
            self.drawing.draw_under(pen, &fit);
        }
    }
}

/// How thin a line with a width of its own is drawn on screen at least (pixels).
const THINNEST: f32 = 0.6;

/// The pieces a placed view shows in: each its part of the drawing, how far it is moved, and
/// whether the crop is split. A crop split in pieces has parts of the view left out and the
/// pieces moved together (`SheetViewport::split`); any other is one piece.
fn pieces(v: &crate::model::SheetViewport, crop: Option<([f64; 2], [f64; 2])>) -> Vec<(Option<([f64; 2], [f64; 2])>, [f64; 2], bool)> {
    match (&v.split, crop) {
        (Some(split), Some((lo, hi))) => split
            .pieces
            .iter()
            .map(|p| {
                let k = usize::from(split.axis.min(1));
                let (mut low, mut high, mut shift) = (lo, hi, [0.0; 2]);
                let span = hi[k] - lo[k];
                (low[k], high[k], shift[k]) = (lo[k] + p[0] * span, lo[k] + p[1] * span, p[2]);
                (Some((low, high)), shift, true)
            })
            .collect(),
        _ => vec![(crop, [0.0, 0.0], false)],
    }
}

/// What the box of a viewport shows of its view's own drawing, measured from the point of the
/// drawing at its position; for a view that is turned on the sheet the box round that.
fn box_crop(v: &crate::model::SheetViewport) -> Option<([f64; 2], [f64; 2])> {
    let at = v.anchor.filter(|_| !v.estimated && v.ratio > 0.0)?;
    let [cx, cy] = v.turn;
    let corners = [[v.rect.min[0], v.rect.min[1]], [v.rect.max[0], v.rect.min[1]], v.rect.max, [v.rect.min[0], v.rect.max[1]]].map(|p| {
        let [x, y] = [0, 1].map(|k| f64::from((p[k] - v.origin[k]) / v.ratio));
        [at[0] + x * cx - y * cy, at[1] + x * cy + y * cx]
    });
    let of = |pick: fn(f64, f64) -> f64| [0, 1].map(|k| corners.iter().map(|c| c[k]).reduce(pick).unwrap_or_default());
    Some((of(f64::min), of(f64::max)))
}

/// Where a placed view's drawing lies on the canvas: its own origin where the viewport has it,
/// else its crop in the viewport's box, else the middle of what it cuts in the middle of that;
/// along the view's own axes, so a turned view lies turned on the sheet.
fn laid<'a>(v: &'a crate::model::SheetViewport, cut: Option<&Cut>, crop: Option<([f64; 2], [f64; 2])>, fit: &'a Fit) -> Option<impl Fn([f64; 2]) -> Point + use<'a>> {
    let extent = cut.and_then(|c| c.extent).map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
    let (from, to) = match (v.anchor, crop, extent) {
        (Some(anchor), ..) => (anchor, v.origin),
        (None, Some((lo, _)), _) => (lo, v.rect.min),
        (None, None, Some((lo, hi))) => ([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], v.rect.center()),
        (None, None, None) => return None,
    };
    let (ratio, [cx, cy]) = (f64::from(v.ratio), v.turn);
    Some(move |q: [f64; 2]| {
        let (dx, dy) = (q[0] - from[0], q[1] - from[1]);
        fit.point([to[0] + ((dx * cx + dy * cy) * ratio) as f32, to[1] + ((dy * cx - dx * cy) * ratio) as f32])
    })
}

impl SheetDrawing {
    /// See [`SheetUnder`].
    fn draw_under(&self, pen: &mut dyn Pen, fit: &Fit) {
        let p = self.palette;
        let Some(sheet) = self.sheet() else { return };
        let (paper, ink) = (self.paper(), p.text);
        let rgb = |c: [u8; 3]| Color::from_rgb8(c[0], c[1], c[2]);
        if let Some(r) = &sheet.paper {
            let (at, size) = fit.rect(r);
            let end = Point::new(at.x + size.width, at.y + size.height);
            pen.plane(Point::new(at.x + 3.0, at.y + 3.0), Point::new(end.x + 3.0, end.y + 3.0), Color { a: 0.12, ..Color::BLACK });
            pen.plane(at, end, paper);
        }
        // the regions of the title block filled in one colour, under its lines; one without a
        // colour of its own masks what lies under it: the paper shows
        for f in &sheet.fills {
            let loops: Vec<Vec<Point>> = f.loops.iter().map(|l| l.iter().map(|q| fit.point(*q)).collect()).collect();
            pen.area(&loops, if f.color == [0, 0, 0] { paper } else { rgb(f.color) });
        }
        // the title block's lines, each in its own colour where it has one; a line count that
        // does not match gives them all the ink. A width of its own is that on the paper
        let own = |k: usize| if sheet.line_colors.len() == sheet.lines.len() { sheet.line_colors[k].filter(|c| *c != [0, 0, 0]) } else { None };
        for (k, l) in sheet.lines.iter().enumerate() {
            pen.lines(&mut std::iter::once((fit.point(l[0]), fit.point(l[1]))), Line::plain(own(k).map_or(ink, rgb), sheet.line_width(k).map_or(0.9, |w| (w * fit.scale).max(THINNEST))));
        }
        for (i, v) in sheet.viewports.iter().enumerate() {
            match self.placed.get(i) {
                Some(Placed::Draft(k)) => {
                    let Some(d) = self.model.project.drafts.get(*k) else { continue };
                    // a drawing's point on the sheet: its origin where the viewport has it
                    let on = |q: [f32; 2]| fit.point([v.origin[0] + q[0] * v.ratio, v.origin[1] + q[1] * v.ratio]);
                    // the regions filled in one colour, under the lines: black is the ink of the sheet
                    let shade = |c: [u8; 3]| if c == [0, 0, 0] { ink } else { rgb(c) };
                    for f in &d.fills {
                        let loops: Vec<Vec<Point>> = f.loops.iter().map(|l| l.iter().map(|q| on(*q)).collect()).collect();
                        pen.area(&loops, if f.color == [0, 0, 0] { paper } else { shade(f.color) });
                    }
                    // the lines, those with a colour of their own in it and over the others
                    let own = |k: usize| d.line_colors.get(k).copied().flatten();
                    pen.lines(&mut d.lines.iter().enumerate().filter(|(k, _)| own(*k).is_none()).map(|(_, l)| (on(l.a), on(l.b))), Line::plain(ink, 0.8));
                    for (k, l) in d.lines.iter().enumerate() {
                        if let Some(c) = own(k) {
                            pen.lines(&mut std::iter::once((on(l.a), on(l.b))), Line::plain(shade(c), 0.8));
                        }
                    }
                }
                Some(Placed::View { cut, crop, lines, fills, .. }) => {
                    let Some(whole) = laid(v, cut.as_deref(), *crop, fit) else { continue };
                    let frame: Option<Vec<[f64; 2]>> = v.outline.as_ref().map(|o| o.iter().map(|p| fit.point(*p)).map(|p| [f64::from(p.x), f64::from(p.y)]).collect());
                    for (crop, shift, split) in pieces(v, *crop) {
                        let on = |q: [f64; 2]| whole([q[0] + shift[0], q[1] + shift[1]]);
                        let draw = |pen: &mut dyn Pen, segments: &[[[f32; 2]; 2]], color: Color, width: f32| {
                            let lines = segments.iter().filter_map(|[a, z]| {
                                let (a, z) = (a.map(f64::from), z.map(f64::from));
                                let (a, z) = match crop {
                                    Some((lo, hi)) => crate::drawing2d::clip(a, z, lo, hi)?,
                                    None => (a, z),
                                };
                                Some((on(a), on(z)))
                            });
                            let Some(frame) = &frame else { return pen.lines(&mut { lines }, Line::plain(color, width)) };
                            // within an outline that is no box
                            let mut lines = lines.flat_map(|(a, z)| bim_core::within::line(frame, [a.x.into(), a.y.into()], [z.x.into(), z.y.into()]))
                                .map(|[a, z]| (Point::new(a[0] as f32, a[1] as f32), Point::new(z[0] as f32, z[1] as f32)));
                            pen.lines(&mut lines, Line::plain(color, width));
                        };
                        if let Some(cut) = cut {
                            // the cut faces in their hatch, then what is seen beyond the cut, thin
                            // and grey, then the cut itself
                            let per_metre = v.ratio * fit.scale;
                            let grey = Color { a: 0.55, ..ink };
                            crate::app::hatch::draw_fills(pen, cut, crop, &|q| Some(on(q)), per_metre, 0.0, None);
                            draw(pen, &cut.below, grey, 0.5);
                            draw(pen, &cut.segments, ink, 1.1);
                            crate::app::hatch::draw_rounds(pen, cut, crop, &|q| Some(on(q)), per_metre, 1.1, ink);
                            // the lines the view's filters give a pen of their own
                            for inked in &cut.inked {
                                let (plain, width) = if inked.cut { (ink, 1.1) } else { (grey, 0.5) };
                                draw(pen, &inked.lines, inked.ink.color.map_or(plain, rgb), inked.ink.wide(width, inked.cut));
                            }
                        }
                        // the regions the view fills in one colour, under its own lines (black is
                        // the ink of the sheet), cut to its crop: a masking region that reaches
                        // past it still covers what lies under it within
                        for f in fills {
                            let loops: Vec<Vec<Point>> = f.loops.iter().map(|l| match crop {
                                Some((lo, hi)) => clip_outline(l, lo, hi),
                                None => l.clone(),
                            }).map(|l| l.into_iter().map(on).collect()).collect();
                            pen.area(&loops, if f.color == [0, 0, 0] { ink } else { rgb(f.color) });
                        }
                        // the lines of its dimensions and tags reach past its crop, as its texts do;
                        // its detail lines are cut to it where they are read
                        pen.lines(&mut lines.iter().filter(|l| shows(crop, split, [(l[0][0] + l[1][0]) / 2.0, (l[0][1] + l[1][1]) / 2.0])).map(|l| (on(l[0]), on(l[1]))), Line::plain(ink, 0.7));
                    }
                }
                _ => {}
            }
        }
    }

    fn paper(&self) -> Color {
        if self.palette.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE }
    }
}

/// Whether a piece of a view shows an annotation that stands at `q`: of a split view only the
/// piece it is in does.
fn shows(crop: Option<([f64; 2], [f64; 2])>, split: bool, q: [f64; 2]) -> bool {
    !split || crop.is_some_and(|(lo, hi)| (0..2).all(|k| q[k] >= lo[k] && q[k] <= hi[k]))
}

impl canvas::Program<Message> for SheetDrawing {
    type State = DrawingState;

    fn update(&self, state: &mut DrawingState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let p = cursor.position_in(bounds)?;
                let steps = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 50.0,
                };
                let zoom = (state.zoom * 1.2f32.powf(steps).clamp(0.2, 5.0)).clamp(0.2, 400.0);
                // the point under the pointer stays under it
                let factor = zoom / state.zoom;
                let centre = Point::new(bounds.width / 2.0, bounds.height / 2.0);
                let from = Vector::new(p.x - centre.x - state.pan.x, p.y - centre.y - state.pan.y);
                state.pan = Vector::new(p.x - centre.x - from.x * factor, p.y - centre.y - from.y * factor);
                state.zoom = zoom;
                Some(canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left | mouse::Button::Middle)) => {
                let p = cursor.position_in(bounds)?;
                state.drag = Some((p, state.pan, false));
                Some(canvas::Action::capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let p = cursor.position_in(bounds);
                if let (Some((from, pan, moved)), Some(p)) = (state.drag.as_mut(), p) {
                    if *moved || from.distance(p) > 4.0 {
                        *moved = true;
                        state.pan = Vector::new(pan.x + p.x - from.x, pan.y + p.y - from.y);
                        return Some(canvas::Action::request_redraw());
                    }
                    return None;
                }
                let hover = p.and_then(|p| self.viewport_at(state, bounds.size(), p));
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(button @ (mouse::Button::Left | mouse::Button::Middle))) => {
                let (_, _, moved) = state.drag.take()?;
                // a click, not a drag: the view under it shows in 3D
                if moved || *button != mouse::Button::Left {
                    return None;
                }
                let p = cursor.position_in(bounds)?;
                let fit = self.fit(state,bounds.size())?;
                let point = [(p.x-fit.origin.x)/fit.scale,(fit.top-p.y)/fit.scale];
                if let Some(k)=self.tables.iter().rposition(|t| t.rect().contains(point)) {
                    let index = self.schedule_indices.get(k).copied().flatten()?;
                    return Some(canvas::Action::publish(Message::OpenSchedule(index)).and_capture());
                }
                let i = self.viewport_at(state,bounds.size(),p)?;
                let view = self.sheet()?.viewports[i].view?;
                Some(canvas::Action::publish(Message::SheetView(view)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &DrawingState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("SheetDrawing");
        let p = self.palette;
        let mut frame = Frame::new(renderer, bounds.size());
        let label = |frame: &mut Frame, content: String, position: Point, size: f32, color: Color, align: alignment::Horizontal, vertical: alignment::Vertical| {
            crate::typeface::fill_text(frame, canvas::Text {
                content,
                position,
                align_x: align.into(),
                align_y: vertical,
                size: crate::kept_canvas::text_size(size),
                line_height: iced::widget::text::LineHeight::Relative(1.3),
                color,
                font: openaec_ui::fonts::MEDIUM,
                ..canvas::Text::default()
            });
        };
        let (Some(sheet), Some(fit)) = (self.sheet(), self.fit(state, bounds.size())) else {
            let centre = Point::new(bounds.width / 2.0, bounds.height / 2.0);
            label(&mut frame, self.empty.clone(), centre, 13.0, p.text_muted, alignment::Horizontal::Center, alignment::Vertical::Bottom);
            return vec![frame.into_geometry()];
        };
        let (paper, ink) = (self.paper(), p.text);
        let faint = Color { a: 0.35, ..p.text_secondary };
        // what lies outside the canvas is not worth its lines
        let seen = |a: Point, b: Point| a.x.max(b.x) >= 0.0 && a.x.min(b.x) <= bounds.width && a.y.max(b.y) >= 0.0 && a.y.min(b.y) <= bounds.height;

        // round the paper, the title block's usual 10 mm frame (20 mm on the binding side)
        if let Some(r) = &sheet.paper {
            let (at, size) = fit.rect(r);
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(faint).with_width(1.0));
            let inner = SheetRect { min: [r.min[0] + 0.02, r.min[1] + 0.01], max: [r.max[0] - 0.01, r.max[1] - 0.01] };
            // a sheet without a title block of its own gets a frame and its name
            if sheet.lines.is_empty() {
                let (at, size) = fit.rect(&inner);
                frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(ink).with_width(1.4));
                let title = Point::new(at.x + size.width - 6.0, at.y + size.height - 6.0);
                label(&mut frame, sheet.title.clone(), title, 14.0, ink, alignment::Horizontal::Right, alignment::Vertical::Bottom);
            }
        }
        // the images of the title block
        for i in &sheet.images {
            let (centre, size) = (fit.point(i.center), Size::new(i.size[0] * fit.scale, i.size[1] * fit.scale));
            let at = Point::new(centre.x - size.width / 2.0, centre.y - size.height / 2.0);
            if seen(at, Point::new(at.x + size.width, at.y + size.height)) {
                frame.draw_image(Rectangle::new(at, size), canvas::Image::new(i.image.clone()).rotation(iced::Radians(-i.angle)));
            }
        }
        // a text on a dark region is written in the paper's colour, to stay readable
        let dark = |p: [f32; 2]| {
            sheet.fills.iter().any(|f| {
                let c = if f.color == [0, 0, 0] { [ink.r, ink.g, ink.b] } else { f.color.map(|v| f32::from(v) / 255.0) };
                0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] < 0.4 && bim_core::predicates::in_loops(&f.loops, p)
            })
        };
        for t in &sheet.texts {
            let middle = [t.at[0] + t.width.min(t.size * 4.0) / 2.0, t.at[1] + t.height / 2.0];
            draw_text(&mut frame, t, &|q| fit.point(q), fit.scale, if dark(middle) { paper } else { ink }, bounds.size());
        }
        // the schedules: the borders of their cells and the texts in them
        for table in &self.tables {
            let rect = table.rect();
            if !seen(fit.point(rect.min), fit.point(rect.max)) {
                continue;
            }
            let lefts: Vec<f32> = std::iter::once(0.0).chain(table.columns.iter().scan(0.0, |x, w| { *x += w; Some(*x) })).collect();
            let at = |k: usize| table.origin[0] + lefts[k.min(lefts.len() - 1)];
            let mut top = table.origin[1];
            let mut texts = Vec::new();
            // the images of its cells, each with its cell: left, top, width and height
            let mut images: Vec<(iced::widget::image::Handle, [f32; 4])> = Vec::new();
            let grid = Path::new(|path| {
                for row in &table.rows {
                    let foot = top - row.height;
                    if row.plain {
                        path.rectangle(fit.point([at(0), top]), Size::new((at(usize::MAX) - at(0)) * fit.scale, row.height * fit.scale));
                    }
                    for cell in &row.cells {
                        let (left, right) = if row.title { (at(0), at(usize::MAX)) } else { (at(cell.column as usize), at(cell.column as usize + cell.span.max(1) as usize)) };
                        if !row.plain {
                            path.rectangle(fit.point([left, top]), Size::new((right - left) * fit.scale, row.height * fit.scale));
                        }
                        if let Some(image) = &cell.image {
                            images.push((image.clone(), [left, top, right - left, row.height]));
                            continue;
                        }
                        if cell.text.is_empty() {
                            continue;
                        }
                        // its text, clear of the borders
                        let pad = (cell.size * 0.4).min((right - left) / 4.0);
                        let height = cell.text.lines().count().max(1) as f32 * cell.size * 1.3;
                        let room = (row.height - height).max(0.0);
                        let lift = [room - pad.min(room / 2.0), room / 2.0, pad.min(room / 2.0)][cell.vertical.min(2) as usize];
                        texts.push(crate::model::DraftText { element: 0, at: [left + pad, foot + lift], width: (right - left - 2.0 * pad).max(0.0), height, size: cell.size, align: cell.align, angle: 0.0, text: cell.text.clone(), face: Default::default() });
                    }
                    top = foot;
                }
            });
            // an image fills its cell as far as its own shape allows, clear of the borders
            for (image, [left, top, width, height]) in images {
                let room = (width.min(height) * 0.08).min(0.0006);
                let (w, h) = ((width - 2.0 * room).max(0.0), (height - 2.0 * room).max(0.0));
                let side = w.min(h);
                let at = fit.point([left + (width - side) / 2.0, top - (height - side) / 2.0]);
                frame.draw_image(Rectangle::new(at, Size::new(side * fit.scale, side * fit.scale)), canvas::Image::new(image));
            }
            frame.stroke(&grid, Stroke::default().with_color(ink).with_width(0.7));
            for t in &texts {
                draw_text(&mut frame, t, &|q| fit.point(q), fit.scale, ink, bounds.size());
            }
        }

        // the placed views: what they show, their frame, then the view title under it (number,
        // name, scale)
        for (i, v) in sheet.viewports.iter().enumerate() {
            let (at, size) = fit.rect(&v.rect);
            let hot = state.hover == Some(i);
            let color = if hot { p.accent } else if v.view.is_some() { ink } else { p.look.color.text_disabled };
            if hot {
                frame.fill_rectangle(at, size, Color { a: 0.08, ..p.accent });
            }
            let drawn = match self.placed.get(i) {
                Some(Placed::Draft(k)) => self.model.project.drafts.get(*k).is_some_and(|d| {
                    // a drawing's point on the sheet: its origin where the viewport has it
                    let on = |q: [f32; 2]| fit.point([v.origin[0] + q[0] * v.ratio, v.origin[1] + q[1] * v.ratio]);
                    // what a metre of paper is on screen
                    let paper = fit.scale;
                    for m in &d.dimensions {
                        let (a, b) = (on(m.from), on(m.to));
                        let run = a.distance(b);
                        if run <= 0.0 || !seen(a, b) {
                            continue;
                        }
                        let (ux, uy) = ((b.x - a.x) / run, (b.y - a.y) / run);
                        let tick = (m.style.tick_size as f32 * paper).max(1.0);
                        let lines = Path::new(|path| {
                            path.move_to(a);
                            path.line_to(b);
                            for (q, from) in [(a, on(m.measured[0])), (b, on(m.measured[1]))] {
                                path.move_to(from);
                                path.line_to(q);
                                if m.style.tick == Tick::Slash {
                                    path.move_to(Point::new(q.x - (ux + uy) * tick, q.y - (uy - ux) * tick));
                                    path.line_to(Point::new(q.x + (ux + uy) * tick, q.y + (uy - ux) * tick));
                                }
                            }
                        });
                        frame.stroke(&lines, Stroke::default().with_color(ink).with_width(0.6));
                        for (q, inward) in [(a, 1.0), (b, -1.0)] {
                            match m.style.tick {
                                Tick::Dot | Tick::Ring => frame.fill(&Path::circle(q, (tick / 2.0).max(1.0)), ink),
                                Tick::Arrow => {
                                    let back = q + iced::Vector::new(ux, uy) * (tick * inward);
                                    let wing = iced::Vector::new(-uy, ux) * (tick * 0.27);
                                    let head = Path::new(|path| {
                                        path.move_to(q);
                                        path.line_to(back + wing);
                                        path.line_to(back - wing);
                                        path.close();
                                    });
                                    frame.fill(&head, ink);
                                }
                                Tick::Slash | Tick::None => {}
                            }
                        }
                        let size = m.style.size as f32 * paper;
                        if size >= SMALLEST {
                            let length = (m.to[0] - m.from[0]).hypot(m.to[1] - m.from[1]) as f64;
                            let (nx, ny) = if uy.abs() > ux.abs() { (-1.0, 0.0) } else { (0.0, -1.0) };
                            let content = m.style.figure(length);
                            let clear = if nx != 0.0 { content.chars().count() as f32 * size * 0.3 + 2.0 } else { size * 0.7 };
                            let at = Point::new((a.x + b.x) / 2.0 + nx * clear, (a.y + b.y) / 2.0 + ny * clear);
                            label(&mut frame, content, at, size, ink, alignment::Horizontal::Center, alignment::Vertical::Center);
                        }
                    }
                    for t in &d.texts {
                        draw_text(&mut frame, t, &on, v.ratio * fit.scale, ink, bounds.size());
                    }
                    true
                }),
                Some(Placed::View { cut, crop, dimensions, notes, .. }) => {
                    laid(v, cut.as_deref(), *crop, &fit).is_some_and(|whole| {
                        let turned = v.turn[1].atan2(v.turn[0]) as f32;
                        for (crop, shift, split) in pieces(v, *crop) {
                            let on = |q: [f64; 2]| whole([q[0] + shift[0], q[1] + shift[1]]);
                            let here = |q: [f64; 2]| shows(crop, split, q);
                            let paper = fit.scale;
                            for d in dimensions {
                                let Some(style) = self.styles.get(d.style).or(self.styles.first()) else { continue };
                                for (i, (actual, [from,to])) in d.intervals().enumerate() {
                                    let (a,b) = (on(from), on(to));
                                    if !here([(from[0]+to[0])/2., (from[1]+to[1])/2.]) || !seen(a,b) { continue; }
                                    let look = crate::app::marks::DimensionLook { offset: paper * d.paper_offset() as f32, paper, size: paper * style.paper_font_size() as f32, shift: paper * d.figure_shift(i) as f32, behind: None, kept: false, style };
                                    crate::app::marks::draw_interval_px(&mut frame, a, b, actual.map(on), i == 0, d.interval_value(from,to,style), ink, look);
                                }
                            }
                            for note in notes.iter().filter(|n| here(n.at)) {
                                let (at, size) = (on(note.at), note.size as f32 * paper);
                                if size >= SMALLEST && at.x > -size * 60.0 && at.x < bounds.width + size * 60.0 && at.y > -size * 8.0 && at.y < bounds.height + size * 8.0 {
                                    crate::app::marks::draw_paper_note(&mut frame, at, note, size, ink, note.angle as f32 - turned);
                                }
                            }
                        }
                        true
                    })
                }
                _ => false,
            };
            // a view that shows what it holds needs no frame, unless the pointer is on it
            let mut stroke = Stroke::default().with_color(if drawn && !hot { faint } else { color }).with_width(if hot { 2.0 } else if drawn { 0.5 } else { 1.0 });
            if v.estimated {
                stroke.line_dash = canvas::LineDash { segments: &[6.0, 4.0], offset: 0 };
            }
            // a guessed box says nothing once the view itself is drawn, nor does the box of a
            // split crop: its pieces lie elsewhere than the whole crop
            if !((v.estimated || v.split.is_some() && !hot) && drawn) {
                frame.stroke(&Path::rectangle(at, size), stroke);
            }
            // the title where the sheet has it, else under the box
            let under = v.label.map_or(Point::new(at.x, at.y + size.height + TITLE * fit.scale * 1.4), |l| fit.point(l));
            // as the type of its viewport writes it; else its number on the sheet and its name
            let mut title = String::new();
            if let Some(written) = &v.written {
                title.push_str(written);
            } else {
                if let Some(d) = &v.detail {
                    title.push_str(d);
                    title.push_str("  ");
                }
                title.push_str(&v.title);
            }
            // on paper: it grows and shrinks with the sheet
            let (name, scale) = (TITLE * fit.scale, TITLE_SCALE * fit.scale);
            if name >= SMALLEST {
                if v.face.is_plain() {
                    label(&mut frame, title, under, name, color, alignment::Horizontal::Left, alignment::Vertical::Bottom);
                } else {
                    // in the typeface of its type: italic, bold or its own family where it says
                    let text = canvas::Text { content: title, position: under, align_y: alignment::Vertical::Bottom, size: iced::Pixels(name), line_height: iced::widget::text::LineHeight::Relative(1.3), color, ..canvas::Text::default() };
                    v.face.fill(&mut frame, text);
                }
                if v.written.is_none() {
                    label(&mut frame, v.scale.clone(), Point::new(under.x, under.y + scale * 1.4), scale, p.text_secondary, alignment::Horizontal::Left, alignment::Vertical::Bottom);
                }
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &DrawingState, _bounds: Rectangle, _cursor: mouse::Cursor) -> mouse::Interaction {
        if state.drag.is_some_and(|(_, _, moved)| moved) {
            mouse::Interaction::Grabbing
        } else if state.hover.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    
    
    
    #[test]
    fn a_region_is_cut_to_the_crop() {
        // a square half over the right side of the box keeps its left half
        let cut = super::clip_outline(&[[0.5, 0.0], [1.5, 0.0], [1.5, 1.0], [0.5, 1.0]], [0.0, 0.0], [1.0, 1.0]);
        let xs: Vec<f64> = cut.iter().map(|p| p[0]).collect();
        assert_eq!(cut.len(), 4);
        assert!(xs.iter().all(|x| (0.5..=1.0).contains(x)), "{cut:?}");
        assert!(super::clip_outline(&[[2.0, 2.0], [3.0, 2.0], [3.0, 3.0]], [0.0, 0.0], [1.0, 1.0]).is_empty());
    }

    #[test]
    fn the_crop_of_a_view_turned_on_its_sheet_is_turned_back() {
        use crate::model::{SheetRect, SheetViewport};
        let mut v = SheetViewport {
            title: String::new(), view: Some(0), rect: SheetRect::around([0.5, 0.5], [0.2, 0.1]), estimated: false, scale: String::new(), detail: None, label: None,
            origin: [0.5, 0.5], ratio: 0.01, drawing: None, anchor: Some([100.0, 50.0]), turn: [1.0, 0.0], draft: None, written: None, face: Default::default(), split: None, outline: None,
        };
        let near = |crop: Option<([f64; 2], [f64; 2])>, low: [f64; 2], high: [f64; 2]| {
            let (a, b) = crop.unwrap();
            assert!((0..2).all(|k| (a[k] - low[k]).abs() < 1e-3 && (b[k] - high[k]).abs() < 1e-3), "{a:?} {b:?}");
        };
        near(super::box_crop(&v), [90.0, 45.0], [110.0, 55.0]);
        // a quarter turned: what is wide on the paper is high in the drawing
        v.turn = [0.0, -1.0];
        near(super::box_crop(&v), [95.0, 40.0], [105.0, 60.0]);
        v.anchor = None;
        assert!(super::box_crop(&v).is_none());
    }

}
