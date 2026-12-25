//! Connectors between precast slabs, walls and edge beams, as Dutch details make them: a
//! hammerhead recess or a slot in a hollow-core slab with its coupling bars and its infill,
//! starter bars in grouted ducts between walls, a coupling bar in the joint of two slabs and
//! weld plates over the joint of two walls.
//!
//! What they join is a [`Block`]: an outline in plan between two heights. A slab, a lying floor
//! system, a wall and a straight member are one, whatever they are made of, so a recess goes in
//! a floor of hollow-core slabs as in a single slab.
//!
//! - **Where two blocks meet side by side** ([`meet`]): the two upright faces turned to each
//!   other with the longest stretch in common. A hammerhead, a coupling bar and weld plates lie
//!   along it, from the start of the stretch.
//! - **Where a slab bears** ([`bears`]): its end face that lies over the support below it.
//! - **On a support** ([`Support`]): what lies open over a beam, a nib or a wall between the
//!   floors on it, the upstand beside them and the columns through them is cast full, with bars
//!   along it in stirrups.
//! - The infill is the recess and what runs on from it into the core it opens, as far as the
//!   plug in that core. A recess in a hollow slab lies at the core nearest to where it is asked.

use crate::boolean::{boolean_whole, BooleanOp};
use crate::element::{LinearDef, PartSolid};
use crate::join::{firmly, ring, JoinResult, Member};
use crate::profile::{Profile, ProfileDef};
use crate::reinforcement::{BAR_CLASS, BAR_MATERIAL};
use crate::solid::{Axes, Face, Plane, Solid};
use crate::system::slab_side;
use crate::Refusal;
use bim_library::joint::{Form, Joint, Param as P};
use glam::{DVec2, DVec3};
use std::borrow::Cow;

pub(crate) const PART: &str = "IfcBuildingElementPart";
/// What the recesses and the strips between precast parts are filled with on site.
pub(crate) const IN_SITU: &str = "in-situ-concrete";
const PLATE: &str = "IfcPlate";
/// How far apart two faces may be to be joined.
const REACH: f64 = 0.1;
/// How far a tool is taken past the face it opens.
const PAST: f64 = 0.004;

/// How far past a hammerhead the plugs in its core stand.
const PLUG: f64 = 0.045;
/// How far askew to a side (the cosine of the angle, some 8°) a core may run for a hammerhead
/// along that side to open it.
const ASKEW: f64 = 0.99;
/// How far past a slot the plug in its core stands: there the bar bends down into the core.
const SLOT_PLUG: f64 = 0.21;
/// The core ends without a slot over the support are opened this far, and filled up to a plug.
const OPEN: f64 = 0.1;
const OPEN_PLUG: f64 = 0.09;
/// How steep an end of a slab may lie to its width (one in one) before it is no end but a side,
/// sawn along the slab.
const SAWN: f64 = 1.0;
/// The sides of the polygon the half round of a core is made as.
const ARC: usize = 8;

/// How far apart two walls may stand that are coupled with starter bars, without a floor between
/// them: the joint filled on site between floors that end beside it.
pub(crate) const DUCT_JOINT: f64 = 0.4;

/// What a connector of this module joins: an outline in plan (against the clock) from `bottom`
/// to `top`.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub outline: Vec<DVec2>,
    pub bottom: f64,
    pub top: f64,
    /// The cores in it, halfway its height.
    pub cores: Vec<Core>,
}

/// A core of a hollow slab: a point it runs through, the way it runs, its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Core {
    pub at: DVec2,
    pub along: DVec2,
    pub size: DVec2,
}

/// The section of a core `width` by `height` round `c`, against the clock: round ends up and
/// down where it is higher than wide, round sides where it is wider.
pub(crate) fn core_ring(c: DVec2, width: f64, height: f64) -> Vec<DVec2> {
    let r = width.min(height) / 2.0;
    let straight = DVec2::new(width, height) / 2.0 - r;
    let quarter = ARC / 2;
    let mut ring: Vec<DVec2> = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
        .flat_map(|(q, (x, y))| {
            let corner = c + straight * DVec2::new(x, y);
            (0..=quarter).map(move |i| corner + DVec2::from_angle(std::f64::consts::FRAC_PI_2 * (q as f64 + i as f64 / quarter as f64)) * r)
        })
        .collect();
    // two quarters with nothing straight between them share a point
    ring.dedup_by(|a, b| a.distance(*b) < 1e-9);
    if ring.first().zip(ring.last()).is_some_and(|(a, b)| a.distance(*b) < 1e-9) {
        ring.pop();
    }
    ring
}

/// What floors lie on: its outline and height under them, and what of it stands up beside them.
#[derive(Debug, Clone)]
pub struct Support {
    pub base: Block,
    pub stands: Vec<Block>,
}

impl Support {
    /// A support that is level all over.
    pub fn level(base: Block) -> Self {
        Self { base, stands: Vec::new() }
    }

    /// Member `m`, lying level, under floors from `bottom` to `top`: the highest part of it they
    /// can lie on, and the upstand beside that.
    pub fn of(m: &Member, bottom: f64, top: f64) -> Option<Self> {
        let box_ = Block::of(m)?;
        if m.axes.z.z.abs() > 1e-6 {
            return None;
        }
        if box_.top <= bottom + SEAT {
            return Some(Self::level(box_));
        }
        let along = m.axes.z.truncate();
        let side = along.perp();
        // its section: across, up
        let section: Vec<DVec2> = m.profile.outer().iter().map(|q| m.axes.origin + m.axes.x * q.x + m.axes.y * q.y).map(|p| DVec2::new(p.truncate().dot(side), p.z)).collect();
        let shelf = section.iter().map(|p| p.y).filter(|z| *z <= bottom + SEAT).fold(f64::NEG_INFINITY, f64::max);
        let (s, e) = (along * m.start().truncate().dot(along), along * m.end().truncate().dot(along));
        let strip = |[a, b]: [f64; 2], low: f64, high: f64| Block::new(vec![s + side * a, e + side * a, e + side * b, s + side * b], low, high);
        let under = across(&section, shelf - 1e-3);
        let (a, b) = (under.first()?[0], under.last()?[1]);
        let stands = across(&section, (bottom.max(shelf) + top.min(box_.top)) / 2.0).into_iter().map(|r| strip(r, shelf, box_.top)).collect();
        Some(Self { base: strip([a, b], box_.bottom, shelf), stands })
    }
}

/// How far the underside of a floor may lie under the top of what it lies on.
pub(crate) const SEAT: f64 = 0.02;

/// The stretches of the ring `section` along the level line at `z`.
fn across(section: &[DVec2], z: f64) -> Vec<[f64; 2]> {
    let n = section.len();
    let mut hits: Vec<f64> = (0..n)
        .filter_map(|i| {
            let (a, b) = (section[i], section[(i + 1) % n]);
            ((a.y > z) != (b.y > z)).then(|| a.x + (z - a.y) / (b.y - a.y) * (b.x - a.x))
        })
        .collect();
    hits.sort_by(f64::total_cmp);
    hits.chunks_exact(2).map(|c| [c[0], c[1]]).collect()
}

/// An upright face of a block: from `a` `length` along `t`, its outside to `n`.
#[derive(Debug, Clone, Copy)]
struct Side {
    a: DVec2,
    t: DVec2,
    n: DVec2,
    length: f64,
}

impl Block {
    /// The block of `outline`, whichever way round it is given.
    pub fn new(mut outline: Vec<DVec2>, bottom: f64, top: f64) -> Self {
        let n = outline.len();
        if (0..n).map(|i| outline[i].perp_dot(outline[(i + 1) % n])).sum::<f64>() < 0.0 {
            outline.reverse();
        }
        Self { outline, bottom, top, cores: Vec::new() }
    }

    pub(crate) fn moved(mut self, by: DVec3) -> Self {
        self.outline.iter_mut().for_each(|p| *p += by.truncate());
        self.cores.iter_mut().for_each(|c| c.at += by.truncate());
        Self { bottom: self.bottom + by.z, top: self.top + by.z, ..self }
    }

    /// The strip `width` wide round the line from `start` to `end`.
    pub fn strip(start: DVec2, end: DVec2, width: f64, bottom: f64, top: f64) -> Self {
        let side = (end - start).normalize_or_zero().perp() * width / 2.0;
        Self::new(vec![start - side, end - side, end + side, start + side], bottom, top)
    }

