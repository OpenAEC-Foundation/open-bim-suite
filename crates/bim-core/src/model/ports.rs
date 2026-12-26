//! The ports of the building services: where a run, a fitting or an appliance passes on what
//! runs in it, which two of them are connected, and the systems they make.

use super::*;
use crate::element::{LinearRole, Service};
use std::collections::{HashMap, HashSet};

/// A place where an element of a building service is connected to the next, or can be (project
/// coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServicePort {
    pub element: ElementId,
    pub role: LinearRole,
    pub service: Option<Service>,
    pub at: DVec3,
}

/// The ports of a model and the pairs of them (by their place in the list) that are connected.
/// A port is in one pair at most.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServicePorts {
    pub ports: Vec<ServicePort>,
    pub pairs: Vec<(usize, usize)>,
}

impl ServicePorts {
    fn port(&mut self, port: ServicePort) -> usize {
        self.ports.push(port);
        self.ports.len() - 1
    }
}

/// What touches what among the runs of some kinds: a run each run it meets, a connection its
/// members, an appliance the runs on its connectors.
#[derive(Debug, Clone, Default)]
pub(super) struct Links(HashMap<ElementId, Vec<ElementId>>);

impl Links {
    fn link(&mut self, a: ElementId, b: ElementId) {
        self.0.entry(a).or_default().push(b);
        self.0.entry(b).or_default().push(a);
    }

    /// Everything that hangs together with `id`, itself among it, in id order.
    pub(super) fn connected(&self, id: ElementId) -> Vec<ElementId> {
        self.connected_through(id, |_| true)
    }

    /// As [`Self::connected`], by way of what `passes` alone.
    fn connected_through(&self, id: ElementId, passes: impl Fn(ElementId) -> bool) -> Vec<ElementId> {
        let (mut found, mut seen) = (vec![id], HashSet::from([id]));
        let mut next = 0;
        while let Some(at) = found.get(next) {
            next += 1;
            let beyond: Vec<ElementId> = self.0.get(at).into_iter().flatten().copied().filter(|other| passes(*other) && seen.insert(*other)).collect();
            found.extend(beyond);
        }
        found.sort_unstable();
        found
    }
}

/// The pairs of `lines` (by their place in the list) an end of either of which lies on the other.
pub(crate) fn meeting(lines: &[&LinearDef]) -> Vec<(usize, usize)> {
    let on = |l: &LinearDef, o: &LinearDef| [l.start, l.end].into_iter().any(|q| join::to_segment(q, o.start, o.end) < TOUCH);
    let boxes: Vec<(DVec3, DVec3)> = lines.iter().map(|l| (l.start.min(l.end) - TOUCH, l.start.max(l.end) + TOUCH)).collect();
    // from west to east, so that only lines that overlap that way are held against each other
    let mut sweep: Vec<usize> = (0..lines.len()).collect();
    sweep.sort_by(|a, b| boxes[*a].0.x.total_cmp(&boxes[*b].0.x));
    let mut met = Vec::new();
    for (at, &a) in sweep.iter().enumerate() {
        for &b in sweep[at + 1..].iter().take_while(|b| boxes[**b].0.x <= boxes[a].1.x) {
            // (most lie far apart)
            let apart = boxes[a].1.cmplt(boxes[b].0).any() || boxes[a].0.cmpgt(boxes[b].1).any();
            if !apart && (on(lines[a], lines[b]) || on(lines[b], lines[a])) {
                met.push((a, b));
            }
        }
    }
    met
}

