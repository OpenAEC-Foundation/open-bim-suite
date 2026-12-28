//! A system as a drawing at LOD 200 shows it: one band, as deep as the system reaches across its
//! face, on the outline of its face. Nothing between two of its layers shows.

use super::corner::joined_ends;
use super::faces;
use super::lying::round;
use crate::element::{Element, Opening, SystemDef};
use crate::model::Model;
use crate::profile::Profile;
use crate::solid::{Axes, Solid};
use crate::Refusal;
use glam::{DVec2, DVec3};

/// How far the tools that make its openings reach past the band (metres).
const PAST: f64 = 0.01;

/// The band of system `s` of `element` without its openings, and the solids `openings` take out
/// of it.
pub(crate) fn body(model: &Model, element: &Element, s: &SystemDef, openings: &[Opening]) -> Result<(Solid, Vec<Solid>), Refusal> {
    let dir = (s.end - s.start).try_normalize().ok_or(Refusal::ZeroLength)?;
    let length = s.start.distance(s.end);
    let along = dir.extend(0.0);
    // how far it reaches to the left and to the right of its own face
    let layers = s.system_type.iter().flat_map(|t| &t.layers);
    let own = s.member.y.max(s.panel) / 2.0;
    let (left, right) = layers.fold((-own, own), |(lo, hi), l| (lo.min(l.offset - l.depth() / 2.0), hi.max(l.offset + l.depth() / 2.0)));
    // members on a grid are centred on its lines, the edges included
    let edge = if s.lies() || s.system_type.as_ref().is_some_and(|t| t.framing.is_some()) { 0.0 } else { s.member.x / 2.0 };
    let rectangle = |from: f64, to: f64, edge: f64| vec![DVec2::new(from, -edge), DVec2::new(to, -edge), DVec2::new(to, s.height + edge), DVec2::new(from, s.height + edge)];
    let (axes, ring, deep) = if s.lies() {
        let ring = match s.outline.is_empty() {
            true => rectangle(0.0, length, 0.0),
            false => s.outline.iter().map(|p| DVec2::new((*p - s.start).dot(dir), (*p - s.start).dot(dir.perp()))).collect(),
        };
        // (of a roof's plane the depth is square to its slope, the band is cut plumb)
        let deep = (right - left) / s.pitch.cos();
        (Axes::new(s.start.extend(s.base - deep), along, DVec3::Z)?, ring, deep)
    } else {
        let ring = match s.outline.is_empty() {
            true => {
                let (from, to) = ends(model, element, s);
                rectangle(-edge - from, length + edge + to, edge)
            }
            false => s.outline.clone(),
        };
        let out = along.cross(DVec3::Z);
        (Axes::new(s.start.extend(s.base) + out * left, along, out)?, ring, right - left)
    };
    let mut band = Solid::extrude(&Profile::new(ring, Vec::new())?, &axes, deep)?;
    let through = Axes { origin: axes.origin - axes.z * PAST, ..axes };
    let mut tools = openings
        .iter()
        .map(|o| {
            let ring = if round(o) {
                let (r, middle) = (o.width / 2.0, DVec2::new(o.along + o.width / 2.0, o.sill + o.width / 2.0));
                (0..32).map(|k| middle + DVec2::from_angle(std::f64::consts::TAU * f64::from(k) / 32.0) * r).collect()
            } else {
                // (a door's goes on under the foot of the system)
                let foot = if o.sill > 0.0 || s.lies() { o.sill } else { o.sill - PAST - edge };
                vec![DVec2::new(o.along, foot), DVec2::new(o.along + o.width, foot), DVec2::new(o.along + o.width, o.sill + o.height), DVec2::new(o.along, o.sill + o.height)]
            };
            Solid::extrude(&Profile::new(ring, Vec::new())?, &through, deep + 2.0 * PAST)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if s.slopes() {
        // it rises from its line to the left of it
        let (up, steep) = (dir.perp().extend(0.0), s.pitch.tan());
        let foot = s.start.extend(0.0);
        for p in std::iter::once(&mut band).chain(&mut tools).flat_map(|solid| &mut solid.positions) {
            p.z += (*p - foot).dot(up) * steep;
        }
    }
    Ok((band, tools))
}

/// How far the band reaches past the start and the end of the line of `s`, where it meets another
/// system: one that runs through reaches as far as any of its layers, one that stops against the
/// other stops with the first of them.
fn ends(model: &Model, element: &Element, s: &SystemDef) -> (f64, f64) {
    let Some(ends) = joined_ends(model, element, s) else { return (0.0, 0.0) };
    let of = |ends: &[super::FaceEnd]| {
        let reaches = ends.iter().take(faces(s).len()).map(|e| e.reach);
        match ends.first() {
            None => 0.0,
            Some(own) if own.reach > 0.0 => reaches.fold(0.0, f64::max),
            Some(_) => reaches.fold(0.0, f64::min),
        }
    };
    (of(&ends.start), of(&ends.end))
}

#[cfg(test)]
mod tests {
    use crate::element::{Element, Shape, SystemDef};
    use crate::model::Model;
    use crate::ElementId;
    use bim_library::Library;
    use glam::DVec2;

    fn system() -> SystemDef {
        SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0, spacing: DVec2::ONE, member: DVec2::new(0.05, 0.1), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, grid: None, pitch: 0.0 }
    }

    fn placed(s: SystemDef) -> (Model, ElementId) {
        let mut model = Model::default();
        let element = Element::in_project(&model.grid, "Wall", None, Shape::System(s));
        let id = model.add(element).unwrap();
        (model, id)
    }

    fn volume(model: &Model, id: ElementId) -> f64 {
        model.band(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    #[test]
    fn a_frame_is_one_band_with_its_openings_and_its_gable() {
        let library = Library::starter();
        let mut s = system().typed_from(&library, "system.timber-frame-140").unwrap();
        let deep = s.thickness();
        let (model, id) = placed(s.clone());
        assert_eq!(model.band(id).unwrap().len(), 1);
        assert!((volume(&model, id) - 18.0 * deep).abs() < 1e-6);
        // it lies where the parts of the system lie
        let reach = |parts: &[crate::Part]| parts.iter().map(|p| p.solid.bounds()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap();
        let (band, whole) = (reach(&model.band(id).unwrap()), reach(&model.evaluate(id).unwrap()));
        assert!(band.0.distance(whole.0) < 1e-6 && band.1.distance(whole.1) < 1e-6, "{band:?} {whole:?}");
        s.openings = vec![crate::element::Opening { along: 2.0, sill: 0.0, width: 1.0, height: 2.0, framing: None }];
        let (model, id) = placed(s.clone());
        assert!((volume(&model, id) - 16.0 * deep).abs() < 1e-6);
        s.openings.clear();
        s.outline = vec![DVec2::ZERO, DVec2::new(6.0, 0.0), DVec2::new(3.0, 3.0)];
        let (model, id) = placed(s);
        assert!((volume(&model, id) - 9.0 * deep).abs() < 1e-6);
    }

    #[test]
    fn a_roof_is_a_band_along_its_slope() {
        let library = Library::starter();
        let t = library.system_types.iter().find(|t| t.group == bim_library::SystemGroup::Roof).unwrap();
        let s = SystemDef { pitch: 0.5, ..system().laid(t).unwrap() };
        let deep = s.thickness();
        let (model, id) = placed(s);
        // in plan 6 by 3, as thick as it is square to its slope
        assert!((volume(&model, id) - 18.0 * deep / 0.5f64.cos()).abs() < 1e-6);
        let reach = model.band(id).unwrap()[0].solid.bounds();
        assert!((reach.1.z - 3.0 * 0.5f64.tan()).abs() < 1e-6, "{reach:?}");
    }
}
