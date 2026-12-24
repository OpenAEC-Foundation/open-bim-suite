//! What framed systems say on the live views of the model in the office's layout: on floor plans,
//! elevations, façade fragments, sections, details and views in space the marks of the prefab
//! units in red boxes, the seams between them, what is cut in its colour, and the places of the
//! details; on a detail also its dimensions and what every part is.
//!
//! A view asks for it in its presentation, under `workshop` ([`Asked`]). It is made again from the
//! model with every change, so nothing of it is drawn by hand.

use super::element_drawing::Marks;
use super::workshop::{hull, mm, slice, Framed, Material, Rgb, Say, Sketch, BLACK, GREY, TEXT};
use crate::document::{Align, PlanView, SectionKind, SectionView};
use bim_core::{Model, Shape};
use glam::DVec3;
use serde_json::Value;

/// The colour of an element on an elevation.
const PEACH: Rgb = [252, 235, 214];
/// How far round a detail its dimensions and texts reach (metres on paper): left, under, right
/// and over it.
pub const DETAIL_ROOM: [f64; 4] = [0.024, 0.022, 0.062, 0.006];

/// How a view looks at the model: the point of its origin, its directions to the right and up,
/// and into the depth.
#[derive(Debug, Clone, Copy)]
pub struct Lens {
    pub origin: DVec3,
    pub axes: [DVec3; 3],
    pub kind: Look,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plan,
    Section,
    Elevation,
    Space,
}

impl Lens {
    pub fn section(s: &SectionView) -> Self {
        let [o, u, v] = s.frame().map(DVec3::from);
        let kind = match s.kind {
            SectionKind::Isometric => Look::Space,
            SectionKind::Elevation => Look::Elevation,
            _ => Look::Section,
        };
        Self { origin: o, axes: [u, v, DVec3::from(s.looks())], kind }
    }

    /// Of a floor plan that cuts at height `cut` of the project.
    pub fn plan(cut: f64) -> Self {
        Self { origin: DVec3::Z * cut, axes: [DVec3::X, DVec3::Y, -DVec3::Z], kind: Look::Plan }
    }

    /// Where a point of the project is on the drawing, and how deep.
    pub fn see(&self, p: DVec3) -> DVec3 {
        let q = p - self.origin;
        DVec3::new(q.dot(self.axes[0]), q.dot(self.axes[1]), q.dot(self.axes[2]))
    }
}

/// What a view asks for: the marks of the units, and that it is a detail and by which code.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    pub code: Option<String>,
    /// Without the marks: the building alone.
    pub bare: bool,
}

impl Asked {
    pub fn read(presentation: &Value) -> Option<Self> {
        let asked = presentation.get("workshop").filter(|v| v.is_object())?;
        Some(Self { code: asked["code"].as_str().map(String::from), bare: asked["bare"] == true })
    }
}

/// A detail of the project: its code, how it looks and what it shows.
#[derive(Debug, Clone)]
pub struct Callout {
    pub code: String,
    pub lens: Lens,
    pub crop: ([f64; 2], [f64; 2]),
}

impl Callout {
    /// The detail section `s` is, when it is one.
    pub fn of_section(s: &SectionView) -> Option<Self> {
        Some(Self { code: Asked::read(&s.presentation)?.code?, lens: Lens::section(s), crop: s.crop? })
    }

    pub fn of_plan(p: &PlanView, cut: f64) -> Option<Self> {
        Some(Self { code: Asked::read(&p.presentation)?.code?, lens: Lens::plan(cut), crop: p.crop? })
    }
}

/// A slab, a wall, a concrete beam or another plain element: its solids in the project, and the
/// bars in it.
pub struct Plain {
    /// What it is called where a detail names it.
    pub words: String,
    bars: Vec<bim_core::reinforcement::BarLine>,
    solids: Vec<(Vec<DVec3>, Vec<Vec<Vec<u32>>>)>,
}

