//! The fire stopping of a penetration: what closes the room left between a sleeve or an opening
//! and the runs that go through it.
//!
//! It is a part of the sleeve or the opening ([`crate::Element::fire_stop`]), so it goes with it.
//! It fills the hole over its whole depth, or for a given depth from either face, and leaves out
//! every run that goes through with the insulation round it: it follows a run that is moved, added
//! or made larger. In a shaft it closes the floors it goes through. What it is made of and how long
//! it holds are said by the user; nothing is assumed of either.

use crate::cast_in::{self, CastInKind, SLEEVE_WALL};
use crate::element::linear_axes;
use crate::model::{Kind, Part};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::{boolean, BooleanOp, Element, Model, PointDef, Refusal, Shape};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// The class of the stopping (IFC): a part of what it closes.
pub const CLASS: &str = "IfcBuildingElementPart";

/// What closes a sleeve or an opening round the runs that go through it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FireStop {
    /// The material (a key of the library).
    pub material: String,
    /// How deep it is from either face (metres); as deep as the hole when it is not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    /// How long it holds, as it is written ("EI 60").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<String>,
}

impl Element {
    /// Whether it is a hole a fire stop can close: a sleeve or an opening element.
    pub fn takes_stop(&self) -> bool {
        self.void_form().is_some_and(|f| f.around.is_none()) || self.cast_in.as_ref().is_some_and(|c| c.kind == CastInKind::Sleeve)
    }

    /// Whether `part` of its body is the fire stop in it.
    pub fn is_stop(&self, part: &Part) -> bool {
        self.fire_stop.is_some() && part.class == CLASS
    }

    /// Whether `part` of its body is counted apart from it: the insulation round a run, or the
    /// fire stop in a hole.
    pub fn is_apart(&self, part: &Part) -> bool {
        self.is_insulation(part) || self.is_stop(part)
    }
}

/// From where to where it lies in a hole `through` deep: the whole of it, or a piece at each face.
fn reaches(stop: &FireStop, through: f64) -> Vec<(f64, f64)> {
    match stop.depth.filter(|d| crate::positive(*d) && 2.0 * d < through - 1e-6) {
        Some(d) => vec![(0.0, d), (through - d, through)],
        None => vec![(0.0, through)],
    }
}

impl Model {
    /// The fire stop in `e`, in the frame of its tile; nothing where it has none, or leaves none
    /// beside what goes through.
    pub(crate) fn stop_parts(&self, e: &Element) -> Vec<Part> {
        let (Some(stop), Shape::Point(p), None) = (e.fire_stop.as_deref().filter(|_| e.takes_stop()), &e.shape, &e.tilt) else { return Vec::new() };
        let filled = self.stop_room(e, p, stop).unwrap_or_default();
        filled
            .into_iter()
            .filter_map(|room| self.beside_runs(e, room))
            .map(|solid| Part { class: CLASS, tile: e.tile, solid, material: Some(stop.material.clone()) })
            .collect()
    }

    /// What `stop` would fill of hole `e` if nothing went through.
    fn stop_room(&self, e: &Element, p: &PointDef, stop: &FireStop) -> Result<Vec<Solid>, Refusal> {
        if let Some(c) = &e.cast_in {
            let section = Profile::circle(p.size.x - 2.0 * SLEEVE_WALL)?;
            let axes = cast_in::frame(p, c)?;
            return reaches(stop, p.size.z)
                .into_iter()
                .map(|(from, to)| Solid::extrude(&section, &crate::solid::Axes { origin: axes.origin + axes.z * from, ..axes }, to - from))
                .collect();
        }
        let form = e.void_form().ok_or(Refusal::Missing)?;
        let through = form.through(p.size);
        if !form.shaft {
            return reaches(stop, through).into_iter().map(|(from, to)| crate::void::filled(p, &form, from, to)).collect();
        }
        // in every floor it goes through
        let floors = self.near_element(Kind::Slab, e, 0.0).into_iter().filter(|s| self.lies_in(s, e)).filter_map(|s| {
            let (top, thick) = crate::void::slab_of(s)?;
            let top = top + self.grid.offset(s.tile, e.tile).z - p.at.z;
            Some(((top - thick).max(0.0), top.min(through)))
        });
        floors.flat_map(|(low, high)| reaches(stop, high - low).into_iter().map(move |(from, to)| (low + from, low + to))).map(|(from, to)| crate::void::filled(p, &form, from, to)).collect()
    }

