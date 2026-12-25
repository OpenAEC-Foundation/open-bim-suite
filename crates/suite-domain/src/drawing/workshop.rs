//! The workshop's drawings of framed systems (timber frames, floors of joists, roofs of rafters)
//! as an office lays them out: members in the colour of timber, insulation pale, marks in red
//! boxes, dimensions with dots.
//!
//! - [`Framed`]: a system as its units and parts, each part in the system's own directions.
//! - [`Sketch`]: what is drawn, in the drawing's metres, and turned into the lines, texts and
//!   fills of a view by [`Sketch::done`].
//! - [`part`]: one of the drawings of a prefab unit ([`PARTS`]), each a view of its own on its
//!   sheet; they are made again from the model with every change of it.
//!
//! What such a system says on floor plans, elevations, sections and details is in
//! [`super::workshop_views`].

use super::element_drawing::Marks;
use crate::document::{Align, Fill, Note};
use bim_core::{Element, ElementId, Model, Shape};
use glam::{DVec2, DVec3};

/// The scale of the drawings of a unit, and that of its view in space.
pub const SCALE: f64 = 20.0;
pub const SPACE_SCALE: f64 = 50.0;
/// The drawings of a unit, by the name its view keeps.
pub const PARTS: [&str; 9] = ["side", "front", "level", "space", "timber", "units", "general", "quantities", "code"];

/// What a unit's sheet says of the project: its name and number, and the address its QR code opens
/// (see [`bim_library::template::SheetLayout::address`]).
#[derive(Debug, Clone, Default)]
pub struct About {
    pub project: String,
    pub number: String,
    pub address: String,
}

pub type Rgb = [u8; 3];
pub const BLACK: Rgb = [0, 0, 0];
pub const RED: Rgb = [214, 0, 0];
pub const GREY: Rgb = [130, 130, 130];
pub const TIMBER: Rgb = [238, 212, 170];
pub const GRAIN: Rgb = [186, 138, 78];
pub const BOARD: Rgb = [214, 186, 142];
pub const WOOL: Rgb = [255, 250, 205];
pub const CONCRETE: Rgb = [222, 222, 222];

/// The letters of the drawings, and their height on paper (metres).
const FONT: &str = "Arial Narrow";
pub const TEXT: f64 = 0.0024;
/// How wide a letter is to its height.
const LETTER: f64 = 0.47;
/// A part thinner than this (metres) is a membrane: not drawn.
const MEMBRANE: f64 = 0.001;

/// Says a word in the language of the interface: the Dutch one, the English one.
pub type Say<'a> = &'a dyn Fn(&'static str, &'static str) -> &'static str;

/// A part of a framed system, in the system's directions: along it, up its face, and out of it.
#[derive(Debug, Clone)]
pub struct Bit {
    pub points: Vec<DVec3>,
    pub faces: Vec<Vec<Vec<u32>>>,
    pub member: bool,
    pub material: String,
    pub lo: DVec3,
    pub hi: DVec3,
    /// A member's section (the smaller first) and its length; a board's thickness, width and length.
    pub size: [f64; 3],
    /// The way a member runs.
    pub along: DVec3,
}

/// A framed system: where it stands, its prefab units and its parts.
#[derive(Debug, Clone)]
pub struct Framed {
    pub id: ElementId,
    pub name: String,
    pub level: Option<String>,
    /// Its line's start, and its directions: along it, up its face, and out of it (a wall's
    /// exterior, a floor's top).
    pub origin: DVec3,
    pub axes: [DVec3; 3],
    pub height: f64,
    /// Where each unit reaches from and to along it.
    pub units: Vec<(f64, f64)>,
    pub parts: Vec<Bit>,
    pub openings: Vec<bim_core::Opening>,
}

/// The corners round a set of points, in order.
pub fn hull(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut sorted = points.to_vec();
    // points a rounding apart sideways stand straight over each other: else their order says
    // nothing of their heights, and a real corner is left out
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for i in 1..sorted.len() {
        if sorted[i][0] - sorted[i - 1][0] < 1e-7 {
            sorted[i][0] = sorted[i - 1][0];
        }
    }
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    sorted.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    if sorted.len() < 3 {
        return sorted;
    }
    let turn = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut out: Vec<[f64; 2]> = Vec::new();
    for back in [false, true] {
        let start = out.len();
        for i in 0..sorted.len() {
            let q = sorted[if back { sorted.len() - 1 - i } else { i }];
            while out.len() >= start + 2 && turn(out[out.len() - 2], out[out.len() - 1], q) <= 1e-9 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
    }
    out
}

/// How wide a shape is across its narrowest way, how long along that, and the way it runs.
fn girth(round: &[[f64; 2]]) -> (f64, f64, DVec2) {
    let mut best = (f64::INFINITY, 0.0, DVec2::X);
    for i in 0..round.len() {
        let (a, b) = (DVec2::from(round[i]), DVec2::from(round[(i + 1) % round.len()]));
        let Some(way) = (b - a).try_normalize() else { continue };
        let span = |axis: DVec2| {
            let (lo, hi) = round.iter().map(|q| DVec2::from(*q).dot(axis)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)));
            hi - lo
        };
        let (long, wide) = (span(way), span(way.perp()));
        let (wide, long, way) = if wide <= long { (wide, long, way) } else { (long, wide, way.perp()) };
        if wide < best.0 - 1e-9 {
            best = (wide, long, way);
        }
    }
    best
}