impl Model {
    /// What touches what among the runs `counts` says; with `appliances` they pass it on too.
    pub(super) fn links(&self, counts: impl Fn(LinearKind) -> bool, appliances: bool) -> Links {
        let runs: Vec<(ElementId, LinearDef, LinearKind, Option<Service>)> =
            self.iter().filter_map(|e| Some((e.id, e.linear_kind().filter(|k| counts(*k))?, e.service))).filter_map(|(id, kind, service)| Some((id, self.member(id).ok()?, kind, service))).collect();
        let is_run: HashSet<ElementId> = runs.iter().map(|r| r.0).collect();
        let mut links = Links::default();
        for (a, b) in meeting(&runs.iter().map(|r| &r.1).collect::<Vec<_>>()) {
            if runs[a].2.runs_with(runs[b].2) && serves(runs[a].3, runs[b].3) {
                links.link(runs[a].0, runs[b].0);
            }
        }
        // the ends of the runs from west to east, to find those on a connector
        let mut ends: Vec<(DVec3, usize)> = runs.iter().enumerate().flat_map(|(k, r)| [(r.1.start, k), (r.1.end, k)]).collect();
        ends.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        for e in self.iter() {
            match &e.shape {
                Shape::Connection(c) if is_run.contains(&c.primary) && is_run.contains(&c.secondary) => c.members().for_each(|member| links.link(e.id, member)),
                Shape::Point(_) if appliances => {
                    let offset = self.grid.origin(e.tile);
                    for c in e.connectors() {
                        let (at, kind, service) = (c.at + offset, LinearKind::of_service(c.role), c.service.or(e.service));
                        let from = ends.partition_point(|(end, _)| end.x < at.x - TOUCH);
                        let here = ends[from..].iter().take_while(|(end, _)| end.x <= at.x + TOUCH).filter(|(end, k)| end.distance(at) < TOUCH && Some(runs[*k].2) == kind && serves(runs[*k].3, service));
                        // (one run on a connector, the first there is: see `Model::connectors`)
                        if let Some(k) = here.map(|(_, k)| *k).min() {
                            links.link(e.id, runs[k].0);
                        }
                    }
                }
                _ => {}
            }
        }
        links
    }

    /// Whether what `service` flows through passes on by way of `id`: a run or a fitting of that
    /// service or of none, and every appliance.
    fn passes(&self, id: ElementId, service: Option<Service>) -> bool {
        let of = self.get(id).and_then(|e| match &e.shape {
            Shape::Linear(_) => Some(e.service),
            // a fitting of no service of its own is of the service of what it joins
            Shape::Connection(c) => Some(e.service.or_else(|| self.get(c.primary)?.service)),
            _ => None,
        });
        of.is_none_or(|of| of.is_none() || of == service)
    }

    /// The runs and fittings of the service of run `id` that are connected with it by way of
    /// that service, `id` among them: past a boiler the return pipe is another system, and what
    /// is on the same boiler by its cold water alone is not connected for its heating.
    pub fn connected_in_service(&self, id: ElementId) -> Vec<ElementId> {
        let Some(service) = self.get(id).filter(|e| e.linear_kind().is_some_and(LinearKind::is_service)).map(|e| e.service) else { return Vec::new() };
        let mut found = self.links(LinearKind::is_service, true).connected_through(id, |other| self.passes(other, service));
        found.retain(|other| self.get(*other).is_some_and(|e| e.service == service && !matches!(e.shape, Shape::Point(_))));
        found
    }

