//! Recesses (sparingen) as elements of their own in the face of a slab, a wall or a floor of
//! planks: a hammerhead (hamerkop) for the stirrups that tie two precast slabs, and a slot (sleuf)
//! for a bar laid in later.
//!
//! A recess is a cast-in item ([`crate::cast_in`]) that is nothing but the hole it leaves: held by
//! its host, moved and deleted with it. Its placement point is the middle of its mouth, on the edge
//! of the face it opens at; its size is its width along that edge, how far it reaches in from it,
//! and how deep it goes into the face. A hammerhead is as wide as its head, and has a [`Neck`]
//! from the edge to that head.
//!
//! Placed near an edge it opens at that edge, square to it ([`Model::recess_spot`]); the edge of a
//! plank counts. Further in it stands by itself, square to the nearest edge.

use crate::cast_in::{frame, CastIn, CastInKind, FaceHit};
use crate::element::{Element, PointDef, Shape};
use crate::model::{Model, Part};
use crate::profile::Profile;
use crate::solid::{Axes, Solid};
use crate::{ElementId, Refusal, LINEAR_TOLERANCE};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// How thick the faces of a recess are shown (metres): it is nothing but its sides and its floor.
const SHEET: f64 = 0.003;
/// How far what is taken out goes on past the face, so that no skin is left there (metres).
const PAST: f64 = 0.01;
/// And past its mouth: next to nothing, as another plank may begin there.
const MOUTH: f64 = 5e-4;
/// How much further from an edge than it reaches in a click still opens it there (metres).
const NEAR: f64 = 0.3;

/// The neck of a hammerhead: its width along the edge, and its length from there to the head.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Neck {
    pub width: f64,
    pub length: f64,
}

impl Default for Neck {
    fn default() -> Self {
        Neck { width: 0.15, length: 0.115 }
    }
}

/// Where a recess goes: the middle of its mouth, and the way it reaches in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub at: DVec3,
    pub inward: DVec3,
}

/// Its outline, from its mouth on y = 0 inwards along y, `back` before that mouth.
fn outline(p: &PointDef, c: &CastIn, back: f64) -> Result<Vec<DVec2>, Refusal> {
    let (w, reach) = (p.size.x / 2.0, p.size.y);
    let ring: Vec<(f64, f64)> = match c.kind {
        CastInKind::Hammerhead => {
            let neck = c.neck.unwrap_or_default();
            let (h, l) = (neck.width / 2.0, neck.length);
            if !(crate::positive(h) && crate::positive(l) && l < reach - LINEAR_TOLERANCE && h <= w + LINEAR_TOLERANCE) {
                return Err(Refusal::NotPositive);
            }
            // (a neck as wide as the head is a block)
            if w - h < LINEAR_TOLERANCE {
                vec![(-w, -back), (w, -back), (w, reach), (-w, reach)]
            } else {
                vec![(-h, -back), (h, -back), (h, l), (w, l), (w, reach), (-w, reach), (-w, l), (-h, l)]
            }
        }
        _ => vec![(-w, -back), (w, -back), (w, reach), (-w, reach)],
    };
    Ok(ring.into_iter().map(|(x, y)| DVec2::new(x, y)).collect())
}

/// The way recess `p` reaches in from its mouth (a unit vector).
pub fn inward(p: &PointDef, c: &CastIn) -> Option<DVec3> {
    frame(p, c).ok().map(|f| f.y)
}

/// Turns recess `p`, its axis that of `c`, so that it reaches in along `way`.
pub fn face(p: &mut PointDef, c: &CastIn, way: DVec3) {
    let base = PointDef { rotation: 0.0, ..p.clone() };
    if let Ok(f) = frame(&base, c) {
        let along = way.cross(f.z);
        p.rotation = along.dot(f.y).atan2(along.dot(f.x));
    }
}

