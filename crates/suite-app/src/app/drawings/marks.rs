//! Dimensions and texts on a view, in its own tab: a layer over the viewport draws the view's
//! dimensions and texts where they are in the model, seen by the tab's camera, and with the
//! tools of the bar above it adds them: two clicks for a dimension (snapping to the ends of the
//! view's lines), one for a text. A click picks one, a picked text is dragged to move it, and
//! Delete removes what is picked. They belong to the view, so every sheet it is placed on shows
//! them too.

use crate::app::common::grids::{GridRow, INSIDE_BUBBLES};
use crate::app::{App, Message};
use crate::document::{Align, Dimension, DimensionStyle, DimensionUnit, Note, Tick};
use crate::drawing::Cut;
use crate::measure::hover::Screen;
use crate::theme::Palette;
use glam::{Vec2, Vec3};
use iced::widget::canvas::{self, Frame, Path, Stroke};
use crate::signs::place::SignKind;
use openaec_ui::design::a11y::action::button;
use iced::widget::{container, text, text_input, Row};
use iced::{alignment, keyboard, mouse, Center, Color, Element, Point, Rectangle, Size};
use openaec_ui::Language;
use std::sync::Arc;

/// One gesture for paper and drawing coordinates. Commit once, so Escape has
/// nothing to undo and a move occupies a single undo step.
#[derive(Default)]
pub(crate) struct MoveGesture {
    pending: Option<std::time::Instant>,
    target: Option<(Arc<str>, usize, usize, u8)>,
    start: Option<([f64; 2], Point)>,
    pointer: Option<Point>,
}

impl MoveGesture {
    pub(crate) fn update(&mut self, event: &iced::Event, pointer: Option<Point>,
        target: Option<(Arc<str>,usize,usize,u8)>, at: impl Fn(Point)->Option<[f64;2]>,
        commit: impl FnOnce([f64;2])->Message) -> Option<canvas::Action<Message>> {
        if target.is_none() || (self.target.is_some() && self.target != target) {
            *self = Self::default();
            return None;
        }
        let redraw = || Some(canvas::Action::request_redraw().and_capture());
        match event {
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Character(c), modifiers, .. })
                if pointer.is_some() && !modifiers.control() && !modifiers.alt() && !modifiers.logo() => {
                let pending = self.pending.take().is_some_and(|t| t.elapsed().as_secs_f32() < 1.5);
                if c.eq_ignore_ascii_case("m") {
                    self.pending = Some(std::time::Instant::now());
                    return redraw();
                }
                let grab = c.eq_ignore_ascii_case("g");
                if grab || (pending && c.eq_ignore_ascii_case("v")) {
                    let p = pointer?;
                    self.target = target;
                    self.start = if grab { Some((at(p)?,p)) } else { None };
                    self.pointer = Some(p);
                    return redraw();
                }
            }
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. })
            | iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.target.is_some() || self.pending.is_some() => {
                *self = Self::default();
                return redraw();
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if self.target.is_some() => {
                self.pointer = pointer;
                return redraw();
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if self.target.is_some() => {
                let p = pointer?;
                let q = at(p)?;
                if let Some((from,_)) = self.start {
                    *self = Self::default();
                    return Some(canvas::Action::publish(commit([q[0]-from[0], q[1]-from[1]])).and_capture());
                }
                self.start = Some((q,p));
                return redraw();
            }
            _ => {}
        }
        None
    }

    pub(crate) fn draw(&self, frame: &mut Frame, ink: Color) {
        if self.target.is_none() { return; }
        let Some(p) = self.pointer else { return };
        let stroke = Stroke::default().with_color(ink).with_width(1.5);
        if let Some((_,a)) = self.start {
            frame.stroke(&Path::line(a,p),stroke.clone());
        }
        frame.stroke(&Path::circle(p,5.),stroke);
    }
}

/// How close the pointer must come to the end of a line to snap to it (logical pixels).
pub(crate) const SNAP: f32 = 8.0;
/// How close a click must come to a dimension line or a text to pick it (logical pixels).
pub const PICK: f32 = 5.0;
/// The colour of the mark of an object snap.
pub(crate) const OSNAP: Color = Color { r: 0.1, g: 0.72, b: 0.3, a: 1.0 };
/// How far a dimension line stands off what it measures, on paper (metres): a view's tab draws
/// its marks at its scale, so they keep their size on the drawing as the view zooms.
pub(crate) const OFFSET: f64 = 0.006;
/// The height of a dimension's figures, and of a text being placed, on paper (metres).
pub(crate) const NOTE_SIZE: f64 = crate::document::NOTE_HEIGHT;
/// The field a text is typed into where it stands.
const NOTE_FIELD: &str = "view-note-text";
/// The smallest a text is drawn (logical pixels).
pub const SMALLEST: f32 = 1.0;
/// How long the arrows of a section's mark are on a floor plan's tab (logical pixels).
pub(crate) const SECTION_ARROW: f32 = 14.0;

/// What can be picked on the view shown in its tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkPick {
    /// A dimension of the view (its index).
    Dimension(usize),
    /// A text of the view (its index).
    Note(usize),
    /// A line drawn on the view (its index).
    Line(usize),
    /// The mark of a section or an elevation on a floor plan (its place among the document's).
    Section(usize),
    /// An image laid on the floor plan (its index).
    Image(usize),
    /// A sign of the view (its index): see [`crate::signs`].
    Sign(usize),
    /// A region filled by hand on the view (its index).
    Fill(usize),
    /// The crop of the view.
    Crop,
}

/// What a drag has hold of on the picked dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionGrip {
    /// Its line: that moves off or towards what it measures.
    Line,
    /// One of the points it measures.
    Reference(usize),
}

/// A grip of a dimension being dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimensionDrag {
    pub dimension: usize,
    pub grip: DimensionGrip,
    /// Where it was taken, on screen and in the drawing.
    pressed: Point,
    from: [f64; 2],
    /// Where the pointer has it now; none until it left the spot it was taken at.
    to: Option<[f64; 2]>,
}

/// How far the pointer goes before a press on a dimension is a drag (logical pixels).
const DRAG: f32 = 3.0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReferenceChoice(pub usize, pub [f64; 2]);

impl std::fmt::Display for ReferenceChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [x, y] = self.1;
        write!(f, "{}  ({x:.3}, {y:.3}) m", self.0 + 1)
    }
}

/// What a drawing tool draws on a view with its clicks: lines that are no model. In the order
/// of the Draw group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrawKind {
    /// From the first click to the second, and on from there.
    Line,
    /// Through every click, until it is ended or closed.
    Polyline,
    /// Between two opposite corners.
    Rectangle,
    /// About the first click, through the second.
    Circle,
    /// From the first click through the second to the third.
    Arc,
    /// About the first click: the second is the end of one axis, the third how far the other
    /// reaches.
    Ellipse,
    /// A smooth curve through every click, until it is ended or closed.
    Spline,
    /// A closed outline through every click, filled in.
    Region,
    /// A closed outline through every click that hides what the view draws within it.
    Mask,
    /// A sign of the drawing: a text with its leader, the mark of a net or a section, bars.
    Sign(SignKind),
}

impl DrawKind {
    pub const ALL: [DrawKind; 9] = [DrawKind::Line, DrawKind::Polyline, DrawKind::Rectangle, DrawKind::Circle, DrawKind::Arc, DrawKind::Ellipse, DrawKind::Spline, DrawKind::Region, DrawKind::Mask];

    /// The tools of the signs, in the order of their group.
    pub fn signs() -> impl Iterator<Item = DrawKind> {
        SignKind::ALL.into_iter().map(DrawKind::Sign)
    }

    /// Whether what it draws is a closed outline that is filled.
    pub fn fills(self) -> bool {
        matches!(self, DrawKind::Region | DrawKind::Mask)
    }

    /// How many chords a circle is drawn in.
    const CHORDS: usize = 48;

