//! Connectors: what a parametric connection of the library (`bim_library::joint`) makes of the
//! one to four members it joins. Its plates, bolts and welds are parts; what it takes out of a
//! member (a hole, a slot, a housing) and what it adds to one (a dovetail, a tenon, a corbel)
//! changes that member's own body.
//!
//! - **The first member runs through** (or is the column stood on), the others end on it; in a
//!   splice and on a node plate all of them end.
//! - **On what it sits** ([`Branch`]): on the outermost face of the first member, or against the
//!   web between its flanges where the branch meets that; the branch is then coped round them.
//! - **Every size is the connector's own.** What does not fit is refused
//!   ([`Refusal::BoltsDoNotFit`]); [`fitted`] looks for the nearest sizes that do.

use crate::bolt;
use crate::element::{LinearDef, PartSolid};
use crate::join::{butt_frame, butt_to_profile, end_welds, fillet, in_line, ring, JoinResult, Member, MemberEnd, ProfileFace};
use crate::precast;
use crate::profile::{Profile, ProfileDef};
use crate::solid::{Axes, Plane, Solid};
use crate::Refusal;
use bim_library::bolt::{Bolt, Grade};
use bim_library::joint::{Form, Joint, Material, Param as P, Place};
use glam::{DVec2, DVec3};

const PLATE: &str = "IfcPlate";
const BOLT: &str = bolt::CLASS;
const PART: &str = "IfcBuildingElementPart";

/// Where a straight line across a profile enters and leaves it: the values along `dir` where
/// the line at `s` along `e` crosses its rings, the farthest first.
fn crossings(profile: &Profile, dir: DVec2, e: DVec2, s: f64) -> Vec<f64> {
    let mut at = Vec::new();
    for ring in profile.rings() {
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            let (ea, eb) = (a.dot(e) - s, b.dot(e) - s);
            if (ea < 0.0) != (eb < 0.0) {
                at.push((a + (b - a) * (ea / (ea - eb))).dot(dir));
            }
        }
    }
    at.sort_by(|a, b| b.total_cmp(a));
    at
}

/// How thick `first` is under the point `at` of a face of it that looks along `n`: its flange, its
/// web, or the wall of a tube.
pub(crate) fn steel_under(first: &Member, at: DVec3, n: DVec3) -> f64 {
    let across = n.cross(first.axes.z);
    let flat = |d: DVec3| DVec2::new(d.dot(first.axes.x), d.dot(first.axes.y));
    let q = at - first.start();
    let level = flat(n).dot(flat(q));
    let through = crossings(&first.profile, flat(n), flat(across), flat(q).dot(flat(across)) + 1e-7);
    // the first stretch of steel at or under the face
    through.chunks_exact(2).find(|c| c[1] < level - 1e-6).map_or(0.0, |c| level.min(c[0]) - c[1])
}

/// The sizes of a member's section a connector is laid out by, in the profile's own axes.
#[derive(Debug, Clone, Copy)]
struct Section {
    lo: DVec2,
    hi: DVec2,
    /// The web's two faces (the outer faces of a tube or a solid section).
    web: (f64, f64),
    /// Between the root fillets: the straight part of the web's height.
    flat: (f64, f64),
    /// The flange's thickness; 0 for a section without flanges on both sides of its web.
    flange: f64,
}

impl Section {
    fn of(m: &Member) -> Self {
        let p = &m.profile;
        let (lo, hi) = p.outer().iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
        let across = crossings(p, DVec2::X, DVec2::Y, (lo.y + hi.y) / 2.0 + 1e-7);
        let web = (across.last().copied().unwrap_or(lo.x), across.first().copied().unwrap_or(hi.x));
        let up = |x: f64| crossings(p, DVec2::Y, DVec2::X, x);
        let tip = up(hi.x * 0.9);
        let hollow = !p.holes().is_empty();
        let open = !hollow && tip.len() >= 4;
        let beside = up(web.1 + 0.0005);
        Section {
            lo,
            hi,
            web,
            flat: if open && beside.len() >= 4 { (beside[beside.len() - 2], beside[1]) } else { (lo.y, hi.y) },
            flange: if open { tip[0] - tip[1] } else { 0.0 },
        }
    }

    fn open(&self) -> bool {
        self.flange > 0.0
    }

    fn width(&self) -> f64 {
        self.hi.x - self.lo.x
    }

    fn depth(&self) -> f64 {
        self.hi.y - self.lo.y
    }
}

/// A member that ends on the first one: its end, where it sits and the directions there.
struct Branch<'a> {
    m: &'a Member,
    which: MemberEnd,
    /// Along it, from its end into it.
    into: DVec3,
    /// Out of the first member's face towards it; up its own depth on that face; across.
    n: DVec3,
    u: DVec3,
    v: DVec3,
    /// Where its axis meets the face it sits on.
    o: DVec3,
    /// How far the first member's outermost face lies past that face (its flanges).
    beyond: f64,
    /// The face it sits on is free this far along `u` and `v` (a flange bounds it).
    free: (DVec2, DVec2),
    /// Its own outline on the face: along `u` and `v`.
    lo: DVec2,
    hi: DVec2,
    cope: Option<Solid>,
    /// Along the first member, and how thick it is there under a point of the face.
    first: &'a Member,
    s: Section,
}

impl<'a> Branch<'a> {
    fn of(first: &'a Member, m: &'a Member) -> Result<Self, Refusal> {
        let face = ProfileFace::of(first, m)?;
        let (which, foot, n) = butt_frame(first, m)?;
        let (q, into) = m.end_of(which);
        let rise = into.dot(n);
        if rise < 0.15 {
            return Err(Refusal::Parallel);
        }
        let across = n.cross(first.axes.z);
        let flat = |d: DVec3| DVec2::new(d.dot(first.axes.x), d.dot(first.axes.y));
        let tip = first.profile.support(flat(n));
        let (_, plane, cope) = butt_to_profile(first, m)?;
        let mid = face.surface((q - foot).dot(across)).unwrap_or(tip);
        let root = (plane.point - foot).dot(n).max(mid.min(tip));
        let clear = face.clear(root).unwrap_or((None, None));
        let o = q + into * ((root - (q - foot).dot(n)) / rise);
        let u = (m.axes.y - n * m.axes.y.dot(n)).try_normalize().ok_or(Refusal::Parallel)?;
        let v = n.cross(u);
        // the bounds across the first member, along whichever of u and v that is
        let (mut free_lo, mut free_hi) = (DVec2::splat(f64::NEG_INFINITY), DVec2::splat(f64::INFINITY));
        let at = (o - foot).dot(across);
        let mut bound = |k: usize, d: f64| {
            if d.abs() > 0.9 {
                let (a, b) = (clear.0.map(|c| (c - at) / d), clear.1.map(|c| (c - at) / d));
                let (a, b) = if d > 0.0 { (a, b) } else { (b, a) };
                free_lo[k] = a.unwrap_or(f64::NEG_INFINITY);
                free_hi[k] = b.unwrap_or(f64::INFINITY);
            }
        };
        bound(0, u.dot(across));
        bound(1, v.dot(across));
        let mut b = Branch { m, which, into, n, u, v, o, beyond: tip - root, free: (free_lo, free_hi), lo: DVec2::ZERO, hi: DVec2::ZERO, cope, first, s: Section::of(m) };
        let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
        for p in m.profile.outer() {
            let at = b.on_face(p.x, p.y);
            lo = lo.min(at);
            hi = hi.max(at);
        }
        (b.lo, b.hi) = (lo, hi);
        Ok(b)
    }

    /// Where a line along it through the point (`x`, `y`) of its profile meets the face.
    fn on_face(&self, x: f64, y: f64) -> DVec2 {
        let c = self.m.axes.x * x + self.m.axes.y * y;
        let c = c - self.into * (c.dot(self.n) / self.into.dot(self.n));
        DVec2::new(c.dot(self.u), c.dot(self.v))
    }

    fn at(&self, u: f64, v: f64, n: f64) -> DVec3 {
        self.o + self.u * u + self.v * v + self.n * n
    }

    /// Whether it leaves the face at an angle: a brace, not a beam or a rafter.
    fn skew(&self) -> bool {
        self.into.dot(self.n) < 0.9
    }

    /// The thickness of the first member under the face at (`u`, `v`): of its flange, its web,
    /// or the wall of a tube.
    fn grip(&self, u: f64, v: f64) -> f64 {
        steel_under(self.first, self.at(u, v, 0.0), self.n)
    }

    /// Whether the point (`u`, `v`) of the face lies on the first member, `edge` from its ends.
    fn on_first(&self, u: f64, v: f64, edge: f64) -> bool {
        let along = (self.at(u, v, 0.0) - self.first.start()).dot(self.first.axes.z);
        along >= edge && along <= self.first.length - edge
    }
}

/// A bolt through a face of the first member (see [`Make::faced`]), and which part and which bolt
/// of the join it is.
struct Faced {
    at: DVec3,
    n: DVec3,
    plate: f64,
    part: usize,
    bolt: usize,
}

/// What is being made, with the sizes it is made by.
struct Make<'a> {
    j: &'a Joint,
    r: JoinResult,
    /// The holes in the first member: two branches on both sides of a web share theirs.
    drilled: Vec<(DVec3, DVec3)>,
    /// The bolts through a face of the first member: where, along which way out of it, and the
    /// plate under their heads. A plate on the other side of a web gets the same bolts.
    faced: Vec<Faced>,
    /// Along the first member, where it has stiffeners.
    stations: Vec<f64>,
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<DVec2> {
    vec![DVec2::new(x0, y0), DVec2::new(x1, y0), DVec2::new(x1, y1), DVec2::new(x0, y1)]
}

/// The corners of a circle's polygon round the origin.
fn disc(radius: f64) -> Vec<DVec2> {
    ring(DVec2::ZERO, 2.0 * radius)
}

/// `n` places from `a` to `b`, both of them; the middle for one.
pub(crate) fn spread(n: usize, a: f64, b: f64) -> Vec<f64> {
    if n < 2 {
        return vec![(a + b) / 2.0; n];
    }
    (0..n).map(|k| a + (b - a) * k as f64 / (n - 1) as f64).collect()
}

/// `n` places `pitch` apart, around 0.
fn centred(n: usize, pitch: f64) -> Vec<f64> {
    let half = pitch * n.saturating_sub(1) as f64 / 2.0;
    spread(n, -half, half)
}

/// The convex outline round `points`, against the clock.
fn hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| a.distance(*b) < 1e-7);
    let half = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut out: Vec<DVec2> = Vec::new();
        for p in points {
            while out.len() >= 2 && (out[out.len() - 1] - out[out.len() - 2]).perp_dot(p - out[out.len() - 1]) <= 1e-12 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut lower = half(&mut points.iter().copied());
    lower.extend(half(&mut points.iter().rev().copied()));
    lower
}

/// What of a convex outline lies on the side of the line `normal · p = c` its normal points to.
fn clip(outline: &[DVec2], normal: DVec2, c: f64) -> Vec<DVec2> {
    let out = |p: DVec2| p.dot(normal) - c;
    let mut kept = Vec::new();
    for k in 0..outline.len() {
        let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
        let (da, db) = (out(a), out(b));
        if da >= 0.0 {
            kept.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            kept.push(a + (b - a) * (da / (da - db)));
        }
    }
    kept
}

/// How far `outline` reaches along `d` from `a` within `half` on both sides of that line.
fn along_strip(outline: &[DVec2], a: DVec2, d: DVec2, half: f64) -> f64 {
    let side = d.perp();
    let within = clip(&clip(outline, side, a.dot(side) - half), -side, -a.dot(side) - half);
    within.iter().map(|p| (*p - a).dot(d)).fold(0.0, f64::max)
}

