//! The sheets of the project document: their document tabs, the bar to place floor plans on a
//! sheet, and the sheet drawn on a canvas: the paper with its frame and title, and each placed
//! floor plan as the lines of its cut at its scale, which a drag moves over the paper. With the
//! dimension tool, two clicks on a floor plan (snapping to the ends of its lines) add a
//! dimension to that plan, shown wherever it is placed.

use super::sheet_select::{SheetDrag, PICKED};
use crate::app::{App, Message, FONT_BOLD};
use crate::document::{parse_elevation, Dimension, SectionKind, Sheet, A3_LANDSCAPE, PAPERS, SCALES};
use crate::drawing::Cut;
use crate::drawing2d::clip;
use crate::pen::{Line, Pen};
use crate::sheet_layout::{self, Item, Reach};
use crate::theme::Palette;
use iced::alignment;
use iced::keyboard;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use openaec_ui::design::a11y::action::button;
use iced::widget::{canvas as canvas_widget, container, row, text, Row};
use iced::{Center, Color, Element, Fill, Point, Rectangle, Size};
use openaec_ui::Language;
use std::sync::Arc;

mod placing;
mod cutting;
mod shown;
mod properties;
mod fitted;
mod program;

/// Margin around the paper in the workspace (logical pixels).
pub const MARGIN: f32 = 24.0;
/// How high above the floor a camera set on a plan looks from (metres).
const EYE_HEIGHT: f64 = 1.6;
/// Space between a placed view's lines and its frame (paper metres).
pub const FRAME: f64 = 0.005;
/// How far a dimension line stands off the points it measures (paper metres).
pub(crate) const DIMENSION_OFFSET: f64 = 0.006;
/// How close the pointer must come to the end of a line to snap to it (logical pixels).
pub(crate) const SNAP: f32 = 8.0;
/// How close a click must come to a dimension line to pick it (logical pixels).
pub const PICK: f32 = 5.0;

/// The text field over the field of a title block that is typed into.
const TITLE_FIELD: &str = "sheet-title-field";
/// The blue of a field being typed into, and of what is selected in it.
const TYPED: Color = PICKED;

/// Puts the keys in that text field, with all it says selected: what is typed replaces it.
pub fn select_title_field() -> iced::Task<Message> {
    iced::widget::operation::focus(TITLE_FIELD).chain(iced::widget::operation::select_all(TITLE_FIELD))
}

/// A word as a label starts: with a capital.
fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// What can be picked on a sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetPick {
    Paper,
    /// A placed view (its index on the sheet).
    View(usize),
    /// A dimension: the placed view it shows on, its index in the floor plan.
    Dimension(usize, usize),
    /// A text: the placed view it shows on, its index in the view.
    Note(usize, usize),
    /// The title of a placed view.
    Title(usize),
    /// The title block with the frame around the drawing: one object.
    Block,
}

/// The booklet: every sheet of the document in one tab, one under the other.
#[derive(Debug, Default, Clone, Copy)]
pub struct Booklet {
    /// Its tab is open.
    pub open: bool,
    /// Its tab shows.
    pub shown: bool,
}

/// A sheet's canvas over the images of its views and its background; with `fit`, the button that
/// fits the sheet in its tab.
pub(crate) fn paper_canvas<'a>(drawing: Arc<PaperDrawing>, p: Palette, fit: Option<Language>) -> Element<'a, Message> {
    {
        let mut images: Vec<_> = drawing.placed.iter().enumerate().flat_map(|(i, placed)| {
            let drawing = &drawing;
            placed.image.iter().chain(&placed.images).filter_map(move |image| image.placed(None, |q| drawing.to_paper(i, q)))
        }).collect();
        if drawing.sheet.background.is_some() {
            if let Some(background) = drawing.block.logo.clone() { images.insert(0, background); }
        }
        let fit_button = || -> Element<'a, Message> {
            match fit {
                Some(l) => container(button(text(l.text("Passend", "Fit sheet")).size(11)).padding([3, 7]).on_press(Message::Fit)).padding(8).align_right(Fill).align_top(Fill).into(),
                None => iced::widget::Space::new().into(),
            }
        };
        let paper = drawing.sheet.paper;
        let (zoom, pan) = (drawing.zoom, drawing.pan);
        let typed = title_field(&drawing);
        let under = crate::kept_canvas::moved(PaperUnder(drawing.clone()), None);
        let letters = crate::kept_canvas::moved(PaperLetters(drawing.clone()), None);
        let drawing = PaperTop(drawing);
        if images.is_empty() {
            return crate::clip::clip(iced::widget::stack![under, canvas_widget(drawing).width(Fill).height(Fill), letters, typed, fit_button()]);
        }
        let background = crate::raster::Backdrop(move |frame: &mut Frame, bounds: Rectangle| {
            let fit = Fit::of(paper, bounds.size()).navigated(bounds.size(), zoom, pan);
            let at = fit.point([0.0, paper[1]]);
            let end = fit.point([paper[0], 0.0]);
            let size = Size::new(end.x - at.x, end.y - at.y);
            frame.fill_rectangle(Point::new(at.x + 3.0, at.y + 3.0), size, Color { a: 0.12, ..Color::BLACK });
            frame.fill_rectangle(at, size, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            for image in &images { image.draw(frame, |q| Some(fit.point(q))); }
        });
        crate::clip::clip(iced::widget::stack![canvas_widget(background).width(Fill).height(Fill), under, canvas_widget(drawing).width(Fill).height(Fill), letters, typed, fit_button()])
    }
}