    /// The box round a member that lies level or stands upright; none for a sloping one.
    pub fn of(m: &Member) -> Option<Self> {
        let (lo, hi) = m.profile.outer().iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
        let at = |x: f64, y: f64, z: f64| m.axes.origin + m.axes.x * x + m.axes.y * y + m.axes.z * z;
        let z = m.axes.z.z.abs();
        if z > 1.0 - 1e-6 {
            let outline = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)].map(|(x, y)| at(x, y, 0.0).truncate());
            let (a, b) = (m.start().z, m.end().z);
            return Some(Self::new(outline.to_vec(), a.min(b), a.max(b)));
        }
        if z > 1e-6 {
            return None;
        }
        // lying, one of its axes upright
        let along = m.axes.z.truncate();
        let side = along.perp();
        let corners = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)].map(|(x, y)| at(x, y, 0.0));
        let span = |f: &dyn Fn(DVec3) -> f64| corners.iter().map(|c| f(*c)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let (bottom, top) = span(&|c| c.z);
        let (left, right) = span(&|c| c.truncate().dot(side));
        let s = along * m.start().truncate().dot(along);
        let e = along * m.end().truncate().dot(along);
        let mut block = Self::new(vec![s + side * left, e + side * left, e + side * right, s + side * right], bottom, top);
        // the holes in its section as cores, where it lies as a slab does
        if m.axes.y.z.abs() > 1.0 - 1e-6 {
            block.cores = m
                .profile
                .holes()
                .iter()
                .map(|h| h.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(*q), hi.max(*q))))
                .filter(|(a, b)| ((a.y + b.y) - (lo.y + hi.y)).abs() < 0.01)
                .map(|(a, b)| Core { at: at((a.x + b.x) / 2.0, 0.0, 0.0).truncate(), along: along.normalize_or_zero(), size: b - a })
                .collect();
        }
        Some(block)
    }

    fn height(&self) -> f64 {
        self.top - self.bottom
    }

    fn sides(&self) -> impl Iterator<Item = Side> + '_ {
        let n = self.outline.len();
        (0..n).filter_map(move |i| {
            let (a, b) = (self.outline[i], self.outline[(i + 1) % n]);
            let length = a.distance(b);
            let t = (b - a).try_normalize()?;
            Some(Side { a, t, n: -t.perp(), length })
        })
    }

    /// Where it lies along `d`.
    pub(crate) fn reach(&self, d: DVec2) -> (f64, f64) {
        self.outline.iter().map(|p| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    }

    /// How deep it is behind the point `p` of a face looking to `n`.
    fn behind(&self, p: DVec2, n: DVec2) -> f64 {
        p.dot(n) - self.reach(n).0
    }

    /// The shortest and the longest way through it in plan, along its longest side.
    pub(crate) fn axis(&self) -> Option<(DVec2, DVec2)> {
        let s = self.sides().max_by(|a, b| a.length.total_cmp(&b.length))?;
        Some((s.t, s.n))
    }
}

/// A slab of a floor as it lies: from `left` to `right` across its span, measured from `origin`
/// square to `along` (the way it spans), within the floor's outline `ring` in that frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Plank {
    pub origin: DVec2,
    pub along: DVec2,
    pub left: f64,
    pub right: f64,
    /// Where its cores are, as `left`.
    pub cores: Vec<f64>,
    /// How wide and how high they are.
    pub bore: DVec2,
    pub ring: Vec<DVec2>,
    pub bottom: f64,
    pub top: f64,
}

impl Plank {
    /// Its cores as a block has them.
    pub(crate) fn bores(&self) -> impl Iterator<Item = Core> + '_ {
        self.cores.iter().map(|u| Core { at: self.at(*u, 0.0), along: self.along, size: self.bore })
    }

    fn at(&self, u: f64, v: f64) -> DVec2 {
        self.origin - self.along.perp() * u + self.along * v
    }

    /// Where the line at `u` runs within the floor: from and to, each stretch of it.
    fn runs(&self, u: f64) -> Vec<[f64; 2]> {
        let n = self.ring.len();
        let mut hits: Vec<f64> = (0..n)
            .filter_map(|i| {
                let (a, b) = (self.ring[i], self.ring[(i + 1) % n]);
                ((a.x > u) != (b.x > u)).then(|| a.y + (u - a.x) / (b.x - a.x) * (b.y - a.y))
            })
            .collect();
        hits.sort_by(f64::total_cmp);
        hits.chunks_exact(2).map(|c| [c[0], c[1]]).filter(|[a, b]| b - a > 0.02).collect()
    }

    /// The `n` places `pitch` apart about the slab's middle, each at the core nearest to it.
    fn places(&self, n: usize, pitch: f64, wide: f64) -> Vec<f64> {
        let mid = (self.left + self.right) / 2.0;
        let mut out: Vec<f64> = Vec::new();
        for k in 0..n.max(1) {
            let want = mid + (k as f64 - (n.max(1) - 1) as f64 / 2.0) * pitch;
            let free = self.cores.iter().copied().filter(|c| out.iter().all(|o| (o - c).abs() > wide));
            let at = if self.cores.is_empty() { Some(want) } else { free.min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs())) };
            out.extend(at.filter(|u| u - wide / 2.0 > self.left + 0.02 && u + wide / 2.0 < self.right - 0.02));
        }
        out
    }
}

/// A floor of slabs as the connectors of one floor see it: all of it as one block, the slabs
/// either side of each of its joints, and its slabs.
#[derive(Debug, Clone, Default)]
pub struct Floor {
    pub whole: Option<Block>,
    pub seams: Vec<[Block; 2]>,
    pub planks: Vec<Plank>,
}

impl Floor {
    /// The floor's outer sides that run along its slabs, each with a strip `wide` beside it.
    fn sides(&self, wide: f64) -> Vec<[Block; 2]> {
        let (Some(whole), Some(plank)) = (&self.whole, self.planks.first()) else { return Vec::new() };
        whole
            .sides()
            .filter(|s| s.length > 1.5 && s.t.dot(plank.along).abs() > 0.94)
            .map(|s| {
                let (a, b) = (s.a, s.a + s.t * s.length);
                [whole.clone(), Block::new(vec![a, b, b + s.n * wide, a + s.n * wide], whole.bottom, whole.top)]
            })
            .collect()
    }

    /// The pairs of blocks the connector `j` of one floor is made between.
    fn pairs(&self, j: &Joint) -> Cow<'_, [[Block; 2]]> {
        if j.form == Form::Hammer && j.count(P::Sides) < 2 {
            Cow::Owned(self.sides(j.get(P::Anchor) + 0.05))
        } else {
            Cow::Borrowed(&self.seams)
        }
    }

    /// The sizes of `j` that fit the first of its places they can be made to fit.
    pub fn fitted(&self, j: &Joint) -> Result<Joint, Refusal> {
        if j.form == Form::Slot {
            let thin = self.whole.as_ref().map_or(0.0, Block::height);
            let tried = j.with(P::Depth, j.get(P::Depth).min((0.6 * thin * 100.0).floor() / 100.0));
            return in_floor(&tried, self).map(|_| tried);
        }
        let two = between(j);
        self.pairs(j).iter().find_map(|s| fitted(&two, s).ok()).map(|fits| fits.joining(1)).ok_or(Refusal::BoltsDoNotFit)
    }
}

/// The stretch two blocks face each other over: `at` its start on the first block's face, `t`
/// along it, `n` from the first to the second, `gap` wide and `length` long.
#[derive(Debug, Clone, Copy)]
struct Seam {
    at: DVec2,
    t: DVec2,
    n: DVec2,
    gap: f64,
    length: f64,
}

impl Seam {
    fn point(&self, along: f64, across: f64) -> DVec2 {
        self.at + self.t * along + self.n * across
    }
}

fn meet(a: &Block, b: &Block) -> Result<Seam, Refusal> {
    if a.top.min(b.top) - a.bottom.max(b.bottom) < 0.02 {
        return Err(Refusal::NotTouching);
    }
    let mut best: Option<Seam> = None;
    for s in a.sides() {
        for o in b.sides().filter(|o| o.n.dot(s.n) < -0.999) {
            let gap = (o.a - s.a).dot(s.n);
            if !(-0.005..=REACH).contains(&gap) {
                continue;
            }
            let (u, v) = ((o.a - s.a).dot(s.t), (o.a + o.t * o.length - s.a).dot(s.t));
            let (from, to) = (u.min(v).max(0.0), u.max(v).min(s.length));
            if to - from > best.map_or(0.02, |b| b.length) {
                best = Some(Seam { at: s.a + s.t * from, t: s.t, n: s.n, gap: gap.max(0.0), length: to - from });
            }
        }
    }
    best.ok_or(Refusal::NotTouching)
}

/// The end face of `deck` that bears on `support` under it: `at` its start, `t` along it, `n`
/// out of the deck, `gap` what of the support lies free past it.
fn bears(support: &Block, deck: &Block) -> Result<Seam, Refusal> {
    if !(-0.005..=0.06).contains(&(deck.bottom - support.top)) {
        return Err(Refusal::NotTouching);
    }
    let mut best: Option<Seam> = None;
    for s in deck.sides() {
        // the support runs along the face, under it
        let (near, far) = support.reach(s.n);
        let face = s.a.dot(s.n);
        if face < near + 0.01 || face > far + 0.005 || far - near > 1.2 || deck.behind(s.a, s.n) < far - near {
            continue;
        }
        let (u, v) = support.reach(s.t);
        let from = (u - s.a.dot(s.t)).max(0.0);
        let to = (v - s.a.dot(s.t)).min(s.length);
        if to - from > best.map_or(0.02, |b| b.length) {
            best = Some(Seam { at: s.a + s.t * from, t: s.t, n: s.n, gap: (far - face).max(0.0), length: to - from });
        }
    }
    best.ok_or(Refusal::NotTouching)
}

