//! Dimensions that hold on to elements: a dimension placed in a view of the Modeller keeps, for
//! each end, the element it was clicked on, so it follows that element and can move it.
//!
//! - **Holding on.** An end clicked on a modelled element (within 50 mm of a wall, a beam, a
//!   slab's edge or an object; in a section within 50 mm of what the element cuts or shows
//!   there) keeps that element, the nearest of its points (as edit mode has them; in a section
//!   also the top of a wall and the underside of a slab) and where the end lies from that point.
//!   An end clicked elsewhere holds on to nothing.
//! - **Which part.** What the tool's choice says (see [`DimensionReference`]): the end as
//!   clicked, on the centre line of a wall (or of a beam), on the face of a wall nearer to the
//!   click (it follows the wall's thickness), or on the nearest grid line (it follows the line).
//!   In a section that holds for a wall it cuts square, a slab's face is its top or its
//!   underside, and a grid line is where it crosses the section.
//! - **Following.** After every change of the model each such end is put where its element has
//!   it now. An end whose element is gone stays where it was and the dimension shows red; when
//!   the element comes back (undo), it holds on again.
//! - **Driving.** A length typed for the picked dimension moves the element its last end holds
//!   on to (the one picked last), along the dimension, until the dimension has that length; when
//!   only its first end holds on to an element, that one moves. The other end stays.
//! - **Keeping.** A dimension set to divide equally moves what lies between its ends until all
//!   its stretches are as long as each other; a locked one keeps its stretches: what one of its
//!   points holds on to takes the others along. A grid line, and an end that holds on to nothing,
//!   stay where they are. Where that cannot be, the dimension shows red.
//! - **Plans and sections.** A floor plan's dimensions are in the model's x and y. A section's or
//!   an elevation's are in its u (along its line from its start) and v (up): an end holds on to
//!   an element by its place there, and a length typed moves the element along u or up.

use crate::ext::modeller::*;
use crate::edit::edit_points;
use crate::transform::Map;
use crate::app::{App, Message};
use crate::app::kinds::modeller::base::DimensionReference;
use crate::document::{Anchor, Keep};
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};
use iced::widget::text_input;
use iced::Element;

/// An end holds on to an element within this of it (metres).
const HOLD: f64 = 0.05;
/// In the Grids choice, an end holds on to a grid line within this of it (metres).
const GRID_REACH: f64 = 0.25;
/// In the other choices, an end that lies on a grid line (within this of it) holds on to it.
const ON_GRID: f64 = 0.002;

/// The drawing a dimension is in, as far as it matters here: how a model point lies in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Plane {
    /// A floor plan: x and y.
    Plan,
    /// A section or an elevation: u along its line from its start, v up (a level section's: to
    /// the left of its line).
    Section { from: DVec2, along: DVec2, up: DVec3 },
}

impl Plane {
    /// Where model point `p` lies in the drawing.
    pub(crate) fn project(self, p: DVec3) -> DVec2 {
        match self {
            Plane::Plan => p.truncate(),
            Plane::Section { from, along, up } => {
                let p = p - from.extend(0.0);
                DVec2::new(p.truncate().dot(along), p.dot(up))
            }
        }
    }

    /// The model step that is `step` in the drawing.
    fn lift(self, step: DVec2) -> DVec3 {
        match self {
            Plane::Plan => step.extend(0.0),
            Plane::Section { along, up, .. } => (along * step.x).extend(0.0) + up * step.y,
        }
    }
}