fn spread(points: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

impl Bit {
    /// The outlines where the plane at depth 0 of `map` (to the drawing, and how deep) goes
    /// through it.
    pub fn slice(&self, map: &dyn Fn(DVec3) -> DVec3) -> Vec<Vec<[f64; 2]>> {
        slice(&self.points, &self.faces, map)
    }
}

/// Where the plane at depth 0 of `map` goes through a solid: its outlines there.
pub fn slice(points: &[DVec3], faces: &[Vec<Vec<u32>>], map: &dyn Fn(DVec3) -> DVec3) -> Vec<Vec<[f64; 2]>> {
    // (a hair aside, so that no corner lies in the plane)
    let at: Vec<DVec3> = points.iter().map(|p| map(*p) + DVec3::Z * 1.3e-6).collect();
    if at.iter().all(|p| p.z > 0.0) || at.iter().all(|p| p.z < 0.0) {
        return Vec::new();
    }
    let mut segments = Vec::new();
    for face in faces {
        let mut hits: Vec<[f64; 2]> = Vec::new();
        for ring in face {
            for i in 0..ring.len() {
                let (a, b) = (at[ring[i] as usize], at[ring[(i + 1) % ring.len()] as usize]);
                if (a.z < 0.0) != (b.z < 0.0) {
                    let q = a + (b - a) * (a.z / (a.z - b.z));
                    hits.push([q.x, q.y]);
                }
            }
        }
        hits.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        // (a line that is all but upright: its ends by their height)
        if hits.len() > 2 && hits[hits.len() - 1][0] - hits[0][0] < 1e-4 {
            hits.sort_by(|a, b| a[1].total_cmp(&b[1]));
        }
        segments.extend(hits.chunks_exact(2).map(|h| [h[0].map(|v| v as f32), h[1].map(|v| v as f32)]));
    }
    super::chained(&segments)
        .into_iter()
        .filter(|run| run.len() >= 4)
        .map(|run| {
            let mut run: Vec<[f64; 2]> = run.into_iter().map(|q| q.map(f64::from)).collect();
            run.pop();
            run
        })
        .collect()
}

impl Framed {
    /// `element` as a framed system: none for anything else, and for a system without members.
    pub fn of(model: &Model, element: &Element) -> Option<Self> {
        let shape = element.shape_in_project(&model.grid);
        let Shape::System(s) = &shape else { return None };
        let t = s.system_type.as_ref()?;
        if !s.lies() && t.framing.is_none() {
            return None;
        }
        let dir = (s.end - s.start).try_normalize()?;
        let (u, left) = (dir.extend(0.0), dir.perp().extend(0.0));
        let v = if s.lies() { left * s.pitch.cos() + DVec3::Z * s.pitch.sin() } else { DVec3::Z };
        let axes = [u, v, u.cross(v)];
        let origin = s.start.extend(s.base);
        let mut parts: Vec<Bit> = Vec::new();
        for p in model.evaluate(element.id).ok()? {
            let tile = model.grid.offset(p.tile, bim_core::TileKey::default());
            let points: Vec<DVec3> = p.solid.positions.iter().map(|q| { let q = *q + tile - origin; DVec3::new(q.dot(u), q.dot(v), q.dot(axes[2])) }).collect();
            let (lo, hi) = spread(points.iter().copied());
            if hi.z - lo.z < MEMBRANE {
                continue;
            }
            let round = hull(&points.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>());
            let (wide, long, way) = girth(&round);
            let deep = hi.z - lo.z;
            let member = p.class == "IfcMember";
            let size = if member { [wide.min(deep), wide.max(deep), long] } else { [deep, wide, long] };
            parts.push(Bit { points, faces: p.solid.faces.iter().map(|f| f.rings.clone()).collect(), member, material: p.material.unwrap_or_default(), lo, hi, size, along: way.extend(0.0) });
        }
        if !parts.iter().any(|p| p.member) {
            return None;
        }
        let (lo, hi) = spread(parts.iter().flat_map(|p| [p.lo, p.hi]));
        let mut units = Vec::new();
        if t.framing.is_some_and(|f| f.unit.is_some()) && !s.lies() {
            let (start, lengths) = bim_core::system::joined_frame(model, element).ok()?;
            let mut from = start;
            for l in lengths {
                units.push((from, from + l));
                from += l;
            }
        }
        if units.is_empty() {
            units.push((lo.x, hi.x));
        }
        // (openings of a roof are measured in plan: up its slope they are longer)
        let stretch = if s.lies() { 1.0 / s.pitch.cos() } else { 1.0 };
        let openings = model.openings_of(element.id).into_iter().map(|o| bim_core::Opening { sill: o.sill * stretch, height: o.height * stretch, ..o }).collect();
        Some(Self { id: element.id, name: element.name.clone(), level: element.level.clone(), origin, axes, height: hi.y, units, parts, openings })
    }

    /// Every framed system of a model.
    pub fn all(model: &Model) -> Vec<Self> {
        model.iter().filter_map(|e| Self::of(model, e)).collect()
    }

    pub fn stands(&self) -> bool {
        self.axes[1].z > 0.999
    }

    /// The mark of unit `k` (from 0) on the drawings: the system's name, and its own number
    /// where there are more of them.
    pub fn mark(&self, k: usize) -> String {
        if self.units.len() > 1 { format!("{}-{}", self.name, k + 1) } else { self.name.clone() }
    }

    /// Which unit a part is of.
    pub fn unit_of(&self, p: &Bit) -> usize {
        let middle = (p.lo.x + p.hi.x) / 2.0;
        self.units.iter().position(|u| middle < u.1).unwrap_or(self.units.len() - 1)
    }

    pub fn unit(&self, k: usize) -> impl Iterator<Item = &Bit> {
        self.parts.iter().filter(move |p| self.unit_of(p) == k)
    }

    /// A point of it in the project.
    pub fn place(&self, q: DVec3) -> DVec3 {
        self.origin + self.axes[0] * q.x + self.axes[1] * q.y + self.axes[2] * q.z
    }

    /// What unit `k` takes in.
    pub fn spread(&self, k: usize) -> (DVec3, DVec3) {
        spread(self.unit(k).flat_map(|p| [p.lo, p.hi]))
    }
}

/// Millimetres, whole.
pub fn mm(metres: f64) -> i64 {
    ((metres * 10_000.0).round() / 10.0).round() as i64
}

/// A drawing being made, at 1 : `scale`: its fills, its lines (with their colour and their width
/// on paper) and its texts, in the drawing's metres.
#[derive(Debug, Clone, Default)]
pub struct Sketch {
    pub scale: f64,
    pub fills: Vec<Fill>,
    pub lines: Vec<([[f64; 2]; 2], Rgb, f64)>,
    pub notes: Vec<Note>,
}

impl Sketch {
    pub fn new(scale: f64) -> Self {
        Self { scale, ..Self::default() }
    }

    /// So many millimetres on paper, in the drawing's metres.
    pub fn paper(&self, mm: f64) -> f64 {
        mm / 1000.0 * self.scale
    }

    pub fn line(&mut self, a: [f64; 2], b: [f64; 2], color: Rgb, width: f64) {
        self.lines.push(([a, b], color, width));
    }

    pub fn round(&mut self, points: &[[f64; 2]], color: Rgb, width: f64) {
        for i in 0..points.len() {
            self.line(points[i], points[(i + 1) % points.len()], color, width);
        }
    }

    pub fn fill(&mut self, points: &[[f64; 2]], color: Rgb) {
        if points.len() >= 3 {
            self.fills.push(Fill { loops: vec![points.to_vec()], color });
        }
    }

    pub fn rect(&mut self, lo: [f64; 2], hi: [f64; 2], color: Rgb, width: f64) {
        self.round(&[lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]], color, width);
    }

    /// Lines at 45° through a shape, `apart` millimetres on paper from one another.
    pub fn hatch(&mut self, points: &[[f64; 2]], apart: f64, color: Rgb) {
        let step = self.paper(apart) * std::f64::consts::SQRT_2;
        let (lo, hi) = points.iter().map(|p| p[1] - p[0]).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| (lo.min(c), hi.max(c)));
        let mut c = (lo / step).ceil() * step;
        while c < hi {
            let mut hits: Vec<[f64; 2]> = Vec::new();
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                let (da, db) = (a[1] - a[0] - c, b[1] - b[0] - c);
                if (da < 0.0) != (db < 0.0) {
                    let t = da / (da - db);
                    hits.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
                }
            }
            hits.sort_by(|a, b| a[0].total_cmp(&b[0]));
            for pair in hits.chunks_exact(2) {
                self.line(pair[0], pair[1], color, 0.09);
            }
            c += step;
        }
    }

    pub fn text(&mut self, at: [f64; 2], words: impl Into<String>, size: f64, align: Align, angle: f64, color: Option<Rgb>, bold: bool) {
        let face = crate::typeface::Face { bold, color, ..crate::typeface::Face::of(FONT) };
        self.notes.push(Note { at, text: words.into(), size, align, angle, level: false, ty: None, rule: None, face });
    }

    pub fn write(&mut self, at: [f64; 2], words: impl Into<String>) {
        self.text(at, words, TEXT, Align::Left, 0.0, None, false);
    }

    /// How wide words are, in the drawing's metres.
    pub fn wide(&self, words: &str, size: f64) -> f64 {
        words.chars().count() as f64 * size * LETTER * self.scale
    }

    /// Words in red in a red box about `at`, upright when `up`.
    pub fn tag(&mut self, at: [f64; 2], words: &str, up: bool) {
        let size = 0.0032;
        let (w, h) = (self.wide(words, size) / 2.0 + self.paper(1.3), self.paper(2.4));
        let (x, y) = if up { (h, w) } else { (w, h) };
        self.fill(&[[at[0] - x, at[1] - y], [at[0] + x, at[1] - y], [at[0] + x, at[1] + y], [at[0] - x, at[1] + y]], [255; 3]);
        self.rect([at[0] - x, at[1] - y], [at[0] + x, at[1] + y], RED, 0.18);
        let down = self.paper(1.1);
        let (foot, angle) = if up { ([at[0] + down, at[1]], std::f64::consts::FRAC_PI_2) } else { ([at[0], at[1] - down], 0.0) };
        self.text(foot, words, size, Align::Center, angle, Some(RED), false);
    }

    fn dot(&mut self, at: [f64; 2]) {
        let r = self.paper(0.55);
        let round: Vec<[f64; 2]> = (0..10).map(|k| std::f64::consts::TAU * k as f64 / 10.0).map(|t| [at[0] + r * t.cos(), at[1] + r * t.sin()]).collect();
        self.fill(&round, BLACK);
    }

    /// A chain of dimensions through `stations` on the axis `along` (0: level, 1: upright), its
    /// line at `line` on the other axis, its witness lines from `foot`.
    pub fn chain(&mut self, stations: &[f64], along: usize, line: f64, foot: f64) {
        let mut at = stations.to_vec();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 5e-4);
        if at.len() < 2 {
            return;
        }
        let point = |s: f64, t: f64| if along == 0 { [s, t] } else { [t, s] };
        let away = (line - foot).signum();
        for s in &at {
            self.line(point(*s, foot + away * self.paper(1.0)), point(*s, line + away * self.paper(1.2)), BLACK, 0.09);
            self.dot(point(*s, line));
        }
        self.line(point(at[0], line), point(at[at.len() - 1], line), BLACK, 0.13);
        let first = at[0];
        let mut raised = false;
        for pair in at.windows(2) {
            // (the figures of a chain add up to its rounded stations)
            let words = (mm(pair[1] - first) - mm(pair[0] - first)).to_string();
            let tight = pair[1] - pair[0] < self.wide(&words, TEXT) + self.paper(0.8);
            raised = tight && !raised;
            let clear = self.paper(if raised { 3.2 } else { 0.7 });
            let middle = (pair[0] + pair[1]) / 2.0;
            if along == 0 {
                self.text([middle, line + clear], words, TEXT, Align::Center, 0.0, None, false);
            } else {
                self.text([line - clear, middle], words, TEXT, Align::Center, std::f64::consts::FRAC_PI_2, None, false);
            }
        }
    }

    /// The distance of each of `stations` from the first, upright under `line`.
    pub fn running(&mut self, stations: &[f64], line: f64, foot: f64) {
        let mut last = f64::NEG_INFINITY;
        for s in stations {
            self.line([*s, foot], [*s, line], BLACK, 0.09);
            if *s - last < self.paper(2.6) {
                continue;
            }
            last = *s;
            self.text([*s + self.paper(0.8), line - self.paper(0.6)], mm(*s - stations[0]).to_string(), TEXT, Align::Right, std::f64::consts::FRAC_PI_2, None, false);
        }
    }

    /// A table with its upper left corner at `at`, its columns so many millimetres wide, the first
    /// row its heads; gives where it ends.
    pub fn table(&mut self, at: [f64; 2], title: &str, widths: &[f64], rows: &[Vec<String>]) -> f64 {
        let row = self.paper(4.4);
        let (mut y, right) = (at[1], at[0] + self.paper(widths.iter().sum()));
        if !title.is_empty() {
            self.text([at[0] + self.paper(1.2), y - self.paper(3.8)], title, 0.003, Align::Left, 0.0, None, true);
            y -= self.paper(5.6);
        }
        let top = y;
        for (k, cells) in rows.iter().enumerate() {
            if k == 0 {
                self.fill(&[[at[0], y], [right, y], [right, y - row], [at[0], y - row]], [236, 236, 236]);
            }
            let mut x = at[0];
            for (cell, w) in cells.iter().zip(widths) {
                self.text([x + self.paper(1.2), y - self.paper(3.2)], cell.clone(), TEXT, Align::Left, 0.0, None, k == 0);
                x += self.paper(*w);
            }
            self.line([at[0], y], [right, y], if k < 2 { BLACK } else { GREY }, if k < 2 { 0.25 } else { 0.09 });
            y -= row;
        }
        self.line([at[0], y], [right, y], BLACK, 0.25);
        let mut x = at[0];
        for w in std::iter::once(&0.0).chain(widths) {
            x += self.paper(*w);
            self.line([x, top], [x, y], BLACK, if x == at[0] || (x - right).abs() < 1e-9 { 0.25 } else { 0.09 });
        }
        y
    }

    /// Draws a part that is cut: its colour and its grain, and a cross through a member cut
    /// across its length.
    /// Its edges on the border of `within` are where the view ends: not drawn.
    pub fn cut(&mut self, round: &[[f64; 2]], what: Material, across: bool, crosses: bool, within: Option<&([f64; 2], [f64; 2])>) {
        let color = match what {
            Material::Timber => TIMBER,
            Material::Board => BOARD,
            Material::Wool => WOOL,
            Material::Concrete => CONCRETE,
        };
        self.fill(round, color);
        match what {
            Material::Timber if across && crosses && round.len() == 4 => {
                self.line(round[0], round[2], GRAIN, 0.13);
                self.line(round[1], round[3], GRAIN, 0.13);
            }
            Material::Timber => self.hatch(round, 1.4, GRAIN),
            Material::Concrete => self.hatch(round, 2.2, GREY),
            _ => {}
        }
        let border = |a: [f64; 2], b: [f64; 2]| within.is_some_and(|(lo, hi)| (0..2).any(|i| [lo[i], hi[i]].iter().any(|e| (a[i] - e).abs() < 1e-7 && (b[i] - e).abs() < 1e-7)));
        for i in 0..round.len() {
            let (a, b) = (round[i], round[(i + 1) % round.len()]);
            if !border(a, b) {
                self.line(a, b, BLACK, if what == Material::Wool { 0.13 } else { 0.3 });
            }
        }
    }

    /// The lines, texts and fills of a view, and what they take in.
    pub fn done(self) -> Marks {
        let mut made = Marks { notes: Vec::new(), lines: Vec::new(), pens: Vec::new(), fills: self.fills, lo: [f64::INFINITY; 2], hi: [f64::NEG_INFINITY; 2] };
        let key = |c: &Rgb, w: &f64| ((w * 100.0).round() as u32, *c);
        let mut lines = self.lines;
        // the widest last, over the thin ones
        lines.sort_by_key(|(_, c, w)| key(c, w));
        for (l, c, w) in &lines {
            made.lines.push(*l);
            match made.pens.last_mut() {
                Some((n, color, width)) if key(color, width) == key(c, w) => *n += 1,
                _ => made.pens.push((1, *c, *w)),
            }
        }
        let mut reach = |p: [f64; 2]| {
            made.lo = [made.lo[0].min(p[0]), made.lo[1].min(p[1])];
            made.hi = [made.hi[0].max(p[0]), made.hi[1].max(p[1])];
        };
        made.lines.iter().flatten().for_each(|p| reach(*p));
        made.fills.iter().flat_map(|f| f.loops.iter().flatten()).for_each(|p| reach(*p));
        for n in &self.notes {
            let (w, h) = (n.text.chars().count() as f64 * n.size * LETTER * self.scale, n.size * self.scale);
            let (from, to) = match n.align { Align::Left => (0.0, w), Align::Center => (-w / 2.0, w / 2.0), Align::Right => (-w, 0.0) };
            let (sin, cos) = n.angle.sin_cos();
            for (x, y) in [(from, 0.0), (to, 0.0), (from, h), (to, h)] {
                reach([n.at[0] + x * cos - y * sin, n.at[1] + x * sin + y * cos]);
            }
        }
        made.notes = self.notes;
        let room = 0.001 * self.scale;
        (made.lo, made.hi) = ([made.lo[0] - room, made.lo[1] - room], [made.hi[0] + room, made.hi[1] + room]);
        made
    }
}

