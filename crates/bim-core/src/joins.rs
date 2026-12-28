//! Wall joins: where walls meet end to end (a corner) or end to side (a T), their ends are cut so
//! they meet without a gap or an overlap, whatever their thicknesses, as a wall's corner is drawn.
//!
//! - **A corner.** Two walls whose axis ends lie within [`JOIN_TOLERANCE`] of each other: both are
//!   cut along the vertical plane through their inner corner (where their inner faces cross) and
//!   their outer corner (where their outer faces cross). For walls of one thickness that is the
//!   mitre; for walls of two thicknesses it still meets face to face.
//! - **A T.** A wall whose axis end lies on another wall's axis (within that wall's half thickness),
//!   away from its ends: the end stops at the other wall's face; the other runs through. Two or
//!   more ends at one place there each stop at the face on their own side; those on one side meet
//!   each other in a mitre before it.
//! - **A crossing.** Two walls whose axes cross away from the ends of both: one runs through, the
//!   other is cut at both its faces (it is left in two pieces, with no volume in common). Which
//!   runs through is a property of the join: a butt connection between the two walls names it
//!   (its primary). Without one, the thicker wall runs through, and of two equally thick ones the
//!   one with the lower id (the one drawn first).
//!
//! A connection element between two walls sets how they are joined: butt (its primary runs
//! through), mitre (the default) or apart (not joined at all). Two walls one of which cuts the
//! other (a cut connection) are not joined either: the cut says what becomes of them. Its line
//! join properties ([`crate::LineJoin`]) may set the edge finish apart from the kind: square (the
//! primary runs through, as a butt), mitre, or bevel (a corner cut off at the bevel distance even
//! where it is not sharp; where the bevel lies past the outer corner it is a plain mitre), and the
//! bevel distance (by default the thicker wall's thickness).
//!
//! - **A half lap.** Each wall keeps half its thickness where they meet ([`EdgeFinish::Lap`]).
//! - **A gap.** The connection may keep the walls apart ([`crate::LineJoin::gap`]), as prefab
//!   elements are: the one that stops, stops that far short; two that are mitred or in line each
//!   give half. What is between them is filled by a body of the connection ([`filling`]).
//! - **Let into the other.** The wall that stops may go on into the one that runs through, by a depth
//!   ([`crate::LineJoin::rebate`]) or with its core up to the other's ([`crate::LineJoin::core`]): that
//!   part of it ([`tongues`]) is added to it and taken out of the other.
//! - **Wrapped.** The end of the wall that runs through a corner may be closed by its outer layer
//!   ([`crate::LineJoin::wrapped`]): that layer goes round the others there ([`wrap`]).
//! - **A sharp corner.** A corner whose mitre would reach farther than eight wall thicknesses
//!   (`REACH`) from the joint is bevelled: the mitre is cut off square at the bevel distance
//!   from the joint. A butt connection between the two walls finishes it (and any other
//!   corner) instead with its primary running through and the other stopping at its face.
//! - **Walls that run on.** Two walls nearly in line, one a little beside the other or of another
//!   thickness, meet square halfway their ends: their faces cross too far off for a mitre.
//!
//! Every joint made is told with its finish ([`WallJoint`], [`Model::wall_joints`]), so a view
//! can show it; a corner so sharp that not even the bevel fits on the walls is left as it is and
//! told as [`WallFinish::Unjoined`]. Walls at heights that do not overlap are left as they are.
//!
//! - **Three or more walls at one point.** Where the ends of three or more walls meet, either one
//!   runs through and the others stop at its face, or all are mitred to the centre. A connection
//!   with all of them among its members says which (square: its primary runs through; otherwise
//!   the mitre); else a square connection between two of them makes its primary run through;
//!   else, by default, a line of walls runs on (of the walls with another in line, the thickest,
//!   then the lowest id, runs through) and with no two in line all are mitred to the centre. Each
//!   wall is told with a joint per other wall there.
//! - **A wall shorter than its joints.** Where what is cut off one end reaches into what is cut
//!   off the other, the wall is what both leave of it, down to a triangle; where they leave
//!   nothing its ends stay as they are and are told as [`WallFinish::Unjoined`].
//!
//! A joint holds only over the height the two walls share. A wall is split in height bands where
//! another wall it meets begins or ends; in each band its ends are cut as the walls standing in
//! that band say, and where no other wall stands its end is square at its own end. So a high wall
//! meeting a low one is mitred up to the low one's top and square above it.
//!
//! A joined wall is made with its ends reaching past its corners, then cut back to its footprint
//! in plan, band by band (a prism per band, stacked into one solid), by a boolean intersection,
//! layer by layer.

use crate::boolean::{boolean, BooleanOp};
use crate::element::{PartSolid, ConnectionDef, ConnectionKind, EdgeFinish, Element, ElementId, PlanarDef, PlanarForm, Shape};
use crate::model::{Model, JOIN_TOLERANCE};
use crate::profile::Profile;
use crate::solid::{Axes, Solid};
use crate::tile::TileKey;
use crate::{Refusal, LINEAR_TOLERANCE};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// How far past its ends a joined wall's footprint and solid reach, so a cut never touches an end
/// face (metres).
const MARGIN: f64 = 0.01;
/// How far one wall may end past the other at a corner drawn by hand, and still be a corner with it
/// (metres).
const PAST: f64 = 0.01;
/// A corner whose cut would reach farther from the joint than this many wall thicknesses is left as
/// it is (a very sharp angle).
const REACH: f64 = 8.0;

/// A wall's axis, heights and half thickness, in one tile's frame.
#[derive(Debug, Clone, Copy)]
struct Wall {
    id: ElementId,
    start: DVec2,
    end: DVec2,
    base: f64,
    top: f64,
    half: f64,
}

impl Wall {
    fn dir(&self) -> DVec2 {
        (self.end - self.start).normalize_or_zero()
    }

    fn left(&self) -> DVec2 {
        self.dir().perp()
    }

    fn length(&self) -> f64 {
        (self.end - self.start).length()
    }

    /// Its end when `end`, else its start.
    fn at(&self, end: bool) -> DVec2 {
        if end { self.end } else { self.start }
    }

    /// A face of the wall as a line (a point and a direction): its left face for `side` 1, its
    /// right for -1.
    fn face(&self, side: f64) -> (DVec2, DVec2) {
        (self.start + self.left() * (self.half * side), self.dir())
    }
}

/// The wall that element `e` is, in the frame of tile `tile`.
fn wall_of(model: &Model, e: &Element, tile: TileKey) -> Option<Wall> {
    // (one along an arc makes no corners in plan)
    if e.arc().is_some() {
        return None;
    }
    let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) = &e.shape else { return None };
    let offset = model.grid.offset(e.tile, tile).truncate();
    let wall = Wall { id: e.id, start: *start + offset, end: *end + offset, base: *base, top: base + height, half: p.total_thickness() / 2.0 };
    (wall.length() > LINEAR_TOLERANCE && wall.half > 0.0).then_some(wall)
}

/// Where two lines (a point and a direction each) cross; `None` when they run parallel.
fn crossing(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> Option<DVec2> {
    let across = a.1.perp_dot(b.1);
    if across.abs() < 1e-9 {
        return None;
    }
    Some(a.0 + a.1 * ((b.0 - a.0).perp_dot(b.1) / across))
}

/// A height band of a joined wall and its footprint in plan there: the corners of its start from
/// its right face to its left, then those of its end from its left face to its right.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Band {
    pub base: f64,
    pub top: f64,
    pub footprint: Vec<DVec2>,
}

/// Where a wall that runs through crosses this one: the other's footprint in plan, reaching a
/// little past this wall's faces, from `base` to `top`. It is taken out of this wall.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Slot {
    pub base: f64,
    pub top: f64,
    pub footprint: [DVec2; 4],
}

impl Slot {
    /// It, reaching a metre past the base and the top of `me` where it ends there.
    fn reaching(self, me: &Wall) -> Self {
        let base = if self.base <= me.base + LINEAR_TOLERANCE { me.base - 1.0 } else { self.base };
        let top = if self.top >= me.top - LINEAR_TOLERANCE { me.top + 1.0 } else { self.top };
        Slot { base, top, ..self }
    }

    pub fn solid(&self) -> Result<Solid, Refusal> {
        let outline = Profile::new(self.footprint.to_vec(), Vec::new())?;
        let axes = Axes::new(DVec3::new(0.0, 0.0, self.base), DVec3::X, DVec3::Z)?;
        Solid::extrude(&outline, &axes, self.top - self.base)
    }
}

/// How a wall is finished where it meets another wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallFinish {
    /// Cut along the plane through the inner and outer corners of the two walls: for walls of one
    /// thickness the mitre.
    Mitre,
    /// A corner too sharp for a mitre (its outer corner would reach farther than eight wall
    /// thicknesses), or a bevel asked for: the mitre cut off square at the bevel distance from the
    /// joint (by default the thicker wall's thickness).
    Bevel,
    /// It runs on through the other wall: at a corner its end is square, as far as the other's
    /// outer face reaches; at a crossing it is whole.
    RunsThrough,
    /// It stops at the other wall's face (a T, or a corner where the other runs through).
    Stops,
    /// It is cut at both faces of the other wall, which crosses it and runs through.
    Cut,
    /// A half lap: each wall keeps half its thickness.
    Lap,
    /// The joint cannot be made (a corner so sharp that even its inner corner lies past the
    /// wall's other end): the end is left square, as it is.
    Unjoined,
}

/// Where on a wall a joint lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallJointAt {
    Start,
    End,
    /// Away from its ends, where another wall crosses it.
    Crossing,
}

/// A joint of a wall with another, as it was made: which wall, where, how it is finished, and
/// over which heights (it holds only where both walls stand).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallJoint {
    pub other: ElementId,
    pub at: WallJointAt,
    pub finish: WallFinish,
    pub base: f64,
    pub top: f64,
}

/// What a wall's joints make of it: how far its solid reaches past its start and its end, its
/// footprint in plan per height band, from its base to its top (none when its ends are not
/// joined), the slots the walls running through it take out of it, and its joints as made.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WallJoin {
    pub extend: [f64; 2],
    pub bands: Vec<Band>,
    pub slots: Vec<Slot>,
    pub joints: Vec<WallJoint>,
    /// What of it goes on into the walls it stops at: which of its solid layers, and its room.
    pub tongues: Vec<(usize, Slot)>,
    /// Where one of its solid layers goes round the others at an end: which layer, and its room.
    pub wraps: Vec<(usize, Slot)>,
    /// What a gap leaves on this wall's side of its joints.
    pub gaps: Vec<Gap>,
}

/// A part of the room a gap leaves between a wall and wall `other`: its outline in plan and its
/// heights.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Gap {
    pub other: ElementId,
    pub base: f64,
    pub top: f64,
    pub outline: [DVec2; 4],
}

/// The filling of the gap connection `c` leaves between its walls, in the frame of tile (0, 0);
/// nothing without a gap, or with one left open.
pub(crate) fn filling(model: &Model, c: &ConnectionDef) -> Vec<PartSolid> {
    if !c.line.filled() || c.kind == ConnectionKind::Apart {
        return Vec::new();
    }
    let mut solids: Vec<Solid> = Vec::new();
    for e in c.members().filter_map(|id| model.get(id)) {
        let offset = model.grid.offset(e.tile, TileKey::default());
        for gap in wall_join(model, e).map(|j| j.gaps).unwrap_or_default().into_iter().filter(|g| c.joins(g.other)) {
            let made = Profile::new(gap.outline.to_vec(), Vec::new()).and_then(|outline| {
                let axes = Axes::new(DVec3::new(0.0, 0.0, gap.base), DVec3::X, DVec3::Z)?;
                Solid::extrude(&outline, &axes, gap.top - gap.base)
            });
            solids.extend(made.map(|s| s.translated(offset)));
        }
    }
    grout(solids)
}

/// The filling of a joint made of `solids`: one body where the parts touch.
pub(crate) fn grout(solids: Vec<Solid>) -> Vec<PartSolid> {
    let mut whole: Vec<Solid> = Vec::new();
    for solid in solids {
        match whole.last().and_then(|last| boolean(last, &solid, BooleanOp::Union).ok()) {
            Some(both) => *whole.last_mut().unwrap() = both,
            None => whole.push(solid),
        }
    }
    whole.into_iter().map(|solid| PartSolid { class: "IfcBuildingElementPart", solid, material: Some("grout".into()) }).collect()
}

impl WallJoin {
    /// Whether it changes the wall's body at all.
    pub fn cuts(&self) -> bool {
        !self.bands.is_empty() || !self.slots.is_empty() || !self.tongues.is_empty()
    }
}

impl WallJoin {
    /// The footprints as prisms, one per band, stacked into one solid; the lowest reaches a metre
    /// below the wall's base and the highest a metre above its top.
    pub fn prism(&self) -> Result<Solid, Refusal> {
        let last = self.bands.len().checked_sub(1).ok_or(Refusal::Empty)?;
        let mut stack: Option<Solid> = None;
        for (k, band) in self.bands.iter().enumerate() {
            let base = if k == 0 { band.base - 1.0 } else { band.base };
            let top = if k == last { band.top + 1.0 } else { band.top };
            let outline = Profile::new(band.footprint.clone(), Vec::new())?;
            let axes = Axes::new(DVec3::new(0.0, 0.0, base), DVec3::X, DVec3::Z)?;
            let prism = Solid::extrude(&outline, &axes, top - base)?;
            stack = Some(match stack {
                None => prism,
                Some(below) => boolean(&below, &prism, BooleanOp::Union)?,
            });
        }
        stack.ok_or(Refusal::Empty)
    }
}

/// Whether `o` stands over more than the tolerance of the heights from `base` to `top`.
fn shares(o: &Wall, base: f64, top: f64) -> bool {
    o.top.min(top) - o.base.max(base) > LINEAR_TOLERANCE
}

/// The connection of walls (not a cut) that `model` has with both `a` and `b` among its members;
/// one with a floor in it says nothing about how two walls meet.
/// Of several, the one added first (the lowest id) holds.
fn connection_between(model: &Model, a: ElementId, b: ElementId) -> Option<&ConnectionDef> {
    model.connections_of(a).find_map(|e| match &e.shape {
        Shape::Connection(c) if !matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Joint(_)) && c.joins(a) && c.joins(b) && (c.others.is_empty() || both_walls(model, c)) => Some(c),
        _ => None,
    })
}

