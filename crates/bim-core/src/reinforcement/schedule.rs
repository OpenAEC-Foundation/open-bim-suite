//! The reinforcement of a concrete member with a rectangular section: bars along its top and its
//! bottom and closed stirrups round them, given by their numbers, diameters and cover. From these
//! and the member's sizes come the bars to cut, with their lengths and weights: the bar schedule.
//!
//! A first measure of it, for quantities and drawings: the bars are straight and as long as the
//! member less its cover at both ends, without laps, hooks or bends; a stirrup is the section's
//! outline inside the cover, with two hooks. Editable detailing defaults, not a checked design.

use super::Cover;
use crate::profile::Profile;
use crate::Refusal;
use serde::{Deserialize, Serialize};

/// The density of reinforcing steel (kg/m³).
pub const STEEL_DENSITY: f64 = 7850.0;
/// The IFC class of a bar or a stirrup as a part of its member, and what it is made of (a
/// material key of the project's library).
pub const BAR_CLASS: &str = "IfcReinforcingBar";
pub const BAR_MATERIAL: &str = "steel";
/// The length of each of a stirrup's two hooks, in bar diameters.
pub const HOOK_DIAMETERS: f64 = 10.0;
/// The least clear distance between two bars beside each other (metres), where their own
/// diameter is not more.
pub const CLEAR: f64 = 0.02;

/// A row of equal bars: how many, and their diameter (metres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bars {
    pub count: u32,
    pub diameter: f64,
}

/// A member's reinforcement (metres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Reinforcement {
    /// The concrete over the stirrups, on every side and at both ends.
    pub cover: f64,
    /// The bars along the top and along the bottom of the section.
    pub top: Bars,
    pub bottom: Bars,
    /// The stirrups' diameter, and how far apart they stand.
    pub stirrup: f64,
    pub spacing: f64,
    /// The diameter of the bar in every corner of a stirrup that no other bar lies in: only a
    /// stepped section, with a stirrup for each of its blocks, has them.
    #[serde(default = "corner_bar")]
    pub corner: f64,
    /// Bars up each side of the section, spread between its top and its bottom bars (as many on
    /// the left as on the right). None in a round section.
    #[serde(default = "no_bars", skip_serializing_if = "Bars::none")]
    pub side: Bars,
    /// Laid as the basket of a pile cap, a block standing up: its bottom bars along the longer
    /// side of its section and its side bars across them, both in its underside with their ends
    /// bent up; its top bars both ways under its top; and its stirrups lying round it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub basket: bool,
}

impl Bars {
    fn none(&self) -> bool {
        self.count == 0
    }
}

fn no_bars() -> Bars {
    Bars { count: 0, diameter: 0.012 }
}

fn corner_bar() -> f64 {
    0.012
}

/// A block of a section, from its lower left to its upper right corner.
pub type SectionBlock = (glam::DVec2, glam::DVec2);

/// The blocks a stepped section is made of: every rectangle in it that cannot be made larger, the
/// one that reaches lowest first (the widest of those). A rectangle is one block, an L or a T two,
/// a beam with a nib three. Of a section with a slope (the haunch under a nib) they are the blocks
/// that fit in it clear of that. `None` for a section with a hole, or in which none fits.
pub fn section_blocks(profile: &Profile) -> Option<Vec<SectionBlock>> {
    const MOST: usize = 24;
    let outer = profile.outer();
    let level = |a: f64, b: f64| (a - b).abs() < 1e-7;
    if !profile.holes().is_empty() || outer.len() < 4 || outer.len() > MOST {
        return None;
    }
    let sides: Vec<_> = (0..outer.len()).map(|i| (outer[i], outer[(i + 1) % outer.len()])).collect();
    let slopes: Vec<_> = sides.iter().filter(|(a, b)| !level(a.x, b.x) && !level(a.y, b.y)).collect();
    let lines = |of: fn(&glam::DVec2) -> f64| {
        let mut at: Vec<f64> = outer.iter().map(of).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| level(*a, *b));
        at
    };
    let (xs, ys) = (lines(|p| p.x), lines(|p| p.y));
    // whether the cell between two lines each way lies in the section, whole
    let filled = |i: usize, j: usize| {
        let (x, y) = ((xs[i] + xs[i + 1]) / 2.0, (ys[j] + ys[j + 1]) / 2.0);
        let cut = slopes.iter().any(|(a, b)| a.min(*b).cmplt(glam::DVec2::new(xs[i + 1], ys[j + 1]) - 1e-7).all() && a.max(*b).cmpgt(glam::DVec2::new(xs[i], ys[j]) + 1e-7).all());
        !cut && sides.iter().filter(|(a, b)| a.y.min(b.y) < y && a.y.max(b.y) > y && a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x) > x).count() % 2 == 1
    };
    let all = |i0: usize, i1: usize, j0: usize, j1: usize| (i0..i1).all(|i| (j0..j1).all(|j| filled(i, j)));
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let mut blocks = Vec::new();
    for i0 in 0..nx {
        for i1 in i0 + 1..=nx {
            for j0 in 0..ny {
                for j1 in j0 + 1..=ny {
                    let larger = (i0 > 0 && all(i0 - 1, i0, j0, j1)) || (i1 < nx && all(i1, i1 + 1, j0, j1)) || (j0 > 0 && all(i0, i1, j0 - 1, j0)) || (j1 < ny && all(i0, i1, j1, j1 + 1));
                    if all(i0, i1, j0, j1) && !larger {
                        blocks.push((glam::DVec2::new(xs[i0], ys[j0]), glam::DVec2::new(xs[i1], ys[j1])));
                    }
                }
            }
        }
    }
    blocks.sort_by(|a, b| a.0.y.total_cmp(&b.0.y).then((b.1.x - b.0.x).total_cmp(&(a.1.x - a.0.x))));
    (!blocks.is_empty()).then_some(blocks)
}

/// The fewest bars that make a round cage.
const LEAST_ROUND: u32 = 5;

/// The sides of the ring a round stirrup is drawn with.
const ROUND_SIDES: usize = 24;

/// The diameter of a round section (its outline a circle, without a hole).
pub fn round_section(profile: &Profile) -> Option<f64> {
    let outer = profile.outer();
    if outer.len() < 12 || !profile.holes().is_empty() {
        return None;
    }
    let middle = outer.iter().sum::<glam::DVec2>() / outer.len() as f64;
    let radius = outer[0].distance(middle);
    outer.iter().all(|p| (p.distance(middle) - radius).abs() < radius * 1e-3).then_some(2.0 * radius)
}

/// The blocks a cage is made round, and whether it is a round one (then the square round it).
pub fn caged(profile: &Profile) -> Option<(Vec<SectionBlock>, bool)> {
    if let Some(d) = round_section(profile) {
        let outer = profile.outer();
        let middle = outer.iter().sum::<glam::DVec2>() / outer.len() as f64;
        let half = glam::DVec2::splat(d / 2.0);
        return Some((vec![(middle - half, middle + half)], true));
    }
    Some((section_blocks(profile)?, false))
}

/// The block that reaches highest (the widest of those): the top bars lie in it.
fn highest(blocks: &[SectionBlock]) -> SectionBlock {
    *blocks.iter().max_by(|a, b| a.1.y.total_cmp(&b.1.y).then((a.1.x - a.0.x).total_cmp(&(b.1.x - b.0.x)))).unwrap_or(&blocks[0])
}

impl Default for Reinforcement {
    /// 30 mm cover, 2 Ø12 on top, 3 Ø16 below, stirrups Ø8 every 150 mm.
    fn default() -> Self {
        Self { cover: 0.03, top: Bars { count: 2, diameter: 0.012 }, bottom: Bars { count: 3, diameter: 0.016 }, stirrup: 0.008, spacing: 0.15, corner: corner_bar(), side: no_bars(), basket: false }
    }
}

/// What a bar is in its member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    Top,
    Bottom,
    Stirrup,
    /// A bar of the bottom net or of the top net of a slab or a wall.
    NetBottom,
    NetTop,
    /// A bar along or up through the cages of a wall; along a stepped member, one in a corner of a
    /// stirrup.
    Lying,
    /// A bar up the side of a member.
    Side,
    Standing,
    /// A bar drawn besides the usual ones: see [`Extra`].
    Extra,
}

/// How a bar is bent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BarShape {
    Straight,
    /// A closed stirrup: its width and its height on its centre line.
    Stirrup(f64, f64),
    /// A round stirrup: its diameter on its centre line.
    Hoop(f64),
    /// A hairpin, a U: the length of each leg, and how far they lie apart.
    Hairpin(f64, f64),
    /// An L, a starter bar: the length of the leg standing up and of the leg lying.
    Starter(f64, f64),
}

/// How the bars along a line in a slab are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineForm {
    /// U-bars round the slab's edge: a leg in its top and one in its bottom, towards its inside.
    Hairpin,
    /// Straight bars in its top or in its bottom, half to each side of the line.
    Top,
    Bottom,
}

/// Reinforcement drawn besides an element's usual one (metres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Extra {
    /// In a member: stirrups over the stretch `from` to `to` along it from its start, which
    /// stand there instead of its usual ones.
    ///
    /// Every extra may say what sort of reinforcement it is; else it is the usual for its kind
    /// (see [`Extra::sort`]).
    Stirrups {
        from: f64,
        to: f64,
        diameter: f64,
        spacing: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sort: Option<BarSort>,
    },
    /// In a member: `count` more bars along its top or its bottom over the stretch, a row
    /// inside its usual bars.
    Bars {
        from: f64,
        to: f64,
        count: u32,
        diameter: f64,
        top: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sort: Option<BarSort>,
    },
    /// In a slab: bars square to the line from `a` to `b`, `spacing` apart along it (in the
    /// middle of it, the cover inside its ends), each
    /// `length` long (a hairpin: each leg). The line is given from the first corner of the
    /// slab's outline, along its first edge and square to it, so it moves and turns with the slab.
    Line {
        a: glam::DVec2,
        b: glam::DVec2,
        diameter: f64,
        spacing: f64,
        length: f64,
        form: LineForm,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sort: Option<BarSort>,
    },
    /// In a wall: L-shaped starter bars along its foot, `spacing` apart, each with a leg `up`
    /// standing in the wall and a leg `into` the slab it stands on, which lies to its left
    /// (`left`) or to its right, seen from its start to its end. `floor` says which of the slabs
    /// the wall meets it is (see [`crate::Model::footings_of`]): the first is the one under it.
    Starters {
        diameter: f64,
        spacing: f64,
        up: f64,
        into: f64,
        left: bool,
        #[serde(default, skip_serializing_if = "first_floor")]
        floor: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sort: Option<BarSort>,
    },
    /// In a wall: hairpins over its head, `spacing` apart, with a leg of `leg` down each face.
    HeadHairpins {
        diameter: f64,
        spacing: f64,
        leg: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sort: Option<BarSort>,
    },
}

impl Extra {
    /// Of a member `length` long that runs the other way: its stretch counted from the other end.
    pub fn turned_end_for_end(mut self, length: f64) -> Self {
        if let Extra::Stirrups { from, to, .. } | Extra::Bars { from, to, .. } = &mut self {
            (*from, *to) = (length - *to, length - *from);
        }
        self
    }
}

impl Extra {
    /// Of a member `length` long, for one `other` long: a stretch near the start stays as far from
    /// the start, one near the end as far from the end. `None` when nothing of it is left.
    pub fn along_another(mut self, length: f64, other: f64) -> Option<Self> {
        if let Extra::Stirrups { from, to, .. } | Extra::Bars { from, to, .. } = &mut self {
            for at in [&mut *from, &mut *to] {
                *at = if *at > length / 2.0 { other - (length - *at) } else { *at };
            }
            if *to - *from < 1e-6 { return None }
        }
        Some(self)
    }
}

