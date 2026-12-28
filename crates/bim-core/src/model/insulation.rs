//! The insulation round the ducts and the pipes. A run says what is round it
//! ([`crate::Element::insulation`]); its body then has that too, as a part of its own. It is
//! hollow and follows the outside of the run at the thickness given, from fitting to fitting, and
//! closes round a cap. A fitting says nothing of its own: a bend and a transition have insulation
//! when both their runs do, a tee has that of its branch. Where a bend is too sharp to have it at
//! its inner side, the insulation of both runs goes on to the corner and meets there in a mitre.
//!
//! A duct may have a lining inside it as well ([`crate::Element::lining`]), against its wall. It
//! goes through the fittings by the same rules, and what flows has so much less room.

use super::*;
use crate::element::PartSolid;

/// The class of insulation (IFC): a covering.
const CLASS: &str = "IfcCovering";

/// The insulation round a run of a building service, or the lining inside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Insulation {
    /// The type of the library it is of (by its id), when it is of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The material (a key of the library).
    pub material: String,
    /// How thick it is (metres).
    pub thickness: f64,
}

impl Element {
    /// The insulation round it. None on what takes none, or where its thickness is no thickness.
    pub fn insulated(&self) -> Option<&Insulation> {
        self.insulation.as_deref().filter(|_| self.laid_as() != Laid::Provisional).filter(|i| i.thickness.is_finite() && i.thickness > 1e-4 && self.linear_kind().is_some_and(LinearKind::takes_insulation))
    }

    /// The lining inside it. None on what is no duct, or where its thickness is no thickness.
    pub fn lined(&self) -> Option<&Insulation> {
        self.lining.as_deref().filter(|_| self.laid_as() != Laid::Provisional).filter(|i| i.thickness.is_finite() && i.thickness > 1e-4 && self.linear_kind().is_some_and(LinearKind::takes_lining))
    }

    /// Of the parts of the body of a run, the lining inside it.
    pub fn lining_in<'a>(&self, parts: &'a [Part]) -> Option<&'a Part> {
        // (it comes after the insulation, see `insulation_parts`)
        let round = usize::from(self.insulated().is_some());
        parts.iter().filter(|p| self.is_insulation(p)).nth(round).filter(|_| self.lined().is_some())
    }

    /// Whether `part` of its body is the insulation round it or the lining inside it, and not what
    /// it is itself.
    pub fn is_insulation(&self, part: &Part) -> bool {
        part.class == CLASS && matches!(self.shape, Shape::Linear(_) | Shape::Connection(_))
    }
}

/// How the fitting `kind` joins its runs, when it is one that insulation goes round.
fn fitting(kind: &ConnectionKind) -> Option<JoinKind> {
    Some(match kind {
        ConnectionKind::Bend(b) => JoinKind::Bend(*b),
        ConnectionKind::Tee(t) => JoinKind::Tee(*t),
        ConnectionKind::Transition(t) => JoinKind::Transition(*t),
        _ => return None,
    })
}

impl Model {
    /// The insulation that is part of the body of `element`: that round a run, or round a fitting,
    /// and after it the lining inside.
    pub(super) fn insulation_parts(&self, element: &Element) -> Vec<Part> {
        match &element.shape {
            Shape::Linear(l) => {
                let covers = [(element.insulated(), 1.0), (element.lined(), -1.0)];
                covers
                    .into_iter()
                    .filter_map(|(cover, side)| cover.map(|c| (c, side * c.thickness)))
                    .filter_map(|(cover, thick)| {
                        let solid = self.round_run(element, l, thick).ok()?;
                        Some(Part { class: CLASS, tile: element.tile, solid, material: Some(cover.material.clone()) })
                    })
                    .collect()
            }
            Shape::Connection(c) => self.parts_of_join(element, &[self.round_fitting(c, false), self.round_fitting(c, true)].concat()),
            _ => Vec::new(),
        }
    }