/// The text field over the field of the title block that is typed into, where the sheet has it;
/// nothing while none is.
fn title_field<'a>(drawing: &PaperDrawing) -> Element<'a, Message> {
    let Some((field, [lo, hi], value)) = drawing.typing.and_then(|field| drawing.block.fields.iter().find(|(f, _, _)| *f == field)).cloned() else {
        return iced::widget::Space::new().into();
    };
    let (key, paper, zoom, pan) = (drawing.key.clone(), drawing.sheet.paper, drawing.zoom, drawing.pan);
    let name = field.label().map_or("", |(nl, _)| nl);
    iced::widget::responsive(move |size| {
        let fit = Fit::of(paper, size).navigated(size, zoom, pan);
        let (at, end) = (fit.point([lo[0], hi[1]]), fit.point([hi[0], lo[1]]));
        // large enough to read, also when the whole sheet is in sight
        let letters = ((end.y - at.y) * 0.7).clamp(11.0, 28.0);
        let (wide, high) = ((end.x - at.x).max(150.0), letters * 1.3 + 6.0);
        let sheet = key.clone();
        let input = iced::widget::text_input(&capital(name), &value)
            .id(TITLE_FIELD)
            .on_input(move |typed| Message::SheetField(sheet.clone(), field, typed))
            .on_submit(Message::TitleTyped(true))
            .size(letters)
            .line_height(1.3)
            .padding([3, 4])
            .width(wide)
            .style(|_, _| iced::widget::text_input::Style {
                background: Color::WHITE.into(),
                border: iced::Border { color: TYPED, width: 1.5, radius: 0.0.into() },
                icon: Color::BLACK,
                placeholder: Color { a: 0.45, ..Color::BLACK },
                value: Color::BLACK,
                selection: Color { a: 0.45, ..TYPED },
            });
        let x = at.x.min(size.width - wide).max(0.0);
        let y = ((at.y + end.y - high) / 2.0).clamp(0.0, (size.height - high).max(0.0));
        iced::widget::pin(crate::app::view_props::said_field(input, name, &value)).x(x).y(y).into()
    })
    .into()
}

