//! An opening (sparing) as an element of its own: what the concrete, masonry or timber of a wall
//! is left out for, such as the opening a frame is set in.
//!
//! It is a point element ([`crate::PointDef`]) that cuts, as a door and a window are
//! ([`crate::OpeningKind::Void`]), with a [`VoidForm`] on its element. Its size is its clear width
//! and height and, across the wall, the wall's thickness; the form gives its draft (lossing): how
//! much wider it is at one face of the wall than at the other, on every side, so that its mould
//! comes out.
//!
//! An opening may be made for a door or a window ([`VoidForm::around`]). It then follows it: it
//! stands around it with a clearance on its sides and over it (and under it for a window), and
//! moves and grows with it ([`Model::fit_voids`]). A door or a window that stands within an opening
//! cuts nothing of its own.

//!
//! An opening may lie ([`VoidForm::lying`]): it goes down through a level floor. Its size is then
//! its width, its length in plan and, upright, the thickness of the floor, and it stands with the
//! middle of its foot on the underside. It is square to its faces or round ([`VoidForm::round`]),
//! in a wall as in a floor: its width is then its diameter.
//!
//! One that lies may be a shaft ([`VoidForm::shaft`]): it keeps the height it was given, and goes
//! through every level floor it meets on its way.

use crate::element::{Element, Opening, OpeningKind, PlanarDef, PlanarForm, PointDef, Shape};
use crate::predicates::{point_in_ring, Inside};
use crate::model::{Kind, Model, STANDS_IN};
use crate::solid::{Face, Solid};
use crate::{ElementId, Refusal, LINEAR_TOLERANCE};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// How thick the faces of an opening are shown (metres): it is nothing but its sides.
const SHEET: f64 = 0.003;
/// In how many sides a round opening is made.
const ROUND: usize = 72;

/// What an opening is besides its place and its size.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct VoidForm {
    /// How much further out each of its sides lies at its wide face than at its narrow one
    /// (metres over the thickness of the wall); 0: straight through.
    #[serde(default)]
    pub draft: f64,
    /// Its wide face is the one to the left of the way its width runs; else the one to the right
    /// (the exterior of the wall it was placed in). Of one in a floor: the underside, else the top.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
    /// The space it keeps around the door or window it is made for (metres).
    #[serde(default)]
    pub clearance: f64,
    /// The door or window it is made for, and follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<ElementId>,
    /// It goes down through a floor, and not across a wall.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lying: bool,
    /// It is round: its width is its diameter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
    /// It is a shaft: from its foot to its top it goes through every floor, instead of being as
    /// high as the one it lies in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shaft: bool,
}

impl VoidForm {
    /// Its draft as an angle (radians) in a wall `thickness` thick.
    pub fn angle(&self, thickness: f64) -> f64 {
        self.draft.atan2(thickness)
    }

    /// Of an opening of `size`: how far it goes through what it is cut in.
    pub fn through(&self, size: DVec3) -> f64 {
        if self.lying { size.z } else { size.y }
    }
}

/// A solid between two rings of as many corners, `a` and `b`: seen from `b`, both run
/// counter-clockwise.
fn between(a: Vec<DVec3>, b: Vec<DVec3>) -> Result<Solid, Refusal> {
    let count = a.len() as u32;
    let positions = a.into_iter().chain(b).collect();
    let mut faces = vec![Face { rings: vec![(0..count).rev().collect()] }, Face { rings: vec![(count..2 * count).collect()] }];
    faces.extend((0..count).map(|k| {
        let n = (k + 1) % count;
        Face { rings: vec![vec![k, n, n + count, k + count]] }
    }));
    let solid = Solid { positions, faces };
    solid.check()?;
    Ok(solid)
}

/// The wall of a tube: outside the rings `outer` and inside the rings `inner`, each at its one end
/// and at its other, which run as those of [`between`].
fn tube(outer: [Vec<DVec3>; 2], inner: [Vec<DVec3>; 2]) -> Result<Solid, Refusal> {
    let n = outer[0].len() as u32;
    let [a, b] = outer;
    let [c, d] = inner;
    let positions = a.into_iter().chain(b).chain(c).chain(d).collect();
    let mut faces = vec![
        Face { rings: vec![(0..n).rev().collect(), (2 * n..3 * n).collect()] },
        Face { rings: vec![(n..2 * n).collect(), (3 * n..4 * n).rev().collect()] },
    ];
    for k in 0..n {
        let next = (k + 1) % n;
        faces.push(Face { rings: vec![vec![k, next, next + n, k + n]] });
        faces.push(Face { rings: vec![vec![k + 2 * n, k + 3 * n, next + 3 * n, next + 2 * n]] });
    }
    let solid = Solid { positions, faces };
    solid.check()?;
    Ok(solid)
}