    pub fn label(self, l: Language) -> &'static str {
        match self {
            DrawKind::Line => l.text("Lijn", "Line"),
            DrawKind::Polyline => l.text("Polylijn", "Polyline"),
            DrawKind::Rectangle => l.text("Rechthoek", "Rectangle"),
            DrawKind::Circle => l.text("Cirkel", "Circle"),
            DrawKind::Arc => l.text("Boog", "Arc"),
            DrawKind::Ellipse => l.text("Ellips", "Ellipse"),
            DrawKind::Spline => l.text("Spline", "Spline"),
            DrawKind::Region => l.text("Gevuld gebied", "Filled region"),
            DrawKind::Mask => l.text("Maskering", "Masking region"),
            DrawKind::Sign(sign) => super::sign_tools::label(sign, l),
        }
    }

    /// The id of its command.
    pub fn command(self) -> &'static str {
        match self {
            DrawKind::Line => "draw.line",
            DrawKind::Polyline => "draw.polyline",
            DrawKind::Rectangle => "draw.rectangle",
            DrawKind::Circle => "draw.circle",
            DrawKind::Arc => "draw.arc",
            DrawKind::Ellipse => "draw.ellipse",
            DrawKind::Spline => "draw.spline",
            DrawKind::Region => "draw.region",
            DrawKind::Mask => "draw.mask",
            DrawKind::Sign(sign) => super::sign_tools::command(sign),
        }
    }

    /// Its icon.
    pub fn icon(self) -> &'static str {
        match self {
            DrawKind::Line => "draw.line",
            DrawKind::Polyline => "draw.polyline",
            DrawKind::Rectangle => "draw.rectangle",
            DrawKind::Circle => "draw.circle",
            DrawKind::Arc => "draw.arc",
            DrawKind::Ellipse => "draw.ellipse",
            // an outline, as the polyline and the rectangle are
            DrawKind::Region => "draw.polyline",
            DrawKind::Spline => "sketch.spline",
            DrawKind::Mask => "draw.rectangle",
            DrawKind::Sign(sign) => super::sign_tools::icon(sign),
        }
    }

    /// What it waits for, said while it is on.
    pub fn hint(self, l: Language) -> &'static str {
        match self {
            DrawKind::Line => l.text("Klik twee punten; een lijn gaat door vanaf zijn eind. Esc stopt.", "Click two points; a line goes on from its end. Esc stops."),
            DrawKind::Polyline => l.text(
                "Klik de punten. Enter of een klik op het laatste punt beëindigt de polylijn, een klik op het eerste punt sluit hem.",
                "Click the points. Enter or a click on the last point ends the polyline, a click on the first point closes it.",
            ),
            DrawKind::Rectangle => l.text("Klik twee tegenoverliggende hoeken.", "Click two opposite corners."),
            DrawKind::Circle => l.text("Klik het middelpunt en een punt op de cirkel.", "Click the centre and a point on the circle."),
            DrawKind::Arc => l.text("Klik het begin, een punt op de boog en het eind.", "Click the start, a point on the arc and the end."),
            DrawKind::Ellipse => l.text("Klik het middelpunt, het eind van de ene as en hoe ver de andere reikt.", "Click the centre, the end of one axis and how far the other reaches."),
            DrawKind::Spline => l.text(
                "Klik de punten waar de kromme door loopt. Enter of een klik op het laatste punt beëindigt hem, een klik op het eerste punt sluit hem.",
                "Click the points the curve runs through. Enter or a click on the last point ends it, a click on the first point closes it.",
            ),
            DrawKind::Region => l.text(
                "Klik de hoeken van het gebied. Enter of een klik op het eerste punt sluit het; het wordt gevuld.",
                "Click the corners of the region. Enter or a click on the first point closes it; it is filled in.",
            ),
            DrawKind::Mask => l.text(
                "Klik de hoeken van de maskering. Enter of een klik op het eerste punt sluit haar; wat eronder ligt is niet meer te zien.",
                "Click the corners of the mask. Enter or a click on the first point closes it; what lies under it no longer shows.",
            ),
            DrawKind::Sign(sign) => super::sign_tools::hint(sign, l),
        }
    }

    /// How many clicks make one: a polyline takes as many as it is given.
    pub fn clicks(self) -> Option<usize> {
        match self {
            DrawKind::Line | DrawKind::Rectangle | DrawKind::Circle => Some(2),
            DrawKind::Arc | DrawKind::Ellipse => Some(3),
            DrawKind::Polyline | DrawKind::Spline | DrawKind::Region | DrawKind::Mask => None,
            DrawKind::Sign(sign) => crate::signs::place::clicks(&sign.template()),
        }
    }

    /// The shape its lines are together; a line is a line.
    pub fn shape(self) -> Option<crate::document::ShapeKind> {
        use crate::document::ShapeKind;
        match self {
            DrawKind::Line | DrawKind::Sign(_) => None,
            DrawKind::Polyline => Some(ShapeKind::Polyline),
            DrawKind::Rectangle => Some(ShapeKind::Rectangle),
            DrawKind::Circle => Some(ShapeKind::Circle),
            DrawKind::Arc => Some(ShapeKind::Arc),
            DrawKind::Ellipse => Some(ShapeKind::Ellipse),
            DrawKind::Spline => Some(ShapeKind::Spline),
            DrawKind::Region => Some(ShapeKind::Region),
            DrawKind::Mask => Some(ShapeKind::Mask),
        }
    }

    /// The lines it draws through the points clicked so far (with fewer than it takes: what
    /// shows while the pointer looks for the next one).
    pub fn shape_lines(self, points: &[[f64; 2]]) -> Vec<[[f64; 2]; 2]> {
        let chain = |points: &[[f64; 2]]| points.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>();
        match (self, points) {
            (_, [] | [_]) => Vec::new(),
            (DrawKind::Polyline | DrawKind::Region | DrawKind::Mask | DrawKind::Sign(_), points) => chain(points),
            (DrawKind::Spline, points) => {
                // (clicked on its first point again: it runs on there as smooth)
                let closed = points.len() > 3 && points[0] == points[points.len() - 1];
                let through: Vec<glam::DVec2> = points[..points.len() - usize::from(closed)].iter().map(|q| glam::DVec2::from(*q)).collect();
                chain(&bim_core::curve::through(&through, closed).into_iter().map(|q| q.to_array()).collect::<Vec<_>>())
            }
            (DrawKind::Line | DrawKind::Rectangle | DrawKind::Circle, [a, b, ..]) => self.lines(*a, *b),
            (DrawKind::Arc, [a, b]) => vec![[*a, *b]],
            (DrawKind::Arc, [a, through, b, ..]) => {
                // the circle through the three; three in a line are a line
                let (ax, ay, bx, by, cx, cy) = (a[0], a[1], through[0], through[1], b[0], b[1]);
                let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
                let span = (cx - ax).hypot(cy - ay).max((bx - ax).hypot(by - ay));
                if d.abs() <= 1e-9 * span.max(1e-9) * span.max(1e-9) {
                    return vec![[*a, *b]];
                }
                let (a2, b2, c2) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
                let centre = [(a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d, (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d];
                let r = (ax - centre[0]).hypot(ay - centre[1]);
                let angle = |q: [f64; 2]| (q[1] - centre[1]).atan2(q[0] - centre[0]);
                let (from, mid, to) = (angle(*a), angle(*through), angle(*b));
                // the way round that passes the middle point
                let turn = |x: f64| x.rem_euclid(std::f64::consts::TAU);
                let sweep = if turn(mid - from) <= turn(to - from) { turn(to - from) } else { turn(to - from) - std::f64::consts::TAU };
                let chords = ((Self::CHORDS as f64 * sweep.abs() / std::f64::consts::TAU).ceil() as usize).max(2);
                let at = |k: usize| {
                    // its ends where they were clicked, to the last digit
                    if k == 0 {
                        return *a;
                    }
                    if k == chords {
                        return *b;
                    }
                    let t = from + sweep * k as f64 / chords as f64;
                    [centre[0] + r * t.cos(), centre[1] + r * t.sin()]
                };
                (0..chords).map(|k| [at(k), at(k + 1)]).collect()
            }
            (DrawKind::Ellipse, [centre, end]) => vec![[*centre, *end]],
            (DrawKind::Ellipse, [centre, end, side, ..]) => {
                let (ux, uy) = (end[0] - centre[0], end[1] - centre[1]);
                let major = ux.hypot(uy);
                if major <= 0.0 {
                    return Vec::new();
                }
                let (ux, uy) = (ux / major, uy / major);
                // how far the third point is from the first axis
                let minor = ((side[0] - centre[0]) * -uy + (side[1] - centre[1]) * ux).abs();
                let at = |k: usize| {
                    let t = std::f64::consts::TAU * (k % Self::CHORDS) as f64 / Self::CHORDS as f64;
                    let (x, y) = (major * t.cos(), minor * t.sin());
                    [centre[0] + x * ux - y * uy, centre[1] + x * uy + y * ux]
                };
                (0..Self::CHORDS).map(|k| [at(k), at(k + 1)]).collect()
            }
        }
    }

    /// The lines it draws from its first click `a` to its second `b` (a tool of more clicks:
    /// the line between them).
    pub fn lines(self, a: [f64; 2], b: [f64; 2]) -> Vec<[[f64; 2]; 2]> {
        match self {
            DrawKind::Line | DrawKind::Polyline | DrawKind::Arc | DrawKind::Ellipse | DrawKind::Spline | DrawKind::Region | DrawKind::Mask | DrawKind::Sign(_) => vec![[a, b]],
            DrawKind::Rectangle => {
                let corners = [a, [b[0], a[1]], b, [a[0], b[1]]];
                (0..4).map(|k| [corners[k], corners[(k + 1) % 4]]).collect()
            }
            DrawKind::Circle => {
                let r = (b[0] - a[0]).hypot(b[1] - a[1]);
                let at = |k: usize| {
                    let t = std::f64::consts::TAU * k as f64 / Self::CHORDS as f64;
                    [a[0] + r * t.cos(), a[1] + r * t.sin()]
                };
                (0..Self::CHORDS).map(|k| [at(k), at(k + 1)]).collect()
            }
        }
    }
}

/// A change to the type of the picked dimension (its style): every dimension of the type follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookEdit {
    /// How it marks the ends of its line.
    Tick(Tick),
    /// The unit it writes its figure in, with the decimals usual for that unit.
    Unit(DimensionUnit),
    Decimals(u8),
    /// The typeface: one of [`DIMENSION_FACES`].
    Font(&'static str),
    /// Whether the figure reads along the line.
    Aligned(bool),
    /// Its figures half a millimetre smaller, or larger.
    Smaller,
    Larger,
}

/// The typefaces a dimension type can be given.
const DIMENSION_FACES: [&str; 3] = [crate::typeface::ARIAL_NARROW, "Segoe UI", "Inter"];

/// A choice in a list of the dimension type: its value, and how the list says it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Said<T>(T, &'static str);

impl<T> std::fmt::Display for Said<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// Which witness line of `d` is under the pointer, as the place of its reference: the line from
/// the point it measures to the dimension line, within [`PICK`] pixels, the nearest first. `px`
/// puts a point of the drawing on screen; `offset` is how far the line stands off (pixels).
pub fn witness_at(d: &Dimension, px: &dyn Fn([f64; 2]) -> Option<Point>, offset: f32, pointer: Point) -> Option<usize> {
    witnesses(d, px, offset).into_iter().enumerate()
        .filter_map(|(i, line)| line.map(|[a, b]| (i, near(a, b, pointer))))
        .filter(|(_, off)| *off <= PICK)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The witness lines of `d` on screen, one to each of its references: from the point measured to
/// the dimension line.
pub(crate) fn witnesses(d: &Dimension, px: &dyn Fn([f64; 2]) -> Option<Point>, offset: f32) -> Vec<Option<[Point; 2]>> {
    let axis = d.axis();
    let origin = d.measured_ends()[0];
    d.references().map(|(q, _)| {
        let t = (q[0] - origin[0]) * axis[0] + (q[1] - origin[1]) * axis[1];
        let foot = px([origin[0] + axis[0] * t, origin[1] + axis[1] * t])?;
        let ahead = px([origin[0] + axis[0] * (t + 1.0), origin[1] + axis[1] * (t + 1.0)])? - foot;
        let run = (ahead.x * ahead.x + ahead.y * ahead.y).sqrt().max(1e-6);
        // to the left of the way it measures (the screen's y runs down)
        Some([px(q)?, foot + iced::Vector::new(ahead.y / run * offset, -ahead.x / run * offset)])
    }).collect()
}

/// What a click means while the witness lines of `d` are edited: on one, that goes (a dimension
/// keeps two); elsewhere, one is added at `at`.
pub fn witness_click(view: &Arc<str>, index: usize, d: &Dimension, hit: Option<usize>, at: [f64; 2]) -> Option<Message> {
    match hit {
        Some(_) if d.references().count() <= 2 => None,
        Some(k) => Some(Message::RemoveDimensionReference(view.clone(), index, k)),
        None => Some(Message::InsertDimensionReference(view.clone(), index, at)),
    }
}

/// The grips of the witness lines being edited, one where each measures from; `lit` is the one
/// under the pointer, that a click takes away.
pub(crate) fn draw_witness_grips(frame: &mut Frame, lines: &[Option<[Point; 2]>], lit: Option<usize>, accent: Color, paper: Color) {
    for (i, [at, foot]) in lines.iter().enumerate().filter_map(|(i, l)| Some((i, (*l)?))) {
        if lit == Some(i) {
            frame.stroke(&Path::line(at, foot), Stroke::default().with_color(accent).with_width(3.0));
        }
        let grip = Path::rectangle(Point::new(at.x - 4.0, at.y - 4.0), Size::new(8.0, 8.0));
        frame.fill(&grip, if lit == Some(i) { accent } else { paper });
        frame.stroke(&grip, Stroke::default().with_color(accent).with_width(1.5));
    }
}

/// A view's drawing in the model: the model point of its origin and the model directions of its
/// u and v (a floor plan: x and y at its cut; a section: along its line, and up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawingFrame {
    pub origin: Vec3,
    pub u: Vec3,
    pub v: Vec3,
}

impl DrawingFrame {
    /// The model point of drawing point `q`.
    pub fn world(&self, q: [f64; 2]) -> Vec3 {
        self.origin + self.u * q[0] as f32 + self.v * q[1] as f32
    }

    /// The drawing point a ray (from, direction) meets, if it meets the drawing's plane.
    pub fn drawing(&self, (from, dir): (Vec3, Vec3)) -> Option<[f64; 2]> {
        let n = self.u.cross(self.v);
        let towards = dir.dot(n);
        if towards.abs() < 1e-6 {
            return None;
        }
        let d = from + dir * ((self.origin - from).dot(n) / towards) - self.origin;
        Some([d.dot(self.u) as f64, d.dot(self.v) as f64])
    }
}

/// The elements selected on a view, each with its loops in the drawing.
pub type SelectedOutlines = Arc<Vec<(u64, Vec<Vec<[f64; 2]>>)>>;

/// The outlines last worked out, and what they were worked out for: the model, the view with what
/// it shows, and the elements.
pub type OutlinesSeen = Arc<std::sync::Mutex<Option<((usize, u64, String, [f64; 11], Vec<u64>), SelectedOutlines)>>>;

impl App {
    /// The elements selected as `view` sees them from outside, those it shows by a symbol or
    /// that stand outside what it shows left out.
    pub fn selected_outlines(&self, view: &str) -> SelectedOutlines {
        let picked: Vec<u64> = self.sel.items().iter().filter_map(|item| if let crate::app::Pickable::Element(id) = item { Some(*id) } else { None }).collect();
        let (Some(model), Some(frame)) = (self.model.as_ref().filter(|_| !picked.is_empty()), self.drawing_frame(view)) else { return Default::default() };
        // how far the view looks: along `way` from its origin
        let plan = self.document.plan(view);
        let (way, near, far) = match (plan, self.document.section(view)) {
            (Some(plan), _) => {
                let (low, high) = self.document.plan_range(plan).unwrap_or((f64::MIN, f64::MAX));
                (Vec3::Z, low - f64::from(frame.origin.z), high - f64::from(frame.origin.z))
            }
            (None, Some(s)) if s.level().is_none() && !s.is_isometric() => (Vec3::Z.cross(frame.u), 0.0, s.depth),
            _ => (Vec3::Z, f64::MIN, f64::MAX),
        };
        let [o, u, v] = [frame.origin, frame.u, frame.v].map(|p| p.to_array().map(f64::from));
        let key = (Arc::as_ptr(model) as usize, model.id, view.to_string(), [o[0], o[1], o[2], u[0], u[1], u[2], v[0], v[1], v[2], near, far], picked);
        let mut seen = self.outlines_seen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, outlines)) = seen.as_ref().filter(|(of, _)| *of == key) {
            return outlines.clone();
        }
        let outline = |id: u64| {
            if plan.is_some_and(|p| p.symbol_hits.iter().any(|h| h.element == id)) {
                return None;
            }
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            let mut triangles = Vec::new();
            for (l, first, count) in model.element_ranges(id) {
                let layer = &model.layers[l];
                for t in layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]).chunks_exact(3) {
                    let corner = |i: u32| layer.positions.get(3 * i as usize..3 * i as usize + 3).map(|p| Vec3::new(p[0], p[1], p[2]) - frame.origin);
                    let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) else { continue };
                    triangles.push([a, b, c].map(|p| {
                        let d = f64::from(p.dot(way));
                        (lo, hi) = (lo.min(d), hi.max(d));
                        glam::DVec2::new(p.dot(frame.u).into(), p.dot(frame.v).into())
                    }));
                }
            }
            if triangles.is_empty() || hi < near || lo > far {
                return None;
            }
            let loops = bim_core::silhouette::silhouette(&triangles);
            Some((id, loops.into_iter().map(|ring| ring.into_iter().map(|p| p.to_array()).collect()).collect()))
        };
        let outlines: SelectedOutlines = Arc::new(key.4.iter().filter_map(|id| outline(*id)).collect());
        *seen = Some((key, outlines.clone()));
        outlines
    }

    /// The drawing of a view in the model: a floor plan at its cut, x and y; a section along its
    /// line, u from its start and v up.
    pub fn drawing_frame(&self, path: &str) -> Option<DrawingFrame> {
        if let Some(plan) = self.document.plan(path) {
            let cut = self.document.cut_height(plan)?;
            return Some(DrawingFrame { origin: Vec3::new(0.0, 0.0, cut as f32), u: Vec3::X, v: Vec3::Y });
        }
        let [origin, u, v] = self.document.section(path)?.frame().map(|p| Vec3::from(p.map(|x| x as f32)));
        Some(DrawingFrame { origin, u, v })
    }

    /// Symbols can represent elements outside the 3D cut or on a deliberately
    /// suppressed solid layer. Resolve them before testing grids or triangles.
    pub fn plan_symbol_at(&self, x:f32, y:f32, width:f32, height:f32) -> Option<u64> {
        let path = self.shown_view()?;
        let plan = self.document.plan(path)?;
        if plan.symbol_hits.is_empty() { return None; }
        let frame = self.drawing_frame(path)?;
        let screen = self.screen(width,height);
        let point = |x| frame.drawing(screen.ray(Vec2::new(x,y))).map(glam::DVec2::from);
        let q = point(x)?;
        let tolerance = q.distance(point(x+PICK)?);
        plan.symbol_hits.iter().filter(|h| h.contains(q.to_array(),tolerance))
            .min_by(|a,b|q.distance_squared(a.centre.into()).total_cmp(&q.distance_squared(b.centre.into())))
            .map(|hit|hit.element)
    }

    /// The drawing view (a plan, section or elevation) whose tab shows in the workspace, no sheet
    /// over it; a 3D view's tab shows as the 3D view does.
    pub fn shown_view(&self) -> Option<&str> {
        (self.active_doc_sheet.is_none() && self.active_sheet.is_none() && self.active_draft.is_none()).then_some(())?;
        self.active_plan.as_deref().filter(|p| self.document.view_3d(p).is_none())
    }

    /// Whether a floor plan, section or sheet shows, to dimension and write on; and whether
    /// sections can be drawn there (a floor plan or a sheet).
    pub fn annotatable(&self) -> (bool, bool) {
        let sheet = self.active_doc_sheet.is_some();
        let view = self.shown_view();
        (sheet || view.is_some(), sheet || view.is_some_and(|v| self.document.plan(v).is_some()))
    }

    /// The drawing view (a plan, section or elevation) whose tab shows, no sheet over it.
    pub fn shown_drawing(&self) -> Option<Arc<str>> {
        self.shown_view().map(Arc::from)
    }

    /// The text a click of the text tool places: the one typed, else "Text".
    // (the coordinate tool writes [`coordinate_text`] instead)
    pub(crate) fn note_to_place(&self, l: Language) -> String {
        match self.note_text.trim() {
            "" => l.text("Tekst", "Text").to_string(),
            typed => typed.to_string(),
        }
    }

    /// The layer over the viewport with the dimensions and texts of the view shown.
    pub fn marks_layer(&self, p: Palette, l: Language) -> Option<ViewMarks> {
        let view = self.shown_view()?;
        let frame = self.drawing_frame(view)?;
        let (_, crop) = self.document.view_marks(view)?;
        let dimensions = self.document.view_dimensions(view);
        // sections are drawn on floor plans, and shown there
        let is_plan = self.document.plan(view).is_some();
        let rules = self.view_rules(view);
        let style = &self.document.view_presentation(view)["drawingStyle"];
        // a view that says itself how its grid lines and levels look draws them as signs, on paper
        // and over the model alike
        let own = self.own_look().map(|_| super::grid_runs::OwnLook {
            look: self.document.view_presentation(view)["look"].clone(),
            scale: self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE),
            runs: crate::signs::runs(&self.document, view, &self.view_datums(view)),
            editable: self.annotates && self.modeller.in_modeller,
        });
        // (a grid line picked is drawn apart, over the others)
        let picked = self.picked_grid_names();
        let all: Vec<_> = self.view_datums(view).into_iter().filter(|d| d.level.is_some() || !picked.contains(&d.name)).collect();
        let (art, sign_parts) = crate::signs::art_by_sign(&self.document, view, self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE), &all);
        Some(ViewMarks {
            view: Arc::from(view),
            frame,
            marks_crop: self.document.marks_crop(view),
            camera: self.camera,
            scale: self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE),
            styles: self.document.dimension_styles().to_vec(),
            dimensions: dimensions.iter().enumerate().filter(|(i, _)| self.crew.dimension_shown(view, *i)).map(|(_, d)| d.clone()).collect(),
            // its own texts and lines, then what the model says and draws on it by itself
            notes: self.document.view_notes(view)?.iter().chain(self.document.view_tags(view)).cloned().collect(),
            lines: self.document.view_lines(view).iter().chain(self.document.view_symbols(view)).copied().collect(),
            images: self.document.view_images(view).to_vec(),
            image: self.document.plan(view).and_then(|p| p.orthophoto.as_ref()).and_then(|p| p.image.placed(self.document.view_marks(view).and_then(|(_, crop)| crop), |q| q))
                .or_else(|| self.cuts.get(view)?.shade.as_ref()?.placed(crop, |q| q)),
            fills: self.document.view_fills(view).cloned().collect(),
            cut: self.cuts.get(view).cloned(),
            crop,
            crop_frame: self.crop_shown || self.mark_pick == Some(MarkPick::Crop),
            splitting: self.modeller.split,
            measuring: self.dimension_tool,
            chain: self.modeller.dimension_chain.as_ref().filter(|(path, i)| path.as_ref() == view && self.dimension_tool && *i < dimensions.len()).map(|(_, i)| *i),
            reference_index: self.reference_target.as_ref().and_then(|(path, i)|
                (path.as_ref() == view && self.mark_pick == Some(MarkPick::Dimension(*i))).then_some(*i)),
            noting: self.note_tool.then(|| self.note_to_place(l)),
            levelling: self.note_tool && self.level_tool && !is_plan,
            coordinating: self.note_tool && self.coordinate_tool && is_plan,
            labelling: self.label_tool.filter(|_| self.document.takes_labels(view)),
            heights: (self.document.reference_height(), self.document.level_basis()),
            spot_basis: self.spot_basis,
            level_hits: if self.annotates && self.modeller.in_modeller { self.level_hits(view) } else { Vec::new() },
            picked_level: self.picked_level.as_ref().and_then(|p| self.document.level(p)).map(|l| l.name.clone()),
            level_copying: self.annotates && self.level_copy.is_some() && self.picked_level.as_ref().is_some_and(|p| self.document.level(p).is_some()),
            cutting: self.section_tool && is_plan,
            sections_move: is_plan,
            clears_texts: self.document.clears_texts(view),
            sections: crate::drawing2d::plan_sections(&self.document, view),
            section_marks: crate::drawing2d::plan_section_marks(&self.document, view).into_iter().map(|(k, ..)| k).collect(),
            open_sections: self.document.sections().iter().enumerate().filter(|(_, s)| self.open_plans.iter().any(|p| p.path == s.path)).map(|(k, _)| k).collect(),
            grid: rules.grid,
            note_height: self.document.view_note_height(view),
            // as wide as on paper, as its grid lines and dimensions are; zoomed out no thinner than
            // can be seen, unless the view has weights of its own
            pens_of_cut: [
                (rules.cut.width, if style["cut_mm"].is_number() { 0.25 } else { LEAST_CUT }),
                (rules.beyond.width, if style["beyond_mm"].is_number() { 0.25 } else { LEAST_BEYOND }),
            ],
            // (in perspective the 3D view fills what is cut)
            hatch: self.camera.ortho && style["hatched"].as_bool().unwrap_or(true),
            word: l.text("Doorsnede", "Section"),
            pick: self.mark_pick,
            more: self.lines_picked(),
            also: self.marks_picked(),
            snaps: self.modeller.snaps,
            tracking: (self.modeller.in_modeller && is_plan).then_some(self.modeller.angles),
            shift: self.modifiers.shift(),
            // (a dimension lands on them in a section and an elevation too)
            snap_grids: if (is_plan && self.draw_tool.is_some() || self.dimension_tool || self.reference_target.is_some() || matches!(self.mark_pick, Some(MarkPick::Dimension(_)))) && self.modeller.snaps.grid {
                self.view_datums(view).into_iter().flat_map(|g| g.points().windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect()
            } else { Vec::new() },
            palette: p,
            on_paper: self.on_paper(),
            // on paper the view draws its grid lines and levels itself; over the model the
            // viewport does
            art,
            sign_parts,
            picked_sign: match self.mark_pick {
                Some(MarkPick::Sign(k)) => self.document.view_signs(view).get(k).map(|s| crate::signs::edit::resolved(&self.document, s)),
                _ => None,
            },
            own_fills: self.document.own_fills(view).len(),
            edits: self.annotates,
            datums: match (&own, self.on_paper()) {
                (_, false) => Vec::new(),
                (None, true) => self.view_datums(view),
                (Some(own), true) => {
                    let level = self.picked_level_now().map(|l| l.name.clone());
                    own.runs.iter().filter(|r| r.level.is_some() && Some(&r.name) == level.as_ref()).map(|r| crate::drawing2d::Datum2 { name: r.name.clone(), a: r.ends[0], b: r.ends[1], level: r.level, via: Vec::new(), bare: [false; 2] }).collect()
                }
            },
            own,
            picked_grids: self.picked_grid_names(),
            locked_grids: self.locked_grid_names(),
            grid_grips: if is_plan && self.on_paper() { self.grid_end_grips() } else { Vec::new() },
            drawing: self.draw_tool.filter(|_| self.annotates && !self.dimension_tool && !self.section_tool && !self.note_tool),
            own_lines: self.document.view_lines(view).len(),
            sign_ready: self.sign_ready(view),
            symbol_hits: self.document.plan(view).map(|p| p.symbol_hits.clone()).unwrap_or_default(),
            pens: self.document.detail_pens(view),
            shapes: self.document.view_shapes(view).to_vec(),
            transforming: self.modeller.grab.is_some() || self.modeller.edit.is_some() || self.modeller.transform.is_some() || self.modeller.offset.is_some() || self.modeller.pair_edit.is_some(),
            turnable: match self.mark_pick {
                // a level mark stays level, and what the program writes itself stands as it does
                Some(MarkPick::Note(k)) if self.document.view_notes(view).and_then(|n| n.get(k)).map_or(self.document.label_of_text(view, k).is_some(), |n| !n.level) => Some(k),
                _ => None,
            },
            leads: match self.mark_pick {
                Some(MarkPick::Note(k)) => self.document.label_of_text(view, k).and_then(|index| {
                    let label = self.document.view_labels(view).get(index)?;
                    let [x, y] = label.stands.0?;
                    // (one of an element that was read has a leader too where it was moved clear)
                    let has = label.leader.unwrap_or_else(|| label.nudge != [0.0, 0.0] && label.read.is_some() || self.document.label_types().iter().any(|t| t.name == label.ty && t.leader));
                    let [dx, dy] = label.tip.unwrap_or_default();
                    Some(Leads { text: k, label: index, end: has.then_some([x + dx, y + dy]) })
                }),
                _ => None,
            },
            outlines: self.selected_outlines(view),
            selected: self.sel.items().iter().filter_map(|item| if let crate::app::Pickable::Element(id) = item { Some(*id) } else { None }).collect(),
        })
    }

    /// The Drawing section of the right pane while a view's tab is shown in the Modeller: how the
    /// view shows (as on a sheet, laid in 3D), its standard dimensions and its export; and, for a
    /// dimension or text picked on it, what can be done with that.
    pub fn view_mark_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let view = self.shown_view()?;
        let (on_paper, laid) = (self.on_paper(), self.projected.contains(view));
        let hint = |line: &'static str| text(line).size(12).color(p.text_secondary);
        let is_plan = self.document.plan(view).is_some();
        let tool = |label: &'static str, on: bool, message: Message| -> Element<'static, Message> {
            button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(message).into()
        };
        let choices = |items: Vec<Element<'static, Message>>| -> Element<'static, Message> { Row::with_children(items).spacing(4).wrap().into() };
        let mut rows = iced::widget::Column::new().spacing(6);
        // a tool on: what it waits for, and the wording of a text to place
        if self.annotates && self.dimension_tool {
            let chaining = self.modeller.dimension_chain.as_ref().is_some_and(|(path, _)| path.as_ref() == view);
            rows = rows.push(hint(if chaining {
                l.text("Klik het volgende punt voor de ketting; Enter, Esc of de rechter muisknop sluit hem af.", "Click the next point of the chain; Enter, Esc or the right button ends it.")
            } else {
                l.text("Klik twee punten; ze springen naar de uiteinden van de lijnen. Daarna maakt elke klik de maat een schakel langer in een ketting. Esc breekt af.", "Click two points; they snap to the ends of the lines. Every click after that makes the dimension one link longer, a chain. Esc cancels.")
            }));
            // level or plumb as it starts, so a wall drawn a hair off true still reads its true
            // length; aligned measures along the line between the points
            rows = rows.push(hint(l.text("Soort maat", "Kind of dimension")));
            rows = rows.push(choices(vec![
                tool(l.text("Lineair (horizontaal of verticaal)", "Linear (level or plumb)"), !self.dimension_aligned, Message::DimensionAligned(false)),
                tool(l.text("Uitgelijnd (langs de lijn)", "Aligned (along the line)"), self.dimension_aligned, Message::DimensionAligned(true)),
            ]));
            if self.modeller.in_modeller && (is_plan || self.document.section(view).is_some_and(|s| s.is_upright())) {
                use crate::app::kinds::modeller::base::DimensionReference as R;
                let mine = self.modeller.dimension_reference;
                rows = rows.push(hint(l.text("Meet naar", "Measure to")));
                rows = rows.push(choices(vec![
                    tool(l.text("Waar geklikt", "As clicked"), mine == R::AsClicked, Message::DimensionReference(R::AsClicked)),
                    tool(l.text("Hartlijn muur", "Wall centre"), mine == R::Centre, Message::DimensionReference(R::Centre)),
                    tool(l.text("Muurvlakken", "Wall faces"), mine == R::Faces, Message::DimensionReference(R::Faces)),
                    tool(l.text("Stramienen", "Grid lines"), mine == R::Grids, Message::DimensionReference(R::Grids)),
                ]));
            }
        } else if self.annotates && self.section_tool && is_plan {
            rows = rows.push(hint(if self.camera_tool { l.text(
                "Klik waar de camera staat en waar hij naar kijkt.",
                "Click where the camera stands and what it looks at.",
            ) } else { l.text(
                "Klik het begin en eind van de doorsnede op een plattegrond; hij kijkt naar links.",
                "Click where the section starts and ends on a floor plan; it looks to the left.",
            ) }));
        } else if let Some(kind) = self.draw_tool.filter(|_| self.annotates) {
            rows = rows.push(hint(kind.hint(l)));
            if let DrawKind::Sign(sign) = kind {
                rows = self.sign_rows(rows, view, &self.sign_draft(sign), p, l);
            }
        } else if let Some(all) = self.label_tool.filter(|_| self.annotates && self.document.takes_labels(view)) {
            let types: Vec<String> = self.document.label_types().into_iter().map(|t| t.name).collect();
            let chosen = if self.label_type.is_empty() { types.first().cloned().unwrap_or_default() } else { self.label_type.clone() };
            rows = rows.push(hint(l.text("Labeltype", "Label type")));
            rows = rows.push(openaec_ui::design::a11y::menu::pick_list(types, Some(chosen.clone()), Message::LabelType).text_size(12).padding([3, 6]));
            rows = rows.push(self.label_type_rows(&chosen, p, l));
            rows = rows.push(hint(if all {
                l.text("Klik een element: alle elementen van die soort in deze weergave krijgen een label. Esc stopt.", "Click an element: every element of its kind in this view gets a label. Esc stops.")
            } else {
                l.text("Klik het element dat een label krijgt. Esc stopt.", "Click the element to label. Esc stops.")
            }));
        } else if self.annotates && self.note_tool && self.level_tool {
            rows = rows.push(hint(if is_plan {
                l.text("Een peilmaat staat in een doorsnede of een aanzicht: open er een.", "A level mark stands in a section or an elevation: open one.")
            } else {
                l.text("Klik het punt waarvan je de hoogte wilt tonen. Esc stopt.", "Click the point whose height it shows. Esc stops.")
            }));
            if !is_plan {
                rows = rows.push(hint(l.text("De maat zegt", "The mark says")));
                rows = rows.push(self.spot_basis_choice(p, l, self.spot_basis.unwrap_or(self.document.level_basis()), |b| Message::SpotBasis(Some(b))));
            }
        } else if self.annotates && self.note_tool {
            rows = rows.push(crate::app::view_props::said_field(text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
            rows = rows.push(hint(l.text("Klik waar de tekst komt.", "Click where the text goes.")));
        }
        // a fillet's radius or a chamfer's distance, typed here
        if let Some(e) = self.modeller.pair_edit.as_ref().filter(|e| e.kind.sized()) {
            let name = if e.kind == crate::app::drawn_edit::PairKind::Fillet { l.text("Straal (mm)", "Radius (mm)") } else { l.text("Afstand (mm)", "Distance (mm)") };
            rows = rows.push(hint(name));
            rows = rows.push(crate::app::view_props::said_field(text_input("100", &e.size).on_input(Message::PairSize).size(12).padding([3, 6]), name, &e.size));
        }
        match self.mark_pick.filter(|_| self.annotates) {
            Some(MarkPick::Note(k)) if k >= self.document.view_notes(view).map_or(0, |n| n.len()) => {
                if let Some(index) = self.document.label_of_text(view, k) {
                    rows = rows.push(self.label_rows(view, index, p, l));
                }
            }
            Some(MarkPick::Image(_)) => {
                rows = rows.push(hint(l.text("Sleep de afbeelding op zijn plek; een hoek maakt hem groter of kleiner.", "Drag the image into place; a corner sizes it.")));
                rows = rows.push(tool(l.text("Afbeelding verwijderen", "Remove image"), false, Message::RemoveMark));
            }
            Some(MarkPick::Note(k)) if self.document.view_notes(view).and_then(|n| n.get(k)).is_some_and(|n| n.level) => {
                // a level mark says its height, on the basis chosen for it
                let basis = self.document.view_notes(view).and_then(|n| n.get(k)).map_or(self.document.level_basis(), |n| if self.document.reference_height().is_some() { crate::document::level_text_basis(&n.text) } else { self.document.level_basis() });
                rows = rows.push(hint(l.text("De maat zegt", "The mark says")));
                let view: Arc<str> = Arc::from(view);
                rows = rows.push(self.spot_basis_choice(p, l, basis, move |b| Message::LevelMarkBasis(view.clone(), k, b)));
                rows = rows.push(tool(l.text("Maat verwijderen", "Remove mark"), false, Message::RemoveMark));
            }
            Some(MarkPick::Note(k)) => {
                rows = rows.push(crate::app::view_props::said_field(text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
                rows = rows.push(self.note_turn_row(view, k, p, l));
                rows = rows.push(tool(l.text("Tekst verwijderen", "Remove text"), false, Message::RemoveMark));
            }
            Some(pick @ (MarkPick::Sign(_) | MarkPick::Fill(_) | MarkPick::Crop)) => rows = rows.push(self.mark_fields(view, pick, p, l)),
            Some(MarkPick::Dimension(k)) => {
                rows = rows.push(self.dimension_value_field(view, k)).push(self.reference_controls(view, k, l));
                rows = rows.push(self.figure_rows(view, k, p, l));
                rows = rows.push(self.dimension_type_controls(view, k, p, l));
                rows = rows.push(choices(vec![tool(l.text("Andere kant", "Other side"), false, Message::FlipDimension), tool(l.text("Maat verwijderen", "Remove dimension"), false, Message::RemoveMark)]));
            }
            Some(MarkPick::Section(k)) => {
                if let Some(section) = self.document.sections().get(k) {
                    let depth = self.modeller.section_depth.clone().unwrap_or_else(|| section.depth.to_string());
                    rows = rows.push(text(section.name.clone()).size(12));
                    let (named, shown) = (l.text("Kijkdiepte (mm)", "View depth (mm)"), crate::document::shown_mm(&depth));
                    rows = rows.push(hint(named));
                    rows = rows.push(crate::app::view_props::said_field(text_input("", &shown).on_input(|s| Message::SectionDepth(crate::document::typed_mm(&s))).on_submit(Message::SectionDepthApply).size(12).padding([3, 6]), named, &shown));
                    rows = rows.push(choices(vec![
                        tool(l.text("Andere kijkrichting", "Flip direction"), false, Message::FlipSection(k)),
                        tool(l.text("Doorsnede openen", "Open section"), false, Message::OpenSection(k)),
                        tool(l.text("Doorsnede verwijderen", "Remove section"), false, Message::RemoveSection(Arc::from(section.path.as_str()))),
                    ]));
                    rows = rows.push(hint(l.text(
                        "Sleep een eind om de doorsnede te verplaatsen of te draaien; dubbelklik opent hem.",
                        "Drag an end to move or turn the section; a double click opens it.",
                    )));
                }
            }
            Some(MarkPick::Line(k)) => {
                // a line of a shape is picked with all of it, and says what it is
                use crate::document::ShapeKind;
                match self.document.shape_of(view, k).1 {
                    Some(kind) => {
                        let drew = match kind {
                            ShapeKind::Polyline => DrawKind::Polyline,
                            ShapeKind::Rectangle => DrawKind::Rectangle,
                            ShapeKind::Circle => DrawKind::Circle,
                            ShapeKind::Arc => DrawKind::Arc,
                            ShapeKind::Ellipse => DrawKind::Ellipse,
                            ShapeKind::Spline => DrawKind::Spline,
                            ShapeKind::Region => DrawKind::Region,
                            ShapeKind::Mask => DrawKind::Mask,
                        };
                        rows = rows.push(hint(drew.label(l)));
                        if matches!(kind,ShapeKind::Circle|ShapeKind::Arc) {
                            let run=self.document.shape_of(view,k).0;
                            if let Some(c)=self.document.view_lines(view).get(run).and_then(crate::document::Circular::from_edges) {
                                rows = rows.push(text(format!("{}  {:.2} mm",l.text("Straal","Radius"),c.radius*1000.)).size(12));
                                rows = rows.push(text(format!("{}  {:.2}, {:.2} mm",l.text("Middelpunt","Center"),c.center[0]*1000.,c.center[1]*1000.)).size(12));
                            }
                        }
                        rows = rows.push(tool(l.text("Vorm verwijderen", "Remove shape"), false, Message::RemoveMark));
                    }
                    None => rows = rows.push(tool(l.text("Lijn verwijderen", "Remove line"), false, Message::RemoveMark)),
                }
                // Offset on: its distance, typed here
                if let Some(typed) = &self.modeller.offset {
                    rows = rows.push(hint(l.text("Afstand van de offset (mm)", "Offset distance (mm)")));
                    rows = rows.push(crate::app::view_props::said_field(text_input("100", typed).on_input(Message::OffsetText).size(12).padding([3, 6]), l.text("Afstand van de offset (mm)", "Offset distance (mm)"), typed));
                }
            }
            // a level picked: its properties come first
            None if self.picked_level_now().is_some() && self.annotates => {
                if let Some(level_rows) = self.level_properties(p, l) {
                    rows = rows.push(level_rows);
                }
            }
            None => {
                rows = rows.push(choices(vec![
                    tool(l.text("Als op blad", "As on sheet"), on_paper, Message::DrawingOnPaper(!on_paper)),
                    tool(l.text("In 3D", "In 3D"), laid, Message::ProjectView(Arc::from(view))),
                ]));
                // the Viewer only looks: how the view shows, and its export
                if self.annotates {
                    rows = rows.push(tool(l.text("Standaard maatvoering", "Standard dimensions"), false, Message::StandardDimensions(Arc::from(view))));
                }
                rows = rows.push(self.export_control(p, l));
            }
        }
        Some(container(rows).padding([2, 8]).into())
    }

    /// The lines drawn on the view shown that are picked, each shape by its first line: the one
    /// picked by a click, and those a selection box took with it.
    pub fn lines_picked(&self) -> Vec<usize> {
        let (Some(view), Some(MarkPick::Line(first))) = (self.shown_view(), self.mark_pick) else { return Vec::new() };
        let own = self.document.view_lines(view).len();
        let mut picked: Vec<usize> = Vec::new();
        for k in std::iter::once(first).chain(self.more_marks.iter().copied()).filter(|k| *k < own) {
            let start = self.document.shape_of(view, k).0.start;
            if !picked.contains(&start) {
                picked.push(start);
            }
        }
        picked
    }

    /// Picks lines `lines` drawn on the view shown (none: lets a picked line go).
    pub(crate) fn set_lines_picked(&mut self, lines: Vec<usize>) {
        if lines.is_empty() {
            if matches!(self.mark_pick, Some(MarkPick::Line(_))) {
                self.mark_pick = None;
            }
            self.more_marks.clear();
            return;
        }
        self.mark_pick = Some(MarkPick::Line(lines[0]));
        self.more_marks = lines[1..].to_vec();
    }

    /// The dimensions and texts picked on the view shown: the one picked by a click, and those a
    /// selection box took.
    pub fn marks_picked(&self) -> Vec<MarkPick> {
        let (Some(view), Some(pick)) = (self.shown_view(), self.mark_pick) else { return Vec::new() };
        let dimensions = self.document.view_marks(view).map_or(0, |(d, _)| d.len());
        let notes = self.document.view_notes(view).map_or(0, |n| n.len());
        let mut picked = Vec::new();
        for mark in std::iter::once(pick).chain(self.boxed_marks.iter().copied()) {
            let there = match mark {
                MarkPick::Dimension(k) => k < dimensions,
                MarkPick::Note(k) => k < notes,
                _ => false,
            };
            if there && !picked.contains(&mark) {
                picked.push(mark);
            }
        }
        picked
    }

    /// Picks the lines, and the dimensions and texts, a selection box took.
    pub(crate) fn set_marks_picked(&mut self, lines: Vec<usize>, marks: Vec<MarkPick>) {
        if !matches!(self.mark_pick, Some(MarkPick::Section(_) | MarkPick::Image(_))) || !lines.is_empty() || !marks.is_empty() {
            self.mark_pick = marks.first().copied();
        }
        if !lines.is_empty() {
            self.set_lines_picked(lines);
        } else {
            self.more_marks.clear();
        }
        self.reference_target = None;
        self.modeller.dimension_value = None;
        self.modeller.dimension_type_name = None;
        // the field of a text shows the one picked
        if let (Some(MarkPick::Note(k)), Some(view)) = (self.mark_pick, self.shown_view()) {
            if let Some(note) = self.document.view_notes(view).and_then(|n| n.get(k)) {
                self.note_text = note.text.clone();
            }
        }
        self.boxed_marks = marks;
    }

    /// What can be changed of label `index` of floor plan `view`: its type, which way it stands, its
    /// leader, and the values of its element that are typed in the label.
    fn label_rows(&self, view: &str, index: usize, p: Palette, l: Language) -> Element<'static, Message> {
        use crate::app::LabelChange as C;
        use crate::document::LabelField;
        let Some(label) = self.document.view_labels(view).get(index) else { return iced::widget::Column::new().into() };
        let path: Arc<str> = Arc::from(view);
        let hint = |t: &'static str| text(t).size(11).color(p.text_secondary);
        let send = |change: C| Message::ChangeLabel(path.clone(), index, change);
        let tool = |name: &'static str, on: bool, change: C| -> Element<'static, Message> {
            button(text(name).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(send(change)).into()
        };
        let choices = |items: Vec<Element<'static, Message>>| Row::with_children(items).spacing(4).wrap();
        let names: Vec<String> = self.document.label_types().into_iter().map(|t| t.name).collect();
        let mine = names.iter().find(|n| **n == label.ty).cloned();
        let by_type = path.clone();
        let mut rows = iced::widget::Column::new().spacing(6).push(hint(l.text("Label", "Label"))).push(
            openaec_ui::design::a11y::menu::pick_list(names, mine, move |name| Message::ChangeLabel(by_type.clone(), index, C::Type(name))).text_size(12),
        );
        rows = rows.push(self.label_type_rows(&label.ty, p, l));
        for (field, value) in self.label_values(view, index) {
            let name = match field {
                LabelField::Name => l.text("Naam", "Name"),
                LabelField::Height => l.text("Hoogte (m)", "Height (m)"),
                LabelField::Grade => l.text("Sterkteklasse", "Strength class"),
                _ => l.text("Merk", "Mark"),
            };
            let typing = self.label_typed.as_ref().filter(|(v, k, f, _)| **v == *view && *k == index && *f == field).map(|(.., t)| t.clone());
            let shown = typing.unwrap_or(value);
            let (typed, given, done) = ((path.clone(), field.clone()), (path.clone(), field), shown.clone());
            rows = rows.push(hint(name)).push(crate::app::view_props::said_field(
                text_input("", &shown)
                    .on_input(move |t| Message::ChangeLabel(typed.0.clone(), index, C::Typing(typed.1.clone(), t)))
                    .on_submit(Message::ChangeLabel(given.0, index, C::Value(given.1, done)))
                    .size(12)
                    .padding([3, 6]),
                name,
                &shown,
            ));
        }
        use std::f64::consts::FRAC_PI_2;
        let turned = |angle: f64| label.angle.is_some_and(|a| (a - angle).abs() < 1e-6);
        rows = rows.push(hint(l.text("Stand", "Direction"))).push(choices(vec![
            tool(l.text("Volgens type", "By type"), label.angle.is_none(), C::Turn(None)),
            tool(l.text("Liggend", "Level"), turned(0.0), C::Turn(Some(0.0))),
            tool(l.text("Staand", "Upright"), turned(FRAC_PI_2), C::Turn(Some(FRAC_PI_2))),
        ]));
        rows = rows.push(hint(l.text("Aanwijslijn", "Leader"))).push(choices(vec![
            tool(l.text("Volgens type", "By type"), label.leader.is_none(), C::Leader(None)),
            tool(l.text("Met", "With"), label.leader == Some(true), C::Leader(Some(true))),
            tool(l.text("Zonder", "Without"), label.leader == Some(false), C::Leader(Some(false))),
        ]));
        rows.push(choices(vec![
            tool(l.text("Terug op zijn plek", "Back in place"), false, C::Home),
            tool(l.text("Label verwijderen", "Remove label"), false, C::Remove),
        ]))
        .into()
    }

    /// Removes the dimensions and texts picked on the view shown. False when none is.
    pub fn remove_marks_picked(&mut self) -> bool {
        // a label that is picked goes, and stays off when a rule placed it
        if let (Some(MarkPick::Note(k)), Some(view), None) = (self.mark_pick, self.shown_view().map(str::to_string), self.active_doc_sheet.as_ref()) {
            if let Some(index) = self.document.label_of_text(&view, k) {
                self.document.remove_label(&view, index);
                self.mark_pick = None;
                self.tag_plans();
                return true;
            }
        }
        let mut marks = self.marks_picked();
        let Some(view) = self.shown_view().map(str::to_string).filter(|_| !marks.is_empty() && self.active_doc_sheet.is_none()) else { return false };
        // from the last on, so the others keep their place
        marks.sort_unstable_by_key(|m| match m { MarkPick::Dimension(k) | MarkPick::Note(k) => std::cmp::Reverse(*k), _ => std::cmp::Reverse(0) });
        for mark in marks {
            match mark {
                MarkPick::Dimension(k) => { self.document.remove_dimension(&view, k); }
                MarkPick::Note(k) => { self.document.remove_note(&view, k); }
                _ => {}
            }
        }
        if !matches!(self.mark_pick, Some(MarkPick::Line(_))) {
            self.mark_pick = None;
        }
        self.boxed_marks.clear();
        true
    }

    /// What is drawn on the view shown that a selection box takes: the lines and shapes, each by
    /// its first line, and the dimensions and texts. Drawn to the right those that lie in it
    /// whole, to the left those it touches too.
    pub(crate) fn marks_in_box(&self, rect: (glam::Vec2, glam::Vec2), width: f32, height: f32) -> (Vec<usize>, Vec<MarkPick>) {
        let Some(marks) = self.marks_layer(self.theme.palette(), crate::app::standalone_language()) else { return Default::default() };
        let screen = marks.screen(Rectangle::new(Point::ORIGIN, Size::new(width.max(1.0), height.max(1.0))));
        let (lo, hi) = (rect.0.min(rect.1), rect.0.max(rect.1));
        let touching = rect.1.x < rect.0.x;
        let inside = |p: Point| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
        let corners = [Point::new(lo.x, lo.y), Point::new(hi.x, lo.y), Point::new(hi.x, hi.y), Point::new(lo.x, hi.y)];
        let crosses = |a: Point, b: Point, c: Point, d: Point| {
            let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        };
        let takes = |ends: &[(Point, Point)]| {
            let whole = !ends.is_empty() && ends.iter().all(|(a, b)| inside(*a) && inside(*b));
            whole || touching && ends.iter().any(|(a, b)| inside(*a) || inside(*b) || (0..4).any(|c| crosses(*a, *b, corners[c], corners[(c + 1) % 4])))
        };
        // (a view that is only looked at has nothing to pick)
        let mut drawn = Vec::new();
        for k in 0..marks.dimensions.len() {
            let mut lines: Vec<_> = marks.witness_lines(&screen, k).into_iter().flatten().map(|[a, b]| (a, b)).collect();
            lines.extend(marks.dimension_line(&screen, k));
            if takes(&lines) {
                drawn.push(MarkPick::Dimension(k));
            }
        }
        // the texts of its own: a tag goes with its element
        let texts = self.document.view_notes(&marks.view).map_or(0, |n| n.len());
        for k in 0..texts {
            let Some(b) = marks.note_box(&screen, k) else { continue };
            let c = [Point::new(b.x, b.y), Point::new(b.x + b.width, b.y), Point::new(b.x + b.width, b.y + b.height), Point::new(b.x, b.y + b.height)];
            if takes(&[(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])]) {
                drawn.push(MarkPick::Note(k));
            }
        }
        let own = marks.own_lines.min(marks.lines.len());
        let mut taken = Vec::new();
        let mut k = 0;
        while k < own {
            let run = marks.run_of(k);
            let ends: Vec<(Point, Point)> = marks.lines[run.start..run.end.min(own)].iter().filter_map(|g| marks.px(&screen, g[0]).zip(marks.px(&screen, g[1]))).collect();
            if (touching || ends.len() == run.len()) && takes(&ends) {
                taken.push(run.start);
            }
            k = run.end.max(k + 1);
        }
        (taken, drawn)
    }

    /// Removes the lines and shapes drawn on the view shown that are picked. False when none is.
    pub fn remove_lines_picked(&mut self) -> bool {
        let mut lines = self.lines_picked();
        let Some(view) = self.shown_view().map(str::to_string).filter(|_| !lines.is_empty() && self.active_doc_sheet.is_none()) else { return false };
        // from the last on, so the others keep their place
        lines.sort_unstable();
        for k in lines.into_iter().rev() {
            self.document.remove_view_line(&view, k);
        }
        self.mark_pick = None;
        self.more_marks.clear();
        true
    }

    pub fn reference_controls(&self, view: &str, index: usize, l: Language) -> Element<'static, Message> {
        use iced::widget::column;
        use openaec_ui::design::a11y::menu::pick_list;
        let path: Arc<str> = Arc::from(view);
        let target = (path.clone(), index);
        let armed = self.reference_target.as_ref() == Some(&target);
        let caption = if armed {
            l.text("Hulplijnen klaar", "Finish witness lines")
        } else {
            l.text("Hulplijnen bewerken", "Edit witness lines")
        };
        let mut controls = column![button(text(caption).size(12))
            .on_press(Message::ArmDimensionReference((!armed).then_some(target)))].spacing(4);
        if armed {
            controls = controls.push(text(l.text(
                "Klik een lijn of punt om een hulplijn toe te voegen, klik een hulplijn om hem weg te halen. Esc of Enter: klaar.",
                "Click a line or a point to add a witness line, click a witness line to take it away. Esc or Enter: done.",
            )).size(11));
        }
        if let Some(dimension) = self.document.view_marks(view).and_then(|(dims, _)| dims.get(index)) {
            // whether it follows the model, or stands where it was put
            if self.modeller.in_modeller {
                let held = dimension.holds_on();
                controls = controls.push(text(if held {
                    l.text("Vast aan het model: de meetpunten gaan mee met de elementen. Verplaatsen schuift de maatlijn.", "Fixed to the model: the points measured go with the elements. Move shifts the dimension line.")
                } else {
                    l.text("Los van het model: Verplaatsen neemt de hele maat mee.", "Loose from the model: Move takes the whole dimension along.")
                }).size(11));
                controls = controls.push(button(text(if held { l.text("Losmaken", "Release") } else { l.text("Vastmaken aan het model", "Fix to the model") }).size(12))
                    .on_press(Message::HoldDimension(path.clone(), index, !held)));
                // what it keeps as it is: the elements it holds on to move for it
                if held {
                    use crate::document::Keep;
                    let (equal, locked) = (dimension.keep() == Some(&Keep::Equal), matches!(dimension.keep(), Some(Keep::Locked(_))));
                    let check = |on: bool, label: &'static str, equal: bool| {
                        use openaec_ui::design::a11y::{node, Node, Role};
                        let path = path.clone();
                        node(iced::widget::checkbox(on).label(label).size(14).text_size(12).on_toggle(move |_| Message::KeepDimension(path.clone(), index, equal)), Node::new(Role::CheckBox, label).checked(on))
                    };
                    if dimension.references().count() > 2 {
                        controls = controls.push(check(equal, l.text("Gelijk verdelen (EQ)", "Divide equally (EQ)"), true));
                    }
                    controls = controls.push(check(locked, l.text("Vergrendeld: de maat blijft", "Locked: the dimension stays"), false));
                    if dimension.broken() {
                        controls = controls.push(text(l.text("De elementen kunnen deze maat niet volgen.", "The elements cannot follow this dimension.")).size(11));
                    }
                }
            }
            let choices: Vec<_> = dimension.references().enumerate().map(|(i, (at, _))| ReferenceChoice(i, at)).collect();
            if choices.len() > 2 {
                controls = controls.push(button(text(l.text("Totaalmaat buiten ketting", "Add outside overall dimension")).size(12))
                    .on_press(Message::AddChainTotal(path.clone(), index)));
                controls = controls.push(pick_list(choices, None::<ReferenceChoice>, move |r|
                    Message::RemoveDimensionReference(path.clone(), index, r.0))
                    .placeholder(l.text("Hulplijn verwijderen...", "Remove witness line...")).text_size(12));
            }
        }
        controls.into()
    }

    /// The type of dimension `index` of `view` in the pane: its name, the unit and the decimals of
    /// its figure, its end marks, its letters. A change counts for every dimension of the type.
    pub fn dimension_type_controls(&self, view: &str, index: usize, p: Palette, l: Language) -> Element<'static, Message> {
        use iced::widget::column;
        use openaec_ui::design::a11y::menu::pick_list;
        let Some(at) = self.document.view_marks(view).and_then(|(d, _)| d.get(index)).map(|d| d.style) else { return iced::widget::Space::new().into() };
        let style = self.document.dimension_style(at);
        let hint = |words: String| text(words).size(11).color(p.text_secondary);
        let line = |name: &'static str, field: Element<'static, Message>| -> Element<'static, Message> {
            iced::widget::row![container(text(name).size(12).color(p.text_secondary)).width(92), field].spacing(4).align_y(Center).into()
        };
        let ticks = [
            Said(Tick::Slash, l.text("Streepje", "Slash")),
            Said(Tick::Arrow, l.text("Pijl", "Arrow")),
            Said(Tick::Dot, l.text("Stip", "Dot")),
            Said(Tick::Ring, l.text("Ring", "Ring")),
            Said(Tick::None, l.text("Geen eindteken", "No end mark")),
        ];
        let units = DimensionUnit::ALL.map(|u| Said(u, u.key()));
        let decimals: Vec<Said<u8>> = ["0", "1", "2", "3"].into_iter().zip(0..).map(|(word, n)| Said(n, word)).collect();
        let reads = [Said(false, l.text("Horizontaal", "Horizontal")), Said(true, l.text("Langs de maatlijn", "Along the line"))];
        let face = style.font_family.as_deref().and_then(|f| DIMENSION_FACES.into_iter().find(|k| *k == f));
        // the standard type keeps its name: a dimension that names no type has it
        let name: Element<'static, Message> = if at == 0 {
            text(style.name.clone()).size(12).into()
        } else {
            let now = self.modeller.dimension_type_name.as_ref().unwrap_or(&style.name);
            crate::app::view_props::said_field(text_input("", now).on_input(Message::DimensionTypeName).on_submit(Message::DimensionTypeNameApply).size(12).padding([3, 6]), l.text("Naam", "Name"), now).into()
        };
        let step = |word: &'static str, edit: LookEdit| button(text(word).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::DimensionLook(edit));
        let height = style.font_size_pt.map_or_else(|| format!("{:.1} mm", style.size * 1000.0), |pt| format!("{pt:.1} pt"));
        column![
            hint(l.text("Maattype (geldt voor alle maten van dit type)", "Dimension type (counts for every dimension of this type)").to_string()),
            line(l.text("Naam", "Name"), name),
            line(l.text("Eenheid", "Unit"), pick_list(units.to_vec(), units.into_iter().find(|u| u.0 == style.unit), |u| Message::DimensionLook(LookEdit::Unit(u.0))).text_size(12).into()),
            line(l.text("Decimalen", "Decimals"), pick_list(decimals.clone(), decimals.into_iter().find(|d| d.0 == style.decimals), |d| Message::DimensionLook(LookEdit::Decimals(d.0))).text_size(12).into()),
            line(l.text("Eindteken", "End mark"), pick_list(ticks.to_vec(), ticks.into_iter().find(|t| t.0 == style.tick), |t| Message::DimensionLook(LookEdit::Tick(t.0))).text_size(12).into()),
            line(l.text("Lettertype", "Typeface"), pick_list(DIMENSION_FACES.to_vec(), face, |f| Message::DimensionLook(LookEdit::Font(f))).placeholder(l.text("Standaard", "Default")).text_size(12).into()),
            line(l.text("Letterhoogte", "Text height"), iced::widget::row![step("A−", LookEdit::Smaller), text(height).size(12), step("A+", LookEdit::Larger)].spacing(6).align_y(Center).into()),
            line(l.text("Cijfers", "Figures"), pick_list(reads.to_vec(), reads.into_iter().find(|r| r.0 == style.aligned_text), |r| Message::DimensionLook(LookEdit::Aligned(r.0))).text_size(12).into()),
            self.dimension_size_rows(style, p, l),
        ].spacing(6).into()
    }

    /// Enter in the name of the picked dimension's type: the type is called that, unless another
    /// is.
    pub fn apply_dimension_type_name(&mut self) {
        let Some(name) = self.modeller.dimension_type_name.take() else { return };
        let Some((view, k)) = self.picked_dimension() else { return };
        if let Some(at) = self.document.view_marks(&view).and_then(|(d, _)| d.get(k)).map(|d| d.style) {
            self.document.rename_dimension_style(at, &name);
        }
    }

    /// Moves what is picked on the view with `pick`: all a selection box took, when that is among it.
    pub fn shift_marks(&mut self, view: &str, pick: MarkPick, d: [f64; 2]) {
        self.shift_mark(view, pick, d);
        let others = self.marks_picked();
        if others.contains(&pick) || matches!(pick, MarkPick::Line(_)) {
            for other in others.into_iter().filter(|m| *m != pick) {
                self.shift_mark(view, other, d);
            }
            if !matches!(pick, MarkPick::Line(_)) {
                if let Some(first) = self.lines_picked().first().copied() {
                    self.shift_mark(view, MarkPick::Line(first), d);
                }
            }
        }
    }

    pub fn shift_mark(&mut self, view: &str, pick: MarkPick, d: [f64; 2]) {
        if !d.iter().all(|v| v.is_finite()) { return; }
        let translate = |q: [f64; 2]| [q[0]+d[0],q[1]+d[1]];
        match pick {
            MarkPick::Line(k) => {
                let mut picked = self.lines_picked();
                if picked.is_empty() { picked.push(k); }
                for index in picked {
                    let run = self.document.shape_of(view,index).0;
                    self.document.map_view_lines(view,run,false,&translate);
                }
            }
            MarkPick::Dimension(k) => {
                if let Some(dim) = self.document.dimension_mut(view,k) { dim.shift(d); }
            }
            MarkPick::Note(k) => {
                let Some(notes) = self.document.view_notes(view) else { return };
                if let Some(n) = notes.get(k) {
                    self.document.move_note(view, k, translate(n.at));
                } else if let Some(tag) = self.document.view_tags(view).get(k - notes.len()) {
                    if self.document.move_view_tag(view, k, translate(tag.at)) { self.tag_plans(); }
                }
            }
            MarkPick::Section(_) => {}
            MarkPick::Sign(k) => {
                if let Some(sign) = self.document.view_signs(view).get(k).map(|s| crate::signs::edit::mapped(s, &translate)) {
                    self.document.set_sign(view, k, sign);
                }
            }
            MarkPick::Fill(k) => {
                if let Some(mut fill) = self.document.own_fills(view).get(k).cloned() {
                    fill.loops.iter_mut().flatten().for_each(|q| *q = translate(*q));
                    self.document.set_fill(view, k, Some(fill));
                }
            }
            MarkPick::Crop => {
                if let Some((lo, hi)) = self.document.view_marks(view).and_then(|(_, crop)| crop) {
                    if self.document.set_crop(view, Some((translate(lo), translate(hi)))) {
                        self.tag_plans();
                        self.fit_plan_section(view);
                    }
                }
            }
            MarkPick::Image(k) => {
                if let Some([lo, hi]) = self.document.view_images(view).get(k).map(|i| i.bounds) {
                    self.document.place_view_image(view, k, [translate(lo), translate(hi)]);
                }
            }
        }
    }

    /// Picks a dimension or text of the view shown; a picked text's wording can then be edited.
    pub fn pick_mark(&mut self, pick: Option<MarkPick>) {
        if pick.is_some() {
            self.sel.set(None);
            self.selection_changed();
        }
        self.reference_target = None;
        self.mark_pick = pick;
        self.note_edit = self.note_edit.filter(|k| pick == Some(MarkPick::Note(*k)));
        if pick.is_some() {
            self.let_go_level();
        }
        self.more_marks.clear();
        self.boxed_marks.clear();
        self.modeller.dimension_value = None;
        self.modeller.mark_typed = None;
        self.modeller.dimension_typed = None;
        self.modeller.figure_typed = None;
        self.modeller.dimension_type_name = None;
        if let (Some(MarkPick::Note(k)), Some(view)) = (pick, self.shown_view()) {
            if let Some(note) = self.document.view_notes(view).and_then(|n| n.get(k)) {
                self.note_text = note.text.clone();
            }
        }
    }

    /// Types into text `k` of the view shown where it stands: it is picked, and a field over it
    /// holds its wording, all of it selected. A tag says what its element says, so it has none.
    pub fn edit_note(&mut self, k: usize) -> iced::Task<Message> {
        self.pick_mark(Some(MarkPick::Note(k)));
        let own = self.shown_view().and_then(|view| self.document.view_notes(view)).is_some_and(|n| n.get(k).is_some_and(|n| !n.level));
        if !own || !self.annotates {
            return iced::Task::none();
        }
        self.note_edit = Some(k);
        iced::widget::operation::focus(NOTE_FIELD).chain(iced::widget::operation::select_all(NOTE_FIELD))
    }

    /// The field over the text typed into where it stands: as wide as the text and a little more.
    pub fn note_edit_field(&self, p: Palette, l: Language) -> Option<Element<'_, Message>> {
        let k = self.note_edit.filter(|k| self.mark_pick == Some(MarkPick::Note(*k)))?;
        let marks = self.marks_layer(p, l)?;
        let (w, h) = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
        let screen = marks.screen(Rectangle::new(Point::ORIGIN, iced::Size::new(w, h)));
        let on = marks.note_box(&screen, k)?;
        let size = on.height.clamp(12.0, 28.0);
        let width = (on.width + 4.0 * size).clamp(140.0, (w - 8.0).max(140.0));
        let left = (on.x - 6.0).clamp(0.0, (w - width).max(0.0));
        let top = (on.y + (on.height - size) / 2.0 - 5.0).clamp(0.0, (h - size - 12.0).max(0.0));
        let field = text_input(l.text("Tekst", "Text"), &self.note_text)
            .id(NOTE_FIELD)
            .on_input(Message::NoteText)
            .on_submit(Message::NoteEditDone)
            .size(size)
            .padding([4, 6])
            .width(width);
        Some(container(field).padding(iced::Padding { top, left, ..iced::Padding::ZERO }).into())
    }

    /// The crop of the view shown, if it has one.
    pub fn shown_crop(&self) -> Option<([f64; 2], [f64; 2])> {
        self.document.view_marks(self.shown_view()?).and_then(|(_, crop)| crop)
    }

    /// Crops the view shown, or shows all of it again. Cropped anew it has the crop it had, or
    /// else a frame about all it draws, to drag in from there; its frame then stands to be seen.
    pub fn toggle_crop_view(&mut self) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        let next = match self.shown_crop() {
            Some(crop) => {
                self.crop_kept.insert(view.clone(), crop);
                None
            }
            None => {
                // about what its cut draws; a plan not cut yet: about the model
                let drawn = self.cuts.get(&view).and_then(|c| c.extent).map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
                let model = || {
                    self.document.plan(&view)?;
                    let b = crate::app::SectionBox::around(&self.world_bounds()?);
                    Some(([f64::from(b.min.x), f64::from(b.min.y)], [f64::from(b.max.x), f64::from(b.max.y)]))
                };
                let about = drawn.or_else(model).map(|(lo, hi)| (lo.map(|v| v - CROP_MARGIN), hi.map(|v| v + CROP_MARGIN)));
                let Some(crop) = self.crop_kept.get(&view).copied().or(about) else { return };
                Some(crop)
            }
        };
        if self.document.set_crop(&view, next) {
            self.crop_shown |= next.is_some();
            self.tag_plans();
            self.fit_plan_section(&view);
        }
    }

    /// Asks for an image (PNG or JPEG) to lay on the floor plan shown, or for a drawing (DWG,
    /// DXF, PDF) to lay under its level.
    pub fn insert_image(&mut self) -> iced::Task<Message> {
        let Some(view) = self.shown_view().filter(|v| self.document.plan(v).is_some()).map(Arc::<str>::from) else { return iced::Task::none() };
        let level: Arc<str> = self.document.plan(&view).map(|p| Arc::from(p.level.as_str())).unwrap_or_else(|| Arc::from(""));
        let dialog = rfd::AsyncFileDialog::new().set_title("Insert").add_filter("PNG, JPEG, PDF, DWG, DXF", &["png", "jpg", "jpeg", "pdf", "dwg", "dxf"]);
        iced::Task::perform(
            async move {
                let file = dialog.pick_file().await?;
                let name = file.file_name();
                let bytes = file.read().await;
                let lower = name.to_ascii_lowercase();
                Some(if [".png", ".jpg", ".jpeg"].iter().any(|e| lower.ends_with(e)) {
                    Message::ImageRead(view, bytes)
                } else {
                    // a drawing: its lines under the level of the plan, as from the Levels tab
                    Message::UnderlayRead(level, name.clone(), crate::underlay::read(&name, &bytes))
                })
            },
            std::convert::identity,
        )
        .and_then(iced::Task::done)
    }

    /// Lays the image read on `view`: in the middle of what the view shows, as large as it is on
    /// paper at 96 dots an inch at the view's scale, and picked, to move and size from there.
    pub fn image_read(&mut self, view: &str, bytes: Vec<u8>) {
        let middle = [f64::from(self.camera.target.x), f64::from(self.camera.target.y)];
        // its bounds are given once its pixels are known
        let image = match crate::raster::PlacedImage::new(bytes, [[0.0, 0.0], [1.0, 1.0]]) {
            Ok(image) => image,
            Err(e) => {
                self.status = crate::app::Status::Error(e);
                return;
            }
        };
        let scale = self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE);
        let per_pixel = 0.0254 / 96.0 * scale;
        let (w, h) = (f64::from(image.pixels[0]) * per_pixel, f64::from(image.pixels[1]) * per_pixel);
        let bounds = [[middle[0] - w / 2.0, middle[1] - h / 2.0], [middle[0] + w / 2.0, middle[1] + h / 2.0]];
        let Some(k) = self.document.add_view_image(view, image) else { return };
        self.document.place_view_image(view, k, bounds);
        if self.shown_view() == Some(view) {
            self.pick_mark(Some(MarkPick::Image(k)));
        }
    }

    /// Removes what is picked on the view shown.
    pub fn remove_mark(&mut self) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        match self.mark_pick.take() {
            Some(MarkPick::Dimension(k)) => {
                self.document.remove_dimension(&view, k);
            }
            Some(MarkPick::Note(k)) => {
                self.document.remove_note(&view, k);
            }
            Some(MarkPick::Line(k)) => {
                self.document.remove_view_line(&view, k);
            }
            Some(MarkPick::Image(k)) => {
                self.document.remove_view_image(&view, k);
            }
            Some(MarkPick::Sign(k)) => {
                self.document.remove_sign(&view, k);
            }
            Some(MarkPick::Fill(k)) => {
                self.document.set_fill(&view, k, None);
            }
            // (the view shows all again, and cropped anew it has this crop)
            Some(MarkPick::Crop) => {
                if self.shown_crop().is_some() {
                    self.toggle_crop_view();
                }
            }
            // a section is removed with its own button, not with Delete over its mark
            Some(pick @ MarkPick::Section(_)) => self.mark_pick = Some(pick),
            None => {}
        }
    }

    /// Gives a view its standard dimensions, outside its drawing: a floor plan its overall width
    /// below and depth on the left, a section or elevation its overall width below and height on
    /// the left. Where grids (a plan) or grids and levels (a section) divide a side, a chain
    /// between them goes on first and the overall dimension 1 m further out. The heights stand clear
    /// of the figures at the level lines. A cropped view is dimensioned over what it shows, and a
    /// detail over what is cut in it (see [`Self::detail_dimensions`]). A dimension the view has
    /// already is not made twice. A pile plan also says where its piles stand, a structural plan how
    /// the walls of its cores do. Gives how many were added.
    pub fn standard_dimensions(&mut self, view: &str) -> usize {
        self.cut_view(view);
        if let Some(rows) = self.detail_dimensions(view) {
            return self.add_dimension_rows(view, rows);
        }
        let drawn = self.cuts.get(view).and_then(|c| c.extent).map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
        // (piles drawn as symbols are not in the cut: a plan with nothing else is as large as they stand)
        let piles = || {
            let piles = self.plan_piles(view);
            let first = *piles.first()?;
            let (lo, hi) = piles.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            Some((lo.to_array(), hi.to_array()))
        };
        let Some((mut lo, mut hi)) = drawn.or_else(piles) else { return 0 };
        let crop = self.document.view_marks(view).and_then(|(_, crop)| crop);
        if let Some((from, to)) = crop {
            for i in 0..2 {
                (lo[i], hi[i]) = (lo[i].max(from[i]), hi[i].min(to[i]));
            }
            if lo[0] >= hi[0] || lo[1] >= hi[1] {
                return 0;
            }
        }
        let grids = self.model.as_ref().map_or(&[][..], |m| &m.project.grids[..]);
        // where grids (and levels) divide the drawing along u and along v
        let (along_u, along_v): (Vec<f64>, Vec<f64>) = if self.document.plan(view).is_some() {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for g in grids.iter().filter(|g| !g.is_curved()) {
                let (dx, dy) = ((g.b[0] - g.a[0]) as f64, (g.b[1] - g.a[1]) as f64);
                let run = dx.hypot(dy);
                if run < 1e-6 {
                    continue;
                }
                if dx.abs() / run < 0.02 {
                    xs.push((g.a[0] + g.b[0]) as f64 / 2.0);
                } else if dy.abs() / run < 0.02 {
                    ys.push((g.a[1] + g.b[1]) as f64 / 2.0);
                }
            }
            // without a grid line to measure from, the piles of a pile plan divide the sides
            if grids.is_empty() {
                let piles = self.plan_piles(view);
                xs.extend(piles.iter().map(|p| p.x));
                ys.extend(piles.iter().map(|p| p.y));
            }
            (xs, ys)
        } else if let Some(s) = self.document.section(view).filter(|s| s.is_upright()) {
            let (along, _) = s.axes();
            // where the grids cross the section's line, as u along it
            let us = grids.iter().flat_map(|g| crate::app::common::grids::grid_crossings(s, along, g));
            (us.collect(), self.document.levels().iter().map(|l| l.elevation).collect())
        } else {
            return 0;
        };
        // where the heights go: left of the drawing, and of the level lines with their figures
        // (as wide as those are on paper, less how far a dimension stands off what it measures)
        const FIGURES: f64 = 0.004;
        let side = self.document.section(view).filter(|s| s.is_upright()).map_or(lo[0], |s| {
            let (along, _) = s.axes();
            let levels = self.section_datums(s, &[]).into_iter().filter(|d| matches!(d.kind, crate::annotations::DatumKind::Level(_)));
            levels.map(|d| (f64::from(d.line.a[0]) - s.from[0]) * along[0] + (f64::from(d.line.a[1]) - s.from[1]) * along[1] - FIGURES * s.scale).fold(lo[0], f64::min)
        });
        // the divisions within a side (with its ends); none when they are only its ends
        let past = if crop.is_some() { 0.0 } else { 0.5 };
        let chain = |mut at: Vec<f64>, from: f64, to: f64| -> Vec<f64> {
            at.retain(|v| (from - past..=to + past).contains(v));
            at.extend([from, to]);
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < 0.001);
            if at.len() <= 2 { Vec::new() } else { at }
        };
        // the grid of a building in an arc: the sides of a box about it say nothing
        let fan = if self.document.plan(view).is_some() { crate::app::common::grids::fanned_dimensions(grids) } else { Vec::new() };
        if !fan.is_empty() && along_u.len() < 2 && along_v.len() < 2 {
            let (piles, cores) = (self.pile_rows(view, grids), self.core_rows(view, lo, hi));
            return self.add_dimension_rows(view, fan.into_iter().chain(piles).chain(cores).collect());
        }
        let (below, left) = (chain(along_u, lo[0], hi[0]), chain(along_v, lo[1], hi[1]));
        let mut rows = Vec::new();
        if !below.is_empty() {
            rows.push(below.iter().rev().map(|&x| [x,lo[1]]).collect::<Vec<_>>());
        }
        let y = lo[1] - if below.is_empty() { 0.0 } else { 1.0 };
        rows.push(vec![[hi[0],y], [lo[0],y]]);
        if !left.is_empty() {
            rows.push(left.iter().map(|&y| [side,y]).collect());
        }
        let x = side - if left.is_empty() { 0.0 } else { 1.0 };
        rows.push(vec![[x,lo[1]], [x,hi[1]]]);
        // (one row of piles is as deep as nothing)
        rows.retain(|r| r.first().zip(r.last()).is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.001));
        let mut rows: Vec<GridRow> = rows.into_iter().map(|r| (r, crate::document::DIMENSION_OFFSET)).collect();
        // the distances between grid lines that fan out or run about one centre
        if self.document.plan(view).is_some() {
            rows.extend(fan);
            rows.extend(self.pile_rows(view, grids));
            rows.extend(self.core_rows(view, lo, hi));
        }
        self.add_dimension_rows(view, rows)
    }

    /// How the walls stand that structural plan `view`, which reaches from `lo` to `hi`, cuts
    /// through and that make a core; nothing for another plan.
    fn core_rows(&self, view: &str, lo: [f64; 2], hi: [f64; 2]) -> Vec<GridRow> {
        let plan = self.document.plan(view).filter(|p| p.kind == crate::document::PlanKind::Structural && self.view_kind(view).is_none_or(|kind| kind.key != "pile-plan"));
        let Some((plan, level)) = plan.and_then(|p| Some((p, self.document.level(&p.level)?))) else { return Vec::new() };
        let cut = level.elevation + plan.cut;
        let model = &self.modeller.model;
        let walls: Vec<_> = model.iter().filter_map(|e| match e.shape_in_project(&model.grid) {
            bim_core::Shape::Planar(def) => match def.form {
                bim_core::element::PlanarForm::Wall { start, end, base, height } if base < cut && cut < base + height => {
                    let open = def.openings.iter().filter(|o| (o.sill..o.sill + o.height).contains(&(cut - base))).map(|o| [o.along, o.along + o.width]).collect();
                    Some(crate::app::drawings::core_dimensions::PlanWall { start, end, half: def.thickness / 2.0, open })
                }
                _ => None,
            },
            _ => None,
        }).filter(|w| [w.start, w.end].iter().any(|p| (lo[0]..=hi[0]).contains(&p.x) && (lo[1]..=hi[1]).contains(&p.y))).collect();
        crate::app::drawings::core_dimensions::core_dimensions(&walls, [hi[0] - lo[0], hi[1] - lo[1]])
    }

    /// Where the piles of pile plan `view` stand between `grids`; nothing for another plan.
    fn pile_rows(&self, view: &str, grids: &[crate::model::GridLine]) -> Vec<GridRow> {
        let scale = self.document.plan(view).map_or(crate::document::SHEET_SCALE, |plan| plan.scale);
        crate::app::drawings::pile_dimensions::pile_dimensions(&self.plan_piles(view), grids, scale)
    }

    /// Where the piles stand that pile plan `view` shows; none for another plan.
    fn plan_piles(&self, view: &str) -> Vec<glam::DVec2> {
        let Some(plan) = self.document.plan(view).filter(|_| self.view_kind(view).is_some_and(|kind| kind.key == "pile-plan")) else { return Vec::new() };
        let shown = |p: &glam::DVec2| plan.crop.is_none_or(|(lo, hi)| (lo[0]..=hi[0]).contains(&p.x) && (lo[1]..=hi[1]).contains(&p.y));
        let model = &self.modeller.model;
        model.iter().filter(|e| e.is_pile() && e.level.as_deref().is_none_or(|l| l == plan.level))
            .filter_map(|e| match e.shape_in_project(&model.grid) {
                bim_core::Shape::Linear(l) => Some(l.start.truncate()),
                _ => None,
            }).filter(shown).collect()
    }

    /// The dimensions of a detail, a section made one or cropped so far that no two grid lines and
    /// no two levels stand in it: below the sides of the elements cut whole in it and the grid line; on
    /// the left the undersides and tops of those and of the ones that run on to the left, with
    /// the level; on the right those of the ones that run on to the right. None for another view.
    fn detail_dimensions(&self, view: &str) -> Option<Vec<GridRow>> {
        // what is smaller than this has no dimension of its own; sides nearer than that are one
        const SMALL: f64 = 0.04;
        const SAME: f64 = 0.005;
        // how far the figures at a level line reach (metres of paper)
        const FIGURES: f64 = 0.004;
        let s = self.document.section(view).filter(|s| s.is_upright())?;
        let (lo, hi) = s.crop?;
        let (model, cut) = (self.model.as_ref()?, self.cuts.get(view)?);
        let (along, _) = s.axes();
        let mut us: Vec<f64> = model.project.grids.iter().flat_map(|g| crate::app::common::grids::grid_crossings(s, along, g)).filter(|u| (lo[0]..=hi[0]).contains(u)).collect();
        let mut vs: Vec<f64> = self.document.levels().iter().map(|l| l.elevation).filter(|v| (lo[1]..=hi[1]).contains(v)).collect();
        if (us.len() > 1 || vs.len() > 1) && s.drawing.as_deref() != Some("structural-detail") {
            return None;
        }
        // how far each element cut reaches
        let mut reach: std::collections::BTreeMap<u64, ([f64; 2], [f64; 2])> = Default::default();
        for fill in &cut.fills {
            let Some(id) = fill.element else { continue };
            // a connection is what holds the elements, none of them
            let own = self.modeller.model.get(bim_core::ElementId(model.element_key(id).source));
            if own.is_some_and(|e| matches!(e.shape, bim_core::Shape::Connection(_))) {
                continue;
            }
            for q in fill.loops.iter().flatten() {
                let (from, to) = reach.entry(id).or_insert(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]));
                for i in 0..2 {
                    (from[i], to[i]) = (from[i].min(f64::from(q[i])), to[i].max(f64::from(q[i])));
                }
            }
        }
        reach.retain(|_, (from, to)| (0..2).all(|i| from[i] < hi[i] && to[i] > lo[i]));
        let whole = |from: &[f64; 2], to: &[f64; 2], i: usize| from[i] > lo[i] && to[i] < hi[i] && to[i] - from[i] > SMALL;
        let mut right = Vec::new();
        for (from, to) in reach.values() {
            if whole(from, to, 0) {
                us.extend([from[0], to[0]]);
            }
            if whole(from, to, 1) {
                let on = if from[0] > lo[0] && to[0] >= hi[0] { &mut right } else { &mut vs };
                on.extend([from[1], to[1]]);
            }
        }
        let chain = |mut at: Vec<f64>| {
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < SAME);
            at
        };
        let side = lo[0] - FIGURES * s.scale;
        let rows = [
            chain(us).iter().rev().map(|&u| [u, lo[1]]).collect::<Vec<_>>(),
            chain(vs).iter().map(|&v| [side, v]).collect(),
            chain(right).iter().rev().map(|&v| [hi[0], v]).collect(),
        ];
        Some(rows.into_iter().filter(|r| r.len() > 1).map(|r| (r, crate::document::DIMENSION_OFFSET)).collect())
    }

    /// Gives floor plan or section `view` the distances between its grid lines (and in a section
    /// its levels), without the overall sizes. Gives how many were added.
    pub fn dimension_grids(&mut self, view: &str) -> usize {
        self.cut_view(view);
        let grids = self.model.as_ref().map_or(Vec::new(), |m| m.project.grids.clone());
        let rows = if self.document.plan(view).is_some() {
            let mut rows = crate::app::common::grids::parallel_dimensions(&grids);
            rows.extend(crate::app::common::grids::fanned_dimensions(&grids));
            rows
        } else if let Some(s) = self.document.section(view).filter(|s| s.is_upright()).cloned() {
            // over the building, between the axes; a second row from the first to the last
            let datums = self.section_datums(&s, &grids);
            let (along, _) = s.axes();
            let mut us: Vec<f64> = grids.iter().flat_map(|g| crate::app::common::grids::grid_crossings(&s, along, g)).collect();
            let Some(top) = datums.iter().filter(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(_))).map(|d| f64::from(d.line.b[2])).reduce(f64::max) else { return 0 };
            if let Some((lo, hi)) = s.crop {
                us.retain(|u| (lo[0]..=hi[0]).contains(u));
            }
            us.sort_by(f64::total_cmp);
            us.dedup_by(|a, b| (*a - *b).abs() < 0.001);
            if us.len() > 1 { vec![(us.iter().map(|u| [*u, top]).collect(), INSIDE_BUBBLES)] } else { Vec::new() }
        } else {
            Vec::new()
        };
        self.add_dimension_rows(view, rows)
    }

    /// Adds the dimension chains `rows` to `view`, each to what lies under its points; one the view
    /// has already is not made twice, and goes to its place while nobody moved it. Gives how many
    /// were added.
    fn add_dimension_rows(&mut self, view: &str, rows: Vec<GridRow>) -> usize {
        // how near on paper (metres) one is beside another
        const BESIDE: f64 = 0.03;
        let mut added = 0;
        // a chain that measures the same a little beside one of these, made when the view had
        // another scale, makes room for it
        let near = BESIDE * self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE);
        let beside = |d: &crate::document::Dimension| {
            let refs: Vec<glam::DVec2> = d.references().map(|(q, _)| glam::DVec2::from(q)).collect();
            let off = |points: &[[f64; 2]], turned: bool| -> Option<f64> {
                let of = |i: usize| refs[if turned { refs.len() - 1 - i } else { i }] - glam::DVec2::from(points[i]);
                let along = (glam::DVec2::from(points[points.len() - 1]) - glam::DVec2::from(points[0])).normalize_or_zero();
                let by = of(0);
                ((1..points.len()).all(|i| of(i).distance(by) < 0.001) && by.dot(along).abs() < 0.001).then(|| by.length())
            };
            let offs: Vec<f64> = rows.iter().map(|(r, _)| r).filter(|r| r.len() > 1 && r.len() == refs.len()).flat_map(|r| [off(r, false), off(r, true)]).flatten().collect();
            offs.iter().all(|o| *o >= 0.001) && offs.iter().any(|o| *o < near)
        };
        let old: Vec<usize> = self.document.view_marks(view).map_or(Vec::new(), |(dims, _)| (0..dims.len()).filter(|&k| beside(&dims[k])).collect());
        for k in old.into_iter().rev() {
            self.document.remove_dimension(view, k);
        }
        for (points, offset) in rows {
            let close = |p: [f64; 2], q: [f64; 2]| (p[0]-q[0]).hypot(p[1]-q[1]) < 0.001;
            let exists = self.document.view_marks(view).and_then(|(dims,_)| dims.iter().position(|d| {
                let refs: Vec<_> = d.references().map(|(q,_)| q).collect();
                refs.len() == points.len() && (refs.iter().zip(&points).all(|(&p,&q)| close(p,q))
                    || refs.iter().rev().zip(&points).all(|(&p,&q)| close(p,q)))
            }));
            if let Some(k) = exists {
                // (one turned round was put on its other side by hand)
                if let Some(d) = self.document.dimension_mut(view, k).filter(|d| d.stands_as_made() && close(d.from, points[0]) && d.paper_offset() != offset) {
                    d.set_paper_offset(offset);
                }
            } else if self.document.add_dimension_chain(view, &points) {
                self.anchor_last_dimension(view);
                let last = self.document.view_marks(view).map_or(0, |(dims, _)| dims.len() - 1);
                let scale = self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE);
                let style = self.document.view_marks(view).and_then(|(dims, _)| dims.get(last)).map(|d| self.document.dimension_style(d.style).clone());
                if let Some(d) = self.document.dimension_mut(view, last) {
                    if d.paper_offset() != offset {
                        d.set_paper_offset(offset);
                    }
                    // figures that do not fit between their marks stand beside them
                    if let Some(style) = style {
                        d.spread_figures(&style, scale);
                    }
                }
                added += 1;
            }
        }
        added
    }

    /// Puts the picked dimension on the other side of what it measures (on the view shown, or on
    /// the sheet shown).
    pub fn flip_dimension(&mut self) {
        let picked = match (self.shown_view(), self.mark_pick, self.sheet_pick) {
            (Some(view), Some(MarkPick::Dimension(k)), _) => Some((view.to_string(), k)),
            (None, _, Some(crate::app::paper::SheetPick::Dimension(i, k))) => self.placed_plan(i).map(|v| (v, k)),
            _ => None,
        };
        if let Some((view, k)) = picked {
            self.document.flip_dimension(&view, k);
        }
    }

    /// The dimension picked on the view shown, or on the sheet shown: its view and index.
    pub fn picked_dimension(&self) -> Option<(String, usize)> {
        match (self.shown_view(), self.mark_pick, self.sheet_pick) {
            (Some(view), Some(MarkPick::Dimension(k)), _) => Some((view.to_string(), k)),
            (None, _, Some(crate::app::paper::SheetPick::Dimension(i, k))) => self.placed_plan(i).map(|v| (v, k)),
            _ => None,
        }
    }

    /// Changes the type of the picked dimension (its style), and so every dimension of it.
    pub fn edit_dimension_look(&mut self, edit: LookEdit) {
        let Some((view, k)) = self.picked_dimension() else { return };
        let Some(style) = self.document.view_marks(&view).and_then(|(d, _)| d.get(k)).map(|d| d.style) else { return };
        match edit {
            LookEdit::Font(face) => { self.document.edit_dimension_style(style, |s| s.font_family = Some(Arc::from(face))); }
            LookEdit::Tick(tick) => { self.document.edit_dimension_style(style, |s| s.tick = tick); }
            LookEdit::Unit(unit) => {
                self.document.edit_dimension_style(style, |s| {
                    if s.unit != unit { (s.unit, s.decimals) = (unit, unit.usual_decimals()); }
                });
            }
            LookEdit::Decimals(n) => { self.document.edit_dimension_style(style, |s| s.decimals = n.min(6)); }
            LookEdit::Aligned(on) => { self.document.edit_dimension_style(style, |s| s.aligned_text = on); }
            LookEdit::Smaller | LookEdit::Larger => {
                let step: f64 = if edit == LookEdit::Larger { 0.0005 } else { -0.0005 };
                self.document.edit_dimension_style(style, |s| {
                    if let Some(pt) = s.font_size_pt.as_mut() {
                        *pt = ((*pt + step.signum() * 0.1) * 10.).round().clamp(1., 2880.) / 10.;
                    } else {
                        s.size = ((s.size + step) * 2000.0).round().clamp(2.0, 40.0) / 2000.0;
                    }
                });
            }
        }
    }

    /// The wording typed: the picked text takes it (on the view shown, or on the sheet shown),
    /// else the next text placed does.
    pub fn note_text_changed(&mut self, wording: String) {
        self.note_text = wording;
        let picked = match (self.shown_view(), self.mark_pick, self.sheet_pick) {
            (Some(view), Some(MarkPick::Note(k)), _) => Some((view.to_string(), k)),
            (None, _, Some(crate::app::paper::SheetPick::Note(i, k))) => self.placed_plan(i).map(|v| (v, k)),
            _ => None,
        };
        if let Some((view, k)) = picked {
            self.document.set_note_text(&view, k, &self.note_text);
        }
    }
}

