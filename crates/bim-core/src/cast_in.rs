//! Cast-in items (instortvoorzieningen): what is cast into a concrete element, such as a
//! threaded coupler, a lifting anchor, a sleeve for a pipe, a channel or a plate.
//!
//! A cast-in item is a point element ([`crate::PointDef`], role [`crate::PointRole::CastIn`]) with
//! a [`CastIn`] on its element. Its placement point lies in the face of the element that holds it
//! (its **host**); its axis runs from that face into the host. Its size is its width and depth
//! across the axis and its length along it. A round kind is a cylinder, a channel is a U-section
//! extruded, a plate is a block; a sleeve is a tube, and it cuts its hole out of its host.
//!
//! The host is kept by its id. Deleting the host deletes its cast-in items (see
//! [`Model::remove`]); moving the host with the modeller's move, rotate or mirror takes them along.

use crate::element::{Element, PointDef, Shape};
use crate::model::Model;
use crate::profile::Profile;
use crate::solid::{Axes, Solid};
use crate::element::PlanarForm;
use crate::{ElementId, PlanarDef, Refusal};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// What a cast-in item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastInKind {
    /// A threaded coupler (koppelanker, schroefhuls): a round bar with an inside thread.
    Coupler,
    /// A lifting anchor (hijsanker).
    LiftingAnchor,
    /// A sleeve for a pipe through a wall or a slab (doorvoer, mantelbuis).
    Sleeve,
    /// A steel channel cast in an edge (UNP-profiel).
    Channel,
    /// A plate cast in a face (instortplaat).
    Plate,
    /// A hammerhead recess (hamerkopsparing): see [`crate::recess`].
    Hammerhead,
    /// A slot recess (sleufsparing): see [`crate::recess`].
    Slot,
}

/// The wall of a sleeve (metres).
pub(crate) const SLEEVE_WALL: f64 = 0.004;

/// How much concrete an item that does not go through is left with behind it (metres).
pub const COVER: f64 = 0.02;

impl CastInKind {
    /// The recesses: nothing but the hole they leave.
    pub const RECESSES: [CastInKind; 2] = [CastInKind::Hammerhead, CastInKind::Slot];

    /// What is cast in.
    pub const ALL: [CastInKind; 5] = [CastInKind::Coupler, CastInKind::LiftingAnchor, CastInKind::Sleeve, CastInKind::Channel, CastInKind::Plate];

    /// Its IFC class: a sleeve is a void filler, which has no class of its own here.
    pub fn class(self) -> &'static str {
        match self {
            CastInKind::Sleeve => "IfcBuildingElementProxy",
            CastInKind::Hammerhead | CastInKind::Slot => "IfcOpeningElement",
            _ => "IfcDiscreteAccessory",
        }
    }

    /// Whether its section is round: its depth is then its width.
    pub fn round(self) -> bool {
        matches!(self, CastInKind::Coupler | CastInKind::LiftingAnchor | CastInKind::Sleeve)
    }

    /// Whether it goes through its host, as long as the host is thick.
    pub fn through(self) -> bool {
        self == CastInKind::Sleeve
    }

    /// Whether it is a recess: nothing but a hole in its host.
    pub fn recess(self) -> bool {
        matches!(self, CastInKind::Hammerhead | CastInKind::Slot)
    }

    /// The size it usually has: its width and depth across its axis, its length along it.
    pub fn usual(self) -> DVec3 {
        match self {
            CastInKind::Coupler => DVec3::new(0.03, 0.03, 0.15),
            CastInKind::LiftingAnchor => DVec3::new(0.02, 0.02, 0.2),
            CastInKind::Sleeve => DVec3::new(0.11, 0.11, 0.2),
            CastInKind::Channel => DVec3::new(0.075, 0.2, 0.3),
            CastInKind::Plate => DVec3::new(0.15, 0.15, 0.01),
            // (along the edge, in from it, and deep)
            CastInKind::Hammerhead => DVec3::new(0.45, 0.215, 0.15),
            CastInKind::Slot => DVec3::new(0.1, 0.6, 0.12),
        }
    }

    /// Its name, in Dutch or in English.
    pub fn name(self, dutch: bool) -> &'static str {
        match (self, dutch) {
            (CastInKind::Coupler, true) => "Koppelanker",
            (CastInKind::Coupler, false) => "Threaded coupler",
            (CastInKind::LiftingAnchor, true) => "Hijsanker",
            (CastInKind::LiftingAnchor, false) => "Lifting anchor",
            (CastInKind::Sleeve, true) => "Doorvoer",
            (CastInKind::Sleeve, false) => "Sleeve",
            (CastInKind::Channel, true) => "UNP-profiel",
            (CastInKind::Channel, false) => "Channel",
            (CastInKind::Plate, true) => "Instortplaat",
            (CastInKind::Plate, false) => "Cast-in plate",
            (CastInKind::Hammerhead, true) => "Hamerkopsparing",
            (CastInKind::Hammerhead, false) => "Hammerhead recess",
            (CastInKind::Slot, true) => "Sleufsparing",
            (CastInKind::Slot, false) => "Slot recess",
        }
    }

    /// Its designation for `size`: the thread of a coupler (M30), the diameter and length of an
    /// anchor, the diameter of a sleeve, the profile of a channel, the sizes of a plate.
    pub fn designation(self, size: DVec3) -> String {
        let mm = |v: f64| format!("{}", (v * 1000.0).round());
        match self {
            CastInKind::Coupler => format!("M{}", mm(size.x)),
            CastInKind::LiftingAnchor => format!("Ø{}×{}", mm(size.x), mm(size.z)),
            CastInKind::Sleeve => format!("Ø{}", mm(size.x)),
            CastInKind::Channel => format!("UNP{}", mm(size.y)),
            CastInKind::Plate | CastInKind::Hammerhead | CastInKind::Slot => format!("{}×{}×{}", mm(size.x), mm(size.y), mm(size.z)),
        }
    }
}

