//! Grid lines: the lines a project is set out on, straight or curved to an arc. A grid line is a
//! datum, not an element: it has a name and two ends in plan (project coordinates, metres) and no
//! body.
//!
//! A new grid line names itself. A line that runs more north-south than east-west is numbered
//! (1, 2, 3 …); any other is lettered (A, B … Z, then A2, B2 …). The name is the one after the
//! last of its kind in use, so a name given away is not given again while a later one stands.

use crate::model::Model;
use crate::{Refusal, LINEAR_TOLERANCE};
use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// How far a point may lie off a line and still be on it (metres).
const ON: f64 = 1e-6;
/// How far the straight pieces an arc is drawn in may leave it (metres).
const FLAT: f64 = 1e-3;

/// The way a grid line runs in plan: straight from `start` to `end`, or along the arc whose middle
/// lies `rise` to the left of the middle of that straight line (to the right when it is negative).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Course {
    pub start: DVec2,
    pub end: DVec2,
    pub rise: f64,
}

impl Course {
    pub fn straight(start: DVec2, end: DVec2) -> Course {
        Course { start, end, rise: 0.0 }
    }

    /// The arc from `start` to `end` through `via`; straight when `via` lies between them. `None`
    /// when it lies on their line outside them: no arc goes that way.
    pub fn through(start: DVec2, via: DVec2, end: DVec2) -> Option<Course> {
        let chord = end - start;
        let half = chord.length() / 2.0;
        let (p, q) = (start - via, end - via);
        if half <= ON || p.length() <= ON || q.length() <= ON {
            return None;
        }
        // the angle the chord is seen under from the point says how much the arc turns
        let seen = p.perp_dot(q).abs().atan2(p.dot(q));
        if seen < 1e-9 {
            return None;
        }
        let side = chord.perp_dot(via - start).signum();
        let rise = half * ((std::f64::consts::PI - seen) / 2.0).tan() * side;
        Some(Course { start, end, rise: if rise.abs() < ON { 0.0 } else { rise } })
    }

    /// The centre of the arc and how far it turns about it (radians, anticlockwise); `None` for a
    /// straight one.
    fn arc(&self) -> Option<(DVec2, f64)> {
        let chord = self.end - self.start;
        let half = chord.length() / 2.0;
        if !self.rise.is_finite() || self.rise.abs() < ON || half < 1e-9 {
            return None;
        }
        let left = chord.perp() / (2.0 * half);
        let radius = (half * half + self.rise * self.rise) / (2.0 * self.rise);
        Some(((self.start + self.end) / 2.0 + left * (self.rise - radius), -4.0 * (self.rise / half).atan()))
    }

    pub fn is_curved(&self) -> bool {
        self.arc().is_some()
    }

    /// The centre and the radius of the arc; `None` for a straight line.
    pub fn circle(&self) -> Option<(DVec2, f64)> {
        self.arc().map(|(c, _)| (c, c.distance(self.start)))
    }

    /// Its length along itself.
    pub fn length(&self) -> f64 {
        self.arc().map_or(self.start.distance(self.end), |(c, sweep)| c.distance(self.start) * sweep.abs())
    }

    /// The point at part `t` of its length (0: its start, 1: its end; beyond them it runs on).
    pub fn at(&self, t: f64) -> DVec2 {
        match self.arc() {
            Some((c, sweep)) => c + DVec2::from_angle(sweep * t).rotate(self.start - c),
            None => self.start + (self.end - self.start) * t,
        }
    }

    /// The way it runs at part `t` of its length: a unit vector.
    pub fn way(&self, t: f64) -> DVec2 {
        match self.arc() {
            Some((c, sweep)) => ((self.at(t) - c).perp() * sweep.signum()).normalize_or_zero(),
            None => (self.end - self.start).normalize_or_zero(),
        }
    }

    /// The piece of it from part `from` to part `to` of its length; both may lie beyond its ends.
    pub fn part(&self, from: f64, to: f64) -> Course {
        let (start, end) = (self.at(from), self.at(to));
        let rise = self.arc().map_or(0.0, |(c, sweep)| {
            let turn = (sweep.abs() * (to - from)).clamp(0.0, TAU - 0.01);
            c.distance(self.start) * (1.0 - (turn / 2.0).cos()) * self.rise.signum()
        });
        Course { start, end, rise }
    }

