//! The cages of a precast wall with openings, as a façade panel is reinforced: a cage as that of
//! a beam in the strip under the openings and in the one over them, a cage as that of a column in
//! every pier beside them, and hairpins that close its edges. All of it follows the wall and its
//! openings. Editable detailing defaults, not a checked design.

use super::{schedule::Plate, schedule::SHORTEST, Cover, NetBar};
use crate::Refusal;
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// Bars lie no further apart than this along the sides of a cage (metres).
const SIDE: f64 = 0.225;
/// The hairpins at the end of a strip.
const END_PINS: usize = 3;

/// A tie of a diameter, every spacing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ties {
    pub diameter: f64,
    pub spacing: f64,
}

/// The bars of a pier, two of each at a place, one at each face: those beside an opening or an
/// end of the wall, and those between them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PierBars {
    pub edge: f64,
    pub middle: f64,
}

/// See the [module](self). Every size in metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cages {
    /// A strip's bars: along its foot (`rows` of two), along its top, and at its sides.
    pub bottom: f64,
    pub rows: u32,
    pub top: f64,
    pub side: f64,
    /// The stirrups of the strip under the openings and of the one over them.
    pub lower: Ties,
    pub upper: Ties,
    /// The piers at the ends of the wall, and those between two openings.
    pub end: PierBars,
    pub pier: PierBars,
    /// How far apart the bars of a pier lie at most.
    pub apart: f64,
    pub ties: Ties,
    /// The hairpins round the edges, and how long their legs are.
    pub pins: Ties,
    pub leg: f64,
}

impl Default for Cages {
    /// As a loadbearing façade panel 200 thick with a row of windows commonly has them.
    fn default() -> Self {
        Self {
            bottom: 0.02,
            rows: 2,
            top: 0.016,
            side: 0.008,
            lower: Ties { diameter: 0.008, spacing: 0.15 },
            upper: Ties { diameter: 0.008, spacing: 0.2 },
            end: PierBars { edge: 0.02, middle: 0.016 },
            pier: PierBars { edge: 0.016, middle: 0.012 },
            apart: 0.25,
            ties: Ties { diameter: 0.006, spacing: 0.2 },
            pins: Ties { diameter: 0.008, spacing: 0.15 },
            leg: 0.4,
        }
    }
}

/// What a bar is in the cages of a wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CagePart {
    /// Along a strip, and up through a pier.
    Lying,
    Standing,
    /// A stirrup of the strip under the openings, of the one over them, and a tie of a pier.
    Lower,
    Upper,
    Tie,
    Pin,
}

impl CagePart {
    pub fn is_stirrup(self) -> bool {
        matches!(self, Self::Lower | Self::Upper | Self::Tie)
    }
}

macro_rules! sizes {
    ($($name:ident $nl:literal $en:literal $unit:literal $($path:ident).+;)*) => {
        /// A size of [`Cages`] to type: millimetres, a count for the rows.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum CageSize { $($name),* }

        impl CageSize {
            pub const ALL: &'static [CageSize] = &[$(CageSize::$name),*];

            /// Its name in Dutch and in English, with its unit.
            pub fn names(self) -> (&'static str, &'static str) {
                match self { $(Self::$name => (concat!($nl, $unit), concat!($en, $unit))),* }
            }

            #[allow(unreachable_patterns)]
            pub fn of(self, c: &Cages) -> f64 {
                match self {
                    Self::Rows => f64::from(c.rows),
                    $(Self::$name => c.$($path).+ as f64 * 1000.0),*
                }
            }

            /// `c` with this size `v`; `None` for one that cannot be. No bars: 0.
            #[allow(unreachable_patterns)]
            pub fn with(self, mut c: Cages, v: f64) -> Option<Cages> {
                let none = matches!(self, Self::Top | Self::Side | Self::EndMiddle | Self::PierMiddle | Self::Pin);
                if !v.is_finite() || v < 0.0 || v == 0.0 && !none {
                    return None;
                }
                match self {
                    Self::Rows if (1.0..=3.0).contains(&v) => c.rows = v.round() as u32,
                    Self::Rows => return None,
                    $(Self::$name => c.$($path).+ = (v / 1000.0) as _),*
                }
                Some(c)
            }
        }
    };
}