impl Plain {
    /// The plain elements of a model that stand in its sections beside the framed systems.
    pub fn all(model: &Model) -> Vec<Self> {
        model.iter().filter_map(|e| {
            let words = match (&e.shape, &e.reinforcement) {
                (Shape::Planar(p), _) => format!("{} {} mm", e.name, mm(p.total_thickness())),
                (Shape::Linear(l), Some(_)) => match &l.profile {
                    bim_core::ProfileDef::Rectangle { width, height } | bim_core::ProfileDef::Catalogue { shape: bim_library::ProfileShape::Rectangle { width, depth: height }, .. } => format!("{} {} x {}", e.name, mm(*width), mm(*height)),
                    bim_core::ProfileDef::Catalogue { designation, .. } => format!("{} {designation}", e.name),
                    _ => e.name.clone(),
                },
                _ => return None,
            };
            let more = e.nets.map(|n| format!(", # Ø{}-{}", mm(n.bottom.diameter), mm(n.bottom.spacing))).or(e.reinforcement.map(|r| format!(", {}+{}Ø{}, Ø{}-{}", r.top.count, r.bottom.count, mm(r.bottom.diameter), mm(r.stirrup), mm(r.spacing)))).unwrap_or_default();
            let bars = match (e.shape_in_project(&model.grid), &e.reinforcement, e.plate_bars()) {
                (Shape::Linear(l), Some(r), _) => r.lines(&l, &e.extras, &model.tongues(e.id)).unwrap_or_default(),
                (Shape::Planar(p), _, Some(n)) => n.lines(&p, &model.openings_of(e.id)).unwrap_or_default(),
                _ => Vec::new(),
            };
            let solids = model.evaluate(e.id).ok()?.into_iter().filter(|part| part.class != bim_core::reinforcement::BAR_CLASS).map(|part| {
                let tile = model.grid.offset(part.tile, bim_core::TileKey::default());
                (part.solid.positions.iter().map(|q| *q + tile).collect(), part.solid.faces.iter().map(|f| f.rings.clone()).collect())
            }).collect();
            Some(Self { words: words + &more, bars, solids })
        }).collect()
    }
}

type Box2 = ([f64; 2], [f64; 2]);

fn bounds(points: impl Iterator<Item = [f64; 2]>) -> Box2 {
    points.fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
}

fn holds(b: &Box2, p: [f64; 2]) -> bool {
    (0..2).all(|i| p[i] >= b.0[i] && p[i] <= b.1[i])
}

fn meet(a: &Box2, b: &Box2) -> bool {
    (0..2).all(|i| a.0[i] < b.1[i] && b.0[i] < a.1[i])
}

/// A part cut by a view: its outline and what it is.
struct Cut {
    round: Vec<[f64; 2]>,
    at: Box2,
    what: Material,
    across: bool,
    words: String,
    /// Its section as it is cut, for a member cut across.
    size: Option<String>,
}

/// What the framed systems say on a view at 1 : `scale` that shows `crop` (all, when none).
#[allow(clippy::too_many_arguments)]
pub fn annotate(all: &[Framed], plain: &[Plain], ties: &[super::substructure::Tie], lens: &Lens, scale: f64, crop: Option<Box2>, asked: &Asked, details: &[Callout], say: Say, named: &dyn Fn(&str) -> String) -> Marks {
    let mut d = Sketch::new(scale);
    let all_of = ([f64::NEG_INFINITY; 2], [f64::INFINITY; 2]);
    let shown = crop.unwrap_or(all_of);
    let detail = asked.code.is_some();
    if asked.bare {
        // (its lines are those of the live view)
    } else if matches!(lens.kind, Look::Elevation | Look::Space) {
        faces(&mut d, all, lens, &shown);
    } else {
        let cuts = cut_parts(all, plain, lens, &shown, named);
        for c in &cuts {
            // (a detail ends at its crop: its dimensions stand outside it)
            let round = if detail { clipped(&c.round, &shown) } else { c.round.clone() };
            d.cut(&round, c.what, c.across, scale <= 20.0, detail.then_some(&shown));
        }
        if scale <= 20.0 {
            steel(&mut d, plain, ties, lens, &shown);
        }
        if detail {
            measure(&mut d, &cuts, &shown, say);
        } else {
            cut_marks(&mut d, all, lens, &shown);
        }
    }
    if !detail && lens.kind != Look::Space {
        for c in details {
            // on a view that looks the same way from the same place
            let same = c.lens.axes[2].dot(lens.axes[2]) > 0.999 && lens.see(c.lens.origin).z.abs() < 0.02;
            if same {
                callout(&mut d, c, lens, &shown);
            }
        }
    }
    let mut made = d.done();
    if let Some((lo, hi)) = crop {
        (made.lo, made.hi) = (lo, hi);
    }
    made
}