fn first_floor(floor: &u8) -> bool {
    *floor == 0
}

/// What reinforcement is for, as a reinforcement drawing and a bar schedule name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarSort {
    /// The bars that carry the member (hoofdwapening).
    Main,
    /// A net over the whole face (basisnet).
    BaseNet,
    /// More bars where the usual ones do not do (bijlegwapening).
    Additional,
    /// A net that ties two pieces together, half in each (steknet).
    StarterNet,
    /// Loose bars that tie two pieces together (stekken).
    Starters,
    Hairpins,
    Stirrups,
    /// Bars across the main ones (verdeelwapening).
    Distribution,
    /// Bars along an edge or an opening (randwapening).
    Edge,
    /// Against cracks by shrinkage (krimpwapening).
    Shrinkage,
}

impl BarSort {
    pub const ALL: [BarSort; 10] = [BarSort::Main, BarSort::BaseNet, BarSort::Additional, BarSort::StarterNet, BarSort::Starters, BarSort::Hairpins, BarSort::Stirrups, BarSort::Distribution, BarSort::Edge, BarSort::Shrinkage];

    /// Its key in a file and in the remote control.
    pub fn key(self) -> &'static str {
        match self {
            BarSort::Main => "main",
            BarSort::BaseNet => "base-net",
            BarSort::Additional => "additional",
            BarSort::StarterNet => "starter-net",
            BarSort::Starters => "starters",
            BarSort::Hairpins => "hairpins",
            BarSort::Stirrups => "stirrups",
            BarSort::Distribution => "distribution",
            BarSort::Edge => "edge",
            BarSort::Shrinkage => "shrinkage",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sort| sort.key() == key)
    }

    /// Its name in Dutch and in English.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            BarSort::Main => ("hoofdwapening", "main reinforcement"),
            BarSort::BaseNet => ("basisnet", "base net"),
            BarSort::Additional => ("bijlegwapening", "additional bars"),
            BarSort::StarterNet => ("steknet", "starter net"),
            BarSort::Starters => ("stekken", "starters"),
            BarSort::Hairpins => ("haarspelden", "hairpins"),
            BarSort::Stirrups => ("beugels", "stirrups"),
            BarSort::Distribution => ("verdeelwapening", "distribution bars"),
            BarSort::Edge => ("randwapening", "edge reinforcement"),
            BarSort::Shrinkage => ("krimpwapening", "shrinkage reinforcement"),
        }
    }
}

impl Extra {
    fn sort_field(&mut self) -> &mut Option<BarSort> {
        match self {
            Extra::Stirrups { sort, .. } | Extra::Bars { sort, .. } | Extra::Line { sort, .. } | Extra::Starters { sort, .. } | Extra::HeadHairpins { sort, .. } => sort,
        }
    }

    /// What it is for: as it says, else the usual for its kind.
    pub fn sort(&self) -> BarSort {
        let mut own = *self;
        own.sort_field().unwrap_or(match self {
            Extra::Stirrups { .. } => BarSort::Stirrups,
            Extra::Line { form: LineForm::Hairpin, .. } | Extra::HeadHairpins { .. } => BarSort::Hairpins,
            Extra::Bars { .. } | Extra::Line { .. } => BarSort::Additional,
            Extra::Starters { .. } => BarSort::Starters,
        })
    }

    /// Says what it is for; the usual for its kind is not written.
    pub fn set_sort(&mut self, sort: BarSort) {
        *self.sort_field() = None;
        if self.sort() != sort {
            *self.sort_field() = Some(sort);
        }
    }
}

/// Equal bars of a member, as its bar schedule lists them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarRow {
    pub kind: BarKind,
    pub diameter: f64,
    pub count: u32,
    /// The length one bar is cut to (metres).
    pub length: f64,
    pub shape: BarShape,
    /// Which of the element's extras it is of, when it is of one.
    pub extra: Option<usize>,
    /// Which of the element's bar areas it is of, when it is of one.
    pub area: Option<usize>,
}

impl BarRow {
    /// The weight of all bars of the row (kg).
    pub fn weight(&self) -> f64 {
        std::f64::consts::PI * self.diameter * self.diameter / 4.0 * self.length * f64::from(self.count) * STEEL_DENSITY
    }
}

impl Reinforcement {
    /// The bars of a member `length` long with section `profile`: its top bars, its bottom bars
    /// and its stirrups (a row with no bars is left out). A stepped section has a stirrup round
    /// each of its blocks (see [`section_blocks`]) at every place, a row for each, and bars in
    /// their corners. In a round section its bottom bars are all its bars, spread round it inside
    /// round stirrups. Refused when no block fits in the section, a size is not positive, or the bars
    /// do not fit beside each other in it.
    pub fn bars(&self, profile: &Profile, length: f64) -> Result<Vec<BarRow>, Refusal> {
        let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
        if ![self.cover, self.stirrup, self.spacing, length].into_iter().all(positive) || [self.top, self.bottom, self.side].iter().any(|b| b.count > 0 && !positive(b.diameter)) {
            return Err(Refusal::NotPositive);
        }
        let (blocks, round) = caged(profile).ok_or(Refusal::NotRectangular)?;
        if self.basket {
            return self.basket_rows(&blocks, round, length);
        }
        // inside the stirrups
        let inside = |b: SectionBlock| b.1 - b.0 - glam::DVec2::splat(2.0 * (self.cover + self.stirrup));
        let straight = length - 2.0 * self.cover;
        if !positive(straight) || blocks.iter().any(|b| !positive(inside(*b).min_element())) || (blocks.len() > 1 && !positive(self.corner)) {
            return Err(Refusal::BarsDoNotFit);
        }
        let mut rows = Vec::new();
        let count = (straight / self.spacing + 1e-9).floor() as u32 + 1;
        if round {
            let (n, d) = (self.bottom.count, self.bottom.diameter);
            let radius = (inside(blocks[0]).x - d) / 2.0;
            if n < LEAST_ROUND || radius <= 0.0 || 2.0 * radius * (std::f64::consts::PI / f64::from(n)).sin() < d + d.max(CLEAR) - 1e-9 {
                return Err(Refusal::BarsDoNotFit);
            }
            rows.push(BarRow { kind: BarKind::Bottom, diameter: d, count: n, length: straight, shape: BarShape::Straight, extra: None, area: None });
            rows.push(self.stirrup_row(blocks[0], true, self.stirrup, count));
            return Ok(rows);
        }
        for (kind, bars, block) in [(BarKind::Top, self.top, highest(&blocks)), (BarKind::Bottom, self.bottom, blocks[0])] {
            if bars.count == 0 {
                continue;
            }
            let (inner, tall) = (inside(block).x, inside(block).y);
            let needed = f64::from(bars.count) * bars.diameter + f64::from(bars.count - 1) * bars.diameter.max(CLEAR);
            if needed > inner + 1e-9 || bars.diameter > tall {
                return Err(Refusal::BarsDoNotFit);
            }
            rows.push(BarRow { kind, diameter: bars.diameter, count: bars.count, length: straight, shape: BarShape::Straight, extra: None, area: None });
        }
        let corners = self.corner_bars(&blocks).len() as u32;
        if corners > 0 {
            rows.push(BarRow { kind: BarKind::Lying, diameter: self.corner, count: corners, length: straight, shape: BarShape::Straight, extra: None, area: None });
        }
        let sides = self.side_bars(&blocks);
        if self.side.count > 0 {
            let apart = sides.windows(2).step_by(1).filter(|w| w[0].x == w[1].x).map(|w| (w[1].y - w[0].y).abs());
            if sides.is_empty() || apart.fold(f64::MAX, f64::min) < self.side.diameter + self.side.diameter.max(CLEAR) - 1e-9 {
                return Err(Refusal::BarsDoNotFit);
            }
            rows.push(BarRow { kind: BarKind::Side, diameter: self.side.diameter, count: sides.len() as u32, length: straight, shape: BarShape::Straight, extra: None, area: None });
        }
        rows.extend(blocks.iter().map(|b| self.stirrup_row(*b, false, self.stirrup, count)));
        Ok(rows)
    }

    /// The bars of a basket in block `b`, `height` high, but its stirrups: what each is, its
    /// diameter, and its centre line through its corners (the section's axes, and up).
    fn basket_bars(&self, b: SectionBlock, height: f64) -> Vec<(BarKind, f64, Vec<glam::DVec3>)> {
        use glam::DVec3;
        let inset = self.cover + self.stirrup;
        let long_x = b.1.x - b.0.x >= b.1.y - b.0.y;
        // the ends of the bars in the underside stand up to under the top bars
        let leg = height - 2.0 * self.cover - self.bottom.diameter - self.side.diameter - 2.0 * self.top.diameter;
        // along the longer side, or across it: the bars `off` from the sides they lie beside
        let mut all = Vec::new();
        let mut lay = |kind: BarKind, bars: Bars, along: bool, off: f64, z: f64, up: f64| {
            let (from, to, first, last) = if along == long_x { (b.0.x, b.1.x, b.0.y, b.1.y) } else { (b.0.y, b.1.y, b.0.x, b.1.x) };
            let half = bars.diameter / 2.0;
            let (from, to, first, last) = (from + inset + half, to - inset - half, first + inset + off + half, last - inset - off - half);
            for i in 0..bars.count {
                let at = if bars.count == 1 { (first + last) / 2.0 } else { first + (last - first) * f64::from(i) / f64::from(bars.count - 1) };
                let point = |s: f64, z: f64| if along == long_x { DVec3::new(s, at, z) } else { DVec3::new(at, s, z) };
                let mut path = vec![point(from, z), point(to, z)];
                if up > crate::LINEAR_TOLERANCE {
                    path.insert(0, point(from, z + up));
                    path.push(point(to, z + up));
                }
                all.push((kind, bars.diameter, path));
            }
        };
        let (bottom, across, top) = (self.bottom, self.side, self.top);
        let of = |bars: Bars| if bars.count > 0 { bars.diameter } else { 0.0 };
        // the legs of the one row stand between those of the other
        lay(BarKind::Top, top, true, 0.0, height - self.cover - top.diameter / 2.0, 0.0);
        lay(BarKind::Bottom, bottom, true, of(across), self.cover + bottom.diameter / 2.0, leg);
        lay(BarKind::Side, across, false, of(bottom), self.cover + of(bottom) + across.diameter / 2.0, leg);
        lay(BarKind::Top, top, false, 0.0, height - self.cover - 1.5 * top.diameter, 0.0);
        all
    }