/// An opening in its place: the middle of its foot `at` on the middle of a wall `thickness` thick
/// that runs `along`, its clear `width` and `height`, and how much each side lies further out at
/// the right face (`right`) and at the left one (`left`), one of which is 0. In a floor its height
/// lies in plan (`up`), its left face is the underside and its right one the top.
struct Frustum {
    at: DVec3,
    along: DVec3,
    up: DVec3,
    across: DVec3,
    round: bool,
    thickness: f64,
    width: f64,
    height: f64,
    left: f64,
    right: f64,
}

impl Frustum {
    /// Opening `p` with `form` in a wall or a floor `thickness` thick: the middle of its foot at
    /// `at` (on the middle of the wall, or on the underside of the floor), its width along `along`.
    fn new(p: &PointDef, form: &VoidForm, at: DVec3, along: DVec2, thickness: f64) -> Self {
        let (left, right) = if form.left { (form.draft, 0.0) } else { (0.0, form.draft) };
        let (run, width) = (along.extend(0.0), p.size.x);
        let (at, up, height) = if form.lying {
            let up = along.perp().extend(0.0);
            let length = if form.round { width } else { p.size.y };
            (at + DVec3::Z * (thickness / 2.0) - up * (length / 2.0), up, length)
        } else {
            (at, DVec3::Z, if form.round { width } else { p.size.z })
        };
        Self { at, along: run, up, across: run.cross(up), round: form.round, thickness, width, height, left, right }
    }

    /// Its corners at `y` across the wall, made smaller by `less` on every side.
    fn ring(&self, y: f64, less: f64) -> Vec<DVec3> {
        let (lo, hi) = self.rectangle(y, less);
        if !self.round {
            return self.corners(y, lo, hi);
        }
        let (middle, radius) = ((lo + hi) / 2.0, (hi.x - lo.x) / 2.0);
        (0..ROUND)
            .map(|k| {
                let q = middle + DVec2::from_angle(std::f64::consts::TAU * k as f64 / ROUND as f64) * radius;
                self.at + self.along * q.x + self.up * q.y + self.across * y
            })
            .collect()
    }

    /// Its rectangle at `y` across the wall (from the left face at −half its thickness to the
    /// right one), made smaller by `less` on every side: the lowest left corner and the highest
    /// right one, along the wall and up.
    fn rectangle(&self, y: f64, less: f64) -> (DVec2, DVec2) {
        let t = y / self.thickness + 0.5;
        let out = self.left + (self.right - self.left) * t - less;
        (DVec2::new(-self.width / 2.0 - out, -out), DVec2::new(self.width / 2.0 + out, self.height + out))
    }

    fn corners(&self, y: f64, lo: DVec2, hi: DVec2) -> Vec<DVec3> {
        [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)].map(|p| self.at + self.along * p.x + self.up * p.y + self.across * y).to_vec()
    }

    /// What lies in it from `from` to `to`, measured through it from its left face (in a floor its
    /// underside).
    fn piece(&self, from: f64, to: f64) -> Result<Solid, Refusal> {
        let [a, b] = [from, to].map(|t| self.ring(t - self.thickness / 2.0, 0.0));
        between(a, b)
    }

    /// What it takes out of its wall, going on `spare` past either face.
    fn solid(&self, spare: f64) -> Result<Solid, Refusal> {
        let ends = [-self.thickness / 2.0 - spare, self.thickness / 2.0 + spare];
        let [a, b] = ends.map(|y| {
            let (lo, hi) = self.rectangle(y, 0.0);
            (hi.cmpgt(lo + LINEAR_TOLERANCE).all()).then(|| self.ring(y, 0.0)).ok_or(Refusal::NotPositive)
        });
        between(a?, b?)
    }

    /// Its four sides, as sheets that lie within it.
    fn sides(&self) -> Result<Vec<Solid>, Refusal> {
        let ends = [-self.thickness / 2.0, self.thickness / 2.0];
        let rectangles = ends.map(|y| (y, self.rectangle(y, 0.0), self.rectangle(y, SHEET)));
        if rectangles.iter().any(|(_, _, (lo, hi))| hi.cmple(*lo + LINEAR_TOLERANCE).any()) {
            return Err(Refusal::NotPositive);
        }
        if self.round {
            return Ok(vec![tube(ends.map(|y| self.ring(y, 0.0)), ends.map(|y| self.ring(y, SHEET)))?]);
        }
        // the foot and the head over the whole width, the jambs between them
        (0..4)
            .map(|side| {
                let [a, b] = rectangles.map(|(y, (lo, hi), (inner_lo, inner_hi))| {
                    let (from, to) = match side {
                        0 => (lo, DVec2::new(hi.x, inner_lo.y)),
                        1 => (DVec2::new(lo.x, inner_hi.y), hi),
                        2 => (DVec2::new(lo.x, inner_lo.y), DVec2::new(inner_lo.x, inner_hi.y)),
                        _ => (DVec2::new(inner_hi.x, inner_lo.y), DVec2::new(hi.x, inner_hi.y)),
                    };
                    self.corners(y, from, to)
                });
                between(a, b)
            })
            .collect()
    }
}

