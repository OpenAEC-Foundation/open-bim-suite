//! The sketch of a floor's outline: the Slab tool opens an empty one to draw a new floor in, and
//! Tab on a selected slab opens its outline as loose lines, to draw on and to trim, as the
//! boundary sketch of the reference modeller.
//!
//! - **A new floor.** The Slab tool draws no rectangle of its own: it opens the sketch with the
//!   Line tool on, at the height its strip gives. What is drawn is a floor (or a roof, or a
//!   ceiling: the strip says which) of the strip's type and thickness once it is finished.
//! - **A roof.** The Roof tool opens the sketch with the Slab tool making a roof. Every line of
//!   the outline is an eave the roof rises from at the angle of the strip; a picked line can be
//!   given an angle of its own, and **H** takes its slope away or gives it back: a line without
//!   a slope is a gable (or, with none sloping, the roof is flat). Finished, the roof is a roof
//!   slab for every plane, each rising from its eave (see `bim_core::element::roof_planes`).
//! - **A stair.** The Stair tool's Sketch opens the same sketch for a stair. **LP** draws the line
//!   it climbs along, from its foot: each click a point. With an outline drawn, the stair is the
//!   outline cut into treads across that line, from its first point to its last. With no outline
//!   the stair runs along the line itself, as wide as the tool's strip says, with a landing on
//!   every corner of it.
//! - **CI** draws a circle with two clicks: its centre and a point on it. **PK** takes a line over
//!   from what is there: a click on a side of a wall, an edge of a floor, a beam or a grid line
//!   adds that line to the sketch, and where it meets a line taken before the two are made to
//!   end in their corner.
//!
//! - **The lines.** Each edge of the outline is a line of its own, straight or an arc; the edges
//!   of the floor's openings too. While the sketch is open they need not close: lines are added,
//!   cut and removed freely, and the floor stays as it was.
//! - **LI** draws lines, each click a point, one line running on from the last; **CL** closes the
//!   chain. **RC** draws a rectangle with two clicks. **AR** draws an arc with three: its start,
//!   its end, and a point it runs through. **EL** draws an ellipse. A click near an end of a
//!   line, or near a point of another element, lands on it; else it is rounded as other moves
//!   are.
//! - **SP** draws a spline: each click a point, and the curve runs smoothly through them (a
//!   centripetal Catmull-Rom curve, kept as short straight lines, so trimming, loops and
//!   finishing treat it as any lines). The right button or Enter ends it; a click on its first
//!   point closes it. A further right button or Enter then finishes the sketch.
//! - **TR** trims: a click on a line takes the stretch under it away, between the two nearest
//!   places where other lines cross or touch it; a line nothing crosses goes whole.
//! - **Two letters.** Every tool is two letters, as the Modeller has its other keys: the first
//!   waits (in `Sketch::pending`) for the second, a single letter does nothing, and Esc lets a
//!   waiting letter go. **CO** copies the picked line. **H**, alone, is the slope of a roof's
//!   picked line. The ribbon tab "Sketch" (it shows while a sketch is open) has the same tools as
//!   buttons.
//! - **With no tool** a click picks a line and a drag moves a point, with the ends of every line
//!   that met there. Shift on a click adds a line to the selection, or takes it out; a drag over
//!   empty space selects the lines in a box (read as the model's box selection is: from left to
//!   right the lines it touches, from right to left those wholly inside), Shift adds; Esc lets the
//!   selection go. Delete removes every line selected, **G** moves them together and **CO** copies
//!   them.
//! - **Tab finishes.** The lines must make closed loops: every point the end of two lines. A gap
//!   or a branch is told and the sketch stays open. The largest loop becomes the floor's outline,
//!   its arcs kept as arcs; every other loop an opening in it (an opening's arcs become chords).
//!   It is one step to take back; what the kernel refuses (loops that cross, an opening outside
//!   the outline) is told too.
//! - **Esc** lets a tool go, then leaves the sketch with the floor unchanged.
//! - **A wall.** Tab on a selected wall of the kernel opens its sketch too: a rectangle in its
//!   face, its openings as rectangles inside it. Tab sets its length and height from the outline
//!   and its openings from the rectangles; an outline that is no rectangle is told and the
//!   sketch stays open.
//! - **A framed wall.** Tab on a selected timber frame, steel frame or metal stud wall opens the
//!   same sketch in the wall's own face, upright: its outline and its openings as lines. A
//!   rectangle drawn inside it is an opening, framed as the wall's type frames openings; a
//!   corner cut off the outline is cut off the wall. Tab makes the wall as long and as high as
//!   the outline reaches. An opening that is not a rectangle with level and plumb sides is told.
//!   In brickwork an opening's sill and head go to the nearest course.

use crate::ext::modeller::*;
use crate::edit::{EditEvent, EditOverlay};
use crate::app::App;
mod surfaces;
use crate::app::kinds::modeller::sketch::SurfaceAction;
use bim_core::element::{arc_of, arc_points, bowed, PlanarForm};
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3, Vec2, Vec3};
use iced::Color;
use openaec_ui::Language;
use std::f64::consts::{PI, TAU};

/// The pitch the Roof tool starts with (degrees).
pub const ROOF_PITCH: f64 = 30.0;

/// How far above its level a ceiling lies when no height was typed for it (metres).
pub const CEILING_HEIGHT: f64 = 2.6;

/// How wide a ramp is drawn (metres); its profile is edited to make it wider or narrower.
pub const RAMP_WIDTH: f64 = 1.2;

/// How far a ramp rises where its level has none above it (metres).
pub const RAMP_RISE: f64 = 1.0;

/// Points this close are one point (metres).
pub const MEET: f64 = 1e-4;
/// A click this near a point or a line takes it (logical pixels).
const REACH: f32 = 12.0;
/// How far from the face of a wall something may stand for its corners and edges to be landed on
/// (metres).
const BESIDE: f64 = 1.0;

/// What a point of a sketch lands on besides its own points: corners, and lines plumb (at so far
/// along) and level (at so high), each with the stretch it runs over.
#[derive(Default)]
pub struct FaceGuides {
    corners: Vec<DVec2>,
    plumb: Vec<(f64, (f64, f64))>,
    level: Vec<(f64, (f64, f64))>,
}
/// A point clicked this near a line of the sketch is put on it (logical pixels).
const ON_LINE: f32 = 4.0;
/// A click is rounded to this (metres).
const ROUND: f64 = 0.01;

/// What a pair of letters typed in the sketch does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SketchKey {
    Tool(SketchTool),
    /// Closes the chain of lines under way.
    Close,
}

/// The two letters of the sketch's commands, as the rest of the Modeller has its two-letter keys.
pub const KEY_PAIRS: [(&str, SketchKey); 11] = [
    ("li", SketchKey::Tool(SketchTool::Line)),
    ("rc", SketchKey::Tool(SketchTool::Rectangle)),
    ("ci", SketchKey::Tool(SketchTool::Circle)),
    ("ar", SketchKey::Tool(SketchTool::Arc)),
    ("el", SketchKey::Tool(SketchTool::Ellipse)),
    ("sp", SketchKey::Tool(SketchTool::Spline)),
    ("pk", SketchKey::Tool(SketchTool::Trace)),
    ("tr", SketchKey::Tool(SketchTool::Trim)),
    ("co", SketchKey::Tool(SketchTool::Copy)),
    ("lp", SketchKey::Tool(SketchTool::Path)),
    ("cl", SketchKey::Close),
];

pub use crate::app::kinds::modeller::sketch::Segment;

/// The openings of lying system `s` once `rings` were drawn in it: a rectangle along its line for
/// each, framed as the one that was there; its drilled openings stay as they are.
fn laid_openings(s: &bim_core::SystemDef, rings: &[Loop]) -> Result<Vec<bim_core::Opening>, SketchError> {
    let Some(dir) = (s.end - s.start).try_normalize() else { return Ok(Vec::new()) };
    let mut openings: Vec<bim_core::Opening> = s.openings.iter().filter(|o| o.framing.is_some_and(|f| f.round)).copied().collect();
    for hole in rings {
        let (hole, bows) = apart(hole);
        let local: Vec<DVec2> = hole.iter().map(|p| DVec2::new((*p - s.start).dot(dir), (*p - s.start).dot(dir.perp()))).collect();
        let (a, b) = local.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(a, b), p| (a.min(*p), b.max(*p)));
        let tol = 10.0 * MEET;
        let square = bows.iter().all(|b| *b == 0.0) && local.iter().all(|p| ((p.x - a.x).abs() < tol || (p.x - b.x).abs() < tol) && ((p.y - a.y).abs() < tol || (p.y - b.y).abs() < tol)) && (area2(&local).abs() / 2.0 - (b.x - a.x) * (b.y - a.y)).abs() < tol;
        if !square {
            return Err(SketchError::OpeningNotAlong);
        }
        let was = s.openings.iter().find(|o| (o.along - a.x).abs() < tol && (o.sill - a.y).abs() < tol && (o.width - (b.x - a.x)).abs() < tol && (o.height - (b.y - a.y)).abs() < tol);
        openings.push(bim_core::Opening { along: a.x, sill: a.y, width: b.x - a.x, height: b.y - a.y, framing: was.and_then(|o| o.framing) });
    }
    Ok(openings)
}

#[easy_ext::ext(SegmentExt)]
pub impl Segment {
    fn line(a: DVec2, b: DVec2) -> Self {
        Self { a, b, bulge: 0.0, curve: false }
    }

    /// The arc from `a` to `b` through `p`; a straight line where the three lie on one.
    fn through(a: DVec2, b: DVec2, p: DVec2) -> Self {
        let side = (b - a).perp_dot(p - a);
        if side.abs() < MEET * a.distance(b) {
            return Self::line(a, b);
        }
        // the angle the chord is seen under from `p` gives how far the arc turns
        let seen = (a - p).angle_to(b - p).abs();
        Self { a, b, bulge: ((PI - seen) / 2.0).tan() * -side.signum(), curve: false }
    }

    fn length(&self) -> f64 {
        arc_of(self.a, self.b, self.bulge).map_or(self.a.distance(self.b), |(_, radius, _, turn)| radius * turn.abs())
    }

    /// The point `t` of the way along it (0 its start, 1 its end).
    fn at(&self, t: f64) -> DVec2 {
        match arc_of(self.a, self.b, self.bulge) {
            Some((centre, radius, start, turn)) => centre + radius * DVec2::from_angle(start + turn * t),
            None => self.a.lerp(self.b, t),
        }
    }

    /// How far along it (0 to 1) its point nearest `p` lies.
    fn along(&self, p: DVec2) -> f64 {
        let Some((centre, _, start, turn)) = arc_of(self.a, self.b, self.bulge) else {
            let r = self.b - self.a;
            return ((p - self.a).dot(r) / r.length_squared().max(1e-300)).clamp(0.0, 1.0);
        };
        let q = p - centre;
        let angle = q.y.atan2(q.x);
        let t = if turn > 0.0 { (angle - start).rem_euclid(TAU) / turn } else { (start - angle).rem_euclid(TAU) / -turn };
        match t <= 1.0 {
            true => t,
            // past the arc: its nearer end
            false if p.distance(self.a) <= p.distance(self.b) => 0.0,
            false => 1.0,
        }
    }

    fn distance(&self, p: DVec2) -> f64 {
        self.at(self.along(p)).distance(p)
    }

    /// The stretch of it from `from` to `to` of the way along.
    fn part(&self, from: f64, to: f64) -> Self {
        let bulge = arc_of(self.a, self.b, self.bulge).map_or(0.0, |(.., turn)| (turn * (to - from) / 4.0).tan());
        Self { a: self.at(from), b: self.at(to), bulge, curve: self.curve }
    }

    /// Its points to draw it by: its ends for a straight line, chords along an arc.
    fn chords(&self) -> Vec<DVec2> {
        let mut points = arc_points(self.a, self.b, self.bulge);
        points.push(self.b);
        points
    }

    /// Where the line or the circle it lies on meets the one `other` lies on.
    fn carriers_meet(&self, other: &Segment) -> Vec<DVec2> {
        let circle = |s: &Segment| arc_of(s.a, s.b, s.bulge).map(|(centre, radius, ..)| (centre, radius));
        // a straight line through `a` along `r` against a circle
        let line_circle = |a: DVec2, r: DVec2, (centre, radius): (DVec2, f64)| -> Vec<DVec2> {
            let u = r.normalize_or_zero();
            let foot = a + u * (centre - a).dot(u);
            let off = foot.distance(centre);
            if off > radius + MEET {
                return Vec::new();
            }
            let half = (radius * radius - off * off).max(0.0).sqrt();
            vec![foot - u * half, foot + u * half]
        };
        match (circle(self), circle(other)) {
            (None, None) => {
                let (r, q) = (self.b - self.a, other.b - other.a);
                let denom = r.perp_dot(q);
                if denom.abs() < 1e-9 * r.length() * q.length() {
                    return Vec::new();
                }
                vec![self.a + r * ((other.a - self.a).perp_dot(q) / denom)]
            }
            (None, Some(c)) => line_circle(self.a, self.b - self.a, c),
            (Some(c), None) => line_circle(other.a, other.b - other.a, c),
            (Some((c1, r1)), Some((c2, r2))) => {
                let d = c1.distance(c2);
                if d < MEET || d > r1 + r2 + MEET || d < (r1 - r2).abs() - MEET {
                    return Vec::new();
                }
                let along = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
                let half = (r1 * r1 - along * along).max(0.0).sqrt();
                let u = (c2 - c1) / d;
                let foot = c1 + u * along;
                vec![foot + u.perp() * half, foot - u.perp() * half]
            }
        }
    }

    /// How far along it `other` crosses or touches it, between its ends.
    fn crossings(&self, other: &Segment) -> Vec<f64> {
        let length = self.length();
        self.carriers_meet(other)
            .into_iter()
            .filter(|p| self.distance(*p) <= MEET && other.distance(*p) <= MEET)
            .map(|p| self.along(p))
            .filter(|t| t * length > MEET && t * length < length - MEET)
            .collect()
    }
}

pub use crate::app::kinds::modeller::sketch::SketchTool;

pub use crate::app::kinds::modeller::sketch::SketchError;

pub use crate::app::kinds::modeller::sketch::Sketch;

#[easy_ext::ext(SketchOfExt)]
pub impl Sketch {
    /// The points of the sketch, each once: the ends of its lines.
    fn points(&self) -> Vec<DVec2> {
        let mut points: Vec<DVec2> = Vec::new();
        for p in self.segments.iter().flat_map(|s| [s.a, s.b]).chain(self.spline.iter().copied()) {
            if !points.iter().any(|q| q.distance(p) <= MEET) {
                points.push(p);
            }
        }
        points
    }

    /// The lines chosen, each moved from `base` to `target`.
    fn copy_at(&self, base: DVec2, target: DVec2) -> Vec<Segment> {
        let delta = target - base;
        self.chosen().into_iter().filter_map(|i| self.segments.get(i)).map(|s| Segment { a: s.a + delta, b: s.b + delta, bulge: s.bulge, curve: s.curve }).collect()
    }

    /// The lines a click would add now: from the points clicked to the cursor.
    fn preview(&self) -> Vec<Segment> {
        match (self.tool, self.first, self.second, self.cursor) {
            (SketchTool::Copy, Some(a), _, Some(b)) => self.copy_at(a, b),
            (SketchTool::Line, Some(a), _, Some(b)) | (SketchTool::Arc | SketchTool::Ellipse, Some(a), None, Some(b)) => vec![Segment::line(a, b)],
            (SketchTool::Rectangle, Some(a), _, Some(b)) => rectangle(a, b).to_vec(),
            (SketchTool::Path, _, _, Some(b)) => self.path.last().map(|a| vec![Segment::line(*a, b)]).unwrap_or_default(),
            (SketchTool::Circle, Some(a), _, Some(b)) if a.distance(b) > MEET => circle(a, b).to_vec(),
            (SketchTool::Arc, Some(a), Some(b), Some(p)) => vec![Segment::through(a, b, p)],
            (SketchTool::Spline, _, _, Some(b)) if !self.spline.is_empty() => {
                let mut through = self.spline.clone();
                through.push(b);
                spline_segments(&through, false)
            }
            (SketchTool::Ellipse, Some(a), Some(b), Some(p)) => ellipse(a, b, p),
            _ => Vec::new(),
        }
    }

    /// CL while the Line tool has a line under way: the line goes back to where the chain began, and
    /// the outline closes. False when no chain runs.
    fn close_chain(&mut self) -> bool {
        let (SketchTool::Line, Some(from)) = (self.tool, self.first) else { return false };
        // the chain's start is the end of a line that no other line shares
        let ends: Vec<DVec2> = self.segments.iter().flat_map(|s| [s.a, s.b]).collect();
        let Some(start) = ends.iter().copied().find(|e| e.distance(from) > MEET && ends.iter().filter(|o| o.distance(*e) <= MEET).count() == 1) else { return false };
        self.error = None;
        self.append_contour_edge(Segment::line(from, start));
        true
    }

    /// A click of the Line, the Rectangle or the Arc tool at `p`.
    fn append_contour_edge(&mut self, edge: Segment) {
        let meets_end = self.segments.iter().any(|s| s.a.distance(edge.b) <= MEET || s.b.distance(edge.b) <= MEET);
        self.segments.push(edge);
        self.first = Some(edge.b);
        self.second = None;
        if meets_end && loops(&self.segments).is_ok() {
            self.first = None;
            self.tool = SketchTool::Pick;
        }
    }

    fn place(&mut self, p: DVec2) {
        self.error = None;
        if self.tool == SketchTool::Path {
            if self.path.last().is_none_or(|last| last.distance(p) > MEET) {
                self.path.push(p);
            }
            return;
        }
        if self.tool == SketchTool::Spline {
            return self.place_spline(p);
        }
        match (self.tool, self.first, self.second) {
            (SketchTool::Copy, Some(a), _) if a.distance(p) > MEET => {
                let copies = self.copy_at(a, p);
                if !copies.is_empty() {
                    // the copies are what is selected now
                    let first = self.segments.len();
                    self.segments.extend(copies);
                    self.choose((first..self.segments.len()).collect());
                    self.tool = SketchTool::Pick;
                    self.first = None;
                }
            }
            (SketchTool::Copy, None, _) if self.picked.is_some() => self.first = Some(p),
            (SketchTool::Line, Some(a), _) if a.distance(p) > MEET => {
                self.append_contour_edge(Segment::line(a, p));
            }
            (SketchTool::Rectangle, Some(a), _) if (a.x - p.x).abs() > MEET && (a.y - p.y).abs() > MEET => {
                self.segments.extend(rectangle(a, p));
                self.first = None;
            }
            (SketchTool::Circle, Some(a), _) if a.distance(p) > MEET => {
                self.segments.extend(circle(a, p));
                self.first = None;
            }
            (SketchTool::Arc | SketchTool::Ellipse, Some(a), None) if a.distance(p) > MEET => self.second = Some(p),
            (SketchTool::Ellipse, Some(a), Some(b)) => {
                let made = ellipse(a, b, p);
                if !made.is_empty() {
                    self.segments.extend(made);
                    self.first = None;
                    self.second = None;
                }
            }
            (SketchTool::Arc, Some(a), Some(b)) => {
                self.append_contour_edge(Segment::through(a, b, p));
            }
            (SketchTool::Line | SketchTool::Rectangle | SketchTool::Circle | SketchTool::Arc | SketchTool::Ellipse, None, _) => self.first = Some(p),
            _ => {}
        }
    }

