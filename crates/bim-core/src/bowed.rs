//! A wall whose axis is an arc. It is defined by its two ends as any wall, and beside that by how
//! far its axis bows between them ([`crate::Element::bow`], a bulge as an edge of a slab has it).
//!
//! - **Its openings are counted along the arc**, and each is cut square to it where its middle is.
//!   What stands in it finds it as it finds a straight wall that runs there the way the arc does
//!   ([`Arc::line_at`]).
//! - **It ends square to its axis.** It makes no corners in plan with the walls it meets.
//! - **What is measured, sketched or reinforced stands straight**: a wall with a body of its own,
//!   an elevation of its own or nets in it has no arc, whatever its data say.

use crate::element::{arc_of, Element, Opening, PlanarDef, PlanarForm, Shape};
use crate::solid::{Axes, Solid};
use crate::{Profile, Refusal};
use glam::{DVec2, DVec3};

/// The chords the arc is made of turn at most this far each (radians).
const TURN: f64 = std::f64::consts::PI / 48.0;

/// The axis of a wall that is an arc, in the frame of its tile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    pub centre: DVec2,
    pub radius: f64,
    /// The angle it starts at, and the angle it turns through (above zero: counter-clockwise).
    pub from: f64,
    pub turn: f64,
}

impl Arc {
    /// How long it is.
    pub fn length(&self) -> f64 {
        self.radius * self.turn.abs()
    }

    /// The point `along` it (metres from its start), and the way it runs there.
    pub fn at(&self, along: f64) -> (DVec2, DVec2) {
        let out = DVec2::from_angle(self.from + self.turn.signum() * along / self.radius);
        (self.centre + out * self.radius, out.perp() * self.turn.signum())
    }

    /// How far along it the point of it nearest `q` is, and how far to its left `q` lies. None for
    /// what lies past its ends.
    pub fn along(&self, q: DVec2) -> Option<(f64, f64)> {
        let away = q - self.centre;
        let turned = (away.y.atan2(away.x) - self.from) * self.turn.signum();
        let full = 2.0 * std::f64::consts::PI;
        // (a little before its start is no way round)
        let slack = 1e-9 + crate::LINEAR_TOLERANCE / self.radius;
        let turned = (turned + slack).rem_euclid(full) - slack;
        let off = (self.radius - away.length()) * self.turn.signum();
        (turned <= self.turn.abs() + slack).then_some((turned.clamp(0.0, self.turn.abs()) * self.radius, off))
    }

    /// Where the straight wall starts that runs as this one does `along` it, and its way: what
    /// lies `along` that lies so far along this one there.
    pub fn line_at(&self, along: f64) -> (DVec2, DVec2) {
        let (point, way) = self.at(along);
        (point - way * along, way)
    }

    /// How far along it the line square to its chord through `q` meets it. None past its ends.
    pub fn over_chord(&self, q: DVec2) -> Option<f64> {
        let (a, b, middle) = (self.at(0.0).0, self.at(self.length()).0, self.at(self.length() / 2.0).0);
        let across = (b - a).try_normalize()?.perp();
        let from = q - self.centre;
        let off = from - across * from.dot(across);
        let up = (self.radius * self.radius - off.length_squared()).max(0.0).sqrt();
        let side = if (middle - self.centre).dot(across) < 0.0 { -1.0 } else { 1.0 };
        self.along(self.centre + off + across * (up * side)).map(|(along, _)| along)
    }

    /// The points of the arc `left` of it, from its start to its end, in chords.
    pub fn points(&self, left: f64) -> Vec<DVec2> {
        let n = ((self.turn.abs() / TURN).ceil() as usize).max(2);
        let radius = self.radius - left * self.turn.signum();
        (0..=n).map(|k| self.centre + radius * DVec2::from_angle(self.from + self.turn * k as f64 / n as f64)).collect()
    }

    /// The bulge of the part of it that is `part` of its length.
    pub fn bulge_of(&self, part: f64) -> f64 {
        (self.turn * part / 4.0).tan()
    }
}