    /// It with `before` metres more before its start and `after` metres more past its end, along
    /// itself (less where they are negative).
    pub fn longer(&self, before: f64, after: f64) -> Course {
        let length = self.length();
        if length < 1e-9 { *self } else { self.part(-before / length, 1.0 + after / length) }
    }

    /// The line `by` metres to its left (to its right when negative), as long in angle: beside an
    /// arc runs the arc about the same centre. `None` where that arc would have no radius left.
    pub fn beside(&self, by: f64) -> Option<Course> {
        let Some((c, _)) = self.arc() else {
            let by = (self.end - self.start).try_normalize()?.perp() * by;
            return Some(Course { start: self.start + by, end: self.end + by, rise: 0.0 });
        };
        let radius = c.distance(self.start);
        let scale = (radius + by * self.rise.signum()) / radius;
        (scale * radius > ON).then(|| Course { start: c + (self.start - c) * scale, end: c + (self.end - c) * scale, rise: self.rise * scale })
    }

    /// The part of its length (0 to 1) of its point nearest to `p`.
    pub fn nearest(&self, p: DVec2) -> f64 {
        let Some((c, sweep)) = self.arc() else {
            let along = self.end - self.start;
            return ((p - self.start).dot(along) / along.length_squared().max(1e-18)).clamp(0.0, 1.0);
        };
        let (from, to) = (self.start - c, p - c);
        let turned = (from.perp_dot(to).atan2(from.dot(to)) * sweep.signum()).rem_euclid(TAU);
        if turned <= sweep.abs() {
            turned / sweep.abs()
        } else if turned - sweep.abs() < TAU - turned {
            1.0
        } else {
            0.0
        }
    }

    /// The longest run of it whose points are `inside` (told the part of its length and the point):
    /// from part to part of its length. `None` where none is.
    pub fn within(&self, inside: impl Fn(f64, DVec2) -> bool) -> Option<(f64, f64)> {
        let holds = |t: f64| inside(t, self.at(t));
        // where between a part that is inside and one that is not the edge lies
        let edge = |mut on: f64, mut off: f64| {
            for _ in 0..40 {
                let middle = (on + off) / 2.0;
                if holds(middle) { on = middle } else { off = middle }
            }
            on
        };
        let pieces = 4 * (self.points().len() - 1).max(16);
        let part = |k: usize| k as f64 / pieces as f64;
        let on: Vec<bool> = (0..=pieces).map(|k| holds(part(k))).collect();
        let mut best: Option<(f64, f64)> = None;
        let mut k = 0;
        while k <= pieces {
            if !on[k] {
                k += 1;
                continue;
            }
            let first = k;
            while k < pieces && on[k + 1] {
                k += 1;
            }
            let run = (if first == 0 { 0.0 } else { edge(part(first), part(first - 1)) }, if k == pieces { 1.0 } else { edge(part(k), part(k + 1)) });
            if best.is_none_or(|b| run.1 - run.0 > b.1 - b.0) {
                best = Some(run);
            }
            k += 1;
        }
        best.filter(|(from, to)| to > from)
    }

    /// Whether `p` lies on it.
    fn holds(&self, p: DVec2) -> bool {
        self.at(self.nearest(p)).distance(p) <= ON
    }

    /// The points it is drawn through: its two ends when it is straight, else so many on the arc
    /// that the straight pieces between them stay within a millimetre of it.
    pub fn points(&self) -> Vec<DVec2> {
        let Some((c, sweep)) = self.arc() else { return vec![self.start, self.end] };
        let step = 2.0 * (1.0 - (FLAT / c.distance(self.start)).min(0.5)).acos();
        let pieces = ((sweep.abs() / step).ceil() as usize).clamp(4, 720);
        (0..=pieces).map(|k| if k == 0 { self.start } else if k == pieces { self.end } else { self.at(k as f64 / pieces as f64) }).collect()
    }