/// A bar of diameter `d` along `path`, bent round at its corners (four times its diameter
/// across, inside), closed for a stirrup. The path lies in one plane.
pub(crate) fn bar(path: &[DVec3], d: f64, closed: bool) -> Result<Solid, Refusal> {
    let bend = 2.5 * d;
    let n = path.len();
    let side = (1..n).find_map(|i| (path[i] - path[0]).cross(path[(i + 1) % n] - path[0]).try_normalize());
    let side = side.unwrap_or_else(|| (path[1] - path[0]).any_orthogonal_vector().normalize());
    // the middle of the bar, with the way it goes
    let mut line: Vec<(DVec3, DVec3)> = Vec::new();
    for i in 0..n {
        let p = path[i];
        if !closed && (i == 0 || i == n - 1) {
            let way = if i == 0 { path[1] - p } else { p - path[i - 1] };
            line.push((p, way.normalize()));
            continue;
        }
        let (into, out) = ((p - path[(i + n - 1) % n]).normalize(), (path[(i + 1) % n] - p).normalize());
        let turn = into.angle_between(out);
        if turn < 1e-6 {
            continue;
        }
        let back = bend * (turn / 2.0).tan();
        let steps = 3;
        let centre = p - into * back + (out - into * into.dot(out)).normalize() * bend;
        let from = p - into * back - centre;
        let round = into.cross(out).normalize();
        for k in 0..=steps {
            let q = glam::DQuat::from_axis_angle(round, turn * f64::from(k) / f64::from(steps));
            line.push((centre + q * from, q * into));
        }
    }
    // eight sides with the area of the round bar: a floor has hundreds
    let r = d / 2.0 * (std::f64::consts::PI / (8.0 * std::f64::consts::FRAC_PI_8.sin() * std::f64::consts::FRAC_PI_8.cos())).sqrt();
    let profile: Vec<DVec2> = (0..8).map(|k| DVec2::from_angle((f64::from(k) + 0.5) * std::f64::consts::FRAC_PI_4) * r).collect();
    let m = profile.len() as u32;
    let mut positions = Vec::new();
    for (p, way) in &line {
        let other = way.cross(side);
        positions.extend(profile.iter().map(|q| *p + side * q.x + other * q.y));
    }
    let rings = line.len() as u32;
    let mut faces = Vec::new();
    if !closed {
        faces.push(Face { rings: vec![(0..m).rev().collect()] });
        faces.push(Face { rings: vec![((rings - 1) * m..rings * m).collect()] });
    }
    for r in 0..if closed { rings } else { rings - 1 } {
        let (here, next) = (r * m, (r + 1) % rings * m);
        for i in 0..m {
            let j = (i + 1) % m;
            faces.push(Face { rings: vec![vec![here + i, here + j, next + j, next + i]] });
        }
    }
    let solid = Solid { positions, faces };
    solid.check()?;
    Ok(solid)
}

struct Make<'a> {
    j: &'a Joint,
    r: JoinResult,
}

/// Whether the connectors of `form` join blocks.
pub fn joins_blocks(form: Form) -> bool {
    matches!(form, Form::Hammer | Form::Slot | Form::Infill | Form::Ducts | Form::SeamBar | Form::WeldPlates | Form::WallSeam | Form::CrossBars)
}

