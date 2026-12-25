//! Element drawings: a drawing of one modelled element on a sheet of its own, as a workshop
//! makes its elements from (a precast or CLT wall, a timber frame, a beam, a column, a floor
//! panel).
//!
//! - **A wall, a framed system, a beam, a column**: an elevation that looks square at its side
//!   and no deeper than the element is thick, cropped to it.
//! - **A slab**: a plan of its level, cropped to it.
//! - **Dimensions**: its length and its height (a slab's two sizes), and for a wall with
//!   openings a chain along its foot through their sides and one up through the first one's
//!   sill and head.
//! - **Sections**: each a view of its own that cuts the model (see [`Slice`]), so its concrete and
//!   its bars are those of the element as it is. A reinforced beam or column has one across it, a
//!   wall with cages one up through its first opening and one level through its piers. They stand
//!   beside the elevation at its height and over it at its place along the sheet, and the
//!   elevation shows their marks. Only what the bars are is written in them, and their sizes
//!   hold on to the element.
//! - **Reinforcement**: the bars themselves, as they lie in the model (see [`App::element_bars`]):
//!   nothing of them is drawn in the view, so they follow the element. Of a reinforced beam or
//!   column and of a wall with cages every bar and stirrup in the elevation, as thick as it is,
//!   the nearer over the farther, and in its section what they are, each with its mark in the
//!   bending schedule ("(2) 3Ø16", "(3) Ø8-150"). Of a slab or a wall with nets, as a Dutch
//!   reinforcement drawing has them: of every row of equal bars one bar drawn (of the bottom
//!   net a whole line, of the top net a dashed one), the line it is spread along with a dot
//!   where the two cross, and its mark, diameter, spacing and net ("(1) Ø10-150 ondernet").
//!   Of a wall with cages round its openings, as a precast panel's drawing has them: see
//!   [`cage_drawing`]. Such a drawing is named a reinforcement drawing.
//! - **Ducts and starter bars** of the connections with what stands under and on it (see
//!   [`Coupling`]): the ducts dashed with a row of dimensions of their own along the foot, the
//!   starter bars a short way out of the top with theirs over it, and how many in the text block.
//! - **Alone**: the other elements of the model are hidden in the view.
//! - **What it is** under it: its mark and how many of it there are, its name, its type or
//!   profile, its sizes in millimetres, its strength class, its volume and its weight. Of a
//!   reinforced element in a table, with the bending schedule of its bars beside it: each a view of
//!   its own on the sheet, made again with every change; of any other, a few lines of text in the
//!   view.
//! - **Several elements** selected give a sheet for every mark among them: equal pieces have one.
//! - **The sheet of a mark** is what its piece is made from: its bars count from 1 on it, and a
//!   reinforced one is drawn at 1:20 on the paper that takes.
//! - **Made again**: [`App::remake_drawing`] puts the drawing of now on a sheet made before.
//! - **The sheet**: A3, named after the element, the view at the largest usual scale that fits.
//!   Cages are drawn no smaller than 1:20, on the paper that takes: their bars lie close.
//! - **No grid lines or levels** through a reinforcement drawing: they would run through its bars.
//!
//! The views and the sheet are ordinary ones: they follow the model and can be changed as any.

use crate::app::App;
use crate::document::{PlanKind, SectionKind, ShapeKind, A3_LANDSCAPE, NOTE_HEIGHT, PAPERS};
use bim_core::element::PlanarForm;
use bim_core::{Element, PlanarDef, Shape};
use glam::{DVec2, DVec3};
use crate::drawing::bars::{bar_lines, seen_bars, SeenBar};
use crate::drawing::{Ink, Inked, Segment};
use bim_core::reinforcement::BarKind;
use bim_library::annotate::Described;
use bim_library::template::layered_look;
use suite_domain::drawing::primitives::DRAWING_WORDS;
use openaec_ui::Language;

/// The scales an element drawing can have (1 : this), the largest first.
pub const SCALES: [f64; 6] = [5.0, 10.0, 20.0, 50.0, 100.0, 200.0];
/// How much of an A3 sheet the element itself may take (metres on paper): the rest is for its
/// dimensions, its text block and the sheet's edge.
pub(crate) const ROOM: [f64; 2] = [0.30, 0.17];
/// The smallest scale cages are drawn at (1 : this), and what an A1 sheet has for them.
const CAGE_SCALE: f64 = 20.0;
const CAGE_ROOM: [f64; 2] = [0.72, 0.36];
/// How far an elevation's line stands before the element, and how far a section's line runs on
/// past it (metres).
const OUT: f64 = 0.02;
const BESIDE: f64 = 0.05;
/// How far a section looks beyond its cut (metres): to the next stirrup, whatever they are apart.
const LOOK: f64 = 0.35;
/// How far a section's line runs on past the element in the elevation, the room between the
/// views, and what a caption takes under one (metres on paper).
const RUN_ON: f64 = 0.004;
/// How far an upright section stands off the middle of what it goes through (metres on paper), so
/// that its letter is clear of the size in the middle of the dimension line there.
const OFF_MIDDLE: f64 = 0.006;
const BETWEEN: f64 = 0.008;
const CAPTION: f64 = 0.008;
/// Free paper beside and over a view on its sheet, both sides together: the sheet's edge.
const EDGE: [f64; 2] = [0.04, 0.03];
/// Between dimension lines, and from the element to the first (metres on paper).
pub(crate) const STEP: f64 = 0.008;

/// What an element drawing shows: where it looks from, and the element's extent in its drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// An elevation along `from` → `to` looking `depth` deep to its left; `None`: a plan.
    pub side: Option<([f64; 2], [f64; 2], f64)>,
    /// The element in the drawing: lower left and upper right (an elevation's u, v; a plan's x, y).
    pub lo: DVec2,
    pub hi: DVec2,
    /// The sides of its openings along the drawing's first axis, and the first one's sill and head.
    pub across: Vec<f64>,
    pub up: Vec<f64>,
    /// Its sizes for the text block (metres): length, height (a slab's width), thickness.
    pub sizes: [f64; 3],
    pub volume: f64,
}

/// An elevation of what runs from `a` to `b` in plan, `half` to each side of that line and from
/// `low` to `high`: seen from its right, a little outside it.
pub(crate) fn side(a: DVec2, b: DVec2, half: f64, low: f64, high: f64) -> (Option<([f64; 2], [f64; 2], f64)>, DVec2, DVec2) {
    let along = (b - a).normalize_or_zero();
    let right = -along.perp() * (half + OUT);
    (Some(((a + right).to_array(), (b + right).to_array(), 2.0 * (half + OUT))), DVec2::new(0.0, low), DVec2::new((b - a).length(), high))
}

/// The frame of the drawing of `shape` (project coordinates); `None` for what has no drawing of
/// its own (an object, a join, a system that lies).
pub fn frame(shape: &Shape) -> Option<Frame> {
    match shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, openings, .. }) => {
            let (t, length) = (p.total_thickness(), (*end - *start).length());
            let (side, lo, hi) = side(*start, *end, t / 2.0, *base, base + height);
            let across = openings.iter().flat_map(|o| [o.along, o.along + o.width]).collect();
            let up = openings.first().map_or(Vec::new(), |o| vec![base + o.sill, base + o.sill + o.height]);
            let holes: f64 = openings.iter().map(|o| o.width * o.height).sum();
            Some(Frame { side, lo, hi, across, up, sizes: [length, *height, t], volume: (length * height - holes) * t })
        }
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) => {
            let lo = outline.iter().copied().reduce(DVec2::min)?;
            let hi = outline.iter().copied().reduce(DVec2::max)?;
            let area = (0..outline.len()).map(|i| outline[i].perp_dot(outline[(i + 1) % outline.len()])).sum::<f64>().abs() / 2.0;
            let t = p.total_thickness();
            Some(Frame { side: None, lo, hi, across: Vec::new(), up: Vec::new(), sizes: [hi.x - lo.x, hi.y - lo.y, t], volume: area * t })
        }
        Shape::System(s) if !s.lies() => {
            let length = (s.end - s.start).length();
            let t = s.member.max_element();
            let (side, lo, hi) = side(s.start, s.end, t / 2.0, s.base, s.base + s.height);
            let across = s.openings.iter().flat_map(|o| [o.along, o.along + o.width]).collect();
            let up = s.openings.first().map_or(Vec::new(), |o| vec![s.base + o.sill, s.base + o.sill + o.height]);
            Some(Frame { side, lo, hi, across, up, sizes: [length, s.height, t], volume: 0.0 })
        }
        Shape::Linear(l) => {
            let profile = l.profile.profile().ok()?;
            let (min, max) = (profile.outer().iter().copied().reduce(DVec2::min)?, profile.outer().iter().copied().reduce(DVec2::max)?);
            let (width, depth) = (max.x - min.x, max.y - min.y);
            let length = (l.end - l.start).length();
            let volume = profile.area() * length;
            let (a, b) = (l.start.truncate(), l.end.truncate());
            if (b - a).length() < 1e-6 {
                // a column: seen square to its own side, however it is turned, as wide as its profile
                let reach = width.max(0.2) / 2.0;
                let own = bim_core::element::linear_axes(l).ok()?.0.x.truncate();
                let (side, _, _) = side(a - own * reach, a + own * reach, depth / 2.0, 0.0, 0.0);
                let (low, high) = (l.start.z.min(l.end.z), l.start.z.max(l.end.z));
                return Some(Frame { side, lo: DVec2::new(reach - width / 2.0, low), hi: DVec2::new(reach + width / 2.0, high), across: Vec::new(), up: Vec::new(), sizes: [width, length, depth], volume });
            }
            let z = l.start.z.min(l.end.z);
            let (side, lo, hi) = side(a, b, width / 2.0, z + min.y, l.start.z.max(l.end.z) + max.y);
            Some(Frame { side, lo, hi, across: Vec::new(), up: Vec::new(), sizes: [(b - a).length(), depth, width], volume })
        }
        _ => None,
    }
}

/// The largest scale at which an element of `size` (metres) fits the room a sheet has for it.
pub fn scale_for(size: DVec2) -> f64 {
    SCALES.into_iter().find(|s| size.x / s <= ROOM[0] && size.y / s <= ROOM[1]).unwrap_or(SCALES[SCALES.len() - 1])
}

/// A line of a view's drawing.
pub type Line = [[f64; 2]; 2];

/// A section of the element: a view of its own that cuts the model, beside its elevation or over it.
#[derive(Debug, Clone, PartialEq)]
pub struct Slice {
    /// Its letter on the elevation.
    pub mark: char,
    /// The line it is cut along (plan), looking to its left, and how far it looks beyond that.
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub depth: f64,
    /// The height it is cut level at, looking down; `None`: upright.
    pub level: Option<f64>,
    /// Whether it stands over the elevation, else to the right of it.
    pub over: bool,
    /// Whether it is what is seen from above, which the elevation has no letter for.
    pub top: bool,
    /// How far to the left the element reaches in it: a halved end stands out past `lo`.
    pub left: f64,
    /// The element in its drawing, and how far to the right and up what is written there reaches.
    pub lo: DVec2,
    pub hi: DVec2,
    pub reach: DVec2,
    /// What the bars are, and the chains of its sizes: along its foot and up its side.
    pub notes: Vec<([f64; 2], String)>,
    pub chains: Vec<Vec<[f64; 2]>>,
}

