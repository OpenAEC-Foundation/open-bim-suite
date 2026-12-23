//! Area reinforcement: nets over a part of a slab or a wall, with an outline, bars and, when
//! asked, a cover of their own.
//!
//! An element carries any number of them, besides the nets that lie all over it (its
//! [`Nets`]). One lies inside those nets as extra bars, or `instead` of them: the nets of the
//! element then stop at its outline, in the faces it has a net in. Areas over each other each
//! have their own bars; none gives way to another.

use super::schedule::{BarKind, BentBar, Net, NetBar, Plate, SHORTEST};
use super::{spans_in, BarLine, Cover, Extra, Footing, Nets};
use crate::element::{Opening, PlanarDef, PlanarForm};
use crate::Refusal;
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// Nets over a part of a slab or a wall (metres).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarArea {
    pub name: String,
    /// Its corners in the element's own frame: of a slab from the first corner of its outline
    /// along its first edge and square to it, so it moves and turns with the slab; of a wall
    /// along it and up from its base.
    pub outline: Vec<DVec2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<Net>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Net>,
    /// A cover of its own on every face, instead of that of the element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<f64>,
    /// How far its first bars are turned from the longest side of the element (degrees).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
    /// How far its bars run on past its outline, to anchor or to lap (metres).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub beyond: f64,
    /// It lies there instead of the nets of the element.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub instead: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl BarArea {
    /// Ø10 every 150 mm below and on top, inside the nets of the element.
    pub fn new(name: impl Into<String>, outline: Vec<DVec2>) -> Self {
        let net = Some(Net { diameter: 0.01, spacing: 0.15 });
        Self { name: name.into(), outline, bottom: net, top: net, cover: None, turn: 0.0, beyond: 0.0, instead: false }
    }

    /// Its surface (square metres).
    pub fn surface(&self) -> f64 {
        let n = self.outline.len();
        (0..n).map(|i| self.outline[i].perp_dot(self.outline[(i + 1) % n])).sum::<f64>().abs() / 2.0
    }

    /// Whether `p` (in the element's own frame) lies in it.
    pub fn holds(&self, p: DVec2) -> bool {
        self.outline.len() > 2 && crate::predicates::point_in_ring(p, &self.outline) != crate::predicates::Inside::Outside
    }

    /// Its outline where its element lies: in plan, or along and up a wall.
    pub fn placed(&self, form: &PlanarForm) -> Vec<DVec2> {
        let Some(frame) = Frame::of(form) else { return self.outline.clone() };
        self.outline.iter().map(|p| frame.out(*p)).collect()
    }
}

/// The frame of a slab what is drawn in it is given in: from its first corner, along its first
/// edge. A wall's is its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    origin: DVec2,
    x: DVec2,
}

impl Frame {
    pub fn of(form: &PlanarForm) -> Option<Self> {
        let PlanarForm::Slab { outline, .. } = form else { return None };
        let (a, b) = (*outline.first()?, *outline.get(1)?);
        Some(Self { origin: a, x: (b - a).try_normalize()? })
    }

    /// A point of the frame in plan.
    pub fn out(&self, p: DVec2) -> DVec2 {
        self.origin + self.x * p.x + self.x.perp() * p.y
    }

    /// A point in plan in the frame.
    pub fn own(&self, p: DVec2) -> DVec2 {
        DVec2::new((p - self.origin).dot(self.x), (p - self.origin).dot(self.x.perp()))
    }
}

/// What is drawn in a slab, given in the frame of `before`, in that of `after`, each point
/// brought to its new place by `map`.
pub fn carried(areas: &mut [BarArea], extras: &mut [Extra], before: &PlanarForm, after: &PlanarForm, map: impl Fn(DVec2) -> DVec2) {
    let (Some(from), Some(to)) = (Frame::of(before), Frame::of(after)) else { return };
    let carry = |p: &mut DVec2| *p = to.own(map(from.out(*p)));
    areas.iter_mut().for_each(|area| area.outline.iter_mut().for_each(carry));
    for extra in extras {
        if let Extra::Line { a, b, .. } = extra {
            [a, b].into_iter().for_each(carry);
        }
    }
}

