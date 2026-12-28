//! Joins of linear members: where members meet, a join trims their ends, takes material out of
//! them, adds material to them, and may have parts of its own (plates, bolts, welds). A skirting
//! board's mitre and a steel end plate are the same kind of thing; they differ in their parameters
//! and in the shapes they cut and add.
//!
//! [`cuts`] is the one function that works out what a join does. Join elements (a connection in
//! the model) and the joints a system generates call it alike, so both look and behave the same.
//! [`finish`] then makes a member's body: its profile swept between its trims, with its additions
//! united and its removals taken out.

use crate::bolt;
use crate::boolean::{boolean, BooleanOp};
use crate::element::{linear_axes, LinearDef, PartSolid};
use crate::model::JOIN_TOLERANCE;
use crate::profile::Profile;
use crate::solid::{Axes, Face, Plane, Solid};
use crate::Refusal;
use bim_library::bolt::{Bolt, Grade};
use bim_library::meeting::Meeting;
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// Which end of a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberEnd {
    Start,
    End,
}

/// A member taking part in a join, in the join's frame: its frame (`z` along it from its start),
/// its length and its profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub axes: Axes,
    pub length: f64,
    pub profile: Profile,
}

impl Member {
    /// The member a linear element's definition makes.
    pub fn of(l: &LinearDef) -> Result<Self, Refusal> {
        let (axes, length) = linear_axes(l)?;
        Ok(Self { axes, length, profile: l.profile.profile()? })
    }

    pub fn start(&self) -> DVec3 {
        self.axes.origin
    }

    pub fn end(&self) -> DVec3 {
        self.axes.origin + self.axes.z * self.length
    }

    /// An end and the direction from it into the member.
    pub(crate) fn end_of(&self, which: MemberEnd) -> (DVec3, DVec3) {
        match which {
            MemberEnd::Start => (self.start(), self.axes.z),
            MemberEnd::End => (self.end(), -self.axes.z),
        }
    }

    /// The plane across its end `which`.
    pub fn square_end(&self, which: MemberEnd) -> Plane {
        match which {
            MemberEnd::Start => Plane { point: self.start(), normal: -self.axes.z },
            MemberEnd::End => Plane { point: self.end(), normal: self.axes.z },
        }
    }

    /// The farthest its profile reaches from its axis.
    pub(crate) fn radius(&self) -> f64 {
        self.profile.outer().iter().map(|p| p.length()).fold(0.0, f64::max)
    }
}

/// How far along a member with `axes` a plane crosses its axis; none for one along it.
pub(crate) fn along(axes: &Axes, plane: &Plane) -> Option<f64> {
    let across = plane.normal.dot(axes.z);
    (across.abs() > 1e-9).then(|| (plane.point - axes.origin).dot(plane.normal) / across)
}

/// Whether cutting end `which` at `now` rather than at `before` (see [`along`]) leaves the member
/// shorter. As long, the later one cuts.
pub(crate) fn shorter(which: MemberEnd, before: Option<f64>, now: Option<f64>) -> bool {
    match (before, now, which) {
        (Some(before), Some(now), MemberEnd::Start) => now > before - 1e-9,
        (Some(before), Some(now), MemberEnd::End) => now < before + 1e-9,
        (before, now, _) => now.is_some() || before.is_none(),
    }
}

/// The kinds of join.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinKind {
    /// Both members are cut by the plane that halves the angle between them.
    Mitre,
    /// The second member stops at the face of the first, which runs through: square, at the plane
    /// at the farthest reach of the first's profile towards it (an I-section's flange tips). The
    /// default butt, which connections and systems use.
    Butt,
    /// A butt that follows the first member's profile: the second runs on to the deepest face of
    /// the first that its section meets (an I-section's web, the back of a channel, the sides of
    /// a round section) and is cut around the rest of the first's outline (coped around flanges,
    /// cut to the curve of a round section). Against a flat face it is the same as [`Butt`].
    ///
    /// [`Butt`]: JoinKind::Butt
    ButtToProfile,
    /// The second member stops a plate's thickness short of the first's face; a steel plate
    /// against that face takes its end and is bolted to the first member.
    EndPlate(EndPlate),
    /// The second member stops a gap short of the first's face; a steel plate welded square to
    /// that face lies against the second's web and is bolted through it: a pinned connection.
    FinPlate(FinPlate),
    /// Both members stop short of the corner they meet at; a fitting turns from the one into the
    /// other.
    Bend(Bend),
    /// The second member stops short of the face of the first, which runs through; a fitting on
    /// that face takes its end.
    Tee(Tee),
    /// Two members in one line with different profiles both stop short of where they meet; a
    /// fitting goes from the one profile over into the other.
    Transition(Transition),
    /// Two members in one line with one profile, end to end: a fitting goes round both ends.
    Coupling(Coupling),
    /// Two members in one line, end to end: each stops a plate's thickness short of where they
    /// meet, and the two plates on their ends are bolted to each other.
    Splice(EndPlate),
    /// The second member (a column) stands on the first: it stops short of it, and a plate under
    /// its end is held by anchors in the first, on a bed of grout.
    BasePlate(BasePlate),
    /// The second member (a brace) stops short of the first's face; a steel plate in the plane of
    /// the two, welded to that face, lies against the brace and is bolted through it.
    Gusset(Gusset),
}

impl JoinKind {
    /// How it joins its members where that is a butt, a mitre or a fitting; none for the plates.
    pub fn meeting(&self) -> Option<Meeting> {
        match self {
            JoinKind::Butt => Some(Meeting::Butt),
            JoinKind::Mitre => Some(Meeting::Mitre),
            JoinKind::ButtToProfile => Some(Meeting::ButtToProfile),
            JoinKind::Bend(_) => Some(Meeting::Bend),
            JoinKind::Tee(_) => Some(Meeting::Tee),
            JoinKind::Transition(_) => Some(Meeting::Transition),
            JoinKind::Coupling(_) => Some(Meeting::Coupling),
            _ => None,
        }
    }
}

/// A gusset plate's sizes (metres). Editable geometric defaults, not a checked structural design.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gusset {
    /// The plate's thickness.
    pub thickness: f64,
    /// How far the nearest corner of the brace's end stays from the face the plate is welded to.
    pub gap: f64,
    /// From a bolt to the brace's end and to the plate's end; the bolts are `2 × edge` apart, in
    /// one line along the brace.
    pub edge: f64,
    /// The bolts' diameter, and their holes'.
    pub bolt: f64,
    pub hole: f64,
    /// How many bolts.
    pub rows: u32,
    /// The throat of the fillet welds that hold the plate on the face, one on each side of it
    /// (0: none are made).
    #[serde(default, skip_serializing_if = "no_weld")]
    pub weld: f64,
}

impl Default for Gusset {
    /// A 10 mm plate, the brace 20 mm from the face, two M20 bolts in 22 mm holes 80 mm apart and
    /// 40 mm from the ends, welded with a 5 mm throat.
    fn default() -> Self {
        Self { thickness: 0.01, gap: 0.02, edge: 0.04, bolt: 0.02, hole: 0.022, rows: 2, weld: 0.005 }
    }
}

/// A base plate's sizes (metres). Editable geometric defaults, not a checked structural design.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BasePlate {
    /// The plate's thickness.
    pub thickness: f64,
    /// How far the plate reaches past the column's profile on every side; the four anchors sit
    /// in its corners, half this from both edges.
    pub margin: f64,
    /// The bed of grout between what the column stands on and the plate.
    pub grout: f64,
    /// The anchors' diameter, and their holes' in the plate.
    pub bolt: f64,
    pub hole: f64,
    /// How far an anchor reaches into what the column stands on.
    pub length: f64,
    /// The throat of the fillet welds that hold the column on the plate (0: none are made; a connection written before
    /// welds were kept reads as none).
    #[serde(default, skip_serializing_if = "no_weld")]
    pub weld: f64,
}

fn no_weld(throat: &f64) -> bool {
    *throat == 0.0
}

impl Default for BasePlate {
    /// A 20 mm plate reaching 80 mm past the profile on 30 mm of grout, four M24 anchors in
    /// 30 mm holes, 400 mm deep.
    fn default() -> Self {
        Self { thickness: 0.02, margin: 0.08, grout: 0.03, bolt: 0.024, hole: 0.03, length: 0.4, weld: 0.006 }
    }
}

/// A transition between two runs of a building service in one line, or between two that lie beside
/// each other and run the same way (metres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    /// The fitting's length, half of it taken from each run. Between two runs beside each other it
    /// is at least that: longer where the runs lie farther apart, either way.
    pub length: f64,
    pub role: crate::element::LinearRole,
    /// How it goes from the one line to the other; none for two runs in one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<Offset>,
}

impl Transition {
    /// A transition 300 mm long.
    pub fn of(role: crate::element::LinearRole) -> Self {
        Self { length: 0.3, role, offset: None }
    }

    /// One between two runs beside each other.
    pub fn beside(role: crate::element::LinearRole, offset: Offset) -> Self {
        Self { offset: Some(offset), ..Self::of(role) }
    }
}

/// How a fitting goes from one run to another that lies beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Offset {
    /// Straight, its sides slanted: also an eccentric reducer, one side of which runs on.
    Straight,
    /// Bent out and back again, leaving each run along its line.
    Round,
}

impl Offset {
    pub const ALL: [Offset; 2] = [Offset::Straight, Offset::Round];

    /// The sections of its body: how far along each lies, and how far aside (both 0 to 1).
    fn sections(offset: Option<Offset>) -> Vec<(f64, f64)> {
        match offset {
            Some(Offset::Round) => (0..=ROUND).map(|k| k as f64 / ROUND as f64).map(|s| (s, s * s * (3.0 - 2.0 * s))).collect(),
            Some(Offset::Straight) | None => vec![(0.0, 0.0), (1.0, 1.0)],
        }
    }
}

/// How many pieces a bent offset is made of.
const ROUND: usize = 12;
/// How far apart the ends of two runs may lie that one offset joins (metres).
const OFFSET_REACH: f64 = 3.0;

/// The ends of `first` and `second` (each a start and an end) that an offset joins: those nearest
/// each other of two that run the same way, the one on beyond the other. None when they do not,
/// or lie too far apart.
pub(crate) fn offset_ends(first: (DVec3, DVec3), second: (DVec3, DVec3)) -> Option<(MemberEnd, MemberEnd)> {
    let of = |line: (DVec3, DVec3), end| if end == MemberEnd::Start { (line.0, (line.1 - line.0).normalize_or_zero()) } else { (line.1, (line.0 - line.1).normalize_or_zero()) };
    let ends = [MemberEnd::Start, MemberEnd::End];
    ends.iter()
        .flat_map(|&p| ends.iter().map(move |&s| (p, s)))
        .filter(|&(p, s)| {
            let (into0, into1) = (of(first, p).1, of(second, s).1);
            into0.cross(into1).length() < 1e-6 && into0.dot(into1) < 0.0
        })
        .map(|(p, s)| ((p, s), of(first, p).0.distance(of(second, s).0)))
        .filter(|(_, apart)| *apart <= OFFSET_REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(ends, _)| ends)
}

/// How many sides a transition has around.
const TRANSITION_SIDES: usize = 32;

/// A bend between two runs of a building service (metres). The fitting is one body, the runs'
/// profile turned round in steps of at most [`BEND_STEP`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bend {
    /// The radius of the bend's centre line, as a multiple of the profile's size in the plane of
    /// the bend. At 0.5 the inner side is a sharp corner.
    pub radius: f64,
    /// What the runs are, and so what the fitting is.
    pub role: crate::element::LinearRole,
    /// How its body goes round the turn.
    #[serde(default, skip_serializing_if = "BendMake::is_smooth")]
    pub make: BendMake,
}

/// How the body of a bend goes round its turn. Each keeps to the same arc, so the runs stop at
/// the same place whichever it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BendMake {
    /// Round, as an elbow or a run that is bent itself.
    #[default]
    Smooth,
    /// Of straight pieces, each turned at most [`GORE`] from the one before it.
    Segments,
    /// Of two straight pieces that meet in one sharp corner.
    Mitre,
}

impl BendMake {
    pub const ALL: [BendMake; 3] = [BendMake::Smooth, BendMake::Segments, BendMake::Mitre];

    fn is_smooth(&self) -> bool {
        *self == BendMake::Smooth
    }

    /// The sections of a body that turns by `turn`: how far round each lies, and how many times
    /// farther from the axis of the turn its points lie than those of the profile. Between two of
    /// them the body is straight: the seams of straight pieces lie halfway each turn, and are
    /// larger than the profile as they are cut at a slant.
    fn sections(self, turn: f64) -> Vec<(f64, f64)> {
        let pieces = |most: f64| ((turn / most - 1e-9).ceil() as usize).max(1);
        let seams = match self {
            BendMake::Smooth => {
                let steps = pieces(BEND_STEP);
                return (0..=steps).map(|s| (turn * s as f64 / steps as f64, 1.0)).collect();
            }
            BendMake::Segments => pieces(GORE),
            BendMake::Mitre => 1,
        };
        let each = turn / seams as f64;
        let mut all = vec![(0.0, 1.0)];
        all.extend((0..seams).map(|s| (each * (s as f64 + 0.5), 1.0 / (each / 2.0).cos())));
        all.push((turn, 1.0));
        all
    }
}

impl Bend {
    /// A bend with a centre-line radius of once the profile's size.
    pub fn of(role: crate::element::LinearRole) -> Self {
        Self { radius: 1.0, role, make: BendMake::Smooth }
    }
}

/// A tee between two runs of a building service (metres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tee {
    /// How far the branch stops short of the face of the run it ends on: the length of the
    /// fitting's branch.
    pub length: f64,
    pub role: crate::element::LinearRole,
    /// How the branch leaves the run it ends on. A branch that is not square to that run leaves
    /// it as it comes, whatever this says.
    #[serde(default, skip_serializing_if = "TeeMake::is_straight")]
    pub make: TeeMake,
    /// A branch that leans along the run does so against its direction, not with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turned: bool,
}

