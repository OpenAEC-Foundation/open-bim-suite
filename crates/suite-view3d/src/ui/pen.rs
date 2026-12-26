//! A pen that draws a drawing's lines and faces, on a canvas's frame or straight into triangles
//! for the graphics card.
//!
//! A frame works out the outline of every line with a general method made for any path; a floor
//! plan of ten thousand lines takes it a tenth of a second, at every step of a zoom. A straight
//! line is two triangles, and [`Triangles`] writes just those, for what falls in sight only.

use iced::advanced::graphics::color::{pack, Packed};
use iced::advanced::graphics::mesh::{Indexed, Mesh, SolidVertex2D};
use iced::widget::canvas::{self, fill::Rule, Fill, Frame, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Point, Rectangle, Transformation, Vector};

/// How lines are drawn: as wide (pixels), in this colour, with round ends and bends where they
/// are wide enough to see (`round`), in these dashes and gaps (pixels; none: a whole line).
#[derive(Debug, Clone, Copy)]
pub struct Line<'a> {
    pub width: f32,
    pub color: Color,
    pub round: bool,
    pub dashes: &'a [f32],
}

thread_local! {
    /// Whether every line of a drawing is drawn thin on screen (see [`thin`]).
    static THIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The widest a line of a drawing is while the lines are thin (pixels).
const THIN_PIXELS: f32 = 1.0;

/// The shell says, before it lays out the window, whether the drawings show with thin lines.
pub fn set_thin(on: bool) {
    THIN.with(|t| t.set(on));
}

/// Whether the drawings show with thin lines.
pub fn is_thin() -> bool {
    THIN.with(std::cell::Cell::get)
}

/// A width of a line of a drawing (pixels) as it is drawn on screen: with thin lines no line is
/// wider than a pixel, however far one zooms in. What goes to paper keeps its widths.
pub fn thin(width: f32) -> f32 {
    if is_thin() { width.min(THIN_PIXELS) } else { width }
}

impl Line<'_> {
    pub fn plain(color: Color, width: f32) -> Line<'static> {
        Line { width: thin(width), color, round: false, dashes: &[] }
    }
    pub fn round(color: Color, width: f32) -> Line<'static> {
        Line { round: true, ..Line::plain(color, width) }
    }
    /// Wide enough to see how it ends.
    fn is_round(&self) -> bool {
        self.round && self.dashes.is_empty() && self.width > 1.5
    }
}

pub trait Pen {
    /// Fills what lies in an odd number of `loops`.
    fn area(&mut self, loops: &[Vec<Point>], color: Color);
    /// Draws `lines`: one that begins where the last one ended runs on from it.
    fn lines(&mut self, lines: &mut dyn Iterator<Item = (Point, Point)>, line: Line);
    /// Fills a circle at each of `at`.
    fn dots(&mut self, at: &mut dyn Iterator<Item = Point>, radius: f32, color: Color);
    /// Draws a circle at each of `at`.
    fn rings(&mut self, at: &mut dyn Iterator<Item = Point>, radius: f32, color: Color, width: f32);
    /// Fills an outline as a letter is filled: what it goes round, holes that run the other way
    /// left open.
    fn shape(&mut self, outline: &Path, color: Color);
    /// Fills the box between two corners.
    fn plane(&mut self, a: Point, b: Point, color: Color) {
        self.area(&[vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)]], color);
    }
}

/// Lines closer than this (pixels) to where the last one ended run on from it.
const TOUCH: f32 = 0.01;

impl Pen for Frame {
    fn shape(&mut self, outline: &Path, color: Color) {
        self.fill(outline, color);
    }

    fn area(&mut self, loops: &[Vec<Point>], color: Color) {
        let path = Path::new(|path| {
            for points in loops.iter().filter(|l| l.len() >= 3) {
                path.move_to(points[0]);
                points[1..].iter().for_each(|p| path.line_to(*p));
                path.close();
            }
        });
        self.fill(&path, Fill { rule: Rule::EvenOdd, ..Fill::from(color) });
    }