    /// Where it meets `other`, within the length of both.
    pub fn crossings(&self, other: &Course) -> Vec<DVec2> {
        let met = match (self.circle(), other.circle()) {
            (None, None) => {
                let (r, s) = (self.end - self.start, other.end - other.start);
                let denom = r.perp_dot(s);
                if denom.abs() < 1e-12 * r.length() * s.length() {
                    return Vec::new();
                }
                vec![self.start + r * ((other.start - self.start).perp_dot(s) / denom)]
            }
            (Some(circle), None) => on_line(circle, other),
            (None, Some(circle)) => on_line(circle, self),
            (Some((c, r)), Some((d, q))) => {
                let apart = c.distance(d);
                if apart < ON {
                    return Vec::new();
                }
                let along = (apart * apart + r * r - q * q) / (2.0 * apart);
                let off = r * r - along * along;
                let u = (d - c) / apart;
                if off < 0.0 { Vec::new() } else { vec![c + u * along + u.perp() * off.sqrt(), c + u * along - u.perp() * off.sqrt()] }
            }
        };
        let mut out: Vec<DVec2> = Vec::new();
        for p in met {
            if self.holds(p) && other.holds(p) && !out.iter().any(|o| o.distance(p) <= ON) {
                out.push(p);
            }
        }
        out
    }
}

/// Where the line `line` runs along meets a circle (its centre and radius).
fn on_line((c, r): (DVec2, f64), line: &Course) -> Vec<DVec2> {
    let Some(u) = (line.end - line.start).try_normalize() else { return Vec::new() };
    let foot = line.start + u * (c - line.start).dot(u);
    let off = r * r - foot.distance_squared(c);
    if off < 0.0 { Vec::new() } else { vec![foot - u * off.sqrt(), foot + u * off.sqrt()] }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn has_both(v: &[bool; 2]) -> bool {
    *v == [false; 2]
}

/// A grid line: its name and its ends in plan, in project coordinates.
///
/// A locked (pinned) grid line keeps its name and its ends, and cannot be removed, until it is
/// unlocked: a grid line is what a project is set out on, and moving one by a slip of the hand
/// moves what hangs on it. Files from before the lock have none locked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridDef {
    pub name: String,
    pub start: DVec2,
    pub end: DVec2,
    /// Endpoint elevations relative to the lowest storey. The plan stays two-dimensional.
    #[serde(default)]
    pub z_offsets: [f64; 2],
    #[serde(default)]
    pub locked: bool,
    /// How far the middle of a curved one lies to the left of the straight line between its ends
    /// (see [`Course`]); 0 for a straight one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rise: f64,
    /// The ends (its start, its end) that show no bubble.
    #[serde(default, skip_serializing_if = "has_both")]
    pub bare: [bool; 2],
}

impl GridDef {
    /// Whether it runs more north-south than east-west: such lines are numbered.
    pub fn numbered(start: DVec2, end: DVec2) -> bool {
        let d = end - start;
        d.y.abs() > d.x.abs()
    }

    /// The way it runs in plan.
    pub fn course(&self) -> Course {
        Course { start: self.start, end: self.end, rise: self.rise }
    }

    /// It along another way: its name, its lock and its bubbles stay.
    pub fn along(self, course: Course) -> GridDef {
        GridDef { start: course.start, end: course.end, rise: course.rise, ..self }
    }

    /// Where it crosses `other`, within the length of both (the first of two).
    pub fn crossing(&self, other: &GridDef) -> Option<DVec2> {
        self.course().crossings(&other.course()).first().copied()
    }

    /// Whether it can stand: it has a length, and all of it is somewhere.
    fn stands(&self) -> bool {
        (self.end - self.start).length() > LINEAR_TOLERANCE && self.start.is_finite() && self.end.is_finite() && self.rise.is_finite() && self.z_offsets.iter().all(|z| z.is_finite())
    }
}

/// The letters grid lines are named by: no I and no O, which read as 1 and 0 in a bubble.
const LETTERS: &[u8; 24] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";

/// The place of a lettered name in A, B … Z, A2, B2 …; `None` for any other name. (An I or an O
/// someone typed has the place of the letter before it.)
fn letter_index(name: &str) -> Option<u64> {
    let mut chars = name.chars();
    let letter = chars.next().filter(char::is_ascii_uppercase)?;
    let round = match chars.as_str() {
        "" => 1,
        digits => digits.parse::<u64>().ok().filter(|r| *r >= 2)?,
    };
    Some((round - 1) * 24 + LETTERS.iter().rposition(|l| char::from(*l) <= letter)? as u64)
}