/// The dimensions and texts of a view over its viewport, and its tools.
pub struct ViewMarks {
    pub view: Arc<str>,
    pub frame: DrawingFrame,
    /// The tab's camera (its aspect is the layer's own, so it is right also before the
    /// viewport reported its size).
    pub camera: crate::viewport::camera::Camera,
    /// The view's scale (1 : this): what its texts and dimensions are sized for.
    pub scale: f64,
    /// The document's dimension styles: a dimension names one by its place.
    pub styles: Vec<DimensionStyle>,
    pub dimensions: Vec<Dimension>,
    pub notes: Vec<Note>,
    /// The lines of the view's tags: their shapes and leaders.
    pub lines: Vec<[[f64; 2]; 2]>,
    /// The regions of the view filled in one colour, under its lines.
    pub image: Option<crate::raster::PlacedImage>,
    /// The images laid on the view by hand, as they lie (uncropped: a picked one shows whole).
    pub images: Vec<crate::raster::PlacedImage>,
    pub fills: Vec<crate::document::Fill>,
    /// The view's lines, to snap to.
    pub cut: Option<Arc<Cut>>,
    /// How far its texts and lines reach.
    pub marks_crop: Option<([f64; 2], [f64; 2])>,
    /// The view's crop: its cut faces are drawn within it.
    pub crop: Option<([f64; 2], [f64; 2])>,
    /// The crop stands as a frame, with a grip on each side that a drag takes along.
    pub crop_frame: bool,
    /// Split is on: a click on a line drawn on the view cuts it in two there.
    pub splitting: bool,
    /// The dimension tool is on.
    pub measuring: bool,
    /// The dimension the tool is adding points to (its place in the view): a click is one more
    /// reference of it, until Enter, Esc or the right button.
    pub chain: Option<usize>,
    pub reference_index: Option<usize>,
    /// The text tool is on, with the text a click places.
    pub noting: Option<String>,
    /// The text tool places level marks: a click marks the height there.
    pub levelling: bool,
    /// The text tool writes the place of its click on the floor plan instead of its wording.
    pub coordinating: bool,
    /// The label tool is on in a floor plan: a click labels the element there, or all of its kind.
    pub labelling: Option<bool>,
    /// Where the project zero lies above NAP, and how heights are shown: what a level mark says.
    pub heights: (Option<f64>, bim_core::LevelBasis),
    /// The basis the Level mark tool says a height on (`None`: the document's).
    pub spot_basis: Option<bim_core::LevelBasis>,
    /// The level lines of the view that can be picked: the level's path, what it says (its name
    /// and height), and its line on the drawing.
    pub level_hits: Vec<(String, String, [f64; 2], [f64; 2])>,
    /// The name of the level picked on the view.
    pub picked_level: Option<String>,
    /// A copy of the picked level is under way: a click gives the height of the copy.
    pub level_copying: bool,
    /// The section tool is on (a floor plan): two clicks draw a section.
    pub cutting: bool,
    /// The sections, drawn on a floor plan: name, line (plan).
    pub sections: Vec<(String, [f64; 2], [f64; 2])>,
    /// The place of each of those sections among the document's.
    pub section_marks: Vec<usize>,
    /// Whether what is drawn leaves room for its texts.
    pub clears_texts: bool,
    /// Whether they are moved by dragging them: on a floor plan, not on an elevation.
    pub sections_move: bool,
    /// The sections that have a tab open: their marks show highlighted.
    pub open_sections: Vec<usize>,
    /// What a new section is called before its letter.
    pub word: &'static str,
    pub pick: Option<MarkPick>,
    pub palette: Palette,
    /// Drawn as a sheet draws it: on paper, its cut in ink.
    pub on_paper: bool,
    /// The grid lines and levels the view draws itself, on its drawing: those of a view shown on
    /// paper.
    pub datums: Vec<crate::drawing2d::Datum2>,
    /// The grid lines and levels of a view that says itself how they look.
    pub own: Option<super::grid_runs::OwnLook>,
    /// What its grid lines and levels and then its signs draw, and the part of each sign of that.
    pub art: Vec<crate::signs::Op>,
    pub sign_parts: Vec<std::ops::Range<usize>>,
    /// The sign picked.
    pub picked_sign: Option<serde_json::Value>,
    /// How many of `fills` were filled by hand (the first ones): those can be picked.
    pub own_fills: usize,
    /// Whether what is picked can be dragged.
    pub edits: bool,
    /// The names of the grid lines picked and of those locked (the modelled project's): they show so on the drawing.
    pub picked_grids: Vec<String>,
    pub locked_grids: Vec<String>,
    /// The grips at the ends of the grid lines being edited (Tab): where each is on the drawing,
    /// and whether it is selected.
    pub grid_grips: Vec<([f64; 2], bool)>,
    /// How the view's kind of drawing draws those grid lines and levels.
    pub grid: bim_library::drawing::Drawn,
    pub note_height: f64,
    /// The pens of what it cuts and of what it sees beyond: millimetres on paper, and the least
    /// width on screen (pixels).
    pub pens_of_cut: [(f64, f32); 2],
    pub hatch: bool,
    /// The elements selected: what the view cuts of them is outlined in the accent colour.
    pub selected: Vec<u64>,
    /// The whole of each of them as the view sees it, in the drawing: its loops.
    pub outlines: SelectedOutlines,
    /// The lines picked beside `pick`, each shape by its first line.
    pub more: Vec<usize>,
    /// The dimensions and texts picked, the one a click picked among them.
    pub also: Vec<MarkPick>,
    pub snaps: crate::app::kinds::modeller::snaps::Snaps,
    pub tracking: Option<crate::app::kinds::modeller::snaps::AngleSettings>,
    pub shift: bool,
    pub snap_grids: Vec<[[f64; 2]; 2]>,
    /// The drawing tool that is on.
    pub drawing: Option<DrawKind>,
    /// The sign that tool places, as it is set, and the way the view it is of looks.
    pub sign_ready: Option<(serde_json::Value, Option<[f64; 2]>)>,
    /// How many of `lines` are the view's own (the first ones): those can be picked.
    pub own_lines: usize,
    pub symbol_hits: Vec<crate::document::SymbolHit>,
    pub pens: Vec<(std::ops::Range<usize>, [u8; 3], f64)>,
    /// The shapes among the view's own lines: a click on a line of one picks all of it.
    pub shapes: Vec<crate::document::Shape>,
    /// A move, copy, turn or mirror is under way: its clicks are points, and pick nothing here.
    pub transforming: bool,
    /// The text or label picked that can be turned by its grip.
    pub turnable: Option<usize>,
    /// The label picked, whose leader can be pulled by its grip.
    pub leads: Option<Leads>,
}

