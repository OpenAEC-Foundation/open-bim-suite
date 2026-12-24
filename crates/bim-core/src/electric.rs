//! The electric side of an appliance: what it takes, which circuit of which board feeds it, and
//! of a distribution board its circuits, each behind a breaker.
//!
//! A circuit has a number that is its own on its board. What it carries is found, not kept: the
//! sum of what the appliances on it take ([`Model::circuit_load`]). The current is worked out for
//! 230 V between phase and neutral and 400 V between phases, at a power factor of 1.

use crate::element::{ElementId, PointRole, Shape};
use crate::Model;
use serde::{Deserialize, Serialize};

/// Between phase and neutral, and between two phases (volts).
pub const VOLTS: (f64, f64) = (230.0, 400.0);

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Electric {
    /// What it takes (watts); 0: not said.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub watts: f64,
    /// The board that feeds it and the number of the circuit there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<(ElementId, u16)>,
    /// The circuits of a board, in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub circuits: Vec<Circuit>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Circuit {
    pub number: u16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What its breaker lets through (amperes).
    pub amps: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub three_phase: bool,
}

impl Circuit {
    /// The current (amperes) that `watts` asks of it, in each phase.
    pub fn current(&self, watts: f64) -> f64 {
        watts / if self.three_phase { VOLTS.1 * 3f64.sqrt() } else { VOLTS.0 }
    }

    /// The part of its breaker that `watts` uses; over 1 it is overloaded.
    pub fn used(&self, watts: f64) -> f64 {
        if self.amps > 0.0 { self.current(watts) / self.amps } else { f64::INFINITY }
    }
}

impl PointRole {
    /// Whether it can be fed by a circuit: any appliance but a board itself.
    pub fn takes_power(self) -> bool {
        !matches!(self, PointRole::Object | PointRole::CastIn | PointRole::Board | PointRole::Radiator | PointRole::Tank)
    }
}

impl Model {
    /// The distribution boards, in id order.
    pub fn boards(&self) -> impl Iterator<Item = &crate::Element> {
        self.iter().filter(|e| matches!(&e.shape, Shape::Point(p) if p.opening.is_none() && p.role == PointRole::Board))
    }

    /// The board and the circuit that feed `id`; none when either is gone.
    pub fn circuit_of(&self, id: ElementId) -> Option<(&crate::Element, &Circuit)> {
        let (board, number) = self.get(id)?.electric.as_ref()?.on?;
        let board = self.get(board)?;
        Some((board, board.electric.as_ref()?.circuits.iter().find(|c| c.number == number)?))
    }

    /// What is on circuit `number` of `board`, in id order.
    pub fn on_circuit(&self, board: ElementId, number: u16) -> Vec<ElementId> {
        self.iter().filter(|e| e.electric.as_ref().is_some_and(|x| x.on == Some((board, number)))).map(|e| e.id).collect()
    }

    /// What the appliances on each circuit of `board` take together (watts) and how many they
    /// are, in the order of its circuits.
    pub fn circuit_load(&self, board: ElementId) -> Vec<(f64, usize)> {
        let Some(circuits) = self.get(board).and_then(|e| e.electric.as_ref()).map(|x| &x.circuits) else { return Vec::new() };
        let mut loads = vec![(0.0, 0); circuits.len()];
        for x in self.iter().filter_map(|e| e.electric.as_ref()) {
            let Some((_, number)) = x.on.filter(|(b, _)| *b == board) else { continue };
            if let Some(k) = circuits.iter().position(|c| c.number == number) {
                loads[k].0 += x.watts;
                loads[k].1 += 1;
            }
        }
        loads
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::PointDef;
    use crate::{Element, TileGrid};
    use glam::DVec3;

    #[test]
    fn a_circuit_carries_what_is_on_it() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let place = |m: &mut Model, role: PointRole, x: f64, electric: Electric| {
            let mut e = Element::in_project(&grid, "e", None, Shape::Point(PointDef { at: DVec3::new(x, 0.0, 1.0), rotation: 0.0, size: role.usual().0, opening: None, mirrored: false, role }));
            e.electric = Some(Box::new(electric));
            m.add(e).unwrap()
        };
        let circuit = |number, amps, three_phase| Circuit { number, name: String::new(), amps, three_phase };
        let board = place(&mut m, PointRole::Board, 0.0, Electric { circuits: vec![circuit(1, 16.0, false), circuit(4, 16.0, true)], ..Default::default() });
        let on = |watts, number| Electric { watts, on: Some((board, number)), ..Default::default() };
        let lights = [100.0, 130.0].map(|w| place(&mut m, PointRole::Light, w / 10.0, on(w, 1)));
        let boiler = place(&mut m, PointRole::Boiler, 40.0, on(6928.2, 4));
        place(&mut m, PointRole::Outlet, 50.0, on(500.0, 9));
        assert_eq!(m.on_circuit(board, 1), lights);
        assert_eq!(m.circuit_load(board), [(230.0, 2), (6928.2, 1)], "nothing is on a circuit that is not there");
        let circuits = &m.get(board).unwrap().electric.as_ref().unwrap().circuits;
        assert!((circuits[0].current(230.0) - 1.0).abs() < 1e-9 && (circuits[1].current(6928.2) - 10.0).abs() < 1e-3);
        assert!(circuits[0].used(230.0 * 17.0) > 1.0 && circuits[1].used(6928.2) < 1.0);
        assert_eq!(m.circuit_of(boiler).map(|(b, c)| (b.id, c.number)), Some((board, 4)));
        m.remove(board);
        assert!(m.circuit_of(boiler).is_none());
    }
}
