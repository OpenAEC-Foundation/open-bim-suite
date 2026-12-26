//! Piles and driving zones.
//!
//! A pile is a linear element (a profile along a line, a head above and a tip below) with the
//! class `IfcPile`: it is one when it has a number, a type or a driving zone. Its head level is
//! the higher end, its tip level the lower; both are heights in metres relative to the project
//! zero, and are shown relative to the national datum as well through [`crate::nap`].
//!
//! A driving zone (*inheigebied*) is a slab with an outline and a name, class `IfcSpatialZone`,
//! that carries values for the piles driven in it: the level they are driven from (their head),
//! their tip level and the cone resistance profile (a sounding's name) they are designed on. A
//! pile belongs to a zone; when it is *locked* to it, it takes those values and follows the zone
//! when they change. A pile that is not locked keeps its own, whatever it took before.
//!
//! Everything is part of the element's definition, so it is written to and read from the project
//! file with it.

use crate::element::{Element, ElementId, PlanarDef, PlanarForm, Shape};
use crate::model::Model;
use crate::nap::{self, LevelBasis};
use crate::tile::TileGrid;
use crate::Refusal;
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// What a pile has besides its number.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PileData {
    /// Its type: the key of a pile type in the library (precast concrete, driven steel tube,
    /// screw pile, ...). The kernel keeps the key and does not know the types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The cone resistance profile it is designed on: the name of a sounding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone_resistance: Option<String>,
    /// The driving zone it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<ZoneLink>,
}

/// A pile's place in a driving zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneLink {
    /// The zone's element.
    pub zone: ElementId,
    /// Whether the pile takes the zone's values and follows them.
    #[serde(default)]
    pub locked: bool,
}

/// The values a driving zone gives its locked piles. A value left out is not given: the pile
/// keeps its own. Levels are metres relative to the project zero.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DrivingZone {
    /// The level the piles are driven from: their head level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driving_level: Option<f64>,
    /// The level their tips reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip_level: Option<f64>,
    /// The cone resistance profile (the name of a sounding).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone_resistance: Option<String>,
}

/// The head and tip level of a pile, metres relative to the project zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PileLevels {
    pub head: f64,
    pub tip: f64,
}

impl PileLevels {
    /// How long the pile is, head to tip.
    pub fn length(&self) -> f64 {
        self.head - self.tip
    }

    /// The head and tip level as text on `basis`; `zero` is where the project zero lies above
    /// NAP (see [`nap::level_label`]).
    pub fn labels(&self, zero: Option<f64>, basis: LevelBasis) -> (String, String) {
        (nap::level_label(self.head, zero, basis), nap::level_label(self.tip, zero, basis))
    }
}

/// What a pile is and has, with what its zone gives it worked in.
#[derive(Debug, Clone, PartialEq)]
pub struct PileValues {
    pub kind: Option<String>,
    pub levels: PileLevels,
    pub cone_resistance: Option<String>,
    /// The zone it belongs to and whether it is locked to it. A zone that is gone is none.
    pub zone: Option<ZoneLink>,
}

impl DrivingZone {
    /// An element for a driving zone over `outline` (project coordinates), a slab `thickness`
    /// thick with its top at the driving level, or at the project zero when it has none.
    pub fn element(self, grid: &TileGrid, name: impl Into<String>, level: Option<String>, outline: Vec<DVec2>, thickness: f64) -> Element {
        let top = self.driving_level.unwrap_or(0.0);
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None };
        let mut e = Element::in_project(grid, name, level, Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None }));
        e.zone = Some(self);
        e
    }
}

impl Element {
    /// Whether it is a pile: a linear element with a number, a type or a driving zone.
    pub fn is_pile(&self) -> bool {
        self.linear_kind() == Some(crate::element::LinearKind::Pile)
    }

    /// Whether it is a driving zone: a slab carrying a zone's values.
    pub fn is_zone(&self) -> bool {
        self.zone.is_some() && matches!(self.shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }))
    }

    /// A pile's head and tip level, from where its ends lie; none for what is not a pile.
    pub fn pile_levels(&self, grid: &TileGrid) -> Option<PileLevels> {
        let Shape::Linear(l) = self.shape_in_project(grid) else { return None };
        self.is_pile().then(|| PileLevels { head: l.start.z.max(l.end.z), tip: l.start.z.min(l.end.z) })
    }
}