    /// A click of the Spline tool at `p`: one more point of the curve under way; a click on its
    /// first point, with two others before it, closes it.
    fn place_spline(&mut self, p: DVec2) {
        match self.spline.first().copied() {
            Some(first) if self.spline.len() >= 3 && first.distance(p) <= MEET => drop(self.end_spline(true)),
            _ if self.spline.last().is_some_and(|last| last.distance(p) <= MEET) => {}
            _ => self.spline.push(p),
        }
    }

    /// The spline under way ends: its curve through the points clicked joins the lines (a closed
    /// one runs round to its first point). False when none was under way.
    fn end_spline(&mut self, closed: bool) -> bool {
        let points = std::mem::take(&mut self.spline);
        if points.is_empty() {
            return false;
        }
        self.segments.extend(spline_segments(&points, closed && points.len() >= 3));
        self.picked = None;
        true
    }

    /// Takes straight line `line` over into the sketch (not twice). Where its carrier crosses
    /// that of a straight line already there near an end of both, the two end in that corner.
    fn take_over(&mut self, mut line: Segment) {
        self.error = None;
        let same = |s: &Segment| (s.a.distance(line.a) <= MEET && s.b.distance(line.b) <= MEET) || (s.a.distance(line.b) <= MEET && s.b.distance(line.a) <= MEET);
        if self.segments.iter().any(same) {
            return;
        }
        for mine in 0..2 {
            let end = if mine == 0 { line.a } else { line.b };
            // the nearest corner with another straight line
            let mut best: Option<(f64, usize, usize, DVec2)> = None;
            for (k, other) in self.segments.iter().enumerate().filter(|(_, s)| s.bulge == 0.0) {
                let (u, v) = (line.b - line.a, other.b - other.a);
                let det = u.perp_dot(v);
                if det.abs() < 1e-9 * u.length() * v.length() {
                    continue;
                }
                let corner = line.a + u * ((other.a - line.a).perp_dot(v) / det);
                for (theirs, their_end) in [other.a, other.b].into_iter().enumerate() {
                    let far = corner.distance(end).max(corner.distance(their_end));
                    if far <= CORNER && best.is_none_or(|(d, ..)| far < d) {
                        best = Some((far, k, theirs, corner));
                    }
                }
            }
            if let Some((_, k, theirs, corner)) = best {
                if mine == 0 { line.a = corner } else { line.b = corner }
                if theirs == 0 { self.segments[k].a = corner } else { self.segments[k].b = corner }
            }
        }
        if line.a.distance(line.b) > MEET {
            self.segments.push(line);
        }
    }
}

pub use crate::app::kinds::modeller::sketch::Face;
use crate::app::kinds::modeller::sketch::{ProfileDrag, ProfileMove};
#[easy_ext::ext(ProfileDragExt)]
pub impl ProfileDrag {
    fn apply(&self, segments: &mut Vec<Segment>, by: DVec2) {
        segments.clone_from(&self.before);
        for s in segments {
            for p in [&mut s.a, &mut s.b] {
                if self.targets.iter().chain(&self.with).any(|a| a.distance(*p) <= MEET) {
                    *p += by;
                }
            }
        }
    }

    /// Where the points selected by themselves are once moved `by`.
    fn corners_at(&self, by: DVec2) -> Vec<DVec2> {
        self.corners.iter().map(|p| *p + by).collect()
    }
}
#[easy_ext::ext(ProfileMoveExt)]
pub impl Sketch {
    fn begin_point_move(&mut self) {
        if self.tool != SketchTool::Pick || self.moving.is_some() { return; }
        let chosen = self.chosen();
        let targets = match (self.vertex, chosen.last().and_then(|k|self.segments.get(*k))) {
            (Some(p), _) => [p,p],
            (_,Some(s)) => [s.a,s.b],
            _ => match self.corners.first() {
                Some(p) => [*p, *p],
                None => return,
            },
        };
        // a selection of several lines goes as a whole: the ends of every one of them
        let with = self.marked();
        let mut m = super::point_move::PointMove::default();
        m.origin = self.cursor;
        let drag = ProfileDrag { before: self.segments.clone(), targets, with, corners: self.corners.clone() };
        self.moving = Some(ProfileMove { motion: m, drag });
    }

    /// Whether line `i` is an arc with a grip in its middle (a side of a circle or an ellipse is
    /// not: that is one curve).
    fn bends(&self, i: usize) -> bool {
        self.tool == SketchTool::Pick && self.segments.get(i).is_some_and(|s| s.bulge != 0.0 && !s.curve)
    }

    /// The grip of line `i` taken: a straight side of a wall's profile moves, an arc bends.
    fn grab_edge(&mut self, i: usize) {
        let side = self.face.is_some() && self.tool == SketchTool::Pick && self.segments.get(i).is_some_and(|s| s.bulge == 0.0);
        if !side && !self.bends(i) {
            return;
        }
        let s = self.segments[i];
        self.vertex = None;
        self.corners.clear();
        self.choose(vec![i]);
        self.held = Some(ProfileDrag { before: self.segments.clone(), targets: [s.a, s.b], with: Vec::new(), corners: Vec::new() });
    }

    fn drag_grip(&mut self, p: DVec2) {
        let Some(drag) = &self.held else { return };
        let [a, b] = drag.targets;
        // an arc: its ends stay, its middle comes as far from the line between them as the pointer
        if let Some(i) = self.picked.filter(|i| self.vertex.is_none() && drag.before.get(*i).is_some_and(|s| s.bulge != 0.0)) {
            let chord = b - a;
            let rise = ((p - (a + b) / 2.0).dot(chord.normalize_or_zero().perp()) / ROUND).round() * ROUND;
            if let Some(s) = self.segments.get_mut(i).filter(|_| chord.length() > MEET) {
                s.bulge = -2.0 * rise / chord.length();
            }
            self.cursor = Some(p);
            self.error = None;
            return;
        }
        let by = if self.vertex.is_some() {
            self.vertex = Some(p);
            p - a
        } else {
            // In perspective the screen midpoint can project anywhere along the line.
            // Only the displacement perpendicular to the original edge matters.
            let normal = (b - a).normalize_or_zero().perp();
            normal * (((p - a).dot(normal) / ROUND).round() * ROUND)
        };
        drag.apply(&mut self.segments, by);
        self.corners = drag.corners_at(by);
        self.cursor = Some(p);
        self.error = None;
    }

    fn preview_move(&mut self) -> bool {
        let Some(m) = &self.moving else {return false;};
        let delta = m.motion.delta();
        let d = delta.unwrap_or_default();
        let by = if let Some(face) = self.face {
            use super::edit::Axis;
            let along = match m.motion.axis {
                Some(Axis::X) if face.along.x.abs() > 1e-10 => d.x / face.along.x,
                Some(Axis::Y) if face.along.y.abs() > 1e-10 => d.y / face.along.y,
                Some(Axis::X | Axis::Y) => 0.,
                _ => d.dot(face.along),
            };
            DVec2::new(along,d.z)
        } else {d.truncate()};
        m.drag.apply(&mut self.segments, by);
        self.corners = m.drag.corners_at(by);
        if self.vertex.is_some() { self.vertex = Some(m.drag.targets[0]+by); }
        self.error = None;
        delta.is_some() && (d == DVec3::ZERO || by.length_squared()>1e-20)
    }

    fn confirm_move(&mut self) -> bool {
        if self.moving.is_none() { return false; }
        if self.preview_move() { self.moving=None; }
        true
    }

}

/// A closed loop of a sketch: its corners in order, each with the bulge of the edge that leaves it.
pub type Loop = Vec<(DVec2, f64)>;

/// The closed loops the lines make. Every point must be the end of two lines.
pub fn loops(segments: &[Segment]) -> Result<Vec<Loop>, SketchError> {
    let segments: Vec<Segment> = segments.iter().copied().filter(|s| s.length() > MEET).collect();
    if segments.is_empty() {
        return Err(SketchError::Empty);
    }
    // the points, and for each line the two it runs between
    let mut points: Vec<DVec2> = Vec::new();
    let mut node = |p: DVec2| match points.iter().position(|q| q.distance(p) <= MEET) {
        Some(i) => i,
        None => {
            points.push(p);
            points.len() - 1
        }
    };
    let ends: Vec<[usize; 2]> = segments.iter().map(|s| [node(s.a), node(s.b)]).collect();
    let degree = |n: usize| ends.iter().flatten().filter(|&&e| e == n).count();
    if (0..points.len()).any(|n| degree(n) > 2) {
        return Err(SketchError::Branch);
    }
    if (0..points.len()).any(|n| degree(n) < 2) {
        return Err(SketchError::Gap);
    }
    // every point has two lines: walk each loop from a line not yet walked, round to its start
    let mut used = vec![false; segments.len()];
    let mut out = Vec::new();
    while let Some(first) = used.iter().position(|u| !u) {
        used[first] = true;
        let start = ends[first][0];
        let mut ring: Loop = vec![(points[start], segments[first].bulge)];
        let mut at = ends[first][1];
        while at != start {
            let Some(next) = (0..segments.len()).find(|&k| !used[k] && ends[k].contains(&at)) else { return Err(SketchError::Gap) };
            used[next] = true;
            // walked from its end to its start, a line bows the other way
            let forward = ends[next][0] == at;
            ring.push((points[at], if forward { segments[next].bulge } else { -segments[next].bulge }));
            at = ends[next][if forward { 1 } else { 0 }];
        }
        out.push(ring);
    }
    Ok(out)
}

/// How thick a face drawn free is until it is pushed up (metres).
const FACE: f64 = 0.01;

/// The corners of a ring of points and the bulge of each edge, with every run of chords of one
/// circle as the arc it was: at least three chords as long as each other that turn equally far, no
/// further than an arc is cut up. An arc of more than half a circle comes back in two.
pub(crate) fn with_arcs(ring: &[DVec2]) -> (Vec<DVec2>, Vec<f64>) {
    let n = ring.len();
    let edge = |i: usize| ring[(i + 1) % n] - ring[i % n];
    // how far the ring turns at point `i`, when its two edges are chords of one circle
    let turn = |i: usize| -> Option<f64> {
        let (a, b) = (edge(i + n - 1), edge(i));
        let turn = a.angle_to(b);
        ((a.length() - b.length()).abs() < 1e-5 && (1e-3..=0.2).contains(&turn.abs())).then_some(turn)
    };
    if n < 4 {
        return (ring.to_vec(), vec![0.0; n]);
    }
    let same = |a: Option<f64>, b: Option<f64>| a.zip(b).is_some_and(|(a, b)| (a - b).abs() < 1e-3);
    // begin at a corner, so no arc runs over the start
    let first = (0..n).find(|&i| turn(i).is_none()).unwrap_or(0);
    let (mut corners, mut bulges) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < n {
        let at = first + i;
        let step = turn((at + 1) % n);
        let mut chords = 1;
        while let Some(t) = step {
            if i + chords >= n || !same(step, turn((at + chords) % n)) || t.abs() * (chords + 1) as f64 > PI + 1e-3 {
                break;
            }
            chords += 1;
        }
        corners.push(ring[at % n]);
        match step.filter(|_| chords >= 3) {
            Some(t) => {
                bulges.push((t * chords as f64 / 4.0).tan());
                i += chords;
            }
            None => {
                bulges.push(0.0);
                i += 1;
            }
        }
    }
    (corners, bulges)
}

/// The corners and the bulges of a loop apart.
/// The name of the driving zone that is number `n` (from 0): Zone A, Zone B, ... Zone Z, Zone AA.
fn zone_name(n: usize) -> String {
    let mut letters = Vec::new();
    let mut rest = n + 1;
    while rest > 0 {
        rest -= 1;
        letters.push((b'A' + (rest % 26) as u8) as char);
        rest /= 26;
    }
    format!("Zone {}", letters.iter().rev().collect::<String>())
}

fn apart(ring: &Loop) -> (Vec<DVec2>, Vec<f64>) {
    ring.iter().copied().unzip()
}

/// Twice the area inside a ring of points, whichever way it runs.
pub fn area2(ring: &[DVec2]) -> f64 {
    let n = ring.len();
    (0..n).map(|k| ring[k].perp_dot(ring[(k + 1) % n])).sum::<f64>().abs()
}

/// The lines with the stretch of line `index` under point `at` taken away: between the two
/// nearest places where other lines cross or touch it, or the whole line where none does. A line
/// that is a piece of a curve (see [`Segment::curve`]) is trimmed with the pieces it joins: the
/// stretch of the whole curve between two crossings goes.
pub fn trimmed(segments: &[Segment], index: usize, at: DVec2) -> Vec<Segment> {
    let Some(&s) = segments.get(index) else { return segments.to_vec() };
    if s.curve {
        return trimmed_curve(segments, index, at);
    }
    let t0 = s.along(at);
    let cuts: Vec<f64> = segments.iter().enumerate().filter(|(k, _)| *k != index).flat_map(|(_, o)| s.crossings(o)).collect();
    let from = cuts.iter().copied().filter(|t| *t <= t0).fold(0.0, f64::max);
    let to = cuts.iter().copied().filter(|t| *t >= t0).fold(1.0, f64::min);
    let mut left = Vec::new();
    if from > 0.0 {
        left.push(s.part(0.0, from));
    }
    if to < 1.0 {
        left.push(s.part(to, 1.0));
    }
    let mut out = segments.to_vec();
    out.splice(index..=index, left);
    out
}

/// The pieces of the curve that piece `index` belongs to, in order along it and each the way it
/// is walked (true: from its end to its start), and whether the curve runs round to where it
/// began. Pieces join where two of them, and no other line, end in one point.
fn curve_pieces(segments: &[Segment], index: usize) -> (Vec<(usize, bool)>, bool) {
    // the piece that runs on from point `end` of the one walked last, not walked yet
    let next = |end: DVec2, walked: &[(usize, bool)]| -> Option<(usize, bool)> {
        let touching = segments.iter().flat_map(|s| [s.a, s.b]).filter(|p| p.distance(end) <= MEET).count();
        if touching != 2 {
            return None;
        }
        segments.iter().enumerate().filter(|(k, s)| s.curve && !walked.iter().any(|(w, _)| w == k)).find_map(|(k, s)| {
            if s.a.distance(end) <= MEET {
                Some((k, false))
            } else if s.b.distance(end) <= MEET {
                Some((k, true))
            } else {
                None
            }
        })
    };
    let walked_end = |&(k, reversed): &(usize, bool)| if reversed { segments[k].a } else { segments[k].b };
    let walked_start = |&(k, reversed): &(usize, bool)| if reversed { segments[k].b } else { segments[k].a };
    let mut chain = vec![(index, false)];
    while let Some(piece) = next(walked_end(chain.last().unwrap()), &chain) {
        chain.push(piece);
    }
    // round to where it began: the last piece ends in the first one's start
    let closed = chain.len() > 1 && walked_end(chain.last().unwrap()).distance(walked_start(&chain[0])) <= MEET;
    if !closed {
        // walk the other way too, and put what is found before the piece
        let mut before: Vec<(usize, bool)> = Vec::new();
        let mut seen = chain.clone();
        let mut at = walked_start(&chain[0]);
        while let Some((k, reversed)) = next(at, &seen) {
            // found by its end at `at`, so it is walked the other way round to come to it
            let piece = (k, !reversed);
            seen.push(piece);
            before.push(piece);
            at = walked_start(&piece);
        }
        before.reverse();
        before.extend(chain);
        chain = before;
    }
    (chain, closed)
}

/// [`trimmed`] for a piece of a curve: the stretch of the whole curve under `at`, between the
/// nearest places where other lines cross or touch it, or its ends.
fn trimmed_curve(segments: &[Segment], index: usize, at: DVec2) -> Vec<Segment> {
    let (chain, closed) = curve_pieces(segments, index);
    let n = chain.len();
    let walked = |&(k, reversed): &(usize, bool)| {
        let s = segments[k];
        if reversed { Segment { a: s.b, b: s.a, bulge: -s.bulge, ..s } } else { s }
    };
    let others: Vec<Segment> = segments.iter().enumerate().filter(|(o, _)| chain.iter().all(|(c, _)| c != o)).map(|(_, s)| *s).collect();
    // where along the curve (a piece is one long, from its start to its end) other lines meet it
    let mut cuts: Vec<f64> = Vec::new();
    for (j, piece) in chain.iter().enumerate() {
        let walking = walked(piece);
        cuts.extend(others.iter().flat_map(|o| walking.crossings(o)).map(|t| j as f64 + t));
        // a line that ends where two pieces join
        if (j > 0 || closed) && others.iter().any(|o| o.distance(walking.a) <= MEET) {
            cuts.push(j as f64);
        }
    }
    let first = chain.iter().position(|(k, _)| *k == index).unwrap_or(0);
    let on = walked(&chain[first]);
    let t = on.along(at);
    let here = first as f64 + t;
    let (from, to) = if closed {
        let nearest_before = cuts.iter().copied().filter(|c| *c <= here).fold(f64::NEG_INFINITY, f64::max);
        let nearest_after = cuts.iter().copied().filter(|c| *c >= here).fold(f64::INFINITY, f64::min);
        let lowest = cuts.iter().copied().fold(f64::INFINITY, f64::min);
        let highest = cuts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if cuts.is_empty() {
            // nothing crosses it: the whole curve goes
            (0.0, n as f64)
        } else {
            (if nearest_before.is_finite() { nearest_before } else { highest - n as f64 }, if nearest_after.is_finite() { nearest_after } else { lowest + n as f64 })
        }
    } else {
        (cuts.iter().copied().filter(|c| *c <= here).fold(0.0, f64::max), cuts.iter().copied().filter(|c| *c >= here).fold(n as f64, f64::min))
    };
    // what is kept of the curve, from its start and to its end, or on the way round
    let kept: Vec<(f64, f64)> = if closed { vec![(to, from + n as f64)] } else { vec![(0.0, from), (to, n as f64)] };
    let wraps = if closed { 2 } else { 1 };
    let mut pieces: Vec<(usize, Segment)> = Vec::new();
    for (lo, hi) in kept {
        for wrap in 0..wraps {
            for (j, piece) in chain.iter().enumerate() {
                let base = (j + wrap * n) as f64;
                let (u, v) = ((lo - base).max(0.0), (hi - base).min(1.0));
                let walking = walked(piece);
                if v - u > 1e-9 && walking.length() * (v - u) > MEET {
                    // as the piece was drawn: the part of it walked from u to v is, drawn the other way, from 1 - v to 1 - u
                    let part = if piece.1 { segments[piece.0].part(1.0 - v, 1.0 - u) } else { segments[piece.0].part(u, v) };
                    pieces.push((piece.0, part));
                }
            }
        }
    }
    let mut out = Vec::with_capacity(segments.len());
    for (k, s) in segments.iter().enumerate() {
        if chain.iter().any(|(c, _)| *c == k) {
            out.extend(pieces.iter().filter(|(p, _)| *p == k).map(|(_, part)| *part));
        } else {
            out.push(*s);
        }
    }
    out
}

