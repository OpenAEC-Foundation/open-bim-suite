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

use crate::element::{Element, Opening, OpeningKind, PlanarDef, PlanarForm, PointDef, Shape};
use crate::model::Model;
use crate::solid::{Face, Solid};
use crate::{ElementId, Refusal, LINEAR_TOLERANCE};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// How thick the faces of an opening are shown (metres): it is nothing but its sides.
const SHEET: f64 = 0.003;

/// What an opening is besides its place and its size.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct VoidForm {
    /// How much further out each of its sides lies at its wide face than at its narrow one
    /// (metres over the thickness of the wall); 0: straight through.
    #[serde(default)]
    pub draft: f64,
    /// Its wide face is the one to the left of the way its width runs; else the one to the right
    /// (the exterior of the wall it was placed in).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
    /// The space it keeps around the door or window it is made for (metres).
    #[serde(default)]
    pub clearance: f64,
    /// The door or window it is made for, and follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<ElementId>,
}

impl VoidForm {
    /// Its draft as an angle (radians) in a wall `thickness` thick.
    pub fn angle(&self, thickness: f64) -> f64 {
        self.draft.atan2(thickness)
    }
}

/// A solid between two rings of four corners, `a` and `b`: seen from `b`, both run
/// counter-clockwise.
fn between(a: [DVec3; 4], b: [DVec3; 4]) -> Result<Solid, Refusal> {
    let positions = a.into_iter().chain(b).collect();
    let mut faces = vec![Face { rings: vec![vec![3, 2, 1, 0]] }, Face { rings: vec![vec![4, 5, 6, 7]] }];
    faces.extend((0..4u32).map(|k| {
        let n = (k + 1) % 4;
        Face { rings: vec![vec![k, n, n + 4, k + 4]] }
    }));
    let solid = Solid { positions, faces };
    solid.check()?;
    Ok(solid)
}

/// An opening in its place: the middle of its foot `at` on the middle of a wall `thickness` thick
/// that runs `along`, its clear `width` and `height`, and how much each side lies further out at
/// the right face (`right`) and at the left one (`left`), one of which is 0.
struct Frustum {
    at: DVec3,
    along: DVec3,
    across: DVec3,
    thickness: f64,
    width: f64,
    height: f64,
    left: f64,
    right: f64,
}

impl Frustum {
    /// Its rectangle at `y` across the wall (from the left face at −half its thickness to the
    /// right one), made smaller by `less` on every side: the lowest left corner and the highest
    /// right one, along the wall and up.
    fn rectangle(&self, y: f64, less: f64) -> (DVec2, DVec2) {
        let t = y / self.thickness + 0.5;
        let out = self.left + (self.right - self.left) * t - less;
        (DVec2::new(-self.width / 2.0 - out, -out), DVec2::new(self.width / 2.0 + out, self.height + out))
    }

    fn corners(&self, y: f64, lo: DVec2, hi: DVec2) -> [DVec3; 4] {
        [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)].map(|p| self.at + self.along * p.x + DVec3::Z * p.y + self.across * y)
    }

    /// What it takes out of its wall, going on `spare` past either face.
    fn solid(&self, spare: f64) -> Result<Solid, Refusal> {
        let ends = [-self.thickness / 2.0 - spare, self.thickness / 2.0 + spare];
        let [a, b] = ends.map(|y| {
            let (lo, hi) = self.rectangle(y, 0.0);
            (hi.cmpgt(lo + LINEAR_TOLERANCE).all()).then(|| self.corners(y, lo, hi)).ok_or(Refusal::NotPositive)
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
    let along = DVec2::from_angle(p.rotation).extend(0.0);
    let (left, right) = if form.left { (form.draft, 0.0) } else { (0.0, form.draft) };
    let positive = [p.size.x, p.size.y, p.size.z].iter().all(|v| crate::positive(*v)) && form.draft >= 0.0 && form.draft.is_finite();
    if !positive {
        return Err(Refusal::NotPositive);
    }
    Frustum { at: p.at, along, across: along.cross(DVec3::Z), thickness: p.size.y, width: p.size.x, height: p.size.z, left, right }.sides()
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

impl Model {
    /// What opening `void` takes out of `wall`, in the frame of the wall's tile, going on `spare`
    /// past either face. `None` when it is no opening, or not to be made.
    pub fn void_solid(&self, void: ElementId, wall: &Element, spare: f64) -> Option<Solid> {
        let e = self.get(void)?;
        let form = e.void_form()?;
        let Shape::Point(p) = &e.shape else { return None };
        let (start, along, base, thickness) = wall_of(wall)?;
        let at = p.at + self.grid.offset(e.tile, wall.tile);
        // on the middle of the wall, whichever way it was turned in it
        let foot = start + along * (at.truncate() - start).dot(along);
        let left = form.left ^ (DVec2::from_angle(p.rotation).dot(along) < 0.0);
        let (left, right) = if left { (form.draft, 0.0) } else { (0.0, form.draft) };
        let along = along.extend(0.0);
        let mut cut = Frustum { at: foot.extend(at.z), along, across: along.cross(DVec3::Z), thickness, width: p.size.x, height: p.size.z, left, right };
        // one that stands on the wall's base goes on below it, so no skin is left there
        if at.z - base < LINEAR_TOLERANCE {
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
        self.iter().find(|e| e.void_form().is_some_and(|f| f.around == Some(id))).map(|e| e.id)
    }

    /// Puts every opening that is made for a door or a window around it again, and makes every one
    /// as deep as the wall it stands in. One whose door or window is gone stays where it is and
    /// follows nothing. The openings that changed.
    pub fn fit_voids(&mut self) -> Vec<ElementId> {
        let voids: Vec<ElementId> = self.iter().filter(|e| e.void_form().is_some()).map(|e| e.id).collect();
        let mut changed = Vec::new();
        let mut taken = std::collections::BTreeSet::new();
        for id in voids {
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
            // as deep as the thinnest wall it stands in: what it is cut in shows its sides
            let deep = self.iter().filter(|w| self.stands_in(w, &fitted).is_some()).filter_map(|w| wall_of(w).map(|w| w.3)).min_by(f64::total_cmp);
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
