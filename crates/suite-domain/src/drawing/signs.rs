//! The signs of a working drawing that are no line, no text and no dimension of their own: the
//! mark of a net, the thickness and the top of a slab, the short mark of a section, the frame of
//! a detail, a level with its height, a text with its leader. A view keeps them in its
//! presentation (`signs`), each by what it is, where it stands on the view's drawing (metres) and
//! what it says; how large they are is on paper (millimetres), so a scale leaves them as large.
//! [`art`] makes what is drawn of them, for the screen and for every export alike.
//!
//! A view may also say how its grid lines and levels look (`look`): a bubble at one end, a bold
//! letter, a colour. They are then drawn here too.

use crate::document::Document;
use crate::drawing2d::{Align, Datum2, Pen, Text2d};
use bim_library::drawing::Drawn;
use glam::DVec2;
use serde_json::Value;
use std::borrow::Cow;
use std::sync::Arc;

/// The typeface and the size (millimetres of paper, to the em) of a sign's text that says none.
const FAMILY: &str = "Segoe UI";
pub mod edit;
pub mod legend;
mod measures;
pub mod repeat;
pub mod place;

const SMALL: f64 = 2.65;
const LARGE: f64 = 3.53;
/// How wide the sign for a bar's diameter is and a thin space, to the em of its text.
const BAR_SIGN: f64 = 0.71;
const THIN_SPACE: f64 = 0.113;

/// The sign for a bar's diameter in a text: it is drawn, for few typefaces have it.
pub const DIAMETER: char = '⌀';

/// What is drawn of a sign, in order, on the view's own drawing (metres).
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Nothing of the view shows within this convex outline.
    Mask(Vec<[f64; 2]>),
    Area(Vec<[f64; 2]>, [u8; 3]),
    /// A line, as wide as this on paper (millimetres).
    Line([f64; 2], [f64; 2], f64, [u8; 3]),
    Text(Text2d),
}

const BLACK: [u8; 3] = [0; 3];

fn point(v: &Value) -> Option<DVec2> {
    Some(DVec2::new(v.get(0)?.as_f64()?, v.get(1)?.as_f64()?)).filter(|p| p.is_finite())
}

fn points(v: &Value) -> Vec<DVec2> {
    v.as_array().into_iter().flatten().filter_map(point).collect()
}

fn colour(v: &Value) -> Option<[u8; 3]> {
    serde_json::from_value(v.clone()).ok()
}

fn number(v: &Value, or: f64) -> f64 {
    v.as_f64().filter(|n| n.is_finite()).unwrap_or(or)
}

/// How wide `text` is in `family`, to the em. The typeface of the signs is measured as it is
/// drawn: by its own file where it is installed, else by the app's own font. Of another family it
/// is an estimate.
pub fn em_width(text: &str, family: &str, bold: bool, italic: bool) -> f64 {
    let bytes = (family == FAMILY).then(|| crate::typeface::segoe_ui_of(bold, italic).unwrap_or_else(|| own_font(bold)));
    width_in(bytes, text)
}

/// The file of the app's own font that stands in for a typeface the system lacks.
fn own_font(bold: bool) -> &'static [u8] {
    openaec_ui::fonts::FILES[if bold { 2 } else { 1 }]
}

/// How wide `text` is in the font of a file, to the em; an estimate without one.
fn width_in(bytes: Option<&[u8]>, text: &str) -> f64 {
    let Some(face) = bytes.and_then(|bytes| ttf_parser::Face::parse(bytes, 0).ok()) else { return text.chars().count() as f64 * 0.54 };
    let units = f64::from(face.units_per_em());
    text.chars().map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).map_or(0.54, |a| f64::from(a) / units)).sum()
}

/// What draws a sign: the scale, and what is drawn so far.
struct Draw {
    /// Metres of the drawing to a millimetre of paper.
    mm: f64,
    ops: Vec<Op>,
}

/// How a text of a sign is set.
#[derive(Clone, Copy)]
struct Set {
    size: f64,
    align: Align,
    angle: f64,
    bold: bool,
    italic: bool,
    colour: [u8; 3],
}

impl Set {
    fn of(size: f64) -> Self {
        Set { size, align: Align::Left, angle: 0.0, bold: false, italic: false, colour: BLACK }
    }
}

impl Draw {
    fn line(&mut self, a: DVec2, b: DVec2, width: f64, colour: [u8; 3]) {
        if a.distance(b) > 1e-9 {
            self.ops.push(Op::Line(a.to_array(), b.to_array(), width, colour));
        }
    }