/// Whether walls `a` and `b` are kept out of each other's joints: a connection with both among
/// its members keeps them apart, or one cuts the other (the cut says what becomes of them).
fn apart(model: &Model, a: ElementId, b: ElementId) -> bool {
    model.connections_of(a).any(|e| match &e.shape {
        Shape::Connection(c) => matches!(c.kind, ConnectionKind::Apart | ConnectionKind::Cut) && c.joins(a) && c.joins(b),
        _ => false,
    })
}

/// Whether all members of connection `c` are walls; such a connection is checked by
/// [`connection`].
pub(crate) fn both_walls(model: &Model, c: &ConnectionDef) -> bool {
    let wall = |id| model.get(id).is_some_and(|e| matches!(e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })));
    c.members().all(wall)
}

/// Whether connection `c` between two or more walls can be made: joined butt (the primary runs
/// through where they cross, or at their corner or the point where they all meet), mitre (the
/// default) or apart (not joined), each wall named once and meeting the primary: their axes come
/// within their half thicknesses of each other.
pub(crate) fn connection(model: &Model, c: &ConnectionDef) -> Result<(), Refusal> {
    let members: Vec<ElementId> = c.members().collect();
    if (1..members.len()).any(|i| members[..i].contains(&members[i])) {
        return Err(Refusal::SameMember);
    }
    if !matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre | ConnectionKind::Apart) {
        return Err(Refusal::WallJoin);
    }
    let wall = |id| model.get(id).ok_or(Refusal::Missing).and_then(|e| wall_of(model, e, TileKey::default()).ok_or(Refusal::NotLinear));
    let primary = wall(c.primary)?;
    for &id in &members[1..] {
        let o = wall(id)?;
        if axis_distance(&primary, &o) > primary.half + o.half + JOIN_TOLERANCE {
            return Err(Refusal::NotTouching);
        }
    }
    if c.kind == ConnectionKind::Apart {
        return Ok(());
    }
    if c.line.enters() && c.finish() == EdgeFinish::Square {
        let [Some(first), Some(second)] = [c.primary, c.secondary].map(|id| model.get(id).and_then(|e| if let Shape::Planar(p) = &e.shape { Some(p) } else { None })) else { return Err(Refusal::Missing) };
        if !c.others.is_empty() {
            return Err(Refusal::TwoMembers);
        }
        if let Some([a, b]) = c.line.core {
            crate::line_join::layer_at(first, a)?;
            crate::line_join::layer_at(second, b)?;
        }
        if c.line.rebate.is_some_and(|d| d >= first.total_thickness() - LINEAR_TOLERANCE) {
            return Err(Refusal::TooDeep);
        }
    }
    if crate::line_join::has_piece(c) {
        crate::line_join::piece(model, c, TileKey::default())?;
    }
    Ok(())
}

/// The least distance between the axes of two walls.
fn axis_distance(a: &Wall, b: &Wall) -> f64 {
    let to = |q: DVec2, w: &Wall| crate::predicates::to_segment(q, w.start, w.end);
    if crossing_at(a, b).is_some() {
        return 0.0;
    }
    [to(a.start, b), to(a.end, b), to(b.start, a), to(b.end, a)].into_iter().fold(f64::INFINITY, f64::min)
}

/// Where the axes of two walls cross, between the ends of both: the point and how far along each.
fn crossing_at(a: &Wall, b: &Wall) -> Option<(DVec2, f64, f64)> {
    let p = crossing((a.start, a.dir()), (b.start, b.dir()))?;
    let (s, t) = ((p - a.start).dot(a.dir()), (p - b.start).dot(b.dir()));
    ((0.0..=a.length()).contains(&s) && (0.0..=b.length()).contains(&t)).then_some((p, s, t))
}

/// Whether walls `me` and `o` cross: their axes cross away from the ends of both, and no end of
/// either lies within the other's thickness (that is a corner or a T, which their ends make).
fn crosses(me: &Wall, o: &Wall) -> bool {
    let Some((_, s, t)) = crossing_at(me, o) else { return false };
    let inside = |x: f64, length: f64| x > JOIN_TOLERANCE && x < length - JOIN_TOLERANCE;
    let within = |w: &Wall, q: DVec2| (q - w.start).dot(w.left()).abs() <= w.half + JOIN_TOLERANCE;
    inside(s, me.length()) && inside(t, o.length()) && ![me.start, me.end].into_iter().any(|q| within(o, q)) && ![o.start, o.end].into_iter().any(|q| within(me, q))
}

/// Whether, where walls `me` and `o` cross, `me` runs through and `o` is cut. A butt connection
/// between them says which: its primary runs through. Without one, the thicker runs through, and
/// of two equally thick the one with the lower id (the one drawn first).
fn runs_through(model: &Model, me: &Wall, o: &Wall) -> bool {
    if let Some(through) = square_primary(model, me.id, o.id) {
        return through == me.id;
    }
    if (me.half - o.half).abs() > LINEAR_TOLERANCE {
        return me.half > o.half;
    }
    me.id < o.id
}

/// Which of walls `a` and `b` runs through by a square-finished connection with both among its
/// members: its primary, when that is one of the two (`None` when it is a third wall, or there is
/// no such connection).
fn square_primary(model: &Model, a: ElementId, b: ElementId) -> Option<ElementId> {
    connection_between(model, a, b).filter(|c| c.finish() == EdgeFinish::Square && (c.primary == a || c.primary == b)).map(|c| c.primary)
}

/// The slot wall `o`, running through, takes out of `me` where they cross: its footprint between
/// where `me`'s faces cross its faces (and a little more), over the heights they share; where that
/// is `me`'s own base or top, the slot reaches a metre past it.
fn slot(me: &Wall, o: &Wall, gap: f64) -> Option<Slot> {
    let o = &Wall { half: o.half + gap, ..*o };
    let mut along = Vec::with_capacity(4);
    for mine in [me.face(1.0), me.face(-1.0)] {
        for theirs in [o.face(1.0), o.face(-1.0)] {
            along.push((crossing(mine, theirs)? - o.start).dot(o.dir()));
        }
    }
    let lo = along.iter().copied().fold(f64::INFINITY, f64::min) - MARGIN;
    let hi = along.iter().copied().fold(f64::NEG_INFINITY, f64::max) + MARGIN;
    let (d, l) = (o.dir(), o.left() * o.half);
    let (a, b) = (o.start + d * lo, o.start + d * hi);
    let (base, top) = (o.base.max(me.base), o.top.min(me.top));
    let base = if base <= me.base + LINEAR_TOLERANCE { me.base - 1.0 } else { base };
    let top = if top >= me.top - LINEAR_TOLERANCE { me.top + 1.0 } else { top };
    Some(Slot { base, top, footprint: [a - l, b - l, b + l, a + l] })
}

/// The solid layers of wall `w`: from where to where each lies to the left of its axis.
fn layers(model: &Model, w: &Wall) -> Vec<(u8, f64, f64)> {
    let Some(Shape::Planar(p)) = model.get(w.id).map(|e| &e.shape) else { return Vec::new() };
    let count = p.build_up.as_ref().map_or(1, |b| b.layers.len());
    (0..count).filter_map(|k| u8::try_from(k).ok()).filter_map(|k| crate::line_join::layer_at(p, k).ok().map(|(a, b)| (k, a - w.half, b - w.half))).collect()
}

/// How deep the wall that stops at `through` on its side `side` (1 its left) goes into it, as
/// connection `c` says.
fn depth_into(model: &Model, c: &ConnectionDef, through: &Wall, side: f64) -> Option<f64> {
    match c.line.core {
        None => c.line.rebate,
        Some([core, _]) => {
            let (_, right, left) = layers(model, through).into_iter().find(|l| l.0 == core)?;
            Some(if side > 0.0 { through.half - left } else { through.half + right })
        }
    }
    .filter(|d| *d > LINEAR_TOLERANCE)
}

/// What of `stops` goes on into `through` past the face it stops at: which of its solid layers, and
/// the room each takes there. Nothing where their connection does not let it in.
fn tongues(model: &Model, through: &Wall, stops: &Wall) -> Vec<(usize, Slot)> {
    let Some(c) = connection_between(model, through.id, stops.id) else { return Vec::new() };
    if !c.line.enters() || c.finish() != EdgeFinish::Square || c.primary != through.id || c.kind == ConnectionKind::Apart || !c.others.is_empty() || crosses(through, stops) || !shares(stops, through.base, through.top) {
        return Vec::new();
    }
    // the end of it that lies at the other, and the side it comes from
    let off = |end: bool| crate::predicates::to_segment(stops.at(end), through.start, through.end);
    let at_end = off(true) < off(false);
    if off(at_end) > through.half + JOIN_TOLERANCE {
        return Vec::new();
    }
    let side = if (stops.at(!at_end) - through.start).dot(through.left()) > 0.0 { 1.0 } else { -1.0 };
    let Some(deep) = depth_into(model, c, through, side) else { return Vec::new() };
    let face = |half: f64| Wall { half, ..*through }.face(side);
    let (outer, inner) = (face(through.half), face(through.half - deep));
    let (base, top) = (through.base.max(stops.base), through.top.min(stops.top));
    layers(model, stops)
        .into_iter()
        .enumerate()
        .filter(|(_, (k, ..))| c.line.core.is_none_or(|core| core[1] == *k))
        .filter_map(|(place, (_, right, left))| {
            let line = |by: f64| (stops.start + stops.left() * by, stops.dir());
            let footprint = [crossing(line(right), outer)?, crossing(line(right), inner)?, crossing(line(left), inner)?, crossing(line(left), outer)?];
            Some((place, Slot { base, top, footprint }))
        })
        .collect()
}

/// The layer of `me` that closes its end where it runs through its corner with wall `other`, and its
/// room there from `base` to `top`: the layer on the side away from the other. `chain`: the
/// corners of that end. Nothing where their connection does not say so.
fn wrap(model: &Model, me: &Wall, at_end: bool, chain: &[DVec2], other: &Wall, base: f64, top: f64) -> Option<(usize, Slot)> {
    let c = connection_between(model, me.id, other.id)?;
    if !c.line.wrapped || c.finish() != EdgeFinish::Square || chain.len() != 2 {
        return None;
    }
    let layers = layers(model, me);
    if layers.len() < 2 {
        return None;
    }
    let middle = (other.start + other.end) / 2.0;
    let place = if (middle - me.start).dot(me.left()) > 0.0 { 0 } else { layers.len() - 1 };
    let (_, right, left) = layers[place];
    let back = set_back(me, at_end, chain, &[left - right])?;
    Some((place, Slot { base, top, footprint: [chain[0], back[0], back[1], chain[1]] }))
}

