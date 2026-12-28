//! Bolts: the sizes of metric bolts, nuts and washers, their property classes, and the bolt a
//! grip asks for.
//!
//! - **A size** ([`Size`]) has the head, the nut and the washer of EN ISO 4014, 4017, 4032 and
//!   7089, the wider ones of a preloaded set (EN 14399-4 and -6) where there is one, the pitch of
//!   its coarse thread and its tensile stress area.
//! - **A class** ([`Grade`]) says its strength and which product standards its set follows.
//! - **A set** ([`Bolt`]) is one bolt with its nut and its washers: [`Bolt::for_grip`] takes the
//!   shortest length of the standard series that leaves a full thread past the nut (EN 1090-2).
//! - **A blind bolt** ([`Bolt::blind`]) is set from one side, where the nut cannot be reached: in
//!   the wall of a tube. A sleeve round it opens out behind the wall. How wide its sleeve and its
//!   hole are and what it carries is the maker's to say; the sizes here are our own to begin with.
//!
//! What a bolt carries ([`Bolt::shear`], [`Bolt::tension`]) is the design value of one shear plane
//! through the thread and of tension after EN 1993-1-8, table 3.4, with γM2 = 1.25: a property of
//! the bolt, not a check of the connection (bearing, block tearing, prying).

use serde::{Deserialize, Serialize};

/// The density of steel (kg/m³).
const STEEL: f64 = 7850.0;
const GAMMA_M2: f64 = 1.25;

/// A head or a nut across its flats, how high the head is and how high the nut, and the washer
/// that goes with them: its diameter and its thickness. Metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Form {
    pub flats: f64,
    pub head: f64,
    pub nut: f64,
    pub washer: (f64, f64),
}

/// A metric size with a coarse thread: its diameter and its pitch in metres, its tensile stress
/// area in m².
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub d: f64,
    pub pitch: f64,
    pub area: f64,
    pub plain: Form,
    /// Of a preloaded set, for the sizes that have one.
    pub preloaded: Option<Form>,
}

/// d, pitch, stress area (mm²), across flats, head, nut, washer diameter and thickness.
#[rustfmt::skip]
const SIZES: [[f64; 8]; 23] = [
    [5.0, 0.8, 14.2, 8.0, 3.5, 4.7, 10.0, 1.0],
    [6.0, 1.0, 20.1, 10.0, 4.0, 5.2, 12.0, 1.6],
    [8.0, 1.25, 36.6, 13.0, 5.3, 6.8, 16.0, 1.6],
    [10.0, 1.5, 58.0, 16.0, 6.4, 8.4, 20.0, 2.0],
    [12.0, 1.75, 84.3, 18.0, 7.5, 10.8, 24.0, 2.5],
    [14.0, 2.0, 115.0, 21.0, 8.8, 12.8, 28.0, 2.5],
    [16.0, 2.0, 157.0, 24.0, 10.0, 14.8, 30.0, 3.0],
    [18.0, 2.5, 192.0, 27.0, 11.5, 15.8, 34.0, 3.0],
    [20.0, 2.5, 245.0, 30.0, 12.5, 18.0, 37.0, 3.0],
    [22.0, 2.5, 303.0, 34.0, 14.0, 19.4, 39.0, 3.0],
    [24.0, 3.0, 353.0, 36.0, 15.0, 21.5, 44.0, 4.0],
    [27.0, 3.0, 459.0, 41.0, 17.0, 23.8, 50.0, 4.0],
    [30.0, 3.5, 561.0, 46.0, 18.7, 25.6, 56.0, 4.0],
    [33.0, 3.5, 694.0, 50.0, 21.0, 28.7, 60.0, 5.0],
    [36.0, 4.0, 817.0, 55.0, 22.5, 31.0, 66.0, 5.0],
    [39.0, 4.0, 976.0, 60.0, 25.0, 33.4, 72.0, 6.0],
    [42.0, 4.5, 1121.0, 65.0, 26.0, 34.0, 78.0, 8.0],
    [45.0, 4.5, 1306.0, 70.0, 28.0, 36.0, 85.0, 8.0],
    [48.0, 5.0, 1473.0, 75.0, 30.0, 38.0, 92.0, 8.0],
    [52.0, 5.0, 1758.0, 80.0, 33.0, 42.0, 98.0, 8.0],
    [56.0, 5.5, 2030.0, 85.0, 35.0, 45.0, 105.0, 10.0],
    [60.0, 5.5, 2362.0, 90.0, 38.0, 48.0, 110.0, 10.0],
    [64.0, 6.0, 2676.0, 95.0, 40.0, 51.0, 115.0, 10.0],
];