/// A floor plan on the sheet as the canvas draws it.
#[derive(Debug, Clone, Default)]
pub struct Placed {
    pub fills: Vec<crate::drawing2d::Polygon2d>,
    pub image: Option<crate::raster::PlacedImage>,
    /// The images laid on the view by hand, within its crop.
    pub images: Vec<crate::raster::PlacedImage>,
    pub name: String,
    /// The floor plan's path.
    pub plan: Arc<str>,
    pub cut: Option<Arc<Cut>>,
    pub origin: Option<[f64; 2]>,
    pub dimensions: Vec<Dimension>,
    pub notes: Vec<crate::document::Note>,
    /// The lines of the view's tags: their shapes and leaders.
    pub lines: Vec<[[f64; 2]; 2]>,
    pub pens: Vec<(std::ops::Range<usize>, [u8; 3], f64)>,
    pub crop: Option<([f64; 2], [f64; 2])>,
    /// How far its texts and lines reach (see [`crate::document::Document::marks_crop`]).
    pub marks_crop: Option<([f64; 2], [f64; 2])>,
    /// The grid lines and levels of the view, as its own tab shows them.
    pub datums: Vec<crate::drawing2d::Datum2>,
    /// What is drawn of its signs, and of its grid lines and levels where it says how those look.
    pub art: Vec<crate::signs::Op>,
    /// A floor plan (sections are drawn on these), not a section or elevation.
    pub is_plan: bool,
    /// Whether what is drawn leaves room for its texts.
    pub clears_texts: bool,
    pub frame: bool,
    pub caption: bool,
    pub title: Option<([f64; 2], crate::document::Note)>,
    /// The type of its title, and what it says and where a custom caption has it.
    pub title_type: crate::document::ViewTitleType,
    pub title_words: (String, Option<[f64; 2]>),
    pub schedule: bool,
    pub shapes: Vec<crate::document::Shape>,
    pub sections: Vec<(String, [f64; 2], [f64; 2])>,
    /// How its kind of drawing draws it: the widths of its lines, and whether what is cut is
    /// hatched.
    pub rules: crate::drawing2d::Rules,
}

/// The stroke of a line as its line style draws it on a sheet shown `scale` pixels to a metre of
/// paper: its width, its colour where it has one (else `plain`) and its dashes (`dash`, made by
/// [`dashes_on_screen`]).
pub(crate) fn stroke_of<'a>(line: &bim_library::drawing::Drawn, plain: Color, scale: f64, dash: &'a [f32]) -> Stroke<'a> {
    let line = line_of(line, plain, scale, dash);
    let mut stroke = Stroke::default().with_color(line.color).with_width(line.width);
    stroke.line_dash = canvas::LineDash { segments: dash, offset: 0 };
    // wide enough to see its ends: round there and in its bends, so lines that meet leave no notch
    if dash.is_empty() && line.width > 1.5 { stroke.with_line_cap(canvas::LineCap::Round).with_line_join(canvas::LineJoin::Round) } else { stroke }
}

/// The same for the pen of a kept layer: round at its ends and in its bends.
pub(crate) fn line_of<'a>(line: &bim_library::drawing::Drawn, plain: Color, scale: f64, dash: &'a [f32]) -> Line<'a> {
    let color = line.colour.map_or(plain, |c| Color { a: plain.a, ..Color::from_rgb8(c[0], c[1], c[2]) });
    Line { dashes: dash, ..Line::round(color, on_screen(scale, line.width)) }
}

/// The dashes and gaps of a line style in logical canvas pixels.
pub(crate) fn dashes_on_screen(line: &bim_library::drawing::Drawn, scale: f64) -> Vec<f32> {
    line.dashes.iter().map(|mm| on_screen(scale, *mm)).collect()
}

/// Converts a paper line weight in millimetres to logical canvas pixels.
pub(crate) fn on_screen(scale: f64, millimetres: f64) -> f32 {
    (millimetres * scale / 1000.0) as f32
}

/// A side of a crop: left, right, bottom, top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Bottom,
    Top,
}

/// What the layers of a sheet's drawing are drawn for ([`crate::kept_canvas::Drawing::key`]),
/// each worked out once: it goes over all there is to draw, and a sheet that is only moved or
/// zoomed asks for it at every frame.
#[derive(Default)]
pub struct LayerKeys {
    /// Which gathering of the sheet from the document this is.
    pub made: crate::drawing::Stamp,
    under: std::sync::OnceLock<u64>,
    letters: std::sync::OnceLock<u64>,
}

/// The sheet as its tab drew it last, for the next frame where the sheet is only moved or zoomed
/// ([`Message::NavigateSheet`]): a step of the wheel gathers nothing of its views again.
#[derive(Default)]
pub struct KeptSheet(std::sync::Mutex<(bool, Option<(Arc<PaperDrawing>, Language)>)>);

impl KeptSheet {
    fn state(&self) -> std::sync::MutexGuard<'_, (bool, Option<(Arc<PaperDrawing>, Language)>)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Something else happened than a move or a zoom of the sheet: it is gathered anew.
    pub fn forget(&self) {
        *self.state() = (false, None);
    }

    /// The sheet was moved or zoomed.
    pub fn moved(&self) {
        self.state().0 = true;
    }

    fn keep(&self, drawing: Arc<PaperDrawing>, l: Language) {
        *self.state() = (false, Some((drawing, l)));
    }

