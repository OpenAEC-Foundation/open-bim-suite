//! What is not right yet in the building services, found from the model as it is: what is joined
//! to nothing, what nothing feeds, and what asks more than it is fed by.

use super::*;
use crate::electric::filled;

/// Something to look at of an element of the services.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fault {
    /// Ends of a run that nothing meets and no cap closes.
    Open(usize),
    /// A terminal that says how much it takes, and is on no run.
    Loose,
    /// A terminal on a network that has no unit, and no open end it could come in by.
    Unfed,
    /// An appliance that takes power, and is on no circuit.
    NoCircuit,
    /// A circuit of a board, by its number, that asks more than its breaker lets through.
    Overloaded(u16),
    /// The part of a cable tray or a conduit its cables take, where that is more than there is.
    Full(f64),
}

impl Model {
    /// What is to be looked at in the building services, in id order.
    pub fn service_faults(&self) -> Vec<(ElementId, Fault)> {
        let net = self.flow_networks();
        let mut unfed = std::collections::BTreeSet::new();
        for tree in &net.trees {
            let on = |k: &usize| tree.from.contains_key(k);
            let comes_in = net.sources.iter().any(|(k, ..)| on(k)) || tree.order.iter().any(|k| !self.open_service_ends(net.runs[*k].id).is_empty());
            if !comes_in {
                unfed.extend(net.terminals.iter().filter(|(k, ..)| on(k)).map(|(_, id, _)| *id));
            }
        }
        let joined: std::collections::BTreeSet<ElementId> = net.terminals.iter().map(|(_, id, _)| *id).collect();
        let mut found = Vec::new();
        for e in self.iter() {
            if e.linear_kind().is_some_and(LinearKind::is_service) {
                let open = self.open_service_ends(e.id).len();
                found.extend((open > 0).then_some((e.id, Fault::Open(open))));
            }
            if e.flow.is_some_and(|f| f > 0.0) && role_of(e).is_some_and(PointRole::takes_flow) {
                let fault = if !joined.contains(&e.id) { Some(Fault::Loose) } else { unfed.contains(&e.id).then_some(Fault::Unfed) };
                found.extend(fault.map(|f| (e.id, f)));
            }
            let Some(electric) = e.electric.as_deref() else { continue };
            if electric.watts > 0.0 && self.circuit_of(e.id).is_none() {
                found.push((e.id, Fault::NoCircuit));
            }
            for (circuit, (watts, _)) in electric.circuits.iter().zip(self.circuit_load(e.id)) {
                if circuit.used(watts) > 1.0 + 1e-9 {
                    found.push((e.id, Fault::Overloaded(circuit.number)));
                }
            }
            if let (Shape::Linear(l), false) = (&e.shape, electric.cables.is_empty()) {
                found.extend(filled(&l.profile, &electric.cables).filter(|part| *part > 1.0 + 1e-9).map(|part| (e.id, Fault::Full(part))));
            }
        }
        found.sort_by_key(|(id, _)| *id);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::electric::{Cable, Circuit, Electric};
    use crate::{ProfileDef, TileGrid};

    fn run(m: &mut Model, service: Service, from: [f64; 3], to: [f64; 3]) -> ElementId {
        let line = LinearDef { start: from.into(), end: to.into(), profile: ProfileDef::Rectangle { width: 0.2, height: 0.1 }, roll: 0.0, role: service.role() };
        let mut e = Element::in_project(&m.grid, "Run", None, Shape::Linear(line));
        e.service = Some(service);
        m.add(e).unwrap()
    }

    fn point(m: &mut Model, role: PointRole, at: [f64; 3], size: [f64; 3], change: impl FnOnce(&mut Element)) -> ElementId {
        let mut e = Element::in_project(&m.grid, "Thing", None, Shape::Point(PointDef { at: at.into(), rotation: 0.0, size: size.into(), opening: None, mirrored: false, role }));
        change(&mut e);
        m.add(e).unwrap()
    }

    #[test]
    fn a_network_is_right_when_it_ends_on_what_feeds_it_and_on_what_takes_it() {
        let mut m = Model::new(TileGrid::default());
        let grille = |m: &mut Model, x: f64| point(m, PointRole::AirTerminal, [x, 0.0, -0.1], [0.3, 0.3, 0.1], |e| e.flow = Some(100.0));
        let duct = run(&mut m, Service::SupplyAir, [0.0, 0.0, 0.0], [5.0, 0.0, 0.0]);
        assert_eq!(m.service_faults(), [(duct, Fault::Open(2))]);
        // a grille on either end: nothing is open any more, and nothing feeds them
        let ends = [grille(&mut m, 5.0), grille(&mut m, 0.0)];
        assert_eq!(m.service_faults(), ends.map(|id| (id, Fault::Unfed)));
        // with a unit on the one end all is right
        m.remove(ends[1]);
        point(&mut m, PointRole::AirHandlingUnit, [-1.0, -0.25, -0.5], [2.0, 1.0, 1.0], |_| {});
        assert_eq!(m.service_faults(), []);
        // one on no duct is loose; one of which is not said how much it takes is not looked at
        let loose = grille(&mut m, 9.0);
        point(&mut m, PointRole::AirTerminal, [12.0, 0.0, 0.0], [0.3, 0.3, 0.1], |_| {});
        assert_eq!(m.service_faults(), [(loose, Fault::Loose)]);
    }

    #[test]
    fn what_takes_power_is_on_a_circuit_that_can_carry_it() {
        let mut m = Model::new(TileGrid::default());
        let circuits = [1, 2].map(|number| Circuit { number, name: String::new(), amps: 16.0, three_phase: false }).to_vec();
        let board = point(&mut m, PointRole::Board, [0.0; 3], [0.4, 0.2, 0.6], |e| e.electric = Some(Box::new(Electric { circuits, ..Default::default() })));
        let outlet = |m: &mut Model, x: f64, watts: f64, on: Option<(ElementId, u16)>| point(m, PointRole::Outlet, [x, 0.0, 0.3], [0.08, 0.05, 0.08], |e| e.electric = Some(Box::new(Electric { watts, on, ..Default::default() })));
        // 16 A at 230 V is 3680 W
        outlet(&mut m, 1.0, 3680.0, Some((board, 1)));
        assert_eq!(m.service_faults(), []);
        outlet(&mut m, 2.0, 1.0, Some((board, 1)));
        let (none, gone) = (outlet(&mut m, 3.0, 100.0, None), outlet(&mut m, 4.0, 100.0, Some((board, 7))));
        assert_eq!(m.service_faults(), [(board, Fault::Overloaded(1)), (none, Fault::NoCircuit), (gone, Fault::NoCircuit)]);
    }

    #[test]
    fn a_tray_with_more_cable_than_room_is_full() {
        let mut m = Model::new(TileGrid::default());
        let tray = run(&mut m, Service::Power, [0.0; 3], [5.0, 0.0, 0.0]);
        let mut lay = |count| {
            let e = Element { electric: Some(Box::new(Electric { cables: vec![Cable { count, diameter: 0.05 }], ..Default::default() })), ..m.get(tray).unwrap().clone() };
            m.replace(e).unwrap();
            m.service_faults().into_iter().filter(|(_, f)| matches!(f, Fault::Full(_))).collect::<Vec<_>>()
        };
        assert_eq!(lay(10), []);
        // 11 of 50 mm take 0.0216 m² of the 0.02 m² there is
        assert!(matches!(lay(11)[..], [(id, Fault::Full(part))] if id == tray && (part - 1.0799).abs() < 1e-3));
    }
}
