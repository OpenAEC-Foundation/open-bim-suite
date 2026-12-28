//! Line joins of planar elements beside two walls: a wall and a slab (a floor, a roof, a
//! ceiling), or two slabs, where they meet along a line. Two walls are joined in plan, band by
//! band (see `joins`).
//!
//! A connection element between the two makes the join, and its properties say how
//! ([`ConnectionDef::finish`]):
//!
//! - **Square** (a butt): the primary runs through and the secondary stops at its face: the
//!   secondary loses what it has in common with the primary. A floor over a wall: the floor runs
//!   over the wall, which stops under it (the floor is the primary), or the wall runs past the
//!   floor's edge, which stops against it (the wall is the primary). A cavity of the primary is
//!   its own: the secondary leaves nothing in it.
//! - **Mitre**: both are cut by the plane through their inner corner (where their faces towards
//!   each other meet) and their outer corner (where their faces away from each other meet), both
//!   lines along the edge they meet at: what of each lies on the other's side of it, near the
//!   edge, goes. A corner so sharp that its outer corner lies farther than eight times their
//!   thicknesses together from the joint is bevelled.
//! - **Bevel**: the mitre, with what lies past the plane square to it at the bevel distance from
//!   the joint (where their middle planes meet), towards the outer corner, taken off both. The
//!   bevel distance is a setting of the join ([`crate::LineJoin::bevel`]); by default the
//!   thicker one's thickness.
//!
//! Three or more elements at one line (a floor with the wall under it and the one on it, two floors
//! on a wall, a roof plane on a wall and a floor) are joined square in one connection, its members in
//! the order they go in: each stops at the faces of all that are named before it. Two walls among
//! them make their own corner or T, as without the connection.
//!
//! - **Lap**: a half lap of two: what they have in common is parted along the primary's middle
//!   plane. The primary keeps the half away from the secondary (of two that run parallel, the upper
//!   half), the secondary the other.
//!
//! A square join may let the one that stops into the one that runs through, which makes room for it:
//! by a depth ([`crate::LineJoin::rebate`]), or with one layer of its build-up up to one layer of the
//! other's ([`crate::LineJoin::core`]: core meets core, the finishes stop at the face). A profile may
//! lie along the edge ([`crate::EdgePiece`]: a corner post, a ridge beam), for which both make room.
//!
//! A framed system (a timber frame wall, a floor of panels) joins a wall or a slab as one of them:
//! by the room it takes, its members cut at the other's face.
//!
//! A gap ([`crate::LineJoin::gap`], the joint of prefab elements) keeps them apart: square, who
//! stops does so that much before the other's face; in a mitre or a bevel each stands back half
//! of it. It is a body of its own, unless it is left open.
//!
//! A join never lengthens either: a mitre meets face to face only where both reach the plane.
//! The two never have volume in common after it. Two that run parallel (two level floors) are
//! joined square only.
//!
//! Which runs through is always the connection's primary; [`crate::Model::line_join_default`]
//! gives the order a join is made with when nothing else is said.
//!
//! A join is made with the bodies the two have before any cut or line join (their wall corners
//! included), so joins never depend on each other.
//!
//! A layer of a build-up does not say what it is (a core, an insulation, a finish), so which layer
//! is the core is a setting of the join.

use crate::boolean::{boolean, difference, BooleanOp};
use crate::element::{ConnectionDef, ConnectionKind, EdgeFinish, Element, ElementId, PartSolid, PlanarDef, PlanarForm, Shape, SystemDef};
use crate::model::{Kind, Model, JOIN_TOLERANCE};
use crate::profile::Profile;
use crate::solid::{Axes, Solid};
use crate::tile::TileKey;
use crate::{Refusal, LINEAR_TOLERANCE};
use glam::{DMat3, DVec2, DVec3};

/// A corner whose outer corner lies farther from the joint than this many times the two
/// thicknesses together is bevelled (as for walls).
const REACH: f64 = 8.0;

/// Two that have less than this in common (m³) only touch.
const SHARED: f64 = 1e-6;

/// A planar element (or a framed system) in a join, in one tile's frame: a point of its middle
/// plane, the plane's normal, half its thickness, its body before any cut (of a system the room it
/// takes) and the middle of its body's corners.
struct Leaf {
    /// Of a system: which ways its members stand out past that room, and how far. Those on its
    /// edges lie with their middle on them.
    out: Vec<(DVec3, f64)>,
    point: DVec3,
    normal: DVec3,
    half: f64,
    parts: Vec<Solid>,
    centre: DVec3,
}

/// What a member of a line join is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Wall,
    Slab,
    System,
}

/// What element `id` of `model` is in a line join; none for what takes no part in one (a stair).
fn planar(model: &Model, id: ElementId) -> Option<Sort> {
    match &model.get(id)?.shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => Some(Sort::Wall),
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => Some(Sort::Slab),
        Shape::System(_) => Some(Sort::System),
        _ => None,
    }
}

/// Whether connection `c` is a line join this module makes: between walls, slabs and framed
/// systems, not of walls or of systems alone, and no cut (a cut says what becomes of them).
pub(crate) fn applies(model: &Model, c: &ConnectionDef) -> bool {
    if matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Joint(_)) {
        return false;
    }
    // (a wall along an arc has no straight line to join on)
    if c.members().filter_map(|id| model.get(id)).any(|e| e.arc().is_some()) {
        return false;
    }
    let Some(sorts) = c.members().map(|id| planar(model, id)).collect::<Option<Vec<Sort>>>() else { return false };
    [Sort::Wall, Sort::System].into_iter().all(|alone| sorts.iter().any(|s| *s != alone))
}

/// The members of square join `c` that go before `me`, whose faces it stops at. Two walls make
/// their corner in plan (see `joins`).
fn before<'a>(model: &'a Model, c: &'a ConnectionDef, me: ElementId) -> impl Iterator<Item = ElementId> + 'a {
    c.members().take_while(move |id| *id != me).filter(move |id| meets_here(model, me, *id))
}

/// The members of square join `c` that go after `me`, which stop at its faces.
fn after<'a>(model: &'a Model, c: &'a ConnectionDef, me: ElementId) -> impl Iterator<Item = ElementId> + 'a {
    c.members().skip_while(move |id| *id != me).skip(1).filter(move |id| meets_here(model, me, *id))
}

/// Whether two members of a join are cut at each other here: not two walls, nor two systems, which
/// make their own corner.
fn meets_here(model: &Model, a: ElementId, b: ElementId) -> bool {
    let (a, b) = (planar(model, a), planar(model, b));
    a != b || a == Some(Sort::Slab)
}

/// The middle plane of planar element `p` (a point, its unit normal) and half its thickness, its
/// coordinates moved by `offset`. A slab's thickness lies under its top, square to its slope.
fn middle(p: &PlanarDef, offset: DVec3) -> Option<(DVec3, DVec3, f64)> {
    let half = p.total_thickness() / 2.0;
    match &p.form {
        PlanarForm::Wall { start, end, base, .. } => {
            let d = (*end - *start).try_normalize()?;
            Some((start.extend(*base) + offset, d.perp().extend(0.0), half))
        }
        PlanarForm::Slab { outline, top, slope, .. } => {
            let n = outline.len();
            let Some(s) = slope.filter(|s| s.angle.abs() > 1e-9 && n >= 3) else {
                return Some((outline.first()?.extend(top - half) + offset, DVec3::Z, half));
            };
            // as the slab is made: rising from its eave inwards, to the left of an outline that
            // runs anticlockwise
            let (a, b) = (outline[s.edge % n], outline[(s.edge + 1) % n]);
            let along = (b - a).try_normalize()?;
            let area: f64 = (0..n).map(|k| outline[k].perp_dot(outline[(k + 1) % n])).sum();
            let d = if area >= 0.0 { along.perp() } else { -along.perp() };
            let (sin, cos) = s.angle.sin_cos();
            let normal = (-d * sin).extend(cos);
            Some((a.extend(*top) - normal * half + offset, normal, half))
        }
        PlanarForm::Stair { .. } => None,
    }
}