/// The sides and the floor of a recess, as sheets that lie within it; its mouth is open.
pub(crate) fn sides(p: &PointDef, c: &CastIn) -> Result<Vec<Solid>, Refusal> {
    let f = frame(p, c)?;
    let ring = outline(p, c, 0.0)?;
    let deep = p.size.z;
    if !(deep > 2.0 * SHEET) {
        return Err(Refusal::NotPositive);
    }
    let floor = Axes { origin: f.origin + f.z * (deep - SHEET), ..f };
    let mut all = vec![Solid::extrude(&Profile::new(ring.clone(), Vec::new())?, &floor, SHEET)?];
    for k in 1..ring.len() {
        // (the first side is the mouth)
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let within = (b - a).normalize_or_zero().perp() * SHEET;
        all.push(Solid::extrude(&Profile::new(vec![a, b, b + within, a + within], Vec::new())?, &f, deep - SHEET)?);
    }
    Ok(all)
}

/// What a recess takes out of `parts`, the solids of its host in the frame `p` is in too. One as
/// deep as its host is thick goes through it.
pub(crate) fn tool(p: &PointDef, c: &CastIn, parts: &[Part]) -> Result<Solid, Refusal> {
    let f = frame(p, c)?;
    let thick = parts.iter().flat_map(|part| &part.solid.positions).map(|q| (*q - f.origin).dot(f.z)).fold(0.0, f64::max);
    let past = if p.size.z >= thick - 1e-4 { PAST } else { 0.0 };
    let from = Axes { origin: f.origin - f.z * PAST, ..f };
    Solid::extrude(&Profile::new(outline(p, c, MOUTH)?, Vec::new())?, &from, p.size.z + PAST + past)
}

/// The edge of the face that holds `at` (a face of `solid`, its positions moved by `offset`, that
/// looks along `normal`) nearest to `at`: its ends as the face goes round, and how far it is.
fn nearest_edge(solid: &Solid, offset: DVec3, at: DVec3, normal: DVec3) -> Option<(DVec3, DVec3, f64)> {
    let flat = Axes::new(at, if normal.z.abs() > 0.9 { DVec3::X } else { DVec3::Z }, normal).ok()?;
    let mut best: Option<(DVec3, DVec3, f64)> = None;
    for f in &solid.faces {
        let ring = |r: &Vec<u32>| -> Vec<DVec3> { r.iter().map(|&i| solid.positions[i as usize] + offset).collect() };
        let Some(outer) = f.rings.first().map(ring) else { continue };
        if outer.iter().any(|q| (*q - at).dot(normal).abs() > 1e-4) {
            continue;
        }
        let plan: Vec<DVec2> = outer.iter().map(|q| DVec2::new((*q - at).dot(flat.x), (*q - at).dot(flat.y))).collect();
        let area: f64 = (0..plan.len()).map(|k| plan[k].perp_dot(plan[(k + 1) % plan.len()])).sum();
        if area <= 0.0 || crate::predicates::point_in_ring(DVec2::ZERO, &plan) == crate::predicates::Inside::Outside {
            continue;
        }
        for r in &f.rings {
            let r = ring(r);
            for k in 0..r.len() {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                let t = ((at - a).dot(b - a) / (b - a).length_squared().max(1e-18)).clamp(0.0, 1.0);
                let far = (a + (b - a) * t).distance(at);
                if best.is_none_or(|(_, _, d)| far < d) {
                    best = Some((a, b, far));
                }
            }
        }
    }
    best
}

impl Model {
    /// Where a recess `size` large goes for a click on `hit`: with its mouth on the edge of the
    /// face nearest to the click, reaching in square to it, and as far from the ends of that edge
    /// as it is wide; by itself, its middle at the click, where every edge is far.
    pub fn recess_spot(&self, size: DVec3, hit: &FaceHit) -> Option<Spot> {
        let host = self.get(hit.host)?;
        let offset = self.grid.origin(host.tile);
        let (a, b, far) = self
            .body(host)
            .ok()?
            .iter()
            .filter_map(|part| nearest_edge(&part.solid, offset, hit.point, hit.normal))
            .min_by(|a, b| a.2.total_cmp(&b.2))?;
        let way = (b - a).try_normalize()?;
        // (a face goes round counter-clockwise as it is looked at: it lies to the left of its edges)
        let inward = hit.normal.cross(way);
        if far > size.y + NEAR {
            return Some(Spot { at: hit.point - inward * (size.y / 2.0), inward });
        }
        let (length, half) = (a.distance(b), size.x / 2.0);
        let along = (hit.point - a).dot(way);
        let along = if length > size.x { along.clamp(half, length - half) } else { length / 2.0 };
        Some(Spot { at: a + way * along, inward })
    }

