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

mod cursor;
pub use cursor::SketchCursorExt;
mod clicks;
pub use clicks::SketchClicksExt;
mod finish;
pub use finish::SketchFinishExt;
mod by_kind;
pub use by_kind::SketchByKindExt;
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
            return bim_core::predicates::along_segment(p, self.a, self.b);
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

/// The view looks along the face of a wall's sketch when the cosine between the two is under
/// this (about eleven degrees).
const EDGE_ON: f32 = 0.2;

#[easy_ext::ext(SketchExt)]
pub impl App {
    /// Whether `id` is a floor, roof, zone or system whose outline Tab opens as a sketch.
    fn sketchable(&self, id: ElementId) -> bool {
        self.modeller.model.get(id).is_some_and(|e| match &e.shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => true,
            // a floor or a ceiling made as a system is laid in its outline; a framed wall and a
            // curtain wall, of a type or not, are sketched in their own face
            Shape::System(_) => true,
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
        self.look_at_sketch();
        // the element is left out of the view while its lines are drawn
        self.update_units();
    }

    /// Turns the view to the sketch of a wall where it looks along the wall's face (a plan, a
    /// section across the wall): nothing could be drawn or picked there. A plan or a section
    /// makes way for the 3D view and comes back when the sketch closes.
    fn look_at_sketch(&mut self) {
        let Some(sketch) = &self.modeller.sketch else { return };
        let Some(face) = sketch.face else { return };
        let world = self.model_matrix();
        let normal = world.transform_vector3(face.along.cross(DVec3::Z).as_vec3()).normalize_or_zero();
        let looks = (self.camera.target - self.camera.eye()).normalize_or_zero();
        if normal == glam::Vec3::ZERO || looks.dot(normal).abs() >= EDGE_ON {
            return;
        }
        let mut bounds = crate::model::Bounds::empty();
        for p in sketch.segments.iter().flat_map(|s| [s.a, s.b]) {
            bounds.extend(world.transform_point3((face.origin + face.along * p.x + DVec3::Z * p.y).as_vec3()).to_array());
        }
        if let Some(path) = self.active_plan.clone().filter(|p| self.document.view_3d(p).is_none()) {
            self.load_view(None);
            self.modeller.sketch_from = Some(path);
        }
        let mut to = self.camera;
        (to.yaw, to.pitch) = (normal.y.atan2(normal.x), 0.0);
        to.fit(&bounds, self.aspect());
        self.anim = Some((self.camera, to, web_time::Instant::now()));
    }

    /// Once the sketch that took the view from a plan or a section is closed: back to that view,
    /// unless another one was opened since.
    fn return_from_sketch(&mut self) {
        if self.modeller.sketch_from.is_none() || self.modeller.sketch.is_some() || self.modeller.parked_sketch.is_some() {
            return;
        }
        let Some(path) = self.modeller.sketch_from.take() else { return };
        let still = self.active_plan.is_none() && self.active_sheet.is_none() && self.active_draft.is_none() && self.active_schedule.is_none() && self.active_doc_sheet.is_none();
        if still && self.open_plans.iter().any(|o| o.path == path) {
            self.load_view(Some(path));
        }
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
            EditEvent::PressWay { .. } => {}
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
            arrows: Vec::new(),
            ways: Vec::new(),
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
    /// roof's outline. The tools themselves, Finish and Cancel are on the ribbon, or [`Self::sketch_tools`].
    fn sketch_options(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'static, crate::app::Message>> {
        if let Some(edit) = &self.modeller.sketch.as_ref()?.surface {
            return Some(surfaces::options(edit, p, l));
        }
        let row = self.sketch_slope_row(p, l)?;
        Some(iced::widget::container(row).padding([2, 8]).into())
    }

    /// The sketch's tools as buttons, for the right pane where the ribbon does not show them: the
    /// tool that is on shows so, and Finish and Cancel end the sketch as Tab and Esc do.
    fn sketch_tools(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'static, crate::app::Message>> {
        use crate::app::Message;
        use crate::{b2::small, icons};
        use iced::widget::{column, row, Row};
        use openaec_ui::design::a11y::{Node, Role};
        use openaec_ui::design::widgets::{self as w, ButtonKind, Density};
        let sketch = self.modeller.sketch.as_ref()?;
        let look = p.look;
        let tool = |source, label: &'static str, kind| {
            let on = sketch.tool == kind;
            let node = Node::new(Role::ToggleButton, label).checked(on);
            w::with_tooltip(look, w::icon_button_with(look, source, 28.0, on, node, Some(Message::SketchTool(kind))), label, None)
        };
        let tools = Row::new()
            .spacing(4)
            .push(tool(icons::PICK, l.text("Kiezen (Esc)", "Pick (Esc)"), SketchTool::Pick))
            .push(tool(small("draw.line"), l.text("Lijn (LI)", "Line (LI)"), SketchTool::Line))
            .push(tool(small("draw.rectangle"), l.text("Rechthoek (RC)", "Rectangle (RC)"), SketchTool::Rectangle))
            .push(tool(small("draw.circle"), l.text("Cirkel (CI)", "Circle (CI)"), SketchTool::Circle))
            .push(tool(small("draw.arc"), l.text("Boog (AR)", "Arc (AR)"), SketchTool::Arc))
            .push(tool(icons::PICK_LINES, l.text("Overnemen (PK)", "Pick lines (PK)"), SketchTool::Trace))
            .push(tool(small("transform.trim"), l.text("Trimmen (TR)", "Trim (TR)"), SketchTool::Trim))
            .push(sketch.stair.then(|| tool(small("draw.polyline"), l.text("Looplijn (LP)", "Climb line (LP)"), SketchTool::Path)));
        let end = |label: &str, name: &str, kind, message| w::button_named(look, label, name, kind, Density::Compact, None, Some(message));
        let ends = row![
            end(l.text("Klaar (Tab)", "Finish (Tab)"), l.text("Schets klaar", "Finish sketch"), ButtonKind::Primary, Message::EditMode),
            end(l.text("Annuleren", "Cancel"), l.text("Schets annuleren", "Cancel sketch"), ButtonKind::Secondary, Message::SketchCancel),
        ];
        Some(column![tools.wrap(), ends.spacing(4)].spacing(6).into())
    }
}

#[cfg(test)]
mod tests;