/// What a cut part is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Timber,
    Board,
    Wool,
    Concrete,
}

impl Bit {
    pub fn drawn_as(&self) -> Material {
        let soft = ["wool", "insulation", "eps", "xps", "pir"].iter().any(|w| self.material.contains(w));
        if self.member { Material::Timber } else if soft { Material::Wool } else { Material::Board }
    }
}

/// The stations of `spans` on a line: where each begins and ends.
fn ends(spans: impl Iterator<Item = (f64, f64)>) -> Vec<f64> {
    let mut at: Vec<f64> = spans.flat_map(|(a, b)| [a, b]).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 5e-4);
    at
}

/// Where a unit is cut upright: clear of its studs and its openings, as near its middle as can be.
fn clear_cut(f: &Framed, k: usize) -> f64 {
    let (from, to) = f.units[k];
    let middle = (from + to) / 2.0;
    let steps = ((to - from) / 0.02).ceil().max(4.0) as usize;
    let at = |i: usize| from + (to - from) * (i as f64 + 0.5) / steps as f64;
    let clash = |x: f64| {
        let members = f.unit(k).filter(|p| p.member && p.along.y.abs() > 0.5 && p.lo.x - 0.01 < x && p.hi.x + 0.01 > x).count();
        let holes = f.openings.iter().filter(|o| o.along - 0.05 < x && o.along + o.width + 0.05 > x).count();
        members + 2 * holes
    };
    (0..steps).map(at).min_by(|a, b| clash(*a).cmp(&clash(*b)).then((a - middle).abs().total_cmp(&(b - middle).abs()))).unwrap_or(middle)
}