/// What makes an element a cast-in item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CastIn {
    pub kind: CastInKind,
    /// The element it is cast into.
    pub host: ElementId,
    /// The way it runs from the face of its host into it (a unit vector).
    pub axis: DVec3,
    /// What it is called in a list: M30, UNP200.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub designation: String,
    /// The neck of a hammerhead recess.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck: Option<crate::recess::Neck>,
}

/// A point on a face of an element, and the way the face looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceHit {
    pub host: ElementId,
    /// In project coordinates.
    pub point: DVec3,
    /// The outward normal of the face (a unit vector).
    pub normal: DVec3,
}

/// The frame of an item: its placement point at the origin, its `z` along its axis, its section's
/// `x` horizontal when the axis is not vertical, turned by the rotation of the point.
pub(crate) fn frame(p: &PointDef, c: &CastIn) -> Result<Axes, Refusal> {
    let axis = c.axis.try_normalize().ok_or(Refusal::ZeroLength)?;
    let hint = if axis.z.abs() > 0.999 { DVec3::X } else { DVec3::Z.cross(axis) };
    let base = Axes::new(p.at, hint, axis)?;
    let (sin, cos) = p.rotation.sin_cos();
    Axes::new(p.at, base.x * cos + base.y * sin, axis)
}

/// The section of an item in its frame, centred on its axis.
fn section(kind: CastInKind, size: DVec3, hollow: bool) -> Result<Profile, Refusal> {
    let ring = |d: f64| -> Result<Vec<DVec2>, Refusal> { Ok(Profile::circle(d)?.outer().to_vec()) };
    match kind {
        CastInKind::Coupler | CastInKind::LiftingAnchor => Profile::circle(size.x),
        CastInKind::Sleeve if hollow && size.x > 3.0 * SLEEVE_WALL => Profile::new(ring(size.x)?, vec![ring(size.x - 2.0 * SLEEVE_WALL)?]),
        CastInKind::Sleeve => Profile::circle(size.x),
        CastInKind::Plate | CastInKind::Hammerhead | CastInKind::Slot => Profile::rectangle(size.x, size.y),
        CastInKind::Channel => {
            // a U: its web on the side of its width's start, its flanges at the top and the foot
            let (b, h) = (size.x, size.y);
            let (web, flange) = (h * 0.0425, h * 0.0575);
            if !(b > web && h > 2.0 * flange) {
                return Err(Refusal::NotPositive);
            }
            Profile::new(
                vec![
                    DVec2::new(-b / 2.0, -h / 2.0),
                    DVec2::new(b / 2.0, -h / 2.0),
                    DVec2::new(b / 2.0, -h / 2.0 + flange),
                    DVec2::new(-b / 2.0 + web, -h / 2.0 + flange),
                    DVec2::new(-b / 2.0 + web, h / 2.0 - flange),
                    DVec2::new(b / 2.0, h / 2.0 - flange),
                    DVec2::new(b / 2.0, h / 2.0),
                    DVec2::new(-b / 2.0, h / 2.0),
                ],
                Vec::new(),
            )
        }
    }
}