    /// The ports of every element of the building services. A run has one at each end, where the
    /// fitting there begins, and one where a tee leaves its side; a fitting has one to each run
    /// it joins, an appliance one at each connector.
    pub fn service_ports(&self) -> ServicePorts {
        let mut all = ServicePorts::default();
        // each run: its line and the ports at its start and its end
        let mut runs: HashMap<ElementId, (LinearDef, [usize; 2])> = HashMap::new();
        for e in self.iter().filter(|e| e.linear_kind().is_some_and(LinearKind::is_service)) {
            let Ok(line) = self.member(e.id) else { continue };
            let ends = [line.start, line.end].map(|at| all.port(ServicePort { element: e.id, role: line.role, service: e.service, at }));
            runs.insert(e.id, (line, ends));
        }
        let mut taken: HashSet<usize> = HashSet::new();
        for e in self.iter() {
            let Shape::Connection(c) = &e.shape else { continue };
            if !c.kind.is_fitting() {
                continue;
            }
            let Ok((members, result)) = self.join(c) else { continue };
            // where the runs meet: the drawn end of one the fitting takes a piece off
            let mut node: Option<DVec3> = None;
            for &(k, which, plane) in &result.trims {
                let Some((line, ends)) = members.get(k).and_then(|id| runs.get(id)) else { continue };
                let (run_port, drawn) = if which == MemberEnd::Start { (ends[0], line.start) } else { (ends[1], line.end) };
                node.get_or_insert(drawn);
                // on the run's axis, where the fitting begins
                let way = line.end - line.start;
                let at = line.start + way * ((plane.point - line.start).dot(plane.normal) / way.dot(plane.normal));
                if !at.is_finite() || !taken.insert(run_port) {
                    continue;
                }
                all.ports[run_port].at = at;
                let of_run = all.ports[run_port];
                let mine = all.port(ServicePort { element: e.id, service: e.service.or(of_run.service), ..of_run });
                all.pairs.push((run_port, mine));
            }
            let Some(node) = node else { continue };
            for (k, id) in members.iter().enumerate() {
                if result.trims.iter().any(|t| t.0 == k) {
                    continue;
                }
                // one that runs on through the fitting, or ends in the middle of it
                let Some((line, ends)) = runs.get(id) else { continue };
                let way = line.end - line.start;
                let at = line.start + way * ((node - line.start).dot(way) / way.length_squared()).clamp(0.0, 1.0);
                let of_run = ServicePort { at, ..all.ports[ends[0]] };
                let end = [(line.start, ends[0]), (line.end, ends[1])].into_iter().find(|(p, port)| p.distance(at) < TOUCH && !taken.contains(port));
                let run_port = end.map_or_else(|| all.port(of_run), |(_, port)| port);
                taken.insert(run_port);
                let mine = all.port(ServicePort { element: e.id, service: e.service.or(of_run.service), ..of_run });
                all.pairs.push((run_port, mine));
            }
        }
        for e in self.iter().filter(|e| matches!(e.shape, Shape::Point(_))) {
            for (c, run) in self.connectors(e.id) {
                let mine = all.port(ServicePort { element: e.id, role: c.role, service: c.service, at: c.at });
                let Some((line, ends)) = run.and_then(|id| runs.get(&id)) else { continue };
                let end = [(line.start, ends[0]), (line.end, ends[1])].into_iter().find(|(p, port)| p.distance(c.at) < TOUCH && !taken.contains(port));
                if let Some((_, port)) = end {
                    taken.insert(port);
                    all.pairs.push((port, mine));
                }
            }
        }
        // runs that go on from each other without a fitting
        let mut free: Vec<usize> = runs.values().flat_map(|(_, ends)| *ends).filter(|port| !taken.contains(port)).collect();
        free.sort_unstable();
        for (n, &a) in free.iter().enumerate() {
            if taken.contains(&a) {
                continue;
            }
            let p = all.ports[a];
            let next = free[n + 1..].iter().copied().find(|b| {
                let q = all.ports[*b];
                !taken.contains(b) && q.element != p.element && q.role == p.role && serves(p.service, q.service) && q.at.distance(p.at) < TOUCH
            });
            if let Some(b) = next {
                taken.extend([a, b]);
                all.pairs.push((a, b));
            }
        }
        all
    }