    fn lines(&mut self, lines: &mut dyn Iterator<Item = (Point, Point)>, line: Line) {
        let path = Path::new(|path| {
            let mut end = None;
            for (a, b) in lines {
                if end.is_none_or(|e: Point| e.distance(a) > TOUCH) {
                    path.move_to(a);
                }
                path.line_to(b);
                end = Some(b);
            }
        });
        let mut stroke = Stroke::default().with_color(line.color).with_width(line.width);
        stroke.line_dash = canvas::LineDash { segments: line.dashes, offset: 0 };
        self.stroke(&path, if line.is_round() { stroke.with_line_cap(LineCap::Round).with_line_join(LineJoin::Round) } else { stroke });
    }

    fn dots(&mut self, at: &mut dyn Iterator<Item = Point>, radius: f32, color: Color) {
        self.fill(&Path::new(|path| at.for_each(|at| path.circle(at, radius))), color);
    }

    fn rings(&mut self, at: &mut dyn Iterator<Item = Point>, radius: f32, color: Color, width: f32) {
        self.stroke(&Path::new(|path| at.for_each(|at| path.circle(at, radius))), Stroke::default().with_color(color).with_width(width));
    }
}

/// The triangles of a drawing, of what lies within `sight` only.
pub struct Triangles {
    sight: Rectangle,
    vertices: Vec<SolidVertex2D>,
    indices: Vec<u32>,
}

impl Triangles {
    pub fn within(sight: Rectangle) -> Self {
        Self { sight, vertices: Vec::new(), indices: Vec::new() }
    }

    /// How many triangles were drawn.
    pub fn count(&self) -> usize {
        self.indices.len() / 3
    }

    /// What was drawn, as the graphics card takes it: moved by `shift`, showing within a box of
    /// `size` from the origin. `None` for nothing.
    pub fn mesh(self, shift: Vector, size: iced::Size) -> Option<Mesh> {
        (!self.indices.is_empty()).then(|| Mesh::Solid {
            buffers: Indexed { vertices: self.vertices, indices: self.indices },
            transformation: Transformation::translate(shift.x, shift.y),
            clip_bounds: Rectangle::new(Point::new(-shift.x, -shift.y), size),
        })
    }

    /// Whether a box between these corners, `wide` around them, comes in sight.
    fn sees(&self, lo: Point, hi: Point, wide: f32) -> bool {
        let s = &self.sight;
        // a corner that is no number compares false: it is not drawn
        hi.x + wide >= s.x && lo.x - wide <= s.x + s.width && hi.y + wide >= s.y && lo.y - wide <= s.y + s.height
    }

    fn corner(&mut self, x: f32, y: f32, color: Packed) -> u32 {
        self.vertices.push(SolidVertex2D { position: [x, y], color });
        (self.vertices.len() - 1) as u32
    }

    /// Fills the convex outline through `points`.
    fn fan(&mut self, points: impl Iterator<Item = Point>, color: Packed) {
        let first = self.vertices.len() as u32;
        points.for_each(|p| {
            self.corner(p.x, p.y, color);
        });
        for k in first + 2..self.vertices.len() as u32 {
            self.indices.extend([first, k - 1, k]);
        }
    }

    /// The half of a circle about `at` on the side of `out` (a radius long).
    fn cap(&mut self, at: Point, out: Vector, color: Packed) {
        let radius = out.x.hypot(out.y);
        let steps = ((radius * 4.0).sqrt().ceil()).clamp(3.0, 24.0) as usize;
        let side = Vector::new(-out.y, out.x);
        self.fan((0..=steps).map(|k| {
            let (sin, cos) = (std::f32::consts::PI * k as f32 / steps as f32).sin_cos();
            Point::new(at.x + side.x * cos + out.x * sin, at.y + side.y * cos + out.y * sin)
        }), color);
    }

    /// One line; gives its half width across it.
    fn stretch(&mut self, a: Point, b: Point, width: f32, color: Packed) -> Option<Vector> {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length = dx.hypot(dy);
        if !length.is_finite() || length < 1e-6 {
            return None;
        }
        let half = width / 2.0 / length;
        let across = Vector::new(-dy * half, dx * half);
        if self.sees(Point::new(a.x.min(b.x), a.y.min(b.y)), Point::new(a.x.max(b.x), a.y.max(b.y)), width) {
            self.fan([a + across, b + across, b - across, a - across].into_iter(), color);
        }
        Some(across)
    }

