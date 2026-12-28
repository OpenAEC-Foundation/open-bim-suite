//! The electric side of an appliance: what it takes, which circuit of which board feeds it, and
//! of a distribution board its circuits, each behind a breaker.
//!
//! A circuit has a number that is its own on its board. What it carries is found, not kept: the
//! sum of what the appliances on it take ([`Model::circuit_load`]). The current is worked out for
//! 230 V between phase and neutral and 400 V between phases, at a power factor of 1.

use crate::element::{ElementId, PointRole, Shape};
use crate::Model;
use glam::DVec3;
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
    /// The cables that lie in a cable tray.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cables: Vec<Cable>,
}

/// So many cables of one diameter (metres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cable {
    pub count: u32,
    pub diameter: f64,
}

impl Cable {
    /// The cables `text` names, their diameters in millimetres: `3x12, 20` is three of 12 and
    /// one of 20. `None` where it cannot be read.
    pub fn read(text: &str) -> Option<Vec<Cable>> {
        text.split([',', ';', '+'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(|part| {
                let (count, diameter) = part.split_once(['x', 'X', '×', '*']).map_or((Some(1), part), |(n, d)| (n.trim().parse().ok(), d));
                let diameter: f64 = diameter.trim().parse().ok()?;
                (count? > 0 && diameter > 0.0 && diameter.is_finite()).then_some(Cable { count: count?, diameter: diameter / 1000.0 })
            })
            .collect()
    }

    pub fn write(cables: &[Cable]) -> String {
        cables.iter().map(|c| format!("{}x{}", c.count, (c.diameter * 1e5).round() / 100.0)).collect::<Vec<_>>().join(", ")
    }

    /// The area (m²) they take together, each its own circle.
    pub fn area(cables: &[Cable]) -> f64 {
        cables.iter().map(|c| f64::from(c.count) * std::f64::consts::PI / 4.0 * c.diameter * c.diameter).sum()
    }
}

/// The part of the tray or the conduit with section `profile` that `cables` take.
pub fn filled(profile: &crate::ProfileDef, cables: &[Cable]) -> Option<f64> {
    let outer = profile.profile().ok()?.outer().to_vec();
    let room = crate::profile::Profile::new(outer, Vec::new()).ok()?.area();
    (room > 0.0).then(|| Cable::area(cables) / room)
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
        !matches!(self, PointRole::Object | PointRole::CastIn | PointRole::Board | PointRole::Thermostat | PointRole::Sensor | PointRole::Radiator | PointRole::Tank | PointRole::Sprinkler | PointRole::Silencer | PointRole::FloorDrain)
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
        self.naming(board).filter(|e| e.electric.as_ref().is_some_and(|x| x.on == Some((board, number)))).map(|e| e.id).collect()
    }

    /// What circuit `number` of `board` runs past, of what `on` takes, and where each is in the
    /// project: from the board to the nearest in plan, and from each to the nearest that it has
    /// not been at yet.
    pub fn circuit_way(&self, board: ElementId, number: u16, on: impl Fn(&crate::Element) -> bool) -> Vec<(ElementId, DVec3)> {
        let at = |e: &crate::Element| match &e.shape {
            Shape::Point(p) => Some(p.at + self.grid.origin(e.tile)),
            _ => None,
        };
        let Some(mut from) = self.get(board).and_then(at) else { return Vec::new() };
        let mut left: Vec<(ElementId, DVec3)> = self.on_circuit(board, number).into_iter().filter_map(|id| self.get(id)).filter(|e| on(e)).filter_map(|e| Some((e.id, at(e)?))).collect();
        let mut way = Vec::with_capacity(left.len());
        while let Some(next) = (0..left.len()).min_by(|a, b| {
            let far = |k: &usize| left[*k].1.truncate().distance_squared(from.truncate());
            far(a).total_cmp(&far(b))
        }) {
            let next = left.remove(next);
            from = next.1;
            way.push(next);
        }
        way
    }

    /// What the appliances on each circuit of `board` take together (watts) and how many they
    /// are, in the order of its circuits.
    pub fn circuit_load(&self, board: ElementId) -> Vec<(f64, usize)> {
        let Some(circuits) = self.get(board).and_then(|e| e.electric.as_ref()).map(|x| &x.circuits) else { return Vec::new() };
        let mut loads = vec![(0.0, 0); circuits.len()];
        for x in self.naming(board).filter_map(|e| e.electric.as_ref()) {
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

    #[test]
    fn cables_fill_a_tray() {
        let cables = Cable::read("3x12, 20").unwrap();
        assert_eq!(cables, [Cable { count: 3, diameter: 0.012 }, Cable { count: 1, diameter: 0.02 }]);
        assert_eq!(Cable::write(&cables), "3x12, 1x20");
        assert_eq!(Cable::read(""), Some(Vec::new()));
        assert!(["x", "3x", "0x12", "3x-1", "a"].iter().all(|t| Cable::read(t).is_none()));
        let tray = crate::ProfileDef::Rectangle { width: 0.1, height: 0.06 };
        let area = std::f64::consts::PI / 4.0 * (3.0 * 0.012f64.powi(2) + 0.02f64.powi(2));
        assert!((filled(&tray, &cables).unwrap() - area / 0.006).abs() < 1e-9);
    }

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
        // the wire goes past the nearest first, whatever was put there first
        let last = place(&mut m, PointRole::Light, 5.0, on(0.0, 1));
        let way = |on: &dyn Fn(&Element) -> bool| m.circuit_way(board, 1, on).into_iter().map(|(id, at)| (id, at.x)).collect::<Vec<_>>();
        assert_eq!(way(&|_| true), [(last, 5.0), (lights[0], 10.0), (lights[1], 13.0)]);
        assert_eq!(way(&|e| e.id != lights[0]), [(last, 5.0), (lights[1], 13.0)]);
        m.remove(last);
        assert_eq!(m.circuit_load(board), [(230.0, 2), (6928.2, 1)], "nothing is on a circuit that is not there");
        let circuits = &m.get(board).unwrap().electric.as_ref().unwrap().circuits;
        assert!((circuits[0].current(230.0) - 1.0).abs() < 1e-9 && (circuits[1].current(6928.2) - 10.0).abs() < 1e-3);
        assert!(circuits[0].used(230.0 * 17.0) > 1.0 && circuits[1].used(6928.2) < 1.0);
        assert_eq!(m.circuit_of(boiler).map(|(b, c)| (b.id, c.number)), Some((board, 4)));
        m.remove(board);
        assert!(m.circuit_of(boiler).is_none());
    }
}