/// Element `id` as a leaf of a join in the frame of tile `tile`: the room it takes, its cavities
/// with it.
fn leaf(model: &Model, id: ElementId, tile: TileKey) -> Result<Leaf, Refusal> {
    let mut e = model.get(id).ok_or(Refusal::Missing)?.clone();
    if let Shape::Planar(PlanarDef { build_up: Some(b), .. }) = &mut e.shape {
        b.layers.iter_mut().for_each(|l| l.cavity = false);
    }
    leaf_of(model, &e, tile)
}

/// As [`leaf`], of the element as it is given.
fn leaf_of(model: &Model, e: &Element, tile: TileKey) -> Result<Leaf, Refusal> {
    let offset = model.grid.offset(e.tile, tile);
    if let Shape::System(s) = &e.shape {
        return system_leaf(model, e, s, offset);
    }
    let Shape::Planar(p) = &e.shape else { return Err(Refusal::WallJoin) };
    let (point, normal, half) = middle(p, offset).ok_or(Refusal::WallJoin)?;
    let parts: Vec<Solid> = model.body(e)?.into_iter().map(|part| part.solid.translated(offset)).collect();
    let corners: Vec<DVec3> = parts.iter().flat_map(|s| s.positions.iter().copied()).collect();
    if corners.is_empty() {
        return Err(Refusal::Empty);
    }
    let centre = corners.iter().copied().sum::<DVec3>() / corners.len() as f64;
    Ok(Leaf { out: Vec::new(), point, normal, half, parts, centre })
}

/// System `s` of element `e` as a leaf: the room between its outermost faces, over its outline.
fn system_leaf(model: &Model, e: &Element, s: &SystemDef, offset: DVec3) -> Result<Leaf, Refusal> {
    let along = (s.end - s.start).try_normalize().ok_or(Refusal::ZeroLength)?;
    let (x, origin) = (along.extend(0.0), s.start.extend(s.base) + offset);
    // up its own face: up for one that stands, up its slope for one that lies
    let (up, slant) = if s.lies() { ((along.perp() * s.pitch.cos()).extend(s.pitch.sin()), s.pitch.cos()) } else { (DVec3::Z, 1.0) };
    let normal = x.cross(up);
    let corners: Vec<DVec3> = model.body(e)?.iter().flat_map(|p| p.solid.positions.clone()).map(|q| q + offset).collect();
    let depths = corners.iter().map(|q| (*q - origin).dot(normal)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| (lo.min(d), hi.max(d)));
    if depths.1 - depths.0 <= LINEAR_TOLERANCE {
        return Err(Refusal::Empty);
    }
    let length = (s.end - s.start).length();
    let ring: Vec<DVec2> = match s.outline.len() {
        0 => [(0.0, 0.0), (length, 0.0), (length, s.height), (0.0, s.height)].map(|(u, v)| DVec2::new(u, v / slant)).to_vec(),
        _ if s.lies() => s.outline.iter().map(|q| DVec2::new((*q - s.start).dot(along), (*q - s.start).dot(along.perp()) / slant)).collect(),
        _ => s.outline.clone(),
    };
    let room = Solid::extrude(&Profile::new(ring, Vec::new())?, &Axes::new(origin + normal * depths.0, x, normal)?, depths.1 - depths.0)?;
    let centre = room.positions.iter().copied().sum::<DVec3>() / room.positions.len() as f64;
    let past = |way: DVec3| farthest(&corners, way) - farthest(&room.positions, way);
    let out = [x, -x, up, -up].into_iter().map(|way| (way, past(way))).filter(|(_, far)| *far > LINEAR_TOLERANCE).collect();
    Ok(Leaf { out, point: origin + normal * (depths.0 + depths.1) / 2.0, normal, half: (depths.1 - depths.0) / 2.0, parts: vec![room], centre })
}

/// How far the farthest of `points` lies the way `way` points.
fn farthest(points: &[DVec3], way: DVec3) -> f64 {
    points.iter().map(|p| p.dot(way)).fold(f64::NEG_INFINITY, f64::max)
}

/// The box round solids `parts`.
fn bounds(parts: &[Solid]) -> (DVec3, DVec3) {
    parts.iter().map(Solid::bounds).fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), (a, b)| (lo.min(a), hi.max(b)))
}

/// Whether two leaves meet: the boxes round them touch, within the join tolerance.
fn meet(a: &Leaf, b: &Leaf) -> bool {
    let ((alo, ahi), (blo, bhi)) = (bounds(&a.parts), bounds(&b.parts));
    let reach = DVec3::splat(JOIN_TOLERANCE);
    (alo - reach).cmplt(bhi).all() && (blo - reach).cmplt(ahi).all()
}

/// The joins the walls, slabs and framed systems `ids` of `model` have yet to get: one with each
/// other they share room with now and no connection joins them to, in the order and of the kind
/// [`Model::line_join_default`] gives. Two walls make their corner without one.
pub(crate) fn wanted(model: &Model, ids: &[ElementId]) -> Vec<ConnectionDef> {
    let mut bodies: std::collections::BTreeMap<ElementId, Vec<PartSolid>> = Default::default();
    let mut seen = std::collections::BTreeSet::new();
    let mut found = Vec::new();
    for id in ids {
        let Some((e, sort)) = model.get(*id).zip(planar(model, *id)) else { continue };
        for other in [Kind::Wall, Kind::Slab, Kind::System].into_iter().flat_map(|kind| model.near_element(kind, e, 0.0)) {
            let pair = (e.id.min(other.id), e.id.max(other.id));
            if other.id == e.id || !seen.insert(pair) || (sort, planar(model, other.id)) == (Sort::Wall, Some(Sort::Wall)) {
                continue;
            }
            if model.connections_of(e.id).any(|j| matches!(&j.shape, Shape::Connection(c) if c.joins(other.id))) {
                continue;
            }
            for id in [e.id, other.id] {
                bodies.entry(id).or_insert_with(|| model.evaluate(id).unwrap_or_default());
            }
            if share(model, &bodies[&e.id], &bodies[&other.id]) {
                found.extend(model.line_join_default(e.id, other.id));
            }
        }
    }
    found
}

/// Whether bodies `a` and `b` have room in common, more than where they only touch.
fn share(model: &Model, a: &[PartSolid], b: &[PartSolid]) -> bool {
    a.iter().any(|x| {
        let (lo, hi) = x.solid.bounds();
        b.iter().any(|y| {
            let y = y.solid.translated(model.grid.offset(y.tile, x.tile));
            let (from, to) = y.bounds();
            (hi.min(to) - lo.max(from)).min_element() > LINEAR_TOLERANCE && boolean(&x.solid, &y, BooleanOp::Intersection).is_ok_and(|s| s.volume() > SHARED)
        })
    })
}

