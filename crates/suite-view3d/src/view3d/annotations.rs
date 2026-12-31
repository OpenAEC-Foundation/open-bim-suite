//! Datum annotations over the viewport: the heads at the ends of the grid lines and levels (the
//! lines themselves are drawn by the renderer, with depth). As Revit's grid heads: a circle with
//! the grid's name, just past each end of the line; a picked grid is drawn over in the accent
//! colour. A level (in a section) gets a level mark past each end with its name above the line
//! and its height below. And the measurements, with their values.

use crate::model::GridLine;
use glam::{Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path};
use iced::{alignment, mouse, Color, Point, Rectangle};

/// World-space strokes shared by the depth pass and the selection overlay.
/// Project each stroke separately so the gaps also agree in perspective.
pub fn datum_strokes(a: Vec3, b: Vec3, mut emit: impl FnMut(Vec3, Vec3)) {
    let len = a.distance(b);
    if !len.is_finite() || len < 1e-3 { return; }
    let dir = (b - a) / len;
    // a whole number of runs and a last long dash: both ends of the line are drawn, so it reaches
    // its bubbles
    let runs = ((len - 1.6) / 2.5).round();
    if !(1.0..1e6).contains(&runs) {
        emit(a, b);
        return;
    }
    let by = len / (runs * 2.5 + 1.6);
    for run in 0..runs as usize {
        let at = run as f32 * 2.5;
        for (start, end) in [(at, at + 1.6), (at + 1.9, at + 2.2)] {
            emit(a + dir * (start * by), a + dir * (end * by));
        }
    }
    emit(a + dir * (runs * 2.5 * by), b);
}

/// The dashes and dots of a grid line through `points`, as [`datum_strokes`] gives them for a
/// straight one: the pattern runs on over the points of a curve.
pub fn path_strokes(points: &[Vec3], mut emit: impl FnMut(Vec3, Vec3)) {
    if let [a, b] = points {
        return datum_strokes(*a, *b, emit);
    }
    let mut at = vec![0.0_f32];
    for w in points.windows(2) {
        at.push(at[at.len() - 1] + w[0].distance(w[1]));
    }
    let length = at[at.len() - 1];
    datum_strokes(Vec3::ZERO, Vec3::X * length, |from, to| {
        let mut last: Option<Vec3> = None;
        let place = |d: f32| {
            let k = at.partition_point(|x| *x <= d).clamp(1, at.len() - 1);
            points[k - 1].lerp(points[k], ((d - at[k - 1]) / (at[k] - at[k - 1]).max(1e-9)).clamp(0.0, 1.0))
        };
        let between = at.iter().copied().filter(|d| *d > from.x && *d < to.x);
        for d in std::iter::once(from.x).chain(between).chain([to.x]) {
            let p = place(d);
            if let Some(q) = last {
                emit(q, p);
            }
            last = Some(p);
        }
    });
}

#[test]
fn the_dashes_of_a_curved_grid_line_follow_it() {
    let line = GridLine { name: "A".into(), a: [-10.0, 0.0, 0.0], b: [10.0, 0.0, 0.0], rise: 3.0, bare: [true, false] };
    let (c, r) = line.course().circle().unwrap();
    let points: Vec<Vec3> = line.points().into_iter().map(Vec3::from_array).collect();
    let (mut drawn, mut ends) = (0.0, Vec::new());
    path_strokes(&points, |a, b| {
        for p in [a, b] {
            assert!((p.truncate().as_dvec2().distance(c) - r).abs() < 2e-3, "{p}");
        }
        drawn += a.distance(b);
        ends.extend([a, b]);
    });
    assert!(ends[0].distance(points[0]) < 1e-3 && ends[ends.len() - 1].distance(points[points.len() - 1]) < 1e-3);
    let length = line.course().length() as f32;
    assert!(drawn > 0.6 * length && drawn < 0.9 * length, "{drawn} of {length}");
    // it runs a metre on where it has a bubble
    let longer = extended_line(&line);
    assert!((longer.course().length() - f64::from(length) - 1.0).abs() < 1e-3 && Vec3::from_array(longer.a).distance(points[0]) < 1e-4, "{longer:?}");
}

#[test]
fn a_grid_line_begins_and_ends_in_a_dash() {
    let mut runs = Vec::new();
    datum_strokes(Vec3::ZERO, Vec3::X * 4.1, |a,b| runs.push((a.x,b.x)));
    assert_eq!(runs.len(), 3);
    for (run, wanted) in runs.iter().zip([(0.,1.6),(1.9,2.2),(2.5,4.1)]) {
        assert!((run.0-wanted.0).abs()<1e-5 && (run.1-wanted.1).abs()<1e-5, "{runs:?}");
    }
    // whatever its length, both ends are drawn; a short one is drawn whole
    for length in [2.0f32, 3.0, 7.3, 21.9] {
        let mut runs = Vec::new();
        datum_strokes(Vec3::ZERO, Vec3::X * length, |a,b| runs.push((a.x,b.x)));
        assert!(runs[0].0 == 0.0 && (runs.last().unwrap().1 - length).abs() < 1e-4, "{length}: {runs:?}");
    }
    datum_strokes(Vec3::ZERO, Vec3::ZERO, |_,_| panic!());
}

/// Bubble radius (metres): a bubble has a size in the model, as on a drawing at 1:100 (8 mm
/// across), so it grows and shrinks with the model on screen and bubbles of grid lines close
/// together do not come to lie over each other when the view is zoomed out.
pub const BUBBLE: f32 = 0.4;
/// The least a bubble is drawn (logical pixels), so a grid far away keeps a mark.
pub const MIN_RADIUS: f32 = 2.0;
/// The most a bubble is drawn in perspective (logical pixels): one near the eye would else fill
/// the screen.
pub const MAX_IN_PERSPECTIVE: f32 = 16.0;
/// Below this radius (logical pixels) a bubble is too small for its name.
const NAMED_FROM: f32 = 5.0;
/// How far a grid line is drawn past each of its ends before its bubble (metres), as the 2D
/// drawing tools of the suite draw it.
pub const GRID_EXTENSION: f32 = 1.0;

/// How far the grid lines are drawn past their ends now (metres): [`GRID_EXTENSION`] until
/// [`set_grid_extension`] says otherwise. One setting for the whole app, as the display's others.
static EXTENSION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(GRID_EXTENSION.to_bits());

/// How far a grid line is drawn past each of its ends before its bubble (metres).
pub fn grid_extension() -> f32 {
    f32::from_bits(EXTENSION.load(std::sync::atomic::Ordering::Relaxed))
}

