//! The drawings of a concrete substructure as an office lays them out: the ground beams in plan,
//! the floor with what is cast in it, its nets, every beam from the side and cut across with its
//! bars, the bars in space, the bar schedule and the concrete; and for a book of drawings its
//! front page and the quantities of the whole building.
//!
//! - [`Base`]: the concrete of a model with its bars, what is cast in it and the grid lines.
//! - [`part`]: one of the drawings, by the name its view keeps. They are made again from the
//!   model with every change of it, as those in [`super::workshop`].

use super::element_drawing::Marks;
use super::workshop::{counted, decimals, mm, notes_box, title, written, Framed, Material, Rgb, Say, Sketch, BLACK, CONCRETE, GREY, TEXT};
use crate::document::Align;
use bim_core::reinforcement::{bent_rows, net_rows, BarKind, BarLine, BarRow, BarShape, BAR_CLASS};
use bim_core::{ElementId, Model, Shape};
use bim_core::element::PlanarForm;
use glam::{DVec2, DVec3};

const BLUE: Rgb = [0, 96, 190];
/// The bars of the bottom, of the top, across, and what ties two pours together.
const BOTTOM: Rgb = [0, 80, 160];
const TOP: Rgb = [200, 60, 0];
const ACROSS: Rgb = [70, 70, 70];
const TIE: Rgb = [0, 130, 70];
/// Steel (kg/m³).
const STEEL: f64 = 7850.0;
/// The scales of the plans, of a beam from the side, and of a beam cut across.
pub const PLAN_SCALE: f64 = 50.0;
pub const BEAM_SCALE: f64 = 20.0;
pub const CUT_SCALE: f64 = 10.0;

/// What a piece of concrete is.
#[derive(Debug, Clone)]
pub enum Kind {
    Beam { start: DVec3, end: DVec3, width: f64, height: f64 },
    Slab { outline: Vec<DVec2>, holes: Vec<Vec<DVec2>>, top: f64, thickness: f64 },
}

/// A piece of concrete with its bars, in the project.
#[derive(Debug, Clone)]
pub struct Cast {
    pub id: ElementId,
    pub name: String,
    pub grade: String,
    pub kind: Kind,
    /// The nets it has, else nothing (blinding has none).
    pub nets: Option<bim_core::reinforcement::Nets>,
    pub reinforcement: Option<bim_core::reinforcement::Reinforcement>,
    /// The covers its bars keep.
    pub covers: Vec<f64>,
    pub solids: Vec<(Vec<DVec3>, Vec<Vec<Vec<u32>>>)>,
    pub bars: Vec<BarLine>,
    rows: Vec<BarRow>,
    pub volume: f64,
}

/// A hairpin that ties two pours together: its tips, how far down its leg goes, its diameter.
#[derive(Debug, Clone, Copy)]
pub struct Tie {
    pub a: DVec3,
    pub b: DVec3,
    pub leg: f64,
    pub diameter: f64,
}

impl Tie {
    fn length(&self) -> f64 {
        2.0 * self.leg + self.a.distance(self.b) / 2.0 * std::f64::consts::PI
    }

    /// Its legs and what joins them.
    pub fn lines(&self) -> [BarLine; 3] {
        let down = DVec3::Z * (self.leg + self.a.distance(self.b) / 2.0);
        [(self.a, self.a - down), (self.a - down, self.b - down), (self.b - down, self.b)].map(|(a, b)| BarLine { a, b, kind: BarKind::Extra, diameter: self.diameter, stirrup: false })
    }
}

/// Something cast in.
#[derive(Debug, Clone)]
pub struct Held {
    pub name: String,
    pub sleeve: bool,
    pub size: DVec3,
    pub at: DVec3,
}

/// The concrete of a model.
#[derive(Debug, Clone, Default)]
pub struct Base {
    pub casts: Vec<Cast>,
    pub ties: Vec<Tie>,
    pub held: Vec<Held>,
    pub grids: Vec<(String, DVec2, DVec2)>,
}

/// A row of the bar schedule.
struct Row {
    of: String,
    what: &'static str,
    count: u32,
    diameter: f64,
    shape: BarShape,
    length: f64,
}

impl Row {
    fn metres(&self) -> f64 {
        f64::from(self.count) * self.length
    }

    fn weight(&self) -> f64 {
        self.metres() * std::f64::consts::FRAC_PI_4 * self.diameter * self.diameter * STEEL
    }
}

impl Base {
    /// The reinforced concrete of a model, and the slabs with a strength class without bars
    /// (blinding); none in a model without reinforced concrete.
    pub fn of(model: &Model) -> Option<Self> {
        let mut base = Base::default();
        for e in model.iter() {
            let shape = e.shape_in_project(&model.grid);
            if let (Some(bar), Shape::Linear(l)) = (e.kind_data.bar(), &shape) {
                if let (Some(leg), bim_core::ProfileDef::Circle { diameter }) = (bar.hairpin_leg, &l.profile) {
                    base.ties.push(Tie { a: l.start, b: l.end, leg, diameter: *diameter });
                }
                continue;
            }
            if let (Some(c), Shape::Point(p)) = (&e.cast_in, &shape) {
                let name = if c.designation.is_empty() { c.kind.designation(p.size) } else { c.designation.clone() };
                base.held.push(Held { name, sleeve: c.kind.through(), size: p.size, at: p.at });
                continue;
            }
            let (kind, bars, rows) = match (&shape, &e.reinforcement, e.plate_bars()) {
                (Shape::Linear(l), Some(r), _) => {
                    let Ok(profile) = l.profile.profile() else { continue };
                    let (lo, hi) = profile.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
                    let kind = Kind::Beam { start: l.start, end: l.end, width: hi.x - lo.x, height: hi.y - lo.y };
                    (kind, r.lines(l, &e.extras, &model.tongues(e.id)).unwrap_or_default(), r.rows_cut(&profile, l.start.distance(l.end), &e.extras, &model.tongues(e.id)).unwrap_or_default())
                }
                (Shape::Planar(p), _, nets) if nets.is_some() || e.grade.is_some() => {
                    let PlanarForm::Slab { outline, holes, top, .. } = &p.form else { continue };
                    let kind = Kind::Slab { outline: outline.clone(), holes: holes.clone(), top: *top, thickness: p.total_thickness() };
                    let openings = model.openings_of(e.id);
                    let bars = nets.as_ref().map(|n| n.lines(p, &openings).unwrap_or_default()).unwrap_or_default();
                    let rows = nets.and_then(|n| {
                        let mut rows = net_rows(&n.laid(p, &openings).ok()?);
                        rows.extend(bent_rows(&n.bent(p, &openings, None).ok()?));
                        Some(rows)
                    });
                    (kind, bars, rows.unwrap_or_default())
                }
                _ => continue,
            };
            let (mut solids, mut volume) = (Vec::new(), 0.0);
            for part in model.evaluate(e.id).unwrap_or_default().into_iter().filter(|p| p.class != BAR_CLASS) {
                let tile = model.grid.offset(part.tile, bim_core::TileKey::default());
                volume += part.solid.volume();
                solids.push((part.solid.positions.iter().map(|q| *q + tile).collect(), part.solid.faces.iter().map(|f| f.rings.clone()).collect()));
            }
            base.casts.push(Cast { id: e.id, name: e.name.clone(), grade: e.grade.clone().unwrap_or_default(), kind, nets: e.nets, covers: e.bar_covers(), reinforcement: e.reinforcement, solids, bars, rows, volume });
        }
        base.grids = model.grids().iter().map(|g| (g.name.clone(), g.start, g.end)).collect();
        base.casts.iter().any(|c| !c.rows.is_empty()).then_some(base)
    }

