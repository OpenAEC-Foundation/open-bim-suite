//! The concrete cover of a slab or a wall: how deep its reinforcement lies inside each of its
//! faces. It belongs to the element; its reinforcement reads it, unless that has a cover of its
//! own. A slab has a cover on top, below and at its sides; a wall one inside its right face,
//! its left face and at its ends, foot and head. One side may have a cover of its own.

use crate::element::{PlanarDef, PlanarForm};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// The covers of a slab or a wall (metres).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    /// Under the top face; of a wall, inside the face on its right.
    pub top: f64,
    /// Above the underside; of a wall, inside the face on its left.
    pub bottom: f64,
    /// Inside the sides, and round holes and openings.
    pub side: f64,
    /// Sides with a cover of their own, by their place in the outline (a wall: its foot, its
    /// end, its head and its start), in that order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<(usize, f64)>,
    /// The exposure class a face was said to be in ("XC4"), where it was: what a country's rules
    /// give its cover by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<(CoverFace, String)>,
}

impl Default for Cover {
    /// 30 mm all round.
    fn default() -> Self {
        Self::even(0.03)
    }
}

/// A face a cover is given to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverFace {
    Top,
    Bottom,
    /// The sides that have no cover of their own.
    Sides,
    Side(usize),
}

impl Cover {
    /// The same cover on every face.
    pub fn even(cover: f64) -> Self {
        Self { top: cover, bottom: cover, side: cover, sides: Vec::new(), classes: Vec::new() }
    }

    /// The cover inside side `k`: its own, else that of the sides.
    pub fn at_side(&self, k: usize) -> f64 {
        self.sides.iter().find(|s| s.0 == k).map_or(self.side, |s| s.1)
    }

    pub fn at(&self, face: CoverFace) -> f64 {
        match face {
            CoverFace::Top => self.top,
            CoverFace::Bottom => self.bottom,
            CoverFace::Sides => self.side,
            CoverFace::Side(k) => self.at_side(k),
        }
    }

    /// Gives `face` the cover `cover`; the other faces keep theirs.
    pub fn set(&mut self, face: CoverFace, cover: f64) {
        match face {
            CoverFace::Top => self.top = cover,
            CoverFace::Bottom => self.bottom = cover,
            CoverFace::Sides => self.side = cover,
            CoverFace::Side(k) => {
                self.sides.retain(|s| s.0 != k);
                self.sides.push((k, cover));
                self.sides.sort_by_key(|s| s.0);
            }
        }
    }

    /// Side `k` has the cover of the sides again.
    pub fn clear(&mut self, k: usize) {
        self.sides.retain(|s| s.0 != k);
        self.classes.retain(|c| c.0 != CoverFace::Side(k));
    }

    /// The exposure class `face` was said to be in.
    pub fn class_at(&self, face: CoverFace) -> Option<&str> {
        self.classes.iter().find(|c| c.0 == face).map(|c| c.1.as_str())
    }

    /// `face` is in exposure class `class`, or in none that is said.
    pub fn set_class(&mut self, face: CoverFace, class: Option<&str>) {
        self.classes.retain(|c| c.0 != face);
        self.classes.extend(class.map(|c| (face, c.to_string())));
        self.classes.sort_by_key(|c| c.0);
    }

    /// Whether every cover is a positive size.
    pub fn is_positive(&self) -> bool {
        [self.top, self.bottom, self.side].into_iter().chain(self.sides.iter().map(|s| s.1)).all(|v| v.is_finite() && v > crate::LINEAR_TOLERANCE)
    }

    /// These covers after the outline changed from `before` to `after`: a side with a cover of
    /// its own keeps it where it still lies (its middle on a side of the new outline along the
    /// same line), else it loses it. With as many corners as before the sides are the same ones.
    pub fn follow(self, before: &[DVec2], after: &[DVec2]) -> Self {
        if before.len() == after.len() { self } else { self.matched(before, after) }
    }