/// What of a shape lies within a box.
fn clipped(round: &[[f64; 2]], within: &Box2) -> Vec<[f64; 2]> {
    let mut out = round.to_vec();
    for i in 0..2 {
        for (edge, way) in [(within.0[i], 1.0), (within.1[i], -1.0)] {
            let from = std::mem::take(&mut out);
            for k in 0..from.len() {
                let (a, b) = (from[k], from[(k + 1) % from.len()]);
                let (da, db) = ((a[i] - edge) * way, (b[i] - edge) * way);
                if da >= 0.0 {
                    out.push(a);
                }
                if (da < 0.0) != (db < 0.0) {
                    let t = da / (da - db);
                    let mut p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    p[i] = edge;
                    out.push(p);
                }
            }
        }
    }
    out
}

/// The bars in the concrete a view cuts: a dot where one goes through it, a line where one runs
/// along it.
fn steel(d: &mut Sketch, plain: &[Plain], ties: &[super::substructure::Tie], lens: &Lens, shown: &Box2) {
    const STEEL: Rgb = [170, 30, 0];
    let own = plain.iter().flat_map(|p| p.bars.iter().copied()).map(|b| (b, 0.11));
    for (b, near) in own.chain(ties.iter().flat_map(|t| t.lines()).map(|b| (b, 0.16))) {
        let (p, q) = (lens.see(b.a), lens.see(b.b));
        if p.z * q.z < 0.0 && (p.z - q.z).abs() > 0.02 {
            let at = p + (q - p) * (p.z / (p.z - q.z));
            if holds(shown, [at.x, at.y]) {
                let r = (b.diameter / 2.0).max(d.paper(0.35));
                let round: Vec<[f64; 2]> = (0..12).map(|k| std::f64::consts::TAU * k as f64 / 12.0).map(|t| [at.x + r * t.cos(), at.y + r * t.sin()]).collect();
                d.fill(&round, STEEL);
                d.round(&round, STEEL, 0.13);
            }
        } else if p.z.abs() < near && q.z.abs() < near {
            if let Some((a, b)) = crate::drawing2d::crop_segment([p.x, p.y], [q.x, q.y], Some(*shown)) {
                d.line(a, b, STEEL, 0.35);
            }
        }
    }
}

/// The marks and the seams of the units an elevation or a view in space looks at.
fn faces(d: &mut Sketch, all: &[Framed], lens: &Lens, shown: &Box2) {
    struct Unit {
        mark: String,
        round: Vec<[f64; 2]>,
        at: Box2,
        near: f64,
        towards: bool,
        /// The openings in it.
        holes: Vec<Vec<[f64; 2]>>,
    }
    let mut units: Vec<Unit> = Vec::new();
    for f in all {
        for k in 0..f.units.len() {
            let points: Vec<DVec3> = f.unit(k).flat_map(|p| p.points.iter()).map(|q| lens.see(f.place(*q))).collect();
            if points.is_empty() {
                continue;
            }
            let round = hull(&points.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>());
            let near = points.iter().map(|q| q.z).fold(f64::INFINITY, f64::min);
            let (from, to) = f.units[k];
            let holes = f.openings.iter().filter(|o| o.along + o.width > from && o.along < to).map(|o| {
                [(o.along, o.sill), (o.along + o.width, o.sill), (o.along + o.width, o.sill + o.height), (o.along, o.sill + o.height)].map(|(x, y)| { let q = lens.see(f.place(DVec3::new(x.clamp(from, to), y, 0.0))); [q.x, q.y] }).to_vec()
            }).collect();
            units.push(Unit { holes, mark: f.mark(k), at: bounds(round.iter().copied()), round, near, towards: f.axes[2].dot(lens.axes[2]) < -0.25 });
        }
    }
    let middle = |u: &Unit| [(u.at.0[0] + u.at.1[0]) / 2.0, (u.at.0[1] + u.at.1[1]) / 2.0];
    // those behind another unit are not seen; the farthest are drawn first
    let mut seen: Vec<&Unit> = units.iter().filter(|u| u.towards && holds(shown, middle(u)) && !units.iter().any(|o| o.towards && o.near < u.near - 0.4 && holds(&o.at, middle(u)))).collect();
    seen.sort_by(|a, b| b.near.total_cmp(&a.near));
    for u in &seen {
        if lens.kind == Look::Elevation {
            d.fill(&u.round, PEACH);
            d.round(&u.round, BLACK, 0.5);
            for h in &u.holes {
                d.fill(h, [255; 3]);
                d.round(h, BLACK, 0.25);
            }
        }
    }
    for u in &seen {
        // clear of its openings: over or under the one in its middle
        let mut at = middle(u);
        if let Some((lo, hi)) = u.holes.iter().map(|h| bounds(h.iter().copied())).find(|h| holds(h, at)) {
            at[1] = if lo[1] - u.at.0[1] > d.paper(6.0) { (lo[1] + u.at.0[1]) / 2.0 } else { (hi[1] + u.at.1[1]) / 2.0 };
        }
        d.tag(at, &u.mark, false);
    }
}