    fn path(&mut self, points: &[DVec2], width: f64, colour: [u8; 3]) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, colour);
        }
    }

    fn area(&mut self, points: &[DVec2], colour: [u8; 3]) {
        self.ops.push(Op::Area(points.iter().map(|p| p.to_array()).collect(), colour));
    }

    fn mask(&mut self, points: &[DVec2]) {
        self.ops.push(Op::Mask(points.iter().map(|p| p.to_array()).collect()));
    }

    /// The points of an arc about `c` (radius in metres of the drawing).
    fn arc(c: DVec2, r: f64, from: f64, sweep: f64, n: usize) -> Vec<DVec2> {
        (0..=n).map(|k| c + DVec2::from_angle(from + sweep * k as f64 / n as f64) * r).collect()
    }

    fn circle(&mut self, c: DVec2, r: f64, width: f64, colour: [u8; 3]) {
        let round = Self::arc(c, r, 0.0, std::f64::consts::TAU, 48);
        self.path(&round, width, colour);
    }

    /// The sign for a bar's diameter: a ring with a stroke through it and two short ones over
    /// its end, about `c`, `k` times as large as beside a text of 3.53 mm.
    fn bar_sign(&mut self, c: DVec2, k: f64, angle: f64, colour: [u8; 3]) {
        let turn = DVec2::from_angle(angle);
        let mm = self.mm * k;
        let at = |x: f64, y: f64| c + turn.rotate(DVec2::new(x, y)) * mm;
        let ring: Vec<DVec2> = (0..=16).map(|i| at(0.48 * (i as f64 * std::f64::consts::TAU / 16.0).cos(), 0.48 * (i as f64 * std::f64::consts::TAU / 16.0).sin())).collect();
        self.path(&ring, 0.18, colour);
        for (a, b) in [((-0.59, -1.10), (0.80, 1.61)), ((0.26, 1.42), (1.16, 1.42)), ((0.07, 1.05), (0.97, 1.05))] {
            self.line(at(a.0, a.1), at(b.0, b.1), 0.18, colour);
        }
    }

    /// How wide `text` is on the drawing (metres), its signs for a diameter with it.
    fn width(&self, text: &str, set: Set) -> f64 {
        let em: f64 = text.split_inclusive([DIAMETER, '\u{2009}']).map(|run| {
            let end = if run.ends_with(DIAMETER) { BAR_SIGN } else if run.ends_with('\u{2009}') { THIN_SPACE } else { 0.0 };
            em_width(run.trim_end_matches([DIAMETER, '\u{2009}']), FAMILY, set.bold, set.italic) + end
        }).sum();
        em * set.size * self.mm
    }

    /// `text` on its foot at `at`, its signs for a diameter drawn. A line of it per line.
    fn text(&mut self, at: DVec2, text: &str, set: Set) {
        let (along, up) = (DVec2::from_angle(set.angle), DVec2::from_angle(set.angle + std::f64::consts::FRAC_PI_2));
        for (row, line) in text.lines().enumerate() {
            let back = match set.align {
                Align::Left => 0.0,
                Align::Center => self.width(line, set) / 2.0,
                Align::Right => self.width(line, set),
            };
            let mut q = at - up * (row as f64 * set.size * 1.34 * self.mm) - along * back;
            for run in line.split_inclusive([DIAMETER, '\u{2009}']) {
                let word = run.trim_end_matches([DIAMETER, '\u{2009}']);
                if !word.trim().is_empty() {
                    // (the text starts at its first letter, after the spaces before it)
                    let said = word.trim_start();
                    let at = q + along * em_width(&word[..word.len() - said.len()], FAMILY, set.bold, set.italic) * set.size * self.mm;
                    self.ops.push(Op::Text(Text2d { family: Some(Arc::from(FAMILY)), bold: set.bold, italic: set.italic, color: Some(set.colour), pen: Pen::Text, at: at.to_array(), height: set.size * self.mm, text: said.to_string(), align: Align::Left, angle: set.angle }));
                }
                q += along * em_width(word, FAMILY, set.bold, set.italic) * set.size * self.mm;
                if run.ends_with(DIAMETER) {
                    let k = set.size / LARGE;
                    self.bar_sign(q + (along * 1.22 + up * 1.19) * k * self.mm, k, set.angle, set.colour);
                    q += along * BAR_SIGN * set.size * self.mm;
                } else if run.ends_with('\u{2009}') {
                    q += along * THIN_SPACE * set.size * self.mm;
                }
            }
        }
    }

    /// The outline round a text of one line, for what must not show behind it.
    fn text_box(&self, at: DVec2, text: &str, set: Set) -> Vec<DVec2> {
        let (along, up) = (DVec2::from_angle(set.angle), DVec2::from_angle(set.angle + std::f64::consts::FRAC_PI_2));
        let w = self.width(text, set);
        let left = match set.align {
            Align::Left => 0.0,
            Align::Center => -w / 2.0,
            Align::Right => -w,
        };
        let (low, high) = (-0.25 * set.size * self.mm, 1.0 * set.size * self.mm);
        [(left, low), (left + w, low), (left + w, high), (left, high)].map(|(x, y)| at + along * x + up * y).to_vec()
    }

    /// A line in dashes that keep their size, alike from both its ends: what is over goes into its
    /// first and its last dash, each at least half a dash. One too short for that is whole.
    fn evenly(&mut self, a: DVec2, b: DVec2, dashes: &[f64], width: f64, colour: [u8; 3]) {
        let period: f64 = dashes.iter().sum();
        let Some((&dash, rest)) = dashes.split_first().filter(|_| period > 1e-6) else { return self.line(a, b, width, colour) };
        let (length, between) = (a.distance(b) / self.mm, rest.iter().sum::<f64>());
        let runs = ((length - between - dash) / period).floor();
        if !(0.0..1e4).contains(&runs) {
            return self.line(a, b, width, colour);
        }
        let end = (length - between - runs * period) / 2.0;
        let mut all = vec![end];
        all.extend(rest);
        for _ in 0..runs as usize {
            all.extend(dashes);
        }
        all.push(end);
        self.dashed(a, b, &all, width, colour);
    }

    /// A line in dashes (millimetres of paper), from its first end on.
    fn dashed(&mut self, a: DVec2, b: DVec2, dashes: &[f64], width: f64, colour: [u8; 3]) {
        let length = a.distance(b) / self.mm;
        if dashes.is_empty() || dashes.iter().sum::<f64>() <= 1e-6 || dashes.iter().any(|d| *d < 0.0) || length / dashes.iter().sum::<f64>() > 1e4 {
            return self.line(a, b, width, colour);
        }
        let u = (b - a).normalize_or_zero() * self.mm;
        let (mut d, mut k) = (0.0, 0);
        while d < length {
            let end = (d + dashes[k % dashes.len()]).min(length);
            if k % 2 == 0 {
                self.line(a + u * d, a + u * end, width, colour);
            }
            (d, k) = (end, k + 1);
        }
    }

    /// An arrow's head, filled, its point on `tip`, coming from `from`.
    fn head(&mut self, from: DVec2, tip: DVec2, long: f64, half: f64, colour: [u8; 3]) {
        let u = (tip - from).normalize_or_zero();
        let back = tip - u * long * self.mm;
        self.area(&[tip, back + u.perp() * half * self.mm, back - u.perp() * half * self.mm], colour);
    }
}