impl Slice {
    /// Upright across an element `thick` thick, whose near face is at `near` (plan) and which
    /// lies on `into` from there, `lo` to `hi` high.
    fn upright(mark: char, near: DVec2, into: DVec2, thick: f64, depth: f64, (lo, hi): (f64, f64)) -> Self {
        let (from, to) = (near - into * BESIDE, near + into * (thick + BESIDE));
        let (lo, hi) = (DVec2::new(BESIDE, lo), DVec2::new(BESIDE + thick, hi));
        Self { mark, from: from.to_array(), to: to.to_array(), depth, level: None, over: false, top: false, left: lo.x, lo, hi, reach: hi, notes: Vec::new(), chains: Vec::new() }
    }

    /// Level at height `z` through what `frame` shows; `None` for what has no elevation.
    fn level(mark: char, frame: &Frame, z: f64, depth: f64) -> Option<Self> {
        let (from, to, deep) = frame.side?;
        let (lo, hi) = (DVec2::new(frame.lo.x, OUT), DVec2::new(frame.hi.x, deep - OUT));
        Some(Self { mark, from, to, depth, level: Some(z), over: false, top: false, left: lo.x, lo, hi, reach: hi, notes: Vec::new(), chains: Vec::new() })
    }

    /// A level member of section `profile` seen from above, whose ends are `ends`, with the bars
    /// that stand in it at `bars` (along it and across it, in this view): its steps up its side,
    /// and along its foot and up its other end where those bars are.
    fn seen_from_above(frame: &Frame, ends: &Ends, profile: &bim_core::Profile, bars: &[DVec2], scale: f64) -> Option<Self> {
        const OVER: f64 = 0.01;
        let mut slice = Self::level('T', frame, frame.hi.y + OVER, frame.hi.y - frame.lo.y + OVER)?;
        (slice.over, slice.top, slice.left) = (true, true, ends.from);
        slice.hi.x = ends.to;
        slice.reach = slice.hi;
        let middle = (slice.lo.y + slice.hi.y) / 2.0;
        let along = once(bars.iter().map(|b| b.x).chain([ends.from, ends.to]).collect());
        slice.chains.push(along.into_iter().rev().map(|x| [x, slice.lo.y]).collect());
        slice.chains.push(once(profile.outer().iter().map(|p| middle + p.x).collect()).into_iter().map(|y| [ends.from, y]).collect());
        if !bars.is_empty() {
            let across = once(bars.iter().map(|b| b.y).chain([slice.lo.y, slice.hi.y]).collect());
            slice.chains.push(across.into_iter().rev().map(|y| [ends.to, y]).collect());
            slice.reach.x += 1.5 * scale * STEP;
        }
        Some(slice)
    }
}

/// The bar of a row of equal ones that a drawing of nets shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picked {
    pub bar: SeenBar,
    pub kind: BarKind,
    /// As a line it is dashed: a bar of the top net.
    pub dashed: bool,
}

/// What a view shows of an element's bars: in its own lines, faint, and in a pen or a colour that
/// its template or its colours give them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ElementBars {
    pub plain: Vec<Segment>,
    pub faint: Vec<Segment>,
    pub inked: Vec<Inked>,
}

impl ElementBars {
    fn add(&mut self, lines: Vec<Segment>, faint: bool, ink: Ink) {
        if faint {
            self.faint.extend(lines);
        } else if ink.is_empty() {
            self.plain.extend(lines);
        } else if let Some(same) = self.inked.iter_mut().find(|i| i.ink == ink) {
            same.lines.extend(lines);
        } else if !lines.is_empty() {
            self.inked.push(Inked { ink, cut: false, lines });
        }
    }

    /// All its lines.
    pub fn all(&self) -> Vec<Segment> {
        self.plain.iter().chain(&self.faint).chain(self.inked.iter().flat_map(|i| &i.lines)).copied().collect()
    }
}

/// The usual diameters (mm), each with the colour its bars get where a view colours them by it.
const DIAMETERS: [(i64, [u8; 3]); 9] = [
    (6, [110, 110, 110]), (8, [30, 120, 190]), (10, [40, 150, 70]), (12, [225, 130, 0]), (16, [205, 40, 60]),
    (20, [115, 70, 200]), (25, [0, 125, 130]), (32, [150, 85, 40]), (40, [190, 40, 150]),
];

/// The colour of a bar where a view colours them by their diameter (metres): that of the usual
/// one nearest to it.
pub fn diameter_colour(diameter: f64) -> [u8; 3] {
    let mm = (diameter * 1000.0).round() as i64;
    DIAMETERS.iter().min_by_key(|(d, _)| (d - mm).abs()).map_or([0; 3], |(_, c)| *c)
}

/// What a kind of bar is called in a filter, in Dutch and in English, and its colour where a view
/// colours them by it.
pub fn kind_colour(kind: BarKind) -> (&'static str, &'static str, [u8; 3]) {
    match kind {
        BarKind::Top | BarKind::NetTop => ("boven", "top", [30, 120, 190]),
        BarKind::Bottom | BarKind::NetBottom => ("onder", "bottom", [205, 40, 60]),
        BarKind::Stirrup => ("beugel", "stirrup", [40, 150, 70]),
        BarKind::Lying => ("liggend", "lying", [225, 130, 0]),
        BarKind::Side => ("flank", "side", [0, 150, 160]),
        BarKind::Standing => ("staand", "standing", [115, 70, 200]),
        BarKind::Extra => ("bijleg", "extra", [150, 85, 40]),
    }
}

/// What the drawing of a reinforced member adds to its elevation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarDrawing {
    /// Of nets and cages the lines the rows of bars are spread along.
    pub lines: Vec<Line>,
    /// Of nets the bar shown of every row.
    pub picked: Vec<Picked>,
    /// Whether the elevation shows every bar there is, as it lies in the model.
    pub every: bool,
    /// The dots where a row of bars crosses the line it is spread along.
    pub shapes: Vec<(ShapeKind, Vec<Line>)>,
    /// What the bars are, beside the section.
    pub notes: Vec<([f64; 2], String)>,
    /// Its sections: views of their own.
    pub slices: Vec<Slice>,
    /// Whether what is in them is small, and wants a scale and paper to read it.
    pub fine: bool,
}

impl BarDrawing {
    /// The room `wide` × `high` of an elevation takes with its sections beside it and over it at
    /// 1 : `scale` (metres in the model).
    pub fn room(&self, wide: f64, high: f64, scale: f64) -> DVec2 {
        let gap = 3.0 * scale * STEP;
        self.slices.iter().fold(DVec2::new(wide, high), |room, s| {
            let own = s.reach - s.lo;
            if s.over { DVec2::new(room.x.max(own.x), room.y + gap + own.y) } else { DVec2::new(room.x + gap + own.x, room.y.max(own.y)) }
        })
    }
}

/// The four sides of the rectangle from `lo` to `hi`.
pub fn rectangle(lo: DVec2, hi: DVec2) -> Vec<Line> {
    let c = [[lo.x, lo.y], [hi.x, lo.y], [hi.x, hi.y], [lo.x, hi.y]];
    (0..4).map(|i| [c[i], c[(i + 1) % 4]]).collect()
}

/// The ends of a level member of which only `tongues` are left, in its drawing: how far it reaches
/// with them, where along it each cut stops, and how high the cuts at its start and at its end are.
#[derive(Debug, Clone, PartialEq)]
pub struct Ends {
    pub from: f64,
    pub to: f64,
    pub cuts: Vec<f64>,
    pub first: Vec<f64>,
    pub last: Vec<f64>,
}

pub fn ends(shape: &Shape, frame: &Frame, tongues: &[bim_core::reinforcement::Tongue]) -> Ends {
    let mut found = Ends { from: frame.lo.x, to: frame.hi.x, cuts: Vec::new(), first: Vec::new(), last: Vec::new() };
    let Shape::Linear(l) = shape else { return found };
    let Ok(profile) = l.profile.profile() else { return found };
    if (l.end.z - l.start.z).abs() > 1e-6 {
        return found;
    }
    let (low, high) = profile.outer().iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    let length = (l.end - l.start).length();
    for t in tongues {
        let at_start = t.from + t.to < length;
        if t.lo <= low + 1e-6 && t.hi >= high - 1e-6 && t.is_left() {
            // it reaches on, as high as it is
            if at_start { found.from = found.from.min(frame.lo.x + t.from) } else { found.to = found.to.max(frame.lo.x + t.to) }
            continue;
        }
        if !t.is_left() {
            // cut off: it is that much shorter
            if at_start { found.from = found.from.max(frame.lo.x + t.to) } else { found.to = found.to.min(frame.lo.x + t.from) }
            continue;
        }
        // the height of the cut: the side of what is left that is not a side of the section
        let cut = frame.lo.y + if t.lo > low + 1e-3 { t.lo } else { t.hi } - low;
        found.cuts.push(frame.lo.x + t.cut);
        if at_start {
            found.from = found.from.min(frame.lo.x + t.from);
            found.first.push(cut);
        } else {
            found.to = found.to.max(frame.lo.x + t.to);
            found.last.push(cut);
        }
    }
    found
}

/// The dashes of a line at 1 : `scale`.
/// `frame` of a standing member as high as its connections make it.
pub fn standing_as_made(shape: &Shape, mut frame: Frame, tongues: &[bim_core::reinforcement::Tongue]) -> Frame {
    let Shape::Linear(l) = shape else { return frame };
    let length = (l.end - l.start).length();
    if length < 1e-6 || (l.end - l.start).truncate().length() > 1e-6 {
        return frame;
    }
    let (mut from, mut to) = (0.0, length);
    for t in tongues {
        // (cut off it stops before the tongue, else it takes the tongue with it)
        match (t.from + t.to < length, t.is_left()) {
            (true, left) => from = if left { t.from.min(from) } else { t.to.max(from) },
            (false, left) => to = if left { t.to.max(to) } else { t.from.min(to) },
        }
    }
    if to - from != length {
        let up = l.end.z > l.start.z;
        let (below, above) = if up { (from, length - to) } else { (length - to, from) };
        frame.lo.y += below;
        frame.hi.y -= above;
        frame.volume *= (to - from) / length;
        frame.sizes[1] = to - from;
    }
    frame
}