    /// The recess of `kind` and `size` that a click on `hit` makes, a hammerhead with `neck`. The
    /// element is in project coordinates, and not yet in the model. Deeper than its host is thick
    /// it goes through it.
    #[allow(clippy::too_many_arguments)]
    pub fn recess_at(&self, grid: &crate::TileGrid, kind: CastInKind, mut size: DVec3, neck: Neck, hit: &FaceHit, name: &str, level: Option<String>) -> Result<Element, Refusal> {
        if !kind.recess() || size.min_element() <= 0.0 || !size.is_finite() {
            return Err(Refusal::NotPositive);
        }
        let axis = -hit.normal;
        size.z = size.z.min(self.thickness_behind(hit.host, hit.point, axis).ok_or(Refusal::NotTouching)?);
        let spot = self.recess_spot(size, hit).ok_or(Refusal::NotTouching)?;
        let cast = CastIn { kind, host: hit.host, axis, designation: kind.designation(size), neck: (kind == CastInKind::Hammerhead).then_some(neck) };
        let mut p = PointDef { at: spot.at, rotation: 0.0, size, opening: None, mirrored: false, role: crate::PointRole::CastIn };
        face(&mut p, &cast, spot.inward);
        // (refused when it is not to be made)
        sides(&p, &cast)?;
        let mut element = Element::in_project(grid, name, level, Shape::Point(p));
        element.cast_in = Some(cast);
        Ok(element)
    }

    /// How far host `id` reaches from `from` along `axis`, whatever hollows it has on the way.
    fn thickness_behind(&self, id: ElementId, from: DVec3, axis: DVec3) -> Option<f64> {
        let host = self.get(id)?;
        let offset = self.grid.origin(host.tile);
        let far = self.body(host).ok()?.iter().flat_map(|part| part.solid.positions.iter().map(|q| (*q + offset - from).dot(axis)).collect::<Vec<_>>()).fold(0.0, f64::max);
        (far > 1e-6).then_some(far)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{PlanarDef, PlanarForm};
    use crate::TileGrid;

    /// A slab of 6 x 4 m, 250 thick, its top at 3 m, its corner at the origin.
    fn slab() -> (Model, ElementId) {
        let mut m = Model::new(TileGrid::default());
        let outline = vec![DVec2::ZERO, DVec2::new(6.0, 0.0), DVec2::new(6.0, 4.0), DVec2::new(0.0, 4.0)];
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None };
        let e = Element::in_project(&m.grid, "Slab", None, Shape::Planar(PlanarDef { form, thickness: 0.25, openings: Vec::new(), build_up: None }));
        let id = m.add(e).unwrap();
        (m, id)
    }

    fn put(m: &mut Model, kind: CastInKind, x: f64, y: f64) -> ElementId {
        let hit = m.face_hit(DVec3::new(x, y, 9.0), -DVec3::Z).unwrap();
        let e = m.recess_at(&m.grid, kind, kind.usual(), Neck::default(), &hit, "Recess", None).unwrap();
        m.add(e).unwrap()
    }