/// The leader of a picked label: which text of the view it is, which label, and where its leader
/// ends (model metres); none: it has no leader yet.
#[derive(Debug, Clone, Copy)]
pub struct Leads {
    pub text: usize,
    pub label: usize,
    pub end: Option<[f64; 2]>,
}

/// The first point of a dimension being made, where the pointer snaps to now, a text being
/// dragged (its index and where it was taken: its point less the pointer's), and whether the
/// pointer is on a dimension or text.
#[derive(Default)]
pub struct MarksState {
    pub(crate) movement: MoveGesture,
    pub first: Option<[f64; 2]>,
    pub aim: Option<[f64; 2]>,
    pub drag: Option<(usize, [f64; 2])>,
    /// Where that text or tag comes when it is let go: none until the pointer left its spot.
    pub drag_to: Option<[f64; 2]>,
    /// A section's mark being dragged: its place, which part of it and where the pointer was last.
    pub section_drag: Option<(usize, SectionGrip, [f64; 2])>,
    /// An end of the picked level's line being dragged: the level, whether it is its right end,
    /// and how far along the section it is now.
    pub level_drag: Option<(Arc<str>, bool, f64)>,
    /// An end of the grid lines picked being dragged on a view with a look of its own: the line
    /// taken, its low end (0) or its high one (1), and how far along the lines that end went.
    pub run_drag: Option<(String, usize, f64)>,
    /// What is picked on the drawing being dragged, or a point of it.
    pub mark_drag: Option<super::sign_marks::MarkDrag>,
    /// Where a click last picked a mark, the marks lying there, and which of them Tab went on to.
    pub cycle: Option<([f64; 2], Vec<MarkPick>, usize)>,
    /// The mark picked by the last click and when: a second click on it soon after is a double click.
    pub last_click: Option<(std::time::Instant, MarkPick)>,
    /// The side of the crop's frame a drag has hold of.
    pub crop_drag: Option<crate::app::paper::Side>,
    /// The picked image being dragged: its index, the corner taken (none: all of it) and where
    /// its lower left corner is from the pointer.
    pub image_drag: Option<(usize, Option<usize>, [f64; 2])>,
    /// A grip of the picked dimension being dragged.
    pub dimension_drag: Option<DimensionDrag>,
    /// The picked text being turned by its grip: which, and the way it has now (radians).
    pub note_turn: Option<(usize, f64)>,
    /// The end of the picked label's leader being pulled: where it was taken, and where it is now
    /// once it left that.
    pub leader_drag: Option<(Point, Option<[f64; 2]>)>,
    pub hover: bool,
    /// The points clicked of the shape a drawing tool is making, and the tool they are of.
    pub points: Vec<[f64; 2]>,
    pub drawing: Option<DrawKind>,
    /// The object snap the aim of a drawing tool is on.
    pub osnap: Option<Osnap>,
}

/// Which part of a section's mark a drag has hold of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionGrip {
    /// Its start, or its end: that end follows the pointer.
    Start,
    End,
    /// The line itself: it moves with the pointer.
    Line,
}

/// How far past the end of a text its turning grip stands (logical pixels).
const TURN_GRIP: f32 = 14.0;

/// How near the pointer must come to an end of a picked section's mark to take hold of that end
/// (logical pixels).
const GRIP: f32 = 10.0;

/// How far about all a view draws its crop first stands (metres).
const CROP_MARGIN: f64 = 0.5;

/// The least width on screen of what a view cuts and of what it sees beyond, and of a cut line
/// with a pen of its own (pixels): zoomed out, a line as thin as on paper would fade away.
const LEAST_CUT: f32 = 1.1;
const LEAST_BEYOND: f32 = 0.5;
const LEAST_INKED: f32 = 0.8;

/// How wide a pen of a view (its millimetres on paper, its least pixels) is on screen where a
/// millimetre of paper is `px_per_mm` pixels.
pub(crate) fn line_px((mm, least): (f64, f32), px_per_mm: f32) -> f32 {
    (mm as f32 * px_per_mm.max(2.0)).max(least)
}

/// The cut of a view as its tab shows it under its marks: the cut faces in their hatch and, on
/// paper, the lines of the cut and of what is seen beyond it.
pub(crate) struct CutUnder {
    /// See [`ViewMarks::pens_of_cut`].
    pub pens: [(f64, f32); 2],
    pub hatch: bool,
    pub frame: DrawingFrame,
    pub camera: crate::viewport::camera::Camera,
    pub scale: f64,
    pub crop: Option<([f64; 2], [f64; 2])>,
    pub cut: Option<Arc<Cut>>,
    /// The regions filled in one colour that are no model: the bottom of this layer.
    pub fills: Vec<crate::document::Fill>,
    pub on_paper: bool,
    pub ink: Color,
}

impl CutUnder {
    pub(crate) fn screen(&self, size: iced::Size) -> Screen {
        Screen { view_proj: self.camera.view_proj(size.width / size.height.max(1.0)), size: (size.width, size.height) }
    }

    pub(crate) fn px(&self, screen: &Screen, q: [f64; 2]) -> Option<Point> {
        screen.project(self.frame.world(q)).map(|p| Point::new(p.x, p.y))
    }

    /// The pixels of the drawing's origin and of one metre along each of its axes from there.
    pub fn axes(&self, size: iced::Size) -> Option<[Point; 3]> {
        let screen = self.screen(size);
        Some([self.px(&screen, [0.0, 0.0])?, self.px(&screen, [1.0, 0.0])?, self.px(&screen, [0.0, 1.0])?])
    }
}

impl crate::kept_canvas::Drawing for CutUnder {
    fn name(&self) -> &'static str {
        "ViewCut"
    }

    fn key(&self, size: iced::Size) -> u64 {
        // how its axes lie on the screen belongs to it: turned, it is another drawing
        let turn = self.axes(size).filter(|_| self.camera.ortho).map(|[o, x, y]| {
            let per_metre = o.distance(x).max(1e-9);
            [(x.x - o.x) / per_metre, (x.y - o.y) / per_metre, (y.x - o.x) / per_metre, (y.y - o.y) / per_metre].map(|v| (v * 1e4).round())
        });
        crate::kept_canvas::key(
            &[self.scale as f32, self.ink.r, self.ink.g, self.ink.b, self.pens[0].0 as f32, self.pens[0].1, self.pens[1].0 as f32, self.pens[1].1, u8::from(self.hatch) as f32],
            &format!("{:?}{:?}{:?}{:?}{}{:?}{:?}", turn, self.frame, self.crop, self.cut.as_ref().map(|c| c.stamp.0), self.on_paper, (!self.camera.ortho).then_some(self.camera), self.fills),
        )
    }

    fn lie(&self, size: iced::Size) -> Option<[f32; 3]> {
        let [o, x, _] = self.axes(size).filter(|_| self.camera.ortho)?;
        Some([o.distance(x), o.x, o.y])
    }

    fn draw(&self, pen: &mut dyn crate::pen::Pen, size: iced::Size) {
        let (screen, ink) = (self.screen(size), self.ink);
        // the regions filled in one colour, under the model's lines and hatch: black is the ink of the drawing
        for fill in &self.fills {
            let outline: Vec<Vec<Point>> = fill.loops.iter().filter_map(|points| {
                // within the view's crop, as on a sheet
                let points = match self.crop {
                    Some((lo, hi)) => crate::app::sheets::clip_outline(points, lo, hi),
                    None => points.clone(),
                };
                points.iter().map(|p| self.px(&screen, *p)).collect()
            }).collect();
            let color = if fill.color == [0, 0, 0] { ink } else { Color::from_rgb8(fill.color[0], fill.color[1], fill.color[2]) };
            pen.area(&outline, color);
        }
        let Some(cut) = &self.cut else { return };
        // the cut faces in their hatch, over the model's own cut fill
        let per_metre = cut.extent.map_or(0.0, |(lo, _)| match (self.px(&screen, lo.map(f64::from)), self.px(&screen, [f64::from(lo[0]) + 1.0, f64::from(lo[1])])) {
            (Some(a), Some(b)) => a.distance(b),
            _ => 0.0,
        });
        let px_per_mm = per_metre * self.scale as f32 / 1000.0;
        if self.hatch {
            crate::app::hatch::draw_fills(pen, cut, self.crop, &|q| self.px(&screen, q), per_metre, if self.on_paper { px_per_mm } else { 0.0 }, if self.on_paper { None } else { Some(ink) });
        }
        // off paper the 3D view draws the lines, but not over fills laid on it, and no circles
        if !self.on_paper && self.fills.is_empty() {
            crate::app::hatch::draw_rounds(pen, cut, self.crop, &|q| self.px(&screen, q), per_metre, 1.1, ink);
            return;
        }
        // its lines within its crop: what is seen beyond the cut thin and grey, the cut itself in
        // ink, then those the view's filters give a pen of their own
        let mut stroke = |segments: &[[[f32; 2]; 2]], color: Color, width: f32| {
            let mut lines = segments.iter().filter_map(|s| {
                let (a, b) = (s[0].map(f64::from), s[1].map(f64::from));
                let (a, b) = match self.crop {
                    Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi)?,
                    None => (a, b),
                };
                Some((self.px(&screen, a)?, self.px(&screen, b)?))
            });
            pen.lines(&mut lines, crate::pen::Line::round(color, width));
        };
        let beyond = Color { a: 0.55, ..ink };
        let [cut_px, beyond_px] = self.pens.map(|pen| line_px(pen, px_per_mm));
        stroke(&cut.below, beyond, beyond_px);
        stroke(&cut.segments, ink, cut_px);
        for inked in &cut.inked {
            let (plain, width) = if inked.cut { (ink, cut_px) } else { (beyond, beyond_px) };
            let color = inked.ink.color.map_or(plain, |c| Color::from_rgb8(c[0], c[1], c[2]));
            stroke(&inked.lines, color, inked.ink.wide(width, inked.cut).max(if inked.cut { LEAST_INKED } else { 0.0 }));
        }
        crate::app::hatch::draw_rounds(pen, cut, self.crop, &|q| self.px(&screen, q), per_metre, cut_px, ink);
    }
}