/// The preloaded sets: d, across flats, head, nut, washer diameter and thickness.
#[rustfmt::skip]
const PRELOADED: [[f64; 6]; 8] = [
    [12.0, 22.0, 8.0, 10.0, 24.0, 3.0],
    [16.0, 27.0, 10.0, 13.0, 30.0, 4.0],
    [20.0, 32.0, 13.0, 16.0, 37.0, 4.0],
    [22.0, 36.0, 14.0, 18.0, 39.0, 4.0],
    [24.0, 41.0, 15.0, 20.0, 44.0, 4.0],
    [27.0, 46.0, 17.0, 22.0, 50.0, 5.0],
    [30.0, 50.0, 19.0, 24.0, 56.0, 5.0],
    [36.0, 60.0, 23.0, 29.0, 66.0, 6.0],
];

/// The lengths bolts are made in, in millimetres (EN ISO 888).
#[rustfmt::skip]
const LENGTHS: [u32; 40] = [
    16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 180, 200, 220,
    240, 260, 280, 300, 320, 340, 360, 380, 400, 420, 440, 460, 480, 500, 550, 600,
];

/// The shortest bolt with a plain shank per size (EN ISO 4014), in millimetres: a shorter one is
/// threaded up to its head.
#[rustfmt::skip]
const SHANKED: [f64; 23] = [
    25.0, 30.0, 40.0, 45.0, 50.0, 60.0, 65.0, 70.0, 80.0, 90.0, 90.0, 100.0,
    110.0, 130.0, 140.0, 150.0, 160.0, 180.0, 180.0, 200.0, 220.0, 240.0, 260.0,
];

fn mm(v: f64) -> f64 {
    v / 1000.0
}

impl Size {
    /// The size of diameter `d` (metres); none for one that is no metric size.
    pub fn of(d: f64) -> Option<Size> {
        let same = |v: f64| (v - d * 1000.0).abs() < 0.01;
        let [_, pitch, area, flats, head, nut, wide, thick] = *SIZES.iter().find(|s| same(s[0]))?;
        let preloaded = PRELOADED.iter().find(|s| same(s[0])).map(|[_, flats, head, nut, wide, thick]| Form { flats: mm(*flats), head: mm(*head), nut: mm(*nut), washer: (mm(*wide), mm(*thick)) });
        Some(Size { d, pitch: mm(pitch), area: area * 1e-6, plain: Form { flats: mm(flats), head: mm(head), nut: mm(nut), washer: (mm(wide), mm(thick)) }, preloaded })
    }

    /// The diameters in metres, the smallest first.
    pub fn all() -> impl Iterator<Item = f64> {
        SIZES.iter().map(|s| mm(s[0]))
    }

    /// The hole of a bolt of diameter `d` with normal clearance (EN 1090-2, table 11).
    pub fn hole(d: f64) -> f64 {
        d + if d < 0.0155 { 0.001 } else if d < 0.0265 { 0.002 } else { 0.003 }
    }

    /// The hole of a blind bolt of diameter `d`, round its sleeve, in whole millimetres; none for
    /// a size there are none of.
    pub fn blind_hole(d: f64) -> Option<f64> {
        (0.0079..=0.0241).contains(&d).then(|| mm((d * 1650.0).round()))
    }
}

/// The property class of a bolt with the nut and the washers that go with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
pub enum Grade {
    #[serde(rename = "4.6")]
    C46,
    #[serde(rename = "5.6")]
    C56,
    #[default]
    #[serde(rename = "8.8")]
    C88,
    #[serde(rename = "10.9")]
    C109,
    /// 10.9, made to be preloaded.
    #[serde(rename = "10.9 HV")]
    Hv,
    #[serde(rename = "A2-70")]
    A2,
    #[serde(rename = "A4-80")]
    A4,
}