/// Whether connection `c` (one [`applies`] to) can be made: butt, mitre or apart between
/// different planar elements that meet (each one that is named before it), which for a mitre or a
/// bevel are two that do not run parallel. One of which nothing would be left is refused.
pub(crate) fn connection(model: &Model, c: &ConnectionDef) -> Result<(), Refusal> {
    let members: Vec<ElementId> = c.members().collect();
    if (1..members.len()).any(|i| members[..i].contains(&members[i])) {
        return Err(Refusal::SameMember);
    }
    // a half lap has no gap
    if !matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre | ConnectionKind::Apart) || c.finish() == EdgeFinish::Lap && c.line.gap.is_some() {
        return Err(Refusal::WallJoin);
    }
    if c.kind != ConnectionKind::Apart && members.len() > 2 && (c.finish() != EdgeFinish::Square || c.line.core.is_some() || c.edge.is_some()) {
        return Err(Refusal::TwoMembers);
    }
    let leaves = members.iter().map(|id| leaf(model, *id, TileKey::default())).collect::<Result<Vec<Leaf>, Refusal>>()?;
    if (1..leaves.len()).any(|k| !leaves[..k].iter().any(|before| meet(before, &leaves[k]))) {
        return Err(Refusal::NotTouching);
    }
    if c.kind != ConnectionKind::Apart && matches!(c.finish(), EdgeFinish::Mitre | EdgeFinish::Bevel) {
        mitre(&leaves[0], &leaves[1], c)?;
    }
    if c.kind != ConnectionKind::Apart && c.edge.is_some() {
        piece(model, c, TileKey::default())?;
    }
    if c.kind != ConnectionKind::Apart && c.finish() == EdgeFinish::Square && c.line.enters() {
        for (k, me) in members.iter().enumerate() {
            for id in before(model, c, *me) {
                let theirs = &leaves[members.iter().position(|m| *m == id).unwrap_or(0)];
                if depths(model, c, id, theirs)?.into_iter().any(|d| d >= 2.0 * theirs.half - LINEAR_TOLERANCE) {
                    return Err(Refusal::TooDeep);
                }
                layer_of(model, c, *me, &leaves[k])?;
            }
        }
    }
    // (only what lies wholly within the others can lose all it has to them)
    let slack = DVec3::splat(LINEAR_TOLERANCE + c.line.gap.unwrap_or(0.0));
    for (id, mine) in members.iter().zip(&leaves).skip(1).filter(|_| c.kind != ConnectionKind::Apart && c.finish() == EdgeFinish::Square) {
        let Some(me) = model.get(*id) else { continue };
        let boxes = leaves.iter().filter(|l| !std::ptr::eq(*l, mine)).map(|l| bounds(&l.parts));
        let (from, to) = boxes.reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b))).unwrap_or_default();
        let (lo, hi) = bounds(&mine.parts);
        if (from - slack).cmple(lo).all() && (to + slack).cmpge(hi).all() {
            let (tools, body) = (removals(model, c, me)?, leaf(model, *id, me.tile)?);
            if !tools.is_empty() && body.parts.iter().all(|part| matches!(difference(part, &tools), Err(Refusal::Empty))) {
                return Err(Refusal::Empty);
            }
        }
    }
    Ok(())
}

/// How deep what stops goes into `theirs`, member `id` of join `c`, from its face on the side its
/// normal points to and from the other.
fn depths(model: &Model, c: &ConnectionDef, id: ElementId, theirs: &Leaf) -> Result<[f64; 2], Refusal> {
    let Some(core) = c.line.core else { return Ok([c.line.rebate.unwrap_or(0.0); 2]) };
    let Some(Shape::Planar(p)) = model.get(id).map(|e| &e.shape) else { return Err(Refusal::NoLayers) };
    let (from, to) = layer_at(p, core[usize::from(id != c.primary)])?;
    // the layers of a slab run down from its top, those of a wall from its right to its left
    Ok(if matches!(p.form, PlanarForm::Wall { .. }) { [2.0 * theirs.half - to, from] } else { [from, 2.0 * theirs.half - to] })
}

/// From where to where layer `k` of `p` lies in it, from its first face; none that is a cavity.
pub(crate) fn layer_at(p: &PlanarDef, k: u8) -> Result<(f64, f64), Refusal> {
    let Some(b) = &p.build_up else { return if k == 0 { Ok((0.0, p.total_thickness())) } else { Err(Refusal::NoLayers) } };
    let layer = b.layers.get(usize::from(k)).filter(|l| !l.cavity).ok_or(Refusal::NoLayers)?;
    let from: f64 = b.layers[..usize::from(k)].iter().map(|l| l.thickness).sum();
    Ok((from, from + layer.thickness))
}

/// What of `mine`, member `id` of join `c`, goes on into what runs through: its core, or all of it.
fn layer_of<'a>(model: &Model, c: &ConnectionDef, id: ElementId, mine: &'a Leaf) -> Result<&'a [Solid], Refusal> {
    let Some(core) = c.line.core else { return Ok(&mine.parts) };
    let Some(Shape::Planar(p)) = model.get(id).map(|e| &e.shape) else { return Err(Refusal::NoLayers) };
    let k = core[usize::from(id != c.primary)];
    layer_at(p, k)?;
    let layers = p.build_up.as_ref().map_or(1, |b| b.layers.len());
    // (a layer of which nothing is left cannot be told from the others)
    if mine.parts.len() != layers { Err(Refusal::NoLayers) } else { Ok(&mine.parts[usize::from(k)..=usize::from(k)]) }
}

/// The room `mine`, member `me` of square join `c`, takes in `theirs`, member `id` before it.
fn entering(model: &Model, c: &ConnectionDef, (me, mine): (ElementId, &Leaf), (id, theirs): (ElementId, &Leaf)) -> Result<Vec<Solid>, Refusal> {
    if !c.line.enters() {
        return Ok(Vec::new());
    }
    let deep = depths(model, c, id, theirs)?;
    let mut room = Vec::new();
    for (side, deep) in [1.0, -1.0].into_iter().zip(deep) {
        if deep <= LINEAR_TOLERANCE || !reaches_past(mine, theirs, side) {
            continue;
        }
        let strip = beyond(theirs.point + theirs.normal * (side * (theirs.half - deep)), theirs.normal * side, mine, theirs)?;
        for part in layer_of(model, c, me, mine)? {
            let Some(part) = common(part, &strip)? else { continue };
            for other in &theirs.parts {
                room.extend(common(&part, other)?);
            }
        }
    }
    Ok(room)
}

/// What two solids have in common; none where that is nothing.
fn common(a: &Solid, b: &Solid) -> Result<Option<Solid>, Refusal> {
    match boolean(a, b, BooleanOp::Intersection) {
        Ok(both) => Ok(Some(both)),
        Err(Refusal::Empty) => Ok(None),
        Err(why) => Err(why),
    }
}

/// Whether `mine` reaches past the face of `theirs` its normal points out of (`side` 1), or past
/// the other (-1).
fn reaches_past(mine: &Leaf, theirs: &Leaf, side: f64) -> bool {
    mine.parts.iter().flat_map(|s| &s.positions).any(|p| (*p - theirs.point).dot(theirs.normal) * side > theirs.half + LINEAR_TOLERANCE)
}

/// All of `a` and `b` that lies on the side `normal` points to of the plane through `point`, as a block.
fn beyond(point: DVec3, normal: DVec3, a: &Leaf, b: &Leaf) -> Result<Solid, Refusal> {
    let ((alo, ahi), (blo, bhi)) = (bounds(&a.parts), bounds(&b.parts));
    let around = (alo.min(blo), ahi.max(bhi));
    past(point, normal, normal.any_orthonormal_vector(), (around.1 - around.0).length() + (point - around.0).length() + 1.0, around)
}

/// What a half lap takes of `me`: the half of what it shares with `theirs` that the other keeps.
fn lapped(c: &ConnectionDef, me: ElementId, mine: &Leaf, theirs: &Leaf) -> Result<Vec<Solid>, Refusal> {
    let first = me == c.primary;
    let (a, b) = if first { (mine, theirs) } else { (theirs, mine) };
    // away from the secondary; the upper half where they run parallel
    let away = if a.normal.cross(b.normal).length() < 1e-6 { a.normal.z >= 0.0 } else { (b.centre - a.point).dot(a.normal) < 0.0 };
    let out = if away == first { -a.normal } else { a.normal };
    let half = beyond(a.point, out, a, b)?;
    let mut tools = Vec::new();
    for part in &theirs.parts {
        tools.extend(common(part, &half)?);
    }
    Ok(tools)
}

/// Whether join `c` has a profile along its edge.
pub(crate) fn has_piece(c: &ConnectionDef) -> bool {
    c.edge.is_some() && c.kind != ConnectionKind::Apart
}