    /// The systems of the building services: the runs and fittings of one service that are
    /// connected, and the appliances they end on. An appliance is in the system of each service
    /// it is connected to; what is of no service is in none. Two systems of one service on one
    /// appliance are one only where that service goes on through it.
    pub fn service_systems(&self) -> Vec<(Service, Vec<ElementId>)> {
        let mut systems = Vec::new();
        let mut seen: HashSet<ElementId> = HashSet::new();
        // (what touches what is the same for all of them)
        let links = self.links(LinearKind::is_service, true);
        for run in self.iter().filter(|e| e.linear_kind().is_some_and(LinearKind::is_service)) {
            let Some(service) = run.service.filter(|_| !seen.contains(&run.id)) else { continue };
            let mut members = links.connected_through(run.id, |id| self.passes(id, Some(service)));
            let of_service = |id: &ElementId| self.get(*id).is_some_and(|e| match &e.shape {
                Shape::Linear(_) => e.service == Some(service),
                Shape::Connection(c) => e.service.or_else(|| self.get(c.primary)?.service) == Some(service),
                _ => false,
            });
            let own: HashSet<ElementId> = members.iter().copied().filter(of_service).collect();
            seen.extend(&own);
            // the appliances a run of it ends on
            members.retain(|id| own.contains(id) || (self.get(*id).is_some_and(|e| matches!(e.shape, Shape::Point(_))) && links.0.get(id).is_some_and(|runs| runs.iter().any(|run| own.contains(run)))));
            systems.push((service, members));
        }
        systems
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::PointRole;
    use crate::ProfileDef;

    fn pipe(m: &mut Model, start: DVec3, end: DVec3, service: Service) -> ElementId {
        let grid = m.grid;
        let shape = bim_library::ProfileShape::Chs { d: 0.1, t: 0.005 };
        let profile = ProfileDef::Catalogue { designation: "Ø100".into(), shape };
        let mut e = Element::in_project(&grid, "Pipe", None, Shape::Linear(LinearDef { start, end, profile, roll: 0.0, role: LinearRole::Pipe }));
        e.service = Some(service);
        m.add(e).unwrap()
    }

    #[test]
    fn every_part_of_a_service_is_connected_through_its_ports_and_a_system_holds_them() {
        let mut m = Model::new(TileGrid::default());
        let at = |x: f64, y: f64| DVec3::new(x, y, 2.0);
        // a bend in the corner and a branch off the second pipe; another service apart
        let a = pipe(&mut m, at(0.0, 0.0), at(5.0, 0.0), Service::ColdWater);
        let b = pipe(&mut m, at(5.0, 0.0), at(5.0, 6.0), Service::ColdWater);
        let branch = pipe(&mut m, at(5.0, 3.0), at(9.0, 3.0), Service::ColdWater);
        let hot = pipe(&mut m, at(0.0, 1.0), at(4.0, 1.0), Service::HotWater);
        let (fittings, _) = m.update_joins("Joint", None);
        assert_eq!(fittings.len(), 2);
        let ServicePorts { ports, pairs } = m.service_ports();
        // two at each pipe and one more on the side of the second; two at the bend, two at the tee
        assert_eq!((ports.len(), pairs.len()), (2 * 4 + 1 + 2 + 2, 4));
        let count = |id: ElementId| ports.iter().filter(|p| p.element == id).count();
        assert_eq!([a, b, branch, hot].map(count), [2, 3, 2, 2]);
        for (p, q) in &pairs {
            assert!(ports[*p].at.distance(ports[*q].at) < 1e-9 && ports[*p].element != ports[*q].element);
        }
        // each in one pair at most, and the bend begins short of the corner
        let mut used: Vec<usize> = pairs.iter().flat_map(|(p, q)| [*p, *q]).collect();
        used.sort_unstable();
        assert!(used.windows(2).all(|w| w[0] != w[1]));
        let end = ports.iter().filter(|p| p.element == a).map(|p| p.at.x).fold(0.0, f64::max);
        assert!(end < 5.0 - 1e-3 && end > 4.5, "{end}");
        let mut cold: Vec<ElementId> = [a, b, branch].into_iter().chain(fittings.iter().copied()).collect();
        cold.sort_unstable();
        assert_eq!(m.service_systems(), [(Service::ColdWater, cold), (Service::HotWater, vec![hot])]);
    }

    #[test]
    fn a_radiator_is_in_the_system_of_each_pipe_that_ends_on_it() {
        let mut m = Model::new(TileGrid::default());
        let radiator = Element::in_project(&TileGrid::default(), "Radiator", None, Shape::Point(PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::new(1.0, 0.1, 0.6), opening: None, mirrored: false, role: PointRole::Radiator }));
        let radiator = m.add(radiator).unwrap();
        let connector = |service: Service| m.connectors(radiator).into_iter().find(|(c, _)| c.service == Some(service)).unwrap().0;
        let (supply, back) = (connector(Service::HeatingSupply), connector(Service::HeatingReturn));
        let down = |c: crate::element::Connector| c.at + c.out * 2.0;
        let one = pipe(&mut m, down(supply), supply.at, Service::HeatingSupply);
        // drawn on from the pipe without a fitting, as it goes straight on in the same size
        let two = pipe(&mut m, down(supply) + supply.out * 2.0, down(supply), Service::HeatingSupply);
        let three = pipe(&mut m, back.at, down(back), Service::HeatingReturn);
        let ServicePorts { ports, pairs } = m.service_ports();
        let mut joined: Vec<[ElementId; 2]> = pairs.iter().map(|(p, q)| [ports[*p].element, ports[*q].element]).collect();
        joined.iter_mut().for_each(|pair| pair.sort_unstable());
        joined.sort_unstable();
        assert_eq!(joined, [[radiator, one], [radiator, three], [one, two]]);
        assert_eq!(m.service_systems(), [(Service::HeatingSupply, vec![radiator, one, two]), (Service::HeatingReturn, vec![radiator, three])]);
    }