    /// The rows of a basket: its top bars along it, those in its underside along it and across,
    /// its stirrups, and its top bars across.
    fn basket_rows(&self, blocks: &[SectionBlock], round: bool, height: f64) -> Result<Vec<BarRow>, Refusal> {
        let [block] = blocks else { return Err(Refusal::NotRectangular) };
        if round {
            return Err(Refusal::NotRectangular);
        }
        let inside = (block.1 - block.0).min_element() - 2.0 * (self.cover + self.stirrup + self.bottom.diameter + self.side.diameter);
        let high = height - 2.0 * self.cover - self.bottom.diameter - self.side.diameter - 2.0 * self.top.diameter;
        if inside <= crate::LINEAR_TOLERANCE || high <= crate::LINEAR_TOLERANCE {
            return Err(Refusal::BarsDoNotFit);
        }
        let all = self.basket_bars(*block, height);
        let mut rows: Vec<BarRow> = Vec::new();
        for (n, (kind, bars)) in [(BarKind::Top, self.top), (BarKind::Bottom, self.bottom), (BarKind::Side, self.side), (BarKind::Top, self.top)].into_iter().enumerate() {
            if n == 3 {
                let count = self.stirrups(height).len() as u32;
                rows.push(self.stirrup_row(*block, false, self.stirrup, count));
            }
            if bars.count == 0 {
                continue;
            }
            let own: Vec<_> = all.iter().filter(|b| b.0 == kind).skip(if n == 3 { bars.count as usize } else { 0 }).take(bars.count as usize).collect();
            if own.windows(2).any(|w| w[0].2[0].distance(w[1].2[0]) < bars.diameter + bars.diameter.max(CLEAR) - 1e-9) {
                return Err(Refusal::BarsDoNotFit);
            }
            let path = &own[0].2;
            let legs: Vec<f64> = path.windows(2).map(|w| w[0].distance(w[1])).collect();
            let shape = if legs.len() == 3 { BarShape::Hairpin(legs[0], legs[1]) } else { BarShape::Straight };
            rows.push(BarRow { kind, diameter: bars.diameter, count: bars.count, length: legs.iter().sum(), shape, extra: None, area: None });
        }
        Ok(rows)
    }

    /// The straight pieces of the bars of a basket, in the frame `axes` of its member; none of a
    /// member that has a cage.
    fn basket_legs(&self, blocks: &[SectionBlock], axes: &crate::solid::Axes, length: f64) -> Vec<BarLine> {
        let Some(block) = blocks.first().filter(|_| self.basket) else { return Vec::new() };
        let place = |p: glam::DVec3| axes.point(p.truncate()) + axes.z * p.z;
        self.basket_bars(*block, length)
            .into_iter()
            .flat_map(|(kind, diameter, path)| path.windows(2).map(|w| BarLine { a: place(w[0]), b: place(w[1]), diameter, stirrup: false, kind }).collect::<Vec<_>>())
            .collect()
    }

    /// `count` stirrups round block `b`: each on its centre line, and its two hooks.
    fn stirrup_row(&self, b: SectionBlock, round: bool, diameter: f64, count: u32) -> BarRow {
        let size = b.1 - b.0 - glam::DVec2::splat(2.0 * self.cover + diameter);
        if round {
            return BarRow { kind: BarKind::Stirrup, diameter, count, length: std::f64::consts::PI * size.x + 2.0 * HOOK_DIAMETERS * diameter, shape: BarShape::Hoop(size.x), extra: None, area: None };
        }
        BarRow { kind: BarKind::Stirrup, diameter, count, length: 2.0 * (size.x + size.y) + 2.0 * HOOK_DIAMETERS * diameter, shape: BarShape::Stirrup(size.x, size.y), extra: None, area: None }
    }

    /// The bars of the top row and of the bottom row in their blocks.
    fn usual_bars(&self, blocks: &[SectionBlock]) -> Vec<(glam::DVec2, f64)> {
        let inset = self.cover + self.stirrup;
        let mut centres = Vec::new();
        for (bars, (lo, hi), top) in [(self.top, highest(blocks), true), (self.bottom, blocks[0], false)] {
            let half = bars.diameter / 2.0;
            let y = if top { hi.y - inset - half } else { lo.y + inset + half };
            let (first, last) = (lo.x + inset + half, hi.x - inset - half);
            for i in 0..bars.count {
                let x = if bars.count == 1 { (first + last) / 2.0 } else { first + (last - first) * f64::from(i) / f64::from(bars.count - 1) };
                centres.push((glam::DVec2::new(x, y), bars.diameter));
            }
        }
        centres
    }

    /// The bars up both sides of the block that reaches lowest, between the rows of its bottom
    /// and of its top bars; those of one side after those of the other. One that has no room
    /// beside a bar in a corner of a stepped section is left out.
    fn side_bars(&self, blocks: &[SectionBlock]) -> Vec<glam::DVec2> {
        if self.side.count == 0 {
            return Vec::new();
        }
        let (lo, hi) = blocks[0];
        let inset = self.cover + self.stirrup;
        let half = self.side.diameter / 2.0;
        let (first, last) = (lo.y + inset + self.bottom.diameter / 2.0, hi.y - inset - self.top.diameter / 2.0);
        let mut taken = self.usual_bars(blocks);
        taken.extend(self.corner_bars(blocks).into_iter().map(|c| (c, self.corner)));
        [lo.x + inset + half, hi.x - inset - half]
            .into_iter()
            .flat_map(|x| (1..=self.side.count).map(move |i| glam::DVec2::new(x, first + (last - first) * f64::from(i) / f64::from(self.side.count + 1))))
            .filter(|at| taken.iter().all(|(c, d)| c.distance(*at) >= (d + self.side.diameter) / 2.0))
            .collect()
    }

    /// Every usual bar along the member: its place in the section, its diameter and what it is.
    fn placed(&self, (blocks, round): (&[SectionBlock], bool)) -> Vec<(glam::DVec2, f64, BarKind)> {
        // (nothing stands up in a basket but the ends of its bars)
        if self.basket {
            return Vec::new();
        }
        if round {
            let (lo, hi) = blocks[0];
            let (middle, d, n) = ((lo + hi) / 2.0, self.bottom.diameter, self.bottom.count);
            let radius = (hi.x - lo.x) / 2.0 - self.cover - self.stirrup - d / 2.0;
            return (0..n).map(|i| (middle + radius * glam::DVec2::from_angle(std::f64::consts::TAU * f64::from(i) / f64::from(n)), d, BarKind::Bottom)).collect();
        }
        let usual = self.usual_bars(blocks).into_iter().enumerate().map(|(i, (c, d))| (c, d, if (i as u32) < self.top.count { BarKind::Top } else { BarKind::Bottom }));
        let corners = self.corner_bars(blocks).into_iter().map(|c| (c, self.corner, BarKind::Lying));
        let sides = self.side_bars(blocks).into_iter().map(|c| (c, self.side.diameter, BarKind::Side));
        usual.chain(corners).chain(sides).collect()
    }

    /// The corners of the stirrups of a stepped section without a bar of the top or the bottom
    /// row beside them: a bar lies in each.
    fn corner_bars(&self, blocks: &[SectionBlock]) -> Vec<glam::DVec2> {
        if blocks.len() < 2 {
            return Vec::new();
        }
        let mut have = self.usual_bars(blocks);
        let from = have.len();
        let inset = glam::DVec2::splat(self.cover + self.stirrup + self.corner / 2.0);
        for (lo, hi) in blocks {
            let (lo, hi) = (*lo + inset, *hi - inset);
            for at in [lo, glam::DVec2::new(hi.x, lo.y), hi, glam::DVec2::new(lo.x, hi.y)] {
                if have.iter().all(|(c, d)| c.distance(at) >= (d + self.corner) / 2.0 + CLEAR) {
                    have.push((at, self.corner));
                }
            }
        }
        have.split_off(from).into_iter().map(|(at, _)| at).collect()
    }

    /// The stirrups along a member `length` long: each its place along it, its diameter, and the
    /// ring its centre line makes. Those of a stepped section stand beside each other.
    pub fn stirrup_rings(&self, profile: &Profile, length: f64, extras: &[Extra]) -> Vec<(f64, f64, Option<usize>, Vec<glam::DVec2>)> {
        let (blocks, round) = caged(profile).unwrap_or_default();
        self.rings((&blocks, round), length, extras, &[]).into_iter().map(|(s, d, k, _, ring)| (s, d, k, ring)).collect()
    }

    /// As [`Reinforcement::stirrup_rings`], each with the block it is round (after the extra it is
    /// of), and only as high as `tongues` leave.
    fn rings(&self, (blocks, is_round): (&[SectionBlock], bool), length: f64, extras: &[Extra], tongues: &[Tongue]) -> Vec<(f64, f64, Option<usize>, usize, Vec<glam::DVec2>)> {
        if is_round {
            let (lo, hi) = blocks[0];
            let circle = |d: f64| {
                let radius = (hi.x - lo.x - d) / 2.0 - self.cover;
                (0..ROUND_SIDES).map(|i| (lo + hi) / 2.0 + radius * glam::DVec2::from_angle(std::f64::consts::TAU * i as f64 / ROUND_SIDES as f64)).collect()
            };
            return self.stirrups_in(length, extras).into_iter().map(|(s, d, k)| (s, d, k, 0, circle(d))).collect();
        }
        let ring = |(lo, hi): SectionBlock, diameter: f64| {
            let inset = glam::DVec2::splat(self.cover + diameter / 2.0);
            let (lo, hi) = (lo + inset, hi - inset);
            [lo, glam::DVec2::new(hi.x, lo.y), hi, glam::DVec2::new(lo.x, hi.y)]
        };
        let middle = (blocks.len() as f64 - 1.0) / 2.0;
        self.stirrups_in(length, extras).into_iter().flat_map(|(s, d, k)| {
            let round = |(i, b): (usize, &SectionBlock)| {
                let (at, [mut a, mut b, mut c, mut e]) = (s + (i as f64 - middle) * d, ring(*b, d));
                let (lo, hi) = self.upright((at, d), (a.y, c.y), length, tongues)?;
                (a.y, b.y, c.y, e.y) = (lo, lo, hi, hi);
                Some((at, d, k, i, vec![a, b, c, e]))
            };
            blocks.iter().enumerate().filter_map(round).collect::<Vec<_>>()
        }).collect()
    }

    /// Where the bars along the member lie in its section (the profile's own axes): the centre
    /// and the diameter of each, the top row first, each row spread evenly between the
    /// stirrup's legs (one bar alone in the middle); then those in the corners of a stepped
    /// section, then those up its sides. Refused as [`Reinforcement::bars`].
    pub fn centres(&self, profile: &Profile) -> Result<Vec<(glam::DVec2, f64)>, Refusal> {
        self.bars(profile, 1.0 + 2.0 * self.cover)?;
        Ok(self.placed_in(profile).into_iter().map(|(c, d, _)| (c, d)).collect())
    }

    fn placed_in(&self, profile: &Profile) -> Vec<(glam::DVec2, f64, BarKind)> {
        caged(profile).map(|(blocks, round)| self.placed((&blocks, round))).unwrap_or_default()
    }

    /// Where the stirrups stand along a member `length` long with `extras`: its usual ones (see
    /// [`Reinforcement::stirrups`]) outside every stretch of stirrups drawn, and in each stretch
    /// its own, their spacing apart in the middle of the stretch. Each with its diameter and
    /// the extra it is of (`None`: a usual one).
    pub fn stirrups_in(&self, length: f64, extras: &[Extra]) -> Vec<(f64, f64, Option<usize>)> {
        let ends = (self.cover, length - self.cover);
        let stretches: Vec<(usize, f64, f64, f64, f64)> = extras
            .iter()
            .enumerate()
            .filter_map(|(k, e)| match *e {
                Extra::Stirrups { from, to, diameter, spacing, .. } => Some((k, from.min(to).max(ends.0), from.max(to).min(ends.1), diameter, spacing)),
                _ => None,
            })
            .filter(|(_, lo, hi, _, spacing)| hi > lo && *spacing > crate::LINEAR_TOLERANCE)
            .collect();
        let mut all: Vec<(f64, f64, Option<usize>)> = self.stirrups(length).into_iter().filter(|s| !stretches.iter().any(|(_, lo, hi, _, _)| *s >= lo - 1e-9 && *s <= hi + 1e-9)).map(|s| (s, self.stirrup, None)).collect();
        for (k, lo, hi, diameter, spacing) in stretches {
            let count = ((hi - lo) / spacing + 1e-9).floor() as usize + 1;
            let first = lo + (hi - lo - (count - 1) as f64 * spacing) / 2.0;
            // (where stretches overlap or meet, no two in the same place)
            let free: Vec<f64> = (0..count).map(|i| first + i as f64 * spacing).filter(|s| !all.iter().any(|(o, d, of)| of.is_some() && (s - o).abs() < (d + diameter) / 2.0 - 1e-9)).collect();
            all.extend(free.into_iter().map(|s| (s, diameter, Some(k))));
        }
        let drawn: Vec<(f64, f64)> = all.iter().filter(|s| s.2.is_some()).map(|s| (s.0, s.1)).collect();
        all.retain(|(s, d, of)| of.is_some() || !drawn.iter().any(|(o, thick)| (s - o).abs() < (d + thick) / 2.0 - 1e-9));
        all
    }