fn dashes([a, b]: Segment, scale: f64) -> Vec<Segment> {
    // on paper (metres): a dash and the gap after it
    const DASH: (f64, f64) = (0.003, 0.0015);
    let (a, b) = (glam::Vec2::from(a), glam::Vec2::from(b));
    let (way, length) = ((b - a).normalize_or_zero(), a.distance(b));
    let (dash, step) = ((DASH.0 * scale) as f32, ((DASH.0 + DASH.1) * scale) as f32);
    (0..(length / step).ceil() as usize).map(|i| i as f32 * step).map(|at| [(a + way * at).to_array(), (a + way * (at + dash).min(length)).to_array()]).collect()
}

/// The values in order, each once.
fn once(mut at: Vec<f64>) -> Vec<f64> {
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    at
}

/// The ducts in the foot of an element and the starter bars out of its top: where each stands
/// along it, and their sizes (metres).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Coupling {
    pub ducts: Vec<f64>,
    /// A duct's diameter, and how high it reaches in the element.
    pub duct: f64,
    pub high: f64,
    pub starters: Vec<f64>,
    /// How far behind the drawing's plane they stand.
    pub deep: f64,
    /// A starter bar's diameter, its length, and how far it stands out.
    pub bar: f64,
    pub length: f64,
    pub out: f64,
}

/// The ducts and the starter bars element `id` has in `frame`, an elevation: the standing bars of
/// the duct connections it is a member of, those from under its foot and those over its top.
pub fn coupling(model: &bim_core::Model, id: bim_core::ElementId, frame: &Frame) -> Coupling {
    let mut found = Coupling::default();
    let Some((from, to, _)) = frame.side else { return found };
    let from = DVec2::from(from);
    let along = (DVec2::from(to) - from).normalize_or_zero();
    for c in model.connections_of(id) {
        let Shape::Connection(def) = &c.shape else { continue };
        let bim_core::ConnectionKind::Joint(joint) = &def.kind else { continue };
        if joint.form != bim_library::joint::Form::Ducts {
            continue;
        }
        let Ok(parts) = model.evaluate(c.id) else { continue };
        for part in parts.iter().filter(|p| p.class == "IfcReinforcingBar") {
            let (lo, hi) = part.solid.bounds();
            let at = model.grid.origin(part.tile);
            let (lo, hi) = (lo + at, hi + at);
            let centre = (lo + hi).truncate() / 2.0 - from;
            let x = frame.lo.x + centre.dot(along);
            if x < frame.lo.x || x > frame.hi.x {
                continue;
            }
            if lo.z < frame.lo.y - 1e-6 && hi.z > frame.lo.y && hi.z < frame.hi.y {
                found.ducts.push(x);
                (found.duct, found.high) = (joint.get(bim_library::joint::Param::Duct), joint.get(bim_library::joint::Param::Length));
            } else if hi.z > frame.hi.y + 1e-6 && lo.z < frame.hi.y && lo.z > frame.lo.y {
                found.starters.push(x);
                found.deep = centre.dot(along.perp());
                (found.bar, found.length, found.out) = (joint.get(bim_library::joint::Param::Bar), hi.z - lo.z, hi.z - frame.hi.y);
            }
        }
    }
    for at in [&mut found.ducts, &mut found.starters] {
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    }
    found
}

/// Where the bars of the connections of level member `id` stand in it, along it and across it in
/// the view of it from above: the dowels of its halved ends and heads, not its starter bars.
fn dowels(model: &bim_core::Model, id: bim_core::ElementId, frame: &Frame, ends: &Ends) -> Vec<DVec2> {
    let mut found: Vec<DVec2> = Vec::new();
    let Some((from, to, deep)) = frame.side else { return found };
    let from = DVec2::from(from);
    let along = (DVec2::from(to) - from).normalize_or_zero();
    for c in model.connections_of(id) {
        let Shape::Connection(def) = &c.shape else { continue };
        if !matches!(&def.kind, bim_core::ConnectionKind::Joint(j) if j.form != bim_library::joint::Form::Ducts) {
            continue;
        }
        for part in model.evaluate(c.id).unwrap_or_default() {
            let (lo, hi) = part.solid.bounds();
            let size = hi - lo;
            // (a bar that stands, and goes into this member)
            if size.z < 3.0 * size.x.max(size.y) || size.x.max(size.y) > 0.05 {
                continue;
            }
            let at = model.grid.origin(part.tile);
            let centre = ((lo + hi) / 2.0 + at).truncate() - from;
            let p = DVec2::new(frame.lo.x + centre.dot(along), centre.dot(along.perp()));
            let inside = p.x > ends.from && p.x < ends.to && p.y > OUT && p.y < deep - OUT && hi.z + at.z > frame.lo.y + 0.01 && lo.z + at.z < frame.hi.y - 0.01;
            if inside && !found.iter().any(|q| q.distance(p) < 1e-3) {
                found.push(p);
            }
        }
    }
    found
}

impl Coupling {
    /// Its starter bars as they are seen from above: rounds as thick as they are, at `place` in
    /// the drawing.
    fn rounds(&self, frame: &Frame, place: impl Fn(DVec3) -> DVec3) -> Vec<Segment> {
        let around = |k: usize| glam::Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.0) * (self.bar / 2.0) as f32;
        self.starters.iter().flat_map(|x| {
            let at = place(DVec3::new(*x, frame.hi.y, self.deep)).truncate().as_vec2();
            (0..16).map(move |k| [(at + around(k)).to_array(), (at + around(k + 1)).to_array()])
        }).collect()
    }

    /// How far its starter bars are drawn out of the top (metres on paper).
    const OUT: f64 = 0.008;

    /// The lines of its ducts in an elevation at 1 : `scale`: their sides and their tops, dashed.
    pub fn lines(&self, frame: &Frame, scale: f64) -> Vec<Line> {
        const DASH: (f64, f64) = (0.002, 0.001);
        let mut lines = Vec::new();
        let mut dashed = |a: DVec2, b: DVec2| {
            let (way, long) = ((b - a).normalize_or_zero(), a.distance(b));
            let mut at = 0.0;
            while at < long - 1e-9 {
                lines.push([(a + way * at).to_array(), (a + way * (at + DASH.0 * scale).min(long)).to_array()]);
                at += (DASH.0 + DASH.1) * scale;
            }
        };
        let (foot, top) = (frame.lo.y, frame.lo.y + self.high);
        for x in &self.ducts {
            let (l, r) = (x - self.duct / 2.0, x + self.duct / 2.0);
            dashed(DVec2::new(l, foot), DVec2::new(l, top));
            dashed(DVec2::new(r, foot), DVec2::new(r, top));
            dashed(DVec2::new(l, top), DVec2::new(r, top));
        }
        lines
    }

    /// Its starter bars in an elevation at 1 : `scale`: as deep as they go in, broken off a short
    /// way out.
    pub fn bars(&self, frame: &Frame, scale: f64) -> Vec<SeenBar> {
        let (low, high) = (frame.hi.y - (self.length - self.out).max(0.0), self.over(frame, scale));
        self.starters.iter().map(|x| SeenBar { a: DVec3::new(*x, low, self.deep), b: DVec3::new(*x, high, self.deep), diameter: self.bar }).collect()
    }

    /// How high its starter bars are drawn in an elevation at 1 : `scale`.
    pub fn over(&self, frame: &Frame, scale: f64) -> f64 {
        frame.hi.y + if self.starters.is_empty() { 0.0 } else { self.out.min(Self::OUT * scale) }
    }

    /// What it has, for the text block: "7 gaines Ø60, 650 hoog".
    pub fn text(&self, l: Language) -> Vec<String> {
        let mm = |v: f64| (v * 1000.0).round() as i64;
        let mut text = Vec::new();
        if !self.ducts.is_empty() {
            text.push(format!("{} {} Ø{}, {} {}", self.ducts.len(), l.text("gaines", "ducts"), mm(self.duct), mm(self.high), l.text("hoog", "high")));
        }
        if !self.starters.is_empty() {
            text.push(format!("{} {} Ø{} L = {}, {} {}", self.starters.len(), l.text("stekken", "starter bars"), mm(self.bar), mm(self.length), mm(self.out), l.text("uitstekend", "standing out")));
        }
        text
    }
}