impl ViewMarks {
    pub fn widget(self) -> iced::Element<'static, Message> {
        use iced::widget::canvas;
        use iced::Length::Fill;
        let dark = self.palette.dark;
        let paper_color = if dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE };
        // the cut in its hatch and its lines: a layer of its own under the marks, kept while the
        // view only moves or zooms
        let under = CutUnder { pens: self.pens_of_cut, hatch: self.hatch, frame: self.frame, camera: self.camera, scale: self.scale, crop: self.crop, cut: self.cut.clone(), fills: self.fills.clone(), on_paper: self.on_paper, ink: self.palette.text };
        // the photo under the view, then the images laid on it, each within the view's crop
        let crop = self.crop;
        let images: Vec<crate::raster::PlacedImage> = self.image.iter().cloned().chain(self.images.iter().filter_map(|i| i.placed(crop, |q| q))).collect();
        if images.is_empty() {
            let paper = self.on_paper.then_some(paper_color);
            return crate::clip::clip(iced::widget::stack![crate::kept_canvas::moved(under, paper), canvas(self).width(Fill).height(Fill)]);
        }
        let (camera, plane, paper) = (self.camera, self.frame, self.on_paper);
        let background = crate::raster::Backdrop(move |frame: &mut Frame, bounds: Rectangle| {
            if paper { frame.fill_rectangle(Point::ORIGIN, bounds.size(), paper_color); }
            let screen = Screen { view_proj: camera.view_proj(bounds.width / bounds.height.max(1.0)), size: (bounds.width, bounds.height) };
            for image in &images {
                image.draw(frame, |q| screen.project(plane.world(q)).map(|p| Point::new(p.x, p.y)));
            }
        });
        crate::clip::clip(iced::widget::stack![canvas(background).width(Fill).height(Fill), crate::kept_canvas::moved(under, None), canvas(self).width(Fill).height(Fill)])
    }

    pub fn screen(&self, bounds: Rectangle) -> Screen {
        Screen { view_proj: self.camera.view_proj(bounds.width / bounds.height.max(1.0)), size: (bounds.width, bounds.height) }
    }

    /// A drawing point on screen.
    pub fn px(&self, screen: &Screen, q: [f64; 2]) -> Option<Point> {
        screen.project(self.frame.world(q)).map(|p| Point::new(p.x, p.y))
    }

    /// The drawing point under the pointer.
    pub fn at(&self, screen: &Screen, pointer: Point) -> Option<[f64; 2]> {
        self.frame.drawing(screen.ray(Vec2::new(pointer.x, pointer.y)))
    }

    /// The drawing point a click at `pointer` means: the nearest end of one of the view's lines
    /// within [`SNAP`] pixels; for a dimension, else the nearest point of a grid line or of a line
    /// of the view (the face of what it cuts or shows) that near; else the point under it.
    /// The end of a section drawn from `from`, where the pointer is at `q`: held to a direction
    /// as a line that is drawn is, by Shift, Ortho, Polar and Square only.
    pub(crate) fn section_end(&self, from: [f64; 2], q: [f64; 2]) -> [f64; 2] {
        use glam::DVec2;
        let (start, at) = (DVec2::from(from), DVec2::from(q));
        let Some(angles) = self.tracking else { return q };
        if self.shift || (self.snaps.ortho && !self.snaps.polar) {
            angles.lock(start, at, None).to_array()
        } else if self.snaps.polar {
            self.snaps.track(Some(start), at).0.to_array()
        } else if self.snaps.square {
            crate::app::kinds::modeller::snaps::squared(start, at).to_array()
        } else {
            q
        }
    }

    pub fn snap(&self, screen: &Screen, pointer: Point) -> Option<[f64; 2]> {
        let ends = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).flatten();
        let mut near: Vec<([f64; 2], f32)> = ends
            .map(|q| [q[0] as f64, q[1] as f64])
            .filter_map(|q| Some((q, self.px(screen, q)?.distance(pointer))))
            .filter(|(_, d)| *d <= SNAP)
            .collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.dedup_by(|a, b| a.0 == b.0);
        near.into_iter()
            .map(|(q, _)| q)
            .find(|q| !self.goes_straight_on(*q))
            .or_else(|| self.snap_on_line(screen, pointer))
            .or_else(|| self.at(screen, pointer))
    }

    /// Whether `q` is only where two pieces of one straight line of the cut meet: a face is cut
    /// triangle by triangle, so its line comes in pieces, and no corner is to be seen there.
    fn goes_straight_on(&self, q: [f64; 2]) -> bool {
        use glam::DVec2;
        let at = DVec2::from_array(q);
        let point = |p: [f32; 2]| DVec2::new(p[0] as f64, p[1] as f64);
        let away = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).filter_map(|[a, b]| {
            let (a, b) = (point(*a), point(*b));
            let to = if a.distance(at) < 1e-4 { b } else if b.distance(at) < 1e-4 { a } else { return None };
            (to - at).try_normalize()
        });
        let (mut first, mut on, mut back) = (None, false, false);
        for d in away {
            let u = *first.get_or_insert(d);
            if u.perp_dot(d).abs() > 1e-3 {
                return false;
            }
            if u.dot(d) > 0.0 { on = true } else { back = true }
        }
        on && back
    }

    /// The point of a grid line or of a line of the view nearest to `pointer`, within [`SNAP`]
    /// pixels of it: where an end of a dimension lands, so it measures to that line exactly. A
    /// grid line about as near as a face goes first. None while no dimension is being made.
    fn snap_on_line(&self, screen: &Screen, pointer: Point) -> Option<[f64; 2]> {
        use glam::DVec2;
        if !(self.measuring || self.reference_index.is_some() || matches!(self.pick, Some(MarkPick::Dimension(_)))) || !self.snaps.line {
            return None;
        }
        let at = DVec2::from_array(self.at(screen, pointer)?);
        let grids = self.snap_grids.iter().map(|[a, b]| (DVec2::from_array(*a), DVec2::from_array(*b), 0.0_f32));
        let faces = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).map(|[a, b]| (DVec2::new(a[0] as f64, a[1] as f64), DVec2::new(b[0] as f64, b[1] as f64), 2.0_f32));
        grids
            .chain(faces)
            .filter_map(|(a, b, yields)| {
                let d = b - a;
                let long = d.length_squared();
                if long < 1e-12 {
                    return None;
                }
                let c = a + d * ((at - a).dot(d) / long).clamp(0.0, 1.0);
                Some((c, self.px(screen, c.to_array())?.distance(pointer), yields))
            })
            .filter(|(_, off, _)| *off <= SNAP)
            .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)))
            .map(|(c, _, _)| c.to_array())
    }

    /// How many logical pixels a metre of paper is at drawing point `q`: the view's scale times
    /// what a metre of the model is on screen there.
    pub(crate) fn paper(&self, screen: &Screen, q: [f64; 2]) -> f32 {
        match (self.px(screen, q), self.px(screen, [q[0] + 1.0, q[1]])) {
            (Some(a), Some(b)) => {
                let paper = a.distance(b) * self.scale as f32;
                // in perspective what lies near the eye would fill the screen: there the writing,
                // the bubbles and the pens grow no larger than they are read at
                if self.camera.ortho { paper } else { paper.min(LARGEST_IN_PERSPECTIVE) }
            }
            _ => 0.0,
        }
    }

    /// The size of a text of `height` on paper standing on `q` (logical pixels).
    pub(crate) fn note_size(&self, screen: &Screen, q: [f64; 2], height: f64) -> f32 {
        (self.paper(screen, q) * height as f32).max(SMALLEST)
    }

    pub(crate) fn note_font_size(&self, screen: &Screen, note: &Note) -> f32 {
        if note.face.family.is_empty() { self.note_size(screen, note.at, note.size) }
        else { self.paper(screen, note.at) * note.size as f32 }
    }

    /// The sizes of a dimension from `q` as drawn.
    pub fn look(&self, screen: &Screen, q: [f64; 2], style: usize) -> DimensionLook<'_> {
        let paper = self.paper(screen, q);
        let style = self.styles.get(style).unwrap_or(&self.styles[0]);
        DimensionLook { offset: paper * OFFSET as f32, paper, size: if style.label_family().is_some() { paper * style.paper_font_size() as f32 } else { (paper * style.size as f32).max(SMALLEST) }, shift: 0.0, behind: None, kept: false, style }
    }

    /// The ends of dimension `k`'s line on screen, [`OFFSET`] on paper to the left of what it
    /// measures.
    pub fn dimension_line(&self, screen: &Screen, k: usize) -> Option<(Point, Point)> {
        let d = self.dimensions.get(k)?;
        let offset = self.paper(screen, d.from) * d.paper_offset() as f32;
        let [from,to] = d.measured_ends();
        let (a, b) = (self.px(screen, from)?, self.px(screen, to)?);
        let run = a.distance(b);
        (run > 0.0).then(|| {
            let n = iced::Vector::new((b.y - a.y) / run * offset, -(b.x - a.x) / run * offset);
            (a + n, b + n)
        })
    }

    /// The witness lines of dimension `k` on screen (see [`witnesses`]).
    pub(crate) fn witness_lines(&self, screen: &Screen, k: usize) -> Vec<Option<[Point; 2]>> {
        self.dimensions.get(k).map_or(Vec::new(), |d| witnesses(d, &|q| self.px(screen, q), self.paper(screen, d.from) * d.paper_offset() as f32))
    }

    /// The witness line of dimension `k` under the pointer.
    pub(crate) fn witness_hit(&self, screen: &Screen, k: usize, pointer: Point) -> Option<usize> {
        let d = self.dimensions.get(k)?;
        witness_at(d, &|q| self.px(screen, q), self.paper(screen, d.from) * d.paper_offset() as f32, pointer)
    }

    /// The grips of dimension `d` on screen: one on every point it measures and one on the middle
    /// of its line.
    fn grips_of(&self, screen: &Screen, d: &Dimension) -> Vec<(DimensionGrip, Point)> {
        let lines = witnesses(d, &|q| self.px(screen, q), self.paper(screen, d.from) * d.paper_offset() as f32);
        let middle = lines.first().copied().flatten().zip(lines.last().copied().flatten())
            .map(|([_, a], [_, b])| (DimensionGrip::Line, Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)));
        lines.iter().enumerate().filter_map(|(i, l)| Some((DimensionGrip::Reference(i), (*l)?[0]))).chain(middle).collect()
    }

    /// The grips of the picked dimension; none while a tool is on, its witness lines are edited or
    /// more is picked than it.
    pub fn dimension_grips(&self, screen: &Screen) -> Option<(usize, Vec<(DimensionGrip, Point)>)> {
        let Some(MarkPick::Dimension(k)) = self.pick else { return None };
        if self.busy() || self.transforming || self.reference_index.is_some() || self.also.len() > 1 {
            return None;
        }
        Some((k, self.grips_of(screen, self.dimensions.get(k)?)))
    }

    /// The grip a picked text is turned by: past the end of its first line. Which text, and where
    /// the grip is on screen for a text turned `angle`.
    pub fn turn_grip(&self, screen: &Screen, angle: Option<f64>) -> Option<(usize, Point)> {
        let k = self.turnable.filter(|_| !self.busy() && !self.transforming && self.also.len() <= 1)?;
        let note = self.notes.get(k)?;
        let (at, [x, y]) = (self.px(screen, note.at)?, self.turn_arm(screen, note));
        let (s, c) = (angle.unwrap_or(note.angle) as f32).sin_cos();
        Some((k, Point::new(at.x + c * x + s * y, at.y - s * x + c * y)))
    }

    /// The grip the leader of the picked label is pulled by: on its end, or before the start of the
    /// text of a label that has none, which a pull gives it one.
    pub fn leader_grip(&self, screen: &Screen) -> Option<Point> {
        let leads = self.leads.filter(|_| !self.busy() && !self.transforming && self.also.len() <= 1)?;
        if let Some(end) = leads.end {
            return self.px(screen, end);
        }
        let note = self.notes.get(leads.text)?;
        let (at, r) = (self.px(screen, note.at)?, text_rect(note, self.note_font_size(screen, note)));
        let (x, y) = (r.x - TURN_GRIP, -0.35 * self.note_font_size(screen, note));
        let (s, c) = (note.angle as f32).sin_cos();
        Some(Point::new(at.x + c * x + s * y, at.y - s * x + c * y))
    }

    /// Where that grip is from the point of `note` when it lies level (pixels, y down).
    fn turn_arm(&self, screen: &Screen, note: &Note) -> [f32; 2] {
        let r = text_rect(note, self.note_font_size(screen, note));
        [if note.align == Align::Right { r.x - TURN_GRIP } else { r.x + r.width + TURN_GRIP }, -0.35 * self.note_font_size(screen, note)]
    }

    /// The way text `k` comes with its grip at `p`: near a step of 15 degrees it is that step.
    fn turned_to(&self, screen: &Screen, k: usize, p: Point) -> Option<f64> {
        let note = self.notes.get(k)?;
        let (at, [x, y]) = (self.px(screen, note.at)?, self.turn_arm(screen, note));
        if at.distance(p) < 2.0 {
            return None;
        }
        let angle = f64::from((at.y - p.y).atan2(p.x - at.x) - (-y).atan2(x)).to_degrees().rem_euclid(360.0);
        let step = (angle / 15.0).round() * 15.0;
        Some((if (angle - step).abs() < 3.0 { step.rem_euclid(360.0) } else { angle }).to_radians())
    }

    /// Dimension `k` as the drag has it now.
    fn dimension_dragged(&self, state: &MarksState, k: usize) -> Option<Dimension> {
        let drag = state.dimension_drag.filter(|d| d.dimension == k)?;
        let (d, to) = (self.dimensions.get(k)?, drag.to?);
        match drag.grip {
            DimensionGrip::Line => {
                let mut d = d.clone();
                d.shift_baseline([to[0] - drag.from[0], to[1] - drag.from[1]]);
                Some(d)
            }
            DimensionGrip::Reference(i) => d.with_reference(i, to, None),
        }
    }

    /// Where text `k` is on screen: from its point to the right and up.
    pub(crate) fn note_box(&self, screen: &Screen, k: usize) -> Option<Rectangle> {
        let note = self.notes.get(k)?;
        let at = self.px(screen, note.at)?;
        let size = self.note_font_size(screen, note);
        Some(note_bounds(note, at, size))
    }

    /// The text or dimension under the pointer, the texts first.
    pub fn mark_at(&self, screen: &Screen, pointer: Point) -> Option<MarkPick> {
        self.marks_at(screen, pointer).into_iter().next()
    }

    /// The texts under the pointer, the one on top first.
    pub(crate) fn notes_at(&self, screen: &Screen, pointer: Point) -> Vec<MarkPick> {
        (0..self.notes.len()).rev().filter(|&k| {
            let note = &self.notes[k];
            self.px(screen, note.at).is_some_and(|at| note_contains(note, at, self.note_font_size(screen, note), pointer, PICK))
        }).map(MarkPick::Note).collect()
    }

    /// The dimensions and the view's own lines within reach of the pointer and how far each is,
    /// nearest first: a shape once, by one of its lines.
    pub(crate) fn lines_at(&self, screen: &Screen, pointer: Point) -> Vec<(f32, MarkPick)> {
        let mut out: Vec<(f32, MarkPick)> = (0..self.dimensions.len())
            .filter_map(|k| Some((self.dimension_near(screen, k, pointer)?, MarkPick::Dimension(k))))
            .collect();
        // At high zoom a true curve can be many pixels away from its chord.
        if let Some(q) = self.at(screen, pointer) {
            for s in &self.shapes {
                if !matches!(s.kind, crate::document::ShapeKind::Circle | crate::document::ShapeKind::Arc) { continue; }
                let Some(c) = self.lines.get(s.run()).and_then(crate::document::Circular::from_edges) else { continue };
                let angle = (q[1] - c.center[1]).atan2(q[0] - c.center[0]);
                let part = ((angle - c.start) * c.sweep.signum()).rem_euclid(std::f64::consts::TAU);
                if part <= c.sweep.abs() + 1e-8 {
                    out.extend(self.px(screen, c.point(part / c.sweep.abs())).map(|p| (p.distance(pointer), MarkPick::Line(s.first))));
                }
            }
        }
        out.extend((0..self.own_lines.min(self.lines.len()))
            .filter_map(|k| Some((near(self.px(screen, self.lines[k][0])?, self.px(screen, self.lines[k][1])?, pointer), MarkPick::Line(k)))));
        out.retain(|(d, _)| *d <= PICK);
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut runs = Vec::new();
        out.retain(|(_, m)| {
            let MarkPick::Line(k) = m else { return true };
            let start = self.run_of(*k).start;
            let new = !runs.contains(&start);
            runs.push(start);
            new
        });
        out
    }

    /// The corners of the picked image, in the drawing: lower left, lower right, upper right,
    /// upper left. None while no image is picked or a tool is on.
    pub fn image_corners(&self) -> Option<(usize, [[f64; 2]; 4])> {
        let Some(MarkPick::Image(k)) = self.pick.filter(|_| !self.busy() && !self.transforming) else { return None };
        let [lo, hi] = self.images.get(k)?.bounds;
        Some((k, [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]))
    }

    /// Image `k` with corner `corner` dragged to `q`: the opposite corner stays, and it keeps its
    /// proportions, no smaller than a centimetre.
    pub fn image_sized(&self, k: usize, corner: usize, q: [f64; 2]) -> Option<[[f64; 2]; 2]> {
        let (_, corners) = self.image_corners().filter(|(picked, _)| *picked == k)?;
        let fixed = corners[(corner + 2) % 4];
        let was = corners[corner];
        let (w, h) = ((was[0] - fixed[0]).abs(), (was[1] - fixed[1]).abs());
        if w < 1e-9 || h < 1e-9 { return None; }
        // the larger of the two ways the pointer went says how large
        let factor = ((q[0] - fixed[0]).abs() / w).max((q[1] - fixed[1]).abs() / h).max(0.01 / w.min(h));
        let to = [fixed[0] + (was[0] - fixed[0]) * factor, fixed[1] + (was[1] - fixed[1]) * factor];
        Some([[fixed[0].min(to[0]), fixed[1].min(to[1])], [fixed[0].max(to[0]), fixed[1].max(to[1])]])
    }

    /// The section whose mark is under the pointer, and where it is on the screen: its start and
    /// its end.
    pub(crate) fn section_at(&self, screen: &Screen, pointer: Point) -> Option<(usize, [Point; 2])> {
        self.sections.iter().zip(&self.section_marks)
            .filter_map(|((_, from, to), k)| {
                let (a, b) = (self.px(screen, *from)?, self.px(screen, *to)?);
                Some((*k, [a, b], near(a, b, pointer)))
            })
            .filter(|(_, _, d)| *d <= PICK)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(k, ends, _)| (k, ends))
    }

    /// The line of the section at place `k` of the document's, as this layer has it.
    pub(crate) fn section_line(&self, k: usize) -> Option<([f64; 2], [f64; 2])> {
        let i = self.section_marks.iter().position(|m| *m == k)?;
        let (_, from, to) = self.sections.get(i)?;
        Some((*from, *to))
    }

    /// The grips of the crop's frame: the middle of each side, in the drawing. None while the
    /// frame does not stand or a tool is on.
    pub fn crop_grips(&self) -> Option<[(crate::app::paper::Side, [f64; 2]); 4]> {
        use crate::app::paper::Side;
        let (lo, hi) = self.crop.filter(|_| self.crop_frame && !self.busy() && !self.transforming)?;
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        Some([(Side::Left, [lo[0], mid[1]]), (Side::Right, [hi[0], mid[1]]), (Side::Bottom, [mid[0], lo[1]]), (Side::Top, [mid[0], hi[1]])])
    }

    /// The side of the crop's frame whose grip is under the pointer.
    pub(crate) fn crop_grip_at(&self, screen: &Screen, pointer: Point) -> Option<crate::app::paper::Side> {
        self.crop_grips()?.into_iter().find(|(_, q)| self.px(screen, *q).is_some_and(|p| p.distance(pointer) <= GRIP)).map(|(side, _)| side)
    }

    /// The crop with `side` taken to drawing point `q`: no narrower than a decimetre.
    pub(crate) fn crop_with(&self, side: crate::app::paper::Side, q: [f64; 2]) -> Option<([f64; 2], [f64; 2])> {
        use crate::app::paper::Side;
        let (mut lo, mut hi) = self.crop?;
        match side {
            Side::Left => lo[0] = q[0].min(hi[0] - 0.1),
            Side::Right => hi[0] = q[0].max(lo[0] + 0.1),
            Side::Bottom => lo[1] = q[1].min(hi[1] - 0.1),
            Side::Top => hi[1] = q[1].max(lo[1] + 0.1),
        }
        Some((lo, hi))
    }

    pub fn busy(&self) -> bool {
        self.measuring || self.cutting || self.noting.is_some() || self.labelling.is_some() || self.drawing.is_some() || self.level_copying
    }

    /// Ends the polyline being drawn: through the points clicked, and back to the first when it
    /// is closed. One point alone is let go.
    pub(crate) fn end_polyline(&self, state: &mut MarksState, closed: bool) -> Option<canvas::Action<Message>> {
        let mut points = std::mem::take(&mut state.points);
        let kind = self.drawing.filter(|_| self.goes_through()).unwrap_or(DrawKind::Polyline);
        // a region or a mask is always closed, and has three corners at least
        if points.len() < self.least_points() {
            return Some(canvas::Action::request_redraw().and_capture());
        }
        if closed || kind.fills() {
            points.push(points[0]);
        }
        Some(self.drew(kind, &points))
    }

    /// The lines that are one thing with line `k` of the view: its shape's, or itself.
    pub fn run_of(&self, k: usize) -> std::ops::Range<usize> {
        self.shapes.iter().find(|s| s.run().contains(&k)).map_or(k..k + 1, |s| s.run())
    }

    /// The tools of two clicks (dimension, section, drawing), which snap to the view's lines.
    pub(crate) fn two_clicks(&self) -> bool {
        self.measuring || self.cutting || self.drawing.is_some()
    }

    /// Where a drawing tool's click lands: on an object snap of what is drawn there (see
    /// [`Osnap`]), `from` being the point clicked before; else on the point under the pointer.
    pub(crate) fn draw_snap(&self, screen: &Screen, pointer: Point, points: &[[f64; 2]]) -> Option<([f64; 2], Option<Osnap>)> {
        use glam::DVec2;
        let from = points.last().copied();
        let lined = matches!(self.drawing, Some(DrawKind::Line | DrawKind::Polyline | DrawKind::Spline | DrawKind::Region | DrawKind::Mask | DrawKind::Sign(SignKind::Section | SignKind::Bars | SignKind::Pen | SignKind::Joint | SignKind::Area | SignKind::Repeat | SignKind::Cloud)));
        let (point, mark) = match self.object_snap(screen, pointer, from) {
            Some((q, kind)) => (q, Some(kind)),
            None if self.tracking.is_some() => {
                let at = DVec2::from(self.at(screen, pointer)?);
                let (q, kind) = self.snaps.track(from.filter(|_| lined).map(DVec2::from), at);
                (q.to_array(), kind.map(|_| Osnap::Tracking))
            }
            None => (self.at(screen, pointer)?, None),
        };
        let Some(start) = from.filter(|_| lined).map(DVec2::from) else { return Some((point, mark)) };
        let at = DVec2::from(point);
        let held = if let Some(angles) = self.tracking.filter(|_| self.shift || (self.snaps.ortho && !self.snaps.polar)) {
            let last = points.iter().rev().nth(1).map(|p| {
                let d = start - DVec2::from(*p);
                d.y.atan2(d.x).to_degrees()
            });
            angles.lock(start, at, last)
        } else if self.snaps.square {
            crate::app::kinds::modeller::snaps::squared(start, at)
        } else {
            return Some((point, mark));
        };
        Some((held.to_array(), mark.filter(|_| held.distance(at) < 1e-9).or(Some(Osnap::Tracking))))
    }

    /// The object snap under the pointer, as a drafting program has them: the nearest of the
    /// ends, middles and crossings of the straight lines there, the centres and quadrants of the
    /// circles, arcs and ellipses (a centre is taken from on its curve too); else the foot of the
    /// perpendicular from `from` on the line under the pointer; else the nearest point of that
    /// line. Of two as near, the one named first wins.
    pub fn object_snap(&self, screen: &Screen, pointer: Point, from: Option<[f64; 2]>) -> Option<([f64; 2], Osnap)> {
        let s = self.snaps;
        if !(s.end || s.middle || s.center || s.grid || s.line || s.intersection || s.perpendicular) { return None; }
        let reach = 2.0 * PICK;
        let own = self.own_lines.min(self.lines.len());
        // the view's own lines that are a round shape are no straight lines
        let round = |k: usize| self.shapes.iter().find(|s| s.run().contains(&k)).filter(|s| matches!(s.kind, crate::document::ShapeKind::Circle | crate::document::ShapeKind::Arc | crate::document::ShapeKind::Ellipse | crate::document::ShapeKind::Spline));
        let straight: Vec<[[f64; 2]; 2]> = (0..own).filter(|k| round(*k).is_none()).map(|k| self.lines[k]).collect();
        let away = |q: [f64; 2]| self.px(screen, q).map(|c| c.distance(pointer));
        let on_line = |g: &[[f64; 2]; 2]| self.px(screen, g[0]).zip(self.px(screen, g[1])).map(|(a, b)| near(a, b, pointer));
        // the lines under the pointer: only those can give it a point
        let mut under: Vec<[[f64; 2]; 2]> = straight.iter().copied().filter(|g| on_line(g).is_some_and(|d| d <= reach)).collect();
        let drawn_here = under.len();
        // and what the view shows of the model there; its own lines are in that too, and are had
        // already (a circle's chords are no lines)
        let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
        let owned = |g: &[[f64; 2]; 2]| self.lines[..own].iter().any(|o| (same(o[0], g[0]) && same(o[1], g[1])) || (same(o[0], g[1]) && same(o[1], g[0])));
        let shown = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).map(|g| [[g[0][0] as f64, g[0][1] as f64], [g[1][0] as f64, g[1][1] as f64]]);
        under.extend(shown.filter(|g| on_line(g).is_some_and(|d| d <= reach)).filter(|g| !owned(g)));
        let mut points: Vec<([f64; 2], Osnap)> = Vec::new();
        for (k, g) in under.iter().enumerate() {
            // (the view's own lines keep the ends they were drawn with)
            points.extend(g.iter().filter(|q| k < drawn_here || !self.goes_straight_on(**q)).map(|q| (*q, Osnap::End)));
            points.extend([([(g[0][0] + g[1][0]) / 2.0, (g[0][1] + g[1][1]) / 2.0], Osnap::Middle)]);
        }
        let ordinary = under.len();
        under.extend(self.snap_grids.iter().copied().filter(|g| on_line(g).is_some_and(|d| d <= reach)));
        for g in &under[ordinary..] {
            points.extend([(g[0], Osnap::Grid), (g[1], Osnap::Grid)]);
        }
        for (i, g) in under.iter().enumerate() {
            for (j, h) in under.iter().enumerate().skip(i + 1) {
                if !s.intersection && j < ordinary { continue; }
                let (u, v) = ([g[1][0] - g[0][0], g[1][1] - g[0][1]], [h[1][0] - h[0][0], h[1][1] - h[0][1]]);
                let det = u[0] * v[1] - u[1] * v[0];
                if det.abs() < 1e-12 {
                    continue;
                }
                let w = [h[0][0] - g[0][0], h[0][1] - g[0][1]];
                let (t, r) = ((w[0] * v[1] - w[1] * v[0]) / det, (w[0] * u[1] - w[1] * u[0]) / det);
                if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&r) {
                    points.push(([g[0][0] + u[0] * t, g[0][1] + u[1] * t], Osnap::Crossing));
                }
            }
        }
        // the round shapes: their centre, their quadrants (a circle's), their ends (an arc's)
        let mut centre_of_curve = None;
        for shape in self.shapes.iter().filter(|s| s.run().end <= own) {
            use crate::document::ShapeKind as K;
            let lines = &self.lines[shape.run()];
            if shape.kind == K::Spline {
                points.extend(lines.first().map(|g| (g[0], Osnap::End)).into_iter().chain(lines.last().map(|g| (g[1], Osnap::End))));
            }
            let Some(centre) = (match shape.kind {
                K::Circle | K::Ellipse => Some(mean(lines.iter().map(|g| g[0]))),
                K::Arc => lines.first().zip(lines.get(lines.len() / 2)).zip(lines.last()).and_then(|((a, m), b)| circumcentre(a[0], m[0], b[1])),
                _ => None,
            }) else {
                continue;
            };
            points.push((centre, Osnap::Centre));
            if shape.kind == K::Circle {
                let radius = lines.first().map_or(0.0, |g| (g[0][0] - centre[0]).hypot(g[0][1] - centre[1]));
                points.extend([[radius, 0.0], [0.0, radius], [-radius, 0.0], [0.0, -radius]].map(|d| ([centre[0] + d[0], centre[1] + d[1]], Osnap::Quadrant)));
            }
            if shape.kind == K::Arc {
                points.extend(lines.first().map(|g| (g[0], Osnap::End)).into_iter().chain(lines.last().map(|g| (g[1], Osnap::End))));
            }
            if centre_of_curve.is_none() && lines.iter().any(|g| on_line(g).is_some_and(|d| d <= reach)) {
                centre_of_curve = Some(centre);
            }
        }
        let nearest = points
            .into_iter()
            .filter(|(_, kind)| match kind {
                Osnap::End => s.end,
                Osnap::Middle => s.middle,
                Osnap::Centre | Osnap::Quadrant => s.center,
                _ => true,
            })
            .filter_map(|(q, kind)| Some((q, kind, away(q)?)))
            .filter(|(_, _, d)| *d <= reach)
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)));
        if let Some((q, kind, _)) = nearest {
            return Some((q, kind));
        }
        if let Some(centre) = centre_of_curve.filter(|_| s.center) {
            return Some((centre, Osnap::Centre));
        }
        // on a line, away from its points: square to it from the last point, else the nearest on it
        let here = self.at(screen, pointer)?;
        let foot = |g: &[[f64; 2]; 2], q: [f64; 2]| {
            let u = [g[1][0] - g[0][0], g[1][1] - g[0][1]];
            let t = ((q[0] - g[0][0]) * u[0] + (q[1] - g[0][1]) * u[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-300);
            ((0.0..=1.0).contains(&t)).then(|| [g[0][0] + u[0] * t, g[0][1] + u[1] * t])
        };
        let line = under.iter().min_by(|a, b| on_line(a).unwrap_or(f32::MAX).total_cmp(&on_line(b).unwrap_or(f32::MAX)))?;
        if let Some(square) = from.filter(|_| s.perpendicular).and_then(|q| foot(line, q)).filter(|q| away(*q).is_some_and(|d| d <= reach)) {
            return Some((square, Osnap::Square));
        }
        if !s.line { return None; }
        foot(line, here).map(|q| (q, Osnap::Nearest))
    }

    /// A section's mark on the floor plan, as a sheet draws it: its line dash-dotted, at each end
    /// an arrow the way it looks (to the left of `from` -> `to`) and its letter past it.
    pub(crate) fn draw_section(&self, frame: &mut Frame, screen: &Screen, from: [f64; 2], to: [f64; 2], letter: String, color: Color) {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let run = dx.hypot(dy);
        let (Some(a), Some(b)) = (self.px(screen, from), self.px(screen, to)) else { return };
        if run <= 0.0 {
            return;
        }
        let mut line = Stroke::default().with_color(color).with_width(1.0);
        line.line_dash = canvas::LineDash { segments: &[10.0, 3.0, 2.0, 3.0], offset: 0 };
        frame.stroke(&Path::line(a, b), line);
        let look = [-dy / run, dx / run];
        for (end, at) in [(from, a), (to, b)] {
            // the way it looks, on screen
            let Some(ahead) = self.px(screen, [end[0] + look[0], end[1] + look[1]]) else { continue };
            let d = ahead - at;
            let length = (d.x * d.x + d.y * d.y).sqrt().max(1e-3);
            let unit = iced::Vector::new(d.x / length, d.y / length);
            frame.stroke(&Path::line(at, at + unit * SECTION_ARROW), Stroke::default().with_color(color).with_width(1.6));
            if !letter.is_empty() {
                frame.fill_text(canvas::Text {
                    content: letter.clone(),
                    position: at + unit * (SECTION_ARROW * 1.8),
                    align_x: alignment::Horizontal::Center.into(),
                    align_y: alignment::Vertical::Center,
                    size: iced::Pixels(12.0),
                    color,
                    font: openaec_ui::fonts::MEDIUM,
                    ..canvas::Text::default()
                });
            }
        }
    }
}