    /// The bars drawn besides the usual ones along a member `length` long with section
    /// `profile`: of every stretch of bars of `extras`, each bar's place in the section (a row
    /// inside the usual bars, spread as they are), its diameter, where it starts and ends along
    /// the member (inside the cover), and the extra it is of.
    pub fn extra_bars(&self, profile: &Profile, length: f64, extras: &[Extra]) -> Vec<(usize, glam::DVec2, f64, f64, f64)> {
        let Some(blocks) = section_blocks(profile) else { return Vec::new() };
        let inset = self.cover + self.stirrup;
        let mut bars = Vec::new();
        for (k, e) in extras.iter().enumerate() {
            let Extra::Bars { from, to, count, diameter, top, .. } = *e else { continue };
            let (start, end) = (from.min(to).max(self.cover), from.max(to).min(length - self.cover));
            if end <= start {
                continue;
            }
            let usual = if top { self.top } else { self.bottom };
            let (lo, hi) = if top { highest(&blocks) } else { blocks[0] };
            let inside = inset + if usual.count > 0 { usual.diameter + diameter.max(CLEAR) } else { 0.0 } + diameter / 2.0;
            let y = if top { hi.y - inside } else { lo.y + inside };
            let (first, last) = (lo.x + inset + diameter / 2.0, hi.x - inset - diameter / 2.0);
            for i in 0..count {
                let x = if count == 1 { (first + last) / 2.0 } else { first + (last - first) * f64::from(i) / f64::from(count - 1) };
                bars.push((k, glam::DVec2::new(x, y), diameter, start, end));
            }
        }
        bars
    }

    /// Where a bar of diameter `d` at height `y` of the section, from `start` to `end` along a
    /// member `length` long, runs where only `tongues` are left at its ends: on into a tongue
    /// that has room for it, else no further than the cover before the cut.
    pub fn run(&self, (y, d): (f64, f64), (start, end): (f64, f64), length: f64, tongues: &[Tongue]) -> (f64, f64) {
        let (mut a, mut b) = (start, end);
        for t in tongues {
            let fits = y - d / 2.0 >= t.lo + self.cover - 1e-6 && y + d / 2.0 <= t.hi - self.cover + 1e-6;
            match (t.first(length), fits) {
                (true, true) if start <= self.cover + 1e-9 => a = t.from + self.cover,
                (true, false) => a = a.max(t.to + self.cover),
                (false, true) if end >= length - self.cover - 1e-9 => b = t.to - self.cover,
                (false, false) => b = b.min(t.from - self.cover),
                _ => {}
            }
        }
        (a, b)
    }

    /// The heights a stirrup of diameter `d` at `s` along the member reaches of `lo` to `hi` (its
    /// centre line) where only `tongues` are left; `None` where no stirrup goes in.
    pub fn upright(&self, (s, d): (f64, f64), (mut lo, mut hi): (f64, f64), length: f64, tongues: &[Tongue]) -> Option<(f64, f64)> {
        let mut clipped = false;
        for t in tongues {
            let inside = if t.first(length) { s - d / 2.0 < t.to + self.cover } else { s + d / 2.0 > t.from - self.cover };
            if inside {
                clipped = true;
                lo = lo.max(t.lo + self.cover + d / 2.0);
                hi = hi.min(t.hi - self.cover - d / 2.0);
            }
        }
        (!clipped || hi - lo >= LEAST_STIRRUP).then_some((lo, hi))
    }

    /// As [`Reinforcement::rows`], for a member of which only `tongues` are left at its ends:
    /// bars that end before a cut are as short as they are made, and what is made in more than
    /// one size has a row for each size after the usual rows.
    pub fn rows_cut(&self, profile: &Profile, length: f64, extras: &[Extra], tongues: &[Tongue]) -> Result<Vec<BarRow>, Refusal> {
        let mut rows = self.rows(profile, length, extras)?;
        if tongues.is_empty() {
            return Ok(rows);
        }
        let (blocks, round) = caged(profile).ok_or(Refusal::NotRectangular)?;
        // (what stands round is not cut lower)
        if round {
            return Ok(rows);
        }
        let usual = self.usual_bars(&blocks);
        let whole = (self.cover, length - self.cover);
        let long = |y: f64, d: f64, run: (f64, f64)| {
            let (a, b) = self.run((y, d), run, length, tongues);
            (b - a).max(0.0)
        };
        // sizes that differ by less than a millimetre are one
        fn into_sizes<T: Copy>(all: impl Iterator<Item = T>, same: impl Fn(T, T) -> bool) -> Vec<(T, u32)> {
            let mut sizes: Vec<(T, u32)> = Vec::new();
            for one in all {
                match sizes.iter_mut().find(|(o, _)| same(*o, one)) {
                    Some((_, n)) => *n += 1,
                    None => sizes.push((one, 1)),
                }
            }
            sizes
        }
        let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
        let extra_bars = self.extra_bars(profile, length, extras);
        let mut drawn = extras.iter().enumerate().filter(|(_, e)| matches!(e, Extra::Bars { .. })).map(|(k, _)| k);
        let rings = self.rings((&blocks, false), length, extras, tongues);
        // the rows of stirrups stand in this order: of a block at the usual places, then of a
        // block in each stretch
        let mut stands: Vec<Option<usize>> = Vec::new();
        for ring in &rings {
            if !stands.contains(&ring.2) {
                stands.push(ring.2);
            }
        }
        stands.sort_unstable();
        let mut stirrups = stands.into_iter().flat_map(|k| (0..blocks.len()).map(move |i| (k, i)));
        let mut more = Vec::new();
        for row in &mut rows {
            match row.kind {
                BarKind::Top => row.length = usual.first().map_or(row.length, |(c, d)| long(c.y, *d, whole)),
                BarKind::Bottom => row.length = usual.last().map_or(row.length, |(c, d)| long(c.y, *d, whole)),
                BarKind::Lying | BarKind::Side => {
                    let (bars, d) = if row.kind == BarKind::Side { (self.side_bars(&blocks), self.side.diameter) } else { (self.corner_bars(&blocks), self.corner) };
                    let sizes = into_sizes(bars.iter().map(|c| long(c.y, d, whole)), near);
                    for (n, (length, count)) in sizes.into_iter().enumerate() {
                        if n == 0 { (row.length, row.count) = (length, count) } else { more.push(BarRow { length, count, ..row.clone() }) }
                    }
                }
                BarKind::Extra => {
                    if let Some((_, c, d, from, to)) = drawn.next().and_then(|k| extra_bars.iter().find(|b| b.0 == k)) {
                        row.length = long(c.y, *d, (*from, *to));
                    }
                }
                BarKind::Stirrup => {
                    let Some((k, i)) = stirrups.next() else { continue };
                    let sizes = into_sizes(rings.iter().filter(|r| (r.2, r.3) == (k, i)).map(|r| (r.4[2].x - r.4[0].x, r.4[2].y - r.4[0].y)), |a, b| near(a.0, b.0) && near(a.1, b.1));
                    let made = |(x, y): (f64, f64), count: u32| BarRow { count, length: 2.0 * (x + y) + 2.0 * HOOK_DIAMETERS * row.diameter, shape: BarShape::Stirrup(x, y), ..row.clone() };
                    // the whole ones first
                    let mut sizes: Vec<BarRow> = sizes.into_iter().map(|(size, count)| made(size, count)).collect();
                    sizes.sort_by(|a, b| b.length.total_cmp(&a.length));
                    let mut sizes = sizes.into_iter();
                    if let Some(first) = sizes.next() {
                        *row = first;
                    }
                    more.extend(sizes);
                }
                _ => {}
            }
        }
        rows.extend(more);
        rows.retain(|r| r.count > 0 && r.length > crate::LINEAR_TOLERANCE);
        Ok(rows)
    }

    /// The bars of a member with `extras`, as its bar schedule lists them: those of
    /// [`Reinforcement::bars`], its usual stirrups only where no stretch of stirrups stands
    /// instead, then a row for every stretch of stirrups and of bars. Refused as
    /// [`Reinforcement::bars`], and when an extra has a size that is not positive, lies outside
    /// the member, or its bars do not fit beside each other.
    pub fn rows(&self, profile: &Profile, length: f64, extras: &[Extra]) -> Result<Vec<BarRow>, Refusal> {
        let mut rows = self.bars(profile, length)?;
        let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
        let stirrups = self.stirrups_in(length, extras);
        let usual = stirrups.iter().filter(|s| s.2.is_none()).count() as u32;
        rows.iter_mut().filter(|r| r.kind == BarKind::Stirrup).for_each(|r| r.count = usual);
        rows.retain(|r| r.count > 0);
        let (blocks, round) = caged(profile).ok_or(Refusal::NotRectangular)?;
        let extra_bars = self.extra_bars(profile, length, extras);
        for (k, e) in extras.iter().enumerate() {
            match *e {
                Extra::Stirrups { from, to, diameter, spacing, .. } => {
                    let inside = from.max(to).min(length - self.cover) > from.min(to).max(self.cover);
                    if !positive(diameter) || !positive(spacing) || !inside {
                        return Err(Refusal::NotPositive);
                    }
                    // (all of them may stand where those of another stretch do already)
                    let count = stirrups.iter().filter(|s| s.2 == Some(k)).count() as u32;
                    if count == 0 {
                        continue;
                    }
                    if blocks.iter().any(|b| !positive((b.1 - b.0).min_element() - 2.0 * self.cover - diameter)) {
                        return Err(Refusal::BarsDoNotFit);
                    }
                    rows.extend(blocks.iter().map(|b| BarRow { extra: Some(k), ..self.stirrup_row(*b, round, diameter, count) }));
                }
                Extra::Bars { count, diameter, top, .. } => {
                    let Some(&(_, _, _, start, end)) = extra_bars.iter().find(|b| b.0 == k) else { return Err(Refusal::NotPositive) };
                    if !positive(diameter) {
                        return Err(Refusal::NotPositive);
                    }
                    let (lo, hi) = if top { highest(&blocks) } else { blocks[0] };
                    let inner = hi.x - lo.x - 2.0 * (self.cover + self.stirrup);
                    if f64::from(count) * diameter + f64::from(count - 1) * diameter.max(CLEAR) > inner + 1e-9 {
                        return Err(Refusal::BarsDoNotFit);
                    }
                    rows.push(BarRow { kind: BarKind::Extra, diameter, count, length: end - start, shape: BarShape::Straight, extra: Some(k), area: None });
                }
                Extra::Line { .. } | Extra::Starters { .. } | Extra::HeadHairpins { .. } => {}
            }
        }
        Ok(rows)
    }