/// The reinforcement of `e` in its drawing at 1 : `scale`: of a level beam or a standing column
/// with a rectangular or a stepped section, its section halfway with what the bars are. Where
/// only `tongues` are left of its ends, what is made shorter there is named with its own mark. `None` for what has none, or lies sloping.
pub fn bar_drawing(e: &Element, shape: &Shape, frame: &Frame, scale: f64, mark: usize, tongues: &[bim_core::reinforcement::Tongue]) -> Option<BarDrawing> {
    let (Some(r), Shape::Linear(l)) = (&e.reinforcement, shape) else { return None };
    let profile = l.profile.profile().ok()?;
    let (min, max) = (profile.outer().iter().copied().reduce(DVec2::min)?, profile.outer().iter().copied().reduce(DVec2::max)?);
    let length = (l.end - l.start).length();
    let standing = (l.end - l.start).truncate().length() < 1e-6;
    if !standing && (l.end.z - l.start.z).abs() > 1e-6 {
        return None;
    }
    let (lo, hi) = (frame.lo, frame.hi);
    let mut drawing = BarDrawing { every: true, ..Default::default() };
    let rows = r.rows(&profile, length, &e.extras).ok()?;
    // its section halfway, and where the profile's own axes stand in that: of a level member seen
    // along it with the profile's x to the right, of a standing one from above
    let (mut slice, origin) = if standing {
        let at = (lo.y + hi.y) / 2.0;
        (Slice::level('A', frame, at, LOOK)?, DVec2::new(lo.x - min.x, OUT - min.y))
    } else {
        let along = (l.end - l.start).truncate().normalize();
        // (halfway what is left of it: the size of its length stands there)
        let left = ends(shape, frame, tongues);
        let middle = (left.from + left.to) / 2.0 - lo.x;
        let half = l.start.truncate() + along * (middle - (OFF_MIDDLE * scale).min(length / 4.0));
        let into = along.perp();
        (Slice::upright('A', half + into * min.x, into, max.x - min.x, LOOK, (lo.y, hi.y)), DVec2::new(BESIDE - min.x, lo.y - min.y))
    };
    // its sizes: along its foot and up its side, through the steps of a stepped one
    let (blocks, round) = bim_core::reinforcement::caged(&profile)?;
    drawing.fine = blocks.len() > 1;
    let square = [blocks[0].0, blocks[0].1];
    let outer = if round { &square[..] } else { profile.outer() };
    slice.chains.push(once(outer.iter().map(|p| origin.x + p.x).collect()).into_iter().rev().map(|x| [x, slice.lo.y]).collect());
    slice.chains.push(once(outer.iter().map(|p| origin.y + p.y).collect()).into_iter().map(|y| [slice.lo.x, y]).collect());
    // what they are, beside the section and under each other: the top bars, the stirrups, the
    // bottom bars, about the middle of its height
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let letter = scale * NOTE_HEIGHT;
    let x = slice.hi.x + 1.5 * letter;
    // their marks as the schedule gives them: the top bars, the bottom bars, the usual
    // stirrups (where a stretch has not taken them all), then what is drawn over a stretch
    use bim_core::reinforcement::Extra;
    let stretches: Vec<&Extra> = e.extras.iter().filter(|x| matches!(x, Extra::Stirrups { .. } | Extra::Bars { .. })).collect();
    // (a stepped section: the bars in its corners before the stirrups, a row for each block)
    let tops = if round { 0 } else { r.top.count };
    let below = mark + usize::from(tops > 0);
    let corner = below + usize::from(r.bottom.count > 0);
    let corners = rows.iter().find(|b| b.kind == bim_core::reinforcement::BarKind::Lying);
    let sides = rows.iter().find(|b| b.kind == bim_core::reinforcement::BarKind::Side);
    let side = corner + usize::from(corners.is_some());
    let usual = side + usize::from(sides.is_some());
    let of = |x: &Extra| if matches!(x, Extra::Stirrups { .. }) { blocks.len() } else { 1 };
    let has_usual = rows.len() > usual - mark + stretches.iter().map(|x| of(x)).sum::<usize>();
    let marks = |first: usize, many: usize| if many > 1 { format!("({first}-{})", first + many - 1) } else { format!("({first})") };
    let mut texts = Vec::new();
    if tops > 0 {
        texts.push(format!("({mark}) {}Ø{}", r.top.count, mm(r.top.diameter)));
    }
    if has_usual {
        texts.push(format!("{} Ø{}-{}", marks(usual, blocks.len()), mm(r.stirrup), mm(r.spacing)));
    }
    if r.bottom.count > 0 {
        texts.push(format!("({below}) {}Ø{}", r.bottom.count, mm(r.bottom.diameter)));
    }
    if let Some(c) = corners {
        texts.push(format!("({corner}) {}Ø{}", c.count, mm(c.diameter)));
    }
    if let Some(c) = sides {
        texts.push(format!("({side}) {}Ø{}", c.count, mm(c.diameter)));
    }
    let mut next = usual + if has_usual { blocks.len() } else { 0 };
    // a pile cap: its top bars across, after its stirrups
    if r.basket && tops > 0 {
        texts.push(format!("({next}) {}Ø{}", r.top.count, mm(r.top.diameter)));
        next += 1;
    }
    for stretch in &stretches {
        let m = marks(next, of(stretch));
        next += of(stretch);
        texts.push(match **stretch {
            Extra::Stirrups { from, to, diameter, spacing, .. } => format!("{m} Ø{}-{} x = {}-{}", mm(diameter), mm(spacing), mm(from), mm(to)),
            Extra::Bars { from, to, count, diameter, .. } => format!("{m} {count}Ø{} x = {}-{}", mm(diameter), mm(from), mm(to)),
            Extra::Line { .. } | Extra::Starters { .. } | Extra::HeadHairpins { .. } => continue,
        });
    }
    // what is made shorter in a halved end
    let all = r.rows_cut(&profile, length, &e.extras, tongues).ok()?;
    texts.extend(all.iter().enumerate().skip(rows.len()).map(|(k, row)| match row.shape {
        bim_core::reinforcement::BarShape::Stirrup(a, b) => format!("({}) {}Ø{} {} × {}", mark + k, row.count, mm(row.diameter), mm(a), mm(b)),
        _ => format!("({}) {}Ø{} L = {}", mark + k, row.count, mm(row.diameter), mm(row.length)),
    }));
    let line = letter * 1.6;
    let top = origin.y + (min.y + max.y) / 2.0 + (texts.len() as f64 / 2.0 - 1.0) * line;
    let longest = texts.iter().map(|t| t.chars().count()).max().unwrap_or(0);
    slice.reach = DVec2::new(x + longest as f64 * letter * 0.7, slice.hi.y.max(top + line));
    slice.notes.extend(texts.into_iter().enumerate().map(|(k, text)| ([x, top - k as f64 * line], text)));
    drawing.slices.push(slice);
    Some(drawing)
}

/// The nets of slab or wall `e` in its drawing at 1 : `scale`, as a reinforcement drawing shows
/// them: of every row of equal bars (a row of the schedule, marked on from `mark`) one bar, a
/// whole line for the bottom net and a dashed one for the top net; square to it the line the
/// row is spread along, with a tick at each end and a dot where the two cross; and there its
/// mark, diameter, spacing and net. A line drawn in a slab is such a row too: its bar stands on
/// the line, named a hairpin or extra bars on top or below ("(5) hrsp Ø8-150"). `words`: the
/// bottom net, the top net, hairpins, extra bars, below and on top. A wall has `openings`.
/// `None` for what has no nets, or none that can be made.
pub fn net_drawing(e: &Element, shape: &Shape, frame: &Frame, scale: f64, openings: &[bim_core::element::Opening], mark: usize, words: [&str; 6], footing: Option<&bim_core::reinforcement::Footing>) -> Option<BarDrawing> {
    use bim_core::reinforcement::{Extra, NetBar};
    const SEGMENTS: usize = 12;
    // on paper (metres): half a tick, the dot
    const TICK: f64 = 0.0012;
    const DOT: f64 = 0.0007;
    let (Some(all), Shape::Planar(p)) = (e.plate_bars(), shape) else { return None };
    let bars = all.laid(p, openings).ok()?;
    if bars.iter().any(|b| b.cage.is_some()) {
        return Some(cage_drawing(&bars, p.total_thickness(), frame, scale, openings, mark, words));
    }
    // a slab's bars lie in its plan; a wall's stand along it, above its base
    let lift = match &p.form {
        PlanarForm::Wall { base, .. } => DVec2::new(0.0, *base),
        PlanarForm::Slab { .. } => DVec2::ZERO,
        PlanarForm::Stair { .. } => return None,
    };
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let rows = bim_core::reinforcement::net_groups(&bars);
    let mut drawing = BarDrawing::default();
    // the outline of each area
    for area in &e.bar_areas {
        let ring = area.placed(&p.form);
        drawing.lines.extend((0..ring.len()).map(|i| [(ring[i] + lift).to_array(), (ring[(i + 1) % ring.len()] + lift).to_array()]));
    }
    for (k, row) in rows.iter().enumerate() {
        let first = row[0];
        let u = (first.b - first.a).normalize_or_zero();
        let v = u.perp();
        let at = |b: &NetBar| b.a.dot(v);
        let (lo, hi) = row.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), b| (lo.min(at(b)), hi.max(at(b))));
        // where along the bar its spread line crosses, and which bar of the row is drawn: each
        // net and way at a place of its own, so their texts stand apart
        let (along, spread) = match (first.extra, first.top, first.cross) {
            // a line's bars: at the line (a hairpin starts there, a straight bar lies across it)
            (Some(_), _, _) => (if first.drop > 0.0 { 0.0 } else { 0.5 }, 0.5),
            (None, false, false) => (0.2, 0.3),
            (None, false, true) => (0.15, 0.4),
            (None, true, false) => (0.8, 0.7),
            (None, true, true) => (0.85, 0.6),
        };
        let want = lo + (hi - lo) * spread;
        let Some(shown) = row.iter().min_by(|a, b| (at(a) - want).abs().total_cmp(&(at(b) - want).abs())) else { continue };
        let (a, b) = (shown.a + lift, shown.b + lift);
        drawing.picked.push(Picked { bar: SeenBar { a: a.extend(shown.depth), b: b.extend(shown.depth), diameter: first.diameter }, kind: first.kind(), dashed: first.top && first.drop == 0.0 });
        let cross = a + (b - a) * along;
        if row.len() > 1 {
            let (from, to) = (cross + v * (lo - at(shown)), cross + v * (hi - at(shown)));
            drawing.lines.push([from.to_array(), to.to_array()]);
            drawing.lines.extend([from, to].map(|end| [(end - u * TICK * scale).to_array(), (end + u * TICK * scale).to_array()]));
        }
        let point = |i: usize| (cross + DVec2::from_angle(std::f64::consts::TAU * i as f64 / SEGMENTS as f64) * DOT * scale).to_array();
        drawing.shapes.push((ShapeKind::Circle, (0..SEGMENTS).map(|i| [point(i), point(i + 1)]).collect()));
        let letter = scale * NOTE_HEIGHT;
        let text = match first.extra.and_then(|x| e.extras.get(x)) {
            Some(Extra::Line { diameter, spacing, .. }) if first.drop > 0.0 => format!("({}) {} Ø{}-{}", mark + k, words[2], mm(*diameter), mm(*spacing)),
            Some(Extra::Line { diameter, spacing, .. }) => format!("({}) {} Ø{}-{} {}", mark + k, words[3], mm(*diameter), mm(*spacing), words[4 + usize::from(first.top)]),
            _ => {
                let area = first.area.and_then(|a| e.bar_areas.get(a));
                let (above, below) = area.map_or((e.nets.and_then(|n| n.top), e.nets.map(|n| n.bottom)), |a| (a.top, a.bottom));
                let spacing = if first.top { above } else { below }.map_or(0.0, |n| n.spacing);
                let of = area.map_or(String::new(), |a| format!(", {}", a.name));
                format!("({}) Ø{}-{} {}{of}", mark + k, mm(first.diameter), mm(spacing), words[usize::from(first.top)])
            }
        };
        drawing.notes.push(((cross + DVec2::splat(letter * 0.5)).to_array(), text));
    }
    // a wall's starters and head hairpins, marked on after the rows of its nets: the standing leg
    // of the middle bar of each row, with the line the row is spread along
    let bent = bim_core::reinforcement::bent_groups(&all.bent(p, openings, footing).unwrap_or_default());
    for (j, row) in bent.iter().enumerate() {
        let first = &row[0];
        let Some(shown) = row.get(row.len() / 2) else { continue };
        let (lo, hi) = (row[0].along, row[row.len() - 1].along);
        let stand = |b: &bim_core::reinforcement::BentBar| {
            let (a, c) = b.path.windows(2).map(|w| (w[0].y, w[1].y)).filter(|(a, c)| a != c).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (a, c)| (lo.min(a.min(c)), hi.max(a.max(c))));
            (a, c)
        };
        let (bottom, top) = stand(shown);
        let base = lift.y;
        let end = |z: f64| DVec3::new(shown.along, base + z, p.total_thickness() / 2.0);
        drawing.picked.push(Picked { bar: SeenBar { a: end(bottom), b: end(top), diameter: first.diameter }, kind: BarKind::Extra, dashed: false });
        let mid = DVec2::new(shown.along, base + (bottom + top) / 2.0);
        if row.len() > 1 {
            drawing.lines.push([[lo, mid.y], [hi, mid.y]]);
            drawing.lines.extend([lo, hi].map(|x| [[x, mid.y - TICK * scale], [x, mid.y + TICK * scale]]));
        }
        let point = |i: usize| (mid + DVec2::from_angle(std::f64::consts::TAU * i as f64 / SEGMENTS as f64) * DOT * scale).to_array();
        drawing.shapes.push((ShapeKind::Circle, (0..SEGMENTS).map(|i| [point(i), point(i + 1)]).collect()));
        let word = if first.path.len() == 3 { words[3] } else { words[2] };
        let spacing = match e.extras.get(first.extra) {
            Some(Extra::Starters { spacing, .. } | Extra::HeadHairpins { spacing, .. }) => *spacing,
            _ => 0.0,
        };
        let text = format!("({}) {} Ø{}-{}", mark + rows.len() + j, word, mm(first.diameter), mm(spacing));
        drawing.notes.push(((mid + DVec2::splat(scale * NOTE_HEIGHT * 0.5)).to_array(), text));
    }
    Some(drawing)
}