sizes! {
    Bottom "Strook onder Ø" "Strip bottom Ø" " (mm)" bottom;
    Rows "Lagen van twee onder" "Rows of two below" "" rows;
    Top "Strook boven Ø" "Strip top Ø" " (mm)" top;
    Side "Flank Ø" "Side bars Ø" " (mm)" side;
    Lower "Beugel onder ramen Ø" "Stirrup under openings Ø" " (mm)" lower.diameter;
    LowerSpacing "Beugel onder ramen h.o.h." "Stirrup under openings spacing" " (mm)" lower.spacing;
    Upper "Beugel boven ramen Ø" "Stirrup over openings Ø" " (mm)" upper.diameter;
    UpperSpacing "Beugel boven ramen h.o.h." "Stirrup over openings spacing" " (mm)" upper.spacing;
    EndEdge "Eindpenant rand Ø" "End pier edge Ø" " (mm)" end.edge;
    EndMiddle "Eindpenant midden Ø" "End pier middle Ø" " (mm)" end.middle;
    PierEdge "Penant rand Ø" "Pier edge Ø" " (mm)" pier.edge;
    PierMiddle "Penant midden Ø" "Pier middle Ø" " (mm)" pier.middle;
    Apart "Penantstaven h.o.h. max." "Pier bars spacing at most" " (mm)" apart;
    Tie "Penantbeugel Ø" "Pier tie Ø" " (mm)" ties.diameter;
    TieSpacing "Penantbeugel h.o.h." "Pier tie spacing" " (mm)" ties.spacing;
    Pin "Haarspeld Ø" "Hairpin Ø" " (mm)" pins.diameter;
    PinSpacing "Haarspeld h.o.h." "Hairpin spacing" " (mm)" pins.spacing;
    Leg "Haarspeld beenlengte" "Hairpin leg" " (mm)" leg;
}

/// What is left of `from`..`to` beside `taken`, no piece shorter than [`SHORTEST`].
fn left(from: f64, to: f64, taken: &mut [(f64, f64)]) -> Vec<(f64, f64)> {
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut at = from;
    let mut pieces = Vec::new();
    for (a, b) in taken.iter() {
        pieces.push((at, a.min(to)));
        at = at.max(*b);
    }
    pieces.push((at, to));
    pieces.retain(|(a, b)| b - a >= SHORTEST);
    pieces
}

/// The places of bars `spacing` apart or less in `from`..`to`, one at each end.
fn spread(from: f64, to: f64, spacing: f64) -> Vec<f64> {
    let n = ((to - from) / spacing - 1e-6).ceil().max(1.0) as usize;
    (0..=n).map(|k| from + (to - from) * k as f64 / n as f64).collect()
}

/// The places of ties every `spacing` in the middle of `from`..`to`.
fn ties(from: f64, to: f64, spacing: f64) -> Vec<f64> {
    let n = ((to - from) / spacing + 1e-9).floor().max(0.0) as usize;
    let first = (from + to - n as f64 * spacing) / 2.0;
    (0..=n).map(|k| first + k as f64 * spacing).collect()
}