/// The sides of opening `p` with form `form`, as they are shown: the wall it stands in is
/// `p.size.y` thick.
pub(crate) fn sides(p: &PointDef, form: &VoidForm) -> Result<Vec<Solid>, Refusal> {
    let positive = [p.size.x, p.size.y, p.size.z].iter().all(|v| crate::positive(*v)) && form.draft >= 0.0 && form.draft.is_finite();
    if !positive {
        return Err(Refusal::NotPositive);
    }
    Frustum::new(p, form, p.at, DVec2::from_angle(p.rotation), form.through(p.size)).sides()
}

/// What lies in opening `p` with form `form` from `from` to `to`, measured through it.
pub(crate) fn filled(p: &PointDef, form: &VoidForm, from: f64, to: f64) -> Result<Solid, Refusal> {
    let positive = [p.size.x, p.size.y, p.size.z, to - from].iter().all(|v| crate::positive(*v)) && form.draft >= 0.0 && form.draft.is_finite();
    if !positive {
        return Err(Refusal::NotPositive);
    }
    Frustum::new(p, form, p.at, DVec2::from_angle(p.rotation), form.through(p.size)).piece(from, to)
}

impl Element {
    /// The form of an opening (a straight one when none is given); `None` for any other element.
    pub fn void_form(&self) -> Option<VoidForm> {
        matches!(self.shape, Shape::Point(PointDef { opening: Some(OpeningKind::Void), .. })).then(|| self.void.unwrap_or_default())
    }
}

/// The line, the base and the thickness of a wall.
fn wall_of(e: &Element) -> Option<(DVec2, DVec2, f64, f64)> {
    match &e.shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => Some((*start, (*end - *start).try_normalize()?, *base, p.total_thickness())),
        Shape::System(s) if !s.lies() => Some((s.start, (s.end - s.start).try_normalize()?, s.base, s.member.max_element())),
        _ => None,
    }
}

/// The corners in plan of opening `p`, of `form`, about `at`, as wide as its wide face.
fn feet(p: &PointDef, form: &VoidForm, at: DVec2) -> [DVec2; 4] {
    let x = DVec2::from_angle(p.rotation);
    let half = p.size.truncate() / 2.0 + DVec2::splat(form.draft.max(0.0));
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| at + x * (a * half.x) + x.perp() * (b * half.y))
}

/// The top and the thickness of a level slab.
pub(crate) fn slab_of(e: &Element) -> Option<(f64, f64)> {
    match &e.shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { top, slope: None, .. }, .. }) => Some((*top, p.total_thickness())),
        _ => None,
    }
}