    /// The bars as solids in a member's own frame, with its `extras`: every bar along it a
    /// round rod inside the cover at both ends, every stirrup a round rod bent round the section
    /// with its corners round the mandrel (its hooks are not made).
    /// Refused as [`Reinforcement::rows`].
    pub fn solids(&self, member: &crate::element::LinearDef, extras: &[Extra]) -> Result<Vec<(BarKind, crate::Solid)>, Refusal> {
        self.solids_cut(member, extras, &[])
    }

    /// As [`Reinforcement::solids`], for a member of which only `tongues` are left at its ends.
    pub fn solids_cut(&self, member: &crate::element::LinearDef, extras: &[Extra], tongues: &[Tongue]) -> Result<Vec<(BarKind, crate::Solid)>, Refusal> {
        use crate::solid::{Axes, Solid};
        let profile = member.profile.profile()?;
        let (axes, length) = crate::element::linear_axes(member)?;
        self.rows(&profile, length, extras)?;
        let mut solids = Vec::new();
        let (blocks, round) = caged(&profile).unwrap_or_default();
        for (_, centre, diameter, start, end) in self.extra_bars(&profile, length, extras) {
            let (start, end) = self.run((centre.y, diameter), (start, end), length, tongues);
            if end - start < CLEAR {
                continue;
            }
            let at = Axes { origin: axes.point(centre) + axes.z * start, ..axes };
            solids.push((BarKind::Extra, Solid::extrude(&Profile::circle(diameter)?, &at, end - start)?));
        }
        for (centre, diameter, kind) in self.placed((&blocks, round)) {
            let (start, end) = self.run((centre.y, diameter), (self.cover, length - self.cover), length, tongues);
            let at = Axes { origin: axes.point(centre) + axes.z * start, ..axes };
            solids.push((kind, Solid::extrude(&Profile::circle(diameter)?, &at, end - start)?));
        }
        for leg in self.basket_legs(&blocks, &axes, length) {
            let way = leg.b - leg.a;
            let side = if way.cross(axes.z).length_squared() > 1e-12 { axes.z } else { axes.x };
            solids.push((leg.kind, Solid::extrude(&Profile::circle(leg.diameter)?, &Axes::new(leg.a, side, way)?, way.length())?));
        }
        for (s, diameter, _, _, ring) in self.rings((&blocks, round), length, extras, tongues) {
            if round {
                let middle = (blocks[0].0 + blocks[0].1) / 2.0;
                let grown = |out: f64| ring.iter().map(|p| *p + (*p - middle).normalize() * out).collect::<Vec<_>>();
                let hoop = Profile::new(grown(diameter / 2.0), vec![grown(-diameter / 2.0)])?;
                let at = Axes { origin: axes.origin + axes.z * (s - diameter / 2.0), ..axes };
                solids.push((BarKind::Stirrup, Solid::extrude(&hoop, &at, diameter)?));
                continue;
            }
            let (lo, hi) = (ring[0], ring[2]);
            let at = Axes { origin: axes.point((lo + hi) / 2.0) + axes.z * s, ..axes };
            solids.push((BarKind::Stirrup, stirrup_solid(&at, hi - lo, diameter)?));
        }
        Ok(solids)
    }

    /// The centre lines of the bars [`Reinforcement::solids`] makes, in the member's own frame:
    /// a line for every bar along it, and four for every stirrup (the middle of its sides).
    /// For drawings that show bars by signs. Refused as [`Reinforcement::rows`].
    /// Where only `tongues` are left of its ends, they stay in those.
    pub fn lines(&self, member: &crate::element::LinearDef, extras: &[Extra], tongues: &[Tongue]) -> Result<Vec<BarLine>, Refusal> {
        let profile = member.profile.profile()?;
        let (axes, length) = crate::element::linear_axes(member)?;
        self.rows(&profile, length, extras)?;
        let (blocks, round) = caged(&profile).unwrap_or_default();
        let mut lines = Vec::new();
        for (_, centre, diameter, start, end) in self.extra_bars(&profile, length, extras) {
            let (start, end) = self.run((centre.y, diameter), (start, end), length, tongues);
            lines.push(BarLine { a: axes.point(centre) + axes.z * start, b: axes.point(centre) + axes.z * end, diameter, stirrup: false, kind: BarKind::Extra });
        }
        for (centre, diameter, kind) in self.placed((&blocks, round)) {
            let (start, end) = self.run((centre.y, diameter), (self.cover, length - self.cover), length, tongues);
            lines.push(BarLine { a: axes.point(centre) + axes.z * start, b: axes.point(centre) + axes.z * end, diameter, stirrup: false, kind });
        }
        lines.extend(self.basket_legs(&blocks, &axes, length));
        for (s, diameter, _, _, ring) in self.rings((&blocks, round), length, extras, tongues) {
            for i in 0..ring.len() {
                lines.push(BarLine { a: axes.point(ring[i]) + axes.z * s, b: axes.point(ring[(i + 1) % ring.len()]) + axes.z * s, diameter, stirrup: true, kind: BarKind::Stirrup });
            }
        }
        Ok(lines)
    }

    /// Where the stirrups stand along a member `length` long, from its start: as many as
    /// [`Reinforcement::bars`] counts, their spacing apart and in the middle of the length
    /// inside the cover. Empty where that length is not positive.
    pub fn stirrups(&self, length: f64) -> Vec<f64> {
        let straight = length - 2.0 * self.cover;
        if !(straight > 0.0 && self.spacing > crate::LINEAR_TOLERANCE) {
            return Vec::new();
        }
        let count = (straight / self.spacing + 1e-9).floor() as u32 + 1;
        let first = self.cover + (straight - f64::from(count - 1) * self.spacing) / 2.0;
        (0..count).map(|i| first + f64::from(i) * self.spacing).collect()
    }
}

/// What a cut leaves of a member near one of its ends: from `from` to `to` along it (metres from
/// its start; before the start or past the end where it reaches on there) only the concrete
/// between the heights `lo` and `hi` of its section is left, as in beams halved onto each other;
/// nothing where those are one, as of a beam cut off at the side of another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tongue {
    pub from: f64,
    pub to: f64,
    pub lo: f64,
    pub hi: f64,
    /// Where the cut stops on the member's line: a cut askew reaches further at one side of it.
    pub cut: f64,
}

impl Tongue {
    /// Whether anything is left there.
    pub fn is_left(&self) -> bool {
        self.hi > self.lo
    }

    /// Whether it is at the start of a member `length` long.
    fn first(&self, length: f64) -> bool {
        self.from + self.to < length
    }
}

/// A stirrup clipped shorter than this is left out (metres).
const LEAST_STIRRUP: f64 = 0.06;

/// A net: bars of one diameter, `spacing` apart, both ways (metres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Net {
    pub diameter: f64,
    pub spacing: f64,
}

/// The reinforcement of a slab or a wall: a net in its bottom and, when given, one in its top
/// (a wall: in its face on the left walking from its start to its end, and in the one on the
/// right), each `cover` inside the concrete (metres).
///
/// A first measure of it, as a member's: the bars are straight, run along the longest side and
/// square to it, and end the cover from every edge and every opening, without laps, hooks or
/// bends; an edge that bows is taken by its chords.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Nets {
    /// A cover of their own on every face, instead of that of their element (see [`Cover`]). An
    /// earlier file always has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<f64>,
    pub bottom: Net,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Net>,
    /// A wall with openings: cages round them instead of the nets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cages: Option<super::Cages>,
}

impl Default for Nets {
    /// Ø10 every 150 mm below and Ø8 every 150 mm on top, inside the cover of their element.
    fn default() -> Self {
        Self { cover: None, bottom: Net { diameter: 0.01, spacing: 0.15 }, top: Some(Net { diameter: 0.008, spacing: 0.15 }), cages: None }
    }
}

/// The centre line of a straight piece of a bar, where its element is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLine {
    pub a: glam::DVec3,
    pub b: glam::DVec3,
    pub diameter: f64,
    /// A side of a stirrup, else (a piece of) a bar.
    pub stirrup: bool,
    pub kind: BarKind,
}

/// A bar of a net, in the plane of its slab (in plan) or its wall (along it and up from its
/// base).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetBar {
    /// Of the top net, else of the bottom one.
    pub top: bool,
    /// Square to the longest side, else along it.
    pub cross: bool,
    pub a: glam::DVec2,
    pub b: glam::DVec2,
    /// How far its centre lies under the top face (a wall: inside the face on its right).
    pub depth: f64,
    pub diameter: f64,
    /// The line it was drawn with (an entry of the element's extras); `None`: a bar of a net.
    pub extra: Option<usize>,
    /// The area it is of (an entry of the element's bar areas).
    pub area: Option<usize>,
    /// A hairpin or a stirrup: how far under this leg its other leg lies. 0: a straight bar.
    pub drop: f64,
    /// What it is in the cages of a wall; `None`: no part of them.
    pub cage: Option<super::CagePart>,
}

impl NetBar {
    pub fn kind(&self) -> BarKind {
        match (self.cage, self.extra, self.top) {
            (Some(c), ..) if c.is_stirrup() => BarKind::Stirrup,
            (Some(super::CagePart::Pin), ..) | (None, Some(_), _) => BarKind::Extra,
            (Some(super::CagePart::Lying), ..) => BarKind::Lying,
            (Some(_), ..) => BarKind::Standing,
            (None, None, true) => BarKind::NetTop,
            (None, None, false) => BarKind::NetBottom,
        }
    }

    /// Whether it goes round: a stirrup.
    pub fn is_closed(&self) -> bool {
        self.cage.is_some_and(|c| c.is_stirrup())
    }

    /// The length it is cut to: a hairpin's two legs and what joins them, a stirrup all round
    /// and its two hooks.
    pub fn length(&self) -> f64 {
        if self.is_closed() {
            return 2.0 * (self.a.distance(self.b) + self.drop) + 2.0 * HOOK_DIAMETERS * self.diameter;
        }
        if self.drop > 0.0 { 2.0 * self.a.distance(self.b) + self.drop } else { self.a.distance(self.b) }
    }
}

/// Where the line through `origin` along `u` (a unit way) lies inside `rings` (an outline and
/// its holes): from and to, as distances along it, between every odd and even crossing.
pub(crate) fn spans(rings: &[&[glam::DVec2]], origin: glam::DVec2, u: glam::DVec2) -> Vec<(f64, f64)> {
    let v = u.perp();
    let at = origin.dot(v);
    let mut crossings: Vec<f64> = rings
        .iter()
        .flat_map(|ring| (0..ring.len()).map(move |k| (ring[k], ring[(k + 1) % ring.len()])))
        .filter(|(p, q)| (p.dot(v) <= at) != (q.dot(v) <= at))
        .map(|(p, q)| p.dot(u) + (q.dot(u) - p.dot(u)) * (at - p.dot(v)) / (q.dot(v) - p.dot(v)) - origin.dot(u))
        .collect();
    crossings.sort_by(f64::total_cmp);
    crossings.chunks_exact(2).map(|pair| (pair[0], pair[1])).collect()
}

/// A slab or a wall as its nets lie in it: its outline (bowed edges in chords, with the side of
/// the element each is of), its holes and how thick it is.
pub(super) struct Plate {
    pub(super) outline: Vec<glam::DVec2>,
    sides: Vec<usize>,
    pub(super) holes: Vec<Vec<glam::DVec2>>,
    pub(super) thickness: f64,
}