impl Make<'_> {
    fn get(&self, p: P) -> f64 {
        self.j.get(p)
    }

    fn metal(&self) -> &'static str {
        self.j.metal.key()
    }

    /// How far a bolt's end stands out past what it holds.
    fn out(&self) -> f64 {
        0.8 * self.get(P::Bolt) + 0.004
    }

    #[allow(clippy::too_many_arguments)]
    fn solid(&mut self, class: &'static str, material: &str, outline: Vec<DVec2>, holes: Vec<Vec<DVec2>>, o: DVec3, x: DVec3, z: DVec3, depth: f64) -> Result<(), Refusal> {
        let solid = Solid::extrude(&Profile::new(outline, holes)?, &Axes::new(o, x, z)?, depth)?;
        self.r.parts.push(PartSolid { class, solid, material: Some(material.to_string()) });
        Ok(())
    }

    /// A plate of the connector's own metal.
    fn plate(&mut self, outline: Vec<DVec2>, spots: &[DVec2], o: DVec3, x: DVec3, z: DVec3, thick: f64) -> Result<(), Refusal> {
        let hole = self.get(P::Hole).max(self.get(P::Bolt));
        let holes = if hole > 0.0 { spots.iter().map(|c| ring(*c, hole)).collect() } else { Vec::new() };
        self.solid(PLATE, self.metal(), outline, holes, o, x, z, thick)
    }

    fn grade(&self) -> Grade {
        Grade::of_code(self.get(P::BoltGrade)).unwrap_or_default()
    }

    /// Whether there is a washer under the head and under the nut.
    fn washers(&self) -> (bool, bool) {
        let n = self.j.count(P::Washers);
        (n == 0, n < 2)
    }

    /// A bolt through what is between `from` and `to` along `dir` through `at`, with its nut and
    /// washers: its head on the side of `to`, or on the other when it is turned round. On timber
    /// its washers are three times as wide as it is.
    fn set(&mut self, at: DVec3, dir: DVec3, from: f64, to: f64) -> Result<(), Refusal> {
        let (dir, from, to) = if self.j.on(P::BoltTurn) { (-dir, -to, -from) } else { (dir, from, to) };
        let d = self.get(P::Bolt);
        let on_timber = matches!(self.j.form, Form::Lap | Form::Step);
        match Bolt::for_grip(d, to - from, self.grade(), if on_timber { (true, true) } else { self.washers() }, on_timber.then_some((3.0 * d, 0.3 * d))) {
            Some(b) => self.r.fasten(b, at, dir, from, to),
            None => self.bolt(at, dir, from - self.out(), to + self.out(), "steel"),
        }
    }

    /// A bolt that ends `deep` in a solid member, its head on what lies `to` over that.
    fn ending(&mut self, at: DVec3, dir: DVec3, deep: f64, to: f64) -> Result<(), Refusal> {
        let washer = self.washers().0 || matches!(self.j.form, Form::Lap | Form::Step);
        match bolt::ending(self.get(P::Bolt), deep, to, self.grade(), washer) {
            Some(b) => self.r.fasten(b, at, dir, -deep, to),
            None => self.bolt(at, dir, -deep, to + self.out(), "steel"),
        }
    }

    /// The bolt of a plate `t` thick at (`u`, `v`) on the face `b` sits on, and its hole: through a
    /// flange or a wall, or a hand deep into a solid member.
    fn on_face(&mut self, b: &Branch, u: f64, v: f64, t: f64) -> Result<(), Refusal> {
        let (at, grip) = (b.at(u, v, 0.0), b.grip(u, v));
        // a plate on the other side of the web there: one bolt through both
        let same = |f: &&Faced| f.n.dot(b.n) < -0.99 && (at - f.at).cross(b.n).length() < 0.002 && (at - f.at).length() < 0.08;
        if let Some((far, part, bolt)) = self.faced.iter().find(same).map(|f| ((at - f.at).dot(b.n) + f.plate, f.part, f.bolt)) {
            let count = self.r.bolts.len();
            self.set(at, b.n, -far, t)?;
            if let Some(whole) = self.r.parts.pop() {
                self.r.parts[part] = whole;
            }
            if let Some(whole) = self.r.bolts.pop().filter(|_| count > bolt) {
                self.r.bolts[bolt] = whole;
            }
            return Ok(());
        }
        if grip <= 0.06 {
            self.faced.push(Faced { at, n: b.n, plate: t, part: self.r.parts.len(), bolt: self.r.bolts.len() });
        }
        let deep = if grip > 0.06 {
            self.ending(at, b.n, grip.min(0.12), t)?;
            grip.min(0.12)
        } else {
            self.set(at, b.n, -grip, t)?;
            grip
        };
        self.drill(0, at, b.n, -deep - 0.001, 0.001, self.get(P::Hole))
    }

    fn screw(&mut self, at: DVec3, dir: DVec3, deep: f64, to: f64) -> Result<(), Refusal> {
        self.r.parts.push(bolt::screw(self.get(P::Bolt), at, dir, deep, to)?);
        Ok(())
    }

    /// A plain rod (a dowel, a bar, a peg) from `from` to `to` along `dir` through `at`.
    fn bolt(&mut self, at: DVec3, dir: DVec3, from: f64, to: f64, material: &str) -> Result<(), Refusal> {
        let x = dir.any_orthonormal_vector();
        self.solid(BOLT, material, disc(self.get(P::Bolt) / 2.0), Vec::new(), at + dir * from, x, dir, to - from)
    }

    /// A round hole of `size` in member `k`.
    fn drill(&mut self, k: usize, at: DVec3, dir: DVec3, from: f64, to: f64, size: f64) -> Result<(), Refusal> {
        if size <= 0.0 || to - from <= 1e-6 {
            return Ok(());
        }
        if k == 0 {
            // once, though a branch on the other side of the web asks for it too
            if self.drilled.iter().any(|(p, d)| (at - *p).cross(*d).length() < 0.002 && (at - *p).length() < 0.15 && d.dot(dir).abs() > 0.99) {
                return Ok(());
            }
            self.drilled.push((at, dir));
        }
        let axes = Axes::new(at + dir * from, dir.any_orthonormal_vector(), dir)?;
        self.r.removals.push((k, Solid::extrude(&Profile::new(disc(size / 2.0), Vec::new())?, &axes, to - from)?));
        Ok(())
    }

    /// Holes for the bolts at `spots` along `dir`, `through` deep on both sides, in part `part`:
    /// in the leg of an angle, which is one body.
    fn pierce(&mut self, part: usize, spots: &[DVec3], dir: DVec3, through: f64) -> Result<(), Refusal> {
        let round = Profile::new(disc(self.get(P::Hole).max(self.get(P::Bolt)) / 2.0), Vec::new())?;
        for at in spots {
            let hole = Solid::extrude(&round, &Axes::new(*at - dir * through, dir.any_orthonormal_vector(), dir)?, 2.0 * through)?;
            self.r.parts[part].solid = crate::boolean(&self.r.parts[part].solid, &hole, crate::BooleanOp::Difference)?;
        }
        Ok(())
    }

    /// How far a bolt's washer reaches from its middle.
    fn washer(&self) -> f64 {
        let d = self.get(P::Bolt);
        Bolt::for_grip(d, 0.02, self.grade(), (true, true), None).and_then(|b| b.washer()).map_or(d, |w| w.0 / 2.0)
    }

    /// Takes `outline` × `depth` out of member `k`.
    fn cut(&mut self, k: usize, outline: Vec<DVec2>, o: DVec3, x: DVec3, z: DVec3, depth: f64) -> Result<(), Refusal> {
        self.r.removals.push((k, Solid::extrude(&Profile::new(outline, Vec::new())?, &Axes::new(o, x, z)?, depth)?));
        Ok(())
    }

    fn add(&mut self, k: usize, outline: Vec<DVec2>, o: DVec3, x: DVec3, z: DVec3, depth: f64) -> Result<(), Refusal> {
        self.r.additions.push((k, Solid::extrude(&Profile::new(outline, Vec::new())?, &Axes::new(o, x, z)?, depth)?));
        Ok(())
    }

    fn weld(&mut self, a: DVec3, b: DVec3, u: DVec3, v: DVec3) -> Result<(), Refusal> {
        let throat = self.get(P::Weld);
        if throat > 0.0 && a.distance(b) > 1e-4 {
            self.r.parts.push(fillet(a, b, u, v, throat)?);
        }
        Ok(())
    }

    /// The welds that hold `m`'s end on a plate at `at`: round it for a round tube or bar, else
    /// along its flanges and beside its web.
    fn weld_end(&mut self, m: &Member, at: DVec3, into: DVec3) -> Result<(), Refusal> {
        let throat = self.get(P::Weld);
        let outer = m.profile.outer();
        let radius = outer.iter().map(|p| p.length()).fold(0.0, f64::max);
        if throat > 0.0 && outer.len() > 12 && outer.iter().all(|p| (p.length() - radius).abs() < 0.002) {
            let leg = throat * std::f64::consts::SQRT_2;
            return self.solid("IfcFastener", "steel", disc(radius + 0.6 * leg), vec![disc(radius)], at, m.axes.x, into, leg);
        }
        end_welds(m, at, into, throat, &mut self.r.parts)
    }

    /// Ends branch `k` at `stop` from the face it sits on, coped round what stands past it.
    fn stop(&mut self, k: usize, b: &Branch, stop: f64) -> Result<(), Refusal> {
        self.r.trims.push((k, b.which, Plane { point: b.o + b.n * stop, normal: -b.n }));
        if stop >= b.beyond {
            return Ok(());
        }
        // what of it would run into the first member's flanges is cut out square, as a shop
        // does; into the curve of a round one it is cut to that curve
        let past = b.beyond + 0.01;
        let bounded = b.free.0.x.is_finite() || b.free.1.x.is_finite() || b.free.0.y.is_finite() || b.free.1.y.is_finite();
        if !bounded {
            if let Some(cope) = &b.cope {
                self.r.removals.push((k, cope.clone()));
            }
            return Ok(());
        }
        let (lo, hi) = (b.lo - 0.02, b.hi + 0.02);
        let boxes = [
            (b.hi.x > b.free.1.x, rect(b.free.1.x - 0.002, lo.y, hi.x, hi.y)),
            (b.lo.x < b.free.0.x, rect(lo.x, lo.y, b.free.0.x + 0.002, hi.y)),
            (b.hi.y > b.free.1.y, rect(lo.x, b.free.1.y - 0.002, hi.x, hi.y)),
            (b.lo.y < b.free.0.y, rect(lo.x, lo.y, hi.x, b.free.0.y + 0.002)),
        ];
        for (_, outline) in boxes.into_iter().filter(|(needed, _)| *needed) {
            self.cut(k, outline, b.at(0.0, 0.0, stop - 0.01), b.u, b.n, past - stop + 0.01)?;
        }
        Ok(())
    }

    /// Stiffeners on both sides of the first member's web, at `levels` along `b`'s depth: across
    /// from the flange the branch pulls or presses on. Nothing where the branch is not on a flange.
    fn stiffen(&mut self, b: &Branch, levels: &[f64], thick: f64) -> Result<(), Refusal> {
        let s = Section::of(b.first);
        if !s.open() || b.n.dot(b.first.axes.y).abs() < 0.9 || thick <= 0.0 {
            return Ok(());
        }
        for level in levels {
            let station = (b.at(*level, 0.0, 0.0) - b.first.start()).dot(b.first.axes.z);
            if station < thick || station > b.first.length - thick || self.stations.iter().any(|t| (t - station).abs() < 1.5 * thick) {
                continue;
            }
            self.stations.push(station);
            self.stiffener(b.first, &s, station, thick)?;
        }
        Ok(())
    }

    /// A pair of plates between the flanges of `m`, one on each side of its web, their inner
    /// corners cut clear of the root fillets, welded to the web.
    fn stiffener(&mut self, m: &Member, s: &Section, station: f64, thick: f64) -> Result<(), Refusal> {
        let (y0, y1) = (s.lo.y + s.flange, s.hi.y - s.flange);
        let snip = (s.flat.0 - y0).max(0.004) + 0.002;
        let o = m.start() + m.axes.z * (station - thick / 2.0);
        for (web, tip) in [(s.web.1 + self.get(P::Doubler), s.hi.x - 0.002), (s.web.0, s.lo.x + 0.002)] {
            let side = (tip - web).signum();
            if (tip - web).abs() <= snip + 0.005 {
                continue;
            }
            let mut outline = vec![DVec2::new(web, y0 + snip), DVec2::new(web + side * snip, y0), DVec2::new(tip, y0), DVec2::new(tip, y1), DVec2::new(web + side * snip, y1), DVec2::new(web, y1 - snip)];
            if side < 0.0 {
                outline.reverse();
            }
            self.plate(outline, &[], o, m.axes.x, m.axes.z, thick)?;
            let on = |y: f64, z: f64| o + m.axes.x * web + m.axes.y * y + m.axes.z * z;
            self.weld(on(y0 + snip, thick), on(y1 - snip, thick), m.axes.z, m.axes.x * side)?;
            self.weld(on(y0 + snip, 0.0), on(y1 - snip, 0.0), -m.axes.z, m.axes.x * side)?;
        }
        Ok(())
    }

    /// A plate against the first member's web, over the depth of the joint.
    fn doubler(&mut self, b: &Branch, lo: f64, hi: f64) -> Result<(), Refusal> {
        let (thick, s) = (self.get(P::Doubler), Section::of(b.first));
        if thick <= 0.0 || !s.open() || b.n.dot(b.first.axes.y).abs() < 0.9 {
            return Ok(());
        }
        let m = b.first;
        let at = |u: f64| (b.at(u, 0.0, 0.0) - m.start()).dot(m.axes.z);
        let (a, c) = (at(lo).min(at(hi)).max(0.0), at(lo).max(at(hi)).min(m.length));
        let o = m.start() + m.axes.x * s.web.1 + m.axes.z * a;
        // seen along the profile's x: z along the member, y down its depth
        self.plate(rect(0.0, -s.flat.1, c - a, -s.flat.0), &[], o, m.axes.z, m.axes.x, thick).or_else(|_| Err(Refusal::BoltsDoNotFit))
    }

    /// A haunch under (`side` −1) or over (1) a branch that ends at `start` from its face: a web
    /// that tapers out over the haunch's length, and the flange along it.
    fn haunch(&mut self, b: &Branch, start: f64, side: f64) -> Result<(), Refusal> {
        let (length, depth) = (self.get(P::Haunch), self.get(P::HaunchDepth));
        let s = &b.s;
        let (thick, flange) = ((s.web.1 - s.web.0).min(0.02), if s.open() { s.flange } else { 0.01 });
        let y = if side < 0.0 { s.lo.y } else { s.hi.y };
        let face = |y: f64| {
            let c = b.on_face(0.0, y);
            b.at(c.x, c.y, 0.0) + b.into * (start / b.into.dot(b.n))
        };
        let (a, c) = (face(y), face(y + side * depth));
        let e = a + b.into * length;
        // in the plane of the web: x along the branch, y up its depth
        let (x, up) = (b.into, b.m.axes.y);
        let z = x.cross(up);
        let flat = |p: DVec3| DVec2::new((p - a).dot(x), (p - a).dot(up));
        let web = b.m.axes.x * ((s.web.0 + s.web.1) / 2.0);
        let mut outline = vec![flat(a), flat(e), flat(c)];
        if side > 0.0 {
            outline.reverse();
        }
        self.plate(outline, &[], a + web - z * (thick / 2.0), x, z, thick)?;
        // the flange lies on the slope, its thickness outwards
        let (p, q) = (flat(c), flat(e));
        let mut outward = (q - p).perp().normalize_or_zero();
        if outward.y * side < 0.0 {
            outward = -outward;
        }
        let wide = s.width();
        let mut slope = vec![p, q, q + outward * flange, p + outward * flange];
        // square against the plate at the end
        let foot = p + (q - p) * (flange * (outward.x.min(0.0)).abs() / (q - p).x.abs().max(1e-6));
        slope[0] = foot;
        slope[3] = foot + outward * flange;
        if side > 0.0 {
            // against the clock again
        } else {
            slope.reverse();
        }
        self.plate(slope, &[], a + b.m.axes.x * ((s.lo.x + s.hi.x) / 2.0) - z * (wide / 2.0), x, z, wide)
    }

    /// A rib in the corner between an end plate and the flange of the member welded to it: from
    /// `a`, where the flange's outer face meets the plate, to `c` at the plate's edge, and along
    /// the member `into`. Its corner is cut clear of the flange's weld, its two tips are square.
    /// `n` is out of the plate. Nothing where the plate does not stand out.
    fn rib(&mut self, a: DVec3, c: DVec3, into: DVec3, n: DVec3, thick: f64) -> Result<(), Refusal> {
        let along = c - a;
        let up = (along - into * along.dot(into)).normalize_or_zero();
        let height = along.dot(up);
        if height < 0.03 {
            return Ok(());
        }
        let snip = (self.get(P::Weld) * std::f64::consts::SQRT_2 + 0.002).clamp(0.01, 0.4 * height);
        let tip = (0.25 * height).min(0.02);
        // under 30 degrees, on whole 5 mm
        let length = or(self.get(P::RibLength), (height * 3f64.sqrt() / 0.005).round() * 0.005).max(tip + snip + 0.01);
        let flat = |p: DVec3| DVec2::new((p - a).dot(into), (p - a).dot(up));
        let (top, corner) = (flat(c), flat(a + along.normalize() * snip));
        let outline = vec![DVec2::new(snip, 0.0), DVec2::new(length, 0.0), DVec2::new(length, tip), top + DVec2::X * tip, top, corner];
        let z = into.cross(up);
        self.plate(outline, &[], a - z * (thick / 2.0), into, z, thick)?;
        for side in [-z, z] {
            let on = |q: DVec2| a + into * q.x + up * q.y + side * (thick / 2.0);
            self.weld(on(DVec2::new(snip, 0.0)), on(DVec2::new(length, 0.0)), up, side)?;
            self.weld(on(corner), on(top), n, side)?;
        }
        Ok(())
    }

    /// How thick the ribs on a member's end plate are, and where across the plate they stand:
    /// over its web, or in the middle of the plate where a bolt is in the way there. `spots` are
    /// the bolts across.
    fn rib_place(&self, s: &Section, web: f64, mid: f64, spots: &[f64]) -> Result<(f64, f64), Refusal> {
        let own = if s.open() { ((s.web.1 - s.web.0) * 1000.0 - 1e-6).ceil() / 1000.0 } else { 0.01 };
        let thick = or(self.get(P::RibThickness), own.clamp(0.008, 0.02));
        let clear = |v: &f64| spots.iter().all(|q| (q - v).abs() > thick / 2.0 + 0.9 * self.get(P::Bolt));
        [web, mid].into_iter().find(clear).map(|v| (v, thick)).ok_or(Refusal::BoltsDoNotFit)
    }

    /// The ribs on an end plate that ends at `u0` and `u1`: over the branch, and under it for two.
    fn plate_ribs(&mut self, b: &Branch, t: f64, (u0, u1): (f64, f64), across: &[f64], (above, below): (bool, bool)) -> Result<(), Refusal> {
        let n = self.j.count(P::PlateRibs);
        if n == 0 {
            return Ok(());
        }
        let x = if b.s.open() { (b.s.web.0 + b.s.web.1) / 2.0 } else { (b.s.lo.x + b.s.hi.x) / 2.0 };
        let (v, thick) = self.rib_place(&b.s, b.on_face(x, 0.0).y, (b.lo.y + b.hi.y) / 2.0, across)?;
        for (on, y, edge) in [(above, b.s.hi.y, u1), (below && n > 1, b.s.lo.y, u0)] {
            let foot = b.on_face(x, y).x;
            // nothing where the plate ends short of the flange
            if on && (edge - foot) * y.signum() > 0.0 {
                // (on a slope the flange meets the plate's near face further on than its far one)
                let a = b.at(foot, v, 0.0) + b.into * (t / b.into.dot(b.n));
                self.rib(a, b.at(edge, v, t), b.into, b.n, thick)?;
            }
        }
        Ok(())
    }

    /// The rows of bolts of a plate on the end of a section from `lo` to `hi` (with flanges
    /// `flange` thick), `top` and `bottom` past it: a row in the middle of what stands out where
    /// that holds one, the others spread between the flanges.
    fn rows(&self, lo: f64, hi: f64, flange: f64, top: f64, bottom: f64) -> Result<Vec<f64>, Refusal> {
        let hole = self.get(P::Hole);
        let mut at = Vec::new();
        if bottom >= 2.4 * hole {
            at.push(lo - bottom / 2.0);
        }
        let (a, b) = ((lo + flange).max(lo - bottom) + 1.5 * hole, (hi - flange).min(hi + top) - 1.5 * hole);
        let n = self.j.count(P::Rows);
        if n > 0 && b < a || n > 1 && (b - a) / (n - 1) as f64 <= 2.2 * hole {
            return Err(Refusal::BoltsDoNotFit);
        }
        at.extend(spread(n, a, b));
        if top >= 2.4 * hole {
            at.push(hi + top / 2.0);
        }
        if at.is_empty() {
            return Err(Refusal::BoltsDoNotFit);
        }
        Ok(at)
    }

    /// The bolts across a plate from `lo` to `hi`, clear of a web `web` thick in its middle.
    fn across(&self, lo: f64, hi: f64, web: f64) -> Result<Vec<f64>, Refusal> {
        let (hole, n) = (self.get(P::Hole), self.j.count(P::Columns).max(1));
        let mid = (lo + hi) / 2.0;
        if n == 1 {
            return Ok(vec![mid]);
        }
        let least = web + 2.4 * hole;
        let gauge = if self.get(P::Gauge) > 0.0 { self.get(P::Gauge) } else { (0.55 * (hi - lo)).max(least).min((hi - lo) - 2.4 * hole) };
        let mut at = Vec::new();
        for k in 0..n / 2 {
            let off = gauge / 2.0 + 2.6 * hole * k as f64;
            at.extend([mid - off, mid + off]);
        }
        if gauge < web + 1.2 * hole || at.iter().any(|v| v - lo < 1.19 * hole || hi - v < 1.19 * hole) {
            return Err(Refusal::BoltsDoNotFit);
        }
        Ok(at)
    }

    fn end_plate(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (t, under, over) = (self.get(P::Thickness), self.get(P::HaunchDepth), if self.j.on(P::HaunchBoth) { self.get(P::HaunchDepth) } else { 0.0 });
        let haunched = self.get(P::Haunch) > 0.0 && under > 0.0;
        let (lo, hi) = if haunched { (b.lo.x - under - b.s.flange, b.hi.x + if over > 0.0 { over + b.s.flange } else { 0.0 }) } else { (b.lo.x, b.hi.x) };
        let (top, bottom, side) = (self.get(P::Top), self.get(P::Bottom), self.get(P::Side));
        let (u0, u1) = ((lo - bottom).max(b.free.0.x), (hi + top).min(b.free.1.x));
        let (v0, v1) = ((b.lo.y - side).max(b.free.0.y), (b.hi.y + side).min(b.free.1.y));
        if u1 - u0 < 0.03 || v1 - v0 < 0.03 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let ups = self.rows(lo.max(u0), hi.min(u1), b.s.flange, u1 - hi.min(u1), lo.max(u0) - u0)?;
        let across = self.across(v0, v1, if b.s.open() { b.s.web.1 - b.s.web.0 } else { 0.0 })?;
        // a hollow or solid member fills its outline: its bolts stand past it
        let hole = self.get(P::Hole);
        let filled = |u: f64, v: f64| !b.s.open() && u > b.lo.x - 0.6 * hole && u < b.hi.x + 0.6 * hole && v > b.lo.y - 0.6 * hole && v < b.hi.y + 0.6 * hole;
        let spots: Vec<DVec2> = ups.iter().flat_map(|u| across.iter().map(move |v| DVec2::new(*u, *v))).filter(|s| !filled(s.x, s.y) && b.on_first(s.x, s.y, 1.2 * hole)).collect();
        if spots.len() < 2 {
            return Err(Refusal::BoltsDoNotFit);
        }
        self.plate(rect(u0, v0, u1, v1), &spots, b.o, b.u, b.n, t)?;
        for s in &spots {
            self.on_face(b, s.x, s.y, t)?;
        }
        self.stop(k, b, t)?;
        self.weld_end(b.m, b.o + b.into * (t / b.into.dot(b.n)), b.into)?;
        self.plate_ribs(b, t, (u0, u1), &across, (!(haunched && over > 0.0), !haunched))?;
        self.moment(b, t, haunched, over > 0.0, lo, hi)
    }

    /// What a rigid joint has beside its plate or its welds: the haunches, the stiffeners across
    /// from the flanges and the doubler.
    fn moment(&mut self, b: &Branch, start: f64, haunched: bool, both: bool, lo: f64, hi: f64) -> Result<(), Refusal> {
        if haunched {
            self.haunch(b, start, -1.0)?;
            if both {
                self.haunch(b, start, 1.0)?;
            }
        }
        let half = b.s.flange / 2.0;
        let levels: Vec<f64> = match self.j.count(P::Stiffeners) {
            0 => Vec::new(),
            1 => vec![lo + half],
            _ => vec![lo + half, hi - half],
        };
        self.stiffen(b, &levels, self.get(P::Thickness).clamp(0.008, 0.02))?;
        self.doubler(b, lo, hi)
    }

    fn welded(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        self.stop(k, b, 0.0)?;
        self.weld_end(b.m, b.o, b.into)?;
        let haunched = self.get(P::Haunch) > 0.0 && self.get(P::HaunchDepth) > 0.0;
        let both = self.j.on(P::HaunchBoth);
        let under = if haunched { self.get(P::HaunchDepth) + b.s.flange } else { 0.0 };
        self.moment(b, 0.0, haunched, haunched && both, b.lo.x - under, b.hi.x + if both { under } else { 0.0 })
    }

    /// Where a plate `height` high fits up the branch's web and between the first member's flanges.
    fn level(&self, b: &Branch, height: f64) -> Result<f64, Refusal> {
        let (a, c) = (b.s.flat.0.max(b.free.0.x + 0.002), b.s.flat.1.min(b.free.1.x - 0.002));
        if c - a < height - 1e-9 {
            return Err(Refusal::BoltsDoNotFit);
        }
        Ok(0.0f64.clamp(a + height / 2.0, c - height / 2.0))
    }

    fn fin_plate(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (t, edge, pitch, gap) = (self.get(P::Thickness), self.get(P::Edge), self.get(P::Pitch), self.get(P::Gap));
        let (rows, columns) = (self.j.count(P::Rows).max(1), self.j.count(P::Columns).max(1));
        if edge < 1.19 * self.get(P::Hole) || (rows > 1 || columns > 1) && pitch < 2.19 * self.get(P::Hole) {
            return Err(Refusal::BoltsDoNotFit);
        }
        let height = 2.0 * edge + pitch * (rows - 1) as f64;
        let mid = self.level(b, height)?;
        // from the web or the flange it is welded to, past the first member's flanges
        let start = b.beyond + gap;
        let length = start + 2.0 * edge + pitch * (columns - 1) as f64;
        let spots: Vec<DVec2> = (0..columns).flat_map(|c| centred(rows, pitch).into_iter().map(move |u| DVec2::new(mid + u, start + edge + pitch * c as f64))).collect();
        let (w0, w1) = b.s.web;
        let mut sides = vec![(w1, 1.0)];
        if self.j.count(P::Sides) > 1 {
            sides.push((w0 - t, -1.0));
        }
        // which way the branch's own x lies across the face
        let x = b.v * b.v.dot(b.m.axes.x).signum();
        let z = b.u.cross(b.n);
        for (off, _) in &sides {
            let o = b.o + x * if z.dot(x) > 0.0 { *off } else { *off + t };
            self.plate(rect(mid - height / 2.0, 0.0, mid + height / 2.0, length), &spots, o, b.u, z, t)?;
            for (w, dir) in [(*off, -x), (*off + t, x)] {
                self.weld(b.o + x * w + b.u * (mid - height / 2.0), b.o + x * w + b.u * (mid + height / 2.0), b.n, dir)?;
            }
        }
        let (from, to) = (if sides.len() > 1 { w0 - t } else { w0 }, w1 + t);
        for s in &spots {
            let at = b.at(s.x, 0.0, s.y);
            self.set(at, x, from, to)?;
            self.drill(k, at, x, w0 - 0.002, w1 + 0.002, self.get(P::Hole))?;
        }
        self.r.trims.push((k, b.which, Plane { point: b.o + b.n * start, normal: -b.n }));
        if self.j.count(P::Stiffeners) > 0 {
            self.stiffen(b, &[b.lo.x + b.s.flange / 2.0, b.hi.x - b.s.flange / 2.0], t)?;
        }
        Ok(())
    }

    fn cleats(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (t, leg, edge, pitch, gap, hole) = (self.get(P::Thickness), self.get(P::Leg), self.get(P::Edge), self.get(P::Pitch), self.get(P::Gap), self.get(P::Hole));
        let rows = self.j.count(P::Rows).max(1);
        if edge < 1.19 * hole || rows > 1 && pitch < 2.19 * hole || leg - edge < t + gap + 0.6 * hole {
            return Err(Refusal::BoltsDoNotFit);
        }
        let height = 2.0 * edge + pitch * (rows - 1) as f64;
        let mid = self.level(b, height)?;
        let x = b.v * b.v.dot(b.m.axes.x).signum();
        let (w0, w1) = b.s.web;
        let two = self.j.count(P::Sides) > 1;
        let ups: Vec<f64> = centred(rows, pitch).into_iter().map(|u| mid + u).collect();
        let on_web: Vec<DVec3> = ups.iter().map(|u| b.o + b.u * *u + b.n * (leg - edge)).collect();
        for (web, side) in [(w1, x), (w0, -x)].into_iter().take(if two { 2 } else { 1 }) {
            let out = web.abs() * if (web * side.dot(x)) < 0.0 { -1.0 } else { 1.0 };
            let room = if side.dot(b.v) > 0.0 { b.free.1.y } else { -b.free.0.y };
            if out + leg > room {
                return Err(Refusal::BoltsDoNotFit);
            }
            // an L: one leg along the branch's web, one along the face
            let o = b.o + side * out + b.u * (mid - height / 2.0);
            let y = b.u.cross(b.n);
            let s = side.dot(y);
            let mut outline: Vec<DVec2> = [(0.0, 0.0), (leg, 0.0), (leg, t), (t, t), (t, leg), (0.0, leg)].iter().map(|(n, v)| DVec2::new(*n, v * s)).collect();
            if s < 0.0 {
                outline.reverse();
            }
            self.plate(outline, &[], o, b.n, b.u, height)?;
            let angle = self.r.parts.len() - 1;
            let on_face: Vec<DVec3> = ups.iter().map(|u| b.o + side * (out + leg - edge) + b.u * *u).collect();
            self.pierce(angle, &on_face, b.n, 2.0 * t)?;
            self.pierce(angle, &on_web.iter().map(|at| *at + side * out).collect::<Vec<_>>(), side, 2.0 * t)?;
            for at in on_face {
                let p = DVec2::new((at - b.o).dot(b.u), (at - b.o).dot(b.v));
                let grip = b.grip(p.x, p.y);
                if !b.on_first(p.x, p.y, hole) || grip <= 0.0 {
                    return Err(Refusal::BoltsDoNotFit);
                }
                self.on_face(b, p.x, p.y, t)?;
            }
        }
        for at in on_web {
            self.set(at, x, if two { w0 - t } else { w0 }, w1 + t)?;
            self.drill(k, at, x, w0 - 0.002, w1 + 0.002, hole)?;
        }
        self.stop(k, b, gap)?;
        Ok(())
    }

    fn seat(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (t, leg, edge, gap, hole) = (self.get(P::Thickness), self.get(P::Leg), self.get(P::Edge), self.get(P::Gap), self.get(P::Hole));
        let (v0, v1) = (b.lo.y.max(b.free.0.y), b.hi.y.min(b.free.1.y));
        let gauge = if self.get(P::Gauge) > 0.0 { self.get(P::Gauge) } else { 0.55 * (v1 - v0) };
        if edge < 1.19 * hole || leg < t + edge + hole || v1 - v0 < gauge + 2.4 * hole {
            return Err(Refusal::BoltsDoNotFit);
        }
        let mid = (v0 + v1) / 2.0;
        let y = b.v.cross(b.n);
        for (level, down) in [(b.lo.x, -1.0), (b.hi.x, 1.0)].into_iter().take(self.j.count(P::Sides).clamp(1, 2)) {
            if (level + down * leg - b.free.0.x) < 0.0 || (b.free.1.x - level - down * leg) < 0.0 {
                return Err(Refusal::BoltsDoNotFit);
            }
            let s = down * b.u.dot(y);
            let mut outline: Vec<DVec2> = [(0.0, 0.0), (leg, 0.0), (leg, t), (t, t), (t, leg), (0.0, leg)].iter().map(|(n, u)| DVec2::new(*n, u * s)).collect();
            if s < 0.0 {
                outline.reverse();
            }
            self.plate(outline, &[], b.at(level, v0, 0.0), b.n, b.v, v1 - v0)?;
            let angle = self.r.parts.len() - 1;
            for (at, dir) in [(b.at(level + down * (leg - edge), 0.0, 0.0), b.n), (b.at(level, 0.0, leg - edge), b.u)] {
                self.pierce(angle, &[at + b.v * (mid - gauge / 2.0), at + b.v * (mid + gauge / 2.0)], dir, 2.0 * t)?;
            }
            if down < 0.0 && self.j.count(P::Ribs) > 0 {
                // a rib under the seat, from leg to leg
                let mut rib: Vec<DVec2> = [(t, t), (leg, t), (leg, t + 0.01), (t + 0.01, leg), (t, leg)].iter().map(|(n, u)| DVec2::new(*n, u * s)).collect();
                if s < 0.0 {
                    rib.reverse();
                }
                self.plate(rib, &[], b.at(level, mid - 0.005, 0.0), b.n, b.v, 0.01)?;
            }
            for v in [mid - gauge / 2.0, mid + gauge / 2.0] {
                let u = level + down * (leg - edge);
                let grip = b.grip(u, v);
                if !b.on_first(u, v, hole) || grip <= 0.0 {
                    return Err(Refusal::BoltsDoNotFit);
                }
                self.on_face(b, u, v, t)?;
                // through the branch's flange, or a hand into a solid one
                let into = if b.s.open() { b.s.flange } else { (0.5 * b.s.depth()).min(0.1) };
                let at = b.at(level, v, leg - edge);
                if b.s.open() {
                    self.set(at, b.u * -down, -t, into)?;
                } else {
                    self.ending(at, b.u * down, into, t)?;
                }
                self.drill(k, at, b.u * -down, -0.002, into + 0.002, hole)?;
            }
        }
        self.stop(k, b, gap)?;
        if self.j.count(P::Stiffeners) > 0 {
            self.stiffen(b, &[b.lo.x], t)?;
        }
        Ok(())
    }

    /// Where a plate at `off` lies beside brace `k` of section `wide` (along `w`): the brace's
    /// flanges cut away over the plate's length on that side, and a pack where the plate stands
    /// off its web. `a` is the brace's end, `long` how far the plate reaches along it.
    #[allow(clippy::too_many_arguments)]
    fn beside(&mut self, k: usize, m: &Member, a: DVec3, into: DVec3, w: DVec3, off: f64, t: f64, wide: (f64, f64), half: f64, long: f64, spots: &[f64]) -> Result<(), Refusal> {
        let outer = m.profile.outer().iter().map(|q| (m.axes.x * q.x + m.axes.y * q.y).dot(w)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let up = off >= wide.1 - 1e-6;
        let (web, tip) = if up { (wide.1, outer.1) } else { (wide.0, outer.0) };
        if (tip - web).abs() > 0.001 {
            let (from, to) = if up { (web + 0.0003, tip + 0.01) } else { (tip - 0.01, web - 0.0003) };
            self.cut(k, rect(-0.01, -half - 0.01, long + 0.01, half + 0.01), a + w * from, into, w, to - from)?;
        }
        let (from, to) = if up { (web, off) } else { (off + t, web) };
        if to - from > 0.0005 {
            let holes: Vec<DVec2> = spots.iter().map(|x| DVec2::new(*x, 0.0)).collect();
            let s = 0.6 * half;
            self.plate(rect(0.0, -s, long, s), &holes, a + w * from, into, w, to - from)?;
        }
        Ok(())
    }

    /// One gusset plate for the braces of `group` (all in one plane, on one face of the first
    /// member), welded to that face, and to the flange of `beam` too when there is one.
    fn gusset(&mut self, group: &[(usize, &Branch)], beam: Option<&Branch>) -> Result<(), Refusal> {
        let (t, edge, pitch, gap, hole) = (self.get(P::Thickness).max(0.006), or(self.get(P::Edge), 0.04), or(self.get(P::Pitch), 0.07), or(self.get(P::Gap), 0.02), self.get(P::Hole));
        let rows = self.j.count(P::BraceBolts);
        let lead = group[0].1;
        let w = group.iter().find_map(|(_, b)| b.n.cross(b.into).try_normalize().filter(|_| b.into.dot(b.n) < 0.999)).unwrap_or(lead.n.cross(lead.first.axes.z));
        let (o, n, e) = (lead.o, lead.n, w.cross(lead.n));
        let flat = |p: DVec3| DVec2::new((p - o).dot(n), (p - o).dot(e));
        // the lines nothing of the plate or a brace crosses: the face, and the beam's flange
        let mut lines = vec![(DVec2::X, 0.0, lead.beyond)];
        if let Some(beam) = beam {
            let side = flat(o + lead.into).y.signum();
            let level = flat(beam.o).y;
            let half = beam.m.profile.outer().iter().map(|p| (beam.m.axes.x * p.x + beam.m.axes.y * p.y).dot(e) * side).fold(0.0, f64::max);
            lines.push((DVec2::Y * side, level * side + half, 0.0));
        }
        let (mut points, mut sides, mut braces) = (Vec::new(), (f64::INFINITY, f64::NEG_INFINITY), Vec::new());
        for (k, b) in group {
            if b.into.dot(w).abs() > 0.03 || (b.o - o).dot(w).abs() > 0.05 {
                return Err(Refusal::NotInLine);
            }
            let (a, d) = (flat(b.o), DVec2::new(b.into.dot(n), b.into.dot(e)).normalize());
            let side = d.perp();
            let across = side.x * n + side.y * e;
            let (mut half, mut wide) = (0.0f64, (f64::INFINITY, f64::NEG_INFINITY));
            for p in b.m.profile.outer() {
                let q = b.m.axes.x * p.x + b.m.axes.y * p.y;
                half = half.max(q.dot(across).abs());
                wide = (wide.0.min(q.dot(w)), wide.1.max(q.dot(w)));
            }
            // against its web where that lies in the plate's plane
            if b.m.axes.x.dot(w).abs() > 0.9 {
                let s = b.m.axes.x.dot(w).signum();
                wide = if s > 0.0 { b.s.web } else { (-b.s.web.1, -b.s.web.0) };
            }
            let mut start = 0.0f64;
            for (normal, c, past) in &lines {
                let rise = normal.dot(d);
                if rise < 0.1 {
                    if normal.dot(a) - half < *c - 1e-6 {
                        return Err(Refusal::Parallel);
                    }
                    continue;
                }
                start = start.max((c + past + gap - normal.dot(a) + half * normal.dot(side).abs()) / rise);
            }
            // clear of the braces beside it: past where their sides meet
            for (_, other) in group.iter().filter(|(i, _)| i != k) {
                let (p, q) = (flat(other.o), DVec2::new(other.into.dot(n), other.into.dot(e)).normalize());
                let sin = d.perp_dot(q);
                if sin.abs() > 0.1 {
                    let meet = (p - a).perp_dot(q) / sin;
                    let theirs = other.m.profile.outer().iter().map(|c| (other.m.axes.x * c.x + other.m.axes.y * c.y).dot(w.cross(other.into)).abs()).fold(0.0, f64::max);
                    start = start.max(meet + (theirs + half * d.dot(q)) / sin.abs() + gap);
                }
            }
            let far = start + if rows > 0 { 2.0 * edge + pitch * (rows - 1) as f64 } else { (2.0 * half).max(0.08) };
            let strip = half.max(1.5 * edge) + if self.j.on(P::Slotted) { 0.015 } else { 0.0 };
            for s in [-strip, strip] {
                points.extend([a + d * far + side * s, a + d * start + side * s]);
                // to the face along the brace, no farther aside than the plate is long
                let foot = a + side * s - d * ((a + side * s).x / d.x.max(0.25));
                points.push(DVec2::new(foot.x.max(0.0), foot.y.clamp(a.y - far, a.y + far)));
            }
            sides = (sides.0.min(wide.0), sides.1.max(wide.1));
            braces.push((*k, *b, start, far, half, wide));
        }
        if lines.len() > 1 {
            // out to the corner of the column and the beam
            let (normal, c, _) = lines[1];
            let far = points.iter().fold(DVec2::ZERO, |m, p| m.max(DVec2::new(p.x, p.y * normal.y)));
            points.extend([DVec2::new(0.0, c * normal.y), DVec2::new(far.x, c * normal.y), DVec2::new(0.0, far.y * normal.y)]);
        }
        let mut outline = hull(points);
        for (normal, c, _) in &lines {
            outline = clip(&outline, *normal, *c);
        }
        let outline = hull(outline);
        let slotted = self.j.on(P::Slotted);
        let offsets: Vec<f64> = if slotted { vec![-t / 2.0] } else if self.j.count(P::Sides) > 1 { vec![sides.1, sides.0 - t] } else { vec![sides.1] };
        let mut spots = Vec::new();
        for (_, b, start, ..) in &braces {
            let a = b.o + b.into * *start;
            spots.extend((0..rows).map(|r| flat(a + b.into * (edge + pitch * r as f64))));
        }
        for off in &offsets {
            let at = o + w * *off;
            self.plate(outline.clone(), &spots, at, n, w, t)?;
            for (normal, c, _) in &lines {
                let on: Vec<DVec2> = outline.iter().copied().filter(|p| (p.dot(*normal) - c).abs() < 1e-6).collect();
                if let [p, q] = on[..] {
                    let out = n * normal.x + e * normal.y;
                    let to = |p: DVec2, z: f64| at + n * p.x + e * p.y + w * z;
                    self.weld(to(p, 0.0), to(q, 0.0), out, -w)?;
                    self.weld(to(p, t), to(q, t), out, w)?;
                }
            }
        }
        for (k, b, start, far, half, wide) in braces {
            let a = b.o + b.into * start;
            self.r.trims.push((k, b.which, Plane { point: a, normal: -b.into }));
            if !slotted {
                let along: Vec<f64> = (0..rows).map(|r| edge + pitch * r as f64).collect();
                for off in &offsets {
                    let long = along_strip(&outline, flat(a), DVec2::new(b.into.dot(n), b.into.dot(e)), half).max(far - start);
                    self.beside(k, b.m, a, b.into, w, *off, t, wide, half, long, &along)?;
                }
            }
            let (from, to) = (offsets.iter().copied().fold(wide.0, f64::min), offsets.iter().map(|o| o + t).fold(wide.1, f64::max));
            for r in 0..rows {
                let at = a + b.into * (edge + pitch * r as f64);
                self.set(at, w, from, to)?;
                self.drill(k, at, w, wide.0 - 0.002, wide.1 + 0.002, hole)?;
            }
            if slotted {
                let across = w.cross(b.into);
                self.cut(k, rect(-0.01, -half - 0.01, far - start + 0.003, half + 0.01), a - w * (t / 2.0 + 0.001), b.into, w, t + 0.002)?;
                if rows == 0 {
                    for s in [-1.0, 1.0] {
                        let p = a + across * (half * s);
                        self.weld(p + w * (t / 2.0), p + w * (t / 2.0) + b.into * (far - start), across * s, w)?;
                        self.weld(p - w * (t / 2.0), p - w * (t / 2.0) + b.into * (far - start), across * s, -w)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn splice(&mut self, first: &Member, second: &Member) -> Result<(), Refusal> {
        let ((e0, e1), p, n) = in_line(first, second)?;
        let t = self.get(P::Thickness);
        let (s, other) = (Section::of(first), Section::of(second));
        let (x, y) = (n.cross(first.axes.y).cross(n).try_normalize().map_or(first.axes.x, |_| first.axes.y.cross(n)), first.axes.y);
        // x such that y × n = x: the plate seen along n
        let (lo, hi) = (s.lo.min(other.lo), s.hi.max(other.hi));
        let hole = self.get(P::Hole);
        let (outline, spots): (Vec<DVec2>, Vec<DVec2>) = if self.j.on(P::Round) {
            let radius = lo.abs().max(hi.abs()).max_element() + self.get(P::Side);
            let count = self.j.count(P::Rows).max(3);
            let at = radius - self.get(P::Side) / 2.0;
            if self.get(P::Side) < 2.4 * hole || at * (std::f64::consts::PI / count as f64).sin() * 2.0 < 2.2 * hole {
                return Err(Refusal::BoltsDoNotFit);
            }
            (disc(radius), (0..count).map(|k| DVec2::from_angle(std::f64::consts::TAU * (k as f64 + 0.5) / count as f64) * at).collect())
        } else {
            let (top, bottom, side) = (self.get(P::Top), self.get(P::Bottom), self.get(P::Side));
            let ups = self.rows(lo.y, hi.y, s.flange.max(other.flange), top, bottom)?;
            let across = self.across(lo.x - side, hi.x + side, if s.open() { s.web.1 - s.web.0 } else { 0.0 })?;
            let filled = |q: &DVec2| !s.open() && q.x > lo.y - 0.6 * hole && q.x < hi.y + 0.6 * hole && q.y > lo.x - 0.6 * hole && q.y < hi.x + 0.6 * hole;
            (rect(lo.y - bottom, lo.x - side, hi.y + top, hi.x + side), ups.iter().flat_map(|u| across.iter().map(move |v| DVec2::new(*u, *v))).filter(|q| !filled(q)).collect())
        };
        if spots.len() < 2 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let _ = x;
        let side = n.cross(y);
        let ribs = if self.j.on(P::Round) { 0 } else { self.j.count(P::PlateRibs) };
        for (k, end, dir, m) in [(0, e0, -n, first), (1, e1, n, second)] {
            self.plate(outline.clone(), &spots, if k == 0 { p - n * t } else { p }, y, n, t)?;
            self.r.trims.push((k, end, Plane { point: p + dir * t, normal: -dir }));
            self.weld_end(m, p + dir * t, dir)?;
            if ribs > 0 {
                let own = if k == 0 { s } else { other };
                let across: Vec<f64> = spots.iter().map(|q| q.y).collect();
                let web = if own.open() { (own.web.0 + own.web.1) / 2.0 } else { 0.0 };
                let (v, thick) = self.rib_place(&own, web * m.axes.x.dot(side).signum(), (lo.x + hi.x) / 2.0, &across)?;
                // the second member may lie the other way up
                let (under, over) = if m.axes.y.dot(y) > 0.0 { (own.lo.y, own.hi.y) } else { (-own.hi.y, -own.lo.y) };
                for (foot, edge) in [(over, hi.y + self.get(P::Top)), (under, lo.y - self.get(P::Bottom))].into_iter().take(ribs) {
                    if (edge - foot) * foot.signum() > 0.0 {
                        let on = |u: f64| p + dir * t + y * u + side * v;
                        self.rib(on(foot), on(edge), dir, dir, thick)?;
                    }
                }
            }
        }
        for q in spots {
            self.set(p + y * q.x + side * q.y, n, -t, t)?;
        }
        Ok(())
    }

    fn cover(&mut self, first: &Member, second: &Member) -> Result<(), Refusal> {
        let ((e0, e1), p, n) = in_line(first, second)?;
        let (t, edge, pitch, gap, hole) = (self.get(P::Thickness), self.get(P::Edge), self.get(P::Pitch), self.get(P::Gap), self.get(P::Hole));
        let (rows, columns) = (self.j.count(P::Rows).max(1), self.j.count(P::Columns).max(1));
        if edge < 1.19 * hole || pitch < 2.19 * hole {
            return Err(Refusal::BoltsDoNotFit);
        }
        let s = Section::of(first);
        let (x, y) = (first.axes.x, first.axes.y);
        let along: Vec<f64> = (0..rows).flat_map(|r| [-1.0, 1.0].map(|d| d * (gap / 2.0 + edge + pitch * r as f64))).collect();
        let half = gap / 2.0 + 2.0 * edge + pitch * (rows - 1) as f64;
        for (k, end, dir) in [(0, e0, -n), (1, e1, n)] {
            self.r.trims.push((k, end, Plane { point: p + dir * (gap / 2.0), normal: -dir }));
        }
        let member = |d: f64| usize::from(d > 0.0);
        let sides = self.j.count(P::Sides);
        if sides > 0 {
            let height = 2.0 * edge + pitch * (columns - 1) as f64;
            let mid = (s.flat.0 + s.flat.1) / 2.0;
            if s.flat.1 - s.flat.0 < height - 1e-9 {
                return Err(Refusal::BoltsDoNotFit);
            }
            let spots: Vec<DVec2> = along.iter().flat_map(|a| centred(columns, pitch).into_iter().map(move |c| DVec2::new(*a, c))).collect();
            let z = n.cross(y);
            let dir = z.dot(x).signum();
            let (w0, w1) = if dir > 0.0 { s.web } else { (-s.web.1, -s.web.0) };
            for off in [w1, w0 - t].into_iter().take(sides) {
                self.plate(rect(-half, -height / 2.0, half, height / 2.0), &spots, p + y * mid + z * off, n, z, t)?;
            }
            for q in &spots {
                let at = p + y * (mid + q.y) + n * q.x;
                self.set(at, z, if sides > 1 { w0 - t } else { w0 }, w1 + t)?;
                self.drill(member(q.x), at, z, w0 - 0.002, w1 + 0.002, hole)?;
            }
        }
        let flanges = self.j.count(P::Flanges);
        if flanges > 0 {
            if !s.open() {
                return Err(Refusal::BoltsDoNotFit);
            }
            let web = s.web.1 - s.web.0;
            let wide = s.width();
            let gauge = or(self.get(P::Gauge), 0.55 * wide);
            if gauge < web + 2.0 * hole || wide - gauge < 2.4 * hole {
                return Err(Refusal::BoltsDoNotFit);
            }
            let mid = (s.lo.x + s.hi.x) / 2.0;
            let spots: Vec<DVec2> = along.iter().flat_map(|a| [-gauge / 2.0, gauge / 2.0].map(|g| DVec2::new(*a, g))).collect();
            for (level, up) in [(s.hi.y, 1.0), (s.lo.y, -1.0)] {
                let z = y * up;
                let side = z.cross(n);
                let o = p + y * level + x * mid;
                self.plate(rect(-half, -wide / 2.0, half, wide / 2.0), &spots, o, n, z, t)?;
                if flanges > 1 {
                    // the inner plates, one on each side of the web
                    let inner = web / 2.0 + (s.flat.0 - s.lo.y - s.flange).max(0.0) + 0.002;
                    if gauge / 2.0 - inner < 0.9 * hole {
                        return Err(Refusal::BoltsDoNotFit);
                    }
                    for (a, b) in [(-wide / 2.0, -inner), (inner, wide / 2.0)] {
                        let mine: Vec<DVec2> = spots.iter().copied().filter(|q| q.y > a && q.y < b).collect();
                        self.plate(rect(-half, a, half, b), &mine, o - z * (s.flange + t), n, z, t)?;
                    }
                }
                for q in &spots {
                    let at = o + n * q.x + side * q.y;
                    self.set(at, z, -s.flange - if flanges > 1 { t } else { 0.0 }, t)?;
                    self.drill(member(q.x), at, z, -s.flange - 0.002, 0.002, hole)?;
                }
            }
        }
        if sides == 0 && flanges == 0 {
            return Err(Refusal::BoltsDoNotFit);
        }
        Ok(())
    }

    /// A plate at the point where the ends of all `members` meet, in the plane they lie in.
    fn node(&mut self, members: &[Member]) -> Result<(), Refusal> {
        let (t, edge, pitch, gap, hole) = (self.get(P::Thickness), self.get(P::Edge), self.get(P::Pitch), self.get(P::Gap), self.get(P::Hole));
        let rows = self.j.count(P::Rows);
        let (p, ends) = meeting(members)?;
        let into: Vec<DVec3> = members.iter().zip(&ends).map(|(m, e)| m.end_of(*e).1).collect();
        let w = into.iter().skip(1).find_map(|d| into[0].cross(*d).try_normalize().filter(|_| into[0].cross(*d).length() > 0.1)).ok_or(Refusal::Parallel)?;
        if into.iter().any(|d| d.dot(w).abs() > 0.03) {
            return Err(Refusal::NotInLine);
        }
        let halves: Vec<f64> = members.iter().zip(&into).map(|(m, d)| m.profile.outer().iter().map(|q| (m.axes.x * q.x + m.axes.y * q.y).dot(w.cross(*d)).abs()).fold(0.0, f64::max)).collect();
        let (mut points, mut spots, mut sides, mut made) = (Vec::new(), Vec::new(), (f64::INFINITY, f64::NEG_INFINITY), Vec::new());
        let (x, y) = (into[0], w.cross(into[0]));
        let flat = |v: DVec3| DVec2::new(v.dot(x), v.dot(y));
        for (i, m) in members.iter().enumerate() {
            let mut start = gap / 2.0;
            for (k, d) in into.iter().enumerate().filter(|(k, _)| *k != i) {
                let (cos, sin) = (into[i].dot(*d), into[i].cross(*d).length());
                if cos > 0.98 {
                    return Err(Refusal::SameMember);
                }
                if sin > 0.1 {
                    start = start.max((halves[k] + halves[i] * cos) / sin + gap);
                }
            }
            let s = Section::of(m);
            let mut wide = m.profile.outer().iter().map(|q| (m.axes.x * q.x + m.axes.y * q.y).dot(w)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            if m.axes.x.dot(w).abs() > 0.9 {
                wide = if m.axes.x.dot(w) > 0.0 { s.web } else { (-s.web.1, -s.web.0) };
            }
            let far = start + if rows > 0 { 2.0 * edge + pitch * (rows - 1) as f64 } else { (2.0 * halves[i]).max(0.08) };
            let side = w.cross(into[i]);
            for q in [-1.0, 1.0] {
                let strip = side * (halves[i].max(1.5 * edge) * q);
                points.extend([flat(into[i] * start + strip), flat(into[i] * far + strip)]);
            }
            spots.extend((0..rows).map(|r| flat(into[i] * (start + edge + pitch * r as f64))));
            sides = (sides.0.min(wide.0), sides.1.max(wide.1));
            made.push((start, far, wide));
        }
        let slotted = self.j.on(P::Slotted);
        let offsets: Vec<f64> = if slotted { vec![-t / 2.0] } else if self.j.count(P::Sides) > 1 { vec![sides.1, sides.0 - t] } else { vec![sides.1] };
        let outline = hull(points);
        for off in &offsets {
            self.plate(outline.clone(), &spots, p + w * *off, x, w, t)?;
        }
        for (i, (start, far, wide)) in made.into_iter().enumerate() {
            let a = p + into[i] * start;
            self.r.trims.push((i, ends[i], Plane { point: a, normal: -into[i] }));
            if !slotted {
                let along: Vec<f64> = (0..rows).map(|r| edge + pitch * r as f64).collect();
                for off in &offsets {
                    let long = along_strip(&outline, flat(into[i] * start), flat(into[i]), halves[i]).max(far - start);
                    self.beside(i, &members[i], a, into[i], w, *off, t, wide, halves[i], long, &along)?;
                }
            }
            let (from, to) = (offsets.iter().copied().fold(wide.0, f64::min), offsets.iter().map(|o| o + t).fold(wide.1, f64::max));
            for r in 0..rows {
                let at = a + into[i] * (edge + pitch * r as f64);
                self.set(at, w, from, to)?;
                // (each member its own: they are drilled apart)
                let axes = Axes::new(at + w * (wide.0 - 0.002), into[i], w)?;
                self.r.removals.push((i, Solid::extrude(&Profile::new(disc(hole / 2.0), Vec::new())?, &axes, wide.1 - wide.0 + 0.004)?));
            }
            if slotted {
                let half = halves[i] + 0.01;
                self.cut(i, rect(-0.01, -half, far - start + 0.003, half), a - w * (t / 2.0 + 0.001), into[i], w, t + 0.002)?;
            }
        }
        Ok(())
    }

    /// The anchors or bolts of a plate on a member's end, in the member's own x and y: in rows
    /// up its depth and columns across, those that would go through the member itself left out.
    fn grid(&self, s: &Section, half: DVec2, top: f64, side: f64) -> Result<Vec<DVec2>, Refusal> {
        let hole = self.get(P::Hole);
        let mid = (s.lo + s.hi) / 2.0;
        let place = |n: usize, half: f64, past: f64| if n < 2 { vec![0.0; n] } else { spread(n, -half + if past > 2.4 * hole { past / 2.0 } else { 1.3 * hole }, half - if past > 2.4 * hole { past / 2.0 } else { 1.3 * hole }) };
        let ys = place(self.j.count(P::Rows), half.y, top);
        let xs = if self.get(P::Gauge) > 0.0 && self.j.count(P::Columns) == 2 { vec![-self.get(P::Gauge) / 2.0, self.get(P::Gauge) / 2.0] } else { place(self.j.count(P::Columns), half.x, side) };
        let clear = |q: &DVec2| {
            let (dx, dy) = (q.x.abs() - s.width() / 2.0, q.y.abs() - s.depth() / 2.0);
            let web = (s.web.1 - s.web.0) / 2.0;
            dx > 0.6 * hole || dy > 0.6 * hole || s.open() && q.x.abs() > web + 0.7 * hole && q.y.abs() < s.depth() / 2.0 - s.flange - 0.7 * hole
        };
        let spots: Vec<DVec2> = ys.iter().flat_map(|y| xs.iter().map(move |x| DVec2::new(*x, *y))).filter(clear).map(|q| q + mid).collect();
        for (k, a) in spots.iter().enumerate() {
            if spots[..k].iter().any(|b| a.distance(*b) < 2.19 * hole) {
                return Err(Refusal::BoltsDoNotFit);
            }
        }
        Ok(spots)
    }

    /// The outline and the bolts of a plate on the end of `m`.
    fn end_shape(&self, s: &Section) -> Result<(Vec<DVec2>, Vec<DVec2>), Refusal> {
        let (top, side) = (self.get(P::Top), self.get(P::Side));
        let mid = (s.lo + s.hi) / 2.0;
        if self.j.on(P::Round) {
            let radius = s.width().max(s.depth()) / 2.0 + side;
            let count = self.j.count(P::Rows);
            let at = radius - side / 2.0;
            if count > 0 && side < 2.4 * self.get(P::Hole) {
                return Err(Refusal::BoltsDoNotFit);
            }
            let spots = (0..count).map(|k| mid + DVec2::from_angle(std::f64::consts::TAU * (k as f64 + 0.5) / count as f64) * at).collect();
            return Ok((disc(radius).into_iter().map(|p| p + mid).collect(), spots));
        }
        let half = DVec2::new(s.width() / 2.0 + side, s.depth() / 2.0 + top);
        if half.min_element() < 0.01 {
            return Err(Refusal::NotPositive);
        }
        let spots = if self.j.count(P::Rows) * self.j.count(P::Columns) > 0 { self.grid(s, half, top, side)? } else { Vec::new() };
        Ok((rect(mid.x - half.x, mid.y - half.y, mid.x + half.x, mid.y + half.y), spots))
    }

    /// The end of a single member the connector is on: its start with "other end", else its end;
    /// the end and the direction into the member.
    fn own_end(&self, m: &Member, foot: bool) -> (MemberEnd, DVec3, DVec3) {
        // a column's foot is its lower end, whichever way it was drawn
        let start = if foot && m.axes.z.z.abs() > 0.5 { m.axes.z.z > 0.0 } else { foot };
        let which = if start != self.j.on(P::AtStart) { MemberEnd::Start } else { MemberEnd::End };
        let (q, into) = m.end_of(which);
        (which, q, into)
    }

    fn foot(&mut self, k: usize, m: &Member, which: MemberEnd, base: DVec3, n: DVec3) -> Result<(), Refusal> {
        let (t, grout, length) = (self.get(P::Thickness), self.get(P::Grout), self.get(P::Length));
        let s = Section::of(m);
        let (outline, spots) = self.end_shape(&s)?;
        if spots.len() < 2 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let (x, y) = (m.axes.x, m.axes.y);
        // seen along n: x to the right, y up or down with the way the member was drawn
        let turn = |p: &DVec2| DVec2::new(p.x, p.y * n.cross(x).dot(y).signum());
        let outline: Vec<DVec2> = outline.iter().map(turn).collect();
        let flat: Vec<DVec2> = spots.iter().map(turn).collect();
        if grout > 0.0 {
            self.solid(PART, "grout", outline.clone(), Vec::new(), base, x, n, grout)?;
        }
        self.plate(outline.clone(), &flat, base + n * grout, x, n, t)?;
        let lift = grout + t;
        for q in &spots {
            let at = base + x * q.x + y * q.y;
            match bolt::anchor(self.get(P::Bolt), length, lift, self.grade(), self.j.count(P::Washers) < 2) {
                Some(b) => self.r.fasten(b, at, n, -length, lift)?,
                None => self.bolt(at, n, -length, lift + self.out(), "steel")?,
            }
        }
        if self.get(P::Key) > 0.0 {
            let half = (0.35 * s.width()).min(0.05);
            let mid = turn(&((s.lo + s.hi) / 2.0));
            self.plate(rect(mid.x - half, mid.y - half, mid.x + half, mid.y + half), &[], base - n * self.get(P::Key), x, n, self.get(P::Key) + grout)?;
        }
        if self.j.on(P::Slotted) {
            // a plate up into the member, held by dowels through it; the member stands free of the foot
            let (high, thick, gap) = (self.get(P::Height), (0.6 * t).max(0.005), self.get(P::Gap));
            let wide = 0.7 * s.depth();
            let count = self.j.count(P::BraceBolts);
            let o = base + n * lift + y * ((s.lo.y + s.hi.y) / 2.0) + x * ((s.lo.x + s.hi.x) / 2.0);
            let z = n.cross(y);
            let dowels: Vec<DVec2> = spread(count, gap + 0.25 * (high - gap), high - 0.15 * (high - gap)).into_iter().map(|h| DVec2::new(h, 0.0)).collect();
            self.plate(rect(0.0, -wide / 2.0, high, wide / 2.0), &dowels, o - z * (thick / 2.0), n, z, thick)?;
            self.r.trims.push((k, which, Plane { point: base + n * (lift + gap), normal: -n }));
            self.cut(k, rect(gap - 0.01, -wide / 2.0 - 0.003, high + 0.005, wide / 2.0 + 0.003), o - z * (thick / 2.0 + 0.001), n, z, thick + 0.002)?;
            let half = s.width() / 2.0;
            for q in &dowels {
                self.bolt(o + n * q.x, z, -half + 0.005, half - 0.005, "steel")?;
                self.drill(k.max(1), o + n * q.x, z, -half - 0.001, half + 0.001, self.get(P::Hole).min(self.get(P::Bolt)))?;
            }
            // (a member alone is number 0: its holes go to it)
            if k == 0 {
                for r in &mut self.r.removals {
                    r.0 = 0;
                }
            }
            return Ok(());
        }
        self.r.trims.push((k, which, Plane { point: base + n * lift, normal: -n }));
        let at = m.end_of(which).0;
        let at = at + n * ((base - at).dot(n) + lift);
        self.weld_end(m, at, n)?;
        let ribs = self.j.count(P::Ribs);
        let (high, thick) = (self.get(P::RibHeight), (0.6 * t).max(0.008));
        if ribs > 0 && high > 0.0 {
            let (past, beside) = (self.get(P::Top) - 0.005, self.get(P::Side) - 0.005);
            let mut rib = |from: f64, to: f64, dir: DVec3| {
                let long = to - from;
                if long < 0.02 {
                    return Err(Refusal::BoltsDoNotFit);
                }
                let nose = 0.02f64.min(high);
                let z = dir.cross(n);
                self.plate(vec![DVec2::ZERO, DVec2::new(long, 0.0), DVec2::new(long, nose), DVec2::new(0.02f64.min(long), high), DVec2::new(0.0, high)], &[], at + dir * from - z * (thick / 2.0), dir, z, thick)
            };
            rib(s.hi.y, s.hi.y + past, y)?;
            rib(-s.lo.y, -s.lo.y + past, -y)?;
            if ribs > 1 {
                rib(s.web.1, s.hi.x + beside, x)?;
                rib(-s.web.0, -s.lo.x + beside, -x)?;
            }
        }
        Ok(())
    }

    /// Beams on the head of the first member, a column: it stops under them, on a plate (or on
    /// a bearing pad of precast concrete), and bolts or dowels hold them there.
    fn head(&mut self, members: &[Member]) -> Result<(), Refusal> {
        let (column, beams) = members.split_first().ok_or(Refusal::TwoMembers)?;
        let near = |q: DVec3| beams.iter().map(|b| crate::join::to_segment(q, b.start(), b.end())).fold(f64::INFINITY, f64::min);
        let which = if near(column.start()) < near(column.end()) { MemberEnd::Start } else { MemberEnd::End };
        let (top, into) = column.end_of(which);
        let up = -into;
        let (t, gap, gauge, hole, side) = (self.get(P::Thickness), self.get(P::Gap), self.get(P::Gauge), self.get(P::Hole), self.get(P::Side));
        let precast = self.j.of == Material::Precast;
        let mut under = f64::INFINITY;
        let mut spans = Vec::new();
        for (k, b) in beams.iter().enumerate() {
            if b.axes.z.dot(up).abs() > 0.1 {
                return Err(Refusal::Parallel);
            }
            let (which, _) = if (b.start() - top).cross(up).length() < (b.end() - top).cross(up).length() { (MemberEnd::Start, 0) } else { (MemberEnd::End, 0) };
            let (q, dir) = b.end_of(which);
            if crate::join::to_segment(top, b.start(), b.end()) > b.radius() + column.radius() + 0.05 {
                return Err(Refusal::NotTouching);
            }
            let low = b.profile.outer().iter().map(|p| (q + b.axes.x * p.x + b.axes.y * p.y - top).dot(up)).fold(f64::INFINITY, f64::min);
            under = under.min(low);
            let ends = (q - top).cross(up).length() < 0.35;
            // up to the middle of the column, or up to the side of the beams that run across there
            let wide = beams.iter().enumerate().filter(|(i, o)| *i < k && o.axes.z.dot(dir).abs() < 0.1).map(|(_, o)| o.profile.support(DVec2::new(dir.dot(o.axes.x), dir.dot(o.axes.y)))).fold(0.0, f64::max);
            let from = if wide > 0.0 { wide + gap } else { gap / 2.0 };
            if ends && beams.len() > 1 {
                self.r.trims.push((k + 1, which, Plane { point: top + dir * from, normal: -dir }));
            }
            spans.push((b, dir, ends && beams.len() > 1, from));
        }
        self.r.trims.push((0, which, Plane { point: top + up * (under - t), normal: up }));
        let foot = top + up * under;
        let c = Section::of(column);
        let mut done: Vec<DVec3> = Vec::new();
        // the plate lies along the first beam, or square to the column under beams from two sides
        let (dir, s) = (spans[0].1, Section::of(spans[0].0));
        let z = up;
        let y = z.cross(dir);
        let reach = |v: DVec3| column.profile.support(DVec2::new(v.dot(column.axes.x), v.dot(column.axes.y)));
        let square = spans.iter().any(|(_, d, ..)| d.dot(dir).abs() < 0.9);
        // the bolts of each beam from the middle: past its own end, and clear of the column's steel
        let steel = c.open() || !column.profile.holes().is_empty();
        // (its washer beside the column's weld)
        let room = (0.6 * hole).max(self.washer() + 1.5 * self.get(P::Weld));
        let free = |at: DVec3| {
            let q = at - top;
            let q = DVec2::new(q.dot(column.axes.x), q.dot(column.axes.y));
            precast || !steel || !crossings(&column.profile, DVec2::Y, DVec2::X, q.x + 1e-7).chunks_exact(2).any(|r| q.y < r[0] + room && q.y > r[1] - room)
        };
        let mut offs = Vec::new();
        for (b, d, half, from) in &spans {
            let across = up.cross(*d) * (0.28 * Section::of(b).width());
            let least = if *half { (gauge / 2.0).max(from + 1.3 * hole) } else { gauge / 2.0 };
            let at = (0..12).map(|i| least + 0.01 * f64::from(i)).find(|a| [-1.0, 1.0].iter().all(|s| free(top + *d * *a + across * *s)));
            offs.push(at.ok_or(Refusal::BoltsDoNotFit)?);
        }
        let long = (offs.iter().copied().fold(0.0, f64::max) + 1.3 * hole).max(reach(dir)) + side;
        let wide = if square { long } else { reach(y).max(s.width() / 2.0) + side };
        let mut spots = Vec::new();
        for (k, (b, d, half, _)) in spans.iter().enumerate() {
            let (s, a) = (Section::of(b), offs[k]);
            let across = up.cross(*d);
            let sides: Vec<f64> = if precast || !s.open() { if self.j.count(P::Columns) > 1 { vec![-0.25 * s.width(), 0.25 * s.width()] } else { vec![0.0] } } else { vec![-0.28 * s.width(), 0.28 * s.width()] };
            for a in if *half { vec![a] } else { vec![-a, a] } {
                for off in &sides {
                    let at = foot + *d * a + across * *off;
                    spots.push(DVec2::new((at - foot).dot(dir), (at - foot).dot(y)));
                    let long = self.get(P::Length) / 2.0;
                    if precast {
                        self.drill(0, at, up, -long - t, 0.0, hole)?;
                    }
                    if done.iter().all(|p| p.distance(at) > 1e-4) {
                        // up from under the plate, clear of the column's own steel
                        if precast {
                            self.bolt(at, up, -long, long, "steel")?;
                        } else if s.open() {
                            self.set(at, up, -t, s.flange)?;
                        } else {
                            self.ending(at, -up, 0.1, t)?;
                        }
                        done.push(at);
                    }
                    self.drill(k + 1, at, up, -0.002, if precast { long + 0.01 } else if s.open() { s.flange + 0.002 } else { 0.1 }, hole)?;
                }
            }
        }
        let outline = rect(-long, -wide, long, wide);
        if precast {
            let (long, wide) = (long.min(reach(dir)) - 0.01, wide.min(reach(y)) - 0.01);
            // a pad under each beam end, or one under a beam that runs on
            for (_, d, half, _) in &spans {
                let from = if *half { gap / 2.0 + 0.01 } else { -long };
                let holes = spots.iter().map(|q| dir * q.x + y * q.y).map(|v| DVec2::new(v.dot(*d), v.dot(up.cross(*d)))).filter(|q| q.x > from + hole / 2.0 + 0.002 && q.x < long - hole / 2.0 - 0.002).map(|q| ring(q, hole)).collect();
                self.solid(PART, "rubber", rect(from, -wide, long, wide), holes, foot - up * t, *d, up, t)?;
            }
        } else {
            self.plate(outline, &spots, foot - up * t, dir, up, t)?;
            self.weld_end(column, foot - up * t, -up)?;
        }
        Ok(())
    }

    fn cap(&mut self, m: &Member) -> Result<(), Refusal> {
        let (which, q, into) = self.own_end(m, false);
        let (t, s) = (self.get(P::Thickness), Section::of(m));
        let (outline, spots) = self.end_shape(&s)?;
        let turn = |p: &DVec2| DVec2::new(p.x, p.y * into.cross(m.axes.x).dot(m.axes.y).signum());
        self.plate(outline.iter().map(turn).collect(), &spots.iter().map(turn).collect::<Vec<_>>(), q, m.axes.x, into, t)?;
        self.r.trims.push((0, which, Plane { point: q + into * t, normal: -into }));
        self.weld_end(m, q + into * t, into)
    }

    fn stiffeners(&mut self, m: &Member) -> Result<(), Refusal> {
        let s = Section::of(m);
        if !s.open() {
            return Err(Refusal::BoltsDoNotFit);
        }
        let (_, q, into) = self.own_end(m, false);
        for k in 0..self.j.count(P::Rows).max(1) {
            let at = q + into * (self.get(P::Offset) + self.get(P::Pitch) * k as f64);
            let station = (at - m.start()).dot(m.axes.z);
            if station < self.get(P::Thickness) / 2.0 || station > m.length - self.get(P::Thickness) / 2.0 {
                return Err(Refusal::BoltsDoNotFit);
            }
            self.stiffener(m, &s, station, self.get(P::Thickness))?;
        }
        Ok(())
    }

    /// An eye: a plate on the end of a member with a hole for a pin, its end round.
    fn pin(&mut self, m: &Member) -> Result<(), Refusal> {
        let (which, q, into) = self.own_end(m, false);
        let (t, length, hole, s) = (self.get(P::Thickness), self.get(P::Length), self.get(P::Hole), Section::of(m));
        let half = (0.4 * s.depth()).clamp(1.2 * hole, 0.1f64.max(1.2 * hole));
        if length < half + 0.6 * hole {
            return Err(Refusal::BoltsDoNotFit);
        }
        let out = -into;
        let z = out.cross(m.axes.y);
        let mid = m.axes.x * ((s.web.0 + s.web.1) / 2.0) + m.axes.y * ((s.lo.y + s.hi.y) / 2.0);
        let inside = if self.j.on(P::Slotted) { length } else { 0.0 };
        let mut outline = vec![DVec2::new(-inside, half), DVec2::new(-inside, -half)];
        outline.extend((0..=16).map(|k| DVec2::new(length - half, 0.0) + DVec2::from_angle(std::f64::consts::PI * (k as f64 / 16.0 - 0.5)) * half));
        let web = (s.web.1 - s.web.0) / 2.0;
        let offsets = if self.j.count(P::Sides) > 1 { vec![-0.5 * hole - t, 0.5 * hole] } else { vec![-t / 2.0] };
        for off in offsets {
            let o = q + mid + z * off;
            self.plate(outline.clone(), &[DVec2::new(length - half, 0.0)], o, out, z, t)?;
            for (w, d) in [(0.0, -z), (t, z)] {
                self.weld(o + z * w - m.axes.y * half, o + z * w + m.axes.y * half, out, d)?;
            }
            if inside > 0.0 {
                self.cut(0, rect(-inside - 0.003, -half - 0.001, 0.01, half + 0.001), o - z * 0.0005, out, z, t + 0.001)?;
            }
        }
        let _ = (which, web);
        Ok(())
    }

    /// A dovetail on the branch's end, dropped from above into a housing in the first member.
    fn dovetail(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (wide, high, deep, flare, c) = (self.get(P::Width), self.get(P::Height), self.get(P::Depth), self.get(P::Flare), self.get(P::Clearance));
        if wide <= 0.0 || deep <= 0.0 || high <= 0.0 || wide + 2.0 * flare > b.s.width() + 1e-9 || high > b.hi.x - b.lo.x + 1e-9 || deep > 0.6 * b.grip(0.0, 0.0) {
            return Err(Refusal::BoltsDoNotFit);
        }
        self.stop(k, b, 0.0)?;
        let foot = b.hi.x - high;
        // seen from above: x out of the first member, across to the side; narrow at the face
        let x = b.n;
        let shape = |c: f64, past: f64| vec![DVec2::new(past, wide / 2.0 + c), DVec2::new(0.0, wide / 2.0 + c), DVec2::new(-deep - c, wide / 2.0 + flare + c), DVec2::new(-deep - c, -wide / 2.0 - flare - c), DVec2::new(0.0, -wide / 2.0 - c), DVec2::new(past, -wide / 2.0 - c)];
        self.add(k, shape(0.0, 0.005), b.at(foot, 0.0, 0.0), x, b.u, high)?;
        // the housing is open above, so the beam can be let down into it
        let up = b.first.profile.support(DVec2::new(b.u.dot(b.first.axes.x), b.u.dot(b.first.axes.y)));
        let open = ((b.first.start() - b.o).dot(b.u) + up).max(b.hi.x) + 0.01;
        self.cut(0, shape(c, 0.01), b.at(foot - c, 0.0, 0.0), x, b.u, if b.first.axes.z.dot(b.u).abs() > 0.5 { high + 2.0 * c } else { open - foot + c })
    }

    fn tenon(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (wide, high, deep, c) = (self.get(P::Width), self.get(P::Height), self.get(P::Depth), self.get(P::Clearance));
        let grip = b.grip(0.0, 0.0);
        if wide <= 0.0 || high <= 0.0 || deep <= 0.0 || wide > b.s.width() + 1e-9 || high > b.hi.x - b.lo.x + 1e-9 {
            return Err(Refusal::BoltsDoNotFit);
        }
        self.stop(k, b, 0.0)?;
        self.add(k, rect(-high / 2.0, -wide / 2.0, high / 2.0, wide / 2.0), b.at(0.0, 0.0, -deep), b.u, b.n, deep + 0.005)?;
        // right through where the tenon is as long as the first member is thick
        let through = deep > grip - 0.002;
        let cut = if through { grip + 0.01 } else { deep + c };
        self.cut(0, rect(-high / 2.0 - c, -wide / 2.0 - c, high / 2.0 + c, wide / 2.0 + c), b.at(0.0, 0.0, -cut), b.u, b.n, cut + 0.005)?;
        let pegs = if self.get(P::Bolt) > 0.0 { self.j.count(P::Rows) } else { 0 };
        let dir = if b.v.dot(b.first.axes.z).abs() < 0.5 { b.v } else { b.u };
        let flat = DVec2::new(dir.dot(b.first.axes.x), dir.dot(b.first.axes.y));
        let mid = (b.o - b.first.start()).dot(dir);
        let (from, to) = (-b.first.profile.support(-flat) - mid, b.first.profile.support(flat) - mid);
        let row = if dir == b.v { b.u } else { b.v };
        for a in spread(pegs, -0.25 * high, 0.25 * high) {
            let at = b.at(0.0, 0.0, -deep.min(grip) / 2.0) + row * a;
            self.bolt(at, dir, from, to, "hardwood")?;
            self.drill(0, at, dir, from - 0.001, to + 0.001, self.get(P::Bolt))?;
            self.drill(k, at, dir, from - 0.001, to + 0.001, self.get(P::Bolt))?;
        }
        Ok(())
    }

    /// The toe of a brace let into the first member.
    fn step(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let deep = self.get(P::Depth);
        if deep <= 0.0 || deep > 0.5 * b.grip(0.0, 0.0) {
            return Err(Refusal::BoltsDoNotFit);
        }
        self.stop(k, b, 0.0)?;
        // the toe is on the side the brace leans over to
        let lean = if b.into.dot(b.u) < 0.0 { 1.0 } else { -1.0 };
        let (toe, heel) = if lean > 0.0 { (b.lo.x, b.hi.x) } else { (b.hi.x, b.lo.x) };
        let y = b.v.cross(b.n);
        let s = b.u.dot(y);
        let shape = |past: f64| {
            let mut o = vec![DVec2::new(past, toe * s), DVec2::new(-deep, (toe + 0.25 * (heel - toe)) * s), DVec2::new(past, heel * s)];
            if (o[1] - o[0]).perp_dot(o[2] - o[1]) < 0.0 {
                o.reverse();
            }
            o
        };
        let wide = b.s.width();
        let from = b.at(0.0, -wide / 2.0, 0.0);
        let body = Solid::extrude(&Profile::new(shape(0.0), Vec::new())?, &Axes::new(from, b.n, b.v)?, wide)?;
        self.r.additions.push((k, body));
        self.cut(0, shape(0.0), from - b.v * 0.0005, b.n, b.v, wide + 0.001)?;
        if self.get(P::Bolt) > 0.0 {
            // a bolt along the middle of the brace's foot, square to the first member
            let grip = b.grip(0.0, 0.0);
            self.ending(b.o, -b.n, 0.12, grip)?;
            self.drill(0, b.o, b.n, -grip - 0.001, 0.0, self.get(P::Bolt))?;
            self.drill(k, b.o, b.n, -deep, 0.121, self.get(P::Bolt))?;
        }
        Ok(())
    }

    /// Two precast beams in one line that rest on each other's end: the first keeps a tongue under
    /// `Height` (half its depth for 0), the second lies on it with one over that, on a bed of
    /// mortar and with room at both ends. Starter bars cast in the lower tongue stand in grouted
    /// ducts through the upper one. They may turn a little from each other, as in a bent front.
    fn seat_beams(&mut self, first: &Member, second: &Member) -> Result<(), Refusal> {
        let (first, second, k) = if self.j.on(P::Flip) { (second, first, [1, 0]) } else { (first, second, [0, 1]) };
        let ((e0, e1), p, n) = crate::join::nearly_in_line(first, second, SEAT_TURN)?;
        let (s, y) = (Section::of(first), first.axes.y);
        // lying, upright, and of one height
        let low = |m: &Member| (m.start().z + Section::of(m).lo.y, m.start().z + Section::of(m).hi.y);
        if y.z < 1.0 - 1e-6 || second.axes.y.z < 1.0 - 1e-6 || (low(first).0 - low(second).0).abs() > 0.005 || (low(first).1 - low(second).1).abs() > 0.005 {
            return Err(Refusal::NotInLine);
        }
        let side = n.cross(y);
        let (half, gap, bed) = (self.get(P::Length) / 2.0, self.get(P::Gap), self.get(P::Thickness));
        let split = s.lo.y + if self.get(P::Height) > 0.0 { self.get(P::Height) } else { s.depth() / 2.0 };
        let (bar, duct, reach) = (self.get(P::Bolt), self.get(P::Hole), self.get(P::Anchor) / 2.0);
        if split - 0.1 < s.lo.y || split + bed + 0.1 > s.hi.y || half < 0.05 || (bar > 0.0 && (duct < bar + 0.008 || reach + 0.03 > split - s.lo.y)) {
            return Err(Refusal::BoltsDoNotFit);
        }
        self.r.trims.push((k[0], e0, Plane { point: p + n * half, normal: n }));
        self.r.trims.push((k[1], e1, Plane { point: p - n * half, normal: -n }));
        let over = 0.05;
        let wide = 2.0 * first.radius().max(second.radius()) + 0.1;
        let o = p - side * (wide / 2.0);
        let q = DVec2::new;
        self.cut(k[0], vec![q(-half - gap, split), q(half + over, split), q(half + over, s.hi.y + over), q(-half - gap, s.hi.y + over)], o, n, side, wide)?;
        self.cut(k[1], vec![q(-half - over, s.lo.y - over), q(half + gap, s.lo.y - over), q(half + gap, split + bed), q(-half - over, split + bed)], o, n, side, wide)?;
        // the bars stand spread over what both have where they lie on each other: beside a web as
        // well, in its ledge
        let crossed = |m: &Member, at: f64| {
            let c = crossings(&m.profile, DVec2::X, DVec2::Y, at);
            let turned = m.axes.x.dot(side).signum();
            let (a, b) = (c.last().copied().unwrap_or(0.0) * turned, c.first().copied().unwrap_or(0.0) * turned);
            (a.min(b), a.max(b))
        };
        let (a, b) = crossed(second, split + bed + 1e-4);
        let (c, d) = crossed(first, split - 1e-4);
        let (from, to) = (a.max(c), b.min(d));
        if to - from < 0.05 {
            return Err(Refusal::BoltsDoNotFit);
        }
        if bed > 0.002 {
            let (from, to) = (from + 0.01, to - 0.01);
            self.solid(PART, "grout", rect(-half + 0.005, -to, half - 0.005, -from), Vec::new(), p + y * split, n, y, bed)?;
        }
        if bar <= 0.0 {
            return Ok(());
        }
        let (across, along) = (self.j.count(P::Columns).max(1), self.j.count(P::Rows).max(1));
        let gauge = self.get(P::Gauge);
        if gauge * (across - 1) as f64 + duct + 0.02 > to - from || across > 1 && gauge < duct + 0.02 || along as f64 * (duct + 0.02) > 2.0 * half {
            return Err(Refusal::BoltsDoNotFit);
        }
        for u in spread(along, -half + 2.0 * half / (along as f64 + 1.0), half - 2.0 * half / (along as f64 + 1.0)) {
            for v in 0..across {
                let v = (from + to) / 2.0 + gauge * (v as f64 - (across - 1) as f64 / 2.0);
                let at = p + n * u + side * v;
                // the concrete over the seat there: a bar in a ledge ends under its top
                let x = v * second.axes.x.dot(side).signum();
                let roof = [x - duct / 2.0, x, x + duct / 2.0].iter().filter_map(|x| crossings(&second.profile, DVec2::Y, DVec2::X, *x).into_iter().filter(|q| *q > split + bed + 0.01).reduce(f64::min)).fold(s.hi.y, f64::min);
                let up = reach.min(roof - split - bed - 0.01);
                if up < 0.1 {
                    return Err(Refusal::BoltsDoNotFit);
                }
                self.drill(k[1], at, y, split + bed - 0.002, s.hi.y + 0.002, duct)?;
                let size = |d: f64| disc(d / 2.0);
                self.solid(PART, "grout", size(duct), vec![size(bar)], at + y * (split + bed), n, y, up)?;
                if roof - split - bed - up > 0.002 {
                    self.solid(PART, "grout", size(duct), Vec::new(), at + y * (split + bed + up), n, y, roof - split - bed - up)?;
                }
                let steel = precast::bar(&[at + y * (split - reach), at + y * (split + bed + up)], bar, false)?;
                self.r.parts.push(PartSolid { class: crate::reinforcement::BAR_CLASS, solid: steel, material: Some(crate::reinforcement::BAR_MATERIAL.to_string()) });
            }
        }
        Ok(())
    }

    /// Two members halved into each other: where one ends on or crosses the other, or in line.
    fn lap(&mut self, first: &Member, second: &Member) -> Result<(), Refusal> {
        if self.j.of == Material::Precast {
            return self.seat_beams(first, second);
        }
        let bolts = if self.get(P::Bolt) > 0.0 { self.j.count(P::Rows) } else { 0 };
        if let Ok(((e0, e1), p, n)) = in_line(first, second) {
            let half = self.get(P::Length) / 2.0;
            let s = Section::of(first);
            let (y, z) = (first.axes.y, n.cross(first.axes.y));
            if half < 0.02 {
                return Err(Refusal::NotPositive);
            }
            self.r.trims.push((0, e0, Plane { point: p + n * half, normal: n }));
            self.r.trims.push((1, e1, Plane { point: p - n * half, normal: -n }));
            let mid = (s.lo.y + s.hi.y) / 2.0;
            let over = 0.01;
            // the first keeps what is under the line of the scarf, the second what is over it
            let (a, b) = if self.j.on(P::Tapered) { (s.hi.y - 0.15 * s.depth(), s.lo.y + 0.15 * s.depth()) } else { (mid, mid) };
            let above = vec![DVec2::new(-half, a), DVec2::new(half, b), DVec2::new(half + over, b), DVec2::new(half + over, s.hi.y + over), DVec2::new(-half, s.hi.y + over)];
            let below = vec![DVec2::new(-half - over, s.lo.y - over), DVec2::new(half, s.lo.y - over), DVec2::new(half, b), DVec2::new(-half, a), DVec2::new(-half - over, a)];
            let wide = s.width() + 0.02;
            self.cut(0, above, p - z * (wide / 2.0), n, z, wide)?;
            self.cut(1, below, p - z * (wide / 2.0), n, z, wide)?;
            for d in spread(bolts, -0.55 * half, 0.55 * half) {
                let at = p + n * d;
                self.set(at, y, s.lo.y, s.hi.y)?;
                for k in [0, 1] {
                    let axes = Axes::new(at + y * (s.lo.y - 0.001), n, y)?;
                    self.r.removals.push((k, Solid::extrude(&Profile::new(disc(self.get(P::Hole).max(self.get(P::Bolt)) / 2.0), Vec::new())?, &axes, s.depth() + 0.002)?));
                }
            }
            return Ok(());
        }
        let b = Branch::of(first, second)?;
        if b.into.dot(b.n) < 0.5 {
            return Err(Refusal::Parallel);
        }
        // across both: halved there, the first keeps the lower or near half
        let h = b.n.cross(first.axes.z);
        let flat = |m: &Member, d: DVec3| DVec2::new(d.dot(m.axes.x), d.dot(m.axes.y));
        let far = first.profile.support(flat(first, -b.n)) + first.profile.support(flat(first, b.n));
        let (up0, up1) = (first.profile.support(flat(first, h)), first.profile.support(flat(first, -h)));
        let base = (first.start() - b.o).dot(h);
        let (top, low) = (base + up0, base - up1);
        let mid = 0.0;
        if mid >= top - 0.01 || mid <= low + 0.01 {
            return Err(Refusal::BoltsDoNotFit);
        }
        // the branch runs on to the far face
        self.r.trims.push((1, b.which, Plane { point: b.o - b.n * far, normal: -b.n }));
        let along = b.into;
        let side = h.cross(along);
        let half = second.profile.support(flat(second, side)).max(second.profile.support(flat(second, -side)));
        self.cut(0, rect(-far / along.dot(b.n) - 0.05, -half, 0.05, half), b.o + h * mid, along, h, top - mid + 0.01)?;
        let reach = second.profile.support(flat(second, -h)) + 0.01;
        let wide = second.radius() * 2.0 + 0.1;
        self.cut(1, rect(-far - 0.01, -wide, 0.0, wide), b.o + h * (mid - reach), b.n, h, reach)?;
        for d in centred(bolts, 0.4 * far.min(2.0 * half)) {
            let at = b.o - b.n * (far / 2.0) + first.axes.z * d;
            let (from, to) = (low, top.max(second.profile.support(flat(second, h))));
            self.bolt(at, h, from - self.out(), to + self.out(), "steel")?;
            self.drill(0, at, h, from - 0.001, to + 0.001, self.get(P::Hole).max(self.get(P::Bolt)))?;
            self.drill(1, at, h, from - 0.001, to + 0.001, self.get(P::Hole).max(self.get(P::Bolt)))?;
        }
        Ok(())
    }

    /// A T of plate: its back against the first member, let into the branch's end, its web in a
    /// slot in the branch, held by dowels.
    fn bracket(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (t, wide, high, long, gap, edge) = (self.get(P::Thickness), self.get(P::Width), self.get(P::Height), self.get(P::Length), self.get(P::Gap), self.get(P::Edge));
        let hole = self.get(P::Hole);
        let dowels = self.j.count(P::BraceBolts);
        let (rows, columns) = (self.j.count(P::Rows), self.j.count(P::Columns).max(1));
        if high > b.hi.x - b.lo.x - 0.01 || wide > b.s.width() + 1e-9 || high < 2.0 * edge || dowels > 1 && (high - 2.0 * edge) / (dowels - 1) as f64 <= 2.2 * hole || wide < 2.0 * edge + t {
            return Err(Refusal::BoltsDoNotFit);
        }
        let screws: Vec<DVec2> = spread(rows, -high / 2.0 + edge, high / 2.0 - edge).into_iter().flat_map(|u| spread(columns, -wide / 2.0 + edge, wide / 2.0 - edge).into_iter().map(move |v| DVec2::new(u, v))).collect();
        self.plate(rect(-high / 2.0, -wide / 2.0, high / 2.0, wide / 2.0), &screws, b.o, b.u, b.n, t)?;
        for s in &screws {
            self.screw(b.at(s.x, s.y, 0.0), b.n, self.get(P::Depth), t)?;
        }
        let holes: Vec<DVec2> = spread(dowels, -high / 2.0 + edge, high / 2.0 - edge).into_iter().enumerate().map(|(i, u)| DVec2::new(u, long - edge - if i % 2 == 1 && long > 5.0 * edge { 1.5 * edge } else { 0.0 })).collect();
        let z = b.u.cross(b.n);
        self.plate(rect(-high / 2.0, t, high / 2.0, long), &holes, b.o - z * (t / 2.0), b.u, z, t)?;
        self.stop(k, b, gap)?;
        // the slot, and the housing the back plate lies in
        self.cut(k, rect(-high / 2.0 - 0.002, -0.01, high / 2.0 + 0.002, long + 0.005), b.o - z * (t / 2.0 + 0.001), b.u, z, t + 0.002)?;
        self.cut(k, rect(-high / 2.0 - 0.002, -wide / 2.0 - 0.002, high / 2.0 + 0.002, wide / 2.0 + 0.002), b.o - b.n * 0.005, b.u, b.n, t + 0.008)?;
        let half = b.s.width() / 2.0;
        for q in &holes {
            let at = b.at(q.x, 0.0, q.y);
            self.bolt(at, z, -half + 0.01, half - 0.01, "steel")?;
            self.drill(k, at, z, -half - 0.001, half + 0.001, hole)?;
        }
        Ok(())
    }

    fn hanger(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (t, long, high, leg, gap) = (self.get(P::Thickness), self.get(P::Length), self.get(P::Height), self.get(P::Leg), self.get(P::Gap));
        let nails = self.j.count(P::Rows);
        if high > b.hi.x - b.lo.x + 1e-9 || long < 0.03 || leg < 0.015 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let (v0, v1, foot) = (b.lo.y, b.hi.y, b.lo.x);
        // a U of sheet under and beside the branch
        self.plate(rect(foot - t, v0 - t, foot, v1 + t), &[], b.o, b.u, b.n, long)?;
        for (v, s) in [(v0, -1.0), (v1, 1.0)] {
            let (a, c) = (v.min(v + s * t), v.max(v + s * t));
            self.plate(rect(foot, a, foot + high, c), &[], b.o, b.u, b.n, long)?;
            let (a, c) = ((v + s * t).min(v + s * (t + leg)), (v + s * t).max(v + s * (t + leg)));
            self.plate(rect(foot, a, foot + high, c), &[], b.o, b.u, b.n, t)?;
            for u in spread(nails, foot + 0.15 * high, foot + 0.9 * high) {
                self.screw(b.at(u, v + s * (t + leg / 2.0), 0.0), b.n, self.get(P::Depth), t)?;
                self.screw(b.at(u, v, long * 0.6), b.v * s, self.get(P::Depth).min(0.45 * (v1 - v0)), t)?;
            }
        }
        self.stop(k, b, gap)?;
        Ok(())
    }

    /// Pairs of screws at an angle through the branch into the first member.
    fn screws(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (long, angle) = (self.get(P::Length), self.get(P::Angle).to_radians());
        let columns = self.j.count(P::Columns).max(1);
        let gauge = self.get(P::Gauge);
        if angle > 1.2 || long < 0.05 || gauge * (columns - 1) as f64 > b.s.width() - 4.0 * self.get(P::Bolt) {
            return Err(Refusal::BoltsDoNotFit);
        }
        self.stop(k, b, 0.0)?;
        for u in centred(self.j.count(P::Rows).max(1), self.get(P::Pitch)) {
            for (i, v) in centred(columns, gauge).into_iter().enumerate() {
                // one up, one down
                let s = if i % 2 == 0 { 1.0 } else { -1.0 };
                let dir = (b.n * angle.cos() + b.u * (s * angle.sin())).normalize();
                self.bolt(b.at(u, v, 0.0), dir, -long / 2.0, long / 2.0, "steel")?;
            }
        }
        Ok(())
    }

    /// Bars cast or glued into holes in both members, across a joint filled with grout.
    fn rods(&mut self, members: &[Member]) -> Result<(), Refusal> {
        let (gap, pad, edge, half) = (self.get(P::Gap), self.get(P::Thickness), self.get(P::Edge), self.get(P::Length) / 2.0);
        let hole = self.get(P::Hole);
        let fill = if self.j.of == Material::Timber { "hardwood" } else { "grout" };
        let at_joint = |make: &mut Self, k: usize, m: &Member, o: DVec3, n: DVec3, deep: f64, joint: f64| -> Result<(), Refusal> {
            let s = Section::of(m);
            let (x, y) = (m.axes.x, m.axes.y);
            let turn = n.cross(x).dot(y).signum();
            let (rows, columns) = (make.j.count(P::Rows).max(1), make.j.count(P::Columns).max(1));
            let (a, b) = (s.lo + edge, s.hi - edge);
            if a.x > b.x + 1e-9 || a.y > b.y + 1e-9 || rows > 1 && (b.y - a.y) / ((rows - 1) as f64) < 1.5 * hole || columns > 1 && (b.x - a.x) / ((columns - 1) as f64) < 1.5 * hole {
                return Err(Refusal::BoltsDoNotFit);
            }
            let spots: Vec<DVec2> = spread(rows, a.y, b.y).into_iter().flat_map(|y| spread(columns, a.x, b.x).into_iter().map(move |x| DVec2::new(x, y))).collect();
            if joint > 0.0 {
                let holes: Vec<Vec<DVec2>> = spots.iter().map(|q| ring(DVec2::new(q.x, q.y * turn), hole)).collect();
                let outline: Vec<DVec2> = m.profile.outer().iter().map(|q| DVec2::new(q.x, q.y * turn)).collect();
                make.solid(PART, if pad > 0.0 { "rubber" } else { fill }, outline, holes, o, x, n, joint)?;
            }
            for q in spots {
                let at = o + x * q.x + y * q.y;
                make.bolt(at, n, -deep, joint + half, "steel")?;
                make.drill(0, at, n, -deep - 0.01, 0.001, hole)?;
                make.drill(k, at, n, joint - 0.001, joint + half + 0.01, hole)?;
            }
            Ok(())
        };
        if let [a, b] = members {
            match crate::join::over_a_joint(a, b, BED) {
                // drawn with their joint between them: that is as thick as it is drawn
                Ok((_, p, n, drawn)) if drawn > 0.0 => {
                    let deep = half.min(0.9 * (a.end() - a.start()).length());
                    return at_joint(self, 1, b, p, n, deep, drawn);
                }
                Ok(((e0, e1), p, n, _)) => {
                    // the bed lies under the foot of the upper, whichever comes first, and the
                    // slab a column stands on keeps its top
                    let p = if n.z < -0.5 { p - n * (gap + pad) } else { p };
                    if (a.end_of(e0).0 - p).dot(n).abs() > 1e-9 {
                        self.r.trims.push((0, e0, Plane { point: p, normal: n }));
                    }
                    self.r.trims.push((1, e1, Plane { point: p + n * (gap + pad), normal: -n }));
                    let deep = half.min(0.9 * (a.end() - a.start()).length());
                    return at_joint(self, 1, b, p, n, deep, gap + pad);
                }
                Err(why) if a.axes.z.cross(b.axes.z).length() < 1e-6 => return Err(why),
                Err(_) => {}
            }
        }
        for k in 1..members.len() {
            let b = Branch::of(&members[0], &members[k])?;
            let grip = b.grip(0.0, 0.0);
            self.stop(k, &b, gap + pad)?;
            at_joint(self, k, b.m, b.o, b.n, half.min(0.9 * grip), gap + pad)?;
        }
        Ok(())
    }

    /// A corbel of the first member's own concrete under (or, for a dapped end, within the depth
    /// of) the branch, with a bearing pad and dowels.
    fn corbel(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (long, pad, gap, hole) = (self.get(P::Length), self.get(P::Thickness), self.get(P::Gap), self.get(P::Hole));
        let depth = b.hi.x - b.lo.x;
        let dapped = self.j.on(P::Notch);
        let high = self.get(P::Height);
        let side = DVec2::new(b.v.dot(b.first.axes.x), b.v.dot(b.first.axes.y));
        let own = b.first.profile.support(side).min(b.first.profile.support(-side));
        let half = if self.get(P::Width) > 0.0 { self.get(P::Width) / 2.0 } else { own };
        if long < gap + 0.05 || high < 0.05 || half > own + 1e-9 || dapped && high + pad > 0.8 * depth {
            return Err(Refusal::BoltsDoNotFit);
        }
        // the top it bears on: under the branch, or as high in it as the corbel is
        let top = if dapped { b.lo.x + high } else { b.lo.x - pad };
        let y = b.v.cross(b.n);
        let s = b.u.dot(y);
        let nose = if self.j.on(P::Tapered) { 0.5 * high } else { high };
        let mut outline: Vec<DVec2> = [(-0.01, top), (-0.01, top - high), (0.0, top - high), (long, top - nose), (long, top)].iter().map(|(n, u)| DVec2::new(*n, u * s)).collect();
        if s > 0.0 {
            // against the clock seen along v
        } else {
            outline.reverse();
        }
        self.add(0, outline, b.at(0.0, -half, 0.0), b.n, b.v, 2.0 * half)?;
        if dapped {
            self.cut(k, rect(b.lo.x - 0.01, b.lo.y - 0.01, top + pad, b.hi.y + 0.01), b.o - b.n * 0.01, b.u, b.n, long + gap + 0.01)?;
        }
        let columns = self.j.count(P::Columns);
        let gauge = or(self.get(P::Gauge), 0.5 * b.s.width());
        let at = (gap + long) / 2.0;
        let across: Vec<f64> = if columns == 0 { Vec::new() } else { centred(columns, gauge) };
        if pad > 0.0 {
            let (wide, a, c) = (half.min(b.s.width() / 2.0) - 0.02, gap + 0.02, long - 0.02);
            // seen from above: x out of the first member
            let turn = b.u.cross(b.n).dot(b.v).signum();
            let holes = across.iter().filter(|v| v.abs() + hole / 2.0 < wide - 0.002).map(|v| ring(DVec2::new(at, *v * turn), hole)).collect();
            self.solid(PART, "rubber", rect(a, -wide, c, wide), holes, b.at(top, 0.0, 0.0), b.n, b.u, pad)?;
        }
        if self.get(P::Bolt) > 0.0 {
            for v in across {
                let p = b.at(top, v, at);
                let deep = 0.7 * nose;
                let up = 0.7 * if dapped { depth - high } else { depth };
                self.bolt(p, b.u, -deep, pad + up, "steel")?;
                self.drill(k, p, b.u, pad - 0.001, pad + up + 0.01, hole)?;
            }
        }
        self.stop(k, b, gap)?;
        Ok(())
    }

    /// Walls round the foot of a column, which stands in them in grout.
    fn socket(&mut self, k: usize, m: &Member, which: MemberEnd, base: DVec3, n: DVec3) -> Result<(), Refusal> {
        let (deep, wall, gap) = (self.get(P::Depth), self.get(P::Width), self.get(P::Gap));
        if gap < 0.005 || wall < 0.05 {
            return Err(Refusal::NotPositive);
        }
        let s = Section::of(m);
        let turn = n.cross(m.axes.x).dot(m.axes.y).signum();
        let around = |d: f64| {
            let (a, b) = (s.lo - d, s.hi + d);
            let (y0, y1) = ((a.y * turn).min(b.y * turn), (a.y * turn).max(b.y * turn));
            rect(a.x, y0, b.x, y1)
        };
        let own: Vec<DVec2> = m.profile.outer().iter().map(|q| DVec2::new(q.x, q.y * turn)).collect();
        self.solid(PART, "concrete", around(gap + wall), vec![around(gap)], base, m.axes.x, n, deep)?;
        self.solid(PART, "grout", around(gap - 0.0005), vec![own], base + n * 0.05, m.axes.x, n, deep - 0.05)?;
        self.solid(PART, "grout", around(gap - 0.0005), Vec::new(), base, m.axes.x, n, 0.05)?;
        self.r.trims.push((k, which, Plane { point: base + n * 0.05, normal: -n }));
        Ok(())
    }

    /// Steel plates cast into both members, joined by an angle under the branch or by a plate
    /// over both, welded on site.
    fn embedded(&mut self, members: &[Member]) -> Result<(), Refusal> {
        let (t, wide, high, gap, long) = (self.get(P::Thickness), self.get(P::Width), self.get(P::Height), self.get(P::Gap), self.get(P::Length));
        let stud = 0.3 * wide;
        if let ([first, second], Ok(((e0, e1), p, n))) = (members, in_line(&members[0], &members[1.min(members.len() - 1)])) {
            let s = Section::of(first);
            if high > s.depth() || long + t > s.width() / 2.0 * self.j.count(P::Sides).max(1) as f64 * 2.0 {
                return Err(Refusal::BoltsDoNotFit);
            }
            self.r.trims.push((0, e0, Plane { point: p - n * (gap / 2.0), normal: n }));
            self.r.trims.push((1, e1, Plane { point: p + n * (gap / 2.0), normal: -n }));
            let _ = second;
            for side in [1.0, -1.0].into_iter().take(self.j.count(P::Sides).clamp(1, 2)) {
                let x = first.axes.x * side;
                let face = p + x * if side > 0.0 { s.hi.x } else { -s.lo.x };
                for (k, d) in [(0, -n), (1, n)] {
                    let o = face + d * (gap / 2.0) - x * t;
                    let y = x.cross(d);
                    self.plate(rect(0.0, -high / 2.0, wide, high / 2.0), &[], o, d, x, t)?;
                    self.cut(k, rect(-0.001, -high / 2.0, wide, high / 2.0), o, d, x, t + 0.001)?;
                    for (a, c) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                        self.bolt(o + d * (wide / 2.0 + a * stud) + y * (c * 0.3 * high), -x, 0.0, long.min(0.8 * s.width()), "steel")?;
                    }
                }
                // the plate over the joint, welded all along both sides
                let (half, tall) = (gap / 2.0 + 0.6 * wide, 0.6 * high);
                let y = x.cross(n);
                self.plate(rect(-half, -tall / 2.0, half, tall / 2.0), &[], face, n, x, t)?;
                for c in [-1.0, 1.0] {
                    self.weld(face - n * half + y * (c * tall / 2.0), face + n * half + y * (c * tall / 2.0), x, y * c)?;
                }
            }
            return Ok(());
        }
        for k in 1..members.len() {
            let b = Branch::of(&members[0], &members[k])?;
            let foot = b.lo.x;
            if wide > b.s.width() || high > b.grip(foot - high / 2.0, 0.0).max(b.first.length) || !b.on_first(foot - high, 0.0, 0.0) {
                return Err(Refusal::BoltsDoNotFit);
            }
            // in the first member's face, under the branch
            let mid = foot - high / 2.0;
            self.plate(rect(mid - high / 2.0, -wide / 2.0, mid + high / 2.0, wide / 2.0), &[], b.at(0.0, 0.0, -t), b.u, b.n, t)?;
            self.cut(0, rect(mid - high / 2.0, -wide / 2.0, mid + high / 2.0, wide / 2.0), b.at(0.0, 0.0, -t), b.u, b.n, t + 0.001)?;
            // in the branch's underside
            let z = b.n.cross(b.v);
            let up = z.dot(b.u).signum();
            self.plate(rect(gap, -wide / 2.0, gap + high, wide / 2.0), &[], b.at(if up > 0.0 { foot } else { foot + t }, 0.0, 0.0), b.n, z, t)?;
            self.cut(k, rect(gap - 0.001, -wide / 2.0, gap + high, wide / 2.0), b.at(if up > 0.0 { foot - 0.001 } else { foot + t }, 0.0, 0.0), b.n, z, t + 0.001)?;
            for (a, c) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                self.bolt(b.at(mid + a * 0.3 * high, c * stud, -t), b.n, -long, 0.0, "steel")?;
                self.bolt(b.at(foot + t, c * stud, gap + high / 2.0 + a * 0.3 * high), b.u, 0.0, long, "steel")?;
            }
            // the angle between them
            let leg = 0.8 * high;
            let y = b.v.cross(b.n);
            let s = -b.u.dot(y);
            let mut outline: Vec<DVec2> = [(0.0, 0.0), (leg, 0.0), (leg, t), (t, t), (t, leg), (0.0, leg)].iter().map(|(n, u)| DVec2::new(*n, u * s)).collect();
            if s < 0.0 {
                outline.reverse();
            }
            let half = 0.4 * wide;
            self.plate(outline, &[], b.at(foot, -half, 0.0), b.n, b.v, 2.0 * half)?;
            self.weld(b.at(foot - leg, -half, 0.0), b.at(foot - leg, half, 0.0), b.n, -b.u)?;
            self.weld(b.at(foot, -half, leg), b.at(foot, half, leg), b.n, -b.u)?;
            self.stop(k, &b, gap)?;
        }
        Ok(())
    }

    /// Loops of bar out of both ends that lap in a joint cast between them.
    fn loops(&mut self, members: &[Member]) -> Result<(), Refusal> {
        let [first, second] = members else { return Err(Refusal::TwoMembers) };
        let ((e0, e1), p, n) = in_line(first, second)?;
        let (gap, long, edge, d) = (self.get(P::Gap), self.get(P::Length), self.get(P::Edge), self.get(P::Bolt));
        let s = Section::of(first);
        let rows = self.j.count(P::Rows).max(1);
        let (x0, x1) = (s.lo.x + edge, s.hi.x - edge);
        if gap < 0.08 || x1 - x0 < 6.0 * d || self.get(P::Pitch) * (rows - 1) as f64 + 4.0 * d > s.depth() - 2.0 * edge {
            return Err(Refusal::BoltsDoNotFit);
        }
        let mid = (s.lo.y + s.hi.y) / 2.0;
        let y = n.cross(first.axes.x);
        let turn = y.dot(first.axes.y).signum();
        self.solid(PART, "concrete", first.profile.outer().iter().map(|q| DVec2::new(q.x, q.y * turn)).collect(), Vec::new(), p - n * (gap / 2.0), first.axes.x, n, gap)?;
        for (k, end, dir, shift) in [(0, e0, n, -0.75 * d), (1, e1, -n, 0.75 * d)] {
            let face = p - dir * (gap / 2.0);
            self.r.trims.push((k, end, Plane { point: face, normal: dir }));
            let tip = gap - 0.02 - d / 2.0;
            for h in centred(rows, self.get(P::Pitch)) {
                let at = |x: f64, a: f64| face + first.axes.x * x + first.axes.y * (mid + h + shift) + dir * a;
                for x in [x0, x1] {
                    self.bolt(at(x, 0.0), dir, -long, tip, "steel")?;
                }
                self.bolt(at(x0, tip), first.axes.x, 0.0, x1 - x0, "steel")?;
            }
        }
        Ok(())
    }

    /// A steel box out of the first member into a pocket in the branch's end.
    fn insert(&mut self, k: usize, b: &Branch) -> Result<(), Refusal> {
        let (wide, high, long, deep, t, gap) = (self.get(P::Width), self.get(P::Height), self.get(P::Length), self.get(P::Depth), self.get(P::Thickness), self.get(P::Gap));
        let depth = b.hi.x - b.lo.x;
        if wide > 0.6 * b.s.width() || high + 2.0 * t > 0.7 * depth || deep > 0.95 * b.grip(0.0, 0.0) || long <= gap + 0.03 {
            return Err(Refusal::BoltsDoNotFit);
        }
        let foot = b.lo.x + 0.15 * depth;
        self.solid(PLATE, self.metal(), rect(foot, -wide / 2.0, foot + high, wide / 2.0), Vec::new(), b.at(0.0, 0.0, -deep), b.u, b.n, deep + long)?;
        self.cut(0, rect(foot, -wide / 2.0, foot + high, wide / 2.0), b.at(0.0, 0.0, -deep), b.u, b.n, deep + 0.001)?;
        // the bearing plate over it in the top of the pocket
        self.plate(rect(foot + high, -wide / 2.0 - 0.01, foot + high + t, wide / 2.0 + 0.01), &[], b.at(0.0, 0.0, gap), b.u, b.n, long - gap + 0.02)?;
        self.cut(k, rect(foot - 0.02, -wide / 2.0 - 0.01, foot + high + t, wide / 2.0 + 0.01), b.at(0.0, 0.0, -0.01), b.u, b.n, long + 0.03)?;
        self.stop(k, b, gap)?;
        Ok(())
    }

    /// The members that end on the first one: the beams each by the connector's form, the
    /// braces together on a gusset per side.
    fn branches(&mut self, members: &[Member]) -> Result<(), Refusal> {
        let made: Vec<Branch> = members[1..].iter().map(|m| Branch::of(&members[0], m)).collect::<Result<_, _>>()?;
        for (i, a) in made.iter().enumerate() {
            if made[..i].iter().any(|b| a.into.dot(b.into) > 0.999 && a.o.distance(b.o) < 0.05) {
                return Err(Refusal::SameMember);
            }
        }
        let form = self.j.form;
        let bolts = self.j.count(P::BraceBolts) > 0;
        let braced = |b: &Branch| form == Form::Gusset && (members.len() > 2 && !self.j.on(P::Corner) || b.skew()) || form != Form::Gusset && members.len() > 2 && bolts && b.skew();
        let braces: Vec<usize> = (0..made.len()).filter(|i| braced(&made[*i])).collect();
        let beams: Vec<usize> = (0..made.len()).filter(|i| !braces.contains(i)).collect();
        for &i in &beams {
            let (k, b) = (i + 1, &made[i]);
            match form {
                Form::EndPlate => self.end_plate(k, b)?,
                Form::FinPlate => self.fin_plate(k, b)?,
                Form::Cleats => self.cleats(k, b)?,
                Form::Seat => self.seat(k, b)?,
                Form::Welded => self.welded(k, b)?,
                // the beam a gusset in the corner stands on is welded to the column
                Form::Gusset if members.len() > 2 => self.welded(k, b)?,
                Form::Gusset => self.gusset(&[(k, b)], None)?,
                Form::Dovetail => self.dovetail(k, b)?,
                Form::Tenon => self.tenon(k, b)?,
                Form::Step => self.step(k, b)?,
                Form::Bracket => self.bracket(k, b)?,
                Form::Hanger => self.hanger(k, b)?,
                Form::Screws => self.screws(k, b)?,
                Form::Corbel => self.corbel(k, b)?,
                Form::Insert => self.insert(k, b)?,
                _ => return Err(Refusal::NotInLine),
            }
        }
        // the braces on one side of the first member share a plate
        let mut left = braces;
        while let Some(&i) = left.first() {
            let lead = &made[i];
            let beam = beams.iter().map(|b| &made[*b]).find(|b| b.n.dot(lead.n) > 0.99 && (self.j.on(P::Corner) || form != Form::Gusset) && b.o.distance(lead.o) < 0.6);
            // (above and below a beam that is there each have their own)
            let side = |b: &Branch| beam.is_none_or(|beam| b.into.dot(beam.u) * lead.into.dot(beam.u) > 0.0);
            let (group, rest): (Vec<usize>, Vec<usize>) = left.iter().partition(|j| made[**j].n.dot(lead.n) > 0.99 && side(&made[**j]));
            left = rest;
            let list: Vec<(usize, &Branch)> = group.iter().map(|j| (j + 1, &made[*j])).collect();
            self.gusset(&list, beam)?;
        }
        Ok(())
    }
}

/// `v`, or `otherwise` where it is not given.
fn or(v: f64, otherwise: f64) -> f64 {
    if v > 0.0 { v } else { otherwise }
}

/// Where one end of every member comes together, and which end that is of each.
fn meeting(members: &[Member]) -> Result<(DVec3, Vec<MemberEnd>), Refusal> {
    for p in [members[0].start(), members[0].end()] {
        let ends: Vec<MemberEnd> = members.iter().map(|m| if m.start().distance(p) <= m.end().distance(p) { MemberEnd::Start } else { MemberEnd::End }).collect();
        if members.iter().zip(&ends).all(|(m, e)| m.end_of(*e).0.distance(p) < 0.1) {
            return Ok((p, ends));
        }
    }
    Err(Refusal::NotTouching)
}

/// How far two beams resting on each other's end may turn from each other: the sine of the angle,
/// 15 degrees, as at the bends of a front on a curve.
pub(crate) const SEAT_TURN: f64 = 0.26;
/// How far (m) a precast column may be drawn above what it stands on: that is its bed of mortar.
pub(crate) const BED: f64 = 0.1;

/// The members as the blocks a connector between precast slabs and walls joins; none for a
/// connector of another kind.
fn blocks(j: &Joint, members: &[Member]) -> Option<Result<Vec<precast::Block>, Refusal>> {
    precast::joins_blocks(j.form).then(|| members.iter().map(|m| precast::Block::of(m).ok_or(Refusal::NotLinear)).collect())
}

/// What the connector `j` makes of `members`: as many as it is for, in their order (the first
/// runs through, or is the column stood on).
pub fn cuts(j: &Joint, members: &[Member]) -> Result<JoinResult, Refusal> {
    if members.len() != usize::from(j.members) {
        return Err(Refusal::TwoMembers);
    }
    if let Some(blocks) = blocks(j, members) {
        return precast::cuts(j, &blocks?);
    }
    j.check().map_err(|_| Refusal::NotPositive)?;
    let mut make = Make { j, r: JoinResult::default(), drilled: Vec::new(), faced: Vec::new(), stations: Vec::new() };
    match (j.form, members) {
        (Form::Splice, [a, b]) => make.splice(a, b)?,
        (Form::Cover, [a, b]) => make.cover(a, b)?,
        (Form::Welded, [a, b]) if in_line(a, b).is_ok() => {
            let ((e0, e1), p, n) = in_line(a, b)?;
            for (k, m, e, d) in [(0, a, e0, -n), (1, b, e1, n)] {
                make.r.trims.push((k, e, Plane { point: p + d * 0.001, normal: -d }));
                make.weld_end(m, p + d * 0.001, d)?;
            }
        }
        (Form::Node, _) if members.len() > 1 => make.node(members)?,
        (Form::Foot | Form::Socket, [m]) => {
            let (which, q, into) = make.own_end(m, true);
            if j.form == Form::Foot { make.foot(0, m, which, q, into)? } else { make.socket(0, m, which, q, into)? }
        }
        (Form::Foot | Form::Socket, [host, m]) => {
            let (which, base, n) = match crate::join::over_a_joint(host, m, if j.form == Form::Socket { BED } else { 0.0 }) {
                Ok(((_, e), p, n, _)) => (e, p, n),
                Err(_) => {
                    let b = Branch::of(host, m)?;
                    (b.which, b.o, b.n)
                }
            };
            if j.form == Form::Foot { make.foot(1, m, which, base, n)? } else { make.socket(1, m, which, base, n)? }
        }
        (Form::Head, _) if members.len() > 1 => make.head(members)?,
        (Form::Cap, [m]) => make.cap(m)?,
        (Form::Stiffener, [m]) => make.stiffeners(m)?,
        (Form::Pin, [m]) => make.pin(m)?,
        (Form::Lap, [a, b]) => make.lap(a, b)?,
        (Form::Rods, _) if members.len() > 1 => make.rods(members)?,
        (Form::Embedded, _) if members.len() > 1 => make.embedded(members)?,
        (Form::Loops, _) => make.loops(members)?,
        (_, [_, _, ..]) => make.branches(members)?,
        _ => return Err(Refusal::TwoMembers),
    }
    if make.r.parts.is_empty() && make.r.additions.is_empty() && make.r.removals.is_empty() {
        return Err(Refusal::BoltsDoNotFit);
    }
    Ok(make.r)
}

/// The connector with the nearest sizes that fit `members`: as it is where it fits; else with
/// fewer rows, smaller bolts closer together, and timber or concrete shapes in proportion. The
/// reason it is refused where no size fits.
pub fn fitted(j: &Joint, members: &[Member]) -> Result<Joint, Refusal> {
    if let Some(blocks) = blocks(j, members) {
        return precast::fitted(j, &blocks?);
    }
    let first = match cuts(j, members) {
        Ok(_) => return Ok(*j),
        Err(why) => why,
    };
    if first != Refusal::BoltsDoNotFit {
        return Err(first);
    }
    let sizes = [1.0, 0.85, 0.7, 0.55, 0.42, 0.32];
    for scale in sizes {
        for fewer in 0..4 {
            let mut tried = *j;
            for p in j.params() {
                let v = j.get(p);
                let v = match p {
                    P::Rows | P::Columns if v > 1.0 => (v - f64::from(fewer)).max(if p == P::Columns && j.form == Form::EndPlate { v.min(2.0) } else { 1.0 }),
                    P::Bolt if scale < 1.0 && j.of == Material::Steel => standard(v * scale),
                    P::Bolt | P::Hole | P::Weld | P::Thickness => v,
                    _ if p.unit() == bim_library::joint::Unit::Length => (v * scale * 1000.0).round() / 1000.0,
                    _ => v,
                };
                tried = tried.with(p, v);
            }
            if tried.get(P::Hole) > 0.0 {
                tried = tried.with(P::Hole, tried.get(P::Bolt) + (j.get(P::Hole) - j.get(P::Bolt)).max(0.0));
            }
            if tried.check().is_ok() && cuts(&tried, members).is_ok() {
                return Ok(tried);
            }
        }
    }
    Err(first)
}

/// The largest usual bolt no thicker than `d` (M12 at the least).
fn standard(d: f64) -> f64 {
    [0.036, 0.030, 0.027, 0.024, 0.020, 0.016, 0.012].into_iter().find(|b| *b <= d + 1e-9).unwrap_or(0.012)
}

/// Members a connector is made for, as an example of it: what a preview shows and a test joins.
/// The point they meet at is the origin.
pub fn example(j: &Joint) -> Vec<LinearDef> {
    if precast::joins_blocks(j.form) {
        return precast::example(j);
    }
    let steel = |name: &str| ProfileDef::steel(name).unwrap_or(ProfileDef::Rectangle { width: 0.1, height: 0.2 });
    let solid = |width: f64, height: f64| ProfileDef::Rectangle { width, height };
    let (column, beam, small, brace) = match j.of {
        Material::Steel => (steel("HEA 240"), steel("IPE 300"), steel("IPE 240"), steel("HEA 120")),
        Material::Timber => (solid(0.16, 0.16), solid(0.12, 0.24), solid(0.1, 0.24), solid(0.12, 0.12)),
        Material::Precast => (solid(0.4, 0.4), solid(0.3, 0.5), solid(0.3, 0.5), solid(0.2, 0.2)),
    };
    let tube = steel_tube(j);
    let quarter = std::f64::consts::FRAC_PI_2;
    let line = |a: [f64; 3], b: [f64; 3], profile: &ProfileDef, roll: f64| LinearDef { start: DVec3::from(a), end: DVec3::from(b), profile: profile.clone(), roll: if matches!(j.place, Place::Truss) && a[0] == b[0] { quarter } else { roll }, role: Default::default() };
    let n = usize::from(j.members);
    let r = 1.0;
    // a column whose flanges face x (its web lies in the plane of a beam along x), or its web
    let post = |flange: bool| line([0.0, 0.0, -r], [0.0, 0.0, r], tube.as_ref().unwrap_or(&column), if flange { quarter } else { 0.0 });
    let around = [[r, 0.0, 0.0], [-r, 0.0, 0.0], [0.0, r, 0.0], [0.0, -r, 0.0]];
    let mut members = match j.place {
        Place::End => vec![line([-r, 0.0, 0.0], [0.0, 0.0, 0.0], tube.as_ref().unwrap_or(&beam), 0.0)],
        Place::Base if n == 1 => vec![line([0.0, 0.0, 0.0], [0.0, 0.0, 1.2 * r], tube.as_ref().unwrap_or(&column), 0.0)],
        Place::Base => vec![line([-r, 0.0, -0.3], [r, 0.0, -0.3], &solid(0.6, 0.6), 0.0), line([0.0, 0.0, 0.0], [0.0, 0.0, 1.2 * r], tube.as_ref().unwrap_or(&column), 0.0)],
        Place::Line => {
            let p = tube.as_ref().unwrap_or(if j.of == Material::Precast && j.form != Form::Lap { &column } else { &beam });
            vec![line([-r, 0.0, 0.0], [0.0, 0.0, 0.0], p, 0.0), line([0.0, 0.0, 0.0], [r, 0.0, 0.0], p, 0.0)]
        }
        Place::Top => {
            let depth = if j.of == Material::Precast { 0.25 } else { 0.15 };
            let mut all = vec![line([0.0, 0.0, -r - depth], [0.0, 0.0, -depth], &column, 0.0)];
            if n == 2 {
                all.push(line([-r, 0.0, 0.0], [r, 0.0, 0.0], &beam, 0.0));
            }
            all.extend(around.iter().take(if n > 2 { n - 1 } else { 0 }).map(|to| line([0.0; 3], *to, &beam, 0.0)));
            all
        }
        Place::ColumnFlange => vec![post(true)],
        Place::ColumnWeb => vec![post(false)],
        Place::BeamToBeam => vec![line([0.0, -r, 0.0], [0.0, r, 0.0], &if j.of == Material::Steel { steel("IPE 400") } else { solid(0.16, 0.28) }, 0.0)],
        Place::Knee => {
            let half = 0.15;
            vec![line([0.0, 0.0, -1.3 * r], [0.0, 0.0, half + 0.09], tube.as_ref().unwrap_or(&column), quarter), line([0.0, 0.0, 0.0], [1.3 * r, 0.0, 0.0], &beam, 0.0)]
        }
        Place::Brace => vec![if matches!(j.form, Form::Step) { line([-r, 0.0, 0.0], [r, 0.0, 0.0], &solid(0.14, 0.2), 0.0) } else { post(true) }],
        // (slabs and walls: `precast::example`)
        Place::Seam | Place::Bearing | Place::Stack => Vec::new(),
        Place::Truss => vec![line([-r, 0.0, 0.0], [r, 0.0, 0.0], tube.as_ref().unwrap_or(&if j.of == Material::Steel { steel("HEA 160") } else { solid(0.12, 0.2) }), 0.0)],
    };
    let s = std::f64::consts::FRAC_1_SQRT_2 * r;
    let diagonal = tube.clone().map_or(brace.clone(), |_| if j.of == Material::Steel { steel_named("Rhs", 0.08) } else { brace.clone() });
    match j.place {
        Place::ColumnFlange => {
            // beams on the flanges, then on the webs; the last a brace where it has bolts for one
            let braced = j.count(P::BraceBolts) > 0 && n > 2 && j.form != Form::Bracket;
            let to = if braced { [around[0], [s, 0.0, -s - 0.1], around[1]] } else { [around[0], around[1], around[2]] };
            for (i, to) in to.iter().take(n - 1).enumerate() {
                let brace_here = braced && i == 1;
                members.push(line([0.0, 0.0, if brace_here { -0.1 } else { 0.0 }], *to, if brace_here { &diagonal } else if i == 2 && !braced { &small } else { &beam }, 0.0));
            }
        }
        Place::ColumnWeb => {
            let to = [around[0], around[1], around[2]];
            members.extend(to.iter().take(n - 1).enumerate().map(|(i, to)| line([0.0; 3], *to, if j.of == Material::Steel && i < 2 { &small } else { &beam }, 0.0)));
        }
        Place::BeamToBeam => {
            // flush with the top of the beam they end on
            let level = if j.of == Material::Steel { 0.2 - 0.12 - 0.02 } else { 0.02 };
            members.extend([1.0, -1.0].iter().take(n - 1).map(|x| line([0.0, 0.0, level], [x * r, 0.0, level], &small, 0.0)));
        }
        Place::Brace => {
            let to = if matches!(j.form, Form::Step) { [[-s, 0.0, s], [s, 0.0, s], [0.0, 0.0, r]] } else { [[s, 0.0, s], [s, 0.0, -s], [-s, 0.0, s]] };
            if j.on(P::Corner) {
                members.push(line([0.0, 0.0, 0.0], [r, 0.0, 0.0], &beam, 0.0));
                members.extend([[s, 0.0, -s], [s, 0.0, s]].iter().take(n.saturating_sub(2)).map(|to| line([0.0; 3], *to, &diagonal, 0.0)));
            } else {
                members.extend(to.iter().take(n - 1).map(|to| line([0.0; 3], *to, &diagonal, 0.0)));
            }
        }
        Place::Truss if j.form == Form::Node => {
            members = [[-r, 0.0, 0.0], [s, 0.0, s], [s, 0.0, -s], [0.0, 0.0, r]].iter().take(n).map(|to| line([0.0; 3], *to, &diagonal, 0.0)).collect();
        }
        Place::Truss => {
            let to = [[s, 0.0, -s], [-s, 0.0, -s], [0.0, 0.0, -r]];
            members.extend(to.iter().take(n - 1).map(|to| line([0.0; 3], *to, &diagonal, 0.0)));
        }
        _ => {}
    }
    members
}

/// The tube an example has for a connector made for one: a round one for a round plate, a
/// square one for a plate in a slot.
fn steel_tube(j: &Joint) -> Option<ProfileDef> {
    if j.of != Material::Steel {
        return None;
    }
    if j.on(P::Round) {
        Some(steel_named("Chs", 0.17))
    } else if j.on(P::Slotted) {
        Some(steel_named("Rhs", 0.12))
    } else {
        None
    }
}

/// The hollow section of the library nearest `size` deep.
fn steel_named(kind: &str, size: f64) -> ProfileDef {
    use bim_library::ProfileShape as S;
    let depth = |s: &S| match s {
        S::Rhs { h, b, t, .. } if kind == "Rhs" && (h - b).abs() < 1e-9 && *t > 0.004 => Some(*h),
        S::Chs { d, t } if kind == "Chs" && *t > 0.004 => Some(*d),
        _ => None,
    };
    bim_library::profile::steel_profiles()
        .iter()
        .filter_map(|p| Some((depth(&p.shape)?, p)))
        .min_by(|a, b| (a.0 - size).abs().total_cmp(&(b.0 - size).abs()))
        .and_then(|(_, p)| ProfileDef::steel(&p.designation))
        .unwrap_or(ProfileDef::Rectangle { width: size, height: size })
}

/// The solids of a connector on its example: the members as it leaves them, then its parts, each
/// with its material. For a preview.
pub fn preview(j: &Joint) -> Result<Vec<PartSolid>, Refusal> {
    let j = &*precast::between(j);
    let members: Vec<Member> = example(j).iter().map(Member::of).collect::<Result<_, _>>()?;
    let made = cuts(j, &members)?;
    let mut all = Vec::new();
    for (k, m) in members.iter().enumerate() {
        let end = |which: MemberEnd| made.trims.iter().find(|t| t.0 == k && t.1 == which).map(|t| t.2);
        let mine = |list: &[(usize, Solid)]| list.iter().filter(|(i, _)| *i == k).map(|(_, s)| s.clone()).collect::<Vec<_>>();
        let solid = crate::join::finish(m, end(MemberEnd::Start), end(MemberEnd::End), &mine(&made.additions), &mine(&made.removals))?;
        let material = match j.of {
            Material::Steel => "steel",
            Material::Timber => "timber",
            Material::Precast => "concrete",
        };
        all.push(PartSolid { class: "IfcMember", solid, material: Some(material.into()) });
    }
    all.extend(made.parts);
    Ok(all)
}

/// A picture of a connector on its example, `size` × `size` in RGBA, on a clear ground: seen
/// from the front, the side and above at once, near enough to see its bolts.
pub fn picture(j: &Joint, size: usize) -> Result<Vec<u8>, Refusal> {
    let j = &*precast::between(j);
    let mut parts = preview(j)?;
    // what a joint hides in its members shows with these drawn apart, its filling left out
    if matches!(j.form, Form::Dovetail | Form::Tenon | Form::Step | Form::Lap | Form::Bracket | Form::Screws | Form::Rods | Form::Loops | Form::Insert | Form::Corbel) {
        let far = if j.of == Material::Precast { 0.35 } else { 0.16 };
        let ends = example(j);
        for (k, l) in ends.iter().enumerate().skip(1) {
            // away from the origin, where they meet
            let away = if l.start.length() > l.end.length() { l.start } else { l.end } - if l.start.length() > l.end.length() { l.end } else { l.start };
            let lift = if matches!(j.form, Form::Dovetail | Form::Lap | Form::Corbel) && j.place != Place::Line { DVec3::Z * far * 0.9 } else { DVec3::ZERO };
            parts[k].solid = parts[k].solid.translated(away.normalize() * far + lift);
        }
        let members = usize::from(j.members);
        let mut k = 0;
        parts.retain(|p| {
            k += 1;
            k <= members || p.class != PART || p.material.as_deref() == Some("rubber")
        });
    }
    // what is cast in a recess is left out: its bars show
    if matches!(j.form, Form::Hammer | Form::Slot | Form::Infill | Form::SeamBar | Form::Ducts | Form::WallSeam) {
        let members = usize::from(j.members);
        // (a wall over its starter bars is lifted off them)
        if j.form == Form::Ducts {
            parts[1].solid = parts[1].solid.translated(DVec3::Z * (j.get(P::Length) + 0.1));
        }
        // (and what is beside a joint is moved off the bars in it)
        if matches!(j.form, Form::SeamBar | Form::WallSeam) {
            parts[1].solid = parts[1].solid.translated(DVec3::X * 0.4);
        }
        let mut k = 0;
        parts.retain(|p| {
            k += 1;
            k <= members || p.class != precast::PART || p.material.as_deref() == Some("rubber")
        });
    }
    // twice as fine, brought down at the end
    let n = 2 * size;
    let out = DVec3::new(0.62, -0.74, if j.place == Place::Base || j.place == Place::Top { 0.35 } else { 0.5 }).normalize();
    let right = DVec3::Z.cross(out).normalize();
    let up = out.cross(right);
    // framed on the parts that are not members (or, where there are none, on the joint itself)
    let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for p in parts.iter().skip(usize::from(j.members)) {
        let (a, b) = p.solid.bounds();
        for k in 0..8 {
            let c = DVec3::new(if k & 1 == 0 { a.x } else { b.x }, if k & 2 == 0 { a.y } else { b.y }, if k & 4 == 0 { a.z } else { b.z });
            let q = DVec2::new(c.dot(right), c.dot(up));
            lo = lo.min(q);
            hi = hi.max(q);
        }
    }
    if !lo.is_finite() || (hi - lo).max_element() < 0.2 {
        let mid = if lo.is_finite() { (lo + hi) / 2.0 } else { DVec2::ZERO };
        (lo, hi) = (mid - 0.2, mid + 0.2);
    }
    if matches!(j.form, Form::Dovetail | Form::Tenon | Form::Step | Form::Lap | Form::Corbel | Form::Insert) {
        // the ends themselves are the joint
        let most = if j.of == Material::Precast { 0.55 } else { 0.24 };
        (lo, hi) = (lo.min(DVec2::splat(-most)), hi.max(DVec2::splat(most)));
    }
    let (mid, scale) = ((lo + hi) / 2.0, n as f64 / ((hi - lo).max_element() * 1.7));
    let mut depth = vec![f64::NEG_INFINITY; n * n];
    // which part, and which way its face looks: where either changes there is an edge
    let mut seen: Vec<(u32, DVec3)> = vec![(0, DVec3::ZERO); n * n];
    let mut colour = vec![[0u8; 3]; n * n];
    let light = (out * 0.6 + up * 0.7 + right * -0.35).normalize();
    for (id, part) in parts.iter().enumerate() {
        let member = id < usize::from(j.members);
        let base: [f64; 3] = match (part.class, part.material.as_deref().unwrap_or("")) {
            ("IfcFastener", _) => [214.0, 96.0, 40.0],
            (BOLT, "hardwood") => [120.0, 78.0, 44.0],
            (BOLT, _) => [70.0, 74.0, 84.0],
            (_, "timber") => [222.0, 184.0, 134.0],
            (_, "hardwood") => [150.0, 100.0, 60.0],
            (_, "concrete") => [196.0, 197.0, 194.0],
            (_, crate::precast::IN_SITU) => [138.0, 148.0, 156.0],
            (_, "grout") => [170.0, 166.0, 156.0],
            (_, "rubber") => [60.0, 60.0, 64.0],
            (_, "aluminium") => [168.0, 190.0, 206.0],
            _ if member => [186.0, 196.0, 208.0],
            _ => [92.0, 132.0, 184.0],
        };
        let mesh = crate::mesh::Mesh::of(&part.solid)?;
        for t in mesh.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| mesh.positions[t[k] as usize])) {
            let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            if normal.dot(out) <= 0.0 {
                continue;
            }
            let p = t.map(|c| DVec2::new((c.dot(right) - mid.x) * scale + n as f64 / 2.0, n as f64 / 2.0 - (c.dot(up) - mid.y) * scale));
            let z = t.map(|c| c.dot(out));
            let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
            if area.abs() < 1e-9 {
                continue;
            }
            let shade = 0.55 + 0.45 * normal.dot(light).max(0.0);
            let rgb = base.map(|c| (c * shade).round().clamp(0.0, 255.0) as u8);
            let (a, b) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            let clampi = |v: f64| v.clamp(0.0, n as f64) as usize;
            for y in clampi(a.y)..clampi(b.y.ceil()) {
                for x in clampi(a.x)..clampi(b.x.ceil()) {
                    let q = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                    let w1 = (q - p[0]).perp_dot(p[2] - p[0]) / area;
                    let w2 = (p[1] - p[0]).perp_dot(q - p[0]) / area;
                    if w1 < 0.0 || w2 < 0.0 || w1 + w2 > 1.0 {
                        continue;
                    }
                    let deep = z[0] + w1 * (z[1] - z[0]) + w2 * (z[2] - z[0]);
                    let i = y * n + x;
                    if deep > depth[i] {
                        depth[i] = deep;
                        seen[i] = (id as u32 + 1, normal);
                        colour[i] = rgb;
                    }
                }
            }
        }
    }
    let mut image = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut cover) = ([0u32; 3], 0u32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = (2 * y + dy) * n + 2 * x + dx;
                let edge = [(1usize, 0usize), (0, 1)].iter().any(|(ax, ay)| {
                    let (bx, by) = (2 * x + dx + ax, 2 * y + dy + ay);
                    bx < n && by < n && (seen[by * n + bx].0 != seen[i].0 || seen[by * n + bx].1.dot(seen[i].1) < 0.8 && seen[i].0 != 0)
                });
                if seen[i].0 != 0 || edge {
                    cover += 1;
                    let c = if edge { [40, 44, 52] } else { colour[i] };
                    (0..3).for_each(|k| sum[k] += u32::from(c[k]));
                }
            }
            let c = sum.map(|v| v.checked_div(cover).unwrap_or(0) as u8);
            image.extend([c[0], c[1], c[2], (cover * 255 / 4) as u8]);
        }
    }
    Ok(image)
}

