//! What flows through the runs of the building services: the terminals say how much they take or
//! give, and every run carries what the terminals beyond it add up to, seen from the unit that
//! feeds them. Also the parts that stand in a run: a damper, a valve, a pump. What is lost of the
//! pressure on the way is worked out in [`loss`].

pub mod check;
pub mod loss;

use crate::element::{Connector, Service};
use crate::{join, ConnectionDef, ConnectionKind, Element, ElementId, LinearDef, LinearKind, LinearRole, Model, PointDef, PointRole, Refusal, Shape};
use glam::DVec3;
use std::collections::{BTreeMap, VecDeque};

/// How near two points are to count as one (metres).
const TOUCH: f64 = 1e-3;
/// How much of a run is left at least on either side of a part put in it (metres).
const LEFT: f64 = 0.02;
/// How steep a run may be to have a part put in it, that stands level: its rise to its length.
const LEVEL: f64 = 0.03;

/// What a run carries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flow {
    /// Cubic metres an hour.
    pub hourly: f64,
    /// Metres a second, through the clear section of the run; none where that has no size.
    pub speed: Option<f64>,
}

/// What flows through a run, as far as the friction in it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fluid {
    /// Kilograms a cubic metre.
    pub density: f64,
    /// The kinematic viscosity (square metres a second).
    pub viscosity: f64,
}

impl Fluid {
    /// Air at 20 °C.
    pub const AIR: Fluid = Fluid { density: 1.2, viscosity: 15.1e-6 };
    /// Water at 10 °C, as it comes from the main.
    pub const COLD_WATER: Fluid = Fluid { density: 999.7, viscosity: 1.307e-6 };
    /// Water at 60 °C.
    pub const HOT_WATER: Fluid = Fluid { density: 983.2, viscosity: 0.474e-6 };
}

impl Service {
    /// What fills its runs. None where a run is not filled (a waste pipe, a rain pipe), carries
    /// no air or water, or what it carries has to be told first (gas).
    pub fn fluid(self) -> Option<Fluid> {
        match self {
            Service::SupplyAir | Service::ReturnAir | Service::ExhaustAir => Some(Fluid::AIR),
            Service::ColdWater | Service::FireWater => Some(Fluid::COLD_WATER),
            Service::HotWater | Service::HeatingSupply | Service::HeatingReturn => Some(Fluid::HOT_WATER),
            Service::Waste | Service::RainWater | Service::Gas | Service::Power | Service::Data => None,
        }
    }
}

/// Below this Reynolds number what flows does so in layers.
const LAMINAR: f64 = 2300.0;

/// The pressure lost to friction in a straight run of `profile` through which `hourly` cubic
/// metres an hour of `fluid` flow, in pascals a metre; `roughness`: that of the inside of its wall
/// (metres). By Darcy and Weisbach over the hydraulic diameter, four times the clear area by its
/// outline; the friction factor is 64/Re in layered flow and else that of Colebrook and White,
/// also just above the limit, which is on the safe side. None where the run has no size or
/// nothing flows. Fittings and parts are not in it.
pub fn friction(profile: &crate::ProfileDef, hourly: f64, fluid: Fluid, roughness: f64) -> Option<f64> {
    let (area, across) = clear_section(profile, 0.0)?;
    friction_through(area, across, hourly, fluid, roughness)
}

/// The clear area of a run of `profile` with a lining so many metres thick in it (square metres),
/// and its hydraulic diameter (metres); none where it has no size.
fn clear_section(profile: &crate::ProfileDef, lining: f64) -> Option<(f64, f64)> {
    let ring = clear_ring(profile, lining)?;
    let area = ring_area(&ring);
    let wet = (0..ring.len()).map(|k| ring[k].distance(ring[(k + 1) % ring.len()])).sum::<f64>();
    (area > 1e-9 && wet > 0.0).then(|| (area, 4.0 * area / wet))
}