impl Model {
    /// The top and the thickness of `slab` for opening `e`, in the frame of the slab's tile: of a
    /// sloping one from the highest of its top to the lowest of its underside where the opening is.
    pub fn slab_through(&self, slab: &Element, e: &Element) -> Option<(f64, f64)> {
        if let Some(level) = slab_of(slab) {
            return Some(level);
        }
        let (Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }), None, None, Shape::Point(p)) = (&slab.shape, &slab.surface, &slab.fitted, &e.shape) else { return None };
        let at = (p.at + self.grid.offset(e.tile, slab.tile)).truncate();
        let corners = feet(p, &e.void_form()?, at);
        let height = |(point, normal, _): (DVec3, DVec3, Vec<DVec2>), most: fn(f64, f64) -> f64| {
            let z = |q: &DVec2| point.z - (*q - point.truncate()).dot(normal.truncate()) / normal.z;
            (normal.z > 0.05).then(|| corners.iter().map(z).reduce(most)).flatten()
        };
        let (top, foot) = (height(self.topside(slab, slab)?, f64::max)?, height(self.underside(slab, slab)?, f64::min)?);
        Some((top, top - foot))
    }

    /// Whether opening `e` goes down through `slab`: a floor, roof or ceiling, level or sloping, with the
    /// middle of the opening within its outline and the opening at its height.
    pub fn lies_in(&self, slab: &Element, e: &Element) -> bool {
        let Some(form) = e.void_form().filter(|f| f.lying) else { return false };
        let (Some((top, thickness)), Shape::Point(p)) = (self.slab_through(slab, e), &e.shape) else { return false };
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, bulges, .. }, .. }) = &slab.shape else { return false };
        if !crate::tilt::same(e.tilt.as_ref(), slab.tilt.as_ref()) {
            return false;
        }
        let at = p.at + self.grid.offset(e.tile, slab.tile);
        at.z < top - LINEAR_TOLERANCE && at.z + form.through(p.size) > top - thickness + LINEAR_TOLERANCE && point_in_ring(at.truncate(), &crate::element::bowed(outline, bulges)) != Inside::Outside
    }

    /// From where to where a shaft at `e` would go: the underside of the lowest and the top of the
    /// highest level floor over or under its middle, in project coordinates.
    pub fn shaft_span(&self, e: &Element) -> Option<(f64, f64)> {
        let Shape::Point(p) = &e.shape else { return None };
        let spans = self.near_element(Kind::Slab, e, 0.0).into_iter().filter_map(|slab| {
            let (top, thickness) = self.slab_through(slab, e)?;
            // (an opening as high as this one floor)
            let mut here = e.clone();
            here.void = Some(e.void_form().map(|f| VoidForm { lying: true, ..f })?);
            let z = top - thickness - self.grid.offset(e.tile, slab.tile).z;
            here.shape = Shape::Point(PointDef { at: p.at.truncate().extend(z), size: DVec3::new(p.size.x, p.size.y, thickness), ..p.clone() });
            let origin = self.grid.origin(slab.tile).z;
            self.lies_in(slab, &here).then_some((origin + top - thickness, origin + top))
        });
        spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The opening elements that go down through `slab`.
    pub fn floor_voids(&self, slab: &Element) -> Vec<ElementId> {
        if !matches!(slab.shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. })) {
            return Vec::new();
        }
        self.near_element(Kind::Opening, slab, 0.0).into_iter().filter(|e| self.lies_in(slab, e)).map(|e| e.id).collect()
    }

    /// The definition of slab `e` with the openings that go through it as holes of its own (as wide
    /// as their wide face), for what is laid in it: its bars. `None` without openings.
    pub fn slab_with_voids(&self, e: &Element) -> Option<PlanarDef> {
        let voids = self.floor_voids(e);
        let Shape::Planar(p) = &e.shape else { return None };
        if voids.is_empty() {
            return None;
        }
        let mut def = p.clone();
        let PlanarForm::Slab { holes, .. } = &mut def.form else { return None };
        for id in voids {
            let Some(solid) = self.void_solid(id, e, 0.0) else { continue };
            let n = solid.positions.len() / 2;
            let span = |ring: &[DVec3]| ring.iter().map(|q| q.truncate().distance(ring[n / 2].truncate())).fold(0.0, f64::max);
            let (low, high) = solid.positions.split_at(n);
            holes.push(if span(low) > span(high) { low } else { high }.iter().map(|q| q.truncate()).collect());
        }
        Some(def)
    }

    /// What opening `void` takes out of `wall` (or of the slab it lies in), in the frame of
    /// that element's tile, going on `spare` past either face. `None` when it is no opening, or not
    /// to be made.
    pub fn void_solid(&self, void: ElementId, wall: &Element, spare: f64) -> Option<Solid> {
        let e = self.get(void)?;
        let form = e.void_form()?;
        let Shape::Point(p) = &e.shape else { return None };
        let at = p.at + self.grid.offset(e.tile, wall.tile);
        if form.lying {
            let (top, thickness) = self.slab_through(wall, e)?;
            return Frustum::new(p, &form, at.truncate().extend(top - thickness), DVec2::from_angle(p.rotation), thickness).solid(spare).ok();
        }
        let (mut start, mut along, base, thickness) = wall_of(wall)?;
        if let Some(arc) = wall.arc() {
            (start, along) = arc.line_at(arc.along(at.truncate())?.0);
        }
        // on the middle of the wall, whichever way it was turned in it
        let foot = start + along * (at.truncate() - start).dot(along);
        let left = form.left ^ (DVec2::from_angle(p.rotation).dot(along) < 0.0);
        let mut cut = Frustum::new(p, &VoidForm { left, ..form }, foot.extend(at.z), along, thickness);
        // one that stands on the wall's base goes on below it, so no skin is left there
        if !form.round && at.z - base < LINEAR_TOLERANCE {
            cut.at.z -= spare;
            cut.height += spare;
        }
        cut.solid(spare).ok()
    }

    /// The openings that are cut in `target`, a wall or a standing system, by what stands in it,
    /// each with the element that cuts it: the doors and windows, but for those that stand within
    /// an opening element, and those opening elements.
    pub fn cutting_openings(&self, target: &Element) -> Vec<(ElementId, Opening)> {
        let mut hosted = self.hosted_openings(target);
        let voids: Vec<Opening> = hosted.iter().filter(|(id, _)| self.is_void(*id)).map(|(_, o)| *o).collect();
        if !voids.is_empty() {
            let tol = 1e-6;
            hosted.retain(|(id, o)| {
                self.is_void(*id)
                    || !voids.iter().any(|v| v.along <= o.along + tol && v.sill <= o.sill + tol && v.along + v.width >= o.along + o.width - tol && v.sill + v.height >= o.sill + o.height - tol)
            });
        }
        hosted
    }

    /// Whether element `id` is an opening and nothing else.
    pub fn is_void(&self, id: ElementId) -> bool {
        self.get(id).is_some_and(|e| e.void_form().is_some())
    }

    /// The opening made for door or window `id`, when there is one.
    pub fn void_around(&self, id: ElementId) -> Option<ElementId> {
        self.naming(id).find(|e| e.void_form().is_some_and(|f| f.around == Some(id))).map(|e| e.id)
    }

    /// Puts every opening that is made for a door or a window around it again, and makes every one
    /// as deep as the wall it stands in. One whose door or window is gone stays where it is and
    /// follows nothing. The openings that changed.
    pub fn fit_voids(&mut self) -> Vec<ElementId> {
        let voids = self.voids();
        let mut changed = Vec::new();
        let mut taken = std::collections::BTreeSet::new();
        for &id in voids.iter() {
            let Some(now) = self.get(id) else { continue };
            let Some(mut form) = now.void_form() else { continue };
            let mut fitted = now.clone();
            // (a frame has one: a copy of its opening is another's, or stands on its own)
            let frame = form.around.filter(|f| taken.insert(*f)).and_then(|f| self.get(f)).filter(|f| matches!(f.shape, Shape::Point(PointDef { opening: Some(OpeningKind::Door | OpeningKind::Window), .. })));
            match frame {
                Some(frame) => {
                    let Shape::Point(f) = frame.shape_in_project(&self.grid) else { continue };
                    let Shape::Point(p) = now.shape_in_project(&self.grid) else { continue };
                    let (c, below) = (form.clearance, if f.opening == Some(OpeningKind::Window) { form.clearance } else { 0.0 });
                    let around = PointDef { at: f.at - DVec3::Z * below, rotation: f.rotation, size: DVec3::new(f.size.x + 2.0 * c, p.size.y, f.size.z + c + below), ..p.clone() };
                    if around != p {
                        fitted = now.reshaped(&self.grid, Shape::Point(around));
                    }
                    (fitted.level, fitted.tilt) = (frame.level.clone(), frame.tilt);
                }
                None if form.around.is_some() => {
                    form.around = None;
                    fitted.void = Some(form);
                }
                None => {}
            }
            // a round one is as high (in a floor: as long) as it is wide
            if let (true, Shape::Point(p)) = (form.round, &mut fitted.shape) {
                if form.lying { p.size.y = p.size.x } else { p.size.z = p.size.x }
            }
            // one in a floor goes from the underside to the top of what it lies in
            if form.lying {
                let spans = self.near_element(Kind::Slab, &fitted, 0.0).into_iter().filter(|s| self.lies_in(s, &fitted)).filter_map(|s| {
                    let (top, thickness) = self.slab_through(s, &fitted)?;
                    let top = top + self.grid.offset(s.tile, fitted.tile).z;
                    Some((top - thickness, top))
                });
                let span = spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                if let (Some((low, high)), false, Shape::Point(p)) = (span, form.shaft, &mut fitted.shape) {
                    (p.at.z, p.size.z) = (low, high - low);
                }
                if fitted != *now && self.replace(fitted).is_ok() {
                    changed.push(id);
                }
                continue;
            }
            // as deep as the thinnest wall it stands in: what it is cut in shows its sides
            let mut hosts = self.near_element(Kind::Wall, &fitted, STANDS_IN);
            hosts.extend(self.near_element(Kind::System, &fitted, STANDS_IN));
            let deep = hosts.into_iter().filter(|w| self.stands_in(w, &fitted).is_some()).filter_map(|w| wall_of(w).map(|w| w.3)).min_by(f64::total_cmp);
            if let (Some(deep), Shape::Point(p)) = (deep, &mut fitted.shape) {
                p.size.y = deep;
            }
            if fitted != *now && self.replace(fitted).is_ok() {
                changed.push(id);
            }
        }
        changed
    }
}