/// The cages of a wall with openings in its drawing at 1 : `scale`, as the drawing of a precast
/// panel shows them: every bar there is, on a stirrup of each kind the line it is spread along
/// with its mark, diameter and spacing; beside it the section through
/// the first opening and over it the level one through its piers, with what their bars are.
fn cage_drawing(bars: &[bim_core::reinforcement::NetBar], thickness: f64, frame: &Frame, scale: f64, openings: &[bim_core::element::Opening], mark: usize, words: [&str; 6]) -> BarDrawing {
    use bim_core::reinforcement::{net_groups, CagePart, NetBar};
    const SEGMENTS: usize = 12;
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let letter = scale * NOTE_HEIGHT;
    let tick = 0.0012 * scale;
    let mut drawing = BarDrawing { fine: true, every: true, ..Default::default() };
    let rows = net_groups(bars);
    let marked = |b: &NetBar| rows.iter().position(|r| r[0].cage == b.cage && r[0].cross == b.cross && r[0].diameter == b.diameter && (r[0].length() - b.length()).abs() < 6e-4).map_or(mark, |k| mark + k);
    let up = DVec2::new(0.0, frame.lo.y);
    let circle = |c: DVec2, d: f64| {
        let point = |i: usize| (c + DVec2::from_angle(std::f64::consts::TAU * i as f64 / SEGMENTS as f64) * d / 2.0).to_array();
        (ShapeKind::Circle, (0..SEGMENTS).map(|i| [point(i), point(i + 1)]).collect::<Vec<_>>())
    };
    for row in rows.iter().filter(|r| r[0].is_closed()) {
        let u = (row[0].b - row[0].a).normalize_or_zero();
        let v = u.perp();
        // the stretch the first of them stand in: as far as they follow each other
        let mut at: Vec<&NetBar> = row.iter().filter(|b| (b.a.dot(u) - row[0].a.dot(u)).abs() < 1e-6).collect();
        at.sort_by(|a, b| a.a.dot(v).total_cmp(&b.a.dot(v)));
        let step = at.windows(2).map(|w| w[1].a.dot(v) - w[0].a.dot(v)).fold(f64::INFINITY, f64::min);
        // (the ties of a pier low in it: clear of the mark of the section through the piers)
        let shown = at[at.len() / if v.y.abs() > 0.5 { 5 } else { 3 }];
        let cross = shown.a + (shown.b - shown.a) * 0.6 + up;
        if at.len() > 1 {
            let (from, to) = (cross + v * (at[0].a.dot(v) - shown.a.dot(v)), cross + v * (at[at.len() - 1].a.dot(v) - shown.a.dot(v)));
            drawing.lines.push([from.to_array(), to.to_array()]);
            drawing.lines.extend([from, to].map(|end| [(end - u * tick).to_array(), (end + u * tick).to_array()]));
        }
        drawing.shapes.push(circle(cross, 0.0014 * scale));
        let text = if step.is_finite() { format!("({}) Ø{}-{}", marked(shown), mm(shown.diameter), mm(step)) } else { format!("({}) Ø{}", marked(shown), mm(shown.diameter)) };
        drawing.notes.push(((cross + DVec2::splat(letter * 0.5)).to_array(), text));
    }
    if let Some(pin) = rows.iter().find(|r| r[0].cage == Some(CagePart::Pin) && r[0].cross) {
        let at = pin[0].b + up + DVec2::new(letter * 0.5, 0.0);
        drawing.notes.push((at.to_array(), format!("({}) {} Ø{}", marked(&pin[0]), words[2], mm(pin[0].diameter))));
    }
    // the bars a section cuts, those that lie close together as one: "4Ø20"
    let named = |mut cut: Vec<(f64, NetBar)>| {
        cut.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut texts: Vec<(f64, f64, usize, f64, usize)> = Vec::new();
        for (at, b) in cut {
            match texts.last_mut() {
                Some((_, to, n, d, _)) if at - *to < 1.5 * letter && *d == b.diameter => (*to, *n) = (at, *n + 1),
                _ => texts.push((at, at, 1, b.diameter, marked(&b))),
            }
        }
        texts.into_iter().map(|(from, to, n, d, m)| ((from + to) / 2.0, format!("({m}) {n}Ø{}", mm(d)))).collect::<Vec<_>>()
    };
    let (Some(first), Some((from, to, _))) = (openings.iter().min_by(|a, b| a.along.total_cmp(&b.along)), frame.side) else { return drawing };
    // upright through the first opening, looking back to its start and no further than its side:
    // the strips over it and under it
    let look = LOOK.min(first.width - 0.06).max(0.02);
    let through = first.along + (first.width / 2.0 - OFF_MIDDLE * scale).max(look + 0.01);
    let along = (DVec2::from(to) - DVec2::from(from)).normalize_or_zero();
    let near = DVec2::from(from) + along * (frame.lo.x + through) + along.perp() * OUT;
    let mut slice = Slice::upright('A', near, along.perp(), thickness, look, (frame.lo.y, frame.hi.y));
    let column: Vec<&bim_core::element::Opening> = openings.iter().filter(|o| o.along < through && o.along + o.width > through).collect();
    let (sill, head) = column.iter().fold((f64::INFINITY, 0.0f64), |(a, b), o| (a.min(o.sill), b.max(o.sill + o.height)));
    for (lo, hi) in [(0.0, sill), (head, frame.hi.y - frame.lo.y)] {
        let inside = |b: &&NetBar| b.a.y >= lo && b.b.y <= hi && b.a.x.min(b.b.x) < through && b.a.x.max(b.b.x) > through;
        let cut = bars.iter().filter(|b| b.cage == Some(CagePart::Lying)).filter(inside);
        for (y, text) in named(cut.map(|b| (b.a.y, *b)).collect()) {
            slice.notes.push(([slice.hi.x + letter, y - letter / 2.0 + up.y], text));
        }
    }
    slice.chains.push(vec![[slice.hi.x, slice.lo.y], [slice.lo.x, slice.lo.y]]);
    slice.reach.x += letter * 8.0;
    drawing.slices.push(slice);
    // level halfway up that opening: the piers
    let look = LOOK.min(first.height / 2.0 - 0.01).max(0.02);
    let at = first.sill + first.height / 2.0;
    let Some(mut slice) = Slice::level('B', frame, frame.lo.y + at, look) else { return drawing };
    slice.over = true;
    let mut start = 0.0;
    let mut holes: Vec<(f64, f64)> = openings.iter().filter(|o| o.sill < at && o.sill + o.height > at).map(|o| (o.along, o.along + o.width)).collect();
    let length = frame.hi.x - frame.lo.x;
    holes.push((length, length));
    holes.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (from, to) in holes {
        if from - start > 0.01 {
            // what they are, a line for each diameter
            let mut kinds: Vec<(f64, usize, usize)> = Vec::new();
            for b in bars.iter().filter(|b| b.cage == Some(CagePart::Standing) && b.a.x >= start && b.b.x <= from && b.a.y.min(b.b.y) < at && b.a.y.max(b.b.y) > at) {
                match kinds.iter_mut().find(|k| k.0 == b.diameter) {
                    Some(k) => k.1 += 1,
                    None => kinds.push((b.diameter, 1, marked(b))),
                }
            }
            for (k, (d, n, m)) in kinds.iter().enumerate() {
                slice.notes.push(([frame.lo.x + start, slice.hi.y + letter * (0.8 + 1.6 * k as f64)], format!("({m}) {n}Ø{}", mm(*d))));
            }
        }
        start = f64::max(start, to);
    }
    slice.reach.y += letter * 5.0;
    drawing.slices.push(slice);
    drawing
}

/// A view on the sheet of an element: what its drawing shows, and the point of it that stands at
/// `at` on the paper.
struct Part {
    view: String,
    crop: ([f64; 2], [f64; 2]),
    origin: DVec2,
    at: DVec2,
    caption: String,
}

impl App {
    /// What `e` is, for its drawing: what each thing is called and what it is, and whether the text
    /// block names it.
    fn element_data(&self, e: &Element, shape: &Shape, frame: &Frame, l: Language) -> Vec<(&'static str, String, bool)> {
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let kind = match shape {
            Shape::Planar(p) => p.build_up.as_ref().map(|b| self.library.name(&b.id, lang).unwrap_or_else(|| b.id.clone())),
            Shape::System(s) => s.system_type.as_ref().map(|t| self.library.system_name(&t.id, lang).unwrap_or_else(|| t.id.clone())),
            Shape::Linear(m) => Some(m.profile.name()),
            _ => None,
        };
        let mm = |v: f64| format!("{}", (v * 1000.0).round() as i64);
        let mut data = Vec::new();
        if let Some(mark) = &e.mark {
            let number = self.modeller.model.iter().filter(|o| o.mark.as_ref() == Some(mark) && o.class() == e.class()).count();
            data.push((l.text("Merk", "Mark"), format!("{mark} · {number}×"), true));
        }
        data.push((l.text("Element", "Element"), e.name.clone(), false));
        data.extend(kind.map(|kind| (l.text("Type", "Type"), kind, false)));
        data.push((l.text("Afmetingen", "Dimensions"), format!("{} × {} × {} mm", mm(frame.sizes[0]), mm(frame.sizes[1]), mm(frame.sizes[2])), false));
        if let Some(grade) = &e.grade {
            data.push((l.text("Sterkteklasse", "Grade"), grade.clone(), true));
        }
        if frame.volume > 0.0 {
            data.push((l.text("Volume", "Volume"), format!("{:.3} m³", frame.volume), true));
        }
        if let Some(weight) = self.element_weight(e) {
            data.push((l.text("Gewicht", "Weight"), format!("{weight:.0} kg"), true));
        }
        if let Some(Ok(bars)) = crate::app::common::bars::bars_of(&self.modeller.model, e) {
            // as the bending shop makes them: cut to their centre lines, long ones in pieces that lap
            let rules = self.document.bar_rules().in_concrete(e.grade.as_deref());
            let weight: f64 = bars.iter().flat_map(|b| b.pieces(&rules)).map(|(piece, count)| piece.weight() * f64::from(count)).sum();
            let what = match (&e.reinforcement, &e.nets) {
                (Some(r), _) => crate::app::common::bars::bars_text(r),
                (_, Some(n)) => crate::app::common::bars::nets_text(n, matches!(shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) && !self.modeller.model.openings_of(e.id).is_empty(), l.text("onder", "bottom"), l.text("boven", "top")),
                _ => String::new(),
            };
            if !what.is_empty() {
                data.push((l.text("Wapening", "Reinforcement"), what, true));
            }
            for area in &e.bar_areas {
                let net = |n: bim_core::reinforcement::Net, word| format!("Ø{}-{} {word}", mm(n.diameter), mm(n.spacing));
                let nets: Vec<String> = area.bottom.map(|n| net(n, l.text("onder", "bottom"))).into_iter().chain(area.top.map(|n| net(n, l.text("boven", "top")))).collect();
                data.push((l.text("Vlakwapening", "Area reinforcement"), format!("{}: {}", area.name, nets.join(", ")), true));
            }
            data.push((l.text("Wapeningsstaal", "Reinforcing steel"), format!("{weight:.0} kg"), true));
        }
        data
    }