/// Drawing `part` (of [`PARTS`]) of unit `k` (from 0) of `f`, one of `all` the framed systems of
/// the project `about`; `named` gives a material's name. The unit
/// itself (its side, its front and its level section) is drawn at 1 : `scale`. None for a part that has nothing to show.
pub fn part(f: &Framed, all: &[Framed], k: usize, part: &str, scale: f64, about: &About, say: Say, named: &dyn Fn(&str) -> String) -> Option<Marks> {
    if k >= f.units.len() {
        return None;
    }
    let d = match part {
        "side" => side(f, k, scale, say),
        "front" => front(f, k, scale, say),
        "level" => level(f, k, scale, say),
        "space" => space(f, k)?,
        "timber" => timber(f, k, say, named),
        "units" => units(all, say),
        "general" => general(f, say),
        "quantities" => unit_quantities(f, k, say, named),
        "code" => code(f, k, about, say)?,
        _ => return None,
    };
    Some(d.done())
}

/// The frame seen square on, from outside (a floor and a roof from above).
fn front(f: &Framed, k: usize, scale: f64, say: Say) -> Sketch {
    let mut d = Sketch::new(scale);
    let own: Vec<&Bit> = f.unit(k).collect();
    let (lo, hi) = f.spread(k);
    let outline = |p: &Bit| hull(&p.points.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>());
    for p in own.iter().filter(|p| p.drawn_as() == Material::Wool) {
        d.fill(&outline(p), WOOL);
    }
    for p in own.iter().filter(|p| p.member) {
        let round = outline(p);
        d.fill(&round, TIMBER);
        d.hatch(&round, 1.4, GRAIN);
        d.round(&round, BLACK, 0.25);
    }
    // the seams of the boards over the frame
    for p in own.iter().filter(|p| p.drawn_as() == Material::Board) {
        for a in p.faces.iter().filter(|r| r.iter().flatten().all(|i| (p.points[*i as usize].z - p.hi.z).abs() < 1e-5)).flatten() {
            let ring: Vec<[f64; 2]> = a.iter().map(|i| { let q = p.points[*i as usize]; [q.x, q.y] }).collect();
            d.round(&ring, [0, 120, 170], 0.13);
        }
    }
    let inside: Vec<&bim_core::Opening> = f.openings.iter().filter(|o| o.along + o.width / 2.0 > lo.x && o.along + o.width / 2.0 < hi.x).collect();
    for o in &inside {
        let (a, b, c, e) = (o.along, o.along + o.width, o.sill, o.sill + o.height);
        d.line([a, c], [b, e], GREY, 0.13);
        d.line([a, e], [b, c], GREY, 0.13);
        let words = format!("{} × {}", mm(o.width), mm(o.height));
        d.text([(a + b) / 2.0, (c + e) / 2.0 + d.paper(1.5)], words, TEXT, Align::Center, 0.0, None, false);
    }
    // under it: the studs from the end of the unit, each and the bay between them, the openings
    // and the whole
    let upright = |p: &&&Bit| p.member && p.along.y.abs() > 0.9;
    let bottom = lo.y;
    let studs = ends(own.iter().filter(upright).map(|p| (p.lo.x, p.hi.x)).chain([(lo.x, lo.x), (hi.x, hi.x)]));
    let row = |d: &Sketch, n: f64| bottom - d.paper(n);
    let line = row(&d, 5.0);
    d.running(&studs, line, bottom);
    let line = row(&d, 20.0);
    d.chain(&studs, 0, line, row(&d, 13.0));
    let mut next = 27.0;
    if !inside.is_empty() {
        let line = row(&d, next);
        d.chain(&ends(inside.iter().map(|o| (o.along, o.along + o.width)).chain([(lo.x, lo.x), (hi.x, hi.x)])), 0, line, row(&d, 21.5));
        next += 7.0;
    }
    let line = row(&d, next);
    d.chain(&[lo.x, hi.x], 0, line, row(&d, next - 5.5));
    // to its right: its plates and rails, the openings and the whole
    let right = hi.x;
    let levels = ends(own.iter().filter(|p| p.member && p.along.x.abs() > 0.9).map(|p| (p.lo.y, p.hi.y)).chain([(lo.y, lo.y), (hi.y, hi.y)]));
    let column = |d: &Sketch, n: f64| right + d.paper(n);
    let mut n = 8.0;
    // (joists laid closely are measured by the row under them alone)
    if levels.len() < 24 {
        let line = column(&d, n);
        d.chain(&levels, 1, line, right);
        n += 7.0;
    }
    if !inside.is_empty() {
        let line = column(&d, n);
        d.chain(&ends(inside.iter().map(|o| (o.sill, o.sill + o.height)).chain([(lo.y, lo.y), (hi.y, hi.y)])), 1, line, column(&d, n - 5.5));
        n += 7.0;
    }
    let line = column(&d, n);
    d.chain(&[lo.y, hi.y], 1, line, column(&d, n - 5.5));
    let foot = [lo.x, bottom - d.paper(next + 9.0)];
    let name = if f.stands() { say("Vooraanzicht vanaf buiten", "Front, seen from outside") } else { say("Bovenaanzicht", "Seen from above") };
    title(&mut d, foot, name, scale, say);
    d
}