/// The mark of a net: a ring with an arm along each way its bars run, each with a triangle per
/// net that lies in it and what it is of.
fn net(d: &mut Draw, s: &Value) {
    let Some(at) = point(&s["at"]) else { return };
    let mm = d.mm;
    if let [a, b] = points(&s["diagonal"])[..] {
        d.line(a, b, 0.18, BLACK);
    }
    let r = 3.5 * mm;
    let round = Draw::arc(at, r, 0.0, std::f64::consts::TAU, 24);
    d.mask(&round);
    d.circle(at, r, 0.18, BLACK);
    let many = |k: usize| s["layers"][k].as_u64().unwrap_or(1).clamp(1, 4) as usize;
    let q = |x: f64, y: f64| at + DVec2::new(x, y) * mm;
    let says = |k: usize| s["text"][k].as_str().or_else(|| s["text"].as_str()).unwrap_or_default().trim_start_matches(DIAMETER).to_string();
    let set = Set::of(SMALL);
    d.line(q(3.58, 0.0), q(18.58, 0.0), 0.18, BLACK);
    d.line(q(0.0, 3.53), q(0.0, 18.02), 0.18, BLACK);
    for k in 0..many(0) {
        let x = 8.92 + 2.43 * k as f64;
        d.area(&[q(x, -1.21), q(x + 1.215, 0.0), q(x - 1.215, 0.0)], BLACK);
    }
    let first = 11.54;
    for k in 0..many(1) {
        let y = first + 2.43 * k as f64;
        d.area(&[q(1.21, y), q(0.0, y + 1.215), q(0.0, y - 1.215)], BLACK);
    }
    let (level, upright) = (says(0), says(1));
    if !level.is_empty() {
        let foot = q(7.08, 1.15);
        let outline = d.text_box(foot - DVec2::X * 2.3 * mm, &format!("{level}{DIAMETER}"), set);
        d.mask(&outline);
        d.text(foot, &level, set);
        d.bar_sign(q(5.43, 2.21), 1.12, 0.0, BLACK);
    }
    if !upright.is_empty() {
        let foot = q(-0.99, 9.71);
        let set = Set { angle: std::f64::consts::FRAC_PI_2, ..set };
        let outline = d.text_box(foot - DVec2::Y * 2.3 * mm, &format!("{upright}{DIAMETER}"), set);
        d.mask(&outline);
        d.text(foot, &upright, set);
        d.bar_sign(q(-2.03, 8.09), 1.12, std::f64::consts::FRAC_PI_2, BLACK);
    }
}

/// The thickness of a slab and the height of its top, each in a ring.
fn slab(d: &mut Draw, s: &Value) {
    let Some(at) = point(&s["at"]) else { return };
    let set = Set { align: Align::Center, colour: [30; 3], ..Set::of(LARGE) };
    for (k, side) in [0.0, 9.95].into_iter().enumerate() {
        let c = at + DVec2::X * side * d.mm;
        d.circle(c, 4.97 * d.mm, 0.18, BLACK);
        d.text(c - DVec2::Y * 1.3 * d.mm, s["text"][k].as_str().unwrap_or_default(), set);
    }
}

/// A sign with what it takes from the view it is of: its name, and the way that looks.
fn said<'a>(doc: &Document, s: &'a Value) -> Cow<'a, Value> {
    if !matches!(s["kind"].as_str(), Some("section" | "callout")) {
        return Cow::Borrowed(s);
    }
    let of = s["view"].as_str();
    let mut out = s.clone();
    // no words of its own, or none typed yet: the name of the view
    if let Some(name) = of.and_then(|path| doc.view_name(path)).filter(|_| s["text"].as_str().is_none_or(|t| t.trim().is_empty())) {
        out["text"] = name.into();
    }
    // a detail that is on a sheet is called with the number of that
    let sheet = |path: &str| doc.sheets().iter().find(|sheet| sheet.views.iter().any(|v| v.plan == path)).map(|sheet| sheet.number.clone());
    if let Some(number) = of.filter(|_| s["kind"] == "callout").and_then(sheet).filter(|n| !n.is_empty()) {
        out["sheet"] = number.into();
    }
    if let Some(view) = of.and_then(|path| doc.section(path)) {
        out["looks"] = serde_json::json!(view.axes().1);
    }
    Cow::Owned(out)
}

/// The short mark of a section: a stretch of its line with an open arrow the way it looks.
fn section(d: &mut Draw, s: &Value) {
    let Some(at) = point(&s["at"]) else { return };
    let looks = point(&s["looks"]).unwrap_or(DVec2::Y).normalize_or_zero();
    // the stretch runs from the corner into the drawing
    let along = if number(&s["way"], 1.0) < 0.0 { looks.perp() } else { -looks.perp() };
    let mm = d.mm;
    d.line(at + along * number(&s["length"], 15.6) * mm, at, 0.35, BLACK);
    let back = at + looks * 3.15 * mm;
    d.line(at, back, 0.35, BLACK);
    let (a, b, tip) = (back + looks.perp() * 0.92 * mm, back - looks.perp() * 0.92 * mm, back + looks * 2.53 * mm);
    for (p, q) in [(a, b), (b, tip), (tip, a)] {
        d.line(p, q, 0.35, BLACK);
    }
    label(d, s, s["text"].as_str().unwrap_or_default(), at);
}

/// The name beside a mark, in italics, `label` millimetres from it.
fn label(d: &mut Draw, s: &Value, name: &str, from: DVec2) {
    let Some(shift) = point(&s["label"]).filter(|_| !name.is_empty()) else { return };
    let set = Set { italic: true, ..Set::of(number(&s["size"], SMALL)) };
    let foot = from + shift * d.mm;
    let outline = d.text_box(foot, name, set);
    d.mask(&outline);
    d.text(foot, name, set);
}