/// The joints of wall `element` with the other walls of `model`, in its tile's frame; `None` when
/// it meets none (it is made as it is).
pub(crate) fn wall_join(model: &Model, element: &Element) -> Option<WallJoin> {
    let me = wall_of(model, element, element.tile)?;
    // the walls that reach it: those among all whose footprint reaches its box in plan
    let origin = model.grid.origin(element.tile).truncate();
    let reach = me.half + 4.0 * JOIN_TOLERANCE;
    let others: Vec<Wall> = model
        .walls_in(me.start.min(me.end) + origin - reach, me.start.max(me.end) + origin + reach)
        .into_iter()
        .filter(|e| e.id != element.id)
        .filter(|e| crate::tilt::same(e.tilt.as_ref(), element.tilt.as_ref()))
        .filter_map(|e| wall_of(model, e, element.tile))
        .filter(|o| shares(o, me.base, me.top))
        .filter(|o| !apart(model, me.id, o.id))
        .collect();
    if others.is_empty() {
        return None;
    }
    let gap_of = |o: ElementId| connection_between(model, me.id, o).and_then(|c| c.line.gap).unwrap_or(0.0);
    // the walls that cross it and run through: each takes a slot out of it
    let mut slots: Vec<Slot> = others.iter().filter(|o| crosses(&me, o) && runs_through(model, o, &me)).filter_map(|o| slot(&me, o, gap_of(o.id))).collect();
    // and the walls that stop at it and go on into it
    slots.extend(others.iter().flat_map(|o| tongues(model, &me, o)).map(|(_, t)| t.reaching(&me)));
    let mut gaps: Vec<Gap> = Vec::new();
    for o in others.iter().filter(|o| gap_of(o.id) > 0.0 && crosses(&me, o) && runs_through(model, o, &me)) {
        for side in [1.0, -1.0] {
            let far = Wall { half: o.half + gap_of(o.id), ..*o };
            let at = |mine: f64, w: &Wall| crossing(me.face(mine), w.face(side));
            if let (Some(a), Some(b), Some(c), Some(d)) = (at(1.0, o), at(-1.0, o), at(-1.0, &far), at(1.0, &far)) {
                gaps.push(Gap { other: o.id, base: o.base.max(me.base), top: o.top.min(me.top), outline: [a, b, c, d] });
            }
        }
    }
    // the bands: split where another wall begins or ends within its height
    let mut heights = vec![me.base, me.top];
    heights.extend(others.iter().flat_map(|o| [o.base, o.top]).filter(|&z| z > me.base + LINEAR_TOLERANCE && z < me.top - LINEAR_TOLERANCE));
    heights.sort_by(f64::total_cmp);
    heights.dedup_by(|a, b| *a - *b <= LINEAR_TOLERANCE);
    // per band, how each end is cut where a joint holds there
    let mut cut: Vec<(f64, f64, [Option<EndCut>; 2])> = heights
        .windows(2)
        .map(|z| {
            let here: Vec<Wall> = others.iter().copied().filter(|o| shares(o, z[0], z[1])).collect();
            let corners = [false, true].map(|at_end| end_cut(model, &me, at_end, &here));
            (z[0], z[1], corners)
        })
        .collect();
    // a wall so short that its joints leave nothing of it is left as it is, and that is told
    for (_, _, corners) in &mut cut {
        let l = me.left() * me.half;
        let chain = |k: usize, at: DVec2| corners[k].as_ref().and_then(|c| c.chain.clone()).unwrap_or_else(|| vec![at + l, at - l]);
        let whole = footprint(&me, chain(0, me.start), chain(1, me.end)).is_some_and(|f| Profile::new(f, Vec::new()).is_ok());
        for c in corners.iter_mut().flatten().filter(|_| !whole) {
            *c = EndCut { chain: None, others: std::mem::take(&mut c.others), finish: WallFinish::Unjoined, gaps: Vec::new() };
        }
    }
    // what is done to it, as a view may show it: its ends, band by band, and its crossings
    let mut joints: Vec<WallJoint> = Vec::new();
    for (base, top, corners) in &cut {
        for (k, c) in corners.iter().enumerate() {
            let Some(c) = c else { continue };
            let at = if k == 0 { WallJointAt::Start } else { WallJointAt::End };
            for &(other, outline) in &c.gaps {
                match gaps.iter_mut().find(|g| (g.other, g.outline) == (other, outline) && (g.top - base).abs() <= LINEAR_TOLERANCE) {
                    Some(below) => below.top = *top,
                    None => gaps.push(Gap { other, base: *base, top: *top, outline }),
                }
            }
            for &other in &c.others {
                let joint = WallJoint { other, at, finish: c.finish, base: *base, top: *top };
                match joints.iter_mut().rev().find(|j| (j.other, j.at, j.finish) == (joint.other, joint.at, joint.finish) && (j.top - joint.base).abs() <= LINEAR_TOLERANCE) {
                    Some(below) => below.top = joint.top,
                    None => joints.push(joint),
                }
            }
        }
    }
    for o in others.iter().filter(|o| crosses(&me, o)) {
        let finish = if runs_through(model, &me, o) { WallFinish::RunsThrough } else { WallFinish::Cut };
        joints.push(WallJoint { other: o.id, at: WallJointAt::Crossing, finish, base: o.base.max(me.base), top: o.top.min(me.top) });
    }
    let tongues: Vec<(usize, Slot)> = others
        .iter()
        .filter(|o| joints.iter().any(|j| j.other == o.id && j.finish == WallFinish::Stops))
        .flat_map(|o| tongues(model, o, &me))
        .collect();
    let joined = [0, 1].map(|k| cut.iter().any(|c| c.2[k].as_ref().is_some_and(|c| c.chain.is_some())));
    if !joined.contains(&true) {
        // (what goes on into its side leaves a slot in it, though it is no joint of its own)
        return (!joints.is_empty() || !slots.is_empty()).then_some(WallJoin { extend: [0.0; 2], bands: Vec::new(), slots, joints, tongues, wraps: Vec::new(), gaps });
    }
    let (d, l) = (me.dir(), me.left() * me.half);
    // an end without a joint in a band is square at the wall's own end there; one without a joint
    // anywhere reaches a little past it, so the cut leaves it alone
    let square = |k: usize| {
        let (at, out) = if k == 0 { (me.start, -d) } else { (me.end, d) };
        let at = if joined[k] { at } else { at + out * MARGIN };
        vec![at + l, at - l]
    };
    let mut wraps: Vec<(usize, Slot)> = Vec::new();
    for (base, top, corners) in &cut {
        for (k, c) in corners.iter().enumerate() {
            let Some(EndCut { chain: Some(chain), others: met, finish: WallFinish::RunsThrough, .. }) = c else { continue };
            let [other] = met[..] else { continue };
            let Some(other) = others.iter().find(|o| o.id == other) else { continue };
            wraps.extend(wrap(model, &me, k == 1, chain, other, *base, *top));
        }
    }
    let mut bands: Vec<Band> = Vec::new();
    let mut extend = [0.0f64; 2];
    let along = |p: DVec2| (p - me.start).dot(d);
    let length = me.length();
    for (base, top, corners) in cut {
        let chain = |k: usize| corners[k].as_ref().and_then(|c| c.chain.clone());
        let (start, end) = (chain(0), chain(1));
        // the solid reaches past the farthest corner at a joined end
        if let Some(points) = &start {
            extend[0] = extend[0].max(points.iter().map(|&p| -along(p)).fold(0.0, f64::max) + MARGIN);
        }
        if let Some(points) = &end {
            extend[1] = extend[1].max(points.iter().map(|&p| along(p) - length).fold(0.0, f64::max) + MARGIN);
        }
        let Some(footprint) = footprint(&me, start.unwrap_or_else(|| square(0)), end.unwrap_or_else(|| square(1))) else { continue };
        match bands.last_mut() {
            Some(below) if below.footprint == footprint => below.top = top,
            _ => bands.push(Band { base, top, footprint }),
        }
    }
    Some(WallJoin { extend, bands, slots, joints, tongues, wraps, gaps })
}

/// The footprint of `me` between the corners of its `start` and those of its `end`, each from its
/// left face to its right: the start's from right to left, then the end's from left to right.
/// Where on one of its faces the start lies past the end, the wall is too short to have that face:
/// it reaches from its other face to where the two cuts cross. `None` where both do.
fn footprint(me: &Wall, start: Vec<DVec2>, end: Vec<DVec2>) -> Option<Vec<DVec2>> {
    let along = |p: &DVec2| (*p - me.start).dot(me.dir());
    let left = along(start.first()?) < along(end.first()?) - LINEAR_TOLERANCE;
    let right = along(start.last()?) < along(end.last()?) - LINEAR_TOLERANCE;
    let ring = |start: Vec<DVec2>, end: Vec<DVec2>| start.into_iter().rev().chain(end).collect();
    if left && right {
        return Some(ring(start, end));
    }
    if !left && !right {
        return None;
    }
    // from the face it keeps to where the cuts cross
    let from = |mut chain: Vec<DVec2>| {
        if right {
            chain.reverse();
        }
        chain
    };
    let (s, e) = (from(start), from(end));
    let on = -1e-9..=1.0 + 1e-9;
    let (i, k, at) = (0..s.len() - 1).flat_map(|i| (0..e.len() - 1).map(move |k| (i, k))).find_map(|(i, k)| {
        let (a, b) = (s[i + 1] - s[i], e[k + 1] - e[k]);
        let across = a.perp_dot(b);
        let (t, u) = ((e[k] - s[i]).perp_dot(b) / across, (e[k] - s[i]).perp_dot(a) / across);
        (on.contains(&t) && on.contains(&u)).then(|| (i, k, s[i] + a * t))
    })?;
    let mut start: Vec<DVec2> = s[..=i].to_vec();
    start.push(at);
    let mut made: Vec<DVec2> = ring(start, e[..=k].to_vec());
    if right {
        made.reverse();
    }
    Some(made)
}

/// How a wall's end is cut where another wall meets it: the corners of its footprint there, from
/// its left face to its right (`None` when it is left as it is), the other walls met there, and
/// the finish.
#[derive(Debug, Clone)]
struct EndCut {
    chain: Option<Vec<DVec2>>,
    others: Vec<ElementId>,
    finish: WallFinish,
    /// What a gap leaves before it, by the wall across it.
    gaps: Vec<(ElementId, [DVec2; 4])>,
}

/// The corners `chain` of `me`'s end (from its left face to its right), each stretch between two
/// of them set back into its body by its distance of `back`; `None` where that cannot be.
fn set_back(me: &Wall, at_end: bool, chain: &[DVec2], back: &[f64]) -> Option<Vec<DVec2>> {
    let into = if at_end { -1.0 } else { 1.0 };
    let line = |k: usize| {
        let along = (chain[k + 1] - chain[k]).try_normalize()?;
        Some((chain[k] + along.perp() * (into * back[k]), along))
    };
    let last = chain.len().checked_sub(2)?;
    let mut out = vec![crossing(me.face(1.0), line(0)?)?];
    for k in 0..last {
        out.push(crossing(line(k)?, line(k + 1)?)?);
    }
    out.push(crossing(me.face(-1.0), line(last)?)?);
    Some(out)
}

/// A half lap of `me`'s end at `j` with an end of `o`: its corners from its left face to its
/// right, and which stretches of them give way to a gap. `me` is the connection's primary when
/// `first` (see [`EdgeFinish::Lap`]).
fn lap(me: &Wall, at_end: bool, j: DVec2, out: DVec2, o: &Wall, o_at_end: bool, first: bool) -> Option<(Vec<DVec2>, Vec<bool>)> {
    let (left, axis, right) = (me.face(1.0), (me.start, me.dir()), me.face(-1.0));
    // a corner too sharp to make it at (as for a mitre)
    let near_enough = |chain: &[DVec2]| chain.iter().all(|p| p.distance(j) <= REACH * 2.0 * (me.half + o.half));
    if me.dir().perp_dot(o.dir()).abs() < 1e-6 {
        // in line: the left half of the primary runs on, and the half of the other across from it
        let reach = me.half.max(o.half);
        let primary_left = if first { me.left() } else { o.left() };
        let on = |side: f64| if ((me.left() * side).dot(primary_left) > 0.0) == first { out * reach } else { -out * reach };
        let l = me.left() * me.half;
        return Some((vec![j + on(1.0) + l, j + on(1.0), j + on(-1.0), j + on(-1.0) - l], vec![true; 3]));
    }
    if !first {
        let axis = (o.start, o.dir());
        return Some((vec![crossing(left, axis)?, crossing(right, axis)?], vec![true])).filter(|c| near_enough(&c.0));
    }
    let body = if at_end { me.start } else { me.end };
    let o_body = if o_at_end { o.start } else { o.end };
    let near = if (body - o.start).dot(o.left()) >= 0.0 { 1.0 } else { -1.0 };
    let (inner, outer) = (o.face(near), o.face(-near));
    Some(if (o_body - me.start).dot(me.left()) >= 0.0 {
        (vec![crossing(left, inner)?, crossing(axis, inner)?, crossing(axis, outer)?, crossing(right, outer)?], vec![true, false, false])
    } else {
        (vec![crossing(left, outer)?, crossing(axis, outer)?, crossing(axis, inner)?, crossing(right, inner)?], vec![false, false, true])
    })
    .filter(|c| near_enough(&c.0))
}