/// A title under a drawing: its name and its scale.
pub fn title(d: &mut Sketch, at: [f64; 2], name: &str, scale: f64, say: Say) {
    d.text(at, format!("{name}{}{scale}", say(" , Schaal: 1 : ", " , Scale: 1 : ")), 0.003, Align::Left, 0.0, None, true);
}

/// `text` with the decimal sign of the language in its figures ("0,54 m³").
pub fn decimals(text: &str, say: Say) -> String {
    let sign = say(",", ".");
    let c: Vec<char> = text.chars().collect();
    let digit = |k: Option<usize>| k.and_then(|k| c.get(k)).is_some_and(char::is_ascii_digit);
    (0..c.len()).fold(String::with_capacity(text.len()), |mut out, k| {
        if c[k] == '.' && digit(k.checked_sub(1)) && digit(Some(k + 1)) { out.push_str(sign) } else { out.push(c[k]) }
        out
    })
}

/// The rows of a table with the decimal sign of the language.
pub fn written(rows: &[Vec<String>], say: Say) -> Vec<Vec<String>> {
    rows.iter().map(|r| r.iter().map(|c| decimals(c, say)).collect()).collect()
}

/// The unit cut upright, its outside to the left; a floor and a roof across their joists.
fn side(f: &Framed, k: usize, scale: f64, say: Say) -> Sketch {
    let mut d = Sketch::new(scale);
    let c = clear_cut(f, k);
    let map = move |q: DVec3| DVec3::new(-q.z, q.y, q.x - c);
    // the next stud behind the cut
    if let Some(p) = f.unit(k).filter(|p| p.member && p.along.y.abs() > 0.9 && p.lo.x > c).min_by(|a, b| a.lo.x.total_cmp(&b.lo.x)) {
        d.round(&hull(&p.points.iter().map(|q| [-q.z, q.y]).collect::<Vec<_>>()), GREY, 0.13);
    }
    cut_parts(&mut d, f, k, &map, 0);
    let (lo, hi) = f.spread(k);
    let thick = ends(f.unit(k).map(|p| (-p.hi.z, -p.lo.z)));
    let line = lo.y - d.paper(8.0);
    d.chain(&thick, 0, line, lo.y);
    let line = lo.y - d.paper(18.0);
    d.chain(&[-hi.z, -lo.z], 0, line, lo.y - d.paper(12.5));
    if f.stands() {
        let y = hi.y + d.paper(2.5);
        d.text([-hi.z - d.paper(1.0), y], say("buiten", "outside"), TEXT, Align::Right, 0.0, None, false);
        d.text([-lo.z + d.paper(1.0), y], say("binnen", "inside"), TEXT, Align::Left, 0.0, None, false);
    }
    d
}

/// The unit cut level, its outside down, as it lies under its front.
fn level(f: &Framed, k: usize, scale: f64, say: Say) -> Sketch {
    let mut d = Sketch::new(scale);
    let (lo, hi) = f.spread(k);
    // through its windows, clear of their sills and heads
    let h = lo.y + (hi.y - lo.y).min(3.0) * 0.45;
    let map = move |q: DVec3| DVec3::new(q.x, -q.z, h - q.y);
    cut_parts(&mut d, f, k, &map, 1);
    let own = ends(f.unit(k).filter(|p| p.member && p.lo.y < h && p.hi.y > h).map(|p| (p.lo.x, p.hi.x)).chain([(lo.x, lo.x), (hi.x, hi.x)]));
    let line = -hi.z - d.paper(7.0);
    d.chain(&own, 0, line, -hi.z);
    let line = hi.x + d.paper(8.0);
    d.chain(&ends(f.unit(k).map(|p| (-p.hi.z, -p.lo.z))), 1, line, hi.x);
    let foot = [lo.x, -hi.z - d.paper(15.0)];
    title(&mut d, foot, say("Horizontale doorsnede", "Level section"), scale, say);
    d
}

fn cut_parts(d: &mut Sketch, f: &Framed, k: usize, map: &dyn Fn(DVec3) -> DVec3, normal: usize) {
    for p in f.unit(k) {
        for round in p.slice(map) {
            d.cut(&round, p.drawn_as(), p.along[normal].abs() > 0.5, true, None);
        }
    }
}