    /// The insulation `thick` round `run`, in the frame of its tile; its lining where `thick` is
    /// less than nothing.
    fn round_run(&self, run: &Element, l: &LinearDef, thick: f64) -> Result<Solid, Refusal> {
        let body = join::wrapped(&Member::of(l)?, thick)?;
        if let Some(solid) = self.laid_cover(run, &body) {
            return Ok(solid);
        }
        let offset = self.grid.offset(TileKey::default(), run.tile);
        let mut ends: [Option<(Option<f64>, Plane)>; 2] = [None, None];
        let mut openings = Vec::new();
        for e in self.connections_of(run.id) {
            let Shape::Connection(c) = &e.shape else { continue };
            // (it goes round a cap as round the run)
            if !c.joins(run.id) || matches!(c.kind, ConnectionKind::Cap(_)) {
                continue;
            }
            let made = self.join_of(e);
            let Ok((members, result)) = made.as_ref() else { continue };
            // (what flows goes on into a branch through the lining as through the wall)
            if thick < 0.0 && matches!(c.kind, ConnectionKind::Tee(_)) {
                openings.extend(result.removals.iter().filter(|(k, _)| members.get(*k) == Some(&run.id)).map(|(_, hole)| hole.translated(offset)));
            }
            let sharp = if thick > 0.0 { self.corner_of(c) } else { None };
            for (k, which, plane) in sharp.as_ref().unwrap_or(&result.trims) {
                if members.get(*k) != Some(&run.id) {
                    continue;
                }
                let plane = Plane { point: plane.point + offset, normal: plane.normal };
                let at = join::along(&body.axes, &plane);
                let own = &mut ends[(*which == MemberEnd::End) as usize];
                if own.as_ref().is_none_or(|(before, _)| join::shorter(*which, *before, at)) {
                    *own = Some((at, plane));
                }
            }
        }
        let [start, end] = ends.map(|end| end.map(|(_, plane)| plane));
        join::finish(&body, start, end, &[], &openings)
    }

    /// How thick the insulation of run `id` is; 0 without any. `inside`: its lining, less than
    /// nothing.
    fn wrap_of(&self, id: ElementId, inside: bool) -> f64 {
        let Some(e) = self.get(id) else { return 0.0 };
        if inside { e.lined().map_or(0.0, |i| -i.thickness) } else { e.insulated().map_or(0.0, |i| i.thickness) }
    }

    /// Where the insulation of the two runs of bend `c` is cut, when there is no room for it round
    /// the bend itself: at the corner of their axes. None where the bend has its own.
    fn corner_of(&self, c: &ConnectionDef) -> Option<Vec<(usize, MemberEnd, Plane)>> {
        let ConnectionKind::Bend(_) = c.kind else { return None };
        let thick = [c.primary, c.secondary].map(|id| self.wrap_of(id, false));
        if thick.contains(&0.0) || !self.round_fitting(c, false).is_empty() {
            return None;
        }
        let members = [self.member(c.primary).ok()?, self.member(c.secondary).ok()?];
        join::cuts(JoinKind::Mitre, &[Member::of(&members[0]).ok()?, Member::of(&members[1]).ok()?]).ok().map(|made| made.trims)
    }