/// The bulge of an arc over a chord of `chord` that rises `rise` over it.
pub fn bulge_of_rise(rise: f64, chord: f64) -> f64 {
    2.0 * rise / chord
}

impl Element {
    /// The arc its axis is, of a wall that bows; none for a straight one. An arc is at most half a
    /// circle, and wider than the wall is thick.
    pub fn arc(&self) -> Option<Arc> {
        let bulge = self.bow.filter(|b| b.abs() > 1e-6 && b.abs() <= 1.0 + 1e-9)?;
        if !self.can_bow() {
            return None;
        }
        let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = &self.shape else { return None };
        let (centre, radius, from, turn) = arc_of(*start, *end, bulge)?;
        (radius > p.total_thickness() / 2.0 + crate::LINEAR_TOLERANCE).then_some(Arc { centre, radius, from, turn })
    }

    /// Whether it is a wall whose axis may be an arc.
    pub fn can_bow(&self) -> bool {
        self.shape.is_wall() && self.fitted.is_none() && self.wall_profile.is_empty() && self.wall_curves.is_empty() && self.nets.is_none() && self.reinforcement_areas.is_empty()
    }
}

/// The layers of wall `p` along `arc`, each with its material, a cavity left out: without its
/// openings.
pub(crate) fn layers(p: &PlanarDef, arc: &Arc) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
    let PlanarForm::Wall { base, height, .. } = p.form else { return Err(Refusal::NoBody) };
    let thickness = p.total_thickness();
    if !(thickness > 0.0 && height > 0.0) {
        return Err(Refusal::NotPositive);
    }
    let axes = Axes::new(DVec3::Z * base, DVec3::X, DVec3::Z)?;
    let between = |right: f64, left: f64| {
        let mut ring = arc.points(right);
        ring.extend(arc.points(left).into_iter().rev());
        Solid::extrude(&Profile::new(ring, Vec::new())?, &axes, height)
    };
    let Some(build_up) = &p.build_up else { return Ok(vec![(None, between(-thickness / 2.0, thickness / 2.0)?)]) };
    build_up.check()?;
    // (from its exterior in, that is from its right to its left)
    let mut at = -thickness / 2.0;
    let mut parts = Vec::new();
    for layer in &build_up.layers {
        let to = at + layer.thickness;
        if !layer.cavity {
            parts.push((Some(layer.material.clone()), between(at, to)?));
        }
        at = to;
    }
    Ok(parts)
}