/// Sets how far the grid lines are drawn past their ends (metres, not below zero).
pub fn set_grid_extension(metres: f32) {
    if metres.is_finite() {
        EXTENSION.store(metres.max(0.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
}

/// The ends of a grid line from `a` to `b` as it is drawn: [`grid_extension`] past each end.
pub fn extended(a: [f32; 3], b: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let (a3, b3) = (Vec3::from_array(a), Vec3::from_array(b));
    let Some(way) = (b3 - a3).try_normalize() else { return (a, b) };
    let past = grid_extension();
    ((a3 - way * past).to_array(), (b3 + way * past).to_array())
}

/// Grid line `line` as it is drawn: [`grid_extension`] past each end that has a bubble, along
/// itself.
pub fn extended_line(line: &GridLine) -> GridLine {
    let past = line.bare.map(|bare| if bare { 0.0 } else { grid_extension() });
    if line.is_curved() {
        let length = line.course().length();
        return line.part(-f64::from(past[0]) / length, 1.0 + f64::from(past[1]) / length);
    }
    let (a, b) = (Vec3::from_array(line.a), Vec3::from_array(line.b));
    let Some(way) = (b - a).try_normalize() else { return line.clone() };
    GridLine { a: (a - way * past[0]).to_array(), b: (b + way * past[1]).to_array(), ..line.clone() }
}

/// How close a click must come to a grid line to pick it (logical pixels).
pub const PICK: f32 = 5.0;
/// The same where the click hits no element: nothing else is meant there.
pub const PICK_FREE: f32 = 10.0;

/// Whether a grid line stands upright, as in a section or an elevation: it has its bubble at its
/// upper end (its second) only.
pub fn upright(line: &GridLine) -> bool {
    (line.a[0] - line.b[0]).abs() < 1e-4 && (line.a[1] - line.b[1]).abs() < 1e-4 && line.b[2] > line.a[2]
}
/// How far apart on screen two levels must be to both be named: a name above and a height below
/// each (logical pixels).
const LEVEL_GAP: f32 = 28.0;

/// What a datum line of the viewport is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DatumKind {
    /// Grid `i` of the model: a bubble with its name past both ends.
    Grid(usize),
    /// A level at this elevation (metres): its name and height past both ends.
    Level(f64),
    /// A line of a level's outline in 3D: drawn, without a head.
    Outline,
}

/// A grid line or a level where the view shown draws it (world): in a floor plan at its cut, in a
/// section upright where it crosses it.
#[derive(Debug, Clone, PartialEq)]
pub struct Datum {
    /// An already extended and clipped grid. True on a side cut by the box.
    pub clipped: Option<[bool; 2]>,
    pub line: GridLine,
    pub kind: DatumKind,
}

pub struct GridOverlay {
    pub datums: Vec<Datum>,
    /// World to clip space of the current camera.
    pub view_proj: Mat4,
    /// Bubble fill and line colour (from the theme).
    pub fill: Color,
    pub ink: Color,
    /// The picked grids (of the model), drawn over in light blue.
    pub picked: Vec<usize>,
    pub edit_ends: bool,
    pub selected_ends: Vec<(usize,usize)>,
    /// The locked grids (of the model): drawn in amber with a padlock at each bubble.
    pub locked: Vec<usize>,
    pub accent: Color,
    /// Per grid of the model, whether the head at its first and at its second end is seen (not
    /// behind the model); a grid it does not hold shows both.
    pub seen: Vec<[bool; 2]>,
    /// The dimensions between the grid lines: two points and the distance.
    pub dims: Vec<Measurement>,
    /// Whether each of them is seen, and each level's mark at its first and second end (in
    /// the order the levels are drawn); what these do not hold shows.
    pub dims_seen: Vec<bool>,
    pub levels_seen: Vec<[bool; 2]>,
    /// The areas of levels to fill lightly: their corners, one after the other.
    pub areas: Vec<[Vec3; 4]>,
}

pub fn project(view_proj: &Mat4, size: (f32, f32), world: Vec3) -> Option<Point> {
    project_w(view_proj, size, world).map(|(p, _)| p)
}

/// Where a world point is on screen, and its clip `w` (its depth, for interpolating along a line
/// as seen); `None` behind the camera.
fn project_w(view_proj: &Mat4, size: (f32, f32), world: Vec3) -> Option<(Point, f32)> {
    let clip = *view_proj * world.extend(1.0);
    if clip.w <= 1e-6 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    Some((Point::new((ndc.x + 1.0) * 0.5 * size.0, (1.0 - ndc.y) * 0.5 * size.1), clip.w))
}

/// The colour of a picked grid line: light blue, apart from the accent of what is being placed.
pub const PICKED: iced::Color = iced::Color { r: 0.25, g: 0.66, b: 1.0, a: 1.0 };

/// The colour of a locked grid line that is not picked: amber.
pub const LOCKED: iced::Color = iced::Color { r: 0.85, g: 0.52, b: 0.08, a: 1.0 };

/// A small padlock with its body's top left corner at `at`: a shackle over a body, in `ink`.
pub fn draw_padlock(frame: &mut Frame, at: Point, ink: Color, fill: Color, scale: f32) {
    let (w, h, rise) = (9.0 * scale, 6.0 * scale, 4.0 * scale);
    // the shackle: three sides of a box over the body
    let shackle = Path::new(|b| {
        b.move_to(Point::new(at.x + 1.5 * scale, at.y));
        b.line_to(Point::new(at.x + 1.5 * scale, at.y - rise));
        b.line_to(Point::new(at.x + w - 1.5 * scale, at.y - rise));
        b.line_to(Point::new(at.x + w - 1.5 * scale, at.y));
    });
    frame.stroke(&shackle, canvas::Stroke::default().with_color(ink).with_width(1.3 * scale.max(0.6)));
    let body = Path::rectangle(at, iced::Size::new(w, h));
    frame.fill(&body, ink);
    frame.stroke(&body, canvas::Stroke::default().with_color(fill).with_width(0.5 * scale.max(0.6)));
}

/// How far (pixels) screen point `cursor` is from the line from `a` to `b` (on screen, with
/// clip depths `za` and `zb`; `wa` and `wb` in the world), when within [`PICK`] and `seen` keeps the
/// world point of the line there.
#[allow(clippy::too_many_arguments)]
fn near_line(reach: f32, a: Point, za: f32, b: Point, zb: f32, wa: Vec3, wb: Vec3, cursor: Point, seen: &impl Fn(Vec3) -> bool) -> Option<f32> {
    // the nearest point of the line on screen, and that point on the line in the world (1/w goes
    // linearly over the screen)
    if a.distance(b) < 1.0 {
        return None;
    }
    let s = bim_core::predicates::along_segment([cursor.x, cursor.y], [a.x, a.y], [b.x, b.y]) as f32;
    let d = (a + (b - a) * s).distance(cursor);
    let t = (s / zb) / ((1.0 - s) / za + s / zb);
    (d <= reach && seen(wa.lerp(wb, t))).then_some(d)
}

/// The grid (of the model) under screen point `cursor` among the datum lines drawn: inside one of
/// its bubbles (drawn on top; `heads`: per grid which of its ends show one, all where it says nothing), or within `PICK` pixels of its line where
/// `seen` keeps the world point of the line there (something in front of it hides it). A bubble
/// goes before a line, then the nearest. Levels are not picked.
pub fn grid_at(view_proj: &Mat4, size: (f32, f32), datums: &[Datum], cursor: Point, reach: f32, heads: &[[bool; 2]], seen: impl Fn(Vec3) -> bool) -> Option<usize> {
    let mut best: Option<((u8, f32), usize)> = None;
    for datum in datums {
        let (DatumKind::Grid(i), grid) = (datum.kind, &datum.line) else { continue };
        // as it is drawn: on past its ends to its bubbles
        let drawn = datum.drawn().points();
        let foot = usize::from(upright(grid));
        // (a small bubble is still picked within a few pixels of it)
        let bubble = datum.bubbles(view_proj, size).and_then(|ends| ends.iter().zip(grid.bare).enumerate().skip(foot).filter(|(end, (_, bare))| !bare && heads.get(i).is_none_or(|h| h[*end])).map(|(_, (head, _))| head).filter(|(c, r)| c.distance(cursor) <= r.max(reach)).map(|(c, _)| c.distance(cursor)).min_by(f32::total_cmp));
        let rank = match bubble {
            Some(d) => (0, d),
            None => {
                let near = drawn.windows(2).filter_map(|w| {
                    let (wa, wb) = (Vec3::from_array(w[0]), Vec3::from_array(w[1]));
                    let ((a, za), (b, zb)) = (project_w(view_proj, size, wa)?, project_w(view_proj, size, wb)?);
                    near_line(reach, a, za, b, zb, wa, wb, cursor, &seen)
                });
                match near.min_by(f32::total_cmp) {
                    Some(d) => (1, d),
                    None => continue,
                }
            }
        };
        if best.is_none_or(|(r, _)| rank < r) {
            best = Some((rank, i));
        }
    }
    best.map(|(_, i)| i)
}

/// The level (its elevation, metres) whose line in a section or elevation lies within `PICK`
/// pixels of screen point `cursor`, the nearest; `seen` as for [`grid_at`].
pub fn level_at(view_proj: &Mat4, size: (f32, f32), datums: &[Datum], cursor: Point, reach: f32, seen: impl Fn(Vec3) -> bool) -> Option<f64> {
    let mut best: Option<(f32, f64)> = None;
    for datum in datums {
        let DatumKind::Level(elevation) = datum.kind else { continue };
        let (wa, wb) = (Vec3::from_array(datum.line.a), Vec3::from_array(datum.line.b));
        let (Some((a, za)), Some((b, zb))) = (project_w(view_proj, size, wa), project_w(view_proj, size, wb)) else { continue };
        if let Some(d) = near_line(reach, a, za, b, zb, wa, wb, cursor, &seen) {
            if best.is_none_or(|(r, _)| d < r) {
                best = Some((d, elevation));
            }
        }
    }
    best.map(|(_, e)| e)
}

#[cfg(test)]
#[test]
fn a_grid_line_runs_a_metre_past_each_end_to_its_bubbles() {
    let (a, b) = extended([0.0, 0.0, 0.0], [6.0, 0.0, 0.0]);
    assert_eq!((a, b), ([-1.0, 0.0, 0.0], [7.0, 0.0, 0.0]));
    // a line of no length stays as it is
    assert_eq!(extended([1.0, 1.0, 0.0], [1.0, 1.0, 0.0]), ([1.0, 1.0, 0.0], [1.0, 1.0, 0.0]));
}

/// Where the two bubbles of a grid line go on screen: just past both ends of the line as drawn
/// ([`extended`]), along it.
pub fn bubble_centres(view_proj: &Mat4, size: (f32, f32), grid: &GridLine) -> Option<[Point; 2]> {
    bubbles(view_proj, size, grid).map(|ends| [ends[0].0, ends[1].0])
}

/// The radius on screen (logical pixels) of a bubble at world point `p`: [`BUBBLE`] metres as
/// the view shows them there, whichever way the view looks, at least [`MIN_RADIUS`] and at most a
/// quarter of the view's shorter side. Right before the eye it would have no end, and drawing the
/// letter in it, millions of pixels high, stopped the whole program.
pub fn bubble_radius(view_proj: &Mat4, size: (f32, f32), p: Vec3) -> Option<f32> {
    let c = project(view_proj, size, p)?;
    let shown = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().filter_map(|d| project(view_proj, size, p + d * BUBBLE)).map(|q| q.distance(c)).fold(0.0, f32::max);
    // (only in perspective does the depth of a point weigh in its place on screen)
    let perspective = view_proj.row(3).truncate().length_squared() > 1e-12;
    Some(shown.min(if perspective { MAX_IN_PERSPECTIVE.min(size.0.min(size.1) / 4.0) } else { f32::INFINITY }).max(MIN_RADIUS))
}

/// Width in em of the same medium face used on the canvas. Measure once per
/// axis, independent of perspective and the different scale at either end.
fn grid_text_width(name: &str) -> f32 {
    static FACE: std::sync::LazyLock<Option<ttf_parser::Face<'static>>> =
        std::sync::LazyLock::new(|| ttf_parser::Face::parse(openaec_ui::fonts::FILES[1], 0).ok());
    let Some(face) = FACE.as_ref() else { return name.chars().count() as f32 };
    let em = f32::from(face.units_per_em());
    name.chars().map(|ch| {
        face.glyph_index(ch).and_then(|id| face.glyph_hor_advance(id))
            .map_or(1.0, |advance| f32::from(advance) / em)
    }).sum()
}

/// Allow for the corners of the label and a margin inside the circular stroke.
pub fn grid_label_radius(base: f32, font: f32, name: &str) -> f32 {
    let width = grid_text_width(name);
    base.max(font * (0.5 * width.hypot(1.0) + 0.22))
}

#[derive(Clone, Copy)]
struct GridHead {
    centre: Point,
    radius: f32,
    font: f32,
}

/// The two bubbles of a grid line on screen: the centre and the radius of each.
pub fn bubbles(view_proj: &Mat4, size: (f32, f32), grid: &GridLine) -> Option<[(Point, f32); 2]> {
    Some(grid_heads(view_proj, size, grid, None)?.map(|h| (h.centre, h.radius)))
}

impl Datum {
    /// The line as it is drawn: on past its ends to its bubbles, or as the box cut it.
    pub fn drawn(&self) -> GridLine {
        if self.clipped.is_some() || !matches!(self.kind, DatumKind::Grid(_)) { self.line.clone() } else { extended_line(&self.line) }
    }

    pub fn bubbles(&self, vp: &Mat4, size: (f32, f32)) -> Option<[(Point, f32); 2]> {
        Some(grid_heads(vp, size, &self.line, self.clipped)?.map(|h| (h.centre, h.radius)))
    }
}

fn grid_heads(vp: &Mat4, size: (f32, f32), grid: &GridLine, clipped: Option<[bool; 2]>) -> Option<[GridHead; 2]> {
    let drawn = if clipped.is_some() { grid.clone() } else { extended_line(grid) };
    let (ea, eb) = (Vec3::from_array(drawn.a), Vec3::from_array(drawn.b));
    let a = project(vp, size, ea)?;
    let b = project(vp, size, eb)?;
    let len = a.distance(b);
    if len < 1.0 {
        return None;
    }
    // the way the line leaves each end on screen: to its other end, or along its curve
    let toward = |end: Point, inner: Option<Point>, other: Point| {
        let to = inner.filter(|p| p.distance(end) > 0.01).unwrap_or(other);
        let run = to.distance(end).max(1e-6);
        ((to.x - end.x) / run, (to.y - end.y) / run)
    };
    let inner = |t: f64| drawn.is_curved().then(|| project(vp, size, Vec3::from_array(drawn.part(t, 1.0).a))).flatten();
    let ways = [toward(a, inner(0.02), b), toward(b, inner(0.98), a)];
    let text_scale = if grid.name.chars().nth(2).is_some() { 0.8 } else { 1.0 };
    let scale = grid_label_radius(1.0, text_scale, &grid.name);
    let sides = clipped.unwrap_or_default();
    let head = |at: Point, base: f32, (dx, dy): (f32, f32), cut: bool| {
        // Ease the extra width in before the text becomes legible. Never
        // enlarge the font along with the circle or the label grows out of it.
        let blend = ((base - MIN_RADIUS) / (NAMED_FROM - MIN_RADIUS)).clamp(0.0, 1.0);
        let radius = base * (1.0 + blend * (scale - 1.0));
        let offset = if cut { radius } else { -radius };
        GridHead {
            centre: Point::new(at.x + dx * offset, at.y + dy * offset),
            radius,
            font: if base >= NAMED_FROM { base * text_scale } else { 0.0 },
        }
    };
    let first = head(a, bubble_radius(vp, size, ea)?, ways[0], sides[0]);
    let last = head(b, bubble_radius(vp, size, eb)?, ways[1], sides[1]);
    let occupied = |h: GridHead, cut: bool| if cut { 2.0 * h.radius } else { 0.0 };
    (len >= occupied(first, sides[0]) + occupied(last, sides[1])).then_some([first, last])
}

/// Which levels, at these heights on screen (y down), are named: from the top down, each one at
/// least `gap` below the last named one; the others keep only their mark.
fn named_levels(ys: &[f32], gap: f32) -> Vec<bool> {
    let mut order: Vec<usize> = (0..ys.len()).collect();
    order.sort_by(|&a, &b| ys[a].total_cmp(&ys[b]));
    let mut named = vec![false; ys.len()];
    let mut last: Option<f32> = None;
    for i in order {
        if last.is_none_or(|y| ys[i] - y >= gap) {
            named[i] = true;
            last = Some(ys[i]);
        }
    }
    named
}

/// A level's mark just past one end of its line on screen (`at`, `outward` the unit direction
/// away from the line): a triangle pointing down onto the line and, when `named`, its name above
/// and its height below, beside it.
#[allow(clippy::too_many_arguments)]
fn draw_level_head(frame: &mut Frame, at: Point, outward: (f32, f32), name: &str, elevation: f64, named: bool, ink: Color, fill: Color) {
    let tip = Point::new(at.x + outward.0 * 6.0, at.y + outward.1 * 6.0);
    let mark = Path::new(|b| {
        b.move_to(tip);
        b.line_to(Point::new(tip.x - 5.0, tip.y - 8.0));
        b.line_to(Point::new(tip.x + 5.0, tip.y - 8.0));
        b.close();
    });
    frame.fill(&mark, fill);
    frame.stroke(&mark, canvas::Stroke::default().with_color(ink).with_width(1.2));
    if !named {
        return;
    }
    let x = tip.x + outward.0 * 9.0;
    let align_x = if outward.0 < 0.0 { alignment::Horizontal::Right } else { alignment::Horizontal::Left };
    for (content, y, align_y) in [(name.to_string(), tip.y - 2.0, alignment::Vertical::Bottom), (format!("{elevation:+.3}"), tip.y + 2.0, alignment::Vertical::Top)] {
        frame.fill_text(canvas::Text {
            content,
            position: Point::new(x, y),
            align_x: align_x.into(),
            align_y,
            size: iced::Pixels(10.0),
            color: ink,
            font: openaec_ui::fonts::MEDIUM,
            ..canvas::Text::default()
        });
    }
}

impl GridOverlay {
    /// Everything the drawing follows from, but the size of the canvas. (Every field is named: one
    /// that is added has to be thought of here.)
    fn key(&self) -> u64 {
        let Self { datums, view_proj, fill, ink, picked, edit_ends, selected_ends, locked, accent, seen, dims, dims_seen, levels_seen, areas } = self;
        let mut numbers = view_proj.to_cols_array().to_vec();
        for colour in [fill, ink, accent] {
            numbers.extend([colour.r, colour.g, colour.b, colour.a]);
        }
        numbers.push(grid_extension());
        crate::kept_canvas::key(&numbers, &format!("{:?}", (datums, picked, edit_ends, selected_ends, locked, seen, dims, dims_seen, levels_seen, areas)))
    }

    fn paint(&self, frame: &mut Frame, size: (f32, f32)) {
        // the area of the level picked, lightly
        for corners in &self.areas {
            let shown: Option<Vec<Point>> = corners.iter().map(|c| project(&self.view_proj, size, *c)).collect();
            if let Some([first, rest @ ..]) = shown.as_deref() {
                let area = Path::new(|p| {
                    p.move_to(*first);
                    rest.iter().for_each(|q| p.line_to(*q));
                    p.close();
                });
                frame.fill(&area, Color { a: 0.10, ..PICKED });
                frame.stroke(&area, canvas::Stroke::default().with_color(PICKED).with_width(1.5));
            }
        }
        // the levels' marks, named where they are not too close together
        let levels: Vec<(Point, Point, &Datum, f64)> = self
            .datums
            .iter()
            .filter_map(|d| {
                let DatumKind::Level(elevation) = d.kind else { return None };
                let a = project(&self.view_proj, size, Vec3::from_array(d.line.a))?;
                let b = project(&self.view_proj, size, Vec3::from_array(d.line.b))?;
                (a.distance(b) >= 1.0).then_some((a, b, d, elevation))
            })
            .collect();
        let named = named_levels(&levels.iter().map(|l| l.0.y).collect::<Vec<_>>(), LEVEL_GAP);
        for (k, ((a, b, datum, elevation), named)) in levels.into_iter().zip(named).enumerate() {
            let len = a.distance(b);
            let out = ((b.x - a.x) / len, (b.y - a.y) / len);
            let seen = self.levels_seen.get(k).copied().unwrap_or([true; 2]);
            if seen[0] {
                draw_level_head(frame, a, (-out.0, -out.1), &datum.line.name, elevation, named, self.ink, self.fill);
            }
            if seen[1] {
                draw_level_head(frame, b, out, &datum.line.name, elevation, named, self.ink, self.fill);
            }
        }
        // the dimensions between the grids: a thin line, a filled dot at each end, the distance on it
        for (k, dim) in self.dims.iter().enumerate() {
            if self.dims_seen.get(k) == Some(&false) {
                continue;
            }
            let (Some(a), Some(b)) = (dim.points.first().and_then(|p| project(&self.view_proj, size, *p)), dim.points.last().and_then(|p| project(&self.view_proj, size, *p))) else { continue };
            let len = a.distance(b);
            if len < 24.0 {
                continue;
            }
            let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
            let stroke = canvas::Stroke::default().with_color(self.ink).with_width(1.0);
            frame.stroke(&Path::line(a, b), stroke);
            for p in [a, b] {
                frame.fill(&Path::circle(p, DIM_DOT_RADIUS), self.ink);
            }
            let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            let width = 6.0 * dim.label.chars().count() as f32 + 6.0;
            if width + 8.0 > len {
                continue;
            }
            // the figure runs along its line and stands on it, as on a drawing
            let (angle, above) = dimension_text_place((ux, uy));
            let label = dim.label.clone();
            let (ink, fill) = (self.ink, self.fill);
            frame.with_save(|frame| {
                frame.translate(iced::Vector::new(mid.x + above.0 * DIM_TEXT_ABOVE, mid.y + above.1 * DIM_TEXT_ABOVE));
                frame.rotate(angle);
                frame.fill(&Path::rectangle(Point::new(-width / 2.0, -6.0), iced::Size::new(width, 12.0)), Color { a: 0.75, ..fill });
                frame.fill_text(canvas::Text {
                    content: label,
                    position: Point::ORIGIN,
                    align_x: alignment::Horizontal::Center.into(),
                    align_y: alignment::Vertical::Center,
                    size: iced::Pixels(10.0),
                    color: ink,
                    font: openaec_ui::fonts::MEDIUM,
                    ..canvas::Text::default()
                });
            });
        }
        // the grids, the picked one last, over the others
        let is_picked = |d: &Datum| matches!(d.kind, DatumKind::Grid(g) if self.picked.contains(&g));
        let grids = self.datums.iter().filter(|d| matches!(d.kind, DatumKind::Grid(_)));
        let order = grids.clone().filter(|d| !is_picked(d)).chain(grids.filter(|d| is_picked(d)));
        for datum in order {
            let grid = &datum.line;
            let picked = is_picked(datum);
            let Some(ends) = grid_heads(&self.view_proj, size, grid, datum.clipped) else { continue };
            let locked = matches!(datum.kind, DatumKind::Grid(g) if self.locked.contains(&g));
            let (ink, width) = if picked {
                (PICKED, 2.5)
            } else if locked {
                (LOCKED, 1.6)
            } else {
                (self.ink, 1.2)
            };
            if picked {
                let line: Vec<Vec3> = datum.drawn().points().into_iter().map(Vec3::from_array).collect();
                let path = Path::new(|path| {
                    path_strokes(&line, |a,b| {
                        if let (Some(a), Some(b)) = (project(&self.view_proj,size,a),project(&self.view_proj,size,b)) {
                            path.move_to(a);
                            path.line_to(b);
                        }
                    });
                });
                frame.stroke(&path, canvas::Stroke::default().with_color(ink).with_width(width));
            }
            if self.edit_ends && picked && !locked {
                for (index,end) in [grid.a, grid.b].into_iter().enumerate() {
                    if let Some(at) = project(&self.view_proj, size, Vec3::from_array(end)) {
                        let handle = Path::rectangle(Point::new(at.x-5.,at.y-5.), iced::Size::new(10.,10.));
                        let active = matches!(datum.kind, DatumKind::Grid(g) if self.selected_ends.contains(&(g,index)));
                        frame.fill(&handle, if active { PICKED } else { self.fill });
                        frame.stroke(&handle, canvas::Stroke::default().with_color(PICKED).with_width(2.));
                    }
                }
            }
            let hidden = |end: usize| !picked && matches!(datum.kind, DatumKind::Grid(g) if self.seen.get(g).is_some_and(|s| !s[end]));
            for (end, GridHead { centre: c, radius, font }) in ends.into_iter().enumerate() {
                if hidden(end) || grid.bare[end] || (end == 0 && upright(grid)) {
                    continue;
                }
                if c.x < -radius || c.y < -radius || c.x > size.0 + radius || c.y > size.1 + radius {
                    continue;
                }
                let circle = Path::circle(c, radius);
                frame.fill(&circle, self.fill);
                frame.stroke(&circle, canvas::Stroke::default().with_color(ink).with_width(width.min(radius / 3.0).max(0.6)));
                if font == 0.0 {
                    continue;
                }
                crate::typeface::fill_text(frame, canvas::Text {
                    content: grid.name.clone(),
                    position: c,
                    align_x: alignment::Horizontal::Center.into(),
                    align_y: alignment::Vertical::Center,
                    size: iced::Pixels(font),
                    color: ink,
                    font: openaec_ui::fonts::MEDIUM,
                    ..canvas::Text::default()
                });
                if locked {
                    // the padlock sits at the bubble's outer shoulder
                    draw_padlock(frame, Point::new(c.x + radius * 0.55, c.y - radius * 1.15), if picked { PICKED } else { LOCKED }, self.fill, (radius / 10.0).clamp(0.4, 3.0));
                }
            }
        }
    }
}

impl<Message> canvas::Program<Message> for GridOverlay {
    /// The drawing, kept while the camera and all it shows stay as they are.
    type State = crate::kept_canvas::Kept;

    fn draw(
        &self,
        kept: &crate::kept_canvas::Kept,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("GridOverlay");
        vec![kept.draw(renderer, bounds.size(), self.key(), |frame| self.paint(frame, (bounds.width, bounds.height)))]
    }

    fn mouse_interaction(&self, _state: &crate::kept_canvas::Kept, _bounds: Rectangle, _cursor: mouse::Cursor) -> mouse::Interaction {
        // only drawn: the viewport below handles the pointer
        mouse::Interaction::None
    }
}

/// A measurement shown in the viewport: a distance (two points) or an angle (three points, the
/// vertex in the middle), world coordinates, with its label.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    pub points: Vec<Vec3>,
    pub label: String,
}

/// The measurements over the viewport: lines with dots at their points and a label in the middle
/// (at the vertex for an angle).
pub struct MeasureOverlay<'a> {
    pub items: &'a [Measurement],
    pub view_proj: Mat4,
    pub ink: Color,
    pub fill: Color,
    pub text: Color,
}