/// How `me`'s end (its end when `at_end`, else its start) is cut where `others` meet it: one
/// wall at a corner or a T, two or more at one point ([`node`]).
/// A connection between `me` and the other says how: square (a butt) makes its primary run
/// through and the other stop at its face; a bevel cuts off even a corner that is not sharp.
fn end_cut(model: &Model, me: &Wall, at_end: bool, others: &[Wall]) -> Option<EndCut> {
    let link = |o: ElementId| connection_between(model, me.id, o);
    // whether a square finish makes `me` run through (`Some(true)`) or stop at the other's face
    let butt = |o: ElementId| square_primary(model, me.id, o).map(|p| p == me.id);
    let gap = |o: ElementId| link(o).and_then(|c| c.line.gap).unwrap_or(0.0);
    // how far each stretch of the cut gives way to a gap, where its finish does not say
    let mut back: Option<Vec<f64>> = None;
    let j = if at_end { me.end } else { me.start };
    let (my_left, my_right) = (me.face(1.0), me.face(-1.0));
    // outwards: from the wall's body past this end
    let out = if at_end { me.dir() } else { -me.dir() };
    let body = if at_end { me.start } else { me.end };
    // the end stopping at a face of `o`: the one on the side of its body
    let stop_at = |o: &Wall| -> Option<Vec<DVec2>> {
        let side = if (body - o.start).dot(o.left()) >= 0.0 { 1.0 } else { -1.0 };
        let face = o.face(side);
        Some(vec![crossing(my_left, face)?, crossing(my_right, face)?])
    };
    let ends: Vec<(&Wall, bool)> = others
        .iter()
        .filter_map(|o| {
            if o.start.distance(j) <= JOIN_TOLERANCE {
                Some((o, false))
            } else if o.end.distance(j) <= JOIN_TOLERANCE {
                Some((o, true))
            // a corner of walls drawn on their faces: the axes cross inside both ends
            } else if ends_overlap(me, j, out, o, false) {
                Some((o, false))
            } else if ends_overlap(me, j, out, o, true) {
                Some((o, true))
            } else {
                None
            }
        })
        .collect();
    // a wall that runs on past `j`, whose side the ends there stop at
    let at_side = |o: &&Wall, clear: f64| {
        let t = (j - o.start).dot(o.dir());
        t > clear && t < o.length() - clear && (j - o.start).dot(o.left()).abs() <= o.half + JOIN_TOLERANCE
    };
    let off_axis = |o: &Wall| (j - o.start).dot(o.left()).abs();
    // several ends at one place of its side: well away from its own ends, and unless a connection
    // of those ends that leaves it out says something else
    let side = others
        .iter()
        .filter(|o| !ends.is_empty() && at_side(o, me.half + o.half) && me.dir().perp_dot(o.dir()).abs() > 1e-6)
        .filter(|o| ends.iter().all(|e| e.0.id != o.id && link(e.0.id).is_none_or(|c| c.joins(o.id))))
        .min_by(|a, b| off_axis(a).total_cmp(&off_axis(b)));
    // which stretches of a stopping end lie on the face it stops at
    let mut on_face: Option<Vec<bool>> = None;
    // two walls in line, end to end, are left as they are unless their connection parts or laps them
    let in_line = |o: &Wall| me.dir().perp_dot(o.dir()).abs() < 1e-6;
    let (chain, others, finish) = match ends[..] {
        [_, ..] if side.is_some() => {
            let o = side?;
            let there: Vec<(Wall, bool)> = ends.iter().map(|&(w, e)| (*w, e)).collect();
            let first = there.iter().min_by_key(|w| w.0.id).filter(|w| w.0.id < me.id);
            let made = stop(me, at_end, o, o.dir(), None, first.map_or(j, |w| w.0.at(w.1)), &there);
            let (chain, flags, met) = made.map_or((None, None, Vec::new()), |s| (Some(s.chain), Some(s.on_face), s.met));
            on_face = flags;
            (chain, std::iter::once(o.id).chain(met).collect(), WallFinish::Stops)
        }
        [(o, o_at_end)] if link(o.id).is_some_and(|c| c.finish() == EdgeFinish::Lap) && (!in_line(o) || inwards(me, at_end).dot(inwards(o, o_at_end)) < 0.0) => {
            let c = link(o.id)?;
            let first = c.primary == me.id || (c.primary != o.id && me.id < o.id);
            let made = lap(me, at_end, j, out, o, o_at_end, first);
            let (chain, gives) = made.map_or((None, Vec::new()), |(chain, gives)| (Some(chain), gives));
            // in line each gives half of a gap, at a corner one of them all of it
            back = Some(gives.iter().map(|g| if *g { if in_line(o) { gap(o.id) / 2.0 } else { gap(o.id) } } else { 0.0 }).collect());
            (chain, vec![o.id], WallFinish::Lap)
        }
        [(o, o_at_end)] if in_line(o) && gap(o.id) > 0.0 && inwards(me, at_end).dot(inwards(o, o_at_end)) < 0.0 => {
            let l = me.left() * me.half;
            let finish = match butt(o.id) {
                Some(true) => WallFinish::RunsThrough,
                Some(false) => WallFinish::Stops,
                None => WallFinish::Mitre,
            };
            (Some(vec![j + l, j - l]), vec![o.id], finish)
        }
        // a corner: one end meets another's start (the faces on the same side meet), or two ends
        // or two starts meet (opposite sides meet)
        [(o, o_at_end)] => {
            let same = at_end != o_at_end;
            let (ol, or) = (o.face(1.0), o.face(-1.0));
            let (to_left, to_right) = if same { (ol, or) } else { (or, ol) };
            let (left, right) = (crossing(my_left, to_left)?, crossing(my_right, to_right)?);
            match butt(o.id) {
                // it stops at the other's face, which runs through
                Some(false) => (stop_at(o), vec![o.id], WallFinish::Stops),
                // it runs through: square, as far as the other's outer face reaches along its
                // face on the other's side
                Some(true) => {
                    let o_body = if o_at_end { o.start } else { o.end };
                    let mine = if (o_body - me.start).dot(me.left()) >= 0.0 { my_left } else { my_right };
                    let reach = [o.face(1.0), o.face(-1.0)].into_iter().filter_map(|f| crossing(mine, f)).map(|p| (p - j).dot(out)).fold(f64::NEG_INFINITY, f64::max);
                    let at = j + out * reach;
                    let l = me.left() * me.half;
                    (reach.is_finite().then(|| vec![at + l, at - l]), vec![o.id], WallFinish::RunsThrough)
                }
                None => {
                    let reach = REACH * 2.0 * (me.half + o.half);
                    let sharp = left.distance(j) > reach || right.distance(j) > reach;
                    // a bevel asked for cuts the corner off where it reaches past the bevel
                    let asked = link(o.id).is_some_and(|c| c.finish() == EdgeFinish::Bevel);
                    let distance = link(o.id).map_or(bevel_distance(me, o), |c| c.line.bevel_distance(bevel_distance(me, o)));
                    if let Some(chain) = seam(me, j, out, o, o_at_end, [left, right]).filter(|_| !asked) {
                        (Some(chain), vec![o.id], WallFinish::Mitre)
                    } else if sharp || (asked && bevel_cuts(j, out, left, right, distance)) {
                        // the mitre gives way, the bevel itself does not
                        let half = gap(o.id) / 2.0;
                        back = Some(if corners(j, out, left, right).2 { vec![0.0, half] } else { vec![half, 0.0] });
                        (bevel(me, j, out, left, right, distance), vec![o.id], WallFinish::Bevel)
                    } else {
                        (Some(vec![left, right]), vec![o.id], WallFinish::Mitre)
                    }
                }
            }
        }
        // a T: the end on another wall's side, away from its ends; it stops at the face on its side
        [] => {
            let o = others
                .iter()
                .filter(|o| at_side(o, JOIN_TOLERANCE))
                .min_by(|a, b| off_axis(a).total_cmp(&off_axis(b)))?;
            (stop_at(o), vec![o.id], WallFinish::Stops)
        }
        // three or more walls at one point
        _ => {
            let (chain, flags, others, finish) = node(model, me, at_end, &ends);
            on_face = flags;
            (chain, others, finish)
        }
    };
    // a cut that would reach past the wall's other end cannot be made: the end is left as it is.
    // (Of several walls at one point each gives way to its neighbours only: what is left of a short
    // one between its two ends is seen to in [`footprint`].)
    let several = ends.len() > 1 || side.is_some();
    let fits = |points: &Vec<DVec2>| several || points.iter().all(|&p| (p - body).dot(out) > MARGIN);
    let unjoined = |others| Some(EndCut { chain: None, others, finish: WallFinish::Unjoined, gaps: Vec::new() });
    let Some(chain) = chain.filter(fits) else { return unjoined(others) };
    // the connection's gap: at a point of three or more, that of the one joining them all
    let across = others[0];
    // (at a wall's side, that of the connection with that wall)
    let asked = if side.is_some() { &others[..1] } else { &others[..] };
    let line = link(across).filter(|c| asked.iter().all(|o| c.joins(*o))).map(|c| c.line).filter(|l| l.gap.is_some());
    let Some((line, wide)) = line.and_then(|l| Some((l, l.gap?))) else { return Some(EndCut { chain: Some(chain), others, finish, gaps: Vec::new() }) };
    let back = back.unwrap_or_else(|| {
        let each = match finish {
            WallFinish::Stops => wide,
            WallFinish::RunsThrough => 0.0,
            _ => wide / 2.0,
        };
        // between two ends that stop side by side nothing gives way
        (0..chain.len().saturating_sub(1)).map(|k| if on_face.as_ref().is_none_or(|on| on[k]) { each } else { 0.0 }).collect()
    });
    let Some(mut short) = set_back(me, at_end, &chain, &back) else { return unjoined(others) };
    if line.square_end && finish == WallFinish::Stops {
        let reach = short.iter().map(|p| (*p - j).dot(out)).fold(f64::INFINITY, f64::min);
        let l = me.left() * me.half;
        short = vec![j + out * reach + l, j + out * reach - l];
    }
    if !fits(&short) {
        return unjoined(others);
    }
    let gaps = back.iter().enumerate().filter(|(_, b)| **b > 0.0).map(|(k, _)| (across, [chain[k], chain[k + 1], short[k + 1], short[k]])).collect();
    Some(EndCut { chain: Some(short), others, finish, gaps })
}

/// The seam between two walls that run on nearly in line, one a little beside the other or of
/// another thickness: their faces cross far from the joint or, as good as parallel, metres away,
/// and a mitre there would take a length off the one and give it to the other. They meet square
/// halfway their two ends instead. None where the mitre through `corners` lies at the joint, as it
/// does at every true corner.
fn seam(me: &Wall, j: DVec2, out: DVec2, o: &Wall, o_at_end: bool, corners: [DVec2; 2]) -> Option<Vec<DVec2>> {
    let (q, o_out) = if o_at_end { (o.end, o.dir()) } else { (o.start, -o.dir()) };
    // a bend of less than 60 degrees
    if out.dot(o_out) > -0.5 {
        return None;
    }
    let (at, n) = ((j + q) / 2.0, (out - o_out).try_normalize()?);
    if corners.iter().all(|c| (*c - at).dot(n).abs() <= me.half + o.half) {
        return None;
    }
    let line = (at, n.perp());
    Some(vec![crossing(me.face(1.0), line)?, crossing(me.face(-1.0), line)?])
}

/// Whether `me`'s end at `j` (`out` points past it) and an end of `o` lie in each other: each
/// within the other's thickness, and no farther in from the other's end than its own half
/// thickness. That is the corner of two walls drawn along their outer faces, each to the corner
/// of the outline: their axes cross inside both ends, half a thickness short of each. Without
/// this each would be an end on the other's side, both would stop at the other's face, and the
/// corner between them would be left open.
fn ends_overlap(me: &Wall, j: DVec2, out: DVec2, o: &Wall, o_at_end: bool) -> bool {
    if me.dir().perp_dot(o.dir()).abs() < 1e-6 {
        return false;
    }
    let (q, o_out) = if o_at_end { (o.end, o.dir()) } else { (o.start, -o.dir()) };
    let inside = |w: &Wall, end: DVec2, past: DVec2, p: DVec2, half: f64| {
        let along = (p - end).dot(past);
        (p - w.start).dot(w.left()).abs() <= w.half + JOIN_TOLERANCE && along <= PAST && along >= -(half + JOIN_TOLERANCE)
    };
    inside(o, q, o_out, j, me.half) && inside(me, j, out, q, o.half)
}

/// The direction from a wall's end at a joint into its body: `w`'s end when `at_end`, else its
/// start.
fn inwards(w: &Wall, at_end: bool) -> DVec2 {
    if at_end {
        -w.dir()
    } else {
        w.dir()
    }
}

/// How three or more walls whose ends meet at one point are joined.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Node {
    /// This wall runs through: with a wall in line with it on the far side both end square at the
    /// point; without one it runs on square as far as the others' faces reach. The others stop at
    /// its face, and at that of the one in line with it.
    Through(ElementId),
    /// All are cut to the centre: each meets its neighbours on either side in a mitre.
    Mitre,
}

/// The wall of `walls` in line with `w` on the far side of their point, if any: of several, the
/// thickest, then the one with the lowest id.
fn in_line(walls: &[(Wall, bool)], w: &(Wall, bool)) -> Option<(Wall, bool)> {
    let u = inwards(&w.0, w.1);
    walls
        .iter()
        .filter(|o| o.0.id != w.0.id)
        .filter(|o| {
            let v = inwards(&o.0, o.1);
            u.dot(v) < 0.0 && u.perp_dot(v).abs() < 1e-6
        })
        .max_by(|a, b| a.0.half.total_cmp(&b.0.half).then(b.0.id.cmp(&a.0.id)))
        .copied()
}

/// How the walls meeting at one point (each with whether its end, else its start, lies there) are
/// joined, the same for every one of them:
///
/// 1. a connection (the first added) with all of them among its members says it: a square finish
///    (a butt) makes its primary run through, any other finish mitres them to the centre;
/// 2. else a square-finished connection (the first added) between two of them makes its primary
///    run through;
/// 3. else, the default: of the walls with another in line with them, the thickest (then the one
///    with the lowest id) runs through, so a line of walls runs on past a wall ending against it;
///    with no two walls in line they all mitre to the centre.
fn node_join(model: &Model, walls: &[(Wall, bool)]) -> Node {
    let ids: Vec<ElementId> = walls.iter().map(|w| w.0.id).collect();
    let mut links: Vec<(ElementId, &ConnectionDef)> = ids
        .iter()
        .flat_map(|&id| model.connections_of(id))
        .filter_map(|e| match &e.shape {
            Shape::Connection(c) if !matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Apart | ConnectionKind::Joint(_)) => Some((e.id, c)),
            _ => None,
        })
        .collect();
    links.sort_by_key(|l| l.0);
    links.dedup_by_key(|l| l.0);
    let square = |c: &ConnectionDef| c.finish() == EdgeFinish::Square && ids.contains(&c.primary);
    if let Some((_, c)) = links.iter().find(|(_, c)| ids.iter().all(|&id| c.joins(id))) {
        return if square(c) { Node::Through(c.primary) } else { Node::Mitre };
    }
    if let Some((_, c)) = links.iter().find(|(_, c)| square(c) && c.members().filter(|m| ids.contains(m)).count() >= 2) {
        return Node::Through(c.primary);
    }
    walls
        .iter()
        .filter(|w| in_line(walls, w).is_some())
        .max_by(|a, b| a.0.half.total_cmp(&b.0.half).then(b.0.id.cmp(&a.0.id)))
        .map_or(Node::Mitre, |w| Node::Through(w.0.id))
}

/// How `me`'s end at a point where two or more other walls end too (`ends`, each with whether its
/// end, else its start, lies there) is cut, as [`node_join`] says for all of them: the corners of
/// its footprint from its left face to its right, the walls met, and the finish.
///
/// - **Running through** ([`Node::Through`]): the wall running through, and the one in line with
///   it, end square at the point; without one in line it runs on square to the farthest point
///   where its faces cross the others' faces. Each other wall stops at their faces on its own
///   side ([`stop`]).
/// - **Mitred to the centre** ([`Node::Mitre`]): its end is cut to a point at the joint; on either
///   side its face meets the face of its neighbour there (the next wall round the point) in a
///   mitre. Where the next wall lies half a turn or more round, it is square on that side.
///
/// With the corners comes which stretches between them lie on a face it stops at, where it does.
fn node(model: &Model, me: &Wall, at_end: bool, ends: &[(&Wall, bool)]) -> (Option<Vec<DVec2>>, Option<Vec<bool>>, Vec<ElementId>, WallFinish) {
    let mut walls: Vec<(Wall, bool)> = vec![(*me, at_end)];
    walls.extend(ends.iter().map(|&(o, e)| (*o, e)));
    let others: Vec<ElementId> = ends.iter().map(|(o, _)| o.id).collect();
    let j = if at_end { me.end } else { me.start };
    let u = inwards(me, at_end);
    let l = me.left() * me.half;
    match node_join(model, &walls) {
        Node::Through(p) => {
            let Some(&through) = walls.iter().find(|w| w.0.id == p) else { return (None, None, others, WallFinish::Unjoined) };
            let line = in_line(&walls, &through);
            if p == me.id || line.is_some_and(|q| q.0.id == me.id) {
                // in line with another: square at the point; alone: on to the others' far faces
                let reach = if line.is_some() {
                    0.0
                } else {
                    walls
                        .iter()
                        .filter(|w| w.0.id != me.id)
                        .flat_map(|w| {
                            let limit = REACH * 2.0 * (me.half + w.0.half);
                            [w.0.face(1.0), w.0.face(-1.0)]
                                .into_iter()
                                .flat_map(move |f| [me.face(1.0), me.face(-1.0)].into_iter().filter_map(move |mine| crossing(mine, f)))
                                .map(move |x| (x - j).dot(-u))
                                .filter(move |r| r.abs() <= limit)
                        })
                        .fold(0.0, f64::max)
                };
                let at = j - u * reach;
                (Some(vec![at + l, at - l]), None, others, WallFinish::RunsThrough)
            } else {
                let beside: Vec<(Wall, bool)> = walls[1..].iter().filter(|w| w.0.id != p && line.is_none_or(|q| q.0.id != w.0.id)).copied().collect();
                match stop(me, at_end, &through.0, inwards(&through.0, through.1), line.map(|q| q.0).as_ref(), through.0.at(through.1), &beside) {
                    Some(s) => (Some(s.chain), Some(s.on_face), others, WallFinish::Stops),
                    None => (None, None, others, WallFinish::Stops),
                }
            }
        }
        Node::Mitre => {
            // one point for all of them: they may be drawn a hair apart
            let j = walls.iter().min_by_key(|w| w.0.id).map_or(j, |w| w.0.at(w.1));
            let Some([next, last]) = beside(u, &walls[1..]) else { return (None, None, others, WallFinish::Unjoined) };
            let (a, b) = (node_corner(me, at_end, &next, j, 1.0), node_corner(me, at_end, &last, j, -1.0));
            // `u.perp()` is the wall's left at its start and its right at its end
            (Some(if at_end { vec![b, j, a] } else { vec![a, j, b] }), None, others, WallFinish::Mitre)
        }
    }
}