/// The profile along the edge of join `c`, in the frame of tile `tile`: along the line where the
/// middle planes of its two members cross, as far as both reach. Its height is square to the
/// primary; between two that slope it stands in the plane that halves them.
pub(crate) fn piece(model: &Model, c: &ConnectionDef, tile: TileKey) -> Result<Solid, Refusal> {
    let of = c.edge.as_ref().ok_or(Refusal::Empty)?;
    if !c.others.is_empty() {
        return Err(Refusal::TwoMembers);
    }
    let (a, b) = (leaf(model, c.primary, tile)?, leaf(model, c.secondary, tile)?);
    let Corner { edge, joint, inner, outer } = corner(&a, &b)?;
    let slopes = |l: &Leaf| (0.01..0.99).contains(&l.normal.z.abs());
    let bisector = (outer - inner).try_normalize().filter(|_| slopes(&a) && slopes(&b));
    let up = bisector.unwrap_or(a.normal);
    let up = if up.z < -1e-9 { -up } else { up };
    let reach = |l: &Leaf| l.parts.iter().flat_map(|s| &s.positions).map(|p| (*p - joint).dot(edge)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| (lo.min(t), hi.max(t)));
    let ((alo, ahi), (blo, bhi)) = (reach(&a), reach(&b));
    let (lo, hi) = (alo.max(blo), ahi.min(bhi));
    if hi - lo <= LINEAR_TOLERANCE {
        return Err(Refusal::NotTouching);
    }
    Solid::extrude(&of.profile.profile()?, &Axes::new(joint + edge * lo, up.cross(edge), edge)?, hi - lo)
}

/// The profile along the edge as a part of the connection; none where it has none or it cannot be
/// made.
pub(crate) fn piece_part(model: &Model, c: &ConnectionDef) -> Option<PartSolid> {
    let solid = piece(model, c, TileKey::default()).ok().filter(|_| has_piece(c))?;
    Some(PartSolid { class: "IfcMember", solid, material: c.edge.as_ref().and_then(|e| e.material.clone()) })
}

/// Where two leaves that do not run parallel meet: the direction of their edge, and in the section
/// through the middle of the two bodies the point where their middle planes cross, the one where
/// their faces towards each other do and the one where their faces away from each other do.
struct Corner {
    edge: DVec3,
    joint: DVec3,
    inner: DVec3,
    outer: DVec3,
}

fn corner(a: &Leaf, b: &Leaf) -> Result<Corner, Refusal> {
    let e = a.normal.cross(b.normal).try_normalize().ok_or(Refusal::Parallel)?;
    // on which side of the other's middle plane each body lies
    let side = |l: &Leaf, of: &Leaf| if (l.centre - of.point).dot(of.normal) < 0.0 { -1.0 } else { 1.0 };
    let (side_a, side_b) = (side(a, b), side(b, a));
    // the point on both middle planes offset by `oa` and `ob`
    let c0 = (a.centre + b.centre) / 2.0;
    let rows = DMat3::from_cols(a.normal, b.normal, e).transpose();
    if rows.determinant().abs() < 1e-12 {
        return Err(Refusal::Parallel);
    }
    let inverse = rows.inverse();
    let at = |oa: f64, ob: f64| inverse * DVec3::new(a.normal.dot(a.point) + oa, b.normal.dot(b.point) + ob, e.dot(c0));
    Ok(Corner { edge: e, joint: at(0.0, 0.0), inner: at(side_b * a.half, side_a * b.half), outer: at(-side_b * a.half, -side_a * b.half) })
}

/// Where two leaves are split: the direction of the edge they meet at, a point of the plane
/// through their inner and outer corners, and its normal, pointing to the side of `b`; where it is
/// bevelled, a point of the bevel's plane and its normal, pointing away from the joint; and how
/// far from the edge the cuts reach.
struct Split {
    edge: DVec3,
    point: DVec3,
    normal: DVec3,
    bevel: Option<(DVec3, DVec3)>,
    reach: f64,
}

/// The mitre between leaves `a` and `b` as connection `c` asks for it.
fn mitre(a: &Leaf, b: &Leaf, c: &ConnectionDef) -> Result<Split, Refusal> {
    let Corner { edge: e, joint, inner, outer } = corner(a, b)?;
    let span = outer - inner;
    let m = span.try_normalize().ok_or(Refusal::Degenerate)?;
    let mut normal = e.cross(m).try_normalize().ok_or(Refusal::Degenerate)?;
    // towards b: the way into b's body from the edge, in its own plane
    let mut into_b = e.cross(b.normal);
    if into_b.dot(b.centre - joint) < 0.0 {
        into_b = -into_b;
    }
    if normal.dot(into_b) < 0.0 {
        normal = -normal;
    }
    let reach = REACH * 2.0 * (a.half + b.half);
    let sharp = outer.distance(joint) > reach;
    let distance = c.line.bevel_distance(2.0 * a.half.max(b.half));
    let along = (joint - inner).dot(m) + distance;
    let bevel = ((c.finish() == EdgeFinish::Bevel || sharp) && along < span.length() - LINEAR_TOLERANCE).then(|| (inner + m * along, m));
    Ok(Split { edge: e, point: joint - normal * (joint - inner).dot(normal), normal, bevel, reach: reach + outer.distance(joint) })
}

/// What lies on the side `normal` points to of the plane through `point`, within `reach` of that
/// point across `edge` (a direction in the plane), and all along `edge` over the box `around`: a
/// block.
fn past(point: DVec3, normal: DVec3, edge: DVec3, reach: f64, (lo, hi): (DVec3, DVec3)) -> Result<Solid, Refusal> {
    let centre = (lo + hi) / 2.0;
    let foot = point + edge * (centre - point).dot(edge);
    let length = 2.0 * ((hi - lo).length() + (centre - point).length()) + 1.0;
    Solid::extrude(&Profile::rectangle(length, 2.0 * reach)?, &Axes::new(foot, edge, normal)?, reach)
}

/// The room of a gap `gap` wide off the faces of `theirs` that `mine` reaches past: its body moved
/// that far, by no more than its own thickness at a time.
fn spaced(mine: &Leaf, theirs: &Leaf, gap: f64) -> Vec<Solid> {
    let steps = (gap / (2.0 * theirs.half)).ceil().clamp(1.0, 64.0) as usize;
    let mut room = Vec::new();
    for side in [1.0, -1.0] {
        if !reaches_past(mine, theirs, side) {
            continue;
        }
        for k in 1..=steps {
            let by = theirs.normal * (side * gap * k as f64 / steps as f64);
            room.extend(theirs.parts.iter().map(|s| s.translated(by)));
        }
    }
    room
}

/// What `tools`, which take `theirs` out of the room of `mine`, take of the members that stand out
/// past that room: where `theirs` ends at an edge of it, or short of the far side of the members on
/// it, those go with what they lie against. Nothing within the room.
fn past_edges(mine: &Leaf, theirs: &Leaf, tools: &[Solid]) -> Vec<Solid> {
    let reach = |l: &Leaf, way: DVec3| l.parts.iter().map(|s| farthest(&s.positions, way)).fold(f64::NEG_INFINITY, f64::max);
    let ways: Vec<DVec3> = mine
        .out
        .iter()
        .filter(|(way, far)| (-LINEAR_TOLERANCE..*far).contains(&(reach(theirs, *way) - reach(mine, *way))))
        .map(|(way, far)| *way * *far)
        .collect();
    // and round a corner of it, where it ends at both edges
    let corners = ways.iter().enumerate().flat_map(|(k, a)| ways[k + 1..].iter().filter(move |b| a.dot(**b).abs() < 1e-9).map(move |b| *a + *b));
    let by: Vec<DVec3> = ways.iter().copied().chain(corners).collect();
    by.into_iter().flat_map(|by| tools.iter().filter_map(move |t| difference(&t.translated(by), &mine.parts).ok())).collect()
}

/// What a mitre or a bevel takes of `mine`, `back` metres before the plane it is split along: what
/// lies on the other's side near the edge, and past the bevel.
fn mitred(mine: &Leaf, theirs: &Leaf, c: &ConnectionDef, back: f64) -> Result<Vec<Solid>, Refusal> {
    let split = mitre(mine, theirs, c)?;
    let (alo, ahi) = bounds(&mine.parts);
    let (blo, bhi) = bounds(&theirs.parts);
    let around = (alo.min(blo), ahi.max(bhi));
    let mut tools = vec![past(split.point - split.normal * back, split.normal, split.edge, split.reach, around)?];
    if let Some((point, normal)) = split.bevel {
        tools.push(past(point, normal, split.edge, split.reach, around)?);
    }
    Ok(tools)
}