impl Cages {
    /// The bars of the cages in the wall `plate` with its holes (each a rectangle from its foot to
    /// its head), inside `cover`: that of each face and each side of the wall, and round a hole
    /// that of the sides. None for a wall without holes.
    /// Refused when a size is not positive or the bars do not fit in the thickness.
    pub(super) fn bars(&self, plate: &Plate, cover: &Cover) -> Result<Vec<NetBar>, Refusal> {
        let (DVec2 { x: length, y: height }, thickness) = (plate.outline[2], plate.thickness);
        let sizes = CageSize::ALL.iter().any(|s| s.with(*self, s.of(self)).is_none());
        if sizes || !cover.is_positive() {
            return Err(Refusal::NotPositive);
        }
        // the cover at a place along the wall and at a height: its foot, end, head and start are
        // the sides 0 to 3; elsewhere it is the edge of a hole
        let [foot_cover, end_cover, head_cover, start_cover] = [0, 1, 2, 3].map(|k| cover.at_side(k));
        let beside = |x: f64| if x < 1e-6 { start_cover } else if x > length - 1e-6 { end_cover } else { cover.side };
        let level = |y: f64| if y < 1e-6 { foot_cover } else if y > height - 1e-6 { head_cover } else { cover.side };
        // from the cover of a face in: the stirrups, the bars along, the ties of the piers, the bars up
        let stirrup = self.lower.diameter.max(self.upper.diameter);
        let lying = self.bottom.max(self.top).max(self.side);
        let standing = self.end.edge.max(self.end.middle).max(self.pier.edge).max(self.pier.middle);
        let tied = stirrup + lying;
        if cover.top + cover.bottom + 2.0 * (tied + self.ties.diameter + standing) > thickness + 1e-9 {
            return Err(Refusal::BarsDoNotFit);
        }
        // the holes that lie in the wall, and the line under them and over them
        let holes: Vec<(DVec2, DVec2)> = plate.holes.iter().map(|h| (h[0], h[2])).map(|(a, b)| (a.max(DVec2::ZERO), b.min(DVec2::new(length, height)))).filter(|(a, b)| b.x - a.x > 1e-6 && b.y - a.y > 1e-6).collect();
        let foot = holes.iter().map(|h| h.0.y).filter(|y| *y >= SHORTEST).fold(f64::INFINITY, f64::min);
        let head = holes.iter().map(|h| h.1.y).fold(0.0, f64::max);
        let foot = if foot.is_finite() { foot } else { 0.0 };
        let mut bars = Vec::new();
        // (a depth is counted from the cover of a face)
        let mut pair = |part: CagePart, a: DVec2, b: DVec2, depth: f64, diameter: f64| {
            for depth in [cover.top + depth, thickness - cover.bottom - depth] {
                bars.push(NetBar { top: false, cross: part == CagePart::Standing, a, b, depth, diameter, extra: None, area: None, drop: 0.0, cage: Some(part) });
            }
        };
        let mut closed = Vec::new();
        let mut ring = |part: CagePart, a: DVec2, b: DVec2, depth: f64, diameter: f64| {
            closed.push(NetBar { top: false, cross: (b.x - a.x).abs() < 1e-9, a, b, depth: cover.top + depth, diameter, extra: None, area: None, drop: thickness - cover.top - cover.bottom - 2.0 * depth, cage: Some(part) });
        };
        // the two strips, each broken where a hole reaches into it
        for (part, lo, hi, s) in [(CagePart::Lower, 0.0, foot, self.lower), (CagePart::Upper, head, height, self.upper)] {
            let (low, high) = (level(lo), level(hi));
            let (y0, y1) = (lo + low + s.diameter, hi - high - s.diameter);
            if y1 - y0 < SHORTEST / 2.0 {
                continue;
            }
            let mut taken: Vec<(f64, f64)> = holes.iter().filter(|h| h.0.y < hi - 1e-6 && h.1.y > lo + 1e-6).map(|h| (h.0.x, h.1.x)).collect();
            for (x0, x1) in left(0.0, length, &mut taken) {
                let (a, b) = (x0 + beside(x0), x1 - beside(x1));
                if b - a < SHORTEST {
                    continue;
                }
                let mut lie = |y: f64, d: f64| pair(CagePart::Lying, DVec2::new(a, y), DVec2::new(b, y), s.diameter + d / 2.0, d);
                let step = self.bottom + self.bottom.max(0.025);
                let rows = (0..self.rows).map(|k| y0 + self.bottom / 2.0 + f64::from(k) * step).filter(|y| *y < y1 - self.top).collect::<Vec<_>>();
                rows.iter().for_each(|y| lie(*y, self.bottom));
                let under = rows.last().copied().unwrap_or(y0);
                let over = y1 - self.top / 2.0;
                if self.top > 0.0 {
                    lie(over, self.top);
                }
                if self.side > 0.0 && over - under > SIDE {
                    let sides = spread(under, over, SIDE);
                    sides[1..sides.len() - 1].iter().for_each(|y| lie(*y, self.side));
                }
                for x in ties(a + s.diameter / 2.0, b - s.diameter / 2.0, s.spacing) {
                    ring(part, DVec2::new(x, lo + low + s.diameter / 2.0), DVec2::new(x, hi - high - s.diameter / 2.0), s.diameter / 2.0, s.diameter);
                }
                // the ends of the wall: hairpins from its corner on
                if self.pins.diameter > 0.0 {
                    let depth = s.diameter + self.pins.diameter / 2.0;
                    for (end, way) in [(x0, 1.0), (x1, -1.0)] {
                        if (end - if way > 0.0 { 0.0 } else { length }).abs() > 1e-6 {
                            continue;
                        }
                        for k in 0..END_PINS {
                            let up = if part == CagePart::Lower { low } else { high } + s.diameter + self.bottom + (k as f64 + 0.5) * self.pins.spacing;
                            let y = if part == CagePart::Lower { lo + up } else { hi - up };
                            if y <= y0 || y >= y1 {
                                continue;
                            }
                            let from = end + way * (beside(end) + self.pins.diameter / 2.0);
                            ring(CagePart::Pin, DVec2::new(from, y), DVec2::new(from + way * self.leg.min(b - a), y), depth, self.pins.diameter);
                        }
                    }
                }
            }
        }
        // the piers: what no hole takes of the length
        let mut taken: Vec<(f64, f64)> = holes.iter().map(|h| (h.0.x, h.1.x)).collect();
        for (x0, x1) in left(0.0, length, &mut taken) {
            let last = x0 < 1e-6 || x1 > length - 1e-6;
            let of = if last { self.end } else { self.pier };
            let t = self.ties;
            let (left_cover, right_cover) = (beside(x0), beside(x1));
            let (a, b) = (x0 + left_cover + t.diameter + of.edge / 2.0, x1 - right_cover - t.diameter - of.edge / 2.0);
            if b - a < of.edge {
                continue;
            }
            let mut stand = |x: f64, d: f64| pair(CagePart::Standing, DVec2::new(x, foot_cover), DVec2::new(x, height - head_cover), tied + t.diameter + d / 2.0, d);
            let at = spread(a, b, self.apart);
            stand(at[0], of.edge);
            stand(at[at.len() - 1], of.edge);
            if of.middle > 0.0 {
                at[1..at.len() - 1].iter().for_each(|x| stand(*x, of.middle));
            }
            if head - foot > t.spacing {
                for y in ties(foot + t.diameter, head - t.diameter, t.spacing) {
                    ring(CagePart::Tie, DVec2::new(x0 + left_cover + t.diameter / 2.0, y), DVec2::new(x1 - right_cover - t.diameter / 2.0, y), tied + t.diameter / 2.0, t.diameter);
                }
            }
            // its foot and its head: hairpins across the edges of the wall
            let p = self.pins;
            if p.diameter > 0.0 {
                let (from, to) = (x0 + left_cover + p.diameter / 2.0, x1 - right_cover - p.diameter / 2.0);
                let n = ((to - from) / p.spacing).round().max(1.0) as usize;
                let depth = stirrup + p.diameter / 2.0;
                for k in 0..=n {
                    let x = from + (to - from) * k as f64 / n as f64;
                    for (edge, way) in [(0.0, 1.0), (height, -1.0)] {
                        let y = edge + way * (level(edge) + stirrup + p.diameter / 2.0);
                        ring(CagePart::Pin, DVec2::new(x, y), DVec2::new(x, y + way * self.leg.min(height / 2.0)), depth, p.diameter);
                    }
                }
            }
        }
        bars.extend(closed);
        // none of it in a hole that differs from the others: a bar stops the cover before it
        let rings: Vec<Vec<DVec2>> = holes.iter().map(|(a, b)| vec![*a, DVec2::new(b.x, a.y), *b, DVec2::new(a.x, b.y)]).collect();
        let rows: Vec<&[DVec2]> = std::iter::once(plate.outline.as_slice()).chain(rings.iter().map(Vec::as_slice)).collect();
        let mut kept = Vec::with_capacity(bars.len());
        for bar in bars {
            let u = (bar.b - bar.a).normalize_or_zero();
            let run = bar.a.distance(bar.b);
            for (from, to) in plate.room(&rows, cover, bar.a, u) {
                let (from, to) = (from.max(0.0), to.min(run));
                if to - from >= SHORTEST {
                    kept.push(NetBar { a: bar.a + u * from, b: bar.a + u * to, ..bar });
                }
            }
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{Opening, PlanarDef, PlanarForm};
    use crate::reinforcement::{net_rows, BarKind, BarShape, Nets};

    /// A panel 7176 × 3280 × 200 with four windows 1107 × 1259 at 955, piers of 686 between.
    fn panel() -> (PlanarDef, Vec<Opening>) {
        let def = PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(8.176, 2.0), base: 3.0, height: 3.28 }, thickness: 0.2, build_up: None, openings: Vec::new() };
        (def, (0..4).map(|k| Opening { along: 0.345 + 1.793 * f64::from(k), sill: 0.955, width: 1.107, height: 1.259, framing: None }).collect())
    }