#[cfg(test)]
mod shaft_tests {
    use super::*;

    #[test]
    fn a_shaft_goes_through_every_floor_on_its_way() {
        let mut m = Model::default();
        let grid = m.grid;
        let floor = |m: &mut Model, top: f64| {
            let outline = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
            m.add(Element::in_project(&grid, "f", None, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None }))).unwrap()
        };
        let floors = [0.0, 3.0, 6.0].map(|top| floor(&mut m, top));
        let volume = |m: &Model, id| m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let whole = volume(&m, floors[0]);
        let mut e = Element::in_project(&grid, "s", None, Shape::Point(PointDef { at: DVec3::new(3.0, 2.0, 2.8), rotation: 0.0, size: DVec3::new(1.0, 1.5, 0.2), opening: Some(OpeningKind::Void), mirrored: false, role: Default::default() }));
        e.void = Some(VoidForm { lying: true, ..Default::default() });
        let id = m.add(e).unwrap();
        let cut = |m: &Model| floors.map(|f| (whole - volume(m, f)) / 0.3);
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(near(cut(&m), [0.0, 1.0, 0.0]), "{:?}", cut(&m));
        // a shaft from the lowest floor to the highest
        let mut shaft = m.get(id).unwrap().clone();
        let (low, high) = m.shaft_span(&shaft).unwrap();
        assert!((low + 0.2).abs() < 1e-9 && (high - 6.0).abs() < 1e-9, "{low} {high}");
        let Shape::Point(mut p) = shaft.shape_in_project(&grid) else { panic!() };
        (p.at.z, p.size.z) = (low, high - low);
        shaft = shaft.reshaped(&grid, Shape::Point(p));
        shaft.void = Some(VoidForm { lying: true, shaft: true, ..Default::default() });
        m.replace(shaft).unwrap();
        m.fit_voids();
        assert!(near(cut(&m), [1.0; 3]), "{:?}", cut(&m));
        // one added on its way later is cut too, one over it is not
        let (between, over) = (floor(&mut m, 4.5), floor(&mut m, 9.0));
        m.fit_voids();
        assert!((whole - volume(&m, between) - 0.3).abs() < 1e-6 && (whole - volume(&m, over)).abs() < 1e-9);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::TileGrid;

    fn wall() -> Shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    fn point(kind: OpeningKind, x: f64, sill: f64, w: f64, h: f64) -> Shape {
        Shape::Point(PointDef { at: DVec3::new(x, 0.0, sill), rotation: 0.0, size: DVec3::new(w, 0.04, h), opening: Some(kind), mirrored: false, role: Default::default() })
    }

    fn add(m: &mut Model, shape: Shape, void: Option<VoidForm>) -> ElementId {
        let grid = m.grid;
        let mut e = Element::in_project(&grid, "x", None, shape);
        e.void = void;
        m.add(e).unwrap()
    }

    fn volume(m: &Model, id: ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    /// The volume of an opening `w` × `h` whose sides lie `d` further out at the other face.
    fn frustum(w: f64, h: f64, d: f64, t: f64) -> f64 {
        let area = |d: f64| (w + 2.0 * d) * (h + 2.0 * d);
        t / 6.0 * (area(0.0) + 4.0 * area(d / 2.0) + area(d))
    }

    #[test]
    fn a_straight_and_a_tapered_opening_take_out_what_they_are() {
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall(), None);
        let whole = volume(&m, w);
        let v = add(&mut m, point(OpeningKind::Void, 2.0, 0.9, 1.2, 1.4), None);
        m.fit_voids();
        assert_eq!(m.get(v).unwrap().class(), "IfcOpeningElement");
        assert!((whole - volume(&m, w) - 1.2 * 1.4 * 0.2).abs() < 1e-9);
        for left in [false, true] {
            let mut e = m.get(v).unwrap().clone();
            e.void = Some(VoidForm { draft: 0.02, left, ..Default::default() });
            m.replace(e).unwrap();
            assert!((whole - volume(&m, w) - frustum(1.2, 1.4, 0.02, 0.2)).abs() < 1e-9, "left {left}");
            // the wide face is on the side asked for: the wall runs along x, its right is −y
            let solid = m.void_solid(v, m.get(w).unwrap(), 0.0).unwrap();
            let reach = |y: f64| solid.positions.iter().filter(|p| (p.y - y).abs() < 1e-9).map(|p| p.x).fold(f64::MIN, f64::max);
            assert!((reach(if left { 0.1 } else { -0.1 }) - 2.62).abs() < 1e-9 && (reach(if left { -0.1 } else { 0.1 }) - 2.6).abs() < 1e-9);
        }
        // as deep as its wall, and shown by its sides alone
        assert!(matches!(&m.get(v).unwrap().shape, Shape::Point(p) if (p.size.y - 0.2).abs() < 1e-12));
        assert!(m.evaluate(v).unwrap().len() == 4 && volume(&m, v) < 0.01);
    }

    #[test]
    fn an_opening_goes_through_a_floor_square_or_round_and_as_deep_as_it() {
        let mut m = Model::new(TileGrid::default());
        let outline = vec![DVec2::ZERO, DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0), DVec2::new(0.0, 4.0)];
        let slab = |thickness: f64| Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: outline.clone(), holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness, openings: Vec::new(), build_up: None });
        let floor = add(&mut m, slab(0.2), None);
        let above = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: outline.clone(), holes: Vec::new(), top: 6.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None }), None);
        let whole = volume(&m, floor);
        let before = m.clone();
        let at = |x: f64, y: f64, w: f64, l: f64| Shape::Point(PointDef { at: DVec3::new(x, y, 2.9), rotation: 0.3, size: DVec3::new(w, l, 0.05), opening: Some(OpeningKind::Void), mirrored: false, role: Default::default() });
        let lying = VoidForm { lying: true, ..Default::default() };
        let v = add(&mut m, at(2.0, 2.0, 0.8, 0.5), Some(lying));
        assert_eq!(m.fit_voids(), [v]);
        assert!(m.fit_voids().is_empty(), "nothing more to do");
        assert!(matches!(&m.get(v).unwrap().shape, Shape::Point(p) if (p.at.z - 2.8).abs() < 1e-9 && (p.size - DVec3::new(0.8, 0.5, 0.2)).length() < 1e-9));
        assert!((whole - volume(&m, floor) - 0.8 * 0.5 * 0.2).abs() < 1e-9);
        assert!((volume(&m, above) - whole).abs() < 1e-9, "the floor over it stays whole");
        assert_eq!((m.floor_voids(m.get(floor).unwrap()), m.floor_voids(m.get(above).unwrap())), (vec![v], vec![]));
        let touched = m.touched_since(&before).unwrap();
        assert!(touched.contains(&floor) && !touched.contains(&above), "{touched:?}");
        // wider at the underside or at the top
        for left in [false, true] {
            let mut e = m.get(v).unwrap().clone();
            e.void = Some(VoidForm { draft: 0.03, left, ..lying });
            m.replace(e).unwrap();
            assert!((whole - volume(&m, floor) - frustum(0.8, 0.5, 0.03, 0.2)).abs() < 1e-9);
            let solid = m.void_solid(v, m.get(floor).unwrap(), 0.0).unwrap();
            let reach = |z: f64| solid.positions.iter().filter(|p| (p.z - z).abs() < 1e-9).map(|p| p.x).fold(f64::MIN, f64::max);
            assert_eq!(reach(2.8) > reach(3.0), left);
        }
        // round: its width is its diameter
        let mut e = m.get(v).unwrap().clone();
        e.void = Some(VoidForm { round: true, ..lying });
        m.replace(e).unwrap();
        m.fit_voids();
        let circle = std::f64::consts::PI * 0.4 * 0.4 * 0.2;
        assert!((whole - volume(&m, floor) - circle).abs() < circle * 0.002);
        assert_eq!(m.evaluate(v).unwrap().len(), 1, "a sleeve of its side");
        // the floor made thicker
        let mut e = m.get(floor).unwrap().clone();
        e.shape = slab(0.3);
        m.replace(e).unwrap();
        assert_eq!(m.fit_voids(), [v]);
        assert!(matches!(&m.get(v).unwrap().shape, Shape::Point(p) if (p.at.z - 2.7).abs() < 1e-9 && (p.size.z - 0.3).abs() < 1e-9));
        // gone, the floor closes
        let before = m.clone();
        m.remove(v);
        assert!(m.touched_since(&before).unwrap().contains(&floor));
        assert!((volume(&m, floor) - whole * 1.5).abs() < 1e-9);
    }

    #[test]
    fn a_round_opening_in_a_wall_is_as_high_as_it_is_wide() {
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall(), None);
        let whole = volume(&m, w);
        let v = add(&mut m, point(OpeningKind::Void, 2.0, 1.0, 0.3, 1.4), Some(VoidForm { round: true, ..Default::default() }));
        m.fit_voids();
        assert!(matches!(&m.get(v).unwrap().shape, Shape::Point(p) if (p.size - DVec3::new(0.3, 0.2, 0.3)).length() < 1e-9));
        let circle = std::f64::consts::PI * 0.15 * 0.15 * 0.2;
        assert!((whole - volume(&m, w) - circle).abs() < circle * 0.002);
    }

    #[test]
    fn a_tapered_opening_on_the_base_leaves_no_skin() {
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall(), None);
        let whole = volume(&m, w);
        add(&mut m, point(OpeningKind::Void, 2.0, 0.0, 1.0, 2.0), Some(VoidForm { draft: 0.01, ..Default::default() }));
        // wider at the sides and higher at the head, but no lower than the base
        let area = |d: f64| (1.0 + 2.0 * d) * (2.0 + d);
        let taken = 0.2 / 6.0 * (area(0.0) + 4.0 * area(0.005) + area(0.01));
        assert!((whole - volume(&m, w) - taken).abs() < 1e-9);
    }

    #[test]
    fn an_opening_follows_the_window_it_is_made_for() {
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall(), None);
        let whole = volume(&m, w);
        let window = add(&mut m, point(OpeningKind::Window, 2.0, 0.9, 1.0, 1.2), None);
        let v = add(&mut m, point(OpeningKind::Void, 0.0, 0.0, 1.0, 1.0), Some(VoidForm { clearance: 0.01, around: Some(window), ..Default::default() }));
        assert_eq!(m.fit_voids(), [v]);
        assert!(m.fit_voids().is_empty(), "nothing more to do");
        assert_eq!(m.void_around(window), Some(v));
        // one opening is cut, that of the window with its clearance
        assert!((whole - volume(&m, w) - 1.02 * 1.22 * 0.2).abs() < 1e-9);
        assert_eq!(m.openings_of(w).len(), 1);
        assert_eq!(m.standing_in(w).len(), 2);
        // the window moved and made wider
        let mut e = m.get(window).unwrap().clone();
        let Shape::Point(p) = &mut e.shape else { unreachable!() };
        (p.at.x, p.size.x) = (3.0, 1.5);
        m.replace(e).unwrap();
        assert_eq!(m.fit_voids(), [v]);
        assert!(matches!(&m.get(v).unwrap().shape, Shape::Point(p) if (p.at - DVec3::new(3.0, 0.0, 0.89)).length() < 1e-9 && (p.size - DVec3::new(1.52, 0.2, 1.22)).length() < 1e-9));
        // without it the opening stays, on its own
        m.remove(window);
        assert_eq!(m.fit_voids(), [v]);
        assert_eq!(m.get(v).unwrap().void_form().unwrap().around, None);
        assert!((whole - volume(&m, w) - 1.52 * 1.22 * 0.2).abs() < 1e-9);
    }
}