/// How the branch of a tee leaves the run it ends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeeMake {
    /// Square to it, of one size.
    #[default]
    Straight,
    /// The same, on a collar set on the run.
    Saddle,
    /// Widening to one side, as far as the branch is long.
    Shoe,
    /// Widening all round, half as far as the branch is long.
    Cone,
    /// At 45° to it, up to where the branch's own run begins.
    Wye,
}

impl TeeMake {
    pub const ALL: [TeeMake; 5] = [TeeMake::Straight, TeeMake::Saddle, TeeMake::Shoe, TeeMake::Cone, TeeMake::Wye];

    fn is_straight(&self) -> bool {
        *self == TeeMake::Straight
    }

    /// Whether it looks one way along the run, so that it can be turned to the other.
    pub fn leans(self) -> bool {
        matches!(self, TeeMake::Shoe | TeeMake::Wye)
    }
}

/// How far the collar of a saddle reaches past the branch, and how thick it is (metres).
const COLLAR: (f64, f64) = (0.03, 0.003);

impl Tee {
    /// A tee whose branch is 100 mm long and leaves the run straight.
    pub fn of(role: crate::element::LinearRole) -> Self {
        Self { length: 0.1, role, make: TeeMake::Straight, turned: false }
    }
}

/// A cap on an open end of a run of a building service (metres). It is a connection of the one
/// run, which it closes within the run's own length.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cap {
    /// How much of the run's end the fitting is.
    pub length: f64,
    /// Whether it closes the end of the run; else its start.
    pub at_end: bool,
    pub role: crate::element::LinearRole,
}

impl Cap {
    /// A cap 20 mm long on the run's end.
    pub fn of(role: crate::element::LinearRole) -> Self {
        Self { length: 0.02, at_end: true, role }
    }

    /// The end of the run it closes.
    pub fn end(&self) -> MemberEnd {
        if self.at_end { MemberEnd::End } else { MemberEnd::Start }
    }
}

/// What cap `c` does to `run`: the run stops short by the length of the cap, which fills the
/// outline of its profile from there to its end.
pub(crate) fn cap(run: &Member, c: &Cap) -> Result<JoinResult, Refusal> {
    if !(c.length.is_finite() && c.length > crate::LINEAR_TOLERANCE) {
        return Err(Refusal::NotPositive);
    }
    if c.length >= run.length - crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    let which = c.end();
    let (at, into) = run.end_of(which);
    let stop = Plane { point: at + into * c.length, normal: -into };
    // (the cap ends where the run does: its other plane looks the other way)
    let inner = Plane { point: stop.point, normal: into };
    let filled = Profile::new(run.profile.outer().to_vec(), Vec::new())?;
    let solid = match which {
        MemberEnd::Start => Solid::sweep_between(&filled, &run.axes, run.square_end(which), inner),
        MemberEnd::End => Solid::sweep_between(&filled, &run.axes, inner, run.square_end(which)),
    }?;
    let mut result = JoinResult::default();
    result.trims.push((0, which, stop));
    result.parts.push(PartSolid { class: c.role.fitting_class(), solid, material: None });
    Ok(result)
}

/// A coupling between two runs of a building service in one line with one profile (metres). It
/// goes round the ends of both, half its length over each, and takes nothing of them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Coupling {
    pub length: f64,
    pub role: crate::element::LinearRole,
}

impl Coupling {
    /// A coupling 100 mm long: a size to start from, no maker's.
    pub fn of(role: crate::element::LinearRole) -> Self {
        Self { length: 0.1, role }
    }
}

/// The most a bend turns from one section of its body to the next (radians): 15°.
pub const BEND_STEP: f64 = std::f64::consts::PI / 12.0;

/// The most one straight piece of a segmented bend is turned from the piece before it (radians):
/// 30°, so three seams in a quarter turn.
pub const GORE: f64 = std::f64::consts::PI / 6.0;

/// A fin plate's sizes (metres). Editable geometric defaults, not a checked structural design.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FinPlate {
    /// The plate's thickness.
    pub thickness: f64,
    /// How far the member's end stays from the face the plate is welded to.
    pub gap: f64,
    /// From a bolt to the edge of the plate and to the member's end; the bolts are `2 × edge`
    /// apart, in one line square to the member.
    pub edge: f64,
    /// The bolts' diameter, and their holes'.
    pub bolt: f64,
    pub hole: f64,
    /// How many bolts.
    pub rows: u32,
    /// The throat of the fillet welds that hold the plate on the face, one on each side of it (0: none are made; a connection written before
    /// welds were kept reads as none).
    #[serde(default, skip_serializing_if = "no_weld")]
    pub weld: f64,
}

impl Default for FinPlate {
    /// A 10 mm plate, the beam 10 mm from the face, three M20 bolts in 22 mm holes 80 mm apart
    /// and 40 mm from the edges.
    fn default() -> Self {
        Self { thickness: 0.01, gap: 0.01, edge: 0.04, bolt: 0.02, hole: 0.022, rows: 3, weld: 0.004 }
    }
}

impl FinPlate {
    /// The plate's length from the face it is welded to, and its height.
    pub fn size(&self) -> (f64, f64) {
        (self.gap + 2.0 * self.edge, 2.0 * self.edge * self.rows as f64)
    }
}

/// An end plate's sizes (metres). Editable geometric defaults, not a checked structural design.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EndPlate {
    /// The plate's thickness.
    pub thickness: f64,
    /// How far the plate reaches past the member's profile on every side; the bolts sit in it,
    /// halfway.
    pub margin: f64,
    /// The bolts' diameter, and their holes'.
    pub bolt: f64,
    pub hole: f64,
    /// How many bolts in each of the two rows, spread along the member's profile.
    pub rows: u32,
    /// Whether the plate follows the profile of the member it is fastened to: it lies where a
    /// butt to that profile ([`JoinKind::ButtToProfile`]) ends, against the web of an I-section
    /// between its flanges, as wide as fits between them, and the member it ends is coped round
    /// them. Off (the default, and what a plate written before it existed reads as), the plate
    /// lies on the profile's outermost face, as a square butt ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows_profile: bool,
    /// The throat of the fillet welds that hold the member on its plate (0: none are made; a connection written before
    /// welds were kept reads as none).
    #[serde(default, skip_serializing_if = "no_weld")]
    pub weld: f64,
}

impl Default for EndPlate {
    /// A 15 mm plate reaching 80 mm past the profile, two rows of two M20 bolts in 22 mm holes,
    /// on the profile's outermost face.
    fn default() -> Self {
        Self { thickness: 0.015, margin: 0.08, bolt: 0.02, hole: 0.022, rows: 2, follows_profile: false, weld: 0.005 }
    }
}

/// How far a bolt reaches into the member it fastens to, and out past the plate (metres).
const BOLT_IN: f64 = 0.05;
const BOLT_OUT: f64 = 0.025;
/// The material of plates and bolts (a key of the project's library).
pub(crate) const STEEL: &str = "steel";
/// The material of the bed under a base plate.
const GROUT: &str = "grout";

/// What a join does to its members (indices into the members given to [`cuts`]), in the join's
/// frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JoinResult {
    /// The plane a member's end is cut to.
    pub trims: Vec<(usize, MemberEnd, Plane)>,
    /// Solids taken out of a member (holes, a notch).
    pub removals: Vec<(usize, Solid)>,
    /// Solids added to a member (a tenon, a tooth), so its own quantities stay right.
    pub additions: Vec<(usize, Solid)>,
    /// The join's own parts (plates, bolts, welds).
    pub parts: Vec<PartSolid>,
    /// Its bolts and anchors, for a schedule of them.
    pub bolts: Vec<Bolt>,
}

impl JoinResult {
    /// Adds `bolt`, holding what is between `from` and `to` along `dir` through `at`.
    pub(crate) fn fasten(&mut self, bolt: Bolt, at: DVec3, dir: DVec3, from: f64, to: f64) -> Result<(), Refusal> {
        self.parts.push(bolt::part(&bolt, at, dir, from, to)?);
        self.bolts.push(bolt);
        Ok(())
    }

    /// A bolt of diameter `d` through what is between `from` and `to`, of the usual class; a
    /// plain rod for a diameter no bolt has.
    pub(crate) fn bolted(&mut self, d: f64, at: DVec3, dir: DVec3, from: f64, to: f64) -> Result<(), Refusal> {
        match Bolt::for_grip(d, to - from, Grade::default(), (true, true), None) {
            Some(bolt) => self.fasten(bolt, at, dir, from, to),
            None => self.rod(d, at, dir, from - BOLT_OUT, to + BOLT_OUT),
        }
    }

    fn rod(&mut self, d: f64, at: DVec3, dir: DVec3, from: f64, to: f64) -> Result<(), Refusal> {
        let axes = Axes::new(at + dir * from, dir.any_orthonormal_vector(), dir)?;
        self.parts.push(PartSolid { class: bolt::CLASS, solid: Solid::extrude(&Profile::circle(d)?, &axes, to - from)?, material: Some(STEEL.to_string()) });
        Ok(())
    }
}

/// What a join of `kind` does to `members`, all in one frame. A mitre and a butt take two
/// members; in a butt the first runs through.
pub fn cuts(kind: JoinKind, members: &[Member]) -> Result<JoinResult, Refusal> {
    let [first, second] = members else { return Err(Refusal::TwoMembers) };
    let mut result = JoinResult::default();
    match kind {
        JoinKind::Butt => {
            let (end, plane) = butt(first, second)?;
            result.trims.push((1, end, plane));
        }
        JoinKind::ButtToProfile => {
            let (end, plane, cope) = butt_to_profile(first, second)?;
            result.trims.push((1, end, plane));
            result.removals.extend(cope.map(|s| (1, s)));
        }
        JoinKind::Mitre => {
            let ((e0, e1), plane) = mitre(first, second)?;
            result.trims.push((0, e0, Plane { point: plane.point, normal: -plane.normal }));
            result.trims.push((1, e1, plane));
        }
        JoinKind::EndPlate(plate) => end_plate(first, second, &plate, &mut result)?,
        JoinKind::FinPlate(plate) => fin_plate(first, second, &plate, &mut result)?,
        JoinKind::Splice(plate) => splice(first, second, &plate, &mut result)?,
        JoinKind::BasePlate(plate) => base_plate(first, second, &plate, &mut result)?,
        JoinKind::Gusset(plate) => gusset(first, second, &plate, &mut result)?,
        JoinKind::Bend(b) => bend(first, second, &b, [&first.profile, &second.profile], &mut result)?,
        JoinKind::Tee(t) => tee(first, second, &t, &mut result)?,
        JoinKind::Transition(t) => transition(first, second, &t, &mut result)?,
        JoinKind::Coupling(c) => coupling(first, second, &c, &mut result)?,
    }
    Ok(result)
}

/// The ring `ring` with each of its sides moved `by` outwards: its corners where those meet.
pub(crate) fn grown(ring: &[DVec2], by: f64) -> Vec<DVec2> {
    let n = ring.len();
    let area: f64 = (0..n).map(|i| ring[i].perp_dot(ring[(i + 1) % n])).sum();
    let out = |i: usize| {
        let d = (ring[(i + 1) % n] - ring[i]).normalize_or_zero();
        DVec2::new(d.y, -d.x) * area.signum()
    };
    (0..n)
        .map(|i| {
            let (a, b) = (out((i + n - 1) % n), out(i));
            ring[i] + (a + b) * (by / (1.0 + a.dot(b)).max(0.2))
        })
        .collect()
}