impl Model {
    /// A pile's type, levels, cone resistance profile and zone, as they are now: what its zone
    /// gives it is not worked in here (a locked pile has taken it, see [`Model::follow_zone`]).
    pub fn pile_values(&self, id: ElementId) -> Option<PileValues> {
        let e = self.get(id)?;
        let levels = e.pile_levels(&self.grid)?;
        let data = e.pile_data().cloned().unwrap_or_default();
        let zone = data.zone.filter(|link| self.get(link.zone).is_some_and(Element::is_zone));
        Some(PileValues { kind: data.kind, levels, cone_resistance: data.cone_resistance, zone })
    }

    /// Gives pile `id` the head level `head` and the tip level `tip` (metres relative to the
    /// project zero), its ends moved along its axis: a pile driven at a rake keeps its rake. The
    /// head must lie above the tip.
    pub fn set_pile_levels(&mut self, id: ElementId, head: f64, tip: f64) -> Result<(), Refusal> {
        let pile = self.get(id).ok_or(Refusal::Missing)?;
        if !pile.is_pile() {
            return Err(Refusal::NotPile);
        }
        if !(head.is_finite() && tip.is_finite()) {
            return Err(Refusal::NotPositive);
        }
        if head <= tip {
            return Err(Refusal::ZeroLength);
        }
        let Shape::Linear(mut l) = pile.shape_in_project(&self.grid) else { return Err(Refusal::NotPile) };
        let (up, down) = if l.start.z >= l.end.z { (&mut l.start, &mut l.end) } else { (&mut l.end, &mut l.start) };
        // (one that hardly falls has no height to go along it by: its ends go straight up or down)
        let (at, way) = (*up, *up - *down);
        let along = if way.z > 0.1 * way.length() { way / way.z } else { DVec3::Z };
        *up = (at + along * (head - at.z)).with_z(head);
        *down = (if along == DVec3::Z { *down } else { at + along * (tip - at.z) }).with_z(tip);
        let moved = pile.reshaped(&self.grid, Shape::Linear(l));
        self.replace(moved)
    }

    /// The same, the levels given relative to NAP; `zero` is where the project zero lies above NAP.
    pub fn set_pile_levels_nap(&mut self, id: ElementId, head: f64, tip: f64, zero: f64) -> Result<(), Refusal> {
        self.set_pile_levels(id, nap::peil_height(head, zero), nap::peil_height(tip, zero))
    }

    /// Makes pile `id` belong to driving zone `zone`, locked to it or not. A locked pile takes
    /// the zone's values at once. A pile that was not one with a type or a number becomes one.
    pub fn assign_to_zone(&mut self, id: ElementId, zone: ElementId, locked: bool) -> Result<(), Refusal> {
        let pile = self.get(id).ok_or(Refusal::Missing)?;
        if !matches!(pile.shape, Shape::Linear(_)) {
            return Err(Refusal::NotPile);
        }
        if !self.get(zone).ok_or(Refusal::Missing)?.is_zone() {
            return Err(Refusal::NotZone);
        }
        let before = pile.clone();
        let mut changed = before.clone();
        changed.kind_data.pile_data_mut().zone = Some(ZoneLink { zone, locked });
        self.replace(changed)?;
        self.take_or_undo(locked, zone, before)
    }

    /// Has a pile that was just locked to `zone` take its values; where it cannot (its head
    /// would come under its tip) it is again as it was `before`.
    fn take_or_undo(&mut self, locked: bool, zone: ElementId, before: Element) -> Result<(), Refusal> {
        if locked {
            if let Err(why) = self.take_zone_values(before.id, zone) {
                self.replace(before)?;
                return Err(why);
            }
        }
        Ok(())
    }

