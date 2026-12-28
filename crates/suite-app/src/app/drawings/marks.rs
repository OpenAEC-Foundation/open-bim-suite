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

mod shown;
mod picked;
mod standard;
mod layer;
mod program;
mod draw;
pub use draw::*;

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
    /// The first two clicks are one side, the third how far the other reaches: at any angle.
    RectangleOnSide,
    /// About the first click, with a corner on the second.
    RectangleFromMiddle,
    /// About the first click, through the second.
    Circle,
    /// The two clicks are the ends of its diameter.
    CircleAcross,
    /// Through the three clicks.
    CircleThrough,
    /// From the first click through the second to the third.
    Arc,
    /// About the first click: the second is the end of one axis, the third how far the other
    /// reaches.
    Ellipse,
    /// A smooth curve through every click, until it is ended or closed.
    Spline,
    /// Two opposite corners and the inner corner: an L as wide and high as the first two say.
    LShape,
    /// A smooth curve drawn towards the points clicked: it starts in the first and ends in the
    /// last, and the others pull it without lying on it.
    SplineControl,
    /// A closed outline through every click, filled in.
    Region,
    /// A closed outline through every click that hides what the view draws within it.
    Mask,
    /// A sign of the drawing: a text with its leader, the mark of a net or a section, bars.
    Sign(SignKind),
    /// A 2D component of the library (its id), with its lower left corner on the click.
    Component(&'static str),
    /// The base point of the block that is made of what was picked.
    BlockBase,
    /// The block with this number, placed at every click.
    Block(u32),
}