impl Grade {
    pub const ALL: [Grade; 7] = [Grade::C46, Grade::C56, Grade::C88, Grade::C109, Grade::Hv, Grade::A2, Grade::A4];

    pub fn name(self) -> &'static str {
        match self {
            Grade::C46 => "4.6",
            Grade::C56 => "5.6",
            Grade::C88 => "8.8",
            Grade::C109 => "10.9",
            Grade::Hv => "10.9 HV",
            Grade::A2 => "A2-70",
            Grade::A4 => "A4-80",
        }
    }

    /// The number a connector keeps it by among its sizes; 8.8 is 0, what is not said.
    pub fn code(self) -> f64 {
        match self {
            Grade::C88 => 0.0,
            Grade::C46 => 1.0,
            Grade::C56 => 2.0,
            Grade::C109 => 3.0,
            Grade::Hv => 4.0,
            Grade::A2 => 5.0,
            Grade::A4 => 6.0,
        }
    }

    pub fn of_code(code: f64) -> Option<Grade> {
        Self::ALL.into_iter().find(|g| (g.code() - code).abs() < 1e-9)
    }

    /// The ultimate tensile strength fub (N/mm²).
    pub fn tensile(self) -> f64 {
        match self {
            Grade::C46 => 400.0,
            Grade::C56 => 500.0,
            Grade::C88 | Grade::A4 => 800.0,
            Grade::C109 | Grade::Hv => 1000.0,
            Grade::A2 => 700.0,
        }
    }

    /// The factor αv of a shear plane through the thread.
    fn shear_factor(self) -> f64 {
        if matches!(self, Grade::C109 | Grade::Hv) { 0.5 } else { 0.6 }
    }

    /// The class of the nut that goes with it.
    pub fn nut(self) -> &'static str {
        match self {
            Grade::C46 | Grade::C56 => "5",
            Grade::C88 => "8",
            Grade::C109 | Grade::Hv => "10",
            Grade::A2 => "A2-70",
            Grade::A4 => "A4-80",
        }
    }
}

/// What holds a bolt at its other end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// A bolt through all it joins, with a nut.
    Through,
    /// A bolt into a solid member.
    Into,
    /// A threaded rod cast in or fixed in concrete, with a nut on top.
    Anchor,
    /// A bolt set from one side, with a sleeve that opens out behind the wall in place of a nut.
    Blind,
}

/// The sleeve of a blind bolt: how wide it is in its hole and where it has opened out, and how
/// long that part is. Metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sleeve {
    pub wide: f64,
    pub open: f64,
    pub long: f64,
}

/// One bolt with what goes with it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bolt {
    pub kind: Kind,
    /// Its diameter and its length under the head (of an anchor: the whole rod). Metres.
    pub d: f64,
    pub length: f64,
    pub grade: Grade,
    /// A washer under the head, and one under the nut.
    pub washers: (bool, bool),
    /// Its own washers instead of the usual ones: diameter and thickness (on timber).
    pub wide: Option<(f64, f64)>,
}

impl Bolt {
    /// The bolt of diameter `d` for `grip` (metres of material between its washers): the shortest
    /// one made that leaves a full thread past its nut. None for no metric size.
    pub fn for_grip(d: f64, grip: f64, grade: Grade, washers: (bool, bool), wide: Option<(f64, f64)>) -> Option<Bolt> {
        let size = Size::of(d)?;
        let mut bolt = Bolt { kind: Kind::Through, d, length: 0.0, grade, washers, wide };
        let form = bolt.form()?;
        let each = bolt.washer().map_or(0.0, |w| w.1);
        let least = grip + f64::from(u8::from(washers.0) + u8::from(washers.1)) * each + form.nut + size.pitch;
        bolt.length = LENGTHS.iter().map(|l| mm(f64::from(*l))).find(|l| *l >= least - 1e-9).unwrap_or_else(|| (least * 20.0).ceil() / 20.0);
        Some(bolt)
    }