    /// Switches the lock of pile `id` to its zone on or off. Switched on, the pile takes the
    /// zone's values at once; switched off, it keeps what it has taken.
    pub fn lock_to_zone(&mut self, id: ElementId, locked: bool) -> Result<(), Refusal> {
        let pile = self.get(id).ok_or(Refusal::Missing)?;
        let link = pile.pile_data().and_then(|p| p.zone).ok_or(Refusal::NotZone)?;
        let before = pile.clone();
        let mut changed = before.clone();
        if let Some(link) = changed.kind_data.existing_pile_data_mut().and_then(|p| p.zone.as_mut()) {
            link.locked = locked;
        }
        self.replace(changed)?;
        self.take_or_undo(locked, link.zone, before)
    }

    /// Takes pile `id` out of its zone; it keeps its values.
    pub fn leave_zone(&mut self, id: ElementId) -> Result<(), Refusal> {
        let pile = self.get(id).ok_or(Refusal::Missing)?;
        let mut changed = pile.clone();
        if let Some(data) = changed.kind_data.existing_pile_data_mut() {
            data.zone = None;
        }
        self.replace(changed)
    }

    /// The piles that belong to `zone`, each with whether it is locked, in id order.
    pub fn piles_of_zone(&self, zone: ElementId) -> Vec<(ElementId, bool)> {
        self.naming(zone).filter_map(|e| e.pile_data()?.zone.filter(|l| l.zone == zone).map(|l| (e.id, l.locked))).collect()
    }

    /// Changes the values driving zone `zone` gives; the piles locked to it follow. Returns the
    /// piles that changed.
    pub fn set_zone_values(&mut self, zone: ElementId, values: DrivingZone) -> Result<Vec<ElementId>, Refusal> {
        let e = self.get(zone).ok_or(Refusal::Missing)?;
        if !e.is_zone() {
            return Err(Refusal::NotZone);
        }
        if let (Some(head), Some(tip)) = (values.driving_level, values.tip_level) {
            if head <= tip {
                return Err(Refusal::ZeroLength);
            }
        }
        let mut changed = e.clone();
        changed.zone = Some(values);
        self.replace(changed)?;
        Ok(self.follow_zone(zone))
    }

    /// Has every pile locked to `zone` take the zone's values. Returns the piles that changed; a
    /// pile the values would turn upside down (a head under its tip) is left as it is.
    pub fn follow_zone(&mut self, zone: ElementId) -> Vec<ElementId> {
        let locked: Vec<ElementId> = self.piles_of_zone(zone).into_iter().filter(|(_, locked)| *locked).map(|(id, _)| id).collect();
        locked.into_iter().filter(|&id| self.take_zone_values(id, zone).unwrap_or(false)).collect()
    }

    /// Pile `id` takes the values of `zone`; whether anything changed.
    fn take_zone_values(&mut self, id: ElementId, zone: ElementId) -> Result<bool, Refusal> {
        let values = self.get(zone).and_then(|z| z.zone.clone()).ok_or(Refusal::NotZone)?;
        let before = self.get(id).ok_or(Refusal::Missing)?.clone();
        let levels = before.pile_levels(&self.grid).ok_or(Refusal::NotPile)?;
        let (head, tip) = (values.driving_level.unwrap_or(levels.head), values.tip_level.unwrap_or(levels.tip));
        if (head, tip) != (levels.head, levels.tip) {
            self.set_pile_levels(id, head, tip)?;
        }
        if let Some(cone) = values.cone_resistance {
            let mut e = self.get(id).ok_or(Refusal::Missing)?.clone();
            e.kind_data.pile_data_mut().cone_resistance = Some(cone);
            self.replace(e)?;
        }
        Ok(self.get(id) != Some(&before))
    }
}