    /// Each beam once by its name, and how many there are of it.
    pub fn beams(&self) -> Vec<(&Cast, usize)> {
        let mut out: Vec<(&Cast, usize)> = Vec::new();
        for c in self.casts.iter().filter(|c| matches!(c.kind, Kind::Beam { .. })) {
            match out.iter_mut().find(|(o, _)| o.name == c.name) {
                Some((_, n)) => *n += 1,
                None => out.push((c, 1)),
            }
        }
        out
    }

    /// The rows of the bar schedule; a row's mark is its place, from 1.
    fn schedule(&self, say: Say) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let mut done: Vec<&str> = Vec::new();
        for c in self.casts.iter().filter(|c| !c.rows.is_empty()) {
            if done.contains(&c.name.as_str()) {
                continue;
            }
            done.push(&c.name);
            let times = self.casts.iter().filter(|o| o.name == c.name).count() as u32;
            for r in &c.rows {
                let what = match (r.kind, r.shape) {
                    (BarKind::Top, _) => say("Langsstaaf boven", "Top bar"),
                    (BarKind::Bottom, _) => say("Langsstaaf onder", "Bottom bar"),
                    (BarKind::Stirrup, _) => say("Beugel", "Stirrup"),
                    (BarKind::NetBottom, _) => say("Ondernet", "Bottom net"),
                    (BarKind::NetTop, _) => say("Bovennet", "Top net"),
                    (_, BarShape::Hairpin(..)) => say("Randhaarspeld", "Edge hairpin"),
                    _ => say("Bijlegstaaf", "Additional bar"),
                };
                out.push(Row { of: if times > 1 { format!("{} ({times}x)", c.name) } else { c.name.clone() }, what, count: r.count * times, diameter: r.diameter, shape: r.shape, length: r.length });
            }
        }
        for (_, n) in counted(self.ties.iter().map(|t| (String::new(), [mm(t.diameter), mm(t.leg), mm(t.a.distance(t.b))]))).into_iter().zip(self.ties.first()).map(|(c, t)| (t, c.1)) {
            let t = self.ties[0];
            out.push(Row { of: say("Balk-vloer", "Beam-floor").into(), what: say("Koppelhaarspeld", "Tie hairpin"), count: n as u32, diameter: t.diameter, shape: BarShape::Hairpin(t.leg, t.a.distance(t.b)), length: t.length() });
        }
        out
    }

    /// The mark of a row of piece `name` that says `what`.
    fn mark(&self, rows: &[Row], name: &str, what: &str) -> usize {
        rows.iter().position(|r| (r.of == name || r.of.starts_with(&format!("{name} ("))) && r.what == what).map_or(0, |k| k + 1)
    }

    fn slab(&self) -> Option<(&Cast, &Vec<DVec2>, f64, f64)> {
        self.casts.iter().find_map(|c| match &c.kind {
            Kind::Slab { outline, top, thickness, .. } if c.nets.is_some() => Some((c, outline, *top, *thickness)),
            _ => None,
        })
    }

    /// Formwork of a piece (m²): the sides of a beam, the edge of a slab.
    fn formwork(c: &Cast) -> f64 {
        match &c.kind {
            Kind::Beam { start, end, height, .. } => 2.0 * height * start.distance(*end),
            Kind::Slab { outline, thickness, .. } if !c.rows.is_empty() => (0..outline.len()).map(|i| outline[i].distance(outline[(i + 1) % outline.len()])).sum::<f64>() * thickness,
            _ => 0.0,
        }
    }
}

fn rectangle(start: DVec3, end: DVec3, width: f64) -> [[f64; 2]; 4] {
    let (a, b) = (start.truncate(), end.truncate());
    let side = (b - a).normalize_or_zero().perp() * width / 2.0;
    [a - side, b - side, b + side, a + side].map(|p| p.to_array())
}

fn height(z: f64) -> String {
    let z = mm(z);
    if z == 0 { "±0".into() } else { format!("{z:+}") }
}

/// Drawing `part` of the substructure: "beams", "floor", "nets-bottom", "nets-top", "bars",
/// "concrete", "notes", "space", "blocks", "beam:NAME" or "cut:NAME".
pub fn part(base: &Base, part: &str, say: Say) -> Option<Marks> {
    let d = match part.split_once(':') {
        Some((what, name)) => {
            let (cast, times) = base.beams().into_iter().find(|(c, _)| c.name == name)?;
            if what == "cut" { cut(base, cast, say)? } else { side(base, cast, times, say)? }
        }
        None => match part {
            "beams" => beams(base, say),
            "floor" => floor(base, say)?,
            "nets-bottom" => nets(base, false, say)?,
            "nets-top" => nets(base, true, say)?,
            "bars" => bars(base, say),
            "concrete" => concrete(base, say),
            "notes" => notes(base, say),
            "space" => space(base, say),
            "blocks" => blocks(base, say),
            _ => return None,
        },
    };
    Some(d.done())
}

/// The scale a part is drawn at.
pub fn scale_of(part: &str) -> f64 {
    match part.split(':').next().unwrap_or(part) {
        "beams" | "floor" | "nets-bottom" | "nets-top" | "space" | "blocks" => PLAN_SCALE,
        "beam" => BEAM_SCALE,
        "cut" => CUT_SCALE,
        _ => 1.0,
    }
}

/// The grid lines through what lies between `lo` and `hi`, a bubble at both ends; gives where
/// they stand across the plan and up it.
fn grids(d: &mut Sketch, base: &Base, lo: [f64; 2], hi: [f64; 2], away: f64) -> [Vec<f64>; 2] {
    let mut at = [Vec::new(), Vec::new()];
    let r = d.paper(4.0);
    for (name, a, b) in &base.grids {
        let up = (a.x - b.x).abs() < 1e-6;
        if !up && (a.y - b.y).abs() > 1e-6 {
            continue;
        }
        let (i, s) = if up { (0, a.x) } else { (1, a.y) };
        at[i].push(s);
        let point = |t: f64| if up { [s, t] } else { [t, s] };
        let (from, to) = (lo[1 - i] - away, hi[1 - i] + away);
        // a chain line
        let (long, gap) = (d.paper(9.0), d.paper(1.5));
        let mut t = from;
        while t < to {
            d.line(point(t), point((t + long).min(to)), BLUE, 0.13);
            d.line(point((t + long + gap).min(to)), point((t + long + 1.4 * gap).min(to)), BLUE, 0.13);
            t += long + 2.4 * gap;
        }
        for c in [from - r, to + r] {
            let c = point(c);
            let round: Vec<[f64; 2]> = (0..24).map(|k| std::f64::consts::TAU * k as f64 / 24.0).map(|t| [c[0] + r * t.cos(), c[1] + r * t.sin()]).collect();
            d.round(&round, BLUE, 0.25);
            let foot = [c[0], c[1] - d.paper(1.2)];
            d.text(foot, name.clone(), 0.0032, Align::Center, 0.0, Some(BLUE), true);
        }
    }
    at
}