    /// These covers in an outline that is counted another way (mirrored, it runs the other way
    /// round): each side with a cover of its own is found again where it lies.
    pub fn matched(mut self, before: &[DVec2], after: &[DVec2]) -> Self {
        let side = |ring: &[DVec2], k: usize| (ring[k], ring[(k + 1) % ring.len()]);
        self.renumber(|k| {
            let (a, b) = (k < before.len()).then(|| side(before, k))?;
            let (middle, way) = ((a + b) / 2.0, (b - a).try_normalize()?);
            let lies = |j: usize| {
                let (p, q) = side(after, j);
                let Some(u) = (q - p).try_normalize() else { return false };
                let along = (middle - p).dot(u);
                u.perp_dot(way).abs() < 1e-6 && (middle - p).perp_dot(u).abs() < 1e-3 && along >= -1e-6 && along <= p.distance(q) + 1e-6
            };
            (0..after.len()).find(|j| lies(*j))
        });
        self
    }

    /// Side `k` is side `of(k)` now; none: it is gone, with its cover and its class.
    pub fn renumber(&mut self, of: impl Fn(usize) -> Option<usize>) {
        self.sides = self.sides.iter().filter_map(|s| Some((of(s.0)?, s.1))).collect();
        self.sides.sort_by_key(|s| s.0);
        self.sides.dedup_by_key(|s| s.0);
        self.classes = std::mem::take(&mut self.classes)
            .into_iter()
            .filter_map(|(face, class)| match face {
                CoverFace::Side(k) => of(k).map(|k| (CoverFace::Side(k), class)),
                _ => Some((face, class)),
            })
            .collect();
        self.classes.sort_by_key(|c| c.0);
        self.classes.dedup_by_key(|c| c.0);
    }
}

/// The face of slab or wall `def` the ray from `origin` along `way` (project coordinates) meets
/// first. `None` where it misses it, and for a stair or a slab that slopes.
pub fn face_on_ray(def: &PlanarDef, origin: DVec3, way: DVec3) -> Option<CoverFace> {
    let thickness = def.total_thickness();
    // in the plate's own frame: two ways in its plane, and how deep under its top (right) face
    let (ring, sides, from, to) = match &def.form {
        PlanarForm::Slab { slope: Some(_), .. } | PlanarForm::Stair { .. } => return None,
        PlanarForm::Slab { outline, bulges, top, .. } => {
            let (ring, sides) = bowed_sides(outline, bulges);
            (ring, sides, DVec3::new(origin.x, origin.y, top - origin.z), DVec3::new(way.x, way.y, -way.z))
        }
        PlanarForm::Wall { start, end, base, height } => {
            let along = (*end - *start).try_normalize()?;
            let flat = origin.truncate() - *start;
            // (the right face lies at -perp)
            let from = DVec3::new(flat.dot(along), origin.z - base, flat.dot(along.perp()) + thickness / 2.0);
            let to = DVec3::new(way.truncate().dot(along), way.z, way.truncate().dot(along.perp()));
            (rectangle(DVec2::ZERO, DVec2::new(start.distance(*end), *height)), vec![0, 1, 2, 3], from, to)
        }
    };
    let mut met: Option<(f64, CoverFace)> = None;
    let mut meets = |t: f64, face: CoverFace| {
        if t >= 0.0 && met.is_none_or(|(have, _)| t < have) {
            met = Some((t, face));
        }
    };
    if to.z.abs() > 1e-12 {
        for (depth, face) in [(0.0, CoverFace::Top), (thickness, CoverFace::Bottom)] {
            let t = (depth - from.z) / to.z;
            if holds(&ring, (from + to * t).truncate()) {
                meets(t, face);
            }
        }
    }
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let edge = b - a;
        let across = to.truncate().perp_dot(edge);
        if across.abs() < 1e-12 {
            continue;
        }
        let t = (a - from.truncate()).perp_dot(edge) / across;
        let at = from + to * t;
        let along = (at.truncate() - a).dot(edge) / edge.length_squared();
        if (0.0..=1.0).contains(&along) && (0.0..=thickness).contains(&at.z) {
            meets(t, CoverFace::Side(sides[k]));
        }
    }
    met.map(|m| m.1)
}

/// Whether `p` lies inside `ring`.
fn holds(ring: &[DVec2], p: DVec2) -> bool {
    (0..ring.len()).filter(|&k| {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        (a.y <= p.y) != (b.y <= p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y)
    }).count() % 2 == 1
}

pub(super) fn rectangle(lo: DVec2, hi: DVec2) -> Vec<DVec2> {
    vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]
}