/// The properties a pile or a zone has in a file that other programs read: names and values as
/// text, levels in metres relative to the project zero.
pub fn properties(model: &Model, e: &Element) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(v) = model.pile_values(e.id).filter(|_| e.is_pile()) {
        if let Some(kind) = v.kind {
            out.push(("Pile type", kind));
        }
        out.push(("Head level", nap::signed(v.levels.head)));
        out.push(("Tip level", nap::signed(v.levels.tip)));
        if let Some(cone) = v.cone_resistance {
            out.push(("Cone resistance", cone));
        }
        if let Some(link) = v.zone {
            out.push(("Driving zone", model.get(link.zone).map(|z| z.name.clone()).unwrap_or_default()));
            out.push(("Zone locked", link.locked.to_string()));
        }
    }
    if let Some(z) = e.zone.as_ref().filter(|_| e.is_zone()) {
        out.push(("Zone type", "Driving zone".into()));
        if let Some(level) = z.driving_level {
            out.push(("Driving level", nap::signed(level)));
        }
        if let Some(level) = z.tip_level {
            out.push(("Tip level", nap::signed(level)));
        }
        if let Some(cone) = &z.cone_resistance {
            out.push(("Cone resistance", cone.clone()));
        }
        let piles = model.piles_of_zone(e.id);
        out.push(("Piles", piles.len().to_string()));
        out.push(("Piles locked", piles.iter().filter(|(_, locked)| *locked).count().to_string()));
    }
    out
}

/// The properties of [`properties`] that are levels.
const LEVELS: [&str; 3] = ["Head level", "Tip level", "Driving level"];