fn sorted(mut at: Vec<f64>) -> Vec<f64> {
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    at
}

fn reach(points: impl Iterator<Item = [f64; 2]>) -> ([f64; 2], [f64; 2]) {
    points.fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
}

fn dashed(d: &mut Sketch, round: &[[f64; 2]], color: Rgb) {
    let step = d.paper(3.0);
    for i in 0..round.len() {
        let (a, b) = (DVec2::from(round[i]), DVec2::from(round[(i + 1) % round.len()]));
        let long = a.distance(b);
        let way = (b - a) / long.max(1e-9);
        let mut t = 0.0;
        while t < long {
            d.line((a + way * t).to_array(), (a + way * (t + step * 0.6).min(long)).to_array(), color, 0.13);
            t += step;
        }
    }
}

/// The ground beams in plan.
fn beams(base: &Base, say: Say) -> Sketch {
    let mut d = Sketch::new(PLAN_SCALE);
    for c in base.casts.iter().filter(|c| c.rows.is_empty()) {
        if let Kind::Slab { outline, .. } = &c.kind {
            d.round(&outline.iter().map(|p| p.to_array()).collect::<Vec<_>>(), GREY, 0.13);
        }
    }
    let mut at = [Vec::new(), Vec::new()];
    let mut all = Vec::new();
    for c in &base.casts {
        let Kind::Beam { start, end, width, .. } = &c.kind else { continue };
        let round = rectangle(*start, *end, *width);
        d.fill(&round, CONCRETE);
        d.round(&round, BLACK, 0.35);
        let (lo, hi) = reach(round.iter().copied());
        // a beam that runs up the plan is measured across it, and the other way
        let i = usize::from((end.x - start.x).abs() > (end.y - start.y).abs());
        at[i].extend([lo[i], hi[i]]);
        all.extend(round);
    }
    let (lo, hi) = reach(all.into_iter());
    let lines = grids(&mut d, base, lo, hi, 1.9);
    for c in &base.casts {
        let Kind::Beam { start, end, width, height: tall } = &c.kind else { continue };
        let middle = (*start + *end) / 2.0;
        let up = (end.x - start.x).abs() < (end.y - start.y).abs();
        // clear of the grid line in its middle
        let along = (*end - *start).normalize_or_zero() * d.paper(12.0);
        let words = format!("{} x {}   {} / {}", mm(*width), mm(*tall), height(start.z + tall / 2.0), height(start.z - tall / 2.0));
        let tag = middle - along * 1.6;
        d.tag([tag.x, tag.y], &c.name, up);
        let (angle, off) = if up { (std::f64::consts::FRAC_PI_2, [d.paper(0.9), 0.0]) } else { (0.0, [0.0, -d.paper(0.9)]) };
        let q = middle + along * 0.8;
        d.text([q.x + off[0] + if up { d.paper(1.6) } else { 0.0 }, q.y + off[1] - if up { 0.0 } else { d.paper(1.6) }], words, TEXT, Align::Center, angle, None, false);
    }
    let whole = [vec![lo[0], hi[0]], vec![lo[1], hi[1]]];
    for i in 0..2 {
        let foot = lo[1 - i];
        for (row, stations) in [sorted(at[i].clone()), sorted(lines[i].clone()), whole[i].clone()].into_iter().enumerate() {
            let line = foot - d.paper(12.0 + 7.0 * row as f64);
            d.chain(&stations, i, line, line + d.paper(4.0));
        }
    }
    let foot = [lo[0], lo[1] - 1.9 - d.paper(17.0)];
    title(&mut d, foot, say("Funderingsbalken", "Ground beams"), PLAN_SCALE, say);
    d
}

/// The floor in plan with what is cast in it.
fn floor(base: &Base, say: Say) -> Option<Sketch> {
    let (cast, outline, top, thick) = base.slab()?;
    let mut d = Sketch::new(PLAN_SCALE);
    let round: Vec<[f64; 2]> = outline.iter().map(|p| p.to_array()).collect();
    d.fill(&round, [240, 240, 240]);
    d.round(&round, BLACK, 0.5);
    for c in &base.casts {
        if let Kind::Beam { start, end, width, .. } = &c.kind {
            dashed(&mut d, &rectangle(*start, *end, *width), GREY);
        }
    }
    let (lo, hi) = reach(round.iter().copied());
    grids(&mut d, base, lo, hi, 1.9);
    let circle = |c: DVec3, r: f64| -> Vec<[f64; 2]> { (0..20).map(|k| std::f64::consts::TAU * k as f64 / 20.0).map(|t| [c.x + r * t.cos(), c.y + r * t.sin()]).collect() };
    let mut sleeves = [vec![lo[0], hi[0]], vec![lo[1], hi[1]]];
    // the anchors by the line they stand on: its way, its place, and where they are along it
    let mut rows: Vec<(usize, f64, Vec<f64>)> = Vec::new();
    let anchors: Vec<&Held> = base.held.iter().filter(|h| !h.sleeve).collect();
    for h in &base.held {
        if h.sleeve {
            let round = circle(h.at, h.size.x / 2.0);
            d.fill(&round, [255; 3]);
            d.round(&round, BLACK, 0.35);
            sleeves[0].push(h.at.x);
            sleeves[1].push(h.at.y);
            let at = [h.at.x + d.paper(3.0), h.at.y + d.paper(2.5)];
            d.line([h.at.x, h.at.y], at, BLACK, 0.13);
            d.write(at, h.name.clone());
        } else {
            let r = d.paper(1.1);
            d.line([h.at.x - r, h.at.y], [h.at.x + r, h.at.y], [214, 0, 0], 0.25);
            d.line([h.at.x, h.at.y - r], [h.at.x, h.at.y + r], [214, 0, 0], 0.25);
            // (on the line where its next one is nearest)
            let next = |i: usize| anchors.iter().filter(|o| (o.at[1 - i] - h.at[1 - i]).abs() < 0.01).map(|o| (o.at[i] - h.at[i]).abs()).filter(|far| *far > 0.01).fold(f64::INFINITY, f64::min);
            let i = usize::from(next(1) < next(0));
            match rows.iter_mut().find(|r| r.0 == i && (r.1 - h.at[1 - i]).abs() < 0.01) {
                Some(r) => r.2.push(h.at[i]),
                None => rows.push((i, h.at[1 - i], vec![h.at[i]])),
            }
        }
    }
    let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    for (i, place, mut stations) in rows {
        // from the edges of the floor; those near an edge outside it, the others beside their wall
        let near = if place - lo[1 - i] < 0.6 { Some(lo[1 - i] - d.paper(11.0)) } else if hi[1 - i] - place < 0.6 { Some(hi[1 - i] + d.paper(11.0)) } else { None };
        stations.extend([lo[i], hi[i]]);
        let line = near.unwrap_or(place + d.paper(7.0));
        let foot = near.map_or(place, |n| n + if n < middle[1 - i] { d.paper(4.0) } else { -d.paper(4.0) });
        d.chain(&sorted(stations), i, line, foot);
    }
    for (i, stations) in sleeves.into_iter().enumerate() {
        if stations.len() > 2 {
            let line = lo[1 - i] - d.paper(18.0);
            d.chain(&sorted(stations), i, line, line + d.paper(4.0));
        }
        let line = lo[1 - i] - d.paper(25.0);
        d.chain(&[lo[i], hi[i]], i, line, line + d.paper(4.0));
    }
    d.tag([middle[0] + 0.9, middle[1] - 1.1], &cast.name, false);
    let say_it = [
        format!("{} {} mm, {}", say("Vloer in het werk gestort", "Floor cast in place"), mm(thick), cast.grade),
        format!("{} {}", say("Bovenkant", "Top"), height(top)),
    ];
    for (k, words) in say_it.into_iter().enumerate() {
        let at = [middle[0] + 0.9, middle[1] - 1.1 - d.paper(6.5 + 4.0 * k as f64)];
        d.text(at, words, TEXT, Align::Center, 0.0, None, false);
    }
    let foot = [lo[0], lo[1] - 1.9 - d.paper(17.0)];
    title(&mut d, foot, say("Begane-grondvloer met instortvoorzieningen", "Ground floor with what is cast in"), PLAN_SCALE, say);
    if let Some(h) = anchors.first() {
        let at = [lo[0], foot[1] - d.paper(5.0)];
        d.write(at, format!("+  {} {}, {} {}", say("anker", "anchor"), h.name, anchors.len(), say("stuks", "pieces")));
    }
    Some(d)
}