    #[test]
    fn two_boilers_on_one_water_pipe_heat_two_systems() {
        let mut m = Model::new(TileGrid::default());
        let boiler = |m: &mut Model, x: f64| {
            let e = Element::in_project(&m.grid, "Boiler", None, Shape::Point(PointDef { at: DVec3::new(x, 0.0, 1.5), rotation: 0.0, size: DVec3::new(0.5, 0.3, 0.7), opening: None, mirrored: false, role: PointRole::Boiler }));
            m.add(e).unwrap()
        };
        let boilers = [0.0, 4.0].map(|x| boiler(&mut m, x));
        let connector = |m: &Model, id: ElementId, service: Service| m.connectors(id).into_iter().find(|(c, _)| c.service == Some(service)).unwrap().0.at;
        // each its own heating pipe down; the water of the two comes from one pipe along the floor
        let heat = boilers.map(|id| {
            let at = connector(&m, id, Service::HeatingSupply);
            pipe(&mut m, at, at - DVec3::Z, Service::HeatingSupply)
        });
        let feet = boilers.map(|id| {
            let at = connector(&m, id, Service::ColdWater);
            (at, at.truncate().extend(0.2))
        });
        let mut water: Vec<ElementId> = feet.iter().map(|(at, foot)| pipe(&mut m, *at, *foot, Service::ColdWater)).collect();
        water.push(pipe(&mut m, feet[0].1, feet[1].1, Service::ColdWater));
        // everything is one network, but the heating of the one is not that of the other
        assert_eq!(m.network(heat[0]).len(), 7);
        let systems = m.service_systems();
        let of = |service: Service| systems.iter().filter(|(s, _)| *s == service).map(|(_, ids)| ids.clone()).collect::<Vec<_>>();
        assert_eq!(of(Service::HeatingSupply), [vec![boilers[0], heat[0]], vec![boilers[1], heat[1]]]);
        assert_eq!(of(Service::ColdWater), [[&boilers[..], &water[..]].concat()]);
        assert_eq!(m.connected_in_service(heat[0]), [heat[0]]);
        assert_eq!(m.connected_in_service(water[0]), water);
    }

    #[test]
    fn what_meets_is_found_whichever_way_the_lines_lie() {
        // a grid of runs each way, with a third set upright on their crossings
        let mut lines: Vec<LinearDef> = Vec::new();
        let line = |start: DVec3, end: DVec3| LinearDef { start, end, profile: ProfileDef::Circle { diameter: 0.1 }, roll: 0.0, role: LinearRole::Pipe };
        for k in 0..5 {
            let at = f64::from(k);
            lines.push(line(DVec3::new(at, 0.0, 0.0), DVec3::new(at, 4.0, 0.0)));
            lines.push(line(DVec3::new(4.0, at, 0.0), DVec3::new(at / 2.0, at, 0.0)));
            lines.push(line(DVec3::new(at, 2.0, 3.0), DVec3::new(at, 2.0, 0.0)));
        }
        let on = |a: &LinearDef, b: &LinearDef| [a.start, a.end].into_iter().any(|q| join::to_segment(q, b.start, b.end) < TOUCH);
        let mut all: Vec<(usize, usize)> = (0..lines.len()).flat_map(|a| (a + 1..lines.len()).map(move |b| (a, b))).filter(|(a, b)| on(&lines[*a], &lines[*b]) || on(&lines[*b], &lines[*a])).collect();
        let mut met: Vec<(usize, usize)> = meeting(&lines.iter().collect::<Vec<_>>()).into_iter().map(|(a, b)| (a.min(b), a.max(b))).collect();
        all.sort_unstable();
        met.sort_unstable();
        assert!(all.len() > 10);
        assert_eq!(met, all);
    }
}
