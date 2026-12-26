//! Bars as a bending shop makes them: bent to a shape, cut from stock, lapped where one bar is
//! not long enough, numbered in a schedule and handed over as a file a bending machine reads.
//!
//! - **Shape.** A bar is a row of straight legs with a bend between each two ([`Bent`]). A leg is
//!   measured as a schedule gives it: outside to outside. A bend of at most 90° is measured to
//!   where the outer faces of its legs meet; a sharper one (a hook of 135° or 180°) to the
//!   outside of the bend.
//! - **Bending.** The mandrel is 4 bar diameters up to Ø16 and 7 above it (EN 1992-1-1, table
//!   8.1N). The length a bar is cut to is that of its centre line, round its bends.
//! - **Anchoring and lapping.** The bond strength, the anchorage length and the lap length of
//!   EN 1992-1-1, 8.4 and 8.7, with the factors α1 to α5 taken as 1 (no reduction for cover,
//!   transverse bars or pressure): a safe detailing length, not a design check.
//! - **Stock.** A bar longer than the stock length is made of pieces that lap.
//! - **Schedule.** Equal bars get one mark ([`marks`]); the totals per diameter are the order.
//! - **Exchange.** [`bvbs`] writes the schedule as BF2D lines of the BVBS exchange format
//!   (guideline 3.1), which bending machines read. The tests write the guideline's own example
//!   lines, checksum and all; a file has not been read into a machine yet.
//! - **From a calculation.** [`practical`] turns the steel a calculation asks for (mm² per
//!   metre) into bars a fixer lays: a diameter and a spacing.

use super::{BarKind, BarRow, BarShape, HOOK_DIAMETERS, STEEL_DENSITY};
use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, PI};

/// The length bars are delivered in (metres).
pub const STOCK_LENGTH: f64 = 12.0;
/// The diameters bars are made in (metres).
pub const DIAMETERS: [f64; 8] = [0.008, 0.010, 0.012, 0.016, 0.020, 0.025, 0.032, 0.040];
/// The spacings bars are laid at (metres), the usual one first.
pub const SPACINGS: [f64; 5] = [0.150, 0.100, 0.125, 0.200, 0.250];
/// Lengths in a schedule are equal within a millimetre.
const SAME: f64 = 0.0005;

/// The diameter of the mandrel a bar of `diameter` is bent round (metres): 4 diameters up to
/// Ø16, 7 above it.
pub fn mandrel(diameter: f64) -> f64 {
    if diameter <= 0.016 + 1e-9 { 4.0 * diameter } else { 7.0 * diameter }
}

/// How far a bend of `degrees` takes each of its legs back from where the leg is measured to,
/// to where the bar starts to bend (metres).
fn set_back(degrees: f64, diameter: f64) -> f64 {
    let turn = degrees.abs().to_radians();
    let outer = mandrel(diameter) / 2.0 + diameter;
    // up to a right angle the legs are measured to where their outer faces meet; a sharper
    // bend to its outside
    outer * if turn <= FRAC_PI_2 + 1e-9 { (turn / 2.0).tan() } else { 1.0 }
}

/// A bar bent in one plane (metres, degrees).
#[derive(Debug, Clone, PartialEq)]
pub struct Bent {
    pub diameter: f64,
    /// Its legs, each as a schedule gives it (see the module).
    pub legs: Vec<f64>,
    /// The bend after each leg but the last: positive turns to the left, as the bar is walked.
    pub bends: Vec<f64>,
}

/// What a bent bar is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShapeName {
    Straight,
    /// One right-angle bend.
    L,
    /// Two bends to the same side: a U, and with legs close together a hairpin.
    U,
    /// Two bends to opposite sides: a crank or a Z.
    Z,
    /// Closed: its bends go round once or more.
    Stirrup,
    /// A straight bar with a hook at one end or at both.
    Hooked,
    Other,
}

impl Bent {
    pub fn straight(length: f64, diameter: f64) -> Self {
        Self { diameter, legs: vec![length], bends: Vec::new() }
    }

    /// A bar with one right-angle bend.
    pub fn l(a: f64, b: f64, diameter: f64) -> Self {
        Self { diameter, legs: vec![a, b], bends: vec![90.0] }
    }

    /// A bar with two right-angle bends to the same side: legs `a` and `c`, `b` between them.
    pub fn u(a: f64, b: f64, c: f64, diameter: f64) -> Self {
        Self { diameter, legs: vec![a, b, c], bends: vec![90.0, 90.0] }
    }

    /// A bar that steps `offset` aside over a slope of `degrees`: `a`, the slope, then `c`.
    pub fn crank(a: f64, offset: f64, c: f64, degrees: f64, diameter: f64) -> Self {
        let slope = offset.abs() / degrees.to_radians().sin().max(1e-9);
        Self { diameter, legs: vec![a, slope, c], bends: vec![degrees, -degrees] }
    }

    /// A closed stirrup `width` by `height` outside, with two hooks of 135° of `hook` each.
    pub fn stirrup(width: f64, height: f64, hook: f64, diameter: f64) -> Self {
        Self { diameter, legs: vec![hook, width, height, width, height, hook], bends: vec![135.0, 90.0, 90.0, 90.0, 135.0] }
    }

    /// This bar with a hook of `degrees` (90, 135 or 180) and `length` at its start, its end or both.
    pub fn hooked(mut self, start: Option<(f64, f64)>, end: Option<(f64, f64)>) -> Self {
        if let Some((degrees, length)) = start {
            self.legs.insert(0, length);
            self.bends.insert(0, degrees);
        }
        if let Some((degrees, length)) = end {
            self.legs.push(length);
            self.bends.push(degrees);
        }
        self
    }

    /// Whether it can be made: a positive diameter, a leg more than there are bends, and every
    /// leg long enough for the bends at its ends.
    pub fn makeable(&self) -> bool {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(self.diameter) || self.legs.is_empty() || self.bends.len() + 1 != self.legs.len() {
            return false;
        }
        (0..self.legs.len()).all(|k| positive(self.legs[k]) && self.straight_part(k) >= -1e-9)
    }

    /// The straight part of leg `k`: the leg less what the bends at its ends take.
    fn straight_part(&self, k: usize) -> f64 {
        let before = if k > 0 { set_back(self.bends[k - 1], self.diameter) } else { 0.0 };
        let after = self.bends.get(k).map_or(0.0, |b| set_back(*b, self.diameter));
        self.legs[k] - before - after
    }