    /// The drawing kept, when since then the sheet was moved or zoomed and nothing else happened.
    /// It is given once: who shows it keeps it again.
    fn take(&self, l: Language) -> Option<Arc<PaperDrawing>> {
        let (moved, kept) = std::mem::take(&mut *self.state());
        kept.filter(|(_, of)| moved && *of == l).map(|(drawing, _)| drawing)
    }
}

pub struct PaperDrawing {
    pub zoom: f64,
    pub pan: [f64; 2],
    pub keys: LayerKeys,
    pub block: crate::title_block::TitleBlock,
    /// The field of its title block being typed into.
    pub typing: Option<bim_library::house::Field>,
    pub styles: Vec<crate::document::DimensionStyle>,
    pub sheet: Sheet,
    /// Per placed view, in the order of the sheet's views.
    pub placed: Vec<Placed>,
    pub palette: Palette,
    /// The sheet's path, for the messages.
    pub key: Arc<str>,
    /// The dimension tool is on: clicks measure instead of dragging.
    pub tool: bool,
    pub reference_pick: Option<(usize, usize)>,
    /// The section tool is on: two clicks on a floor plan draw a section.
    pub section_tool: bool,
    /// What a new section is called before its letter.
    pub word: &'static str,
    /// What is picked, when that is one thing.
    pub pick: Option<SheetPick>,
    /// All that is picked.
    pub picks: Vec<SheetPick>,
    /// Ctrl or Shift is down: a click or a box adds to what is picked.
    pub adds: bool,
    pub empty: String,
    /// The view dragged from the Views list: its path, name and the extent of its drawing.
    pub carrying: Option<(Arc<str>, String, Option<([f32; 2], [f32; 2])>)>,
    /// The text tool is on, with the text a click places.
    pub noting: Option<String>,
    /// A page of the booklet: the wheel scrolls the booklet, a field of the title block is typed
    /// into, and a double click opens the sheet in its tab.
    pub booklet: bool,
}

/// Paper metres to canvas pixels: the paper centred, y up.
#[derive(Debug, Clone, Copy)]
pub struct Fit {
    pub scale: f64,
    pub left: f64,
    pub top: f64,
}

impl Fit {
    pub fn of(paper: [f64; 2], size: Size) -> Self {
        let scale = ((size.width as f64 - 2.0 * MARGIN as f64) / paper[0]).min((size.height as f64 - 2.0 * MARGIN as f64) / paper[1]).max(1e-3);
        let left = (size.width as f64 - paper[0] * scale) / 2.0;
        let top = (size.height as f64 - paper[1] * scale) / 2.0 + paper[1] * scale;
        Fit { scale, left, top }
    }

    pub fn navigated(mut self, size: Size, zoom: f64, pan: [f64; 2]) -> Self {
        let (cx,cy) = (f64::from(size.width)/2., f64::from(size.height)/2.);
        self.left = cx + (self.left-cx)*zoom + pan[0];
        self.top = cy + (self.top-cy)*zoom + pan[1];
        self.scale *= zoom;
        self
    }

    pub fn point(&self, p: [f64; 2]) -> Point {
        Point::new((self.left + p[0] * self.scale) as f32, (self.top - p[1] * self.scale) as f32)
    }

    pub fn paper(&self, at: Point) -> [f64; 2] {
        [(at.x as f64 - self.left) / self.scale, (self.top - at.y as f64) / self.scale]
    }
}

/// The hovered view, the one being dragged with where it was taken (its middle less the
/// pointer, paper metres), and for the dimension tool the first point (view, model point) and
/// the point the pointer snaps to now.
#[derive(Default)]
pub struct PaperState {
    pub(crate) movement: crate::app::marks::MoveGesture,
    pub last_view_click: Option<(Arc<str>, usize, iced::advanced::mouse::Click)>,
    pub panning: Option<(Point, [f64; 2])>,
    pub note_drag: Option<(usize, usize, [f64; 2])>,
    pub hover: Option<usize>,
    pub drag: Option<(usize, [f64; 2])>,
    /// The title being dragged: its view, and its offset less the pointer.
    pub title_drag: Option<(usize, [f64; 2])>,
    pub first: Option<(usize, [f64; 2])>,
    pub aim: Option<(usize, [f64; 2])>,
    /// A selection box, or all that is picked, being dragged.
    pub over: Option<SheetDrag>,
    /// A crop handle being dragged: the view and the side.
    pub crop: Option<(usize, Side)>,
    /// Where the view carried from the Views list is over the paper (canvas pixels).
    pub carry: Option<Point>,
    /// The title block with its frame is under the pointer.
    pub over_block: bool,
    /// The field of the title block under the pointer.
    pub over_field: Option<bim_library::house::Field>,
}