fn cut_parts(all: &[Framed], plain: &[Plain], lens: &Lens, shown: &Box2, named: &dyn Fn(&str) -> String) -> Vec<Cut> {
    let mut cuts = Vec::new();
    let mut keep = |round: Vec<[f64; 2]>, what: Material, across: bool, words: String, size: Option<String>| {
        let at = bounds(round.iter().copied());
        if meet(&at, shown) {
            cuts.push(Cut { round, at, what, across, words, size });
        }
    };
    for e in plain {
        for (points, faces) in &e.solids {
            for round in slice(points, faces, &|q| lens.see(q)) {
                keep(round, Material::Concrete, false, e.words.clone(), None);
            }
        }
    }
    for f in all {
        let map = |q: DVec3| lens.see(f.place(q));
        for p in &f.parts {
            let runs = f.axes[0] * p.along.x + f.axes[1] * p.along.y;
            let across = runs.dot(lens.axes[2]).abs() > 0.5;
            let [a, b, _] = p.size.map(mm);
            let words = if p.member { format!("{} {a} x {b}", named(&p.material)) } else { format!("{} {a} mm", named(&p.material)) };
            for round in p.slice(&map) {
                keep(round, p.drawn_as(), across && p.member, words.clone(), (p.member && across).then(|| format!("{a} x {b}")));
            }
        }
    }
    // the plain ones under the framed, the soft under the hard
    cuts.sort_by_key(|c| match c.what { Material::Concrete => 0, Material::Wool => 1, Material::Board => 2, Material::Timber => 3 });
    cuts
}