/// A net of the floor in plan.
fn nets(base: &Base, top: bool, say: Say) -> Option<Sketch> {
    let (cast, outline, level, thick) = base.slab()?;
    let net = if top { cast.nets?.top? } else { cast.nets?.bottom };
    let mut d = Sketch::new(PLAN_SCALE);
    let round: Vec<[f64; 2]> = outline.iter().map(|p| p.to_array()).collect();
    d.round(&round, BLACK, 0.5);
    let color = if top { TOP } else { BOTTOM };
    let high = |b: &BarLine| b.a.z > level - thick / 2.0;
    let level_bars: Vec<&BarLine> = cast.bars.iter().filter(|b| (b.a.z - b.b.z).abs() < 1e-6 && high(b) == top).collect();
    // (a hairpin's leg is shorter than a bar of the net)
    let long = level_bars.iter().map(|b| b.a.distance(b.b)).fold(0.0, f64::max);
    for b in &level_bars {
        let pin = b.a.distance(b.b) < long.min(1.0);
        d.line([b.a.x, b.a.y], [b.b.x, b.b.y], if pin { TIE } else { color }, if pin { 0.18 } else { 0.13 });
    }
    let (lo, hi) = reach(round.iter().copied());
    let rows = base.schedule(say);
    let what = if top { say("Bovennet", "Top net") } else { say("Ondernet", "Bottom net") };
    let marks: Vec<String> = rows.iter().enumerate().filter(|(_, r)| r.of == cast.name && r.what == what).map(|(k, _)| format!("({})", k + 1)).collect();
    let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let words = format!("{what} Ø{}-{} #  {}", mm(net.diameter), mm(net.spacing), marks.join(" "));
    let (w, h) = (d.wide(&words, 0.0032) / 2.0 + d.paper(2.0), d.paper(3.0));
    let frame = [[middle[0] - w, middle[1] - h], [middle[0] + w, middle[1] - h], [middle[0] + w, middle[1] + h], [middle[0] - w, middle[1] + h]];
    d.fill(&frame, [255; 3]);
    d.text([middle[0], middle[1] - d.paper(1.1)], words, 0.0032, Align::Center, 0.0, Some(color), true);
    if let Some((k, r)) = rows.iter().enumerate().find(|(_, r)| r.of == cast.name && matches!(r.shape, BarShape::Hairpin(..))) {
        let at = [hi[0] + d.paper(4.0), hi[1] + d.paper(3.0)];
        d.line([hi[0] - 0.2, hi[1] - 0.4], at, GREY, 0.13);
        d.write(at, format!("{} Ø{} ({}) {}", r.what, mm(r.diameter), k + 1, say("rondom", "all round")));
    }
    for i in 0..2 {
        let line = lo[1 - i] - d.paper(8.0);
        d.chain(&[lo[i], hi[i]], i, line, lo[1 - i]);
    }
    let foot = [lo[0], lo[1] - d.paper(18.0)];
    title(&mut d, foot, what, PLAN_SCALE, say);
    Some(d)
}

/// A beam from the side with its bars.
fn side(base: &Base, cast: &Cast, times: usize, say: Say) -> Option<Sketch> {
    let (Kind::Beam { start, end, height: tall, .. }, Some(r)) = (&cast.kind, &cast.reinforcement) else { return None };
    let mut d = Sketch::new(BEAM_SCALE);
    let long = start.distance(*end);
    let way = (*end - *start).normalize_or_zero();
    let round = [[0.0, 0.0], [long, 0.0], [long, *tall], [0.0, *tall]];
    d.fill(&round, [242, 242, 242]);
    d.round(&round, BLACK, 0.35);
    let see = |p: DVec3| [(p - *start).dot(way), p.z - start.z + tall / 2.0];
    let mut stirrups = Vec::new();
    for b in &cast.bars {
        let (p, q) = (see(b.a), see(b.b));
        if !b.stirrup {
            d.line(p, q, if p[1] > tall / 2.0 { TOP } else { BOTTOM }, 0.5);
        } else if (p[1] - q[1]).abs() > 0.05 {
            d.line(p, q, ACROSS, 0.25);
            stirrups.push(p[0]);
        }
    }
    // the hairpins that tie it to the floor
    for t in &base.ties {
        let q = (t.a + t.b) / 2.0;
        let s = (q - *start).dot(way);
        if s > 0.0 && s < long && (q - *start - way * s).truncate().length() < 0.1 {
            let (a, b) = (see(t.a), see(t.lines()[0].b));
            d.line([s, a[1]], [s, b[1]], TIE, 0.35);
        }
    }
    let rows = base.schedule(say);
    let one = |what: &'static str| base.mark(&rows, &cast.name, what);
    let (t, b, s) = (say("Langsstaaf boven", "Top bar"), say("Langsstaaf onder", "Bottom bar"), say("Beugel", "Stirrup"));
    let x = long + d.paper(5.0);
    for (y, words, color) in [
        (*tall - r.cover, format!("{}Ø{} ({})", r.top.count, mm(r.top.diameter), one(t)), TOP),
        (tall / 2.0, format!("{} Ø{}-{} ({})", s, mm(r.stirrup), mm(r.spacing), one(s)), ACROSS),
        (r.cover, format!("{}Ø{} ({})", r.bottom.count, mm(r.bottom.diameter), one(b)), BOTTOM),
    ] {
        d.line([long - r.cover, y], [x - d.paper(1.0), y], GREY, 0.13);
        let at = [x, y - d.paper(0.8)];
        d.text(at, words, TEXT, Align::Left, 0.0, Some(color), false);
    }
    if !base.ties.is_empty() {
        let k = rows.len();
        let at = [x, *tall + d.paper(3.0)];
        d.text(at, format!("{} Ø{} ({k})", say("Koppelhaarspeld", "Tie hairpin"), mm(base.ties[0].diameter)), TEXT, Align::Left, 0.0, Some(TIE), false);
    }
    let line = -d.paper(7.0);
    d.chain(&[0.0, long], 0, line, 0.0);
    let line = -d.paper(7.0);
    d.chain(&[0.0, *tall], 1, line, 0.0);
    let foot = [0.0, -d.paper(15.0)];
    let words = if times > 1 { format!("{}  ({times}x)", cast.name) } else { cast.name.clone() };
    title(&mut d, foot, &words, BEAM_SCALE, say);
    Some(d)
}