/// What line join `c` takes out of its member `me`, in the frame of `me`'s tile.
pub(crate) fn removals(model: &Model, c: &ConnectionDef, me: &Element) -> Result<Vec<Solid>, Refusal> {
    let square = c.finish() == EdgeFinish::Square;
    if c.kind == ConnectionKind::Apart || !c.joins(me.id) {
        return Ok(Vec::new());
    }
    let mut tools: Vec<Solid> = if has_piece(c) { vec![piece(model, c, me.tile)?] } else { Vec::new() };
    if square && me.id == c.primary && !c.line.enters() {
        return Ok(tools);
    }
    let mine = leaf(model, me.id, me.tile)?;
    if !square {
        let theirs = leaf(model, if me.id == c.primary { c.secondary } else { c.primary }, me.tile)?;
        tools.extend(if c.finish() == EdgeFinish::Lap { lapped(c, me.id, &mine, &theirs)? } else { mitred(&mine, &theirs, c, c.line.gap.unwrap_or(0.0) / 2.0)? });
        return Ok(tools);
    }
    for id in before(model, c, me.id) {
        let theirs = leaf(model, id, me.tile)?;
        let mut taken = c.line.gap.map(|gap| spaced(&mine, &theirs, gap)).unwrap_or_default();
        let room = entering(model, c, (me.id, &mine), (id, &theirs))?;
        for part in &theirs.parts {
            match if room.is_empty() { Ok(part.clone()) } else { difference(part, &room) } {
                Ok(rest) => taken.push(rest),
                Err(Refusal::Empty) => {}
                Err(why) => return Err(why),
            }
        }
        tools.extend(past_edges(&mine, &theirs, &taken));
        tools.extend(taken);
    }
    if c.line.enters() {
        for id in after(model, c, me.id) {
            let theirs = leaf(model, id, me.tile)?;
            tools.extend(entering(model, c, (id, &theirs), (me.id, &mine))?);
        }
    }
    Ok(tools)
}

/// The filling of the gap line join `c` leaves between its members, in the frame of tile (0, 0):
/// what the gap takes of each beyond what a join without one does. Nothing without a gap, or with
/// one left open.
pub(crate) fn filling(model: &Model, c: &ConnectionDef) -> Vec<PartSolid> {
    let edge = piece_part(model, c);
    let Some(gap) = c.line.gap.filter(|_| c.line.filled() && c.kind != ConnectionKind::Apart) else { return edge.into_iter().collect() };
    let tile = TileKey::default();
    let square = c.finish() == EdgeFinish::Square;
    let mut made: Vec<Solid> = Vec::new();
    for me in c.members().filter_map(|id| model.get(id)) {
        // the room the gap takes of it, and what the join takes of it anyway
        let room = || -> Result<(Leaf, Vec<Solid>, Vec<Solid>), Refusal> {
            let (body, mine) = (leaf_of(model, me, tile)?, leaf(model, me.id, tile)?);
            if !square {
                let theirs = leaf(model, if me.id == c.primary { c.secondary } else { c.primary }, tile)?;
                let mut wide = mitred(&mine, &theirs, c, gap / 2.0)?;
                wide.truncate(1);
                return Ok((body, wide, mitred(&mine, &theirs, c, 0.0)?));
            }
            let (mut wide, mut taken) = (Vec::new(), Vec::new());
            for id in before(model, c, me.id) {
                let theirs = leaf(model, id, tile)?;
                wide.extend(spaced(&mine, &theirs, gap));
                taken.extend(theirs.parts);
            }
            Ok((body, wide, taken))
        };
        let Ok((body, wide, taken)) = room() else { continue };
        for part in &body.parts {
            for space in &wide {
                let Ok(solid) = boolean(part, space, BooleanOp::Intersection) else { continue };
                let without: Vec<Solid> = taken.iter().chain(&made).cloned().collect();
                if let Ok(rest) = if without.is_empty() { Ok(solid) } else { difference(&solid, &without) } {
                    made.push(rest);
                }
            }
        }
    }
    // (the profile along the edge lies in it)
    if let Some(edge) = &edge {
        made = made.into_iter().filter_map(|s| difference(&s, std::slice::from_ref(&edge.solid)).ok()).collect();
    }
    crate::joins::grout(made).into_iter().chain(edge).collect()
}

#[cfg(test)]
mod tests {
    use crate::element::{PlanarDef, PlanarForm, Shape, Slope};
    use crate::model::Model;
    use crate::tile::TileGrid;
    use crate::{ConnectionDef, ConnectionKind, EdgeFinish, Element, ElementId, LineJoin};
    use glam::DVec2;

    fn add(m: &mut Model, shape: Shape) -> ElementId {
        let grid = m.grid;
        m.add(Element::in_project(&grid, "e", None, shape)).unwrap()
    }