impl Make<'_> {
    fn get(&self, p: P) -> f64 {
        self.j.get(p)
    }

    fn flat(outline: Vec<DVec2>, bottom: f64, top: f64) -> Result<Solid, Refusal> {
        Solid::extrude(&Profile::new(outline, Vec::new())?, &Axes::new(DVec3::Z * bottom, DVec3::X, DVec3::Z)?, top - bottom)
    }

    fn part(&mut self, class: &'static str, material: &str, solid: Solid) {
        self.r.parts.push(PartSolid { class, solid, material: Some(material.into()) });
    }

    fn steel(&mut self, path: &[DVec3], d: f64, closed: bool) -> Result<(), Refusal> {
        let solid = bar(path, d, closed)?;
        self.part(BAR_CLASS, BAR_MATERIAL, solid);
        Ok(())
    }

    /// The places of `n` a pitch apart, the first `Offset` from the start of `length` (in the
    /// middle for none), each with `half` of it to both sides. With no pitch they are spread over
    /// the length, each in the middle of its share (two at a quarter and three quarters), and as
    /// many as leave room between them.
    fn places(&self, n: usize, length: f64, half: f64) -> Result<Vec<f64>, Refusal> {
        let mut n = n.max(1);
        if n > 1 && self.get(P::Pitch) <= 0.0 {
            n = n.min((length / (4.0 * half)).floor().max(1.0) as usize);
            if n > 1 {
                let share = length / n as f64;
                return Ok((0..n).map(|k| (k as f64 + 0.5) * share).collect());
            }
        }
        let run = self.get(P::Pitch) * (n - 1) as f64;
        let first = if self.get(P::Offset) > 0.0 { self.get(P::Offset) } else { (length - run) / 2.0 };
        if first < half - 1e-6 || first + run + half > length + 1e-6 || n > 1 && self.get(P::Pitch) < 2.0 * half {
            return Err(Refusal::BoltsDoNotFit);
        }
        Ok((0..n).map(|k| first + self.get(P::Pitch) * k as f64).collect())
    }

    /// The infill `fill` with what runs on from it into a core, `run`: one piece, or two that lie in
    /// each other where they cannot be made one.
    fn with_core(&mut self, fill: Solid, run: Solid) -> Solid {
        match firmly(boolean_whole, &fill, &run, BooleanOp::Union) {
            Ok(one) => one,
            Err(_) => {
                self.part(PART, IN_SITU, run);
                fill
            }
        }
    }

    /// Hammerhead recesses along the seam of two slabs, or of a slab and the edge beside it.
    fn hammer(&mut self, blocks: &[Block]) -> Result<(), Refusal> {
        let [a, b] = blocks else { return Err(Refusal::TwoMembers) };
        let both = self.j.count(P::Sides) > 1;
        // an edge or a wall has less behind its face than the slab
        let seam = meet(a, b)?;
        let behind = |k: usize, s: &Seam| if k == 0 { blocks[0].behind(s.at, s.n) } else { blocks[1].behind(s.point(0.0, s.gap), -s.n) };
        let slab = if behind(0, &seam) >= behind(1, &seam) { 0 } else { 1 };
        let (neck, long, head, wide, deep) = (self.get(P::Neck), self.get(P::NeckLength), self.get(P::HeadWidth), self.get(P::HeadLength), self.get(P::Depth));
        let (d, cover) = (self.get(P::Stirrup), self.get(P::Cover));
        let top = blocks[slab].top;
        // across the seam from the middle of the gap towards block k
        let side = |k: usize| if k == 0 { -1.0 } else { 1.0 };
        let mid = seam.gap / 2.0;
        // the core the head opens in each at `place` (it may run a little askew to the seam): how
        // far it is there, and where. One the side cuts into is no core to open: what is cast in it
        // would stand out of the slab
        let opened = |place: f64| {
            [0, 1].map(|k| {
                let from = seam.point(place, mid);
                let near = blocks[k].cores.iter().filter(|c| c.along.dot(seam.t).abs() > ASKEW).map(|c| {
                    let there = c.at + c.along * ((from - c.at).dot(seam.t) / c.along.dot(seam.t));
                    ((there - from).dot(seam.n) * side(k), Core { at: there, along: c.along * c.along.dot(seam.t).signum(), size: c.size })
                });
                let off = |away: f64| (away - mid - long - head / 2.0).abs();
                let least = |c: &Core| (head / 2.0 + 0.03).max(c.size.x / 2.0 + c.along.dot(seam.n).abs() * (wide / 2.0 + PLUG) + 0.005);
                near.filter(|(away, c)| *away > mid + least(c)).min_by(|a, b| off(a.0).total_cmp(&off(b.0)))
            })
        };
        if neck <= 0.0 || head <= 0.0 || wide < neck || deep < 2.0 * (cover + d) + 0.02 || deep > 0.8 * blocks[slab].height() {
            return Err(Refusal::BoltsDoNotFit);
        }
        if both && (a.top - b.top).abs() > 0.03 {
            return Err(Refusal::NotTouching);
        }
        let hold = if both { 0.0 } else { self.get(P::Anchor) };
        if !both && behind(1 - slab, &seam) < hold + 0.01 {
            return Err(Refusal::BoltsDoNotFit);
        }
        for place in self.places(self.j.count(P::Number), seam.length, wide / 2.0)? {
            let cores = opened(place);
            // how long the neck is to the head
            let necks = cores.map(|c| c.map_or(long, |(away, _)| away - mid - head / 2.0));
            let fits = |k: usize| behind(k, &seam) > necks[k] + head + 0.02 && deep <= 0.8 * blocks[k].height() + 1e-9;
            if !fits(slab) || both && !fits(1 - slab) {
                return Err(Refusal::BoltsDoNotFit);
            }
            let at = |along: f64, off: f64, k: usize| seam.point(place + along, mid + side(k) * off);
            // the T in slab k, from `from` before the seam's middle to the back of its head
            let tee = |k: usize, from: f64| {
                let (h, w, l) = (neck / 2.0, wide / 2.0, mid + necks[k]);
                let r = l + head;
                [(-h, from), (h, from), (h, l), (w, l), (w, r), (-w, r), (-w, l), (-h, l)].map(|(x, y)| at(x, y, k)).to_vec()
            };
            let round = |mut o: Vec<DVec2>| {
                if Block::new(o.clone(), 0.0, 1.0).outline != o {
                    o.reverse();
                }
                o
            };
            // (over half the joint too: in a floor it holds grout)
            for k in 0..2 {
                if both || k == slab {
                    let tool = Self::flat(round(tee(k, (mid - PAST).min(-0.001))), top - deep, top + PAST)?;
                    self.r.removals.push((k, tool));
                }
            }
            // the infill, over the joint where both have a recess
            let fill = if both {
                let (h, w) = (neck / 2.0, wide / 2.0);
                let mut o = Vec::new();
                for (k, flip) in [(0, 1.0), (1, -1.0)] {
                    let (l, r) = (mid + necks[k], mid + necks[k] + head);
                    o.extend([(-h, l), (-w, l), (-w, r), (w, r), (w, l), (h, l)].map(|(x, y): (f64, f64)| at(x * flip, y, k)));
                }
                o
            } else {
                tee(slab, -mid)
            };
            let mut fill = Self::flat(round(fill), top - deep, top)?;
            for (k, core) in cores.iter().enumerate().filter(|(k, _)| both || *k == slab) {
                let Some((_, core)) = *core else { continue };
                let (from, to) = ((place - wide / 2.0 - PLUG).max(0.005), (place + wide / 2.0 + PLUG).min(seam.length - 0.005));
                let middle = (blocks[k].bottom + blocks[k].top) / 2.0;
                let start = core.at + core.along * (from - place);
                let axes = Axes::new(start.extend(middle), core.along.perp().extend(0.0), core.along.extend(0.0))?;
                let run = Solid::extrude(&Profile::new(core_ring(DVec2::ZERO, core.size.x, core.size.y), Vec::new())?, &axes, to - from)?;
                fill = self.with_core(fill, run);
            }
            self.part(PART, IN_SITU, fill);
            // the stirrups in the neck, round the bars in the heads (or in the edge beside)
            let (hi, lo) = (top - cover - d / 2.0, top - deep + cover + d / 2.0);
            let far = |k: usize| mid + necks[k] + head - cover - d / 2.0;
            let near = if both { far(1 - slab) } else { mid + hold - d / 2.0 };
            let n = self.j.count(P::Stirrups).max(1);
            let inner = neck / 2.0 - cover.min(neck / 4.0) - d / 2.0;
            for s in crate::connector::spread(n, -inner, inner) {
                let (p, q) = (at(s, far(slab), slab), at(s, near, 1 - slab));
                self.steel(&[p.extend(hi), q.extend(hi), q.extend(lo), p.extend(lo)], d, true)?;
            }
            let bar_d = self.get(P::Bar);
            if bar_d > 0.0 {
                let half = (self.get(P::Length) / 2.0).min(wide / 2.0 - 0.005);
                for k in 0..2 {
                    if !(both || k == slab) {
                        continue;
                    }
                    let inside = far(k) - (d + bar_d) / 2.0;
                    let levels = [hi - (d + bar_d) / 2.0, lo + (d + bar_d) / 2.0];
                    for z in levels.iter().take(if both { 2 } else { 1 }) {
                        self.steel(&[at(-half, inside, k).extend(*z), at(half, inside, k).extend(*z)], bar_d, false)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Slots in the end of a slab over its support with a coupling bar in each, and the strip
    /// cast on the support past it: to the support's far face, or to the slab on its other side.
    fn slot(&mut self, blocks: &[Block]) -> Result<(), Refusal> {
        let (support, decks) = blocks.split_first().ok_or(Refusal::TwoMembers)?;
        let seams = decks.iter().map(|d| bears(support, d)).collect::<Result<Vec<_>, _>>()?;
        let deck = decks.first().ok_or(Refusal::TwoMembers)?;
        let s = seams[0];
        let (wide, long, deep) = (self.get(P::Width), self.get(P::Length), self.get(P::Depth));
        let (d, cover) = (self.get(P::Bar), self.get(P::Cover));
        if deep > 0.8 * deck.height() + 1e-9 || deep < cover + d + 0.02 || wide < d + 0.02 || deck.behind(s.at, s.n) < long + 0.05 {
            return Err(Refusal::BoltsDoNotFit);
        }
        // the strip between the two slabs, or on the free part of the support
        let mut strip = s.gap;
        if let [_, o] = seams[..] {
            if o.n.dot(s.n) > -0.999 || (decks[1].top - deck.top).abs() > 0.03 {
                return Err(Refusal::NotInLine);
            }
            strip = (o.at - s.at).dot(s.n);
            if strip < 0.0 {
                return Err(Refusal::NotTouching);
            }
        }
        // the stretch all of them share
        let (mut from, mut to) = (0.0f64, s.length);
        for o in &seams[1..] {
            let (u, v) = ((o.at - s.at).dot(s.t), (o.point(o.length, 0.0) - s.at).dot(s.t));
            (from, to) = (from.max(u.min(v)), to.min(u.max(v)));
        }
        if to - from < wide {
            return Err(Refusal::NotTouching);
        }
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
            let o = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| s.point(from + x, y)).to_vec();
            Block::new(o, 0.0, 1.0).outline
        };
        let top = deck.top;
        let mut places = self.places(self.j.count(P::Number), to - from, wide / 2.0)?;
        // each at the core nearest to it, the other cores opened at their ends only
        let cores: Vec<(f64, DVec2)> = deck
            .cores
            .iter()
            .filter(|c| c.along.dot(s.n).abs() > 0.999)
            .map(|c| ((c.at - s.at).dot(s.t) - from, c.size))
            .filter(|(u, size)| u - size.x.max(wide) / 2.0 > 0.0 && u + size.x.max(wide) / 2.0 < to - from)
            .collect();
        let mut slotted: Vec<usize> = Vec::new();
        for x in &mut places {
            let free = (0..cores.len()).filter(|k| !slotted.contains(k));
            if let Some(k) = free.min_by(|a, b| (cores[*a].0 - *x).abs().total_cmp(&(cores[*b].0 - *x).abs())) {
                *x = cores[k].0;
                slotted.push(k);
            }
        }
        if !cores.is_empty() && places.len() > cores.len() {
            return Err(Refusal::BoltsDoNotFit);
        }
        let middle = (deck.bottom + top) / 2.0;
        // a core at `u` between `y0` and `y1` across the support
        let run = |u: f64, size: DVec2, y0: f64, y1: f64| -> Result<Solid, Refusal> {
            let axes = Axes::new(s.point(from + u, y0).extend(middle), s.n.perp().extend(0.0), s.n.extend(0.0))?;
            Solid::extrude(&Profile::new(core_ring(DVec2::ZERO, size.x, size.y), Vec::new())?, &axes, y1 - y0)
        };
        let room = decks.iter().map(|d| d.reach(s.n)).map(|(a, b)| b - a).fold(f64::INFINITY, f64::min);
        let plug = |long: f64, on: f64| long + on.min(room / 2.0 - long - 0.01).max(0.0);
        for (k, (u, size)) in cores.iter().enumerate() {
            if slotted.contains(&k) {
                continue;
            }
            for (deck, side) in (1..=decks.len()).zip([-1.0, 1.0]) {
                let y = |into: f64| if side < 0.0 { -into } else { strip + into };
                let span = |a: f64, b: f64| (y(a).min(y(b)), y(a).max(y(b)));
                let (l, r) = (u - wide / 2.0, u + wide / 2.0);
                let (y0, y1) = span(-PAST, OPEN);
                self.r.removals.push((deck, Self::flat(rect(l, y0, r, y1), top - deep, top + PAST)?));
                let (y0, y1) = span(0.0, OPEN);
                let fill = Self::flat(rect(l, y0, r, y1), top - deep, top)?;
                let (y0, y1) = span(0.0, plug(OPEN, OPEN_PLUG));
                let fill = self.with_core(fill, run(*u, *size, y0, y1)?);
                self.part(PART, IN_SITU, fill);
            }
        }
        let bore = slotted.first().map(|k| cores[*k].1);
        let end = plug(long, SLOT_PLUG);
        for x in places {
            let (x0, x1) = (x - wide / 2.0, x + wide / 2.0);
            self.r.removals.push((1, Self::flat(rect(x0, -long, x1, PAST), top - deep, top + PAST)?));
            let mut fill = Self::flat(rect(x0, -long, x1, 0.0), top - deep, top)?;
            if let Some(size) = bore {
                fill = self.with_core(fill, run(x, size, -end, 0.0)?);
            }
            self.part(PART, IN_SITU, fill);
            let p = |y: f64, z: f64| s.point(from + x, y).extend(z);
            let hi = top - cover - d / 2.0;
            // bent down into the core behind the slot
            let low = middle - bore.map_or(0.0, |b| b.y / 2.0) + cover + d / 2.0;
            let bent = bore.is_some() && end - long > 0.1 && hi - low > 5.0 * d;
            let tail = |y: &dyn Fn(f64) -> f64| if bent { vec![p(y(end - cover), low), p(y(long - 0.06), hi)] } else { vec![p(y(long - cover), hi)] };
            let near = tail(&|into| -into);
            if decks.len() > 1 {
                self.r.removals.push((2, Self::flat(rect(x0, strip - PAST, x1, strip + long), top - deep, top + PAST)?));
                let mut fill = Self::flat(rect(x0, strip, x1, strip + long), top - deep, top)?;
                if let Some(size) = bore {
                    fill = self.with_core(fill, run(x, size, strip, strip + end)?);
                }
                self.part(PART, IN_SITU, fill);
                let far = tail(&|into| strip + into);
                self.steel(&near.into_iter().chain(far.into_iter().rev()).collect::<Vec<_>>(), d, false)?;
            } else if strip > cover + d + 0.02 {
                // hooked down behind the bars of the strip
                let out = strip - cover - d / 2.0;
                self.steel(&near.into_iter().chain([p(out, hi), p(out, deck.bottom + cover + d / 2.0)]).collect::<Vec<_>>(), d, false)?;
            } else {
                self.steel(&near.into_iter().chain([p(-cover, hi)]).collect::<Vec<_>>(), d, false)?;
            }
        }
        if strip > 0.01 {
            let fill = Self::flat(rect(0.0, 0.0, to - from, strip), support.top, top)?;
            self.part(PART, IN_SITU, fill);
            let ring_d = self.get(P::Ring);
            if ring_d > 0.0 && strip > 2.0 * cover + ring_d {
                // the tie along the edge: a bar up, one halfway and one down
                let y = if decks.len() > 1 { strip / 2.0 } else { strip - cover - d - ring_d / 2.0 };
                let (hi, lo) = (top - cover - d - ring_d / 2.0, deck.bottom + cover + ring_d / 2.0);
                for z in crate::connector::spread(self.j.count(P::RingBars).max(1), hi, lo) {
                    self.steel(&[s.point(from + cover, y).extend(z), s.point(to - cover, y).extend(z)], ring_d, false)?;
                }
            }
        }
        self.bearing(support, &seams, decks)
    }

    /// The strip cast on `support` between and beside the floors among `over`, as far as they lie
    /// along it: all that is open there up to their top, clear of what else stands in it.
    fn infill(&mut self, support: &Support, over: &[Block]) -> Result<(), Refusal> {
        let base = &support.base;
        let decks: Vec<&Block> = over.iter().filter(|b| b.height() < 0.6 && (-SEAT..=0.12).contains(&(b.bottom - base.top))).collect();
        let (t, n) = base.axis().ok_or(Refusal::NotTouching)?;
        let ((x0, x1), (y0, y1)) = (base.reach(t), base.reach(n));
        let (from, to) = decks.iter().map(|d| d.reach(t)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (c, d)| (a.min(c), b.max(d)));
        let (x0, x1) = (x0.max(from), x1.min(to));
        let top = decks.iter().map(|d| d.top).fold(f64::INFINITY, f64::min);
        if decks.is_empty() || x1 - x0 < 0.05 || y1 - y0 < 0.02 {
            return Err(Refusal::NotTouching);
        }
        let at = |x: f64, y: f64| t * x + n * y;
        let mut fill = Self::flat(Block::new(vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)], 0.0, 1.0).outline, base.top, top)?;
        let beside: Vec<&Block> = over
            .iter()
            .chain(&support.stands)
            .filter(|b| b.top > base.top + 0.005 && b.bottom < top - 0.005)
            .filter(|b| {
                let ((a, c), (d, e)) = (b.reach(t), b.reach(n));
                a < x1 && c > x0 && d < y1 && e > y0
            })
            .collect();
        for b in &beside {
            let tool = Self::flat(b.outline.clone(), b.bottom.min(base.top) - 0.05, b.top.max(top) + 0.05)?;
            fill = match firmly(boolean_whole, &fill, &tool, BooleanOp::Difference) {
                Ok(left) => left,
                Err(Refusal::Empty) => return Err(Refusal::NotTouching),
                Err(why) => return Err(why),
            };
        }
        // (a crack beside a floor that ends on the edge of its support is no strip)
        if fill.volume() < 0.02 * (x1 - x0) * (top - base.top) {
            return Err(Refusal::NotTouching);
        }
        self.part(PART, IN_SITU, fill);
        // the widest open stretch across the support at `x`
        let open = |x: f64| -> [f64; 2] {
            let mut taken: Vec<[f64; 2]> = beside
                .iter()
                .flat_map(|b| across(&b.outline.iter().map(|p| DVec2::new(p.dot(n), p.dot(t))).collect::<Vec<_>>(), x))
                .collect();
            taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let (mut best, mut y) = ([y0, y0], y0);
            for [a, b] in taken.into_iter().chain([[y1, y1]]) {
                if a.min(y1) - y > best[1] - best[0] {
                    best = [y, a.min(y1)];
                }
                y = y.max(b);
            }
            best
        };
        let (ring_d, d, cover) = (self.get(P::Ring), self.get(P::Stirrup), self.get(P::Cover));
        let bars = self.j.count(P::RingBars);
        let (lo, hi) = (base.top + cover, top - cover);
        if bars == 0 || ring_d <= 0.0 || hi - lo < 2.0 * (ring_d + d) + 0.02 {
            return Ok(());
        }
        // where it runs on evenly: from and to, with what is open at both
        let steps = (((x1 - x0) / 0.1).ceil() as usize).clamp(1, 1000);
        let mut runs: Vec<Vec<(f64, [f64; 2])>> = vec![Vec::new()];
        for k in 0..=steps {
            let x = x0 + 0.002 + (x1 - x0 - 0.004) * k as f64 / steps as f64;
            let o = open(x);
            let run = &mut runs[0];
            let even = |i: usize| match run[..] {
                [] => true,
                [(_, a)] => (o[i] - a[i]).abs() < 0.05,
                [.., (_, a), (_, b)] => ((o[i] - b[i]) - (b[i] - a[i])).abs() < 0.004,
            };
            let wide = o[1] - o[0] >= 2.0 * cover + ring_d;
            if !wide || !even(0) || !even(1) {
                runs.insert(0, Vec::new());
            }
            if wide {
                runs[0].push((x, o));
            }
        }
        let one_side = decks.iter().map(|b| b.reach(n)).map(|(a, b)| (a + b) / 2.0 > (y0 + y1) / 2.0);
        let (mut low, mut high) = (false, false);
        one_side.for_each(|h| if h { high = true } else { low = true });
        for run in runs.into_iter().rev() {
            let (Some(&(a, oa)), Some(&(b, ob))) = (run.first(), run.last()) else { continue };
            let (a, b) = (a + cover, b - cover);
            if b - a < 0.3 {
                continue;
            }
            let share = |x: f64| [0, 1].map(|i| oa[i] + (ob[i] - oa[i]) * ((x - a + cover) / (b - a + 2.0 * cover)));
            let narrow = run.iter().map(|(_, o)| o[1] - o[0]).fold(f64::INFINITY, f64::min);
            let caged = d > 0.0 && narrow >= 2.0 * (cover + d + ring_d) + 0.02;
            // (which side, where between down and up): on a support with floors on one side the
            // outer side first
            let outer = if low && !high { 1 } else { 0 };
            let spots: Vec<(usize, f64)> = match (caged, low && high) {
                (false, _) => Vec::new(),
                (true, true) => vec![(0, 1.0), (1, 1.0), (0, 0.0), (1, 0.0), (0, 0.5), (1, 0.5)],
                (true, false) => vec![(outer, 1.0), (outer, 0.0), (outer, 0.5), (1 - outer, 1.0), (1 - outer, 0.0), (1 - outer, 0.5)],
            };
            let inside = cover + if caged { d } else { 0.0 } + ring_d / 2.0;
            let up = |s: f64| base.top + inside + (top - base.top - 2.0 * inside) * s;
            let mut line = |y: &dyn Fn(f64) -> f64, z: f64| self.steel(&[at(a, y(a)).extend(z), at(b, y(b)).extend(z)], ring_d, false);
            if caged {
                for (side, s) in spots.into_iter().take(bars) {
                    line(&|x| if side == 0 { share(x)[0] + inside } else { share(x)[1] - inside }, up(s))?;
                }
                let pitch = self.get(P::Pitch).max(0.05);
                let many = ((b - a) / pitch).floor() as usize;
                let first = (a + b - pitch * many as f64) / 2.0;
                for k in 0..=many {
                    let x = first + pitch * k as f64;
                    let [l, r] = share(x);
                    let (l, r) = (l + cover + d / 2.0, r - cover - d / 2.0);
                    let path = [(l, lo + d / 2.0), (r, lo + d / 2.0), (r, hi - d / 2.0), (l, hi - d / 2.0)].map(|(y, z)| at(x, y).extend(z));
                    self.steel(&path, d, true)?;
                }
            } else {
                for z in crate::connector::spread(bars.min(3), up(1.0), up(0.0)) {
                    line(&|x| (share(x)[0] + share(x)[1]) / 2.0, z)?;
                }
            }
        }
        Ok(())
    }

    /// Slots in the cores at both ends of a slab of a floor, a coupling bar in each that runs on
    /// past the end over what the slab bears on, hooked down there round the bars of the edge.
    fn slots(&mut self, plank: &Plank) -> Result<(), Refusal> {
        let (wide, long, deep, over) = (self.get(P::Width), self.get(P::Length), self.get(P::Depth), self.get(P::Anchor));
        let (d, cover) = (self.get(P::Bar), self.get(P::Cover));
        let (top, height) = (plank.top, plank.top - plank.bottom);
        if deep > 0.8 * height + 1e-9 || deep < 2.0 * cover + d + 0.01 || wide < d + 0.02 || long < 2.0 * cover {
            return Err(Refusal::BoltsDoNotFit);
        }
        let hollow = !plank.cores.is_empty();
        let middle = (plank.bottom + plank.top) / 2.0;
        // the core at `u` from its end, cut as `el` and `er` say, to `to`
        let filled = |[l, r]: [f64; 2], [el, er]: [f64; 2], to: f64, out: f64| -> Result<Solid, Refusal> {
            let u = (l + r) / 2.0;
            let axes = Axes::new(plank.at(u, 0.0).extend(middle), plank.along.perp().extend(0.0), plank.along.extend(0.0))?;
            let across = (plank.at(r, er) - plank.at(l, el)).normalize().perp().extend(0.0);
            let end = Plane { point: plank.at(l, el).extend(middle), normal: across };
            let plug = Plane { point: plank.at(u, to).extend(middle), normal: plank.along.extend(0.0) };
            let (from, to) = if out < 0.0 { (end, plug) } else { (plug, end) };
            Solid::sweep_between(&Profile::new(core_ring(DVec2::ZERO, plank.bore.x, plank.bore.y), Vec::new())?, &axes, from, to)
        };
        let slotted = plank.places(self.j.count(P::Number), self.get(P::Pitch), wide);
        // whether the slab stops with a straight end over all of the core at `u`: not where it is
        // sawn along its length, or where a corner of the floor lies in the core
        let ended = |u: f64, k: usize, end: usize| {
            let half = plank.bore.x.max(wide) / 2.0;
            let at = |u: f64| plank.runs(u).get(k).map(|r| r[end]);
            let (Some(l), Some(m), Some(r)) = (at(u - half), at(u), at(u + half)) else { return false };
            (r - l).abs() <= 2.0 * half * SAWN && ((l + r) / 2.0 - m).abs() < 0.01
        };
        // every core is open at its ends and filled there, up to a plug
        let others = plank.cores.iter().copied().filter(|c| slotted.iter().all(|u| (u - c).abs() > 1e-6));
        let mut fits = false;
        for (u, slot) in slotted.iter().map(|u| (*u, true)).chain(others.map(|u| (u, false))) {
            let (l, r) = (u - wide / 2.0, u + wide / 2.0);
            let (near, far) = (plank.runs(l), plank.runs(r));
            if near.len() != far.len() {
                continue;
            }
            for (k, (a, b)) in near.iter().zip(&far).enumerate() {
                let room = a[1].min(b[1]) - a[0].max(b[0]);
                // no more than a third of a short slab from each end
                let long = if slot { long } else { OPEN }.min(room / 3.0);
                if slot && long < 0.15 || long < 0.05 {
                    continue;
                }
                let on = if slot { SLOT_PLUG } else { OPEN_PLUG }.min(room / 2.0 - long - 0.01);
                for (end, out) in [(0, -1.0), (1, 1.0)] {
                    if !ended(u, k, end) {
                        continue;
                    }
                    fits |= slot;
                    let (el, er) = (a[end], b[end]);
                    let back = if out < 0.0 { el.max(er) + long } else { el.min(er) - long };
                    let shape = |past: f64| Block::new(vec![plank.at(l, back), plank.at(r, back), plank.at(r, er + out * past), plank.at(l, el + out * past)], 0.0, 1.0).outline;
                    self.r.removals.push((0, Self::flat(shape(PAST), top - deep, top + PAST)?));
                    let mut fill = Self::flat(shape(0.0), top - deep, top)?;
                    if hollow {
                        fill = self.with_core(fill, filled([l, r], [el, er], back - out * on, out)?);
                    }
                    self.part(PART, IN_SITU, fill);
                    if !slot {
                        continue;
                    }
                    // in a core the bar has all of its height
                    let low = if hollow { middle - plank.bore.y / 2.0 } else { top - deep };
                    let (hi, lo) = (top - cover - d / 2.0, low + cover + d / 2.0);
                    let tip = (el + er) / 2.0 + out * (over - cover - d / 2.0);
                    let at = |v: f64, z: f64| plank.at(u, v).extend(z);
                    let hooked = over > cover + 3.0 * d && hi - lo > 5.0 * d;
                    // bent down into the core behind the slot, along its top, down round the bars of
                    // the edge and back in under itself
                    let mut path = Vec::new();
                    if hollow && on > 0.1 && hi - lo > 5.0 * d {
                        path.extend([at(back - out * (on - cover), lo), at(back + out * 0.06, hi)]);
                    } else {
                        path.push(at(back + out * cover, hi));
                    }
                    path.push(at(tip, hi));
                    if over > cover + 3.0 * d && hi - lo > 2.6 * d {
                        path.push(at(tip, lo));
                    }
                    if hollow && hooked {
                        path.push(at((el + er) / 2.0 - out * long.min(0.25), lo));
                    }
                    self.steel(&path, d, false)?;
                }
            }
        }
        if fits { Ok(()) } else { Err(Refusal::BoltsDoNotFit) }
    }

    /// The strips the slabs lie on, where they are held off their support.
    fn bearing(&mut self, support: &Block, seams: &[Seam], decks: &[Block]) -> Result<(), Refusal> {
        let wide = self.get(P::Strip);
        for (s, deck) in seams.iter().zip(decks) {
            let (near, _) = support.reach(s.n);
            let depth = s.at.dot(s.n) - near;
            if wide > 0.0 && deck.bottom - support.top > 0.001 && depth > 0.01 {
                let wide = wide.min(depth - 0.005);
                let y = -(depth - wide) / 2.0;
                let o = [(0.0, y - wide), (s.length, y - wide), (s.length, y), (0.0, y)].map(|(x, y)| s.point(x, y)).to_vec();
                let pad = Self::flat(Block::new(o, 0.0, 1.0).outline, support.top, deck.bottom)?;
                self.part(PART, "rubber", pad);
            }
        }
        Ok(())
    }

    /// Starter bars out of the block below in grouted ducts in the block above it, on a bed of
    /// mortar; through the floor that lies between them where there is one. Without a floor in
    /// the joint the bed is as thick as a floor at most: the floors end beside the walls and the
    /// joint between those is filled on site.
    fn ducts(&mut self, blocks: &[Block]) -> Result<(), Refusal> {
        let (below, above) = (&blocks[0], &blocks[1]);
        let floor = blocks.get(2);
        // a floor may be drawn a centimetre or two into the wall on it
        let foot = floor.map_or(below.top, |f| if f.top - above.bottom < 0.02 { f.top.min(above.bottom) } else { f.top });
        let gap = above.bottom - foot;
        let most = if floor.is_some() { 0.1 } else { DUCT_JOINT };
        if !(-0.005..=most).contains(&gap) || floor.is_some_and(|f| !(-0.005..=0.06).contains(&(f.bottom - below.top))) {
            return Err(Refusal::NotTouching);
        }
        let (t, n) = above.axis().ok_or(Refusal::NotTouching)?;
        // what they have of each other along the wall and across it
        let shared = |d: DVec2| {
            let ((a, b), (c, e)) = (above.reach(d), below.reach(d));
            (a.max(c), b.min(e))
        };
        let ((x0, x1), (y0, y1)) = (shared(t), shared(n));
        let (duct, d) = (self.get(P::Duct), self.get(P::Bar));
        let n = if self.j.on(P::Flip) { -n } else { n };
        let (y0, y1) = if self.j.on(P::Flip) { (-y1, -y0) } else { (y0, y1) };
        let off = self.get(P::Inset);
        let y = if off > 0.0 { above.reach(n).1 - off } else { (y0 + y1) / 2.0 };
        if x1 - x0 < 0.02 || y1 - y0 < 0.02 {
            return Err(Refusal::NotTouching);
        }
        let (up, down) = (self.get(P::Length), self.get(P::Anchor));
        if y - y0 < duct / 2.0 + 0.02 || y1 - y < duct / 2.0 + 0.02 || up + 0.05 > above.height() || down + 0.02 > below.height() || duct < d + 0.008 {
            return Err(Refusal::BoltsDoNotFit);
        }
        // from the edge of the wall above on at the pitch, as many as go in: walls that are alike
        // are made alike however they lie over what is below, and those over it are its bars
        let least = duct / 2.0 + 0.02;
        let edge = self.get(P::Edge).max(least);
        let (w0, w1) = above.reach(t);
        let room = w1 - w0 - 2.0 * edge;
        if room < 0.0 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let pitch = self.get(P::Pitch).max(1.5 * duct);
        let many = (room / pitch + 1e-6).floor() as usize + 1;
        if many > 1000 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let first = (w0 + w1 - pitch * (many - 1) as f64) / 2.0;
        let over = |u: &f64| *u >= x0 + least - 1e-6 && *u <= x1 - least + 1e-6;
        let spots: Vec<DVec2> = (0..many).map(|k| first + pitch * k as f64).filter(over).map(|u| t * u + n * y).collect();
        if !(1..=60).contains(&spots.len()) {
            return Err(Refusal::BoltsDoNotFit);
        }
        if gap > 0.002 {
            let o = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| t * x + n * y).to_vec();
            let bed = Self::flat(Block::new(o, 0.0, 1.0).outline, foot, above.bottom)?;
            self.part(PART, "grout", bed);
        }
        let tube = |c: DVec2, out: f64, hole: f64, from: f64, to: f64| -> Result<Solid, Refusal> {
            let holes = if hole > 0.0 { vec![ring(DVec2::ZERO, hole)] } else { Vec::new() };
            Solid::extrude(&Profile::new(ring(DVec2::ZERO, out), holes)?, &Axes::new(c.extend(from), DVec3::X, DVec3::Z)?, to - from)
        };
        let end = above.bottom + up + 0.03;
        for c in spots {
            self.r.removals.push((1, tube(c, duct, 0.0, above.bottom - PAST, end)?));
            let sleeve = tube(c, duct, duct - 0.002, above.bottom, end)?;
            self.part(PART, "steel", sleeve);
            let grout = tube(c, duct - 0.002, d, above.bottom, end)?;
            self.part(PART, "grout", grout);
            if let Some(f) = floor {
                // the floor is open round the bar as its core or its recess is
                let inside = f.reach(t).0 < c.dot(t) && f.reach(t).1 > c.dot(t) && f.reach(n).0 < c.dot(n) && f.reach(n).1 > c.dot(n);
                if inside {
                    self.r.removals.push((2, tube(c, duct, 0.0, f.bottom - PAST, f.top + PAST)?));
                    let grout = tube(c, duct, d, f.bottom, f.top)?;
                    self.part(PART, "grout", grout);
                }
            }
            self.steel(&[c.extend(below.top - down), c.extend(above.bottom + up)], d, false)?;
        }
        Ok(())
    }

    /// Bars along the seam of two slabs, in its joint.
    fn seam_bar(&mut self, blocks: &[Block]) -> Result<(), Refusal> {
        let [a, b] = blocks else { return Err(Refusal::TwoMembers) };
        let s = meet(a, b)?;
        let (d, long, high) = (self.get(P::Bar), self.get(P::Length), self.get(P::Height));
        let bottom = a.bottom.max(b.bottom);
        if high < d || bottom + high + d > a.top.min(b.top) || long > s.length + 1e-9 {
            return Err(Refusal::BoltsDoNotFit);
        }
        // the slabs are open for it where their joint is narrower than the bar
        let open = (d + 0.02).max(s.gap);
        for x in self.places(self.j.count(P::Number), s.length, long / 2.0)? {
            let mid = s.gap / 2.0;
            let rect = |y0: f64, y1: f64, x0: f64, x1: f64| Block::new([(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| s.point(x, y)).to_vec(), 0.0, 1.0).outline;
            let (x0, x1) = (x - long / 2.0, x + long / 2.0);
            let (lo, hi) = (bottom + high - d / 2.0 - 0.02, a.top.min(b.top));
            for (k, y0, y1) in [(0, mid - open / 2.0, s.gap.max(0.0) + PAST), (1, -PAST, mid + open / 2.0)] {
                self.r.removals.push((k, Self::flat(rect(y0, y1, x0, x1), lo, hi + PAST)?));
            }
            let fill = Self::flat(rect(mid - open / 2.0, mid + open / 2.0, x0, x1), lo, hi)?;
            self.part(PART, "grout", fill);
            let p = |x: f64| s.point(x, mid).extend(bottom + high);
            self.steel(&[p(x0 + 0.01), p(x1 - 0.01)], d, false)?;
        }
        Ok(())
    }

    /// Plates cast into two walls at their upright joint, with a plate welded over them.
    fn weld_plates(&mut self, blocks: &[Block]) -> Result<(), Refusal> {
        let [a, b] = blocks else { return Err(Refusal::TwoMembers) };
        let s = meet(a, b)?;
        let (wide, high, thick) = (self.get(P::Width), self.get(P::Height), self.get(P::Thickness));
        let (lo, hi) = (a.bottom.max(b.bottom), a.top.min(b.top));
        let n = self.j.count(P::Number).max(1);
        let ease = 0.02;
        if s.length < 2.0 * thick + 0.06 || (hi - lo) < 1.4 * high * n as f64 || a.behind(s.at, s.n) < wide || b.behind(s.point(0.0, s.gap), -s.n) < wide {
            return Err(Refusal::BoltsDoNotFit);
        }
        let mid = s.gap / 2.0;
        let faces: &[f64] = if self.j.count(P::Sides) > 1 { &[0.0, 1.0] } else { &[0.0] };
        let inset = (hi - lo) * 0.2;
        for z in crate::connector::spread(n, lo + inset, hi - inset) {
            for &face in faces {
                // from the face of the wall into it
                let at = |across: f64, into: f64| s.point(if face > 0.5 { s.length - into } else { into }, mid + across);
                let rect = |y0: f64, y1: f64, d0: f64, d1: f64| Block::new([at(y0, d0), at(y1, d0), at(y1, d1), at(y0, d1)].to_vec(), 0.0, 1.0).outline;
                let (z0, z1) = (z - high / 2.0, z + high / 2.0);
                for (k, dir) in [(0, -1.0), (1, 1.0)] {
                    // the pocket, with the cast-in plate on its bottom
                    let (y0, y1) = (dir * (mid - PAST.min(mid + PAST)), dir * (mid + wide));
                    self.r.removals.push((k, Self::flat(rect(y0, y1, -PAST, 2.0 * thick), z0, z1)?));
                    let plate = Self::flat(rect(dir * mid.max(0.002), y1 - dir * 0.0005, thick, 2.0 * thick), z0 + 0.0005, z1 - 0.0005)?;
                    self.part(PLATE, "steel", plate);
                }
                let reach = mid + wide - ease;
                let cover = Self::flat(rect(-reach, reach, 0.0, thick), z0 + ease, z1 - ease)?;
                self.part(PLATE, "steel", cover);
            }
        }
        Ok(())
    }
}