    fn of(part: CagePart, bars: &[NetBar]) -> Vec<NetBar> {
        bars.iter().filter(|b| b.cage == Some(part)).copied().collect()
    }

    #[test]
    fn the_cages_keep_the_cover_of_each_face_and_side() {
        let (def, openings) = panel();
        let nets = Nets { cages: Some(Cages::default()), ..Default::default() };
        // the right face, the left face, the foot, and the other sides
        let mut cover = Cover { top: 0.03, bottom: 0.04, side: 0.03, ..Cover::default() };
        cover.set(super::super::CoverFace::Side(0), 0.05);
        let bars = nets.laid(&def, &openings, &[], &cover).unwrap();
        assert!(!bars.is_empty());
        for b in &bars {
            let half = b.diameter / 2.0;
            assert!(b.depth - half >= 0.03 - 1e-9 && b.depth + b.drop + half <= 0.2 - 0.04 + 1e-9, "{b:?}");
            assert!(b.a.y.min(b.b.y) >= 0.05 - 1e-9 && b.a.y.max(b.b.y) <= 3.28 - 0.03 + 1e-9, "{b:?}");
        }
        // the ties lie at the cover itself
        let nearest = bars.iter().map(|b| b.depth - b.diameter / 2.0).fold(f64::INFINITY, f64::min);
        let farthest = bars.iter().map(|b| b.depth + b.drop + b.diameter / 2.0).fold(0.0, f64::max);
        assert!((nearest - 0.03).abs() < 1e-9 && (farthest - 0.16).abs() < 1e-9, "{nearest} {farthest}");
    }