/// The solid of a cast-in item (a sleeve is a tube), in the frame of its element.
pub fn solid(p: &PointDef, c: &CastIn) -> Result<Solid, Refusal> {
    Solid::extrude(&section(c.kind, p.size, true)?, &frame(p, c)?, p.size.z)
}

/// The solid a sleeve takes out of its host: the whole cylinder it stands in.
pub fn hole(p: &PointDef, c: &CastIn) -> Result<Solid, Refusal> {
    Solid::extrude(&section(c.kind, p.size, false)?, &frame(p, c)?, p.size.z)
}

/// Where the ray from `from` along `dir` meets `solid` (its positions moved by `offset`): the
/// distance along `dir` and the outward normal of the face met. Only faces that look against the
/// ray (`entering`), or those that look along it.
pub(crate) fn ray_face(solid: &Solid, offset: DVec3, from: DVec3, dir: DVec3, entering: bool) -> Option<(f64, DVec3)> {
    let mut best: Option<(f64, DVec3)> = None;
    for face in &solid.faces {
        let Some(outer) = face.rings.first() else { continue };
        let at = |i: u32| solid.positions[i as usize] + offset;
        // the normal of the outer ring (Newell): outward, as the rings run
        let mut n = DVec3::ZERO;
        for k in 0..outer.len() {
            let (a, b) = (at(outer[k]), at(outer[(k + 1) % outer.len()]));
            n += DVec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
        }
        let Some(n) = n.try_normalize() else { continue };
        let facing = n.dot(dir);
        if facing.abs() < 1e-9 || (facing < 0.0) != entering {
            continue;
        }
        let t = n.dot(at(outer[0]) - from) / facing;
        if t < 1e-9 || best.is_some_and(|(b, _)| b <= t) {
            continue;
        }
        // in the plane of the face: drop the axis the normal runs most along
        let q = from + dir * t;
        let flat = |v: DVec3| {
            let a = n.abs();
            if a.x >= a.y && a.x >= a.z { DVec2::new(v.y, v.z) } else if a.y >= a.z { DVec2::new(v.x, v.z) } else { DVec2::new(v.x, v.y) }
        };
        let ring = |r: &Vec<u32>| r.iter().map(|&i| flat(at(i))).collect::<Vec<_>>();
        use crate::predicates::{point_in_ring, Inside};
        let q2 = flat(q);
        if point_in_ring(q2, &ring(outer)) == Inside::Outside || face.rings[1..].iter().any(|h| point_in_ring(q2, &ring(h)) == Inside::Inside) {
            continue;
        }
        best = Some((t, n));
    }
    best
}