/// The lettered name at place `index` of A, B … Z, A2, B2 …
fn letter_name(index: u64) -> String {
    let letter = char::from(LETTERS[(index % 24) as usize]);
    match index / 24 {
        0 => letter.to_string(),
        round => format!("{letter}{}", round + 1),
    }
}

impl Model {
    /// The grid lines, in the order they were made.
    pub fn grids(&self) -> &[GridDef] {
        &self.grids
    }

    /// The name a new grid line from `start` to `end` gets: the number after the highest in use
    /// for one that runs north-south, else the letter after the last in use.
    pub fn next_grid_name(&self, start: DVec2, end: DVec2) -> String {
        if GridDef::numbered(start, end) {
            let last = self.grids.iter().filter_map(|g| g.name.parse::<u64>().ok()).max().unwrap_or(0);
            return (last + 1).to_string();
        }
        let next = self.grids.iter().filter_map(|g| letter_index(&g.name)).max().map_or(0, |i| i + 1);
        letter_name(next)
    }

    /// Adds a grid line from `start` to `end` under the next name of its kind; returns its
    /// index. A line without length is refused.
    pub fn add_grid(&mut self, start: DVec2, end: DVec2) -> Result<usize, Refusal> {
        self.add_grid_along(Course::straight(start, end))
    }

    /// [`Model::add_grid`] along any course: a curved grid line too.
    pub fn add_grid_along(&mut self, course: Course) -> Result<usize, Refusal> {
        let name = self.next_grid_name(course.start, course.end);
        self.insert_grid(GridDef { name, start: course.start, end: course.end, z_offsets: [0.; 2], locked: false, rise: course.rise, bare: [false; 2] })
    }

    /// Adds grid line `grid` as it is (reading a file); returns its index. A line without length
    /// is refused.
    pub fn insert_grid(&mut self, grid: GridDef) -> Result<usize, Refusal> {
        if !grid.stands() {
            return Err(Refusal::ZeroLength);
        }
        self.grids.push(grid);
        Ok(self.grids.len() - 1)
    }

    /// Changes grid line `index`; a line without length, or an index out of range, is refused.
    /// A locked line keeps its name and ends: a change of them is refused (`Locked`); only the
    /// lock itself can change (see [`Model::lock_grid`]).
    pub fn set_grid(&mut self, index: usize, grid: GridDef) -> Result<(), Refusal> {
        if !grid.stands() {
            return Err(Refusal::ZeroLength);
        }
        let old = self.grids.get_mut(index).ok_or(Refusal::Missing)?;
        if old.locked && (old.name != grid.name || old.start != grid.start || old.end != grid.end || old.rise != grid.rise || old.z_offsets != grid.z_offsets) {
            return Err(Refusal::Locked);
        }
        *old = grid;
        Ok(())
    }

    /// Locks or unlocks grid line `index`.
    pub fn lock_grid(&mut self, index: usize, locked: bool) -> Result<(), Refusal> {
        self.grids.get_mut(index).ok_or(Refusal::Missing)?.locked = locked;
        Ok(())
    }

    /// Whether grid line `index` is locked; a missing one is not.
    pub fn grid_locked(&self, index: usize) -> bool {
        self.grids.get(index).is_some_and(|g| g.locked)
    }