/// Whether two slabs have the same outline but for where they lie: what is drawn in one lies
/// the same in the other.
pub fn same_outline(before: &PlanarForm, after: &PlanarForm) -> bool {
    let (PlanarForm::Slab { outline: a, .. }, PlanarForm::Slab { outline: b, .. }) = (before, after) else { return true };
    let (Some(from), Some(to)) = (Frame::of(before), Frame::of(after)) else { return true };
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| from.own(*p).distance(to.own(*q)) < 1e-6)
}

/// All the reinforcement of a slab or a wall: the nets all over it, its areas and what is
/// drawn besides.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateBars<'a> {
    pub nets: Option<Nets>,
    pub areas: &'a [BarArea],
    pub extras: &'a [Extra],
    /// The cover of the element.
    pub cover: Cover,
}

impl PlateBars<'_> {
    /// Every bar: those of [`Nets::laid`], then those of each area. An area that no longer lies
    /// in the element has none. Refused as [`Nets::laid`], and when an area has a size that is
    /// not positive or does not fit in the thickness.
    pub fn laid(&self, def: &PlanarDef, openings: &[Opening]) -> Result<Vec<NetBar>, Refusal> {
        let plate = Nets::plate(def, openings)?;
        let placed: Vec<Vec<DVec2>> = self.areas.iter().map(|a| a.placed(&def.form)).collect();
        let mut bars = match &self.nets {
            Some(nets) => {
                let cuts: Vec<(bool, &[DVec2])> = self
                    .areas
                    .iter()
                    .zip(&placed)
                    .filter(|(a, _)| a.instead)
                    .flat_map(|(a, ring)| [(false, a.bottom), (true, a.top)].into_iter().filter(|(_, net)| net.is_some()).map(move |(top, _)| (top, ring.as_slice())))
                    .collect();
                nets.laid_round(def, openings, self.extras, &self.cover, &cuts)?
            }
            None => Vec::new(),
        };
        for (k, (area, ring)) in self.areas.iter().zip(&placed).enumerate() {
            bars.extend(self.of_area(k, area, ring, &plate)?);
        }
        Ok(bars)
    }

    /// The bars of area `k`, which lies over `ring`.
    fn of_area(&self, k: usize, area: &BarArea, ring: &[DVec2], plate: &Plate) -> Result<Vec<NetBar>, Refusal> {
        let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
        let cover = area.cover.map_or_else(|| self.nets.map_or_else(|| self.cover.clone(), |n| n.covers(&self.cover)), Cover::even);
        let nets = [(false, area.bottom), (true, area.top)];
        if !cover.is_positive() || !(area.beyond.is_finite() && area.beyond >= 0.0) || !area.turn.is_finite() || nets.iter().flat_map(|n| n.1).any(|n| !positive(n.diameter) || !positive(n.spacing)) {
            return Err(Refusal::NotPositive);
        }
        if ring.len() < 3 {
            return Err(Refusal::Degenerate);
        }
        // how far inside each face its bars start: the cover, and the net of the element where
        // that lies there too
        let start = |top: bool| {
            let own = if top { cover.top } else { cover.bottom };
            let under = self.nets.map(|n| (n.covers(&self.cover), if top { n.top } else { Some(n.bottom) }));
            match under {
                Some((c, Some(net))) if !area.instead || nets[usize::from(top)].1.is_none() => own.max(if top { c.top } else { c.bottom } + 2.0 * net.diameter),
                _ => own,
            }
        };
        let taken: f64 = nets.iter().map(|(top, net)| start(*top) + net.map_or(0.0, |n| 2.0 * n.diameter)).sum();
        if taken > plate.thickness + 1e-9 {
            return Err(Refusal::BarsDoNotFit);
        }
        let along = DVec2::from_angle(area.turn.to_radians()).rotate(plate.along()?);
        let rings = plate.rings();
        let mut bars = Vec::new();
        for (top, net) in nets {
            let Some(net) = net else { continue };
            for cross in [false, true] {
                let (u, v) = if cross { (along.perp(), along) } else { (along, along.perp()) };
                let reach = |ring: &[DVec2]| ring.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.dot(v)), hi.max(p.dot(v))));
                // spread over the area, inside the cover of the sides of the element
                let (own, all) = (reach(ring), reach(&plate.outline));
                let lo = own.0.max(all.0 + plate.cover_beside(&cover, v, all.0)) + net.diameter / 2.0;
                let hi = own.1.min(all.1 - plate.cover_beside(&cover, v, all.1)) - net.diameter / 2.0;
                if hi - lo < 0.0 {
                    continue;
                }
                let count = ((hi - lo) / net.spacing + 1e-9).floor() as usize + 1;
                let first = lo + (hi - lo - (count - 1) as f64 * net.spacing) / 2.0;
                let inside = start(top) + net.diameter * if cross { 1.5 } else { 0.5 };
                let depth = if top { inside } else { plate.thickness - inside };
                for i in 0..count {
                    let at = first + i as f64 * net.spacing;
                    // where it lies in the area, run on past its outline
                    let mut own: Vec<(f64, f64)> = Vec::new();
                    for (from, to) in spans_in(&[ring], v * at, u) {
                        let (from, to) = (from - area.beyond, to + area.beyond);
                        match own.last_mut().filter(|last| last.1 >= from) {
                            Some(last) => last.1 = to,
                            None => own.push((from, to)),
                        }
                    }
                    for (from, to) in plate.room(&rings, &cover, v * at, u) {
                        for (a, b) in &own {
                            let (from, to) = (from.max(*a), to.min(*b));
                            if to - from >= SHORTEST {
                                bars.push(NetBar { top, cross, a: u * from + v * at, b: u * to + v * at, depth, diameter: net.diameter, extra: None, area: Some(k), drop: 0.0, cage: None });
                            }
                        }
                    }
                }
            }
        }
        Ok(bars)
    }

    /// The bars as round rods in the element's own frame: see [`Nets::solids`].
    pub fn solids(&self, def: &PlanarDef, openings: &[Opening]) -> Result<Vec<(BarKind, crate::Solid)>, Refusal> {
        super::schedule::rods(&self.laid(def, openings)?, def)
    }

    /// The centre lines of the bars: see [`Nets::lines`].
    pub fn lines(&self, def: &PlanarDef, openings: &[Opening]) -> Result<Vec<BarLine>, Refusal> {
        Ok(super::schedule::centre_lines(&self.laid(def, openings)?, def))
    }

    /// The starters and head hairpins of a wall: see [`Nets::bent`].
    pub fn bent(&self, def: &PlanarDef, openings: &[Opening], footing: Option<&Footing>) -> Result<Vec<BentBar>, Refusal> {
        self.nets.map_or(Ok(Vec::new()), |n| n.bent(def, openings, self.extras, footing, &self.cover))
    }

    /// The centre lines of those: see [`Nets::bent_lines`].
    pub fn bent_lines(&self, def: &PlanarDef, openings: &[Opening], footing: Option<&Footing>) -> Result<Vec<BarLine>, Refusal> {
        self.nets.map_or(Ok(Vec::new()), |n| n.bent_lines(def, openings, self.extras, footing, &self.cover))
    }

    /// As round rods: see [`Nets::bent_solids`].
    pub fn bent_solids(&self, def: &PlanarDef, openings: &[Opening], footing: Option<&Footing>) -> Result<Vec<(BarKind, crate::Solid)>, Refusal> {
        self.nets.map_or(Ok(Vec::new()), |n| n.bent_solids(def, openings, self.extras, footing, &self.cover))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn slab(outline: Vec<DVec2>, holes: Vec<Vec<DVec2>>) -> PlanarDef {
        PlanarDef { form: PlanarForm::Slab { outline, holes, top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }
    }

    /// 8 × 5, its first corner at (1, 1).
    fn floor() -> PlanarDef {
        slab(vec![p(1.0, 1.0), p(9.0, 1.0), p(9.0, 6.0), p(1.0, 6.0)], Vec::new())
    }

    fn rectangle(a: DVec2, b: DVec2) -> Vec<DVec2> {
        vec![a, p(b.x, a.y), b, p(a.x, b.y)]
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn an_area_lies_over_its_outline_inside_the_nets_and_moves_with_its_slab() {
        let area = [BarArea::new("Area 1", rectangle(p(2.0, 1.0), p(5.0, 3.0)))];
        let all = PlateBars { nets: Some(Nets::default()), areas: &area, extras: &[], cover: Cover::default() };
        let bars = all.laid(&floor(), &[]).unwrap();
        // the nets of the slab stay as they were
        let base = Nets::default().laid(&floor(), &[], &[], &Cover::default()).unwrap();
        assert_eq!(bars[..base.len()], base[..]);
        let own = &bars[base.len()..];
        assert!(own.iter().all(|b| b.area == Some(0)));
        // 3 × 2 in the frame of the slab: along x from 3 to 6, 14 bars in the 1.99 across
        let along: Vec<_> = own.iter().filter(|b| b.top && !b.cross).collect();
        assert_eq!(along.len(), 14);
        assert!(along.iter().all(|b| near(b.a.x.min(b.b.x), 3.0) && near(b.a.x.max(b.b.x), 6.0) && b.a.y > 2.0 && b.a.y < 4.0));
        // under the cover of 30 and the top net of 2 × 8
        assert!(near(along[0].depth, 0.03 + 0.016 + 0.005));
        assert!(near(area[0].surface(), 6.0) && area[0].holds(p(3.0, 2.0)) && !area[0].holds(p(1.0, 2.0)));
        // turned a quarter and moved, the slab has the same bars there
        let turned = slab(vec![p(0.0, 0.0), p(0.0, 8.0), p(-5.0, 8.0), p(-5.0, 0.0)], Vec::new());
        let moved = all.laid(&turned, &[]).unwrap();
        assert_eq!(moved.len(), bars.len());
        assert!(moved.iter().filter(|b| b.area == Some(0) && b.top && !b.cross).all(|b| near(b.a.y.min(b.b.y), 2.0) && near(b.a.y.max(b.b.y), 5.0)));
        // rods for each bar
        assert_eq!(all.solids(&floor(), &[]).unwrap().len(), bars.len());
    }

    #[test]
    fn an_area_instead_of_the_nets_takes_their_place_in_the_faces_it_has_bars_in() {
        let mut area = BarArea::new("Area 1", rectangle(p(2.0, 1.0), p(5.0, 3.0)));
        (area.instead, area.top) = (true, None);
        area.beyond = 0.5;
        let areas = [area];
        let all = PlateBars { nets: Some(Nets::default()), areas: &areas, extras: &[], cover: Cover::default() };
        let bars = all.laid(&floor(), &[]).unwrap();
        // no bar of the bottom net lies in it, the top net runs on
        let crosses = |b: &NetBar| { let m = (b.a + b.b) / 2.0; b.a.y > 2.0 && b.a.y < 4.0 && !b.cross && (b.a.x.min(b.b.x) < 4.0 && b.a.x.max(b.b.x) > 5.0 || m.x > 3.0 && m.x < 6.0) };
        assert!(!bars.iter().any(|b| b.area.is_none() && !b.top && crosses(b)));
        assert!(bars.iter().any(|b| b.area.is_none() && b.top && crosses(b)));
        // the cut bars stop at its outline, its own run half a metre on: they lap there
        assert!(bars.iter().any(|b| b.area.is_none() && !b.top && near(b.a.x.max(b.b.x), 3.0)));
        let own: Vec<_> = bars.iter().filter(|b| b.area == Some(0) && !b.cross).collect();
        assert!(own.iter().all(|b| near(b.a.x.min(b.b.x), 2.5) && near(b.a.x.max(b.b.x), 6.5)));
        // at the cover of the slab
        assert!(near(own[0].depth, 0.25 - 0.03 - 0.005));
        // the same rows a schedule lists, apart from those of the nets
        let rows = super::super::net_rows(&bars);
        assert!(rows.iter().any(|r| r.area == Some(0) && r.kind == BarKind::NetBottom && near(r.length, 4.0) && r.count == own.len() as u32));
    }

    #[test]
    fn an_area_over_the_edge_keeps_the_cover_and_goes_round_an_opening() {
        let hole = rectangle(p(3.0, 3.0), p(4.0, 4.0));
        let mut area = BarArea::new("Edge", rectangle(p(-1.0, -1.0), p(4.0, 4.0)));
        area.bottom = None;
        let areas = [area.clone()];
        // alone in the slab: no nets beside it
        let mut cover = Cover::default();
        cover.set(super::super::CoverFace::Side(3), 0.06);
        let alone = PlateBars { nets: None, areas: &areas, extras: &[], cover: cover.clone() };
        let bars = alone.laid(&slab(vec![p(1.0, 1.0), p(9.0, 1.0), p(9.0, 6.0), p(1.0, 6.0)], vec![hole]), &[]).unwrap();
        assert!(!bars.is_empty() && bars.iter().all(|b| b.top));
        let along: Vec<_> = bars.iter().filter(|b| !b.cross).collect();
        // from 60 inside the left side to its outline, and clear of the opening
        assert!(along.iter().all(|b| b.a.x.min(b.b.x) >= 1.06 - 1e-9 && b.a.x.max(b.b.x) <= 5.0 + 1e-9));
        assert!(along.iter().filter(|b| b.a.y > 3.0 && b.a.y < 4.0).all(|b| b.a.x.max(b.b.x) <= 2.97 + 1e-9 || b.a.x.min(b.b.x) >= 4.03 - 1e-9));
        assert!(near(along[0].depth, 0.035));
        // a cover of its own goes before that of the slab
        let own = [BarArea { cover: Some(0.05), ..area.clone() }];
        let bars = PlateBars { nets: None, areas: &own, extras: &[], cover }.laid(&floor(), &[]).unwrap();
        assert!(near(bars[0].depth, 0.055));
        // outside the slab it has no bars and leaves the rest alone; what does not fit is refused
        let away = [BarArea { outline: rectangle(p(20.0, 20.0), p(22.0, 22.0)), ..area.clone() }];
        let with = |areas: &[BarArea]| PlateBars { nets: Some(Nets::default()), areas, extras: &[], cover: Cover::default() }.laid(&floor(), &[]);
        assert_eq!(with(&away), Nets::default().laid(&floor(), &[], &[], &Cover::default()));
        assert_eq!(with(&[BarArea { top: Some(Net { diameter: 0.08, spacing: 0.1 }), ..area.clone() }]), Err(Refusal::BarsDoNotFit));
        assert_eq!(with(&[BarArea { top: Some(Net { diameter: 0.01, spacing: 0.0 }), ..area }]), Err(Refusal::NotPositive));
    }

    #[test]
    fn what_is_drawn_stays_in_place_when_the_outline_changes_and_an_earlier_file_has_none() {
        let before = floor();
        // the first corner is pulled out: the area lies where it lay
        let after = slab(vec![p(0.0, 0.0), p(9.0, 1.0), p(9.0, 6.0), p(1.0, 6.0)], Vec::new());
        assert!(!same_outline(&before.form, &after.form) && same_outline(&before.form, &before.form));
        let mut areas = vec![BarArea::new("Area 1", rectangle(p(2.0, 1.0), p(5.0, 3.0)))];
        let was = areas[0].placed(&before.form);
        carried(&mut areas, &mut [], &before.form, &after.form, |q| q);
        assert!(areas[0].placed(&after.form).iter().zip(&was).all(|(a, b)| a.distance(*b) < 1e-9));
        // read back as written, the usual left out
        let text = serde_json::to_string(&areas[0]).unwrap();
        assert!(!text.contains("instead") && !text.contains("cover") && !text.contains("turn"));
        assert_eq!(serde_json::from_str::<BarArea>(&text).unwrap(), areas[0]);
    }
}