/// `outline` with its bowed sides in chords, and for each chord the side it is of.
pub(super) fn bowed_sides(outline: &[DVec2], bulges: &[f64]) -> (Vec<DVec2>, Vec<usize>) {
    let n = outline.len();
    (0..n).flat_map(|i| crate::element::arc_points(outline[i], outline[(i + 1) % n], bulges.get(i).copied().unwrap_or(0.0)).into_iter().map(move |p| (p, i))).unzip()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab(outline: Vec<DVec2>) -> PlanarDef {
        PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }
    }

    #[test]
    fn a_ray_meets_the_face_it_sees_first() {
        let p = DVec2::new;
        let def = slab(vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)]);
        let hit = |from: DVec3, way: DVec3| face_on_ray(&def, from, way);
        assert_eq!(hit(DVec3::new(2.0, 2.0, 10.0), DVec3::NEG_Z), Some(CoverFace::Top));
        assert_eq!(hit(DVec3::new(2.0, 2.0, 0.0), DVec3::Z), Some(CoverFace::Bottom));
        assert_eq!(hit(DVec3::new(2.0, -5.0, 2.9), DVec3::Y), Some(CoverFace::Side(0)));
        assert_eq!(hit(DVec3::new(9.0, 2.0, 2.9), DVec3::NEG_X), Some(CoverFace::Side(1)));
        assert_eq!(hit(DVec3::new(9.0, 2.0, 10.0), DVec3::NEG_Z), None);
        // a wall along x: its right face looks to -y
        let wall = PlanarDef { form: PlanarForm::Wall { start: p(0.0, 0.0), end: p(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
        assert_eq!(face_on_ray(&wall, DVec3::new(2.0, -5.0, 1.0), DVec3::Y), Some(CoverFace::Top));
        assert_eq!(face_on_ray(&wall, DVec3::new(2.0, 5.0, 1.0), DVec3::NEG_Y), Some(CoverFace::Bottom));
        assert_eq!(face_on_ray(&wall, DVec3::new(2.0, 0.0, 9.0), DVec3::NEG_Z), Some(CoverFace::Side(2)));
        assert_eq!(face_on_ray(&wall, DVec3::new(-5.0, 0.0, 1.0), DVec3::X), Some(CoverFace::Side(3)));
    }

    #[test]
    fn a_side_keeps_its_cover_when_the_outline_gets_a_corner() {
        let p = DVec2::new;
        let before = [p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)];
        let mut cover = Cover::default();
        cover.set(CoverFace::Side(1), 0.05);
        cover.set(CoverFace::Side(0), 0.04);
        assert_eq!(cover.sides, [(0, 0.04), (1, 0.05)]);
        cover.set_class(CoverFace::Side(1), Some("XC4"));
        cover.set_class(CoverFace::Top, Some("XC1"));
        // a corner cut off at the origin: the foot and the right side moved on a place
        let after = [p(0.0, 1.0), p(1.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)];
        assert_eq!(cover.clone().follow(&before, &after).sides, [(1, 0.04), (2, 0.05)]);
        // the exposure class it was said to be in goes with it
        assert_eq!(cover.clone().follow(&before, &after).classes, [(CoverFace::Top, "XC1".to_string()), (CoverFace::Side(2), "XC4".to_string())]);
        let read: Cover = serde_json::from_str(&serde_json::to_string(&cover).unwrap()).unwrap();
        assert_eq!((read.class_at(CoverFace::Side(1)), read.class_at(CoverFace::Bottom)), (Some("XC4"), None));
        // a side that is gone takes its cover with it; moved corners change nothing
        let gone = [p(0.0, 0.0), p(6.0, 0.0), p(0.0, 4.0)];
        assert_eq!(cover.clone().follow(&before, &gone).sides, [(0, 0.04)]);
        assert_eq!(cover.clone().follow(&before, &[p(0.0, 0.0), p(9.0, 0.0), p(9.0, 4.0), p(0.0, 4.0)]), cover);
        // counted the other way round and from another corner, each side is found where it lies
        let turned = [p(6.0, 0.0), p(0.0, 0.0), p(0.0, 4.0), p(6.0, 4.0)];
        assert_eq!(cover.clone().matched(&before, &turned).sides, [(0, 0.04), (3, 0.05)]);
        cover.clear(0);
        assert_eq!((cover.at_side(0), cover.at(CoverFace::Side(1))), (0.03, 0.05));
    }
}