    /// `frame` of `e` as long as it is made: its connections make a member shorter.
    fn as_made(&self, e: &Element, shape: &Shape, frame: &Frame) -> Frame {
        let mut made = frame.clone();
        let ends = ends(shape, frame, &self.modeller.model.tongues(e.id));
        if ends.to - ends.from != frame.hi.x - frame.lo.x {
            made.sizes[0] = ends.to - ends.from;
            made.volume = self.made_volume(e).unwrap_or(frame.volume);
        }
        made
    }

    /// The rows of the table that says what element `id` is.
    pub fn element_rows(&self, id: bim_core::ElementId, l: Language) -> Vec<[String; 2]> {
        let model = &self.modeller.model;
        let Some(e) = model.get(id) else { return Vec::new() };
        let mut shape = e.shape_in_project(&model.grid);
        if let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. }) = &mut shape {
            p.openings = model.openings_of(e.id);
        }
        let Some(frame) = frame(&shape).map(|f| standing_as_made(&shape, f, &model.tongues(e.id))) else { return Vec::new() };
        let mut rows: Vec<[String; 2]> = self.element_data(e, &shape, &self.as_made(e, &shape, &frame), l).into_iter().map(|(what, is, _)| [what.to_string(), is]).collect();
        rows.extend(coupling(model, e.id, &frame).text(l).into_iter().map(|text| [l.text("Aansluiting", "Coupling").to_string(), text]));
        rows
    }

    /// What one piece of a concrete or steel element weighs (kg), its recesses taken off; its bars
    /// count with the concrete. None for what is made of something else.
    fn element_weight(&self, e: &Element) -> Option<f64> {
        let grade = e.grade.as_deref()?;
        let density = if grade.starts_with('C') && grade.contains('/') { 2500.0 } else if grade.starts_with('S') { 7850.0 } else { return None };
        self.made_volume(e).map(|volume| volume * density)
    }

    /// The volume of an element as it is made (m³), its recesses taken off; its bars count with
    /// the concrete. None for one without solids.
    fn made_volume(&self, e: &Element) -> Option<f64> {
        let parts = self.modeller.model.evaluate(e.id).ok()?;
        let volume: f64 = parts.iter().filter(|p| p.class != bim_core::reinforcement::BAR_CLASS).map(|p| p.solid.volume()).sum();
        (volume > 0.0).then_some(volume)
    }

    /// The place of the modelled elements among the models shown, as their keys have it.
    pub fn modelled_entry(&self) -> u32 {
        if self.models.len() <= 1 { 0 } else { self.models.iter().position(|m| Some(m.model.id) == self.modeller.shown).unwrap_or(0) as u32 }
    }

    /// The bars of a member, or a slab's or a wall's nets, in the drawing of `e` at 1 : `scale`.
    fn drawn_bars(&self, e: &Element, shape: &Shape, frame: &Frame, scale: f64, mark: usize, l: Language) -> Option<BarDrawing> {
        let words = match shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => [l.text("net links", "left net"), l.text("net rechts", "right net"), l.text("hrspld", "hairpins"), l.text("stekken", "starters"), "", ""],
            _ => [l.text("ondernet", "bottom net"), l.text("bovennet", "top net"), l.text("hrsp", "hairpins"), l.text("bijleg", "extra"), l.text("onder", "bottom"), l.text("boven", "top")],
        };
        let model = &self.modeller.model;
        bar_drawing(e, shape, frame, scale, mark, &model.tongues(e.id))
            .or_else(|| net_drawing(e, shape, frame, scale, &model.openings_of(e.id), mark, words, model.footing_of(e).as_ref()))
    }

    /// What the elevation or the plan `path` of an element's own drawing shows of its
    /// reinforcement at 1 : `scale`, from the model as it is: every bar of a member or of a wall
    /// with cages, along the line its solid in 3D is made along; of nets the bar shown of each
    /// row; the lines rows are spread along, the ducts and the starter bars of its connections.
    /// The view says whether bars are lines or as thick as they are, the nearer over the farther,
    /// and whether they are coloured by their diameter or their kind; its drawing template may
    /// leave out a bar or give it a pen and a colour (see [`App::bar_look`]).
    /// Nothing for another view, or an element of `without`.
    pub fn element_bars(&self, path: &str, without: &std::collections::HashSet<u64>, scale: f64) -> ElementBars {
        let shown = self.document.view_presentation(path);
        let from_above = shown["from_above"] == true;
        let Some(id) = shown["element"].as_u64().filter(|id| (shown["bars"] == true || from_above) && !without.contains(id)) else { return Default::default() };
        let model = &self.modeller.model;
        let Some(e) = model.get(bim_core::ElementId(id)) else { return Default::default() };
        let mut shape = e.shape_in_project(&model.grid);
        if let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. }) = &mut shape {
            p.openings = model.openings_of(e.id);
        }
        let Some(frame) = frame(&shape).map(|f| standing_as_made(&shape, f, &model.tongues(e.id))) else { return Default::default() };
        // the element's own drawing in the view, wherever that looks from
        let plane = self.document.section(path).map(|s| s.plane());
        let place = |p: DVec3| match (&plane, frame.side) {
            (Some(plane), Some((from, to, _))) => {
                let from = DVec2::from(from);
                let along = (DVec2::from(to) - from).normalize_or_zero();
                let at = from + along * p.x + along.perp() * p.z;
                DVec3::from(plane.seen([at.x, at.y, p.y]))
            }
            _ => p,
        };
        let coupled = coupling(model, e.id, &frame);
        if from_above {
            return ElementBars { plain: coupled.rounds(&frame, place), ..Default::default() };
        }
        let drawing = self.drawn_bars(e, &shape, &frame, scale, 1, Language::Dutch);
        let placed = |b: SeenBar| SeenBar { a: place(b.a), b: place(b.b), ..b };
        // each with its kind, and whether it is dashed as a line
        let mut bars: Vec<Picked> = coupled.bars(&frame, scale).into_iter().map(|b| Picked { bar: placed(b), kind: BarKind::Extra, dashed: false }).collect();
        bars.extend(drawing.iter().flat_map(|d| &d.picked).map(|p| Picked { bar: placed(p.bar), ..*p }));
        if let Some(plane) = plane.filter(|_| drawing.as_ref().map_or(e.reinforcement.is_some(), |d| d.every)) {
            let seen = |p: DVec3| DVec3::from(plane.seen(p.to_array()));
            bars.extend(self.rebar_lines(Some(id)).into_iter().map(|(_, l)| Picked { bar: SeenBar { a: seen(l.a), b: seen(l.b), diameter: l.diameter }, kind: l.kind, dashed: false }));
        }
        // what the view leaves out covers nothing
        let mut looks = Vec::new();
        bars.retain(|b| {
            let look = self.bar_look(path, e, b, scale);
            looks.extend(look);
            look.is_some()
        });
        let own: Vec<SeenBar> = bars.iter().map(|b| b.bar).collect();
        let lines = if self.bars_as_lines(path) { bar_lines(&own) } else { seen_bars(&own) };
        let mut out = ElementBars::default();
        for ((bar, (faint, ink)), lines) in bars.iter().zip(looks).zip(lines) {
            let lines = if bar.dashed && self.bars_as_lines(path) { lines.into_iter().flat_map(|line| dashes(line, scale)).collect() } else { lines };
            out.add(lines, faint, ink);
        }
        let flat = |p: [f64; 2]| place(DVec3::new(p[0], p[1], 0.0)).truncate().as_vec2().to_array();
        let drawn = drawing.iter().flat_map(|d| d.lines.iter().chain(d.shapes.iter().flat_map(|(_, s)| s))).copied();
        out.plain.extend(drawn.chain(coupled.lines(&frame, scale)).map(|[a, b]| [flat(a), flat(b)]));
        out
    }

    /// Whether view `path` shows its element's bars as lines, else as thick as they are: as it was
    /// set, else lines for nets, of which one bar of each row is drawn.
    pub fn bars_as_lines(&self, path: &str) -> bool {
        let shown = self.document.view_presentation(path);
        match shown["bar_look"].as_str() {
            Some(look) => look == "lines",
            None => shown["element"].as_u64().and_then(|id| self.modeller.model.get(bim_core::ElementId(id))).is_some_and(|e| e.nets.is_some_and(|n| n.cages.is_none())),
        }
    }

    /// How view `path` draws `bar` of `e`: faint or not, and its pen and colour; `None`: not at
    /// all. A rule of its drawing template takes a bar as an `IfcReinforcingBar` of type "Ø16"
    /// with the properties `Diameter` (16), `Kind` (stirrup; also `Soort`, beugel) and `Element`
    /// (the name of what it lies in). What that gives stands over the view's own colours.
    fn bar_look(&self, path: &str, e: &Element, bar: &Picked, scale: f64) -> Option<(bool, Ink)> {
        let (nl, en, by_kind) = kind_colour(bar.kind);
        let own = match self.document.view_presentation(path)["bar_colours"].as_str() {
            Some("diameter") => Some(diameter_colour(bar.bar.diameter)),
            Some("kind") => Some(by_kind),
            _ => None,
        };
        let pile = self.view_pile(path);
        if pile.is_empty() {
            return Some((false, Ink { color: own, width: None }));
        }
        let mm = format!("{}", (bar.bar.diameter * 1000.0).round());
        let look = layered_look(&pile, &Described {
            class: bim_core::reinforcement::BAR_CLASS.to_string(),
            name: e.name.clone(),
            type_name: format!("Ø{mm}"),
            code: String::new(),
            props: [("Diameter", mm.as_str()), ("Kind", en), ("Soort", nl), ("Element", &e.name)].map(|(k, v)| (k.to_string(), v.to_string())).to_vec(),
        });
        let width = look.beyond.as_deref().and_then(|key| self.standard.pen(key)).map(|pen| pen.width_at(scale as u32) as f32);
        (!look.hidden).then_some((look.faint, Ink { color: look.colour.or(own), width }))
    }

    /// Shows the bars of the element drawing `path` as lines or as thick as they are (`bar_look`:
    /// "lines", "thick"), or coloured by something (`bar_colours`: "diameter", "kind", or empty).
    pub(crate) fn set_bar_look(&mut self, path: &str, key: &str, value: &str) {
        if self.document.view_presentation(path)["bars"] == true {
            self.present(path, key, value.into());
            self.view_changed(path);
        }
    }

    /// Makes the element drawing of the one element selected and shows its sheet: a view of the
    /// element alone with its dimensions and its text block, on a sheet named after it.
    pub fn element_drawing(&mut self, l: Language) {
        // a whole group picked: the drawing of the group (see `assembly_drawing`)
        let picked = self.selected_modelled();
        if let Some(group) = picked.first().and_then(|id| self.modeller.model.group_of(*id)).filter(|g| g.members.len() == picked.len() && picked.iter().all(|id| g.members.contains(id))) {
            let id = group.id;
            return self.assembly_drawing(id, l);
        }
        let mut drawn = Vec::new();
        for e in self.pieces_to_draw() {
            // a drawing of it from before its sections were views of their own is made again
            let outdated = self.document.sheets().iter().map(|s| s.path.clone()).find(|s| self.drawn_element(s) == Some((e.id, true)));
            match outdated {
                Some(sheet) => {
                    self.remake_drawing(&sheet, l);
                    drawn.push(sheet);
                }
                None => drawn.extend(self.draw_element(&e, None, l)),
            }
        }
        if let Some(first) = drawn.first() {
            self.tag_plans();
            self.open_doc_sheet(first);
        }
    }

    /// The elements selected that a drawing can be made of, one of every mark among them.
    pub fn pieces_to_draw(&self) -> Vec<Element> {
        let mut marks = std::collections::HashSet::new();
        self.selected_modelled().iter().filter_map(|id| self.modeller.model.get(*id))
            .filter(|e| frame(&e.shape_in_project(&self.modeller.model.grid)).is_some())
            .filter(|e| e.mark.as_ref().is_none_or(|m| marks.insert((e.class(), m.clone()))))
            .cloned().collect()
    }

    /// The element sheet `path` is the drawing of, and whether it was made before the sections and
    /// the tables of a drawing were views of their own: such a view names its element only by what
    /// it is called.
    pub fn drawn_element(&self, path: &str) -> Option<(bim_core::ElementId, bool)> {
        let sheet = self.document.sheet(path)?;
        sheet.views.iter().find_map(|v| {
            let data = self.document.view_presentation(&v.plan);
            if let Some(id) = data["element"].as_u64() {
                return self.modeller.model.get(bim_core::ElementId(id)).filter(|e| frame(&e.shape_in_project(&self.modeller.model.grid)).is_some()).map(|e| (e.id, false));
            }
            let name = self.document.view_name(&v.plan)?;
            let of = DRAWING_WORDS.iter().find_map(|word| name.strip_prefix(word)?.strip_prefix(' '))?;
            let numbered = of.rsplit_once(" (").filter(|(_, n)| n.strip_suffix(')').is_some_and(|n| n.parse::<u32>().is_ok())).map(|(of, _)| of);
            let named = |name: &str| self.modeller.model.iter().find(|e| e.name == name && frame(&e.shape_in_project(&self.modeller.model.grid)).is_some());
            named(of).or_else(|| named(numbered?)).map(|e| (e.id, true))
        })
    }

    /// Makes the drawing on sheet `path` again from its element as it is now: the views of it that
    /// stand there give way to new ones. The sheet keeps its number and what its title block says,
    /// and whatever else was placed on it.
    pub fn remake_drawing(&mut self, path: &str, l: Language) {
        let Some((id, _)) = self.drawn_element(path) else { return };
        let (Some(e), Some(sheet)) = (self.modeller.model.get(id).cloned(), self.document.sheet(path).cloned()) else { return };
        let mut old = Vec::new();
        for view in sheet.views {
            let data = self.document.view_presentation(&view.plan);
            let own = data["element"].as_u64() == Some(id.0)
                || data["element"].is_null() && self.document.view_name(&view.plan).is_some_and(|n| DRAWING_WORDS.iter().any(|w| n.strip_prefix(w).is_some_and(|n| n.trim_start().starts_with(&e.name))));
            if own {
                old.push(view.plan);
            }
        }
        for view in &old {
            // (they come back as one drawing with a step taken back)
            if self.document.view_presentation(view)["drawing"].is_null() {
                self.present(view, "drawing", old[0].as_str().into());
            }
            self.close_plan(view);
            if !self.document.remove_section(view) {
                self.document.remove_plan(view);
            }
            self.cuts.remove(view.as_str());
        }
        self.cut_epoch += 1;
        if self.draw_element(&e, Some(path), l).is_some() {
            self.tag_plans();
            self.open_doc_sheet(path);
        }
    }

    /// Draws `e` on the sheet `onto`, or on a new one named after it, and gives that; none for what
    /// has no drawing.
    fn draw_element(&mut self, e: &Element, onto: Option<&str>, l: Language) -> Option<String> {
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        // the doors and windows standing in a wall open it as its own openings do
        if let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. }) = &mut shape {
            p.openings = self.modeller.model.openings_of(e.id);
        }
        let frame = standing_as_made(&shape, frame(&shape)?, &self.modeller.model.tongues(e.id));
        let called = e.mark.as_ref().unwrap_or(&e.name).clone();
        let reinforced = e.reinforcement.is_some() || e.plate_bars().is_some();
        let word = if reinforced { l.text("Wapeningstekening", "Reinforcement drawing") } else { l.text("Elementtekening", "Element drawing") };
        let mut name = format!("{word} {called}");
        let mut n = 1;
        while self.document.sections().iter().any(|s| s.name == name) || self.document.plans().iter().any(|p| p.name == name) {
            n += 1;
            name = format!("{word} {called} ({n})");
        }
        let view = match frame.side {
            Some((from, to, depth)) => self.document.add_section_of(SectionKind::Elevation, &name, from, to, depth),
            None => {
                let level = e.level.clone().or_else(|| self.document.levels().first().map(|l| l.path.clone()));
                let plan = level.and_then(|level| self.document.add_plan_of(&level, PlanKind::Floor, word));
                if let Some(plan) = &plan {
                    self.document.set_view_name(plan, &name);
                }
                plan
            }
        };
        let view = view?;
        let mut scale = scale_for(frame.hi - frame.lo);
        let mark = if e.mark.is_some() { 1 } else { self.first_mark(e.id) };
        let tongues = self.modeller.model.tongues(e.id);
        let ends = ends(&shape, &frame, &tongues);
        // the ducts and starter bars of its connections with what stands under and on it
        let coupled = coupling(&self.modeller.model, e.id, &frame);
        // a level member with halved ends or bars out of its top is seen from above too
        let above = match &shape {
            Shape::Linear(l) if (l.end.z - l.start.z).abs() < 1e-6 && !(ends.cuts.is_empty() && coupled.starters.is_empty()) => {
                l.profile.profile().ok().map(|profile| (profile, dowels(&self.modeller.model, e.id, &frame, &ends)))
            }
            _ => None,
        };
        let draw = |scale: f64| self.drawn_bars(e, &shape, &frame, scale, mark, l).map(|mut b| {
            b.slices.extend(above.as_ref().and_then(|(profile, bars)| Slice::seen_from_above(&frame, &ends, profile, bars, scale)));
            b
        });
        let mut bars = draw(scale);
        if let Some(b) = bars.as_ref().filter(|b| !b.slices.is_empty()) {
            // with sections beside it and over it, the scale leaves room for them
            let room = |b: &BarDrawing, scale: f64| b.room(ends.to - ends.from, frame.hi.y - frame.lo.y, scale);
            let mut fits = scale_for(room(b, scale));
            // the steps of a section and small bars are read at 1 : 20, on larger paper
            if fits > CAGE_SCALE && (b.fine || e.mark.is_some()) {
                let large = draw(CAGE_SCALE).map(|b| room(&b, CAGE_SCALE) / CAGE_SCALE);
                if large.is_some_and(|r| r.x <= CAGE_ROOM[0] && r.y <= CAGE_ROOM[1]) {
                    fits = CAGE_SCALE;
                }
            }
            scale = fits;
            bars = draw(scale);
        }
        self.document.set_view_scale(&view, scale);
        let step = scale * STEP;
        let (lo, hi) = (frame.lo, frame.hi);
        if let Some(b) = &bars {
            for (at, text) in &b.notes {
                self.document.add_note(&view, *at, text);
            }
        }
        // a dimension's line lies to the left of the way it is measured, a step from its points:
        // along the foot it is measured from the end back, so its line lies under the element
        // along its foot: through its openings and its cut ends, then its whole length
        let mut rows = 1.0;
        if !frame.across.is_empty() || !ends.cuts.is_empty() {
            let mut at = vec![ends.from, ends.to];
            at.extend(frame.across.iter().map(|a| lo.x + a));
            at.extend(&ends.cuts);
            let points = once(at).into_iter().rev().map(|x| [x,lo.y]).collect::<Vec<_>>();
            self.document.add_dimension_chain(&view, &points);
            rows = 2.0;
        }
        // through its ducts, and over it through its starter bars
        let chain = |ends: [f64; 2], places: &[f64], y: f64| -> Vec<[f64; 2]> {
            once(places.iter().copied().chain(ends).collect()).into_iter().map(|x| [x, y]).collect()
        };
        if !coupled.ducts.is_empty() {
            let mut points = chain([ends.from, ends.to], &coupled.ducts, lo.y - (rows - 1.0) * step);
            points.reverse();
            self.document.add_dimension_chain(&view, &points);
            rows += 1.0;
        }
        let over = if coupled.starters.is_empty() {
            hi.y
        } else {
            let y = coupled.over(&frame, scale);
            self.document.add_dimension_chain(&view, &chain([ends.from, ends.to], &coupled.starters, y));
            y + step
        };
        self.document.add_dimension(&view, [ends.to, lo.y - (rows - 1.0) * step], [ends.from, lo.y - (rows - 1.0) * step]);
        // down its end, through the cut there
        if !ends.last.is_empty() {
            let points = once([lo.y, hi.y].into_iter().chain(ends.last.iter().copied()).collect()).into_iter().rev().map(|y| [ends.to, y]).collect::<Vec<_>>();
            self.document.add_dimension_chain(&view, &points);
        }
        // up its start: through its first opening or its cut, then its whole height
        let mut columns = 1.0;
        if !frame.up.is_empty() || !ends.first.is_empty() {
            let mut at = vec![lo.y, hi.y];
            at.extend(&frame.up);
            at.extend(&ends.first);
            let points = once(at).into_iter().map(|y| [ends.from, y]).collect::<Vec<_>>();
            self.document.add_dimension_chain(&view, &points);
            columns = 2.0;
        }
        self.document.add_dimension(&view, [ends.from - (columns - 1.0) * step, lo.y], [ends.from - (columns - 1.0) * step, hi.y]);
        // what it is, under the dimensions: in tables of their own, or in lines of text
        let top = lo.y - (rows + 2.0) * step;
        let tables = if reinforced { self.element_tables(&name, e, scale, l) } else { Vec::new() };
        let mut low = top;
        if tables.is_empty() {
            let line = scale * NOTE_HEIGHT * 1.6;
            let mut text: Vec<String> = self.element_data(e, &shape, &self.as_made(e, &shape, &frame), l).into_iter().map(|(what, is, named)| if named { format!("{what}: {is}") } else { is }).collect();
            text.extend(coupled.text(l));
            for (k, row) in text.iter().enumerate() {
                self.document.add_note(&view, [lo.x, top - (k + 1) as f64 * line], row);
            }
            low -= (text.len() + 1) as f64 * line;
        }
        let crop = ([ends.from - (columns + 2.0) * step, low], [hi.x.max(ends.to) + 2.0 * step, over + 2.0 * step]);
        self.document.set_crop(&view, Some(crop));
        // (a plan of the model shows no marks of an element's own drawing)
        self.present(&view, "element", e.id.0.into());
        // its bars and its ducts are those of the model, looked up whenever the view is drawn
        self.present(&view, "bars", true.into());
        if reinforced {
            self.present(&view, "grids", false.into());
        }
        // the element alone: the others of the model are hidden in its views (those drawn later
        // are not, as in any view)
        let entry = self.modelled_entry();
        let others: std::sync::Arc<crate::units::UnitKeySet> = std::sync::Arc::new(
            self.modeller.model.iter().filter(|o| o.id != e.id).map(|o| crate::units::UnitKey::Element(crate::model::ElementKey { model: entry, source: o.id.0 })).collect(),
        );
        self.document.set_view_hidden(&view, others.clone());
        // its sections, each at its place beside or over the elevation, which shows their marks
        let point = |p: [f64; 2]| DVec2::from(p);
        let seen = if frame.side.is_some() { l.text("Aanzicht", "Elevation") } else { l.text("Plattegrond", "Plan") };
        let mut parts = vec![Part { view: view.clone(), crop, origin: lo, at: DVec2::ZERO, caption: seen.to_string() }];
        let mut marks = Vec::new();
        for slice in bars.iter().flat_map(|b| &b.slices) {
            let span = if slice.level.is_some() { (lo.x, hi.x) } else { (lo.y, hi.y) };
            let Some(part) = self.slice_view(&name, e.id, slice, span, scale, l) else { continue };
            self.document.set_view_hidden(&part.view, others.clone());
            if !slice.top {
                marks.push(part.view.clone());
            }
            // the first corner of the element in it straight over or beside that in the elevation
            let (own, all) = ((point(part.crop.0) - part.origin) / scale, (point(crop.1) - lo) / scale);
            let at = if slice.over { DVec2::new(0.0, all.y + BETWEEN + CAPTION - own.y) } else { DVec2::new(all.x + BETWEEN - own.x, 0.0) };
            parts.push(Part { at, ..part });
        }
        let sheet = match onto {
            Some(sheet) => {
                // (its title is the drawing's, unless it was given one)
                if self.document.sheet(sheet).is_some_and(|s| DRAWING_WORDS.iter().any(|w| s.name.starts_with(w))) {
                    self.document.set_title_value(sheet, bim_library::house::Field::Title, name.clone());
                }
                sheet.to_string()
            }
            None => self.document.add_sheet(&name),
        };
        for made in parts.iter().map(|p| &p.view).chain(&tables) {
            self.present(made, "drawing", view.as_str().into());
        }
        if parts.len() > 1 {
            self.present(&view, "section_marks", serde_json::json!(marks));
        }
        // the tables beside each other under the elevation, in line with where the element starts
        let mut from = DVec2::new((crop.0[0] - lo.x) / scale, (low - lo.y) / scale - BETWEEN - CAPTION);
        from.x = from.x.max(0.0);
        for table in tables {
            let Some((_, Some(crop))) = self.document.view_marks(&table) else { continue };
            parts.push(Part { view: table, crop, origin: DVec2::ZERO, at: from, caption: String::new() });
            from.x += (crop.1[0] - crop.0[0]) / scale + BETWEEN;
        }
        if parts.len() > 1 {
            self.lay_out(&sheet, &parts, scale);
        } else {
            // on A3, or the smallest larger paper it fits on
            let fits = |paper: &[f64; 2]| (0..2).all(|i| (crop.1[i] - crop.0[i]) / scale + EDGE[i] <= paper[i]);
            if let Some(paper) = PAPERS.map(|(_, size)| size).into_iter().filter(|p| p[0] >= A3_LANDSCAPE[0]).find(fits) {
                self.document.set_paper(&sheet, paper);
            }
            if let Some(i) = self.document.place_plan(&sheet, &view) {
                self.document.set_scale(&sheet, i, scale);
                // a placed view stands on the middle of all it cuts: moved so that what the crop
                // keeps is in the middle of the paper
                if let ([item], Some(paper)) = (&self.layout_items(std::slice::from_ref(&view))[..], self.document.sheet(&sheet).map(|s| s.paper)) {
                    let at = [paper[0] / 2.0 - (item.lo[0] + item.hi[0]) / 2.0 / scale, paper[1] / 2.0 - (item.lo[1] + item.hi[1]) / 2.0 / scale];
                    self.document.put_placed(&sheet, i, at);
                }
            }
        }
        Some(sheet)
    }

    /// The tables of reinforced element `e` in the drawing `name`: what it is, and the bending
    /// schedule of its bars. Each is a view of its own that shows nothing of the model. None in a
    /// project without levels, which a floor plan stands on.
    fn element_tables(&mut self, name: &str, e: &Element, scale: f64, l: Language) -> Vec<String> {
        let Some(level) = e.level.clone().filter(|v| self.document.levels().iter().any(|l| l.path == *v)).or_else(|| self.document.levels().first().map(|l| l.path.clone())) else { return Vec::new() };
        let mut made = Vec::new();
        for (of, word) in [("element", l.text("Elementgegevens", "Element data")), ("bars", l.text("Buigstaat", "Bar schedule"))] {
            let title = format!("{name} · {word}");
            let Some(view) = self.document.add_plan_of(&level, PlanKind::Floor, &title) else { continue };
            self.document.set_view_name(&view, &title);
            self.document.set_view_scale(&view, scale);
            self.document.set_view_presentation(&view, serde_json::json!({ "schedule": { "of": of, "element": e.id.0 }, "element": e.id.0, "grids": false, "section_marks": false, "sheet_caption": false }));
            made.push(view);
        }
        // (their rows, and how large they are)
        self.tag_plans();
        made
    }

    /// Makes the view of `slice` of element `id` in the drawing `name`: it cuts the model, and has
    /// what the bars are and the sizes written in it. Its mark runs over `span` of the elevation.
    fn slice_view(&mut self, name: &str, id: bim_core::ElementId, slice: &Slice, span: (f64, f64), scale: f64, l: Language) -> Option<Part> {
        let word = if slice.top { l.text("Bovenaanzicht", "Top view").to_string() } else { format!("{} {m}-{m}", l.text("Doorsnede", "Section"), m = slice.mark) };
        let view = self.document.add_section_of(SectionKind::Section, &format!("{name} · {word}"), slice.from, slice.to, slice.depth)?;
        if let Some(z) = slice.level {
            self.document.set_section_level(&view, z);
        }
        self.document.set_view_scale(&view, scale);
        for (key, value) in [
            ("mark", slice.mark.to_string().into()),
            ("mark_span", serde_json::json!([span.0 - RUN_ON * scale, span.1 + RUN_ON * scale])),
            ("element", id.0.into()),
            ("grids", false.into()),
            // its bars are what it is about: the concrete stays white in its outline
            ("drawingStyle", serde_json::json!({"hatched": false})),
        ] {
            self.present(&view, key, value);
        }
        if slice.top {
            self.present(&view, "from_above", true.into());
        }
        for (at, text) in &slice.notes {
            self.document.add_note(&view, *at, text);
        }
        for points in &slice.chains {
            self.document.add_dimension_chain(&view, points);
        }
        // its sizes follow the element
        self.hold_drawing(&view, &[id]);
        let step = scale * STEP;
        let (foot, side) = (!slice.chains.is_empty(), slice.chains.len() > 1);
        let crop = (
            [slice.left.min(slice.lo.x) - if side { 2.0 } else { 0.5 } * step, slice.lo.y - if foot { 2.0 } else { 0.5 } * step],
            [slice.reach.x.max(slice.hi.x) + 0.5 * step, slice.reach.y.max(slice.hi.y) + 0.5 * step],
        );
        self.document.set_crop(&view, Some(crop));
        Some(Part { view, crop, origin: slice.lo, at: DVec2::ZERO, caption: word })
    }

    /// Lays the views `parts` of an element out on `sheet` as they stand to each other, on the
    /// smallest usual paper from A3 they fit on clear of its title block, each held on the paper
    /// by the first corner of the element in it: so they stay in line when the element changes.
    fn lay_out(&mut self, sheet: &str, parts: &[Part], scale: f64) {
        let boxes = parts.iter().map(|p| (p.at + (DVec2::from(p.crop.0) - p.origin) / scale, p.at + (DVec2::from(p.crop.1) - p.origin) / scale));
        let Some((lo, hi)) = boxes.reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b))) else { return };
        let lo = lo - DVec2::Y * CAPTION;
        for (_, paper) in PAPERS.into_iter().filter(|(_, p)| p[0] >= A3_LANDSCAPE[0]) {
            self.document.set_paper(sheet, paper);
            let (a, b) = self.placement_area(paper);
            if hi.x - lo.x <= b[0] - a[0] && hi.y - lo.y <= b[1] - a[1] {
                break;
            }
        }
        let Some(paper) = self.document.sheet(sheet).map(|s| s.paper) else { return };
        let (a, b) = self.placement_area(paper);
        let shift = (DVec2::from(a) + DVec2::from(b) - lo - hi) / 2.0;
        for part in parts {
            let Some(i) = self.document.place_plan(sheet, &part.view) else { continue };
            self.document.set_scale(sheet, i, scale);
            self.present(&part.view, "origin", serde_json::json!(part.origin.to_array()));
            self.document.put_placed(sheet, i, (part.at + shift).to_array());
            if part.caption.is_empty() {
                continue;
            }
            // its caption is its own, under what it shows, and no frame stands round it
            let foot = (DVec2::from(part.crop.0) - part.origin) / scale - DVec2::Y * CAPTION * 0.6;
            self.present(&part.view, "sheet_caption", false.into());
            // (a table has its title)
            if part.caption.is_empty() {
                continue;
            }
            self.present(&part.view, "caption", serde_json::json!({"text": part.caption, "offset": foot.to_array()}));
        }
    }
}