/// The sheet's canvas as its tab shows it: the one drawing for the layer kept under it and for
/// the canvas over that.
pub(crate) struct PaperTop(pub Arc<PaperDrawing>);

impl canvas::Program<Message> for PaperTop {
    type State = PaperState;

    fn update(&self, state: &mut PaperState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        self.0.update(state, event, bounds, cursor)
    }

    fn draw(&self, state: &PaperState, renderer: &iced::Renderer, theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        self.0.draw(state, renderer, theme, bounds, cursor)
    }

    fn mouse_interaction(&self, state: &PaperState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        self.0.mouse_interaction(state, bounds, cursor)
    }
}

/// What of a sheet takes time to draw and changes least: its paper, and its views' filled
/// regions and cuts, hatched and in their lines, with what is drawn on them. Kept under the
/// sheet's canvas while the sheet is only moved or zoomed.
pub(crate) struct PaperUnder(pub Arc<PaperDrawing>);

impl crate::kept_canvas::Drawing for PaperUnder {
    fn name(&self) -> &'static str {
        "PaperCuts"
    }

    fn key(&self, _size: Size) -> u64 {
        *self.0.keys.under.get_or_init(|| {
            use std::fmt::Write as _;
            let d = &self.0;
            let mut rest = format!("{:?}{}{}{:?}{}", d.sheet.paper, d.palette.dark, d.paper_shows(), d.block.bounds, d.block.polygons.is_empty());
            for (i, view) in d.sheet.views.iter().enumerate() {
                let placed = d.placed.get(i);
                let _ = write!(rest, "{}{:?}{:?}{:?}", d.is_picked(SheetPick::View(i)), view, d.middle(i), placed.map(|p| (&p.fills, p.cut.as_ref().map(|c| c.stamp.0), p.crop, &p.rules, &p.datums)));
                let _ = write!(rest, "{:?}", placed.map(|p| (&p.lines, &p.shapes, &p.pens, p.marks_crop)));
            }
            crate::kept_canvas::key(&[], &rest)
        })
    }

    fn lie(&self, size: Size) -> Option<[f32; 3]> {
        let fit = Fit::of(self.0.sheet.paper, size).navigated(size, self.0.zoom, self.0.pan);
        Some([fit.scale as f32, fit.left as f32, fit.top as f32])
    }

    fn draw(&self, pen: &mut dyn Pen, size: Size) {
        self.0.draw_under(pen, Fit::of(self.0.sheet.paper, size).navigated(size, self.0.zoom, self.0.pan));
    }
}

/// The turned texts of a sheet's views ([`crate::app::marks::is_turned`]) and the turned figures of
/// their dimensions, over its canvas. Their
/// letters are drawn as shapes, which takes long: they are kept while the sheet is only moved or
/// zoomed, or the pointer goes over it.
pub(crate) struct PaperLetters(pub Arc<PaperDrawing>);

impl crate::kept_canvas::Drawing for PaperLetters {
    fn name(&self) -> &'static str {
        "PaperLetters"
    }

    fn key(&self, _size: Size) -> u64 {
        *self.0.keys.letters.get_or_init(|| self.said())
    }

    fn lie(&self, size: Size) -> Option<[f32; 3]> {
        PaperUnder(self.0.clone()).lie(size)
    }

    fn draw(&self, pen: &mut dyn Pen, size: Size) {
        self.letters(pen, size);
    }
}