impl Make<'_> {
    /// An upright joint of two walls cast in place: both kept back over its width, loops out of
    /// each past those of the other, and a bar standing in either end of the loops.
    fn wall_seam(&mut self, blocks: &[Block]) -> Result<(), Refusal> {
        let [a, b] = blocks else { return Err(Refusal::TwoMembers) };
        let s = meet(a, b)?;
        let (d, long, cover, ring) = (self.get(P::Stirrup), self.get(P::Length), self.get(P::Cover), self.get(P::Ring));
        let wide = self.get(P::Width).max(s.gap);
        let (lo, hi) = (a.bottom.max(b.bottom), a.top.min(b.top));
        // how far each wall is kept back, the loops from the faces of the wall, and their tips
        let back = (wide - s.gap) / 2.0;
        let (x0, x1) = (cover + d / 2.0, s.length - cover - d / 2.0);
        let tip = wide - 0.02 - d / 2.0;
        if d <= 0.0 || x1 - x0 < 6.0 * d.max(ring) || 2.0 * tip - wide < 2.0 * d + ring || hi - lo < 0.2 || a.behind(s.at, s.n) < back + long + 0.02 || b.behind(s.point(0.0, s.gap), -s.n) < back + long + 0.02 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let rect = |y0: f64, y1: f64, over: f64| Block::new([(-over, y0), (s.length + over, y0), (s.length + over, y1), (-over, y1)].map(|(x, y)| s.point(x, y)).to_vec(), 0.0, 1.0).outline;
        if back > 1e-6 {
            self.r.removals.push((0, Self::flat(rect(-back, PAST, PAST), lo - PAST, hi + PAST)?));
            self.r.removals.push((1, Self::flat(rect(s.gap - PAST, s.gap + back, PAST), lo - PAST, hi + PAST)?));
        }
        let fill = Self::flat(rect(-back, s.gap + back, 0.0), lo, hi)?;
        self.part(PART, IN_SITU, fill);
        let pitch = self.get(P::Pitch).max(4.0 * d + 0.02);
        let many = ((hi - lo - 0.1) / pitch + 1e-6).floor() as usize + 1;
        if many > 100 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let first = (lo + hi - pitch * (many - 1) as f64) / 2.0;
        for k in 0..many {
            let z = first + pitch * k as f64;
            // from the face of its wall on, one loop over the other
            for (face, way, z) in [(-back, 1.0, z - d / 2.0), (s.gap + back, -1.0, z + d / 2.0)] {
                let p = |x: f64, y: f64| s.point(x, face + way * y).extend(z);
                self.steel(&[p(x0, -long), p(x0, tip), p(x1, tip), p(x1, -long)], d, false)?;
            }
        }
        if ring > 0.0 {
            for x in [x0 + (d + ring) / 2.0 + d, x1 - (d + ring) / 2.0 - d] {
                let at = s.point(x, s.gap / 2.0);
                self.steel(&[at.extend(lo + 0.03), at.extend(hi - 0.03)], ring, false)?;
            }
        }
        Ok(())
    }

    /// Bars across the seam of two wide slabs, on their plates: in the concrete cast on them, or
    /// lying free where only the plates are modelled.
    fn cross_bars(&mut self, blocks: &[Block]) -> Result<(), Refusal> {
        let [a, b] = blocks else { return Err(Refusal::TwoMembers) };
        if !a.cores.is_empty() || !b.cores.is_empty() {
            return Err(Refusal::NoTopping);
        }
        let s = meet(a, b)?;
        let (d, long, pitch) = (self.get(P::Bar), self.get(P::Length), self.get(P::Pitch));
        let z = a.bottom.max(b.bottom) + self.get(P::Height) + d / 2.0;
        let top = a.top.min(b.top);
        let covered = z + d / 2.0 + 0.015 <= top;
        let free = z - d / 2.0 >= top - 1e-6 && z <= top + 0.05;
        if d <= 0.0 || pitch < 2.0 * d || long < 20.0 * d || !(covered || free) || a.behind(s.at, s.n) < long / 2.0 || b.behind(s.point(0.0, s.gap), -s.n) < long / 2.0 || s.length < 0.1 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let many = ((s.length - 0.1) / pitch + 1e-6).floor() as usize + 1;
        if many > 200 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let first = (s.length - pitch * (many - 1) as f64) / 2.0;
        let mid = s.gap / 2.0;
        for k in 0..many {
            let p = |y: f64| s.point(first + pitch * k as f64, mid + y).extend(z);
            self.steel(&[p(-long / 2.0), p(long / 2.0)], d, false)?;
        }
        Ok(())
    }
}