/// The points an end can hold on to besides the edit points, in a section: the top of a wall
/// (so a wall's height is followed), the underside of a slab's first corner, and the corners of
/// a beam's or a column's profile at both its ends.
fn section_extras(shape: &Shape) -> Vec<DVec3> {
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => vec![start.extend(base + height), end.extend(base + height)],
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => outline.first().map(|c| c.extend(top - p.total_thickness())).into_iter().collect(),
        // the corners of a beam's or a column's profile: its section's sizes follow them
        Shape::Linear(l) => match (bim_core::element::linear_axes(l), l.profile.profile()) {
            (Ok((axes, length)), Ok(profile)) => {
                let y = axes.z.cross(axes.x);
                [0.0, length].into_iter().flat_map(|at| profile.outer().iter().map(move |c| axes.origin + axes.x * c.x + y * c.y + axes.z * at)).collect()
            }
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The points of a shape in the drawing, and the direction it runs in when it has one (a wall, a
/// beam, a system: from its first point to its second; in a floor plan only).
fn frame(shape: &Shape, plane: Plane) -> (Vec<DVec2>, Option<DVec2>) {
    let (mut points, closed) = edit_points(shape);
    if matches!(plane, Plane::Section { .. }) {
        points.extend(section_extras(shape));
    }
    let plan: Vec<DVec2> = points.iter().map(|p| plane.project(*p)).collect();
    let along = match (&plan[..], closed, plane) {
        ([a, b], false, Plane::Plan) => (*b - *a).try_normalize(),
        _ => None,
    };
    (plan, along)
}

/// How far point `q` lies from segment `a`-`b`.
fn off_segment(q: DVec2, a: DVec2, b: DVec2) -> f64 {
    let r = b - a;
    let t = ((q - a).dot(r) / r.length_squared().max(1e-300)).clamp(0.0, 1.0);
    (a + r * t).distance(q)
}

/// How far `q` lies outside the plan of `shape` (0 inside its width); `None` for a shape a
/// dimension cannot hold on to.
pub(crate) fn off_shape(shape: &Shape, q: DVec2) -> Option<f64> {
    let (points, _) = frame(shape, Plane::Plan);
    match shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. }) => Some((off_segment(q, points[0], points[1]) - p.total_thickness() / 2.0).max(0.0)),
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => {
            let n = points.len();
            (0..n).map(|i| off_segment(q, points[i], points[(i + 1) % n])).min_by(f64::total_cmp)
        }
        // a stair: its line or its outline
        Shape::Planar(PlanarDef { form: PlanarForm::Stair { .. }, .. }) => points.windows(2).map(|w| off_segment(q, w[0], w[1])).min_by(f64::total_cmp),
        Shape::System(s) => Some((off_segment(q, points[0], points[1]) - s.member.max_element() / 2.0).max(0.0)),
        Shape::Linear(l) => {
            let half = l.profile.profile().map_or(0.1, |p| p.outer().iter().map(|c| c.x.abs().max(c.y.abs())).fold(0.0, f64::max));
            Some((off_segment(q, points[0], points[1]) - half).max(0.0))
        }
        Shape::Point(p) => Some((points[0].distance(q) - p.size.x.max(p.size.y) / 2.0).max(0.0)),
        Shape::Connection(_) => None,
    }
}

/// The box a shape fills in the model, as its smallest and largest corner; `None` for one a
/// dimension in a section cannot hold on to.
pub(crate) fn bounds3(shape: &Shape) -> Option<(DVec3, DVec3)> {
    let spread = |points: &[DVec3], by: DVec3| {
        let lo = points.iter().fold(DVec3::splat(f64::MAX), |m, p| m.min(*p));
        let hi = points.iter().fold(DVec3::splat(f64::MIN), |m, p| m.max(*p));
        Some((lo - by, hi + by))
    };
    match shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => {
            let half = p.total_thickness() / 2.0;
            spread(&[start.extend(*base), end.extend(base + height)], DVec3::new(half, half, 0.0))
        }
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
            let corners: Vec<DVec3> = outline.iter().flat_map(|c| [c.extend(*top), c.extend(top - p.total_thickness())]).collect();
            spread(&corners, DVec3::ZERO)
        }
        Shape::Linear(l) => {
            let half = l.profile.profile().map_or(0.1, |p| p.outer().iter().map(|c| c.x.abs().max(c.y.abs())).fold(0.0, f64::max));
            spread(&[l.start, l.end], DVec3::splat(half))
        }
        Shape::Point(p) => spread(&[p.at], p.size.abs() / 2.0),
        _ => None,
    }
}