/// What opening `o` takes out of a wall `thickness` thick along `arc` from `base` up: a block
/// square to it where the middle of the opening is, as deep as the arc turns away over its width.
pub(crate) fn opening(arc: &Arc, base: f64, thickness: f64, o: &Opening) -> Result<Solid, Refusal> {
    let (at, way) = arc.at(o.along + o.width / 2.0);
    let inner = arc.radius - thickness / 2.0;
    let half = (o.width / 2.0).min(inner);
    let away = inner - (inner * inner - half * half).sqrt();
    // (a door's opening goes on under the wall's foot, so no skin is left there)
    let under = if o.sill > 0.0 { 0.0 } else { 0.01 };
    let axes = Axes::new(at.extend(base + o.sill - under), way.extend(0.0), DVec3::Z)?;
    Solid::extrude(&Profile::rectangle(o.width, thickness + 2.0 * away + 0.02)?, &axes, o.height + under)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BuildUpDef, LayerDef, Model, OpeningKind, PointDef, TileGrid};
    use std::f64::consts::PI;

    /// Half a circle of 4 m from (0, 0) to (8, 0), bowing to the right of its way: over y below 0.
    fn half_circle(build_up: Option<BuildUpDef>) -> Element {
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(8.0, 0.0), base: 0.0, height: 3.0 };
        let mut e = Element::in_project(&TileGrid::default(), "Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up }));
        e.bow = Some(1.0);
        e
    }

    fn volume(m: &Model, id: crate::ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    #[test]
    fn a_point_along_an_arc_is_found_back() {
        for bow in [1.0, 0.3, -0.3, -1.0] {
            let mut e = half_circle(None);
            e.bow = Some(bow);
            let arc = e.arc().unwrap();
            assert!(arc.at(0.0).0.distance(DVec2::ZERO) < 1e-9 && arc.at(arc.length()).0.distance(DVec2::new(8.0, 0.0)) < 1e-9);
            // above zero it bows to the right of its way
            assert!(arc.at(arc.length() / 2.0).0.distance(DVec2::new(4.0, -4.0 * bow)) < 1e-9);
            let (point, way) = arc.at(1.5);
            let (along, off) = arc.along(point + way.perp() * 0.05).unwrap();
            assert!((along - 1.5).abs() < 1e-9 && (off - 0.05).abs() < 1e-9, "{bow}: {along} {off}");
            assert_eq!(arc.along(DVec2::new(4.0, 40.0 * bow)), None);
            assert!((arc.over_chord(DVec2::new(point.x, 0.0)).unwrap() - 1.5).abs() < 1e-9);
            // the two parts of it are arcs of the same circle
            let (first, second) = (arc_of(DVec2::ZERO, point, arc.bulge_of(1.5 / arc.length())).unwrap(), arc_of(point, DVec2::new(8.0, 0.0), arc.bulge_of(1.0 - 1.5 / arc.length())).unwrap());
            assert!(first.0.distance(arc.centre) < 1e-9 && second.0.distance(arc.centre) < 1e-9);
        }
    }

    #[test]
    fn a_bowed_wall_has_its_layers_along_the_arc_and_a_door_takes_its_room() {
        let layer = |material: &str, thickness: f64, cavity: bool| LayerDef { material: material.into(), thickness, cavity };
        let mut m = Model::default();
        let whole = m.add(half_circle(None)).unwrap();
        // (chords instead of the arc: a little less)
        let full = PI * 4.0 * 0.2 * 3.0;
        let solid = volume(&m, whole);
        assert!(solid < full && solid > full * 0.999, "{solid} {full}");
        let layers = vec![layer("brick", 0.1, false), layer("air", 0.04, true), layer("block", 0.1, false)];
        let mut layered = half_circle(Some(BuildUpDef { id: "wall".into(), layers }));
        layered.name = "Layered".into();
        let layered = m.add(layered).unwrap();
        let parts = m.evaluate(layered).unwrap();
        assert_eq!(parts.iter().map(|p| p.material.as_deref()).collect::<Vec<_>>(), [Some("brick"), Some("block")]);
        // its exterior is on the right of its way: outside the circle here, so the larger of the two
        assert!(parts[0].solid.volume() > parts[1].solid.volume());
        // a door in the middle of it, square to the arc there
        m.remove(layered);
        let door = PointDef { at: DVec3::new(4.0, -4.0, 0.0), rotation: 0.0, size: DVec3::new(1.0, 0.2, 2.1), opening: Some(OpeningKind::Door), mirrored: false, role: Default::default() };
        m.add(Element::in_project(&m.grid, "Door", None, Shape::Point(door))).unwrap();
        let found = m.openings_of(whole);
        assert_eq!(found.len(), 1);
        assert!((found[0].along + 0.5 - PI * 2.0).abs() < 1e-6, "{found:?}");
        let taken = solid - volume(&m, whole);
        assert!((taken - 1.0 * 0.2 * 2.1).abs() < 0.01, "{taken}");
    }

    #[test]
    fn a_wall_with_an_elevation_of_its_own_stands_straight() {
        let mut e = half_circle(None);
        assert!(e.arc().is_some());
        e.wall_profile = vec![vec![DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y]];
        assert_eq!(e.arc(), None);
        // and a straight one says nothing of it in its file
        let mut plain = half_circle(None);
        assert!(serde_json::to_string(&plain).unwrap().contains("bow"));
        plain.bow = None;
        assert!(!serde_json::to_string(&plain).unwrap().contains("bow"));
    }
}