/// The circle about `centre` through `on`, as four quarter arcs that run round anticlockwise.
fn circle(centre: DVec2, on: DVec2) -> [Segment; 4] {
    let r = on - centre;
    let at = |k: usize| centre + DVec2::from_angle(k as f64 * PI / 2.0).rotate(r);
    // a quarter turn: the tangent of a quarter of it; it bows to the right of its way
    let bulge = (PI / 8.0).tan();
    [0, 1, 2, 3].map(|k| Segment { a: at(k), b: at(k + 1), bulge, curve: true })
}

/// The ellipse about `centre` with one half axis from there to `axis_end` and the other as far as `p`
/// lies from that axis, as arcs that run round anticlockwise. The kernel knows lines and circular
/// arcs only, so an ellipse is the sixteen arcs through points of it (each through three), which
/// lie within a thousandth of it. Nothing when an axis has no length.
fn ellipse(centre: DVec2, axis_end: DVec2, p: DVec2) -> Vec<Segment> {
    let u = axis_end - centre;
    let Some(along) = u.try_normalize() else { return Vec::new() };
    let minor = (p - centre).dot(along.perp()).abs();
    if u.length() <= MEET || minor <= MEET {
        return Vec::new();
    }
    const ARCS: usize = 16;
    let at = |k: f64| {
        let t = k * TAU / ARCS as f64;
        centre + u * t.cos() + along.perp() * (minor * t.sin())
    };
    (0..ARCS).map(|k| Segment { curve: true, ..Segment::through(at(k as f64), at(k as f64 + 1.0), at(k as f64 + 0.5)) }).collect()
}

/// The curve through `points` as short straight lines, each point one of the ends: smooth through
/// them, and running on to the first point again where `closed`. Two points are one line.
pub fn spline_segments(points: &[DVec2], closed: bool) -> Vec<Segment> {
    bim_core::curve::through(points, closed).windows(2).map(|w| Segment { curve: true, ..Segment::line(w[0], w[1]) }).collect()
}

/// How far the end of a line taken over may lie from the corner it is made to end in (metres):
/// the sides of two walls that meet end short of their corner or run past it by a wall's
/// thickness.
const CORNER: f64 = 1.0;

/// Whether two outlines, both the same way round, lie on either side of an edge they share.
fn beside(one: &[DVec2], other: &[DVec2]) -> bool {
    let edges = |ring: &[DVec2]| -> Vec<(DVec2, DVec2)> { (0..ring.len()).map(|k| (ring[k], ring[(k + 1) % ring.len()])).collect() };
    let others = edges(other);
    edges(one).into_iter().any(|(a, b)| {
        let Some(way) = (b - a).try_normalize() else { return false };
        others.iter().any(|(c, d)| {
            let (s, t) = ((*c - a).dot(way), (*d - a).dot(way));
            // (the shared edge runs the other way in the one beside it)
            way.perp_dot(*c - a).abs() <= MEET && way.perp_dot(*d - a).abs() <= MEET && t < s && s.min(a.distance(b)) - t.max(0.0) > MEET
        })
    })
}

/// Whether `line` runs between `a` and `b`, either way.
fn same_line(a: DVec2, b: DVec2, line: &Segment) -> bool {
    (line.a.distance(a) <= MEET && line.b.distance(b) <= MEET) || (line.a.distance(b) <= MEET && line.b.distance(a) <= MEET)
}

/// The four sides of the rectangle between corners `a` and `b`.
pub fn rectangle(a: DVec2, b: DVec2) -> [Segment; 4] {
    let (c, d) = (DVec2::new(b.x, a.y), DVec2::new(a.x, b.y));
    [Segment::line(a, c), Segment::line(c, b), Segment::line(b, d), Segment::line(d, a)]
}