    fn volume(m: &Model, id: ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    fn bounds(m: &Model, id: ElementId) -> (DVec3, DVec3) {
        let o = m.grid.origin(m.get(id).unwrap().tile);
        m.evaluate(id).unwrap().iter().map(|p| p.solid.bounds()).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), (lo, hi)| (a.min(lo + o), b.max(hi + o)))
    }

    #[test]
    fn a_hammerhead_opens_at_the_edge_nearest_the_click_and_is_cut_out_of_the_slab() {
        // at each of the four edges
        for (x, y, lo, hi) in [
            (3.0, 0.2, (2.775, 0.0), (3.225, 0.215)),
            (3.0, 3.8, (2.775, 3.785), (3.225, 4.0)),
            (0.1, 2.0, (0.0, 1.775), (0.215, 2.225)),
            (5.9, 2.0, (5.785, 1.775), (6.0, 2.225)),
        ] {
            let (mut m, id) = slab();
            let whole = volume(&m, id);
            let r = put(&mut m, CastInKind::Hammerhead, x, y);
            assert_eq!((m.get(r).unwrap().class(), m.cast_ins_of(id)), ("IfcOpeningElement", vec![r]));
            let (a, b) = bounds(&m, r);
            assert!((a - DVec3::new(lo.0, lo.1, 2.85)).length() < 1e-6 && (b - DVec3::new(hi.0, hi.1, 3.0)).length() < 1e-6, "{x} {y}: {a} {b}");
            // a neck of 150 x 115 and a head of 450 x 100, 150 deep
            let out = (0.15 * 0.115 + 0.45 * 0.1) * 0.15;
            assert!((whole - volume(&m, id) - out).abs() < 1e-7, "{x} {y}: {}", whole - volume(&m, id));
        }
    }

    #[test]
    fn a_slot_far_from_every_edge_stands_by_itself_and_one_as_deep_as_the_slab_goes_through() {
        let (mut m, id) = slab();
        let whole = volume(&m, id);
        let r = put(&mut m, CastInKind::Slot, 3.0, 1.5);
        let (a, b) = bounds(&m, r);
        assert!((a - DVec3::new(2.95, 1.2, 2.88)).length() < 1e-6 && (b - DVec3::new(3.05, 1.8, 3.0)).length() < 1e-6, "{a} {b}");
        assert!((whole - volume(&m, id) - 0.1 * (0.6 + MOUTH) * 0.12).abs() < 1e-7);
        let hit = m.face_hit(DVec3::new(1.5, 0.1, 9.0), -DVec3::Z).unwrap();
        let deep = m.recess_at(&m.grid, CastInKind::Slot, DVec3::new(0.1, 0.6, 1.0), Neck::default(), &hit, "Slot", None).unwrap();
        let before = volume(&m, id);
        m.add(deep).unwrap();
        assert!((before - volume(&m, id) - 0.1 * 0.6 * 0.25).abs() < 1e-7);
    }

    #[test]
    fn a_recess_near_a_corner_stays_within_its_edge_and_its_sizes_must_fit_each_other() {
        let (mut m, _) = slab();
        let r = put(&mut m, CastInKind::Hammerhead, 0.12, 0.05);
        assert!((bounds(&m, r).0.x).abs() < 1e-9);
        let hit = m.face_hit(DVec3::new(3.0, 0.2, 9.0), -DVec3::Z).unwrap();
        for neck in [Neck { width: 0.5, length: 0.1 }, Neck { width: 0.15, length: 0.215 }] {
            assert_eq!(m.recess_at(&m.grid, CastInKind::Hammerhead, CastInKind::Hammerhead.usual(), neck, &hit, "", None), Err(Refusal::NotPositive));
        }
    }

    #[test]
    fn a_hollow_core_floor_takes_one_at_the_edge_of_its_plank() {
        let library = bim_library::Library::starter();
        let t = library.system_types_of(bim_library::SystemGroup::Floor).find(|t| t.cores.is_some()).expect("a hollow-core floor").id.clone();
        let mut m = Model::new(TileGrid::default());
        let def = crate::element::SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 3.0, height: 3.6, spacing: DVec2::new(1.2, 3.6), member: DVec2::new(0.02, 0.2), panel: 0.2, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, grid: None, pitch: 0.0 };
        let def = def.laid(library.system_type(&t).unwrap()).unwrap();
        let id = m.add(Element::in_project(&m.grid, "Floor", None, Shape::System(def))).unwrap();
        let whole = volume(&m, id);
        let hit = m.face_hit(DVec3::new(3.1, 0.15, 9.0), -DVec3::Z).expect("the top of a plank");
        assert_eq!((hit.host, hit.normal.z), (id, 1.0));
        let e = m.recess_at(&m.grid, CastInKind::Hammerhead, CastInKind::Hammerhead.usual(), Neck::default(), &hit, "", None).unwrap();
        m.add(e).unwrap();
        // less than a solid slab would lose: the cores are out already
        let out = whole - volume(&m, id);
        assert!(out > 0.002 && out <= (0.15 * 0.115 + 0.45 * 0.1) * 0.15 + 1e-4, "{out}");
    }
}