/// What the connector `j` makes of `blocks`, as many as it is for.
pub fn cuts(j: &Joint, blocks: &[Block]) -> Result<JoinResult, Refusal> {
    if blocks.len() != usize::from(j.members) || blocks.len() < 2 {
        return Err(Refusal::TwoMembers);
    }
    j.check().map_err(|_| Refusal::NotPositive)?;
    let mut make = Make { j, r: JoinResult::default() };
    match j.form {
        Form::Hammer => make.hammer(blocks)?,
        Form::Slot => make.slot(blocks)?,
        Form::Infill => make.infill(&Support::level(blocks[0].clone()), &blocks[1..])?,
        Form::Ducts => make.ducts(blocks)?,
        Form::SeamBar => make.seam_bar(blocks)?,
        Form::WeldPlates => make.weld_plates(blocks)?,
        Form::WallSeam => make.wall_seam(blocks)?,
        Form::CrossBars => make.cross_bars(blocks)?,
        _ => return Err(Refusal::NotTouching),
    }
    Ok(make.r)
}

/// The strip cast on `support` with the floors and what stands through them, `over` it.
pub fn on_support(j: &Joint, support: &Support, over: &[Block]) -> Result<JoinResult, Refusal> {
    j.check().map_err(|_| Refusal::NotPositive)?;
    let mut make = Make { j, r: JoinResult::default() };
    make.infill(support, over)?;
    Ok(make.r)
}

