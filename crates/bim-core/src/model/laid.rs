//! How a run of a building service is laid ([`crate::Element::laid`]): of stiff pieces with
//! fittings between them, as a hose, or not worked out yet.
//!
//! - **A flexible run** is a round duct or pipe that bends. It is defined by its two ends as any
//!   run and leaves each of them the way it is joined there: straight on from the run or the tee
//!   it goes on from, straight out of the connector of an appliance. Between them it follows one
//!   smooth curve. It needs no bend and no transition; it may be the branch of a tee. Where it
//!   would bend tighter than it is thick it is shown straight between its ends.
//! - **A provisional run** says where a run is to come, of which size and for which service. It is
//!   shown as a thin line and has no fittings, no insulation and no lining until it is laid
//!   otherwise. What flows is counted through it as through any other.

use super::*;
use crate::solid::{Axes, Face};
use crate::Profile;

/// How a run is laid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Laid {
    #[default]
    Rigid,
    Flexible,
    Provisional,
}

impl Laid {
    pub const ALL: [Laid; 3] = [Laid::Rigid, Laid::Flexible, Laid::Provisional];

    pub fn is_rigid(&self) -> bool {
        *self == Laid::Rigid
    }

    /// The word a file and a property have for it.
    pub fn name(self) -> &'static str {
        match self {
            Laid::Rigid => "rigid",
            Laid::Flexible => "flexible",
            Laid::Provisional => "provisional",
        }
    }
}

/// How thick the line is that stands for a provisional run (metres).
const LINE: f64 = 0.02;
/// How far the curve goes on the way it leaves an end, as a part of the distance between the
/// ends: a quarter turn is then an arc of a circle, near enough.
const REACH: f64 = 0.39;
/// The straight pieces the curve is made of turn at most this far each (radians).
const TURN: f64 = std::f64::consts::PI / 24.0;

/// Whether the outline is round about its axis.
fn round(l: &LinearDef) -> bool {
    let Ok(profile) = l.profile.profile() else { return false };
    let outer = profile.outer();
    let radius = outer[0].length();
    outer.len() > 8 && outer.iter().all(|p| (p.length() - radius).abs() < 1e-4)
}

impl Element {
    /// The ways it can be laid: a flexible run is a round duct or pipe. None but the usual one for
    /// what is no run of a building service.
    pub fn ways_laid(&self) -> &'static [Laid] {
        match (&self.shape, self.linear_kind()) {
            (Shape::Linear(l), Some(LinearKind::Duct | LinearKind::Pipe)) if round(l) => &Laid::ALL,
            (Shape::Linear(_), Some(kind)) if kind.is_service() => &[Laid::Rigid, Laid::Provisional],
            _ => &[Laid::Rigid],
        }
    }

    /// How it is laid; as usual where it cannot be laid the way it says (a round duct made
    /// rectangular since).
    pub fn laid_as(&self) -> Laid {
        if self.laid.is_rigid() || !self.ways_laid().contains(&self.laid) { Laid::Rigid } else { self.laid }
    }
}

/// The line a flexible run follows, in pieces, and the way it goes at each point.
#[derive(Debug, Clone, PartialEq)]
struct Curve {
    points: Vec<DVec3>,
    ways: Vec<DVec3>,
}

impl Curve {
    /// From `a` the way `out`, to `b` where it comes in the way `into`. None where it would bend
    /// tighter than `reach`, or has no length.
    fn between((a, out): (DVec3, DVec3), (b, into): (DVec3, DVec3), reach: f64) -> Option<Self> {
        let far = a.distance(b);
        if far < crate::LINEAR_TOLERANCE {
            return None;
        }
        let (c, d) = (a + out * REACH * far, b - into * REACH * far);
        let at = |t: f64| {
            let s = 1.0 - t;
            (a * s * s * s + c * 3.0 * s * s * t + d * 3.0 * s * t * t + b * t * t * t, ((c - a) * s * s + (d - c) * 2.0 * s * t + (b - d) * t * t).try_normalize())
        };
        let of = |n: usize| -> Option<Self> {
            let (points, ways): (Vec<DVec3>, Vec<Option<DVec3>>) = (0..=n).map(|k| at(k as f64 / n as f64)).unzip();
            Some(Self { points, ways: ways.into_iter().collect::<Option<_>>()? })
        };
        let turned: f64 = of(32)?.ways.windows(2).map(|w| w[0].angle_between(w[1])).sum();
        let curve = of(if turned < 1e-6 { 1 } else { ((turned / TURN).ceil() as usize).clamp(4, 96) })?;
        let tight = |k: usize| curve.points[k].distance(curve.points[k + 1]) < reach * 1.01 * curve.ways[k].angle_between(curve.ways[k + 1]);
        (!(0..curve.points.len() - 1).any(tight)).then_some(curve)
    }

