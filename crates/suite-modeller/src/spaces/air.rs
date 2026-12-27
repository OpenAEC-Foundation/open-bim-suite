//! The ventilation of a space: what the air terminals in it bring in and take out, as each says it
//! itself. Nothing is asked of a space here; what it needs is for a standard and its maker to say.

use super::{inside, Space};
use crate::app::kinds::modeller::spaces::RoomAir;
use bim_core::{Element, Model, PointDef, PointRole, Service, Shape};
use glam::DVec3;

/// A terminal hung in the floor over a space, or let into the floor under it, is still in it
/// (metres).
const IN_FLOOR: f64 = 0.15;

/// The air terminals of `model` that say how much goes through them: where each is, whether it
/// brings air in, and how much (cubic metres an hour).
fn terminals(model: &Model) -> Vec<(DVec3, bool, f64)> {
    let said = |e: &Element| {
        let hourly = e.flow.filter(|flow| *flow > 0.0)?;
        let Shape::Point(PointDef { at, opening: None, role: PointRole::AirTerminal, .. }) = e.shape_in_project(&model.grid) else { return None };
        // (one that does not say what it is of is of what the duct at it is of)
        let of = || model.connectors(e.id).into_iter().find_map(|(_, run)| model.get(run?)?.service);
        match e.service.or_else(of)? {
            Service::SupplyAir => Some((at, true, hourly)),
            Service::ReturnAir | Service::ExhaustAir => Some((at, false, hourly)),
            _ => None,
        }
    };
    model.iter().filter_map(said).collect()
}

/// Says of each of `spaces` what the terminals in it bring in and take out. A terminal is in the
/// space around it whose floor is the highest that does not lie over it.
pub(super) fn say(model: &Model, spaces: &mut [Space]) {
    for (at, brings, hourly) in terminals(model) {
        let of = spaces.iter_mut().filter(|s| s.z <= at.z + IN_FLOOR && inside(&s.outline, at.truncate())).max_by(|a, b| a.z.total_cmp(&b.z));
        let Some(space) = of else { continue };
        let air = space.air.get_or_insert_with(RoomAir::default);
        if brings { air.supplied += hourly } else { air.extracted += hourly }
    }
}

/// Whether any terminal says how much goes through it.
pub(crate) fn any(model: &Model) -> bool {
    model.iter().any(|e| e.flow.is_some() && matches!(e.shape, Shape::Point(PointDef { opening: None, role: PointRole::AirTerminal, .. })))
}

/// What is told of `air` in a space of `area` square metres, by the names it has among the
/// properties: what comes in, what goes out, what is left over of it (below zero what is short),
/// and the larger of the two by the area.
pub(super) fn told(air: RoomAir, area: f64) -> Vec<(&'static str, String)> {
    let figure = |v: f64| ((v * 100.0).round() / 100.0 + 0.0).to_string();
    let mut told = vec![
        ("Supply air", format!("{} m³/h", figure(air.supplied))),
        ("Extract air", format!("{} m³/h", figure(air.extracted))),
        ("Air balance", format!("{} m³/h", figure(air.supplied - air.extracted))),
    ];
    if area > 1e-6 {
        told.push(("Air by area", format!("{} m³/h per m²", figure(air.supplied.max(air.extracted) / area))));
    }
    told
}