/// The point (`u`, `v`) of an upright section, held on to element `id` of `shape`: to its point at
/// that height, else to the nearest one.
pub(crate) fn hold_height(plane: Plane, id: u64, shape: &Shape, u: f64, v: f64) -> ([f64; 2], Option<Anchor>) {
    let (points, _) = frame(shape, plane);
    let nearest = (0..points.len()).min_by(|a, b| (points[*a].y - v).abs().total_cmp(&(points[*b].y - v).abs()));
    ([u, v], nearest.map(|point| Anchor { element: id, point, offset: [u - points[point].x, v - points[point].y], lost: false, side: 0, grid: false }))
}

/// The box `shape` fills of a section, seen along it: its lower left and upper right corner.
pub(crate) fn box_in(shape: &Shape, plane: Plane) -> Option<(DVec2, DVec2)> {
    let (lo, hi) = bounds3(shape)?;
    let corners = (0..8).map(|k| DVec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z }));
    let seen: Vec<DVec2> = corners.map(|c| plane.project(c)).collect();
    let min = seen.iter().fold(DVec2::splat(f64::MAX), |m, p| m.min(*p));
    let max = seen.iter().fold(DVec2::splat(f64::MIN), |m, p| m.max(*p));
    Some((min, max))
}

/// How far `q` lies from what `shape` fills of a section (0 inside it), and how large that is: the
/// box of the shape seen along the section.
pub(crate) fn off_section(shape: &Shape, plane: Plane, q: DVec2) -> Option<(f64, f64)> {
    let (min, max) = box_in(shape, plane)?;
    let off = DVec2::new((min.x - q.x).max(q.x - max.x).max(0.0), (min.y - q.y).max(q.y - max.y).max(0.0)).length();
    Some((off, (max.x - min.x) * (max.y - min.y)))
}

/// The thickness of a wall's shape: what its faces stand apart; `None` for any other.
fn wall_thickness(shape: &Shape) -> Option<f64> {
    match shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. }) => Some(p.total_thickness()),
        _ => None,
    }
}

/// How far the left face (`side` 1) or the right face (-1) of a wall lies from its middle line in
/// the drawing; `None` for any other shape, and for no side.
fn face_step(shape: &Shape, plane: Plane, side: i8) -> Option<DVec2> {
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = shape else { return None };
    let half = wall_thickness(shape)? / 2.0 * f64::from(side.signum());
    let out = (*end - *start).try_normalize()?.perp() * half;
    (side != 0).then(|| match plane {
        Plane::Plan => out,
        Plane::Section { along, up, .. } => DVec2::new(out.dot(along), out.dot(up.truncate())),
    })
}

#[easy_ext::ext(DimRefsExt)]
pub impl App {
    /// The drawing of `view` as far as dimensions go; `None` for a view that is neither a floor
    /// plan nor a section.
    fn dimension_plane(&self, view: &str) -> Option<Plane> {
        if self.document.plan(view).is_some() {
            return Some(Plane::Plan);
        }
        let s = self.document.section(view).filter(|s| !s.is_isometric())?;
        let (along, _) = s.axes();
        Some(Plane::Section { from: DVec2::from_array(s.from), along: DVec2::from_array(along), up: DVec3::from_array(s.frame()[2]) })
    }

    /// What a dimension's end at `q` (the drawing's coordinates) would hold on to in `view`:
    /// where the end then lies (on the centre line, the face or the grid line the tool's choice
    /// says), and the anchor. The element it lies on, the nearest of its points, and where it lies
    /// from that point; or the nearest grid line, in the Grids choice.
    fn hold_at(&self, view: &str, q: [f64; 2]) -> Option<([f64; 2], Anchor)> {
        self.hold_in(self.dimension_plane(view)?, self.modeller.dimension_reference, q)
    }