/// The frame round what a detail shows, with its name; where the detail is on a sheet a ring beside
/// it has its number over that of the sheet.
fn callout(d: &mut Draw, s: &Value) {
    let (Some(a), Some(b)) = (point(&s["from"]), point(&s["to"])) else { return };
    let (lo, hi) = (a.min(b), a.max(b));
    let r = (number(&s["radius"], 3.17) * d.mm).min((hi - lo).min_element() / 2.0);
    use std::f64::consts::{FRAC_PI_2 as Q, PI};
    let mut round = Vec::new();
    for (c, from) in [(hi - r, 0.0), (DVec2::new(lo.x + r, hi.y - r), Q), (lo + r, PI), (DVec2::new(hi.x - r, lo.y + r), PI + Q)] {
        round.extend(Draw::arc(c, r, from, Q, 8));
    }
    round.push(round[0]);
    d.path(&round, 0.35, BLACK);
    let name = s["text"].as_str().unwrap_or_default();
    let Some(sheet) = s["sheet"].as_str() else { return label(d, s, name, lo) };
    const RING: f64 = 5.0;
    let away = point(&s["label"]).unwrap_or(DVec2::ZERO);
    let way = if away.length() > 1e-6 { away.normalize() } else { DVec2::new(-1.0, -1.0).normalize() };
    let at = lo + way * away.length().max(RING + 2.5) * d.mm;
    // the frame's corner is round: the line starts on its bend
    let bend = lo + r - (DVec2::ONE.normalize() * r);
    let u = (bend - at).normalize_or_zero();
    let ring = Draw::arc(at, RING * d.mm, 0.0, std::f64::consts::TAU, 32);
    d.line(bend, at + u * RING * d.mm, 0.25, BLACK);
    d.mask(&ring);
    d.circle(at, RING * d.mm, 0.25, BLACK);
    d.line(at - DVec2::X * RING * d.mm, at + DVec2::X * RING * d.mm, 0.25, BLACK);
    // "Detail 1" is 1 in the ring
    let short = name.split_whitespace().last().unwrap_or_default();
    let fits = |words: &str, size: f64| size.min(8.0 / (words.chars().count().max(1) as f64 * 0.62));
    let (upper, lower) = (fits(short, 3.0), fits(sheet, 2.5));
    d.text(at + DVec2::Y * 1.0 * d.mm, short, Set { align: Align::Center, bold: true, ..Set::of(upper) });
    d.text(at - DVec2::Y * (1.0 + lower * 0.75) * d.mm, sheet, Set { align: Align::Center, ..Set::of(lower) });
}

/// A height on an upright view: an open triangle with its point on it and what it is.
fn level(d: &mut Draw, s: &Value) {
    let Some(at) = point(&s["at"]) else { return };
    let mm = d.mm;
    let q = |x: f64, y: f64| at + DVec2::new(x, y) * mm;
    let name = s["name"].as_str().unwrap_or_default();
    let high = (at.y * 1000.0).round() as i64;
    let says = s["text"].as_str().map_or_else(|| format!("{high}"), String::from);
    d.line(q(-3.75, 0.0), q(number(&s["length"], 20.0), 0.0), 0.25, BLACK);
    for (a, b) in [(q(0.0, 0.0), q(2.0, 2.0)), (q(2.0, 2.0), q(-2.0, 2.0)), (q(-2.0, 2.0), q(0.0, 0.0))] {
        d.line(a, b, 0.25, BLACK);
    }
    d.text(q(2.34, 0.92), &says, Set::of(2.82));
    if !name.is_empty() {
        d.text(q(2.34, -2.55), name, Set { colour: [128; 3], ..Set::of(2.12) });
    }
}

/// A text with its leaders: each runs from the text to its point, there with an arrow's head
/// unless `head` is 0. With `frame` it stands in a box.
fn leader(d: &mut Draw, s: &Value) {
    let ink = colour(&s["color"]).unwrap_or(BLACK);
    let width = number(&s["width"], 0.18);
    let long = number(&s["head"], 1.8);
    for line in s["lines"].as_array().into_iter().flatten() {
        let line = points(line);
        d.path(&line, width, ink);
        if let (true, [.., from, tip]) = (long > 0.0, &line[..]) {
            let half = number(&s["head_half"], long * 0.18);
            d.head(*from, *tip, long, half, ink);
        }
    }
    let Some(at) = point(&s["at"]) else { return };
    let text = s["text"].as_str().unwrap_or_default();
    let align = match s["align"].as_str() {
        Some("center") => Align::Center,
        Some("right") => Align::Right,
        _ => Align::Left,
    };
    let set = Set { align, colour: ink, italic: s["italic"] == true, bold: s["bold"] == true, ..Set::of(number(&s["size"], LARGE)) };
    if s["frame"] == true {
        let wide = text.lines().map(|l| d.width(l, set)).fold(0.0, f64::max);
        let (lo, hi) = (at + DVec2::new(-1.5 * d.mm, -(text.lines().count().max(1) as f64 - 1.0) * set.size * 1.34 * d.mm - 2.77 * d.mm), at + DVec2::new(wide + 1.6 * d.mm, 6.86 * d.mm));
        let round = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y), lo];
        d.mask(&round[..4]);
        d.path(&round, width, ink);
    } else if s["opaque"] != false && !text.is_empty() && text.lines().count() == 1 {
        let outline = d.text_box(at, text, set);
        d.mask(&outline);
    }
    d.text(at, text, set);
}

/// A line of its own: whole, in dashes (millimetres of paper), or as the teeth of a joint.
fn stretch(d: &mut Draw, s: &Value) {
    let line = points(&s["points"]);
    let (width, ink) = (number(&s["width"], 0.18), colour(&s["color"]).unwrap_or(BLACK));
    if s["teeth"] == true {
        for pair in line.windows(2) {
            let (run, step) = (pair[0].distance(pair[1]), 0.177 * d.mm);
            let n = ((run / step).round() as usize).clamp(1, 4000);
            let up = (pair[1] - pair[0]).normalize_or_zero().perp() * step;
            let teeth: Vec<DVec2> = (0..=n).map(|k| pair[0].lerp(pair[1], k as f64 / n as f64) + if k % 2 == 0 { DVec2::ZERO } else { up }).collect();
            d.path(&teeth, width, ink);
        }
        return;
    }
    let dashes: Vec<f64> = serde_json::from_value(s["dashes"].clone()).unwrap_or_default();
    for pair in line.windows(2) {
        d.dashed(pair[0], pair[1], &dashes, width, ink);
    }
}