    #[test]
    fn a_panel_with_windows_gets_cages_round_them() {
        let (def, openings) = panel();
        let nets = Nets { cages: Some(Cages::default()), ..Default::default() };
        let bars = nets.laid(&def, &openings, &[], &Cover::default()).unwrap();
        assert!(bars.iter().all(|b| b.cage.is_some()), "the cages take the place of the nets");
        // under the windows 4Ø20, 2Ø16 and three rows of 2Ø8; over them 4Ø20, 2Ø16 and four rows
        let lying = of(CagePart::Lying, &bars);
        let count = |d: f64| lying.iter().filter(|b| b.diameter == d).count();
        assert_eq!((count(0.02), count(0.016), count(0.008)), (8, 4, 14));
        assert!(lying.iter().all(|b| (b.length() - 7.116).abs() < 1e-9));
        // the end piers 4Ø20 and 2Ø16, the three between 4Ø16 and 4Ø12
        let standing = of(CagePart::Standing, &bars);
        let count = |d: f64| standing.iter().filter(|b| b.diameter == d).count();
        assert_eq!((count(0.02), count(0.016), count(0.012)), (8, 4 + 12, 12));
        assert!(standing.iter().all(|b| (b.length() - 3.22).abs() < 1e-9));
        // the stirrups under and over the windows, and the ties of five piers
        assert_eq!((of(CagePart::Lower, &bars).len(), of(CagePart::Upper, &bars).len(), of(CagePart::Tie, &bars).len()), (48, 36, 5 * 7));
        // three hairpins at every corner, three and five at the piers' feet and heads
        assert_eq!(of(CagePart::Pin, &bars).len(), 4 * 3 + 2 * (2 * 3 + 3 * 5));
        // nothing lies in a window or outside the cover
        for b in &bars {
            let r = b.diameter / 2.0;
            assert!(b.depth - r >= 0.03 - 1e-9 && b.depth + b.drop + r <= 0.17 + 1e-9, "{b:?}");
            let (lo, hi) = (b.a.min(b.b), b.a.max(b.b));
            assert!(lo.min_element() >= 0.03 - 1e-9 && hi.x <= 7.146 + 1e-9 && hi.y <= 3.25 + 1e-9, "{b:?}");
            for o in &openings {
                assert!(hi.x <= o.along || lo.x >= o.along + o.width || hi.y <= o.sill || lo.y >= o.sill + o.height, "{b:?} in {o:?}");
            }
        }
    }