/// A beam cut across with its bars.
fn cut(base: &Base, cast: &Cast, say: Say) -> Option<Sketch> {
    let (Kind::Beam { width, height: tall, .. }, Some(r)) = (&cast.kind, &cast.reinforcement) else { return None };
    let mut d = Sketch::new(CUT_SCALE);
    let round = [[0.0, 0.0], [*width, 0.0], [*width, *tall], [0.0, *tall]];
    d.fill(&round, [242, 242, 242]);
    d.round(&round, BLACK, 0.35);
    let c = r.cover + r.stirrup / 2.0;
    d.round(&[[c, c], [width - c, c], [width - c, tall - c], [c, tall - c]], ACROSS, 0.6);
    let profile = bim_core::ProfileDef::Rectangle { width: *width, height: *tall }.profile().ok()?;
    for (q, diameter) in r.centres(&profile).ok()? {
        let at = [q.x + width / 2.0, q.y + tall / 2.0];
        let dot: Vec<[f64; 2]> = (0..14).map(|k| std::f64::consts::TAU * k as f64 / 14.0).map(|t| [at[0] + diameter / 2.0 * t.cos(), at[1] + diameter / 2.0 * t.sin()]).collect();
        d.fill(&dot, if q.y > 0.0 { TOP } else { BOTTOM });
    }
    if let Some(t) = base.ties.first() {
        // (it stands over the beam, into the floor)
        let half = t.a.distance(t.b) / 2.0;
        let (Kind::Beam { start, .. }, m) = (&cast.kind, width / 2.0) else { return None };
        let up = t.a.z - (start.z - tall / 2.0);
        let low = up - t.leg - half;
        for (a, b) in [([m - half, up], [m - half, low]), ([m - half, low], [m + half, low]), ([m + half, low], [m + half, up])] {
            d.line(a, b, TIE, 0.5);
        }
    }
    let line = -d.paper(7.0);
    d.chain(&[0.0, *width], 0, line, 0.0);
    d.chain(&[0.0, *tall], 1, line, 0.0);
    let foot = [0.0, -d.paper(15.0)];
    title(&mut d, foot, &cast.name, CUT_SCALE, say);
    let foot = [0.0, -d.paper(19.5)];
    d.write(foot, format!("{} {} mm", say("dekking", "cover"), mm(r.cover)));
    Some(d)
}

/// The bar schedule, every bar with its form.
fn bars(base: &Base, say: Say) -> Sketch {
    let mut d = Sketch::new(1.0);
    let rows = base.schedule(say);
    let heads = [say("Merk", "Mark"), say("Onderdeel", "Part"), say("Omschrijving", "Description"), say("Aantal", "Number"), "Ø", say("Vorm", "Form"), say("Lengte", "Length"), say("Totaal (m)", "Total (m)"), "kg"];
    let widths = [12.0, 27.0, 32.0, 14.0, 9.0, 42.0, 16.0, 19.0, 16.0];
    let right = d.paper(widths.iter().sum());
    d.text([d.paper(1.2), -d.paper(3.8)], say("Buigstaat", "Bar schedule"), 0.003, Align::Left, 0.0, None, true);
    let top = -d.paper(5.6);
    let (head, tall) = (d.paper(4.8), d.paper(9.5));
    d.fill(&[[0.0, top], [right, top], [right, top - head], [0.0, top - head]], [236, 236, 236]);
    let place = |k: usize| widths[..k].iter().sum::<f64>();
    for (k, h) in heads.iter().enumerate() {
        let at = [d.paper(place(k) + 1.2), top - d.paper(3.4)];
        d.text(at, *h, TEXT, Align::Left, 0.0, None, true);
    }
    d.line([0.0, top], [right, top], BLACK, 0.25);
    let mut y = top - head;
    for (k, r) in rows.iter().enumerate() {
        d.line([0.0, y], [right, y], if k == 0 { BLACK } else { GREY }, if k == 0 { 0.25 } else { 0.09 });
        let cells = [(k + 1).to_string(), r.of.clone(), r.what.to_string(), r.count.to_string(), mm(r.diameter).to_string(), String::new(), mm(r.length).to_string(), decimals(&format!("{:.1}", r.metres()), say), decimals(&format!("{:.1}", r.weight()), say)];
        for (c, words) in cells.into_iter().enumerate() {
            let at = [d.paper(place(c) + 1.2), y - d.paper(5.6)];
            d.write(at, words);
        }
        // its form, not to scale, with the sizes of its legs
        let at = |d: &Sketch, x: f64, down: f64| [d.paper(place(5) + x), y - d.paper(down)];
        match r.shape {
            BarShape::Straight => {
                let (a, b) = (at(&d, 6.0, 5.6), at(&d, 36.0, 5.6));
                d.line(a, b, BLACK, 0.5);
                let foot = at(&d, 21.0, 4.6);
                d.text(foot, mm(r.length).to_string(), 0.002, Align::Center, 0.0, None, false);
            }
            BarShape::Stirrup(w, h) => {
                let (a, b) = (at(&d, 14.0, 8.2), at(&d, 24.0, 1.6));
                d.rect(a, b, BLACK, 0.5);
                let p = at(&d, 25.0, 5.6);
                d.text(p, format!("{} x {}", mm(w), mm(h)), 0.002, Align::Left, 0.0, None, false);
            }
            BarShape::Hoop(across) => {
                let round = (0..=24).map(|k| (f64::from(k) * std::f64::consts::TAU / 24.0).sin_cos());
                let round: Vec<_> = round.map(|(sin, cos)| at(&d, 19.0 + 3.3 * cos, 4.9 + 3.3 * sin)).collect();
                for w in round.windows(2) {
                    d.line(w[0], w[1], BLACK, 0.5);
                }
                let p = at(&d, 25.0, 5.6);
                d.text(p, format!("Ø{}", mm(across)), 0.002, Align::Left, 0.0, None, false);
            }
            BarShape::Hairpin(leg, apart) => {
                for (x, z) in [((8.0, 2.6), (28.0, 2.6)), ((8.0, 2.6), (8.0, 7.2)), ((8.0, 7.2), (28.0, 7.2))] {
                    let (a, b) = (at(&d, x.0, x.1), at(&d, z.0, z.1));
                    d.line(a, b, BLACK, 0.5);
                }
                let p = at(&d, 18.0, 5.6);
                d.text(p, mm(leg).to_string(), 0.002, Align::Center, 0.0, None, false);
                let p = at(&d, 7.0, 5.6);
                d.text(p, mm(apart).to_string(), 0.002, Align::Right, 0.0, None, false);
            }
            BarShape::Starter(a, b) => {
                let (p, q, s) = (at(&d, 10.0, 1.8), at(&d, 10.0, 7.6), at(&d, 24.0, 7.6));
                d.line(p, q, BLACK, 0.5);
                d.line(q, s, BLACK, 0.5);
                let p = at(&d, 25.0, 5.6);
                d.text(p, format!("{} / {}", mm(a), mm(b)), 0.002, Align::Left, 0.0, None, false);
            }
        }
        y -= tall;
    }
    d.line([0.0, y], [right, y], BLACK, 0.25);
    for k in 0..=widths.len() {
        let x = d.paper(place(k));
        d.line([x, top], [x, y], BLACK, if k == 0 || k == widths.len() { 0.25 } else { 0.09 });
    }
    // the weight of every diameter
    let mut rows = vec![vec!["Ø".to_string(), say("Totaal (m)", "Total (m)").into(), "kg".into()]];
    rows.extend(by_diameter(base, say).into_iter().map(|(d, m, kg)| vec![d.to_string(), format!("{m:.1}"), format!("{kg:.0}")]));
    rows.push(vec![say("Totaal", "Total").into(), String::new(), format!("{:.0}", base.schedule(say).iter().map(Row::weight).sum::<f64>())]);
    let at = [0.0, y - d.paper(5.0)];
    d.table(at, say("Wapeningsstaal per diameter", "Reinforcing steel by diameter"), &[20.0, 24.0, 20.0], &written(&rows, say));
    d
}

