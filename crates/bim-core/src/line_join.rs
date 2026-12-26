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
//! Per layer (a core running through while finishes stop) is not made: a layer of a build-up
//! does not say what it is (a core, an insulation, a finish), nor a priority.

use crate::boolean::{boolean, difference, BooleanOp};
use crate::element::{ConnectionDef, ConnectionKind, EdgeFinish, Element, ElementId, PartSolid, PlanarDef, PlanarForm, Shape};
use crate::model::{Model, JOIN_TOLERANCE};
use crate::profile::Profile;
use crate::solid::{Axes, Solid};
use crate::tile::TileKey;
use crate::{Refusal, LINEAR_TOLERANCE};
use glam::{DMat3, DVec3};

/// A corner whose outer corner lies farther from the joint than this many times the two
/// thicknesses together is bevelled (as for walls).
const REACH: f64 = 8.0;

/// A planar element in a join, in one tile's frame: a point of its middle plane, the plane's
/// normal, half its thickness, its body before any cut and the middle of its body's corners.
struct Leaf {
    point: DVec3,
    normal: DVec3,
    half: f64,
    parts: Vec<Solid>,
    centre: DVec3,
}

/// Whether element `id` of `model` is a wall or a slab (not a stair); `Some(true)` for a wall.
fn planar(model: &Model, id: ElementId) -> Option<bool> {
    match &model.get(id)?.shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => Some(true),
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => Some(false),
        _ => None,
    }
}

/// Whether connection `c` is a line join this module makes: between planar elements, at least one
/// a slab, and no cut (a cut says what becomes of them).
pub(crate) fn applies(model: &Model, c: &ConnectionDef) -> bool {
    let mut walls_only = true;
    !matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Joint(_))
        && c.members().all(|id| match planar(model, id) {
            Some(wall) => {
                walls_only &= wall;
                true
            }
            None => false,
        })
        && !walls_only
}

/// The members of square join `c` that go before `me`, whose faces it stops at. Two walls make
/// their corner in plan (see `joins`).
fn before<'a>(model: &'a Model, c: &'a ConnectionDef, me: ElementId) -> impl Iterator<Item = ElementId> + 'a {
    let wall = planar(model, me) == Some(true);
    c.members().take_while(move |id| *id != me).filter(move |id| !(wall && planar(model, *id) == Some(true)))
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
    let Shape::Planar(p) = &e.shape else { return Err(Refusal::WallJoin) };
    let offset = model.grid.offset(e.tile, tile);
    let (point, normal, half) = middle(p, offset).ok_or(Refusal::WallJoin)?;
    let parts: Vec<Solid> = model.body(e)?.into_iter().map(|part| part.solid.translated(offset)).collect();
    let corners: Vec<DVec3> = parts.iter().flat_map(|s| s.positions.iter().copied()).collect();
    if corners.is_empty() {
        return Err(Refusal::Empty);
    }
    let centre = corners.iter().copied().sum::<DVec3>() / corners.len() as f64;
    Ok(Leaf { point, normal, half, parts, centre })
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

/// Whether connection `c` (one [`applies`] to) can be made: butt, mitre or apart between
/// different planar elements that meet (each one that is named before it), which for a mitre or a
/// bevel are two that do not run parallel. One of which nothing would be left is refused.
pub(crate) fn connection(model: &Model, c: &ConnectionDef) -> Result<(), Refusal> {
    let members: Vec<ElementId> = c.members().collect();
    if (1..members.len()).any(|i| members[..i].contains(&members[i])) {
        return Err(Refusal::SameMember);
    }
    // a half lap is made between walls only
    if !matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre | ConnectionKind::Apart) || c.finish() == EdgeFinish::Lap {
        return Err(Refusal::WallJoin);
    }
    if c.kind != ConnectionKind::Apart && c.finish() != EdgeFinish::Square && members.len() > 2 {
        return Err(Refusal::TwoMembers);
    }
    let leaves = members.iter().map(|id| leaf(model, *id, TileKey::default())).collect::<Result<Vec<Leaf>, Refusal>>()?;
    if (1..leaves.len()).any(|k| !leaves[..k].iter().any(|before| meet(before, &leaves[k]))) {
        return Err(Refusal::NotTouching);
    }
    if c.kind != ConnectionKind::Apart && c.finish() != EdgeFinish::Square {
        mitre(&leaves[0], &leaves[1], c)?;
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
    let e = a.normal.cross(b.normal).try_normalize().ok_or(Refusal::Parallel)?;
    // on which side of the other's middle plane each body lies
    let side = |l: &Leaf, of: &Leaf| if (l.centre - of.point).dot(of.normal) < 0.0 { -1.0 } else { 1.0 };
    let (side_a, side_b) = (side(a, b), side(b, a));
    // the point on both middle planes offset by `oa` and `ob`, in the section through the middle
    // of the two bodies
    let c0 = (a.centre + b.centre) / 2.0;
    let rows = DMat3::from_cols(a.normal, b.normal, e).transpose();
    if rows.determinant().abs() < 1e-12 {
        return Err(Refusal::Parallel);
    }
    let inverse = rows.inverse();
    let at = |oa: f64, ob: f64| inverse * DVec3::new(a.normal.dot(a.point) + oa, b.normal.dot(b.point) + ob, e.dot(c0));
    let joint = at(0.0, 0.0);
    // the inner corner: each one's face towards the other; the outer: each one's face away
    let inner = at(side_b * a.half, side_a * b.half);
    let outer = at(-side_b * a.half, -side_a * b.half);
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
        let past = |p: &DVec3| (*p - theirs.point).dot(theirs.normal) * side > theirs.half + LINEAR_TOLERANCE;
        if !mine.parts.iter().flat_map(|s| &s.positions).any(past) {
            continue;
        }
        for k in 1..=steps {
            let by = theirs.normal * (side * gap * k as f64 / steps as f64);
            room.extend(theirs.parts.iter().map(|s| s.translated(by)));
        }
    }
    room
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
    if c.kind == ConnectionKind::Apart || !c.joins(me.id) || (square && me.id == c.primary) {
        return Ok(Vec::new());
    }
    let mine = leaf(model, me.id, me.tile)?;
    if !square {
        let theirs = leaf(model, if me.id == c.primary { c.secondary } else { c.primary }, me.tile)?;
        return mitred(&mine, &theirs, c, c.line.gap.unwrap_or(0.0) / 2.0);
    }
    let mut tools = Vec::new();
    for id in before(model, c, me.id) {
        let theirs = leaf(model, id, me.tile)?;
        tools.extend(c.line.gap.map(|gap| spaced(&mine, &theirs, gap)).unwrap_or_default());
        tools.extend(theirs.parts);
    }
    Ok(tools)
}

/// The filling of the gap line join `c` leaves between its members, in the frame of tile (0, 0):
/// what the gap takes of each beyond what a join without one does. Nothing without a gap, or with
/// one left open.
pub(crate) fn filling(model: &Model, c: &ConnectionDef) -> Vec<PartSolid> {
    let Some(gap) = c.line.gap.filter(|_| c.line.filled() && c.kind != ConnectionKind::Apart) else { return Vec::new() };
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
    crate::joins::grout(made)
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
}