/// The order to draw boxes (their lowest and highest corner) in, looking along `look`: a box that
/// lies behind another before it. Where neither lies behind the other, the farthest first.
fn far_first(boxes: &[[DVec3; 2]], look: DVec3) -> Vec<usize> {
    const TOUCH: f64 = 1e-5;
    // whether a plane square to an axis parts them, with `a` on its far side
    let beyond = |a: &[DVec3; 2], b: &[DVec3; 2]| (0..3).any(|i| if look[i] > 0.0 { a[0][i] >= b[1][i] - TOUCH } else { look[i] < 0.0 && a[1][i] <= b[0][i] + TOUCH });
    let behind = |a: usize, b: usize| a != b && beyond(&boxes[a], &boxes[b]) && !beyond(&boxes[b], &boxes[a]);
    let far = |i: usize| (boxes[i][0] + boxes[i][1]).dot(look);
    let mut waits: Vec<usize> = (0..boxes.len()).map(|b| (0..boxes.len()).filter(|a| behind(*a, b)).count()).collect();
    let mut left: Vec<usize> = (0..boxes.len()).collect();
    let mut order = Vec::with_capacity(boxes.len());
    // (boxes that lie behind one another all round leave none free: the least held up goes)
    while let Some(at) = (0..left.len()).min_by(|a, b| waits[left[*a]].cmp(&waits[left[*b]]).then(far(left[*b]).total_cmp(&far(left[*a])))) {
        let i = left.swap_remove(at);
        left.iter().filter(|b| behind(i, **b)).for_each(|b| waits[*b] -= 1);
        order.push(i);
    }
    order
}

/// The unit in space, seen from outside and a little from above, what lies behind left out.
fn space(f: &Framed, k: usize) -> Option<Sketch> {
    let mut d = Sketch::new(SPACE_SCALE);
    let look = if f.stands() { DVec3::new(0.45, -0.35, -0.82) } else { DVec3::new(0.35, 0.6, -0.72) }.normalize();
    let right = look.cross(DVec3::Y).normalize();
    let up = right.cross(look);
    let map = |q: DVec3| [q.dot(right) as f32, q.dot(up) as f32, q.dot(look) as f32];
    let (mut faces, mut edges) = (Vec::new(), Vec::new());
    // its faces that look this way, in the colour of what they are, darker as they turn away;
    // those of a part behind another first
    let mut sides: Vec<(f64, Vec<[f64; 2]>, Rgb)> = Vec::new();
    let parts: Vec<&Bit> = f.unit(k).collect();
    let boxes: Vec<[DVec3; 2]> = parts.iter().map(|p| [p.lo, p.hi]).collect();
    for p in far_first(&boxes, look).into_iter().map(|i| parts[i]) {
        let own = sides.len();
        for rings in &p.faces {
            let corners: Vec<Vec<DVec3>> = rings.iter().map(|r| r.iter().map(|i| p.points[*i as usize]).collect()).collect();
            faces.extend(bim_core::mesh::flat(&corners).into_iter().map(|t| t.map(map)));
            if let Some(ring) = corners.first() {
                let normal = (0..ring.len()).fold(DVec3::ZERO, |n, i| n + ring[i].cross(ring[(i + 1) % ring.len()])).normalize_or_zero();
                if normal.dot(look) < -1e-6 {
                    let light = 0.62 + 0.38 * normal.dot(DVec3::new(0.25, 0.9, 0.45).normalize()).max(0.0);
                    let base = if p.member { [214.0, 160.0, 96.0] } else { [196.0, 164.0, 116.0] };
                    let depth = ring.iter().map(|q| q.dot(look)).sum::<f64>() / ring.len() as f64;
                    sides.push((depth, ring.iter().map(|q| [q.dot(right), q.dot(up)]).collect(), base.map(|c: f64| (c * light) as u8)));
                }
            }
            for r in &corners {
                edges.extend((0..r.len()).map(|i| [map(r[i]), map(r[(i + 1) % r.len()])]));
            }
        }
        sides[own..].sort_by(|a, b| b.0.total_cmp(&a.0));
    }
    sides.iter().for_each(|(_, round, color)| d.fill(round, *color));
    let least = faces.iter().flatten().map(|q: &[f32; 3]| q[2]).fold(f32::INFINITY, f32::min) - 1.0;
    faces.iter_mut().flatten().for_each(|q| q[2] -= least);
    edges.iter_mut().flatten().for_each(|q: &mut [f32; 3]| q[2] -= least);
    let seen = super::visible(&faces, &edges);
    for [a, b] in &seen {
        d.line(a.map(f64::from), b.map(f64::from), BLACK, 0.18);
    }
    (!seen.is_empty()).then_some(d)
}

/// Alike sizes counted together, the longest first.
pub fn counted(sizes: impl Iterator<Item = (String, [i64; 3])>) -> Vec<((String, [i64; 3]), usize)> {
    let mut list: std::collections::BTreeMap<(String, [i64; 3]), usize> = Default::default();
    sizes.for_each(|key| *list.entry(key).or_default() += 1);
    let mut list: Vec<_> = list.into_iter().collect();
    list.sort_by(|((a, x), _), ((b, y), _)| a.cmp(b).then(y[0].cmp(&x[0])).then(y[1].cmp(&x[1])).then(y[2].cmp(&x[2])));
    list
}

/// How often the unit is made, and the list of its timber and its boards.
fn timber(f: &Framed, k: usize, say: Say, named: &dyn Fn(&str) -> String) -> Sketch {
    let mut d = Sketch::new(1.0);
    let words = say("Element 1x maken", "Make 1 of this element");
    let size = 0.0045;
    let w = d.wide(words, size) + d.paper(6.0);
    d.rect([0.0, -d.paper(9.0)], [w, 0.0], RED, 0.35);
    d.text([w / 2.0, -d.paper(6.2)], words, size, Align::Center, 0.0, Some(RED), true);
    let whole = |p: &Bit| p.size.map(mm);
    let list = |member: bool| counted(f.unit(k).filter(|p| p.member == member && p.drawn_as() != Material::Wool).map(|p| (named(&p.material), whole(p))));
    let head = |last: &str| vec![say("Aantal", "Number").to_string(), say("Materiaal", "Material").to_string(), last.to_string(), say("Lengte", "Length").to_string()];
    let mut rows = vec![head("B x H")];
    rows.extend(list(true).into_iter().map(|((m, [b, h, l]), n)| vec![n.to_string(), m, format!("{b} x {h}"), l.to_string()]));
    let widths = [13.0, 34.0, 22.0, 17.0];
    let mut y = d.table([0.0, -d.paper(13.0)], &f.mark(k), &widths, &rows);
    let boards = list(false);
    if !boards.is_empty() {
        let mut rows = vec![head(say("Dikte x B", "Thickness x W"))];
        rows.extend(boards.into_iter().map(|((m, [t, w, l]), n)| vec![n.to_string(), m, format!("{t} x {w}"), l.to_string()]));
        y -= d.paper(3.0);
        d.table([0.0, y], say("Beplating", "Boards"), &widths, &rows);
    }
    d
}