/// The object snaps of the drawing tools, the first winning where two are as near: an end of a
/// line or an arc, where two lines cross, the middle of a line, the centre of a circle, an arc or
/// an ellipse, a quadrant of a circle, the foot of the perpendicular from the last point, the
/// nearest point of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Osnap {
    End,
    Crossing,
    Middle,
    Centre,
    Quadrant,
    Square,
    Nearest,
    Grid,
    Tracking,
}

/// The mean of points; the origin of none.
pub(crate) fn mean(points: impl Iterator<Item = [f64; 2]>) -> [f64; 2] {
    let (mut sum, mut n) = ([0.0, 0.0], 0.0);
    for q in points {
        sum = [sum[0] + q[0], sum[1] + q[1]];
        n += 1.0;
    }
    if n > 0.0 { [sum[0] / n, sum[1] / n] } else { sum }
}

/// The centre of the circle through three points; none when they lie on one line.
pub(crate) fn circumcentre(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<[f64; 2]> {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-12 {
        return None;
    }
    let (sa, sb, sc) = (a[0] * a[0] + a[1] * a[1], b[0] * b[0] + b[1] * b[1], c[0] * c[0] + c[1] * c[1]);
    Some([(sa * (b[1] - c[1]) + sb * (c[1] - a[1]) + sc * (a[1] - b[1])) / d, (sa * (c[0] - b[0]) + sb * (a[0] - c[0]) + sc * (b[0] - a[0])) / d])
}

/// The mark of an object snap at `c`, as a drafting program draws them: a square on an end, a
/// cross where lines cross, a triangle on a middle, a circle on a centre, a diamond on a
/// quadrant, a square corner for square to a line, an hourglass on the nearest point.
pub(crate) fn draw_osnap(frame: &mut Frame, c: Point, kind: Osnap, color: Color) {
    let r = 6.0;
    let at = |dx: f32, dy: f32| Point::new(c.x + dx, c.y + dy);
    let path = match kind {
        Osnap::End => Path::rectangle(at(-r, -r), Size::new(2.0 * r, 2.0 * r)),
        Osnap::Centre => Path::circle(c, r),
        Osnap::Tracking => Path::new(|b| {
            b.move_to(at(-r, 0.));
            b.line_to(at(r, 0.));
            b.move_to(at(0., -r));
            b.line_to(at(0., r));
        }),
        Osnap::Crossing | Osnap::Grid => Path::new(|b| {
            b.move_to(at(-r, -r));
            b.line_to(at(r, r));
            b.move_to(at(-r, r));
            b.line_to(at(r, -r));
        }),
        Osnap::Middle => Path::new(|b| {
            b.move_to(at(0.0, -r));
            b.line_to(at(r, r));
            b.line_to(at(-r, r));
            b.close();
        }),
        Osnap::Quadrant => Path::new(|b| {
            b.move_to(at(0.0, -r));
            b.line_to(at(r, 0.0));
            b.line_to(at(0.0, r));
            b.line_to(at(-r, 0.0));
            b.close();
        }),
        Osnap::Square => Path::new(|b| {
            b.move_to(at(-r, -r));
            b.line_to(at(-r, r));
            b.line_to(at(r, r));
            b.move_to(at(-r, 0.0));
            b.line_to(at(0.0, 0.0));
            b.line_to(at(0.0, r));
        }),
        Osnap::Nearest => Path::new(|b| {
            b.move_to(at(-r, -r));
            b.line_to(at(r, -r));
            b.line_to(at(-r, r));
            b.line_to(at(r, r));
            b.close();
        }),
    };
    frame.stroke(&path, Stroke::default().with_color(color).with_width(1.8));
}

/// How far `pointer` is from the segment `a`–`b`.
pub fn near(a: Point, b: Point, pointer: Point) -> f32 {
    let (ab, ap) = (b - a, pointer - a);
    let t = ((ap.x * ab.x + ap.y * ab.y) / (ab.x * ab.x + ab.y * ab.y).max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t).distance(pointer)
}

impl App {
    /// Clicks on the drawing shown, one after the other, as the mouse does on its layer of marks:
    /// with the section, dimension, text or a drawing tool on they place what that tool places
    /// (two clicks a section or a dimension), else they pick a mark. `points` are viewport pixels.
    /// Returns what each click that did something sent; none when no drawing is shown.
    pub fn click_marks(&mut self, points: &[(f32, f32)]) -> Option<Vec<String>> {
        let mut state = MarksState::default();
        let mut sent = Vec::new();
        let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0)));
        let event = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        for &(x, y) in points {
            // the layer anew for every click: what the click before made is in it
            let marks = self.marks_layer(self.theme.palette(), crate::app::standalone_language())?;
            let action = canvas::Program::update(&marks, &mut state, &event, bounds, mouse::Cursor::Available(Point::new(x, y)));
            if let Some(message) = action.and_then(|a| a.into_inner().0) {
                sent.push(format!("{message:?}"));
                let _ = self.update(message);
            }
        }
        Some(sent)
    }
}

impl canvas::Program<Message> for ViewMarks {
    type State = MarksState;

    fn update(&self, state: &mut MarksState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let screen = self.screen(bounds);
        if !self.two_clicks() {
            state.first = None;
        }
        // another drawing tool, or none: what was clicked for the last one is gone
        if state.drawing != self.drawing {
            state.drawing = self.drawing;
            state.points.clear();
        }
        if !self.busy() && self.reference_index.is_none() {
            state.aim = None;
        }
        let pointer = cursor.position_in(bounds);
        let picked = self.pick.filter(|_| !self.busy() && !self.transforming && self.reference_index.is_none());
        let target = picked.and_then(|m| match m {
            MarkPick::Note(k) => Some((self.view.clone(), k, 0, 1)),
            MarkPick::Dimension(k) => Some((self.view.clone(), k, 0, 2)),
            MarkPick::Line(k) => Some((self.view.clone(), k, 0, 3)),
            MarkPick::Sign(k) => Some((self.view.clone(), k, 0, 4)),
            MarkPick::Fill(k) => Some((self.view.clone(), k, 0, 5)),
            MarkPick::Crop => Some((self.view.clone(), 0, 0, 6)),
            _ => None,
        });
        if let Some(a) = state.movement.update(event, pointer, target, |p| self.at(&screen,p),
            |d| Message::ShiftMark(self.view.clone(), picked.unwrap(), d)) { return Some(a); }
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                // a side of the crop's frame follows the pointer
                if let (Some(side), Some(p)) = (state.crop_drag, pointer) {
                    let crop = self.crop_with(side, self.at(&screen, p)?)?;
                    return Some(canvas::Action::publish(Message::CropPlan(self.view.clone(), Some(crop))).and_capture());
                }
                // the picked image: a corner dragged sizes it, the image itself moves
                if let (Some((k, corner, grip)), Some(p)) = (state.image_drag, pointer) {
                    let q = self.at(&screen, p)?;
                    let bounds = match corner {
                        Some(corner) => self.image_sized(k, corner, q)?,
                        None => {
                            let [lo, hi] = self.images.get(k)?.bounds;
                            let to = [q[0] + grip[0], q[1] + grip[1]];
                            [to, [to[0] + hi[0] - lo[0], to[1] + hi[1] - lo[1]]]
                        }
                    };
                    return Some(canvas::Action::publish(Message::PlaceImage(self.view.clone(), k, bounds)).and_capture());
                }
                if let (Some((k, grip, last)), Some(p)) = (state.section_drag, pointer) {
                    let (from, to) = self.section_line(k)?;
                    let q = if grip == SectionGrip::Line { self.at(&screen, p)? } else { self.snap(&screen, p)? };
                    let (from, to) = match grip {
                        SectionGrip::Start => (q, to),
                        SectionGrip::End => (from, q),
                        SectionGrip::Line => {
                            let step = [q[0] - last[0], q[1] - last[1]];
                            ([from[0] + step[0], from[1] + step[1]], [to[0] + step[0], to[1] + step[1]])
                        }
                    };
                    state.section_drag = Some((k, grip, q));
                    return Some(canvas::Action::publish(Message::SetSectionLine(k, from, to)).and_capture());
                }
                // a grip of the picked dimension: it shows where it comes, and changes when let go
                if let (Some(drag), Some(p)) = (state.dimension_drag.as_mut(), pointer) {
                    if drag.to.is_some() || drag.pressed.distance(p) > DRAG {
                        drag.to = if drag.grip == DimensionGrip::Line { self.at(&screen, p) } else { self.snap(&screen, p) };
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((k, _)), Some(p)) = (state.note_turn, pointer) {
                    state.note_turn = Some((k, self.turned_to(&screen, k, p)?));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((pressed, to)), Some(p)) = (state.leader_drag.as_mut(), pointer) {
                    if to.is_some() || pressed.distance(p) > DRAG {
                        *to = self.at(&screen, p);
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((_, _, u)), Some(p)) = (state.level_drag.as_mut(), pointer) {
                    *u = self.level_end_at(&screen, p)?;
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((name, end, by)), Some(p)) = (state.run_drag.as_mut(), pointer) {
                    *by = self.run_moved_by(&screen, name, *end, p)?;
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some(drag), Some(p)) = (state.mark_drag.as_mut(), pointer) {
                    self.haul(&screen, drag, p)?;
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((k, grip)), Some(p)) = (state.drag, pointer) {
                    let q = self.at(&screen, p)?;
                    // it shows where it comes; it is moved once, when it is let go
                    let to = [q[0] + grip[0], q[1] + grip[1]];
                    let far = self.notes.get(k).and_then(|n| self.px(&screen, n.at)).zip(self.px(&screen, to)).is_some_and(|(a, b)| a.distance(b) > DRAG);
                    if state.drag_to.is_some() || far {
                        state.drag_to = Some(to);
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if self.reference_index.is_some() {
                    state.aim = pointer.and_then(|p| self.snap(&screen, p));
                    return Some(canvas::Action::request_redraw());
                }
                if self.busy() {
                    let drawn = if self.drawing.is_some() { pointer.and_then(|p| self.draw_snap(&screen, p, &state.points)) } else { None };
                    state.osnap = drawn.and_then(|(_, kind)| kind);
                    state.aim = pointer.and_then(|p| if self.drawing.is_some() { drawn.map(|(q, _)| q) } else if self.two_clicks() || self.levelling || self.level_copying { self.snap(&screen, p) } else { self.at(&screen, p) });
                    // a section follows the directions it is held to while it is aimed, too
                    if let (true, Some(from), Some(aim)) = (self.cutting, state.first, state.aim) {
                        state.aim = Some(self.section_end(from, aim));
                    }
                    return Some(canvas::Action::request_redraw());
                }
                let hover = pointer.and_then(|p| self.mark_at(&screen, p)).is_some();
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if self.transforming => None,
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = pointer?;
                // Split: a line drawn here is cut where it is clicked; else the click is the model's
                if self.splitting && !self.busy() {
                    return match (self.mark_at(&screen, p), self.at(&screen, p)) {
                        (Some(MarkPick::Line(k)), Some(q)) => Some(canvas::Action::publish(Message::SplitLine(self.view.clone(), k, q)).and_capture()),
                        _ => None,
                    };
                }
                // a grip of the crop's frame: a drag takes that side along
                if let Some(side) = self.crop_grip_at(&screen, p) {
                    state.crop_drag = Some(side);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a grip of the picked dimension; clicked twice, its witness lines are edited
                if let Some((k, grips)) = self.dimension_grips(&screen) {
                    let near = grips.into_iter().filter(|(_, at)| at.distance(p) <= GRIP).min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)));
                    if let (Some((grip, _)), Some(from)) = (near, self.at(&screen, p)) {
                        let again = state.last_click.replace((std::time::Instant::now(), MarkPick::Dimension(k)))
                            .is_some_and(|(when, last)| last == MarkPick::Dimension(k) && when.elapsed() < std::time::Duration::from_millis(500));
                        if again {
                            return Some(canvas::Action::publish(Message::ArmDimensionReference(Some((self.view.clone(), k)))).and_capture());
                        }
                        state.dimension_drag = Some(DimensionDrag { dimension: k, grip, pressed: p, from, to: None });
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                }
                // the end of the picked label's leader: a drag takes it along
                if self.leader_grip(&screen).is_some_and(|at| at.distance(p) <= GRIP) {
                    state.leader_drag = Some((p, None));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // the grip of the picked text: a drag turns it about its point
                if let Some((k, _)) = self.turn_grip(&screen, None).filter(|(_, at)| at.distance(p) <= GRIP) {
                    state.note_turn = Some((k, self.notes[k].angle));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a corner of the picked image, or the image itself: a drag takes it along
                if let Some((k, corners)) = self.image_corners() {
                    let q = self.at(&screen, p)?;
                    let corner = (0..4).find(|c| self.px(&screen, corners[*c]).is_some_and(|at| at.distance(p) <= GRIP));
                    if corner.is_some() || (self.images[k].contains(q) && self.mark_at(&screen, p) == Some(MarkPick::Image(k))) {
                        state.image_drag = Some((k, corner, [corners[0][0] - q[0], corners[0][1] - q[1]]));
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                }
                if let Some(i) = self.reference_index {
                    let d = self.dimensions.get(i)?;
                    return Some(match witness_click(&self.view, i, d, self.witness_hit(&screen, i, p), self.snap(&screen, p)?) {
                        Some(message) => canvas::Action::publish(message).and_capture(),
                        None => canvas::Action::capture(),
                    });
                }
                if let Some(kind) = self.drawing {
                    let (q, _) = self.draw_snap(&screen, p, &state.points)?;
                    // a polyline: a click on its last point ends it, one on its first closes it
                    if self.goes_through() {
                        let on = |a: [f64; 2]| self.px(&screen, a).zip(self.px(&screen, q)).is_some_and(|(a, b)| a.distance(b) <= 2.0 * PICK);
                        let (first, last) = (state.points.first().copied(), state.points.last().copied());
                        if state.points.len() >= self.least_points() && last.is_some_and(on) {
                            return self.end_polyline(state, false);
                        }
                        if state.points.len() >= 3 && self.closes() && first.is_some_and(on) {
                            return self.end_polyline(state, true);
                        }
                    }
                    state.points.push(q);
                    if self.takes().is_none_or(|n| state.points.len() < n) {
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                    let points = std::mem::take(&mut state.points);
                    // a line goes on from its end; the others start anew
                    if kind == DrawKind::Line {
                        state.points.push(q);
                    }
                    return Some(self.drew(kind, &points));
                }
                if let (true, Some(i)) = (self.measuring, self.chain) {
                    return Some(canvas::Action::publish(Message::InsertDimensionReference(self.view.clone(), i, self.snap(&screen, p)?)).and_capture());
                }
                if self.two_clicks() {
                    let q = self.snap(&screen, p)?;
                    return match state.first.take() {
                        None => {
                            state.first = Some(q);
                            Some(canvas::Action::request_redraw().and_capture())
                        }
                        Some(from) if self.cutting => Some(canvas::Action::publish(Message::NewSection(from, self.section_end(from, q), self.word)).and_capture()),
                        // the same point again measures nothing: the first one stays
                        Some(from) if (from[0] - q[0]).abs().max((from[1] - q[1]).abs()) < 0.001 => {
                            state.first = Some(from);
                            Some(canvas::Action::request_redraw().and_capture())
                        }
                        Some(from) => Some(canvas::Action::publish(Message::AddDimension(self.view.clone(), from, q)).and_capture()),
                    };
                }
                if self.level_copying {
                    let q = self.snap(&screen, p)?;
                    return Some(canvas::Action::publish(Message::LevelCopyAt(self.view.clone(), q)).and_capture());
                }
                if self.levelling {
                    // on the end of a line when near one, so it says that corner's height exactly
                    let q = self.snap(&screen, p)?;
                    return Some(canvas::Action::publish(Message::AddLevelMark(self.view.clone(), q)).and_capture());
                }
                if self.labelling.is_some() {
                    let q = self.at(&screen, p)?;
                    return Some(canvas::Action::publish(Message::LabelAt(self.view.clone(), q)).and_capture());
                }
                if self.coordinating {
                    // on the end of a line when near one, so it says that corner exactly
                    let q = self.snap(&screen, p).or_else(|| self.at(&screen, p))?;
                    return Some(canvas::Action::publish(Message::AddNote(self.view.clone(), q, coordinate_text(q))).and_capture());
                }
                if let Some(wording) = &self.noting {
                    let q = self.at(&screen, p)?;
                    return Some(canvas::Action::publish(Message::AddNote(self.view.clone(), q, wording.clone())).and_capture());
                }
                // a grip of the level picked: that end follows the pointer
                if let Some((path, right, at)) = self.level_grips(&screen).into_iter().find(|(.., at)| at.distance(p) <= GRIP) {
                    state.level_drag = Some((path, right, self.at(&screen, at)?[0]));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a grip of the grid lines picked, on a view with a look of its own: the same
                if let Some((name, end, _)) = self.run_grips(&screen).into_iter().find(|(.., at)| at.distance(p) <= GRIP) {
                    state.run_drag = Some((name, end, 0.0));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a side of the crop picked, or a point of what else is picked
                if let Some(side) = self.crop_hold(&screen, p) {
                    state.crop_drag = Some(side);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let Some(drag) = self.hold(&screen, p, None) {
                    state.mark_drag = Some(drag);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let all = self.marks_at(&screen, p);
                let under = all.first().copied();
                state.cycle = self.at(&screen, p).filter(|_| !all.is_empty()).map(|q| (q, all, 0));
                match under {
                    Some(MarkPick::Section(k)) => {
                        let again = state.last_click.is_some_and(|(when, last)| last == MarkPick::Section(k) && when.elapsed() < std::time::Duration::from_millis(500));
                        state.last_click = Some((std::time::Instant::now(), MarkPick::Section(k)));
                        // a double click goes to the section; one click picks its mark, and a drag
                        // from there takes an end of it (when it was picked) or all of it along
                        if again {
                            return Some(canvas::Action::publish(Message::OpenSection(k)).and_capture());
                        }
                        // (on an elevation the mark only says where the section is)
                        if let (true, Some(q), Some((_, [a, b]))) = (self.sections_move, self.at(&screen, p), self.section_at(&screen, p)) {
                            let picked = self.pick == Some(MarkPick::Section(k));
                            let grip = if picked && a.distance(p) <= GRIP { SectionGrip::Start } else if picked && b.distance(p) <= GRIP { SectionGrip::End } else { SectionGrip::Line };
                            state.section_drag = Some((k, grip, q));
                        }
                        Some(canvas::Action::publish(Message::PickMark(Some(MarkPick::Section(k)))).and_capture())
                    }
                    Some(pick) => {
                        let again = state.last_click.is_some_and(|(when, last)| last == pick && when.elapsed() < std::time::Duration::from_millis(500));
                        state.last_click = Some((std::time::Instant::now(), pick));
                        // a double click on a text types into it where it stands
                        if let (true, MarkPick::Note(k)) = (again, pick) {
                            state.last_click = None;
                            return Some(canvas::Action::publish(Message::EditNote(k)).and_capture());
                        }
                        // one on the sign of a section or a detail goes to that view
                        if let (true, MarkPick::Sign(_), Some(of)) = (again && self.pick == Some(pick), pick, self.picked_sign.as_ref().and_then(|s| s["view"].as_str())) {
                            state.last_click = None;
                            return Some(canvas::Action::publish(Message::OpenPlan(Arc::from(of))).and_capture());
                        }
                        // one on a dimension edits its witness lines; a drag takes its line along
                        if let (MarkPick::Dimension(k), Some(from)) = (pick, self.at(&screen, p)) {
                            if again && self.pick == Some(pick) {
                                return Some(canvas::Action::publish(Message::ArmDimensionReference(Some((self.view.clone(), k)))).and_capture());
                            }
                            state.dimension_drag = Some(DimensionDrag { dimension: k, grip: DimensionGrip::Line, pressed: p, from, to: None });
                        }
                        // on another mark that was picked already: a drag takes it along
                        state.mark_drag = self.hold(&screen, p, Some(pick));
                        if let (MarkPick::Note(k), Some(q)) = (pick, self.at(&screen, p)) {
                            let at = self.notes[k].at;
                            state.drag = Some((k, [at[0] - q[0], at[1] - q[1]]));
                            state.drag_to = None;
                        }
                        Some(canvas::Action::publish(Message::PickMark(Some(pick))).and_capture())
                    }
                    // a level line or its mark picks the level
                    None => match self.level_at(&screen, p) {
                        Some(path) => Some(canvas::Action::publish(Message::PickLevel(Some(path))).and_capture()),
                        // not taken: the click still picks in the model
                        None if self.picked_level.is_some() => Some(canvas::Action::publish(Message::PickLevel(None))),
                        None => self.pick.is_some().then(|| canvas::Action::publish(Message::PickMark(None))),
                    },
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some((path, right, u)) = state.level_drag.take() {
                    return Some(canvas::Action::publish(Message::LevelEnd(self.view.clone(), path, right, u)).and_capture());
                }
                if let Some((_, end, by)) = state.run_drag.take() {
                    return Some(if by == 0.0 { canvas::Action::request_redraw() } else { canvas::Action::publish(Message::GridRun(self.view.clone(), end, by)) }.and_capture());
                }
                if let Some(drag) = state.mark_drag.take() {
                    return Some(match drag.by {
                        Some(by) => canvas::Action::publish(Message::DragMark(self.view.clone(), drag.pick, drag.grip, by)).and_capture(),
                        None => canvas::Action::request_redraw(),
                    });
                }
                if let Some(drag) = state.dimension_drag.take() {
                    let view = self.view.clone();
                    return Some(match (drag.to, drag.grip) {
                        (Some(to), DimensionGrip::Line) => canvas::Action::publish(Message::ShiftDimensionLine(view, drag.dimension, [to[0] - drag.from[0], to[1] - drag.from[1]])).and_capture(),
                        (Some(to), DimensionGrip::Reference(i)) => canvas::Action::publish(Message::MoveDimensionReference(view, drag.dimension, i, to)).and_capture(),
                        (None, _) => canvas::Action::request_redraw(),
                    });
                }
                if let Some((_, to)) = state.leader_drag.take() {
                    return Some(match (to, self.leads) {
                        (Some(to), Some(leads)) => canvas::Action::publish(Message::ChangeLabel(self.view.clone(), leads.label, crate::app::LabelChange::Point(to))).and_capture(),
                        _ => canvas::Action::request_redraw(),
                    });
                }
                if let Some((k, angle)) = state.note_turn.take() {
                    return Some(if (self.notes.get(k)?.angle - angle).abs() < 1e-9 { canvas::Action::request_redraw() } else {
                        canvas::Action::publish(Message::TurnNote(self.view.clone(), k, angle)).and_capture()
                    });
                }
                if let (Some((k, _)), Some(to)) = (state.drag, state.drag_to.take()) {
                    state.drag = None;
                    return Some(canvas::Action::publish(Message::MoveNote(self.view.clone(), k, to)).and_capture());
                }
                // (the crop follows the pointer: all of that is one step)
                if state.crop_drag.take().is_some() {
                    return Some(canvas::Action::publish(Message::DragDone));
                }
                let dragged = state.section_drag.take().is_some() | state.image_drag.take().is_some();
                state.drag.take().map(|_| canvas::Action::request_redraw()).or_else(|| dragged.then(canvas::Action::request_redraw))
            }
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Tab), modifiers, .. })
                if pointer.is_some() && !modifiers.command() && !modifiers.alt() && !modifiers.shift() => {
                self.next_mark(state, &screen, bounds.size()).map(|m| canvas::Action::publish(m).and_capture())
            }
            // the right button and Enter end the witness lines being edited, the chain being
            // made, or the polyline being drawn
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.reference_index.is_some() && pointer.is_some() => Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. }) if self.reference_index.is_some() => Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()),
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.chain.is_some() && pointer.is_some() => Some(canvas::Action::publish(Message::EndDimensionChain).and_capture()),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. }) if self.chain.is_some() => Some(canvas::Action::publish(Message::EndDimensionChain).and_capture()),
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.goes_through() && !state.points.is_empty() && pointer.is_some() => self.end_polyline(state, false),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. }) if self.goes_through() && !state.points.is_empty() => self.end_polyline(state, false),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => {
                let text = (state.drag_to.take().is_some() && state.drag.take().is_some()) | state.note_turn.take().is_some() | state.leader_drag.take().is_some();
                if state.dimension_drag.take().is_some_and(|d| d.to.is_some()) || text { return Some(canvas::Action::request_redraw().and_capture()); }
                if self.level_copying { return Some(canvas::Action::publish(Message::LevelCopyCancel).and_capture()); }
                if self.reference_index.is_some() { return Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()); }
                if self.chain.is_some() { return Some(canvas::Action::publish(Message::EndDimensionChain).and_capture()); }
                // Esc keeps the polyline drawn so far, and lets go of any other shape begun
                if self.goes_through() && state.points.len() >= 2 {
                    return self.end_polyline(state, false);
                }
                if !state.points.is_empty() {
                    state.points.clear();
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if state.first.take().is_some() {
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if self.drawing.is_some() {
                    return Some(canvas::Action::publish(Message::DrawTool(None)).and_capture());
                }
                if self.measuring {
                    return Some(canvas::Action::publish(Message::DimensionTool(false)).and_capture());
                }
                if self.cutting {
                    return Some(canvas::Action::publish(Message::SectionTool(false)).and_capture());
                }
                if self.labelling.is_some() {
                    return Some(canvas::Action::publish(Message::LabelTool(self.labelling)).and_capture());
                }
                self.noting.is_some().then(|| canvas::Action::publish(Message::NoteTool(false)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &MarksState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("ViewMarks");
        let p = self.palette;
        let screen = self.screen(bounds);
        let ink = p.text;
        let mut frame = Frame::new(renderer, bounds.size());
        // the regions and masks drawn on the view, under all its marks: a mask in the colour of
        // what the view stands on, so what lies under it no longer shows; a region in its ink
        draw_shape_fills(&mut frame, &self.lines, &self.shapes, ink, if self.on_paper { Color::WHITE } else { p.viewport }, &|q| self.px(&screen, q));
        // the sections drawn on the plan: with the section tool, or over the model (as on a sheet
        // the view shows the marks it has itself)
        for ((name, from, to), k) in self.sections.iter().zip(&self.section_marks) {
            let letter = name.rsplit(' ').next().unwrap_or(name).to_string();
            // the picked section, and those open in a tab, show in the accent colour
            let picked = self.pick == Some(MarkPick::Section(*k));
            let lit = picked || self.open_sections.contains(k);
            // on paper the view draws its marks by itself: only what is lit is drawn here
            if self.on_paper && !self.cutting && !lit {
                continue;
            }
            self.draw_section(&mut frame, &screen, *from, *to, letter, if lit { p.accent } else { ink });
            if picked && self.sections_move {
                for end in [*from, *to] {
                    if let Some(at) = self.px(&screen, end) {
                        frame.fill_rectangle(Point::new(at.x - 3.5, at.y - 3.5), Size::new(7.0, 7.0), p.accent);
                    }
                }
            }
        }
        // the grid lines and levels of the view, as its drawing has them
        for d in &self.datums {
            // a grid line runs on past its ends to its bubbles
            let mut line = d.extended(crate::annotations::GRID_EXTENSION as f64);
            let last = line.len() - 1;
            // an end being dragged shows where it is going
            if let Some((_, right, u)) = state.level_drag.as_ref().filter(|_| d.level.is_some() && self.picked_level.as_deref() == Some(d.name.as_str())) {
                let end = if (line[0][0] > line[last][0]) == *right { 0 } else { last };
                line[end][0] = *u;
            }
            if let Some(line) = line.iter().map(|q| self.px(&screen, *q)).collect::<Option<Vec<Point>>>() {
                let mark = GridMark { picked: if d.level.is_none() { self.picked_grids.contains(&d.name) } else { self.picked_level.as_deref() == Some(d.name.as_str()) }, locked: d.level.is_none() && self.locked_grids.contains(&d.name) };
                // a level says its name and its height, on the basis the document shows heights on
                let label = datum_label(&d.name, d.level, self.heights);
                draw_datum(&mut frame, &line, &label, d.level.is_some(), d.bare, self.paper(&screen, d.a) / 1000.0, &self.grid, ink, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE }, mark);
            }
        }
        // over the model the viewport draws the levels; the one picked is lit here
        if let (false, Some(name)) = (self.on_paper, &self.picked_level) {
            for (_, label, a, b) in self.level_hits.iter().filter(|(_, label, ..)| label.starts_with(name.as_str())) {
                let _ = label;
                if let (Some(a), Some(b)) = (self.px(&screen, *a), self.px(&screen, *b)) {
                    frame.stroke(&Path::line(a, b), Stroke::default().with_color(crate::annotations::PICKED).with_width(2.0));
                }
            }
        }
        // the grips of the level picked, on its ends
        for (_, right, at) in self.level_grips(&screen) {
            let at = match state.level_drag.as_ref().filter(|(_, r, _)| *r == right).and_then(|(_, _, u)| self.px(&screen, [*u, self.at(&screen, at)?[1]])) {
                Some(moved) => moved,
                None => at,
            };
            let grip = Path::rectangle(Point::new(at.x - 5.0, at.y - 5.0), Size::new(10.0, 10.0));
            frame.fill(&grip, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(2.0));
        }
        for (at, selected) in &self.grid_grips {
            if let Some(at) = self.px(&screen, *at) {
                let grip = Path::rectangle(Point::new(at.x - 5.0, at.y - 5.0), Size::new(10.0, 10.0));
                frame.fill(&grip, if *selected { p.accent } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
                frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(2.0));
            }
        }
        for (k, d) in self.dimensions.iter().enumerate() {
            let dragged = self.dimension_dragged(state, k);
            let d = dragged.as_ref().unwrap_or(d);
            let lost = d.broken() || d.references().filter_map(|(_, a)| a).any(|a| a.lost);
            let color = if self.pick == Some(MarkPick::Dimension(k)) || self.also.contains(&MarkPick::Dimension(k)) { p.accent } else if lost { Color::from_rgb8(200, 40, 40) } else { ink };
            for (i, (actual, [from, to])) in d.intervals().enumerate() {
                let [Some(a), Some(b)] = [from, to].map(|q| self.px(&screen, q)) else { continue };
                let [Some(first), Some(last)] = actual.map(|q| self.px(&screen, q)) else { continue };
                let mut look = self.look(&screen, from, d.style);
                look.offset = look.paper * d.paper_offset() as f32;
                look.shift = look.paper * d.figure_shift(i) as f32;
                look.behind = Some(if !self.on_paper { p.viewport } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
                draw_interval_px(&mut frame, a, b, [first, last], i == 0, d.interval_value(from,to,look.style), color, look);
            }
        }
        // the grips of the picked dimension: a square on every point it measures (filled where that
        // holds on to the model), a round one on its line
        if let Some((k, grips)) = self.dimension_grips(&screen) {
            let dragged = self.dimension_dragged(state, k);
            let held: Vec<bool> = self.dimensions[k].references().map(|(_, a)| a.is_some_and(|a| !a.lost)).collect();
            for (grip, at) in dragged.map_or(grips, |d| self.grips_of(&screen, &d)) {
                let (shape, full) = match grip {
                    DimensionGrip::Line => (Path::circle(at, 5.0), true),
                    DimensionGrip::Reference(i) => (Path::rectangle(Point::new(at.x - 4.5, at.y - 4.5), Size::new(9.0, 9.0)), held.get(i) == Some(&true)),
                };
                frame.fill(&shape, if full { p.accent } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
                frame.stroke(&shape, Stroke::default().with_color(p.accent).with_width(1.5));
            }
        }
        // the picked image: its frame, and a grip on each corner
        if let Some((_, corners)) = self.image_corners() {
            let on: Vec<Point> = corners.iter().filter_map(|q| self.px(&screen, *q)).collect();
            if on.len() == 4 {
                let boxed = Path::new(|b| {
                    b.move_to(on[0]);
                    for q in &on[1..] { b.line_to(*q); }
                    b.close();
                });
                frame.stroke(&boxed, Stroke::default().with_color(p.accent).with_width(1.5));
                for at in &on {
                    let grip = Path::rectangle(Point::new(at.x - 4.5, at.y - 4.5), Size::new(9.0, 9.0));
                    frame.fill(&grip, Color::WHITE);
                    frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(1.5));
                }
            }
        }
        if let Some(k) = self.reference_index {
            let lit = cursor.position_in(bounds).and_then(|at| self.witness_hit(&screen, k, at));
            draw_witness_grips(&mut frame, &self.witness_lines(&screen, k), lit, p.accent, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            if let (None, Some(c)) = (lit, state.aim.and_then(|q| self.px(&screen, q))) {
                frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5));
            }
        }
        // what is selected: the whole of it filled and outlined, whether the view cuts it or not
        for (_, loops) in self.outlines.iter() {
            let whole = Path::new(|path| {
                for points in loops {
                    let points = match self.crop {
                        Some((lo, hi)) => crate::app::sheets::clip_outline(points, lo, hi),
                        None => points.clone(),
                    };
                    let on: Vec<Point> = points.iter().filter_map(|q| self.px(&screen, *q)).collect();
                    if on.len() < 3 || on.len() != points.len() {
                        continue;
                    }
                    path.move_to(on[0]);
                    for q in &on[1..] {
                        path.line_to(*q);
                    }
                    path.close();
                }
            });
            frame.fill(&whole, canvas::Fill { style: canvas::Style::Solid(Color { a: 0.35, ..p.accent }), rule: canvas::fill::Rule::EvenOdd });
            frame.stroke(&whole, Stroke::default().with_color(p.accent).with_width(2.0));
        }
        // and its cut faces outlined (filled too where it has no outline of its own)
        if let Some(cut) = self.cut.as_ref().filter(|_| !self.selected.is_empty()) {
            let faces = |filled: bool| Path::new(|path| {
                for fill in cut.fills.iter().filter(|f| f.element.is_some_and(|e| self.selected.contains(&e) && filled == !self.outlines.iter().any(|(id, _)| *id == e))) {
                    for points in &fill.loops {
                        let on: Vec<Point> = points.iter().filter_map(|q| self.px(&screen, q.map(f64::from))).collect();
                        if on.len() < 3 || on.len() != points.len() {
                            continue;
                        }
                        path.move_to(on[0]);
                        for q in &on[1..] {
                            path.line_to(*q);
                        }
                        path.close();
                    }
                }
            });
            frame.fill(&faces(true), canvas::Fill { style: canvas::Style::Solid(Color { a: 0.35, ..p.accent }), rule: canvas::fill::Rule::EvenOdd });
            for filled in [true, false] {
                frame.stroke(&faces(filled), Stroke::default().with_color(p.accent).with_width(2.0));
            }
        }
        draw_detail_lines(&mut frame, &self.lines, &self.shapes, &self.pens, self.marks_crop, ink, &|q| self.px(&screen, q), self.paper(&screen, [0.0, 0.0]) / 1000.0);
        draw_art(&mut frame, &self.art, ink, if !self.on_paper { p.viewport } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE }, &|q| self.px(&screen, q), self.paper(&screen, [0.0, 0.0]) / 1000.0);
        self.draw_picked_runs(&mut frame, &screen, state.run_drag.as_ref().map(|(_, end, by)| (*end, *by)));
        // the line picked, with the shape it is part of, and what a drawing tool would draw to
        // where the pointer is
        let through = |lines: &[[[f64; 2]; 2]]| {
            Path::new(|path| {
                for line in lines {
                    let (Some(a), Some(b)) = (self.px(&screen, line[0]), self.px(&screen, line[1])) else { continue };
                    path.move_to(a);
                    path.line_to(b);
                }
            })
        };
        for hit in &self.symbol_hits {
            if !self.selected.contains(&hit.element) { continue; }
            if let Some(lines) = self.lines.get(self.own_lines+hit.lines.start..self.own_lines+hit.lines.end) {
                frame.stroke(&through(lines), Stroke::default().with_color(p.accent).with_width(2.0));
            }
        }
        let first = self.pick.and_then(|pick| if let MarkPick::Line(k) = pick { Some(k) } else { None });
        for k in first.into_iter().chain(self.more.iter().copied().filter(|k| Some(*k) != first)).filter(|k| *k < self.own_lines.min(self.lines.len())) {
            let run = self.run_of(k);
            let path = self.shapes.iter().find(|s| s.first==run.start)
                .and_then(|s| curve_path(s,&self.lines,self.crop,&|q| self.px(&screen,q)))
                .unwrap_or_else(|| {
                    // no further than the view shows them
                    let shown: Vec<_> = self.lines[run.start..run.end.min(self.lines.len())].iter().filter_map(|&[a, b]| match self.crop {
                        Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi).map(|(a, b)| [a, b]),
                        None => Some([a, b]),
                    }).collect();
                    through(&shown)
                });
            frame.stroke(&path, Stroke::default().with_color(p.accent).with_width(2.5));
        }
        self.draw_picked_mark(&mut frame, &screen, state.mark_drag.as_ref());
        if let Some(aim) = state.aim.filter(|_| self.sign_ready.is_some()) {
            self.draw_sign_ready(&mut frame, &screen, &state.points, aim);
        } else if let (Some(kind), Some(aim), false) = (self.drawing, state.aim, state.points.is_empty()) {
            let mut points = state.points.clone();
            points.push(aim);
            frame.stroke(&through(&kind.shape_lines(&points)), Stroke::default().with_color(p.accent).with_width(1.5));
            for a in state.points.iter().filter_map(|q| self.px(&screen, *q)) {
                frame.fill(&Path::circle(a, 3.0), p.accent);
            }
        }
        if let (Some(_), Some(aim)) = (self.drawing, state.aim) {
            if let Some(c) = self.px(&screen, aim) {
                // on an object snap its mark, else a small ring where the click lands
                match state.osnap {
                    Some(kind) => draw_osnap(&mut frame, c, kind, OSNAP),
                    None => frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5)),
                }
            }
        }
        // the crop's frame: a dashed box, and a grip in the middle of each side
        if let Some((lo, hi)) = self.crop.filter(|_| self.crop_frame) {
            let corners: Option<Vec<Point>> = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]].iter().map(|q| self.px(&screen, *q)).collect();
            if let Some(c) = corners {
                let boxed = Path::new(|b| {
                    b.move_to(c[0]);
                    for q in &c[1..] { b.line_to(*q); }
                    b.close();
                });
                let mut line = Stroke::default().with_color(p.accent).with_width(1.5);
                line.line_dash = canvas::LineDash { segments: &[8.0, 4.0], offset: 0 };
                frame.stroke(&boxed, line);
            }
            for (_, q) in self.crop_grips().into_iter().flatten() {
                if let Some(at) = self.px(&screen, q) {
                    let grip = Path::rectangle(Point::new(at.x - 4.5, at.y - 4.5), Size::new(9.0, 9.0));
                    frame.fill(&grip, Color::WHITE);
                    frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(1.5));
                }
            }
        }
        for (k, note) in self.notes.iter().enumerate() {
            // one being dragged shows where it comes, a level mark with the height it has there
            let moved = state.drag.filter(|(i, _)| *i == k).and(state.drag_to).map(|at| {
                let text = if note.level { bim_core::nap::level_label(at[1], self.heights.0, crate::document::level_text_basis(&note.text)) } else { note.text.clone() };
                Note { at, text, ..note.clone() }
            });
            let moved = moved.or_else(|| state.note_turn.filter(|(i, _)| *i == k).map(|(_, angle)| Note { angle, ..note.clone() }));
            let note = moved.as_ref().unwrap_or(note);
            let Some(at) = self.px(&screen, note.at) else { continue };
            let picked = self.pick == Some(MarkPick::Note(k)) || self.also.contains(&MarkPick::Note(k));
            let size = self.note_font_size(&screen, note);
            if self.clears_texts {
                clear_behind(&mut frame, at, note, size, if !self.on_paper { p.viewport } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            }
            let at = if note.level { draw_level_mark(&mut frame, at, size, if picked { p.accent } else { ink }) } else { at };
            draw_paper_note(&mut frame, at, note, size, if picked { p.accent } else { ink }, note.angle as f32);
            if picked {
                if let Some(b) = self.px(&screen, note.at).map(|at| note_bounds(note, at, size)) {
                    frame.stroke(&Path::rectangle(b.position(), b.size()), Stroke::default().with_color(p.accent).with_width(1.0));
                }
            }
        }
        // the grip on the end of the picked label's leader, and the leader as it is pulled
        if let Some(grip) = self.leader_grip(&screen) {
            let pulled = state.leader_drag.and_then(|(_, to)| self.px(&screen, to?));
            if let (Some(to), Some(b)) = (pulled, self.leads.and_then(|leads| self.note_box(&screen, leads.text))) {
                frame.stroke(&Path::line(b.center(), to), Stroke::default().with_color(Color { a: 0.6, ..p.accent }).with_width(1.0));
            }
            let at = pulled.unwrap_or(grip);
            let square = Path::rectangle(Point::new(at.x - 4.0, at.y - 4.0), iced::Size::new(8.0, 8.0));
            frame.fill(&square, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            frame.stroke(&square, Stroke::default().with_color(p.accent).with_width(1.5));
        }
        // the grip the picked text turns by, with its arm
        if let Some((k, grip)) = self.turn_grip(&screen, state.note_turn.map(|(_, angle)| angle)) {
            if state.note_turn.is_some() {
                if let Some(at) = self.px(&screen, self.notes[k].at) {
                    frame.stroke(&Path::line(at, grip), Stroke::default().with_color(Color { a: 0.5, ..p.accent }).with_width(1.0));
                }
            }
            let round = Path::circle(grip, 5.0);
            frame.fill(&round, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            frame.stroke(&round, Stroke::default().with_color(p.accent).with_width(1.5));
        }
        // the dimension or text being made, where the pointer is
        if let Some(q) = state.aim.and_then(|q| Some((q, self.px(&screen, q)?))) {
            let (aim, c) = q;
            match (&self.noting, state.first) {
                (Some(_), _) if self.levelling => {
                    let (size, ink) = (self.note_size(&screen, aim, NOTE_SIZE), Color { a: 0.6, ..p.accent });
                    let at = draw_level_mark(&mut frame, c, size, ink);
                    draw_note(&mut frame, at, &bim_core::nap::level_label(aim[1], self.heights.0, self.spot_basis.unwrap_or(self.heights.1)), size, ink, Align::Left, 0.0);
                }
                // the copy of a level: a line at the height the pointer is at
                (None, None) if self.level_copying => {
                    let ink = Color { a: 0.8, ..p.accent };
                    let dash = [6.0, 4.0];
                    let mut stroke = Stroke::default().with_color(ink).with_width(1.5);
                    stroke.line_dash = canvas::LineDash { segments: &dash, offset: 0 };
                    frame.stroke(&Path::line(Point::new(0.0, c.y), Point::new(bounds.width, c.y)), stroke);
                    draw_note(&mut frame, Point::new(c.x + 6.0, c.y - 4.0), &bim_core::nap::level_label(aim[1], self.heights.0, self.heights.1), 12.0, ink, Align::Left, 0.0);
                }
                (Some(wording), _) => draw_note(&mut frame, c, wording, self.note_size(&screen, aim, self.note_height), Color { a: 0.6, ..p.accent }, Align::Left, 0.0),
                (None, Some(from)) if self.cutting => self.draw_section(&mut frame, &screen, from, aim, String::new(), p.accent),
                (None, Some(from)) => {
                    if let Some(a) = self.px(&screen, from) {
                        let length = Dimension { from, to: aim, style: 0, anchors: [None, None], chain: None }.length();
                        draw_dimension_px(&mut frame, a, c, length, p.accent, self.look(&screen, from, 0));
                    }
                }
                // the chain: from its last reference
                (None, None) => {
                    if let Some(from) = self.chain.and_then(|i| self.dimensions.get(i)).map(|d| d.to) {
                        if let Some(a) = self.px(&screen, from) {
                            let length = Dimension { from, to: aim, style: 0, anchors: [None, None], chain: None }.length();
                            draw_dimension_px(&mut frame, a, c, length, p.accent, self.look(&screen, from, 0));
                        }
                    }
                }
            }
            if self.two_clicks() {
                frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5));
            }
        }
        if let Some(a) = state.first.and_then(|q| self.px(&screen, q)) {
            frame.fill(&Path::circle(a, 3.0), p.accent);
        }
        state.movement.draw(&mut frame,p.accent);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &MarksState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        // nothing (the viewport's own) unless on a dimension or text, so the viewport still zooms
        // and pans under the tools
        match (state.drag.is_some() || state.mark_drag.is_some(), state.hover && !self.busy() && cursor.is_over(bounds)) {
            (true, _) => mouse::Interaction::Grabbing,
            (false, true) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }
}