    /// The length it is cut to: that of its centre line (metres).
    pub fn length(&self) -> f64 {
        let radius = mandrel(self.diameter) / 2.0 + self.diameter / 2.0;
        (0..self.legs.len()).map(|k| self.straight_part(k)).sum::<f64>() + self.bends.iter().map(|b| b.abs().to_radians() * radius).sum::<f64>()
    }

    /// Its weight (kg).
    pub fn weight(&self) -> f64 {
        PI * self.diameter * self.diameter / 4.0 * self.length() * STEEL_DENSITY
    }

    /// Its centre line, from the origin along x: the ends of its straight parts, and each bend
    /// as `per_bend` chords (at least one). What a drawing and a 3D view draw it by.
    pub fn centre_line(&self, per_bend: usize) -> Vec<DVec2> {
        let radius = mandrel(self.diameter) / 2.0 + self.diameter / 2.0;
        let (mut at, mut heading) = (DVec2::ZERO, 0.0_f64);
        let mut points = vec![at];
        for k in 0..self.legs.len() {
            at += DVec2::from_angle(heading) * self.straight_part(k).max(0.0);
            points.push(at);
            let Some(bend) = self.bends.get(k) else { break };
            let (turn, steps) = (bend.to_radians(), per_bend.max(1));
            // round the centre of the bend, which lies to the side the bar turns to
            let centre = at + DVec2::from_angle(heading + turn.signum() * FRAC_PI_2) * radius;
            for step in 1..=steps {
                let swept = turn * step as f64 / steps as f64;
                points.push(centre + DVec2::from_angle(heading - turn.signum() * FRAC_PI_2 + swept) * radius);
            }
            at = *points.last().unwrap_or(&at);
            heading += turn;
        }
        points.dedup_by(|a, b| (*a - *b).length() < 1e-9);
        points
    }

    /// What it is called.
    pub fn name(&self) -> ShapeName {
        let right = |b: f64| (b.abs() - 90.0).abs() < 1.0;
        let hook = |b: f64| b.abs() > 100.0;
        let turned: f64 = self.bends.iter().sum();
        match self.bends.as_slice() {
            [] => ShapeName::Straight,
            [_, _, _, ..] if turned.abs() >= 359.0 => ShapeName::Stirrup,
            [b] if right(*b) => ShapeName::L,
            [a, b] if a * b > 0.0 && !hook(*a) && !hook(*b) => ShapeName::U,
            [a, b] if a * b < 0.0 && !hook(*a) && !hook(*b) => ShapeName::Z,
            [first, middle @ .., last] if (hook(*first) || hook(*last)) && middle.is_empty() => ShapeName::Hooked,
            [b] if hook(*b) => ShapeName::Hooked,
            _ => ShapeName::Other,
        }
    }

    /// Whether `other` is the same bar within a millimetre: one mark in a schedule. It may be
    /// walked from its other end (an L of 300 by 500 is one of 500 by 300), and turned over.
    pub fn same_as(&self, other: &Bent) -> bool {
        // walked back, a bend to the left is one to the right: a bar turned over has them so too
        let bends = |back: bool, over: f64| (0..self.bends.len()).all(|k| (self.bends[k] - over * other.bends[if back { self.bends.len() - 1 - k } else { k }]).abs() < 0.5);
        let legs = |back: bool| (0..self.legs.len()).all(|k| (self.legs[k] - other.legs[if back { self.legs.len() - 1 - k } else { k }]).abs() < SAME);
        (self.diameter - other.diameter).abs() < 1e-6
            && (self.legs.len(), self.bends.len()) == (other.legs.len(), other.bends.len())
            && [false, true].into_iter().any(|back| legs(back) && (bends(back, 1.0) || bends(back, -1.0)))
    }
}

/// How well concrete holds a bar where it is cast (EN 1992-1-1, 8.4.2): good at the bottom of an
/// element and in thin ones, poor in the top of a deep one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bond {
    Good,
    Poor,
}

/// The mean tensile strength of concrete with cylinder strength `fck` (N/mm²).
fn fctm(fck: f64) -> f64 {
    if fck <= 50.0 { 0.30 * fck.powf(2.0 / 3.0) } else { 2.12 * (1.0 + (fck + 8.0) / 10.0).ln() }
}

/// The design bond strength of a ribbed bar of `diameter` (metres) in concrete `fck` (N/mm²):
/// 2.25 η1 η2 fctd, with γc 1.5 and the strength no higher than that of C60.
pub fn bond_strength(fck: f64, diameter: f64, bond: Bond) -> f64 {
    let fctd = 0.7 * fctm(fck.min(60.0)) / 1.5;
    let eta1 = if bond == Bond::Good { 1.0 } else { 0.7 };
    let mm = diameter * 1000.0;
    let eta2 = if mm <= 32.0 { 1.0 } else { (132.0 - mm) / 100.0 };
    2.25 * eta1 * eta2 * fctd
}

/// The length a bar of `diameter` at its full design stress (`fyk` N/mm², γs 1.15) is anchored
/// over in tension (metres): the basic required length, and no less than the least the code
/// allows (0.3 of it, 10 diameters, 100 mm).
pub fn anchorage_length(diameter: f64, fyk: f64, fck: f64, bond: Bond) -> f64 {
    let basic = diameter / 4.0 * (fyk / 1.15) / bond_strength(fck, diameter, bond);
    basic.max(10.0 * diameter).max(0.1)
}

/// The length two bars lap over (metres), with `lapped` the part of the bars lapped at one
/// place (0 to 1): the anchorage length times α6 (1.0 up to a quarter, 1.15 up to a third, 1.4
/// up to half, 1.5 above), and no less than 15 diameters and 200 mm.
pub fn lap_length(diameter: f64, fyk: f64, fck: f64, bond: Bond, lapped: f64) -> f64 {
    let alpha6 = if lapped <= 0.25 + 1e-9 {
        1.0
    } else if lapped <= 1.0 / 3.0 + 1e-9 {
        1.15
    } else if lapped <= 0.5 + 1e-9 {
        1.4
    } else {
        1.5
    };
    (alpha6 * anchorage_length(diameter, fyk, fck, bond)).max(15.0 * diameter).max(0.2)
}