    /// What an end at `q` of the model's x and y would hold on to in a floor plan, as clicked.
    fn anchor_at(&self, q: [f64; 2]) -> Option<Anchor> {
        self.hold_in(Plane::Plan, DimensionReference::AsClicked, q).map(|(_, anchor)| anchor)
    }

    /// [`hold_at`](Self::hold_at) in `plane` with `choice`.
    fn hold_in(&self, plane: Plane, choice: DimensionReference, q: [f64; 2]) -> Option<([f64; 2], Anchor)> {
        let q = DVec2::from_array(q);
        if choice == DimensionReference::Grids {
            return self.hold_on_grid(plane, q, GRID_REACH);
        }
        // an end put on a grid line (the click lands on one) holds on to it, unless it lies on
        // an element as well: then that is what it measures
        let on_grid = || self.hold_on_grid(plane, q, ON_GRID);
        let project = self.modeller.model.grid;
        let found = self
            .modeller
            .model
            .iter()
            .filter_map(|e| {
                let shape = e.shape_in_project(&project);
                let (off, size) = match plane {
                    Plane::Plan => (off_shape(&shape, q)?, 0.0),
                    section => off_section(&shape, section, q)?,
                };
                (off <= HOLD).then_some((e.id, shape, (off, size)))
            })
            .min_by(|a, b| a.2.0.total_cmp(&b.2.0).then(a.2.1.total_cmp(&b.2.1)))
            .map(|(id, shape, _)| (id, shape));
        let Some((id, shape)) = found else { return on_grid() };
        let (points, along) = frame(&shape, plane);
        let point = (0..points.len()).min_by(|a, b| points[*a].distance(q).total_cmp(&points[*b].distance(q)))?;
        let from = q - points[point];
        let (mut offset, mut side, mut at) = match along {
            Some(u) => ([from.dot(u), from.dot(u.perp())], 0_i8, q),
            None => (from.to_array(), 0_i8, q),
        };
        if let Some(u) = along {
            match (choice, wall_thickness(&shape)) {
                (DimensionReference::Centre, _) => offset[1] = 0.0,
                (DimensionReference::Faces, Some(t)) => {
                    side = if offset[1] >= 0.0 { 1 } else { -1 };
                    offset[1] = f64::from(side) * t / 2.0;
                }
                _ => {}
            }
            at = points[point] + u * offset[0] + u.perp() * offset[1];
        }
        if let Plane::Section { along: line, .. } = plane {
            match &shape {
                // a wall the section cuts square: its centre line, or the face on this side of it
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) if (*end - *start).normalize_or_zero().dot(line).abs() < 1e-3 => match choice {
                    DimensionReference::Centre => (offset[0], at.x) = (0.0, points[point].x),
                    DimensionReference::Faces => {
                        let left = face_step(&shape, plane, 1).map_or(0.0, |s| s.x);
                        side = if (left >= 0.0) == (from.x >= 0.0) { 1 } else { -1 };
                        (offset[0], at.x) = (0.0, points[point].x + left * f64::from(side));
                    }
                    _ => {}
                },
                // a slab: its top or its underside, whichever is nearer
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) if choice == DimensionReference::Faces => {
                    let point = (0..points.len()).min_by(|a, b| (points[*a].y - q.y).abs().total_cmp(&(points[*b].y - q.y).abs()))?;
                    return Some(([q.x, points[point].y], Anchor { element: id.0, point, offset: [q.x - points[point].x, 0.0], lost: false, side: 0, grid: false }));
                }
                _ => {}
            }
        }
        Some((at.to_array(), Anchor { element: id.0, point, offset, lost: false, side, grid: false }))
    }

    /// Where grid line `g` crosses an upright section, along the section's line; `None` when it
    /// runs along the section, or in a level one.
    fn grid_across(&self, plane: Plane, g: &bim_core::GridDef) -> Option<f64> {
        let Plane::Section { from, along, up } = plane else { return None };
        let way = (g.end - g.start).try_normalize()?;
        let square = way.dot(along.perp());
        (up.z.abs() > 0.5 && square.abs() > 1e-3).then(|| {
            let start = g.start - from;
            (start - way * (start.dot(along.perp()) / square)).dot(along)
        })
    }

    /// The end on the grid line nearest to `q` within `reach`: its foot there. In a section the
    /// line stands upright where it crosses it, and the end keeps its height.
    fn hold_on_grid(&self, plane: Plane, q: DVec2, reach: f64) -> Option<([f64; 2], Anchor)> {
        if plane != Plane::Plan {
            let crossings = self.modeller.model.grids().iter().enumerate().filter_map(|(i, g)| Some((i, self.grid_across(plane, g)?)));
            let (index, u) = crossings.filter(|(_, u)| (u - q.x).abs() <= reach).min_by(|a, b| (a.1 - q.x).abs().total_cmp(&(b.1 - q.x).abs()))?;
            return Some(([u, q.y], Anchor { element: index as u64, point: 0, offset: [0.0, q.y], lost: false, side: 0, grid: true }));
        }
        let (index, g, _) = self
            .modeller
            .model
            .grids()
            .iter()
            .enumerate()
            .map(|(i, g)| (i, g, g.course().at(g.course().nearest(q)).distance(q)))
            .filter(|(_, _, off)| *off <= reach)
            .min_by(|a, b| a.2.total_cmp(&b.2))?;
        let course = g.course();
        let part = course.nearest(q);
        // (how far along it, in metres)
        let (at, t) = (course.at(part), part * course.length());
        Some((at.to_array(), Anchor { element: index as u64, point: 0, offset: [t, 0.0], lost: false, side: 0, grid: true }))
    }

    /// What a dimension's end at `q` holds on to in `view`, for a point that is added to it: where
    /// it lies after all, and its anchor. Nothing outside the Modeller.
    fn hold_reference(&self, view: &str, q: [f64; 2]) -> ([f64; 2], Option<Anchor>) {
        if !self.modeller.in_modeller {
            return (q, None);
        }
        self.hold_at(view, q).map_or((q, None), |(at, anchor)| (at, Some(anchor)))
    }

    /// Every point of a dimension of `view` holds on to what lies there, or lets go of it and
    /// stays where it is.
    fn hold_dimension(&mut self, view: &str, index: usize, on: bool) {
        let Some(d) = self.document.view_marks(view).and_then(|(d, _)| d.get(index)) else { return };
        let points: Vec<_> = d.references().map(|(q, _)| if on { self.hold_reference(view, q) } else { (q, None) }).collect();
        let Some(d) = self.document.dimension_mut(view, index) else { return };
        // (loose from the model it has nothing to move)
        d.lock(false);
        for (i, (at, anchor)) in points.into_iter().enumerate() {
            if let Some((q, held)) = d.reference_mut(i) {
                (*q, *held) = (at, anchor);
            }
        }
        d.order_references();
    }

    /// Where an anchor's end lies now; `None` when its element (or grid line) is gone.
    fn anchored(&self, plane: Plane, anchor: &Anchor) -> Option<[f64; 2]> {
        let [a, b] = anchor.offset;
        if anchor.grid {
            let g = self.modeller.model.grids().get(usize::try_from(anchor.element).ok()?)?;
            if plane != Plane::Plan {
                return Some([self.grid_across(plane, g)?, b]);
            }
            let course = g.course();
            let part = a / course.length().max(1e-9);
            return Some((course.at(part) + course.way(part).perp() * b).to_array());
        }
        let e = self.modeller.model.get(ElementId(anchor.element))?;
        let shape = e.shape_in_project(&self.modeller.model.grid);
        let (points, along) = frame(&shape, plane);
        let at = *points.get(anchor.point)?;
        // a face keeps to the wall's face when its thickness changes
        if let (Plane::Section { .. }, Some(step)) = (plane, face_step(&shape, plane, anchor.side)) {
            return Some((at + step + DVec2::new(a, b)).to_array());
        }
        let b = match (anchor.side, wall_thickness(&shape)) {
            (0, _) | (_, None) => b,
            (side, Some(t)) => f64::from(side.signum()) * t / 2.0,
        };
        Some(match along {
            Some(u) => at + u * a + u.perp() * b,
            None => at + DVec2::new(a, b),
        }
        .to_array())
    }

    /// See [`App::hold_drawing`]: the face of a wall goes before a corner that lies at the same
    /// station (it follows the wall's thickness), then what lies nearest to the end.
    fn hold_drawing_impl(&mut self, view: &str, members: &[ElementId]) {
        let Some(plane) = self.dimension_plane(view) else { return };
        let grid = self.modeller.model.grid;
        let shapes: Vec<(ElementId, Shape)> = members.iter().filter_map(|id| Some((*id, self.modeller.model.get(*id)?.shape_in_project(&grid)))).collect();
        let hold = |q: DVec2, axis: DVec2| -> Option<Anchor> {
            let mut best: Option<((u8, f64), Anchor)> = None;
            for (id, shape) in &shapes {
                let (points, along) = frame(shape, plane);
                for side in [0_i8, 1, -1] {
                    let step = match (side, face_step(shape, plane, side)) {
                        (0, _) => DVec2::ZERO,
                        // a face square to what is measured
                        (_, Some(step)) if step.length() > 1e-6 && (step.normalize().dot(axis).abs() - 1.0).abs() < 1e-9 => step,
                        _ => continue,
                    };
                    for (point, at) in points.iter().enumerate() {
                        let from = q - (*at + step);
                        if from.dot(axis).abs() > 0.0015 {
                            continue;
                        }
                        let offset = match along {
                            Some(u) => [from.dot(u), (from + step).dot(u.perp())],
                            None => from.to_array(),
                        };
                        let rank = (u8::from(side == 0), from.length());
                        if best.as_ref().is_none_or(|(r, _)| rank.0 < r.0 || rank.0 == r.0 && rank.1 < r.1) {
                            best = Some((rank, Anchor { element: id.0, point, offset, lost: false, side, grid: false }));
                        }
                    }
                }
            }
            best.map(|(_, anchor)| anchor)
        };
        let mut held = Vec::new();
        for (k, d) in self.document.view_marks(view).map_or(&[][..], |(d, _)| d).iter().enumerate() {
            let axis = DVec2::from_array(d.axis());
            held.extend(d.references().enumerate().filter(|(_, (_, a))| a.is_none()).filter_map(|(i, (q, _))| Some((k, i, hold(DVec2::from_array(q), axis)?))));
        }
        for (k, i, anchor) in held {
            if let Some((_, slot)) = self.document.dimension_mut(view, k).and_then(|d| d.reference_mut(i)) {
                *slot = Some(anchor);
            }
        }
    }

    /// The dimension added last to view `view`: its ends hold on to the modelled elements they
    /// lie on (and lie on the part of them that the tool's choice says). Nothing outside the
    /// Modeller, or in a view that is neither a floor plan nor a section.
    fn anchor_last_dimension_impl(&mut self, view: &str) {
        if !self.modeller.in_modeller || self.modeller.model.is_empty() || self.dimension_plane(view).is_none() {
            return;
        }
        let Some((dimensions, _)) = self.document.view_marks(view) else { return };
        let Some((index, d)) = dimensions.iter().enumerate().next_back() else { return };
        let held: Vec<_> = d.references().map(|(q, _)| self.hold_at(view, q)).collect();
        if let Some(d) = self.document.dimension_mut(view, index) {
            for (i, held) in held.into_iter().enumerate() {
                if let (Some((at, anchor)), Some((end, slot))) = (held, d.reference_mut(i)) {
                    *end = at;
                    *slot = Some(anchor);
                }
            }
        }
    }

    /// After a change of the model: every end of a dimension, in a floor plan or a section, that
    /// holds on to an element goes where the element has it now; one whose element is gone is
    /// marked.
    fn follow_dimensions(&mut self) {
        let views: Vec<String> = self.document.plans().iter().map(|p| p.path.clone()).chain(self.document.sections().iter().map(|s| s.path.clone())).collect();
        for view in views {
            let Some(plane) = self.dimension_plane(&view) else { continue };
            let Some((dimensions, _)) = self.document.view_marks(&view) else { continue };
            let mut moves = Vec::new();
            for (k, d) in dimensions.iter().enumerate() {
                for (i, (_, anchor)) in d.references().enumerate() {
                    if let Some(anchor) = anchor {
                        moves.push((k, i, self.anchored(plane, &anchor)));
                    }
                }
            }
            let touched: std::collections::BTreeSet<usize> = moves.iter().map(|m| m.0).collect();
            for (k, i, resolved) in moves {
                let Some(d) = self.document.dimension_mut(&view, k) else { continue };
                let Some((at, Some(anchor))) = d.reference_mut(i) else { continue };
                anchor.lost = resolved.is_none();
                if let Some(q) = resolved { *at = q; }
            }
            for k in touched {
                if let Some(d) = self.document.dimension_mut(&view, k) { d.order_references(); }
            }
        }
    }

    /// Dimension `index` of `view` divides equally, or is locked (`equal` false), from now on;
    /// what it already is, it is no longer.
    fn toggle_keep(&mut self, view: &str, index: usize, equal: bool) {
        let Some(d) = self.document.dimension_mut(view, index) else { return };
        match (equal, d.keep().cloned()) {
            (true, Some(Keep::Equal)) => { d.divide_equally(false); }
            (true, _) => { d.divide_equally(true); }
            (false, now) => d.lock(!matches!(now, Some(Keep::Locked(_)))),
        }
        self.keep_dimensions();
    }

    /// Moves what the dimensions hold on to until each keeps what it is to keep. A dimension can
    /// move what another one keeps: a few rounds settle those, and what does not settle shows red.
    fn keep_dimensions(&mut self) {
        const ROUNDS: usize = 4;
        let views: Vec<String> = self.document.plans().iter().map(|p| p.path.clone()).chain(self.document.sections().iter().map(|s| s.path.clone())).collect();
        let mut kept: Vec<(String, usize)> = Vec::new();
        for view in views {
            let Some((dimensions, _)) = self.document.view_marks(&view) else { continue };
            kept.extend(dimensions.iter().enumerate().filter(|(_, d)| d.keep().is_some()).map(|(k, _)| (view.clone(), k)));
        }
        if kept.is_empty() {
            return;
        }
        let (picked, mark, refusal) = (self.selected_modelled(), self.mark_pick, self.modeller.refusal);
        let mut any = false;
        for _ in 0..ROUNDS {
            let mut moved = false;
            for (view, k) in &kept {
                for (element, step) in self.kept_steps(view, *k) {
                    moved |= !self.transform_elements(&[element], &Map::Shift(step), false).is_empty();
                }
            }
            any |= moved;
            if !moved {
                break;
            }
        }
        for (view, k) in &kept {
            if let Some(d) = self.document.dimension_mut(view, *k).filter(|d| !d.broken()) {
                d.lock_again();
            }
        }
        if any {
            if picked.is_empty() {
                self.sel.clear();
                self.selection_changed();
            } else {
                self.select_modelled_all(&picked);
            }
            self.mark_pick = mark;
            self.modeller.refusal = refusal;
        }
    }

    /// The elements that have to move for dimension `index` of `view` to keep what it is to
    /// keep, and how far.
    fn kept_steps(&self, view: &str, index: usize) -> Vec<(ElementId, DVec3)> {
        let Some(plane) = self.dimension_plane(view) else { return Vec::new() };
        let Some(d) = self.document.view_marks(view).and_then(|(d, _)| d.get(index)) else { return Vec::new() };
        let held: Vec<Option<ElementId>> = d.references().map(|(_, a)| a.filter(|a| !a.lost && !a.grid).map(|a| ElementId(a.element))).collect();
        let moves = d.kept_moves(&|i| held[i].is_none());
        // an element a point that stays holds on to stays with it
        let stays: Vec<ElementId> = held.iter().enumerate().filter(|(i, _)| !moves.iter().any(|(m, _)| m == i)).filter_map(|(_, e)| *e).collect();
        let axis = DVec2::from_array(d.axis());
        let mut steps: Vec<(ElementId, DVec3)> = Vec::new();
        for (i, by) in moves {
            if let Some(e) = held[i].filter(|e| !stays.contains(e) && !steps.iter().any(|(o, _)| o == e)) {
                steps.push((e, plane.lift(axis * by)));
            }
        }
        steps
    }

    /// Gives dimension `index` of view `view` the length `length` (metres): the element its last
    /// end holds on to moves along the dimension (else the one its first end holds on to). False
    /// when it holds on to nothing that is, or the length is not above zero.
    fn set_dimension_length(&mut self, view: &str, index: usize, length: f64) -> bool {
        let Some(plane) = self.dimension_plane(view) else { return false };
        let Some(d) = self.document.view_marks(view).and_then(|(d, _)| d.get(index)) else { return false };
        // (a chain of more references has no one length to type; a dimension of two that
        // measures level or plumb does, along the way it measures)
        if d.references().count() > 2 || !(length.is_finite() && length > 0.0) {
            return false;
        }
        let Some(along) = DVec2::from_array(d.axis()).try_normalize() else { return false };
        let grow = length - d.length();
        let held = |end: usize| d.anchors[end].filter(|a| !a.lost && !a.grid).map(|a| ElementId(a.element));
        // the last end moves away from the first; the first away from the last
        let (element, step, end) = match (held(1), held(0)) {
            (Some(e), other) if other != Some(e) => (e, along * grow, 1),
            (None, Some(e)) => (e, -along * grow, 0),
            _ => return false,
        };
        // (a locked one is locked at the length typed)
        if let Some(d) = self.document.dimension_mut(view, index) {
            d.lock_length(end, length);
        }
        self.modeller.refusal = None;
        self.transform_elements(&[element], &Map::Shift(plane.lift(step)), false);
        self.modeller.refusal.is_none()
    }

    /// Enter in the field of the picked dimension: the length typed moves its element.
    fn apply_dimension_value(&mut self) {
        let Some(text) = self.modeller.dimension_value.take() else { return };
        let (Some(view), Some(crate::app::drawings::marks::MarkPick::Dimension(k))) = (self.shown_view().map(str::to_string), self.mark_pick) else { return };
        if let Some(length) = crate::document::parse_elevation(&text) {
            self.set_dimension_length(&view, k, length);
        }
    }

    /// The field of the picked dimension in the view's bar: its length, to type another over.
    /// `None` when it holds on to no element, so no length can move anything.
    fn dimension_value_field_impl(&self, view: &str, index: usize) -> Option<Element<'static, Message>> {
        let d = self.document.view_marks(view)?.0.get(index)?;
        if d.references().count() > 2 { return None; }
        d.anchors.iter().flatten().find(|a| !a.lost && !a.grid)?;
        let value = self.modeller.dimension_value.clone().unwrap_or_else(|| format!("{:.3}", d.length()));
        Some(text_input("", &value).on_input(Message::DimensionValue).on_submit(Message::DimensionValueApply).size(12).padding([3, 6]).width(72).into())
    }
}