    /// Removes grid line `index`; returns it. A locked line stays, and so does a missing one.
    pub fn remove_grid(&mut self, index: usize) -> Option<GridDef> {
        (index < self.grids.len() && !self.grids[index].locked).then(|| self.grids.remove(index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::TileGrid;

    fn p(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn a_new_grid_line_names_itself_by_the_way_it_runs() {
        let mut m = Model::new(TileGrid::default());
        // north-south: numbered; east-west and diagonal: lettered
        let names = |m: &Model| m.grids().iter().map(|g| g.name.clone()).collect::<Vec<_>>();
        m.add_grid(p(0.0, 0.0), p(0.0, 10.0)).unwrap();
        m.add_grid(p(5.0, 10.0), p(5.0, 0.0)).unwrap();
        m.add_grid(p(0.0, 0.0), p(10.0, 0.0)).unwrap();
        m.add_grid(p(0.0, 4.0), p(10.0, 4.0)).unwrap();
        m.add_grid(p(0.0, 0.0), p(10.0, 10.0)).unwrap();
        assert_eq!(names(&m), ["1", "2", "A", "B", "C"]);
        // a name given away is not given again while a later one stands
        m.remove_grid(0).unwrap();
        m.remove_grid(1).unwrap();
        m.add_grid(p(9.0, 0.0), p(9.0, 10.0)).unwrap();
        m.add_grid(p(0.0, 9.0), p(10.0, 9.0)).unwrap();
        assert_eq!(names(&m), ["2", "B", "C", "3", "D"]);
        // after Z comes A2
        m.insert_grid(GridDef { name: "Z".into(), start: p(0.0, 20.0), end: p(10.0, 20.0), z_offsets: [0.; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
        assert_eq!(m.next_grid_name(p(0.0, 0.0), p(1.0, 0.0)), "A2");
        // no I and no O: they read as 1 and 0
        assert_eq!((0..24).map(letter_name).collect::<String>(), "ABCDEFGHJKLMNPQRSTUVWXYZ");
        assert_eq!((letter_index("H"), letter_index("I"), letter_index("J"), letter_index("A2")), (Some(7), Some(7), Some(8), Some(24)));
        m.insert_grid(GridDef { name: "Z2".into(), start: p(0.0, 21.0), end: p(10.0, 21.0), z_offsets: [0.; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
        assert_eq!(m.next_grid_name(p(0.0, 0.0), p(1.0, 0.0)), "A3");
        // names of one's own do not count
        m.insert_grid(GridDef { name: "Gevel".into(), start: p(0.0, 22.0), end: p(10.0, 22.0), z_offsets: [0.; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
        assert_eq!(m.next_grid_name(p(0.0, 0.0), p(1.0, 0.0)), "A3");
    }

    #[test]
    fn a_grid_line_needs_a_length_and_crosses_others_within_both() {
        let mut m = Model::new(TileGrid::default());
        assert_eq!(m.add_grid(p(1.0, 1.0), p(1.0, 1.0)), Err(Refusal::ZeroLength));
        let one = m.add_grid(p(2.0, -1.0), p(2.0, 6.0)).unwrap();
        let a = m.add_grid(p(-1.0, 3.0), p(8.0, 3.0)).unwrap();
        let short = m.add_grid(p(4.0, 5.0), p(8.0, 5.0)).unwrap();
        let g = m.grids();
        assert_eq!(g[one].crossing(&g[a]), Some(p(2.0, 3.0)));
        assert_eq!(g[one].crossing(&g[short]), None, "it ends before the other");
        assert_eq!(g[a].crossing(&g[short]), None, "parallel");
        // moved, renamed, removed
        m.set_grid(one, GridDef { name: "X".into(), start: p(3.0, -1.0), end: p(3.0, 6.0), z_offsets: [0.; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
        assert_eq!(m.grids()[one].name, "X");
        assert_eq!(m.set_grid(9, GridDef { name: "Y".into(), start: p(0.0, 0.0), end: p(1.0, 0.0), z_offsets: [0.; 2], locked: false, rise: 0.0, bare: [false; 2] }), Err(Refusal::Missing));
        assert_eq!(m.remove_grid(one).map(|g| g.name), Some("X".into()));
        assert_eq!(m.grids().len(), 2);
    }

    #[test]
    fn a_curved_grid_line_runs_along_its_arc() {
        // half a circle of 5 m from (-5, 0) over (0, 5) to (5, 0)
        let half = Course { start: p(-5.0, 0.0), end: p(5.0, 0.0), rise: 5.0 };
        let near = |a: DVec2, b: DVec2| a.distance(b) < 1e-9;
        assert!(near(half.at(0.5), p(0.0, 5.0)) && near(half.at(0.0), half.start) && near(half.at(1.0), half.end));
        assert!((half.length() - 5.0 * std::f64::consts::PI).abs() < 1e-9);
        assert!(near(half.way(0.5), p(1.0, 0.0)) && near(half.way(0.0), p(0.0, 1.0)));
        assert!((half.nearest(p(0.0, 9.0)) - 0.5).abs() < 1e-9 && half.nearest(p(-6.0, -1.0)) == 0.0 && half.nearest(p(6.0, -1.0)) == 1.0);
        // the other way round it bulges to the right
        let back = Course { start: half.end, end: half.start, rise: -5.0 };
        assert!(near(back.at(0.5), p(0.0, 5.0)) && near(back.way(0.5), p(-1.0, 0.0)));
        // the point it goes through makes it, wherever on it that lies; one on the straight line none
        for t in [0.1, 0.5, 0.8] {
            assert!((Course::through(half.start, half.at(t), half.end).unwrap().rise - 5.0).abs() < 1e-9);
            assert!((Course::through(back.start, back.at(t), back.end).unwrap().rise + 5.0).abs() < 1e-9);
        }
        assert_eq!(Course::through(p(0.0, 0.0), p(3.0, 0.0), p(8.0, 0.0)).unwrap().rise, 0.0);
        assert!(Course::through(p(0.0, 0.0), p(9.0, 0.0), p(8.0, 0.0)).is_none());
        // a piece of it, and more of it, keep the circle
        let flat = Course { start: p(-10.0, 0.0), end: p(10.0, 0.0), rise: 1.0 };
        let (c, r) = flat.circle().unwrap();
        for other in [flat.part(0.2, 0.7), flat.longer(1.0, 2.0), flat.longer(-1.0, 0.0)] {
            let (d, q) = other.circle().unwrap();
            assert!(c.distance(d) < 1e-6 && (r - q).abs() < 1e-6, "{other:?}");
        }
        assert!((flat.longer(1.0, 2.0).length() - flat.length() - 3.0).abs() < 1e-9);
        // beside it runs the arc about the same centre
        let out = flat.beside(7.2).unwrap();
        assert!(out.circle().unwrap().0.distance(c) < 1e-6 && (out.circle().unwrap().1 - r - 7.2).abs() < 1e-6);
        assert!((half.beside(-2.0).unwrap().circle().unwrap().1 - 3.0).abs() < 1e-9 && half.beside(-5.0).is_none());
        assert!((back.beside(2.0).unwrap().circle().unwrap().1 - 3.0).abs() < 1e-9);
        // the run of it above a line
        let (from, to) = half.within(|_, q| q.y >= 4.0).unwrap();
        assert!(half.at(from).distance(p(-3.0, 4.0)) < 1e-6 && half.at(to).distance(p(3.0, 4.0)) < 1e-6);
        assert!(half.within(|_, q| q.y > 6.0).is_none() && half.within(|_, _| true) == Some((0.0, 1.0)));
        // drawn within a millimetre
        let points = flat.points();
        assert!(points.len() > 4 && points.windows(2).all(|w| (((w[0] + w[1]) / 2.0).distance(c) - r).abs() < 1.1e-3));
        assert_eq!(Course::straight(p(0.0, 0.0), p(1.0, 0.0)).points().len(), 2);
    }

    #[test]
    fn a_curved_grid_line_crosses_others_where_both_run() {
        let half = Course { start: p(-5.0, 0.0), end: p(5.0, 0.0), rise: 5.0 };
        let near = |found: Vec<DVec2>, wanted: &[DVec2]| found.len() == wanted.len() && wanted.iter().all(|w| found.iter().any(|f| f.distance(*w) < 1e-6));
        // a ray from its centre, one that ends on it, one that ends before it, a chord
        assert!(near(half.crossings(&Course::straight(p(0.0, 0.0), p(6.0, 8.0))), &[p(3.0, 4.0)]));
        assert!(near(half.crossings(&Course::straight(p(0.0, 0.0), p(3.0, 4.0))), &[p(3.0, 4.0)]));
        assert!(half.crossings(&Course::straight(p(0.0, 0.0), p(1.0, 1.0))).is_empty());
        assert!(near(Course::straight(p(-9.0, 4.0), p(9.0, 4.0)).crossings(&half), &[p(-3.0, 4.0), p(3.0, 4.0)]));
        // the lower half is not there
        assert!(half.crossings(&Course::straight(p(-9.0, -4.0), p(9.0, -4.0))).is_empty());
        // another arc
        let moved = Course { start: p(1.0, 0.0), end: p(11.0, 0.0), rise: 5.0 };
        assert!(near(half.crossings(&moved), &[p(3.0, 4.0)]));
        assert!(half.crossings(&half.beside(1.0).unwrap()).is_empty());
    }

    #[test]
    fn a_curved_grid_line_is_written_and_a_straight_one_as_before() {
        let mut m = Model::new(TileGrid::default());
        m.add_grid(p(0.0, 0.0), p(0.0, 10.0)).unwrap();
        let text = serde_json::to_string(&m.grids()[0]).unwrap();
        assert!(!text.contains("rise") && !text.contains("bare"), "{text}");
        let i = m.add_grid_along(Course { start: p(-9.0, 5.0), end: p(9.0, 5.0), rise: 1.5 }).unwrap();
        assert_eq!(m.grids()[i].name, "A");
        m.set_grid(i, GridDef { bare: [true, false], ..m.grids()[i].clone() }).unwrap();
        let read: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(read, m);
        assert!((m.grids()[0].crossing(&m.grids()[i]).unwrap() - p(0.0, 6.5)).length() < 1e-9);
        // locked, its curve stays and its bubbles are free
        m.lock_grid(i, true).unwrap();
        assert_eq!(m.set_grid(i, GridDef { rise: 0.0, ..m.grids()[i].clone() }), Err(Refusal::Locked));
        assert_eq!(m.set_grid(i, GridDef { bare: [false; 2], ..m.grids()[i].clone() }), Ok(()));
    }

    #[test]
    fn a_model_keeps_its_grid_lines_when_written_and_read() {
        let mut m = Model::new(TileGrid::default());
        m.add_grid(p(0.0, 0.0), p(0.0, 10.0)).unwrap();
        let read: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(read, m);
        // a model written before grid lines were kept has none
        let old: Model = serde_json::from_str(&serde_json::to_string(&Model::new(TileGrid::default())).unwrap().replace(",\"grids\":[]", "")).unwrap();
        assert!(old.grids().is_empty());
    }

    #[test]
    fn a_locked_grid_line_keeps_its_name_and_ends_and_cannot_be_removed() {
        let mut m = Model::new(TileGrid::default());
        let a = m.add_grid(p(0.0, 0.0), p(0.0, 10.0)).unwrap();
        let b = m.add_grid(p(5.0, 0.0), p(5.0, 10.0)).unwrap();
        assert!(!m.grid_locked(a), "a new one is free");
        m.lock_grid(a, true).unwrap();
        assert!(m.grid_locked(a) && !m.grid_locked(b) && !m.grid_locked(9));
        let moved = GridDef { name: "1".into(), start: p(1.0, 0.0), end: p(1.0, 10.0), z_offsets: [0.; 2], locked: true, rise: 0.0, bare: [false; 2] };
        assert_eq!(m.set_grid(a, moved.clone()), Err(Refusal::Locked));
        // a longer line, a new name and a free one with other ends are refused all the same
        assert_eq!(m.set_grid(a, GridDef { end: p(0.0, 12.0), ..m.grids()[a].clone() }), Err(Refusal::Locked));
        assert_eq!(m.set_grid(a, GridDef { name: "X".into(), ..m.grids()[a].clone() }), Err(Refusal::Locked));
        assert_eq!(m.set_grid(a, GridDef { locked: false, ..moved }), Err(Refusal::Locked), "unlocking is its own step");
        assert_eq!((m.grids()[a].start, m.grids()[a].end), (p(0.0, 0.0), p(0.0, 10.0)));
        assert!(m.remove_grid(a).is_none() && m.grids().len() == 2);
        // the other is free
        m.set_grid(b, GridDef { end: p(5.0, 12.0), ..m.grids()[b].clone() }).unwrap();
        // unlocked, it changes and goes
        m.lock_grid(a, false).unwrap();
        m.set_grid(a, GridDef { end: p(0.0, 12.0), ..m.grids()[a].clone() }).unwrap();
        assert_eq!(m.remove_grid(a).map(|g| g.name), Some("1".into()));
        assert_eq!(m.lock_grid(9, true), Err(Refusal::Missing));
    }

    #[test]
    fn the_lock_is_written_and_a_file_from_before_it_has_none_locked() {
        let mut m = Model::new(TileGrid::default());
        let a = m.add_grid(p(0.0, 0.0), p(0.0, 10.0)).unwrap();
        m.lock_grid(a, true).unwrap();
        let read: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert!(read.grid_locked(0));
        let line: GridDef = serde_json::from_str(r#"{"name":"A","start":[0.0,0.0],"end":[1.0,0.0]}"#).unwrap();
        assert!(!line.locked);
    }
}