/// The connector with the sizes that fit `blocks`: as it is where it fits, else less deep, with
/// fewer of them along the seam, or shorter.
pub fn fitted(j: &Joint, blocks: &[Block]) -> Result<Joint, Refusal> {
    let first = match cuts(j, blocks) {
        Ok(_) => return Ok(*j),
        Err(why) => why,
    };
    if first != Refusal::BoltsDoNotFit {
        return Err(first);
    }
    let thin = blocks.iter().map(Block::height).fold(f64::INFINITY, f64::min);
    let shallow = (0.6 * thin * 100.0).floor() / 100.0;
    let rows = j.count(P::Number).max(1);
    for scale in [1.0, 0.8, 0.6, 0.45, 0.3] {
        for n in (1..=rows).rev() {
            let mut tried = j.with(P::Number, n as f64);
            if matches!(j.form, Form::Hammer | Form::Slot) {
                tried = tried.with(P::Depth, j.get(P::Depth).min(shallow));
            }
            for p in [P::Length, P::Anchor] {
                tried = tried.with(p, (j.get(p) * scale * 100.0).round() / 100.0);
            }
            if tried.check().is_ok() && cuts(&tried, blocks).is_ok() {
                return Ok(tried);
            }
        }
    }
    Err(first)
}

/// The connector `j` as it is between two blocks: one of a single floor joins the slabs either
/// side of each joint, or a slab and what is beside it.
pub fn between(j: &Joint) -> Cow<'_, Joint> {
    if joins_blocks(j.form) && j.members == 1 {
        Cow::Owned(j.joining(2))
    } else {
        Cow::Borrowed(j)
    }
}