impl<Message> canvas::Program<Message> for MeasureOverlay<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("MeasureOverlay");
        let mut frame = Frame::new(renderer, bounds.size());
        let size = (bounds.width, bounds.height);
        for m in self.items {
            let Some(points) = m.points.iter().map(|p| project(&self.view_proj, size, *p)).collect::<Option<Vec<Point>>>() else {
                continue;
            };
            let line = Path::new(|b| {
                b.move_to(points[0]);
                points[1..].iter().for_each(|p| b.line_to(*p));
            });
            frame.stroke(&line, canvas::Stroke::default().with_color(self.ink).with_width(2.0));
            for p in &points {
                frame.fill(&Path::circle(*p, 3.5), self.ink);
            }
            let (first, last) = (points[0], points[points.len() - 1]);
            let at = if points.len() == 3 { points[1] } else { Point::new((first.x + last.x) * 0.5, (first.y + last.y) * 0.5) };
            let width = 7.0 * m.label.chars().count() as f32 + 12.0;
            let label = Path::rounded_rectangle(Point::new(at.x - width * 0.5, at.y - 22.0), iced::Size::new(width, 18.0), 4.0.into());
            frame.fill(&label, self.fill);
            frame.stroke(&label, canvas::Stroke::default().with_color(self.ink).with_width(1.0));
            frame.fill_text(canvas::Text {
                content: m.label.clone(),
                position: Point::new(at.x, at.y - 13.0),
                align_x: alignment::Horizontal::Center.into(),
                align_y: alignment::Vertical::Center,
                size: iced::Pixels(12.0),
                color: self.text,
                font: openaec_ui::fonts::MEDIUM,
                ..canvas::Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &(), _bounds: Rectangle, _cursor: mouse::Cursor) -> mouse::Interaction {
        mouse::Interaction::None
    }
}

/// How far above its line the figure of a grid dimension stands (pixels, to its middle).
const DIM_TEXT_ABOVE: f32 = 8.0;

/// Radius in logical screen pixels for dimension ends in the 3D viewport.
pub const DIM_DOT_RADIUS: f32 = 3.0;

/// How the figure of a dimension stands on a line that runs `along` on the screen (a unit
/// vector, y down): the angle it is turned by, so it runs along the line and reads from the left
/// or from below, never upside down; and the side of the line that is above it then.
pub fn dimension_text_place(along: (f32, f32)) -> (f32, (f32, f32)) {
    // the way the text reads: to the right, or upwards where the line stands upright
    let (x, y) = if along.0 < -1e-4 || (along.0.abs() <= 1e-4 && along.1 > 0.0) { (-along.0, -along.1) } else { along };
    (y.atan2(x), (y, -x))
}

/// A remark shown in the viewport: a pin at its place in the model (world coordinates) with its
/// number in it and its text beside it. A remark that is done is drawn faint.
#[derive(Debug, Clone, PartialEq)]
pub struct Remark {
    pub at: Vec3,
    pub number: String,
    pub text: String,
    pub done: bool,
    /// The one the pane has open: drawn larger, its text in full.
    pub open: bool,
}

/// The longest text a pin shows beside it, in characters; the one that is open shows more.
const REMARK_TEXT: usize = 36;
const REMARK_OPEN: usize = 120;

/// The text beside a pin: its first words, cut at `most` characters.
pub fn remark_text(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        line
    } else {
        format!("{}…", line.chars().take(most.saturating_sub(1)).collect::<String>().trim_end())
    }
}