fn by_diameter(base: &Base, say: Say) -> Vec<(i64, f64, f64)> {
    let mut out: std::collections::BTreeMap<i64, (f64, f64)> = Default::default();
    for r in base.schedule(say) {
        let at = out.entry(mm(r.diameter)).or_default();
        *at = (at.0 + r.metres(), at.1 + r.weight());
    }
    out.into_iter().map(|(d, (m, kg))| (d, m, kg)).collect()
}

/// The concrete, its formwork and its steel, and what is cast in.
fn concrete(base: &Base, say: Say) -> Sketch {
    let mut d = Sketch::new(1.0);
    let mut rows = vec![[say("Onderdeel", "Part"), say("Aantal", "Number"), say("Afmeting", "Size"), say("Beton", "Concrete"), "m³", say("Bekisting m²", "Formwork m²"), "kg", "kg/m³"].map(String::from).to_vec()];
    let schedule = base.schedule(say);
    let (mut volume, mut formwork, mut steel) = (0.0, 0.0, 0.0);
    let mut done: Vec<(&str, &str)> = Vec::new();
    for c in &base.casts {
        if done.contains(&(c.name.as_str(), c.grade.as_str())) {
            continue;
        }
        done.push((&c.name, &c.grade));
        let alike: Vec<&Cast> = base.casts.iter().filter(|o| o.name == c.name && o.grade == c.grade).collect();
        let (v, f) = (alike.iter().map(|c| c.volume).sum::<f64>(), alike.iter().map(|c| Base::formwork(c)).sum::<f64>());
        let kg: f64 = schedule.iter().filter(|r| r.of == c.name || r.of.starts_with(&format!("{} (", c.name))).map(Row::weight).sum();
        let size = match &c.kind {
            Kind::Beam { start, end, width, height } => format!("{} x {} x {}", mm(*width), mm(*height), mm(start.distance(*end))),
            Kind::Slab { thickness, .. } => format!("{} {}", say("dik", "thick"), mm(*thickness)),
        };
        let blank = |v: f64, words: String| if v > 0.0 { words } else { "-".into() };
        rows.push(vec![c.name.clone(), alike.len().to_string(), size, c.grade.clone(), format!("{v:.2}"), blank(f, format!("{f:.1}")), blank(kg, format!("{kg:.0}")), blank(kg, format!("{:.0}", kg / v))]);
        (volume, formwork, steel) = (volume + v, formwork + f, steel + kg);
    }
    let ties: f64 = schedule.iter().map(Row::weight).sum::<f64>() - steel;
    if ties > 0.05 {
        rows.push(vec![say("Koppelhaarspelden", "Tie hairpins").into(), base.ties.len().to_string(), String::new(), String::new(), "-".into(), "-".into(), format!("{ties:.0}"), "-".into()]);
    }
    rows.push(vec![say("Totaal", "Total").into(), String::new(), String::new(), String::new(), format!("{volume:.2}"), format!("{formwork:.1}"), format!("{:.0}", steel + ties), String::new()]);
    let y = d.table([0.0, 0.0], say("Betonstaat", "Concrete"), &[32.0, 13.0, 34.0, 18.0, 14.0, 22.0, 14.0, 14.0], &written(&rows, say));
    if !base.held.is_empty() {
        let mut rows = vec![[say("Aantal", "Number"), say("Soort", "Kind"), say("Aanduiding", "Designation"), say("Lengte", "Length")].map(String::from).to_vec()];
        let kind = |h: &Held| if h.sleeve { say("Doorvoer", "Sleeve") } else { say("Instortanker", "Cast-in anchor") };
        rows.extend(counted(base.held.iter().map(|h| (format!("{}|{}", kind(h), h.name), [mm(h.size.z), 0, 0]))).into_iter().map(|((words, [long, ..]), n)| {
            let (kind, name) = words.split_once('|').unwrap_or((&words, ""));
            vec![n.to_string(), kind.into(), name.into(), long.to_string()]
        }));
        let at = [0.0, y - d.paper(5.0)];
        d.table(at, say("Instortvoorzieningen", "Cast-in items"), &[13.0, 32.0, 48.0, 16.0], &rows);
    }
    d
}