/// What `j` makes in one floor, all of it done to that floor: slots in the ends of its slabs,
/// hammerheads along its outer sides, or either in joint `Seam` between its slabs (in each one
/// for none), where it fits.
pub fn in_floor(j: &Joint, floor: &Floor) -> Result<JoinResult, Refusal> {
    j.check().map_err(|_| Refusal::NotPositive)?;
    let two = between(j);
    let one = j.count(P::Seam);
    let mut all = JoinResult::default();
    let mut why = Refusal::NotTouching;
    if j.form == Form::Slot {
        for plank in &floor.planks {
            let mut make = Make { j, r: JoinResult::default() };
            match make.slots(plank) {
                Ok(()) => {
                    all.removals.extend(make.r.removals);
                    all.parts.extend(make.r.parts);
                }
                Err(e) => why = e,
            }
        }
        return if all.parts.is_empty() { Err(why) } else { Ok(all) };
    }
    // (what is beside an outer side is not there: nothing is taken out of it)
    let outer = j.form == Form::Hammer && j.count(P::Sides) < 2;
    for (k, pair) in floor.pairs(j).iter().enumerate() {
        if one != 0 && one != k + 1 {
            continue;
        }
        match cuts(&two, pair) {
            Ok(made) => {
                all.removals.extend(made.removals.into_iter().filter(|(k, _)| !outer || *k == 0).map(|(_, s)| (0, s)));
                all.parts.extend(made.parts);
            }
            Err(e) => why = e,
        }
    }
    if all.parts.is_empty() { Err(why) } else { Ok(all) }
}

/// A hollow-core slab of 1200 by 200 with four wide cores, as the examples have it.
fn plank() -> ProfileDef {
    let (w, h) = (0.6, 0.1);
    let holes = (0..4)
        .map(|k| {
            let mut ring = core_ring(DVec2::new((f64::from(k) - 1.5) * 0.29, 0.0), 0.205, 0.145);
            ring.reverse();
            ring
        })
        .collect();
    let side = slab_side(2.0 * h).map(|q| DVec2::new(w - q.x + slab_side(2.0 * h)[0].x, q.y - h));
    ProfileDef::Polygon { outer: side.into_iter().chain(side.into_iter().rev().map(|q| DVec2::new(-q.x, q.y))).collect(), holes }
}

/// Slabs and walls the connector `j` joins, round the origin: what its picture shows.
pub fn example(j: &Joint) -> Vec<LinearDef> {
    let line = |a: [f64; 3], b: [f64; 3], profile: ProfileDef| LinearDef { start: DVec3::from(a), end: DVec3::from(b), profile, roll: 0.0, role: Default::default() };
    let solid = |width: f64, height: f64| ProfileDef::Rectangle { width, height };
    match (j.form, j.members) {
        (Form::Hammer, 2) if j.count(P::Sides) < 2 => vec![line([-0.6, -1.0, -0.1], [-0.6, 1.0, -0.1], plank()), line([0.13, -1.0, -0.2], [0.13, 1.0, -0.2], solid(0.25, 0.4))],
        (Form::Hammer | Form::SeamBar, _) => vec![line([-0.602, -1.0, -0.1], [-0.602, 1.0, -0.1], plank()), line([0.602, -1.0, -0.1], [0.602, 1.0, -0.1], plank())],
        (Form::CrossBars, _) => {
            // the plates of the slabs, before anything is cast on them
            let h = j.get(P::Height);
            vec![line([-0.602, -0.6, -h / 2.0], [-0.602, 0.6, -h / 2.0], solid(1.2, h)), line([0.602, -0.6, -h / 2.0], [0.602, 0.6, -h / 2.0], solid(1.2, h))]
        }
        (Form::Infill, n) => {
            // 100 of each floor on a beam, on strips 10 thick
            let wide = if n > 2 { 0.5 } else { 0.3 };
            let mut all = vec![line([-0.6, 0.0, -0.41], [0.6, 0.0, -0.41], solid(wide, 0.4)), line([0.0, -1.6, -0.1], [0.0, 0.1 - wide / 2.0, -0.1], plank())];
            if n > 2 {
                all.push(line([0.0, wide / 2.0 - 0.1, -0.1], [0.0, 1.6, -0.1], plank()));
            }
            all
        }
        (Form::Slot, n) => {
            // on a wall 200 thick, 70 of it under each slab, on strips 10 thick
            let mut all = vec![line([-0.6, 0.0, -0.71], [0.6, 0.0, -0.71], solid(0.2, 1.0)), line([0.0, -1.6, -0.1], [0.0, -0.03, -0.1], plank())];
            if n > 2 {
                all.push(line([0.0, 0.03, -0.1], [0.0, 1.6, -0.1], plank()));
            }
            all
        }
        (Form::Ducts, n) => {
            let wall = || solid(0.2, 1.0);
            let deck = if n > 2 { 0.21 } else { 0.0 };
            let mut all = vec![line([-0.9, 0.0, -0.52 - deck], [0.9, 0.0, -0.52 - deck], wall()), line([-0.9, 0.0, 0.5], [0.9, 0.0, 0.5], wall())];
            if n > 2 {
                all.push(line([0.0, -1.2, -0.13], [0.0, -0.03, -0.13], plank()));
            }
            all
        }
        _ => vec![line([-1.0, 0.0, 0.0], [-0.01, 0.0, 0.0], solid(0.2, 1.4)), line([0.01, 0.0, 0.0], [1.0, 0.0, 0.0], solid(0.2, 1.4))],
    }
}