impl PaperLetters {
    /// Everything its texts and figures say and where they stand on the paper, as a number.
    fn said(&self) -> u64 {
        use std::fmt::Write as _;
        use std::hash::{Hash, Hasher};
        let d = &self.0;
        let mut said = std::collections::hash_map::DefaultHasher::new();
        let mut rest = format!("{}{:?}{:?}", d.palette.dark, d.sheet.paper, d.styles);
        let bits = |v: [f64; 2]| v.map(f64::to_bits);
        for (i, placed) in d.placed.iter().enumerate().take(d.sheet.views.len()) {
            let _ = write!(rest, "{i}{}{}{:?}", d.is_picked(SheetPick::View(i)), placed.clears_texts, placed.marks_crop);
            for (k, dimension) in placed.dimensions.iter().enumerate() {
                let _ = write!(rest, "{dimension:?}{}", d.is_picked(SheetPick::Dimension(i, k)));
            }
            (bits(d.to_paper(i, [0.0; 2])), bits(d.to_paper(i, [1.0; 2]))).hash(&mut said);
            for (k, note) in placed.notes.iter().enumerate().filter(|(_, note)| crate::app::marks::is_turned(note)) {
                (&note.text, bits(note.at), bits([note.size, note.angle]), std::mem::discriminant(&note.align)).hash(&mut said);
                (&note.face.family, note.face.bold, note.face.italic, note.face.color, d.is_picked(SheetPick::Note(i, k))).hash(&mut said);
            }
        }
        said.finish() ^ crate::kept_canvas::key(&[], &rest)
    }

    fn letters(&self, pen: &mut dyn Pen, size: Size) {
        let d = &self.0;
        let fit = Fit::of(d.sheet.paper, size).navigated(size, d.zoom, d.pan);
        let (paper, ink) = d.colours();
        for (i, placed) in d.placed.iter().enumerate().take(d.sheet.views.len()) {
            let whole = d.is_picked(SheetPick::View(i));
            let color = |pick: SheetPick| if whole || d.is_picked(pick) { PICKED } else { ink };
            for (k, dimension) in placed.dimensions.iter().enumerate() {
                let style = &d.styles[dimension.style.min(d.styles.len() - 1)];
                for (interval, (_, [a, b])) in dimension.intervals().enumerate() {
                    let look = interval_look(&fit, dimension, interval, style, paper);
                    crate::app::marks::draw_turned_figure(pen, size, fit.point(d.to_paper(i, a)), fit.point(d.to_paper(i, b)), dimension.interval_value(a, b, style), color(SheetPick::Dimension(i, k)), &look);
                }
            }
            for (k, note) in placed.notes.iter().enumerate().filter(|(_, note)| crate::app::marks::is_turned(note)) {
                if crate::drawing2d::crop_segment(note.at, note.at, placed.marks_crop).is_none() {
                    continue;
                }
                let (at, high) = (fit.point(d.to_paper(i, note.at)), PaperDrawing::note_size(&fit, note));
                if placed.clears_texts {
                    crate::app::marks::clear_behind(pen, at, note, high, paper);
                }
                crate::app::marks::draw_turned_note(pen, size, at, note, high, color(SheetPick::Note(i, k)));
            }
        }
    }
}

/// A section's line on a floor plan between two paper points: dash-dot, with its letter at both
/// ends and an arrow at each end towards where it looks (its left).
/// A section's mark on a sheet: its line as `line` draws it (in its colour where it has one,
/// else `color`), an arrow at each end the way it looks and its letter past them.
pub(crate) fn draw_section_mark(frame: &mut Frame, fit: &Fit, from: [f64; 2], to: [f64; 2], letter: String, line: &bim_library::drawing::Drawn, color: Color) {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let run = dx.hypot(dy);
    if run <= 0.0 {
        return;
    }
    let n = [-dy / run, dx / run];
    let dash = dashes_on_screen(line, fit.scale);
    let color = line.colour.map_or(color, |c| Color::from_rgb8(c[0], c[1], c[2]));
    let stroke = stroke_of(line, color, fit.scale, &dash);
    let width = stroke.width;
    frame.stroke(&Path::line(fit.point(from), fit.point(to)), stroke);
    let arrow = 0.005;
    for end in [from, to] {
        let tip = [end[0] + n[0] * arrow, end[1] + n[1] * arrow];
        frame.stroke(&Path::line(fit.point(end), fit.point(tip)), Stroke::default().with_color(color).with_width(width * 1.6));
        if !letter.is_empty() {
            let at = fit.point([end[0] + n[0] * arrow * 1.8, end[1] + n[1] * arrow * 1.8]);
            frame.fill_text(canvas::Text {
                content: letter.clone(),
                position: at,
                align_x: alignment::Horizontal::Center.into(),
                align_y: alignment::Vertical::Center,
                size: iced::Pixels(11.0),
                color,
                font: openaec_ui::fonts::MEDIUM,
                ..canvas::Text::default()
            });
        }
    }
}