fn notes(base: &Base, say: Say) -> Sketch {
    let mut d = Sketch::new(1.0);
    let mut grades: Vec<&str> = base.casts.iter().filter(|c| !c.rows.is_empty()).map(|c| c.grade.as_str()).filter(|g| !g.is_empty()).collect();
    grades.dedup();
    let concrete = format!("{}: {}", say("Betonsterkteklasse", "Concrete class"), grades.first().unwrap_or(&"-"));
    let blinding = base.casts.iter().find(|c| c.rows.is_empty()).and_then(|c| match &c.kind { Kind::Slab { thickness, .. } => Some(format!("{}: {} mm, {}", say("Werkvloer", "Blinding"), mm(*thickness), c.grade)), _ => None });
    let mut covers: Vec<i64> = base.casts.iter().flat_map(|c| c.covers.iter().copied()).map(mm).collect();
    covers.sort();
    covers.dedup();
    let cover = format!("{}: {} mm", say("Dekking (vloer / balken)", "Cover (floor / beams)"), covers.iter().map(i64::to_string).collect::<Vec<_>>().join(" / "));
    let mut rows = vec![say("Alle maten in mm, hoogten ten opzichte van peil.", "All sizes in mm, heights from the ground floor."), concrete.as_str(), say("Betonstaal: B500B", "Reinforcing steel: B500B")];
    rows.extend(blinding.as_deref());
    rows.push(&cover);
    rows.extend([
        say("Fundering op staal op vaste zandgrond: draagkracht controleren.", "Shallow foundation on firm sand: check its bearing capacity."),
        say("Afmetingen en wapening zijn een voorstel: niet berekend.", "Sizes and reinforcement are a proposal: not calculated."),
        say("Koppelwapening in hoeken en T-aansluitingen volgens berekening.", "Bars round corners and T joints by the calculation."),
    ]);
    notes_box(&mut d, say("RENVOOI ONDERBOUW", "SUBSTRUCTURE NOTES"), &rows);
    d
}

/// From a corner and from above: across the drawing, up it, and how deep.
fn from_corner(p: DVec3) -> DVec3 {
    let look = DVec3::new(0.55, 0.62, -0.56).normalize();
    let right = look.cross(DVec3::Z).normalize();
    DVec3::new(p.dot(right), p.dot(right.cross(look)), p.dot(look))
}

/// The bars in space, the concrete round them by its edges.
fn space(base: &Base, say: Say) -> Sketch {
    let mut d = Sketch::new(PLAN_SCALE);
    let see = |p: DVec3| { let q = from_corner(p); [q.x, q.y] };
    for c in base.casts.iter().filter(|c| !c.rows.is_empty()) {
        for (points, faces) in &c.solids {
            for ring in faces.iter().flatten().filter(|r| r.len() <= 8) {
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    if a < b {
                        d.line(see(points[a as usize]), see(points[b as usize]), [150, 150, 150], 0.13);
                    }
                }
            }
        }
        let middle = c.solids.iter().flat_map(|s| s.0.iter()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.z), b.max(p.z)));
        let middle = (middle.0 + middle.1) / 2.0;
        for b in &c.bars {
            let color = if b.stirrup { ACROSS } else if (b.a.z + b.b.z) / 2.0 > middle { TOP } else { BOTTOM };
            d.line(see(b.a), see(b.b), color, if b.diameter > 0.013 { 0.25 } else { 0.13 });
        }
    }
    for b in base.ties.iter().flat_map(Tie::lines) {
        d.line(see(b.a), see(b.b), TIE, 0.18);
    }
    let (lo, _) = reach(d.lines.iter().flat_map(|l| l.0));
    let foot = [lo[0], lo[1] - d.paper(8.0)];
    title(&mut d, foot, say("Wapening in 3D", "Reinforcement in 3D"), PLAN_SCALE, say);
    let mut x = foot[0];
    for (words, color) in [(say("onder", "bottom"), BOTTOM), (say("boven", "top"), TOP), (say("beugels", "stirrups"), ACROSS), (say("koppelhaarspelden", "tie hairpins"), TIE)] {
        let y = foot[1] - d.paper(5.0);
        d.line([x, y + d.paper(0.8)], [x + d.paper(6.0), y + d.paper(0.8)], color, 0.5);
        d.write([x + d.paper(7.5), y], words);
        x += d.paper(12.0) + d.wide(words, TEXT);
    }
    d
}

/// The concrete in space, the floor lifted off the beams.
fn blocks(base: &Base, say: Say) -> Sketch {
    let mut d = Sketch::new(PLAN_SCALE);
    let look = DVec3::new(0.55, 0.62, -0.56).normalize();
    // the pieces from low to high, each with its faces that look this way
    let mut pieces: Vec<(f64, &Cast)> = base.casts.iter().map(|c| (match &c.kind {
        Kind::Slab { .. } if !c.rows.is_empty() => 2.2,
        Kind::Slab { .. } => -0.8,
        _ => 0.0,
    }, c)).collect();
    let far = |c: &Cast| { let all: Vec<f64> = c.solids.iter().flat_map(|s| s.0.iter()).map(|p| from_corner(*p).z).collect(); all.iter().sum::<f64>() / all.len().max(1) as f64 };
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0).then(far(b.1).total_cmp(&far(a.1))));
    let mut tags = Vec::new();
    for (lift, c) in pieces {
        let see = |p: DVec3| { let q = from_corner(p + DVec3::Z * lift); [q.x, q.y] };
        for (points, faces) in &c.solids {
            for rings in faces {
                let Some(ring) = rings.first() else { continue };
                let corners: Vec<DVec3> = ring.iter().map(|i| points[*i as usize]).collect();
                let normal = (0..corners.len()).fold(DVec3::ZERO, |n, i| n + corners[i].cross(corners[(i + 1) % corners.len()])).normalize_or_zero();
                if normal.dot(look) > -1e-6 {
                    continue;
                }
                let light = 150.0 + 85.0 * normal.dot(DVec3::new(-0.35, -0.2, 0.9).normalize()).max(0.0);
                let round: Vec<[f64; 2]> = corners.iter().map(|p| see(*p)).collect();
                d.fill(&round, [light as u8; 3]);
                // (what lies behind a piece is under its fill; lines would show through it)
                if lift > 0.0 || lift < 0.0 || normal.z.abs() > 0.5 || c.reinforcement.is_some() {
                    for hole in rings {
                        d.round(&hole.iter().map(|i| see(points[*i as usize])).collect::<Vec<_>>(), [90, 90, 90], 0.13);
                    }
                }
            }
        }
        if !c.rows.is_empty() || c.reinforcement.is_some() {
            let all: Vec<DVec3> = c.solids.iter().flat_map(|s| s.0.iter().copied()).collect();
            let middle = all.iter().copied().sum::<DVec3>() / all.len().max(1) as f64;
            tags.push((see(middle), c.name.clone()));
        }
    }
    for (at, name) in tags {
        d.tag(at, &name, false);
    }
    let (lo, _) = reach(d.lines.iter().flat_map(|l| l.0));
    let foot = [lo[0], lo[1] - d.paper(8.0)];
    title(&mut d, foot, say("Beton in 3D, vloer opgetild", "Concrete in 3D, floor lifted"), PLAN_SCALE, say);
    d
}