/// `member` as the insulation `thick` thick round it: hollow, its hole the outline of the member.
/// Less than nothing: as the lining so thick inside it, against its wall. Refused where that has
/// no room, or where the member is not hollow.
pub(crate) fn wrapped(member: &Member, thick: f64) -> Result<Member, Refusal> {
    if thick < 0.0 {
        let [bore] = member.profile.holes() else { return Err(Refusal::NotPositive) };
        let (lo, hi) = bore.iter().fold((bore[0], bore[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        if (hi - lo).min_element() + 2.0 * thick < crate::LINEAR_TOLERANCE {
            return Err(Refusal::NotPositive);
        }
        return Ok(Member { profile: Profile::new(bore.clone(), vec![grown(bore, thick)])?, ..member.clone() });
    }
    let outer = member.profile.outer();
    Ok(Member { profile: Profile::new(grown(outer, thick), vec![outer.to_vec()])?, ..member.clone() })
}

/// The insulation round the fitting that joins two runs of a building service as `kind` says,
/// `thick` thick round each of them (inside it where less than nothing, see [`wrapped`]). A tee takes that of its branch, as its main runs through; the
/// main may have none (0). Refused where the fitting has no room for it: a bend too sharp to have
/// it at its inner side, a tee whose branch lies wholly in that of the main.
pub(crate) fn wrapping(kind: JoinKind, first: &Member, second: &Member, thick: [f64; 2]) -> Result<Vec<Solid>, Refusal> {
    let round = wrapped(second, thick[1])?;
    let mut made = JoinResult::default();
    match kind {
        JoinKind::Bend(b) => bend(first, second, &b, [&wrapped(first, thick[0])?.profile, &round.profile], &mut made)?,
        JoinKind::Transition(t) => transition(&wrapped(first, thick[0])?, &round, &t, &mut made)?,
        JoinKind::Tee(t) => {
            let main = if thick[0] > 0.0 { wrapped(first, thick[0])? } else { first.clone() };
            tee(&main, &round, &Tee { length: t.length - thick[0].max(0.0), ..t }, &mut made)?;
        }
        _ => {}
    }
    Ok(made.parts.into_iter().map(|p| p.solid).collect())
}

/// An end plate between `first` (which runs through) and `second`: the second's end is cut a
/// plate's thickness short of the first's face; the plate lies against that face, as large as the
/// second's profile there and `margin` more on every side; two rows of bolts sit in the margin on
/// either side of the profile across the first member, through holes in the plate and into holes
/// in the first member. A plate that follows the profile ([`EndPlate::follows_profile`]) lies on
/// the face a butt to the profile ends at instead (an I-section's web), the second coped round
/// what of the first it reaches into (the flanges), and plate and bolts reach across no farther
/// than that face is clear (between the flanges); where the middle of the second meets no such
/// face (a round section) it lies on the outermost face, as without it.
fn end_plate(first: &Member, second: &Member, plate: &EndPlate, result: &mut JoinResult) -> Result<(), Refusal> {
    let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
    if ![plate.thickness, plate.margin, plate.bolt, plate.hole].into_iter().all(positive) || plate.rows == 0 || plate.hole < plate.bolt {
        return Err(Refusal::NotPositive);
    }
    // following the profile: on the face a butt to it ends at, where the middle of the second
    // lies on that face, no wider than is clear there; else (and when not asked) on the
    // outermost face, as a square butt ends
    let on_profile = || -> Result<Option<(MemberEnd, Plane, Option<Solid>, (Option<f64>, Option<f64>))>, Refusal> {
        let at = ProfileFace::of(first, second)?;
        let (deepest, _) = at.depths();
        let Some(clear) = deepest.is_finite().then(|| at.clear(deepest)).flatten() else { return Ok(None) };
        let (which, face, cope) = butt_to_profile(first, second)?;
        Ok(Some((which, face, cope, clear)))
    };
    let followed = if plate.follows_profile { on_profile()? } else { None };
    let (which, face, cope, clear) = match followed {
        Some(found) => found,
        None => {
            let (which, face) = butt(first, second)?;
            (which, face, None, (None, None))
        }
    };
    // n: out of the first member's face towards the second; u along the first, v across it
    let n = -face.normal;
    let u = first.axes.z;
    let v = n.cross(u);
    result.trims.push((1, which, Plane { point: face.point + n * plate.thickness, normal: face.normal }));
    result.removals.extend(cope.map(|s| (1, s)));
    // across, the plate and its bolts reach no farther than is clear
    let clip = |a: f64, b: f64| (clear.0.map_or(a, |c| a.max(c)), clear.1.map_or(b, |c| b.min(c)));
    // the second's profile where it meets the plate, in the plate's u, v
    let (end, _) = second.end_of(which);
    let corners = second.profile.outer().iter().map(|p| end + second.axes.x * p.x + second.axes.y * p.y - face.point);
    let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for c in corners {
        let at = DVec2::new(c.dot(u), c.dot(v));
        lo = lo.min(at);
        hi = hi.max(at);
    }
    // the bolts: in the margin on both sides along u, spread across v within the profile (where
    // it is clear)
    let half = plate.margin / 2.0;
    let (left, right) = clip(lo.y, hi.y);
    if half - plate.hole / 2.0 <= crate::LINEAR_TOLERANCE || right - left <= plate.hole {
        return Err(Refusal::BoltsDoNotFit);
    }
    let across: Vec<f64> = if plate.rows == 1 {
        vec![(left + right) / 2.0]
    } else {
        let (from, to) = (left + plate.hole, right - plate.hole);
        if to - from < (plate.rows - 1) as f64 * plate.hole * 1.5 {
            return Err(Refusal::BoltsDoNotFit);
        }
        (0..plate.rows).map(|k| from + (to - from) * k as f64 / (plate.rows - 1) as f64).collect()
    };
    let spots: Vec<DVec2> = [lo.x - half, hi.x + half].into_iter().flat_map(|a| across.iter().map(move |&b| DVec2::new(a, b))).collect();
    // the plate, its holes in it
    let (mut plo, mut phi) = (lo - DVec2::splat(plate.margin), hi + DVec2::splat(plate.margin));
    (plo.y, phi.y) = clip(plo.y, phi.y);
    let outline = vec![plo, DVec2::new(phi.x, plo.y), phi, DVec2::new(plo.x, phi.y)];
    let holes: Vec<Vec<DVec2>> = spots.iter().map(|&c| ring(c, plate.hole)).collect();
    let axes = Axes::new(face.point, u, n)?;
    let steel = || Some(STEEL.to_string());
    let body = Solid::extrude(&Profile::new(outline, holes)?, &axes, plate.thickness)?;
    result.parts.push(PartSolid { class: "IfcPlate", solid: body, material: steel() });
    // the bolts, through the plate and into the first member, which gets their holes
    let hole = Profile::circle(plate.hole)?;
    for c in spots {
        let at = face.point + u * c.x + v * c.y;
        let into = Axes::new(at - n * BOLT_IN, u, n)?;
        // through a flange or a wall, or a hand deep into a solid member
        let grip = crate::connector::steel_under(first, at, n);
        if grip > 0.0 && grip < BOLT_IN - 0.005 {
            result.bolted(plate.bolt, at, n, -grip, plate.thickness)?;
        } else {
            match bolt::ending(plate.bolt, BOLT_IN, plate.thickness, Grade::default(), true) {
                Some(b) => result.fasten(b, at, n, -BOLT_IN, plate.thickness)?,
                None => result.rod(plate.bolt, at, n, -BOLT_IN, plate.thickness + BOLT_OUT)?,
            }
        }
        result.removals.push((0, Solid::extrude(&hole, &into, BOLT_IN + 0.005)?));
    }
    // the welds that hold the second on the plate
    let (at, into) = axis_on(second, which, face.point + n * plate.thickness, n);
    end_welds(second, at, into, plate.weld, &mut result.parts)?;
    Ok(())
}

/// A fin plate between `first` (which runs through) and `second`: the second's end is cut `gap`
/// short of the first's face; the plate stands square to that face in the plane of the second's
/// web, against one side of it (a member without a web: against its side), as high as its bolts
/// need; the bolts, in one line square to the second member, go through the plate and the web,
/// which gets their holes. The plate must fit the height of the second's profile.
fn fin_plate(first: &Member, second: &Member, plate: &FinPlate, result: &mut JoinResult) -> Result<(), Refusal> {
    let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
    if ![plate.thickness, plate.gap, plate.edge, plate.bolt, plate.hole].into_iter().all(positive) || plate.rows == 0 || plate.hole < plate.bolt {
        return Err(Refusal::NotPositive);
    }
    let (which, face) = butt(first, second)?;
    // n: out of the first member's face towards the second; across and up: the second's profile
    let n = -face.normal;
    let (across, up) = (second.axes.x, second.axes.y);
    let (length, height) = plate.size();
    let outer = second.profile.outer();
    let (low, high) = outer.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    if plate.edge <= plate.hole / 2.0 || height > (high - low) * 0.8 {
        return Err(Refusal::BoltsDoNotFit);
    }
    // half the web: the least the profile's outline lies from the middle of its width (an I's
    // web between its fillets; a rectangle's side)
    let middle = (low + high) / 2.0;
    let web = outer.iter().map(|p| p.x.abs()).fold(f64::INFINITY, f64::min);
    result.trims.push((1, which, Plane { point: face.point + n * plate.gap, normal: face.normal }));
    // where the second's axis meets the face, at the middle of its profile's height
    let (end, _) = second.end_of(which);
    let foot = end - n * (end - face.point).dot(n) + up * middle;
    // the plate is welded to what lies behind that face there: a web, between the first
    // member's flanges, where the second ends on its open side
    let (beyond, free) = {
        let at = ProfileFace::of(first, second)?;
        let across = n.cross(first.axes.z);
        let s = (foot - at.foot).dot(across);
        let tip = (face.point - at.foot).dot(n);
        let root = at.surface(s).unwrap_or(tip).min(tip);
        // how far up and down the plate may reach there
        let clear = at.clear(root).unwrap_or((None, None));
        let d = up.dot(across);
        let bound = |c: Option<f64>| c.map(|c| (c - s) / d);
        let (a, b) = if d.abs() < 0.9 { (None, None) } else if d > 0.0 { (bound(clear.0), bound(clear.1)) } else { (bound(clear.1), bound(clear.0)) };
        (tip - root, (a.unwrap_or(f64::NEG_INFINITY), b.unwrap_or(f64::INFINITY)))
    };
    let foot = if beyond > crate::LINEAR_TOLERANCE {
        if free.1 - free.0 < height {
            return Err(Refusal::BoltsDoNotFit);
        }
        foot + up * 0.0f64.clamp(free.0 + height / 2.0, free.1 - height / 2.0)
    } else {
        foot
    };
    // the plate: from the face along n, half its height up and down, against the web's side
    let axes = Axes::new(foot + across * web, n, across)?;
    let h = height / 2.0;
    // in the plate's own frame: x along n, y across its height
    let spots: Vec<DVec2> = (0..plate.rows).map(|k| DVec2::new(plate.gap + plate.edge, -h + plate.edge * (2 * k + 1) as f64)).collect();
    let outline = vec![DVec2::new(-beyond, -h), DVec2::new(length, -h), DVec2::new(length, h), DVec2::new(-beyond, h)];
    let holes: Vec<Vec<DVec2>> = spots.iter().map(|&c| ring(c, plate.hole)).collect();
    let steel = || Some(STEEL.to_string());
    result.parts.push(PartSolid { class: "IfcPlate", solid: Solid::extrude(&Profile::new(outline, holes)?, &axes, plate.thickness)?, material: steel() });
    // the bolts: through the web and the plate, their heads and nuts past both
    let hole = Profile::circle(plate.hole)?;
    for c in spots {
        let at = axes.point(c);
        result.bolted(plate.bolt, at, across, -2.0 * web, plate.thickness)?;
        let drilled = Axes::new(at - across * (2.0 * web + 0.005), n, across)?;
        result.removals.push((1, Solid::extrude(&hole, &drilled, 2.0 * web + 0.01)?));
    }
    // the welds that hold the plate on the face: along its height, on both of its sides
    if plate.weld > 0.0 {
        let (foot, head) = (axes.point(DVec2::new(-beyond, -h)), axes.point(DVec2::new(-beyond, h)));
        result.parts.push(fillet(foot, head, n, -across, plate.weld)?);
        result.parts.push(fillet(foot + across * plate.thickness, head + across * plate.thickness, n, across, plate.weld)?);
    }
    Ok(())
}

/// A gusset plate between `first` and `second` (a brace that ends on it at an angle): the plate
/// lies in the plane of the brace's axis that stands square on the first's face, against the
/// brace's web or side. The brace is cut square, its nearest corner `gap` from the face; the
/// plate runs from the face along the brace to past its last bolt, as wide as the brace is deep
/// (four bolt edges at least), and is welded to the face along the edge it has there.
fn gusset(first: &Member, second: &Member, plate: &Gusset, result: &mut JoinResult) -> Result<(), Refusal> {
    let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
    if ![plate.thickness, plate.gap, plate.edge, plate.bolt, plate.hole].into_iter().all(positive) || plate.rows == 0 || plate.hole < plate.bolt || plate.weld < 0.0 {
        return Err(Refusal::NotPositive);
    }
    if plate.edge <= plate.hole / 2.0 {
        return Err(Refusal::BoltsDoNotFit);
    }
    let (which, face) = butt(first, second)?;
    // n: out of the first member's face towards the brace; rise: how steeply the brace leaves it
    let n = -face.normal;
    let (end, into) = second.end_of(which);
    let rise = into.dot(n);
    if rise < 0.17 {
        return Err(Refusal::Parallel);
    }
    // w: out of the plate's plane; e: in it, square to the brace
    let w = n.cross(into).try_normalize().unwrap_or(second.axes.x);
    let e = w.cross(into);
    let foot = end + into * ((face.point - end).dot(n) / rise);
    // the brace's profile as the plate sees it: how far it reaches in the plane, and how near
    // the plane its web or its side lies
    let (mut half, mut side) = (0.0f64, f64::INFINITY);
    for p in second.profile.outer() {
        let offset = second.axes.x * p.x + second.axes.y * p.y;
        half = half.max(offset.dot(e).abs());
        side = side.min(offset.dot(w).abs());
    }
    let along = (1.0 - rise * rise).max(0.0).sqrt();
    let start = (plate.gap + half * along) / rise;
    result.trims.push((1, which, Plane { point: foot + into * start, normal: -into }));
    // the plate in its own frame: x along the brace from where its axis meets the face, y across
    let axes = Axes::new(foot + w * side, into, w)?;
    let wide = half.max(2.0 * plate.edge);
    let far = start + 2.0 * plate.edge * plate.rows as f64;
    let back = wide * along / rise + plate.edge;
    // what of it lies outside the face: rise · x + (e · n) · y ≥ 0
    let slope = e.dot(n);
    let outside = |p: DVec2| rise * p.x + slope * p.y;
    let corners = [DVec2::new(-back, -wide), DVec2::new(far, -wide), DVec2::new(far, wide), DVec2::new(-back, wide)];
    let (mut outline, mut on_face) = (Vec::new(), Vec::new());
    for k in 0..corners.len() {
        let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
        let (da, db) = (outside(a), outside(b));
        if da >= 0.0 {
            outline.push(a);
        }
        if (da < 0.0) != (db < 0.0) {
            let cut = a + (b - a) * (da / (da - db));
            outline.push(cut);
            on_face.push(cut);
        }
    }
    let spots: Vec<DVec2> = (0..plate.rows).map(|k| DVec2::new(start + plate.edge * (2 * k + 1) as f64, 0.0)).collect();
    let holes: Vec<Vec<DVec2>> = spots.iter().map(|&c| ring(c, plate.hole)).collect();
    let steel = || Some(STEEL.to_string());
    result.parts.push(PartSolid { class: "IfcPlate", solid: Solid::extrude(&Profile::new(outline, holes)?, &axes, plate.thickness)?, material: steel() });
    // the bolts: through the brace's web (or the whole of a hollow brace) and the plate
    let hole = Profile::circle(plate.hole)?;
    for c in spots {
        let at = axes.point(c);
        result.bolted(plate.bolt, at, w, -2.0 * side, plate.thickness)?;
        let drilled = Axes::new(at - w * (2.0 * side + 0.005), into, w)?;
        result.removals.push((1, Solid::extrude(&hole, &drilled, 2.0 * side + 0.01)?));
    }
    // the welds on the face: along the plate's edge there, on both of its sides
    if let ([a, b], true) = (&on_face[..], plate.weld > 0.0) {
        let (a, b) = (axes.point(*a), axes.point(*b));
        result.parts.push(fillet(a, b, n, -w, plate.weld)?);
        result.parts.push(fillet(a + w * plate.thickness, b + w * plate.thickness, n, w, plate.weld)?);
    }
    Ok(())
}

/// The class of a weld among a join's parts.
const WELD: &str = "IfcFastener";

/// A fillet weld from `a` to `b` in the corner of two faces: `u` and `v` run out of the corner
/// along each of them, and the weld's legs are `throat` × √2 along both.
pub(crate) fn fillet(a: DVec3, b: DVec3, u: DVec3, v: DVec3, throat: f64) -> Result<PartSolid, Refusal> {
    let leg = throat * std::f64::consts::SQRT_2;
    let axes = Axes::new(a, u, b - a)?;
    let side = if axes.y.dot(v) >= 0.0 { leg } else { -leg };
    let triangle = Profile::new(vec![DVec2::ZERO, DVec2::new(leg, 0.0), DVec2::new(0.0, side)], Vec::new())?;
    Ok(PartSolid { class: WELD, solid: Solid::extrude(&triangle, &axes, (b - a).length())?, material: Some(STEEL.to_string()) })
}

/// The fillet welds that hold `member`'s end on a plate, where its axis meets the plate at `at`
/// and `into` runs from the plate into it: one along the outside of each flange (the top and the
/// bottom of its profile, over its width) and one on each side of its web, over the middle
/// three fifths of its depth. None for a throat of 0.
pub(crate) fn end_welds(member: &Member, at: DVec3, into: DVec3, throat: f64, parts: &mut Vec<PartSolid>) -> Result<(), Refusal> {
    if throat <= 0.0 {
        return Ok(());
    }
    let outer = member.profile.outer();
    let (lo, hi) = outer.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let web = outer.iter().map(|p| p.x.abs()).fold(f64::INFINITY, f64::min);
    let (x, y) = (member.axes.x, member.axes.y);
    let on = |px: f64, py: f64| at + x * px + y * py;
    parts.push(fillet(on(lo.x, hi.y), on(hi.x, hi.y), into, y, throat)?);
    parts.push(fillet(on(lo.x, lo.y), on(hi.x, lo.y), into, -y, throat)?);
    // (a round bar has no web to weld beside)
    if web > 0.002 {
        let (from, to) = (lo.y + 0.2 * (hi.y - lo.y), hi.y - 0.2 * (hi.y - lo.y));
        parts.push(fillet(on(web, from), on(web, to), into, x, throat)?);
        parts.push(fillet(on(-web, from), on(-web, to), into, -x, throat)?);
    }
    Ok(())
}

/// Where `member`'s axis meets the plane through `point` square to `n`.
pub(crate) fn axis_on(member: &Member, which: MemberEnd, point: DVec3, n: DVec3) -> (DVec3, DVec3) {
    let (end, into) = member.end_of(which);
    let along = into.dot(n);
    let t = if along.abs() > 1e-9 { (point - end).dot(n) / along } else { 0.0 };
    (end + into * t, into)
}

/// The points of a circle of diameter `d` round `c`.
pub(crate) fn ring(c: DVec2, d: f64) -> Vec<DVec2> {
    let n = crate::profile::circle_segments(d / 2.0);
    (0..n).map(|i| c + DVec2::from_angle(std::f64::consts::TAU * i as f64 / n as f64) * (d / 2.0)).collect()
}

/// The box round a member's profile at `at` on its axis, seen from `origin` along `u` and `v`.
fn profile_box(member: &Member, at: DVec3, origin: DVec3, u: DVec3, v: DVec3) -> (DVec2, DVec2) {
    let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for p in member.profile.outer() {
        let c = at + member.axes.x * p.x + member.axes.y * p.y - origin;
        let c = DVec2::new(c.dot(u), c.dot(v));
        lo = lo.min(c);
        hi = hi.max(c);
    }
    (lo, hi)
}

/// Two members in one line: the ends with which they meet, the point where, and the direction
/// from the first into the second.
pub(crate) fn in_line(first: &Member, second: &Member) -> Result<((MemberEnd, MemberEnd), DVec3, DVec3), Refusal> {
    nearly_in_line(first, second, 1e-6)
}

/// As [`in_line`], for two members that turn at most `turn` radians from each other where they
/// meet (the beams of a bent front): the direction is then halfway between theirs.
pub(crate) fn nearly_in_line(first: &Member, second: &Member, turn: f64) -> Result<((MemberEnd, MemberEnd), DVec3, DVec3), Refusal> {
    let ends = [MemberEnd::Start, MemberEnd::End];
    let (e0, e1) = ends
        .iter()
        .flat_map(|&p| ends.iter().map(move |&s| (p, s)))
        .min_by(|&(p1, s1), &(p2, s2)| {
            let d = |p, s| (first.end_of(p).0 - second.end_of(s).0).length();
            d(p1, s1).total_cmp(&d(p2, s2))
        })
        .unwrap();
    let ((q0, into0), (q1, into1)) = (first.end_of(e0), second.end_of(e1));
    if (q0 - q1).length() > JOIN_TOLERANCE {
        return Err(Refusal::NotTouching);
    }
    if into0.cross(into1).length() > turn || into0.dot(into1) > 0.0 {
        return Err(Refusal::NotInLine);
    }
    let along = if turn > 1e-6 { (into1 - into0).normalize() } else { into1 };
    Ok(((e0, e1), (q0 + q1) / 2.0, along))
}

/// As [`in_line`], also for two members drawn with a joint of at most `apart` between their ends (a
/// column on a bed of mortar): the point is then the first's end, and last comes how wide that
/// joint is, zero where they meet.
pub(crate) fn over_a_joint(first: &Member, second: &Member, apart: f64) -> Result<((MemberEnd, MemberEnd), DVec3, DVec3, f64), Refusal> {
    let near = match in_line(first, second) {
        Ok((ends, p, n)) => return Ok((ends, p, n, 0.0)),
        Err(why) => why,
    };
    let ends = [MemberEnd::Start, MemberEnd::End];
    for (e0, e1) in ends.iter().flat_map(|&p| ends.iter().map(move |&s| (p, s))) {
        let ((q0, into0), (q1, n)) = (first.end_of(e0), second.end_of(e1));
        let between = q1 - q0;
        let wide = between.dot(n);
        if into0.cross(n).length() < 1e-6 && into0.dot(n) < 0.0 && wide > 0.0 && wide < apart + 1e-6 && (between - n * wide).length() < JOIN_TOLERANCE {
            return Ok(((e0, e1), q0, n, wide));
        }
    }
    Err(near)
}

/// A splice of two members in one line: each stops a plate's thickness short of where they meet;
/// the two plates, as large as the larger profile and `margin` more on every side, lie against
/// each other; two rows of bolts sit in the margin past the profile's height (an I's flanges),
/// through both plates.
fn splice(first: &Member, second: &Member, plate: &EndPlate, result: &mut JoinResult) -> Result<(), Refusal> {
    let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
    if ![plate.thickness, plate.margin, plate.bolt, plate.hole].into_iter().all(positive) || plate.rows == 0 || plate.hole < plate.bolt {
        return Err(Refusal::NotPositive);
    }
    let ((e0, e1), p, n) = in_line(first, second)?;
    result.trims.push((0, e0, Plane { point: p - n * plate.thickness, normal: n }));
    result.trims.push((1, e1, Plane { point: p + n * plate.thickness, normal: -n }));
    // u: up the first's profile, so the bolts sit past its flanges; v across it
    let u = first.axes.y;
    let v = n.cross(u);
    let (lo0, hi0) = profile_box(first, p, p, u, v);
    let (lo1, hi1) = profile_box(second, p, p, u, v);
    let (lo, hi) = (lo0.min(lo1), hi0.max(hi1));
    let half = plate.margin / 2.0;
    if half - plate.hole / 2.0 <= crate::LINEAR_TOLERANCE || hi.y - lo.y <= plate.hole {
        return Err(Refusal::BoltsDoNotFit);
    }
    let across: Vec<f64> = if plate.rows == 1 {
        vec![(lo.y + hi.y) / 2.0]
    } else {
        let (from, to) = (lo.y + plate.hole, hi.y - plate.hole);
        if to - from < (plate.rows - 1) as f64 * plate.hole * 1.5 {
            return Err(Refusal::BoltsDoNotFit);
        }
        (0..plate.rows).map(|k| from + (to - from) * k as f64 / (plate.rows - 1) as f64).collect()
    };
    let spots: Vec<DVec2> = [lo.x - half, hi.x + half].into_iter().flat_map(|a| across.iter().map(move |&b| DVec2::new(a, b))).collect();
    let (plo, phi) = (lo - DVec2::splat(plate.margin), hi + DVec2::splat(plate.margin));
    let outline = vec![plo, DVec2::new(phi.x, plo.y), phi, DVec2::new(plo.x, phi.y)];
    let holes: Vec<Vec<DVec2>> = spots.iter().map(|&c| ring(c, plate.hole)).collect();
    let steel = || Some(STEEL.to_string());
    let outline = Profile::new(outline, holes)?;
    for from in [p - n * plate.thickness, p] {
        result.parts.push(PartSolid { class: "IfcPlate", solid: Solid::extrude(&outline, &Axes::new(from, u, n)?, plate.thickness)?, material: steel() });
    }
    for c in spots {
        result.bolted(plate.bolt, p + u * c.x + v * c.y, n, -plate.thickness, plate.thickness)?;
    }
    // each member welded to its own plate
    let (at, into) = axis_on(first, e0, p - n * plate.thickness, n);
    end_welds(first, at, into, plate.weld, &mut result.parts)?;
    let (at, into) = axis_on(second, e1, p + n * plate.thickness, n);
    end_welds(second, at, into, plate.weld, &mut result.parts)?;
    Ok(())
}

/// A base plate under `second` (a column) where it stands on `first`: in one line with it (on a
/// pile, a column below) or on its side (on a foundation beam). The column stops the grout and
/// the plate short of the first; the plate, the column's profile and `margin` more on every side,
/// lies on a bed of grout as large as it; four anchors in its corners reach `length` into the
/// first and past the plate for their nuts.
fn base_plate(first: &Member, second: &Member, plate: &BasePlate, result: &mut JoinResult) -> Result<(), Refusal> {
    let positive = |v: f64| v.is_finite() && v > crate::LINEAR_TOLERANCE;
    if ![plate.thickness, plate.margin, plate.grout, plate.bolt, plate.hole, plate.length].into_iter().all(positive) || plate.hole < plate.bolt {
        return Err(Refusal::NotPositive);
    }
    // where the column meets what it stands on, and the direction from there into the column
    let (which, foot, n) = match in_line(first, second) {
        Ok(((_, e1), p, n)) => (e1, p, n),
        Err(Refusal::NotInLine) | Err(Refusal::NotTouching) => {
            let (which, face) = butt(first, second)?;
            (which, face.point, -face.normal)
        }
        Err(other) => return Err(other),
    };
    let half = plate.margin / 2.0;
    if half - plate.hole / 2.0 <= crate::LINEAR_TOLERANCE {
        return Err(Refusal::BoltsDoNotFit);
    }
    let lift = plate.grout + plate.thickness;
    result.trims.push((1, which, Plane { point: foot + n * lift, normal: -n }));
    let u = (second.axes.x - n * second.axes.x.dot(n)).try_normalize().ok_or(Refusal::Parallel)?;
    let v = n.cross(u);
    let (end, _) = second.end_of(which);
    let (lo, hi) = profile_box(second, end, foot, u, v);
    let (plo, phi) = (lo - DVec2::splat(plate.margin), hi + DVec2::splat(plate.margin));
    let outline = vec![plo, DVec2::new(phi.x, plo.y), phi, DVec2::new(plo.x, phi.y)];
    let spots = [DVec2::new(plo.x + half, plo.y + half), DVec2::new(phi.x - half, plo.y + half), DVec2::new(phi.x - half, phi.y - half), DVec2::new(plo.x + half, phi.y - half)];
    let holes: Vec<Vec<DVec2>> = spots.iter().map(|&c| ring(c, plate.hole)).collect();
    let steel = || Some(STEEL.to_string());
    result.parts.push(PartSolid { class: "IfcPlate", solid: Solid::extrude(&Profile::new(outline.clone(), holes)?, &Axes::new(foot + n * plate.grout, u, n)?, plate.thickness)?, material: steel() });
    result.parts.push(PartSolid { class: "IfcBuildingElementPart", solid: Solid::extrude(&Profile::new(outline, Vec::new())?, &Axes::new(foot, u, n)?, plate.grout)?, material: Some(GROUT.to_string()) });
    for c in spots {
        let at = foot + u * c.x + v * c.y;
        match bolt::anchor(plate.bolt, plate.length, lift, Grade::default(), true) {
            Some(b) => result.fasten(b, at, n, -plate.length, lift)?,
            None => result.rod(plate.bolt, at, n, -plate.length, lift + BOLT_OUT)?,
        }
    }
    // the column welded to its plate
    let (at, into) = axis_on(second, which, foot + n * lift, n);
    end_welds(second, at, into, plate.weld, &mut result.parts)?;
    Ok(())
}

/// A bend between `first` and `second`, whose nearest ends meet: both stop where the bend's arc
/// leaves their axis, and the fitting is the first's profile turned along the arc: one body, its
/// sections as large as the runs they meet. `body`: the profiles it is made with at the first and
/// at the second, which are those of the runs, or of the insulation round them (see [`wrapping`]).
fn bend(first: &Member, second: &Member, b: &Bend, body: [&Profile; 2], result: &mut JoinResult) -> Result<(), Refusal> {
    if !(b.radius.is_finite() && b.radius >= 0.5) {
        return Err(Refusal::NotPositive);
    }
    let ((e0, e1), _) = mitre(first, second)?;
    let ((q0, into0), (q1, into1)) = (first.end_of(e0), second.end_of(e1));
    let corner = (q0 + q1) / 2.0;
    // the way the flow turns: from along the first (towards the corner) to along the second
    let (from, to) = (-into0, into1);
    let turn = from.dot(to).clamp(-1.0, 1.0).acos();
    let axis = from.cross(to).try_normalize().ok_or(Refusal::Parallel)?;
    // towards the inside of the bend, square to the first
    let inward = axis.cross(from);
    let across = DVec2::new(inward.dot(first.axes.x), inward.dot(first.axes.y));
    let size = first.profile.support(across) + first.profile.support(-across);
    let radius = b.radius * size;
    let tangent = radius * (turn / 2.0).tan();
    if tangent >= first.length - crate::LINEAR_TOLERANCE || tangent >= second.length - crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    let (t0, t1) = (corner + into0 * tangent, corner + into1 * tangent);
    // Keep the nominal curve and add an integral reducer on its outlet.
    // The outlet run must stop at the far end of that reducer.
    let mut outlet = t1;
    if first.profile != second.profile && b.role != crate::LinearRole::CableTray {
        let length = Transition::of(b.role).length.min(0.5 * (second.length - tangent));
        if length < crate::LINEAR_TOLERANCE { return Err(Refusal::TooShortForFitting); }
        outlet += to * length;
        let x = glam::DQuat::from_axis_angle(axis, turn) * first.axes.x;
        let inlet = Member { axes: Axes::new(t1, x, to)?, length, profile: body[0].clone() };
        transition_body(&inlet, &Member { profile: body[1].clone(), ..second.clone() }, (t1, outlet, to), &Offset::sections(None), b.role, result)?;
    }
    result.trims.push((0, e0, Plane { point: t0, normal: from }));
    result.trims.push((1, e1, Plane { point: outlet, normal: -to }));
    let centre = t0 + inward * radius;
    // the profile keeps the side it shows in the first member: its frame runs with the member
    let with = e0 == MemberEnd::End;
    let solid = revolved(body[0], &Axes { origin: t0, ..first.axes }, with, centre, axis, &b.make.sections(turn))?;
    result.parts.push(PartSolid { class: b.role.fitting_class(), solid, material: None });
    Ok(())
}

/// `profile` in the frame `at` turned round the line through `centre` along `axis`: one closed
/// body with a flat section at each of `at_turns` (see [`BendMake::sections`]). `with`: the turn sets off
/// along the frame's `z`, else against it. What of the profile lies on the axis stays where it
/// is, so a bend whose inner side is a sharp corner closes there; a profile that reaches past the
/// axis is refused.
fn revolved(profile: &Profile, at: &Axes, with: bool, centre: DVec3, axis: DVec3, at_turns: &[(f64, f64)]) -> Result<Solid, Refusal> {
    let steps = at_turns.len() - 1;
    let outwards = (at.origin - centre).try_normalize().ok_or(Refusal::Degenerate)?;
    let mut positions: Vec<DVec3> = Vec::new();
    // per ring of the profile and per section, the number of each of its points
    let mut rings: Vec<Vec<Vec<u32>>> = Vec::new();
    for (k, ring) in std::iter::once(profile.outer()).chain(profile.holes().iter().map(|h| &h[..])).enumerate() {
        // the outline runs round to the left as seen along the turn, a hole to the right
        let area: f64 = (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum();
        let forward = (area > 0.0) == ((k == 0) == with);
        let ring: Vec<DVec2> = if forward { ring.to_vec() } else { ring.iter().rev().copied().collect() };
        let mut sections = vec![Vec::with_capacity(ring.len()); steps + 1];
        for q in ring {
            let from = at.origin + at.x * q.x + at.y * q.y - centre;
            let out = from.dot(outwards);
            if out < -crate::LINEAR_TOLERANCE {
                return Err(Refusal::NotPositive);
            }
            let still = out < crate::LINEAR_TOLERANCE;
            for (s, section) in sections.iter_mut().enumerate() {
                if s > 0 && still {
                    section.push(positions.len() as u32 - 1);
                    continue;
                }
                section.push(positions.len() as u32);
                let (turn, farther) = at_turns[s];
                positions.push(centre + glam::DQuat::from_axis_angle(axis, turn) * (from + outwards * (out * (farther - 1.0))));
            }
        }
        rings.push(sections);
    }
    let mut faces = vec![
        Face { rings: rings.iter().map(|sections| sections[0].iter().rev().copied().collect()).collect() },
        Face { rings: rings.iter().map(|sections| sections[steps].clone()).collect() },
    ];
    for sections in &rings {
        for pair in sections.windows(2) {
            let (here, next) = (&pair[0], &pair[1]);
            for i in 0..here.len() {
                let j = (i + 1) % here.len();
                // (an edge on the axis makes no side, a point on it a side of three)
                let mut side = vec![here[i], here[j], next[j], next[i]];
                side.dedup();
                if side.len() > 1 && side.first() == side.last() {
                    side.pop();
                }
                if side.len() >= 3 {
                    faces.push(Face { rings: vec![side] });
                }
            }
        }
    }
    let solid = Solid { positions, faces };
    solid.check()?;
    Ok(solid)
}

/// A tee between `first` (which runs through) and `second`, which ends on its side: the second
/// stops `length` short of the first's face, and the fitting's branch, of the second's profile,
/// reaches from that face to the second's end. Between two hollow profiles the first has a hole
/// where the branch leaves it, as wide as the branch is inside.
fn tee(first: &Member, second: &Member, t: &Tee, result: &mut JoinResult) -> Result<(), Refusal> {
    if !(t.length.is_finite() && t.length > crate::LINEAR_TOLERANCE) {
        return Err(Refusal::NotPositive);
    }
    let (which, face) = butt(first, second)?;
    let (_, into) = second.end_of(which);
    if t.make != TeeMake::Straight && into.dot(-face.normal) > 1.0 - 1e-9 {
        if t.length >= second.length - crate::LINEAR_TOLERANCE {
            return Err(Refusal::TooShortForFitting);
        }
        result.trims.push((1, which, Plane { point: face.point - face.normal * t.length, normal: face.normal }));
        return branch(first, second, t, (which, face.point), result);
    }
    if let ([_], [bore]) = (first.profile.holes(), second.profile.holes()) {
        // through the one wall: from the axis of the first to past its face
        let (_, axis, n) = butt_frame(first, second)?;
        let bore = Profile::new(bore.clone(), Vec::new())?;
        let (from, to) = (Plane { point: axis, normal: -n }, Plane { point: face.point + n * (t.length / 2.0), normal: n });
        let hole = match which {
            MemberEnd::Start => Solid::sweep_between(&bore, &second.axes, from, to),
            MemberEnd::End => Solid::sweep_between(&bore, &second.axes, to, from),
        }?;
        result.removals.push((0, hole));
    }
    // along the branch, from the face outwards: how far its axis is from the face to its stop
    let slant = (-face.normal).dot(into).abs().max(1e-9);
    let stop = Plane { point: face.point - face.normal * t.length, normal: face.normal };
    if t.length / slant >= second.length - crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    result.trims.push((1, which, stop));
    // A tangent plane leaves the sides of a branch floating off a round
    // main. Extend the socket to the axis plane for a closed visual joint.
    let rim=first.profile.outer();
    let radius=first.radius();
    let round=rim.len()>=8 && rim.iter().all(|p| (p.length()-radius).abs()<radius*1e-5);
    let point=if round {face.point + face.normal*radius} else {face.point};
    let inner = Plane { point, normal: face.normal };
    let outer = Plane { point: stop.point, normal: -stop.normal };
    let solid = match which {
        MemberEnd::Start => Solid::sweep_between(&second.profile, &second.axes, inner, outer),
        MemberEnd::End => Solid::sweep_between(&second.profile, &second.axes, outer, inner),
    }?;
    result.parts.push(PartSolid { class: t.role.fitting_class(), solid, material: None });
    Ok(())
}

/// The branch of a tee that is not straight, square to `first`, from its face (`at`) to where the
/// second's `end` stops, and the hole in the first under it.
fn branch(first: &Member, second: &Member, t: &Tee, (end, at): (MemberEnd, DVec3), result: &mut JoinResult) -> Result<(), Refusal> {
    let (q, out) = second.end_of(end);
    let middle = q + out * (at - q).dot(out);
    let along = if t.turned { -first.axes.z } else { first.axes.z };
    let across = out.cross(along);
    // how far the middle of the branch lies beside the middle of the run, and how wide that is
    let beside = (middle - at).dot(across);
    let side = DVec2::new(across.dot(first.axes.x), across.dot(first.axes.y));
    let width = |ring: &[DVec2]| ring.iter().map(|p| p.dot(side).abs()).fold(0.0, f64::max);
    let radius = first.radius();
    let rim = first.profile.outer();
    let round = rim.len() >= 8 && rim.iter().all(|p| (p.length() - radius).abs() < radius * 1e-5);
    // how far the face of a round run lies below its top, at a place across it
    let below = |v: f64| if round { radius - (radius * radius - (v + beside).powi(2)).max(0.0).sqrt() } else { 0.0 };
    // a ring of the branch's profile, round to the left as seen from its run: along and across
    let flat = |ring: &[DVec2]| -> Vec<DVec2> {
        let mut ring: Vec<DVec2> = ring.iter().map(|q| second.axes.x * q.x + second.axes.y * q.y).map(|d| DVec2::new(d.dot(along), d.dot(across))).collect();
        if (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>() < 0.0 {
            ring.reverse();
        }
        ring
    };
    // the same ring where it stands on the run, no wider than `limit` allows
    let foot = |ring: &[DVec2], limit: f64| -> Vec<DVec2> {
        let far = ring.iter().fold(DVec2::splat(1e-9), |far, p| far.max(p.abs()));
        let grown = |p: DVec2, by: f64| {
            let wide = p + p / far * by;
            let most = limit.max((p.y + beside).abs());
            DVec2::new(wide.x, (wide.y + beside).clamp(-most, most) - beside)
        };
        ring.iter()
            .map(|&p| match t.make {
                TeeMake::Straight => p,
                TeeMake::Saddle => grown(p, COLLAR.0),
                TeeMake::Cone => grown(p, t.length / 2.0),
                TeeMake::Shoe => p + DVec2::X * (t.length * (p.x / far.x).max(0.0)),
                TeeMake::Wye => p + DVec2::X * (t.length + below(p.y)),
            })
            .collect()
    };
    let outer = flat(second.profile.outer());
    let base = foot(&outer, width(rim));
    // it has to stand on the run
    let start = (middle - first.start()).dot(first.axes.z);
    let reach = base.iter().map(|p| start + along.dot(first.axes.z) * p.x);
    if reach.clone().fold(f64::INFINITY, f64::min) < -crate::LINEAR_TOLERANCE || reach.fold(f64::NEG_INFINITY, f64::max) > first.length + crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    // each ring from the run to the end of the branch: its places, and how high they lie
    type Section = Vec<(DVec2, f64)>;
    let on_run = |ring: &[DVec2], height: f64| -> Section { ring.iter().map(|&p| (p, height - below(p.y))).collect() };
    let level = |ring: &[DVec2], height: f64| -> Section { ring.iter().map(|&p| (p, height)).collect() };
    let collar = COLLAR.1.min(t.length / 2.0);
    let mut rings: Vec<Vec<Section>> = vec![if t.make == TeeMake::Saddle {
        vec![on_run(&base, 0.0), on_run(&base, collar), on_run(&outer, collar), level(&outer, t.length)]
    } else {
        vec![on_run(&base, 0.0), level(&outer, t.length)]
    }];
    for hole in second.profile.holes() {
        let hole = flat(hole);
        // (the collar of a saddle lies round the branch only)
        let inner = if t.make == TeeMake::Saddle { hole.clone() } else { foot(&hole, first.profile.holes().first().map_or(f64::INFINITY, |h| width(h))) };
        if let ([_], [_]) = (first.profile.holes(), second.profile.holes()) {
            // through the one wall: from the axis of the first to past its face
            let axes = Axes::new(middle, along, out)?;
            let depth = (at - first.start()).dot(out);
            let (from, to) = (Plane { point: middle - out * depth, normal: -out }, Plane { point: middle + out * (t.length / 2.0), normal: out });
            result.removals.push((0, Solid::sweep_between(&Profile::new(inner.clone(), Vec::new())?, &axes, from, to)?));
        }
        rings.push(vec![on_run(&inner, 0.0), level(&hole, t.length)]);
    }
    let mut positions: Vec<DVec3> = Vec::new();
    let mut faces = vec![Face { rings: Vec::new() }, Face { rings: Vec::new() }];
    for (k, mut sections) in rings.into_iter().enumerate() {
        if k > 0 {
            // a hole runs round the other way
            sections.iter_mut().for_each(|s| s.reverse());
        }
        let (first, n) = (positions.len() as u32, sections[0].len() as u32);
        let top = first + n * (sections.len() as u32 - 1);
        faces[0].rings.push((first..first + n).rev().collect());
        faces[1].rings.push((top..top + n).collect());
        for section in 0..sections.len() as u32 - 1 {
            for i in 0..n {
                let (a, b) = (first + n * section + i, first + n * section + (i + 1) % n);
                faces.push(Face { rings: vec![vec![a, b, b + n]] });
                faces.push(Face { rings: vec![vec![a, b + n, a + n]] });
            }
        }
        positions.extend(sections.iter().flatten().map(|(p, height)| middle + along * p.x + across * p.y + out * *height));
    }
    let solid = Solid { positions, faces };
    solid.check()?;
    result.parts.push(PartSolid { class: t.role.fitting_class(), solid, material: None });
    Ok(())
}

/// A transition between `first` and `second`, which lie in one line and whose nearest ends meet:
/// each stops half the fitting's length short, and the fitting goes from the outline of the first
/// to that of the second. It is hollow when both profiles are (one hole each); else solid.
fn transition(first: &Member, second: &Member, t: &Transition, result: &mut JoinResult) -> Result<(), Refusal> {
    if !(t.length.is_finite() && t.length > crate::LINEAR_TOLERANCE) {
        return Err(Refusal::NotPositive);
    }
    if let Some(offset) = t.offset {
        return offset_piece(first, second, t, offset, result);
    }
    let ends = [MemberEnd::Start, MemberEnd::End];
    let (e0, e1) = ends
        .iter()
        .flat_map(|&p| ends.iter().map(move |&s| (p, s)))
        .min_by(|&(p1, s1), &(p2, s2)| {
            let d = |p, s| (first.end_of(p).0 - second.end_of(s).0).length();
            d(p1, s1).total_cmp(&d(p2, s2))
        })
        .ok_or(Refusal::TwoMembers)?;
    let ((q0, into0), (q1, into1)) = (first.end_of(e0), second.end_of(e1));
    if q0.distance(q1) > JOIN_TOLERANCE {
        return Err(Refusal::NotTouching);
    }
    // in one line, running away from each other
    if into0.cross(into1).length() > 1e-6 || into0.dot(into1) > 0.0 {
        return Err(Refusal::NotInLine);
    }
    let half = t.length / 2.0;
    if half >= first.length - crate::LINEAR_TOLERANCE || half >= second.length - crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    let along = -into0;
    let (t0, t1) = (q0 + into0 * half, q1 + into1 * half);
    result.trims.push((0, e0, Plane { point: t0, normal: along }));
    result.trims.push((1, e1, Plane { point: t1, normal: -along }));
    transition_body(first, second, (t0, t1, along), &Offset::sections(None), t.role, result)
}

/// A coupling: a sleeve round the ends of two members that lie in one line and have one outline
/// there. Each member is cut where it ends already, so it stays as long as it is drawn and its
/// end is one that a fitting holds.
fn coupling(first: &Member, second: &Member, c: &Coupling, result: &mut JoinResult) -> Result<(), Refusal> {
    if !(c.length.is_finite() && c.length > crate::LINEAR_TOLERANCE) {
        return Err(Refusal::NotPositive);
    }
    let (e0, e1) = nearest_ends(first, second);
    let ((q0, into0), (q1, into1)) = (first.end_of(e0), second.end_of(e1));
    if q0.distance(q1) > JOIN_TOLERANCE {
        return Err(Refusal::NotTouching);
    }
    // in one line, running away from each other
    if into0.cross(into1).length() > 1e-6 || into0.dot(into1) > 0.0 || !one_outline(first, second) {
        return Err(Refusal::NotInLine);
    }
    let half = c.length / 2.0;
    if half >= first.length - crate::LINEAR_TOLERANCE || half >= second.length - crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    result.trims.push((0, e0, first.square_end(e0)));
    result.trims.push((1, e1, second.square_end(e1)));
    let (sleeve, along) = (wrapped(first, COLLAR.1)?, first.axes.z);
    let solid = Solid::sweep_between(&sleeve.profile, &first.axes, Plane { point: q0 - along * half, normal: -along }, Plane { point: q0 + along * half, normal: along })?;
    result.parts.push(PartSolid { class: c.role.fitting_class(), solid, material: None });
    Ok(())
}

/// The ends of `first` and `second` that lie nearest each other.
fn nearest_ends(first: &Member, second: &Member) -> (MemberEnd, MemberEnd) {
    let apart = |p: MemberEnd, s: MemberEnd| first.end_of(p).0.distance(second.end_of(s).0);
    let mut nearest = (MemberEnd::Start, MemberEnd::Start);
    for (p, s) in [(MemberEnd::Start, MemberEnd::End), (MemberEnd::End, MemberEnd::Start), (MemberEnd::End, MemberEnd::End)] {
        if apart(p, s) < apart(nearest.0, nearest.1) {
            nearest = (p, s);
        }
    }
    nearest
}

/// Whether two members in one line show the same outline across it, however each of them is drawn
/// and turned: the corners of the one lie on the outline of the other.
fn one_outline(first: &Member, second: &Member) -> bool {
    let ring = |m: &Member| m.profile.outer().iter().map(|q| m.axes.x * q.x + m.axes.y * q.y).collect::<Vec<DVec3>>();
    let on = |corners: &[DVec3], of: &[DVec3]| corners.iter().all(|q| (0..of.len()).any(|i| to_segment(*q, of[i], of[(i + 1) % of.len()]) <= JOIN_TOLERANCE));
    let (a, b) = (ring(first), ring(second));
    on(&a, &b) && on(&b, &a)
}

/// A transition between two runs beside each other: it bridges what lies between their ends, and
/// takes a piece of each where that is less than its length. Its length is never less than how
/// far aside it goes, so it slants 45° at most.
fn offset_piece(first: &Member, second: &Member, t: &Transition, offset: Offset, result: &mut JoinResult) -> Result<(), Refusal> {
    let line = |m: &Member| (m.end_of(MemberEnd::Start).0, m.end_of(MemberEnd::End).0);
    let (a, b) = (line(first), line(second));
    if (a.1 - a.0).cross(b.1 - b.0).length() > 1e-6 * first.length * second.length {
        return Err(Refusal::NotInLine);
    }
    let (e0, e1) = offset_ends(a, b).ok_or(Refusal::NotTouching)?;
    let ((q0, into0), (q1, into1)) = (first.end_of(e0), second.end_of(e1));
    let along = -into0;
    let between = (q1 - q0).dot(along);
    let aside = (q1 - q0 - along * between).length();
    let length = t.length.max(aside).max(between);
    let taken = (length - between) / 2.0;
    if taken >= first.length - crate::LINEAR_TOLERANCE || taken >= second.length - crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    let (t0, t1) = (q0 + into0 * taken, q1 + into1 * taken);
    result.trims.push((0, e0, Plane { point: t0, normal: along }));
    result.trims.push((1, e1, Plane { point: t1, normal: -along }));
    transition_body(first, second, (t0, t1, along), &Offset::sections(Some(offset)), t.role, result)
}

/// Also used by a reducing elbow. From the face at `t0` to the one at `t1`, both square to
/// `along`, over `sections` (see [`Offset::sections`]). The axes of both profiles are taken at
/// the actual mating faces, independent of which way each run was drawn.
fn transition_body(first: &Member, second: &Member, (t0, t1, along): (DVec3, DVec3, DVec3), sections: &[(f64, f64)], role: crate::LinearRole, result: &mut JoinResult) -> Result<(), Refusal> {
    let frame = Axes::new(t0, first.axes.x, along)?;
    let far = (t1 - t0).dot(along);
    if far < crate::LINEAR_TOLERANCE {
        return Err(Refusal::TooShortForFitting);
    }
    let aside = t1 - t0 - along * far;
    // the directions its sides go by: all round, and the corners of both profiles
    let step = std::f64::consts::TAU / TRANSITION_SIDES as f64;
    let mut round: Vec<f64> = (0..TRANSITION_SIDES).map(|k| step * k as f64).collect();
    for m in [first, second] {
        for ring in std::iter::once(m.profile.outer()).chain(m.profile.holes().iter().map(|h| &h[..])).filter(|ring| ring.len() < TRANSITION_SIDES / 2) {
            for q in ring {
                let dir = m.axes.x * q.x + m.axes.y * q.y;
                round.push(dir.dot(frame.y).atan2(dir.dot(frame.x)).rem_euclid(std::f64::consts::TAU));
            }
        }
    }
    round.sort_by(f64::total_cmp);
    round.dedup_by(|a, b| *a - *b < 1e-6);
    // an open profile (a cable tray) does not reach every way: its outline goes over into the
    // other's point by point, where both have as many
    let open = |m: &Member| round.iter().any(|angle| {
        let d = DVec2::from_angle(*angle);
        let dir = frame.x * d.x + frame.y * d.y;
        reach(m.profile.outer(), DVec2::new(dir.dot(m.axes.x), dir.dot(m.axes.y))).is_none()
    });
    let by_point = (open(first) || open(second)) && first.profile.holes().is_empty() && second.profile.holes().is_empty();
    // how far a ring of a member's profile reaches each way
    let ring = |m: &Member, outline: &[DVec2]| -> Result<Vec<DVec3>, Refusal> {
        round
            .iter()
            .map(|angle| {
                let d = DVec2::from_angle(*angle);
                let dir = frame.x * d.x + frame.y * d.y;
                let own = DVec2::new(dir.dot(m.axes.x), dir.dot(m.axes.y));
                Ok(dir * reach(outline, own).ok_or(Refusal::Degenerate)?)
            })
            .collect()
    };
    let mut outlines = vec![if by_point { point_by_point(first, second, along)? } else { (ring(first, first.profile.outer())?, ring(second, second.profile.outer())?) }];
    if let ([h0], [h1]) = (first.profile.holes(), second.profile.holes()) {
        outlines.push((ring(first, h0)?, ring(second, h1)?));
    }
    let n = outlines[0].0.len() as u32;
    let last = sections.len() as u32 - 1;
    let mut positions = Vec::with_capacity(outlines.len() * sections.len() * n as usize);
    let mut rings: Vec<Vec<u32>> = Vec::new();
    for (from, to) in &outlines {
        // (a hole runs round the other way)
        let start = positions.len() as u32;
        rings.push(if rings.is_empty() { (start..start + n).collect() } else { (start..start + n).rev().collect() });
        for (s, out) in sections {
            let at = t0 + along * (far * s) + aside * *out;
            positions.extend(from.iter().zip(to).map(|(a, b)| at + a.lerp(*b, *s)));
        }
    }
    // point i of a ring lies at the first's end, i + n * last at the second's
    let mut faces = vec![
        Face { rings: rings.iter().map(|r| r.iter().rev().copied().collect()).collect() },
        Face { rings: rings.iter().map(|r| r.iter().map(|i| i + n * last).collect()).collect() },
    ];
    for r in &rings {
        for section in 0..last {
            for k in 0..r.len() {
                let (a, b) = (r[k] + n * section, r[(k + 1) % r.len()] + n * section);
                faces.push(Face { rings: vec![vec![a, b, b + n]] });
                faces.push(Face { rings: vec![vec![a, b + n, a + n]] });
            }
        }
    }
    let solid = Solid { positions, faces };
    solid.check()?;
    result.parts.push(PartSolid { class: role.fitting_class(), solid, material: None });
    Ok(())
}

/// The outlines of two members from their axes, counter-clockwise seen against `along`, each point
/// of the one beside the point of the other it goes over into.
fn point_by_point(first: &Member, second: &Member, along: DVec3) -> Result<(Vec<DVec3>, Vec<DVec3>), Refusal> {
    let outline = |m: &Member| {
        let mut points: Vec<DVec3> = m.profile.outer().iter().map(|q| m.axes.x * q.x + m.axes.y * q.y).collect();
        if m.axes.z.dot(along) < 0.0 {
            points.reverse();
        }
        points
    };
    let (a, mut b) = (outline(first), outline(second));
    if a.len() != b.len() {
        return Err(Refusal::Degenerate);
    }
    // the point to begin with is the one that brings the two nearest to each other
    let apart = |by: usize| -> f64 { a.iter().zip(b.iter().cycle().skip(by)).map(|(p, q)| p.distance_squared(*q)).sum() };
    let by = (0..b.len()).min_by(|x, y| apart(*x).total_cmp(&apart(*y))).ok_or(Refusal::Degenerate)?;
    b.rotate_left(by);
    Ok((a, b))
}

/// How far `outline` reaches from the origin in direction `dir` (a unit vector): the farthest
/// point of it on that ray.
fn reach(outline: &[DVec2], dir: DVec2) -> Option<f64> {
    let mut best: Option<f64> = None;
    for k in 0..outline.len() {
        let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
        let edge = b - a;
        let den = dir.perp_dot(edge);
        if den.abs() < 1e-12 {
            continue;
        }
        let (along, on) = (a.perp_dot(edge) / den, a.perp_dot(dir) / den);
        if along > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&on) {
            best = Some(best.map_or(along, |b| b.max(along)));
        }
    }
    best
}

/// A member's body as its joins leave it: its profile swept between its trims (its own square
/// ends where none), its additions united with it and its removals taken out.
pub fn finish(member: &Member, start: Option<Plane>, end: Option<Plane>, additions: &[Solid], removals: &[Solid]) -> Result<Solid, Refusal> {
    let mut body = Solid::sweep_between(
        &member.profile,
        &member.axes,
        start.unwrap_or(member.square_end(MemberEnd::Start)),
        end.unwrap_or(member.square_end(MemberEnd::End)),
    )?;
    for a in additions {
        body = boolean(&body, a, BooleanOp::Union)?;
    }
    for r in removals {
        body = taken_out(&body, r)?;
    }
    Ok(body)
}

/// `body` without `tool` (see [`firmly`]).
pub(crate) fn taken_out(body: &Solid, tool: &Solid) -> Result<Solid, Refusal> {
    firmly(boolean, body, tool, BooleanOp::Difference)
}

/// `op` of `body` and `tool`, as `boolean` makes it. Where the two lie so that a rounded point falls on another edge and
/// the result does not close, the tool is tried a hundredth of a millimetre aside: less than any
/// shop cuts to, and enough to take the point off the edge.
pub(crate) fn firmly(boolean: impl Fn(&Solid, &Solid, BooleanOp) -> Result<Solid, Refusal>, body: &Solid, tool: &Solid, op: BooleanOp) -> Result<Solid, Refusal> {
    const ASIDE: [DVec3; 6] = [
        DVec3::new(1.3e-5, 0.7e-5, 0.9e-5),
        DVec3::new(-0.9e-5, 1.1e-5, -1.3e-5),
        DVec3::new(0.6e-5, -1.7e-5, 1.9e-5),
        DVec3::new(-2.3e-5, -1.9e-5, 0.7e-5),
        DVec3::new(2.9e-5, 2.3e-5, -2.1e-5),
        DVec3::new(-3.7e-5, 3.1e-5, 4.1e-5),
    ];
    match boolean(body, tool, op) {
        Err(Refusal::BooleanFailed) => ASIDE.iter().find_map(|by| boolean(body, &tool.translated(*by), op).ok()).ok_or(Refusal::BooleanFailed),
        made => made,
    }
}

pub use crate::predicates::to_segment;

/// A butt joint: the end of `secondary` nearest `primary` stops at the primary's face, the plane
/// along the primary at the reach of its profile towards the secondary.
pub(crate) fn butt(primary: &Member, secondary: &Member) -> Result<(MemberEnd, Plane), Refusal> {
    let (which, foot, n) = butt_frame(primary, secondary)?;
    let axes = &primary.axes;
    let reach = primary.profile.support(DVec2::new(n.dot(axes.x), n.dot(axes.y)));
    Ok((which, Plane { point: foot + n * reach, normal: -n }))
}

/// Where a butt of `secondary` against `primary` lies: the secondary's end nearest the primary,
/// the point of the primary's axis nearest that end, and the direction from there towards the
/// secondary, square to the primary.
pub(crate) fn butt_frame(primary: &Member, secondary: &Member) -> Result<(MemberEnd, DVec3, DVec3), Refusal> {
    let axes = &primary.axes;
    let (a, b) = (primary.start(), primary.end());
    let which = if to_segment(secondary.start(), a, b) <= to_segment(secondary.end(), a, b) { MemberEnd::Start } else { MemberEnd::End };
    let (q, into) = secondary.end_of(which);
    if into.cross(axes.z).length() < 1e-6 {
        return Err(Refusal::Parallel);
    }
    // the direction from the primary's axis towards the secondary, square to the primary
    let n = (into - axes.z * into.dot(axes.z)).try_normalize().ok_or(Refusal::Parallel)?;
    let radius = primary.radius();
    if to_segment(q, a - axes.z * radius, b + axes.z * radius) > radius + JOIN_TOLERANCE {
        return Err(Refusal::NotTouching);
    }
    let foot = a + axes.z * (q - a).dot(axes.z);
    Ok((which, foot, n))
}

/// How far `outline` (a profile's outer outline) reaches in direction `n2` along the line across
/// it at `s` along `e2` (both in the profile's plane, square to each other); `None` where the
/// line misses it.
fn outline_reach(outline: &[DVec2], n2: DVec2, e2: DVec2, s: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for k in 0..outline.len() {
        let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
        let (ea, eb) = (a.dot(e2), b.dot(e2));
        let hits: Vec<f64> = if (ea - eb).abs() < 1e-15 {
            if (ea - s).abs() < 1e-12 { vec![a.dot(n2), b.dot(n2)] } else { Vec::new() }
        } else if (s - ea) * (s - eb) <= 0.0 {
            vec![(a + (b - a) * ((s - ea) / (eb - ea))).dot(n2)]
        } else {
            Vec::new()
        };
        for h in hits {
            best = Some(best.map_or(h, |b: f64| b.max(h)));
        }
    }
    best
}

/// The face of `primary` that a butt of `secondary` to its profile meets, seen along the primary:
/// the secondary's end, the foot on the primary's axis, the direction from there towards the
/// secondary and the one across, the primary's outline in its own plane with those two directions
/// in that plane, and the strip (from `lo` to `hi` across) the secondary's section covers.
pub(crate) struct ProfileFace<'a> {
    which: MemberEnd,
    foot: DVec3,
    n: DVec3,
    outline: &'a [DVec2],
    n2: DVec2,
    e2: DVec2,
    lo: f64,
    hi: f64,
}

impl<'a> ProfileFace<'a> {
    pub(crate) fn of(primary: &'a Member, secondary: &Member) -> Result<Self, Refusal> {
        let (which, foot, n) = butt_frame(primary, secondary)?;
        let axes = &primary.axes;
        // across: square to the primary and to n; in the primary's profile plane, n and across
        let across = n.cross(axes.z);
        let in_plane = |v: DVec3| DVec2::new(v.dot(axes.x), v.dot(axes.y));
        let (end, _) = secondary.end_of(which);
        let (lo, hi) = secondary
            .profile
            .outer()
            .iter()
            .map(|p| (end + secondary.axes.x * p.x + secondary.axes.y * p.y - foot).dot(across))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| (lo.min(s), hi.max(s)));
        Ok(Self { which, foot, n, outline: primary.profile.outer(), n2: in_plane(n), e2: in_plane(across), lo, hi })
    }

    /// How far the outline reaches towards the secondary along the line across at `s`.
    pub(crate) fn surface(&self, s: f64) -> Option<f64> {
        outline_reach(self.outline, self.n2, self.e2, s)
    }

    /// The least and the greatest reach of the surface over the strip. It is straight between the
    /// outline's corners: they lie at the strip's sides or just beside a corner.
    fn depths(&self) -> (f64, f64) {
        let step = 1e-9;
        let mut at: Vec<f64> = vec![self.lo, self.hi];
        for v in self.outline {
            let s = v.dot(self.e2);
            if s > self.lo && s < self.hi {
                at.extend([s - step, s, s + step].into_iter().map(|s| s.clamp(self.lo, self.hi)));
            }
        }
        let depths: Vec<f64> = at.into_iter().filter_map(|s| self.surface(s)).collect();
        (depths.iter().copied().fold(f64::INFINITY, f64::min), depths.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    }

    /// Where the face at `depth` is clear across, from the middle of the strip out: up to the
    /// first corner of the outline past which the surface rises above it (a flange), each side;
    /// `None` on a side where it runs on to the outline's end. `None` altogether when the middle
    /// of the strip is not on that face (it meets a curve, or the tip of a flange).
    pub(crate) fn clear(&self, depth: f64) -> Option<(Option<f64>, Option<f64>)> {
        let step = 1e-9;
        let mid = (self.lo + self.hi) / 2.0;
        let flat = |s: f64| self.surface(s).map(|r| r <= depth + crate::LINEAR_TOLERANCE);
        if flat(mid) != Some(true) {
            return None;
        }
        let mut corners: Vec<f64> = self.outline.iter().map(|v| v.dot(self.e2)).collect();
        corners.sort_by(f64::total_cmp);
        // the first corner each way past which the surface does not lie on the face
        let below = corners.iter().rev().copied().filter(|&s| s < mid).find(|&s| flat(s - step) != Some(true));
        let above = corners.iter().copied().filter(|&s| s > mid).find(|&s| flat(s + step) != Some(true));
        // where the outline ends there, nothing bounds the plate
        let bound = |s: Option<f64>, beyond: f64| s.filter(|&s| self.surface(s + beyond).is_some());
        Some((bound(below, -step), bound(above, step)))
    }
}

/// A butt that follows `primary`'s profile ([`JoinKind::ButtToProfile`]): the end of
/// `secondary` nearest it stops at the deepest face of the primary's outline within the strip
/// the secondary's section covers across the primary (seen along the primary), square to the
/// direction from the primary towards it; what of the secondary then lies inside the primary's
/// outline (its flanges, the curve of a round section) is the removal. No removal where the face
/// is flat across the strip (a rectangle, a beam narrower than the gap between flanges).
pub(crate) fn butt_to_profile(primary: &Member, secondary: &Member) -> Result<(MemberEnd, Plane, Option<Solid>), Refusal> {
    let face = ProfileFace::of(primary, secondary)?;
    let (deepest, farthest) = face.depths();
    if !deepest.is_finite() {
        return Err(Refusal::NotTouching);
    }
    let plane = Plane { point: face.foot + face.n * deepest, normal: -face.n };
    if farthest - deepest <= crate::LINEAR_TOLERANCE {
        return Ok((face.which, plane, None));
    }
    // the primary's outline (without its holes), along it past the secondary on both sides
    let axes = &primary.axes;
    let past = secondary.radius() + primary.radius() + JOIN_TOLERANCE;
    let body = Profile::new(face.outline.to_vec(), Vec::new())?;
    let along = Axes::new(primary.start() - axes.z * past, axes.x, axes.z)?;
    let cope = Solid::extrude(&body, &along, primary.length + 2.0 * past)?;
    Ok((face.which, plane, Some(cope)))
}

/// A mitre: the nearest ends of the two members meet (within [`JOIN_TOLERANCE`]); both are cut by
/// the plane through their meeting point that halves the angle between them. The plane's normal
/// points out of the second member.
fn mitre(first: &Member, second: &Member) -> Result<((MemberEnd, MemberEnd), Plane), Refusal> {
    let ends = [MemberEnd::Start, MemberEnd::End];
    let (e0, e1) = ends
        .iter()
        .flat_map(|&p| ends.iter().map(move |&s| (p, s)))
        .min_by(|&(p1, s1), &(p2, s2)| {
            let d = |p, s| (first.end_of(p).0 - second.end_of(s).0).length();
            d(p1, s1).total_cmp(&d(p2, s2))
        })
        .unwrap();
    let ((q0, into0), (q1, into1)) = (first.end_of(e0), second.end_of(e1));
    if (q0 - q1).length() > JOIN_TOLERANCE {
        return Err(Refusal::NotTouching);
    }
    let n = (into0 - into1).try_normalize().ok_or(Refusal::Parallel)?;
    Ok(((e0, e1), Plane { point: (q0 + q1) / 2.0, normal: n }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ProfileDef;

    fn member(start: DVec3, end: DVec3) -> Member {
        Member::of(&LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() }).unwrap()
    }

    #[test]
    fn a_mitre_trims_both_and_a_butt_the_second() {
        let (a, b) = (member(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)), member(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
        let mitre = cuts(JoinKind::Mitre, &[a.clone(), b.clone()]).unwrap();
        assert_eq!(mitre.trims.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), vec![(0, MemberEnd::End), (1, MemberEnd::Start)]);
        let butt = cuts(JoinKind::Butt, &[a, b]).unwrap();
        assert_eq!(butt.trims.len(), 1);
        assert_eq!((butt.trims[0].0, butt.trims[0].1), (1, MemberEnd::Start));
        assert!(mitre.removals.is_empty() && mitre.additions.is_empty() && mitre.parts.is_empty());
    }

    #[test]
    fn an_end_plate_shortens_the_beam_bolts_the_plate_and_drills_the_column() {
        // a beam 200 wide and 400 high ending on a 300 × 300 column's face
        let column = Member::of(&LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }).unwrap();
        let beam = member(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5));
        let plate = EndPlate::default();
        let r = cuts(JoinKind::EndPlate(plate), &[column, beam]).unwrap();
        assert_eq!(r.trims.len(), 1);
        let (k, end, trim) = r.trims[0];
        assert_eq!((k, end), (1, MemberEnd::Start));
        assert!((trim.point.x - (0.15 + 0.015)).abs() < 1e-12, "a plate's thickness off the face: {}", trim.point);
        assert_eq!(r.parts.iter().filter(|p| p.class == "IfcPlate").count(), 1);
        assert_eq!(r.parts.iter().filter(|p| p.class == "IfcMechanicalFastener").count(), 4, "two rows of two");
        assert_eq!(r.removals.len(), 4);
        assert!(r.removals.iter().all(|(k, _)| *k == 0), "the holes are in the column");
        assert!(r.parts.iter().all(|p| p.material.as_deref() == Some(STEEL)));
        // the plate: the profile (0.4 up along the column, 0.2 across) and 80 mm round it, holes out
        let plate_part = r.parts.iter().find(|p| p.class == "IfcPlate").unwrap();
        let hole = Profile::circle(0.022).unwrap().area();
        let expected = ((0.4 + 0.16) * (0.2 + 0.16) - 4.0 * hole) * 0.015;
        assert!((plate_part.solid.volume() - expected).abs() < 1e-12, "{} vs {expected}", plate_part.solid.volume());
        let (lo, hi) = plate_part.solid.bounds();
        assert!((lo.x - 0.15).abs() < 1e-12 && (hi.x - 0.165).abs() < 1e-12, "against the column's face");
    }

    #[test]
    fn bolts_that_do_not_fit_are_refused() {
        let column = Member::of(&LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }).unwrap();
        let beam = member(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5));
        let tight = EndPlate { margin: 0.02, ..EndPlate::default() };
        assert_eq!(cuts(JoinKind::EndPlate(tight), &[column.clone(), beam.clone()]), Err(Refusal::BoltsDoNotFit));
        let many = EndPlate { rows: 9, ..EndPlate::default() };
        assert_eq!(cuts(JoinKind::EndPlate(many), &[column.clone(), beam.clone()]), Err(Refusal::BoltsDoNotFit));
        let thin = EndPlate { thickness: 0.0, ..EndPlate::default() };
        assert_eq!(cuts(JoinKind::EndPlate(thin), &[column, beam]), Err(Refusal::NotPositive));
    }

    #[test]
    fn a_splice_plates_both_ends_and_bolts_them_together() {
        let (a, b) = (member(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)), member(DVec3::new(4.0, 0.0, 0.0), DVec3::new(9.0, 0.0, 0.0)));
        let plate = EndPlate::default();
        let r = cuts(JoinKind::Splice(plate), &[a.clone(), b.clone()]).unwrap();
        // both stop a plate's thickness short of where they met
        let at: Vec<(usize, MemberEnd, f64)> = r.trims.iter().map(|t| (t.0, t.1, t.2.point.x)).collect();
        assert_eq!(at, vec![(0, MemberEnd::End, 4.0 - 0.015), (1, MemberEnd::Start, 4.0 + 0.015)]);
        let plates: Vec<&PartSolid> = r.parts.iter().filter(|p| p.class == "IfcPlate").collect();
        assert_eq!((plates.len(), r.parts.len(), r.parts.iter().filter(|p| p.class == "IfcFastener").count()), (2, 14, 8), "two plates, two rows of two bolts, and four welds of each member on its plate");
        let hole = Profile::circle(0.022).unwrap().area();
        for p in &plates {
            assert!((p.solid.volume() - ((0.4 + 0.16) * (0.2 + 0.16) - 4.0 * hole) * 0.015).abs() < 1e-12, "{}", p.solid.volume());
        }
        // the bolts go through both plates, past the profile's height
        let bolt = r.parts.iter().find(|p| p.class == "IfcMechanicalFastener").unwrap();
        let (lo, hi) = bolt.solid.bounds();
        // M20 × 60: 30 of plates, two washers, a nut and a thread; its head past the second plate
        assert!((lo.x - (4.018 - 0.06)).abs() < 1e-9 && (hi.x - 4.0305).abs() < 1e-9, "{lo} {hi}");
        assert_eq!(r.bolts.iter().map(Bolt::name).collect::<Vec<_>>(), ["M20 × 60"; 4]);
        assert!(lo.z.abs().min(hi.z.abs()) > 0.2, "outside the profile: {lo} {hi}");
        assert!(r.removals.is_empty());
        // members at an angle, or apart, are no splice
        let corner = member(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0));
        assert_eq!(cuts(JoinKind::Splice(plate), &[a.clone(), corner]), Err(Refusal::NotInLine));
        let far = member(DVec3::new(5.0, 0.0, 0.0), DVec3::new(9.0, 0.0, 0.0));
        assert_eq!(cuts(JoinKind::Splice(plate), &[a.clone(), far]), Err(Refusal::NotTouching));
        // and two that lie over each other are not in line either
        let back = member(DVec3::new(4.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.0));
        assert_eq!(cuts(JoinKind::Splice(plate), &[a, back]), Err(Refusal::NotInLine));
    }

    #[test]
    fn a_base_plate_lifts_the_column_onto_grout_and_anchors_it() {
        let column = |from: f64| Member::of(&LinearDef { role: Default::default(), start: DVec3::new(2.0, 0.0, from), end: DVec3::new(2.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.2, height: 0.2 }, roll: 0.0 }).unwrap();
        let plate = BasePlate::default();
        let check = |r: &JoinResult, top: f64| {
            let (k, end, trim) = r.trims[0];
            assert_eq!((r.trims.len(), k, end), (1, 1, MemberEnd::Start));
            assert!((trim.point.z - (top + 0.05)).abs() < 1e-12, "on 30 mm of grout and a 20 mm plate: {}", trim.point);
            assert_eq!(r.parts.iter().map(|p| p.class).collect::<Vec<_>>(), ["IfcPlate", "IfcBuildingElementPart", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcFastener", "IfcFastener", "IfcFastener", "IfcFastener"], "a plate, its grout, four anchors and the four welds of the column on the plate");
            let hole = Profile::circle(0.03).unwrap().area();
            assert!((r.parts[0].solid.volume() - (0.36 * 0.36 - 4.0 * hole) * 0.02).abs() < 1e-12);
            assert!((r.parts[1].solid.volume() - 0.36 * 0.36 * 0.03).abs() < 1e-12);
            assert_eq!(r.parts[1].material.as_deref(), Some(GROUT));
            // an anchor M24 × 480: 400 into what is below, through grout and plate, with a washer,
            // its nut and a thread past that
            let (lo, hi) = r.parts[2].solid.bounds();
            assert!((lo.z - (top - 0.4015)).abs() < 1e-9 && (hi.z - (top + 0.0785)).abs() < 1e-9, "{lo} {hi}");
            assert!(r.removals.is_empty() && r.additions.is_empty());
        };
        // on a pile in one line with it
        let pile = Member::of(&LinearDef { role: Default::default(), start: DVec3::new(2.0, 0.0, -8.0), end: DVec3::new(2.0, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0 }).unwrap();
        check(&cuts(JoinKind::BasePlate(plate), &[pile, column(0.0)]).unwrap(), 0.0);
        // on a foundation beam, whose top lies 0.2 over its axis
        let beam = member(DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0));
        check(&cuts(JoinKind::BasePlate(plate), &[beam.clone(), column(0.0)]).unwrap(), 0.2);
        let thin = BasePlate { margin: 0.02, ..plate };
        assert_eq!(cuts(JoinKind::BasePlate(thin), &[beam.clone(), column(0.0)]), Err(Refusal::BoltsDoNotFit));
        assert_eq!(cuts(JoinKind::BasePlate(BasePlate { grout: 0.0, ..plate }), &[beam, column(0.0)]), Err(Refusal::NotPositive));
    }

    /// A column of `profile` standing at the origin, 4 m high (its profile's x is the project's x).
    fn column(profile: ProfileDef) -> Member {
        Member::of(&LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile, roll: 0.0, role: Default::default() }).unwrap()
    }

    /// A beam `width` × 0.4 along x from the origin to x = 5, at 2.5 m.
    fn beam(width: f64) -> Member {
        Member::of(&LinearDef { start: DVec3::new(0.0, 0.0, 2.5), end: DVec3::new(5.0, 0.0, 2.5), profile: ProfileDef::Rectangle { width, height: 0.4 }, roll: 0.0, role: Default::default() }).unwrap()
    }

    /// The beam's body as join `kind` with `primary` leaves it.
    fn butted(kind: JoinKind, primary: &Member, beam: &Member) -> (JoinResult, Solid) {
        let r = cuts(kind, &[primary.clone(), beam.clone()]).unwrap();
        let removals: Vec<Solid> = r.removals.iter().filter(|(k, _)| *k == 1).map(|(_, s)| s.clone()).collect();
        let body = finish(beam, Some(r.trims[0].2), None, &[], &removals).unwrap();
        (r, body)
    }

    #[test]
    fn a_butt_to_the_profile_runs_on_to_an_i_columns_web_and_is_coped_round_its_flanges() {
        // an I-column 300 × 300, web 10, flanges 20: its web is the plane x = ±0.005, its flanges
        // reach x = ±0.15 at 0.13 ≤ |y| ≤ 0.15; the beam comes along x, square to the web
        let i = column(ProfileDef::ISection { height: 0.3, width: 0.3, web: 0.01, flange: 0.02 });
        // the square butt stops at the flange tips, x = 0.15
        let (_, body) = butted(JoinKind::Butt, &i, &beam(0.28));
        assert!((body.bounds().0.x - 0.15).abs() < 1e-12);
        // following the profile, a beam 0.28 wide (|y| ≤ 0.14) runs on to the web face x = 0.005
        // and is coped where it meets the flanges: two blocks 0.145 long (x from 0.005 to 0.15),
        // 0.01 wide (0.13 ≤ |y| ≤ 0.14) and 0.4 high, 2 × 0.145 × 0.01 × 0.4 = 0.00116
        let (r, body) = butted(JoinKind::ButtToProfile, &i, &beam(0.28));
        assert_eq!((r.trims.len(), r.trims[0].0, r.trims[0].1), (1, 1, MemberEnd::Start));
        assert!((r.trims[0].2.point.x - 0.005).abs() < 1e-12, "{}", r.trims[0].2.point);
        assert_eq!(r.removals.len(), 1);
        assert!((body.bounds().0.x - 0.005).abs() < 1e-12, "its end face lies at the web: {:?}", body.bounds());
        let coped = 2.0 * 0.145 * 0.01 * 0.4;
        assert!((body.volume() - ((5.0 - 0.005) * 0.28 * 0.4 - coped)).abs() < 1e-9, "{}", body.volume());
        // a beam 0.2 wide fits between the flanges (0.26 apart): it reaches the web uncoped
        let (r, body) = butted(JoinKind::ButtToProfile, &i, &beam(0.2));
        assert!(r.removals.is_empty());
        assert!((body.volume() - (5.0 - 0.005) * 0.2 * 0.4).abs() < 1e-9, "{}", body.volume());
        // against a flat face it is the square butt: a 0.3 × 0.3 column's face x = 0.15
        let square = column(ProfileDef::Rectangle { width: 0.3, height: 0.3 });
        let r = cuts(JoinKind::ButtToProfile, &[square.clone(), beam(0.2)]).unwrap();
        assert_eq!(r, cuts(JoinKind::Butt, &[square, beam(0.2)]).unwrap());
    }

    #[test]
    fn an_end_plate_following_the_profile_lies_against_an_i_columns_web_between_its_flanges() {
        // the I-column 300 × 300 (web face x = 0.005, flanges 0.13 ≤ |y| ≤ 0.15 out to x = 0.15)
        // and a beam 0.28 × 0.4 along x: the plate (15 mm) lies on the web, x from 0.005 to 0.02,
        // and the beam ends against it at x = 0.02
        let i = column(ProfileDef::ISection { height: 0.3, width: 0.3, web: 0.01, flange: 0.02 });
        let plate = EndPlate { follows_profile: true, ..EndPlate::default() };
        let (r, body) = butted(JoinKind::EndPlate(plate), &i, &beam(0.28));
        assert!((r.trims[0].2.point.x - 0.02).abs() < 1e-12, "{}", r.trims[0].2.point);
        // the plate: 0.4 + 2 × 0.08 = 0.56 high, and across only the 0.26 between the flanges
        // (|y| ≤ 0.13), not 0.28 + 0.16; its four bolt holes out
        let part = r.parts.iter().find(|p| p.class == "IfcPlate").unwrap();
        let hole = Profile::circle(0.022).unwrap().area();
        let expected = (0.56 * 0.26 - 4.0 * hole) * 0.015;
        assert!((part.solid.volume() - expected).abs() < 1e-12, "{} vs {expected}", part.solid.volume());
        let (lo, hi) = part.solid.bounds();
        assert!((lo.x - 0.005).abs() < 1e-12 && (hi.x - 0.02).abs() < 1e-12 && (lo.y + 0.13).abs() < 1e-12 && (hi.y - 0.13).abs() < 1e-12, "{lo} {hi}");
        // the bolts sit between the flanges too
        assert!(r.parts.iter().filter(|p| p.class == "IfcMechanicalFastener").all(|b| b.solid.bounds().0.y > -0.13 && b.solid.bounds().1.y < 0.13));
        // the beam, 4.98 long, coped round the flanges: 2 × 0.13 × 0.01 × 0.4 (x from 0.02 to
        // 0.15, 0.13 ≤ |y| ≤ 0.14): 4.98 × 0.28 × 0.4 − 0.00104 = 0.55672
        assert!((body.volume() - 0.55672).abs() < 1e-9, "{}", body.volume());
        // without it, as before: the plate on the flange tips x = 0.15, 0.36 wide
        let (r, _) = butted(JoinKind::EndPlate(EndPlate::default()), &i, &beam(0.28));
        assert!((r.trims[0].2.point.x - 0.165).abs() < 1e-12);
        let part = r.parts.iter().find(|p| p.class == "IfcPlate").unwrap();
        assert!((part.solid.volume() - (0.56 * 0.44 - 4.0 * hole) * 0.015).abs() < 1e-12);
        // against a round column the middle of the beam meets the curve, not a face: the plate
        // stays square, as without it (x = 0.2 + 0.015)
        let round = column(ProfileDef::Circle { diameter: 0.4 });
        let (r, _) = butted(JoinKind::EndPlate(plate), &round, &beam(0.2));
        assert_eq!(r, cuts(JoinKind::EndPlate(EndPlate::default()), &[round, beam(0.2)]).unwrap());
        // against a rectangular column it is the plate as before, overhanging the face as wide
        // as it is
        let square = column(ProfileDef::Rectangle { width: 0.3, height: 0.3 });
        assert_eq!(cuts(JoinKind::EndPlate(plate), &[square.clone(), beam(0.2)]).unwrap(), cuts(JoinKind::EndPlate(EndPlate::default()), &[square, beam(0.2)]).unwrap());
        // an old end plate reads without it and writes as before
        let old = r#"{"thickness":0.015,"margin":0.08,"bolt":0.02,"hole":0.022,"rows":2}"#;
        let read: EndPlate = serde_json::from_str(old).unwrap();
        // (written before welds were kept: it has none)
        assert_eq!(read, EndPlate { weld: 0.0, ..EndPlate::default() });
        assert_eq!(serde_json::to_string(&read).unwrap(), old);
    }

    #[test]
    fn a_butt_to_the_profile_is_cut_to_the_curve_of_a_round_column() {
        // a round column Ø 0.4 (r = 0.2); the beam 0.2 wide (|y| ≤ 0.1) meets its curve at its
        // middle at x = 0.2 and at its sides at x = √(0.2² − 0.1²) = √0.03 ≈ 0.1732, so it runs to
        // x = √0.03 and loses what lies inside the circle there: the segment of the circle beyond
        // the chord √0.03 from its centre, r² acos(√0.03 / r) − √0.03 · 0.1 = 0.04 π / 6 − 0.1 √0.03
        // ≈ 0.0036235 m², 0.4 high
        let round = column(ProfileDef::Circle { diameter: 0.4 });
        let (r, body) = butted(JoinKind::ButtToProfile, &round, &beam(0.2));
        // the circle is a polygon within the chord tolerance 0.1 mm of it, measured square to the
        // curve, which at the beam's sides leans 30° from the beam's end: along x, 0.1 mm / cos 30°
        let chord = crate::profile::CHORD_TOLERANCE / (3f64.sqrt() / 2.0);
        let side = 0.03f64.sqrt();
        assert!((r.trims[0].2.point.x - side).abs() <= chord + 1e-12, "{}", r.trims[0].2.point);
        let segment = 0.04 * std::f64::consts::PI / 6.0 - 0.1 * side;
        let expected = (5.0 - side) * 0.2 * 0.4 - segment * 0.4;
        assert!((body.volume() - expected).abs() < 0.2 * 0.4 * chord, "{} vs {expected}", body.volume());
        // the square butt stops at the plane x = 0.2, leaving gaps at the beam's sides
        let (_, square) = butted(JoinKind::Butt, &round, &beam(0.2));
        assert!((square.bounds().0.x - 0.2).abs() < 1e-12);
    }

    #[test]
    fn a_join_takes_two_members() {
        let a = member(DVec3::ZERO, DVec3::X);
        assert_eq!(cuts(JoinKind::Mitre, std::slice::from_ref(&a)), Err(Refusal::TwoMembers));
        assert_eq!(cuts(JoinKind::Butt, &[a.clone(), a.clone(), a]), Err(Refusal::TwoMembers));
    }

    #[test]
    fn a_body_takes_its_additions_and_loses_its_removals() {
        // a beam 4 m long, 0.2 × 0.4, with a tenon on its end and a hole through it
        let m = member(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0));
        let block = |lo: DVec3, hi: DVec3| {
            let size = hi - lo;
            let axes = Axes::new(DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z), DVec3::X, DVec3::Z).unwrap();
            Solid::extrude(&Profile::rectangle(size.x, size.y).unwrap(), &axes, size.z).unwrap()
        };
        let tenon = block(DVec3::new(4.0, -0.05, -0.1), DVec3::new(4.1, 0.05, 0.1));
        let hole = block(DVec3::new(1.0, -0.2, -0.05), DVec3::new(1.1, 0.2, 0.05));
        let body = finish(&m, None, None, &[tenon], &[hole]).unwrap();
        let expected = 4.0 * 0.2 * 0.4 + 0.1 * 0.1 * 0.2 - 0.1 * 0.2 * 0.1;
        assert!((body.volume() - expected).abs() < 1e-9, "{} vs {expected}", body.volume());
    }
}