impl Plate {
    /// The way its first bars run: along the longest side of its outline.
    pub(super) fn along(&self) -> Result<glam::DVec2, Refusal> {
        let n = self.outline.len();
        (0..n).map(|i| self.outline[(i + 1) % n] - self.outline[i]).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).and_then(|d| d.try_normalize()).ok_or(Refusal::Degenerate)
    }

    /// Where a bar `diameter` thick through `origin` along `u` can lie: in the outline and out of
    /// every hole (which may overlap, or reach past the outline), and nowhere nearer an edge than
    /// its cover, measured square to that edge: at a sloping one, and beside one it passes.
    pub(super) fn room(&self, cover: &Cover, origin: glam::DVec2, u: glam::DVec2, diameter: f64) -> Vec<(f64, f64)> {
        let mut room = spans(&[&self.outline], origin, u);
        for hole in &self.holes {
            spans(&[hole], origin, u).into_iter().for_each(|taken| take(&mut room, taken));
        }
        for (a, b, cover) in self.edges(cover) {
            if let Some(near) = near_edge(a - origin, b - origin, u, diameter / 2.0, cover) {
                take(&mut room, near);
            }
        }
        room
    }

    /// Where a bar of a net lies that is meant at `at` along `v`, square to its way `u`, and the
    /// room it has there: a bar that passes just beside an edge of a hole or of an inner corner
    /// is laid aside as far as the cover asks, no further than that and than half the `spacing`,
    /// where it is longer there than broken off.
    pub(super) fn beside(&self, cover: &Cover, (u, v): (glam::DVec2, glam::DVec2), at: f64, diameter: f64, spacing: f64) -> (f64, Vec<(f64, f64)>) {
        let long = |room: &[(f64, f64)]| room.iter().map(|(from, to)| (to - from).max(0.0)).sum::<f64>();
        let mut best = (at, self.room(cover, v * at, u, diameter));
        for (a, b, cover_here) in self.edges(cover) {
            let (s, clear) = (a.dot(v), cover_here + diameter / 2.0);
            if (b.dot(v) - s).abs() > 1e-6 || (s - at).abs() > clear - 1e-6 {
                continue;
            }
            for other in [s - clear, s + clear] {
                if (other - at).abs() <= clear.min(spacing / 2.0) + 1e-6 {
                    let room = self.room(cover, v * other, u, diameter);
                    if long(&room) > long(&best.1) + 1e-6 {
                        best = (other, room);
                    }
                }
            }
        }
        best
    }

    /// Every edge of the outline and of the holes, with the cover inside it: that of its side,
    /// round a hole that of the sides.
    fn edges<'a>(&'a self, cover: &'a Cover) -> impl Iterator<Item = (glam::DVec2, glam::DVec2, f64)> + 'a {
        fn round(ring: &[glam::DVec2]) -> impl Iterator<Item = (usize, glam::DVec2, glam::DVec2)> + '_ {
            (0..ring.len()).map(move |k| (k, ring[k], ring[(k + 1) % ring.len()]))
        }
        let sides = round(&self.outline).map(move |(k, a, b)| (a, b, cover.at_side(self.sides[k])));
        sides.chain(self.holes.iter().flat_map(move |hole| round(hole).map(move |(_, a, b)| (a, b, cover.side))))
    }

    /// The cover inside the edges that lie furthest along `v`, all of them at `at`: the
    /// largest where there are more; that of the sides where only a corner lies there.
    pub(super) fn cover_beside(&self, cover: &Cover, v: glam::DVec2, at: f64) -> f64 {
        let n = self.outline.len();
        let there = |p: glam::DVec2| (p.dot(v) - at).abs() < 1e-6;
        (0..n).filter(|&k| there(self.outline[k]) && there(self.outline[(k + 1) % n])).map(|k| cover.at_side(self.sides[k])).reduce(f64::max).unwrap_or(cover.side)
    }
}

/// Takes `taken` out of the stretches `room`.
pub(super) fn take(room: &mut Vec<(f64, f64)>, taken: (f64, f64)) {
    *room = std::mem::take(room)
        .into_iter()
        .flat_map(|(from, to)| if taken.1 <= from || taken.0 >= to { [Some((from, to)), None] } else { [(taken.0 > from).then_some((from, taken.0)), (taken.1 < to).then_some((taken.1, to))] })
        .flatten()
        .collect();
}

/// The stretch along `u` of a bar through the origin, `half` to each side of it, that lies
/// nearer the edge from `a` to `b` than `cover`; none where it keeps that all along.
fn near_edge(a: glam::DVec2, b: glam::DVec2, u: glam::DVec2, half: f64, cover: f64) -> Option<(f64, f64)> {
    let v = u.perp();
    // of a point of the edge: how far along the bar, how far aside
    let (p, q) = (glam::DVec2::new(a.dot(u), a.dot(v)), glam::DVec2::new(b.dot(u), b.dot(v)));
    let passes = if p.y * q.y <= 0.0 { 0.0 } else { p.y.abs().min(q.y.abs()) };
    if passes - half > cover - 1e-6 {
        return None;
    }
    // Round every point of the edge the cover reaches a circle far. The furthest it reaches along
    // the bar is from an end of the edge, from where the edge passes a side of the bar, or
    // beside the bar from where the circles run on along the edge.
    let way = (q - p).normalize_or_zero();
    let aside = [half, -half, half + cover * way.x.abs(), -half - cover * way.x.abs()];
    let passed = aside.into_iter().filter(|_| (q.y - p.y).abs() > 1e-12).map(|y| (y - p.y) / (q.y - p.y)).filter(|t| (0.0..=1.0).contains(t));
    [0.0, 1.0].into_iter().chain(passed).fold(None, |reach: Option<(f64, f64)>, t| {
        let c = p + (q - p) * t;
        let off = (c.y.abs() - half).max(0.0);
        if off > cover {
            return reach;
        }
        let far = (cover * cover - off * off).sqrt();
        Some(reach.map_or((c.x - far, c.x + far), |(lo, hi)| (lo.min(c.x - far), hi.max(c.x + far))))
    })
}

/// The rectangles `openings` take of a wall, along it and up from its base: two that overlap (a
/// window drawn over another) are one round both.
fn united(openings: &[crate::element::Opening]) -> Vec<(glam::DVec2, glam::DVec2)> {
    let mut all: Vec<(glam::DVec2, glam::DVec2)> = Vec::new();
    for o in openings {
        let mut one = (glam::DVec2::new(o.along, o.sill), glam::DVec2::new(o.along + o.width, o.sill + o.height));
        while let Some(k) = all.iter().position(|h| h.0.cmplt(one.1 + 1e-9).all() && one.0.cmplt(h.1 + 1e-9).all()) {
            let h = all.swap_remove(k);
            one = (one.0.min(h.0), one.1.max(h.1));
        }
        all.push(one);
    }
    all
}

/// A bar shorter than this is not made (metres).
pub(super) const SHORTEST: f64 = 0.1;

impl Nets {
    /// The bars of the nets in a plate of `outline` with `holes`, `thickness` thick: of each net
    /// the bars along the longest side of the outline, nearest the face, and those square to
    /// them inside these, every row spread in the middle of the room it has. Refused when a size
    /// is not positive or the nets do not fit in the thickness. `cover` is that of the element
    /// (its sides counted along the outline), which gives way to the nets' own.
    pub fn bars(&self, outline: &[glam::DVec2], holes: &[Vec<glam::DVec2>], thickness: f64, cover: &Cover) -> Result<Vec<NetBar>, Refusal> {
        self.within(&Plate { outline: outline.to_vec(), sides: (0..outline.len()).collect(), holes: holes.to_vec(), thickness }, &self.covers(cover), &[])
    }

    /// The covers the nets lie inside: their own on every face, else those of the element.
    pub fn covers(&self, element: &Cover) -> Cover {
        self.cover.map_or_else(|| element.clone(), Cover::even)
    }