/// Bars cut across and small holes: a round spot at each point, filled unless `hollow`.
fn dots(d: &mut Draw, s: &Value) {
    let (r, ink) = (number(&s["size"], 0.3) / 2.0 * d.mm, colour(&s["color"]).unwrap_or(BLACK));
    for c in points(&s["points"]) {
        if s["hollow"] == true {
            d.circle(c, r, number(&s["width"], 0.25), ink);
        } else {
            d.area(&Draw::arc(c, r, 0.0, std::f64::consts::TAU, 16), ink);
        }
    }
}

/// A grid line or a level as a view with a look of its own draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub name: String,
    /// The height of a level; none for a grid line.
    pub level: Option<f64>,
    /// Its low end (on the left, or below) and its high one: always on the line of the model.
    pub ends: [[f64; 2]; 2],
    /// Whether a bubble stands at the low end, and at the high one.
    pub heads: [bool; 2],
    /// The radius of the bubble, in millimetres of paper.
    pub bubble: f64,
}

/// The least a line keeps when an end of it is moved (metres).
const LEAST_RUN: f64 = 0.1;

impl Run {
    /// The way from the low end to the high one.
    pub fn along(&self) -> [f64; 2] {
        (DVec2::from(self.ends[1]) - DVec2::from(self.ends[0])).normalize_or_zero().to_array()
    }

    /// The middle of the bubble at the low end (0) or the high one (1) at 1 to `scale`; none
    /// where none stands.
    pub fn bubble_at(&self, end: usize, scale: f64) -> Option<[f64; 2]> {
        let out = DVec2::from(self.along()) * if end == 0 { -1.0 } else { 1.0 };
        self.heads[end].then(|| (DVec2::from(self.ends[end]) + out * self.bubble * scale / 1000.0).to_array())
    }

    /// The same line with its low end (0) or its high one (1) `by` further along it, from low to
    /// high; as it is when nothing would be left of it.
    pub fn moved(&self, end: usize, by: f64) -> Run {
        let mut out = self.clone();
        let along = DVec2::from(self.along());
        let length = DVec2::from(self.ends[0]).distance(DVec2::from(self.ends[1]));
        if by.is_finite() && length + if end == 0 { -by } else { by } >= LEAST_RUN {
            out.ends[end] = (DVec2::from(self.ends[end]) + along * by).to_array();
        }
        out
    }
}

/// The grid lines and levels among `all` that view `path` draws and how far each runs there; none
/// when the view does not say itself how they look. A stretch the view keeps for one is taken
/// along the line of the model: a grid line that moves takes it along.
pub fn runs(doc: &Document, path: &str, all: &[Datum2]) -> Vec<Run> {
    runs_of(&doc.view_presentation(path)["look"], all)
}

fn runs_of(look: &Value, all: &[Datum2]) -> Vec<Run> {
    if !look.is_object() {
        return Vec::new();
    }
    // only the named ones where the view names them
    let shown = look["show"].as_array();
    all.iter()
        .filter(|m| shown.is_none_or(|names| names.iter().any(|n| n.as_str() == Some(m.name.as_str()))))
        .filter_map(|m| {
            let (from, to) = (DVec2::from(m.a), DVec2::from(m.b));
            let along = (to - from).try_normalize()?;
            let (a, b) = match points(&look["runs"][&m.name])[..] {
                // (one square to the line is of another line with the same name)
                [a, b] if (b - a).dot(along).abs() > 1e-6 => (from + along * (a - from).dot(along), from + along * (b - from).dot(along)),
                _ => (from, to),
            };
            // the low end is the one on the left or below
            let (low, high) = if a.x + a.y <= b.x + b.y { (a, b) } else { (b, a) };
            let grid = &look["grid"];
            let heads = match look["heads"][&m.name].as_str().or(grid["heads"].as_str()) {
                Some(heads) => [heads != "high", heads != "low"],
                // as the line has them itself
                None if (a - low).length_squared() < (b - low).length_squared() => m.bare.map(|bare| !bare),
                None => [!m.bare[1], !m.bare[0]],
            };
            Some(Run {
                name: m.name.clone(),
                level: m.level,
                ends: [low.to_array(), high.to_array()],
                heads: if m.level.is_some() { [false; 2] } else { heads },
                bubble: number(&grid["bubble"], 3.0),
            })
        })
        .collect()
}

/// What draws a line that is picked, as the `look` of its view has it at 1 to `scale`: in `ink`
/// and heavier.
pub fn picked_art(look: &Value, scale: f64, run: &Run, ink: [u8; 3]) -> Vec<Op> {
    let mut d = Draw { mm: scale / 1000.0, ops: Vec::new() };
    if d.mm.is_finite() && d.mm > 0.0 {
        datum(&mut d, look, run);
    }
    edit::lit(&d.ops, ink)
}

impl Document {
    /// The look of view `path` with `change` made to it: whether that changed anything. A view
    /// that has no look of its own keeps none.
    fn change_look(&mut self, path: &str, change: impl FnOnce(&mut Value)) -> bool {
        if !has_look(self, path) {
            return false;
        }
        let mut all = self.view_presentation(path).clone();
        change(&mut all["look"]);
        all != *self.view_presentation(path) && self.set_view_presentation(path, all)
    }

    /// How far the grid lines and levels `runs` run on view `path`: kept with the view, the lines
    /// of the model stay as they are.
    pub fn set_runs(&mut self, path: &str, runs: &[Run]) -> bool {
        self.change_look(path, |look| {
            for run in runs {
                entry(look, "runs")[&run.name] = serde_json::json!(run.ends);
            }
        })
    }

    /// On which side the grid lines `names` have their bubble on view `path`.
    pub fn set_run_heads(&mut self, path: &str, names: &[String], [low, high]: [bool; 2]) -> bool {
        let heads = match (low, high) {
            (true, true) => "both",
            (true, false) => "low",
            (false, true) => "high",
            (false, false) => return false,
        };
        self.change_look(path, |look| {
            for name in names {
                entry(look, "heads")[name] = heads.into();
            }
        })
    }
}