/// The quantities of the whole building as tables on paper.
pub fn totals(base: Option<&Base>, all: &[Framed], say: Say, named: &dyn Fn(&str) -> String) -> Marks {
    let mut d = Sketch::new(1.0);
    let mut y = 0.0;
    for (name, rows) in total_rows(base, all, say, named) {
        y = d.table([0.0, y], &name, &[66.0, 24.0, 18.0, 74.0], &written(&rows, say)) - d.paper(6.0);
    }
    d.done()
}

/// The quantities of the whole building: its concrete with its steel, and its timber; each a
/// table by its name, its first row the heads.
pub fn total_rows(base: Option<&Base>, all: &[Framed], say: Say, named: &dyn Fn(&str) -> String) -> Vec<(String, Vec<Vec<String>>)> {
    let mut tables = Vec::new();
    let head = || vec![say("Omschrijving", "Description").to_string(), say("Hoeveelheid", "Quantity").to_string(), say("Eenheid", "Unit").to_string(), say("Toelichting", "Remark").to_string()];
    let row = |what: String, much: String, unit: &str, more: String| vec![what, much, unit.to_string(), more];
    if let Some(base) = base {
        let mut rows = vec![head()];
        let mut grades: std::collections::BTreeMap<(bool, String), f64> = Default::default();
        base.casts.iter().for_each(|c| *grades.entry((c.rows.is_empty(), c.grade.clone())).or_default() += c.volume);
        for ((plain, grade), v) in grades {
            rows.push(row(format!("{} {grade}", if plain { say("Werkvloer", "Blinding") } else { say("Gewapend beton", "Reinforced concrete") }), format!("{v:.2}"), "m³", say("netto, uit het model", "net, from the model").into()));
        }
        rows.push(row(say("Bekisting", "Formwork").into(), format!("{:.1}", base.casts.iter().map(Base::formwork).sum::<f64>()), "m²", say("zijkanten balken en vloerrand", "sides of the beams and floor edge").into()));
        for (diameter, metres, kg) in by_diameter(base, say) {
            rows.push(row(format!("{} Ø{diameter}", say("Betonstaal B500B", "Reinforcing steel B500B")), format!("{kg:.0}"), "kg", format!("{metres:.0} m, {}", say("zonder overlap en snijverlies", "without laps and waste"))));
        }
        for ((name, _), n) in counted(base.held.iter().map(|h| (format!("{} {}", if h.sleeve { say("Doorvoer", "Sleeve") } else { say("Instortanker", "Cast-in anchor") }, h.name), [0; 3]))) {
            rows.push(row(name, n.to_string(), say("st", "pcs"), String::new()));
        }
        tables.push((say("Onderbouw", "Substructure").to_string(), rows));
    }
    let mut rows = vec![head()];
    for (word, pick) in [(say("Wandelementen", "Wall elements"), 0), (say("Vloervelden", "Floor fields"), 1), (say("Dakvlakken", "Roof planes"), 2)] {
        let of = all.iter().filter(|f| pick == if f.stands() { 0 } else if f.axes[1].z > 0.1 { 2 } else { 1 });
        let (n, area) = of.fold((0, 0.0), |(n, area), f| (n + f.units.len(), area + (f.units[f.units.len() - 1].1 - f.units[0].0) * f.height));
        if n > 0 {
            rows.push(row(word.into(), n.to_string(), say("st", "pcs"), format!("{area:.1} m² {}", say("bruto, omsloten rechthoek", "gross, bounding rectangle"))));
        }
    }
    let mut timber: std::collections::BTreeMap<(String, i64, i64), (usize, f64)> = Default::default();
    let mut boards: std::collections::BTreeMap<(String, i64), (usize, f64)> = Default::default();
    for p in all.iter().flat_map(|f| f.parts.iter()) {
        if p.member {
            let at = timber.entry((named(&p.material), mm(p.size[0]), mm(p.size[1]))).or_default();
            *at = (at.0 + 1, at.1 + p.size[2]);
        } else if p.drawn_as() == Material::Board {
            let at = boards.entry((named(&p.material), mm(p.size[0]))).or_default();
            *at = (at.0 + 1, at.1 + p.size[1] * p.size[2]);
        }
    }
    let mut volume = 0.0;
    for ((m, b, h), (n, metres)) in timber {
        let v = metres * b as f64 * h as f64 / 1e6;
        volume += v;
        rows.push(row(format!("{m} {b} x {h}"), format!("{metres:.1}"), "m", format!("{n} {}, {v:.2} m³", say("stuks", "pieces"))));
    }
    rows.push(row(say("Hout totaal", "Timber in all").into(), format!("{volume:.2}"), "m³", say("zonder zaagverlies", "without waste").into()));
    for ((m, t), (n, area)) in boards {
        rows.push(row(format!("{m} {t} mm"), format!("{area:.1}"), "m²", format!("{n} {}, {}", say("platen", "boards"), say("bruto", "gross"))));
    }
    tables.push((say("Bovenbouw HSB", "Timber superstructure").to_string(), rows));
    tables
}

/// The front page of the book: what it is, and its parts with the sheets they start at.
pub fn cover(project: &str, sheets: &[[String; 4]], say: Say) -> Marks {
    let mut d = Sketch::new(1.0);
    d.text([0.0, 0.0], project, 0.011, Align::Left, 0.0, None, true);
    d.text([0.0, -d.paper(12.0)], say("Constructietekeningen en hoeveelheden", "Structural drawings and quantities"), 0.006, Align::Left, 0.0, Some(GREY), false);
    let mut y = -d.paper(26.0);
    d.line([0.0, y + d.paper(6.0)], [d.paper(180.0), y + d.paper(6.0)], BLACK, 0.5);
    let number = |s: &[String; 4], head: &str| s[0].starts_with(head);
    for (words, heads) in [
        (say("Onderbouw: fundering, vloer, wapening, details, staten", "Substructure: foundation, floor, reinforcement, details, schedules"), &["OB-"][..]),
        (say("Bovenbouw: gevels, fragmenten, 3D, details, plattegronden", "Superstructure: elevations, fragments, 3D, details, plans"), &["HSB-"][..]),
        (say("Hoeveelhedenstaat boven- en onderbouw", "Quantities of the whole building"), &["HV-"][..]),
        (say("Elementtekeningen", "Element drawings"), &[""][..]),
    ] {
        let of: Vec<&[String; 4]> = sheets.iter().filter(|s| if heads[0].is_empty() { !["OB-", "HSB-", "HV-", "0"].iter().any(|h| number(s, h)) } else { number(s, heads[0]) }).collect();
        let (Some(first), Some(last)) = (of.first(), of.last()) else { continue };
        d.text([0.0, y], words, 0.0042, Align::Left, 0.0, None, false);
        let range = if of.len() > 1 { format!("{} t/m {}", first[0], last[0]) } else { first[0].clone() };
        d.text([d.paper(180.0), y], range, 0.0042, Align::Right, 0.0, None, true);
        y -= d.paper(8.0);
    }
    d.done()
}