    fn length(&self) -> f64 {
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// `profile` along it, set off in the frame `axes` of the straight run between its ends.
    fn swept(&self, profile: &Profile, axes: &Axes) -> Result<Solid, Refusal> {
        let (mut x, mut y, mut way) = (axes.x, axes.y, axes.z);
        let mut positions = Vec::new();
        let rings: Vec<Vec<DVec2>> = std::iter::once(profile.outer())
            .chain(profile.holes().iter().map(|h| &h[..]))
            .enumerate()
            .map(|(k, ring)| {
                // (the outline to the left round what is solid, a hole to the right)
                let area: f64 = (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum();
                if (area > 0.0) == (k == 0) { ring.to_vec() } else { ring.iter().rev().copied().collect() }
            })
            .collect();
        // per ring and per section the numbers of its points
        let mut sections: Vec<Vec<Vec<u32>>> = vec![Vec::new(); rings.len()];
        for (point, next) in self.points.iter().zip(&self.ways) {
            let turn = glam::DQuat::from_rotation_arc(way, *next);
            (x, y, way) = (turn * x, turn * y, *next);
            for (ring, of) in rings.iter().zip(&mut sections) {
                let first = positions.len() as u32;
                positions.extend(ring.iter().map(|p| *point + x * p.x + y * p.y));
                of.push((first..positions.len() as u32).collect());
            }
        }
        let last = self.points.len() - 1;
        let mut faces = vec![
            Face { rings: sections.iter().map(|of| of[0].iter().rev().copied().collect()).collect() },
            Face { rings: sections.iter().map(|of| of[last].clone()).collect() },
        ];
        for of in &sections {
            for pair in of.windows(2) {
                let (here, next) = (&pair[0], &pair[1]);
                for i in 0..here.len() {
                    let j = (i + 1) % here.len();
                    // (a side between two sections that turn is not flat: two of three)
                    faces.push(Face { rings: vec![vec![here[i], here[j], next[j]]] });
                    faces.push(Face { rings: vec![vec![here[i], next[j], next[i]]] });
                }
            }
        }
        let solid = Solid { positions, faces };
        solid.check()?;
        Ok(solid)
    }
}

impl Model {
    /// Whether the runs `c` joins are all laid so that they have that fitting: a flexible one is
    /// at most the branch of a tee or closed by a cap, a provisional one has none.
    pub(super) fn laid_for(&self, c: &ConnectionDef) -> bool {
        c.members().filter_map(|id| Some((id, self.get(id)?.laid_as()))).all(|(id, laid)| match laid {
            Laid::Rigid => true,
            Laid::Flexible => matches!(c.kind, ConnectionKind::Cap(_)) || (matches!(c.kind, ConnectionKind::Tee(_)) && id != c.primary),
            Laid::Provisional => false,
        })
    }

    /// The body of run `e` where it is not laid as usual, in the frame of its tile.
    pub(super) fn laid_body(&self, e: &Element, l: &LinearDef) -> Option<Solid> {
        let laid = e.laid_as();
        if laid.is_rigid() {
            return None;
        }
        let member = Member::of(l).ok()?;
        match laid {
            Laid::Rigid => None,
            Laid::Flexible => self.curve_of(e, &member)?.swept(&member.profile, &member.axes).ok(),
            Laid::Provisional => join::finish(&Member { profile: Profile::circle(LINE).ok()?, ..member }, None, None, &[], &[]).ok(),
        }
    }

    /// The cover `body` round flexible run `e` (or in it) along its curve.
    pub(super) fn laid_cover(&self, e: &Element, body: &Member) -> Option<Solid> {
        (e.laid_as() == Laid::Flexible).then(|| self.curve_of(e, body)?.swept(&body.profile, &body.axes).ok()).flatten()
    }

    /// How long run `id` is: a flexible one along its curve, any other from end to end. None for
    /// what is no linear element.
    pub fn run_length(&self, id: ElementId) -> Option<f64> {
        let e = self.get(id)?;
        let Shape::Linear(l) = &e.shape else { return None };
        let straight = l.start.distance(l.end);
        if e.laid_as() != Laid::Flexible {
            return Some(straight);
        }
        let member = Member::of(l).ok()?;
        Some(self.curve_of(e, &member).map_or(straight, |curve| curve.length()))
    }

    /// How long the piece between the fittings of run `id` is, along its middle: what is cut for a
    /// stiff run. None for what is no linear element, and for a run whose fittings leave nothing.
    pub fn cut_length(&self, id: ElementId) -> Option<f64> {
        let e = self.get(id)?;
        let Shape::Linear(l) = &e.shape else { return None };
        if e.laid_as() == Laid::Flexible {
            return self.run_length(id);
        }
        let member = Member::of(l).ok()?;
        let far = |at: DVec3| (at - member.axes.origin).dot(member.axes.z);
        let cut = self.joined(id, e.tile).ends();
        let [from, to] = [(0, member.start()), (1, member.end())].map(|(k, end)| cut[k].and_then(|plane| join::along(&member.axes, &plane)).unwrap_or_else(|| far(end)));
        Some(to - from).filter(|long| *long > 0.0)
    }

    /// The curve of flexible run `e`, whose straight line and profile are those of `member`.
    fn curve_of(&self, e: &Element, member: &Member) -> Option<Curve> {
        let along = member.axes.z;
        let cut = self.joined(e.id, e.tile).ends();
        let origin = self.grid.origin(e.tile);
        let ends = [member.start(), member.end()];
        let [a, b] = [0, 1].map(|k| match cut[k].and_then(|plane| join::along(&member.axes, &plane)) {
            // (a tee leads it off, or a cap closes it, along the line between its ends)
            Some(far) => (member.axes.origin + along * far, along),
            None => (ends[k], self.way_at(e, ends[k] + origin, along, k == 0)),
        });
        Curve::between(a, b, member.radius())
    }

    /// The way flexible run `e` goes at its end `at` (in the project's coordinates), its line
    /// being `along`: away from what it is on at its start, into it at its end.
    fn way_at(&self, e: &Element, at: DVec3, along: DVec3, start: bool) -> DVec3 {
        let kind = e.linear_kind();
        let towards = |out: DVec3| if start { out } else { -out };
        let port = |other: &Element| {
            let origin = self.grid.origin(other.tile);
            other.connectors().into_iter().find(|c| LinearKind::of_service(c.role) == kind && serves(e.service, c.service.or(other.service)) && at.distance(c.at + origin) < TOUCH).map(|c| c.out)
        };
        if let Some(out) = self.near_point(Kind::Port, at, TOUCH).into_iter().filter(|o| o.id != e.id).find_map(port) {
            return towards(out);
        }
        let run = |other: &Element| {
            let l = self.member(other.id).ok()?;
            let out = match (at.distance(l.start) < TOUCH, at.distance(l.end) < TOUCH) {
                (true, _) => l.start - l.end,
                (_, true) => l.end - l.start,
                _ => return None,
            };
            Some((towards(out.try_normalize()?), other.laid_as()))
        };
        let next = self.near_point(Kind::Line, at, TOUCH).into_iter().filter(|o| o.id != e.id && o.linear_kind() == kind && serves(e.service, o.service)).find_map(run);
        match next {
            // (two hoses meet halfway between the two ways)
            Some((way, Laid::Flexible)) => (way + along).try_normalize().unwrap_or(along),
            Some((way, _)) => way,
            None => along,
        }
    }

    /// The flexible runs with an end on what is changed: `now` or `was` in either model.
    pub(crate) fn hoses_on(&self, changed: &[(Option<&Element>, &Model)]) -> Vec<ElementId> {
        let points: Vec<DVec3> = changed
            .iter()
            .filter_map(|(e, model)| Some(((*e)?, model)))
            .flat_map(|(e, model)| {
                let origin = model.grid.origin(e.tile);
                match &e.shape {
                    Shape::Linear(l) => vec![l.start + origin, l.end + origin],
                    Shape::Point(_) => e.connectors().iter().map(|c| c.at + origin).collect(),
                    _ => Vec::new(),
                }
            })
            .collect();
        let on = |id: ElementId, p: &DVec3| self.member(id).is_ok_and(|l| [l.start, l.end].iter().any(|q| p.distance(*q) < TOUCH));
        let hoses = |p: &DVec3| -> Vec<ElementId> { self.near_point(Kind::Line, *p, TOUCH).into_iter().filter(|e| e.laid_as() == Laid::Flexible && on(e.id, p)).map(|e| e.id).collect() };
        points.iter().flat_map(hoses).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LinearRole, PointRole, ProfileDef};

    fn duct(m: &mut Model, start: [f64; 3], end: [f64; 3], laid: Laid) -> ElementId {
        let shape = Shape::Linear(LinearDef { start: start.into(), end: end.into(), profile: ProfileDef::Circle { diameter: 0.2 }, roll: 0.0, role: LinearRole::Duct });
        let mut e = Element::in_project(&m.grid, "Duct", None, shape);
        e.laid = laid;
        m.add(e).unwrap()
    }

    #[test]
    fn a_flexible_run_goes_on_straight_from_what_it_is_on_and_is_as_long_as_its_curve() {
        let mut m = Model::default();
        let main = duct(&mut m, [0.0, 0.0, 3.0], [4.0, 0.0, 3.0], Laid::Rigid);
        // a quarter turn of 1 m: from along x to along y
        let hose = duct(&mut m, [4.0, 0.0, 3.0], [5.0, 1.0, 3.0], Laid::Flexible);
        let next = duct(&mut m, [5.0, 1.0, 3.0], [5.0, 4.0, 3.0], Laid::Rigid);
        assert!(m.update_joins("Join", None).0.is_empty(), "it needs no bends");
        let long = m.run_length(hose).unwrap();
        assert!((long - std::f64::consts::FRAC_PI_2).abs() < 0.01, "{long}");
        let parts = m.evaluate(hose).unwrap();
        let area = ProfileDef::Circle { diameter: 0.2 }.profile().unwrap().area();
        assert!((parts[0].solid.volume() / (area * long) - 1.0).abs() < 0.01, "{}", parts[0].solid.volume());
        // it bows out from the line between its ends, no farther than the arc and its own half
        let (lo, hi) = parts[0].solid.bounds();
        assert!(lo.x > 3.9 && (hi.x - 5.1).abs() < 0.01 && (lo.y + 0.1).abs() < 0.01 && hi.y < 1.1, "{lo} {hi}");
        // the run it goes on into is turned: it is made again
        let before = m.clone();
        let mut turned = m.get(next).unwrap().clone();
        if let Shape::Linear(l) = &mut turned.shape {
            l.end += DVec3::new(3.0, 0.0, 0.0);
        }
        m.replace(turned).unwrap();
        assert!(m.touched_since(&before).unwrap().contains(&hose));
        assert!(m.run_length(hose).unwrap() < long);
        assert_eq!(m.run_length(main), Some(4.0));
    }

    #[test]
    fn a_run_is_cut_between_its_fittings() {
        let mut m = Model::default();
        let one = duct(&mut m, [0.0, 0.0, 3.0], [4.0, 0.0, 3.0], Laid::Rigid);
        assert_eq!(m.cut_length(one), Some(4.0));
        let next = duct(&mut m, [4.0, 0.0, 3.0], [4.0, 3.0, 3.0], Laid::Rigid);
        assert_eq!(m.update_joins("Join", None).0.len(), 1, "a bend");
        let area = ProfileDef::Circle { diameter: 0.2 }.profile().unwrap().area();
        for (id, line) in [(one, 4.0), (next, 3.0)] {
            let long = m.cut_length(id).unwrap();
            assert!(long < line - 0.05, "{long}: the bend takes its part");
            let body: f64 = m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum();
            assert!((body / (area * long) - 1.0).abs() < 0.02, "{body} over {long}");
            assert_eq!(m.run_length(id), Some(line), "its line stays as long");
        }
    }

    #[test]
    fn a_flexible_run_leaves_a_tee_and_a_connector_square() {
        let mut m = Model::default();
        duct(&mut m, [0.0, 0.0, 3.0], [8.0, 0.0, 3.0], Laid::Rigid);
        // a grille with its connector on top
        let grille = Shape::Point(PointDef { at: DVec3::new(4.0, 3.0, 2.0), rotation: 0.0, size: DVec3::new(0.3, 0.3, 0.1), opening: None, mirrored: false, role: PointRole::AirTerminal });
        let grille = m.add(Element::in_project(&m.grid.clone(), "Grille", None, grille)).unwrap();
        let on = m.connectors(grille)[0].0;
        assert!((on.out - DVec3::Z).length() < 1e-9);
        let hose = duct(&mut m, [4.0, 0.0, 3.0], on.at.into(), Laid::Flexible);
        let added = m.update_joins("Join", None).0;
        assert!(matches!(&added[..], [tee] if matches!(&m.get(*tee).unwrap().shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Tee(_)) && c.secondary == hose)), "{added:?}");
        let e = m.get(hose).unwrap();
        let Shape::Linear(l) = &e.shape else { unreachable!() };
        let curve = m.curve_of(e, &Member::of(l).unwrap()).unwrap();
        assert!((*curve.ways.last().unwrap() + DVec3::Z).length() < 1e-6, "it comes down onto the grille: {:?}", curve.ways.last());
        assert!((curve.ways[0] - (l.end - l.start).normalize()).length() < 1e-6);
        assert!(curve.points[0].distance(l.start) > 0.05, "it starts where the tee ends");
        assert!(m.evaluate(hose).is_ok_and(|p| p[0].solid.check().is_ok()));
    }

    #[test]
    fn a_provisional_run_is_a_line_without_fittings_until_it_is_laid() {
        let mut m = Model::default();
        let a = duct(&mut m, [0.0, 0.0, 3.0], [4.0, 0.0, 3.0], Laid::Provisional);
        let b = duct(&mut m, [4.0, 0.0, 3.0], [4.0, 4.0, 3.0], Laid::Provisional);
        assert!(m.update_joins("Join", None).0.is_empty());
        assert!(m.evaluate(a).unwrap()[0].solid.volume() < 0.002);
        for id in [a, b] {
            let mut e = m.get(id).unwrap().clone();
            e.laid = Laid::Rigid;
            m.replace(e).unwrap();
        }
        assert_eq!(m.update_joins("Join", Some(&[a, b])).0.len(), 1, "the bend");
        assert!(m.evaluate(a).unwrap()[0].solid.volume() > 0.05);
        // and back: the bend goes
        let mut e = m.get(b).unwrap().clone();
        e.laid = Laid::Provisional;
        m.replace(e).unwrap();
        assert_eq!(m.update_joins("Join", Some(&[b])).1.len(), 1);
        // a rectangular duct does not bend
        let mut e = m.get(a).unwrap().clone();
        e.laid = Laid::Flexible;
        assert_eq!(e.laid_as(), Laid::Flexible);
        if let Shape::Linear(l) = &mut e.shape {
            l.profile = ProfileDef::Rectangle { width: 0.3, height: 0.2 };
        }
        assert_eq!(e.laid_as(), Laid::Rigid);
    }
}