/// The marks of the units a floor plan or a section cuts, and on a plan the seams between them
/// and the marks of the floors it looks down on.
fn cut_marks(d: &mut Sketch, all: &[Framed], lens: &Lens, shown: &Box2) {
    for f in all {
        for k in 0..f.units.len() {
            let (lo, hi) = f.spread(k);
            let corner = |x: f64, y: f64, z: f64| lens.see(f.place(DVec3::new(x, y, z)));
            let depths = [lo.x, hi.x].into_iter().flat_map(|x| [lo.y, hi.y].map(|y| corner(x, y, (lo.z + hi.z) / 2.0).z));
            let (near, far) = depths.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), z| (a.min(z), b.max(z)));
            let cut = near < 0.0 && far > 0.0;
            let middle = corner((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, hi.z);
            match (lens.kind, f.stands()) {
                (Look::Plan, true) if cut => {
                    let out = DVec3::new(f.axes[2].dot(lens.axes[0]), f.axes[2].dot(lens.axes[1]), 0.0);
                    let up = out.x.abs() > out.y.abs();
                    let at = middle + out * d.paper(5.0);
                    if holds(shown, [at.x, at.y]) {
                        d.tag([at.x, at.y], &f.mark(k), up);
                    }
                    if k > 0 {
                        let over = d.paper(1.5);
                        let (a, b) = (corner(f.units[k].0, 0.0, lo.z - over), corner(f.units[k].0, 0.0, hi.z + over));
                        d.line([a.x, a.y], [b.x, b.y], BLACK, 0.5);
                    }
                }
                (Look::Plan, false) if near >= 0.0 && far < 1.6 && f.axes[2].z > 0.999 => {
                    let at = [middle.x, middle.y];
                    if holds(shown, at) {
                        d.tag(at, &f.mark(k), false);
                    }
                }
                (Look::Section, stands) if cut => {
                    // beside a wall, over a floor or a roof
                    let slab = f.unit(k).flat_map(|p| p.slice(&|q| lens.see(f.place(q)))).flatten();
                    let at = bounds(slab);
                    if !at.0[0].is_finite() || !meet(&at, shown) {
                        continue;
                    }
                    let at: Box2 = (std::array::from_fn(|i| at.0[i].max(shown.0[i])), std::array::from_fn::<f64, 2, _>(|i| at.1[i].min(shown.1[i])));
                    // (a wall the section runs along is not marked as one it cuts)
                    if stands && at.1[0] - at.0[0] < 0.6 {
                        let p = [at.1[0] + d.paper(4.5), at.0[1] + (at.1[1] - at.0[1]) * 0.62];
                        if holds(shown, p) {
                            d.tag(p, &f.mark(k), true);
                        }
                    } else if !stands {
                        let steep = f.axes[1].z > 0.1;
                        let p = [(at.0[0] + at.1[0]) / 2.0 - if steep { d.paper(9.0) } else { 0.0 }, if steep { (at.0[1] + at.1[1]) / 2.0 + d.paper(9.0) } else { at.1[1] + d.paper(4.5) }];
                        if holds(shown, p) {
                            d.tag(p, &f.mark(k), false);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// A detail's place: a rectangle with round corners and its code.
fn callout(d: &mut Sketch, c: &Callout, lens: &Lens, shown: &Box2) {
    let of = |x: f64, y: f64| { let q = lens.see(c.lens.origin + c.lens.axes[0] * x + c.lens.axes[1] * y); [q.x, q.y] };
    let (lo, hi) = bounds([of(c.crop.0[0], c.crop.0[1]), of(c.crop.1[0], c.crop.1[1])].into_iter());
    if !holds(shown, [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]) {
        return;
    }
    let r = ((hi[0] - lo[0]).min(hi[1] - lo[1]) * 0.2).min(d.paper(3.0));
    let mut round = Vec::new();
    for (k, at) in [[hi[0] - r, hi[1] - r], [lo[0] + r, hi[1] - r], [lo[0] + r, lo[1] + r], [hi[0] - r, lo[1] + r]].into_iter().enumerate() {
        round.extend((0..=5).map(|i| (k as f64 + i as f64 / 5.0) * std::f64::consts::FRAC_PI_2).map(|t| [at[0] + r * t.cos(), at[1] + r * t.sin()]));
    }
    d.round(&round, BLACK, 0.25);
    let wide = d.wide(&c.code, 0.003) + d.paper(1.0);
    let foot = [hi[0], hi[1] + d.paper(1.0)];
    d.line([hi[0] - r, hi[1]], foot, BLACK, 0.18);
    d.line(foot, [foot[0] + wide, foot[1]], BLACK, 0.18);
    d.text([foot[0] + d.paper(0.5), foot[1] + d.paper(0.6)], c.code.clone(), 0.003, Align::Left, 0.0, None, true);
}

/// The dimensions of a detail and what its parts are: under it and to its left the edges of what
/// is cut in it, to its right a line for every kind of part.
fn measure(d: &mut Sketch, cuts: &[Cut], shown: &Box2, say: Say) {
    let (lo, hi) = *shown;
    let hair = 2e-3;
    let inside = |v: f64, i: usize| v > lo[i] + hair && v < hi[i] - hair;
    // (each way the parts that are narrow that way: a stud's width, not where a board ends)
    let stations = |i: usize| {
        let mut at: Vec<f64> = cuts.iter().filter(|c| c.what != Material::Wool).filter(|c| {
            let size = [c.at.1[0] - c.at.0[0], c.at.1[1] - c.at.0[1]];
            c.across || size[i] < size[1 - i]
        }).flat_map(|c| [c.at.0[i], c.at.1[i]]).filter(|v| inside(*v, i)).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 2e-3);
        at
    };
    for (i, foot) in [(0, lo[1]), (1, lo[0])] {
        let at = stations(i);
        if at.len() < 2 {
            continue;
        }
        let line = foot - d.paper(8.0);
        d.chain(&at, i, line, foot);
        if at.len() > 2 {
            let line = foot - d.paper(16.0);
            d.chain(&[at[0], at[at.len() - 1]], i, line, foot - d.paper(11.0));
        }
    }
    for c in cuts {
        let Some(size) = &c.size else { continue };
        let (w, h) = (c.at.1[0] - c.at.0[0], c.at.1[1] - c.at.0[1]);
        let middle = [(c.at.0[0] + c.at.1[0]) / 2.0, (c.at.0[1] + c.at.1[1]) / 2.0];
        if !holds(shown, middle) || w.max(h) < d.wide(size, TEXT) {
            continue;
        }
        let down = d.paper(TEXT * 1000.0 * 0.36);
        // (white behind it, clear of the cross)
        let (x, y) = (d.wide(size, TEXT) / 2.0 + d.paper(0.5), d.paper(1.5));
        let (x, y) = if h > w { (y, x) } else { (x, y) };
        d.fill(&[[middle[0] - x, middle[1] - y], [middle[0] + x, middle[1] - y], [middle[0] + x, middle[1] + y], [middle[0] - x, middle[1] + y]], super::workshop::TIMBER);
        if h > w {
            d.text([middle[0] + down, middle[1]], size.clone(), TEXT, Align::Center, std::f64::consts::FRAC_PI_2, None, false);
        } else {
            d.text([middle[0], middle[1] - down], size.clone(), TEXT, Align::Center, 0.0, None, false);
        }
    }
    // one line for every kind of part, from the piece of it that is best seen
    let mut kinds: Vec<(&str, [f64; 2], f64)> = Vec::new();
    for c in cuts {
        let part = (std::array::from_fn::<f64, 2, _>(|i| c.at.0[i].max(lo[i])), std::array::from_fn::<f64, 2, _>(|i| c.at.1[i].min(hi[i])));
        let size = (part.1[0] - part.0[0]) * (part.1[1] - part.0[1]);
        // (a part that runs on a slope: a corner of the middle of its outline, not of its box)
        let sloping = c.round.len() != 4 || (0..4).any(|i| { let (a, b) = (c.round[i], c.round[(i + 1) % 4]); (a[0] - b[0]).abs() > 1e-3 && (a[1] - b[1]).abs() > 1e-3 });
        let at = if sloping {
            let inside: Vec<[f64; 2]> = grid_in(&c.round, &part);
            let Some(best) = inside.into_iter().max_by(|a, b| a[0].total_cmp(&b[0])) else { continue };
            best
        } else {
            [part.0[0] + (part.1[0] - part.0[0]) * 0.75, part.0[1] + (part.1[1] - part.0[1]) * if part.1[1] - part.0[1] > part.1[0] - part.0[0] { 0.8 } else { 0.5 }]
        };
        match kinds.iter_mut().find(|k| k.0 == c.words) {
            Some(k) if k.2 < size => (k.1, k.2) = (at, size),
            Some(_) => {}
            None => kinds.push((&c.words, at, size)),
        }
    }
    kinds.sort_by(|a, b| b.1[1].total_cmp(&a.1[1]));
    let mut rows: Vec<(String, Option<[f64; 2]>)> = kinds.into_iter().map(|(w, at, _)| (w.to_string(), Some(at))).collect();
    rows.push((say("Bevestiging volgens berekening", "Fixings by the calculation").to_string(), None));
    let (step, x) = (d.paper(5.0), hi[0] + d.paper(6.0));
    let mut y = hi[1] - d.paper(4.0);
    for (words, at) in rows {
        if let Some(at) = at {
            y = y.min(at[1].max(lo[1] + step));
            let bend = [hi[0] + d.paper(2.0), y];
            d.line(at, bend, GREY, 0.13);
            d.line(bend, [x - d.paper(0.8), y], GREY, 0.13);
            let r = d.paper(0.4);
            d.fill(&[[at[0] - r, at[1]], [at[0], at[1] - r], [at[0] + r, at[1]], [at[0], at[1] + r]], BLACK);
        }
        let foot = y - d.paper(0.8);
        d.write([x, foot], words);
        y -= step;
    }
}

/// Points of a raster that lie in a shape and in a box.
fn grid_in(round: &[[f64; 2]], within: &Box2) -> Vec<[f64; 2]> {
    let n = 14;
    let mut out = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let p: [f64; 2] = [within.0[0] + (within.1[0] - within.0[0]) * (i as f64 + 0.5) / n as f64, within.0[1] + (within.1[1] - within.0[1]) * (j as f64 + 0.5) / n as f64];
            let odd = (0..round.len()).filter(|k| {
                let (a, b) = (round[*k], round[(k + 1) % round.len()]);
                (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])
            }).count() % 2 == 1;
            if odd {
                out.push(p);
            }
        }
    }
    out
}