    /// `room` in the frame of the tile of `e`, without the runs that go through it.
    fn beside_runs(&self, e: &Element, room: Solid) -> Option<Solid> {
        let (lo, hi) = room.bounds();
        let origin = self.grid.origin(e.tile);
        let mut left = room;
        for run in self.near(Kind::Line, (lo + origin).truncate(), (hi + origin).truncate()) {
            let Shape::Linear(l) = &run.shape else { continue };
            let offset = self.grid.offset(run.tile, e.tile);
            let mut line = l.clone();
            (line.start, line.end) = (l.start + offset, l.end + offset);
            let made = (|| -> Result<Solid, Refusal> {
                let (axes, length) = linear_axes(&line)?;
                Solid::extrude(&Profile::new(crate::crossing::outline(run, &line)?, Vec::new())?, &axes, length)
            })();
            let Ok(body) = made else { continue };
            let (a, b): (DVec3, DVec3) = body.bounds();
            if !(a.cmplt(hi).all() && lo.cmplt(b).all()) {
                continue;
            }
            match boolean(&left, &body, BooleanOp::Difference) {
                Ok(rest) => left = rest,
                // (it fills the hole)
                Err(Refusal::Empty) => return None,
                Err(_) => {}
            }
        }
        Some(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::PlanarForm;
    use crate::{Element, ElementId, LinearDef, LinearRole, OpeningKind, PlanarDef, ProfileDef, TileGrid, VoidForm};
    use glam::DVec2;

    fn wall(m: &mut Model) -> ElementId {
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let e = Element::in_project(&m.grid, "Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None }));
        m.add(e).unwrap()
    }

    fn run(m: &mut Model, role: LinearRole, x: f64, z: f64, profile: ProfileDef) -> ElementId {
        let shape = Shape::Linear(LinearDef { role, start: DVec3::new(x, -1.0, z), end: DVec3::new(x, 1.0, z), profile, roll: 0.0 });
        m.add(Element::in_project(&m.grid, "Run", None, shape)).unwrap()
    }

    fn opening(m: &mut Model) -> ElementId {
        let shape = Shape::Point(PointDef { at: DVec3::new(2.0, 0.0, 1.0), rotation: 0.0, size: DVec3::new(0.4, 0.2, 0.3), opening: Some(OpeningKind::Void), mirrored: false, role: Default::default() });
        let mut e = Element::in_project(&m.grid, "Opening", None, shape);
        e.void = Some(VoidForm::default());
        e.fire_stop = Some(Box::new(FireStop { material: "mineral-wool".into(), ..Default::default() }));
        m.add(e).unwrap()
    }

    fn stopped(m: &Model, id: ElementId) -> f64 {
        let e = m.get(id).unwrap();
        m.evaluate(id).unwrap().iter().filter(|p| e.is_stop(p)).map(|p| p.solid.volume()).sum()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} {b}");
    }

    #[test]
    fn an_opening_is_closed_round_every_run_through_it_and_follows_them() {
        let mut m = Model::new(TileGrid::default());
        wall(&mut m);
        let hole = opening(&mut m);
        near(stopped(&m, hole), 0.4 * 0.3 * 0.2);
        let duct = run(&mut m, LinearRole::Duct, 2.0, 1.15, ProfileDef::Rectangle { width: 0.2, height: 0.1 });
        near(stopped(&m, hole), (0.12 - 0.02) * 0.2);
        // one beside it is no part of it; the duct larger leaves less
        run(&mut m, LinearRole::Duct, 3.0, 1.15, ProfileDef::Rectangle { width: 0.2, height: 0.1 });
        near(stopped(&m, hole), (0.12 - 0.02) * 0.2);
        let before = m.clone();
        let mut larger = m.get(duct).unwrap().clone();
        if let Shape::Linear(l) = &mut larger.shape {
            l.profile = ProfileDef::Rectangle { width: 0.3, height: 0.1 };
        }
        m.edit_connected(vec![larger], &[]).unwrap();
        near(stopped(&m, hole), (0.12 - 0.03) * 0.2);
        assert!(m.touched_since(&before).unwrap().contains(&hole));
        // so deep from either face; deeper than half the wall it is one piece
        let mut e = m.get(hole).unwrap().clone();
        e.fire_stop.as_mut().unwrap().depth = Some(0.05);
        m.edit_connected(vec![e.clone()], &[]).unwrap();
        near(stopped(&m, hole), (0.12 - 0.03) * 0.1);
        assert_eq!(m.evaluate(hole).unwrap().iter().filter(|p| p.class == CLASS).count(), 2);
        e.fire_stop.as_mut().unwrap().depth = Some(0.15);
        m.edit_connected(vec![e], &[]).unwrap();
        near(stopped(&m, hole), (0.12 - 0.03) * 0.2);
        // it is kept in a file
        let kept: Element = serde_json::from_str(&serde_json::to_string(m.get(hole).unwrap()).unwrap()).unwrap();
        assert_eq!(&kept, m.get(hole).unwrap());
    }

    #[test]
    fn a_sleeve_is_closed_between_its_tube_and_the_pipe_and_its_insulation() {
        let mut m = Model::new(TileGrid::default());
        wall(&mut m);
        let pipe = run(&mut m, LinearRole::Pipe, 1.0, 1.5, ProfileDef::Circle { diameter: 0.05 });
        let at = m.crossings(pipe).unwrap()[0];
        let mut sleeve = m.sleeve_at(&at, 0.02);
        sleeve.name = "Sleeve".into();
        sleeve.fire_stop = Some(Box::new(FireStop { material: "mineral-wool".into(), depth: None, rating: Some("EI 60".into()) }));
        let sleeve = m.add(sleeve).unwrap();
        let ring = |outer: f64, inner: f64| std::f64::consts::PI / 4.0 * (outer * outer - inner * inner) * 0.2;
        let bore = match &m.get(sleeve).unwrap().shape {
            Shape::Point(p) => p.size.x - 2.0 * SLEEVE_WALL,
            _ => unreachable!(),
        };
        let bare = stopped(&m, sleeve);
        assert!((bare / ring(bore, 0.05) - 1.0).abs() < 0.03, "{bare}");
        let mut e = m.get(pipe).unwrap().clone();
        e.insulation = Some(Box::new(crate::Insulation { kind: None, material: "mineral-wool".into(), thickness: 0.01 }));
        m.edit_connected(vec![e], &[]).unwrap();
        let wrapped = stopped(&m, sleeve);
        assert!((wrapped / ring(bore, 0.07) - 1.0).abs() < 0.05, "{wrapped}");
        // the wall keeps the hole of the sleeve, and the tube its own steel
        let tube: f64 = m.evaluate(sleeve).unwrap().iter().filter(|p| p.class != CLASS).map(|p| p.solid.volume()).sum();
        near(crate::exact::volume_of(m.get(sleeve).unwrap(), &m.evaluate(sleeve).unwrap()), tube);
    }
}