    fn circle(&self, at: Point, radius: f32) -> impl Iterator<Item = Vector> + use<> {
        let _ = at;
        let steps = ((radius * 12.0).sqrt().ceil()).clamp(8.0, 1024.0) as usize;
        (0..steps).map(move |k| {
            let (sin, cos) = (std::f32::consts::TAU * k as f32 / steps as f32).sin_cos();
            Vector::new(cos, sin)
        })
    }
}

/// Whether the outline turns one way all along, once around.
fn convex(points: &[Point]) -> bool {
    let n = points.len();
    let mut way = 0.0f32;
    let mut turned = 0.0f32;
    for k in 0..n {
        let (a, b, c) = (points[k], points[(k + 1) % n], points[(k + 2) % n]);
        let (u, v) = (b - a, c - b);
        let cross = u.x * v.y - u.y * v.x;
        if cross.abs() > 1e-4 {
            if way * cross < 0.0 {
                return false;
            }
            way = cross;
        }
        turned += cross.atan2(u.x * v.x + u.y * v.y);
    }
    turned.abs() < 1.5 * std::f32::consts::TAU
}

impl Pen for Triangles {
    fn shape(&mut self, outline: &Path, color: Color) {
        use lyon_tessellation as lyon;
        let color = pack(color);
        let mut buffers: lyon::VertexBuffers<SolidVertex2D, u32> = lyon::VertexBuffers::new();
        let filled = lyon::FillTessellator::new().tessellate_path(
            outline.raw(),
            &lyon::FillOptions::default().with_fill_rule(lyon::FillRule::NonZero),
            &mut lyon::BuffersBuilder::new(&mut buffers, |v: lyon::FillVertex| SolidVertex2D { position: v.position().to_array(), color }),
        );
        if filled.is_ok() {
            let first = self.vertices.len() as u32;
            self.vertices.append(&mut buffers.vertices);
            self.indices.extend(buffers.indices.iter().map(|k| k + first));
        }
    }

    fn area(&mut self, loops: &[Vec<Point>], color: Color) {
        let inside = |l: &&Vec<Point>| l.len() >= 3 && l.iter().all(|p| p.x.is_finite() && p.y.is_finite());
        let (mut lo, mut hi) = (Point::new(f32::MAX, f32::MAX), Point::new(f32::MIN, f32::MIN));
        for p in loops.iter().filter(inside).flatten() {
            lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        if lo.x > hi.x || !self.sees(lo, hi, 0.0) {
            return;
        }
        let color = pack(color);
        let mut whole = loops.iter().filter(inside);
        if let (Some(only), None) = (whole.next(), whole.next()) {
            if convex(only) {
                self.fan(only.iter().copied(), color);
                return;
            }
        }
        use lyon_tessellation as lyon;
        let mut path = lyon::path::Path::builder();
        for points in loops.iter().filter(inside) {
            path.begin(lyon::math::point(points[0].x, points[0].y));
            for p in &points[1..] {
                path.line_to(lyon::math::point(p.x, p.y));
            }
            path.end(true);
        }
        let mut buffers: lyon::VertexBuffers<SolidVertex2D, u32> = lyon::VertexBuffers::new();
        let filled = lyon::FillTessellator::new().tessellate_path(
            &path.build(),
            &lyon::FillOptions::default().with_fill_rule(lyon::FillRule::EvenOdd),
            &mut lyon::BuffersBuilder::new(&mut buffers, |v: lyon::FillVertex| SolidVertex2D { position: v.position().to_array(), color }),
        );
        if filled.is_ok() {
            let first = self.vertices.len() as u32;
            self.vertices.append(&mut buffers.vertices);
            self.indices.extend(buffers.indices.iter().map(|k| k + first));
        }
    }

    fn lines(&mut self, lines: &mut dyn Iterator<Item = (Point, Point)>, line: Line) {
        let color = pack(line.color);
        let pattern: f32 = line.dashes.iter().sum();
        let mut end: Option<(Point, Vector)> = None;
        // where along the dashes the line stands
        let mut along = 0.0f32;
        for (a, b) in lines {
            let on = end.filter(|(e, _)| e.distance(a) <= TOUCH);
            // dashes too fine to tell apart are a whole line
            if pattern > 0.5 {
                if on.is_none() {
                    along = 0.0;
                }
                let length = a.distance(b);
                if length.is_finite() && length > 0.0 {
                    if self.sees(Point::new(a.x.min(b.x), a.y.min(b.y)), Point::new(a.x.max(b.x), a.y.max(b.y)), line.width) {
                        let at = |d: f32| Point::new(a.x + (b.x - a.x) * d / length, a.y + (b.y - a.y) * d / length);
                        let mut from = -along;
                        'whole: loop {
                            for (k, dash) in line.dashes.iter().enumerate().take(line.dashes.len()) {
                                let to = from + dash;
                                if k % 2 == 0 && to > 0.0 {
                                    self.stretch(at(from.max(0.0)), at(to.min(length)), line.width, color);
                                }
                                from = to;
                                if from >= length {
                                    break 'whole;
                                }
                            }
                        }
                    }
                    along = (along + length) % pattern;
                }
                end = Some((b, Vector::ZERO));
                continue;
            }
            let Some(across) = self.stretch(a, b, line.width, color) else { continue };
            if line.is_round() && self.sees(Point::new(a.x.min(b.x), a.y.min(b.y)), Point::new(a.x.max(b.x), a.y.max(b.y)), line.width) {
                if line.color.a >= 1.0 {
                    // the end of the line before is round already where this one runs on from it
                    if on.is_none() {
                        self.cap(a, Vector::new(-across.y, across.x), color);
                    }
                    self.cap(b, Vector::new(across.y, -across.x), color);
                } else if let Some((_, before)) = on {
                    // one that shows through is not drawn over itself: the notch of the bend only
                    let side = if before.x * across.y - before.y * across.x > 0.0 { -1.0 } else { 1.0 };
                    self.fan([a, a + before * side, a + across * side].into_iter(), color);
                }
            }
            end = Some((b, across));
        }
    }