impl DrawKind {
    pub const ALL: [DrawKind; 15] = [DrawKind::Line, DrawKind::Polyline, DrawKind::Rectangle, DrawKind::RectangleOnSide, DrawKind::RectangleFromMiddle, DrawKind::Circle, DrawKind::CircleAcross, DrawKind::CircleThrough, DrawKind::Arc, DrawKind::Ellipse, DrawKind::Spline, DrawKind::SplineControl, DrawKind::LShape, DrawKind::Region, DrawKind::Mask];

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
            DrawKind::RectangleOnSide => l.text("Rechthoek op een zijde", "Rectangle on a side"),
            DrawKind::RectangleFromMiddle => l.text("Rechthoek vanuit het midden", "Rectangle from its middle"),
            DrawKind::Circle => l.text("Cirkel", "Circle"),
            DrawKind::CircleAcross => l.text("Cirkel op 2 punten", "Circle on 2 points"),
            DrawKind::CircleThrough => l.text("Cirkel door 3 punten", "Circle through 3 points"),
            DrawKind::Arc => l.text("Boog", "Arc"),
            DrawKind::Ellipse => l.text("Ellips", "Ellipse"),
            DrawKind::Spline => l.text("Spline", "Spline"),
            DrawKind::LShape => l.text("L-vorm", "L-shape"),
            DrawKind::SplineControl => l.text("Stuurpuntspline", "Control spline"),
            DrawKind::Region => l.text("Gevuld gebied", "Filled region"),
            DrawKind::Mask => l.text("Maskering", "Masking region"),
            DrawKind::Sign(sign) => super::sign_tools::label(sign, l),
            DrawKind::BlockBase => l.text("Blok maken", "Make block"),
            DrawKind::Block(_) => l.text("Blok", "Block"),
            DrawKind::Component(_) => l.text("2D-component", "2D component"),
        }
    }

    /// The id of its command.
    pub fn command(self) -> &'static str {
        match self {
            DrawKind::Line => "draw.line",
            DrawKind::Polyline => "draw.polyline",
            DrawKind::Rectangle => "draw.rectangle",
            DrawKind::RectangleOnSide => "draw.rectangle-on-side",
            DrawKind::RectangleFromMiddle => "draw.rectangle-from-middle",
            DrawKind::Circle => "draw.circle",
            DrawKind::CircleAcross => "draw.circle-across",
            DrawKind::CircleThrough => "draw.circle-through",
            DrawKind::Arc => "draw.arc",
            DrawKind::Ellipse => "draw.ellipse",
            DrawKind::Spline => "draw.spline",
            DrawKind::LShape => "draw.l-shape",
            DrawKind::SplineControl => "draw.spline-control",
            DrawKind::Region => "draw.region",
            DrawKind::Mask => "draw.mask",
            DrawKind::Sign(sign) => super::sign_tools::command(sign),
            DrawKind::BlockBase => "draw.block",
            DrawKind::Block(_) => "draw.block-insert",
            DrawKind::Component(_) => "annotate.component",
        }
    }

    /// Its icon.
    pub fn icon(self) -> &'static str {
        match self {
            DrawKind::Line => "draw.line",
            DrawKind::Polyline => "draw.polyline",
            DrawKind::Rectangle | DrawKind::RectangleOnSide | DrawKind::RectangleFromMiddle => "draw.rectangle",
            DrawKind::Circle | DrawKind::CircleAcross | DrawKind::CircleThrough => "draw.circle",
            DrawKind::Arc => "draw.arc",
            DrawKind::Ellipse => "draw.ellipse",
            // an outline, as the polyline and the rectangle are
            DrawKind::LShape | DrawKind::Region => "draw.polyline",
            DrawKind::Spline | DrawKind::SplineControl => "sketch.spline",
            DrawKind::Mask => "draw.rectangle",
            DrawKind::Sign(sign) => super::sign_tools::icon(sign),
            DrawKind::BlockBase | DrawKind::Block(_) => "section.fit-selection",
            DrawKind::Component(_) => "draw.component",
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
            DrawKind::RectangleOnSide => l.text("Klik de twee einden van een zijde en hoe ver de rechthoek reikt.", "Click the two ends of a side and how far the rectangle reaches."),
            DrawKind::RectangleFromMiddle => l.text("Klik het midden en een hoek.", "Click the middle and a corner."),
            DrawKind::CircleAcross => l.text("Klik twee punten recht tegenover elkaar op de cirkel.", "Click two points right across from each other on the circle."),
            DrawKind::CircleThrough => l.text("Klik drie punten op de cirkel.", "Click three points on the circle."),
            DrawKind::Arc => l.text("Klik het begin, een punt op de boog en het eind.", "Click the start, a point on the arc and the end."),
            DrawKind::Ellipse => l.text("Klik het middelpunt, het eind van de ene as en hoe ver de andere reikt.", "Click the centre, the end of one axis and how far the other reaches."),
            DrawKind::Spline => l.text(
                "Klik de punten waar de kromme door loopt. Enter of een klik op het laatste punt beëindigt hem, een klik op het eerste punt sluit hem.",
                "Click the points the curve runs through. Enter or a click on the last point ends it, a click on the first point closes it.",
            ),
            DrawKind::LShape => l.text("Klik de buitenhoek, de hoek daartegenover en de binnenhoek.", "Click the outer corner, the corner across from it and the inner corner."),
            DrawKind::SplineControl => l.text(
                "Klik de stuurpunten: de kromme begint in het eerste, eindigt in het laatste en wordt naar de andere getrokken. Enter of een klik op het laatste punt beëindigt hem.",
                "Click the control points: the curve starts in the first, ends in the last and is pulled towards the others. Enter or a click on the last point ends it.",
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
            DrawKind::BlockBase => l.text("Klik het basispunt van het blok: daar houd je het vast als je het plaatst.", "Click the base point of the block: that is where it is held when it is placed."),
            DrawKind::Block(_) => l.text("Klik waar het basispunt van het blok komt; elke klik plaatst er een. Esc: klaar.", "Click where the base point of the block comes; every click places one. Esc: done."),
            DrawKind::Component(_) => l.text("Klik waar de linkeronderhoek komt. Esc stopt.", "Click where its lower left corner comes. Esc stops."),
        }
    }

    /// How many clicks make one: a polyline takes as many as it is given.
    pub fn clicks(self) -> Option<usize> {
        match self {
            DrawKind::Line | DrawKind::Rectangle | DrawKind::RectangleFromMiddle | DrawKind::Circle | DrawKind::CircleAcross => Some(2),
            DrawKind::Arc | DrawKind::Ellipse | DrawKind::RectangleOnSide | DrawKind::CircleThrough | DrawKind::LShape => Some(3),
            DrawKind::Polyline | DrawKind::Spline | DrawKind::SplineControl | DrawKind::Region | DrawKind::Mask => None,
            DrawKind::Sign(sign) => crate::signs::place::clicks(&sign.template()),
            DrawKind::BlockBase | DrawKind::Block(_) => Some(1),
            DrawKind::Component(_) => Some(1),
        }
    }

    /// The shape its lines are together; a line is a line.
    pub fn shape(self) -> Option<crate::document::ShapeKind> {
        use crate::document::ShapeKind;
        match self {
            DrawKind::Line | DrawKind::Sign(_) | DrawKind::Component(_) | DrawKind::BlockBase | DrawKind::Block(_) => None,
            DrawKind::Polyline | DrawKind::LShape => Some(ShapeKind::Polyline),
            DrawKind::Rectangle | DrawKind::RectangleOnSide | DrawKind::RectangleFromMiddle => Some(ShapeKind::Rectangle),
            DrawKind::Circle | DrawKind::CircleAcross | DrawKind::CircleThrough => Some(ShapeKind::Circle),
            DrawKind::Arc => Some(ShapeKind::Arc),
            DrawKind::Ellipse => Some(ShapeKind::Ellipse),
            DrawKind::Spline | DrawKind::SplineControl => Some(ShapeKind::Spline),
            DrawKind::Region => Some(ShapeKind::Region),
            DrawKind::Mask => Some(ShapeKind::Mask),
        }
    }

    /// The lines it draws through the points clicked so far (with fewer than it takes: what
    /// shows while the pointer looks for the next one).
    pub fn shape_lines(self, points: &[[f64; 2]]) -> Vec<[[f64; 2]; 2]> {
        let chain = |points: &[[f64; 2]]| points.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>();
        match (self, points) {
            (DrawKind::Component(id), [.., at]) => crate::document::component_piece(id).map_or(Vec::new(), |piece| piece.lines.iter().map(|l| l.map(|q| [q[0] + at[0], q[1] + at[1]])).collect()),
            (_, [] | [_]) | (DrawKind::BlockBase | DrawKind::Block(_), _) => Vec::new(),
            (DrawKind::Polyline | DrawKind::Region | DrawKind::Mask | DrawKind::Sign(_), points) => chain(points),
            (DrawKind::SplineControl, points) => chain(&bim_core::curve::towards(&points.iter().map(|q| glam::DVec2::from(*q)).collect::<Vec<_>>()).into_iter().map(|q| q.to_array()).collect::<Vec<_>>()),
            (DrawKind::Spline, points) => {
                // (clicked on its first point again: it runs on there as smooth)
                let closed = points.len() > 3 && points[0] == points[points.len() - 1];
                let through: Vec<glam::DVec2> = points[..points.len() - usize::from(closed)].iter().map(|q| glam::DVec2::from(*q)).collect();
                chain(&bim_core::curve::through(&through, closed).into_iter().map(|q| q.to_array()).collect::<Vec<_>>())
            }
            (DrawKind::Line | DrawKind::Rectangle | DrawKind::RectangleFromMiddle | DrawKind::Circle | DrawKind::CircleAcross, [a, b, ..]) => self.lines(*a, *b),
            (DrawKind::RectangleOnSide | DrawKind::CircleThrough, [a, b]) => vec![[*a, *b]],
            (DrawKind::RectangleOnSide, [a, b, side, ..]) => {
                let (ux, uy) = (b[0] - a[0], b[1] - a[1]);
                let long = ux.hypot(uy);
                if long <= 0.0 {
                    return Vec::new();
                }
                // how far the third point is from the side, on its own side of it
                let far = ((side[0] - b[0]) * -uy + (side[1] - b[1]) * ux) / long;
                let over = [-uy / long * far, ux / long * far];
                let corners = [*a, *b, [b[0] + over[0], b[1] + over[1]], [a[0] + over[0], a[1] + over[1]]];
                (0..4).map(|k| [corners[k], corners[(k + 1) % 4]]).collect()
            }
            // (three in a line lie on no circle)
            (DrawKind::CircleThrough, [a, b, c, ..]) => circumcentre(*a, *b, *c).map_or(Vec::new(), |centre| DrawKind::Circle.lines(centre, *a)),
            (DrawKind::LShape, [a, b]) => DrawKind::Rectangle.lines(*a, *b),
            // (an inner corner that is not within the two gives no L)
            (DrawKind::LShape, [a, b, inner, ..]) => {
                if (0..2).any(|k| (inner[k] - a[k]) * (b[k] - inner[k]) <= 0.0) {
                    return Vec::new();
                }
                let corners = [*a, [b[0], a[1]], [b[0], inner[1]], *inner, [inner[0], b[1]], [a[0], b[1]]];
                (0..6).map(|k| [corners[k], corners[(k + 1) % 6]]).collect()
            }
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
            DrawKind::Line | DrawKind::Polyline | DrawKind::RectangleOnSide | DrawKind::CircleThrough | DrawKind::Arc | DrawKind::Ellipse | DrawKind::Spline | DrawKind::SplineControl | DrawKind::LShape | DrawKind::Region | DrawKind::Mask | DrawKind::Sign(_) | DrawKind::Component(_) | DrawKind::BlockBase | DrawKind::Block(_) => vec![[a, b]],
            DrawKind::RectangleFromMiddle => DrawKind::Rectangle.lines([2.0 * a[0] - b[0], 2.0 * a[1] - b[1]], b),
            DrawKind::CircleAcross => DrawKind::Circle.lines([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], b),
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
    /// The frame of the crop: the crop itself, or while the view shows all there is the frame
    /// it keeps to be cropped to again.
    pub crop_region: Option<([f64; 2], [f64; 2])>,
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
    /// The height of a level mark's letters on paper (metres).
    pub level_height: f64,
    /// The pens of what it cuts and of what it sees beyond: millimetres on paper, and the least
    /// width on screen (pixels).
    pub pens_of_cut: [(f64, f32); 2],
    pub hatch: bool,
    /// The elements selected: what the view cuts of them is outlined in the accent colour.
    pub selected: Vec<u64>,
    /// The whole of each of them as the view sees it, in the drawing: its loops.
    pub outlines: SelectedOutlines,
    /// The element under the cursor that a click would select, and the whole of it as the view
    /// sees it: outlined in the colour of that, lighter than the selection.
    pub hovered: Option<u64>,
    pub hover_outlines: SelectedOutlines,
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
    /// The lines of the block the tool places, about its base point: shown at the pointer.
    pub block_ready: Vec<[[f64; 2]; 2]>,
    /// The placed blocks among the lines: the run of each, and which it is.
    pub blocks: Vec<(std::ops::Range<usize>, u32)>,
    /// How many of `lines` are the view's own (the first ones): those can be picked.
    pub own_lines: usize,
    pub symbol_hits: Vec<crate::document::SymbolHit>,
    pub pens: Vec<(std::ops::Range<usize>, [u8; 3], f64)>,
    /// The shapes among the view's own lines: a click on a line of one picks all of it.
    pub shapes: Vec<crate::document::Shape>,
    /// The groups of those lines: a click on a line of one picks the group.
    pub groups: Vec<std::ops::Range<usize>>,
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
    /// A point of the spline picked is being dragged: which one, and where it is now.
    pub spline_drag: Option<(usize, [f64; 2])>,
    /// The grip of the spline picked that was pressed last, and when: pressed again soon after,
    /// its point is taken out.
    pub spline_pressed: Option<(usize, std::time::Instant)>,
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
        } else {
            crate::app::hatch::draw_set_apart(pen, cut, self.crop, &|q| self.px(&screen, q), if self.on_paper { px_per_mm } else { 0.0 }, if self.on_paper { None } else { Some(ink) });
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

/// The object snaps of the drawing tools, the first winning where two are as near: an end of a
/// line or an arc, where two lines cross, the middle of a line, the centre of a circle, an arc or
/// an ellipse, a quadrant of a circle, the foot of the perpendicular from the last point, where a
/// line from the last point just touches a circle or an arc, the nearest point of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Osnap {
    End,
    Crossing,
    Middle,
    Centre,
    Quadrant,
    Square,
    Tangent,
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
/// quadrant, a square corner for square to a line, a circle under a line where it touches, an
/// hourglass on the nearest point.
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
        Osnap::Tangent => Path::new(|b| {
            b.circle(at(0.0, 1.0), r - 1.0);
            b.move_to(at(-r, -r));
            b.line_to(at(r, -r));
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
    let [a, b, pointer] = [a, b, pointer].map(|p| [p.x, p.y]);
    bim_core::predicates::to_segment(pointer, a, b) as f32
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pen_tests;

/// What the coordinate tool writes at a point of a floor plan: its x and y in the model, in
/// metres to the millimetre.
pub fn coordinate_text(at: [f64; 2]) -> String {
    format!("X {:.3}  Y {:.3}", at[0], at[1])
}