/// Which of the labels are written, where they would lie over each other: each is (left, top,
/// width, height) on the screen, with whether it is the open one. The open one always is; of the
/// others, each that keeps clear of those written before it. A pin without its text still stands.
pub fn labels_written(labels: &[((f32, f32, f32, f32), bool)]) -> Vec<bool> {
    let over = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3;
    let mut written = vec![false; labels.len()];
    let mut taken: Vec<(f32, f32, f32, f32)> = Vec::new();
    let open_first = labels.iter().enumerate().filter(|(_, l)| l.1).chain(labels.iter().enumerate().filter(|(_, l)| !l.1));
    for (k, (place, open)) in open_first {
        if *open || !taken.iter().any(|t| over(*t, *place)) {
            written[k] = true;
            taken.push(*place);
        }
    }
    written
}

/// The remarks over the viewport: a pin each with its number, and the start of its text where
/// that keeps clear of the texts of the others.
pub struct RemarkOverlay<'a> {
    pub items: &'a [Remark],
    pub view_proj: Mat4,
    pub ink: Color,
    pub fill: Color,
    pub text: Color,
}

impl<Message> canvas::Program<Message> for RemarkOverlay<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("RemarkOverlay");
        let mut frame = Frame::new(renderer, bounds.size());
        let size = (bounds.width, bounds.height);
        // the open one last, so it lies over the others
        let mut order: Vec<&Remark> = self.items.iter().collect();
        order.sort_by_key(|r| r.open);
        // where each stands and where its text would lie
        let placed: Vec<(&Remark, Point, String, f32)> = order
            .into_iter()
            .filter_map(|r| {
                let at = project(&self.view_proj, size, r.at)?;
                let words = remark_text(&r.text, if r.open { REMARK_OPEN } else { REMARK_TEXT });
                let width = 6.4 * words.chars().count() as f32 + 12.0;
                Some((r, at, words, width))
            })
            .collect();
        let labels: Vec<_> = placed.iter().map(|(r, at, _, width)| ((at.x + if r.open { 16.0 } else { 13.0 }, at.y - 31.0, *width, 18.0), r.open)).collect();
        let written = labels_written(&labels);
        for ((r, at, words, width), written) in placed.into_iter().zip(written) {
            let ink = if r.done { Color { a: 0.45, ..self.ink } } else { self.ink };
            let radius = if r.open { 12.0 } else { 9.0 };
            // the pin stands on its point: a stem up to the head
            let head = Point::new(at.x, at.y - 22.0);
            frame.stroke(&Path::line(at, head), canvas::Stroke::default().with_color(ink).with_width(2.0));
            frame.fill(&Path::circle(at, 2.5), ink);
            frame.fill(&Path::circle(head, radius), ink);
            frame.fill_text(canvas::Text {
                content: r.number.clone(),
                position: head,
                align_x: alignment::Horizontal::Center.into(),
                align_y: alignment::Vertical::Center,
                size: iced::Pixels(if r.open { 12.0 } else { 10.5 }),
                color: self.fill,
                font: openaec_ui::fonts::MEDIUM,
                ..canvas::Text::default()
            });
            if words.is_empty() || !written {
                continue;
            }
            let label = Path::rounded_rectangle(Point::new(head.x + radius + 4.0, head.y - 9.0), iced::Size::new(width, 18.0), 4.0.into());
            frame.fill(&label, Color { a: if r.done { 0.6 } else { 0.92 }, ..self.fill });
            frame.stroke(&label, canvas::Stroke::default().with_color(ink).with_width(1.0));
            frame.fill_text(canvas::Text {
                content: words,
                position: Point::new(head.x + radius + 10.0, head.y),
                align_x: alignment::Horizontal::Left.into(),
                align_y: alignment::Vertical::Center,
                size: iced::Pixels(11.5),
                color: if r.done { Color { a: 0.6, ..self.text } } else { self.text },
                ..canvas::Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &(), _bounds: Rectangle, _cursor: mouse::Cursor) -> mouse::Interaction {
        mouse::Interaction::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grids_are_drawn_again_when_anything_of_them_changes_and_not_otherwise() {
        let overlay = || GridOverlay {
            datums: vec![Datum { clipped: None, line: GridLine { name: "A".into(), a: [0.0; 3], b: [6.0, 0.0, 0.0], rise: 0.0, bare: [false; 2] }, kind: DatumKind::Grid(0) }],
            view_proj: Mat4::IDENTITY,
            fill: Color::WHITE,
            ink: Color::BLACK,
            picked: Vec::new(),
            edit_ends: false,
            selected_ends: Vec::new(),
            locked: Vec::new(),
            accent: Color::BLACK,
            seen: vec![[true; 2]],
            dims: vec![Measurement { points: vec![Vec3::ZERO, Vec3::X], label: "1000".into() }],
            dims_seen: vec![true],
            levels_seen: Vec::new(),
            areas: Vec::new(),
        };
        let key = overlay().key();
        assert_eq!(overlay().key(), key, "the same again, made anew");
        let changes: [fn(&mut GridOverlay); 15] = [
            |o| o.datums[0].line.name = "B".into(),
            |o| o.datums[0].line.b[0] = 6.000001,
            |o| o.datums[0].clipped = Some([true, false]),
            |o| o.view_proj.w_axis.x = 0.001,
            |o| o.fill = Color::BLACK,
            |o| o.ink = Color::WHITE,
            |o| o.picked = vec![0],
            |o| o.edit_ends = true,
            |o| o.selected_ends = vec![(0, 1)],
            |o| o.locked = vec![0],
            |o| o.seen = vec![[true, false]],
            |o| o.dims[0].label = "1001".into(),
            |o| o.dims_seen = vec![false],
            |o| o.levels_seen = vec![[false; 2]],
            |o| o.areas = vec![[Vec3::ZERO; 4]],
        ];
        for (k, change) in changes.into_iter().enumerate() {
            let mut changed = overlay();
            change(&mut changed);
            assert_ne!(changed.key(), key, "change {k}");
        }
    }

    #[test]
    fn the_texts_of_remarks_keep_clear_of_each_other() {
        let label = |x: f32, y: f32| (x, y, 100.0, 18.0);
        // two at one place and one apart: the first and the one apart are written
        assert_eq!(labels_written(&[(label(0.0, 0.0), false), (label(10.0, 5.0), false), (label(300.0, 0.0), false)]), [true, false, true]);
        // the open one is always written, and the one under it gives way
        assert_eq!(labels_written(&[(label(0.0, 0.0), false), (label(10.0, 5.0), true)]), [false, true]);
        assert!(labels_written(&[]).is_empty());
    }

    #[test]
    fn the_figure_of_a_dimension_runs_along_its_line() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        // a line to the right, and the same line drawn the other way: level, above is up the screen
        for along in [(1.0, 0.0), (-1.0, 0.0)] {
            let (angle, above) = dimension_text_place(along);
            assert!(near(angle, 0.0) && near(above.0, 0.0) && near(above.1, -1.0), "{along:?}");
        }
        // an upright line either way: read from below, its upper side to the left
        for along in [(0.0, -1.0), (0.0, 1.0)] {
            let (angle, above) = dimension_text_place(along);
            assert!(near(angle, -std::f32::consts::FRAC_PI_2) && near(above.0, -1.0) && near(above.1, 0.0), "{along:?} {angle} {above:?}");
        }
        // a slanted line: turned with it, never upside down
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let (down, _) = dimension_text_place((s, s));
        let (same, _) = dimension_text_place((-s, -s));
        assert!(near(down, std::f32::consts::FRAC_PI_4) && near(same, down));
    }

    #[test]
    fn a_remark_shows_its_first_words() {
        assert_eq!(remark_text("  deur \n verplaatsen ", 36), "deur verplaatsen");
        assert_eq!(remark_text("deurkozijn een kwartslag draaien", 12), "deurkozijn…");
        assert_eq!(remark_text("", 12), "");
    }

    #[test]
    fn bubbles_sit_past_both_ends() {
        let mut cam = crate::viewport::camera::Camera::default();
        cam.set_preset(crate::viewport::camera::ViewPreset::Top);
        cam.target = Vec3::ZERO;
        cam.distance = 50.0;
        let vp = cam.view_proj(1.0);
        let grid = GridLine { name: "A".into(), a: [-10.0, 0.0, 0.0], b: [10.0, 0.0, 0.0], rise: 0.0, bare: [false; 2] };
        let [(s, rs), (e, re)] = bubbles(&vp, (800.0, 800.0), &grid).expect("on screen");
        // the line as drawn runs a metre on past each end
        let a = project(&vp, (800.0, 800.0), Vec3::new(-10.0 - GRID_EXTENSION, 0.0, 0.0)).unwrap();
        let b = project(&vp, (800.0, 800.0), Vec3::new(10.0 + GRID_EXTENSION, 0.0, 0.0)).unwrap();
        assert!((s.distance(a) - rs).abs() < 0.01 && (e.distance(b) - re).abs() < 0.01);
        // a bubble has a size in the model: twice as near it is twice as large on screen
        cam.distance = 25.0;
        let [(_, near), _] = bubbles(&cam.view_proj(1.0), (800.0, 800.0), &grid).expect("on screen");
        assert!((near / rs - 2.0).abs() < 0.05 && rs > MIN_RADIUS, "{rs} {near}");
        assert!(s.x < a.x && e.x > b.x, "outside the line: {s:?} {a:?} {b:?} {e:?}");
    }

    #[test]
    fn a_bubble_near_the_eye_in_perspective_stays_readable() {
        let mut cam = crate::viewport::camera::Camera::default();
        cam.set_preset(crate::viewport::camera::ViewPreset::Top);
        cam.target = Vec3::ZERO;
        cam.distance = 5.0;
        for ortho in [false, true] {
            cam.ortho = ortho;
            let r = bubble_radius(&cam.view_proj(1.0), (800.0, 800.0), Vec3::ZERO).unwrap();
            assert_eq!(r <= MAX_IN_PERSPECTIVE, !ortho, "{ortho}: {r}");
        }
    }

    #[test]
    fn a_bubble_right_before_the_eye_is_no_larger_than_a_quarter_of_the_view() {
        let mut cam = crate::viewport::camera::Camera::default();
        cam.set_preset(crate::viewport::camera::ViewPreset::Front);
        cam.ortho = false;
        cam.target = Vec3::ZERO;
        cam.distance = 50.0;
        let (vp, eye) = (cam.view_proj(1.0), cam.eye());
        let ahead = (cam.target - eye).normalize();
        for depth in [1e-5, 1e-3, 0.1, 1.0] {
            // a line that ends right before the eye, just beside where it looks
            let end = eye + ahead * depth + Vec3::Z * 1e-5;
            let radius = bubble_radius(&vp, (800.0, 600.0), end).expect("before the eye");
            assert!((MIN_RADIUS..=150.0).contains(&radius), "{radius} at {depth}");
        }
    }

    /// Levels close together on screen: the higher one keeps its name, the next one only its mark,
    /// until one is far enough below the last named one.
    #[test]
    fn a_level_too_close_below_a_named_one_is_not_named() {
        assert_eq!(named_levels(&[200.0, 110.0, 100.0, 160.0, 150.0], LEVEL_GAP), [true, false, true, false, true]);
        assert_eq!(named_levels(&[100.0, 100.0 + LEVEL_GAP], LEVEL_GAP), [true, true]);
    }

    /// A level of a section is taken near its line, the nearest of two, and not where something
    /// lies in front of it; a grid line is not a level.
    #[test]
    fn a_level_is_taken_near_its_line() {
        let mut cam = crate::viewport::camera::Camera::default();
        cam.set_preset(crate::viewport::camera::ViewPreset::Top);
        cam.target = Vec3::ZERO;
        cam.distance = 50.0;
        let vp = cam.view_proj(1.0);
        let size = (800.0, 800.0);
        let level = |name: &str, y: f32, e: f64| Datum { clipped: None, line: GridLine { name: name.into(), a: [-10.0, y, 0.0], b: [10.0, y, 0.0], rise: 0.0, bare: [false; 2] }, kind: DatumKind::Level(e) };
        let datums = [level("0", 0.0, 0.0), level("1", 6.0, 3.0), Datum { clipped: None, line: GridLine { name: "A".into(), a: [0.0, -10.0, 0.0], b: [0.0, 10.0, 0.0], rise: 0.0, bare: [false; 2] }, kind: DatumKind::Grid(0) }];
        let at = |x: f32, y: f32| project(&vp, size, Vec3::new(x, y, 0.0)).unwrap();
        let all = |_: Vec3| true;
        assert_eq!(level_at(&vp, size, &datums, at(-5.0, 6.0), PICK, all), Some(3.0));
        let beside = at(-5.0, 0.0);
        assert_eq!(level_at(&vp, size, &datums, Point::new(beside.x, beside.y + PICK - 1.0), PICK, all), Some(0.0));
        assert_eq!(level_at(&vp, size, &datums, Point::new(beside.x, beside.y + PICK + 3.0), PICK, all), None);
        // a grid line is not a level
        assert_eq!(level_at(&vp, size, &datums, at(0.0, -5.0), PICK, all), None);
        assert_eq!(level_at(&vp, size, &datums, at(-5.0, 6.0), PICK, |_| false), None);
    }

    #[test]
    fn long_grid_labels_fit_and_the_outer_edge_is_pickable() {
        let mut cam = crate::viewport::camera::Camera::default();
        cam.set_preset(crate::viewport::camera::ViewPreset::Top);
        cam.target = Vec3::ZERO;
        cam.distance = 30.0;
        let vp = cam.view_proj(1.0);
        let size = (800.0, 800.0);
        let mut line = GridLine { name: "A".into(), a: [-6.0, 0.0, 0.0], b: [6.0, 0.0, 0.0], rise: 0.0, bare: [false; 2] };
        let base = bubbles(&vp, size, &line).unwrap()[0].1;
        assert!(grid_text_width("WWW") > grid_text_width("111"));
        for name in ["1.2-04", "1.2-05", "1.2-06", "WEST-12345"] {
            line.name = name.into();
            let datum = Datum { line: line.clone(), kind: DatumKind::Grid(7), clipped: None };
            for h in grid_heads(&vp, size, &line, None).unwrap() {
                assert!(h.radius > base && h.font > 0.0 && h.font <= base);
                assert!(h.radius > h.font * (0.5 * grid_text_width(name) + 0.15));
                let edge = Point::new(h.centre.x, h.centre.y + h.radius - 0.5);
                assert_eq!(grid_at(&vp, size, std::slice::from_ref(&datum), edge, PICK, &[], |_| false), Some(7));
            }
        }
    }

    /// A click picks a grid in one of its bubbles (always: they are drawn on top) or near its
    /// line where that is seen; the nearest wins.
    #[test]
    fn a_grid_is_taken_by_its_bubble_or_near_its_line() {
        let mut cam = crate::viewport::camera::Camera::default();
        cam.set_preset(crate::viewport::camera::ViewPreset::Top);
        cam.target = Vec3::ZERO;
        cam.distance = 50.0;
        let vp = cam.view_proj(1.0);
        let size = (800.0, 800.0);
        let lines = [
            GridLine { name: "A".into(), a: [-10.0, 0.0, 0.0], b: [10.0, 0.0, 0.0], rise: 0.0, bare: [false; 2] },
            GridLine { name: "1".into(), a: [0.0, -10.0, 0.0], b: [0.0, 10.0, 0.0], rise: 0.0, bare: [false; 2] },
        ];
        let mut grids: Vec<Datum> = lines.iter().cloned().enumerate().map(|(i, line)| Datum { clipped: None, line, kind: DatumKind::Grid(i) }).collect();
        // a level is not picked
        grids.push(Datum { clipped: None, line: GridLine { name: "00".into(), a: [-10.0, 4.0, 0.0], b: [10.0, 4.0, 0.0], rise: 0.0, bare: [false; 2] }, kind: DatumKind::Level(0.0) });
        let at = |x: f32, y: f32| project(&vp, size, Vec3::new(x, y, 0.0)).unwrap();
        let near = |p: Point, dx: f32, dy: f32| Point::new(p.x + dx, p.y + dy);
        let all = |_: Vec3| true;
        // on the line, a few pixels beside it, too far beside it
        assert_eq!(grid_at(&vp, size, &grids, at(-5.0, 0.0), PICK, &[], all), Some(0));
        assert_eq!(grid_at(&vp, size, &grids, near(at(-5.0, 0.0), 0.0, PICK - 1.0), PICK, &[], all), Some(0));
        assert_eq!(grid_at(&vp, size, &grids, near(at(-5.0, 0.0), 0.0, PICK + 3.0), PICK, &[], all), None);
        assert_eq!(grid_at(&vp, size, &grids, near(at(0.0, 6.0), 2.0, 0.0), PICK, &[], all), Some(1));
        // where they cross the nearer one wins
        assert_eq!(grid_at(&vp, size, &grids, near(at(0.0, 0.0), 1.0, 3.0), PICK, &[], all), Some(1));
        // the line is hidden where something lies in front of it; its bubble is not
        assert_eq!(grid_at(&vp, size, &grids, at(-5.0, 4.0), PICK, &[], all), None);
        let [_, end] = bubble_centres(&vp, size, &lines[0]).unwrap();
        let hidden = |_: Vec3| false;
        assert_eq!(grid_at(&vp, size, &grids, at(-5.0, 0.0), PICK, &[], hidden), None);
        assert_eq!(grid_at(&vp, size, &grids, end, PICK, &[], hidden), Some(0));
        // a bubble that is left out, as the model stands before it, is not there to click
        assert_eq!(grid_at(&vp, size, &grids, end, PICK, &[[false; 2]], hidden), None);
        let radius = bubbles(&vp, size, &lines[0]).unwrap()[1].1;
        assert_eq!(grid_at(&vp, size, &grids, near(end, radius.max(PICK) - 2.0, 0.0), PICK, &[], hidden), Some(0));
        // the point tested is where the pointer is on the line, in the world
        let left = |w: Vec3| w.x < 0.0;
        assert_eq!(grid_at(&vp, size, &grids, at(-5.0, 0.0), PICK, &[], left), Some(0));
        assert_eq!(grid_at(&vp, size, &grids, at(5.0, 0.0), PICK, &[], left), None);
    }
}