    /// The nets in `plate`, kept out of each of `cuts`: a ring, and whether it is cut from the
    /// top net or the bottom one.
    fn within(&self, plate: &Plate, cover: &Cover, cuts: &[(bool, &[glam::DVec2])]) -> Result<Vec<NetBar>, Refusal> {
        let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
        let nets = [(false, Some(self.bottom)), (true, self.top)];
        let (outline, thickness) = (plate.outline.as_slice(), plate.thickness);
        if !cover.is_positive() || !positive(thickness) || nets.iter().any(|(_, n)| n.is_some_and(|n| !positive(n.diameter) || !positive(n.spacing))) {
            return Err(Refusal::NotPositive);
        }
        if cover.top + cover.bottom + 2.0 * self.bottom.diameter + self.top.map_or(0.0, |n| 2.0 * n.diameter) > thickness + 1e-9 {
            return Err(Refusal::BarsDoNotFit);
        }
        if outline.len() < 3 {
            return Err(Refusal::Degenerate);
        }
        let along = plate.along()?;
        let mut bars = Vec::new();
        for (top, net) in nets {
            let Some(net) = net else { continue };
            for cross in [false, true] {
                // `u` the way these bars run, `v` the way they are spread
                let (u, v) = if cross { (along.perp(), along) } else { (along, along.perp()) };
                let (lo, hi) = outline.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.dot(v)), hi.max(p.dot(v))));
                let (low, high) = (plate.cover_beside(cover, v, lo), plate.cover_beside(cover, v, hi));
                let room = hi - lo - low - high - net.diameter;
                if !positive(room) {
                    continue;
                }
                let count = (room / net.spacing + 1e-9).floor() as usize + 1;
                let first = lo + low + net.diameter / 2.0 + (room - (count - 1) as f64 * net.spacing) / 2.0;
                let inside = if top { cover.top } else { cover.bottom } + net.diameter * if cross { 1.5 } else { 0.5 };
                let depth = if top { inside } else { thickness - inside };
                for i in 0..count {
                    let (at, mut room) = plate.beside(cover, (u, v), first + i as f64 * net.spacing, net.diameter, net.spacing);
                    for (_, ring) in cuts.iter().filter(|c| c.0 == top) {
                        spans(&[ring], v * at, u).into_iter().for_each(|taken| take(&mut room, taken));
                    }
                    for (from, to) in room {
                        if to - from >= SHORTEST {
                            bars.push(NetBar { top, cross, a: u * from + v * at, b: u * to + v * at, depth, diameter: net.diameter, extra: None, area: None, drop: 0.0, cage: None });
                        }
                    }
                }
            }
        }
        Ok(bars)
    }

    /// The plate of a slab or a wall as its nets lie in it: its outline and its holes (a wall:
    /// along it and up from its base, with `openings` as its holes), and how thick it is.
    /// Refused for a slab that slopes.
    pub(super) fn plate(def: &crate::element::PlanarDef, openings: &[crate::element::Opening]) -> Result<Plate, Refusal> {
        use crate::element::PlanarForm;
        use glam::DVec2;
        use super::cover::{bowed_sides, rectangle};
        let thickness = def.total_thickness();
        match &def.form {
            PlanarForm::Slab { slope: Some(_), .. } => Err(Refusal::NotRectangular),
            PlanarForm::Slab { outline, holes, bulges, .. } => {
                let (outline, sides) = bowed_sides(outline, bulges);
                Ok(Plate { outline, sides, holes: holes.clone(), thickness })
            }
            PlanarForm::Wall { start, end, height, .. } => {
                let holes = united(openings).into_iter().map(|(lo, hi)| rectangle(lo, hi)).collect();
                Ok(Plate { outline: rectangle(DVec2::ZERO, DVec2::new(start.distance(*end), *height)), sides: vec![0, 1, 2, 3], holes, thickness })
            }
            // a stair has no nets of its own
            PlanarForm::Stair { .. } => Err(Refusal::NotRectangular),
        }
    }

    /// The bars of the nets in slab or wall `def` (a wall with `openings`, its own and those of
    /// the doors and windows standing in it): see [`Nets::bars`]. A slab's lie in plan, a wall's
    /// along it and up from its base. Then the bars of every line of `extras` drawn in a slab,
    /// inside both nets: straight ones half to each side of the line and no further than the
    /// slab reaches, hairpins from the line to the slab's inside. Refused as [`Nets::bars`],
    /// and when a line has a size that is not positive or no bar of it lies in the slab. `cover`
    /// is that of the element, which gives way to the nets' own.
    pub fn laid(&self, def: &crate::element::PlanarDef, openings: &[crate::element::Opening], extras: &[Extra], cover: &Cover) -> Result<Vec<NetBar>, Refusal> {
        self.laid_round(def, openings, extras, cover, &[])
    }

    /// As [`Nets::laid`], the nets kept out of each of `cuts` (see [`Nets::within`]).
    pub(super) fn laid_round(&self, def: &crate::element::PlanarDef, openings: &[crate::element::Opening], extras: &[Extra], cover: &Cover, cuts: &[(bool, &[glam::DVec2])]) -> Result<Vec<NetBar>, Refusal> {
        use crate::element::PlanarForm;
        let plate = Self::plate(def, openings)?;
        let (cover, thickness) = (&self.covers(cover), plate.thickness);
        if let (Some(cages), PlanarForm::Wall { .. }, false) = (&self.cages, &def.form, openings.is_empty()) {
            return cages.bars(&plate, cover);
        }
        let mut bars = self.within(&plate, cover, cuts)?;
        let PlanarForm::Slab { outline: corners, .. } = &def.form else { return Ok(bars) };
        let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
        let rings: Vec<&[glam::DVec2]> = std::iter::once(&plate.outline).chain(&plate.holes).map(Vec::as_slice).collect();
        // the slab's own frame: from its first corner, along its first edge
        let x = (corners[1] - corners[0]).try_normalize().ok_or(Refusal::Degenerate)?;
        let plan = |p: glam::DVec2| corners[0] + x * p.x + x.perp() * p.y;
        let (above, below) = (cover.top + self.top.map_or(0.0, |n| 2.0 * n.diameter), cover.bottom + 2.0 * self.bottom.diameter);
        for (k, e) in extras.iter().enumerate() {
            let Extra::Line { a, b, diameter, spacing, length, form, .. } = *e else { continue };
            let (a, b) = (plan(a), plan(b));
            let Some(way) = (b - a).try_normalize() else { return Err(Refusal::ZeroLength) };
            if !positive(diameter) || !positive(spacing) || !positive(length) {
                return Err(Refusal::NotPositive);
            }
            let (top, bottom) = (above + diameter / 2.0, thickness - below - diameter / 2.0);
            if bottom - top < diameter {
                return Err(Refusal::BarsDoNotFit);
            }
            // along the line, the outermost bars the cover inside its ends
            let reach = a.distance(b) - 2.0 * cover.side - diameter;
            if !positive(reach) {
                return Err(Refusal::ZeroLength);
            }
            let count = (reach / spacing + 1e-9).floor() as usize + 1;
            let first = cover.side + diameter / 2.0 + (reach - (count - 1) as f64 * spacing) / 2.0;
            // a hairpin's legs point to the side of the line the slab lies on
            let within = |p: glam::DVec2| spans(&rings, p, way).iter().any(|(from, to)| *from <= 0.0 && *to >= 0.0);
            let side = if within((a + b) / 2.0 - way.perp() * 0.05) && !within((a + b) / 2.0 + way.perp() * 0.05) { -way.perp() } else { way.perp() };
            // (hairpins drawn along a side lie inside the cover of that side: a line further out
            // than that has none)
            let widest = cover.sides.iter().map(|s| s.1).fold(cover.side, f64::max);
            let made = bars.len();
            for i in 0..count {
                let at = a + way * (first + i as f64 * spacing);
                let (from, to, depth, drop) = match form {
                    LineForm::Hairpin => (cover.side + diameter / 2.0, cover.side + diameter / 2.0 + length, top, bottom - top),
                    LineForm::Top => (-length / 2.0, length / 2.0, top, 0.0),
                    LineForm::Bottom => (-length / 2.0, length / 2.0, bottom, 0.0),
                };
                for (lo, hi) in plate.room(cover, at, side, diameter) {
                    // the bar that joins the legs of a hairpin lies across their start
                    let lo = lo + if form == LineForm::Hairpin { diameter / 2.0 } else { 0.0 };
                    let shift = if form == LineForm::Hairpin && lo <= widest + diameter / 2.0 + 1e-6 { (lo - from).max(0.0) } else { 0.0 };
                    let (from, to) = ((from + shift).max(lo), (to + shift).min(hi));
                    if to - from >= SHORTEST {
                        bars.push(NetBar { top: form != LineForm::Bottom, cross: false, a: at + side * from, b: at + side * to, depth, diameter, extra: Some(k), area: None, drop, cage: None });
                    }
                }
            }
            if bars.len() == made {
                return Err(Refusal::BarsDoNotFit);
            }
        }
        Ok(bars)
    }

    /// The bars of [`Nets::laid`] as round rods in the element's own frame; a hairpin as its
    /// two legs and a rod between them at its end (its bends are not made).
    pub fn solids(&self, def: &crate::element::PlanarDef, openings: &[crate::element::Opening], extras: &[Extra], cover: &Cover) -> Result<Vec<(BarKind, crate::Solid)>, Refusal> {
        rods(&self.laid(def, openings, extras, cover)?, def)
    }

    /// The centre lines of the bars [`Nets::solids`] makes, in the element's own frame; a
    /// hairpin its two legs and what joins them. Refused as [`Nets::laid`].
    pub fn lines(&self, def: &crate::element::PlanarDef, openings: &[crate::element::Opening], extras: &[Extra], cover: &Cover) -> Result<Vec<BarLine>, Refusal> {
        Ok(centre_lines(&self.laid(def, openings, extras, cover)?, def))
    }
}

/// Where `p` of the plane of the bars of slab or wall `def` is in its own frame, `depth` under
/// its top face (a wall: inside the face on its right).
fn placed(def: &crate::element::PlanarDef, p: glam::DVec2, depth: f64) -> glam::DVec3 {
    use crate::element::PlanarForm;
    match &def.form {
        PlanarForm::Slab { top, .. } => p.extend(top - depth),
        PlanarForm::Wall { start, end, base, .. } => {
            let along = (*end - *start).normalize_or_zero();
            (*start + along * p.x - along.perp() * (def.total_thickness() / 2.0 - depth)).extend(base + p.y)
        }
        // (refused by `plate` before any bar is laid)
        PlanarForm::Stair { .. } => unreachable!("a stair has no nets"),
    }
}

/// A closed stirrup `diameter` thick round the origin of `at`, in its x-y plane, `size` on its
/// centre line: a round rod with its corners round the mandrel (its hooks are not made). One too
/// small to bend so is a square ring.
fn stirrup_solid(at: &crate::solid::Axes, size: glam::DVec2, diameter: f64) -> Result<crate::Solid, Refusal> {
    use crate::solid::{Axes, Solid};
    let bent = super::detailing::stirrup_loop(size.x, size.y, diameter, 2).and_then(|line| {
        let in_space: Vec<_> = line.iter().map(|(p, way)| (at.point(*p), at.point(*way) - at.origin)).collect();
        super::detailing::rod(&in_space, at.z, diameter, true).ok()
    });
    if let Some(solid) = bent {
        return Ok(solid);
    }
    let rectangle = |out: f64| super::cover::rectangle(-size / 2.0 - glam::DVec2::splat(out), size / 2.0 + glam::DVec2::splat(out));
    let ring = Profile::new(rectangle(diameter / 2.0), vec![rectangle(-diameter / 2.0)])?;
    Solid::extrude(&ring, &Axes { origin: at.origin - at.z * (diameter / 2.0), ..*at }, diameter)
}

/// `bars` of slab or wall `def` as round rods in its own frame: see [`Nets::solids`].
pub(super) fn rods(bars: &[NetBar], def: &crate::element::PlanarDef) -> Result<Vec<(BarKind, crate::Solid)>, Refusal> {
    use crate::solid::{Axes, Solid};
    use glam::DVec3;
    let mut solids = Vec::new();
    for bar in bars {
        let place = |p: glam::DVec2, depth: f64| placed(def, p, depth);
        let kind = bar.kind();
        if bar.is_closed() {
            let (from, to) = (place(bar.a, bar.depth), place(bar.b, bar.depth + bar.drop));
            let across = place(bar.a, bar.depth + bar.drop) - from;
            let round = Axes::new((from + to) / 2.0, across, across.cross(place(bar.b, bar.depth) - from))?;
            solids.push((kind, stirrup_solid(&round, glam::DVec2::new(bar.drop, bar.a.distance(bar.b)), bar.diameter)?));
            continue;
        }
        let mut rod = |a: DVec3, b: DVec3| -> Result<(), Refusal> {
            let way = b - a;
            let side = if way.cross(DVec3::Z).length_squared() > 1e-12 { DVec3::Z } else { DVec3::X };
            solids.push((kind, Solid::extrude(&Profile::circle(bar.diameter)?, &Axes::new(a, side, way)?, way.length())?));
            Ok(())
        };
        rod(place(bar.a, bar.depth), place(bar.b, bar.depth))?;
        if bar.drop > 0.0 {
            rod(place(bar.a, bar.depth + bar.drop), place(bar.b, bar.depth + bar.drop))?;
            rod(place(bar.a, bar.depth + bar.drop), place(bar.a, bar.depth))?;
        }
    }
    Ok(solids)
}

/// The centre lines of `bars` of slab or wall `def`: see [`Nets::lines`].
pub(super) fn centre_lines(bars: &[NetBar], def: &crate::element::PlanarDef) -> Vec<BarLine> {
    let mut lines = Vec::new();
    for bar in bars {
        let place = |p: glam::DVec2, depth: f64| placed(def, p, depth);
        let mut line = |a, b| lines.push(BarLine { a, b, diameter: bar.diameter, stirrup: bar.is_closed(), kind: bar.kind() });
        line(place(bar.a, bar.depth), place(bar.b, bar.depth));
        if bar.is_closed() {
            line(place(bar.b, bar.depth), place(bar.b, bar.depth + bar.drop));
        }
        if bar.drop > 0.0 {
            line(place(bar.a, bar.depth + bar.drop), place(bar.b, bar.depth + bar.drop));
            line(place(bar.a, bar.depth + bar.drop), place(bar.a, bar.depth));
        }
    }
    lines
}

/// `bars` in the rows a bar schedule lists them in: equal bars of a net and a way, or of a line
/// drawn, together (lengths to the millimetre), in the order they come.
pub fn net_groups(bars: &[NetBar]) -> Vec<Vec<NetBar>> {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let mut rows: Vec<Vec<NetBar>> = Vec::new();
    for bar in bars {
        let same = |row: &&mut Vec<NetBar>| row[0].extra == bar.extra && row[0].area == bar.area && row[0].cage == bar.cage && row[0].top == bar.top && row[0].cross == bar.cross && row[0].diameter == bar.diameter && mm(row[0].length()) == mm(bar.length());
        match rows.iter_mut().find(same) {
            Some(row) => row.push(*bar),
            None => rows.push(vec![*bar]),
        }
    }
    rows
}

/// `bars` as a bar schedule lists them: a row for each of [`net_groups`].
pub fn net_rows(bars: &[NetBar]) -> Vec<BarRow> {
    net_groups(bars)
        .iter()
        .map(|row| {
            let bar = row[0];
            let kind = bar.kind();
            let shape = if bar.is_closed() { BarShape::Stirrup(bar.drop, bar.a.distance(bar.b)) } else if bar.drop > 0.0 { BarShape::Hairpin(bar.a.distance(bar.b), bar.drop) } else { BarShape::Straight };
            BarRow { kind, diameter: bar.diameter, count: row.len() as u32, length: (bar.length() * 1000.0).round() / 1000.0, shape, extra: bar.extra, area: bar.area }
        })
        .collect()
}

