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

impl Model {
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
    /// it is connected to; what is of no service is in none.
    pub fn service_systems(&self) -> Vec<(Service, Vec<ElementId>)> {
        let mut systems = Vec::new();
        let mut seen: HashSet<ElementId> = HashSet::new();
        for run in self.iter().filter(|e| e.linear_kind().is_some_and(LinearKind::is_service)) {
            let Some(service) = run.service.filter(|_| !seen.contains(&run.id)) else { continue };
            let network = self.network(run.id);
            let of_service = |id: &ElementId| self.get(*id).is_some_and(|e| match &e.shape {
                Shape::Linear(_) => e.service == Some(service),
                // a fitting of no service of its own is of the service of what it joins
                Shape::Connection(c) => e.service.or_else(|| self.get(c.primary)?.service) == Some(service),
                _ => false,
            });
            let mut members: Vec<ElementId> = network.iter().copied().filter(of_service).collect();
            seen.extend(&members);
            let ends_here = |id: &ElementId| self.connectors(*id).into_iter().any(|(_, run)| run.is_some_and(|run| members.contains(&run)));
            let appliances: Vec<ElementId> = network.iter().copied().filter(|id| self.get(*id).is_some_and(|e| matches!(e.shape, Shape::Point(_)))).filter(ends_here).collect();
            members.extend(appliances);
            members.sort_unstable();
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
}