    fn volume(m: &Model, id: ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// The volume two elements have in common.
    fn common(m: &Model, a: ElementId, b: ElementId) -> f64 {
        use crate::boolean::{boolean, BooleanOp};
        let (pa, pb) = (m.evaluate(a).unwrap(), m.evaluate(b).unwrap());
        let mut v = 0.0;
        for x in &pa {
            for y in &pb {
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

    /// A wall along y from (0, 0) to (0, 4), 0.2 thick (x from −0.1 to 0.1), 3 m high.
    fn wall() -> Shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(0.0, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    /// A level slab over the rectangle from `lo` to `hi`, `thickness` thick under `top`.
    fn slab(lo: (f64, f64), hi: (f64, f64), top: f64, thickness: f64) -> Shape {
        let outline = vec![DVec2::new(lo.0, lo.1), DVec2::new(hi.0, lo.1), DVec2::new(hi.0, hi.1), DVec2::new(lo.0, hi.1)];
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness, openings: Vec::new(), build_up: None })
    }

    fn join(m: &mut Model, kind: ConnectionKind, primary: ElementId, secondary: ElementId, finish: Option<EdgeFinish>) -> Result<ElementId, crate::Refusal> {
        let grid = m.grid;
        let c = ConnectionDef { line: LineJoin { finish, bevel: None, ..Default::default() }, ..ConnectionDef::new(kind, primary, secondary) };
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(c)))
    }

    #[test]
    fn what_shares_room_and_is_not_joined_yet_is_found() {
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        // a wall across its end, which makes its corner by itself
        let across = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        let over = add(&mut m, slab((-0.1, -0.1), (5.1, 4.0), 3.0, 0.2));
        // under the walls, which stand on it: nothing in common
        let under = add(&mut m, slab((-0.1, -0.1), (5.1, 4.0), 0.0, 0.2));
        let far = add(&mut m, slab((20.0, 0.0), (25.0, 4.0), 3.0, 0.2));
        let pairs = |m: &Model, ids: &[ElementId]| m.line_joins_wanted(ids).iter().map(|c| (c.primary, c.secondary)).collect::<Vec<_>>();
        assert_eq!(pairs(&m, &[w]), [(over, w)]);
        assert_eq!(pairs(&m, &[w, across, over, under, far]), [(over, w), (over, across)]);
        assert!(pairs(&m, &[under, far]).is_empty());
        // made, they have nothing in common and are not found again
        let grid = m.grid;
        for c in m.line_joins_wanted(&[over]) {
            m.add(Element::in_project(&grid, "j", None, Shape::Connection(c))).unwrap();
        }
        assert!(close(common(&m, w, over), 0.0) && close(common(&m, across, over), 0.0));
        assert!(pairs(&m, &[w, across, over, under, far]).is_empty());
    }

    #[test]
    fn a_floor_over_a_wall_runs_over_it_or_stops_against_it_as_the_join_says() {
        // the wall (2.4 m³) under a floor from x = −0.1 to 5.1, y from 0 to 4, 0.2 thick under
        // 3.0 (5.2 × 4 × 0.2 = 4.16 m³): they have the wall's top 0.2 × 0.2 × 4 = 0.16 m³ in common
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 3.0, 0.2));
        assert!(close(common(&m, w, f), 0.16), "unjoined they overlap: {}", common(&m, w, f));
        // the floor runs over the wall: the wall stops under it, 2.4 − 0.16 = 2.24
        let j = join(&mut m, ConnectionKind::Butt, f, w, None).unwrap();
        assert!(close(volume(&m, w), 2.24) && close(volume(&m, f), 4.16), "{} {}", volume(&m, w), volume(&m, f));
        assert!(close(common(&m, w, f), 0.0));
        m.remove(j);
        // the wall runs up past the floor's edge: the floor stops against it, 4.16 − 0.16 = 4.0
        let j = join(&mut m, ConnectionKind::Butt, w, f, None).unwrap();
        assert!(close(volume(&m, w), 2.4) && close(volume(&m, f), 4.0), "{} {}", volume(&m, w), volume(&m, f));
        assert!(close(common(&m, w, f), 0.0));
        m.remove(j);
        // a mitre kind with a square finish set is square too: the primary (the floor) runs over
        join(&mut m, ConnectionKind::Mitre, f, w, Some(EdgeFinish::Square)).unwrap();
        assert!(close(volume(&m, w), 2.24) && close(volume(&m, f), 4.16), "{} {}", volume(&m, w), volume(&m, f));
    }

    #[test]
    fn a_wall_and_a_floor_at_its_edge_meet_in_a_mitre_or_a_bevel() {
        // the floor ends at the wall's outer face x = −0.1: their corner in section is the square
        // x from −0.1 to 0.1, z from 2.8 to 3.0, 4 m long (0.16 m³). The mitre runs from the inner
        // corner (0.1, 2.8) to the outer one (−0.1, 3.0) and gives each half: 0.08 m³ off each
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        let f = add(&mut m, slab((-0.1, 0.0), (5.0, 4.0), 3.0, 0.2));
        let (wall_alone, floor_alone) = (2.4, 5.1 * 4.0 * 0.2);
        let j = join(&mut m, ConnectionKind::Mitre, w, f, None).unwrap();
        assert!(close(volume(&m, w), wall_alone - 0.08) && close(volume(&m, f), floor_alone - 0.08), "{} {}", volume(&m, w), volume(&m, f));
        assert!(close(common(&m, w, f), 0.0));
        // the wall keeps the lower half of the corner: nothing of it above the mitre at x = −0.1
        // reaches over z = 2.8 + 0.2 = 3.0 there, and at x = 0.1 over z = 2.8
        let (_, hi) = m.evaluate(w).unwrap()[0].solid.bounds();
        assert!(close(hi.z, 3.0), "{hi}");
        m.remove(j);
        // a bevel at the thicker one's thickness (0.2) from the joint (0, 2.9) along the mitre
        // lies past the outer corner, 0.1·√2 from it: it takes nothing more off
        let j = join(&mut m, ConnectionKind::Mitre, w, f, Some(EdgeFinish::Bevel)).unwrap();
        assert!(close(volume(&m, w), wall_alone - 0.08) && close(volume(&m, f), floor_alone - 0.08), "{} {}", volume(&m, w), volume(&m, f));
        assert!(close(common(&m, w, f), 0.0));
        m.remove(j);
        // a bevel set at 0.05 from the joint lies short of the outer corner, h = 0.1·√2 − 0.05
        // before it: the corner of the section past it, a right-angled triangle of area h², goes,
        // half from each: h²/2 × 4 m = 2h² ≈ 0.0167157 more off each
        let grid = m.grid;
        let c = ConnectionDef { line: LineJoin { finish: Some(EdgeFinish::Bevel), bevel: Some(0.05), ..Default::default() }, ..ConnectionDef::new(ConnectionKind::Mitre, w, f) };
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(c))).unwrap();
        let h = 0.1 * 2f64.sqrt() - 0.05;
        assert!(close(volume(&m, w), wall_alone - 0.08 - 2.0 * h * h) && close(volume(&m, f), floor_alone - 0.08 - 2.0 * h * h), "{} {}", volume(&m, w), volume(&m, f));
        assert!(close(common(&m, w, f), 0.0));
    }

    #[test]
    fn two_slabs_join_square_and_two_roof_planes_mitre_at_their_ridge() {
        // two level slabs side by side, overlapping 1 m: x from 0 to 5 and from 4 to 9, 4 m wide,
        // 0.2 and 0.3 thick under 3.0; in common 1 × 4 × 0.2 = 0.8 m³
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, slab((0.0, 0.0), (5.0, 4.0), 3.0, 0.2));
        let b = add(&mut m, slab((4.0, 0.0), (9.0, 4.0), 3.0, 0.3));
        join(&mut m, ConnectionKind::Butt, a, b, None).unwrap();
        // b stops against a: 5 × 4 × 0.3 − 0.8 = 5.2
        assert!(close(volume(&m, a), 4.0) && close(volume(&m, b), 5.2), "{} {}", volume(&m, a), volume(&m, b));
        assert!(close(common(&m, a, b), 0.0));
        // two level slabs have no mitre
        assert_eq!(join(&mut m, ConnectionKind::Mitre, a, b, None), Err(crate::Refusal::Parallel));

        // two roof planes of 45°, 6 m along the ridge, rising from their eaves y = 0 and y = 8
        // (top 3.0 there) to the ridge y = 4 (top 7.0), 0.2 thick square to the slope, each drawn
        // 0.2 past the ridge in plan, so they overlap there. Mitred, both are cut by the vertical
        // plane y = 4 (by their symmetry): in section each loses what lies past it, the
        // quadrilateral (4, 7), (4.2, 7.2), (4.2 + 0.1·√2, 7.2 − 0.1·√2), (4, 7 − 0.2·√2) (its end
        // square to the slope), of area 0.2·0.2·√2 + 0.2²/2 = 0.04·√2 + 0.02: 6 × that each
        let mut m = Model::new(TileGrid::default());
        let plane = |y0: f64, y1: f64, edge: usize| {
            let outline = vec![DVec2::new(0.0, y0), DVec2::new(6.0, y0), DVec2::new(6.0, y1), DVec2::new(0.0, y1)];
            let ccw: f64 = (0..4).map(|k| outline[k].perp_dot(outline[(k + 1) % 4])).sum();
            assert!(ccw > 0.0);
            Shape::Planar(PlanarDef {
                form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: crate::SlabRole::Roof, slope: Some(Slope { edge, angle: std::f64::consts::FRAC_PI_4 }) },
                thickness: 0.2,
                openings: Vec::new(),
                build_up: None,
            })
        };
        // the near plane from its eave y = 0 (edge 0) up to y = 4.2; the far one from its eave
        // y = 8 (edge 2) down to y = 3.8
        let near = add(&mut m, plane(0.0, 4.2, 0));
        let far = add(&mut m, plane(3.8, 8.0, 2));
        let (v_near, v_far, overlap) = (volume(&m, near), volume(&m, far), common(&m, near, far));
        assert!(close(v_near, v_far) && overlap > 0.01, "{v_near} {v_far} {overlap}");
        join(&mut m, ConnectionKind::Mitre, near, far, None).unwrap();
        assert!(close(common(&m, near, far), 0.0), "{}", common(&m, near, far));
        let off = 6.0 * (0.04 * 2f64.sqrt() + 0.02);
        assert!((volume(&m, near) - (v_near - off)).abs() < 1e-9, "{} vs {}", volume(&m, near), v_near - off);
        assert!((volume(&m, far) - (v_far - off)).abs() < 1e-9, "{} vs {}", volume(&m, far), v_far - off);
    }

    #[test]
    fn the_planes_of_a_hip_roof_mitred_along_ridge_and_hips_have_nothing_in_common() {
        let p = DVec2::new;
        let angle = 30f64.to_radians();
        let planes = crate::element::roof_planes(&[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 6.0), p(0.0, 6.0)], &[angle; 4]).unwrap();
        let mut m = Model::new(TileGrid::default());
        let ids: Vec<ElementId> = planes.into_iter().map(|(outline, slope)| add(&mut m, Shape::Planar(PlanarDef {
            form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: crate::SlabRole::Roof, slope },
            thickness: 0.25, openings: Vec::new(), build_up: None,
        }))).collect();
        let pairs: Vec<_> = (0..4).flat_map(|a| (a + 1..4).map(move |b| (a, b))).collect();
        let overlap = |m: &Model| pairs.iter().map(|(a, b)| common(m, ids[*a], ids[*b])).sum::<f64>();
        assert!(overlap(&m) > 0.1, "unjoined they run through each other");
        for (a, b) in &pairs {
            // (the two triangles do not meet)
            let _ = join(&mut m, ConnectionKind::Mitre, ids[*a], ids[*b], None);
        }
        assert!(overlap(&m) < 1e-6, "{}", overlap(&m));
        // each still has its whole upper face: the outline at 30 degrees
        for id in &ids {
            let faces = m.evaluate(*id).unwrap();
            assert!(faces.iter().all(|part| part.solid.check().is_ok()));
        }
    }

    #[test]
    fn the_default_line_join_puts_the_slab_or_the_thicker_one_first() {
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 3.0, 0.2));
        let thick = add(&mut m, slab((5.0, 0.0), (9.0, 4.0), 3.0, 0.3));
        let twin = add(&mut m, slab((-3.0, 0.0), (0.0, 4.0), 3.0, 0.2));
        let order = |m: &Model, a, b| m.line_join_default(a, b).map(|c| (c.kind, c.primary, c.secondary));
        // a floor runs over the wall, whichever is named first
        assert_eq!(order(&m, w, f), Ok((ConnectionKind::Butt, f, w)));
        assert_eq!(order(&m, f, w), Ok((ConnectionKind::Butt, f, w)));
        // of two slabs the thicker, of two as thick the one drawn first
        assert_eq!(order(&m, f, thick), Ok((ConnectionKind::Butt, thick, f)));
        assert_eq!(order(&m, twin, f), Ok((ConnectionKind::Butt, f, twin)));
        // two walls: a mitre, of two as thick the one drawn first as primary
        let w2 = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, 4.0), end: DVec2::new(4.0, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        assert_eq!(order(&m, w2, w), Ok((ConnectionKind::Mitre, w, w2)));
        // slabs apart do not meet
        assert_eq!(order(&m, twin, thick), Err(crate::Refusal::NotTouching));
    }

    fn join_all(m: &mut Model, members: &[ElementId], line: LineJoin) -> Result<ElementId, crate::Refusal> {
        let grid = m.grid;
        let c = ConnectionDef { line, ..ConnectionDef::of(ConnectionKind::Butt, members).unwrap() };
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(c)))
    }

    #[test]
    fn a_floor_between_two_walls_is_one_join_and_its_members_go_in_order() {
        // the wall below reaches 0.1 into the floor (z from 2.8 to 3.0), the wall on it stands
        // from 2.9: each has 0.2 x 0.1 x 4 = 0.08 in common with it, and with each other none
        let mut m = Model::new(TileGrid::default());
        let upright = |base: f64, height: f64| match wall() {
            Shape::Planar(p) => Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(0.0, 4.0), base, height }, ..p }),
            other => other,
        };
        let below = add(&mut m, upright(0.0, 2.9));
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 3.0, 0.2));
        let above = add(&mut m, upright(2.9, 3.0));
        let j = join_all(&mut m, &[f, below, above], LineJoin::default()).unwrap();
        assert!(close(volume(&m, f), 4.16) && close(volume(&m, below), 2.24) && close(volume(&m, above), 2.32), "{} {} {}", volume(&m, f), volume(&m, below), volume(&m, above));
        m.remove(j);
        // the wall below first: the floor stops at it, and the wall above at what is left of both
        let j = join_all(&mut m, &[below, f, above], LineJoin::default()).unwrap();
        assert!(close(volume(&m, below), 2.32) && close(volume(&m, f), 4.08) && close(volume(&m, above), 2.32));
        for (a, b) in [(below, f), (f, above), (below, above)] {
            assert!(close(common(&m, a, b), 0.0));
        }
        m.remove(j);
        // three are joined square only, each once, and each meets one before it
        let mitred = LineJoin { finish: Some(EdgeFinish::Mitre), ..Default::default() };
        assert_eq!(join_all(&mut m, &[f, below, above], mitred), Err(crate::Refusal::TwoMembers));
        assert_eq!(join_all(&mut m, &[f, below, f], LineJoin::default()), Err(crate::Refusal::SameMember));
        let far = add(&mut m, slab((10.0, 0.0), (15.0, 4.0), 3.0, 0.2));
        assert_eq!(join_all(&mut m, &[f, below, far], LineJoin::default()), Err(crate::Refusal::NotTouching));
        // the order the model gives them: floors, then walls, the thicker first
        assert_eq!(m.line_join_of(&[above, below, f]).map(|c| c.members().collect::<Vec<_>>()), Ok(vec![f, below, above]));
        // when one is made otherwise the others and the join are made again
        let joined = join_all(&mut m, &[f, below, above], LineJoin::default()).unwrap();
        let before = m.clone();
        let mut thinner = m.get(f).unwrap().clone();
        let Shape::Planar(p) = &mut thinner.shape else { unreachable!() };
        p.thickness = 0.15;
        m.replace(thinner).unwrap();
        let touched = m.touched_since(&before).unwrap();
        assert!([f, below, above, joined].iter().all(|id| touched.contains(id)), "{touched:?}");
        assert!(close(volume(&m, below), 0.8 * 2.85), "{}", volume(&m, below));
    }

    #[test]
    fn a_gap_keeps_a_wall_and_a_floor_apart_and_is_filled() {
        // the floor over the wall, 20 mm between them: the wall stops at 2.78
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 3.0, 0.2));
        let gap = LineJoin { gap: Some(0.02), ..Default::default() };
        let j = join_all(&mut m, &[f, w], gap).unwrap();
        assert!(close(volume(&m, w), 0.8 * 2.78) && close(volume(&m, f), 4.16), "{}", volume(&m, w));
        let filling = m.evaluate(j).unwrap();
        assert_eq!((filling.len(), filling[0].material.as_deref()), (1, Some("grout")));
        assert!(close(volume(&m, j), 0.8 * 0.02), "{}", volume(&m, j));
        assert!(close(common(&m, j, w), 0.0) && close(common(&m, j, f), 0.0));
        m.remove(j);
        // the wall past the floor: the floor stops 20 mm before its inner face x = 0.1
        let j = join_all(&mut m, &[w, f], gap).unwrap();
        assert!(close(volume(&m, w), 2.4) && close(volume(&m, f), 4.0 - 0.02 * 0.8) && close(volume(&m, j), 0.02 * 0.8), "{} {}", volume(&m, f), volume(&m, j));
        m.remove(j);
        // left open, nothing fills it
        let j = join_all(&mut m, &[w, f], LineJoin { open: true, ..gap }).unwrap();
        assert!(close(volume(&m, f), 4.0 - 0.02 * 0.8) && m.evaluate(j).unwrap().is_empty());
        m.remove(j);
        // a mitre: each stands back half of it. The corner in section is a square of 0.2; the
        // band 0.02 wide along its diagonal has 0.02 x 0.2 sqrt 2, less at the outer corner the
        // triangle beyond it (0.01 high and 0.02 wide) and more at the inner one the same
        let j = join_all(&mut m, &[w, f], LineJoin { finish: Some(EdgeFinish::Mitre), ..gap }).unwrap();
        let band = 4.0 * 0.02 * 0.2 * 2f64.sqrt();
        assert!((volume(&m, j) - band).abs() < 1e-9, "{} {band}", volume(&m, j));
        assert!(close(volume(&m, w) + volume(&m, f) + volume(&m, j), 2.4 + 4.16 - 0.16));
        for (a, b) in [(w, f), (j, w), (j, f)] {
            assert!(close(common(&m, a, b), 0.0));
        }
    }

    #[test]
    fn a_floor_that_stops_at_a_cavity_wall_leaves_nothing_in_its_cavity() {
        let mut m = Model::new(TileGrid::default());
        let layer = |thickness: f64, cavity: bool| crate::LayerDef { material: "brick".into(), thickness, cavity };
        let Shape::Planar(p) = wall() else { unreachable!() };
        let build_up = Some(crate::BuildUpDef { id: "t".into(), layers: vec![layer(0.05, false), layer(0.1, true), layer(0.05, false)] });
        let w = add(&mut m, Shape::Planar(PlanarDef { build_up, ..p }));
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 2.0, 0.2));
        join(&mut m, ConnectionKind::Butt, w, f, None).unwrap();
        assert!(close(volume(&m, f), 5.0 * 4.0 * 0.2), "{}", volume(&m, f));
    }

    #[test]
    fn a_join_that_leaves_nothing_of_one_is_refused() {
        // a slab of 0.1 within the wall: stopping at the wall there is nothing left of it
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        let f = add(&mut m, slab((-0.05, 1.0), (0.05, 2.0), 2.0, 0.1));
        assert_eq!(join(&mut m, ConnectionKind::Butt, w, f, None), Err(crate::Refusal::Empty));
        join(&mut m, ConnectionKind::Butt, f, w, None).unwrap();
        assert!(close(volume(&m, w), 2.4 - 0.01));
    }

    #[test]
    fn a_line_join_takes_planar_elements_that_meet() {
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        let far = add(&mut m, slab((10.0, 0.0), (15.0, 4.0), 3.0, 0.2));
        assert_eq!(join(&mut m, ConnectionKind::Butt, far, w, None), Err(crate::Refusal::NotTouching));
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 3.0, 0.2));
        assert_eq!(join(&mut m, ConnectionKind::EndPlate(Default::default()), f, w, None), Err(crate::Refusal::WallJoin));
        // apart: both as they are
        join(&mut m, ConnectionKind::Apart, f, w, None).unwrap();
        assert!(close(volume(&m, w), 2.4) && close(volume(&m, f), 4.16));
    }

    #[test]
    fn a_floor_let_into_a_wall_takes_that_room_from_it() {
        use crate::element::{BuildUpDef, LayerDef};
        let layers = |t: &[f64]| Some(BuildUpDef { id: "b".into(), layers: t.iter().map(|t| LayerDef { material: "m".into(), thickness: *t, cavity: false }).collect() });
        let made = |line: LineJoin| {
            let mut m = Model::new(TileGrid::default());
            // the layers of the wall run from its right (x = 0.1, where the floor lies) to its left
            let Shape::Planar(w) = wall() else { unreachable!() };
            let w = add(&mut m, Shape::Planar(PlanarDef { build_up: layers(&[0.03, 0.12, 0.05]), ..w }));
            let Shape::Planar(f) = slab((-0.1, 0.0), (5.1, 4.0), 2.0, 0.2) else { unreachable!() };
            let f = add(&mut m, Shape::Planar(PlanarDef { build_up: layers(&[0.05, 0.15]), ..f }));
            let grid = m.grid;
            m.add(Element::in_project(&grid, "j", None, Shape::Connection(ConnectionDef { line, ..ConnectionDef::new(ConnectionKind::Butt, w, f) })))?;
            assert!(common(&m, w, f) < 1e-9);
            Ok::<_, crate::Refusal>((volume(&m, w), volume(&m, f)))
        };
        let near = |got: Result<(f64, f64), crate::Refusal>, room: f64| assert!(got.is_ok_and(|(w, f)| close(w, 2.4 - room) && close(f, 4.0 + room)), "{got:?} {room}");
        near(made(LineJoin::default()), 0.0);
        near(made(LineJoin { rebate: Some(0.05), ..Default::default() }), 0.05 * 0.2 * 4.0);
        // its lower layer, 0.15 thick, through the wall's first one to its core
        near(made(LineJoin { core: Some([1, 1]), ..Default::default() }), 0.03 * 0.15 * 4.0);
        assert_eq!(made(LineJoin { rebate: Some(0.2), ..Default::default() }), Err(crate::Refusal::TooDeep));
        assert_eq!(made(LineJoin { core: Some([1, 7]), ..Default::default() }), Err(crate::Refusal::NoLayers));
    }

    #[test]
    fn two_floors_that_overlap_are_half_lapped() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, slab((0.0, 0.0), (3.0, 4.0), 3.0, 0.2));
        let b = add(&mut m, slab((2.8, 0.0), (6.0, 4.0), 3.0, 0.2));
        join(&mut m, ConnectionKind::Butt, a, b, Some(EdgeFinish::Lap)).unwrap();
        // of the 0.2 x 4 x 0.2 they share each keeps half: the first the upper one
        assert!(close(volume(&m, a), 2.4 - 0.08) && close(volume(&m, b), 2.56 - 0.08), "{} {}", volume(&m, a), volume(&m, b));
        assert!(common(&m, a, b) < 1e-9);
        let lowest = |id| m.evaluate(id).unwrap()[0].solid.positions.iter().filter(|p| p.x > 2.9).map(|p| p.z).fold(f64::INFINITY, f64::min);
        assert!(close(lowest(a), 2.9), "{}", lowest(a));
    }

    #[test]
    fn a_profile_along_the_edge_lies_between_a_floor_and_a_wall() {
        use crate::{EdgePiece, ProfileDef};
        let mut m = Model::new(TileGrid::default());
        let w = add(&mut m, wall());
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 3.0, 0.2));
        let edge = Some(EdgePiece { profile: ProfileDef::Rectangle { width: 0.1, height: 0.1 }, material: None });
        let grid = m.grid;
        let j = m.add(Element::in_project(&grid, "j", None, Shape::Connection(ConnectionDef { edge, ..ConnectionDef::new(ConnectionKind::Butt, f, w) }))).unwrap();
        // along the line both middle planes share: x = 0, z = 2.9, 4 m long, all of it in the floor
        assert!(close(volume(&m, j), 0.04) && close(volume(&m, f), 4.16 - 0.04) && close(volume(&m, w), 2.24), "{} {} {}", volume(&m, j), volume(&m, f), volume(&m, w));
        assert!(common(&m, f, j) < 1e-9 && common(&m, w, j) < 1e-9);
    }

    #[test]
    fn a_framed_wall_stops_under_a_floor_and_a_wall_at_a_framed_one() {
        let framed = || {
            let s = crate::SystemDef { start: DVec2::ZERO, end: DVec2::new(0.0, 4.0), base: 0.0, height: 3.0, spacing: DVec2::new(1.0, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
            Shape::System(s)
        };
        let mut m = Model::new(TileGrid::default());
        let s = add(&mut m, framed());
        let f = add(&mut m, slab((-0.1, 0.0), (5.1, 4.0), 3.0, 0.2));
        let whole = volume(&m, s);
        let c = m.line_join_default(s, f).unwrap();
        assert_eq!((c.kind, c.primary, c.secondary), (ConnectionKind::Butt, f, s), "the floor runs over it");
        let grid = m.grid;
        m.add(Element::in_project(&grid, "j", None, Shape::Connection(c))).unwrap();
        assert!(volume(&m, s) < whole - 1e-6 && close(volume(&m, f), 4.16));
        assert!(m.evaluate(s).unwrap().iter().flat_map(|p| &p.solid.positions).all(|p| p.z <= 2.8 + 1e-9));
        // a wall square to a framed one, through which its axis runs on: it stops at both faces
        let mut m = Model::new(TileGrid::default());
        let s = add(&mut m, framed());
        let w = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, 2.0), end: DVec2::new(5.0, 2.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        let whole = volume(&m, s);
        join(&mut m, ConnectionKind::Butt, s, w, None).unwrap();
        assert!(close(volume(&m, w), (5.0 - 0.075) * 0.6) && close(volume(&m, s), whole), "{}", volume(&m, w));
        // two framed ones make their own corner
        let other = add(&mut m, framed());
        assert_eq!(m.line_join_default(s, other), Err(crate::Refusal::WallJoin));
    }
}