    /// The blind bolt of diameter `d` for `grip` (metres of plate and wall under its collar): the
    /// shortest one that has room for its sleeve to open behind the wall. None for a size there
    /// are none of.
    pub fn blind(d: f64, grip: f64, grade: Grade) -> Option<Bolt> {
        Size::blind_hole(d)?;
        let mut bolt = Bolt { kind: Kind::Blind, d, length: 0.0, grade, washers: (true, false), wide: None };
        let least = bolt.washer()?.1 + grip + 1.7 * d + Size::of(d)?.pitch;
        bolt.length = LENGTHS.iter().map(|l| mm(f64::from(*l))).find(|l| *l >= least - 1e-9)?;
        Some(bolt)
    }

    /// The sleeve of a blind bolt; none of another.
    pub fn sleeve(&self) -> Option<Sleeve> {
        let hole = Size::blind_hole(self.d).filter(|_| self.kind == Kind::Blind)?;
        Some(Sleeve { wide: hole - 0.001, open: 1.25 * hole, long: 0.9 * self.d })
    }

    /// Its head, its nut and its usual washer: those of a preloaded set for one, where there is
    /// one of its size.
    pub fn form(&self) -> Option<Form> {
        let size = Size::of(self.d)?;
        Some(size.preloaded.filter(|_| self.grade == Grade::Hv).unwrap_or(size.plain))
    }

    /// Its washers: diameter and thickness.
    pub fn washer(&self) -> Option<(f64, f64)> {
        self.wide.or(self.form().map(|f| f.washer))
    }

    /// How long its thread is: the whole length of a rod, and of a bolt too short for a shank.
    pub fn thread(&self) -> f64 {
        let l = self.length;
        let short = || SIZES.iter().zip(SHANKED).any(|(s, least)| (s[0] - self.d * 1000.0).abs() < 0.01 && l * 1000.0 < least - 1e-6);
        match self.kind {
            Kind::Anchor => l,
            _ if self.grade != Grade::Hv && short() => l,
            _ => (2.0 * self.d + if l <= 0.125 { 0.006 } else if l <= 0.2 { 0.012 } else { 0.025 }).min(l),
        }
    }

    /// "M20 × 75".
    pub fn name(&self) -> String {
        format!("M{} × {}", (self.d * 1000.0).round(), (self.length * 1000.0).round())
    }