    fn dots(&mut self, at: &mut dyn Iterator<Item = Point>, radius: f32, color: Color) {
        let color = pack(color);
        for at in at {
            if self.sees(at, at, radius) {
                let round = self.circle(at, radius);
                self.fan(round.map(|v| at + v * radius), color);
            }
        }
    }

    fn rings(&mut self, at: &mut dyn Iterator<Item = Point>, radius: f32, color: Color, width: f32) {
        let color = pack(color);
        let (outer, inner) = (radius + width / 2.0, (radius - width / 2.0).max(0.0));
        for at in at {
            if !self.sees(at, at, outer) {
                continue;
            }
            let first = self.vertices.len() as u32;
            for v in self.circle(at, outer) {
                self.corner(at.x + v.x * outer, at.y + v.y * outer, color);
                self.corner(at.x + v.x * inner, at.y + v.y * inner, color);
            }
            let n = self.vertices.len() as u32 - first;
            for k in (0..n).step_by(2) {
                let [a, b, c, d] = [k, k + 1, (k + 2) % n, (k + 3) % n].map(|k| first + k);
                self.indices.extend([a, b, c, b, d, c]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sight() -> Triangles {
        Triangles::within(Rectangle::new(Point::ORIGIN, iced::Size::new(100.0, 100.0)))
    }

    #[test]
    fn thin_lines_are_a_pixel_wide_at_most_and_a_kept_drawing_is_made_again() {
        let width = |w: f32| (Line::round(Color::BLACK, w).width, thin(w));
        let before = crate::kept_canvas::key(&[1.0], "a");
        assert_eq!(width(12.0), (12.0, 12.0));
        set_thin(true);
        assert_eq!((width(12.0), width(0.5)), ((1.0, 1.0), (0.5, 0.5)));
        assert_ne!(crate::kept_canvas::key(&[1.0], "a"), before);
        set_thin(false);
        assert_eq!((width(12.0), crate::kept_canvas::key(&[1.0], "a")), ((12.0, 12.0), before));
    }

    /// The surface of all triangles together.
    fn surface(t: &Triangles) -> f32 {
        t.indices.chunks(3).map(|k| {
            let [a, b, c] = [k[0], k[1], k[2]].map(|k| t.vertices[k as usize].position);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
        }).sum()
    }

    fn square(at: f32, side: f32) -> Vec<Point> {
        vec![Point::new(at, at), Point::new(at + side, at), Point::new(at + side, at + side), Point::new(at, at + side)]
    }

    #[test]
    fn a_line_is_two_triangles_as_wide_as_the_pen_and_one_out_of_sight_none() {
        let mut t = sight();
        t.lines(&mut [(Point::new(10.0, 10.0), Point::new(40.0, 50.0))].into_iter(), Line::plain(Color::BLACK, 2.0));
        assert_eq!(t.indices.len(), 6);
        assert!((surface(&t) - 100.0).abs() < 0.01, "{}", surface(&t));
        t.lines(&mut [(Point::new(200.0, 10.0), Point::new(240.0, 50.0)), (Point::new(f32::NAN, 0.0), Point::new(5.0, 5.0)), (Point::new(5.0, 5.0), Point::new(5.0, 5.0))].into_iter(), Line::plain(Color::BLACK, 2.0));
        assert_eq!(t.indices.len(), 6, "nothing in sight to draw");
        // one that crosses the sight from outside it shows
        t.lines(&mut [(Point::new(-50.0, 50.0), Point::new(500.0, 50.0))].into_iter(), Line::plain(Color::BLACK, 1.0));
        assert_eq!(t.indices.len(), 12);
    }

    #[test]
    fn a_wide_line_ends_round_and_dashes_leave_their_gaps() {
        let mut t = sight();
        t.lines(&mut [(Point::new(20.0, 50.0), Point::new(60.0, 50.0))].into_iter(), Line::round(Color::BLACK, 10.0));
        let round = surface(&t);
        assert!((round - (400.0 + std::f32::consts::PI * 25.0)).abs() < 6.0, "{round}");
        // a bend has one round corner between its two lines, not two
        let caps = |lines: &[(Point, Point)]| {
            let mut t = sight();
            t.lines(&mut lines.iter().copied(), Line::round(Color::BLACK, 10.0));
            t.indices.len()
        };
        let (a, b, c) = (Point::new(20.0, 20.0), Point::new(60.0, 20.0), Point::new(60.0, 60.0));
        let away = Point::new(61.0, 20.0);
        assert!(caps(&[(a, b), (b, c)]) < caps(&[(a, b), (away, c)]));
        // dashes of 6 and gaps of 4 run on round the bend: 48 of the 80 pixels
        let mut t = sight();
        t.lines(&mut [(a, b), (b, c)].into_iter(), Line { dashes: &[6.0, 4.0], ..Line::plain(Color::BLACK, 1.0) });
        assert!((surface(&t) - 48.0).abs() < 0.01, "{}", surface(&t));
    }

    #[test]
    fn a_face_keeps_its_holes_and_its_hollows() {
        let mut t = sight();
        t.area(&[square(10.0, 20.0)], Color::BLACK);
        assert_eq!((t.indices.len(), surface(&t)), (6, 400.0), "a convex face at once");
        let mut t = sight();
        t.area(&[square(10.0, 20.0), square(15.0, 10.0)], Color::BLACK);
        assert!((surface(&t) - 300.0).abs() < 0.01, "{}", surface(&t));
        // an L
        let mut t = sight();
        let l = [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [10.0, 10.0], [10.0, 20.0], [0.0, 20.0]].map(|[x, y]| Point::new(x, y));
        t.area(&[l.to_vec()], Color::BLACK);
        assert!((surface(&t) - 300.0).abs() < 0.01, "{}", surface(&t));
        let mut t = sight();
        t.area(&[square(200.0, 20.0)], Color::BLACK);
        assert!(t.mesh(Vector::ZERO, iced::Size::new(1.0, 1.0)).is_none(), "out of sight");
    }

    #[test]
    fn a_ring_is_open_and_a_dot_is_not() {
        let mut t = sight();
        t.rings(&mut [Point::new(50.0, 50.0)].into_iter(), 20.0, Color::BLACK, 2.0);
        assert!((surface(&t) / (std::f32::consts::TAU * 20.0 * 2.0) - 1.0).abs() < 0.05, "{}", surface(&t));
        let mut t = sight();
        t.dots(&mut [Point::new(50.0, 50.0), Point::new(500.0, 50.0)].into_iter(), 20.0, Color::BLACK);
        assert!((surface(&t) / (std::f32::consts::PI * 400.0) - 1.0).abs() < 0.05, "{}", surface(&t));
    }
}