/// A wall beside another at a point, seen from that other: how far round it lies, on the side it
/// is looked for, and whether its end, else its start, is there.
#[derive(Debug, Clone, Copy)]
struct Beside {
    round: f64,
    wall: Wall,
    at_end: bool,
}

/// Of `ends`, the first round from direction `u` anticlockwise, and the first clockwise.
fn beside(u: DVec2, ends: &[(Wall, bool)]) -> Option<[Beside; 2]> {
    let turned = ends.iter().map(|w| {
        let v = inwards(&w.0, w.1);
        ((v.y.atan2(v.x) - u.y.atan2(u.x)).rem_euclid(std::f64::consts::TAU), w)
    });
    let round: Vec<(f64, &(Wall, bool))> = turned.filter(|t| t.0 > 1e-9).collect();
    let next = round.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    let last = round.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    let of = |round: f64, w: &(Wall, bool)| Beside { round, wall: w.0, at_end: w.1 };
    Some([of(next.0, next.1), of(std::f64::consts::TAU - last.0, last.1)])
}

/// The corner of `me`'s end at point `j` with the wall `n` beside it, on side `side` of the way
/// into its body (1 anticlockwise): where the faces they turn to each other cross, `me` square to
/// `j` where `n` lies half a turn round or more. Where walls of two thicknesses run on nearly
/// straight those faces cross far off or nowhere, and they meet halfway between them instead.
fn node_corner(me: &Wall, at_end: bool, n: &Beside, j: DVec2, side: f64) -> DVec2 {
    let face_of = |w: &Wall, end: bool, side: f64| {
        let into = inwards(w, end);
        (w.at(end) + into.perp() * (w.half * side), into)
    };
    let mine = face_of(me, at_end, side);
    let foot = mine.0 + mine.1 * (j - mine.0).dot(mine.1);
    if n.round >= std::f64::consts::PI - 1e-9 {
        return foot;
    }
    let near = 2.0 * (me.half + n.wall.half);
    let sharp = n.round < 2.0 / 3.0 * std::f64::consts::PI;
    if let Some(at) = crossing(mine, face_of(&n.wall, n.at_end, -side)).filter(|at| sharp || at.distance(j) <= near) {
        return at;
    }
    let halfway = (mine.1 + inwards(&n.wall, n.at_end)).try_normalize();
    halfway.and_then(|h| crossing(mine, (j, h))).unwrap_or(foot)
}

/// A wall's end where it stops at another: its corners from its left face to its right, which of
/// the stretches between them lie on the other's face, and the walls stopping there too that it
/// meets before it.
struct Stop {
    chain: Vec<DVec2>,
    on_face: Vec<bool>,
    met: Vec<ElementId>,
}

/// `me`'s end where it stops at wall `through`, that lies `along` from point `j` on; `line` is the
/// wall in line with it on the other side of `j`, whose face is stepped to where the two are not
/// as thick. `ends` are the other walls stopping there: with one beside it on its own side `me`
/// meets in a mitre, up to the face.
fn stop(me: &Wall, at_end: bool, through: &Wall, along: DVec2, line: Option<&Wall>, j: DVec2, ends: &[(Wall, bool)]) -> Option<Stop> {
    let u = inwards(me, at_end);
    let side_of = |w: &Wall, end: bool| if (w.at(!end) - through.start).dot(through.left()) >= 0.0 { 1.0 } else { -1.0 };
    let mine = side_of(me, at_end);
    let axis = j - through.left() * (j - through.start).dot(through.left());
    // the two ends of the step: the face runs on from the first along the wall, from the second back
    let near = axis + through.left() * (mine * through.half);
    let far = axis + through.left() * (mine * line.map_or(through.half, |l| l.half));
    let stepped = near.distance(far) > LINEAR_TOLERANCE;
    // where the line through `p` along `d` meets that face, the first coming from the body: the
    // point, and how far along the face it lies (the step from 0 to 1)
    let hit = |p: DVec2, d: DVec2| -> Option<(DVec2, f64)> {
        let meet = |from: DVec2, e: DVec2, most: f64| {
            let across = d.perp_dot(e);
            let k = (p - from).perp_dot(d) / -across;
            (across.abs() > 1e-12 && k >= -1e-9 && k <= most + 1e-9).then(|| (from + e * k, k.max(0.0)))
        };
        [meet(near, along, f64::INFINITY).map(|(x, k)| (x, -k)), meet(near, far - near, 1.0).filter(|_| stepped), meet(far, -along, f64::INFINITY).map(|(x, k)| (x, 1.0 + k))]
            .into_iter()
            .flatten()
            .max_by(|a, b| (a.0 - j).dot(d).total_cmp(&(b.0 - j).dot(d)))
    };
    let same_side: Vec<(Wall, bool)> = ends.iter().filter(|w| side_of(&w.0, w.1) == mine).copied().collect();
    let beside = beside(u, &same_side);
    let mut met = Vec::new();
    // its corners on one side, from its own face on, and where on the face the last one lies
    let mut corners = |side: f64, n: Option<&Beside>| -> Option<(Vec<DVec2>, f64)> {
        let plain = hit(me.at(at_end) + u.perp() * (me.half * side), u)?;
        if let Some(n) = n.filter(|n| n.round < std::f64::consts::PI) {
            let corner = node_corner(me, at_end, n, j, side);
            let on = (corner - j).try_normalize().and_then(|d| hit(j, d));
            if let Some(on) = on.filter(|_| (corner - plain.0).dot(u) > LINEAR_TOLERANCE) {
                met.push(n.wall.id);
                return Some((vec![corner, on.0], on.1));
            }
        }
        Some((vec![plain.0], plain.1))
    };
    let (one, from) = corners(1.0, beside.as_ref().map(|b| &b[0]))?;
    let (other, to) = corners(-1.0, beside.as_ref().map(|b| &b[1]))?;
    // the corners of the step between them
    let mut between: Vec<DVec2> = [(near, 0.0), (far, 1.0)].into_iter().filter(|(_, x)| stepped && (x - from) * (x - to) < -1e-12).map(|c| c.0).collect();
    if from > to {
        between.reverse();
    }
    let face = one.len() - 1..one.len() + between.len();
    let mut chain: Vec<DVec2> = one.into_iter().chain(between).chain(other.into_iter().rev()).collect();
    let mut on_face: Vec<bool> = (0..chain.len() - 1).map(|k| face.contains(&k)).collect();
    if at_end {
        chain.reverse();
        on_face.reverse();
    }
    met.sort_unstable();
    met.dedup();
    Some(Stop { chain, on_face, met })
}

/// The inner and the outer corner of a mitre through `left` and `right` at joint `j` (the outer
/// one reaches farther `out`), and whether the outer one is `left`.
fn corners(j: DVec2, out: DVec2, left: DVec2, right: DVec2) -> (DVec2, DVec2, bool) {
    if (left - j).dot(out) > (right - j).dot(out) {
        (right, left, true)
    } else {
        (left, right, false)
    }
}

/// Whether a bevel `distance` from joint `j` cuts anything off the mitre through `left` and
/// `right`: it lies short of the outer corner.
fn bevel_cuts(j: DVec2, out: DVec2, left: DVec2, right: DVec2, distance: f64) -> bool {
    let (inner, outer, _) = corners(j, out, left, right);
    let Some(m) = (outer - inner).try_normalize() else { return false };
    (j - inner).dot(m) + distance < outer.distance(inner) - LINEAR_TOLERANCE
}

/// A bevelled corner: the mitre through the corners `left` and `right` of `me`'s end at `j`, cut
/// off square at `distance` ([`bevel_distance`]) from the joint, measured along the mitre from the
/// foot of `j` on it towards its outer corner. The end's corners from its left face to its right:
/// the inner corner, where the mitre meets the bevel, and where the bevel meets the outer face.
fn bevel(me: &Wall, j: DVec2, out: DVec2, left: DVec2, right: DVec2, distance: f64) -> Option<Vec<DVec2>> {
    let (inner, outer, left_outer) = corners(j, out, left, right);
    let m = (outer - inner).try_normalize()?;
    let at = inner + m * ((j - inner).dot(m) + distance);
    let outer_face = if left_outer { me.face(1.0) } else { me.face(-1.0) };
    let cut = crossing(outer_face, (at, m.perp()))?;
    Some(if left_outer { vec![cut, at, inner] } else { vec![inner, at, cut] })
}

/// How far from the joint a bevelled corner's mitre is cut off unless the join sets it: the
/// thickness of the thicker wall.
fn bevel_distance(a: &Wall, b: &Wall) -> f64 {
    2.0 * a.half.max(b.half)
}

#[cfg(test)]
mod hard_cases;

#[cfg(test)]
mod tests {
    use crate::element::{BuildUpDef, LayerDef, Opening, PlanarDef, PlanarForm, Shape};
    use crate::model::Model;
    use crate::tile::TileGrid;
    use crate::{Element, ElementId};
    use glam::DVec2;