/// A slab a wall stands on or that ends against it, as far as the bars that tie the two together need it (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footing {
    /// The level of the slab's top face.
    pub top: f64,
    pub thickness: f64,
    /// The cover of its nets under its top face and above its underside, and the room its top
    /// net takes.
    pub cover: f64,
    pub under: f64,
    pub top_net: f64,
    /// Which side of the wall the slab lies on: `Some(true)` its left, `Some(false)` its right
    /// (seen from its start to its end), `None` when it lies under it on both sides.
    pub inward_left: Option<bool>,
}

/// The side of the wall the lying leg of a starter goes to, `left` as it was given: a wall at the
/// edge of its slab has concrete on one side only, and the leg lies there.
pub fn starter_side(left: bool, footing: Option<&Footing>) -> bool {
    footing.and_then(|f| f.inward_left).unwrap_or(left)
}

/// The slab that starters at `floor` of the slabs a wall meets go into: the first when there are no
/// longer so many.
pub fn footing_at(footings: &[Footing], floor: u8) -> Option<&Footing> {
    footings.get(usize::from(floor)).or(footings.first())
}

/// A bar bent in the cross section of a wall (a starter bar, a hairpin over its head), standing
/// `along` the wall from its start: a polyline of points given as (how far to the left of the
/// wall's axis, how high above its base).
#[derive(Debug, Clone, PartialEq)]
pub struct BentBar {
    pub along: f64,
    pub path: Vec<glam::DVec2>,
    pub diameter: f64,
    /// The entry of the element's extras it was drawn with.
    pub extra: usize,
}

impl BentBar {
    /// The length it is cut to: its legs, as long as its centre line.
    pub fn length(&self) -> f64 {
        self.path.windows(2).map(|w| w[0].distance(w[1])).sum()
    }
}

impl Nets {
    /// The bars of the starters and the head hairpins of the wall `def` (with `openings`) among
    /// `extras`, with the slabs `footings` it meets (none: the lying leg of a starter lies the
    /// cover under the wall's base). A starter's leg standing up lies inside the net of the face
    /// its other leg points to (see [`starter_side`]), its lying leg under the top net of the slab; a hairpin's legs lie
    /// inside the nets of the two faces under the head. Bars that would stand in an opening are
    /// left out. A slab, or an element without these extras, has none. `cover` is that of the wall,
    /// which gives way to the nets' own. Refused when a size is not positive, a bar does not fit in the wall or the slab, or none of a line's bars is left.
    pub fn bent(&self, def: &crate::element::PlanarDef, openings: &[crate::element::Opening], extras: &[Extra], footings: &[Footing], cover: &Cover) -> Result<Vec<BentBar>, Refusal> {
        use crate::element::PlanarForm;
        use glam::DVec2;
        let PlanarForm::Wall { start, end, base, height } = &def.form else { return Ok(Vec::new()) };
        let (length, base, height, thickness) = (start.distance(*end), *base, *height, def.total_thickness());
        let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
        // the sides of a wall, as its cover counts them: its foot, its end, its head, its start
        let cover = &self.covers(cover);
        let [foot, far, head_cover, near] = [0, 1, 2, 3].map(|k| cover.at_side(k));
        let mut bars = Vec::new();
        for (k, e) in extras.iter().enumerate() {
            let (diameter, spacing) = match *e {
                Extra::Starters { diameter, spacing, up, into, .. } if positive(up) && positive(into) => (diameter, spacing),
                Extra::HeadHairpins { diameter, spacing, leg, .. } if positive(leg) => (diameter, spacing),
                Extra::Starters { .. } | Extra::HeadHairpins { .. } => return Err(Refusal::NotPositive),
                _ => continue,
            };
            if !positive(diameter) || !positive(spacing) || !cover.is_positive() || !positive(thickness) || !positive(height) {
                return Err(Refusal::NotPositive);
            }
            // how far inside a face a leg lies: inside the cover and the net of that face (a wall's
            // left face has the bottom net, its right face the top one)
            let inside = |left: bool| if left { cover.bottom } else { cover.top } + 2.0 * if left { Some(self.bottom) } else { self.top }.map_or(0.0, |n| n.diameter) + diameter / 2.0;
            let across = |left: bool| if left { thickness / 2.0 - inside(true) } else { inside(false) - thickness / 2.0 };
            let top = height - head_cover - diameter / 2.0;
            let (z, make): (f64, Box<dyn Fn(f64) -> Vec<DVec2>>) = match *e {
                Extra::Starters { up, into, left, floor, .. } => {
                    let footing = footing_at(footings, floor);
                    let left = starter_side(left, footing);
                    if inside(left) > thickness / 2.0 + 1e-9 {
                        return Err(Refusal::BarsDoNotFit);
                    }
                    // the lying leg: under the top net of the slab, within its cover
                    let lying = match footing {
                        Some(f) => {
                            let at = f.top - base - f.cover - f.top_net - diameter / 2.0;
                            if at < f.top - base - f.thickness + f.under + diameter / 2.0 - 1e-9 {
                                return Err(Refusal::BarsDoNotFit);
                            }
                            at
                        }
                        None => -foot - diameter / 2.0,
                    };
                    if lying + up > top + 1e-9 {
                        return Err(Refusal::BarsDoNotFit);
                    }
                    let (lat, way) = (across(left), if left { 1.0 } else { -1.0 });
                    (lying, Box::new(move |_| vec![DVec2::new(lat, lying + up), DVec2::new(lat, lying), DVec2::new(lat + way * into, lying)]))
                }
                Extra::HeadHairpins { leg, .. } => {
                    let (l, r) = (across(true), across(false));
                    if l < r || top - leg < foot {
                        return Err(Refusal::BarsDoNotFit);
                    }
                    (top - leg, Box::new(move |_| vec![DVec2::new(l, top - leg), DVec2::new(l, top), DVec2::new(r, top), DVec2::new(r, top - leg)]))
                }
                _ => unreachable!("only starters and head hairpins are bent"),
            };
            // along the wall, the outermost bars the cover inside its ends
            let reach = length - near - far - diameter;
            if !positive(reach) {
                return Err(Refusal::ZeroLength);
            }
            let count = (reach / spacing + 1e-9).floor() as usize + 1;
            let first = near + diameter / 2.0 + (reach - (count - 1) as f64 * spacing) / 2.0;
            // the openings at the heights the bars reach, no bar nearer them than the cover
            let (from, to) = match *e {
                Extra::Starters { up, .. } => (z.max(0.0), (z + up).max(0.0)),
                _ => (z.max(0.0), height),
            };
            let clear = cover.side + diameter / 2.0;
            let open: Vec<(f64, f64)> = openings.iter().filter(|o| o.sill < to && o.sill + o.height > from).map(|o| (o.along, o.along + o.width)).collect();
            let stands = |x: f64| !open.iter().any(|(lo, hi)| x > lo - clear + 1e-9 && x < hi + clear - 1e-9);
            let made = bars.len();
            for i in 0..count {
                let along = first + i as f64 * spacing;
                // a bar that would stand in an opening is left out; one just beside it is set aside
                // as far as the cover asks
                let aside = open.iter().flat_map(|(lo, hi)| [lo - clear, hi + clear]).filter(|x| (x - along).abs() <= clear.min(spacing / 2.0) && *x >= near + diameter / 2.0 && *x <= length - far - diameter / 2.0 && stands(*x));
                let set = if stands(along) { Some(along) } else { aside.min_by(|a, b| (a - along).abs().total_cmp(&(b - along).abs())) };
                if let Some(along) = set {
                    bars.push(BentBar { along, path: make(along), diameter, extra: k });
                }
            }
            if bars.len() == made {
                return Err(Refusal::BarsDoNotFit);
            }
        }
        Ok(bars)
    }

    /// The centre lines of the legs of the bars of [`Nets::bent`], in the element's own frame.
    pub fn bent_lines(&self, def: &crate::element::PlanarDef, openings: &[crate::element::Opening], extras: &[Extra], footings: &[Footing], cover: &Cover) -> Result<Vec<BarLine>, Refusal> {
        let crate::element::PlanarForm::Wall { start, end, base, .. } = &def.form else { return Ok(Vec::new()) };
        let along = (*end - *start).normalize_or_zero();
        let bars = self.bent(def, openings, extras, footings, cover)?;
        let place = |bar: &BentBar, p: glam::DVec2| (*start + along * bar.along + along.perp() * p.x).extend(base + p.y);
        Ok(bars.iter().flat_map(|bar| bar.path.windows(2).map(|leg| BarLine { a: place(bar, leg[0]), b: place(bar, leg[1]), diameter: bar.diameter, stirrup: false, kind: BarKind::Extra })).collect())
    }

    /// The bars of [`Nets::bent`] as round rods in the element's own frame, one for each leg of
    /// a bar (the bends are not made).
    pub fn bent_solids(&self, def: &crate::element::PlanarDef, openings: &[crate::element::Opening], extras: &[Extra], footings: &[Footing], cover: &Cover) -> Result<Vec<(BarKind, crate::Solid)>, Refusal> {
        use crate::element::PlanarForm;
        use crate::solid::{Axes, Solid};
        let PlanarForm::Wall { start, end, base, .. } = &def.form else { return Ok(Vec::new()) };
        let along = (*end - *start).normalize_or_zero();
        let mut solids = Vec::new();
        for bar in self.bent(def, openings, extras, footings, cover)? {
            let place = |p: glam::DVec2| (*start + along * bar.along + along.perp() * p.x).extend(base + p.y);
            for leg in bar.path.windows(2) {
                let (a, b) = (place(leg[0]), place(leg[1]));
                let way = b - a;
                let side = if way.cross(glam::DVec3::Z).length_squared() > 1e-12 { glam::DVec3::Z } else { glam::DVec3::X };
                solids.push((BarKind::Extra, Solid::extrude(&Profile::circle(bar.diameter)?, &Axes::new(a, side, way)?, way.length())?));
            }
        }
        Ok(solids)
    }
}

/// `bars` of [`Nets::bent`] in the rows a bar schedule lists them in: those of one entry of the
/// extras together, in the order they come.
pub fn bent_groups(bars: &[BentBar]) -> Vec<Vec<BentBar>> {
    let mut rows: Vec<Vec<BentBar>> = Vec::new();
    for bar in bars {
        match rows.last_mut().filter(|row| row[0].extra == bar.extra) {
            Some(row) => row.push(bar.clone()),
            None => rows.push(vec![bar.clone()]),
        }
    }
    rows
}

/// `bars` of [`Nets::bent`] as a bar schedule lists them: a row for each of [`bent_groups`]
/// (a bar of two legs, an L, is a starter; one of three legs is a hairpin).
pub fn bent_rows(bars: &[BentBar]) -> Vec<BarRow> {
    bent_groups(bars)
        .iter()
        .map(|row| {
            let bar = &row[0];
            let leg = |i: usize| bar.path[i].distance(bar.path[i + 1]);
            let shape = if bar.path.len() == 3 { BarShape::Starter(leg(0), leg(1)) } else { BarShape::Hairpin(leg(0), leg(1)) };
            BarRow { kind: BarKind::Extra, diameter: bar.diameter, count: row.len() as u32, length: (bar.length() * 1000.0).round() / 1000.0, shape, extra: Some(bar.extra), area: None }
        })
        .collect()
}

#[cfg(test)]
mod tests;