/// How a dimension is drawn: how far its line stands off what it measures and the height of its
/// figure (logical pixels), what a metre of paper is on screen, and its style.
pub struct DimensionLook<'a> {
    pub offset: f32,
    pub paper: f32,
    pub size: f32,
    /// How far its figure was moved along the line.
    pub shift: f32,
    /// The colour behind its figure, for a style that lets nothing show there.
    pub behind: Option<Color>,
    /// A turned figure is in a kept layer ([`draw_turned_figure`]), so it is left out here.
    pub kept: bool,
    pub style: &'a DimensionStyle,
}

/// The figure of a dimension whose style lets it run along the line: what it says, the middle of
/// its foot, how it is turned and half its width.
struct Figure {
    content: String,
    at: Point,
    angle: f32,
    half: f32,
    face: crate::typeface::Face,
}

/// Turned less than this (radians) a figure stands upright.
const UPRIGHT: f32 = 1e-3;

/// Half the width of a figure, and a little beside it.
fn figure_half(content: &str, look: &DimensionLook) -> f32 {
    look.style.label_family().map_or(content.chars().count() as f32 * 0.6, |family| crate::signs::em_width(&content, &family, false, false) as f32) * look.size / 2.0
}

impl Figure {
    /// That of the dimension from `a` to `b` on screen.
    fn of(a: Point, b: Point, length: f64, look: &DimensionLook) -> Option<Self> {
        let (style, run) = (look.style, a.distance(b));
        if !style.aligned_text || run <= 0.0 {
            return None;
        }
        let (ux, uy) = ((b.x - a.x) / run, (b.y - a.y) / run);
        let angle = Some(style.label_angle(f64::from(ux), f64::from(-uy)) as f32).filter(|angle| angle.abs() > UPRIGHT).unwrap_or(0.0);
        let (sin, cos) = angle.sin_cos();
        let gap = style.label_gap as f32 * look.paper;
        let middle = Point::new((a.x + b.x) / 2.0 + uy * look.offset + ux * look.shift, (a.y + b.y) / 2.0 - ux * look.offset + uy * look.shift);
        let content = style.figure(length);
        let half = figure_half(&content, look);
        let face = style.label_family().as_deref().map_or_else(crate::typeface::Face::default, crate::typeface::Face::of);
        Some(Self { content, at: Point::new(middle.x - sin * gap, middle.y - cos * gap), angle, half, face })
    }

    /// The box it takes when its letters are `size` high.
    fn room(&self, size: f32) -> Vec<Point> {
        let (sin, cos) = self.angle.sin_cos();
        let on = |x: f32, y: f32| Point::new(self.at.x + x * cos - y * sin, self.at.y - x * sin - y * cos);
        let (foot, head) = (-0.25 * size, 1.08 * size);
        vec![on(-self.half, foot), on(self.half, foot), on(self.half, head), on(-self.half, head)]
    }
}

/// Draws the figure of the dimension from `a` to `b` on screen when it is turned, with the pen of
/// a kept layer of `layer` large (see [`draw_turned_note`]).
pub(crate) fn draw_turned_figure(pen: &mut dyn crate::pen::Pen, layer: Size, a: Point, b: Point, length: f64, color: Color, look: &DimensionLook) {
    let Some(figure) = Figure::of(a, b, length, look).filter(|f| f.angle != 0.0) else { return };
    if !crate::typeface::in_reach(layer, figure.at, &figure.content, look.size) {
        return;
    }
    if let Some(paper) = look.behind.filter(|_| look.style.opaque) {
        pen.area(&[figure.room(look.size)], paper);
    }
    if look.size < LEGIBLE {
        pen.area(&[figure.room(look.size)], Color { a: color.a * 0.35, ..color });
        return;
    }
    draw_turned(pen, figure.at, &figure.content, look.size, color, Align::Center, figure.angle, &figure.face);
}

/// A dimension between two screen points: the dimension line `look.offset` to the left of
/// a → b (as seen with y up), extension lines from just off the points to just past it, its
/// style's mark at each end, and the length in its style's unit over the middle.
pub(crate) fn draw_dimension_px(frame: &mut Frame, a: Point, b: Point, length: f64, color: Color, look: DimensionLook) {
    draw_interval_px(frame, a, b, [a,b], true, length, color, look);
}

pub(crate) fn draw_interval_px(frame: &mut Frame, a: Point, b: Point, witnesses: [Point; 2], first_witness: bool, length: f64, color: Color, look: DimensionLook) {
    let run = a.distance(b);
    if run <= 0.0 {
        return;
    }
    let style = look.style;
    let (tick, gap, extension) = (look.paper * style.tick_size as f32, look.paper * style.gap as f32, look.paper * style.extension as f32);
    let (ux, uy) = ((b.x - a.x) / run, (b.y - a.y) / run);
    let (nx, ny) = (uy, -ux);
    let off = |q: Point, d: f32| Point::new(q.x + nx * d, q.y + ny * d);
    let (a2, b2) = (off(a, look.offset), off(b, look.offset));
    // on past its ends as its style says, and under a figure that was moved off it
    let content = style.figure(length);
    let half = figure_half(&content, &look);
    let over = style.overshoot as f32 * look.paper;
    let middle = run / 2.0 + look.shift;
    let (low, high) = if look.shift == 0.0 { (-over, run + over) } else { ((-over).min(middle - half), (run + over).max(middle + half)) };
    let lines = Path::new(|path| {
        for (q, mark) in witnesses.into_iter().zip([a2,b2]).skip(usize::from(!first_witness)) {
            if !style.witness_lines {
                path.move_to(off(mark, -extension));
                path.line_to(off(mark, extension));
                continue;
            }
            let distance = (mark.x - q.x) * nx + (mark.y - q.y) * ny;
            let side = if distance < 0.0 { -1.0 } else { 1.0 };
            path.move_to(off(q, gap.min(distance.abs()) * side));
            path.line_to(off(mark, extension * side));
        }
        path.move_to(Point::new(a2.x + ux * low, a2.y + uy * low));
        path.line_to(Point::new(a2.x + ux * high, a2.y + uy * high));
        if style.tick == Tick::Slash {
            let (sx, sy) = ((ux + nx) * tick, (uy + ny) * tick);
            for q in [a2, b2].into_iter().skip(usize::from(!first_witness)) {
                path.move_to(Point::new(q.x - sx, q.y - sy));
                path.line_to(Point::new(q.x + sx, q.y + sy));
            }
        }
    });
    let weight = crate::drawing2d::Pen::Dimension.weight_mm() as f32 * look.paper / 1000.0;
    frame.stroke(&lines, Stroke::default().with_color(color).with_width(crate::pen::thin(weight)));
    match style.tick {
        Tick::Arrow => {
            // the point on the end of the line, the head lying on the line
            for (q, inward) in [(a2, 1.0), (b2, -1.0)].into_iter().skip(usize::from(!first_witness)) {
                let back = Point::new(q.x + ux * tick * inward, q.y + uy * tick * inward);
                let head = Path::new(|path| {
                    path.move_to(q);
                    path.line_to(off(back, tick * 0.27));
                    path.line_to(off(back, -tick * 0.27));
                    path.close();
                });
                frame.fill(&head, color);
            }
        }
        Tick::Dot => {
            for q in [a2, b2].into_iter().skip(usize::from(!first_witness)) {
                frame.fill(&Path::circle(q, tick / 2.0), color);
            }
        }
        Tick::Ring => {
            for q in [a2, b2].into_iter().skip(usize::from(!first_witness)) {
                frame.stroke(&Path::circle(q, tick / 2.0), Stroke::default().with_color(color).with_width(weight));
            }
        }
        Tick::Slash | Tick::None => {}
    }
    // the length beside the line, clear of it whichever way the line runs
    if let Some(figure) = Figure::of(a, b, length, &look) {
        if look.kept && figure.angle != 0.0 {
            return;
        }
        if let Some(paper) = look.behind.filter(|_| style.opaque) {
            crate::pen::Pen::area(frame, &[figure.room(look.size)], paper);
        }
        draw_note_in(frame, figure.at, &figure.content, look.size, color, Align::Center, figure.angle, &figure.face);
        return;
    }
    let (w, h) = (content.chars().count() as f32 * look.size * 0.6, look.size);
    let clear = nx.abs() * w / 2.0 + ny.abs() * h / 2.0 + look.paper * 0.0015;
    crate::typeface::fill_text(frame, canvas::Text {
        content,
        position: off(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), look.offset + clear),
        align_x: alignment::Horizontal::Center.into(),
        align_y: alignment::Vertical::Center,
        size: crate::kept_canvas::text_size(look.size),
        color,
        font: style.label_family().as_deref().map_or(openaec_ui::fonts::MEDIUM, |name| crate::typeface::Face::of(name).font()),
        ..canvas::Text::default()
    });
}

/// The regions and the masks drawn on a view: a region in a shade of the ink, a mask in the
/// colour `behind`.
pub(crate) fn draw_shape_fills(frame: &mut Frame, lines: &[[[f64; 2]; 2]], shapes: &[crate::document::Shape], ink: Color, behind: Color, to: &dyn Fn([f64; 2]) -> Option<Point>) {
    for shape in shapes.iter().filter(|s| s.kind.fills()) {
        let Some(lines) = lines.get(shape.run()) else { continue };
        let on: Vec<Point> = lines.iter().filter_map(|line| to(line[0])).collect();
        if on.len() < 3 || on.len() != lines.len() {
            continue;
        }
        let outline = Path::new(|path| {
            path.move_to(on[0]);
            for q in &on[1..] {
                path.line_to(*q);
            }
            path.close();
        });
        let color = if shape.kind == crate::document::ShapeKind::Mask { behind } else { Color { a: 0.32, ..ink } };
        frame.fill(&outline, canvas::Fill { style: canvas::Style::Solid(color), rule: canvas::fill::Rule::EvenOdd });
    }
}