/// What flows through a run of `profile` flows within this: inside the wall of a tube, else its
/// outline, and within the lining where that has room.
fn clear_ring(profile: &crate::ProfileDef, lining: f64) -> Option<Vec<glam::DVec2>> {
    let profile = profile.profile().ok()?;
    let ring = profile.holes().iter().max_by(|a, b| ring_area(a).total_cmp(&ring_area(b))).map_or_else(|| profile.outer().to_vec(), Clone::clone);
    let (lo, hi) = ring.iter().fold((ring[0], ring[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let room = lining > 0.0 && !profile.holes().is_empty() && (hi - lo).min_element() > 2.0 * lining + crate::LINEAR_TOLERANCE;
    Some(if room { join::grown(&ring, -lining) } else { ring })
}

fn ring_area(ring: &[glam::DVec2]) -> f64 {
    (0..ring.len()).map(|k| ring[k].perp_dot(ring[(k + 1) % ring.len()])).sum::<f64>().abs() / 2.0
}

/// As [`friction`], through a clear `area` of hydraulic diameter `across`.
fn friction_through(area: f64, across: f64, hourly: f64, fluid: Fluid, roughness: f64) -> Option<f64> {
    if !(hourly > 0.0 && roughness >= 0.0) {
        return None;
    }
    let speed = hourly / 3600.0 / area;
    let reynolds = speed * across / fluid.viscosity;
    let factor = if reynolds < LAMINAR {
        64.0 / reynolds
    } else {
        // (what it asks for is the inverse of the root; a few rounds settle it)
        let next = |root: f64| -2.0 * (roughness / (3.71 * across) + 2.51 * root / reynolds).log10();
        (0..30).fold(7.0, |root, _| next(root)).powi(-2)
    };
    Some(factor / across * fluid.density * speed * speed / 2.0)
}

impl PointRole {
    /// The runs it stands in, when it is a part of a run: they stop at either side of it.
    pub fn in_line(self) -> Option<LinearRole> {
        match self {
            PointRole::Valve | PointRole::Pump | PointRole::Meter => Some(LinearRole::Pipe),
            PointRole::Damper | PointRole::FireDamper | PointRole::Silencer | PointRole::Fan => Some(LinearRole::Duct),
            _ => None,
        }
    }

    /// Whether it says how much flows: a terminal, where a run ends in a room.
    pub fn takes_flow(self) -> bool {
        matches!(self, PointRole::AirTerminal | PointRole::Sanitary | PointRole::Radiator | PointRole::Sprinkler | PointRole::FloorDrain)
    }
}

/// The role of a point element that is no door, window or opening.
fn role_of(e: &Element) -> Option<PointRole> {
    match &e.shape {
        Shape::Point(PointDef { opening: None, role, .. }) => Some(*role),
        _ => None,
    }
}

/// A run with what the flow asks of it.
struct Run {
    id: ElementId,
    line: LinearDef,
    kind: LinearKind,
    service: Option<Service>,
    /// How thick its lining is (metres), 0 without one.
    lining: f64,
}

impl Run {
    fn takes(&self, kind: LinearKind, service: Option<Service>) -> bool {
        self.kind == kind && (self.service.is_none() || service.is_none() || self.service == service)
    }

    /// Its clear area and hydraulic diameter (see [`clear_section`]).
    fn clear(&self) -> Option<(f64, f64)> {
        clear_section(&self.line.profile, self.lining)
    }

    fn section(&self) -> f64 {
        self.clear().map_or(0.0, |(area, _)| area)
    }
}

/// The networks of the runs of duct and pipe, each seen from where it is fed: what [`Model::flows`]
/// and the pressure lost on the way are read from.
#[derive(Default)]
struct Networks {
    runs: Vec<Run>,
    /// What each run carries where it carries most (cubic metres an hour).
    carried: Vec<f64>,
    /// The part that stands between two runs that go on into each other, by their places.
    between: BTreeMap<(usize, usize), ElementId>,
    /// The terminals, each on every run it ends on, with where that is.
    terminals: Vec<(usize, ElementId, DVec3)>,
    /// Where a run ends on a unit, or on a part it comes in through.
    sources: Vec<(usize, ElementId, DVec3)>,
    trees: Vec<Tree>,
}

/// One network: its runs by their places, those nearest its unit first, and the run each is fed by.
struct Tree {
    order: Vec<usize>,
    from: BTreeMap<usize, Option<usize>>,
}

/// The area what flows through a run of `profile` has (square metres): inside the wall of a tube,
/// else its section; nothing where it has no size.
pub fn clear_area(profile: &crate::ProfileDef) -> f64 {
    clear_ring(profile, 0.0).map_or(0.0, |ring| ring_area(&ring))
}

/// As [`clear_area`], of run `e` with the lining it has; nothing where it is no run.
pub fn clear_area_of(e: &Element) -> f64 {
    let Shape::Linear(l) = &e.shape else { return 0.0 };
    clear_ring(&l.profile, e.lined().map_or(0.0, |i| i.thickness)).map_or(0.0, |ring| ring_area(&ring))
}

impl Model {
    /// What every run of duct and pipe carries that has terminals beyond it which say how much.
    /// It is counted from the unit that feeds the network; without one, from the one valve,
    /// damper or meter it comes in through, else from its largest run. A
    /// network fed by two units has none, for then it cannot be said which way a part of it flows,
    /// and in a ring everything goes the way with the fewest runs.
    pub fn flows(&self) -> BTreeMap<ElementId, Flow> {
        let Networks { runs, carried, trees, .. } = self.flow_networks();
        let on = trees.iter().flat_map(|t| &t.order).filter(|k| carried[**k] > 0.0);
        on.map(|&k| {
            let (hourly, area) = (carried[k], runs[k].section());
            (runs[k].id, Flow { hourly, speed: (area > 1e-9).then(|| hourly / 3600.0 / area) })
        })
        .collect()
    }

    /// The networks in which it can be said which way all of it flows; none where no terminal says
    /// how much it takes.
    fn flow_networks(&self) -> Networks {
        let mut found = Networks::default();
        if !self.iter().any(|e| e.flow.is_some()) {
            return found;
        }
        let member = |e: &Element| match e.shape_in_project(&self.grid) {
            Shape::Linear(l) => Some(l),
            _ => None,
        };
        let runs: Vec<Run> = self
            .iter()
            .filter_map(|e| {
                let kind = e.linear_kind().filter(|k| matches!(k, LinearKind::Duct | LinearKind::Pipe))?;
                Some(Run { id: e.id, line: member(e)?, kind, service: e.service, lining: e.lined().map_or(0.0, |i| i.thickness) })
            })
            .collect();
        let place: BTreeMap<ElementId, usize> = runs.iter().enumerate().map(|(k, r)| (r.id, k)).collect();
        // which run goes on into which: where they meet, through a part that stands in the run,
        // and over a fitting between two lines
        let mut next: Vec<Vec<usize>> = vec![Vec::new(); runs.len()];
        let mut link = |a: usize, b: usize| {
            if a != b && !next[a].contains(&b) {
                next[a].push(b);
                next[b].push(a);
            }
        };
        for (a, b) in crate::model::meeting(&runs.iter().map(|r| &r.line).collect::<Vec<_>>()) {
            if runs[a].takes(runs[b].kind, runs[b].service) {
                link(a, b);
            }
        }
        let mut asked = vec![0.0; runs.len()];
        let mut fed: Vec<Option<ElementId>> = vec![None; runs.len()];
        // where a run ends on a part that only lets through what comes to it, at its other side
        // nothing (a main valve, a meter): it feeds nothing, but what flows comes in there
        let mut comes_in = vec![false; runs.len()];
        let mut twice = vec![false; runs.len()];
        for e in self.iter() {
            if let Shape::Connection(ConnectionDef { kind: ConnectionKind::Transition(_), primary, secondary, .. }) = &e.shape {
                if let (Some(a), Some(b)) = (place.get(primary), place.get(secondary)) {
                    link(*a, *b);
                }
                continue;
            }
            let Some(role) = role_of(e) else { continue };
            let on = |c: &Connector| {
                let (at, kind) = (c.at + self.grid.origin(e.tile), LinearKind::of_service(c.role)?);
                let k = runs.iter().position(|r| r.takes(kind, c.service.or(e.service)) && (r.line.start.distance(at) < TOUCH || r.line.end.distance(at) < TOUCH))?;
                Some((k, at))
            };
            let mut met: Vec<(usize, DVec3)> = e.connectors().iter().filter_map(on).collect();
            met.dedup_by_key(|(k, _)| *k);
            if role.takes_flow() {
                for (k, at) in met {
                    asked[k] += e.flow.unwrap_or(0.0);
                    found.terminals.push((k, e.id, at));
                }
            } else if let (Some(_), [(a, _), (b, _)]) = (role.in_line(), &met[..]) {
                link(*a, *b);
                found.between.insert((*a.min(b), *a.max(b)), e.id);
            } else {
                let only_through = role.in_line().is_some() && !matches!(role, PointRole::Pump | PointRole::Fan);
                for (k, at) in met {
                    found.sources.push((k, e.id, at));
                    if only_through {
                        comes_in[k] = true;
                    } else {
                        twice[k] |= fed[k].is_some_and(|by| by != e.id);
                        fed[k] = Some(e.id);
                    }
                }
            }
        }
        let mut seen = vec![false; runs.len()];
        for first in 0..runs.len() {
            if seen[first] {
                continue;
            }
            // everything that hangs together with it
            let mut all = vec![first];
            seen[first] = true;
            let mut at = 0;
            while at < all.len() {
                for &k in &next[all[at]] {
                    if !std::mem::replace(&mut seen[k], true) {
                        all.push(k);
                    }
                }
                at += 1;
            }
            let units: std::collections::BTreeSet<ElementId> = all.iter().filter_map(|k| fed[*k]).collect();
            if units.len() > 1 || all.iter().any(|k| twice[*k]) || all.iter().all(|k| asked[*k] <= 0.0) {
                continue;
            }
            let mut roots: Vec<usize> = all.iter().copied().filter(|k| fed[*k].is_some()).collect();
            if roots.is_empty() {
                let open: Vec<usize> = all.iter().copied().filter(|k| comes_in[*k]).collect();
                roots.extend(open.first().filter(|_| open.len() == 1));
            }
            if roots.is_empty() {
                let largest = all.iter().copied().reduce(|a, b| if runs[b].section() > runs[a].section() + 1e-9 { b } else { a });
                roots.extend(largest);
            }
            // away from the unit, and then back to it
            let mut from: BTreeMap<usize, Option<usize>> = roots.iter().map(|k| (*k, None)).collect();
            let (mut order, mut queue) = (Vec::new(), VecDeque::from(roots));
            while let Some(k) = queue.pop_front() {
                order.push(k);
                for &n in &next[k] {
                    if let std::collections::btree_map::Entry::Vacant(free) = from.entry(n) {
                        free.insert(Some(k));
                        queue.push_back(n);
                    }
                }
            }
            for &k in order.iter().rev() {
                let hourly = asked[k];
                if let Some(Some(before)) = from.get(&k) {
                    asked[*before] += hourly;
                }
            }
            found.trees.push(Tree { order, from });
        }
        Networks { runs, carried: asked, ..found }
    }

    /// The part (`role`, `size` long, across and high, at least as large as the run) as it stands
    /// in run `run` at the point of its axis nearest `at` in plan, turned along it. Refused when
    /// the run does not carry such a part, is too steep or has no room there.
    pub fn part_in_run(&self, run: ElementId, at: DVec3, role: PointRole, size: DVec3) -> Result<PointDef, Refusal> {
        let e = self.get(run).ok_or(Refusal::Missing)?;
        let Shape::Linear(line) = e.shape_in_project(&self.grid) else { return Err(Refusal::NotLinear) };
        if role.in_line() != Some(line.role) || size.min_element() <= 0.0 {
            return Err(Refusal::NotInLine);
        }
        let flat = (line.end - line.start).truncate();
        let long = flat.length();
        if long < TOUCH || (line.end.z - line.start.z).abs() > LEVEL * long {
            return Err(Refusal::NotInLine);
        }
        let way = flat / long;
        let along = (at - line.start).truncate().dot(way);
        let half = size.x / 2.0;
        if along - half < LEFT || along + half > long - LEFT {
            return Err(Refusal::TooShortForFitting);
        }
        let on = |d: f64| line.start + (line.end - line.start) * (d / long);
        let middle = on(along);
        // as large as the run at least
        let (axes, _) = crate::element::linear_axes(&line)?;
        let profile = line.profile.profile()?;
        let reach = |dir: DVec3| {
            let local = glam::DVec2::new(dir.dot(axes.x), dir.dot(axes.y));
            profile.support(local) + profile.support(-local)
        };
        let size = DVec3::new(size.x, size.y.max(reach(way.perp().extend(0.0))), size.z.max(reach(DVec3::Z)));
        let part = PointDef { at: middle - DVec3::Z * size.z / 2.0, rotation: way.y.atan2(way.x), size, opening: None, mirrored: false, role };
        // something that ends on the run where the part comes has to go first
        let (from, to) = (on(along - half), on(along + half));
        let taken = self.iter().filter(|o| o.id != run && o.linear_kind() == e.linear_kind()).any(|o| match o.shape_in_project(&self.grid) {
            Shape::Linear(l) => [l.start, l.end].into_iter().any(|q| join::to_segment(q, from, to) < TOUCH),
            _ => false,
        });
        if taken {
            return Err(Refusal::TooShortForFitting);
        }
        Ok(part)
    }

    /// Puts a part in run `run` (see [`Model::part_in_run`]): the run stops at one side of it and
    /// a new one like it goes on from the other. What was joined to the far part of the run is
    /// joined to the new one. Gives the part and the new run; the model stays as it was when it is
    /// refused.
    pub fn put_in_run(&mut self, run: ElementId, at: DVec3, role: PointRole, size: DVec3, name: &str, next_name: &str) -> Result<(ElementId, ElementId), Refusal> {
        let part = self.part_in_run(run, at, role, size)?;
        let e = self.get(run).cloned().ok_or(Refusal::Missing)?;
        let ends: Vec<DVec3> = part.connectors().iter().map(|c| c.at).collect();
        let &[before, after] = &ends[..] else { return Err(Refusal::NotInLine) };
        let mut next = self.clone();
        let beyond = next.part_in_two(run, before, after, next_name)?;
        let mut element = Element::in_project(&self.grid, name, e.level.clone(), Shape::Point(part));
        element.service = e.service;
        element.phase = e.phase.clone();
        let element = next.add(element)?;
        *self = next;
        Ok((element, beyond))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProfileDef;

    #[test]
    fn friction_in_a_straight_run_is_that_worked_out_by_hand() {
        let near = |found: Option<f64>, by_hand: f64| assert!((found.unwrap() / by_hand - 1.0).abs() < 0.005, "{found:?} {by_hand}");
        // A square duct of 0.3 m: its hydraulic diameter is 4 × 0.09 / 1.2 = 0.3 m. Air at 4 m/s
        // is 0.36 m³/s, 1296 m³/h. Re = 4 × 0.3 / 15.1e-6 = 79 470. With a wall 0.15 mm rough:
        // λ = 0.02097, for 1/√λ = 6.905 and -2 log(0.00015/(3.71 × 0.3) + 2.51 × 6.905/79470) =
        // -2 log(0.0001348 + 0.0002181) = 6.905. So 0.02097 / 0.3 × 1.2 × 4² / 2 = 0.671 Pa/m.
        near(friction(&ProfileDef::Rectangle { width: 0.3, height: 0.3 }, 1296.0, Fluid::AIR, 0.00015), 0.671);
        // A duct of 0.4 by 0.2 at the same speed: 4 × 0.08 / 1.2 = 0.2667 m, 1152 m³/h.
        // Re = 70 640, λ = 0.02155, 0.02155 / 0.2667 × 9.6 = 0.776 Pa/m.
        near(friction(&ProfileDef::Rectangle { width: 0.4, height: 0.2 }, 1152.0, Fluid::AIR, 0.00015), 0.776);
        // Water of 60 °C through a clear 13 by 13 mm at 0.05 m/s: 0.03042 m³/h. Re = 0.05 × 0.013
        // / 0.474e-6 = 1371, in layers: λ = 64 / 1371 = 0.04667, 0.04667 / 0.013 × 983.2 × 0.05² /
        // 2 = 4.41 Pa/m, whatever the wall is like.
        for rough in [0.0, 0.0001] {
            near(friction(&ProfileDef::Rectangle { width: 0.013, height: 0.013 }, 0.03042, Fluid::HOT_WATER, rough), 4.41);
        }
        assert_eq!(friction(&ProfileDef::Rectangle { width: 0.3, height: 0.3 }, 0.0, Fluid::AIR, 0.00015), None);
        assert!(Service::Waste.fluid().is_none() && Service::Gas.fluid().is_none());
    }

    fn run(m: &mut Model, role: LinearRole, service: Service, from: [f64; 3], to: [f64; 3], profile: ProfileDef) -> ElementId {
        let line = LinearDef { start: from.into(), end: to.into(), profile, roll: 0.0, role };
        let mut e = Element::in_project(&m.grid, "Run", None, Shape::Linear(line));
        e.service = Some(service);
        m.add(e).unwrap()
    }

    fn duct(m: &mut Model, from: [f64; 3], to: [f64; 3], width: f64, height: f64) -> ElementId {
        run(m, LinearRole::Duct, Service::SupplyAir, from, to, ProfileDef::Rectangle { width, height })
    }

    fn point(m: &mut Model, role: PointRole, at: [f64; 3], size: [f64; 3], flow: Option<f64>) -> ElementId {
        let shape = Shape::Point(PointDef { at: at.into(), rotation: 0.0, size: size.into(), opening: None, mirrored: false, role });
        let mut e = Element::in_project(&m.grid, "Thing", None, shape);
        e.flow = flow;
        m.add(e).unwrap()
    }

    /// A unit at the origin that blows into a main along x, with branches at x = 4 and 8, each
    /// down to a terminal; the main ends at x = 8.
    fn network() -> (Model, [ElementId; 5]) {
        let mut m = Model::default();
        point(&mut m, PointRole::AirHandlingUnit, [-1.0, -0.25, 2.5], [2.0, 1.0, 1.0], None);
        let main = duct(&mut m, [0.0, 0.0, 3.0], [8.0, 0.0, 3.0], 0.5, 0.25);
        let near = duct(&mut m, [4.0, 0.0, 3.0], [4.0, 3.0, 3.0], 0.2, 0.2);
        let far = duct(&mut m, [8.0, 0.0, 3.0], [8.0, 3.0, 3.0], 0.2, 0.2);
        let drops = [4.0, 8.0].map(|x| duct(&mut m, [x, 3.0, 3.0], [x, 3.0, 2.6], 0.2, 0.2));
        point(&mut m, PointRole::AirTerminal, [4.0, 3.0, 2.5], [0.3, 0.3, 0.1], Some(150.0));
        point(&mut m, PointRole::AirTerminal, [8.0, 3.0, 2.5], [0.3, 0.3, 0.1], Some(300.0));
        (m, [main, near, far, drops[0], drops[1]])
    }

    #[test]
    fn a_run_carries_what_the_terminals_beyond_it_ask() {
        let (mut m, [main, near, far, near_drop, far_drop]) = network();
        let flows = m.flows();
        let hourly = |id| flows[&id].hourly;
        assert_eq!([main, near, far, near_drop, far_drop].map(hourly), [450.0, 150.0, 300.0, 150.0, 300.0]);
        // 450 m³/h through 0.5 × 0.25 m
        assert!((flows[&main].speed.unwrap() - 1.0).abs() < 1e-9, "{:?}", flows[&main]);
        // a second unit on the same network: which way it flows cannot be said
        let other = point(&mut m, PointRole::AirHandlingUnit, [3.0, 3.25, 2.5], [2.0, 1.0, 1.0], None);
        let to_it = m.get(other).unwrap().connectors().iter().find(|c| c.service == Some(Service::SupplyAir)).unwrap().at;
        duct(&mut m, to_it.to_array(), [8.0, 3.0, 3.0], 0.2, 0.2);
        assert!(m.flows().is_empty(), "{:?}", m.flows());
    }

    #[test]
    fn without_a_unit_it_is_counted_from_the_largest_run_and_without_figures_not_at_all() {
        let (mut m, [main, _, far, ..]) = network();
        let unit = m.iter().find(|e| role_of(e) == Some(PointRole::AirHandlingUnit)).unwrap().id;
        m.remove(unit);
        assert_eq!((m.flows()[&main].hourly, m.flows()[&far].hourly), (450.0, 300.0));
        let terminals: Vec<Element> = m.iter().filter(|e| e.flow.is_some()).cloned().collect();
        for e in terminals {
            m.replace(Element { flow: None, ..e }).unwrap();
        }
        assert!(m.flows().is_empty());
    }

    #[test]
    fn water_goes_through_the_inside_of_a_pipe_and_a_radiator_takes_it_from_supply_and_return() {
        let mut m = Model::default();
        let radiator = point(&mut m, PointRole::Radiator, [0.0, 0.0, 0.1], [1.0, 0.1, 0.6], Some(36.0));
        let ends: Vec<Connector> = m.get(radiator).unwrap().connectors();
        let tube = || ProfileDef::Polygon {
            outer: [[-0.011, -0.011], [0.011, -0.011], [0.011, 0.011], [-0.011, 0.011]].map(Into::into).to_vec(),
            holes: vec![[[-0.01, -0.01], [-0.01, 0.01], [0.01, 0.01], [0.01, -0.01]].map(Into::into).to_vec()],
        };
        let runs: Vec<ElementId> = ends.iter().map(|c| run(&mut m, LinearRole::Pipe, c.service.unwrap(), c.at.to_array(), (c.at + c.out * 2.0).to_array(), tube())).collect();
        let flows = m.flows();
        for id in runs {
            // 36 m³/h is 10 l/s, through 20 × 20 mm
            assert_eq!(flows[&id].hourly, 36.0);
            assert!((flows[&id].speed.unwrap() - 25.0).abs() < 1e-6, "{:?}", flows[&id]);
        }
    }

    #[test]
    fn a_heat_pump_feeds_the_heating_and_a_floor_drain_gives_to_the_waste() {
        let mut m = Model::default();
        let pump = point(&mut m, PointRole::HeatPump, [0.0, 0.0, 0.0], [1.1, 0.45, 0.9], None);
        let drain = point(&mut m, PointRole::FloorDrain, [5.0, 0.0, -0.1], [0.15, 0.15, 0.1], Some(2.0));
        let radiator = point(&mut m, PointRole::Radiator, [0.0, 4.0, 0.1], [1.0, 0.1, 0.6], Some(0.2));
        let end = |m: &Model, id: ElementId, service: Service| m.get(id).unwrap().connectors().into_iter().find(|c| c.service == Some(service)).unwrap().at;
        let tube = ProfileDef::Circle { diameter: 0.022 };
        let [there, back] = [Service::HeatingSupply, Service::HeatingReturn].map(|service| {
            let (a, b) = (end(&m, pump, service), end(&m, radiator, service));
            run(&mut m, LinearRole::Pipe, service, a.to_array(), b.to_array(), tube.clone())
        });
        let under = end(&m, drain, Service::Waste);
        assert!((under - DVec3::new(5.0, 0.0, -0.1)).length() < 1e-9, "its pipe goes down from it: {under}");
        let waste = run(&mut m, LinearRole::Pipe, Service::Waste, under.to_array(), (under - DVec3::Z).to_array(), ProfileDef::Circle { diameter: 0.075 });
        let flows = m.flows();
        assert_eq!([there, back, waste].map(|id| flows[&id].hourly), [0.2, 0.2, 2.0]);
        assert!(m.connectors(pump).iter().all(|(_, run)| run.is_some()));
    }

    #[test]
    fn a_damper_put_in_a_run_stands_between_its_two_parts_and_lets_the_flow_through() {
        let (mut m, [main, near, far, ..]) = network();
        m.update_joins("Join", None);
        let tee = |m: &Model, of: ElementId| m.connections_of(of).filter(|e| matches!(&e.shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Tee(_)))).count();
        assert_eq!(tee(&m, main), 1);
        // before the first branch: the branch goes on from the new part
        let (damper, beyond) = m.put_in_run(main, DVec3::new(2.0, 0.4, 0.0), PointRole::FireDamper, DVec3::new(0.2, 0.25, 0.25), "Fire damper 1", "Run 2").unwrap();
        m.update_joins("Join", Some(&[main, beyond]));
        let (Shape::Linear(a), Shape::Linear(b)) = (m.get(main).unwrap().shape_in_project(&m.grid), m.get(beyond).unwrap().shape_in_project(&m.grid)) else { panic!("two runs") };
        assert!((a.end.x - 1.9).abs() < 1e-9 && (b.start.x - 2.1).abs() < 1e-9 && b.end.x == 8.0, "{a:?} {b:?}");
        assert_eq!((tee(&m, main), tee(&m, beyond)), (0, 1));
        // it is as large as the duct, of its service, and both parts end on it
        let e = m.get(damper).unwrap();
        let Shape::Point(p) = &e.shape else { panic!("a point") };
        assert!((p.size - DVec3::new(0.2, 0.5, 0.25)).length() < 1e-9 && e.service == Some(Service::SupplyAir) && e.class() == "IfcDamper", "{p:?}");
        assert_eq!(m.connectors(damper).into_iter().map(|(_, run)| run).collect::<Vec<_>>(), [Some(main), Some(beyond)]);
        assert!(m.open_service_ends(main).is_empty() && m.open_service_ends(beyond).is_empty());
        let flows = m.flows();
        assert_eq!([main, beyond, near, far].map(|id| flows[&id].hourly), [450.0, 450.0, 150.0, 300.0]);
    }

    #[test]
    fn what_a_ring_carries_is_counted_once() {
        let mut m = Model::default();
        // from the unit to a ring of four ducts, a terminal at its far corner and one halfway
        point(&mut m, PointRole::AirHandlingUnit, [-1.0, -0.25, 2.5], [2.0, 1.0, 1.0], None);
        let main = duct(&mut m, [0.0, 0.0, 3.0], [2.0, 0.0, 3.0], 0.5, 0.25);
        let ring = [([2.0, 0.0], [6.0, 0.0]), ([6.0, 0.0], [6.0, 4.0]), ([6.0, 4.0], [2.0, 4.0]), ([2.0, 4.0], [2.0, 0.0])].map(|(a, b): ([f64; 2], [f64; 2])| duct(&mut m, [a[0], a[1], 3.0], [b[0], b[1], 3.0], 0.3, 0.2));
        let far = duct(&mut m, [6.0, 4.0, 3.0], [6.0, 4.0, 2.6], 0.2, 0.2);
        let near = duct(&mut m, [2.0, 2.0, 3.0], [2.0, 2.0, 2.6], 0.2, 0.2);
        point(&mut m, PointRole::AirTerminal, [6.0, 4.0, 2.5], [0.3, 0.3, 0.1], Some(300.0));
        point(&mut m, PointRole::AirTerminal, [2.0, 2.0, 2.5], [0.3, 0.3, 0.1], Some(150.0));
        let flows = m.flows();
        assert_eq!([main, far, near].map(|id| flows[&id].hourly), [450.0, 300.0, 150.0]);
        let into: f64 = [ring[0], ring[3]].map(|id| flows.get(&id).map_or(0.0, |f| f.hourly)).iter().sum();
        assert_eq!(into, 450.0, "what goes into the ring is what comes out: {flows:?}");
    }

    #[test]
    fn a_damper_with_nothing_at_its_other_side_feeds_nothing() {
        let (mut m, [main, near, far, ..]) = network();
        let before = m.flows();
        // a branch that ends on a damper, not connected any further
        duct(&mut m, [2.0, 0.0, 3.0], [2.0, 2.0, 3.0], 0.2, 0.2);
        let damper = Shape::Point(PointDef { at: DVec3::new(2.0, 2.1, 2.9), rotation: std::f64::consts::FRAC_PI_2, size: DVec3::splat(0.2), opening: None, mirrored: false, role: PointRole::Damper });
        let damper = Element::in_project(&m.grid, "Damper", None, damper);
        let damper = m.add(damper).unwrap();
        assert_eq!(m.connectors(damper).iter().filter(|(_, run)| run.is_some()).count(), 1);
        assert_eq!(m.flows(), before);
        // without the unit it is the place the air comes in: the main is counted from there
        let unit = m.iter().find(|e| role_of(e) == Some(PointRole::AirHandlingUnit)).unwrap().id;
        m.remove(unit);
        let flows = m.flows();
        assert_eq!([main, near, far].map(|id| flows[&id].hourly), [450.0, 150.0, 300.0]);
        assert_eq!(flows.len(), before.len() + 1, "the branch the air comes in through carries it all");
    }

    #[test]
    fn a_part_is_refused_where_it_has_no_room_or_the_run_is_not_its_kind() {
        let (mut m, [main, _, _, drop, _]) = network();
        let before = m.iter().count();
        let mut put = |run, x: f64, role| m.put_in_run(run, DVec3::new(x, 0.0, 0.0), role, DVec3::splat(0.2), "Part", "Run").unwrap_err();
        assert_eq!(put(main, 0.05, PointRole::Damper), Refusal::TooShortForFitting, "at the end");
        assert_eq!(put(main, 4.05, PointRole::Damper), Refusal::TooShortForFitting, "on a branch");
        assert_eq!(put(main, 2.0, PointRole::Valve), Refusal::NotInLine, "a valve is for a pipe");
        assert_eq!(put(main, 2.0, PointRole::AirTerminal), Refusal::NotInLine);
        assert_eq!(put(drop, 4.0, PointRole::Damper), Refusal::NotInLine, "an upright run");
        assert_eq!(m.iter().count(), before);
    }
}