/// What wood weighs (kg/m³): framing timber of the usual class on average, and boards.
const WEIGHT: [f64; 2] = [420.0, 600.0];

/// How much timber and board a unit takes, how large it is and what it weighs.
fn unit_quantities(f: &Framed, k: usize, say: Say, named: &dyn Fn(&str) -> String) -> Sketch {
    let mut d = Sketch::new(1.0);
    let mut rows = vec![vec![say("Onderdeel", "Item").to_string(), say("Hoeveelheid", "Quantity").to_string(), say("Eenheid", "Unit").to_string()]];
    let mut row = |name: String, much: String, unit: &str| rows.push(vec![name, decimals(&much, say), unit.into()]);
    let mut lengths: std::collections::BTreeMap<(String, i64, i64), f64> = Default::default();
    let mut boards: std::collections::BTreeMap<(String, i64), f64> = Default::default();
    let (mut timber, mut board) = (0.0, 0.0);
    for p in f.unit(k) {
        let [a, b, l] = p.size;
        match p.drawn_as() {
            Material::Timber => {
                *lengths.entry((named(&p.material), mm(a), mm(b))).or_default() += l;
                timber += a * b * l;
            }
            Material::Board => {
                *boards.entry((named(&p.material), mm(a))).or_default() += b * l;
                board += a * b * l;
            }
            _ => {}
        }
    }
    for ((m, b, h), l) in &lengths {
        row(format!("{m} {b} x {h}"), format!("{l:.1}"), "m");
    }
    row(say("Hout totaal", "Timber in all").into(), format!("{timber:.3}"), "m³");
    for ((m, t), area) in &boards {
        row(format!("{m} {t} mm {}", say("(bruto)", "(gross)")), format!("{area:.1}"), "m²");
    }
    let ((lo, hi), (from, to)) = (f.spread(k), f.units[k]);
    row(say("Oppervlak element", "Area of the element").into(), format!("{:.1}", (hi.x - lo.x) * (hi.y - lo.y)), "m²");
    let open: f64 = f.openings.iter().map(|o| ((o.along + o.width).min(to) - o.along.max(from)).max(0.0) * o.height).sum();
    if open > 0.005 {
        row(say("Openingen", "Openings").into(), format!("{open:.1}"), "m²");
    }
    row(say("Gewicht hout en plaat, circa", "Weight of timber and boards, about").into(), format!("{:.0}", timber * WEIGHT[0] + board * WEIGHT[1]), "kg");
    d.table([0.0, 0.0], say("Hoeveelhedenstaat", "Quantities"), &[52.0, 20.0, 14.0], &rows);
    d
}

/// What the QR code of unit `k` holds: the address of `about` filled in, else what the unit is.
pub fn code_words(f: &Framed, k: usize, about: &About, say: Say) -> String {
    let mark = f.mark(k);
    if about.address.is_empty() {
        let (lo, hi) = f.spread(k);
        let size = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z].map(|v| mm(v).to_string()).join(" x ");
        let project = [about.number.as_str(), about.project.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        return format!("{project}\n{} {mark}\n{size} mm", say("Element", "Element")).trim().to_string();
    }
    let safe = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let project = if about.number.is_empty() { &about.project } else { &about.number };
    about.address.replace("{project}", &safe(project)).replace("{element}", &safe(&mark)).replace("{drawing}", &safe(&mark))
}

/// The unit's QR code, 25 mm wide, with its mark under it. None when it does not fit in one.
fn code(f: &Framed, k: usize, about: &About, say: Say) -> Option<Sketch> {
    let code = qrcodegen::QrCode::encode_text(&code_words(f, k, about, say), qrcodegen::QrCodeEcc::Medium).ok()?;
    let mut d = Sketch::new(1.0);
    let n = code.size();
    let module = d.paper(25.0) / f64::from(n);
    // the dark squares of a row that touch as one, a hair lower than they are: no seams between
    // the rows
    for y in 0..n {
        let mut x = 0;
        while x < n {
            let from = x;
            while x < n && code.get_module(x, y) {
                x += 1;
            }
            if x > from {
                let (a, b, top) = (f64::from(from) * module, f64::from(x) * module, -f64::from(y) * module);
                let foot = top - module * 1.04;
                d.fill(&[[a, foot], [b, foot], [b, top], [a, top]], BLACK);
            }
            x += 1;
        }
    }
    d.text([0.0, -d.paper(31.0)], f.mark(k), 0.0035, Align::Left, 0.0, None, true);
    let words = if about.address.is_empty() { say("Scan voor de gegevens", "Scan for the data") } else { say("Scan voor de pagina", "Scan for the page") };
    d.write([0.0, -d.paper(35.0)], words);
    Some(d)
}

/// All the units of the project.
fn units(all: &[Framed], say: Say) -> Sketch {
    let mut d = Sketch::new(1.0);
    let mut rows = vec![vec![say("Merk", "Mark").to_string(), say("Aantal", "Number").to_string(), say("Afmeting", "Size").to_string()]];
    for f in all {
        for k in 0..f.units.len() {
            let (lo, hi) = f.spread(k);
            rows.push(vec![f.mark(k), "1".into(), format!("{} x {} x {}", mm(hi.x - lo.x), mm(hi.y - lo.y), mm(hi.z - lo.z))]);
        }
    }
    d.table([0.0, 0.0], say("Overzicht elementen", "All elements"), &[16.0, 13.0, 36.0], &rows);
    d
}

/// The general notes of the drawing, in a frame.
fn general(f: &Framed, say: Say) -> Sketch {
    let mut d = Sketch::new(1.0);
    let mut rows = vec![
        say("Alle maten in mm.", "All sizes in mm."),
        say("Maten in het werk controleren.", "Check the sizes on site."),
        say("Sterkteklasse en bevestigingen volgens de constructieberekening.", "Strength class and fixings by the structural calculation."),
        say("Openingen zijn ruwe maten in het hout.", "Openings are rough sizes in the timber."),
        say("Een kruis: hout haaks doorgesneden.", "A cross: timber cut across."),
    ];
    if !f.parts.iter().any(|p| p.drawn_as() == Material::Wool) {
        rows.push(say("Isolatie, folies en afwerking staan niet op deze tekening.", "Insulation, membranes and finishes are not on this drawing."));
    }
    notes_box(&mut d, say("HSB RENVOOI", "TIMBER FRAME NOTES"), &rows);
    d
}

/// Notes in a frame under a head, its upper left corner at the origin.
pub fn notes_box(d: &mut Sketch, head: &str, rows: &[&str]) {
    let wide = rows.iter().map(|r| d.wide(r, TEXT)).fold(d.wide(head, 0.003), f64::max) + d.paper(8.0);
    let mut y = -d.paper(5.0);
    d.text([d.paper(2.0), y], head, 0.003, Align::Left, 0.0, None, true);
    for r in rows {
        y -= d.paper(4.0);
        d.write([d.paper(2.0), y], format!("- {r}"));
    }
    d.rect([0.0, y - d.paper(2.5)], [wide, 0.0], BLACK, 0.25);
}