#[easy_ext::ext(SketchExt)]
pub impl App {
    /// Whether `id` is a floor, roof, zone or system whose outline Tab opens as a sketch.
    fn sketchable(&self, id: ElementId) -> bool {
        self.modeller.model.get(id).is_some_and(|e| match &e.shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => true,
            // a floor or a ceiling made as a system is laid in its outline
            // a framed wall is sketched in its own face
            Shape::System(s) => s.system_type.is_some(),
            _ => false,
        })
    }

    /// Whether `id` has an outline in a plane that Tab and "Edit sketch" open as a sketch: a floor,
    /// a roof, a zone, a system, and a wall, which has its outline and its openings in its own
    /// face.
    fn outlined(&self, id: ElementId) -> bool {
        self.sketchable(id) || self.modeller.model.get(id).is_some_and(|e| matches!(e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })))
    }

    fn selected_floor_id(&self) -> Option<u64> {
        if !self.modeller.in_modeller || !self.annotates || self.plane_picking { return None; }
        let [crate::selection::Pickable::Element(shown)] = self.sel.items()[..] else { return None };
        let scene = self.model.as_ref()?;
        let key = scene.element_key(shown);
        if self.models.get(key.model as usize).is_some_and(|entry| Some(entry.model.id) == self.modeller.shown) {
            return None;
        }
        crate::file_floor::Floor::read(scene, shown).map(|_| shown)
    }

    fn has_sketch_selection(&self) -> bool {
        matches!(self.selected_modelled()[..], [id] if self.outlined(id)) || self.selected_floor_id().is_some()
    }

    /// Edit sketch: the one element selected opens as a sketch, when it has an outline.
    fn edit_sketch_of_selected(&mut self) {
        if self.modeller.sketch.is_some() || self.modeller.edit.is_some() {
            return;
        }
        if let [id] = self.selected_modelled()[..] {
            if self.outlined(id) {
                self.open_sketch(id);
            }
        } else if let Some(shown) = self.selected_floor_id() {
            self.open_floor_sketch(shown);
        }
    }

    fn open_floor_sketch(&mut self, shown: u64) {
        let Some((_, source)) = self.file_floor_source(shown) else {
            self.status = crate::app::Status::Error(crate::app::generated_language().text(
                "Geen gesloten vlakprofiel gevonden. Het origineel blijft ongewijzigd.",
                "Could not recover a closed surface profile. The source remains unchanged."
            ).into());
            return;
        };
        self.drop_grab();
        self.open_profile(None, Some(shown), source.shape, source.surface);
    }

    /// Opens the sketch of floor `element`: its outline and its openings as lines.
    fn open_sketch(&mut self, element: ElementId) {
        self.drop_grab();
        let Some(shape) = self.modeller.model.get(element).map(|e| e.shape_in_project(&self.modeller.model.grid)) else { return };
        // (the planes of a slab that falls to drains follow its outline: that alone is drawn)
        let surface = self.modeller.model.get(element).and_then(|e| e.surface.clone()).filter(|s| s.falls.is_none());
        self.open_profile(Some(element), None, shape, surface);
    }

    fn open_profile(&mut self, element: Option<ElementId>, shown: Option<u64>, shape: Shape, data: Option<Box<bim_core::surface::Surface>>) {
        let meta = match &shape {
            Shape::Planar(p) if !element.and_then(|id| self.modeller.model.get(id)).is_some_and(|e| e.zone.is_some()) => match &p.form {
                PlanarForm::Slab { role, .. } => Some((*role, p.total_thickness())),
                _ => None,
            },
            _ => None,
        };
        let mut face = None;
        let mut rise = None;
        let mut curved_holes: Vec<(Vec<DVec2>, Vec<f64>)> = Vec::new();
        let (outline, holes, top, bulges) = match shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, openings, .. }) => {
                let Some(dir) = (end - start).try_normalize() else { return };
                let size = DVec2::new(start.distance(end), height);
                face = Some(Face { origin: start.extend(base), along: dir.extend(0.0) });
                let Some(host) = element.and_then(|id| self.modeller.model.get(id)) else { return };
                let expand = |ring: &Vec<DVec2>| ring.iter().map(|p| *p * size).collect::<Vec<_>>();
                // an arc of the wall is one line of the sketch again
                let mut rings: Vec<(Vec<DVec2>, Vec<f64>)> = if host.wall_curves.is_empty() {
                    host.wall_profile.iter().map(|ring| with_arcs(&expand(ring))).collect()
                } else {
                    host.wall_curves.iter().map(|ring| bim_core::element::WallCorner::drawn(ring, size)).collect()
                };
                let (outline, bulges) = if rings.is_empty() {
                    (vec![DVec2::ZERO, DVec2::X * size.x, size, DVec2::Y * size.y], Vec::new())
                } else {
                    rings.remove(0)
                };
                curved_holes = rings;
                let mut holes: Vec<Vec<DVec2>> = Vec::new();
                for o in openings {
                    let a = DVec2::new(o.along, o.sill);
                    let b = a + DVec2::new(o.width, o.height);
                    holes.push(vec![a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)]);
                }
                (outline, holes, base, bulges)
            }
            // a framed wall: its outline in its face, and its openings as rectangles
            Shape::System(s) if !s.lies() => {
                let Some(dir) = (s.end - s.start).try_normalize() else { return };
                let p = DVec2::new;
                let length = (s.end - s.start).length();
                let outline = if s.outline.len() >= 3 { s.outline.clone() } else { vec![p(0.0, 0.0), p(length, 0.0), p(length, s.height), p(0.0, s.height)] };
                let holes = s.openings.iter().map(|o| vec![p(o.along, o.sill), p(o.along + o.width, o.sill), p(o.along + o.width, o.sill + o.height), p(o.along, o.sill + o.height)]).collect();
                face = Some(Face { origin: s.start.extend(s.base), along: dir.extend(0.0) });
                let (outline, bulges) = with_arcs(&outline);
                (outline, holes, s.base, bulges)
            }
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, top, bulges, slope, .. }, .. }) => {
                if let Some(s) = slope.filter(|_| outline.len() >= 3) {
                    let n = outline.len();
                    let a = outline[s.edge % n];
                    let along = (outline[(s.edge + 1) % n] - a).normalize_or_zero();
                    let winding = (0..n).map(|i| outline[i].perp_dot(outline[(i + 1) % n])).sum::<f64>().signum();
                    rise = Some((a, along.perp() * (winding * s.angle.tan())));
                }
                (outline, holes, top, bulges)
            }
            // a floor made as a system: its outline, and its openings (but the drilled ones) as
            // rectangles along its line
            Shape::System(s) if s.lies() => match super::slab_handles::lying_outline(&s) {
                Some(outline) => {
                    let dir = (s.end - s.start).try_normalize().unwrap_or(DVec2::X);
                    let at = |u: f64, v: f64| s.start + dir * u + dir.perp() * v;
                    let holes = s.openings.iter().filter(|o| !o.framing.is_some_and(|f| f.round)).map(|o| vec![at(o.along, o.sill), at(o.along + o.width, o.sill), at(o.along + o.width, o.sill + o.height), at(o.along, o.sill + o.height)]).collect();
                    if s.slopes() {
                        rise = Some((s.start, dir.perp() * s.pitch.tan()));
                    }
                    let (outline, bulges) = with_arcs(&outline);
                    (outline, holes, s.base, bulges)
                }
                None => return,
            },
            _ => return,
        };
        let n = outline.len();
        let mut segments: Vec<Segment> = (0..n).map(|i| Segment { a: outline[i], b: outline[(i + 1) % n], bulge: bulges.get(i).copied().unwrap_or(0.0), curve: false }).collect();
        // an opening is kept in chords: those of an arc are one line again
        curved_holes.extend(holes.iter().map(|hole| if element.is_some() { with_arcs(hole) } else { (hole.clone(), Vec::new()) }));
        for (hole, bows) in &curved_holes {
            let n = hole.len();
            segments.extend((0..n).map(|i| Segment { a: hole[i], b: hole[(i + 1) % n], bulge: bows.get(i).copied().unwrap_or(0.0), curve: false }));
        }
        self.select_tool();
        self.modeller.refusal = None;
        self.measure.tool = None;
        let file = shown.zip(self.model.as_ref()).map(|(shown, scene)| crate::app::kinds::modeller::sketch::FileSketch {
            shown, scene: scene.id, original: segments.clone(),
        });
        let surface = meta.map(|(role, thickness)| surfaces::open(role, thickness, &segments, top, rise, data.as_deref()));
        if let Some(page) = surface.as_ref().map(|s| &s.pages[0]) {
            if page.grade.gradient != DVec2::ZERO && rise.is_none() {
                rise = Some((page.origin, page.grade.gradient));
            }
        }
        self.modeller.sketch = Some(Sketch { surface, file, vertex: None, corners: Vec::new(), moving: None, rise, element, new: None, stair: false, zone: false, body: false, bars: None, path: Vec::new(), slopes: Vec::new(), top, segments, tool: SketchTool::Pick, first: None, second: None, cursor: None, picked: None, selection: Vec::new(), tracing: None, held: None, error: None, pending: None, spline: Vec::new(), face });
        // the element is left out of the view while its lines are drawn
        self.update_units();
    }

    /// A tool of the Modeller is chosen (from the ribbon or by its keys): as
    /// [`App::set_model_tool`], and the Slab tool opens the sketch of a new floor.
    fn start_model_tool(&mut self, tool: Option<(super::ModelTool, &'static str)>) {
        self.set_model_tool(tool);
        if let Some((super::ModelTool::Slab, name)) = self.modeller.tool {
            self.open_new_sketch(name);
        }
    }

    /// Opens an empty sketch for a new floor named `name`, with the Line tool on. The Slab tool
    /// stays on beside it: its strip gives the floor's type, thickness and height.
    fn open_new_sketch(&mut self, name: &'static str) {
        let (z, storey, level) = self.work_plane();
        let top = super::slab_top(z, storey, &self.modeller.placement.of(super::ModelTool::Slab));
        self.modeller.sketch = Some(Sketch { surface: None, file: None, vertex: None, corners: Vec::new(), moving: None, rise: None, element: None, new: Some((name, level)), stair: false, zone: false, body: false, bars: None, path: Vec::new(), slopes: Vec::new(), top, segments: Vec::new(), tool: SketchTool::Line, first: None, second: None, cursor: None, picked: None, selection: Vec::new(), tracing: None, held: None, error: None, pending: None, spline: Vec::new(), face: None });
    }

    /// The Stair tool's Sketch: opens an empty sketch for a new stair, with the Line tool on, or
    /// closes the one that is open. The Stair tool stays on beside it: its strip gives the
    /// stair's width, height and steps.
    fn toggle_stair_sketch(&mut self) {
        let Some((super::ModelTool::Stair, name)) = self.modeller.tool else { return };
        if self.modeller.sketch.take().is_some() {
            return;
        }
        let (z, _, level) = self.work_plane();
        let top = z + self.modeller.placement.of(super::ModelTool::Stair).offset;
        self.modeller.points.clear();
        self.modeller.sketch = Some(Sketch { surface: None, file: None, vertex: None, corners: Vec::new(), moving: None, rise: None, element: None, new: Some((name, level)), stair: true, zone: false, body: false, bars: None, path: Vec::new(), slopes: Vec::new(), top, segments: Vec::new(), tool: SketchTool::Line, first: None, second: None, cursor: None, picked: None, selection: Vec::new(), tracing: None, held: None, error: None, pending: None, spline: Vec::new(), face: None });
    }

    /// The sketch of a new floor or stair leaves, and its tool with it.
    fn leave_sketch(&mut self) {
        if self.modeller.sketch.take().is_some_and(|s| s.new.is_some()) && self.modeller.tool.is_some_and(|(t, _)| matches!(t, super::ModelTool::Slab | super::ModelTool::Stair)) {
            self.modeller.tool = None;
        }
        self.modeller.refusal = None;
        // an element whose sketch it was shows again
        self.update_units();
    }

    /// The straight line of the model under viewport point (x, y), to take over into the sketch:
    /// a side of a wall, an edge of a floor, the axis of a beam or a grid line; the nearest on the
    /// screen within reach.
    fn traceable_under(&self, x: f32, y: f32, width: f32, height: f32) -> Option<Segment> {
        let sketch = self.modeller.sketch.as_ref()?;
        let at = self.plane_point(x, y, width, height, sketch.top)?.truncate();
        let grid = self.modeller.model.grid;
        let mut lines: Vec<Segment> = Vec::new();
        // a click on a wall itself takes its face on the side clicked, whatever else lies there
        // (a grid line along its middle, the other face a pixel off): the wall nearest its middle
        let on_wall = self.modeller.model.iter().filter(|e| Some(e.id) != sketch.element).filter_map(|e| {
            let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = e.shape_in_project(&grid) else { return None };
            let (along, length) = ((end - start).try_normalize()?, (end - start).length());
            let half = p.total_thickness() / 2.0;
            let (t, off) = ((at - start).dot(along), (at - start).dot(along.perp()));
            (t >= 0.0 && t <= length && off.abs() <= half && half > 0.0).then(|| {
                let side = along.perp() * if off >= 0.0 { half } else { -half };
                (Segment::line(start + side, end + side), off.abs() / half)
            })
        });
        if let Some((face, _)) = on_wall.min_by(|a, b| a.1.total_cmp(&b.1)) {
            return Some(face);
        }
        for e in self.modeller.model.iter().filter(|e| Some(e.id) != sketch.element) {
            match e.shape_in_project(&grid) {
                Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => {
                    let Some(along) = (end - start).try_normalize() else { continue };
                    let side = along.perp() * (p.total_thickness() / 2.0);
                    lines.extend([Segment::line(start + side, end + side), Segment::line(start - side, end - side)]);
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) => {
                    let n = outline.len();
                    lines.extend((0..n).filter(|&i| bulges.get(i).copied().unwrap_or(0.0) == 0.0).map(|i| Segment::line(outline[i], outline[(i + 1) % n])));
                    for hole in &holes {
                        lines.extend((0..hole.len()).map(|i| Segment::line(hole[i], hole[(i + 1) % hole.len()])));
                    }
                }
                Shape::Linear(l) if (l.end - l.start).truncate().length() > MEET => lines.push(Segment::line(l.start.truncate(), l.end.truncate())),
                Shape::System(s) if !s.lies() => lines.push(Segment::line(s.start, s.end)),
                _ => {}
            }
        }
        lines.extend(self.modeller.model.grids().iter().map(|g| Segment { a: g.start, b: g.end, bulge: -2.0 * g.rise / g.start.distance(g.end).max(1e-9), curve: false }));
        let reach = |s: &Segment| {
            let (sx, sy) = self.on_screen(s.at(s.along(at)).extend(sketch.top), width, height)?;
            Some((sx - x).hypot(sy - y)).filter(|d| *d <= REACH)
        };
        lines.into_iter().filter(|s| s.length() > MEET).filter_map(|s| reach(&s).map(|d| (s, d))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(s, _)| s)
    }

    /// Where the cursor's ray at viewport point (x, y) meets the sketch's plane, as a point of
    /// the sketch: none where the view looks along the plane.
    fn sketch_plane_point(&self, x: f32, y: f32, width: f32, height: f32) -> Option<DVec2> {
        let sketch = self.modeller.sketch.as_ref()?;
        let (origin, normal) = if let Some(f) = sketch.face {
            (f.origin, f.along.cross(DVec3::Z))
        } else if let Some((a, gradient)) = sketch.rise {
            (a.extend(sketch.top), (-gradient).extend(1.0))
        } else {
            return self.plane_point(x, y, width, height, sketch.top).map(|p| p.truncate());
        };
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(glam::Vec3::new(nx, ny, 0.0)).as_dvec3();
        let b = inv.project_point3(glam::Vec3::new(nx, ny, 0.5)).as_dvec3();
        let d = b - a;
        if d.dot(normal).abs() < 1e-9 * d.length() {
            return None;
        }
        let t = (origin - a).dot(normal) / d.dot(normal);
        let hit = a + d * t;
        (t >= 0.0).then(|| match sketch.face {
            Some(f) => DVec2::new((hit - origin).dot(f.along), hit.z - origin.z),
            None => hit.truncate(),
        })
    }

    /// What stands and lies in the face of the wall whose profile is open: the corners near it (as
    /// points of the sketch), and the lines plumb and level that a point lands on, each with the
    /// place it is at and the stretch it runs over. The grid lines that cross the face, the levels,
    /// and the edges of what stands within [`BESIDE`] of it.
    fn face_guides(&self, face: Face, except: ElementId) -> FaceGuides {
        let snaps = self.modeller.snaps;
        let (origin, along) = (face.origin.truncate(), face.along.truncate());
        let mut guides = FaceGuides::default();
        const ALL: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);
        if snaps.grid {
            for course in self.shown_grid_courses() {
                let points = course.points();
                for w in points.windows(2) {
                    let (a, r) = (w[0], w[1] - w[0]);
                    let across = along.perp_dot(r);
                    // (a straight one runs on past its ends, a curved one only as far as it goes)
                    let on = |s: f64| !course.is_curved() || (0.0..=1.0).contains(&s);
                    if across.abs() <= 1e-6 * r.length() || !on((a - origin).perp_dot(along) / across) {
                        continue;
                    }
                    guides.plumb.push(((a - origin).perp_dot(r) / across, ALL));
                }
            }
        }
        if snaps.line {
            guides.level.extend(self.document.levels().iter().map(|l| (l.elevation - face.origin.z, ALL)));
        }
        let mut rings = super::snaps::SnapsExt::face_outlines_except(self, except);
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            if let Shape::Planar(p) = e.shape_in_project(&self.modeller.model.grid) {
                let thick = p.total_thickness();
                if let bim_core::element::PlanarForm::Slab { outline, top, .. } = p.form {
                    rings.push((outline, top - thick, top));
                }
            }
        }
        for (ring, foot, top) in rings {
            let (foot, top) = (foot - face.origin.z, top - face.origin.z);
            // (how far along the face, how far off it)
            let there: Vec<(f64, f64)> = ring.iter().map(|q| ((*q - origin).dot(along), (*q - origin).perp_dot(along))).collect();
            // it crosses the face, or a side of it is near
            let (lo, hi) = there.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (_, off)| (lo.min(*off), hi.max(*off)));
            if lo > BESIDE || hi < -BESIDE {
                continue;
            }
            for k in 0..there.len() {
                let (a, b) = (there[k], there[(k + 1) % there.len()]);
                if snaps.line {
                    let run = (a.0.min(b.0), a.0.max(b.0));
                    guides.level.extend([(foot, run), (top, run)]);
                }
                if a.1.abs() <= BESIDE {
                    if snaps.line {
                        guides.plumb.push((a.0, (foot, top)));
                    }
                    if snaps.end {
                        guides.corners.extend([DVec2::new(a.0, foot), DVec2::new(a.0, top)]);
                    }
                }
                // where the side goes through the face
                if a.1 * b.1 < 0.0 {
                    let at = a.0 + (b.0 - a.0) * a.1 / (a.1 - b.1);
                    if snaps.line {
                        guides.plumb.push((at, (foot, top)));
                    }
                    if snaps.end {
                        guides.corners.extend([DVec2::new(at, foot), DVec2::new(at, top)]);
                    }
                }
            }
        }
        guides
    }

    /// Where a click at viewport point (x, y) lands in the sketch: on a point of the sketch or of
    /// another element near the cursor, else on the sketch's plane, rounded; and with Shift
    /// held, straight on from the last point of the line being drawn.
    fn sketch_point(&self, x: f32, y: f32, width: f32, height: f32, but: Option<DVec2>) -> Option<DVec2> {
        let sketch = self.modeller.sketch.as_ref()?;
        // (of a drag: the points that do not move with it, where they were, so a point brought onto
        // another stays there)
        let own: Vec<DVec2> = match sketch.held.as_ref().or(sketch.moving.as_ref().map(|m| &m.drag)).filter(|_| but.is_some()) {
            Some(drag) => drag.before.iter().flat_map(|s| [s.a, s.b]).filter(|p| !drag.targets.iter().chain(&drag.with).any(|t| t.distance(*p) <= MEET)).collect(),
            None => sketch.points().into_iter().filter(|p| but.is_none_or(|b| b.distance(*p) > MEET)).collect(),
        };
        // a floor's sketch takes the points of other elements too, in plan; a wall's its own
        let others: Vec<DVec2> = if sketch.face.is_none() { self.snap_points_except(sketch.element.unwrap_or(ElementId(0))).into_iter().map(|q| q.truncate()).collect() } else { Vec::new() };
        // in plan the model is there to draw to: the corners of the faces of its elements and the
        // middles of their sides, seen at the element's foot or at its top (with perspective the
        // top of a wall does not lie over its foot)
        let plan = sketch.face.is_none();
        let except = sketch.element.unwrap_or(ElementId(0));
        let mut guides = sketch.face.map(|face| self.face_guides(face, except)).unwrap_or_default();
        // a point that is dragged also lands level with and plumb to the others
        if but.is_some() && (self.modeller.snaps.ortho || self.modeller.snaps.line) {
            guides.plumb.extend(own.iter().map(|p| (p.x, (f64::NEG_INFINITY, f64::INFINITY))));
            guides.level.extend(own.iter().map(|p| (p.y, (f64::NEG_INFINITY, f64::INFINITY))));
        }
        let level = sketch.lift(DVec2::ZERO).z;
        let seen = |q: DVec2, heights: [f64; 3]| heights.into_iter().filter_map(|z| self.on_screen(q.extend(z), width, height)).map(|s| (s.0 - x).hypot(s.1 - y)).min_by(f32::total_cmp);
        let mut corners: Vec<(DVec2, f32)> = Vec::new();
        if plan && (self.modeller.snaps.end || self.modeller.snaps.middle) {
            for (ring, foot, top) in super::snaps::SnapsExt::face_outlines_except(self, except) {
                for k in 0..ring.len() {
                    let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                    let middle = (self.modeller.snaps.middle && a.distance(b) >= 0.3).then_some((a + b) / 2.0);
                    for q in self.modeller.snaps.end.then_some(a).into_iter().chain(middle) {
                        if let Some(d) = seen(q, [level, foot, top]) {
                            corners.push((q, d));
                        }
                    }
                }
            }
        }
        let near = own
            .into_iter()
            .chain(others)
            .chain(std::mem::take(&mut guides.corners))
            .filter_map(|q| self.on_screen(sketch.lift(q), width, height).map(|s| (q, (s.0 - x).hypot(s.1 - y))))
            .chain(corners)
            .filter(|(_, d)| *d <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let pointed = near.is_some();
        // a line of the model under the cursor: a grid line, an axis or an edge, or the face of
        // an element. The point lies on it, on whole centimetres along it.
        let on_model = || -> Option<DVec2> {
            if !plan || !self.modeller.snaps.line {
                return None;
            }
            let lines = self.snap_lines_except(except).into_iter().map(|l| (l.0, l.1, [level; 3]));
            let faces = super::snaps::SnapsExt::face_lines_except(self, except).into_iter().map(|(a, b, foot, top)| (a, b, [level, foot, top]));
            lines
                .chain(faces)
                .flat_map(|(a, b, heights)| {
                    heights.into_iter().filter_map(move |z| {
                        let (sa, sb) = (self.on_screen(a.extend(z), width, height)?, self.on_screen(b.extend(z), width, height)?);
                        let (dx, dy) = (sb.0 - sa.0, sb.1 - sa.1);
                        let long = dx * dx + dy * dy;
                        if long < 1e-6 {
                            return None;
                        }
                        let t = (((x - sa.0) * dx + (y - sa.1) * dy) / long).clamp(0.0, 1.0);
                        let off = (sa.0 + dx * t - x).hypot(sa.1 + dy * t - y);
                        Some((super::snaps::on_whole_cm(a, b, a + (b - a) * t as f64, self.modeller.snaps.round), off))
                    })
                })
                .filter(|(_, off)| *off <= REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(c, _)| c)
        };
        let free = match near {
            Some((q, _)) => Some(q),
            // on a line of the sketch under the cursor, so a line drawn to it meets it; a point
            // that is dragged stays free of its own lines
            None => {
                let rounded = self.sketch_plane_point(x, y, width, height).map(|p| DVec2::new((p.x / ROUND).round() * ROUND, (p.y / ROUND).round() * ROUND));
                match self.sketch_line_within(x, y, width, height, ON_LINE).filter(|_| but.is_none()) {
                    // the rounded point brought onto the line, so it stays on round figures
                    Some((index, at)) => sketch.segments.get(index).map(|s| s.at(s.along(rounded.unwrap_or(at)))),
                    None => on_model().or_else(|| rounded.map(|p| self.on_guides(p, &guides, width, height))),
                }
            }
        }?;
        // What holds a line, and a stair's climb line, to a direction from their last point,
        // whatever the point landed on: Shift held (the angle steps, strictly, as it holds a
        // tool's clicks), in a floor's sketch and in a wall's face alike, where the steps are
        // level and plumb; and square only (along x or y, in plan). Ortho does not hold it, as
        // an outline is as often cut askew as not, but it draws it straight: a line that runs
        // nearly along x or y (as a wall's does, within a few degrees) and lands on no point runs
        // exactly so, and then stops level with or plumb under a point of the sketch near it, so
        // the outline closes square.
        let from = match sketch.tool {
            SketchTool::Line => sketch.first,
            SketchTool::Path => sketch.path.last().copied(),
            _ => None,
        };
        let snaps = self.modeller.snaps;
        Some(match from.filter(|_| but.is_none()) {
            Some(from) if self.modifiers.shift() => self.modeller.angles.lock(from, free, None),
            Some(from) if snaps.square && sketch.face.is_none() => super::snaps::squared(from, free),
            Some(from) if snaps.ortho && !pointed => match snaps.track(Some(from), free) {
                (at, Some(super::snaps::Snap::Ortho)) => {
                    let level = (at.y - from.y).abs() < 1e-9;
                    let beside = |q: DVec2| if level { DVec2::new(q.x, at.y) } else { DVec2::new(at.x, q.y) };
                    let here = self.on_screen(sketch.lift(at), width, height);
                    sketch
                        .points()
                        .into_iter()
                        .map(beside)
                        .filter(|c| c.distance(from) > MEET)
                        .filter_map(|c| {
                            let (s, h) = (self.on_screen(sketch.lift(c), width, height)?, here?);
                            Some((c, (s.0 - h.0).hypot(s.1 - h.1)))
                        })
                        .filter(|(_, d)| *d <= REACH)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map_or(at, |(c, _)| c)
                }
                _ => free,
            },
            _ => free,
        })
    }

    /// How far the points being moved (G) go with the cursor at `p`, when one of them then lands on
    /// something: the one nearest to what it lands on. None while a distance is typed.
    fn snapped_move(&self, p: DVec2, width: f32, height: f32) -> Option<DVec2> {
        let m = self.modeller.sketch.as_ref()?.moving.as_ref()?;
        let origin = m.motion.origin.filter(|_| m.motion.typed.is_empty())?;
        let round = |q: DVec2| (q / ROUND).round() * ROUND;
        let mut points: Vec<DVec2> = Vec::new();
        for q in m.drag.targets.iter().chain(&m.drag.with) {
            if points.len() < 4 && !points.iter().any(|k| k.distance(*q) <= MEET) {
                points.push(*q);
            }
        }
        points
            .into_iter()
            .filter_map(|from| {
                let to = from + (p - origin);
                let (x, y) = self.on_screen(self.modeller.sketch.as_ref()?.lift(to), width, height)?;
                let on = self.sketch_point(x, y, width, height, Some(from))?;
                // (a point that lands on nothing comes back rounded)
                (on.distance(round(to)) > 1e-6).then(|| (on - from, on.distance(to)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(by, _)| by)
    }

    /// `p` brought onto the nearest plumb and the nearest level line of `guides` within
    /// [`ON_LINE`] on the screen (nearer than a corner needs, or no point could be put beside one): onto their crossing where both are.
    fn on_guides(&self, p: DVec2, guides: &FaceGuides, width: f32, height: f32) -> DVec2 {
        let Some(sketch) = self.modeller.sketch.as_ref() else { return p };
        let seen = |q: DVec2| self.on_screen(sketch.lift(q), width, height).map(|(x, y)| Vec2::new(x, y));
        let Some(here) = seen(p) else { return p };
        let nearest = |lines: &[(f64, (f64, f64))], across: f64, put: &dyn Fn(f64) -> DVec2| {
            lines
                .iter()
                .filter(|(_, (lo, hi))| across >= *lo - ROUND && across <= *hi + ROUND)
                .filter_map(|(at, _)| Some((*at, seen(put(*at))?.distance(here))))
                .filter(|(_, d)| *d <= ON_LINE)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(at, _)| at)
        };
        let x = nearest(&guides.plumb, p.y, &|x| DVec2::new(x, p.y));
        let y = nearest(&guides.level, p.x, &|y| DVec2::new(p.x, y));
        DVec2::new(x.unwrap_or(p.x), y.unwrap_or(p.y))
    }

    /// The line of the sketch under viewport point (x, y), and the point of the sketch's plane
    /// there.
    fn sketch_line_under(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(usize, DVec2)> {
        self.sketch_line_within(x, y, width, height, REACH)
    }

    /// The line of the sketch within `reach` pixels of viewport point (x, y), and the point of
    /// the sketch's plane there.
    fn sketch_line_within(&self, x: f32, y: f32, width: f32, height: f32, reach: f32) -> Option<(usize, DVec2)> {
        let sketch = self.modeller.sketch.as_ref()?;
        let at = self.sketch_plane_point(x, y, width, height)?;
        let (index, s) = sketch.segments.iter().enumerate().min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))?;
        // near enough on the screen: the nearest point of the line against the cursor
        let (sx, sy) = self.on_screen(sketch.lift(s.at(s.along(at))), width, height)?;
        ((sx - x).hypot(sy - y) <= reach).then_some((index, at))
    }

    /// A point of the sketch given in metres (see `place_model_point`): the tool on takes it as
    /// it takes a click there, the point as given and not rounded to the centimetre a cursor is
    /// rounded to. Trim cuts the line at the point, and with no tool that line is selected.
    /// Gives the number of lines the sketch has then; None when no sketch is open, its tool takes
    /// no points or no line lies there.
    fn sketch_place_at(&mut self, p: DVec2) -> Option<usize> {
        /// How near a point given in metres lies to the line it means.
        const NEAR: f64 = 0.05;
        let sketch = self.modeller.sketch.as_mut()?;
        if matches!(sketch.tool, SketchTool::Trim | SketchTool::Pick) {
            let near = sketch.segments.iter().map(|s| s.distance(p)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
            let (index, _) = near.filter(|(_, d)| *d <= NEAR)?;
            if sketch.tool == SketchTool::Pick {
                sketch.corners.clear();
                sketch.vertex = None;
                sketch.choose(vec![index]);
            } else {
                sketch.segments = trimmed(&sketch.segments, index, p);
                sketch.picked = None;
                sketch.error = None;
            }
            self.modeller.refusal = None;
            return Some(self.modeller.sketch.as_ref()?.segments.len());
        }
        if !matches!(sketch.tool, SketchTool::Line | SketchTool::Rectangle | SketchTool::Circle | SketchTool::Arc | SketchTool::Ellipse | SketchTool::Spline | SketchTool::Path) {
            return None;
        }
        self.modeller.refusal = None;
        sketch.place(p);
        Some(sketch.segments.len())
    }

    fn profile_moving(&self) -> bool {
        self.modeller.sketch.as_ref().is_some_and(|s| s.moving.is_some())
    }

    fn confirm_profile_move(&mut self) -> bool {
        self.modeller.sketch.as_mut().is_some_and(Sketch::confirm_move)
    }

    /// A click in the viewport while the sketch is open. False when none is.
    fn sketch_click(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) -> bool {
        if self.confirm_profile_move() { return true; }
        let Some(tool) = self.modeller.sketch.as_ref().map(|s| s.tool) else { return false };
        self.modeller.refusal = None;
        match tool {
            SketchTool::Copy if self.modeller.sketch.as_ref().is_some_and(|s| s.picked.is_none()) => {
                let under = self.sketch_line_under(x, y, width, height).map(|(index, _)| index);
                self.modeller.sketch.as_mut().unwrap().choose(under.into_iter().collect());
            }
            SketchTool::Copy | SketchTool::Line | SketchTool::Rectangle | SketchTool::Circle | SketchTool::Arc | SketchTool::Ellipse | SketchTool::Spline | SketchTool::Path => {
                let p = self.sketch_point(x, y, width, height, None);
                // F3 switched every snap off for this click only
                self.modeller.snaps_off_once = false;
                if let (Some(p), Some(sketch)) = (p, self.modeller.sketch.as_mut()) {
                    sketch.place(p);
                }
            }
            SketchTool::Trace => {
                let line = self.traceable_under(x, y, width, height);
                if let (Some(line), Some(sketch)) = (line, self.modeller.sketch.as_mut()) {
                    sketch.take_over(line);
                }
            }
            SketchTool::Trim => {
                let under = self.sketch_line_under(x, y, width, height);
                if let (Some((index, at)), Some(sketch)) = (under, self.modeller.sketch.as_mut()) {
                    sketch.segments = trimmed(&sketch.segments, index, at);
                    sketch.picked = None;
                    sketch.error = None;
                }
            }
            SketchTool::Pick => {
                let under = self.sketch_line_under(x, y, width, height).map(|(index, _)| index);
                if let Some(sketch) = self.modeller.sketch.as_mut() {
                    sketch.vertex = None;
                    if !add {
                        sketch.corners.clear();
                    }
                    // a click on a line selects it; with Shift it joins the selection, or leaves
                    // it when it was in it; a click on nothing lets the selection go
                    let mut chosen = sketch.chosen();
                    match (under, add) {
                        (Some(i), true) if chosen.contains(&i) => chosen.retain(|k| *k != i),
                        (Some(i), true) => chosen.push(i),
                        (Some(i), false) => chosen = vec![i],
                        (None, true) => {}
                        (None, false) => chosen.clear(),
                    }
                    sketch.choose(chosen);
                }
            }
        }
        true
    }

    /// A drag over the viewport while the sketch is open: with the Pick tool, the points inside the
    /// box are selected when it is done, with the lines that lie between them, so a move takes
    /// those points and no others (Shift adds to the selection). Over no point it takes lines: the box is read as the
    /// box selection of the model is in the Modeller: drawn from left to right it takes the lines it
    /// touches, drawn from right to left only those wholly inside (the other way round in a fixed
    /// view). False when no sketch is open.
    fn sketch_box(&mut self, from: Vec2, to: Vec2, width: f32, height: f32, done: bool, add: bool) -> bool {
        let Some(sketch) = self.modeller.sketch.as_ref() else { return false };
        self.box_select = None;
        if !done || sketch.tool != SketchTool::Pick || sketch.moving.is_some() {
            return true;
        }
        let (lo, hi) = (from.min(to), from.max(to));
        let crossing = !self.fixed_view() && from.x < to.x || self.fixed_view() && to.x < from.x;
        let inside = |p: Vec2| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
        let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
        let crosses = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
            let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        };
        // (the points, before the lines: a line with one end in the box does not come with it)
        let points: Vec<DVec2> = sketch.points().into_iter().filter(|p| self.on_screen(sketch.lift(*p), width, height).is_some_and(|(x, y)| inside(Vec2::new(x, y)))).collect();
        let crossing = crossing && points.is_empty();
        let inner: Vec<usize> = sketch.segments.iter().enumerate().filter(|(_, s)| {
            // the points of the line on the screen: a line with a point out of sight is not taken
            let shown: Option<Vec<Vec2>> = s.chords().into_iter().map(|p| self.on_screen(sketch.lift(p), width, height).map(|(x, y)| Vec2::new(x, y))).collect();
            let Some(shown) = shown else { return false };
            if !crossing {
                return shown.iter().all(|p| inside(*p));
            }
            shown.iter().any(|p| inside(*p)) || shown.windows(2).any(|w| (0..4).any(|k| crosses(w[0], w[1], corners[k], corners[(k + 1) % 4])))
        }).map(|(i, _)| i).collect();
        let (mut chosen, mut corners) = if add { (sketch.chosen(), sketch.vertex.into_iter().chain(sketch.corners.iter().copied()).collect::<Vec<_>>()) } else { Default::default() };
        corners.extend(points);
        for i in inner {
            if !chosen.contains(&i) {
                chosen.push(i);
            }
        }
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.vertex = None;
            sketch.corners = corners;
            sketch.choose(chosen);
        }
        true
    }

    /// The cursor rests at (x, y) over the sketch: the line under way runs to it. False when no
    /// sketch is open.
    fn sketch_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if self.modeller.sketch.is_none() {
            return false;
        }
        // In pick mode only the cursor's position on the plane is needed.
        // Avoid rebuilding every snap candidate in the project on each mouse move.
        if self.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Pick) {
            let at = self.sketch_plane_point(x,y,width,height);
            let snapped = at.and_then(|p| self.snapped_move(p, width, height));
            let sketch = self.modeller.sketch.as_mut().unwrap();
            sketch.cursor = at;
            if let (Some(m),Some(p)) = (&mut sketch.moving,at) {
                let origin = *m.motion.origin.get_or_insert(p);
                let d = snapped.unwrap_or(((p-origin)/ROUND).round()*ROUND);
                m.motion.cursor = sketch.face.map_or(d.extend(0.), |f| f.along*d.x + DVec3::Z*d.y);
                sketch.preview_move();
            }
            return true;
        }
        // a new floor lies where the strip of the Slab tool says now
        let (z, storey, _) = self.work_plane();
        let (floor, stair) = (super::slab_top(z, storey, &self.modeller.placement.of(super::ModelTool::Slab)), z + self.modeller.placement.of(super::ModelTool::Stair).offset);
        if let Some(sketch) = self.modeller.sketch.as_mut().filter(|s| s.new.is_some()) {
            sketch.top = if sketch.stair { stair } else { floor };
        }
        let p = self.sketch_point(x, y, width, height, None);
        let tracing = self.modeller.sketch.as_ref().filter(|s| s.tool == SketchTool::Trace).and_then(|_| self.traceable_under(x, y, width, height));
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.cursor = p;
            sketch.tracing = tracing;
        }
        true
    }

    /// The two letters of the sketch's commands: as they come, or as the user set them.
    fn sketch_pairs(&self) -> Vec<(String, SketchKey)> {
        match &self.modeller.sketch_pairs {
            Some(own) => own.iter().filter_map(|(letters, k)| Some((letters.clone(), KEY_PAIRS.get(*k)?.1))).collect(),
            None => KEY_PAIRS.iter().map(|(letters, k)| (letters.to_string(), *k)).collect(),
        }
    }

    /// A key in the sketch. The tools take two letters, as elsewhere in the Modeller: LI line, RC
    /// rectangle, CI circle, AR arc, EL ellipse, SP spline, PK pick lines, TR trim, CO copy and
    /// LP a stair's climb line (the same pair again lets the tool go); CL closes a chain of lines
    /// under way. The first letter waits in `Sketch::pending` for its pair, whatever the time;
    /// Esc lets it go. H, alone, takes the slope of the picked line of a roof's outline away or
    /// gives it back.
    fn sketch_key(&mut self, key: char) {
        let pairs = self.sketch_pairs();
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        if let Some(m) = &mut sketch.moving {
            m.motion.key(key);
            sketch.preview_move();
            return;
        }
        sketch.held = None;
        if key.eq_ignore_ascii_case(&'g') { return sketch.begin_point_move(); }
        let key = key.to_ascii_lowercase();
        if key == 'h' {
            sketch.pending = None;
            if let Some(line) = sketch.picked.and_then(|k| sketch.segments.get(k)).copied() {
                match sketch.slopes.iter().position(|(a, b, _)| same_line(*a, *b, &line)) {
                    Some(k) if sketch.slopes[k].2 == 0.0 => drop(sketch.slopes.remove(k)),
                    Some(k) => sketch.slopes[k].2 = 0.0,
                    None => sketch.slopes.push((line.a, line.b, 0.0)),
                }
            }
            return;
        }
        let Some(first) = sketch.pending.take() else {
            sketch.pending = pairs.iter().any(|(pair, _)| pair.starts_with(key)).then_some(key);
            return;
        };
        let pair: String = [first, key].iter().collect();
        match pairs.iter().find(|(p, _)| *p == pair) {
            Some((_, SketchKey::Close)) => {
                sketch.close_chain();
            }
            Some((_, SketchKey::Tool(tool))) => self.sketch_set_tool(*tool),
            // no such pair: the second letter may start one of its own
            None => sketch.pending = pairs.iter().any(|(p, _)| p.starts_with(key)).then_some(key),
        }
    }

    /// Takes `tool` (the same tool again lets it go): from its two letters or the ribbon. A line
    /// or arc under way carries on into the other; the Copy tool keeps the line picked; the
    /// climb line is a stair's only.
    fn sketch_set_tool(&mut self, tool: SketchTool) {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        sketch.pending = None;
        if tool == SketchTool::Path && !sketch.stair {
            return;
        }
        // a spline under way is done with when another tool is taken
        if tool != SketchTool::Spline {
            sketch.end_spline(false);
        }
        sketch.held = None;
        if tool == SketchTool::Copy {
            sketch.tool = SketchTool::Copy;
            (sketch.first, sketch.second) = (None, None);
            return;
        }
        let continues = matches!((sketch.tool, tool), (SketchTool::Line, SketchTool::Arc) | (SketchTool::Arc, SketchTool::Line));
        sketch.tool = if sketch.tool == tool { SketchTool::Pick } else { tool };
        if !continues {
            sketch.first = None;
        }
        sketch.second = None;
        sketch.vertex = None;
        sketch.corners.clear();
        sketch.picked = None;
    }

    /// The right button in the sketch, which has no menu: a spline under way ends; an outline that
    /// closes becomes the element, as Enter makes it; else the line under way stops, then the tool
    /// lets go, as Esc does, but the sketch stays. False when no sketch is open.
    fn sketch_right_click(&mut self) -> bool {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return false };
        if sketch.end_spline(false) {
            return true;
        }
        let closes = !sketch.stair && loops(&sketch.segments).is_ok();
        if closes {
            self.finish_sketch();
            return true;
        }
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.pending = None;
            if sketch.first.is_some() {
                (sketch.first, sketch.second) = (None, None);
            } else if sketch.tool != SketchTool::Pick {
                sketch.tool = SketchTool::Pick;
            }
        }
        true
    }

    /// Enter in the sketch: a spline under way ends; else the sketch finishes, as Tab does.
    fn sketch_enter(&mut self) {
        if self.modeller.sketch.as_mut().is_some_and(|s| s.end_spline(false)) {
            return;
        }
        self.finish_sketch();
    }

    /// Delete in the sketch: the lines selected go. False when no sketch is open.
    fn sketch_delete(&mut self) -> bool {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return false };
        if let Some(m) = &mut sketch.moving {
            m.motion.typed.pop();
            sketch.preview_move();
            return true;
        }
        sketch.held = None;
        sketch.corners.clear();
        // every line selected goes, from the last, so the places of the others hold
        let chosen = sketch.chosen();
        sketch.picked = None;
        sketch.selection.clear();
        for index in chosen.into_iter().rev() {
            sketch.segments.remove(index);
            sketch.error = None;
        }
        true
    }

    /// Esc in the sketch: a letter waiting for its pair goes, a spline under way is dropped, a line under way stops, then the tool goes, then the sketch leaves with
    /// the floor unchanged. False when no sketch is open.
    fn sketch_escape(&mut self) -> bool {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return false };
        if let Some(drag) = sketch.held.take().or_else(|| sketch.moving.take().map(|m| m.drag)) {
            sketch.segments = drag.before;
            if sketch.vertex.is_some() { sketch.vertex = Some(drag.targets[0]); }
            sketch.corners = drag.corners;
            return true;
        }
        if sketch.pending.take().is_some() {
            // a letter waiting for its pair goes, and nothing else
        } else if sketch.tool == SketchTool::Pick && sketch.first.is_none() && (sketch.picked.is_some() || !sketch.corners.is_empty()) {
            // the lines selected are let go; the sketch stays
            sketch.vertex = None;
            sketch.corners.clear();
            sketch.picked = None;
            sketch.selection.clear();
        } else if !sketch.spline.is_empty() {
            sketch.spline.clear();
        } else if sketch.first.is_some() {
            (sketch.first, sketch.second) = (None, None);
        } else if sketch.tool == SketchTool::Path && !sketch.path.is_empty() {
            // the line as far as it is drawn stays; the tool lets go
            sketch.tool = SketchTool::Pick;
        } else if sketch.tool != SketchTool::Pick {
            sketch.tool = SketchTool::Pick;
        } else {
            self.leave_sketch();
        }
        true
    }

    fn surface_edit(&mut self, action: SurfaceAction) {
        if let Some(sketch) = &mut self.modeller.sketch {
            self.modeller.refusal = None;
            surfaces::apply(sketch, action);
        }
    }

    fn finish_surface(&mut self) {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        let Some(edit) = &sketch.surface else { return };
        let (form, surface) = match surfaces::resolve(sketch, edit) {
            Ok(value) => value,
            Err((index, error)) => {
                surfaces::apply(sketch, SurfaceAction::Select(index));
                sketch.error = error;
                if error.is_none() { self.modeller.refusal = Some(bim_core::Refusal::NotPositive); }
                return;
            }
        };
        if let Some(file) = &sketch.file {
            if !edit.changed && file.original == edit.pages[0].segments && sketch.segments == edit.pages[edit.active].segments {
                return self.leave_sketch();
            }
            // Bind to the original scene item even if selection changes while drawing.
            let (scene, shown) = (file.scene, file.shown);
            let Some((kind, mut source)) = self.model.as_ref().filter(|m| m.id == scene)
                .and_then(|_| self.file_floor_source(shown)) else {
                self.status = crate::app::Status::Error(crate::app::generated_language().text(
                    "Model gewijzigd. Open de profielschets opnieuw.", "Model changed. Reopen the profile sketch.").into());
                return;
            };
            let Shape::Planar(mut slab) = source.shape else { return };
            slab.form = form;
            source.surface = surface;
            let previous = kind.is_none().then(|| self.library.clone());
            let kind = kind.or_else(|| {
                crate::file_floor::Floor::read(self.model.as_ref()?, shown)?.register(&mut self.library, slab.thickness)
            });
            let build = kind.as_deref().and_then(|id| bim_core::BuildUpDef::from_library(&self.library, id));
            source.shape = Shape::Planar(slab.with_build_up(build));
            if self.take_over(source).is_some() {
                self.leave_sketch();
            } else if let Some(previous) = previous {
                self.library = previous;
            }
            return;
        }
        let Some(id) = sketch.element else { return };
        let grid = self.modeller.model.grid;
        let Some(old) = self.modeller.model.get(id) else { return };
        if !edit.changed && sketch.segments == edit.pages[edit.active].segments {
            return self.leave_sketch();
        }
        let Shape::Planar(mut slab) = old.shape_in_project(&grid) else { return };
        slab.form = form;
        let mut next = old.reshaped(&grid, Shape::Planar(slab));
        next.surface = surface;
        match self.modeller.model.replace(next) {
            Ok(()) => {
                self.modeller.sketch = None;
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(reason) => self.modeller.refusal = Some(reason),
        }
    }

    /// Tab in the sketch: its largest loop becomes the floor's outline and every other loop an
    /// opening, if the lines close and the kernel can make the floor; else the sketch stays open
    /// and says why.
    fn finish_sketch(&mut self) {
        // a spline under way is part of the sketch as far as it goes
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.end_spline(false);
        }
        if self.confirm_profile_move() && self.profile_moving() { return; }
        if self.modeller.sketch.as_ref().is_some_and(|s| s.stair) {
            return self.finish_stair_sketch();
        }
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        if sketch.surface.as_ref().is_some_and(|e| sketch.file.is_some() || e.custom || e.changed) {
            return self.finish_surface();
        }
        let mut rings = match loops(&sketch.segments) {
            Ok(rings) => rings,
            Err(error) => {
                sketch.error = Some(error);
                return;
            }
        };
        // area reinforcement: every loop an area, the largest first
        if let Some((id, k)) = sketch.bars {
            let mut rings: Vec<Vec<DVec2>> = rings.iter().map(|ring| { let (corners, bows) = apart(ring); bowed(&corners, &bows) }).collect();
            rings.sort_by(|a, b| area2(b).abs().total_cmp(&area2(a).abs()));
            return self.finish_area_sketch(id, k, rings);
        }
        let (element, new, top, zone) = (sketch.element, sketch.new.clone(), sketch.top, sketch.zone);
        let first = sketch.segments.first().map(|line| line.b - line.a);
        let grid = self.modeller.model.grid;
        // the largest loop is the outline, the others are openings in it
        let size = |ring: &Loop| {
            let (corners, bulges) = apart(ring);
            area2(&bowed(&corners, &bulges))
        };
        let Some(largest) = (0..rings.len()).max_by(|a, b| size(&rings[*a]).total_cmp(&size(&rings[*b]))) else { return };
        let (corners, bows) = apart(&rings.remove(largest));
        // a new floor: what the Slab tool makes over the outline's box, given the outline drawn
        let Some(id) = element else {
            let Some((name, level)) = new else { return };
            if self.modeller.sketch.as_ref().is_some_and(|s| s.body) {
                let holes = rings.iter().map(|ring| { let (corners, bows) = apart(ring); bowed(&corners, &bows) }).collect();
                return self.finish_body_sketch(bowed(&corners, &bows), holes, name, level);
            }
            if zone {
                return self.finish_zone_sketch(bowed(&corners, &bows), name, level);
            }
            let (lo, hi) = corners.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
            let _ = top;
            let (z, ..) = self.work_plane();
            let mut shape = self.shape_for(super::ModelTool::Slab, lo.extend(z), hi.extend(z));
            // a roof: a plane from every line of the outline that slopes, each a roof slab
            let settings = self.modeller.placement.of(super::ModelTool::Slab);
            if settings.role == bim_core::SlabRole::Roof {
                let ring = bowed(&corners, &bows);
                let own = self.modeller.sketch.as_ref().map(|s| s.slopes.clone()).unwrap_or_default();
                let angles: Vec<f64> = (0..ring.len())
                    .map(|k| {
                        let edge = Segment::line(ring[k], ring[(k + 1) % ring.len()]);
                        own.iter().find(|(a, b, _)| same_line(*a, *b, &edge)).map_or(settings.sill, |(_, _, degrees)| *degrees).to_radians()
                    })
                    .collect();
                if angles.iter().any(|a| *a > 1e-9) {
                    let planes = match bim_core::element::roof_planes(&ring, &angles) {
                        Ok(planes) => planes,
                        Err(refusal) => {
                            self.modeller.refusal = Some(refusal);
                            return;
                        }
                    };
                    let name = self.placed_name(super::ModelTool::Slab, name);
                    let before = self.modeller.model.clone();
                    let mut made = Vec::new();
                    for (plane, slope) in planes {
                        let mut part = shape.clone();
                        match &mut part {
                            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, slope: rises, .. }, .. }) => {
                                (*outline, *rises) = (plane, slope);
                                holes.clear();
                                bulges.clear();
                            }
                            // a building system: its line is the plane's eave, the plane to its left
                            Shape::System(s) => {
                                let n = plane.len();
                                let edge = slope.map_or(0, |s| s.edge);
                                (s.start, s.end) = (plane[edge % n], plane[(edge + 1) % n]);
                                s.pitch = slope.map_or(0.0, |s| s.angle);
                                let up = (s.end - s.start).normalize_or_zero().perp();
                                s.height = plane.iter().map(|p| (*p - s.start).dot(up)).fold(0.0, f64::max);
                                s.outline = plane;
                            }
                            _ => return,
                        }
                        match self.add_element(name, level.clone(), part) {
                            Ok(id) => made.push(id),
                            // a plane the kernel cannot make: none of the roof is made
                            Err(refusal) => {
                                self.modeller.model = before;
                                self.show_modelled();
                                self.modeller.refusal = Some(refusal);
                                return;
                            }
                        }
                    }
                    self.mitre_roof(&made);
                    self.leave_sketch();
                    if let Some(first) = made.first() {
                        self.select_modelled(*first);
                    }
                    return;
                }
            }
            match &mut shape {
                // its slabs bear on the line drawn first
                Shape::System(s) => {
                    s.outline = bowed(&corners, &bows);
                    if let Some(laid) = first.and_then(|way| bim_core::system::turned(s, way)) {
                        *s = laid;
                    }
                    match laid_openings(s, &rings) {
                        Ok(openings) => s.openings = openings,
                        Err(error) => {
                            if let Some(sketch) = self.modeller.sketch.as_mut() {
                                sketch.error = Some(error);
                            }
                            return;
                        }
                    }
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) => {
                    *outline = corners;
                    *bulges = if bows.iter().any(|b| *b != 0.0) { bows } else { Vec::new() };
                    *holes = rings
                        .iter()
                        .map(|ring| {
                            let (corners, bows) = apart(ring);
                            bowed(&corners, &bows)
                        })
                        .collect();
                }
                _ => return,
            }
            let name = self.placed_name(super::ModelTool::Slab, name);
            match self.add_element(name, level, shape) {
                Ok(made) => {
                    self.leave_sketch();
                    self.select_modelled(made);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        };
        let Some(old) = self.modeller.model.get(id).cloned() else {
            self.modeller.sketch = None;
            self.update_units();
            return;
        };
        let mut shape = old.shape_in_project(&grid);
        // The contour belongs to the same host. Its placed windows and doors remain independent.
        if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, openings, .. }) = &mut shape {
            let outer = bowed(&corners, &bows);
            let (lo, hi) = outer.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let size = hi - lo;
            let Some(dir) = (*end - *start).try_normalize() else { return };
            if size.min_element() <= MEET || !size.is_finite() {
                self.modeller.refusal = Some(bim_core::Refusal::Degenerate);
                return;
            }
            let top_changed = (hi.y - *height).abs() > MEET;
            *end = *start + dir * hi.x;
            *start += dir * lo.x;
            *base += lo.y;
            *height = size.y;
            // Keep rectangular openings editable as objects. Only freeform holes
            // belong to the normalized profile, so a cut is never applied twice.
            let mut made = Vec::new();
            let mut profile_holes = Vec::new();
            let mut curved = vec![(corners.clone(), bows.clone())];
            for ring in &rings {
                let (points, bulges) = apart(ring);
                let (a, b) = points.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                let size = b - a;
                let corner = |p: &DVec2| {
                    ((p.x - a.x).abs() < MEET || (p.x - b.x).abs() < MEET)
                        && ((p.y - a.y).abs() < MEET || (p.y - b.y).abs() < MEET)
                };
                if points.len() == 4 && bulges.iter().all(|v| *v == 0.) && points.iter().all(corner)
                    && (area2(&points).abs() / 2. - size.x * size.y).abs() < MEET {
                    let previous = openings.iter().find(|o| {
                        (o.along - a.x).abs() < MEET && (o.sill - a.y).abs() < MEET
                            && (o.width - size.x).abs() < MEET && (o.height - size.y).abs() < MEET
                    });
                    made.push(bim_core::Opening {
                        along: a.x - lo.x, sill: a.y - lo.y, width: size.x, height: size.y,
                        framing: previous.and_then(|o| o.framing),
                    });
                } else {
                    profile_holes.push(bowed(&points, &bulges));
                    curved.push((points, bulges));
                }
            }
            made.sort_by(|a, b| a.along.total_cmp(&b.along));
            *openings = made;
            let mut wall = old.reshaped(&grid, shape);
            if top_changed { wall.top = None; }
            let normalize = |points: Vec<DVec2>| points.into_iter().map(|p| (p - lo) / size).collect::<Vec<_>>();
            let rectangular = outer.len() == 4 && profile_holes.is_empty() && outer.iter().all(|p| {
                (p.x == lo.x || p.x == hi.x) && (p.y == lo.y || p.y == hi.y)
            }) && (area2(&outer).abs() * 0.5 - size.x * size.y).abs() < 1e-9;
            wall.wall_profile.clear();
            wall.wall_curves.clear();
            if !rectangular {
                if curved.iter().any(|(_, bulges)| bulges.iter().any(|b| *b != 0.0)) {
                    wall.wall_curves = curved.iter().map(|(corners, bulges)| bim_core::element::WallCorner::ring(corners, bulges, |p| (p - lo) / size)).collect();
                }
                wall.wall_profile.push(normalize(outer));
                wall.wall_profile.extend(profile_holes.into_iter().map(normalize));
            }
            match self.modeller.model.replace(wall) {
                Ok(()) => {
                    self.leave_sketch();
                    self.show_modelled();
                    self.select_modelled(id);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        // a framed wall: as long and as high as the outline reaches, cut to it where it is not
        // that rectangle; every other loop an opening, framed as the wall's type frames them
        if let Shape::System(s) = &mut shape {
            if !s.lies() {
                let ring = bowed(&corners, &bows);
                let (lo, hi) = ring.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                let mut openings = Vec::with_capacity(rings.len());
                for hole in &rings {
                    let (hole, bows) = apart(hole);
                    let (a, b) = hole.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(a, b), p| (a.min(*p), b.max(*p)));
                    let square = bows.iter().all(|b| *b == 0.0) && hole.iter().all(|p| ((p.x - a.x).abs() < MEET || (p.x - b.x).abs() < MEET) && ((p.y - a.y).abs() < MEET || (p.y - b.y).abs() < MEET)) && (area2(&hole).abs() / 2.0 - (b.x - a.x) * (b.y - a.y)).abs() < MEET;
                    if !square {
                        if let Some(sketch) = self.modeller.sketch.as_mut() {
                            sketch.error = Some(SketchError::OpeningNotSquare);
                        }
                        return;
                    }
                    // an opening that was there keeps how it is framed
                    let was = s.openings.iter().find(|o| (o.along - a.x).abs() < MEET && (o.sill - a.y).abs() < MEET && (o.width - (b.x - a.x)).abs() < MEET && (o.height - (b.y - a.y)).abs() < MEET);
                    openings.push(bim_core::Opening { along: a.x - lo.x, sill: a.y - lo.y, width: b.x - a.x, height: b.y - a.y, framing: was.and_then(|o| o.framing) });
                }
                openings.sort_by(|a, b| a.along.total_cmp(&b.along));
                let Some(dir) = (s.end - s.start).try_normalize() else { return };
                let start = s.start;
                (s.start, s.end) = (start + dir * lo.x, start + dir * hi.x);
                s.base += lo.y;
                s.height = hi.y - lo.y;
                s.breaks = s.breaks.iter().map(|b| b - lo.x).filter(|b| *b > 0.0 && *b < hi.x - lo.x).collect();
                // in brickwork an opening stands on a course and ends under one: its sill and
                // its head go to the nearest course, so no sliver of brick is left at them
                // (elements are cut to fit an opening: only courses of bricks hold one)
                if s.system_type.as_ref().is_some_and(|t| t.lintel.is_some()) && s.spacing.y > 0.0 && s.spacing.y <= 0.2 {
                    let rows = (s.height / s.spacing.y).round().max(1.0);
                    let course = s.height / rows;
                    for o in openings.iter_mut() {
                        let sill = (o.sill / course).round() * course;
                        let head = (((o.sill + o.height) / course).round() * course).max(sill + course);
                        (o.sill, o.height) = (sill, head - sill);
                    }
                }
                s.openings = openings;
                let (length, height) = (hi.x - lo.x, hi.y - lo.y);
                let corner = |p: &DVec2| ((p.x - lo.x).abs() < MEET || (p.x - lo.x - length).abs() < MEET) && ((p.y - lo.y).abs() < MEET || (p.y - lo.y - height).abs() < MEET);
                s.outline = if ring.len() == 4 && ring.iter().all(corner) { Vec::new() } else { ring.iter().map(|p| *p - lo).collect() };
                match self.modeller.model.replace(old.reshaped(&grid, shape)) {
                    Ok(()) => {
                        self.modeller.sketch = None;
                        self.modeller.refusal = None;
                        self.show_modelled();
                        self.select_modelled(id);
                    }
                    Err(refusal) => self.modeller.refusal = Some(refusal),
                }
                return;
            }
        }
        // a lying system takes the outline, its bows as chords; every other loop is an opening in
        // it, a rectangle along its line, cut and trimmed as its type says. Its drilled openings
        // stay as they are.
        if let Shape::System(s) = &mut shape {
            match laid_openings(s, &rings) {
                Ok(openings) => s.openings = openings,
                Err(error) => {
                    if let Some(sketch) = self.modeller.sketch.as_mut() {
                        sketch.error = Some(error);
                    }
                    return;
                }
            }
            s.outline = bowed(&corners, &bows);
            match self.modeller.model.replace(old.reshaped(&grid, shape)) {
                Ok(()) => {
                    self.modeller.sketch = None;
                    self.modeller.refusal = None;
                    self.show_modelled();
                    self.select_modelled(id);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) = &mut shape else { return };
        *outline = corners;
        *bulges = if bows.iter().any(|b| *b != 0.0) { bows } else { Vec::new() };
        *holes = rings
            .iter()
            .map(|ring| {
                let (corners, bows) = apart(ring);
                bowed(&corners, &bows)
            })
            .collect();
        match self.modeller.model.replace(old.reshaped(&grid, shape)) {
            Ok(()) => {
                self.modeller.sketch = None;
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Tab in the sketch of a stair: with a line it climbs along and an outline, the stair is the
    /// outline cut into treads across the line from its first point to its last; with the line
    /// alone it runs along the line, as wide as the Stair tool's strip says, a landing on every
    /// corner. Its height and steps are the strip's.
    fn finish_stair_sketch(&mut self) {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        let (path, name, level) = match (&sketch.path[..], sketch.new.clone()) {
            ([_, _, ..], Some((name, level))) => (sketch.path.clone(), name, level),
            _ => {
                sketch.error = Some(SketchError::NoPath);
                return;
            }
        };
        let (foot, head) = (path[0], path[path.len() - 1]);
        let drawn = match loops(&sketch.segments) {
            Ok(rings) => {
                // the largest loop is its outline
                let size = |ring: &Loop| {
                    let (corners, bulges) = apart(ring);
                    area2(&bowed(&corners, &bulges)).abs()
                };
                let Some(largest) = rings.iter().max_by(|a, b| size(a).total_cmp(&size(b))) else { return };
                let (corners, bows) = apart(largest);
                Some(bim_core::StairShape::Outline { outline: bowed(&corners, &bows), foot, head })
            }
            Err(SketchError::Empty) => None,
            Err(error) => {
                sketch.error = Some(error);
                return;
            }
        };
        let (z, ..) = self.work_plane();
        let mut shape = self.shape_for(super::ModelTool::Stair, foot.extend(z), head.extend(z));
        let Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: lies, .. }, .. }) = &mut shape else { return };
        *lies = match drawn {
            Some(outline) => outline,
            None => {
                let s = self.modeller.placement.of(super::ModelTool::Stair);
                bim_core::StairShape::Run { path, width: s.width, winders: s.winders }
            }
        };
        let name = self.placed_name(super::ModelTool::Stair, name);
        match self.add_element(name, level, shape) {
            Ok(made) => {
                self.leave_sketch();
                self.select_modelled(made);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Something the overlay reports while the sketch is open: with no tool a press takes point
    /// `index` and a drag moves it, with every line's end that lay there; with a drawing tool a
    /// press on a point is a click on it. False when no sketch is open.
    fn sketch_event(&mut self, event: EditEvent) -> bool {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return false };
        match event {
            EditEvent::Press { index, add } => {
                if sketch.confirm_move() { return true; }
                let points = sketch.points();
                let Some(&p) = points.get(index) else {
                    sketch.grab_edge(index - points.len());
                    return true;
                };
                match sketch.tool {
                    // Shift or Ctrl: the point joins the points selected, or leaves them
                    SketchTool::Pick if add => {
                        let mut marked = sketch.marked();
                        let before = marked.len();
                        marked.retain(|q| q.distance(p) > MEET);
                        if marked.len() == before {
                            marked.push(p);
                        }
                        let mut chosen = sketch.chosen();
                        chosen.retain(|i| [sketch.segments[*i].a, sketch.segments[*i].b].iter().all(|e| marked.iter().any(|q| q.distance(*e) <= MEET)));
                        sketch.choose(chosen);
                        sketch.vertex = None;
                        sketch.corners = marked;
                    }
                    SketchTool::Pick => {
                        // one of several points selected: they go together (a point of a line that
                        // is selected goes alone: the line itself is moved with G)
                        let marked = if sketch.corners.is_empty() { Vec::new() } else { sketch.marked() };
                        let several = marked.iter().any(|q| q.distance(p) <= MEET) && marked.iter().any(|q| q.distance(p) > MEET);
                        sketch.corners = if several { marked } else { Vec::new() };
                        sketch.held = Some(ProfileDrag { before: sketch.segments.clone(), targets: [p, p], with: sketch.corners.clone(), corners: sketch.corners.clone() });
                        sketch.vertex = Some(p);
                        sketch.cursor = Some(p);
                        sketch.picked = None;
                    }
                    SketchTool::Copy | SketchTool::Line | SketchTool::Rectangle | SketchTool::Circle | SketchTool::Arc | SketchTool::Ellipse | SketchTool::Spline | SketchTool::Path => sketch.place(p),
                    SketchTool::Trim | SketchTool::Trace => {}
                }
            }
            EditEvent::Drag { x, y, width, height } => {
                if sketch.held.is_none() { return true; }
                let to = match sketch.vertex {
                    Some(from) => self.sketch_point(x, y, width, height, Some(from)),
                    None => self.sketch_plane_point(x, y, width, height),
                };
                if let (Some(sketch), Some(p)) = (self.modeller.sketch.as_mut(), to) {
                    sketch.drag_grip(p);
                }
            }
            EditEvent::Release => sketch.held = None,
        }
        true
    }

    /// The sketch over the viewport: its lines, the line under way, and a point at every end.
    fn sketch_overlay(&self, ink: Color, fill: Color) -> Option<EditOverlay> {
        let sketch = self.modeller.sketch.as_ref()?;
        let up = |p: DVec2| sketch.lift(p).as_vec3();
        let points = sketch.points();
        let chosen: Vec<&Segment> = sketch.chosen().into_iter().filter_map(|i| sketch.segments.get(i)).collect();
        // with Pick lines, the line a click takes lights up before the click
        let lit: Vec<&Segment> = if chosen.is_empty() { sketch.tracing.as_ref().filter(|_| sketch.tool == SketchTool::Trace).into_iter().collect() } else { chosen.clone() };
        // as in a mesh: a line between two points selected by themselves is lit whole, one with a
        // single end selected fades out towards its other end
        let marked = if sketch.tool == SketchTool::Pick { sketch.marked() } else { Vec::new() };
        let is_marked = |p: DVec2| marked.iter().any(|q| q.distance(p) <= MEET);
        let others = || sketch.segments.iter().enumerate().filter(|(i, _)| !sketch.chosen().contains(i)).map(|(_, s)| s);
        let lit: Vec<&Segment> = lit.into_iter().chain(others().filter(|s| [s.a, s.b].iter().all(|p| sketch.corners.iter().any(|q| q.distance(*p) <= MEET)))).collect();
        let fading: Vec<Vec<Vec3>> = others().filter(|s| is_marked(s.a) != is_marked(s.b)).map(|s| {
            let mut chords: Vec<Vec3> = s.chords().into_iter().map(up).collect();
            if is_marked(s.b) {
                chords.reverse();
            }
            chords
        }).collect();
        // the lines lit one after the other, a point that shows nowhere between them
        let lit_points: Vec<Vec3> = lit.iter().enumerate().flat_map(|(k, s)| (k > 0).then_some(Vec3::NAN).into_iter().chain(s.chords().into_iter().map(up))).collect();
        // a stair's line shows with the lines of its outline
        let path = sketch.path.windows(2).map(|w| Segment::line(w[0], w[1]));
        let mut lines: Vec<_> = sketch.segments.iter().copied().chain(path).chain(sketch.preview()).flat_map(|s| s.chords().windows(2).map(|w| [up(w[0]), up(w[1])]).collect::<Vec<_>>()).collect();
        if let Some(edit) = &sketch.surface {
            surfaces::overlay(edit, &mut lines);
        }
        let wall_edges = sketch.face.map(|_| {
            sketch.segments.iter().enumerate()
                .filter(|(_, s)| sketch.tool == SketchTool::Pick && sketch.moving.is_none() && s.bulge == 0.)
                .map(|(i, s)| (i, [up(s.a), up(s.b)]))
                .collect()
        });
        let arc_grips = (0..sketch.segments.len()).filter(|i| sketch.moving.is_none() && sketch.bends(*i)).map(|i| (i, up(sketch.segments[i].at(0.5)))).collect();
        Some(EditOverlay {
            wall_edges,
            arc_grips,
            mesh: None,
            selected_sketch_line: Some(lit_points),
            fading,
            // the ends of the picked line, and the point held, show filled
            picked: points.iter().map(|p| is_marked(*p)).collect(),
            points: points.iter().map(|p| up(*p)).collect(),
            closed: false,
            lines: Some(lines),
            view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
            ink,
            fill,
        })
    }

    /// The options of the sketch's tool, for the right pane: the slope of the picked line of a
    /// roof's outline. The tools themselves, Finish and Cancel are a group of the ribbon.
    fn sketch_options(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'static, crate::app::Message>> {
        if let Some(edit) = &self.modeller.sketch.as_ref()?.surface {
            return Some(surfaces::options(edit, p, l));
        }
        let row = self.sketch_slope_row(p, l)?;
        Some(iced::widget::container(row).padding([2, 8]).into())
    }
    /// The sketch's tools as buttons, over the view's top left: the tool that is on shows so, and
    /// Finish and Cancel end the sketch as Tab and Esc do.
    fn sketch_bar(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'static, crate::app::Message>> {
        use crate::app::Message;
        use crate::{b2::large, icons};
        use iced::widget::{button, container, svg, text, tooltip, Row};
        use openaec_ui::design::a11y::{node as named, Node, Role};
        let sketch = self.modeller.sketch.as_ref()?;
        let icon = |source, tint, label: &'static str, action, on, node| {
            let glyph = svg(icons::handle(source)).width(22).height(22)
                .style(move |_, _| svg::Style { color: Some(tint) });
            let control = button(glyph).padding(6).style(move |_, s| p.ribbon_button(on, s)).on_press(action);
            let tip = container(text(label).size(12)).padding([4, 8]).style(container::rounded_box);
            tooltip(container(named(control, node)).id(label), tip, tooltip::Position::Bottom).gap(6)
        };
        let tool = |source, label: &'static str, kind| {
            let on = sketch.tool == kind;
            icon(source, if on { p.accent } else { p.text }, label, Message::SketchTool(kind), on,
                 Node::new(Role::ToggleButton, label).checked(on))
        };
        let finish = icon(icons::FINISH, if p.dark { Color::from_rgb8(84, 210, 142) } else { Color::from_rgb8(8, 131, 77) },
            l.text("Klaar (Tab)", "Finish (Tab)"), Message::EditMode, false, Node::new(Role::Button, l.text("Schets klaar", "Finish sketch")));
        let cancel = icon(icons::CANCEL, if p.dark { Color::from_rgb8(255, 116, 116) } else { Color::from_rgb8(197, 45, 54) },
            l.text("Annuleren", "Cancel"), Message::SketchCancel, false, Node::new(Role::Button, l.text("Schets annuleren", "Cancel sketch")));
        let bar = Row::new()
            .spacing(3)
            .push(tool(icons::PICK, l.text("Kiezen (Esc)", "Pick (Esc)"), SketchTool::Pick))
            .push(tool(large("draw.line"), l.text("Lijn (LI)", "Line (LI)"), SketchTool::Line))
            .push(tool(large("draw.rectangle"), l.text("Rechthoek (RC)", "Rectangle (RC)"), SketchTool::Rectangle))
            .push(tool(large("draw.circle"), l.text("Cirkel (CI)", "Circle (CI)"), SketchTool::Circle))
            .push(tool(large("draw.arc"), l.text("Boog (AR)", "Arc (AR)"), SketchTool::Arc))
            .push(tool(icons::PICK_LINES, l.text("Overnemen (PK)", "Pick lines (PK)"), SketchTool::Trace))
            .push(tool(large("transform.trim"), l.text("Trimmen (TR)", "Trim (TR)"), SketchTool::Trim))
            .push(sketch.stair.then(|| tool(large("draw.polyline"), l.text("Looplijn (LP)", "Climb line (LP)"), SketchTool::Path)))
            .push(self.sketch_slope_row(p, l))
            .push(container(iced::widget::row![finish, cancel].spacing(3)).padding(iced::Padding::default().left(8)));
        Some(container(bar.wrap()).padding([0, 2]).into())
    }

    /// Joins the planes `made` of one roof along the ridges and hips they share: each pair by a
    /// mitre, so that none runs through another. A pair the kernel cannot join stays as it is.
    fn mitre_roof(&mut self, made: &[ElementId]) {
        let grid = self.modeller.model.grid;
        let ring = |id: &ElementId| match self.modeller.model.get(*id)?.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) => Some((*id, outline)),
            _ => None,
        };
        let planes: Vec<(ElementId, Vec<DVec2>)> = made.iter().filter_map(ring).collect();
        let word = if self.modeller.join_word.is_empty() { "Connection" } else { self.modeller.join_word };
        let mut joined = false;
        for (k, (a, ring)) in planes.iter().enumerate() {
            for (b, other) in &planes[k + 1..] {
                if !beside(ring, other) {
                    continue;
                }
                let n = self.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).count() + 1;
                let level = self.modeller.model.get(*a).and_then(|e| e.level.clone());
                let mitre = bim_core::ConnectionDef::new(bim_core::ConnectionKind::Mitre, *a, *b);
                joined |= self.modeller.model.add(bim_core::Element::in_project(&grid, format!("{word} {n}"), level, Shape::Connection(mitre))).is_ok();
            }
        }
        if joined {
            self.show_modelled();
        }
    }

    /// Whether the sketch open is a new roof's: the Slab tool makes a roof.
    fn sketching_roof(&self) -> bool {
        self.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && !s.stair) && self.modeller.placement.of(super::ModelTool::Slab).role == bim_core::SlabRole::Roof
    }

    /// The slope of the picked line of a roof's outline: a field for its angle, and a button
    /// that takes its slope away or gives it back (H).
    fn sketch_slope_row(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'static, crate::app::Message>> {
        use crate::app::Message;
        use iced::widget::{button, row, text, text_input};
        let sketch = self.modeller.sketch.as_ref().filter(|_| self.sketching_roof())?;
        let line = sketch.picked.and_then(|k| sketch.segments.get(k))?;
        let own = sketch.slopes.iter().find(|(a, b, _)| same_line(*a, *b, line)).map(|(_, _, degrees)| *degrees);
        let angle = own.unwrap_or(self.modeller.placement.of(super::ModelTool::Slab).sill);
        let field = text_input("", &format!("{angle}")).on_input(Message::SketchSlope).size(12).padding([2, 6]).width(60);
        let none = angle == 0.0;
        let toggle = button(text(l.text("Geen helling (H)", "No slope (H)")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(none, s)).on_press(Message::EditKey('h'));
        Some(row![text(l.text("Helling van deze rand (°)", "Slope of this edge (°)")).size(12).color(p.text_secondary), field, toggle].spacing(6).align_y(iced::Center).into())
    }

    /// The angle typed for the picked line of a roof's outline (degrees, 0 to 85).
    fn sketch_slope_typed(&mut self, typed: String) {
        let Ok(degrees) = typed.trim().replace(',', ".").parse::<f64>() else { return };
        if !(0.0..=85.0).contains(&degrees) || !self.sketching_roof() {
            return;
        }
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        let Some(line) = sketch.picked.and_then(|k| sketch.segments.get(k)).copied() else { return };
        match sketch.slopes.iter_mut().find(|(a, b, _)| same_line(*a, *b, &line)) {
            Some(own) => own.2 = degrees,
            None => sketch.slopes.push((line.a, line.b, degrees)),
        }
    }

    /// Picks line `index` of the open sketch, as a click on it with the Pick tool does, and with
    /// `slope` gives it that angle (degrees; 0: no slope, a gable) when the sketch is a roof's.
    /// Tells how many lines the sketch has; an error when none is open or it has no such line.
    fn sketch_pick_line(&mut self, index: usize, slope: Option<f64>) -> Result<usize, String> {
        let sketch = self.modeller.sketch.as_mut().ok_or("no sketch is open")?;
        let lines = sketch.segments.len();
        if index >= lines {
            return Err(format!("the sketch has {lines} lines: 0 to {}", lines.saturating_sub(1)));
        }
        sketch.tool = SketchTool::Pick;
        sketch.choose(vec![index]);
        if let Some(degrees) = slope {
            if !self.sketching_roof() {
                return Err("only the lines of a roof's outline slope: start the sketch with the Roof tool".into());
            }
            if !(0.0..=85.0).contains(&degrees) {
                return Err("slope: 0 to 85 degrees".into());
            }
            self.sketch_slope_typed(format!("{degrees}"));
        }
        Ok(lines)
    }

    /// The Roof tool: the Slab tool making a roof, its sketch open; a roof that would be flat
    /// gets the usual pitch.
    fn start_roof_tool(&mut self, name: &'static str) {
        let mut s = self.modeller.placement.of(super::ModelTool::Slab);
        s.role = bim_core::SlabRole::Roof;
        s.kind = None;
        if s.sill <= 0.0 {
            s.sill = ROOF_PITCH;
        }
        self.modeller.placement.set_tool(super::ModelTool::Slab, s);
        if self.modeller.tool.is_some_and(|(t, _)| t == super::ModelTool::Slab) {
            self.set_model_tool(None);
        }
        self.start_model_tool(Some((super::ModelTool::Slab, name)));
    }

    /// What the Slab tool makes becomes a ceiling: of no type yet, and at the usual height above
    /// its level when it lay on the level itself.
    fn ceiling_settings(&mut self) {
        let mut s = self.modeller.placement.of(super::ModelTool::Slab);
        if s.role != bim_core::SlabRole::Ceiling {
            s.kind = None;
        }
        s.role = bim_core::SlabRole::Ceiling;
        if s.offset.abs() < 1e-9 {
            s.offset = CEILING_HEIGHT;
        }
        self.modeller.placement.set_tool(super::ModelTool::Slab, s);
    }

    /// The Ceiling button: the sketch of a new ceiling, drawn as a floor is.
    fn start_ceiling_tool(&mut self, name: &'static str) {
        self.ceiling_settings();
        if self.modeller.tool.is_some_and(|(t, _)| t == super::ModelTool::Slab) {
            self.set_model_tool(None);
        }
        self.start_model_tool(Some((super::ModelTool::Slab, name)));
    }

    /// Automatic ceiling on, or off again: with it on a click in a room makes its ceiling.
    fn toggle_ceiling_room(&mut self) {
        let on = !self.modeller.ceiling_room;
        self.set_model_tool(None);
        self.modeller.transform = None;
        self.modeller.refusal = None;
        if on {
            self.ceiling_settings();
        }
        self.modeller.ceiling_room = on;
    }

    /// A click at (x, y) while Automatic ceiling is on: the room under it, of the level worked
    /// on, gets a ceiling along the walls around it, and the tool stays on for the next room.
    /// False when the tool is off, so the click is another's.
    fn ceiling_room_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if !self.modeller.ceiling_room {
            return false;
        }
        self.modeller.refusal = None;
        let (z, _, level) = self.work_plane();
        let Some(p) = self.plane_point(x, y, width, height, z) else { return true };
        let spaces = self.spaces();
        // the room of this level; where the walls are on none, the one whose floor is nearest
        let Some(room) = spaces.iter().filter(|s| crate::spaces::inside(&s.outline, p.truncate())).min_by(|a, b| {
            let far = |s: &crate::spaces::Space| (u8::from(s.level != level), (s.z - z).abs());
            let (a, b) = (far(a), far(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        }) else { return true };
        let (lo, hi) = room.outline.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
        let mut shape = self.shape_for(super::ModelTool::Slab, lo.extend(z), hi.extend(z));
        match &mut shape {
            Shape::System(s) => s.outline = room.outline.clone(),
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) => {
                *outline = room.outline.clone();
                holes.clear();
                bulges.clear();
            }
            _ => return true,
        }
        let name = self.placed_name(super::ModelTool::Slab, "Ceiling");
        match self.add_element(name, level, shape) {
            Ok(made) => {
                self.keep_model_history();
                self.select_modelled(made);
                // selecting ends no tool: the next room can be clicked
                self.modeller.ceiling_room = true;
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        true
    }

    /// What Automatic ceiling waits for, said over the view while it is on.
    fn ceiling_room_hint(&self, l: Language) -> Option<String> {
        self.modeller.ceiling_room.then(|| l.text("Automatisch plafond · klik in een ruimte: het plafond volgt de wanden eromheen · Esc: stoppen", "Automatic ceiling · click in a room: the ceiling follows the walls around it · Esc: stop").to_string())
    }

    /// The Ramp button: on, or off again. With it on two clicks draw a ramp: where it starts, on
    /// the level worked on, and where it ends, a storey higher.
    fn toggle_ramp(&mut self) {
        let on = self.modeller.ramp.is_none();
        self.set_model_tool(None);
        self.modeller.transform = None;
        self.modeller.refusal = None;
        self.modeller.ramp = on.then_some(None);
        self.modeller.cursor = None;
    }

    /// How far the ramp being drawn rises: to the level above the one worked on, else a metre.
    fn ramp_rise(&self) -> f64 {
        let (_, storey, _) = self.work_plane();
        if storey > 1e-6 { storey } else { RAMP_RISE }
    }

    /// The ramp from `from` up to `to` (scene points on the work plane): a slab [`RAMP_WIDTH`]
    /// wide about the line between them, that rises from its lower end at the level to
    /// [`ramp_rise`](Self::ramp_rise) above it at its upper end. None while the two are one point.
    fn ramp_shape(&self, from: DVec3, to: DVec3) -> Option<Shape> {
        let (a, b) = (from.truncate(), to.truncate());
        let length = a.distance(b);
        if length < 0.05 {
            return None;
        }
        let along = (b - a) / length;
        let half = along.perp() * (RAMP_WIDTH / 2.0);
        let (z, ..) = self.work_plane();
        let mut shape = self.shape_for(super::ModelTool::Slab, from, to);
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, top, bulges, role, slope }, .. }) = &mut shape else { return None };
        // anticlockwise, its last edge the lower end: the slab rises from there
        *outline = vec![a - half, b - half, b + half, a + half];
        holes.clear();
        bulges.clear();
        *top = z;
        *role = bim_core::SlabRole::Ramp;
        *slope = Some(bim_core::element::Slope { edge: 3, angle: (self.ramp_rise() / length).atan() });
        Some(shape)
    }

    /// A click at (x, y) while the Ramp tool is on: the first is where the ramp starts, the
    /// second where it ends, and the ramp is made; the tool stays on for the next. False when
    /// the tool is off, so the click is another's.
    fn ramp_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some(first) = self.modeller.ramp else { return false };
        self.modeller.refusal = None;
        let (z, _, level) = self.work_plane();
        let Some(p) = self.plane_point(x, y, width, height, z) else { return true };
        let p = self.snapped(p, x, y, width, height);
        let Some(from) = first else {
            self.modeller.ramp = Some(Some(p));
            self.modeller.cursor = Some(p);
            return true;
        };
        let Some(shape) = self.ramp_shape(from, p) else { return true };
        let name = self.placed_name(super::ModelTool::Slab, "Ramp");
        match self.add_element(name, level, shape) {
            Ok(made) => {
                self.keep_model_history();
                self.select_modelled(made);
                self.modeller.ramp = Some(None);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        true
    }

    /// What the Ramp tool waits for, said over the view while it is on, with how steep the ramp
    /// drawn so far is.
    fn ramp_hint(&self, l: Language) -> Option<String> {
        let first = self.modeller.ramp?;
        let rise = self.ramp_rise();
        Some(match (first, self.modeller.cursor) {
            (Some(from), Some(to)) if from.truncate().distance(to.truncate()) > 0.05 => {
                let run = from.truncate().distance(to.truncate());
                format!("{} · {:.2} m · 1:{:.1} ({:.1}%) · Esc", l.text("Hellingbaan: klik het bovenste eind", "Ramp: click its upper end"), rise, run / rise, 100.0 * rise / run)
            }
            (Some(_), _) => l.text("Hellingbaan: klik het bovenste eind · Esc: stoppen", "Ramp: click its upper end · Esc: stop").to_string(),
            (None, _) => l.text("Hellingbaan: klik het onderste eind · Esc: stoppen", "Ramp: click its lower end · Esc: stop").to_string(),
        })
    }

    /// The Driving zone button: opens the sketch of a new driving zone, or closes it when it is
    /// open. The zone is a slab of the usual thickness, so there is no strip to ask for one.
    fn start_zone_tool(&mut self) {
        if self.modeller.sketch.as_ref().is_some_and(|s| s.zone) {
            return self.leave_sketch();
        }
        self.set_model_tool(None);
        let (z, _, level) = self.work_plane();
        self.modeller.points.clear();
        self.modeller.refusal = None;
        self.modeller.sketch = Some(Sketch { surface: None, file: None, vertex: None, corners: Vec::new(), moving: None, rise: None, element: None, new: Some(("Zone", level)), stair: false, zone: true, body: false, bars: None, path: Vec::new(), slopes: Vec::new(), top: z, segments: Vec::new(), tool: SketchTool::Line, first: None, second: None, cursor: None, picked: None, selection: Vec::new(), tracing: None, held: None, error: None, pending: None, spline: Vec::new(), face: None });
    }

    /// Draws the face of a free body on the work plane with `tool`; the tool that is on stops it.
    fn start_body_tool(&mut self, tool: SketchTool) {
        if let Some(sketch) = self.modeller.sketch.as_ref().filter(|s| s.body) {
            if sketch.tool == tool {
                return self.leave_sketch();
            }
            return self.sketch_set_tool(tool);
        }
        self.start_zone_tool();
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            (sketch.zone, sketch.body) = (false, true);
            sketch.new = Some((crate::app::generated_language().text("Vrije vorm", "Free body"), sketch.new.take().and_then(|(_, level)| level)));
        }
        self.sketch_set_tool(tool);
    }

    /// The face drawn becomes a thin body, a linear element with the face as its section, which
    /// is then pushed up or down.
    fn finish_body_sketch(&mut self, outer: Vec<DVec2>, holes: Vec<Vec<DVec2>>, name: &str, level: Option<String>) {
        let (z, ..) = self.work_plane();
        let (lo, hi) = outer.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let middle = (lo + hi) / 2.0;
        // a section runs anticlockwise round its middle, its holes the other way
        let ring = |mut points: Vec<DVec2>, left: bool| {
            if (area2(&points) > 0.0) != left {
                points.reverse();
            }
            points.into_iter().map(|p| p - middle).collect::<Vec<_>>()
        };
        let profile = bim_core::profile::ProfileDef::Polygon { outer: ring(outer, true), holes: holes.into_iter().map(|h| ring(h, false)).collect() };
        let shape = Shape::Linear(bim_core::LinearDef { start: middle.extend(z), end: middle.extend(z + FACE), profile, roll: 0.0, role: Default::default() });
        match self.add_element(name, level, shape) {
            Ok(id) => {
                self.leave_sketch();
                self.show_modelled();
                self.select_modelled(id);
                self.push_pull();
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Push/pull: the upper end of the upright element selected follows the cursor, or a height
    /// typed; a click puts it down and Esc leaves it as it was.
    fn push_pull(&mut self) {
        let picked = self.selected_modelled();
        let upright = |id: &ElementId| self.modeller.model.get(*id).is_some_and(|e| matches!(&e.shape, Shape::Linear(l) if (l.end - l.start).truncate().length() < 1e-9));
        let [id] = picked[..] else {
            self.status = crate::app::Status::Error(crate::app::generated_language().text("Kies één vrije vorm of kolom om omhoog of omlaag te trekken.", "Select one free body or column to push or pull.").to_string());
            return;
        };
        if !upright(&id) {
            self.status = crate::app::Status::Error(crate::app::generated_language().text("Duwen/trekken werkt op een vrije vorm of een rechtopstaande kolom.", "Push/pull works on a free body or an upright column.").to_string());
            return;
        }
        self.open_edit_mode(id);
        // the end that lies highest
        let top = self.edit_points_now().map_or(1, |(p, _)| usize::from(p[1].z >= p[0].z));
        if let Some(edit) = self.modeller.edit.as_mut() {
            (edit.picked, edit.grips) = (vec![top], true);
        }
        self.begin_grab(top, true);
        if let Some(grab) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            grab.axis = Some(crate::edit::Axis::Z);
        }
    }

    /// The sketch of a new driving zone is finished over `outline`: the zone is made, named for
    /// the next letter free (Zone A, Zone B, ...) and selected.
    fn finish_zone_sketch(&mut self, outline: Vec<DVec2>, name: &str, level: Option<String>) {
        let (z, ..) = self.work_plane();
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top: z, bulges: Vec::new(), role: Default::default(), slope: None };
        let slab = PlanarDef { form, thickness: super::SLAB_THICKNESS, openings: Vec::new(), build_up: None };
        let id = match self.add_element(name, level, Shape::Planar(slab)) {
            Ok(id) => id,
            Err(refusal) => {
                self.modeller.refusal = Some(refusal);
                return;
            }
        };
        if let Some(mut zone) = self.modeller.model.get(id).cloned() {
            zone.zone = Some(Default::default());
            zone.name = self.next_zone_name();
            let _ = self.modeller.model.replace(zone);
        }
        self.leave_sketch();
        self.show_modelled();
        self.select_modelled(id);
    }

    /// The name of the next driving zone: "Zone " and the first letter (then pair of letters, as
    /// a spreadsheet counts its columns) no zone has.
    fn next_zone_name(&self) -> String {
        let taken: Vec<&str> = self.modeller.model.iter().filter(|e| e.is_zone()).map(|e| e.name.as_str()).collect();
        (0..).map(zone_name).find(|name| !taken.contains(&name.as_str())).unwrap_or_default()
    }

    /// Cancel: the sketch leaves with the floor unchanged, whatever tool is on.
    fn cancel_sketch(&mut self) {
        self.leave_sketch();
    }

    /// The banner while the sketch is open: why it could not finish, and what the keys do.
    fn sketch_hint(&self, l: Language) -> Option<String> {
        let sketch = self.modeller.sketch.as_ref()?;
        if let (Some(drag), Some(i)) = (&sketch.held, sketch.picked) {
            if drag.before.get(i).is_some_and(|s| s.bulge != 0.0) {
                let s = sketch.segments.get(i)?;
                let label = l.text("Boog buigen: hoogte", "Bend arc: rise");
                return Some(format!("{label} {:.0} mm · Esc", s.at(0.5).distance((s.a + s.b) / 2.0) * 1000.0));
            }
            let label = l.text("Rand verplaatsen", "Move edge");
            let mm = sketch.segments.get(i)?.a.distance(drag.targets[0]) * 1000.;
            return Some(format!("{label} · {mm:.0} mm · Esc"));
        }
        if let Some(m) = &sketch.moving {
            use super::edit::Axis;
            let axes = match (sketch.face, m.motion.axis) {
                (None, Some(Axis::Z)) => l.text("Kies X of Y in dit profiel","Choose X or Y in this profile"),
                (Some(f), Some(Axis::X)) if f.along.x.abs() < 1e-10 => l.text("Kies Y of Z","Choose Y or Z"),
                (Some(f), Some(Axis::Y)) if f.along.y.abs() < 1e-10 => l.text("Kies X of Z","Choose X or Z"),
                (Some(_), _) => l.text("Wandvlak","Wall plane"),
                _ => "XY",
            };
            return Some(format!("{axes} · {}",m.motion.hint(l)));
        }
        let hint = match sketch.tool {
            SketchTool::Pick if sketch.face.is_some() => l.text(
                "Sleep een hoek of ruitje · G verplaats · Tab klaar",
                "Drag a corner or diamond · G move · Tab finish",
            ),
            SketchTool::Pick => l.text(
                "Punt of lijn (Shift of kader: meer) · G verplaats · CO kopieert · Del verwijdert · Tab klaar · Esc terug",
                "Point or line (Shift or a box: more) · G move · CO copies · Del removes · Tab finish · Esc back",
            ),
            SketchTool::Copy if sketch.picked.is_none() => l.text("Kopiëren: kies een contourlijn", "Copy: select an outline segment"),
            SketchTool::Copy if sketch.first.is_none() => l.text("Kopiëren: kies het basispunt", "Copy: pick the base point"),
            SketchTool::Copy => l.text("Kopiëren: kies het doelpunt", "Copy: pick the destination point"),
            SketchTool::Line => l.text("Lijn: klik de punten · Esc: stoppen · Tab: klaar", "Line: click the points · Esc: stop · Tab: done"),
            SketchTool::Rectangle => l.text("Rechthoek: klik twee hoeken · Esc: stoppen · Tab: klaar", "Rectangle: click two corners · Esc: stop · Tab: done"),
            SketchTool::Path => l.text(
                "Looplijn: klik de voet, dan de punten tot de kop (een knik wordt een bordes) · Esc: klaar met de lijn · Tab: trap maken",
                "Climb line: click the foot, then the points up to the head (a corner becomes a landing) · Esc: line done · Tab: make the stair",
            ),
            SketchTool::Circle => l.text("Cirkel: klik het middelpunt en een punt op de cirkel · Esc: stoppen · Tab: klaar", "Circle: click its centre and a point on it · Esc: stop · Tab: done"),
            SketchTool::Trace => l.text(
                "Overnemen (PK): klik een wandzijde, vloerrand, balk of stramien · Esc: stoppen · Tab: klaar",
                "Pick lines (PK): click a side of a wall, an edge of a floor, a beam or a grid line · Esc: stop · Tab: done",
            ),
            SketchTool::Ellipse if sketch.second.is_some() => l.text("Klik een punt dat de andere halve as geeft", "Click a point that gives the other half axis"),
            SketchTool::Ellipse if sketch.first.is_some() => l.text("Klik het eind van een as", "Click the end of an axis"),
            SketchTool::Ellipse => l.text("Ellips: klik het middelpunt, het eind van een as en een punt voor de andere halve as · Esc: stoppen · Tab: klaar", "Ellipse: click its centre, the end of an axis and a point for the other half axis · Esc: stop · Tab: done"),
            SketchTool::Arc if sketch.second.is_some() => l.text("Klik een punt op de boog", "Click a point on the arc"),
            SketchTool::Arc if sketch.first.is_some() => l.text("Klik het eindpunt van de boog", "Click the end of the arc"),
            SketchTool::Arc => l.text(
                "Boog: klik het begin, het eind en een punt op de boog · Esc: stoppen · Tab: klaar",
                "Arc: click its start, its end and a point on it · Esc: stop · Tab: done",
            ),
            SketchTool::Spline => l.text(
                "Spline: klik de punten, de kromme loopt er glad doorheen · klik het eerste punt om te sluiten · Enter of rechtermuisknop: klaar met de spline · Esc: weg",
                "Spline: click the points, the curve runs smoothly through them · click the first point to close it · Enter or right button: end the spline · Esc: drop it",
            ),
            SketchTool::Trim => l.text("Trimmen (TR): klik het stuk dat weg moet · Esc: stoppen · Tab: klaar", "Trim (TR): click the stretch to take away · Esc: stop · Tab: done"),
        };
        let why = sketch.error.map(|e| e.reason(l)).or_else(|| self.modeller.refusal.map(|r| l.translate(r.reason())));
        let name = if sketch.stair {
            l.text("Trapschets", "Stair sketch")
        } else if sketch.bars.is_some() {
            l.text("Vlakwapening", "Area reinforcement")
        } else if sketch.face.is_some() {
            l.text("Wandprofiel bewerken", "Edit wall profile")
        } else {
            let role = sketch.element.and_then(|id| self.modeller.model.get(id)).and_then(|e| match &e.shape {
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, .. }) => Some(*role),
                _ => None,
            }).or_else(|| sketch.surface.as_ref().map(|e| e.role)).unwrap_or_else(|| if sketch.new.is_some() { self.modeller.placement.of(super::ModelTool::Slab).role } else { bim_core::SlabRole::Floor });
            match role {
                bim_core::SlabRole::Roof => l.text("Dakprofiel bewerken", "Edit roof profile"),
                bim_core::SlabRole::Ceiling => l.text("Plafondprofiel bewerken", "Edit ceiling profile"),
                bim_core::SlabRole::Floor => l.text("Vloerprofiel bewerken", "Edit floor profile"),
                bim_core::SlabRole::Ramp => l.text("Profiel van de hellingbaan bewerken", "Edit ramp profile"),
            }
        };
        Some(match why {
            Some(why) => format!("{name}: {why} · {hint}"),
            None => {
                // a new floor: which way its slabs go, and whether it shows where it is drawn
                let slab = super::ModelTool::Slab;
                let new = sketch.new.is_some() && !sketch.stair && sketch.face.is_none() && self.modeller.tool.is_some_and(|(t, _)| t == slab);
                let laid = new && sketch.segments.is_empty() && self.floor_type(&self.modeller.placement.of(slab)).is_some();
                let bears = if laid { l.text(" · de platen rusten op de lijn die je het eerst tekent", " · the slabs bear on the line drawn first") } else { "" };
                format!("{name}: {hint}{bears}{}", if new { self.unseen_note(slab, l) } else { String::new() })
            }
        })
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    fn seg(a: (f64, f64), b: (f64, f64)) -> Segment {
        Segment::line(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
    }

    fn near(a: &[Segment], b: &[Segment]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(s, o)| s.a.distance(o.a) < 1e-9 && s.b.distance(o.b) < 1e-9 && (s.bulge - o.bulge).abs() < 1e-9)
    }

    #[test]
    fn loops_finds_the_outline_in_any_order_and_direction() {
        // a 4 × 3 rectangle, its sides shuffled and two of them turned round
        let sides = [seg((4.0, 3.0), (0.0, 3.0)), seg((0.0, 0.0), (4.0, 0.0)), seg((0.0, 0.0), (0.0, 3.0)), seg((4.0, 3.0), (4.0, 0.0))];
        let rings = loops(&sides).unwrap();
        assert_eq!(rings.len(), 1);
        assert!((area2(&apart(&rings[0]).0) - 24.0).abs() < 1e-9, "{rings:?}");
        // a line of no length counts for nothing; a second rectangle is a loop of its own
        let mut more = sides.to_vec();
        more.push(seg((1.0, 1.0), (1.0, 1.0)));
        more.extend(rectangle(DVec2::new(1.0, 1.0), DVec2::new(2.0, 2.0)));
        assert_eq!(loops(&more).unwrap().len(), 2);
    }

    #[test]
    fn loops_says_what_is_wrong() {
        assert_eq!(loops(&[]), Err(SketchError::Empty));
        let open = [seg((0.0, 0.0), (4.0, 0.0)), seg((4.0, 0.0), (4.0, 3.0)), seg((4.0, 3.0), (0.0, 3.0))];
        assert_eq!(loops(&open), Err(SketchError::Gap));
        let mut branch = rectangle(DVec2::ZERO, DVec2::new(4.0, 3.0)).to_vec();
        branch.push(seg((4.0, 3.0), (6.0, 5.0)));
        assert_eq!(loops(&branch), Err(SketchError::Branch));
    }

    #[test]
    fn trimmed_takes_the_stretch_between_crossings() {
        // a cross: the horizontal line trimmed left of the vertical keeps its right half
        let cross = [seg((0.0, 0.0), (4.0, 0.0)), seg((2.0, -1.0), (2.0, 1.0))];
        assert!(near(&trimmed(&cross, 0, DVec2::new(0.5, 0.0)), &[seg((2.0, 0.0), (4.0, 0.0)), cross[1]]));
        // between two crossings: the middle goes, both ends stay
        let two = [seg((0.0, 0.0), (6.0, 0.0)), seg((2.0, -1.0), (2.0, 1.0)), seg((4.0, 0.0), (4.0, 2.0))];
        assert!(near(&trimmed(&two, 0, DVec2::new(3.0, 0.1)), &[seg((0.0, 0.0), (2.0, 0.0)), seg((4.0, 0.0), (6.0, 0.0)), two[1], two[2]]));
        // a line nothing crosses goes whole; one that only meets others at its ends too
        assert!(trimmed(&[seg((0.0, 0.0), (4.0, 0.0))], 0, DVec2::new(1.0, 0.0)).is_empty());
        let corner = [seg((0.0, 0.0), (4.0, 0.0)), seg((4.0, 0.0), (4.0, 3.0))];
        assert!(near(&trimmed(&corner, 0, DVec2::new(1.0, 0.0)), &[corner[1]]));
    }

    #[test]
    fn a_spline_goes_through_its_points_as_one_chain_and_is_smooth() {
        let p = DVec2::new;
        let points = [p(0.0, 0.0), p(2.0, 2.0), p(4.0, 0.0), p(6.0, 2.0)];
        let curve = spline_segments(&points, false);
        // one chain from the first point to the last, through every point between
        assert!(curve.windows(2).all(|w| w[0].b.distance(w[1].a) < 1e-12));
        assert!(curve[0].a.distance(points[0]) < 1e-12 && curve.last().unwrap().b.distance(points[3]) < 1e-12);
        for point in points {
            assert!(curve.iter().any(|s| s.a.distance(point) < 1e-12 || s.b.distance(point) < 1e-12), "{point:?}");
        }
        // its turn between two lines is small: smooth, no corner (the angle between neighbours)
        let bend = |w: &[Segment]| (w[0].b - w[0].a).angle_to(w[1].b - w[1].a).abs();
        assert!(curve.windows(2).all(|w| bend(w) < 0.8), "{:?}", curve.windows(2).map(|w| bend(w)).fold(0.0, f64::max));
        // points on a straight line stay on it
        let straight = spline_segments(&[p(0.0, 0.0), p(1.0, 1.0), p(3.0, 3.0)], false);
        assert!(straight.iter().all(|s| (s.a.x - s.a.y).abs() < 1e-9 && (s.b.x - s.b.y).abs() < 1e-9));
        // two points are a line (in short stretches), and a point alone is nothing
        assert!(spline_segments(&[p(0.0, 0.0), p(2.0, 0.0)], false).iter().all(|s| s.a.y == 0.0 && s.b.y == 0.0));
        assert!(spline_segments(&[p(1.0, 1.0)], false).is_empty());
        // points twice in a row count once
        assert_eq!(spline_segments(&[p(0.0, 0.0), p(0.0, 0.0), p(2.0, 0.0)], false).len(), spline_segments(&[p(0.0, 0.0), p(2.0, 0.0)], false).len());
    }

    #[test]
    fn a_closed_spline_is_one_loop_and_a_line_across_it_trims_it() {
        let p = DVec2::new;
        let curve = spline_segments(&[p(0.0, 0.0), p(4.0, 0.0), p(4.0, 3.0), p(0.0, 3.0)], true);
        assert_eq!(loops(&curve).map(|r| r.len()), Ok(1));
        assert!(curve[0].a.distance(curve.last().unwrap().b) < 1e-12);
        // across it from side to side, the line stays; the curve is cut where the line meets it
        let mut with = curve.clone();
        with.push(seg((-1.0, 1.5), (5.0, 1.5)));
        let cut = trimmed(&with, with.len() - 1, p(2.0, 1.5));
        assert_eq!(cut.len(), curve.len() + 2, "the line is left in two pieces, outside the curve");
        // the stretch of the curve between the line and a corner goes: fewer lines than before
        let k = curve.iter().position(|s| s.a.distance(p(4.0, 0.0)) < 1e-12).unwrap();
        let bottom_gone = trimmed(&with, k, p(4.0, 0.2));
        let left: Vec<&Segment> = bottom_gone.iter().filter(|s| s.curve).collect();
        assert!(!left.is_empty() && left.len() < curve.len());
        assert!(left.iter().all(|s| s.a.y >= 1.5 - 1e-6 && s.b.y >= 1.5 - 1e-6), "the whole stretch under the line goes, not one piece");
        // a curve nothing crosses goes whole
        assert!(trimmed(&curve, k, p(4.0, 0.2)).is_empty());
        // an open curve crossed once keeps the stretch it is not clicked on, up to the crossing
        let arch = spline_segments(&[p(0.0, 0.0), p(2.0, 2.0), p(4.0, 0.0)], false);
        let mut cut = arch.clone();
        cut.push(seg((2.0, -1.0), (2.0, 3.0)));
        let right_gone = trimmed(&cut, 0, p(0.0, 0.0));
        assert!(right_gone.iter().filter(|s| s.curve).all(|s| s.a.x >= 2.0 - 1e-9 && s.b.x >= 2.0 - 1e-9));
        assert!(right_gone.iter().filter(|s| s.curve).count() >= arch.len() / 2 - 1);
    }

    #[test]
    fn an_arc_runs_through_its_three_points_and_is_trimmed_where_a_line_crosses_it() {
        // from (0, 0) to (2, 0) through (1, -1): half a circle about (1, 0), counter-clockwise
        let arc = Segment::through(DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(1.0, -1.0));
        assert!((arc.bulge - 1.0).abs() < 1e-9, "{}", arc.bulge);
        assert!(arc.at(0.5).distance(DVec2::new(1.0, -1.0)) < 1e-9);
        assert!((arc.length() - PI).abs() < 1e-9);
        // through a point on the other side it bows the other way
        assert!((Segment::through(DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(1.0, 1.0)).bulge + 1.0).abs() < 1e-9);
        // a vertical line through its lowest point: trimmed below, the line starts on the arc
        let both = [arc, seg((1.0, -2.0), (1.0, 2.0))];
        assert!(near(&trimmed(&both, 1, DVec2::new(1.0, -1.5)), &[arc, seg((1.0, -1.0), (1.0, 2.0))]));
        // the arc trimmed on its first half: its second half is left, a quarter circle
        let left = trimmed(&both, 0, DVec2::new(0.2, -0.6));
        let quarter = Segment { a: DVec2::new(1.0, -1.0), b: DVec2::new(2.0, 0.0), bulge: (PI / 8.0).tan(), curve: false };
        assert!(near(&left, &[quarter, both[1]]), "{left:?}");
    }

}