    /// The insulation round fitting `c`, or the lining `inside` it, in the frame of tile (0, 0): none where its runs have
    /// none, or where there is no room for it.
    fn round_fitting(&self, c: &ConnectionDef, inside: bool) -> Vec<PartSolid> {
        let Some(kind) = fitting(&c.kind) else { return Vec::new() };
        let of = |id: ElementId| self.member(id).and_then(|l| Member::of(&l));
        let mut parts = Vec::new();
        for other in c.members().skip(1) {
            let thick = [self.wrap_of(c.primary, inside), self.wrap_of(other, inside)];
            if thick[1] == 0.0 || (thick[0] == 0.0 && !matches!(kind, JoinKind::Tee(_))) {
                continue;
            }
            let (Ok(first), Ok(second)) = (of(c.primary), of(other)) else { continue };
            let material = self.get(other).and_then(|e| if inside { e.lined() } else { e.insulated() }).map(|i| i.material.clone());
            let round = join::wrapping(kind, &first, &second, thick).unwrap_or_default();
            parts.extend(round.into_iter().map(|solid| PartSolid { class: CLASS, solid, material: material.clone() }));
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::join::Bend;
    use crate::{LinearRole, PlanarDef, ProfileDef, SlabRole};
    use std::f64::consts::PI;

    fn duct(m: &mut Model, start: [f64; 3], end: [f64; 3], profile: ProfileDef, thickness: f64) -> ElementId {
        let shape = Shape::Linear(LinearDef { start: start.into(), end: end.into(), profile, roll: 0.0, role: LinearRole::Duct });
        let mut e = Element::in_project(&m.grid, "Duct", None, shape);
        e.insulation = (thickness > 0.0).then(|| Box::new(Insulation { kind: None, material: "mineral-wool".into(), thickness }));
        m.add(e).unwrap()
    }

    const SQUARE: ProfileDef = ProfileDef::Rectangle { width: 0.3, height: 0.2 };

    /// The volume of the insulation in the body of `id`, and that of the rest of it.
    fn volumes(m: &Model, id: ElementId) -> (f64, f64) {
        let e = m.get(id).unwrap();
        let parts = m.evaluate(id).unwrap();
        let of = |round: bool| parts.iter().filter(|p| e.is_insulation(p) == round).map(|p| p.solid.volume()).sum::<f64>();
        (of(true), of(false))
    }

    /// The area across insulation `t` round a rectangle of 300 by 200.
    fn across(t: f64) -> f64 {
        (0.3 + 2.0 * t) * (0.2 + 2.0 * t) - 0.3 * 0.2
    }

    #[test]
    fn insulation_lies_round_a_run_and_is_not_counted_as_the_run() {
        let mut m = Model::default();
        let bare = duct(&mut m, [0.0, 0.0, 3.0], [4.0, 0.0, 3.0], SQUARE, 0.0);
        let id = duct(&mut m, [0.0, 5.0, 3.0], [4.0, 5.0, 3.0], SQUARE, 0.03);
        assert_eq!(m.evaluate(bare).unwrap().len(), 1);
        let (round, own) = volumes(&m, id);
        assert!((round - across(0.03) * 4.0).abs() < 1e-9, "{round}");
        assert!((own - volumes(&m, bare).1).abs() < 1e-9);
        let parts = m.evaluate(id).unwrap();
        assert!((crate::exact::volume_of(m.get(id).unwrap(), &parts) - own).abs() < 1e-9);
        // a beam or a cable tray has none, whatever its data say
        let mut tray = m.get(id).unwrap().clone();
        if let Shape::Linear(l) = &mut tray.shape {
            l.role = LinearRole::CableTray;
        }
        assert!(tray.insulated().is_none());
        // and it is kept with the project; a project without any reads as before
        let read: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(read.get(id).unwrap().insulation, m.get(id).unwrap().insulation);
        assert!(!serde_json::to_string(m.get(bare).unwrap()).unwrap().contains("insulation"));
    }

    #[test]
    fn a_lining_lies_inside_a_duct_and_its_fittings_and_leaves_less_room() {
        let mut m = Model::default();
        let hollow = |b: f64, h: f64| ProfileDef::Catalogue { designation: String::new(), shape: bim_library::ProfileShape::Rhs { h, b, t: 0.001, r_out: 0.0, r_in: 0.0 } };
        let mut lined = |start: [f64; 3], end: [f64; 3]| {
            let id = duct(&mut m, start, end, hollow(0.302, 0.202), 0.0);
            let mut e = m.get(id).unwrap().clone();
            e.lining = Some(Box::new(Insulation { kind: None, material: "mineral-wool".into(), thickness: 0.025 }));
            m.insert(e);
            id
        };
        let a = lined([0.0, 0.0, 3.0], [4.0, 0.0, 3.0]);
        let b = lined([4.0, 0.0, 3.0], [4.0, 4.0, 3.0]);
        let across = 0.3 * 0.2 - 0.25 * 0.15;
        assert!((volumes(&m, a).0 - across * 4.0).abs() < 1e-9);
        let e = m.get(a).unwrap();
        assert!(e.lining_in(&m.evaluate(a).unwrap()).is_some());
        assert!((crate::flow::clear_area_of(e) - 0.25 * 0.15).abs() < 1e-9);
        // up to the bend, and through it
        let bend = m.add(Element::in_project(&m.grid, "Bend", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Bend(Bend::of(LinearRole::Duct)), a, b)))).unwrap();
        assert!((volumes(&m, a).0 - across * (4.0 - 0.302)).abs() < 1e-9);
        assert!(volumes(&m, bend).0 > 0.0);
        // a branch takes its bore out of the lining of the duct it is on
        let c = duct(&mut m, [2.0, 0.0, 3.0], [2.0, 3.0, 3.0], hollow(0.102, 0.102), 0.0);
        m.add(Element::in_project(&m.grid, "Tee", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Tee(crate::join::Tee::of(LinearRole::Duct)), a, c)))).unwrap();
        let taken = across * (4.0 - 0.302) - volumes(&m, a).0;
        assert!(taken > 0.1 * 0.1 * 0.025 - 1e-9 && taken < 0.02 * 0.025, "{taken}");
        // one with no room inside for it has none, a pipe neither
        let mut e = m.get(b).unwrap().clone();
        e.lining.as_mut().unwrap().thickness = 0.1;
        m.insert(e.clone());
        assert_eq!(volumes(&m, b).0, 0.0);
        if let Shape::Linear(l) = &mut e.shape {
            l.role = LinearRole::Pipe;
        }
        assert!(e.lined().is_none());
    }

    #[test]
    fn a_bend_and_a_tee_have_the_insulation_of_their_runs() {
        let mut m = Model::default();
        let a = duct(&mut m, [0.0, 0.0, 3.0], [4.0, 0.0, 3.0], SQUARE, 0.03);
        let b = duct(&mut m, [4.0, 0.0, 3.0], [4.0, 4.0, 3.0], SQUARE, 0.03);
        let bend = m.add(Element::in_project(&m.grid, "Bend", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Bend(Bend::of(LinearRole::Duct)), a, b)))).unwrap();
        // the runs up to the bend, whose radius is their width; a quarter turn of that radius
        // (in steps of 15 degrees, a little less than round)
        let (run, _) = volumes(&m, a);
        assert!((run - across(0.03) * 3.7).abs() < 1e-9, "{run}");
        let (round, _) = volumes(&m, bend);
        let quarter = across(0.03) * 0.3 * PI / 2.0;
        assert!(round < quarter && round > quarter * 0.97, "{round} {quarter}");
        // a branch: from the insulation of the main to where its own run begins
        let c = duct(&mut m, [2.0, 0.0, 3.0], [2.0, 3.0, 3.0], SQUARE, 0.03);
        let tee = crate::join::Tee::of(LinearRole::Duct);
        let joint = m.add(Element::in_project(&m.grid, "Tee", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Tee(tee), a, c)))).unwrap();
        let (round, _) = volumes(&m, joint);
        assert!((round - across(0.03) * (tee.length - 0.03)).abs() < 1e-9, "{round}");
        // the main without any: the whole branch
        let mut plain = m.get(a).unwrap().clone();
        plain.insulation = None;
        m.replace(plain).unwrap();
        let (round, _) = volumes(&m, joint);
        assert!((round - across(0.03) * tee.length).abs() < 1e-9, "{round}");
        // and the bend, of which one run has none, has none
        assert_eq!(volumes(&m, bend).0, 0.0);
    }

    #[test]
    fn insulation_too_thick_for_a_sharp_bend_meets_in_the_corner() {
        let mut m = Model::default();
        let small = ProfileDef::Rectangle { width: 0.02, height: 0.02 };
        let a = duct(&mut m, [0.0, 0.0, 3.0], [1.0, 0.0, 3.0], small.clone(), 0.013);
        let b = duct(&mut m, [1.0, 0.0, 3.0], [1.0, 1.0, 3.0], small, 0.013);
        let bend = m.add(Element::in_project(&m.grid, "Bend", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Bend(Bend::of(LinearRole::Duct)), a, b)))).unwrap();
        let area = 0.046 * 0.046 - 0.02 * 0.02;
        for id in [a, b] {
            let (round, _) = volumes(&m, id);
            // (cut at the slant in the corner: as long as the axis)
            assert!((round - area).abs() < 1e-9, "{round} {area}");
        }
        assert_eq!(volumes(&m, bend).0, 0.0);
        // at a radius that has room for it, round the bend itself
        let mut wide = m.get(bend).unwrap().clone();
        if let Shape::Connection(c) = &mut wide.shape {
            c.kind = ConnectionKind::Bend(Bend { radius: 3.0, ..Bend::of(LinearRole::Duct) });
        }
        m.replace(wide).unwrap();
        assert!(volumes(&m, bend).0 > 0.0);
        assert!((volumes(&m, a).0 - area * 0.94).abs() < 1e-9);
    }

    #[test]
    fn a_hole_for_an_insulated_run_has_room_for_the_insulation() {
        let mut m = Model::default();
        let form = PlanarForm::Slab { outline: [[-1.0, -4.0], [9.0, -4.0], [9.0, 4.0], [-1.0, 4.0]].map(DVec2::from).to_vec(), holes: Vec::new(), top: 3.0, role: SlabRole::Floor, bulges: Vec::new(), slope: None };
        m.add(Element::in_project(&m.grid, "Floor", None, Shape::Planar(PlanarDef { form, thickness: 0.25, openings: Vec::new(), build_up: None }))).unwrap();
        let round = |d: f64| ProfileDef::Catalogue { designation: "Pipe".into(), shape: bim_library::ProfileShape::Chs { d, t: 0.002 } };
        let id = duct(&mut m, [2.0, 0.0, 0.0], [2.0, 0.0, 5.0], round(0.1), 0.03);
        let crossing = m.crossings(id).unwrap()[0];
        assert!(crossing.round);
        assert!((crossing.size - DVec2::splat(0.16)).abs().max_element() < 1e-3, "{:?}", crossing.size);
    }
}