/// A dimension between two paper points: the dimension line [`DIMENSION_OFFSET`] to the left of
/// from → to, extension lines from the points to just past it, a slash at each end, and the
/// length in millimetres over the middle.
pub(crate) fn draw_dimension(frame: &mut Frame, fit: &Fit, from: [f64; 2], to: [f64; 2], length: f64, color: Color, style: &crate::document::DimensionStyle) {
    crate::app::marks::draw_dimension_px(frame, fit.point(from), fit.point(to), length, color, dimension_look(fit, style));
}

/// How interval `k` of dimension `d` is drawn on a sheet.
fn interval_look<'a>(fit: &Fit, d: &Dimension, k: usize, style: &'a crate::document::DimensionStyle, paper: Color) -> crate::app::marks::DimensionLook<'a> {
    crate::app::marks::DimensionLook { offset: (fit.scale * d.paper_offset()) as f32, shift: (fit.scale * d.figure_shift(k)) as f32, behind: Some(paper), ..dimension_look(fit, style) }
}

pub(crate) fn dimension_look<'a>(fit: &Fit, style: &'a crate::document::DimensionStyle) -> crate::app::marks::DimensionLook<'a> {
    let px = |m: f64| (m * fit.scale) as f32;
    crate::app::marks::DimensionLook { offset: px(DIMENSION_OFFSET), paper: fit.scale as f32, size: px(style.paper_font_size()), shift: 0.0, behind: None, kept: false, style }
}

/// The sheets of the document in the explorer's Views tab: each opens in its tab; New sheet.
pub(crate) fn sheets_list<'a>(app: &App, p: Palette, l: Language, mut body: iced::widget::Column<'a, Message>) -> iced::widget::Column<'a, Message> {
    // (those of an assembly stand with it)
    for sheet in app.document.sheets().iter().filter(|s| app.assembly_of_sheet(&s.path).is_none()) {
        let active = app.active_doc_sheet.as_deref() == Some(sheet.path.as_str());
        let title = text(format!("{}  {}", sheet.number, sheet.name)).size(12).color(if active { p.accent } else { p.text }).width(Fill);
        let count = text(sheet.views.len().to_string()).size(11).color(p.text_muted);
        let open = button(row![title, count].spacing(6).align_y(Center))
            .padding([3, 6])
            .width(Fill)
            .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
            .on_press(Message::OpenDocSheet(Arc::from(sheet.path.as_str())));
        let close = iced::widget::svg(iced::widget::svg::Handle::from_memory(openaec_ui::icons::Icon::Close.bytes()))
            .width(12)
            .height(12)
            .style(move |_, _| iced::widget::svg::Style { color: Some(p.text_secondary) });
        let remove = button(close).padding(3).style(move |_, s| p.row_button(s)).on_press(Message::RemoveSheet(Arc::from(sheet.path.as_str())));
        body = body.push(container(row![open, remove].spacing(4).align_y(Center)).padding(iced::Padding { top: 0.0, right: 4.0, bottom: 0.0, left: 8.0 }));
    }
    let plus = || iced::widget::svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| iced::widget::svg::Style { color: Some(p.accent) });
    body = body.push(
        button(row![plus(), text(l.text("Nieuw blad", "New sheet")).size(12).color(p.text).font(FONT_BOLD)].spacing(6).align_y(Center))
            .padding([4, 8])
            .width(Fill)
            .style(move |_, s| p.row_button(s))
            .on_press(Message::NewSheet(l.text("Tekenblad", "Sheet"))),
    );
    // the views on no sheet yet, on new sheets
    let (plans, sections) = app.unplaced_views();
    let loose = plans.len() + sections.len();
    if loose > 0 {
        let label = text(l.text("Losse weergaven op bladen zetten", "Put loose views on sheets")).size(12).color(p.text).width(Fill);
        let names = [l.text("Plattegronden", "Floor plans"), l.text("Doorsneden en aanzichten", "Sections and elevations")];
        body = body.push(
            button(row![plus(), label, text(loose.to_string()).size(11).color(p.text_muted)].spacing(6).align_y(Center))
                .padding([4, 8])
                .width(Fill)
                .style(move |_, s| p.row_button(s))
                .on_press(Message::FillSheets(names)),
        );
    }
    body
}