impl Document {
    /// Shows the grid lines or levels `names` on view `path` too, where it names those it shows.
    pub fn show_lines(&mut self, path: &str, names: &[String]) -> bool {
        self.change_look(path, |look| {
            let Some(shown) = look.get_mut("show").and_then(Value::as_array_mut) else { return };
            for name in names {
                if !shown.iter().any(|n| n.as_str() == Some(name)) {
                    shown.push(name.as_str().into());
                }
            }
        })
    }

    /// Grid line or level `old` is called `new` now: every view that names it, for whether it
    /// shows, how far it runs or where its bubble is, goes with it.
    pub fn rename_line(&mut self, old: &str, new: &str) {
        let views: Vec<String> = self.plans().iter().map(|p| p.path.clone()).chain(self.sections().iter().map(|s| s.path.clone())).collect();
        for view in views {
            self.change_look(&view, |look| {
                for name in look.get_mut("show").and_then(Value::as_array_mut).into_iter().flatten() {
                    if name.as_str() == Some(old) {
                        *name = new.into();
                    }
                }
                for kept in ["/runs", "/heads", "/level/colors"] {
                    let Some(of) = look.pointer_mut(kept).and_then(Value::as_object_mut) else { continue };
                    if let Some(v) = of.remove(old) {
                        of.insert(new.to_string(), v);
                    }
                }
            });
        }
    }
}

/// The object `key` of `look`, made when it is none.
fn entry<'a>(look: &'a mut Value, key: &str) -> &'a mut Value {
    let v = &mut look[key];
    if !v.is_object() {
        *v = serde_json::json!({});
    }
    v
}

/// One grid line or level, as the view's look says.
fn datum(d: &mut Draw, look: &Value, run: &Run) {
    let drawn = |v: &Value, width: f64, dashes: &[f64], ink: [u8; 3]| Drawn {
        width: number(&v["width"], width),
        dashes: serde_json::from_value(v["dashes"].clone()).unwrap_or_else(|_| dashes.to_vec()),
        colour: Some(colour(&v["color"]).unwrap_or(ink)),
    };
    let (a, b) = (DVec2::from(run.ends[0]), DVec2::from(run.ends[1]));
    if run.level.is_some() {
        let mut line = drawn(&look["level"], 0.13, &[10.0, 1.0, 0.53, 1.0], [128; 3]);
        line.colour = colour(&look["level"]["colors"][&run.name]).or(line.colour);
        d.evenly(a, b, &line.dashes, line.width, line.colour.unwrap_or(BLACK));
        return;
    }
    let v = &look["grid"];
    let line = drawn(v, 0.18, &[8.0, 4.0, 0.53, 4.0], [0, 0, 255]);
    let ink = line.colour.unwrap_or(BLACK);
    d.evenly(a, b, &line.dashes, line.width, ink);
    let r = run.bubble * d.mm;
    let scale = d.mm * 1000.0;
    for c in [0, 1].into_iter().filter_map(|end| run.bubble_at(end, scale)).map(DVec2::from) {
        let round = Draw::arc(c, r, 0.0, std::f64::consts::TAU, 24);
        d.mask(&round);
        d.circle(c, r, number(&v["ring"], 0.25), ink);
        let size = number(&v["text"], LARGE);
        d.text(c - DVec2::Y * 0.39 * size * d.mm, &run.name, Set { align: Align::Center, bold: v["bold"] != false, ..Set::of(size) });
    }
}

/// Whether view `path` says itself how its grid lines and levels look.
pub fn has_look(doc: &Document, path: &str) -> bool {
    doc.view_presentation(path)["look"].is_object()
}

/// What is drawn on view `path` at 1 to `scale` of its signs, and of the grid lines and levels
/// `all` where the view says how those look.
pub fn art(doc: &Document, path: &str, scale: f64, all: &[Datum2]) -> Vec<Op> {
    art_by_sign(doc, path, scale, all).0
}

/// What [`art`] gives, with the part of it each sign of the view draws.
pub fn art_by_sign(doc: &Document, path: &str, scale: f64, all: &[Datum2]) -> (Vec<Op>, Vec<std::ops::Range<usize>>) {
    let shown = doc.view_presentation(path);
    let mut d = Draw { mm: scale / 1000.0, ops: Vec::new() };
    if !(d.mm.is_finite() && d.mm > 0.0) {
        return Default::default();
    }
    for run in runs_of(&shown["look"], all) {
        datum(&mut d, &shown["look"], &run);
    }
    let mut parts = Vec::new();
    for s in doc.view_signs(path) {
        let from = d.ops.len();
        sign_of(&mut d, &said(doc, s));
        parts.push(from..d.ops.len());
    }
    (d.ops, parts)
}

/// One sign of a view.
fn sign_of(d: &mut Draw, s: &Value) {
    match s["kind"].as_str() {
        Some("net") => net(d, s),
        Some("slab") => slab(d, s),
        Some("section") => section(d, s),
        Some("callout") => callout(d, s),
        Some("level") => level(d, s),
        Some("leader") => leader(d, s),
        Some("line") => stretch(d, s),
        Some("dots") => dots(d, s),
        Some("area") => hatched(d, s),
        Some("cloud") => measures::cloud(d, s),
        Some("repeat") => repeat::repeat(d, s),
        Some("angle") => measures::angle(d, s),
        Some("radius") => measures::radius(d, s),
        Some("arc-length") => measures::arc_length(d, s),
        Some("coordinate") => measures::coordinate(d, s),
        Some("slope") => measures::slope(d, s),
        _ => {}
    }
}

/// The rows of a hatch stand at least this far apart on paper (millimetres): closer ones are left
/// out.
const CLOSEST: f64 = 0.5;