/// A straight run of `length` as the pieces it is made of, none longer than `stock`, each
/// lapping the next over `lap`: whole stock lengths first, the rest last. A rest shorter than
/// two laps is evened out with the piece before it. Empty when it cannot be made (no positive
/// length, or a lap as long as the stock).
pub fn pieces(length: f64, stock: f64, lap: f64) -> Vec<f64> {
    if !(length.is_finite() && length > 0.0 && stock > 0.0 && lap >= 0.0 && lap < stock) {
        return Vec::new();
    }
    if length <= stock + 1e-9 {
        return vec![length];
    }
    let count = ((length - lap) / (stock - lap) - 1e-9).ceil() as usize;
    let rest = length - (count - 1) as f64 * (stock - lap);
    let mut out = vec![stock; count - 1];
    if rest < 2.0 * lap && count >= 2 {
        // the last two share what they cover together
        let both = (stock + rest) / 2.0;
        out[count - 2] = both;
        out.push(both);
    } else {
        out.push(rest);
    }
    out
}

/// A mark of a schedule: equal bars, and how many of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub number: u32,
    pub bar: Bent,
    pub count: u32,
}

impl Mark {
    /// The weight of all its bars (kg).
    pub fn weight(&self) -> f64 {
        self.bar.weight() * f64::from(self.count)
    }
}

/// The schedule of `bars` (each with how many there are): equal bars together under one mark,
/// the thickest first and of one diameter the longest first, numbered from 1.
pub fn marks(bars: &[(Bent, u32)]) -> Vec<Mark> {
    let mut merged: Vec<(Bent, u32)> = Vec::new();
    for (bar, count) in bars.iter().filter(|(_, count)| *count > 0) {
        match merged.iter_mut().find(|(have, _)| have.same_as(bar)) {
            Some((_, n)) => *n += count,
            None => merged.push((bar.clone(), *count)),
        }
    }
    merged.sort_by(|a, b| b.0.diameter.total_cmp(&a.0.diameter).then(b.0.length().total_cmp(&a.0.length())).then(a.0.legs.len().cmp(&b.0.legs.len())));
    merged.into_iter().enumerate().map(|(k, (bar, count))| Mark { number: k as u32 + 1, bar, count }).collect()
}