    /// The product standard of the bolt; none for a rod, which is made to its project, and for a
    /// blind bolt, which is its maker's.
    pub fn standard(&self) -> &'static str {
        match (self.kind, self.grade) {
            (Kind::Anchor | Kind::Blind, _) => "",
            (_, Grade::Hv) => "EN 14399-4",
            _ if self.thread() >= self.length => "EN ISO 4017",
            _ => "EN ISO 4014",
        }
    }

    pub fn nuts(&self) -> usize {
        usize::from(matches!(self.kind, Kind::Through | Kind::Anchor))
    }

    pub fn nut_standard(&self) -> &'static str {
        if self.grade == Grade::Hv { "EN 14399-4" } else { "EN ISO 4032" }
    }

    pub fn washer_count(&self) -> usize {
        usize::from(self.washers.0) + usize::from(self.washers.1)
    }

    /// None for the collar of a blind bolt, which is its maker's as the bolt is.
    pub fn washer_standard(&self) -> &'static str {
        if self.kind == Kind::Blind { "" } else if self.wide.is_some() { "EN ISO 7094" } else if self.grade == Grade::Hv { "EN 14399-6" } else { "EN ISO 7089" }
    }

    /// What it weighs with its nut and washers (kg).
    pub fn weight(&self) -> f64 {
        let round = |d: f64| std::f64::consts::PI / 4.0 * d * d;
        let Some(form) = self.form() else { return round(self.d) * self.length * STEEL };
        let hex = 3f64.sqrt() / 2.0 * form.flats * form.flats;
        let head = if self.kind == Kind::Anchor { 0.0 } else { hex * form.head };
        let nut = self.nuts() as f64 * (hex - round(self.d)) * form.nut;
        let (wide, thick) = self.washer().unwrap_or_default();
        // the sleeve is round the bolt from its collar to its last thread
        let pitch = Size::of(self.d).map_or(0.0, |s| s.pitch);
        let sleeve = self.sleeve().map_or(0.0, |s| (round(s.wide) - round(self.d)) * (self.length - thick - pitch) + (round(s.open) - round(s.wide)) * s.long);
        (sleeve + head + nut + round(self.d) * self.length + self.washer_count() as f64 * (round(wide) - round(self.d)).max(0.0) * thick) * STEEL
    }

    /// The design shear resistance of one plane through the thread, Fv,Rd (kN). Of a blind bolt
    /// what its maker says counts.
    pub fn shear(&self) -> f64 {
        Size::of(self.d).map_or(0.0, |s| self.grade.shear_factor() * self.grade.tensile() * s.area * 1e3 / GAMMA_M2)
    }

    /// The design tension resistance, Ft,Rd (kN).
    pub fn tension(&self) -> f64 {
        Size::of(self.d).map_or(0.0, |s| 0.9 * self.grade.tensile() * s.area * 1e3 / GAMMA_M2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grip_asks_for_the_shortest_bolt_that_leaves_a_thread_past_its_nut() {
        // two plates of 20: 40 + two washers of 3 + a nut of 18 + a pitch of 2.5 = 66.5
        let b = Bolt::for_grip(0.020, 0.040, Grade::C88, (true, true), None).unwrap();
        assert_eq!((b.name().as_str(), b.standard(), b.nut_standard(), b.washer_standard()), ("M20 × 70", "EN ISO 4017", "EN ISO 4032", "EN ISO 7089"));
        // without washers 60.5, and a preloaded one has its own nut and washers: 40 + 8 + 16 + 2.5
        assert_eq!(Bolt::for_grip(0.020, 0.040, Grade::C88, (false, false), None).unwrap().name(), "M20 × 65");
        let hv = Bolt::for_grip(0.020, 0.040, Grade::Hv, (true, true), None).unwrap();
        assert_eq!((hv.name().as_str(), hv.standard(), hv.washer_standard()), ("M20 × 70", "EN 14399-4", "EN 14399-6"));
        // a longer one has a plain shank
        let long = Bolt::for_grip(0.020, 0.060, Grade::C88, (true, true), None).unwrap();
        assert_eq!((long.name().as_str(), long.standard(), (long.thread() * 1000.0).round()), ("M20 × 90", "EN ISO 4014", 46.0));
        // past the series it goes on in steps of 50
        assert_eq!(Bolt::for_grip(0.020, 0.700, Grade::C88, (true, true), None).unwrap().name(), "M20 × 750");
        assert_eq!(Bolt::for_grip(0.0205, 0.040, Grade::C88, (true, true), None), None);
    }

    #[test]
    fn a_bolt_carries_what_the_eurocode_says_and_weighs_what_it_does() {
        let of = |d, grade| Bolt::for_grip(d, 0.040, grade, (true, true), None).unwrap();
        // M20 8.8: 0.6 · 800 · 245 / 1.25 and 0.9 · 800 · 245 / 1.25
        assert!((of(0.020, Grade::C88).shear() - 94.08).abs() < 0.01 && (of(0.020, Grade::C88).tension() - 141.12).abs() < 0.01);
        assert!((of(0.024, Grade::C109).shear() - 141.2).abs() < 0.01 && (of(0.024, Grade::C109).tension() - 254.16).abs() < 0.01);
        assert!((of(0.016, Grade::C46).shear() - 30.14).abs() < 0.01);
        let kg = of(0.020, Grade::C88).weight();
        assert!((0.30..0.36).contains(&kg), "M20 × 70 with its nut and two washers: {kg}");
    }

    #[test]
    fn every_size_has_a_head_on_its_washer_and_a_hole_it_goes_through() {
        for d in Size::all() {
            let s = Size::of(d).unwrap();
            for f in std::iter::once(s.plain).chain(s.preloaded) {
                assert!(f.flats > 1.4 * d && f.washer.0 > f.flats && f.head > 0.5 * d && f.nut > 0.75 * d, "M{}", d * 1000.0);
            }
            assert!(Size::hole(d) > d && s.area < std::f64::consts::PI / 4.0 * d * d);
        }
        assert_eq!([0.012, 0.016, 0.024, 0.027].map(|d| ((Size::hole(d) - d) * 1000.0).round()), [1.0, 2.0, 2.0, 3.0]);
        assert!(Grade::ALL.iter().all(|g| Grade::of_code(g.code()) == Some(*g)) && Grade::of_code(0.0) == Some(Grade::default()));
    }
}