/// What the signs of a view draw, in their order: nothing of the view shows within a mask of
/// theirs but the `paper`. Black is the ink of the drawing.
pub(crate) fn draw_art(frame: &mut Frame, ops: &[crate::signs::Op], ink: Color, paper: Color, to: &dyn Fn([f64; 2]) -> Option<Point>, px_per_mm: f32) {
    use crate::signs::Op;
    let shade = |c: [u8; 3]| if c == [0; 3] { ink } else { Color::from_rgb8(c[0], c[1], c[2]) };
    let area = |points: &[[f64; 2]]| -> Option<Path> {
        let on = points.iter().map(|q| to(*q)).collect::<Option<Vec<_>>>()?;
        Some(Path::new(|path| {
            for (k, q) in on.iter().enumerate() {
                if k == 0 { path.move_to(*q) } else { path.line_to(*q) }
            }
            path.close();
        }))
    };
    // lines of one pen that follow each other are one path
    let pen = |op: &Op| if let Op::Line(_, _, width, color) = op { Some((*width, *color)) } else { None };
    let mut rest = ops;
    while let Some(first) = rest.first() {
        if let Some((width, color)) = pen(first) {
            let run = rest.iter().take_while(|op| pen(op) == Some((width, color))).count();
            let lines = Path::new(|path| {
                for op in &rest[..run] {
                    let Op::Line(a, b, ..) = op else { continue };
                    if let (Some(a), Some(b)) = (to(*a), to(*b)) {
                        path.move_to(a);
                        path.line_to(b);
                    }
                }
            });
            frame.stroke(&lines, Stroke::default().with_color(shade(color)).with_width((width as f32 * px_per_mm).max(0.25)));
            rest = &rest[run..];
            continue;
        }
        match first {
            Op::Mask(points) => {
                if let Some(path) = area(points) { frame.fill(&path, paper); }
            }
            Op::Area(points, color) => {
                if let Some(path) = area(points) { frame.fill(&path, shade(*color)); }
            }
            Op::Text(t) => {
                // its height on screen by that of a point as far over it
                let over = [t.at[0], t.at[1] + t.height];
                if let (Some(at), Some(over)) = (to(t.at), to(over)) {
                    let mut face = t.family.as_deref().map_or_else(crate::typeface::Face::default, crate::typeface::Face::of);
                    (face.bold, face.italic) = (t.bold, t.italic);
                    let align = match t.align {
                        crate::drawing2d::Align::Left => Align::Left,
                        crate::drawing2d::Align::Center => Align::Center,
                        crate::drawing2d::Align::Right => Align::Right,
                    };
                    draw_note_in(frame, at, &t.text, at.distance(over), t.color.map_or(ink, shade), align, t.angle as f32, &face);
                }
            }
            Op::Line(..) => {}
        }
        rest = &rest[1..];
    }
}

fn curve_path(s: &crate::document::Shape, lines: &[[[f64;2];2]], crop: Option<([f64;2],[f64;2])>,
    to: &dyn Fn([f64;2])->Option<Point>) -> Option<Path> {
    use crate::document::{Circular, ShapeKind};
    if !matches!(s.kind, ShapeKind::Circle|ShapeKind::Arc) { return None; }
    let edges = lines.get(s.run())?;
    if let Some((lo,hi)) = crop {
        if edges.iter().flatten().any(|q| (0..2).any(|i| q[i]<lo[i] || q[i]>hi[i])) { return None; }
    }
    let curve = Circular::from_edges(edges)?;
    let center = to(curve.center)?;
    let first = to(curve.point(0.))?;
    let radius = first.distance(center);
    if s.kind == ShapeKind::Circle { return Some(Path::circle(center,radius)); }
    let start = (first.y-center.y).atan2(first.x-center.x);
    let sweep = curve.sweep as f32;
    Some(Path::new(|b| b.arc(canvas::path::Arc {
        center, radius, start_angle: iced::Radians(start), end_angle: iced::Radians(start-sweep)
    })))
}

pub(crate) fn draw_detail_lines(frame: &mut Frame, lines: &[[[f64; 2]; 2]], shapes: &[crate::document::Shape], pens: &[(std::ops::Range<usize>, [u8; 3], f64)], crop: Option<([f64; 2], [f64; 2])>, ink: Color, to: &dyn Fn([f64; 2]) -> Option<Point>, px_per_mm: f32) {
    let mut draw = |range: std::ops::Range<usize>, color, width| {
        if range.is_empty() { return; }
        let stroke = Stroke::default().with_color(color).with_width(width);
        let mut curves = shapes.iter().skip_while(|s| s.first < range.start).peekable();
        let path = Path::new(|p| {
            let mut k=range.start;
            while k < range.end.min(lines.len()) {
                if let Some(s) = curves.next_if(|s| s.first == k) {
                    if let Some(path) = curve_path(s,lines,crop,to).filter(|_| s.run().end<=range.end) {
                        frame.stroke(&path,stroke.clone());
                        k=s.run().end;
                        continue;
                    }
                }
                let [a,b]=lines[k];
                k+=1;
                let Some((a, b)) = crate::drawing2d::crop_segment(a, b, crop) else { continue };
                if let (Some(a), Some(b)) = (to(a), to(b)) {
                    p.move_to(a);
                    p.line_to(b);
                }
            }
        });
        frame.stroke(&path, Stroke::default().with_color(color).with_width(width));
    };
    let base = crate::pen::thin(crate::drawing2d::Pen::Detail.weight_mm() as f32 * px_per_mm);
    let mut start = 0;
    for (range, [r, g, b], width) in pens {
        draw(start..range.start, ink, base);
        // (black is the ink of the paper, which is light on a dark one)
        let color = if [*r, *g, *b] == [0; 3] { ink } else { Color::from_rgb8(*r, *g, *b) };
        draw(range.clone(), color, crate::pen::thin(*width as f32 * px_per_mm));
        start = range.end;
    }
    draw(start..lines.len(), ink, base);
}

/// A grid line or a level of a view on its drawing, from `a` to `b` on screen, as `grid` draws
/// it (its width, its dashes, its colour where it has one, else `ink`); a grid line with its
/// name in a bubble past both ends, a level with its name past its end.
#[allow(clippy::too_many_arguments)]
/// What a datum line says: a grid line its name; a level its name and its height as the
/// document shows heights (peil, NAP or both), `Begane grond  +0.000 = NAP +1.500`.
pub(crate) fn datum_label(name: &str, level: Option<f64>, heights: (Option<f64>, bim_core::LevelBasis)) -> String {
    match level {
        Some(z) => format!("{name}  {}", bim_core::nap::level_label(z, heights.0, heights.1)),
        None => name.to_string(),
    }
}

/// A pen of `mm` on paper as wide on screen at `px_per_mm`, never under a pixel: zoomed out, a
/// line as thin as on paper would fade away.
pub(crate) fn pen_px(mm: f64, px_per_mm: f32) -> f32 {
    crate::pen::thin((mm as f32 * px_per_mm).max(1.0))
}

/// A metre of paper on screen at most, under a camera in perspective: 3.5 pixels a millimetre, so
/// a grid line's bubble is 28 pixels across.
const LARGEST_IN_PERSPECTIVE: f32 = 3500.0;

/// The strokes of a line `length` long in `dashes` (a dash, a gap, and so on), each from where to
/// where: the last one ends at `length` itself, however the lengths before it are rounded. With no
/// dashes, or more of them than can be told apart, the line whole.
fn dash_runs(length: f32, dashes: &[f32]) -> Vec<(f32, f32)> {
    let period: f32 = dashes.iter().sum();
    if dashes.len() < 2 || !(period > 0.0) || length / period > 2000.0 {
        return vec![(0.0, length)];
    }
    let mut runs = Vec::new();
    for turn in 0..=(length / period).ceil() as usize {
        // (counted from the start of its turn, so nothing adds up along the line)
        let mut from = turn as f32 * period;
        for pair in dashes.chunks(2) {
            if from < length - 0.01 {
                runs.push((from, (from + pair[0]).min(length)));
            }
            from += pair.iter().sum::<f32>();
        }
    }
    // the line reaches what stands at its end
    if let Some(last) = runs.last_mut() {
        last.1 = length;
    }
    runs
}

/// The stretch of `line` between `from` and `to` along it, with the corners it passes.
fn stretch(line: &[Point], from: f32, to: f32) -> Vec<Point> {
    let (mut points, mut walked) = (Vec::new(), 0.0);
    for w in line.windows(2) {
        let (a, b, long) = (w[0], w[1], w[0].distance(w[1]));
        let at = |d: f32| Point::new(a.x + (b.x - a.x) * d / long, a.y + (b.y - a.y) * d / long);
        if long > 0.0 && walked <= to && walked + long >= from {
            if points.is_empty() {
                points.push(at((from - walked).clamp(0.0, long)));
            }
            points.push(at((to - walked).clamp(0.0, long)));
        }
        walked += long;
    }
    points
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_datum(frame: &mut Frame, line: &[Point], name: &str, level: bool, bare: [bool; 2], px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, paper: Color, mark: GridMark) {
    let length: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    if length < 1.0 || !px_per_mm.is_finite() || px_per_mm <= 0.0 {
        return;
    }
    draw_datum_lines(frame, line, name, level, bare, px_per_mm, grid, ink, paper, mark);
    draw_datum_name(frame, line, name, level, bare, px_per_mm, grid, ink, paper, mark);
}

/// The colour a grid line or level is drawn in, and how wide (pixels).
fn datum_ink(px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, mark: GridMark) -> (Color, f32) {
    let weight = pen_px(grid.width, px_per_mm);
    // picked ones are drawn heavier, as in the 3D view
    if mark.picked {
        (crate::annotations::PICKED, weight * 1.8)
    } else if mark.locked {
        (crate::annotations::LOCKED, weight * 1.3)
    } else {
        (grid.colour.map_or(ink, |c| Color::from_rgb8(c[0], c[1], c[2])), weight)
    }
}

/// Where the bubbles of a grid line stand that has them, and how large they are.
fn datum_bubbles(line: &[Point], name: &str, bare: [bool; 2], px_per_mm: f32) -> (Vec<Point>, f32) {
    let font = crate::kept_canvas::text_size(2.5 * px_per_mm / 0.72);
    let radius = crate::annotations::grid_label_radius(4.0 * px_per_mm, font.0, name);
    let centres = bubble_places(line, radius).into_iter().flatten().zip(bare).filter(|(_, bare)| !bare).map(|(centre, _)| centre).collect();
    (centres, radius)
}

/// The line of a grid line or level ([`draw_datum`]) and its bubbles, without its name.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_datum_lines(pen: &mut dyn crate::pen::Pen, line: &[Point], name: &str, level: bool, bare: [bool; 2], px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, paper: Color, mark: GridMark) {
    let length: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    if length < 1.0 || !px_per_mm.is_finite() || px_per_mm <= 0.0 {
        return;
    }
    // its dashes fitted, so it reaches its bubbles
    let dash: Vec<f32> = crate::drawing2d::fitted_dashes(grid, f64::from(length / px_per_mm)).dashes.iter().map(|mm| *mm as f32 * px_per_mm).collect();
    let (ink, weight) = datum_ink(px_per_mm, grid, ink, mark);
    let stroke = crate::pen::Line { width: weight, color: ink, round: false, dashes: &[] };
    // stroke by stroke: a pattern walked along the line leaves its last dash out at one zoom and
    // not at the next, and the line then stops short of its bubble
    let runs = dash_runs(length, &dash);
    let mut strokes = runs.into_iter().flat_map(|(from, to)| {
        let points = stretch(line, from, to);
        (1..points.len()).map(move |k| (points[k - 1], points[k])).collect::<Vec<_>>()
    });
    pen.lines(&mut strokes, stroke);
    if !level {
        let (centres, radius) = datum_bubbles(line, name, bare, px_per_mm);
        pen.dots(&mut centres.iter().copied(), radius, paper);
        pen.rings(&mut centres.into_iter(), radius, ink, weight);
    }
}

/// The name of a grid line or level ([`draw_datum`]), and the padlock of a locked one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_datum_name(frame: &mut Frame, line: &[Point], name: &str, level: bool, bare: [bool; 2], px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, paper: Color, mark: GridMark) {
    if line.len() < 2 || !px_per_mm.is_finite() || px_per_mm <= 0.0 {
        return;
    }
    let (a, b) = (line[0], line[line.len() - 1]);
    let (ink, _) = datum_ink(px_per_mm, grid, ink, mark);
    let label = |frame: &mut Frame, position: Point, align: alignment::Horizontal| {
        crate::typeface::fill_text_near(frame, canvas::Text {
            content: name.to_string(),
            position,
            align_x: align.into(),
            align_y: alignment::Vertical::Center,
            size: crate::kept_canvas::text_size(2.5 * px_per_mm / 0.72),
            color: ink,
            font: openaec_ui::fonts::MEDIUM,
            ..canvas::Text::default()
        });
    };
    if level {
        // the level's name past the end on the right
        let end = if a.x >= b.x { a } else { b };
        label(frame, Point::new(end.x + 1.5 * px_per_mm, end.y), alignment::Horizontal::Left);
        return;
    }
    let (centres, bubble) = datum_bubbles(line, name, bare, px_per_mm);
    for centre in centres {
        label(frame, centre, alignment::Horizontal::Center);
        if mark.locked {
            // a padlock at the bubble's outer shoulder, as small as the bubble is
            crate::annotations::draw_padlock(frame, Point::new(centre.x + bubble * 0.55, centre.y - bubble * 1.15), ink, paper, (bubble / 10.0).max(0.8));
        }
    }
}

/// Where the bubbles of radius `radius` of a grid line drawn through `line` stand: just past its
/// first and its last point, the way the line comes there. `None` for a line of no length.
pub(crate) fn bubble_places(line: &[Point], radius: f32) -> Option<[Point; 2]> {
    let past = |end: Point, from: Point| {
        let run = end.distance(from);
        (run > 0.0).then(|| Point::new(end.x + (end.x - from.x) / run * radius, end.y + (end.y - from.y) / run * radius))
    };
    let last = line.len().checked_sub(1)?;
    let before = |end: usize, mut order: Box<dyn Iterator<Item = usize>>| order.find(|k| line[*k].distance(line[end]) > 0.01).map(|k| line[k]);
    Some([past(line[0], before(0, Box::new(1..=last))?)?, past(line[last], before(last, Box::new((0..last).rev()))?)?])
}

/// What a grid line shows besides its drawing: that it is picked (light blue, heavier) or locked
/// (amber, with a padlock at the bubbles). A sheet shows neither: it is the drawing as it goes out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct GridMark {
    pub picked: bool,
    pub locked: bool,
}

/// The triangle of a level mark, its point down on `at`, as high as its text (`size`), with a short
/// line at that height; returns where its text stands, beside it.
pub(crate) fn draw_level_mark(frame: &mut Frame, at: Point, size: f32, color: Color) -> Point {
    let h = size * 0.9;
    let mark = Path::new(|b| {
        b.move_to(at);
        b.line_to(Point::new(at.x - h * 0.5, at.y - h));
        b.line_to(Point::new(at.x + h * 0.5, at.y - h));
        b.close();
    });
    let stroke = Stroke::default().with_color(color).with_width(1.0);
    frame.stroke(&mark, stroke);
    frame.stroke(&Path::line(Point::new(at.x - h, at.y), Point::new(at.x + h * 3.5, at.y)), stroke);
    Point::new(at.x + h * 0.8, at.y - 1.0)
}

/// A text standing on a screen point: its lower left, the middle of its foot or its lower right,
/// turned about it by `angle` (radians, counter-clockwise).
pub(crate) fn draw_note(frame: &mut Frame, at: Point, wording: &str, size: f32, color: Color, align: Align, angle: f32) {
    draw_note_in(frame, at, wording, size, color, align, angle, &crate::typeface::Face::default());
}

/// Coordinates in the local baseline frame, shared by a view and its sheet.
fn text_rect(note: &Note, size: f32) -> Rectangle {
    let width = note.paper_face().measure(&note.text, size);
    let x = match note.align { Align::Left => 0., Align::Center => -width / 2., Align::Right => -width };
    let lines = note.text.lines().count().max(1) as f32;
    Rectangle::new(Point::new(x, -size * 0.88), Size::new(width, size * (1.12 + (lines-1.) * 1.3)))
}

pub(crate) fn note_contains(note: &Note, at: Point, size: f32, p: Point, tolerance: f32) -> bool {
    let (s,c) = (note.angle as f32).sin_cos();
    let (x,y) = (p.x-at.x, p.y-at.y);
    let q = Point::new(c*x-s*y, s*x+c*y);
    // Avoid laying out every paragraph on every pointer movement.
    if q.y < -size-tolerance || q.y > size * (note.text.lines().count() as f32 * 1.3) + tolerance { return false; }
    text_rect(note, size).expand(tolerance).contains(q)
}

pub(crate) fn note_bounds(note: &Note, at: Point, size: f32) -> Rectangle {
    let r = text_rect(note, size);
    let (s,c) = (note.angle as f32).sin_cos();
    let (x,y) = (r.x+r.width/2., r.y+r.height/2.);
    let w = c.abs()*r.width + s.abs()*r.height;
    let h = s.abs()*r.width + c.abs()*r.height;
    Rectangle::new(Point::new(at.x+c*x+s*y-w/2., at.y-s*x+c*y-h/2.), Size::new(w,h))
}

/// Leaves out what is drawn behind the lines of a text that stands at `at`, in the colour of the
/// paper.
pub(crate) fn clear_behind(pen: &mut dyn crate::pen::Pen, at: Point, note: &Note, size: f32, paper: Color) {
    // too small to read: nothing to make room for
    if note.level || size < 3.0 {
        return;
    }
    for corners in note.rooms(f64::from(size)) {
        pen.area(&[corners.map(|[x, y]| Point::new(at.x + x as f32, at.y - y as f32)).to_vec()], paper);
    }
}

/// A text as [`draw_note`] draws it, set in the typeface its file names.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_paper_note(frame: &mut Frame, at: Point, note: &crate::document::Note, size: f32, color: Color, angle: f32) {
    let face = note.paper_face();
    let descent = face.baseline_to_bottom(&note.text, size);
    let (sin, cos) = angle.sin_cos();
    let bottom = Point::new(at.x + sin * descent, at.y + cos * descent);
    draw_note_in(frame, bottom, &note.text, size, color, note.align, angle, &face);
}

/// Smaller than this (pixels) a text is no text on screen but a grey stroke, and is drawn as one.
const LEGIBLE: f32 = 2.0;

/// Whether a text is drawn letter by letter as shapes: one that is turned. The screen's own
/// letters stand upright, so each letter of it is worked out from its outline; a drawing of a
/// curved building has hundreds of such texts, and they are kept in a layer of their own
/// ([`super::paper::PaperLetters`]).
pub(crate) fn is_turned(note: &Note) -> bool {
    note.angle != 0.0 && !note.level && note.face.plain(&note.text)
}

/// Draws a turned text ([`is_turned`]) as [`draw_paper_note`] does, with the pen of a kept layer
/// of `layer` large: nothing when it lies beyond what that layer keeps.
pub(crate) fn draw_turned_note(pen: &mut dyn crate::pen::Pen, layer: Size, at: Point, note: &Note, size: f32, color: Color) {
    if !crate::typeface::in_reach(layer, at, &note.text, size) {
        return;
    }
    if size < LEGIBLE {
        let faint = Color { a: color.a * 0.35, ..color };
        for corners in note.rooms(f64::from(size)) {
            pen.area(&[corners.map(|[x, y]| Point::new(at.x + x as f32, at.y - y as f32)).to_vec()], faint);
        }
        return;
    }
    let face = note.paper_face();
    let angle = note.angle as f32;
    let foot = face.baseline_to_bottom(&note.text, size);
    draw_turned(pen, Point::new(at.x + angle.sin() * foot, at.y + angle.cos() * foot), &note.text, size, color, note.align, angle, &face);
}

/// Draws a text letter by letter as shapes, turned by `angle` about `at`: the left, the middle or
/// the right of its lowest edge.
#[allow(clippy::too_many_arguments)]
fn draw_turned(pen: &mut dyn crate::pen::Pen, at: Point, wording: &str, size: f32, color: Color, align: Align, angle: f32, face: &crate::typeface::Face) {
    let (sin, cos) = angle.sin_cos();
    // the screen's y runs down
    let turned = lyon_tessellation::math::Transform::new(cos, -sin, sin, cos, at.x, at.y);
    let text = canvas::Text {
        content: wording.to_string(),
        position: Point::ORIGIN,
        align_x: match align {
            Align::Left => alignment::Horizontal::Left,
            Align::Center => alignment::Horizontal::Center,
            Align::Right => alignment::Horizontal::Right,
        }.into(),
        align_y: alignment::Vertical::Bottom,
        size: crate::kept_canvas::text_size(size),
        color: face.color.map_or(color, |c| Color { a: color.a, ..Color::from_rgb8(c[0], c[1], c[2]) }),
        font: face.font(),
        ..canvas::Text::default()
    };
    text.draw_with(|letter, color| pen.shape(&letter.transform(&turned), color));
}

pub(crate) fn draw_note_in(frame: &mut Frame, at: Point, wording: &str, size: f32, color: Color, align: Align, angle: f32, face: &crate::typeface::Face) {
    if !crate::typeface::may_show(frame, at, wording, size) {
        return;
    }
    let align_x = match align {
        Align::Left => alignment::Horizontal::Left,
        Align::Center => alignment::Horizontal::Center,
        Align::Right => alignment::Horizontal::Right,
    };
    let text = |position: Point| canvas::Text {
        content: wording.to_string(),
        position,
        align_x: align_x.into(),
        align_y: alignment::Vertical::Bottom,
        size: crate::kept_canvas::text_size(size),
        color,
        ..canvas::Text::default()
    };
    if angle == 0.0 {
        face.fill(frame, text(at));
        return;
    }
    frame.with_save(|frame| {
        frame.translate(iced::Vector::new(at.x, at.y));
        // the screen's y runs down
        frame.rotate(-angle);
        face.fill(frame, text(Point::ORIGIN));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_line_says_its_height_on_the_basis_chosen() {
        use bim_core::LevelBasis::{Both, Nap, Peil};
        assert_eq!(datum_label("Begane grond", Some(0.0), (Some(1.5), Both)), "Begane grond  +0.000 = NAP +1.500");
        assert_eq!(datum_label("Begane grond", Some(0.0), (Some(1.5), Nap)), "Begane grond  NAP +1.500");
        assert_eq!(datum_label("Eerste", Some(2.7), (Some(1.5), Peil)), "Eerste  +2.700");
        // no reference height: the peil whatever the basis; a grid line only its name
        assert_eq!(datum_label("Eerste", Some(2.7), (None, Both)), "Eerste  +2.700");
        assert_eq!(datum_label("A", None, (Some(1.5), Both)), "A");
    }
    
    

    #[test]
    fn the_drawing_tools_draw_their_shape_through_the_points_clicked() {
        let length = |l: &[[f64; 2]; 2]| (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
        let joined = |lines: &[[[f64; 2]; 2]]| lines.windows(2).all(|w| w[0][1] == w[1][0]);
        // every tool has a name, a command, an icon and a hint of its own
        for kind in DrawKind::ALL {
            assert!(!kind.label(Language::English).is_empty() && !kind.hint(Language::Dutch).is_empty(), "{kind:?}");
            assert!(crate::b2::has(kind.icon()), "{kind:?}: {}", kind.icon());
            assert_eq!(DrawKind::ALL.iter().filter(|k| k.command() == kind.command()).count(), 1, "{kind:?}");
            // nothing with fewer than two points
            assert!(kind.shape_lines(&[]).is_empty() && kind.shape_lines(&[[1.0, 1.0]]).is_empty(), "{kind:?}");
        }
        // a polyline goes through every point; closed, it comes back to its first
        let open = DrawKind::Polyline.shape_lines(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0]]);
        assert_eq!(open, vec![[[0.0, 0.0], [2.0, 0.0]], [[2.0, 0.0], [2.0, 1.0]]]);
        assert_eq!(DrawKind::Polyline.clicks(), None);
        // a spline runs through every point clicked, and smoothly on where it is closed
        let clicked = [[0.0, 0.0], [2.0, 1.0], [4.0, 0.0], [2.0, -3.0]];
        let open = DrawKind::Spline.shape_lines(&clicked);
        assert!(clicked.iter().all(|q| open.iter().any(|g| g[0] == *q || g[1] == *q)) && open.len() >= 24, "{}", open.len());
        assert!(open.windows(2).all(|w| w[0][1] == w[1][0]));
        let closed = DrawKind::Spline.shape_lines(&[clicked[0], clicked[1], clicked[2], clicked[3], clicked[0]]);
        assert_eq!((closed[0][0], closed[closed.len() - 1][1]), (clicked[0], clicked[0]));
        assert!(closed.len() > open.len());
        // an arc from (1, 0) through (0, 1) to (-1, 0): half the unit circle, over the top
        let arc = DrawKind::Arc.shape_lines(&[[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]]);
        assert!(arc.len() >= 2 && joined(&arc), "{} chords", arc.len());
        assert_eq!((arc[0][0], arc[arc.len() - 1][1]), ([1.0, 0.0], [-1.0, 0.0]), "its ends are the points clicked");
        assert!(arc.iter().all(|l| (l[0][0].hypot(l[0][1]) - 1.0).abs() < 1e-9 && l[0][1] >= -1e-9), "on the circle, above the axis");
        assert!((arc.iter().map(length).sum::<f64>() - std::f64::consts::PI).abs() < 0.01);
        // the same ends through the point below: the other half
        let under = DrawKind::Arc.shape_lines(&[[1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]]);
        assert!(under.iter().all(|l| l[0][1] <= 1e-9) && joined(&under));
        // three points in a line are a line, and two show the chord while the third is looked for
        assert_eq!(DrawKind::Arc.shape_lines(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]), vec![[[0.0, 0.0], [2.0, 0.0]]]);
        assert_eq!(DrawKind::Arc.shape_lines(&[[0.0, 0.0], [1.0, 1.0]]), vec![[[0.0, 0.0], [1.0, 1.0]]]);
        // an ellipse about (1, 1): 2 along x, and 0.5 the other way, whichever side is clicked
        for side in [[1.0, 1.5], [4.0, 0.5]] {
            let ellipse = DrawKind::Ellipse.shape_lines(&[[1.0, 1.0], [3.0, 1.0], side]);
            assert!(ellipse.len() == 48 && joined(&ellipse) && ellipse[0][0] == ellipse[47][1], "closed");
            assert!(ellipse.iter().all(|l| (((l[0][0] - 1.0) / 2.0).powi(2) + ((l[0][1] - 1.0) / 0.5).powi(2) - 1.0).abs() < 1e-9));
        }
        // an axis turned a quarter: the ellipse turns with it
        let turned = DrawKind::Ellipse.shape_lines(&[[0.0, 0.0], [0.0, 2.0], [0.5, 0.0]]);
        assert!(turned.iter().all(|l| ((l[0][0] / 0.5).powi(2) + (l[0][1] / 2.0).powi(2) - 1.0).abs() < 1e-9));
    }

}

#[cfg(test)]
mod pen_tests {
    use super::dash_runs;

    #[test]
    fn a_grid_line_reaches_its_bubble_at_every_zoom() {
        let grid = bim_library::drawing::Drawn { width: 0.18, dashes: vec![12.0, 3.0, 0.5, 3.0], colour: None };
        for step in 0..4000 {
            let px_per_mm = 0.3 * 1.0021f32.powi(step);
            let length = 187.3 * px_per_mm;
            let dash: Vec<f32> = crate::drawing2d::fitted_dashes(&grid, f64::from(length / px_per_mm)).dashes.iter().map(|mm| *mm as f32 * px_per_mm).collect();
            let runs = dash_runs(length, &dash);
            let (first, last) = (runs[0], runs[runs.len() - 1]);
            assert!(first.0 == 0.0 && last.1 == length, "{px_per_mm}");
            // it ends in a whole dash, as it begins, and always in as many
            assert!(((last.1 - last.0) / (first.1 - first.0) - 1.0).abs() < 0.01 && runs.len() == 19, "{px_per_mm}: {} {last:?}", runs.len());
        }
        assert_eq!(dash_runs(5.0, &[]), [(0.0, 5.0)]);
    }

    #[test]
    fn what_is_cut_stays_as_much_thicker_than_a_grid_line_as_on_paper() {
        let (cut, beyond) = ((0.5, super::LEAST_CUT), (0.18, super::LEAST_BEYOND));
        // zoomed in far on a plan at 1:50, 63 pixels to a millimetre of paper
        let grid = super::pen_px(0.18, 63.0);
        assert!((super::line_px(cut, 63.0) / grid - 0.5 / 0.18).abs() < 1e-3);
        assert!((super::line_px(beyond, 63.0) - grid).abs() < 1e-3);
        // zoomed out they stay to be seen
        assert_eq!((super::line_px(cut, 0.1), super::line_px(beyond, 0.1)), (super::LEAST_CUT, super::LEAST_BEYOND));
    }

    #[test]
    fn a_pen_is_never_thinner_on_screen_than_a_pixel() {
        // 0.18 mm at 0.5 px per mm (a plan at 1:50, zoomed out) would be 0.09 px
        assert_eq!(super::pen_px(0.18, 0.5), 1.0);
        // near, it is as wide as on paper
        assert!((super::pen_px(0.18, 20.0) - 3.6).abs() < 1e-5);
    }
}

/// What the coordinate tool writes at a point of a floor plan: its x and y in the model, in
/// metres to the millimetre.
pub fn coordinate_text(at: [f64; 2]) -> String {
    format!("X {:.3}  Y {:.3}", at[0], at[1])
}