/// What a schedule orders of each diameter, the thinnest first: the diameter, the length of
/// all its bars together (metres) and their weight (kg).
pub fn totals(schedule: &[Mark]) -> Vec<(f64, f64, f64)> {
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    for mark in schedule {
        let (length, weight) = (mark.bar.length() * f64::from(mark.count), mark.weight());
        match out.iter_mut().find(|(d, ..)| (*d - mark.bar.diameter).abs() < 1e-6) {
            Some(row) => {
                row.1 += length;
                row.2 += weight;
            }
            None => out.push((mark.bar.diameter, length, weight)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// What a schedule comes to, for an estimate: the steel in all (kg), the steel in a cubic metre
/// of the `concrete` it lies in (kg/m³; none without a volume), and the mean diameter of its
/// bars by their length (metres; none without bars).
pub fn quantities(schedule: &[Mark], concrete: f64) -> (f64, Option<f64>, Option<f64>) {
    let order = totals(schedule);
    let weight: f64 = order.iter().map(|row| row.2).sum();
    let length: f64 = order.iter().map(|row| row.1).sum();
    let mean = (length > 0.0).then(|| order.iter().map(|row| row.0 * row.1).sum::<f64>() / length);
    (weight, (concrete > 0.0).then(|| weight / concrete), mean)
}

/// The checksum that closes a BVBS record: `text` is the record up to and with the `C` of its
/// checksum block; 96 less the sum of its characters modulo 32.
pub fn checksum(text: &str) -> u32 {
    96 - text.bytes().map(u32::from).sum::<u32>() % 32
}

/// A schedule as the lines of a BVBS exchange file (BF2D, a bar bent in one plane): per mark its
/// project, its drawing and that drawing's revision, its number, its length, how many, the
/// weight of one, its diameter, its steel grade and its mandrel, then its legs (outside sizes)
/// and bends, and a checksum. The length is the sum of the legs, as the guideline's examples
/// give it: what a bar is cut to, round its bends, the shop works out from the legs. Lengths in
/// whole millimetres, the lines ended as the format asks (CR LF).
pub fn bvbs(project: &str, drawing: &str, revision: &str, grade: &str, schedule: &[Mark]) -> String {
    // the format's separator may not stand in a name
    let plain = |text: &str| text.replace(['@', '\r', '\n'], " ");
    let mm = |metres: f64| (metres * 1000.0).round() as i64;
    let mut out = String::new();
    for mark in schedule {
        let bar = &mark.bar;
        let legs: f64 = bar.legs.iter().sum();
        let mut line = format!(
            "BF2D@Hj{}@r{}@i{}@p{}@l{}@n{}@e{:.3}@d{}@g{}@s{}@v@G",
            plain(project),
            plain(drawing),
            plain(revision),
            mark.number,
            mm(legs),
            mark.count,
            PI * bar.diameter * bar.diameter / 4.0 * legs * STEEL_DENSITY,
            mm(bar.diameter),
            plain(grade),
            mm(mandrel(bar.diameter)),
        );
        for (k, leg) in bar.legs.iter().enumerate() {
            let bend = bar.bends.get(k).copied().unwrap_or(0.0);
            line += &format!("l{}@w{}@", mm(*leg), bend.round() as i64);
        }
        line.push('C');
        line += &format!("{}@\r\n", checksum(&line));
        out += &line;
    }
    out
}

/// Bars laid beside each other: their diameter and how far apart (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laid {
    pub diameter: f64,
    pub spacing: f64,
}

impl Laid {
    /// The steel in a metre's width (mm²).
    pub fn area(&self) -> f64 {
        PI * (self.diameter * 1000.0).powi(2) / 4.0 / self.spacing
    }

    /// As a drawing writes it: "Ø12-150".
    pub fn text(&self) -> String {
        format!("Ø{:.0}-{:.0}", self.diameter * 1000.0, self.spacing * 1000.0)
    }
}

/// The bars that give at least `required` mm² in a metre's width with the least steel, of the
/// diameters and spacings bars are made and laid in; of equals the usual spacing (150 mm)
/// first. None when no bars give as much.
pub fn practical(required: f64) -> Option<Laid> {
    let mut best: Option<(Laid, usize)> = None;
    for (rank, spacing) in SPACINGS.iter().enumerate() {
        for diameter in DIAMETERS {
            let laid = Laid { diameter, spacing: *spacing };
            if laid.area() + 1e-6 < required {
                continue;
            }
            let better = best.is_none_or(|(have, had)| laid.area() < have.area() - 1e-6 || ((laid.area() - have.area()).abs() <= 1e-6 && rank < had));
            if better {
                best = Some((laid, rank));
            }
        }
    }
    best.map(|(laid, _)| laid)
}

/// A net for the whole of a slab or a wall and what is laid besides it where more is asked: the
/// net that gives `everywhere` mm² per metre, and for `at_most` the bars laid between the
/// net's own (at its spacing, so they fit between them) that make up the rest. No extra bars
/// where the net is enough; none either when no diameter makes up the rest.
pub fn net_and_extra(everywhere: f64, at_most: f64) -> Option<(Laid, Option<Laid>)> {
    let net = practical(everywhere)?;
    let rest = at_most - net.area();
    if rest <= 1e-6 {
        return Some((net, None));
    }
    let extra = DIAMETERS.into_iter().map(|diameter| Laid { diameter, spacing: net.spacing }).find(|laid| laid.area() + 1e-6 >= rest);
    Some((net, extra))
}

/// The centre line of a closed stirrup `width` by `height` on its centre line, round the
/// origin: its four corners bent round the mandrel, each as `per_bend` chords, with the way the
/// bar runs at every point. None when it is too small to bend.
pub fn stirrup_loop(width: f64, height: f64, diameter: f64, per_bend: usize) -> Option<Vec<(DVec2, DVec2)>> {
    let radius = mandrel(diameter) / 2.0 + diameter / 2.0;
    if !(width >= 2.0 * radius && height >= 2.0 * radius && diameter > 0.0) {
        return None;
    }
    let steps = per_bend.max(1);
    let mut out = Vec::new();
    // the corners in turn, counter-clockwise from the lower right one
    for (k, (sx, sy)) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().enumerate() {
        let centre = DVec2::new(sx * (width / 2.0 - radius), sy * (height / 2.0 - radius));
        let from = -FRAC_PI_2 + k as f64 * FRAC_PI_2;
        for step in 0..=steps {
            let angle = from + FRAC_PI_2 * step as f64 / steps as f64;
            out.push((centre + DVec2::from_angle(angle) * radius, DVec2::from_angle(angle + FRAC_PI_2)));
        }
    }
    Some(out)
}

/// A rod `diameter` thick along a centre line that lies in one plane: `line` gives its points
/// and the way it runs at each (a bend as chords, the way at each end of a chord turned half
/// the chord's turn from it, as [`stirrup_loop`] and a circle give them), `side` is the
/// plane's normal. Eight-sided; `closed` joins its end to its start, else both ends are capped.
pub fn rod(line: &[(glam::DVec3, glam::DVec3)], side: glam::DVec3, diameter: f64, closed: bool) -> Result<crate::Solid, crate::Refusal> {
    use crate::solid::Face;
    const SIDES: u32 = 8;
    let side = side.try_normalize().ok_or(crate::Refusal::NotPositive)?;
    if line.len() < 2 || !(diameter.is_finite() && diameter > 0.0) {
        return Err(crate::Refusal::NotPositive);
    }
    let mut positions = Vec::with_capacity(line.len() * SIDES as usize);
    for (point, way) in line {
        let way = way.try_normalize().ok_or(crate::Refusal::NotPositive)?;
        let other = way.cross(side);
        // across flats as thick as the bar: the corners a little outside it
        let reach = diameter / 2.0 / (PI / f64::from(SIDES)).cos();
        positions.extend((0..SIDES).map(|i| {
            let (s, c) = (2.0 * PI * (f64::from(i) + 0.5) / f64::from(SIDES)).sin_cos();
            *point + (side * c + other * s) * reach
        }));
    }
    let rings = line.len() as u32;
    let mut faces = Vec::new();
    if !closed {
        let last = (rings - 1) * SIDES;
        faces.push(Face { rings: vec![(0..SIDES).rev().collect()] });
        faces.push(Face { rings: vec![(last..last + SIDES).collect()] });
    }
    for ring in 0..if closed { rings } else { rings - 1 } {
        let (here, next) = (ring * SIDES, (ring + 1) % rings * SIDES);
        for i in 0..SIDES {
            let j = (i + 1) % SIDES;
            faces.push(Face { rings: vec![vec![here + i, here + j, next + j, next + i]] });
        }
    }
    let solid = crate::Solid { positions, faces };
    solid.check()?;
    Ok(solid)
}

/// What the bars of a project are detailed with: the concrete they lie in, their steel, the
/// length they are delivered in, and the part of the bars lapped at one place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detailing {
    /// The cylinder strength of the concrete and the yield strength of the steel (N/mm²).
    pub fck: f64,
    pub fyk: f64,
    pub stock: f64,
    /// 0 to 1: all bars lapped at one place (1) asks for the longest lap.
    pub lapped: f64,
    /// What a country's rules give the concrete cover by: how long the work is made for
    /// (years), whether its slabs and walls count as plates, and whether the quality of the
    /// production of its concrete is assured.
    pub life: f64,
    pub plate: bool,
    pub controlled: bool,
}

impl Detailing {
    /// These rules in concrete of strength class `grade` ("C35/45": its cylinder strength);
    /// as they are where the class is none or cannot be read.
    pub fn in_concrete(self, grade: Option<&str>) -> Self {
        let read = grade.and_then(|g| g.trim().strip_prefix(['C', 'c'])?.split('/').next()?.trim().parse::<f64>().ok()).filter(|fck| *fck >= 12.0 && *fck <= 100.0);
        Self { fck: read.unwrap_or(self.fck), ..self }
    }

    /// The steel as an order names it: "B500B".
    pub fn steel(&self) -> String {
        format!("B{:.0}B", self.fyk)
    }
}

impl Default for Detailing {
    /// C30/37, B500, 12 m, every bar lapped at one place, 50 years.
    fn default() -> Self {
        Self { fck: 30.0, fyk: 500.0, stock: STOCK_LENGTH, lapped: 1.0, life: 50.0, plate: false, controlled: false }
    }
}

impl BarRow {
    /// The bar of this row as it is bent: a straight one as long as the row says, a stirrup
    /// round its two sizes with its hooks, a hairpin as a U with its two legs.
    pub fn bent(&self) -> Bent {
        let d = self.diameter;
        match self.shape {
            BarShape::Straight => Bent::straight(self.length, d),
            // (the row gives a stirrup on its centre line, a schedule its outside)
            BarShape::Stirrup(w, h) => Bent::stirrup(w + d, h + d, HOOK_DIAMETERS * d, d),
            // (rolled round, not bent at corners: as long as the row says)
            BarShape::Hoop(_) => Bent::straight(self.length, d),
            // (its legs run to the centre line of the other)
            BarShape::Hairpin(leg, apart) => Bent::u(leg + d / 2.0, apart + d, leg + d / 2.0, d),

            BarShape::Starter(up, into) => Bent::l(up + d / 2.0, into + d / 2.0, d),
        }
    }

    /// The bars this row is made of, each with how many: the bar itself, or, a straight one
    /// longer than the stock, the pieces it is cut into, lapping as `rules` ask (a bar in the
    /// top of an element or drawn besides the usual ones is taken to be held poorly, which
    /// asks for a longer lap).
    pub fn pieces(&self, rules: &Detailing) -> Vec<(Bent, u32)> {
        if self.shape != BarShape::Straight || self.length <= rules.stock + 1e-9 {
            return vec![(self.bent(), self.count)];
        }
        let bond = if matches!(self.kind, BarKind::Bottom | BarKind::NetBottom) { Bond::Good } else { Bond::Poor };
        // (a lap in whole centimetres, as it is drawn and laid)
        let lap = (lap_length(self.diameter, rules.fyk, rules.fck, bond, rules.lapped) * 100.0).ceil() / 100.0;
        straight_rows(&[(self.length, self.count)], self.diameter, rules.stock, lap)
    }

    /// The weight of all its bars as they are made (kg): cut to their centre lines with their
    /// hooks, long ones in pieces that lap. What the schedule says, and a panel or a drawing too.
    pub fn made_weight(&self, rules: &Detailing) -> f64 {
        self.pieces(rules).iter().map(|(piece, count)| piece.weight() * f64::from(*count)).sum()
    }

}

/// Straight runs of bars (each: how long, and how many beside each other) as the bars a schedule
/// lists: a run longer than the stock is cut into pieces that lap over `lap`, so its pieces are
/// counted once for every bar of the run. Runs that cannot be made are left out.
pub fn straight_rows(runs: &[(f64, u32)], diameter: f64, stock: f64, lap: f64) -> Vec<(Bent, u32)> {
    runs.iter().flat_map(|(length, count)| pieces(*length, stock, lap).into_iter().map(move |piece| (Bent::straight(piece, diameter), *count))).collect()
}

/// The bar that closes the edge of a slab or the head of a wall `thickness` thick: a U round
/// the edge inside the `cover`, with a leg of `leg` in each face (a lap with the face's own
/// bars). None when the element is too thin for the bend.
pub fn edge_bar(thickness: f64, cover: f64, leg: f64, diameter: f64) -> Option<Bent> {
    let bar = Bent::u(leg, thickness - 2.0 * cover, leg, diameter);
    bar.makeable().then_some(bar)
}

/// How many bars stand along `length` at `spacing`, the first and the last `cover` from its
/// ends: one more than the spacings that fit. None fit in less than twice the cover.
pub fn count_along(length: f64, spacing: f64, cover: f64) -> u32 {
    let room = length - 2.0 * cover;
    if !(room >= 0.0 && spacing > 0.0) {
        return 0;
    }
    (room / spacing + 1e-9).floor() as u32 + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_of_a_member_or_a_net_is_the_bar_a_shop_bends_and_long_ones_are_lapped() {
        let rules = Detailing::default();
        // a stirrup of 232 by 432 on its centre line, Ø8: 240 by 440 outside, hooks of 80
        let stirrup = BarRow { kind: BarKind::Stirrup, diameter: 0.008, count: 20, length: 0.0, shape: BarShape::Stirrup(0.232, 0.432), extra: None, extra: None, area: None };
        let bent = stirrup.bent();
        assert!(bent.name() == ShapeName::Stirrup && near(bent.legs[1], 0.24, 1e-9) && near(bent.legs[2], 0.44, 1e-9) && near(bent.legs[0], 0.08, 1e-9), "{bent:?}");
        assert_eq!(stirrup.pieces(&rules), [(bent, 20)]);
        // a hairpin with legs of 600, 230 apart on its centre line
        let hairpin = BarRow { kind: BarKind::Extra, diameter: 0.012, count: 5, length: 0.0, shape: BarShape::Hairpin(0.6, 0.218), extra: None, extra: None, area: None };
        assert!(hairpin.bent().name() == ShapeName::U && near(hairpin.bent().legs[1], 0.23, 1e-9));
        // its legs run from the centre line of the bar that joins them: 606 outside
        assert!(near(hairpin.bent().legs[0], 0.606, 1e-9) && near(hairpin.bent().legs[2], 0.606, 1e-9));
        // so an L of a starter and a hairpin with the same leg are measured alike
        let starter = BarRow { shape: BarShape::Starter(0.6, 0.218), ..hairpin };
        assert_eq!(starter.bent().legs[0], hairpin.bent().legs[0]);
        // a bottom bar of 9 m is one bar; one of 20 m is two that lap
        let short = BarRow { kind: BarKind::NetBottom, diameter: 0.012, count: 30, length: 9.0, shape: BarShape::Straight, extra: None, extra: None, area: None };
        assert_eq!(short.pieces(&rules), [(Bent::straight(9.0, 0.012), 30)]);
        // a round stirrup is not cut or bent at corners, and weighs what its row says
        let hoop = BarRow { kind: BarKind::Stirrup, length: 1.2, shape: BarShape::Hoop(0.35), ..short }.pieces(&rules);
        assert!(hoop.len() == 1 && (hoop[0].0.length() - 1.2).abs() < 1e-9 && hoop[0].1 == 30);
        let long = BarRow { length: 20.0, ..short };
        let made = long.pieces(&rules);
        // Ø12 in C30/37, all lapped at one place: 1.5 × 429 mm, in whole centimetres 0.65
        assert_eq!(made.len(), 2);
        assert!(near(made[0].0.length(), 12.0, 1e-9) && near(made[1].0.length(), 20.0 - 12.0 + 0.65, 1e-9) && made.iter().all(|(_, n)| *n == 30), "{made:?}");
        // the same bar in the top net laps longer
        let top = BarRow { kind: BarKind::NetTop, ..long }.pieces(&rules);
        assert!(top[1].0.length() > made[1].0.length());
    }

    #[test]
    fn a_field_of_long_bars_and_its_edge_bars_come_into_the_schedule() {
        // a slab of 30 by 8 m, 300 thick, Ø12-150 along its length, cover 35, laps of 0.6
        let along = count_along(8.0, 0.150, 0.035);
        assert_eq!(along, 53);
        let rows = straight_rows(&[(30.0 - 0.07, along)], 0.012, STOCK_LENGTH, 0.6);
        // each of the 53 bars is 12 + 12 + the rest
        assert_eq!(rows.iter().map(|(_, n)| *n).collect::<Vec<_>>(), [53, 53, 53]);
        let schedule = marks(&rows);
        assert_eq!(schedule.iter().map(|m| m.count).collect::<Vec<_>>(), [106, 53]);
        // the edge along the 8 m: a U of 230 between two legs of 600, one every 150
        let edge = edge_bar(0.300, 0.035, 0.6, 0.012).unwrap();
        assert!(edge.name() == ShapeName::U && edge.legs.len() == 3 && near(edge.legs[1], 0.23, 1e-9), "{edge:?}");
        assert_eq!(edge_bar(0.100, 0.035, 0.6, 0.020), None);
        assert_eq!((count_along(0.05, 0.15, 0.035), count_along(0.07, 0.15, 0.035)), (0, 1));
    }

    fn near(a: f64, b: f64, within: f64) -> bool {
        (a - b).abs() <= within
    }

    #[test]
    fn a_bar_is_cut_to_the_length_of_its_centre_line() {
        // Ø12: mandrel 48, so the centre line bends at a radius of 30 and the outside at 36
        assert!(near(mandrel(0.012), 0.048, 1e-12) && near(mandrel(0.020), 0.140, 1e-12));
        assert!(near(Bent::straight(3.0, 0.012).length(), 3.0, 1e-12));
        // an L of 500 by 300: each leg gives up 36 to the bend, which is a quarter circle of 30
        let l = Bent::l(0.5, 0.3, 0.012);
        assert!(near(l.length(), 0.5 + 0.3 - 2.0 * 0.036 + FRAC_PI_2 * 0.030, 1e-12), "{}", l.length());
        // a hook of 180°: both legs measured to the outside of the bend, half a circle between
        let hooked = Bent::straight(2.0, 0.012).hooked(None, Some((180.0, 0.1)));
        assert!(near(hooked.length(), 2.0 + 0.1 - 2.0 * 0.036 + PI * 0.030, 1e-12));
        // its weight: 0.888 kg a metre of Ø12
        assert!(near(Bent::straight(1.0, 0.012).weight(), 0.888, 0.001));
    }

    #[test]
    fn the_centre_line_is_as_long_as_the_bar_and_ends_where_its_legs_lead() {
        for bar in [Bent::l(0.5, 0.3, 0.012), Bent::u(0.4, 0.6, 0.4, 0.016), Bent::crank(0.8, 0.1, 0.8, 45.0, 0.020), Bent::stirrup(0.3, 0.5, 0.1, 0.008)] {
            assert!(bar.makeable(), "{bar:?}");
            let line = bar.centre_line(64);
            let drawn: f64 = line.windows(2).map(|w| (w[1] - w[0]).length()).sum();
            assert!(near(drawn, bar.length(), 1e-4), "{bar:?}: {drawn} drawn, {} long", bar.length());
        }
        // an L along x then up: it ends above its start, half a diameter inside its outer sizes
        let end = *Bent::l(0.5, 0.3, 0.012).centre_line(8).last().unwrap();
        assert!(near(end.x, 0.5 - 0.006, 1e-9) && near(end.y, 0.3 - 0.006, 1e-9), "{end:?}");
        // a crank steps its offset aside and runs on as it came
        let cranked = Bent::crank(0.8, 0.1, 0.8, 45.0, 0.020).centre_line(8);
        let (a, b) = (cranked[cranked.len() - 2], cranked[cranked.len() - 1]);
        assert!(near(b.y, 0.1, 0.02) && near(a.y, b.y, 1e-9), "{a:?} {b:?}");
    }

    #[test]
    fn a_bar_is_named_after_its_bends_and_one_too_short_to_bend_cannot_be_made() {
        assert_eq!(Bent::straight(1.0, 0.012).name(), ShapeName::Straight);
        assert_eq!(Bent::l(0.5, 0.3, 0.012).name(), ShapeName::L);
        assert_eq!(Bent::u(0.4, 0.6, 0.4, 0.012).name(), ShapeName::U);
        assert_eq!(Bent::crank(0.8, 0.1, 0.8, 45.0, 0.012).name(), ShapeName::Z);
        assert_eq!(Bent::stirrup(0.3, 0.5, 0.1, 0.008).name(), ShapeName::Stirrup);
        assert_eq!(Bent::straight(1.0, 0.012).hooked(Some((180.0, 0.1)), Some((180.0, 0.1))).name(), ShapeName::Hooked);
        // a leg of 30 mm between two bends that take 36 each
        assert!(!Bent::u(0.4, 0.03, 0.4, 0.012).makeable());
        assert!(!Bent { diameter: 0.012, legs: vec![1.0, 1.0], bends: vec![] }.makeable());
    }

    #[test]
    fn a_bar_is_anchored_and_lapped_as_the_code_asks() {
        // C30/37, Ø16, good bond: fctd 1.35, fbd 3.04 N/mm², so 572 mm (about 36 diameters)
        assert!(near(bond_strength(30.0, 0.016, Bond::Good), 3.04, 0.01), "{}", bond_strength(30.0, 0.016, Bond::Good));
        let anchored = anchorage_length(0.016, 500.0, 30.0, Bond::Good);
        assert!(near(anchored, 0.572, 0.002), "{anchored}");
        // poor bond holds 0.7 as well, a bar over Ø32 less
        assert!(near(anchorage_length(0.016, 500.0, 30.0, Bond::Poor), anchored / 0.7, 1e-9));
        assert!(near(bond_strength(30.0, 0.040, Bond::Good), 0.92 * bond_strength(30.0, 0.032, Bond::Good), 1e-9));
        // lapped all at one place: half as much again; a quarter at a place: the anchorage length
        assert!(near(lap_length(0.016, 500.0, 30.0, Bond::Good, 1.0), 1.5 * anchored, 1e-9));
        assert!(near(lap_length(0.016, 500.0, 30.0, Bond::Good, 0.25), anchored, 1e-9));
        // never under 200 mm
        assert!(near(lap_length(0.008, 500.0, 90.0, Bond::Good, 0.25), 0.2, 0.05));
    }

    #[test]
    fn a_row_weighs_what_its_pieces_weigh() {
        // 20 m of Ø16: 1.578 kg a metre and a lap of 1.5 × 572 mm, in whole centimetres 860
        let row = BarRow { kind: BarKind::Bottom, diameter: 0.016, count: 3, shape: BarShape::Straight, length: 20.0, extra: None, area: None };
        assert!(near(row.made_weight(&Detailing::default()), 3.0 * 20.86 * 1.578, 0.05), "{}", row.made_weight(&Detailing::default()));
        // a stirrup by its hooks and its bends, as `Bent` cuts it
        let stirrup = BarRow { kind: BarKind::Stirrup, diameter: 0.008, count: 40, shape: BarShape::Stirrup(0.232, 0.432), length: 1.488, extra: None, area: None };
        assert!(near(stirrup.made_weight(&Detailing::default()), 40.0 * 1.468 * 0.3946, 0.05), "{}", stirrup.made_weight(&Detailing::default()));
    }

    #[test]
    fn a_run_longer_than_the_stock_is_made_of_pieces_that_lap() {

        assert_eq!(pieces(8.0, 12.0, 0.6), [8.0]);
        // 30 m with laps of 0.6: 12 + 12 + 7.2, and laid they cover the 30 m
        let made = pieces(30.0, 12.0, 0.6);
        assert_eq!(made.len(), 3);
        assert!(near(made.iter().sum::<f64>() - 2.0 * 0.6, 30.0, 1e-9) && made.iter().all(|p| *p <= 12.0 + 1e-9), "{made:?}");
        assert!(near(made[2], 7.2, 1e-9));
        // a rest of under two laps is shared with the piece before it
        let evened = pieces(12.5, 12.0, 0.6);
        assert!(near(evened[0], evened[1], 1e-9) && near(evened.iter().sum::<f64>() - 0.6, 12.5, 1e-9), "{evened:?}");
        assert!(pieces(0.0, 12.0, 0.6).is_empty() && pieces(30.0, 12.0, 12.0).is_empty());
    }

    #[test]
    fn equal_bars_get_one_mark_and_the_totals_are_the_order() {
        let bars = [
            (Bent::straight(3.0, 0.012), 10),
            (Bent::l(0.5, 0.3, 0.016), 4),
            (Bent::straight(3.0004, 0.012), 5),
            (Bent::straight(4.0, 0.012), 2),
            (Bent::straight(1.0, 0.012), 0),
        ];
        let schedule = marks(&bars);
        // the thickest first, then the longest; the two bars of 3 m (within a millimetre) are one
        assert_eq!(schedule.iter().map(|m| (m.number, (m.bar.diameter * 1000.0).round() as u32, m.count)).collect::<Vec<_>>(), [(1, 16, 4), (2, 12, 2), (3, 12, 15)]);
        let order = totals(&schedule);
        assert_eq!(order.len(), 2);
        assert!(near(order[0].0, 0.012, 1e-9) && near(order[0].1, 2.0 * 4.0 + 15.0 * 3.0, 1e-9));
        assert!(near(order[0].2, 53.0 * 0.888, 0.05), "{}", order[0].2);
    }

    #[test]
    fn a_bar_walked_from_its_other_end_or_turned_over_is_the_same_bar() {
        let l = Bent::l(0.5, 0.3, 0.012);
        assert!(l.same_as(&Bent::l(0.3, 0.5, 0.012)));
        assert!(l.same_as(&Bent { bends: vec![-90.0], ..l.clone() }));
        // a hook at the start is one at the end
        let hooked = |start, end| Bent::straight(2.0, 0.012).hooked(start, end);
        assert!(hooked(Some((180.0, 0.1)), None).same_as(&hooked(None, Some((180.0, 0.1)))));
        // a crank with unequal ends, the other way round
        assert!(Bent::crank(0.8, 0.1, 0.5, 45.0, 0.02).same_as(&Bent::crank(0.5, 0.1, 0.8, 45.0, 0.02)));
        // other legs, or a U against a Z of the same legs, stay other bars
        assert!(!l.same_as(&Bent::l(0.5, 0.31, 0.012)));
        let u = Bent::u(0.4, 0.2, 0.3, 0.012);
        assert!(!u.same_as(&Bent { bends: vec![90.0, -90.0], ..u.clone() }) && !u.same_as(&Bent::u(0.2, 0.4, 0.3, 0.012)));
        // so they come under one mark
        let schedule = marks(&[(l, 4), (Bent::l(0.3, 0.5, 0.012), 6)]);
        assert_eq!(schedule.iter().map(|m| m.count).collect::<Vec<_>>(), [10]);
    }

    #[test]
    fn a_stirrup_is_a_round_rod_with_bent_corners() {

        // Ø8, 232 by 432 on its centre line, two chords a corner: twelve points round
        let line = stirrup_loop(0.232, 0.432, 0.008, 2).expect("a loop");
        assert_eq!(line.len(), 12);
        // it stays inside its sizes and its corners are cut off round the mandrel
        assert!(line.iter().all(|(p, _)| p.x.abs() <= 0.116 + 1e-9 && p.y.abs() <= 0.216 + 1e-9));
        assert!(!line.iter().any(|(p, _)| near(p.x.abs(), 0.116, 1e-9) && near(p.y.abs(), 0.216, 1e-9)));
        let in_space: Vec<_> = line.iter().map(|(p, way)| (glam::DVec3::new(p.x, p.y, 1.0), glam::DVec3::new(way.x, way.y, 0.0))).collect();
        let solid = rod(&in_space, glam::DVec3::Z, 0.008, true).expect("a closed rod");
        // about the steel of its length: the loop is 2 × (232 + 432) less what the corners save
        let around: f64 = (0..line.len()).map(|k| (line[(k + 1) % line.len()].0 - line[k].0).length()).sum();
        let steel = PI * 0.004 * 0.004 * around;
        assert!(near(solid.volume(), steel, 0.08 * steel), "{} against {steel}", solid.volume());
        let (lo, hi) = solid.bounds();
        assert!(near(hi.z - lo.z, 0.008, 0.001) && near(hi.x - lo.x, 0.240, 0.002), "{lo:?} {hi:?}");
        // an open rod has two ends; one too small to bend is none
        assert!(rod(&in_space[..3], glam::DVec3::Z, 0.008, false).is_ok());
        assert_eq!(stirrup_loop(0.03, 0.4, 0.008, 2), None);
    }

    #[test]
    fn a_schedule_comes_to_a_weight_a_weight_per_cubic_metre_and_a_mean_diameter() {
        // 100 m of Ø12 and 100 m of Ø20 in 2 m³ of concrete
        let schedule = marks(&[(Bent::straight(10.0, 0.012), 10), (Bent::straight(10.0, 0.020), 10)]);
        let (weight, per_m3, mean) = quantities(&schedule, 2.0);
        assert!(near(weight, 88.8 + 246.6, 0.1), "{weight}");
        assert!(near(per_m3.unwrap(), weight / 2.0, 1e-9) && near(mean.unwrap(), 0.016, 1e-9));
        assert_eq!(quantities(&[], 0.0), (0.0, None, None));
    }

    #[test]
    fn the_examples_of_the_guideline_are_written_as_the_guideline_prints_them() {
        // the worked example of the checksum
        assert_eq!(checksum("abcde@C"), 78);
        let written = |bar: Bent| bvbs("TestPDF", "417", "a", "B500A", &[Mark { number: 1, bar, count: 10 }]);
        // example 1: an L of 400 and 600
        assert_eq!(written(Bent::l(0.4, 0.6, 0.012)), "BF2D@HjTestPDF@r417@ia@p1@l1000@n10@e0.888@d12@gB500A@s48@v@Gl400@w90@l600@w0@C72@\r\n");
        // example 2: a bar of 600 with a hook of 180° and 100 at both ends
        let hooks = Bent::straight(0.6, 0.012).hooked(Some((180.0, 0.1)), Some((180.0, 0.1)));
        assert_eq!(written(hooks), "BF2D@HjTestPDF@r417@ia@p1@l800@n10@e0.710@d12@gB500A@s48@v@Gl100@w180@l600@w180@l100@w0@C71@\r\n");
        // example 3: up, along, a crank of 45° down and back
        let cranked = Bent { diameter: 0.012, legs: vec![0.1, 0.3, 0.424, 0.3, 0.1], bends: vec![90.0, 45.0, -45.0, -90.0] };
        assert_eq!(written(cranked), "BF2D@HjTestPDF@r417@ia@p1@l1224@n10@e1.087@d12@gB500A@s48@v@Gl100@w90@l300@w45@l424@w-45@l300@w-90@l100@w0@C82@\r\n");
    }

    #[test]
    fn the_rules_take_the_concrete_of_an_element_and_name_the_steel() {
        let rules = Detailing::default();
        assert_eq!(rules.in_concrete(Some("C35/45")).fck, 35.0);
        assert_eq!((rules.in_concrete(Some("S355")).fck, rules.in_concrete(None).fck, rules.in_concrete(Some("C5/6")).fck), (30.0, 30.0, 30.0));
        assert_eq!(rules.steel(), "B500B");
        // stronger concrete holds a bar better: a shorter lap
        let row = BarRow { kind: BarKind::NetBottom, diameter: 0.016, count: 1, length: 20.0, shape: BarShape::Straight, extra: None, extra: None, area: None };
        assert!(row.pieces(&rules.in_concrete(Some("C45/55")))[1].0.length() < row.pieces(&rules)[1].0.length());
    }

    #[test]
    fn a_schedule_is_written_as_lines_a_bending_machine_reads() {
        let schedule = marks(&[(Bent::l(0.5, 0.3, 0.012), 8)]);
        let file = bvbs("Project@1", "W-01", "", "B500B", &schedule);
        assert!(file.ends_with("@\r\n") && file.lines().count() == 1);
        // the separator in a name is taken out; one leg after the other, each with its bend
        assert!(file.starts_with("BF2D@HjProject 1@rW-01@i@p1@l800@n8@e0.710@d12@gB500B@s48@v@Gl500@w90@l300@w0@C"), "{file}");
        // the checksum closes the line: with it, the characters up to and with its letter sum to 96 modulo 32
        let (body, sum) = file.trim_end().trim_end_matches('@').rsplit_once('C').unwrap();
        let counted: u32 = body.bytes().map(u32::from).sum::<u32>() + u32::from(b'C');
        assert_eq!(sum.parse::<u32>().unwrap(), 96 - counted % 32);
    }

    #[test]
    fn the_steel_a_calculation_asks_for_becomes_bars_a_fixer_lays() {
        assert!(near(Laid { diameter: 0.012, spacing: 0.150 }.area(), 753.98, 0.01));
        assert_eq!(Laid { diameter: 0.012, spacing: 0.150 }.text(), "Ø12-150");
        // 700 mm²/m: Ø12-150 (754) is the least steel that is enough
        assert_eq!(practical(700.0).map(|l| l.text()).as_deref(), Some("Ø12-150"));
        // 1300 mm²/m: Ø16-150 (1340)
        assert_eq!(practical(1300.0).map(|l| l.text()).as_deref(), Some("Ø16-150"));
        assert_eq!(practical(1.0e6), None);
        // a net for 510 everywhere and 1100 over a support: Ø10-150 (524) and Ø12 between (754)
        let (net, extra) = net_and_extra(510.0, 1100.0).unwrap();
        assert_eq!((net.text(), extra.map(|e| e.text())), ("Ø10-150".to_string(), Some("Ø12-150".to_string())));
        assert_eq!(net_and_extra(500.0, 400.0).unwrap().1, None);
    }
}