    #[test]
    fn the_cages_are_listed_and_made_as_closed_stirrups() {
        let (def, openings) = panel();
        let nets = Nets { cages: Some(Cages::default()), ..Default::default() };
        let bars = nets.laid(&def, &openings, &[], &Cover::default()).unwrap();
        let rows = net_rows(&bars);
        // a stirrup under the windows: 132 × 887 on its centre line and two hooks
        let stirrup = rows.iter().find(|r| r.count == 48).unwrap();
        assert_eq!(stirrup.kind, BarKind::Stirrup);
        assert!(matches!(stirrup.shape, BarShape::Stirrup(w, h) if (w - 0.132).abs() < 1e-9 && (h - 0.887).abs() < 1e-9), "{:?}", stirrup.shape);
        assert!((stirrup.length - (2.0 * (0.132 + 0.887) + 0.16)).abs() < 1e-9, "{}", stirrup.length);
        assert!(rows.iter().any(|r| matches!(r.shape, BarShape::Hairpin(leg, _) if (leg - 0.4).abs() < 1e-9)));
        assert_eq!(rows.iter().map(|r| r.count as usize).sum::<usize>(), bars.len());
        // every one a closed solid inside the wall
        let solids = nets.solids(&def, &openings, &[], &Cover::default()).unwrap();
        let (lo, hi) = solids.iter().fold((glam::DVec3::INFINITY, glam::DVec3::NEG_INFINITY), |(lo, hi), (_, s)| (lo.min(s.bounds().0), hi.max(s.bounds().1)));
        assert!(lo.cmpge(glam::DVec3::new(1.029, 1.929, 3.029)).all() && hi.cmple(glam::DVec3::new(8.147, 2.071, 6.251)).all(), "{lo} {hi}");
        assert_eq!(solids.iter().filter(|(k, _)| *k == BarKind::Stirrup).count(), 48 + 36 + 35);
        assert!(solids.iter().all(|(_, s)| s.check().is_ok()));
    }

    #[test]
    fn a_wall_without_openings_keeps_its_nets_and_a_door_breaks_the_strip_under() {
        let (def, mut openings) = panel();
        let nets = Nets { cages: Some(Cages::default()), ..Default::default() };
        assert_eq!(nets.laid(&def, &[], &[], &Cover::default()).unwrap(), Nets::default().laid(&def, &[], &[], &Cover::default()).unwrap());
        openings[1] = Opening { sill: 0.0, height: 2.214, ..openings[1] };
        let bars = nets.laid(&def, &openings, &[], &Cover::default()).unwrap();
        // the 4Ø20 at the foot: once left of the door, once right of it
        let foot: Vec<NetBar> = of(CagePart::Lying, &bars).into_iter().filter(|b| b.diameter == 0.02 && b.a.y < 1.0).collect();
        assert_eq!(foot.len(), 8);
        assert!(foot.iter().all(|b| b.b.x <= openings[1].along - 0.03 + 1e-9 || b.a.x >= openings[1].along + openings[1].width + 0.03 - 1e-9));
        // in a thin wall they do not fit
        let thin = PlanarDef { thickness: 0.12, ..def };
        assert_eq!(nets.laid(&thin, &openings, &[], &Cover::default()), Err(Refusal::BarsDoNotFit));
    }

    #[test]
    fn a_window_drawn_over_another_counts_once() {
        let (def, mut openings) = panel();
        let nets = Nets { cages: Some(Cages::default()), ..Default::default() };
        // the first one lower as well: a window and the same with its sill at 300
        openings.push(Opening { sill: 0.3, height: 1.3, ..openings[0] });
        let both = nets.laid(&def, &openings, &[], &Cover::default()).unwrap();
        openings.pop();
        openings[0] = Opening { sill: 0.3, height: 1.914, ..openings[0] };
        assert_eq!(both.len(), nets.laid(&def, &openings, &[], &Cover::default()).unwrap().len());
        let hole = &openings[0];
        assert!(both.iter().all(|b| b.b.x <= hole.along || b.a.x >= hole.along + hole.width || b.b.y <= hole.sill || b.a.y >= 2.214));
    }

    #[test]
    fn a_size_typed_is_read_back() {
        for s in CageSize::ALL {
            let c = s.with(Cages::default(), 2.0).unwrap();
            assert!((s.of(&c) - 2.0).abs() < 1e-9, "{s:?}");
            assert!(s.with(c, -1.0).is_none());
        }
        assert!(CageSize::Rows.with(Cages::default(), 9.0).is_none() && CageSize::Side.with(Cages::default(), 0.0).is_some());
    }
}