impl Model {
    /// Whether `e` can hold cast-in items: a wall, a slab, or a floor laid of planks.
    fn holds(e: &Element) -> bool {
        match &e.shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. } | PlanarForm::Slab { .. }, .. }) => true,
            Shape::System(s) => s.lies(),
            _ => false,
        }
    }

    /// A box around `e` in project coordinates, no smaller than it is, from its definition alone:
    /// what a ray misses need not be made. `None` for one whose reach its definition does not say
    /// at once.
    pub(crate) fn roughly(&self, e: &Element) -> Option<(DVec3, DVec3)> {
        if e.fitted.is_some() || e.surface.is_some() || e.studio.is_some() || e.arc().is_some() || e.under.is_some() || e.on.is_some() {
            return None;
        }
        let (plan, low, high, room): (Vec<DVec2>, f64, f64, f64) = match &e.shape {
            Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => (vec![*start, *end], *base, base + height, p.total_thickness()),
            Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { outline, top, bulges, slope: None, .. }, .. }) if bulges.iter().all(|b| *b == 0.0) => (outline.clone(), top - p.total_thickness(), *top, 0.0),
            Shape::System(s) if s.lies() => {
                let across = (s.end - s.start).try_normalize()?.perp() * s.height;
                let deep = s.member.max_element() + s.panel;
                (s.outline.iter().copied().chain([s.start, s.end, s.start + across, s.end + across]).collect(), s.base - deep, s.base + deep, 0.0)
            }
            _ => return None,
        };
        let (lo, hi) = plan.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let (origin, room) = (self.grid.origin(e.tile), DVec2::splat(room + 0.5).extend(0.5));
        Some((lo.extend(low) + origin - room, hi.extend(high) + origin + room))
    }

    /// The face of a wall or a slab the ray from `from` along `dir` (project coordinates) meets
    /// first, with the element that has it; none when it meets none.
    pub fn face_hit(&self, from: DVec3, dir: DVec3) -> Option<FaceHit> {
        let dir = dir.try_normalize()?;
        // nearest first, by where the ray enters the box around each
        let mut near: Vec<(f64, &Element)> = self
            .iter()
            .filter(|e| Self::holds(e))
            .filter_map(|e| {
                let Some((lo, hi)) = self.roughly(e) else { return Some((0.0, e)) };
                let (a, b) = ((lo - from) / dir, (hi - from) / dir);
                // (a ray along a side of the box that lies between its planes: no bound from them)
                let (mut enter, mut leave) = (0.0_f64, f64::INFINITY);
                for k in 0..3 {
                    if dir[k].abs() < 1e-12 {
                        if from[k] < lo[k] || from[k] > hi[k] { return None }
                        continue;
                    }
                    enter = enter.max(a[k].min(b[k]));
                    leave = leave.min(a[k].max(b[k]));
                }
                (enter <= leave).then_some((enter, e))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f64, FaceHit)> = None;
        for (enter, e) in near {
            if best.as_ref().is_some_and(|(b, _)| *b < enter) {
                break;
            }
            let Ok(parts) = self.body(e) else { continue };
            let offset = self.grid.origin(e.tile);
            for part in &parts {
                if let Some((t, normal)) = ray_face(&part.solid, offset, from, dir, true) {
                    if best.as_ref().is_none_or(|(b, _)| t < *b) {
                        best = Some((t, FaceHit { host: e.id, point: from + dir * t, normal }));
                    }
                }
            }
        }
        best.map(|(_, hit)| hit)
    }

    /// How far a ray from `from` (project coordinates) along `dir` runs in the element `host`
    /// before it leaves it: its thickness there, when `from` lies on a face and `dir` runs into it.
    pub fn depth_in(&self, host: ElementId, from: DVec3, dir: DVec3) -> Option<f64> {
        let e = self.get(host)?;
        let dir = dir.try_normalize()?;
        let offset = self.grid.origin(e.tile);
        // a little inside, so that the face the ray starts on is not met
        let start = from + dir * 1e-6;
        self.body(e).ok()?.iter().filter_map(|part| ray_face(&part.solid, offset, start, dir, false)).map(|(t, _)| t + 1e-6).min_by(f64::total_cmp)
    }

    /// The cast-in item of `kind` and `size` that a click on `hit` puts there: its point on the
    /// face, its axis square to it and into the host, its outer end flush with the face. Longer
    /// than the host is thick there, it is cut short and leaves [`COVER`] of concrete behind it,
    /// and a sleeve goes through the whole thickness. The element is in project coordinates, and
    /// not yet in the model.
    pub fn cast_in_at(&self, grid: &crate::TileGrid, kind: CastInKind, mut size: DVec3, hit: &FaceHit, name: &str, level: Option<String>) -> Result<Element, Refusal> {
        if size.min_element() <= 0.0 || !size.is_finite() {
            return Err(Refusal::NotPositive);
        }
        let axis = -hit.normal;
        let thick = self.depth_in(hit.host, hit.point, axis).ok_or(Refusal::NotTouching)?;
        if kind.round() {
            size.y = size.x;
        }
        size.z = if kind.through() { thick } else if size.z > thick - COVER { thick - COVER } else { size.z };
        if size.z < 0.005 {
            return Err(Refusal::NotPositive);
        }
        let shape = Shape::Point(PointDef { at: hit.point, rotation: 0.0, size, opening: None, mirrored: false, role: crate::PointRole::CastIn });
        let mut element = Element::in_project(grid, name, level, shape);
        element.cast_in = Some(CastIn { kind, host: hit.host, axis, designation: kind.designation(size), neck: None });
        Ok(element)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use crate::TileGrid;

    fn model() -> (Model, ElementId, ElementId) {
        let mut m = Model::new(TileGrid::default());
        let wall = m
            .add(Element::in_project(&m.grid, "Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })))
            .unwrap();
        let slab = m
            .add(Element::in_project(&m.grid, "Slab", None, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: vec![DVec2::new(10.0, 0.0), DVec2::new(14.0, 0.0), DVec2::new(14.0, 4.0), DVec2::new(10.0, 4.0)], holes: Vec::new(), top: 0.0, role: crate::SlabRole::Floor, bulges: Vec::new(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None })))
            .unwrap();
        (m, wall, slab)
    }

    /// The item of `kind` that a click on the front face of the wall at (2, y, 1.5) puts there.
    fn on_wall(m: &mut Model, kind: CastInKind) -> ElementId {
        let hit = m.face_hit(DVec3::new(2.0, -2.0, 1.5), DVec3::Y).expect("the wall's face");
        let item = m.cast_in_at(&m.grid, kind, kind.usual(), &hit, "Item", None).unwrap();
        m.add(item).unwrap()
    }

    #[test]
    fn a_ray_finds_the_face_of_a_wall_and_how_thick_it_is_there() {
        let (m, wall, slab) = model();
        let hit = m.face_hit(DVec3::new(2.0, -2.0, 1.5), DVec3::Y).unwrap();
        assert_eq!(hit.host, wall);
        assert!((hit.point - DVec3::new(2.0, -0.1, 1.5)).length() < 1e-9 && (hit.normal - -DVec3::Y).length() < 1e-9, "{hit:?}");
        assert!((m.depth_in(wall, hit.point, DVec3::Y).unwrap() - 0.2).abs() < 1e-6);
        // from above, a slab's top, and its thickness
        let top = m.face_hit(DVec3::new(12.0, 2.0, 5.0), -DVec3::Z).unwrap();
        assert_eq!((top.host, top.normal), (slab, DVec3::Z));
        assert!((top.point.z - 0.0).abs() < 1e-9);
        assert!((m.depth_in(slab, top.point, -DVec3::Z).unwrap() - 0.25).abs() < 1e-6);
        // beside both: none
        assert!(m.face_hit(DVec3::new(7.0, -2.0, 1.5), DVec3::Y).is_none());
    }

    #[test]
    fn every_kind_is_a_closed_solid_of_its_size_flush_with_the_face_and_inside_the_concrete() {
        for kind in CastInKind::ALL {
            let (mut m, wall, _) = model();
            let id = on_wall(&mut m, kind);
            let e = m.get(id).unwrap();
            let Shape::Point(p) = &e.shape else { panic!("a point element") };
            let c = e.cast_in.as_ref().unwrap();
            assert_eq!((c.host, e.class()), (wall, kind.class()));
            let s = solid(p, c).unwrap().translated(m.grid.origin(e.tile));
            s.check().expect("closed");
            let (lo, hi) = s.bounds();
            // flush with the front face (y = -0.1), reaching in along y
            assert!((lo.y + 0.1).abs() < 1e-9, "{kind:?} {lo:?}");
            // (an anchor of 200 mm in a wall of 200 is cut short and leaves its cover)
            let length = if kind.through() { 0.2 } else { kind.usual().z.min(0.2 - COVER) };
            assert!((hi.y - lo.y - length).abs() < 1e-9, "{kind:?} {lo:?} {hi:?}");
            // inside the wall's concrete: within its thickness, and within its length and height
            assert!(hi.y <= 0.1 + 1e-9 && lo.x > 0.0 && hi.x < 4.0 && lo.z > 0.0 && hi.z < 3.0, "{kind:?}");
            // its sizes across: the diameter, or the section
            let u = kind.usual();
            let across = (u.x, u.y);
            let wide = |a: f64, b: f64| ((a - b).abs() < 0.002).then_some(()).is_some();
            let (dx, dz) = (hi.x - lo.x, hi.z - lo.z);
            assert!(wide(dx, across.0) && wide(dz, across.1) || wide(dx, across.1) && wide(dz, across.0), "{kind:?} {dx} {dz}");
            // the volume of a block, or a little under that of the cylinder it stands for
            match kind {
                CastInKind::Plate => assert!((s.volume() - 0.15 * 0.15 * 0.01).abs() < 1e-9),
                CastInKind::Coupler | CastInKind::LiftingAnchor => {
                    let exact = std::f64::consts::PI / 4.0 * u.x * u.x * length;
                    assert!(s.volume() < exact && s.volume() > 0.97 * exact, "{kind:?}");
                }
                _ => {}
            }
        }
    }

    #[test]
    fn a_sleeve_goes_through_the_wall_and_takes_its_hole_out_of_it() {
        let (mut m, wall, _) = model();
        let before: f64 = m.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum();
        let id = on_wall(&mut m, CastInKind::Sleeve);
        let Shape::Point(p) = &m.get(id).unwrap().shape else { panic!() };
        assert!((p.size.z - 0.2).abs() < 1e-6, "as long as the wall is thick");
        let after: f64 = m.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum();
        let hole = std::f64::consts::PI / 4.0 * 0.11 * 0.11 * 0.2;
        assert!((before - after - hole).abs() < 0.03 * hole, "{before} {after} {hole}");
        // the tube itself is steel, and of a wall of its own
        let parts = m.evaluate(id).unwrap();
        assert_eq!((parts.len(), parts[0].material.as_deref(), parts[0].class), (1, Some("steel"), "IfcBuildingElementProxy"));
        assert!(parts[0].solid.volume() < hole);
        // the others leave the concrete whole
        let (mut m, wall, _) = model();
        on_wall(&mut m, CastInKind::Coupler);
        let whole: f64 = m.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum();
        assert!((whole - before).abs() < 1e-9);
    }

    #[test]
    fn an_item_longer_than_its_host_is_thick_is_cut_short_and_leaves_concrete_behind_it() {
        let (m, _, slab) = model();
        let hit = m.face_hit(DVec3::new(12.0, 2.0, 5.0), -DVec3::Z).unwrap();
        // an anchor of 400 mm in a slab of 250
        let item = m.cast_in_at(&m.grid, CastInKind::LiftingAnchor, DVec3::new(0.02, 0.02, 0.4), &hit, "Anchor", None).unwrap();
        let Shape::Point(p) = &item.shape else { panic!() };
        assert!((p.size.z - (0.25 - COVER)).abs() < 1e-6, "{}", p.size.z);
        assert_eq!(item.cast_in.as_ref().unwrap().host, slab);
        assert!((item.cast_in.as_ref().unwrap().axis - -DVec3::Z).length() < 1e-9);
    }

    #[test]
    fn a_removed_host_takes_its_cast_in_items_with_it() {
        let (mut m, wall, slab) = model();
        let a = on_wall(&mut m, CastInKind::Coupler);
        let b = on_wall(&mut m, CastInKind::Plate);
        let hit = m.face_hit(DVec3::new(12.0, 2.0, 5.0), -DVec3::Z).unwrap();
        let c = m.add(m.cast_in_at(&m.grid, CastInKind::Channel, CastInKind::Channel.usual(), &hit, "Channel", None).unwrap()).unwrap();
        assert_eq!(m.cast_ins_of(wall), vec![a, b]);
        let removed = m.remove(wall);
        assert_eq!(removed.iter().map(|e| e.id).collect::<Vec<_>>(), vec![wall, a, b]);
        assert!(m.get(a).is_none() && m.get(b).is_none(), "the items went with it");
        assert!(m.get(slab).is_some() && m.get(c).is_some(), "the others stay");
        assert!(m.cast_ins_of(wall).is_empty());
    }

    #[test]
    fn a_cast_in_item_is_kept_in_a_file() {
        let (mut m, _, _) = model();
        let id = on_wall(&mut m, CastInKind::Coupler);
        let e = m.get(id).unwrap();
        assert_eq!(e.cast_in.as_ref().unwrap().designation, "M30");
        let json = serde_json::to_string(e).unwrap();
        let back: Element = serde_json::from_str(&json).unwrap();
        assert_eq!(&back, e);
    }
}