/// How much of `a` and `b` is in both (m³): what a test looks for between parts that should
/// only touch.
#[cfg(test)]
fn shared(a: &Solid, b: &Solid) -> f64 {
    crate::boolean(a, b, crate::BooleanOp::Intersection).map_or(0.0, |s| s.volume())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cage_of_a_beam_cut_off_at_the_side_of_another_ends_before_the_cut() {
        let beam = |a: DVec3, b: DVec3| crate::Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.4, height: 0.5 }, roll: 0.0, role: Default::default() });
        // square to the side of the other, and askew to it; cut off at its end, and at its start
        for (away, turned) in [(DVec3::new(4.0, 0.0, 0.0), false), (DVec3::new(4.0, 2.0, 0.0), false), (DVec3::new(4.0, 2.0, 0.0), true)] {
            let mut m = crate::Model::default();
            let through = m.add(crate::Element::in_project(&m.grid.clone(), "Through", None, beam(DVec3::new(0.0, -3.0, 0.0), DVec3::new(0.0, 3.0, 0.0)))).unwrap();
            let (a, b) = if turned { (DVec3::ZERO, away) } else { (away, DVec3::ZERO) };
            let mut e = crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(a, b));
            e.reinforcement = Some(crate::reinforcement::Reinforcement { spacing: 0.1, ..Default::default() });
            let id = m.add(e).unwrap();
            assert!(m.tongues(id).is_empty());
            m.add(crate::Element::in_project(&m.grid.clone(), "Butt", None, crate::Shape::Connection(crate::ConnectionDef::new(crate::ConnectionKind::Butt, through, id)))).unwrap();
            let tongues = m.tongues(id);
            assert!(tongues.len() == 1 && !tongues[0].is_left(), "{tongues:?}");
            let parts = m.evaluate(id).unwrap();
            let bars: Vec<&crate::Part> = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).collect();
            assert!(bars.len() > 30, "{}", bars.len());
            for bar in &bars {
                let steel = bar.solid.volume();
                assert!((steel - shared(&bar.solid, &parts[0].solid)).abs() < 1e-3 * steel, "{away} {turned}: {:?} sticks out", bar.solid.bounds());
            }
            // and it is listed as it is made
            let e = m.get(id).unwrap();
            let crate::Shape::Linear(l) = &e.shape else { panic!() };
            let rows = e.reinforcement.as_ref().unwrap().rows_cut(&l.profile.profile().unwrap(), away.length(), &e.extras, &tongues).unwrap();
            assert_eq!(rows.iter().map(|r| r.count as usize).sum::<usize>(), bars.len(), "{rows:?}");
        }
    }

    #[test]
    fn an_end_with_several_connections_is_cut_by_the_one_that_leaves_it_shortest() {
        let line = |a: DVec3, b: DVec3, width: f64| crate::Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width, height: 0.5 }, roll: 0.0, role: Default::default() });
        let mut m = crate::Model::default();
        let grid = m.grid;
        let add = |m: &mut crate::Model, shape| m.add(crate::Element::in_project(&grid, "Member", None, shape)).unwrap();
        let through = add(&mut m, line(DVec3::ZERO, DVec3::new(0.0, 6.0, 0.0), 0.6));
        let other = add(&mut m, line(DVec3::new(-6.0, -1.0, 0.0), DVec3::ZERO, 0.4));
        let id = add(&mut m, line(DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0), 0.4));
        let mut e = m.get(id).unwrap().clone();
        e.reinforcement = Some(Default::default());
        m.edit_connected(vec![e], &[]).unwrap();
        // cut at the side of the beam square to it, and joined with the one it runs on in, whichever
        // of the two is made first: concrete and cage both end at the side of the beam
        let kinds = [(crate::ConnectionKind::Butt, through), (crate::ConnectionKind::Mitre, other)];
        for order in [[0, 1], [1, 0]] {
            let mut m = m.clone();
            for (kind, with) in order.map(|i| kinds[i]) {
                add(&mut m, crate::Shape::Connection(crate::ConnectionDef::new(kind, with, id)));
            }
            let parts = m.evaluate(id).unwrap();
            let concrete = parts[0].solid.bounds().0.x;
            let cage = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).map(|p| p.solid.bounds().0.x).fold(f64::INFINITY, f64::min);
            assert!((concrete - 0.3).abs() < 1e-6 && cage > concrete && cage - concrete < 0.05, "{order:?} {concrete} {cage}");
            assert!(shared(&parts[0].solid, &m.evaluate(through).unwrap()[0].solid) < 1e-6);
        }
    }

    #[test]
    fn precast_beams_rest_on_each_others_end_and_may_turn_a_little() {
        let seat = bim_library::joint::entry("precast.lap.beams").unwrap().joint.with(P::Height, 0.413).with(P::Anchor, 0.55).with(P::Gauge, 0.2);
        let ring = ProfileDef::Catalogue { designation: "ring".into(), shape: bim_library::ProfileShape::Ledge { h: 1.03, b: 0.5, web: 0.25, left: 0.1, left_seat: 0.413, right_seat: 0.68, nib: 0.07, nib_h: 0.15 } };
        let mut m = crate::Model::default();
        // two beams of a bent front: they turn 3 degrees
        let turn = 3f64.to_radians();
        let beam = |a: DVec3, b: DVec3| crate::Shape::Linear(LinearDef { start: a, end: b, profile: ring.clone(), roll: 0.0, role: Default::default() });
        let at = DVec3::new(5.0, 5.0, 0.5);
        let ids = [(at - DVec3::X * 3.0, at), (at, at + DVec3::new(turn.cos(), turn.sin(), 0.0) * 3.0)].map(|(a, b)| m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(a, b))).unwrap());
        let whole: Vec<f64> = ids.iter().map(|id| m.evaluate(*id).unwrap()[0].solid.volume()).collect();
        let (joint, _) = m.connect_with(&ids, &seat, "Seat").unwrap();
        let parts = m.evaluate(joint).unwrap();
        let bars: Vec<_> = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).map(|p| p.solid.bounds()).collect();
        assert_eq!(bars.len(), 2);
        // 200 apart over the seat: one goes up in the web, the other ends under the top of the ledge
        let mut tops: Vec<f64> = bars.iter().map(|(_, hi)| hi.z + 0.015).collect();
        tops.sort_by(f64::total_cmp);
        assert!((bars[0].0.y - bars[1].0.y).abs() > 0.19 && (tops[0] - 0.67).abs() < 0.01 && (tops[1] - 0.698).abs() < 0.01, "{bars:?}");
        let after: Vec<Solid> = ids.iter().map(|id| m.evaluate(*id).unwrap().remove(0).solid).collect();
        // the first reaches 110 past the meeting point under the seat, the second as far back over it
        assert!((after[0].bounds().1.x - 5.11).abs() < 0.01 && (after[1].bounds().0.x - 4.89).abs() < 0.01, "{:?} {:?}", after[0].bounds(), after[1].bounds());
        assert!(after.iter().zip(&whole).all(|(s, v)| (s.volume() - v).abs() < 0.05), "{whole:?}");
        // they do not run into each other
        assert_eq!(crate::boolean(&after[0], &after[1], crate::BooleanOp::Intersection).err(), Some(Refusal::Empty));
        // their reinforcement stays in what is left of their ends, and is listed as it is made
        // (without starter bars, whose ducts cross those of a full cage)
        let mut caged = m.clone();
        caged.remove(joint);
        caged.connect_with(&ids, &seat.with(P::Bolt, 0.0), "Seat").unwrap();
        for id in ids {
            let mut e = caged.get(id).unwrap().clone();
            e.reinforcement = Some(crate::reinforcement::Reinforcement { spacing: 0.1, ..Default::default() });
            caged.edit_connected(vec![e], &[]).unwrap();
            let tongues = caged.tongues(id);
            assert_eq!(tongues.len(), 1, "{tongues:?}");
            // on the beam's line half the seat and the joint from where they meet, though the cut
            // is askew to a beam that turns
            let deep = if tongues[0].from + tongues[0].to < 3.0 { tongues[0].cut } else { 3.0 - tongues[0].cut };
            assert!((deep - 0.13).abs() < 2e-3, "{tongues:?}");
            let e = caged.get(id).unwrap();
            let parts = caged.evaluate(id).unwrap();
            let bars: Vec<&crate::Part> = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).collect();
            assert!(bars.len() > 90, "{}", bars.len());
            for bar in &bars {
                let steel = bar.solid.volume();
                let within = crate::boolean(&bar.solid, &parts[0].solid, crate::BooleanOp::Intersection).map_or(0.0, |s| s.volume());
                assert!((steel - within).abs() < 1e-3 * steel, "{:?} sticks out of {id:?}", bar.solid.bounds());
            }
            let crate::Shape::Linear(l) = &e.shape else { panic!() };
            let rows = e.reinforcement.unwrap().rows_cut(&l.profile.profile().unwrap(), 3.0, &e.extras, &tongues).unwrap();
            assert_eq!(rows.iter().map(|r| r.count as usize).sum::<usize>(), bars.len(), "{rows:?}");
        }
        let ends = |id: crate::ElementId, up: bool| caged.evaluate(id).unwrap().iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).map(|p| p.solid.bounds()).filter(|(lo, hi)| hi.x - lo.x > 1.0 && (lo.z > 0.4) == up).map(|(_, hi)| hi.x).fold(0.0, f64::max);
        assert!((ends(ids[0], false) - 5.08).abs() < 0.01 && (ends(ids[0], true) - 4.84).abs() < 0.02, "on into the tongue below, short of the cut above");
        // the other way round the second carries the first
        let flipped = seat.with(P::Flip, 1.0);
        let mut m = m.clone();
        m.remove(joint);
        m.connect_with(&ids, &flipped, "Seat").unwrap();
        assert!(m.evaluate(ids[0]).unwrap()[0].solid.bounds().1.x > 5.10);
        // a whole row at once, in whatever order it was picked: each beam carries the next
        let ahead = at + DVec3::new(turn.cos(), turn.sin(), 0.0) * 3.0;
        let third = m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(ahead, ahead + DVec3::new((2.0 * turn).cos(), (2.0 * turn).sin(), 0.0) * 3.0))).unwrap();
        let mut groups = m.connector_groups(&[third, ids[0], ids[1]], &seat);
        groups.sort();
        assert_eq!(groups, vec![vec![ids[0], ids[1]], vec![ids[1], third]]);
        // at a bend of 14 degrees they still rest on each other and stay clear of each other
        let bend = 14f64.to_radians();
        let mut m = m.clone();
        let bent = [(at + DVec3::Y * 20.0 - DVec3::X * 3.0, at + DVec3::Y * 20.0), (at + DVec3::Y * 20.0, at + DVec3::Y * 20.0 + DVec3::new(bend.cos(), bend.sin(), 0.0) * 3.0)].map(|(a, b)| m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(a, b))).unwrap());
        m.connect_with(&bent, &seat.with(P::Gauge, 0.15), "Seat").unwrap();
        let after: Vec<Solid> = bent.iter().map(|id| m.evaluate(*id).unwrap().remove(0).solid).collect();
        assert_eq!(crate::boolean(&after[0], &after[1], crate::BooleanOp::Intersection).err(), Some(Refusal::Empty));
        // beams at a corner are refused
        let away = m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(at, at + DVec3::Y * 3.0))).unwrap();
        assert!(m.connect_with(&[ids[0], away], &seat, "Seat").is_err());
    }
    use bim_library::joint::catalogue;

    /// `check` of every connector of the catalogue, over four threads; what is wrong, by key.
    fn each(check: impl Fn(&Joint) -> Result<(), String> + Sync) -> Vec<String> {
        let all = catalogue();
        std::thread::scope(|scope| {
            let check = &check;
            let work: Vec<_> = (0..4).map(|t| scope.spawn(move || all.iter().skip(t).step_by(4).filter_map(|e| check(&e.joint).err().map(|why| format!("{}: {why}", e.key))).collect::<Vec<_>>())).collect();
            work.into_iter().flat_map(|w| w.join().unwrap()).collect()
        })
    }

    #[test]
    fn a_ribbed_end_plate_has_a_rib_on_every_flange_it_stands_out_past_clear_of_its_bolts() {
        let plates = |parts: &[PartSolid]| parts.iter().filter(|p| p.class == PLATE).cloned().collect::<Vec<_>>();
        // what a connector has more than it has without ribs: a rib is thin across the web
        let ribs = |j: &Joint, members: &[Member]| {
            let all = plates(&cuts(j, members).unwrap().parts);
            let plain = plates(&cuts(&j.with(P::PlateRibs, 0.0), members).unwrap().parts).len();
            let bolts: Vec<Solid> = cuts(j, members).unwrap().parts.into_iter().filter(|p| p.class == BOLT).map(|p| p.solid).collect();
            let new: Vec<Solid> = all.into_iter().map(|p| p.solid).filter(|s| { let (lo, hi) = s.bounds(); hi.y - lo.y < 0.011 && hi.x - lo.x < 0.3 }).collect();
            assert!(new.iter().all(|r| bolts.iter().all(|b| shared(r, b) == 0.0)), "a rib through a bolt");
            assert_eq!(plates(&cuts(j, members).unwrap().parts).len() - plain, new.len());
            new
        };
        let steel = |from: [f64; 3], to: [f64; 3], profile: &str, roll: f64| Member::of(&LinearDef { start: from.into(), end: to.into(), profile: ProfileDef::steel(profile).unwrap(), roll, role: Default::default() }).unwrap();
        let column = steel([0.0, 0.0, -2.0], [0.0, 0.0, 2.0], "HEB 300", std::f64::consts::FRAC_PI_2);
        let beam = steel([0.0, 0.0, 0.0], [3.0, 0.0, 0.0], "IPE 400", 0.0);
        let entry = |key: &str| bim_library::joint::entry(key).unwrap().joint;
        let j = entry("steel.end-plate.rib");
        let one = ribs(&j, &[column.clone(), beam.clone()]);
        assert_eq!(one.len(), 1);
        // from the plate's face on the flange to its edge, 90 up and 155 along
        let (lo, hi) = one[0].bounds();
        assert!((lo.x - 0.17).abs() < 1e-6 && (hi.x - lo.x - 0.155).abs() < 1e-6 && (lo.z - 0.2).abs() < 1e-6 && (hi.z - 0.29).abs() < 1e-6, "{lo} {hi}");
        assert_eq!(ribs(&entry("steel.end-plate.ribs"), &[column.clone(), beam.clone()]).len(), 2);
        // its own length and thickness
        let own = ribs(&j.with(P::RibLength, 0.12).with(P::RibThickness, 0.01), &[column.clone(), beam.clone()]);
        let (lo, hi) = own[0].bounds();
        assert!((hi.x - lo.x - 0.12).abs() < 1e-6 && (hi.y - lo.y - 0.01).abs() < 1e-6);
        // a plate flush with the beam has no place for one, nor a bolt in the middle of the plate
        assert!(ribs(&j.with(P::Top, 0.0), &[column.clone(), beam]).is_empty());
        // on a rafter they follow its slope: against the plate and on the flange, not in either
        let rafter = steel([0.0, 0.0, 0.0], [3.0, 0.0, 0.6], "IPE 400", 0.0);
        let made = cuts(&entry("steel.end-plate.ribs"), &[column.clone(), rafter.clone()]).unwrap();
        let on = ribs(&entry("steel.end-plate.ribs"), &[column, rafter.clone()]);
        assert_eq!(on.len(), 2);
        let end = made.trims.iter().find(|t| t.0 == 1).unwrap();
        let body = crate::join::finish(&rafter, (end.1 == MemberEnd::Start).then_some(end.2), (end.1 == MemberEnd::End).then_some(end.2), &[], &[]).unwrap();
        for rib in &on {
            assert!(shared(rib, &body) < 1e-7, "a rib in the rafter");
            assert!(made.parts.iter().filter(|p| p.class == PLATE && p.solid.volume() > 2e-3).all(|p| shared(rib, &p.solid) < 1e-7), "a rib in the plate");
            assert!(shared(&rib.translated(-DVec3::X * 0.002), made.parts.iter().filter(|p| p.class == PLATE).map(|p| &p.solid).max_by(|a, b| a.volume().total_cmp(&b.volume())).unwrap()) > 0.0, "a rib off the plate");
        }
    }

    #[test]
    fn a_connector_has_real_bolts_of_its_class_and_length_which_may_be_turned_round() {
        let entry = |key: &str| bim_library::joint::entry(key).unwrap().joint;
        let made = |j: &Joint| cuts(j, &example(j).iter().map(Member::of).collect::<Result<Vec<_>, _>>().unwrap()).unwrap();
        let names = |j: &Joint| made(j).bolts.iter().map(|b| format!("{} {}", b.name(), b.grade.name())).collect::<Vec<_>>();
        let j = entry("steel.end-plate.flush");
        // through a flange of 12 and a plate of 15: 27 + 6 of washers + a nut of 18 + a thread
        assert_eq!(names(&j), ["M20 × 55 8.8"; 4]);
        assert_eq!(names(&j.with(P::BoltGrade, Grade::Hv.code())), ["M20 × 55 10.9 HV"; 4]);
        assert_eq!(names(&j.typed(P::Bolt, 16.0).unwrap().with(P::Washers, 1.0)), ["M16 × 50 8.8"; 4]);
        // its head on the plate, or in the column
        let heads = |j: &Joint| {
            let r = made(j);
            let bolt = r.parts.iter().find(|p| p.class == BOLT).unwrap().solid.bounds();
            (bolt.0.x, bolt.1.x)
        };
        let (a, b) = (heads(&j), heads(&j.with(P::BoltTurn, 1.0)));
        // (a head of 12.5 against a nut of 18 with the end of the thread)
        assert!(a.1 < b.1 - 0.004 && a.0 < b.0 - 0.004 && ((a.1 - a.0) - (b.1 - b.0)).abs() < 1e-9, "{a:?} {b:?}");
        // two beams on both sides of a web share their bolts: a plate on each side
        let two = entry("steel.three.web-end-plate");
        let r = made(&two);
        assert_eq!((r.bolts.len(), r.parts.iter().filter(|p| p.class == BOLT).count()), (4, 4));
        let plate = two.get(P::Thickness);
        assert!(r.bolts.iter().all(|b| b.length > 2.0 * plate + 0.0075 + 0.018), "{:?}", r.bolts[0]);
        // the angles of a cleat are drilled: their body is less than the angle
        let cleats = entry("steel.cleats.double");
        let (t, leg) = (cleats.get(P::Thickness), cleats.get(P::Leg));
        let r = made(&cleats);
        let angle = r.parts.iter().find(|p| p.class == PLATE).unwrap();
        let (lo, hi) = angle.solid.bounds();
        let hole = Profile::new(disc(cleats.get(P::Hole) / 2.0), Vec::new()).unwrap().area();
        let whole = (2.0 * leg - t) * t * (hi.z - lo.z);
        assert!((whole - angle.solid.volume() - 2.0 * cleats.get(P::Rows) * hole * t).abs() < 1e-9, "{} of {whole}", angle.solid.volume());
    }

    #[test]
    fn a_hole_can_be_drilled_in_every_steel_profile() {
        let bad: Vec<String> = bim_library::profile::steel_profiles()
            .iter()
            .filter(|p| matches!(p.shape, bim_library::ProfileShape::I { .. } | bim_library::ProfileShape::U { .. }))
            .filter(|p| {
                let m = Member::of(&LinearDef { start: DVec3::ZERO, end: DVec3::X, profile: ProfileDef::steel(&p.designation).unwrap(), roll: 0.0, role: Default::default() }).unwrap();
                let axes = Axes::new(DVec3::new(0.5, -0.5, 0.0), DVec3::X, DVec3::Y).unwrap();
                let hole = Solid::extrude(&Profile::new(disc(0.009), Vec::new()).unwrap(), &axes, 1.0).unwrap();
                crate::join::finish(&m, None, None, &[], &[hole]).is_err()
            })
            .map(|p| p.designation.clone())
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn every_connector_of_the_catalogue_is_made_whole_and_its_plates_touch_and_do_not_clash() {
        let wrong = each(|j| {
            let j = &*precast::between(j);
            let parts = preview(j).map_err(|why| format!("{why:?}"))?;
            for p in &parts {
                let (lo, hi) = p.solid.bounds();
                if p.solid.volume() <= 0.0 || (hi - lo).max_element() > 3.0 {
                    return Err(format!("a {} of {} m³, {lo} {hi}", p.class, p.solid.volume()));
                }
            }
            let (members, rest) = parts.split_at(usize::from(j.members));
            // a head, a washer or a nut stands free of the steel round it, and is held by some
            // (an anchor stands in its foundation)
            if j.of == Material::Steel && j.form != Form::Foot {
                let bolts: Vec<&PartSolid> = rest.iter().filter(|p| p.class == BOLT).collect();
                for (i, bolt) in bolts.iter().enumerate() {
                    let (lo, hi) = bolt.solid.bounds();
                    for other in parts.iter().filter(|o| !std::ptr::eq(*o, *bolt) && !matches!(o.material.as_deref(), Some("concrete" | "grout" | crate::precast::IN_SITU))).filter(|o| o.class != BOLT || !bolts[..i].iter().any(|b| std::ptr::eq(*b, *o))) {
                        let (a, b) = other.solid.bounds();
                        if (a - hi).max(lo - b).max_element() > -1e-6 {
                            continue;
                        }
                        let both = shared(&bolt.solid, &other.solid);
                        if both > 2e-8 {
                            return Err(format!("a bolt at {lo} {hi} with {:.0} mm³ in a {} {:?}", both * 1e9, other.class, other.solid.bounds()));
                        }
                    }
                }
            }
            for (i, a) in members.iter().enumerate() {
                for b in &members[..i] {
                    let both = shared(&a.solid, &b.solid);
                    if both > 4e-6 {
                        return Err(format!("two members with {:.1} cm³ in each other", both * 1e6));
                    }
                }
            }
            for plate in rest.iter().filter(|p| p.class == PLATE) {
                let (lo, hi) = plate.solid.bounds();
                // it lies against a member or another plate
                let near = |other: &PartSolid| {
                    let (a, b) = other.solid.bounds();
                    (a - hi).max(lo - b).max_element() < 0.002
                };
                if !parts.iter().any(|o| !std::ptr::eq(o, plate) && o.class != BOLT && near(o)) {
                    return Err(format!("a plate that hangs free at {lo} {hi}"));
                }
                // and takes up no room a member has
                for m in members.iter().filter(|m| near(m)) {
                    let both = shared(&plate.solid, &m.solid);
                    if both > 4e-6 {
                        return Err(format!("a plate at {lo} {hi} with {:.1} cm³ in a member", both * 1e6));
                    }
                }
            }
            Ok(())
        });
        assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), catalogue().len(), wrong.join("\n"));
    }
}