/// The lists of all the timber of `all`: per section how many of each length, and the metres.
pub fn quantities(all: &[Framed], say: Say, named: &dyn Fn(&str) -> String) -> Marks {
    let mut d = Sketch::new(1.0);
    let list = counted(all.iter().flat_map(|f| f.parts.iter()).filter(|p| p.member).map(|p| (named(&p.material), p.size.map(mm))));
    let mut sections: Vec<((String, i64, i64), Vec<(i64, usize)>)> = Vec::new();
    for ((m, [b, h, l]), n) in list {
        let key = (m, b, h);
        match sections.last_mut() {
            Some((k, lengths)) if *k == key => lengths.push((l, n)),
            _ => sections.push((key, vec![(l, n)])),
        }
    }
    // the metres of each section first, then the lengths of each in columns
    let mut rows = vec![vec![say("Materiaal", "Material").to_string(), "B x H".into(), say("Aantal", "Number").to_string(), say("Totaal (m)", "Total (m)").to_string(), "m³".into()]];
    for ((m, b, h), lengths) in &sections {
        let (n, metres) = (lengths.iter().map(|l| l.1).sum::<usize>(), lengths.iter().map(|(l, n)| *l as f64 * *n as f64).sum::<f64>() / 1000.0);
        rows.push(vec![m.clone(), format!("{b} x {h}"), n.to_string(), format!("{metres:.1}"), format!("{:.2}", metres * *b as f64 * *h as f64 / 1e6)]);
    }
    let widths = [34.0, 20.0, 14.0, 20.0, 14.0];
    let y = d.table([0.0, 0.0], say("Houtstaat, totalen", "Timber, totals"), &widths, &written(&rows, say));
    let mut boards: std::collections::BTreeMap<(String, i64), (usize, f64)> = Default::default();
    for p in all.iter().flat_map(|f| f.parts.iter()).filter(|p| p.drawn_as() == Material::Board) {
        let entry = boards.entry((named(&p.material), mm(p.size[0]))).or_default();
        entry.0 += 1;
        entry.1 += p.size[1] * p.size[2];
    }
    if !boards.is_empty() {
        let mut rows = vec![vec![say("Materiaal", "Material").to_string(), say("Dikte", "Thickness").to_string(), say("Aantal", "Number").to_string(), say("Bruto (m²)", "Gross (m²)").to_string()]];
        rows.extend(boards.into_iter().map(|((m, t), (n, area))| vec![m, t.to_string(), n.to_string(), format!("{area:.1}")]));
        let at = [0.0, y - d.paper(4.0)];
        d.table(at, say("Beplating, totalen", "Boards, totals"), &widths[..4], &written(&rows, say));
    }
    let mut x = d.paper(widths.iter().sum::<f64>() + 6.0);
    let mut top = 0.0;
    for ((m, b, h), lengths) in &sections {
        let mut from = 0;
        while from < lengths.len() {
            // (a column of at most so many rows)
            let room = ((d.paper(300.0) + top) / d.paper(4.4)).floor() as usize;
            if room < 8 {
                (x, top) = (x + d.paper(52.0), 0.0);
                continue;
            }
            let some = &lengths[from..(from + room - 3).min(lengths.len())];
            let mut rows = vec![vec![say("Aantal", "Number").to_string(), say("Lengte", "Length").to_string(), say("Totaal (m)", "Total (m)").to_string()]];
            rows.extend(some.iter().map(|(l, n)| vec![n.to_string(), l.to_string(), format!("{:.2}", *l as f64 * *n as f64 / 1000.0)]));
            top = d.table([x, top], &format!("{m} {b} x {h}"), &[14.0, 15.0, 17.0], &written(&rows, say)) - d.paper(4.0);
            from += some.len();
        }
    }
    d.done()
}

/// The list of the sheets of a project: their numbers, their names, their dates and their status.
pub fn sheet_list(sheets: &[[String; 4]], say: Say) -> Marks {
    let mut d = Sketch::new(1.0);
    let head = [say("Blad", "Sheet"), say("Inhoud", "Contents"), say("1e datum", "First date"), "Status"].map(String::from).to_vec();
    let rows: Vec<Vec<String>> = std::iter::once(head).chain(sheets.iter().map(|s| s.to_vec())).collect();
    d.table([0.0, 0.0], say("Tekeninglijst", "List of drawings"), &[26.0, 92.0, 24.0, 40.0], &rows);
    d.done()
}

#[cfg(test)]
mod tests {
    use super::{far_first, hull, DVec3};

    #[test]
    fn a_member_behind_a_board_is_drawn_before_it() {
        let look = DVec3::new(0.45, -0.35, -0.82).normalize();
        let of = |lo: [f64; 3], hi: [f64; 3]| [DVec3::from(lo), DVec3::from(hi)];
        // a short member behind a large board: its middle is nearer than the board's
        let (board, member) = (of([0.0, 0.0, 0.2], [1.2, 3.0, 0.218]), of([0.05, 2.0, 0.0], [0.1, 3.0, 0.2]));
        let middle = |b: &[DVec3; 2]| (b[0] + b[1]).dot(look);
        assert!(middle(&member) < middle(&board));
        assert_eq!(far_first(&[board, member], look), [1, 0]);
        assert_eq!(far_first(&[member, board], look), [0, 1]);
        // seen from the other side the board comes first
        assert_eq!(far_first(&[member, board], -look), [1, 0]);
        // every box comes once, three that lie behind one another all round too
        let round = [of([0.0, 0.0, 0.0], [3.0, 1.0, 1.0]), of([2.0, 0.5, 1.0], [3.0, 3.0, 2.0]), of([0.0, 1.0, 0.5], [2.0, 2.0, 3.0])];
        let mut all = far_first(&round, look);
        all.sort_unstable();
        assert_eq!(all, [0, 1, 2]);
    }

    #[test]
    fn corners_a_rounding_apart_are_all_kept() {
        // a unit 3 m by 2.762 with studs at its ends: many points nearly over each other
        let mut points = Vec::new();
        for (k, y) in [0.0, 0.038, 2.762, 2.724, 1.2].into_iter().enumerate() {
            let off = [3e-16, -2e-13, 1e-13, -4e-16, 5e-14][k];
            points.extend([[1.8 + off, y], [4.8 - off, y], [1.838 - off, y]]);
        }
        let round = hull(&points);
        assert_eq!(round.len(), 4, "{round:?}");
        for corner in [[1.8, 0.0], [4.8, 0.0], [4.8, 2.762], [1.8, 2.762]] {
            assert!(round.iter().any(|q| (q[0] - corner[0]).abs() < 1e-6 && (q[1] - corner[1]).abs() < 1e-6), "{corner:?} not in {round:?}");
        }
    }
}