    fn wall(a: (f64, f64), b: (f64, f64), thickness: f64) -> Shape {
        Shape::Planar(PlanarDef {
            form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 },
            thickness,
            openings: Vec::new(),
            build_up: None,
        })
    }

    fn add(m: &mut Model, shape: Shape) -> ElementId {
        let grid = m.grid;
        m.add(Element::in_project(&grid, "w", None, shape)).unwrap()
    }

    fn volume(m: &Model, id: ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    #[test]
    fn walls_drawn_on_their_faces_to_the_corner_of_an_outline_close_that_corner() {
        // a hull of 8.06 x 5.2 m: each wall drawn along its outer face from corner to corner, so
        // its axis lies half its thickness inside and ends half the next wall's thickness short
        // of that wall's axis; the left wall is 140 thick, the others 100
        let mut m = Model::new(TileGrid::default());
        let left = add(&mut m, wall((0.07, 5.2), (0.07, 0.0), 0.14));
        let front = add(&mut m, wall((0.0, 0.05), (8.06, 0.05), 0.1));
        let right = add(&mut m, wall((8.01, 0.0), (8.01, 5.2), 0.1));
        let back = add(&mut m, wall((8.06, 5.15), (0.0, 5.15), 0.1));
        // together they fill the ring between the outline and the inside, corners and all
        let ring = 8.06 * 5.2 - (8.06 - 0.14 - 0.1) * (5.2 - 0.2);
        let all: f64 = [left, front, right, back].into_iter().map(|id| volume(&m, id)).sum();
        assert!((all - ring * 3.0).abs() < 1e-6, "{all} {}", ring * 3.0);
        // a wall that ends on the side of another, away from its ends, still stops at its face
        let inner = add(&mut m, wall((3.0, 0.1), (3.0, 5.1), 0.1));
        assert!(close(volume(&m, inner), 0.1 * 5.0 * 3.0), "{}", volume(&m, inner));
        let all: f64 = [left, front, right, back].into_iter().map(|id| volume(&m, id)).sum();
        assert!((all - ring * 3.0).abs() < 1e-6);
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// A wall from `a` to `b`, `thickness` thick, from `base` up `height`.
    fn wall_at(a: (f64, f64), b: (f64, f64), thickness: f64, base: f64, height: f64) -> Shape {
        let Shape::Planar(mut p) = wall(a, b, thickness) else { unreachable!() };
        p.form = PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base, height };
        Shape::Planar(p)
    }

    /// The volume of element `id` inside the box from `lo` to `hi`.
    fn volume_within(m: &Model, id: ElementId, lo: glam::DVec3, hi: glam::DVec3) -> f64 {
        use crate::boolean::{boolean, BooleanOp};
        use crate::profile::Profile;
        use crate::solid::{Axes, Solid};
        let size = hi - lo;
        let axes = Axes::new(glam::DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z), glam::DVec3::X, glam::DVec3::Z).unwrap();
        let block = Solid::extrude(&Profile::rectangle(size.x, size.y).unwrap(), &axes, size.z).unwrap();
        m.evaluate(id)
            .unwrap()
            .iter()
            .map(|p| match boolean(&p.solid, &block, BooleanOp::Intersection) {
                Ok(s) => s.volume(),
                Err(crate::Refusal::Empty) => 0.0,
                Err(e) => panic!("{e}"),
            })
            .sum()
    }

    /// A connection of `kind` between walls `primary` and `secondary`.
    fn connect(m: &mut Model, kind: crate::ConnectionKind, primary: ElementId, secondary: ElementId) -> Result<ElementId, crate::Refusal> {
        let grid = m.grid;
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(crate::ConnectionDef::new(kind, primary, secondary))))
    }

    /// The volume two elements have in common.
    fn common(m: &Model, a: ElementId, b: ElementId) -> f64 {
        use crate::boolean::{boolean, BooleanOp};
        let (pa, pb) = (m.evaluate(a).unwrap(), m.evaluate(b).unwrap());
        let mut v = 0.0;
        for x in &pa {
            for y in &pb {
                // both in the frame of the first's tile
                let other = y.solid.translated(m.grid.offset(y.tile, x.tile));
                v += match boolean(&x.solid, &other, BooleanOp::Intersection) {
                    Ok(s) => s.volume(),
                    Err(crate::Refusal::Empty) => 0.0,
                    Err(e) => panic!("{e}"),
                };
            }
        }
        v
    }

    /// The area of a polygon in plan.
    fn area(points: &[DVec2]) -> f64 {
        (0..points.len()).map(|i| points[i].perp_dot(points[(i + 1) % points.len()])).sum::<f64>().abs() / 2.0
    }

    #[test]
    fn a_sharp_corner_is_bevelled_or_butted_and_says_so() {
        use crate::{ConnectionKind, WallFinish, WallJointAt};
        // walls 0.2 thick, 3 m high, meeting at j = (10, 0) at an angle θ with tan(θ/2) = 1/40
        // (cos θ = 1599/1601, sin θ = 80/1601): `b` runs back from j along (−1599, 80)/1601
        let sharp = |m: &mut Model| {
            let a = add(m, wall((0.0, 0.0), (10.0, 0.0), 0.2));
            let b = add(m, wall((10.0, 0.0), (10.0 - 15.99, 0.8), 0.2));
            (a, b)
        };
        let mut m = Model::new(TileGrid::default());
        let (a, b) = sharp(&mut m);
        // the mitre runs through the inner corner I = (10 − 0.1·40, 0.1) = (6, 0.1) and the outer
        // corner O = (14, −0.1), 0.1·√1601 ≈ 4.0 m from j: farther than 8 × 0.4 = 3.2 m, so the
        // corner is bevelled 0.2 m (the thicker wall's thickness) from j along the mitre
        let root = 1601f64.sqrt();
        let at = DVec2::new(10.0 + 0.2 * 40.0 / root, -0.2 / root);
        // the bevel, square to the mitre through `at`, meets a's outer face y = −0.1 at
        // x = 10 + 0.2 / cos(θ/2) − 0.1 · tan(θ/2) = 10 + 0.005·√1601 − 0.0025
        let cut = DVec2::new(10.0 + 0.005 * root - 0.0025, -0.1);
        let a_plan = area(&[DVec2::new(0.0, -0.1), DVec2::new(0.0, 0.1), DVec2::new(6.0, 0.1), at, cut]);
        assert!((a_plan - 1.81938).abs() < 1e-5, "{a_plan}");
        // b is the mirror image across the mitre; its inner corner lies 4 m along it from j, so it
        // has 16.01 − 4 m of plain wall where a has 10 − 4
        let b_plan = a_plan - 0.2 * 6.0 + 0.2 * (16.01 - 4.0);
        assert!(close(volume(&m, a), a_plan * 3.0), "{} vs {}", volume(&m, a), a_plan * 3.0);
        assert!(close(volume(&m, b), b_plan * 3.0), "{} vs {}", volume(&m, b), b_plan * 3.0);
        assert!(close(common(&m, a, b), 0.0), "{}", common(&m, a, b));
        let finish = |m: &Model, id| m.wall_joints(id).iter().map(|j| (j.other, j.at, j.finish, j.base, j.top)).collect::<Vec<_>>();
        assert_eq!(finish(&m, a), [(b, WallJointAt::End, WallFinish::Bevel, 0.0, 3.0)]);
        assert_eq!(finish(&m, b), [(a, WallJointAt::Start, WallFinish::Bevel, 0.0, 3.0)]);

        // a butt connection instead: a runs through, square as far as b's outer face reaches on
        // a's face y = 0.1, at x = 10 + 0.1·sin θ − 0.0025·cos θ = 10.0025 (10.0025 × 0.2 × 3);
        // b stops at that face, which its faces meet 4 m and 0.0025 m along it from j
        // ((16.01 − (4 + 0.0025) / 2) × 0.2 × 3)
        connect(&mut m, ConnectionKind::Butt, a, b).unwrap();
        assert!(close(volume(&m, a), 10.0025 * 0.2 * 3.0), "{}", volume(&m, a));
        assert!(close(volume(&m, b), (16.01 - 4.0025 / 2.0) * 0.2 * 3.0), "{}", volume(&m, b));
        assert!(close(common(&m, a, b), 0.0), "{}", common(&m, a, b));
        assert_eq!(finish(&m, a), [(b, WallJointAt::End, WallFinish::RunsThrough, 0.0, 3.0)]);
        assert_eq!(finish(&m, b), [(a, WallJointAt::Start, WallFinish::Stops, 0.0, 3.0)]);
        // the same at a right angle: a runs to b's outer face x = 5.1, b stops at y = 0.1
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        connect(&mut m, ConnectionKind::Butt, a, b).unwrap();
        assert!(close(volume(&m, a), 5.1 * 0.2 * 3.0) && close(volume(&m, b), 3.9 * 0.2 * 3.0), "{} {}", volume(&m, a), volume(&m, b));
        assert_eq!(finish(&m, a)[0].2, WallFinish::RunsThrough);
    }

    #[test]
    fn walls_that_cross_are_joined_one_running_through() {
        use crate::ConnectionKind;
        // two walls 0.2 thick and 3 m high crossing at (5, 0)
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (10.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, -2.0), (5.0, 3.0), 0.2));
        // equally thick: the first drawn runs through (10 × 0.2 × 3 = 6.0), the other loses the
        // 0.2 × 0.2 where they cross ((5 − 0.2) × 0.2 × 3 = 2.88)
        assert!(close(volume(&m, a), 6.0), "{}", volume(&m, a));
        assert!(close(volume(&m, b), 2.88), "{}", volume(&m, b));
        assert!(close(common(&m, a, b), 0.0), "{}", common(&m, a, b));
        // together the plus in plan: (10 × 0.2 + 5 × 0.2 − 0.2 × 0.2) × 3 = 8.88
        assert!(close(volume(&m, a) + volume(&m, b), 8.88));
        // a butt connection makes its primary run through
        let joint = connect(&mut m, ConnectionKind::Butt, b, a).unwrap();
        assert!(close(volume(&m, b), 5.0 * 0.2 * 3.0) && close(volume(&m, a), 9.8 * 0.2 * 3.0), "{} {}", volume(&m, a), volume(&m, b));
        assert!(close(common(&m, a, b), 0.0));
        // and apart, they are not joined: both whole, overlapping by 0.2 × 0.2 × 3 = 0.12
        m.remove(joint);
        connect(&mut m, ConnectionKind::Apart, a, b).unwrap();
        assert!(close(volume(&m, a), 6.0) && close(volume(&m, b), 3.0));
        assert!(close(common(&m, a, b), 0.12), "{}", common(&m, a, b));

        // the thicker runs through: a 0.1 wall crossed by a 0.3 one drawn after it, at (2, 1)
        let mut m = Model::new(TileGrid::default());
        let thin = add(&mut m, wall((0.0, 1.0), (4.0, 1.0), 0.1));
        let thick = add(&mut m, wall((2.0, -1.0), (2.0, 3.0), 0.3));
        assert!(close(volume(&m, thick), 4.0 * 0.3 * 3.0));
        assert!(close(volume(&m, thin), 3.7 * 0.1 * 3.0), "{}", volume(&m, thin));
        // a lower wall crossing a high one: the cut is over the height they share, 1 m; above it
        // the high wall bridges over: 4.0 × 0.3 × 3 − 0.1 × 0.3 × 1 = 3.57
        let low = add(&mut m, wall_at((0.0, 2.0), (4.0, 2.0), 0.1, 0.0, 1.0));
        connect(&mut m, ConnectionKind::Butt, low, thick).unwrap();
        assert!(close(volume(&m, thick), 3.6 - 0.03), "{}", volume(&m, thick));
        assert!(close(common(&m, low, thick), 0.0));
        // a wall join takes butt, mitre or apart, between walls that meet
        assert_eq!(connect(&mut m, ConnectionKind::Splice(Default::default()), thin, thick), Err(crate::Refusal::WallJoin));
        let far = add(&mut m, wall((20.0, 0.0), (24.0, 0.0), 0.2));
        assert_eq!(connect(&mut m, ConnectionKind::Butt, far, thick), Err(crate::Refusal::NotTouching));
    }

    #[test]
    fn a_joint_holds_only_over_the_height_both_walls_share() {
        use glam::DVec3;
        // a 3 m wall meeting a 1 m wall at a corner: mitred up to 1 m, square above
        let mut m = Model::new(TileGrid::default());
        let high = add(&mut m, wall_at((0.0, 0.0), (5.0, 0.0), 0.2, 0.0, 3.0));
        let low = add(&mut m, wall_at((5.0, 0.0), (5.0, 4.0), 0.2, 0.0, 1.0));
        // below 1 m the mitre's outer corner reaches past the axis end x = 5 by the triangle
        // (5, 0), (5.1, -0.1), (5, -0.1): 0.005 m², 1 m high; above it the end is square at x = 5
        let past = |z0: f64, z1: f64| volume_within(&m, high, DVec3::new(5.0, -10.0, z0), DVec3::new(10.0, 10.0, z1));
        assert!(close(past(0.0, 1.0), 0.005), "{}", past(0.0, 1.0));
        assert!(close(past(1.0, 3.0), 0.0), "square above the low wall: {}", past(1.0, 3.0));
        // above 1 m the high wall is its plain 5.0 × 0.2, 2 m high: 2.0 m³; below, the mitred
        // trapezium 4.9 | 5.1: 1.0 m³
        assert!(close(volume_within(&m, high, DVec3::new(-1.0, -1.0, 1.0), DVec3::new(10.0, 1.0, 3.0)), 2.0));
        assert!(close(volume(&m, high), 3.0), "{}", volume(&m, high));
        // the low wall is mitred over its whole height: the trapezium 3.9 | 4.1, 1 m high
        assert!(close(volume(&m, low), 0.8), "{}", volume(&m, low));
        let (_, hi) = m.evaluate(high).unwrap()[0].solid.bounds();
        assert!(close(hi.x, 5.1) && close(hi.z, 3.0), "{hi}");

        // a 3 m wall ending in a T on a 1 m wall: it stops at the low wall's face y = 0.1 up to
        // 1 m (3.9 × 0.2 × 1 = 0.78) and runs on to its own end above it (4.0 × 0.2 × 2 = 1.6)
        let mut m = Model::new(TileGrid::default());
        let through = add(&mut m, wall_at((0.0, 0.0), (10.0, 0.0), 0.2, 0.0, 1.0));
        let tee = add(&mut m, wall_at((5.0, 0.0), (5.0, 4.0), 0.2, 0.0, 3.0));
        assert!(close(volume(&m, tee), 0.78 + 1.6), "no gap above the low wall: {}", volume(&m, tee));
        assert!(close(volume(&m, through), 10.0 * 0.2 * 1.0));

        // bases that differ: the tee stands from 2 m to 4 m on a wall from 0 m to 3 m; they share
        // 2 m to 3 m (3.9 × 0.2 × 1 = 0.78) and above 3 m it runs to its end (4.0 × 0.2 × 1 = 0.8)
        let mut m = Model::new(TileGrid::default());
        add(&mut m, wall_at((0.0, 0.0), (10.0, 0.0), 0.2, 0.0, 3.0));
        let raised = add(&mut m, wall_at((5.0, 0.0), (5.0, 4.0), 0.2, 2.0, 2.0));
        assert!(close(volume(&m, raised), 0.78 + 0.8), "{}", volume(&m, raised));
    }

    #[test]
    fn two_walls_meet_in_a_mitre_without_overlap_or_gap() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        // footprints: trapezia 4.9 | 5.1 and 3.9 | 4.1 long, 0.2 wide
        assert!(close(volume(&m, a), 1.0 * 3.0), "{}", volume(&m, a));
        assert!(close(volume(&m, b), 0.8 * 3.0), "{}", volume(&m, b));
        // together they cover the L exactly: 5.1 × 0.2 plus 0.2 × 3.9
        assert!(close(volume(&m, a) + volume(&m, b), (5.1 * 0.2 + 0.2 * 3.9) * 3.0));
    }

    #[test]
    fn walls_that_run_on_nearly_in_line_meet_at_their_ends() {
        // 20 mm beside each other and a quarter of a degree out of line: the faces cross metres
        // away; and one of half the thickness running on with a slight bend
        for (b, thickness) in [(((3.0, 0.02), (6.0, 0.033)), 0.2), (((3.0, 0.0), (6.0, 0.15)), 0.1)] {
            let mut m = Model::new(TileGrid::default());
            let a = add(&mut m, wall((0.0, 0.0), (3.0, 0.0), 0.2));
            let b = add(&mut m, wall(b.0, b.1, thickness));
            assert!((volume(&m, a) - 3.0 * 0.2 * 3.0).abs() < 0.01, "{}", volume(&m, a));
            assert!((volume(&m, b) - 3.0 * thickness * 3.0).abs() < 0.01, "{}", volume(&m, b));
            assert!(common(&m, a, b) < 1e-6, "they do not lie in each other");
        }
        // a slight bend of walls of one thickness is the mitre it was
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (3.0, 0.0), 0.2));
        add(&mut m, wall((3.0, 0.0), (6.0, 0.3), 0.2));
        assert_eq!(finishes(&m, a)[0].1, crate::WallFinish::Mitre);
        assert!(close(volume(&m, a), 1.8));
    }

    #[test]
    fn walls_meet_over_a_tile_boundary_and_at_the_end_of_a_very_long_one() {
        // a corner at the edge of the tile grid: one wall in the tile left of it, one in the tile
        // right of it (the walls are found by where they lie in the project, not in their tile)
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((-5.0, 0.0), (0.0, 0.0), 0.2));
        let b = add(&mut m, wall((0.0, 0.0), (0.0, 4.0), 0.2));
        assert_ne!(m.get(a).unwrap().tile, m.get(b).unwrap().tile);
        assert!(close(volume(&m, a), 3.0) && close(volume(&m, b), 2.4), "{} {}", volume(&m, a), volume(&m, b));
        // a wall kilometres long, at an angle: too long for the cells it would lie in, and met
        // at its far end and on its side all the same
        let mut m = Model::new(TileGrid::default());
        let long = add(&mut m, wall((0.0, 0.0), (3000.0, 3000.0), 0.2));
        let end = add(&mut m, wall((3000.0, 3000.0), (3004.0, 2996.0), 0.2));
        let tee = add(&mut m, wall((1500.0, 1500.0), (1504.0, 1496.0), 0.2));
        let plain = |length: f64| length * 0.2 * 3.0;
        let joined = |id| super::wall_join(&m, m.get(id).unwrap()).map(|j| j.extend);
        assert!(joined(end).is_some_and(|e| e[0] > 0.0 && e[1] == 0.0), "the end is cut to the corner: {:?}", joined(end));
        assert!(joined(long).is_some_and(|e| e[0] == 0.0 && e[1] > 0.0), "and so is the long wall's far end: {:?}", joined(long));
        assert!(close(volume(&m, tee), plain(32f64.sqrt() - 0.1)), "the tee stops at the long wall's face: {}", volume(&m, tee));
        assert!(volume(&m, long) > plain(18_000_000f64.sqrt()) - 0.2, "{}", volume(&m, long));
        // far from every other, a wall is made as it is
        let alone = add(&mut m, wall((100.0, 0.0), (104.0, 0.0), 0.2));
        assert!(close(volume(&m, alone), plain(4.0)));
    }

    #[test]
    fn a_wall_drawn_the_other_way_meets_the_same() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 4.0), (5.0, 0.0), 0.2));
        assert!(close(volume(&m, a), 3.0) && close(volume(&m, b), 2.4), "{} {}", volume(&m, a), volume(&m, b));
        // and two starts at one point
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((5.0, 0.0), (0.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        assert!(close(volume(&m, a), 3.0) && close(volume(&m, b), 2.4), "{} {}", volume(&m, a), volume(&m, b));
    }

    #[test]
    fn a_door_at_a_corner_goes_through_the_walls_reach_into_it() {
        let mut m = Model::new(TileGrid::default());
        let mut shape = wall((0.0, 0.0), (5.0, 0.0), 0.2);
        let Shape::Planar(p) = &mut shape else { unreachable!() };
        p.openings = vec![Opening { along: 4.5, sill: 0.0, width: 0.5, height: 2.1, framing: None }];
        let a = add(&mut m, shape);
        add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        // the mitred footprint from 4.5 on is 0.4 | 0.6 long, 0.2 wide: 0.1 m², 2.1 high
        assert!(close(volume(&m, a), 3.0 - 0.1 * 2.1), "{}", volume(&m, a));
    }

    #[test]
    fn walls_of_two_thicknesses_meet_face_to_face() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.3));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.1));
        // the L's footprint: 5.05 × 0.3 plus 0.1 × 3.85, shared without overlap
        let total = volume(&m, a) + volume(&m, b);
        assert!(close(total, (5.05 * 0.3 + 0.1 * 3.85) * 3.0), "{total}");
        assert!(close(volume(&m, a), 1.5 * 3.0), "{}", volume(&m, a));
    }

    #[test]
    fn a_wall_ending_on_another_stops_at_its_face() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (10.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        assert!(close(volume(&m, a), 10.0 * 0.2 * 3.0), "the wall it ends on runs through");
        assert!(close(volume(&m, b), 3.9 * 0.2 * 3.0), "{}", volume(&m, b));
        // from the other side
        let c = add(&mut m, wall((6.0, -3.0), (6.0, 0.0), 0.2));
        assert!(close(volume(&m, c), 2.9 * 0.2 * 3.0), "{}", volume(&m, c));
    }

    #[test]
    fn a_joined_wall_keeps_its_openings() {
        let mut m = Model::new(TileGrid::default());
        let window = Opening { along: 1.0, sill: 0.9, width: 1.2, height: 1.2, framing: None };
        let shape = Shape::Planar(PlanarDef {
            form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 },
            thickness: 0.2,
            openings: vec![window],
            build_up: None,
        });
        let a = add(&mut m, shape);
        add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        assert!(close(volume(&m, a), 3.0 - 1.2 * 1.2 * 0.2), "{}", volume(&m, a));
    }

    #[test]
    fn layered_walls_join_layer_by_layer() {
        let layered = |a: (f64, f64), b: (f64, f64)| {
            let layers = vec![
                LayerDef { material: "brick".into(), thickness: 0.1, cavity: false },
                LayerDef { material: "air".into(), thickness: 0.05, cavity: true },
                LayerDef { material: "block".into(), thickness: 0.1, cavity: false },
            ];
            let Shape::Planar(p) = wall(a, b, 0.25) else { unreachable!() };
            Shape::Planar(p.with_build_up(Some(BuildUpDef { id: "cavity wall".into(), layers })))
        };
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, layered((0.0, 0.0), (5.0, 0.0)));
        add(&mut m, layered((5.0, 0.0), (5.0, 4.0)));
        let parts = m.evaluate(a).unwrap();
        assert_eq!(parts.len(), 2, "two layers, the cavity is empty");
        assert!(parts.iter().all(|p| p.material.is_some()));
        // the whole wall's footprint is the trapezium 4.875 | 5.125 long, 0.25 wide; the layers fill
        // it but for the cavity, which is 0.05 wide along the same mitre
        let whole = (4.875 + 5.125) / 2.0 * 0.25 * 3.0;
        let cavity = 5.0 * 0.05 * 3.0;
        assert!(close(volume(&m, a), whole - cavity), "{} vs {}", volume(&m, a), whole - cavity);
    }

    #[test]
    fn walls_that_do_not_share_a_height_or_meet_too_sharply_stay_as_they_are() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let Shape::Planar(mut p) = wall((5.0, 0.0), (5.0, 4.0), 0.2) else { unreachable!() };
        if let PlanarForm::Wall { base, .. } = &mut p.form {
            *base = 3.0;
        }
        add(&mut m, Shape::Planar(p));
        assert!(close(volume(&m, a), 5.0 * 0.2 * 3.0), "the other stands on top of it");
        // 2° apart: the mitre would reach metres out
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let back = 2f64.to_radians();
        let b = add(&mut m, wall((5.0, 0.0), (5.0 - 5.0 * back.cos(), 5.0 * back.sin()), 0.2));
        assert!(close(volume(&m, a), 5.0 * 0.2 * 3.0));
        // not even a bevel fits: the mitre's inner corner lies 0.1 / tan 1° ≈ 5.7 m back, past
        // the walls' other ends; that is told
        let told = m.wall_joints(a);
        assert_eq!(told.iter().map(|j| (j.other, j.finish)).collect::<Vec<_>>(), [(b, crate::WallFinish::Unjoined)]);
    }

    #[test]
    fn a_square_finish_set_on_a_wall_join_makes_its_primary_run_through() {
        use crate::{ConnectionDef, ConnectionKind, EdgeFinish, LineJoin, WallFinish};
        // a right-angled corner of 0.2 walls, 3 m high, joined as a mitre whose finish is set to
        // square: a (the primary) runs to b's outer face x = 5.1 (5.1 × 0.2 × 3 = 3.06), b stops
        // at a's face y = 0.1 (3.9 × 0.2 × 3 = 2.34)
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        let grid = m.grid;
        let c = ConnectionDef { line: LineJoin { finish: Some(EdgeFinish::Square), bevel: None, ..Default::default() }, ..ConnectionDef::new(ConnectionKind::Mitre, a, b) };
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(c))).unwrap();
        assert!(close(volume(&m, a), 3.06) && close(volume(&m, b), 2.34), "{} {}", volume(&m, a), volume(&m, b));
        assert_eq!(m.wall_joints(b)[0].finish, WallFinish::Stops);
        // a bevel at the thicker wall's thickness, 0.2 from the joint, lies past the right
        // angle's outer corner (0.1·√2 from it): the plain mitre, told as one (3.0 and 2.4)
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        let c = ConnectionDef { line: LineJoin { finish: Some(EdgeFinish::Bevel), bevel: None, ..Default::default() }, ..ConnectionDef::new(ConnectionKind::Mitre, a, b) };
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(c))).unwrap();
        assert!(close(volume(&m, a), 3.0) && close(volume(&m, b), 2.4), "{} {}", volume(&m, a), volume(&m, b));
        assert_eq!(m.wall_joints(a)[0].finish, WallFinish::Mitre);
    }

    #[test]
    fn the_bevel_distance_is_a_setting_of_the_join() {
        use crate::{ConnectionDef, ConnectionKind, EdgeFinish, LineJoin, Refusal, WallFinish};
        // the right-angled corner of 0.2 walls, 3 m high, bevelled at 0.05 from the joint (5, 0)
        // along the mitre: h = 0.1·√2 − 0.05 short of the outer corner (5.1, −0.1). What lies
        // past it is a right-angled triangle of area h² in plan, half in each wall: each loses
        // h²/2 × 3 m, a 3.0 − 1.5h² and b 2.4 − 1.5h²
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        let grid = m.grid;
        let bevelled = |bevel: f64| ConnectionDef { line: LineJoin { finish: Some(EdgeFinish::Bevel), bevel: Some(bevel), ..Default::default() }, ..ConnectionDef::new(ConnectionKind::Mitre, a, b) };
        // a distance that is none is refused
        for wrong in [0.0, -0.1, f64::NAN] {
            assert_eq!(m.add(Element::in_project(&grid, "j", None, Shape::Connection(bevelled(wrong)))).err(), Some(Refusal::NotPositive));
        }
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(bevelled(0.05)))).unwrap();
        let h = 0.1 * 2f64.sqrt() - 0.05;
        assert!(close(volume(&m, a), 3.0 - 1.5 * h * h) && close(volume(&m, b), 2.4 - 1.5 * h * h), "{} {}", volume(&m, a), volume(&m, b));
        assert!(common(&m, a, b) < 1e-9);
        assert_eq!(m.wall_joints(a)[0].finish, WallFinish::Bevel);
        // written with the join, and read back
        let text = serde_json::to_string(&bevelled(0.05)).unwrap();
        assert!(text.ends_with(r#""line":{"finish":"bevel","bevel":0.05}}"#), "{text}");
        assert_eq!(serde_json::from_str::<ConnectionDef>(&text).unwrap(), bevelled(0.05));
    }

    /// Three walls 0.2 thick and 3 m high ending at j = (5, 0): `a` from (0, 0), `b` up to
    /// (5, 4) and `c` on to (9, 0).
    fn three_at_one_point(m: &mut Model) -> (ElementId, ElementId, ElementId) {
        let a = add(m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        let c = add(m, wall((5.0, 0.0), (9.0, 0.0), 0.2));
        (a, b, c)
    }

    /// The finish wall `id` is told with towards each other wall, by the other's id.
    fn finishes(m: &Model, id: ElementId) -> Vec<(ElementId, crate::WallFinish)> {
        let mut told: Vec<_> = m.wall_joints(id).iter().map(|j| (j.other, j.finish)).collect();
        told.sort_by_key(|t| t.0);
        told
    }

    #[test]
    fn three_walls_at_one_point_join_one_running_through_by_default() {
        use crate::WallFinish::{RunsThrough, Stops};
        // a and c run on in one line, as thick as each other: a (the lower id) and c run through
        // and end square at j, a 5 × 0.6 = 3.0 and c 4 × 0.6 = 2.4; b stops at their face y = 0.1,
        // 3.9 × 0.6 = 2.34. Together 7.74, the area of the T times 3 m: no volume in common
        let mut m = Model::new(TileGrid::default());
        let (a, b, c) = three_at_one_point(&mut m);
        let v = [a, b, c].map(|id| volume(&m, id));
        assert!(close(v[0], 3.0) && close(v[1], 2.34) && close(v[2], 2.4), "{v:?}");
        assert!(common(&m, a, b) < 1e-9 && common(&m, b, c) < 1e-9 && common(&m, a, c) < 1e-9);
        assert_eq!(finishes(&m, a), [(b, RunsThrough), (c, RunsThrough)]);
        assert_eq!(finishes(&m, b), [(a, Stops), (c, Stops)]);
        assert_eq!(finishes(&m, c), [(a, RunsThrough), (b, RunsThrough)]);
        // a thicker wall across the line does not break it: with b 0.3 thick, a and c still run
        // through and b stops at y = 0.1 (3.9 × 0.3 × 3 = 3.51)
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.3));
        let c = add(&mut m, wall((5.0, 0.0), (9.0, 0.0), 0.2));
        let v = [a, b, c].map(|id| volume(&m, id));
        assert!(close(v[0], 3.0) && close(v[1], 3.51) && close(v[2], 2.4), "{v:?}");
    }

    #[test]
    fn three_walls_at_one_point_with_no_two_in_line_mitre_to_the_centre() {
        use crate::WallFinish::Mitre;
        // three walls 0.2 thick, 4 m long and 3 m high at 120° from j = (0, 0): each end is cut to
        // a point at j, its corners where its faces cross its neighbours', h / tan 60° = 0.1/√3
        // back along it. Each loses two triangles h·(h/√3)/2: (0.8 − 0.01/√3) × 3 = 2.4 − 0.03/√3
        let mut m = Model::new(TileGrid::default());
        let (s, c) = (3f64.sqrt() / 2.0, 0.5);
        let ids = [(4.0, 0.0), (-4.0 * c, 4.0 * s), (-4.0 * c, -4.0 * s)].map(|p| add(&mut m, wall((0.0, 0.0), p, 0.2)));
        for &id in &ids {
            assert!(close(volume(&m, id), 2.4 - 0.03 / 3f64.sqrt()), "{}", volume(&m, id));
            assert!(finishes(&m, id).iter().all(|f| f.1 == Mitre) && finishes(&m, id).len() == 2);
        }
        assert!(common(&m, ids[0], ids[1]) < 1e-9 && common(&m, ids[1], ids[2]) < 1e-9 && common(&m, ids[0], ids[2]) < 1e-9);
    }

    #[test]
    fn a_connection_of_three_walls_sets_which_runs_through_or_mitres_them_all() {
        use crate::{ConnectionDef, ConnectionKind, WallFinish::*};
        let grid = TileGrid::default();
        // a butt of b, a and c: b, its primary, runs square to the others' far face y = −0.1
        // (4.1 × 0.6 = 2.46); a and c stop at its faces x = 4.9 and 5.1 (2.94 and 2.34)
        let mut m = Model::new(grid);
        let (a, b, c) = three_at_one_point(&mut m);
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(ConnectionDef::of(ConnectionKind::Butt, &[b, a, c]).unwrap()))).unwrap();
        let v = [a, b, c].map(|id| volume(&m, id));
        assert!(close(v[0], 2.94) && close(v[1], 2.46) && close(v[2], 2.34), "{v:?}");
        assert_eq!(finishes(&m, b), [(a, RunsThrough), (c, RunsThrough)]);
        assert_eq!(finishes(&m, a), [(b, Stops), (c, Stops)]);
        // a mitre of the three: all to the centre. a and c meet square at j and each loses a
        // triangle 0.1 × 0.1 / 2 to b (× 3 m: 0.015); b loses two (0.03)
        let mut m = Model::new(grid);
        let (a, b, c) = three_at_one_point(&mut m);
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(ConnectionDef::of(ConnectionKind::Mitre, &[a, b, c]).unwrap()))).unwrap();
        let v = [a, b, c].map(|id| volume(&m, id));
        assert!(close(v[0], 2.985) && close(v[1], 2.37) && close(v[2], 2.385), "{v:?}");
        assert_eq!(finishes(&m, b), [(a, Mitre), (c, Mitre)]);
        assert!(common(&m, a, b) < 1e-9 && common(&m, b, c) < 1e-9 && common(&m, a, c) < 1e-9);
        // a member that does not meet the others is refused; so is one named twice
        let d = add(&mut m, wall((20.0, 0.0), (25.0, 0.0), 0.2));
        let far = ConnectionDef::of(ConnectionKind::Butt, &[a, b, d]).unwrap();
        assert_eq!(m.add(Element::in_project(&grid, "j", None, Shape::Connection(far))).err(), Some(crate::Refusal::NotTouching));
        let twice = ConnectionDef::of(ConnectionKind::Butt, &[a, b, a]).unwrap();
        assert_eq!(m.add(Element::in_project(&grid, "j", None, Shape::Connection(twice))).err(), Some(crate::Refusal::SameMember));
        // with a floor among them they all stop at it, square only
        let outline = vec![DVec2::new(0.0, -1.0), DVec2::new(9.0, -1.0), DVec2::new(9.0, 4.0), DVec2::new(0.0, 4.0)];
        let floor = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        let before = [volume(&m, a), volume(&m, b)];
        let mixed = ConnectionDef::of(ConnectionKind::Butt, &[floor, a, b]).unwrap();
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(mixed))).unwrap();
        // (they stand on it, so they lose nothing, and their own corner stays as it was)
        assert!([volume(&m, a), volume(&m, b)].iter().zip(before).all(|(now, was)| close(*now, was)));
        let mixed = ConnectionDef::of(ConnectionKind::Mitre, &[floor, a, b]).unwrap();
        assert_eq!(m.add(Element::in_project(&grid, "j", None, Shape::Connection(mixed))).err(), Some(crate::Refusal::TwoMembers));
    }

    /// Two walls at a corner, the first 300 thick along x, the second 200 along y, joined so.
    fn corner(line: crate::LineJoin) -> (Model, [ElementId; 3]) {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.3));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        let c = crate::ConnectionDef { line, ..crate::ConnectionDef::new(crate::ConnectionKind::Mitre, a, b) };
        let grid = m.grid;
        let j = m.add(Element::in_project(&grid, "j", None, Shape::Connection(c))).unwrap();
        (m, [a, b, j])
    }

    #[test]
    fn a_half_lap_shares_the_corner_and_leaves_nothing_open() {
        use crate::{EdgeFinish, LineJoin, WallFinish};
        let (m, [a, b, _]) = corner(LineJoin { finish: Some(EdgeFinish::Lap), ..LineJoin::default() });
        assert_eq!(m.wall_joints(a)[0].finish, WallFinish::Lap);
        // the first: its outer half to 5.1, its inner half to 4.9; the second from the first's axis
        assert!(close(volume(&m, a), (5.1 + 4.9) * 0.15 * 3.0), "{}", volume(&m, a));
        assert!(close(volume(&m, b), 4.0 * 0.2 * 3.0), "{}", volume(&m, b));
        assert!(common(&m, a, b) < 1e-9);
    }

    #[test]
    fn a_gap_keeps_two_walls_apart_and_is_filled_for_every_finish() {
        use crate::{EdgeFinish, LineJoin};
        for finish in [EdgeFinish::Square, EdgeFinish::Mitre, EdgeFinish::Bevel, EdgeFinish::Lap] {
            let bevel = (finish == EdgeFinish::Bevel).then_some(0.05);
            let line = LineJoin { finish: Some(finish), bevel, ..LineJoin::default() };
            let (tight, [a, b, j]) = corner(line);
            assert!(tight.evaluate(j).unwrap().is_empty(), "no gap, no filling");
            let all = volume(&tight, a) + volume(&tight, b);
            let (m, [a, b, j]) = corner(LineJoin { gap: Some(0.01), ..line });
            let filled = volume(&m, j);
            assert!(filled > 0.005, "{finish:?} {filled}");
            // the filling is just what the walls gave
            assert!((volume(&m, a) + volume(&m, b) + filled - all).abs() < 1e-9, "{finish:?}: {filled}");
            assert!(common(&m, a, b) < 1e-9 && common(&m, a, j) < 1e-9 && common(&m, b, j) < 1e-9);
            let (open, [_, _, j]) = corner(LineJoin { gap: Some(0.01), open: true, ..line });
            assert!(open.evaluate(j).unwrap().is_empty());
        }
        // the one that stops, stops a centimetre short of the other's face
        let (m, [_, b, j]) = corner(LineJoin { finish: Some(EdgeFinish::Square), gap: Some(0.01), ..LineJoin::default() });
        assert!(close(volume(&m, b), (4.0 - 0.15 - 0.01) * 0.2 * 3.0));
        assert!(close(volume(&m, j), 0.01 * 0.2 * 3.0));
    }

    #[test]
    fn a_gap_between_walls_in_line_on_a_side_and_at_a_slant() {
        use crate::{ConnectionDef, ConnectionKind, EdgeFinish, LineJoin};
        let join = |a: Shape, b: Shape, kind: ConnectionKind, line: LineJoin| {
            let mut m = Model::new(TileGrid::default());
            let (a, b) = (add(&mut m, a), add(&mut m, b));
            let j = add(&mut m, Shape::Connection(ConnectionDef { line, ..ConnectionDef::new(kind, a, b) }));
            let v = [a, b, j].map(|id| volume(&m, id));
            assert!(common(&m, a, b) < 1e-9);
            v
        };
        let gap = LineJoin { gap: Some(0.01), ..LineJoin::default() };
        let (one, two) = (wall((0.0, 0.0), (5.0, 0.0), 0.2), wall((5.0, 0.0), (9.0, 0.0), 0.2));
        // in line: half each, or a half lap with a step in the joint
        let [a, b, j] = join(one.clone(), two.clone(), ConnectionKind::Mitre, gap);
        assert!(close(a, 4.995 * 0.6) && close(b, 3.995 * 0.6) && close(j, 0.006), "{a} {b} {j}");
        let [a, b, j] = join(one.clone(), two, ConnectionKind::Mitre, LineJoin { finish: Some(EdgeFinish::Lap), ..gap });
        assert!((a + b + j - 9.0 * 0.6).abs() < 1e-9 && j > 0.006 && (a - b - 0.6).abs() < 1e-9, "{a} {b} {j}");
        // on a side
        let [_, b, j] = join(one.clone(), wall((2.0, 0.0), (2.0, 3.0), 0.2), ConnectionKind::Butt, gap);
        assert!(close(b, 2.89 * 0.6) && close(j, 0.006), "{b} {j}");
        // across
        let [_, b, j] = join(one.clone(), wall((2.0, -3.0), (2.0, 3.0), 0.2), ConnectionKind::Butt, gap);
        assert!((b - 5.78 * 0.6).abs() < 1e-9 && close(j, 0.012), "{b} {j}");
        // at a slant: an end parallel to the face leaves an even gap, a square one a wedge
        let slant = wall((2.0, 0.0), (5.0, 3.0), 0.2);
        let [_, b, j] = join(one.clone(), slant.clone(), ConnectionKind::Butt, gap);
        let [_, b2, j2] = join(one, slant, ConnectionKind::Butt, LineJoin { square_end: true, ..gap });
        assert!(close(j, 0.01 * 0.2 * std::f64::consts::SQRT_2 * 3.0), "{j}");
        assert!(j2 > j + 0.05 && (b + j - b2 - j2).abs() < 1e-9, "{j} {j2}");
    }

    #[test]
    fn a_connection_written_before_it_had_more_members_reads_and_writes_the_same() {
        use crate::{ConnectionDef, ConnectionKind, LineJoin};
        let old = r#"{"kind":"butt","primary":1,"secondary":2}"#;
        let c: ConnectionDef = serde_json::from_str(old).unwrap();
        assert_eq!((c.kind, c.others.len(), c.line), (ConnectionKind::Butt, 0, LineJoin::default()));
        assert_eq!(c.members().count(), 2);
        assert_eq!(serde_json::to_string(&c).unwrap(), old);
        // with a third member it writes it, and reads it back
        let three = ConnectionDef::of(ConnectionKind::Mitre, &[c.primary, c.secondary, ElementId(3)]).unwrap();
        let text = serde_json::to_string(&three).unwrap();
        assert_eq!(text, r#"{"kind":"mitre","primary":1,"secondary":2,"others":[3]}"#);
        assert_eq!(serde_json::from_str::<ConnectionDef>(&text).unwrap(), three);
    }

    #[test]
    fn a_wall_that_stops_goes_into_the_other_by_a_depth_or_core_to_core() {
        use crate::{ConnectionDef, ConnectionKind, LineJoin, Refusal};
        let layered = |shape: Shape, layers: &[f64]| {
            let Shape::Planar(mut p) = shape else { unreachable!() };
            p.build_up = Some(BuildUpDef { id: "b".into(), layers: layers.iter().map(|t| LayerDef { material: "m".into(), thickness: *t, cavity: false }).collect() });
            Shape::Planar(p)
        };
        // a wall along x, and one from its middle to the left of it, whose body begins at y = 0.1
        let made = |line: LineJoin| {
            let mut m = Model::new(TileGrid::default());
            let a = add(&mut m, layered(wall((0.0, 0.0), (5.0, 0.0), 0.2), &[0.03, 0.12, 0.05]));
            let b = add(&mut m, layered(wall((2.0, 0.0), (2.0, 4.0), 0.2), &[0.05, 0.15]));
            let grid = m.grid;
            let c = ConnectionDef { line, ..ConnectionDef::new(ConnectionKind::Butt, a, b) };
            m.add(Element::in_project(&grid, "j", None, Shape::Connection(c))).map(|_| [volume(&m, a), volume(&m, b)])
        };
        let near = |got: [f64; 2], want: [f64; 2]| assert!(close(got[0], want[0]) && close(got[1], want[1]), "{got:?} {want:?}");
        near(made(LineJoin::default()).unwrap(), [3.0, 3.9 * 0.6]);
        // 50 mm deep over its whole thickness: 0.05 x 0.2 x 3
        near(made(LineJoin { rebate: Some(0.05), ..LineJoin::default() }).unwrap(), [3.0 - 0.03, 3.9 * 0.6 + 0.03]);
        // its second layer (0.15) through the other's last one (0.05) to its core
        let through = 0.05 * 0.15 * 3.0;
        near(made(LineJoin { core: Some([1, 1]), ..LineJoin::default() }).unwrap(), [3.0 - through, 3.9 * 0.6 + through]);
        assert_eq!(made(LineJoin { rebate: Some(0.2), ..LineJoin::default() }), Err(Refusal::TooDeep));
        assert_eq!(made(LineJoin { core: Some([5, 0]), ..LineJoin::default() }), Err(Refusal::NoLayers));
        assert_eq!(made(LineJoin { rebate: Some(0.05), gap: Some(0.01), ..LineJoin::default() }), Err(Refusal::GapAndRebate));
    }

    #[test]
    fn the_outer_layer_of_a_wall_goes_round_its_end_at_a_corner() {
        use crate::{BuildUpDef, ConnectionDef, ConnectionKind, LayerDef, LineJoin};
        let layer = |material: &str, thickness| LayerDef { material: material.into(), thickness, cavity: false };
        // brick of 100 and concrete of 200; the other wall stands to the left, inside, or to the right
        for (side, wraps) in [(1.0, "brick"), (-1.0, "concrete")] {
            let made = |wrapped: bool| {
                let mut m = Model::new(TileGrid::default());
                let Shape::Planar(mut p) = wall((0.0, 0.0), (5.0, 0.0), 0.3) else { unreachable!() };
                p.build_up = Some(BuildUpDef { id: "cavity".into(), layers: vec![layer("brick", 0.1), layer("concrete", 0.2)] });
                let a = add(&mut m, Shape::Planar(p));
                let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0 * side), 0.2));
                add(&mut m, Shape::Connection(ConnectionDef { line: LineJoin { wrapped, ..LineJoin::default() }, ..ConnectionDef::new(ConnectionKind::Butt, a, b) }));
                let of = |material: &str| m.evaluate(a).unwrap().into_iter().filter(|p| p.material.as_deref() == Some(material)).map(|p| p.solid.volume()).sum::<f64>();
                [of("brick"), of("concrete"), volume(&m, a), volume(&m, b)]
            };
            let (plain, round) = (made(false), made(true));
            // as much wall as before, and what the layer gains the other gives
            assert!((plain[2] - round[2]).abs() < 1e-9 && (plain[3] - round[3]).abs() < 1e-9, "{plain:?} {round:?}");
            let gained = 0.1 * 0.2 * 3.0;
            let grows = if wraps == "brick" { round[0] - plain[0] } else { round[1] - plain[1] };
            assert!((grows - gained).abs() < 1e-9, "{wraps}: {plain:?} {round:?}");
        }
    }

    #[test]
    fn a_post_in_the_corner_of_two_walls_takes_its_room_from_both() {
        use crate::{ConnectionDef, ConnectionKind, EdgePiece, ProfileDef};
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0), 0.2));
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0), 0.2));
        let before = volume(&m, a) + volume(&m, b);
        let grid = m.grid;
        let edge = Some(EdgePiece { profile: ProfileDef::Rectangle { width: 0.1, height: 0.1 }, material: Some("softwood".into()) });
        let j = m.add(Element::in_project(&grid, "j", None, Shape::Connection(ConnectionDef { edge, ..ConnectionDef::new(ConnectionKind::Mitre, a, b) }))).unwrap();
        let post = m.evaluate(j).unwrap();
        assert_eq!((post.len(), post[0].class, post[0].material.as_deref()), (1, "IfcMember", Some("softwood")));
        assert!(close(volume(&m, j), 0.1 * 0.1 * 3.0), "{}", volume(&m, j));
        assert!(close(volume(&m, a) + volume(&m, b) + volume(&m, j), before), "{} {before}", volume(&m, a) + volume(&m, b));
    }
}