/// The levels among `props` (as [`properties`] gives them, against the project zero) again as
/// properties against NAP, named as the level with " NAP" after it. `zero` is where the project
/// zero lies above NAP; what is not a level is left out.
pub fn nap_properties(props: &[(String, String)], zero: f64) -> Vec<(String, String)> {
    props
        .iter()
        .filter(|(key, _)| LEVELS.contains(&key.as_str()))
        .filter_map(|(key, value)| Some((format!("{key} NAP"), nap::signed(nap::nap_height(value.parse::<f64>().ok()?, zero)))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::LinearDef;
    use crate::profile::ProfileDef;

    fn pile(m: &mut Model, x: f64, head: f64, tip: f64) -> ElementId {
        let l = LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, tip), end: DVec3::new(x, 0.0, head), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 };
        let mut e = Element::in_project(&m.grid, "Pile", None, Shape::Linear(l));
        *e.kind_data.pile_data_mut() = PileData { kind: Some("precast-concrete".into()), ..Default::default() };
        m.add(e).unwrap()
    }

    fn square() -> Vec<DVec2> {
        vec![DVec2::new(-1.0, -1.0), DVec2::new(10.0, -1.0), DVec2::new(10.0, 4.0), DVec2::new(-1.0, 4.0)]
    }

    fn zone(m: &mut Model, values: DrivingZone) -> ElementId {
        let e = values.element(&m.grid, "Zone A", None, square(), 0.1);
        m.add(e).unwrap()
    }

    #[test]
    fn a_pile_has_its_levels_against_the_project_zero_and_against_nap() {
        let mut m = Model::new(TileGrid::default());
        // head 0.93 under the zero, tip 18.93 under it: 18.000 m long; the zero lies at NAP +1.25
        let id = pile(&mut m, 0.0, -0.93, -18.93);
        let e = m.get(id).unwrap();
        assert_eq!(e.class(), "IfcPile");
        let levels = e.pile_levels(&m.grid).unwrap();
        assert_eq!((levels.head, levels.tip), (-0.93, -18.93));
        assert!((levels.length() - 18.0).abs() < 1e-9);
        assert_eq!(levels.labels(Some(1.25), LevelBasis::Peil), ("-0.930".into(), "-18.930".into()));
        assert_eq!(levels.labels(Some(1.25), LevelBasis::Nap), ("NAP +0.320".into(), "NAP -17.680".into()));
        assert_eq!(levels.labels(Some(1.25), LevelBasis::Both).0, "-0.930 = NAP +0.320");
        // a column is not a pile, a linear element with a number is
        let column = Element::in_project(&m.grid, "Column", None, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::ZERO, end: DVec3::Z, profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 }));
        assert!(column.pile_levels(&m.grid).is_none());
        assert_eq!(column.class(), "IfcColumn");
    }

    #[test]
    fn a_pile_takes_levels_given_against_nap() {
        let mut m = Model::new(TileGrid::default());
        let id = pile(&mut m, 0.0, -0.93, -18.93);
        // head NAP +0.50 and tip NAP -15.50 with the zero at NAP +1.25: -0.75 and -16.75, 16.000 m
        m.set_pile_levels_nap(id, 0.5, -15.5, 1.25).unwrap();
        let levels = m.get(id).unwrap().pile_levels(&m.grid).unwrap();
        assert!((levels.head + 0.75).abs() < 1e-9 && (levels.tip + 16.75).abs() < 1e-9);
        assert!((levels.length() - 16.0).abs() < 1e-9);
        // a head under the tip is refused and nothing changes
        assert_eq!(m.set_pile_levels(id, -20.0, -10.0), Err(Refusal::ZeroLength));
        assert_eq!(m.get(id).unwrap().pile_levels(&m.grid).unwrap(), levels);
        assert_eq!(m.set_pile_levels(ElementId(99), 0.0, -1.0), Err(Refusal::Missing));
    }

    #[test]
    fn a_raked_pile_given_other_levels_keeps_its_rake() {
        let mut m = Model::new(TileGrid::default());
        // one in five, drawn from its tip up
        let l = LinearDef { role: Default::default(), start: DVec3::new(3.0, 0.0, -15.0), end: DVec3::new(0.0, 0.0, 0.0), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 };
        let mut e = Element::in_project(&m.grid, "Pile", None, Shape::Linear(l));
        *e.kind_data.pile_data_mut() = PileData::default();
        let id = m.add(e).unwrap();
        m.set_pile_levels(id, -1.0, -20.0).unwrap();
        let Shape::Linear(l) = m.get(id).unwrap().shape_in_project(&m.grid) else { panic!() };
        assert!((l.start - DVec3::new(4.0, 0.0, -20.0)).length() < 1e-9 && (l.end - DVec3::new(0.2, 0.0, -1.0)).length() < 1e-9, "{l:?}");
        assert_eq!(m.pile_values(id).unwrap().levels, PileLevels { head: -1.0, tip: -20.0 });
    }

    #[test]
    fn a_pile_that_cannot_take_the_values_of_a_zone_is_not_locked_to_it() {
        let mut m = Model::new(TileGrid::default());
        // the zone says only a tip level, which lies over the head of the pile
        let zone = zone(&mut m, DrivingZone { tip_level: Some(-4.0), ..Default::default() });
        let id = pile(&mut m, 0.0, -5.0, -15.0);
        let before = m.get(id).unwrap().clone();
        assert_eq!(m.assign_to_zone(id, zone, true), Err(Refusal::ZeroLength));
        assert_eq!(m.get(id), Some(&before));
        // in the zone without its values it stays so when the lock is refused
        m.assign_to_zone(id, zone, false).unwrap();
        assert_eq!(m.lock_to_zone(id, true), Err(Refusal::ZeroLength));
        assert_eq!(m.piles_of_zone(zone), [(id, false)]);
    }

    #[test]
    fn a_zone_is_a_slab_with_the_class_of_a_spatial_zone() {
        let mut m = Model::new(TileGrid::default());
        let z = zone(&mut m, DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: Some("CPT-01".into()) });
        let e = m.get(z).unwrap();
        assert_eq!(e.class(), "IfcSpatialZone");
        assert!(e.is_zone() && !e.is_pile());
        assert_eq!(e.name, "Zone A");
        // a plain slab is a slab
        let plain = Element { zone: None, ..e.clone() };
        assert_eq!(plain.class(), "IfcSlab");
    }

    #[test]
    fn a_locked_pile_takes_the_zone_values_and_follows_them() {
        let mut m = Model::new(TileGrid::default());
        let z = zone(&mut m, DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: Some("CPT-01".into()) });
        let (a, b, c) = (pile(&mut m, 0.0, -0.93, -18.93), pile(&mut m, 2.0, -0.93, -18.93), pile(&mut m, 4.0, -0.93, -18.93));
        m.assign_to_zone(a, z, true).unwrap();
        m.assign_to_zone(b, z, false).unwrap();
        // c belongs to no zone
        assert_eq!(m.piles_of_zone(z), vec![(a, true), (b, false)]);
        // a took head -0.50, tip -16.00 (15.5 m) and the profile; b and c kept theirs (18 m)
        let va = m.pile_values(a).unwrap();
        assert_eq!((va.levels.head, va.levels.tip), (-0.5, -16.0));
        assert!((va.levels.length() - 15.5).abs() < 1e-9);
        assert_eq!(va.cone_resistance.as_deref(), Some("CPT-01"));
        assert_eq!(va.kind.as_deref(), Some("precast-concrete"));
        for id in [b, c] {
            let v = m.pile_values(id).unwrap();
            assert_eq!((v.levels.head, v.levels.tip, v.cone_resistance), (-0.93, -18.93, None));
        }
        assert_eq!(m.pile_values(b).unwrap().zone, Some(ZoneLink { zone: z, locked: false }));
        assert_eq!(m.pile_values(c).unwrap().zone, None);
        // the zone changes its tip to -14.00: only the locked pile follows
        let changed = m.set_zone_values(z, DrivingZone { driving_level: Some(-0.5), tip_level: Some(-14.0), cone_resistance: Some("CPT-02".into()) }).unwrap();
        assert_eq!(changed, vec![a]);
        let va = m.pile_values(a).unwrap();
        assert_eq!((va.levels.tip, va.cone_resistance.as_deref()), (-14.0, Some("CPT-02")));
        assert_eq!(m.pile_values(b).unwrap().levels.tip, -18.93);
        // x and y stay where they were
        let Shape::Linear(l) = m.get(a).unwrap().shape_in_project(&m.grid) else { unreachable!() };
        assert_eq!((l.start.x, l.start.y, l.end.x, l.end.y), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn the_lock_is_switched_on_and_off_per_pile() {
        let mut m = Model::new(TileGrid::default());
        let z = zone(&mut m, DrivingZone { driving_level: None, tip_level: Some(-16.0), cone_resistance: None });
        let a = pile(&mut m, 0.0, -0.93, -18.93);
        m.assign_to_zone(a, z, false).unwrap();
        assert_eq!(m.pile_values(a).unwrap().levels.tip, -18.93);
        // locking takes the tip only: the zone gives no driving level, so the head stays
        m.lock_to_zone(a, true).unwrap();
        let v = m.pile_values(a).unwrap();
        assert_eq!((v.levels.head, v.levels.tip), (-0.93, -16.0));
        // unlocked, it keeps what it took and no longer follows
        m.lock_to_zone(a, false).unwrap();
        assert!(m.set_zone_values(z, DrivingZone { driving_level: None, tip_level: Some(-12.0), cone_resistance: None }).unwrap().is_empty());
        assert_eq!(m.pile_values(a).unwrap().levels.tip, -16.0);
        // locking again: back to the zone
        m.lock_to_zone(a, true).unwrap();
        assert_eq!(m.pile_values(a).unwrap().levels.tip, -12.0);
        // out of the zone it keeps its values and belongs to none
        m.leave_zone(a).unwrap();
        assert_eq!(m.pile_values(a).unwrap().zone, None);
        assert_eq!(m.lock_to_zone(a, true), Err(Refusal::NotZone));
        assert!(m.piles_of_zone(z).is_empty());
    }

    #[test]
    fn a_zone_that_would_put_a_head_under_a_tip_is_refused() {
        let mut m = Model::new(TileGrid::default());
        let z = zone(&mut m, DrivingZone::default());
        let (a, b) = (pile(&mut m, 0.0, -0.93, -18.93), pile(&mut m, 2.0, -0.93, -18.93));
        m.assign_to_zone(a, z, true).unwrap();
        m.assign_to_zone(b, z, true).unwrap();
        // both given: head over tip is demanded
        assert_eq!(m.set_zone_values(z, DrivingZone { driving_level: Some(-5.0), tip_level: Some(-5.0), cone_resistance: None }), Err(Refusal::ZeroLength));
        // only a tip above one pile's head: that pile is left alone
        let changed = m.set_zone_values(z, DrivingZone { driving_level: None, tip_level: Some(-0.5), cone_resistance: None }).unwrap();
        assert!(changed.is_empty());
        assert_eq!(m.pile_values(a).unwrap().levels.tip, -18.93);
        // not a zone, not a pile
        assert_eq!(m.assign_to_zone(a, b, true), Err(Refusal::NotZone));
        assert_eq!(m.assign_to_zone(z, z, true), Err(Refusal::NotPile));
        assert_eq!(m.set_pile_levels(z, 0.0, -1.0), Err(Refusal::NotPile));
    }

    #[test]
    fn a_pile_and_a_zone_come_back_from_their_definitions() {
        let mut m = Model::new(TileGrid::default());
        let z = zone(&mut m, DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: Some("CPT-01".into()) });
        let a = pile(&mut m, 0.0, -0.93, -18.93);
        let b = pile(&mut m, 2.0, -0.93, -18.93);
        m.assign_to_zone(a, z, true).unwrap();
        m.assign_to_zone(b, z, false).unwrap();
        let mut e = m.get(a).unwrap().clone();
        e.kind_data.pile_mut().number = Some(1);
        e.kind_data.pile_mut().mark = Some("P1".into());
        m.replace(e).unwrap();
        // as a project file keeps them: each element's definition as JSON
        let written: Vec<Element> = [z, a, b].iter().map(|&id| m.get(id).unwrap().clone()).collect();
        let text = serde_json::to_string(&written).unwrap();
        let read: Vec<Element> = serde_json::from_str(&text).unwrap();
        assert_eq!(read, written);
        let mut back = Model::new(TileGrid::default());
        for e in read {
            back.insert(e);
        }
        assert_eq!(back.get(z).unwrap().class(), "IfcSpatialZone");
        assert_eq!(back.get(a).unwrap().class(), "IfcPile");
        assert_eq!(back.piles_of_zone(z), vec![(a, true), (b, false)]);
        assert_eq!(back.pile_values(a), m.pile_values(a));
        assert_eq!(back.get(a).unwrap().pile_mark(), Some("P1"));
        // what a pile without all of this writes is what it wrote before
        let plain = Element::in_project(&m.grid, "Plain", None, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::ZERO, end: DVec3::Z, profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 }));
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("\"pile\"") && !json.contains("\"zone\""));
    }

    #[test]
    fn a_pile_and_a_zone_tell_what_they_are_to_other_programs() {
        let mut m = Model::new(TileGrid::default());
        let z = zone(&mut m, DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: Some("CPT-01".into()) });
        let (a, b) = (pile(&mut m, 0.0, -0.93, -18.93), pile(&mut m, 2.0, -0.93, -18.93));
        m.assign_to_zone(a, z, true).unwrap();
        m.assign_to_zone(b, z, false).unwrap();
        let of = |id| properties(&m, m.get(id).unwrap());
        assert_eq!(of(a), vec![("Pile type", "precast-concrete".to_string()), ("Head level", "-0.500".into()), ("Tip level", "-16.000".into()),
            ("Cone resistance", "CPT-01".into()), ("Driving zone", "Zone A".into()), ("Zone locked", "true".into())]);
        assert_eq!(of(b).last().unwrap(), &("Zone locked", "false".to_string()));
        let zone_props = of(z);
        assert!(zone_props.contains(&("Piles", "2".to_string())) && zone_props.contains(&("Piles locked", "1".to_string())));
        assert!(zone_props.contains(&("Zone type", "Driving zone".to_string())));
    }

    #[test]
    fn a_zone_that_is_gone_leaves_its_piles_without_one() {
        let mut m = Model::new(TileGrid::default());
        let z = zone(&mut m, DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: None });
        let a = pile(&mut m, 0.0, -0.93, -18.93);
        m.assign_to_zone(a, z, true).unwrap();
        m.remove(z);
        let v = m.pile_values(a).unwrap();
        assert_eq!(v.zone, None);
        // it keeps what it had taken: 15.5 m
        assert!((v.levels.length() - 15.5).abs() < 1e-9);
    }
}

#[cfg(test)]
mod nap_tests {
    use super::*;

    #[test]
    fn the_levels_among_properties_are_given_again_against_nap() {
        let props: Vec<(String, String)> = [("Pile type", "steel-tube"), ("Head level", "-0.930"), ("Tip level", "-18.930"), ("Driving level", "+0.000"), ("Piles", "3")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        let nap = nap_properties(&props, 1.25);
        let nap: Vec<(&str, &str)> = nap.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(nap, [("Head level NAP", "+0.320"), ("Tip level NAP", "-17.680"), ("Driving level NAP", "+1.250")]);
    }
}