/// A filled area, with the lines of the hatch of the catalogue it names over its colour.
fn hatched(d: &mut Draw, s: &Value) {
    let round = points(&s["points"]);
    d.area(&round, colour(&s["color"]).unwrap_or(BLACK));
    let Some(hatch) = s["hatch"].as_str().and_then(bim_library::hatch::hatch).filter(|_| round.len() > 2) else { return };
    let pattern = crate::hatching::Pattern::from(hatch);
    let loops = [round.iter().map(|p| p.to_array().map(|v| v as f32)).collect::<Vec<_>>()];
    let (rows, apart) = crate::hatching::rows(&loops, &pattern, d.mm * 1000.0);
    let every = (CLOSEST * d.mm / f64::from(apart).max(1e-9)).ceil().clamp(1.0, 1e6) as i32;
    for (_, [a, b]) in rows.into_iter().filter(|(row, _)| row % every == 0) {
        d.line(DVec2::from(a.map(f64::from)), DVec2::from(b.map(f64::from)), 0.13, pattern.line);
    }
}

/// The parts of the line from `a` to `b` outside the convex outline `within`.
pub fn outside(a: [f64; 2], b: [f64; 2], within: &[[f64; 2]]) -> Vec<([f64; 2], [f64; 2])> {
    let (p, q) = (DVec2::from(a), DVec2::from(b));
    let round: Vec<DVec2> = within.iter().map(|p| DVec2::from(*p)).collect();
    let area: f64 = round.iter().zip(round.iter().cycle().skip(1)).map(|(a, b)| a.perp_dot(*b)).sum();
    if round.len() < 3 || area.abs() < 1e-18 {
        return vec![(a, b)];
    }
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (s, e) in round.iter().zip(round.iter().cycle().skip(1)) {
        // how far inside this side each end lies
        let side = |x: DVec2| (*e - *s).perp_dot(x - *s) * area.signum();
        let (u, v) = (side(p), side(q));
        if u < 0.0 && v < 0.0 {
            return vec![(a, b)];
        }
        if u < 0.0 {
            from = from.max(u / (u - v));
        } else if v < 0.0 {
            to = to.min(u / (u - v));
        }
    }
    if from >= to {
        return vec![(a, b)];
    }
    let at = |t: f64| p.lerp(q, t).to_array();
    [(0.0, from), (to, 1.0)].into_iter().filter(|(s, e)| e - s > 1e-9).map(|(s, e)| (at(s), at(e))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plan(presentation: Value) -> (Document, String) {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).unwrap();
        assert!(doc.set_view_presentation(&plan, presentation));
        (doc, plan)
    }

    #[test]
    fn a_line_is_left_out_where_a_mask_lies() {
        let mask = [[1.0, -1.0], [2.0, -1.0], [2.0, 1.0], [1.0, 1.0]];
        assert_eq!(outside([0.0, 0.0], [3.0, 0.0], &mask), [([0.0, 0.0], [1.0, 0.0]), ([2.0, 0.0], [3.0, 0.0])]);
        // the other way round the outline, a line beside it, one wholly in it
        let turned: Vec<_> = mask.iter().rev().copied().collect();
        assert_eq!(outside([0.0, 0.0], [3.0, 0.0], &turned).len(), 2);
        assert_eq!(outside([0.0, 2.0], [3.0, 2.0], &mask), [([0.0, 2.0], [3.0, 2.0])]);
        assert!(outside([1.2, 0.0], [1.8, 0.0], &mask).is_empty());
        // one that passes a corner without going in
        assert_eq!(outside([0.0, 0.5], [1.5, 2.5], &mask).len(), 1);
    }

    #[test]
    fn a_net_is_as_large_on_paper_at_every_scale() {
        let (doc, plan) = plan(json!({"signs": [{"kind": "net", "at": [5.0, 5.0], "text": "⌀8- 100", "layers": [1, 2]}]}));
        let size = |scale: f64| {
            let ops = art(&doc, &plan, scale, &[]);
            let xs = ops.iter().filter_map(|o| if let Op::Line(a, b, ..) = o { Some([a[0], b[0]]) } else { None }).flatten();
            let (lo, hi) = xs.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            ((hi - lo) / scale * 1000.0, ops)
        };
        let ((a, ops), (b, _)) = (size(50.0), size(20.0));
        assert!((a - b).abs() < 1e-6 && (a - 22.41).abs() < 0.01, "{a} {b}");
        // three triangles, and the same words both ways
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Area(..))).count(), 3);
        let says: Vec<_> = ops.iter().filter_map(|o| if let Op::Text(t) = o { Some(t.text.as_str()) } else { None }).collect();
        assert_eq!(says, ["8- 100", "8- 100"]);
    }

    #[test]
    fn a_grid_has_its_bubble_at_the_end_the_look_says() {
        let (doc, plan) = plan(json!({"look": {"grid": {"heads": "low"}}}));
        let grid = Datum2 { name: "A".into(), a: [8.0, 1.0], b: [0.0, 1.0], level: None, via: Vec::new(), bare: [false; 2] };
        let letters: Vec<_> = art(&doc, &plan, 50.0, &[grid]).into_iter().filter_map(|o| if let Op::Text(t) = o { Some(t) } else { None }).collect();
        assert_eq!(letters.len(), 1);
        assert!(letters[0].bold && letters[0].at[0] < 0.0, "{:?}", letters[0]);
        assert!(has_look(&doc, &plan));
    }

    #[test]
    fn a_view_names_the_grids_it_shows_and_how_far_they_run() {
        let (doc, plan) = plan(json!({"look": {"show": ["A"], "runs": {"A": [[-1.0, 1.0], [4.0, 1.0]]}, "grid": {"heads": "low"}}}));
        let grid = |name: &str| Datum2 { name: name.into(), a: [0.0, 1.0], b: [8.0, 1.0], level: None, via: Vec::new(), bare: [false; 2] };
        let ops = art(&doc, &plan, 50.0, &[grid("A"), grid("B")]);
        let says: Vec<_> = ops.iter().filter_map(|o| if let Op::Text(t) = o { Some(t.text.as_str()) } else { None }).collect();
        assert_eq!(says, ["A"]);
        let far = ops.iter().filter_map(|o| if let Op::Line(a, b, ..) = o { Some(a[0].max(b[0])) } else { None }).fold(f64::MIN, f64::max);
        assert!((far - 4.0).abs() < 0.2, "{far}");
    }

    #[test]
    fn a_run_follows_its_line_and_is_changed_on_one_view_only() {
        let (mut doc, plan) = plan(json!({"look": {"runs": {"A": [[4.0, 1.0], [-1.0, 1.0]]}, "grid": {"heads": "low"}}}));
        let grid = |name: &str, y: f64| Datum2 { name: name.into(), a: [0.0, y], b: [8.0, y], level: None, via: Vec::new(), bare: [false; 2] };
        // the grid line of the model lies elsewhere now: its stretch went along
        let all = [grid("A", 3.0), grid("B", 5.0)];
        let drawn = runs(&doc, &plan, &all);
        assert_eq!(drawn[0].ends, [[-1.0, 3.0], [4.0, 3.0]]);
        assert_eq!((drawn[1].ends, drawn[1].heads), ([[0.0, 5.0], [8.0, 5.0]], [true, false]));
        assert_eq!(drawn[0].bubble_at(0, 50.0), Some([-1.15, 3.0]), "3 mm of paper past its end");
        assert_eq!(drawn[0].bubble_at(1, 50.0), None);
        // an end moves along the line, and never past the other one
        let longer = drawn[0].moved(1, 0.5);
        assert_eq!(longer.ends, [[-1.0, 3.0], [4.5, 3.0]]);
        assert_eq!(drawn[0].moved(0, 6.0), drawn[0]);
        assert!(doc.set_runs(&plan, &[longer]) && doc.set_run_heads(&plan, &["A".into()], [false, true]));
        let now = runs(&doc, &plan, &all);
        assert_eq!((now[0].ends[1], now[0].heads), ([4.5, 3.0], [false, true]));
        assert_eq!(now[1], drawn[1], "the other grid line stays as it was");
        assert!(!doc.set_run_heads(&plan, &["A".into()], [false, true]), "nothing changed");
        // a level with the name of a grid line has a line of its own
        let level = Datum2 { name: "A".into(), a: [2.0, 0.0], b: [2.0, 6.0], level: Some(1.0), via: Vec::new(), bare: [false; 2] };
        assert_eq!(runs(&doc, &plan, &[level])[0].ends, [[2.0, 0.0], [2.0, 6.0]]);
        // a view with no look of its own gets none
        assert!(doc.set_view_presentation(&plan, Value::Null) && runs(&doc, &plan, &all).is_empty());
        assert!(!doc.set_runs(&plan, &now));
    }

    #[test]
    fn the_dashes_of_a_grid_keep_their_size_and_end_alike() {
        let (doc, plan) = plan(json!({"look": {"grid": {"heads": "low"}}}));
        let runs = |mm: f64| {
            let grid = Datum2 { name: String::new(), a: [0.0, 0.0], b: [0.0, mm / 20.0], level: None, via: Vec::new(), bare: [false; 2] };
            let ops = art(&doc, &plan, 50.0, &[grid]);
            ops.iter().filter_map(|o| if let Op::Line(a, b, w, _) = o { (*w == 0.18).then(|| ((a[1] - b[1]).abs() * 20.0 * 100.0).round() / 100.0) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(runs(70.48), [6.18, 0.53, 8.0, 0.53, 8.0, 0.53, 8.0, 0.53, 6.18]);
        assert_eq!(runs(10.0), [10.0], "too short for a pattern");
    }

    #[test]
    fn a_detail_frame_says_on_which_sheet_the_detail_is() {
        let (mut doc, view) = plan(json!({"signs": []}));
        let level = doc.levels()[0].path.clone();
        let detail = doc.add_plan_of(&level, crate::document::PlanKind::Floor, "Detail 1").unwrap();
        assert!(doc.set_view_presentation(&view, json!({"signs": [{"kind": "callout", "from": [0, 0], "to": [2, 2], "label": [-2.0, -4.0], "text": "1", "view": detail}]})));
        let says = |doc: &Document| art(doc, &view, 100.0, &[]).into_iter().filter_map(|o| if let Op::Text(t) = o { Some(t.text) } else { None }).collect::<Vec<_>>();
        assert_eq!(says(&doc), ["1"], "on no sheet yet");
        let sheet = doc.add_sheet("Details");
        doc.place_plan(&sheet, &detail).unwrap();
        let number = doc.sheet(&sheet).unwrap().number.clone();
        assert_eq!(says(&doc), ["1".to_string(), number]);
    }

    #[test]
    fn dots_are_filled_unless_hollow() {
        let (doc, plan) = plan(json!({"signs": [{"kind": "dots", "points": [[0, 0], [1, 0]]}, {"kind": "dots", "points": [[2, 0]], "hollow": true}, {"kind": "area", "points": [[0, 0], [1, 0], [1, 1]], "color": [1, 2, 3]}]}));
        let ops = art(&doc, &plan, 50.0, &[]);
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Area(_, [0, 0, 0]))).count(), 2);
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Area(_, [1, 2, 3]))).count(), 1);
        assert!(ops.iter().any(|o| matches!(o, Op::Line(a, ..) if a[0] > 1.9)));
    }

    #[test]
    fn a_level_says_its_height_in_millimetres() {
        let (doc, plan) = plan(json!({"signs": [{"kind": "level", "at": [1.0, -1.05], "name": "Water"}, {"kind": "level", "at": [1.0, 0.0], "text": "peil=0"}]}));
        let says: Vec<_> = art(&doc, &plan, 50.0, &[]).into_iter().filter_map(|o| if let Op::Text(t) = o { Some(t.text) } else { None }).collect();
        assert_eq!(says, ["-1050", "Water", "peil=0"]);
    }

    #[test]
    fn what_a_sign_lacks_or_says_wrong_draws_nothing_and_does_not_fail() {
        let (doc, plan) = plan(json!({"signs": [{"kind": "net"}, {"kind": "callout", "from": [0, 0]}, {"kind": "leader", "lines": [[[1, 1]]]}, {"kind": "line", "points": [[0, 0], [1, 0]], "dashes": [0.0, 0.0]}, {"kind": "?"}, 3]}));
        assert_eq!(art(&doc, &plan, 50.0, &[]).len(), 1);
        assert!(art(&doc, &plan, 0.0, &[]).is_empty());
    }
}
