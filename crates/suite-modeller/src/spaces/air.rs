//! The ventilation of a space: what the air terminals in it bring in and take out, as each says it
//! itself, and beside it what the designer says it needs. No need is worked out here: that is for
//! a standard and its maker to say.

use super::{inside, Space};
use crate::app::kinds::modeller::spaces::{AirNeeded, RoomAir};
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

fn figure(v: f64) -> String {
    ((v * 100.0).round() / 100.0 + 0.0).to_string()
}

/// What is told of the air a space needs: how much each way, and how much of it `air` leaves short.
pub(super) fn told_needed(needs: AirNeeded, air: Option<RoomAir>) -> Vec<(&'static str, String)> {
    let air = air.unwrap_or_default();
    let ways = [("Supply air needed", "Supply air short", needs.supply, air.supplied), ("Extract air needed", "Extract air short", needs.extract, air.extracted)];
    let mut told = Vec::new();
    for (key, short, needed, there) in ways {
        let Some(needed) = needed else { continue };
        told.push((key, format!("{} m³/h", figure(needed))));
        if needed - there > 0.005 {
            told.push((short, format!("{} m³/h", figure(needed - there))));
        }
    }
    told
}

/// What is told of zone `zone` on each of its spaces: its name, its area and, where any of its
/// terminals says how much, what comes in, what goes out and what is left over of it, and what is
/// short of all that its spaces need. Nothing for a space of no zone.
pub(super) fn told_of_zone(spaces: &[Space], zone: &str) -> Vec<(&'static str, String)> {
    if zone.is_empty() {
        return Vec::new();
    }
    let of: Vec<&Space> = spaces.iter().filter(|s| s.zone == zone).collect();
    let mut told = vec![("Zone", zone.to_string()), ("Zone area", format!("{:.2} m²", of.iter().map(|s| s.area).sum::<f64>()))];
    let people: f64 = of.iter().filter_map(|s| s.people).sum();
    if people > 0.0 {
        told.push(("Zone occupancy", figure(people)));
    }
    let air = of.iter().filter_map(|s| s.air).reduce(|a, b| RoomAir { supplied: a.supplied + b.supplied, extracted: a.extracted + b.extracted });
    if let Some(air) = air {
        told.push(("Zone supply air", format!("{} m³/h", figure(air.supplied))));
        told.push(("Zone extract air", format!("{} m³/h", figure(air.extracted))));
        told.push(("Zone air balance", format!("{} m³/h", figure(air.supplied - air.extracted))));
    }
    told
}

/// Whether any terminal says how much goes through it.
pub(crate) fn any(model: &Model) -> bool {
    model.iter().any(|e| e.flow.is_some() && matches!(e.shape, Shape::Point(PointDef { opening: None, role: PointRole::AirTerminal, .. })))
}

/// What is told of `air` in a space of `area` square metres, by the names it has among the
/// properties: what comes in, what goes out, what is left over of it (below zero what is short),
/// and the larger of the two by the area.
pub(super) fn told(air: RoomAir, area: f64) -> Vec<(&'static str, String)> {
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
