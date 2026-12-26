//! Booleans of planar solids: union, difference and intersection.
//!
//! The solids' faces are cut into convex polygons and sorted in binary space partitioning trees
//! (the classic polygon CSG of Naylor, Amanatides and Thibault). Every decision on which side of a
//! plane a point lies is made with the exact `orient3d` predicate against three *input* points that
//! span the plane: a polygon split off another keeps its parent's plane, so no decision depends on a
//! constructed point's plane. Where an edge crosses a plane, the crossing point is constructed in
//! f64 and rounded once (ADR-0006: exact predicates over floating-point constructions).
//!
//! The polygons that come out are put back together: points closer than the linear tolerance are
//! one point, a point lying on another polygon's edge splits that edge (no T-junctions), and the
//! result must pass [`Solid::check`] (every edge has exactly one twin, volume positive). Parts that
//! touch along an edge only get that edge each for themselves. When what comes out is not closed,
//! or has a volume it cannot have, the work is done again with other distances for what counts as
//! the same place (`ATTEMPTS`); when none of them serves the operation is refused. It never
//! returns a solid it has not checked.

use crate::mesh::newell;
use crate::predicates::orient3d;
use crate::solid::{Face, Solid};
use crate::{Refusal, LINEAR_TOLERANCE};
use glam::DVec3;
use std::cmp::Ordering;
use std::collections::HashMap;

/// A boolean operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
    /// What lies in either solid.
    Union,
    /// What lies in the first solid and not in the second.
    Difference,
    /// What lies in both solids.
    Intersection,
}

/// What counts as the same place in one attempt (metres).
#[derive(Debug, Clone, Copy)]
struct Reach {
    /// A point this near a plane lies in it.
    side: f64,
    /// Points this near each other are one, and planes whose faces lie this near one another too.
    weld: f64,
}

/// The attempts, one after another until one gives a closed body. The first is the kernel's
/// tolerance; it serves nearly always. Where faces graze each other, two corners may lie just
/// further apart than that while a plane between them counts both as its own. Telling sides more
/// sharply than points are welded settles most of those, welding a little wider the others.
const ATTEMPTS: [Reach; 4] = [
    Reach { side: LINEAR_TOLERANCE, weld: LINEAR_TOLERANCE },
    Reach { side: 0.001 * LINEAR_TOLERANCE, weld: LINEAR_TOLERANCE },
    Reach { side: 4.0 * LINEAR_TOLERANCE, weld: 4.0 * LINEAR_TOLERANCE },
    Reach { side: 0.001 * LINEAR_TOLERANCE, weld: 4.0 * LINEAR_TOLERANCE },
];

/// A plane spanned by three input points, oriented by them: its front is the side the normal
/// `(b − a) × (c − a)` points to.
#[derive(Debug, Clone, Copy)]
struct Plane3 {
    a: DVec3,
    b: DVec3,
    c: DVec3,
    /// The (unnormalised) normal and offset, for constructing crossing points only.
    normal: DVec3,
    offset: f64,
    /// How far off it a point still lies in it, scaled by the normal's length.
    reach: f64,
}

impl Plane3 {
    /// The plane through `a`, `b` and `c`; points within `reach` of it lie in it.
    fn new(a: DVec3, b: DVec3, c: DVec3, reach: f64) -> Option<Self> {
        let normal = (b - a).cross(c - a);
        (normal.length_squared() > 0.0).then(|| Self { a, b, c, normal, offset: normal.dot(a), reach: reach * normal.length() })
    }

    /// Which side `p` lies on. Exact, except that a point within the plane's reach lies in it: a
    /// corner constructed by an earlier cut was rounded once, and is the same point as one in the
    /// plane when it lies that close (the tolerance that welds points, ADR-0006).
    fn side(&self, p: DVec3) -> Ordering {
        if self.distance(p).abs() <= self.reach {
            return Ordering::Equal;
        }
        orient3d(self.a, self.b, self.c, p)
    }

    fn flipped(&self) -> Self {
        Self { a: self.a, b: self.c, c: self.b, normal: -self.normal, offset: -self.offset, reach: self.reach }
    }

    /// The points that span it, to know it again.
    fn key(&self) -> [[u64; 3]; 3] {
        [self.a, self.b, self.c].map(|v| v.to_array().map(f64::to_bits))
    }

    /// Whether `other` is this very plane (spanned by the same input points): `Some(true)` facing
    /// the same way, `Some(false)` flipped. A polygon split off another keeps its plane, and its
    /// constructed corners lie in it by construction even where rounding moved them off it.
    fn identity(&self, other: &Plane3) -> Option<bool> {
        if self.a != other.a {
            return None;
        }
        if self.b == other.b && self.c == other.c {
            Some(true)
        } else if self.b == other.c && self.c == other.b {
            Some(false)
        } else {
            None
        }
    }

    /// The signed distance of `p`, scaled by the normal's length (for interpolation).
    fn distance(&self, p: DVec3) -> f64 {
        self.normal.dot(p) - self.offset
    }
}

/// A convex polygon and the input plane it lies in.
#[derive(Debug, Clone)]
struct Polygon {
    points: Vec<DVec3>,
    plane: Plane3,
}

impl Polygon {
    fn flip(&mut self) {
        self.points.reverse();
        self.plane = self.plane.flipped();
    }
}

/// Where `splitting` sorts a polygon.
struct Sorted<'a> {
    coplanar_front: &'a mut Vec<Polygon>,
    coplanar_back: &'a mut Vec<Polygon>,
    front: &'a mut Vec<Polygon>,
    back: &'a mut Vec<Polygon>,
}

/// Sorts `polygon` against `plane`: wholly in front, behind, in the plane (facing the same way or
/// not), or split in two.
fn split(plane: &Plane3, polygon: Polygon, to: Sorted<'_>) {
    // a piece of a polygon of this very plane: in it, whatever rounding did to its corners
    match plane.identity(&polygon.plane) {
        Some(true) => return to.coplanar_front.push(polygon),
        Some(false) => return to.coplanar_back.push(polygon),
        None => {}
    }
    let sides: Vec<Ordering> = polygon.points.iter().map(|p| plane.side(*p)).collect();
    let front = sides.contains(&Ordering::Greater);
    let back = sides.contains(&Ordering::Less);
    match (front, back) {
        (false, false) => {
            // in the plane: the normals are parallel, so their dot product is far from zero
            if plane.normal.dot(polygon.plane.normal) > 0.0 {
                to.coplanar_front.push(polygon);
            } else {
                to.coplanar_back.push(polygon);
            }
        }
        (true, false) => to.front.push(polygon),
        (false, true) => to.back.push(polygon),
        (true, true) => {
            let n = polygon.points.len();
            let (mut f, mut b) = (Vec::with_capacity(n + 1), Vec::with_capacity(n + 1));
            for i in 0..n {
                let j = (i + 1) % n;
                let (si, sj) = (sides[i], sides[j]);
                let (pi, pj) = (polygon.points[i], polygon.points[j]);
                if si != Ordering::Less {
                    f.push(pi);
                }
                if si != Ordering::Greater {
                    b.push(pi);
                }
                // the edge crosses the plane: one rounded point on it, shared by both halves
                if (si == Ordering::Greater && sj == Ordering::Less) || (si == Ordering::Less && sj == Ordering::Greater) {
                    let (di, dj) = (plane.distance(pi), plane.distance(pj));
                    let t = if di != dj { (di / (di - dj)).clamp(0.0, 1.0) } else { 0.5 };
                    let crossing = pi + (pj - pi) * t;
                    f.push(crossing);
                    b.push(crossing);
                }
            }
            if f.len() >= 3 {
                to.front.push(Polygon { points: f, plane: polygon.plane });
            }
            if b.len() >= 3 {
                to.back.push(Polygon { points: b, plane: polygon.plane });
            }
        }
    }
}

/// A node of a partitioning tree: its plane, the polygons in it, and what lies in front and behind.
#[derive(Debug, Default)]
struct Node {
    plane: Option<Plane3>,
    polygons: Vec<Polygon>,
    front: Option<usize>,
    back: Option<usize>,
}

/// A partitioning tree, its root first. The nodes lie in one list and are gone through with a
/// list of what is still to do, not by a function calling itself: a round body of thousands of
/// faces makes a tree as deep, and that would run out of stack.
#[derive(Debug)]
struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    fn new(polygons: Vec<Polygon>) -> Self {
        let mut tree = Self { nodes: vec![Node::default()] };
        tree.build(polygons);
        tree
    }

    /// Turns the solid inside out.
    fn invert(&mut self) {
        for node in &mut self.nodes {
            node.polygons.iter_mut().for_each(Polygon::flip);
            node.plane = node.plane.map(|p| p.flipped());
            std::mem::swap(&mut node.front, &mut node.back);
        }
    }

    /// What of `polygons` lies outside this tree's solid.
    fn clip_polygons(&self, polygons: Vec<Polygon>) -> Vec<Polygon> {
        let mut out = Vec::new();
        let mut todo = vec![(0, polygons)];
        while let Some((at, polygons)) = todo.pop() {
            let node = &self.nodes[at];
            let Some(plane) = &node.plane else {
                out.extend(polygons);
                continue;
            };
            let (mut front, mut back) = (Vec::new(), Vec::new());
            for p in polygons {
                let (mut cf, mut cb) = (Vec::new(), Vec::new());
                split(plane, p, Sorted { coplanar_front: &mut cf, coplanar_back: &mut cb, front: &mut front, back: &mut back });
                front.append(&mut cf);
                back.append(&mut cb);
            }
            // what lies behind the last plane is in the solid and goes; the front is done first
            if let Some(b) = node.back.filter(|_| !back.is_empty()) {
                todo.push((b, back));
            }
            match node.front {
                Some(f) if !front.is_empty() => todo.push((f, front)),
                Some(_) => {}
                None => out.append(&mut front),
            }
        }
        out
    }

    /// Removes the polygons of this tree that lie inside `other`'s solid.
    fn clip_to(&mut self, other: &Tree) {
        for node in &mut self.nodes {
            node.polygons = other.clip_polygons(std::mem::take(&mut node.polygons));
        }
    }

    /// Its polygons, those in front before those behind.
    fn all_polygons(&self) -> Vec<Polygon> {
        let mut out = Vec::new();
        let mut todo = vec![0];
        while let Some(at) = todo.pop() {
            let node = &self.nodes[at];
            out.extend(node.polygons.iter().cloned());
            todo.extend(node.back);
            todo.extend(node.front);
        }
        out
    }

    fn build(&mut self, polygons: Vec<Polygon>) {
        let mut todo = vec![(0, polygons)];
        while let Some((at, polygons)) = todo.pop() {
            let Some(first) = polygons.first() else { continue };
            let plane = *self.nodes[at].plane.get_or_insert(first.plane);
            let (mut front, mut back, mut coplanar) = (Vec::new(), Vec::new(), Vec::new());
            for p in polygons {
                let mut cb = Vec::new();
                split(&plane, p, Sorted { coplanar_front: &mut coplanar, coplanar_back: &mut cb, front: &mut front, back: &mut back });
                coplanar.append(&mut cb);
            }
            self.nodes[at].polygons.append(&mut coplanar);
            for (behind, polygons) in [(false, front), (true, back)] {
                if polygons.is_empty() {
                    continue;
                }
                let next = self.nodes.len();
                let side = if behind { &mut self.nodes[at].back } else { &mut self.nodes[at].front };
                let next = *side.get_or_insert(next);
                if next == self.nodes.len() {
                    self.nodes.push(Node::default());
                }
                todo.push((next, polygons));
            }
        }
    }
}

/// The convex polygons of a solid's faces. A convex face goes in whole; any other is cut into
/// triangles, and a triangle thinner than the linear tolerance is left out (it covers nothing).
/// Every polygon of a face takes the face's plane, spanned by three of its corners far apart, so
/// the pieces of one face are one plane to the partitioning.
fn polygons(solid: &Solid, reach: Reach) -> Result<Vec<Polygon>, Refusal> {
    let mut out = Vec::new();
    for face in pieces(solid) {
        face_polygons(face, reach, &mut out)?;
    }
    Ok(out)
}

/// Those of one face.
fn face_polygons(Piece { mut rings, plane }: Piece, reach: Reach, out: &mut Vec<Polygon>) -> Result<(), Refusal> {
    if let Some(plane) = plane {
        // split off a face: convex as it is
        out.push(Polygon { points: rings.swap_remove(0), plane });
        return Ok(());
    }
    let Some(plane) = face_plane(&rings[0], reach.side) else { return Ok(()) };
    if rings.len() == 1 && convex(&rings[0], plane.normal) {
        out.push(Polygon { points: rings.swap_remove(0), plane });
        return Ok(());
    }
    for [a, b, c] in crate::mesh::triangles(&rings, plane.normal)? {
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        if (b - a).cross(c - a).length() > LINEAR_TOLERANCE * longest {
            out.push(Polygon { points: vec![a, b, c], plane });
        }
    }
    Ok(())
}

/// The plane of a face's outer ring, spanned by three of its corners far apart and facing the way
/// the ring runs.
fn face_plane(ring: &[DVec3], reach: f64) -> Option<Plane3> {
    let a = ring[0];
    let b = *ring.iter().max_by(|p, q| p.distance_squared(a).total_cmp(&q.distance_squared(a)))?;
    let c = *ring.iter().max_by(|p, q| (b - a).cross(**p - a).length_squared().total_cmp(&(b - a).cross(**q - a).length_squared()))?;
    let plane = Plane3::new(a, b, c, reach)?;
    Some(if plane.normal.dot(newell(ring)) < 0.0 { plane.flipped() } else { plane })
}

/// Whether a planar ring is convex (points on a straight line between their neighbours allowed).
fn convex(ring: &[DVec3], normal: DVec3) -> bool {
    let n = ring.len();
    let scale = normal.length();
    (0..n).all(|i| {
        let (p, q, r) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        (q - p).cross(r - q).dot(normal) >= -LINEAR_TOLERANCE * scale * (q - p).length().max((r - q).length())
    })
}

/// `a` combined with `b` by `op`. Both must be closed; the result is checked, and refused when it
/// would be empty ([`Refusal::Empty`]) or could not be put back together closed
/// ([`Refusal::BooleanFailed`]).
pub fn boolean(a: &Solid, b: &Solid, op: BooleanOp) -> Result<Solid, Refusal> {
    combine(a, b, op, false)
}

/// [`boolean`], with every face of the result whole again: not in the pieces it was cut into for
/// the work. For what is cut once and then shown; of a body cut on and on with planes a hair
/// apart the pieces, each in the plane it came from, close more surely.
pub(crate) fn boolean_whole(a: &Solid, b: &Solid, op: BooleanOp) -> Result<Solid, Refusal> {
    combine(a, b, op, true)
}

fn combine(a: &Solid, b: &Solid, op: BooleanOp, whole: bool) -> Result<Solid, Refusal> {
    a.check()?;
    b.check()?;
    // no volume is nearer the truth than the bodies' faces are to their place
    let near = VOLUME_REACH * (a.area() + b.area());
    let (va, vb) = (a.volume(), b.volume());
    let mut first = None;
    for (k, reach) in ATTEMPTS.into_iter().enumerate() {
        let made = attempt(a, b, op, whole, reach);
        let volume = match &made {
            Ok(solid) => solid.volume(),
            Err(Refusal::Empty) => 0.0,
            Err(refused) => {
                first.get_or_insert(*refused);
                continue;
            }
        };
        let right = if k == 0 {
            // a volume it can have
            let (least, most) = match op {
                BooleanOp::Union => (va.max(vb), va + vb),
                BooleanOp::Difference => (va - vb, va),
                BooleanOp::Intersection => (0.0, va.min(vb)),
            };
            volume >= least - near && volume <= most + near
        } else {
            // the distances were stretched: what is left out must be the rest, too
            let (other, all) = match op {
                BooleanOp::Union => (BooleanOp::Intersection, va + vb),
                BooleanOp::Difference => (BooleanOp::Intersection, va),
                BooleanOp::Intersection => (BooleanOp::Difference, va),
            };
            match attempt(a, b, other, false, reach) {
                Ok(rest) => (volume + rest.volume() - all).abs() <= near,
                Err(Refusal::Empty) => (volume - all).abs() <= near,
                Err(_) => false,
            }
        };
        if right {
            return made;
        }
    }
    Err(first.unwrap_or(Refusal::BooleanFailed))
}

/// How far off its faces may lie for the volume a result is held against (metres): wider than any
/// weld of [`ATTEMPTS`].
const VOLUME_REACH: f64 = 10.0 * LINEAR_TOLERANCE;

/// `a` and `b` combined once, with `reach` for what counts as the same place.
fn attempt(a: &Solid, b: &Solid, op: BooleanOp, whole: bool, reach: Reach) -> Result<Solid, Refusal> {
    if op == BooleanOp::Difference {
        return assemble(cut_near(pieces(a), b, reach)?, whole, reach);
    }
    let (mut pa, mut pb) = (polygons(a, reach)?, polygons(b, reach)?);
    share_planes(&mut pa, &mut pb, reach.weld);
    let (mut na, mut nb) = (Tree::new(pa), Tree::new(pb));
    match op {
        BooleanOp::Union => {
            na.clip_to(&nb);
            nb.clip_to(&na);
            nb.invert();
            nb.clip_to(&na);
            nb.invert();
            na.build(nb.all_polygons());
        }
        // (made above)
        BooleanOp::Difference => {}
        BooleanOp::Intersection => {
            na.invert();
            nb.clip_to(&na);
            nb.invert();
            na.clip_to(&nb);
            nb.clip_to(&na);
            na.build(nb.all_polygons());
            na.invert();
        }
    }
    assemble(na.all_polygons().into_iter().map(Piece::from).collect(), whole, reach)
}

/// Gives faces that lie in one plane, near enough, the very same plane: that of the largest of
/// them. Two planes a hair apart, or turned a hair, would leave slivers between them no wider than
/// a point. Gives, for each plane that gave way, the one that came for it.
fn share_planes(a: &mut [Polygon], b: &mut [Polygon], reach: f64) -> HashMap<[[u64; 3]; 3], Plane3> {
    struct Group {
        plane: Plane3,
        points: Vec<DVec3>,
        size: f64,
    }
    let mut at: HashMap<_, usize> = HashMap::new();
    let mut groups: Vec<Group> = Vec::new();
    for p in a.iter().chain(&*b) {
        let k = *at.entry(p.plane.key()).or_insert_with(|| {
            groups.push(Group { plane: p.plane, points: Vec::new(), size: 0.0 });
            groups.len() - 1
        });
        groups[k].points.extend(&p.points);
    }
    for g in &mut groups {
        let (lo, hi) = g.points.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
        g.size = lo.distance(hi);
    }
    groups.sort_by(|p, q| q.size.total_cmp(&p.size));
    let mut kept: Vec<Plane3> = Vec::new();
    let mut gave_way = HashMap::new();
    for g in groups {
        let lies_in = |plane: &&Plane3| {
            let reach = reach * plane.normal.length();
            g.points.iter().all(|p| plane.distance(*p).abs() <= reach)
        };
        match kept.iter().find(lies_in) {
            Some(to) => {
                gave_way.insert(g.plane.key(), if to.normal.dot(g.plane.normal) > 0.0 { *to } else { to.flipped() });
            }
            None => kept.push(g.plane),
        }
    }
    take_planes(a, &gave_way);
    take_planes(b, &gave_way);
    gave_way
}

/// Puts the polygons in the planes that came for theirs.
fn take_planes(polygons: &mut [Polygon], gave_way: &HashMap<[[u64; 3]; 3], Plane3>) {
    if gave_way.is_empty() {
        return;
    }
    for p in polygons {
        if let Some(plane) = gave_way.get(&p.plane.key()) {
            p.plane = *plane;
        }
    }
}

/// `a` without `tools`, put together once instead of after every one of them, its faces whole.
/// Refused as [`boolean`] refuses.
pub fn difference(a: &Solid, tools: &[Solid]) -> Result<Solid, Refusal> {
    if let [only] = tools {
        return boolean_whole(a, only, BooleanOp::Difference);
    }
    a.check()?;
    tools.iter().try_for_each(Solid::check)?;
    let near = VOLUME_REACH * (a.area() + tools.iter().map(Solid::area).sum::<f64>());
    let (most, least) = (a.volume(), a.volume() - tools.iter().map(Solid::volume).sum::<f64>());
    let at_once = tools.iter().try_fold(pieces(a), |rest, b| cut_near(rest, b, ATTEMPTS[0])).and_then(|rest| assemble(rest, true, ATTEMPTS[0]));
    let volume = match &at_once {
        Ok(solid) => Some(solid.volume()),
        Err(Refusal::Empty) => Some(0.0),
        Err(_) => None,
    };
    if volume.is_some_and(|v| v >= least - near && v <= most + near) {
        return at_once;
    }
    // one after another, each with all its attempts
    tools.iter().enumerate().try_fold(a.clone(), |rest, (k, b)| combine(&rest, b, BooleanOp::Difference, k + 1 == tools.len()))
}

/// A face, or a piece of one, while a solid is cut: its outer ring and its holes, and the plane
/// it lies in where it was split off a face (its own corners may lie too close to tell).
struct Piece {
    rings: Vec<Vec<DVec3>>,
    plane: Option<Plane3>,
}

impl From<Polygon> for Piece {
    fn from(p: Polygon) -> Self {
        Self { rings: vec![p.points], plane: Some(p.plane) }
    }
}

/// The faces of `solid`.
fn pieces(solid: &Solid) -> Vec<Piece> {
    let ring = |r: &Vec<u32>| r.iter().map(|&i| solid.positions[i as usize]).collect();
    solid.faces.iter().map(|f| Piece { rings: f.rings.iter().map(ring).collect(), plane: None }).collect()
}

/// How far around a cutter the solid it cuts is looked at (metres); no round number, so that no
/// face of the solid lies in a side of that box.
const NEAR: f64 = 0.001_371;

/// The faces `a` of a solid with `b` taken out, worked out only where `b` is: a slab with many recesses
/// is not gone through whole for each. The faces of `a` clear of `b`'s box stay as they are; what
/// of `b` lies in `a` is told by a tree of only the pieces of `a`'s faces within that box. (Every
/// piece the tree holds lies in the box, and so does every boundary of `a` there: the part in the
/// box of a leaf of the tree is all in `a` or all outside it, as the face beside it says.)
/// Where no face of `a` comes in the box the cutter misses it, or lies inside it and leaves a
/// hollow.
fn cut_near(a: Vec<Piece>, b: &Solid, reach: Reach) -> Result<Vec<Piece>, Refusal> {
    let (lo, hi) = b.bounds();
    let (lo, hi) = (lo - DVec3::splat(NEAR), hi + DVec3::splat(NEAR));
    let (mut rest, mut near) = (Vec::new(), Vec::new());
    for piece in a {
        let (from, to) = piece.rings[0].iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
        if from.cmpgt(hi).any() || to.cmplt(lo).any() {
            rest.push(piece);
        } else {
            face_polygons(piece, reach, &mut near)?;
        }
    }
    let mut within = near.clone();
    // the box's sides, facing out
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    for (at, u, v) in [(hi, y, z), (hi, z, x), (hi, x, y), (lo, z, y), (lo, x, z), (lo, y, x)] {
        let side = Plane3::new(at, at + u, at + v, reach.side).ok_or(Refusal::BooleanFailed)?;
        let mut inside = Vec::with_capacity(within.len());
        for p in within {
            split(&side, p, Sorted { coplanar_front: &mut Vec::new(), coplanar_back: &mut Vec::new(), front: &mut Vec::new(), back: &mut inside });
        }
        within = inside;
    }
    if within.is_empty() {
        rest.extend(near.into_iter().map(Piece::from));
        if winds_round(&rest, b.positions[0]) {
            rest.extend(polygons(b, reach)?.into_iter().map(|mut p| {
                p.flip();
                p.into()
            }));
        }
        return Ok(rest);
    }
    let mut tool = polygons(b, reach)?;
    let gave_way = share_planes(&mut within, &mut tool, reach.weld);
    take_planes(&mut near, &gave_way);
    let (mut na, mut nb) = (Tree::new(within), Tree::new(tool));
    na.invert();
    near.iter_mut().for_each(Polygon::flip);
    let mut cut = nb.clip_polygons(near);
    nb.clip_to(&na);
    nb.invert();
    nb.clip_to(&na);
    nb.invert();
    cut.extend(nb.all_polygons());
    rest.extend(cut.into_iter().map(|mut p| {
        p.flip();
        p.into()
    }));
    Ok(rest)
}

/// Whether the closed `faces` lie round `p`, a point clear of them: the solid angles they are
/// seen under from it make a whole turn, or cancel out. By the triangles the faces are made of: a
/// fan of a hollow face, or of one with a hole, also covers where the face is not, and `p` may lie
/// in the plane of the face right there.
fn winds_round(faces: &[Piece], p: DVec3) -> bool {
    let turn = |a: DVec3, b: DVec3, c: DVec3| {
        let [a, b, c] = [a - p, b - p, c - p];
        let (x, y, z) = (a.length(), b.length(), c.length());
        2.0 * a.dot(b.cross(c)).atan2(x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y)
    };
    let turned: f64 = faces
        .iter()
        .map(|f| {
            let ring = &f.rings[0];
            // split off a face: convex
            if f.plane.is_some() || (f.rings.len() == 1 && convex(ring, newell(ring))) {
                ring[1..].windows(2).map(|w| turn(ring[0], w[0], w[1])).sum::<f64>()
            } else {
                crate::mesh::flat(&f.rings).into_iter().map(|[a, b, c]| turn(a, b, c)).sum()
            }
        })
        .sum();
    turned.abs() > std::f64::consts::TAU
}

/// The solid of `faces`: their points welded within `reach`, every edge split at the points lying
/// on it, and the whole checked. With `whole` the pieces of a face are one again.
fn assemble(faces: Vec<Piece>, whole: bool, reach: Reach) -> Result<Solid, Refusal> {
    if faces.is_empty() {
        return Err(Refusal::Empty);
    }
    let weld = reach.weld;
    let mut welder = Welder::new(weld);
    // every ring with the face it is of
    let mut rings: Vec<(usize, Vec<u32>)> = Vec::with_capacity(faces.len());
    for (face, points) in faces.iter().enumerate().flat_map(|(k, f)| f.rings.iter().map(move |r| (k, r))) {
        let mut ring: Vec<u32> = Vec::with_capacity(points.len());
        for point in points {
            let i = welder.index(*point);
            if ring.last() != Some(&i) {
                ring.push(i);
            }
        }
        while ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() >= 3 {
            rings.push((face, ring));
        }
    }
    let positions = welder.points;
    // T-junctions: a point on an edge of another polygon splits that edge, so every edge meets its
    // twin end to end
    let tol2 = weld * weld;
    let mut fixed: Vec<Face> = Vec::with_capacity(rings.len());
    // the plane each is split off, where it is
    let mut planes: Vec<Option<Plane3>> = Vec::with_capacity(rings.len());
    let mut last = None;
    // the points by x: an edge looks only at those beside it
    let mut by_x: Vec<u32> = (0..positions.len() as u32).collect();
    by_x.sort_by(|a, b| positions[*a as usize].x.total_cmp(&positions[*b as usize].x));
    for (face, ring) in &rings {
        let mut out = Vec::with_capacity(ring.len());
        for k in 0..ring.len() {
            let (i, j) = (ring[k], ring[(k + 1) % ring.len()]);
            out.push(i);
            let (a, b) = (positions[i as usize], positions[j as usize]);
            let ab = b - a;
            let len2 = ab.length_squared();
            if len2 <= tol2 {
                continue;
            }
            let (lo, hi) = (a.min(b) - DVec3::splat(weld), a.max(b) + DVec3::splat(weld));
            let from = by_x.partition_point(|m| positions[*m as usize].x < lo.x);
            let mut on: Vec<(f64, u32)> = by_x[from..]
                .iter()
                .map(|m| (*m, &positions[*m as usize]))
                .take_while(|(_, p)| p.x <= hi.x)
                .filter(|&(m, p)| m != i && m != j && p.cmpge(lo).all() && p.cmple(hi).all())
                .filter_map(|(m, p)| {
                    let t = (*p - a).dot(ab) / len2;
                    let off = a + ab * t - *p;
                    (t > 0.0 && t < 1.0 && off.length_squared() <= tol2).then_some((t, m))
                })
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            out.extend(on.into_iter().map(|(_, m)| m));
        }
        // a sliver whose points weld onto one line folds back on itself: out along an edge and
        // back along the same. Such a fold bounds nothing and goes.
        while let Some(k) = (0..out.len()).find(|&k| out.len() >= 3 && out[k] == out[(k + 2) % out.len()]) {
            let n = out.len();
            let mut gone = [(k + 1) % n, (k + 2) % n];
            gone.sort_unstable();
            out.remove(gone[1]);
            out.remove(gone[0]);
        }
        if out.len() >= 3 {
            match fixed.last_mut().filter(|_| last == Some(*face)) {
                Some(f) => f.rings.push(out),
                None => {
                    fixed.push(Face { rings: vec![out] });
                    planes.push(faces[*face].plane);
                }
            }
            last = Some(*face);
        }
    }
    if whole {
        if let Some(solid) = put_together(&positions, &fixed, &planes) {
            return Ok(solid);
        }
    }
    closed(Solid { positions, faces: fixed }).map_err(|solid| {
        // closed, but no thicker than a point is wide: nothing is left
        if paired(&solid) && solid.volume().abs() <= LINEAR_TOLERANCE * solid.area() {
            return Refusal::Empty;
        }
        #[cfg(test)]
        report_open_edges(&solid);
        Refusal::BooleanFailed
    })
}

/// `solid` when it is closed, or closes once the parts of it that only touch are told apart; else
/// it comes back as it was.
fn closed(solid: Solid) -> Result<Solid, Solid> {
    if solid.check().is_ok() {
        return Ok(solid);
    }
    match separate(&solid) {
        Some(apart) if apart.check().is_ok() => Ok(apart),
        _ => Err(solid),
    }
}

/// The edges of `solid`, each with the corner it starts from, in order.
fn edges(solid: &Solid) -> Vec<(u32, u32, usize)> {
    let mut edges = Vec::new();
    for ring in solid.faces.iter().flat_map(|f| &f.rings) {
        let first = edges.len();
        edges.extend((0..ring.len()).map(|k| (ring[k], ring[(k + 1) % ring.len()], first + k)));
    }
    edges.sort_unstable();
    edges
}

/// Whether every edge of `solid` runs as often one way as the other.
fn paired(solid: &Solid) -> bool {
    let there: Vec<(u32, u32)> = edges(solid).into_iter().map(|(a, b, _)| (a, b)).collect();
    let mut back: Vec<(u32, u32)> = there.iter().map(|&(a, b)| (b, a)).collect();
    back.sort_unstable();
    there == back
}

/// `solid` with the parts of it that touch only along an edge, or in the ends of one, each on
/// points of their own: two boxes corner to corner are one body of two lumps, and the edge between
/// them is there twice. Round such an edge a face goes with the one across the matter between
/// them. Where the lumps hang together elsewhere, so that both ends stay one point, one of the two
/// edges gets a point halfway. `None` where the faces do not close.
fn separate(solid: &Solid) -> Option<Solid> {
    // the corners of all rings after one another: the point each is at, the next corner of its
    // ring, and the way its face looks
    let (mut at, mut next, mut faces_to) = (Vec::new(), Vec::new(), Vec::new());
    for face in &solid.faces {
        let look = newell(&face.rings.first()?.iter().map(|&i| solid.positions[i as usize]).collect::<Vec<_>>());
        for ring in &face.rings {
            let first = at.len();
            at.extend(ring);
            next.extend((0..ring.len()).map(|k| first + (k + 1) % ring.len()));
            faces_to.extend(std::iter::repeat_n(look, ring.len()));
        }
    }
    let edges = edges(solid);
    let of = |a: u32, b: u32| {
        let from = edges.partition_point(|e| (e.0, e.1) < (a, b));
        let to = edges.partition_point(|e| (e.0, e.1) <= (a, b));
        &edges[from..to]
    };
    // corners that are one point: joined over the edges between faces that go together
    let mut root: Vec<usize> = (0..at.len()).collect();
    fn find(root: &mut [usize], mut x: usize) -> usize {
        while root[x] != x {
            root[x] = root[root[x]];
            x = root[x];
        }
        x
    }
    let mut double: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut k = 0;
    while k < edges.len() {
        let (a, b, _) = edges[k];
        let (one, other) = (of(a, b), of(b, a));
        k += one.len();
        if one.len() != other.len() {
            return None;
        }
        if a > b {
            continue;
        }
        let pairs = if let ([f], [g]) = (one, other) { vec![(f.2, g.2)] } else {
            let run = (solid.positions[b as usize] - solid.positions[a as usize]).try_normalize()?;
            let x = run.any_orthonormal_vector();
            let y = run.cross(x);
            // where round the edge a face lies, that runs along it `way`
            let turn = |corner: usize, way: DVec3| {
                let into = faces_to[corner].cross(way);
                into.dot(y).atan2(into.dot(x))
            };
            let mut left: Vec<usize> = other.iter().map(|e| e.2).collect();
            let mut pairs = Vec::with_capacity(one.len());
            for &(_, _, f) in one {
                let through = |g: usize| {
                    let d = (turn(f, run) - turn(g, -run)).rem_euclid(std::f64::consts::TAU);
                    if d < 1e-9 { d + std::f64::consts::TAU } else { d }
                };
                let k = (0..left.len()).min_by(|&p, &q| through(left[p]).total_cmp(&through(left[q])))?;
                pairs.push((f, left.swap_remove(k)));
            }
            double.push(pairs.clone());
            pairs
        };
        for (f, g) in pairs {
            for (p, q) in [(f, next[g]), (next[f], g)] {
                let (p, q) = (find(&mut root, p), find(&mut root, q));
                root[p] = q;
            }
        }
    }
    if double.is_empty() {
        return None;
    }
    let mut positions = solid.positions.clone();
    let mut taken = vec![false; positions.len()];
    let mut number = vec![u32::MAX; at.len()];
    let corners: Vec<u32> = (0..at.len())
        .map(|c| {
            let r = find(&mut root, c);
            if number[r] == u32::MAX {
                let here = at[c] as usize;
                number[r] = if taken[here] {
                    positions.push(positions[here]);
                    positions.len() as u32 - 1
                } else {
                    at[c]
                };
                taken[here] = true;
            }
            number[r]
        })
        .collect();
    // an edge still there twice
    let mut halfway = vec![None; at.len()];
    for pairs in &double {
        let mut there: Vec<(u32, u32)> = Vec::new();
        for &(f, g) in pairs {
            let edge = (corners[f], corners[next[f]]);
            if there.contains(&edge) {
                let middle = positions[edge.0 as usize].midpoint(positions[edge.1 as usize]);
                halfway[f] = Some(positions.len() as u32);
                halfway[g] = halfway[f];
                positions.push(middle);
            }
            there.push(edge);
        }
    }
    let mut c = 0;
    let faces = solid.faces.iter().map(|f| Face {
        rings: f.rings.iter().map(|r| {
            let from = c;
            c += r.len();
            (from..c).flat_map(|k| std::iter::once(corners[k]).chain(halfway[k])).collect()
        }).collect(),
    }).collect();
    Some(Solid { positions, faces })
}

/// The solid of `faces` with the pieces of one plane put together again: the pieces a face was cut
/// into for the work are one face as before, with holes where it has them, and points left on a
/// straight edge between two faces go. `None` where that does not come out closed.
fn put_together(positions: &[DVec3], faces: &[Face], planes: &[Option<Plane3>]) -> Option<Solid> {
    let mut of_plane: HashMap<_, usize> = HashMap::new();
    let mut groups: Vec<(DVec3, Vec<usize>)> = Vec::new();
    let mut whole: Vec<Face> = Vec::new();
    for (k, (face, plane)) in faces.iter().zip(planes).enumerate() {
        match plane {
            Some(p) => {
                let at = *of_plane.entry(p.key()).or_insert_with(|| {
                    groups.push((p.normal, Vec::new()));
                    groups.len() - 1
                });
                groups[at].1.push(k);
            }
            None => whole.push(face.clone()),
        }
    }
    for (normal, pieces) in &groups {
        match outlines(positions, *normal, pieces.iter().map(|k| &faces[*k].rings[0])) {
            Some(made) => whole.extend(made),
            // pieces that touch in a point only: as they are
            None => whole.extend(pieces.iter().map(|k| faces[*k].clone())),
        }
    }
    drop_points_between(positions, &mut whole);
    // the points still used, numbered anew
    let mut number = vec![u32::MAX; positions.len()];
    let mut used = Vec::new();
    for i in whole.iter_mut().flat_map(|f| &mut f.rings).flatten() {
        let n = &mut number[*i as usize];
        if *n == u32::MAX {
            *n = used.len() as u32;
            used.push(positions[*i as usize]);
        }
        *i = *n;
    }
    closed(Solid { positions: used, faces: whole }).ok()
}

/// The faces that `rings`, pieces in one plane beside each other, are together: an edge two of
/// them share goes, and what is left runs round them and round their holes. `None` where three or
/// more meet in a point of their outline.
fn outlines<'a>(positions: &[DVec3], normal: DVec3, rings: impl Iterator<Item = &'a Vec<u32>>) -> Option<Vec<Face>> {
    let mut edges: Vec<(u32, u32)> = rings.flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)).map(|(a, b)| (*a, *b))).collect();
    edges.sort_unstable();
    let next: Vec<(u32, u32)> = edges.iter().copied().filter(|&(a, b)| edges.binary_search(&(b, a)).is_err()).collect();
    if next.windows(2).any(|w| w[0].0 == w[1].0) {
        return None;
    }
    let mut seen = vec![false; next.len()];
    let (mut outer, mut holes): (Vec<Vec<u32>>, Vec<Vec<u32>>) = Default::default();
    for start in 0..next.len() {
        let (mut ring, mut k) = (Vec::new(), start);
        while !seen[k] {
            seen[k] = true;
            ring.push(next[k].0);
            k = next.binary_search_by_key(&next[k].1, |e| e.0).ok()?;
        }
        if ring.is_empty() {
            continue;
        }
        if k != start || ring.len() < 3 {
            return None;
        }
        let first = positions[ring[0] as usize];
        let area = ring.windows(2).map(|w| (positions[w[0] as usize] - first).cross(positions[w[1] as usize] - first)).sum::<DVec3>().dot(normal);
        if area > 0.0 { outer.push(ring) } else { holes.push(ring) }
    }
    // flat along the axis the plane faces most, to tell in which of them a hole lies
    let axis = normal.abs();
    let flat = |i: u32| {
        let p = positions[i as usize];
        if axis.x >= axis.y && axis.x >= axis.z { (p.y, p.z) } else if axis.y >= axis.z { (p.x, p.z) } else { (p.x, p.y) }
    };
    let holds = |ring: &[u32], (x, y): (f64, f64)| {
        ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(a, b)| {
            let ((ax, ay), (bx, by)) = (flat(**a), flat(**b));
            (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax)
        }).count() % 2 == 1
    };
    let mut made: Vec<Face> = outer.into_iter().map(|r| Face { rings: vec![r] }).collect();
    for hole in holes {
        let ((ax, ay), (bx, by)) = (flat(hole[0]), flat(hole[1]));
        let at = ((ax + bx) / 2.0, (ay + by) / 2.0);
        let face = if let [only] = &mut made[..] { only } else { made.iter_mut().find(|f| holds(&f.rings[0], at) && !f.rings[1..].iter().any(|h| holds(h, at)))? };
        face.rings.push(hole);
    }
    Some(made)
}

/// Takes the points out of `faces` that only lie on a straight edge between two of them.
fn drop_points_between(positions: &[DVec3], faces: &mut [Face]) {
    // where each point is used: at most two places tell
    let mut places: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
    for (f, face) in faces.iter().enumerate() {
        for (r, ring) in face.rings.iter().enumerate() {
            for i in ring {
                places.entry(*i).or_default().push((f, r));
            }
        }
    }
    let mut twice: Vec<(u32, [(usize, usize); 2])> = places.into_iter().filter_map(|(i, at)| Some((i, <[_; 2]>::try_from(at).ok()?))).collect();
    twice.sort_unstable();
    for (i, places) in twice {
        let beside = |(f, r): (usize, usize)| {
            let ring: &Vec<u32> = &faces[f].rings[r];
            let k = ring.iter().position(|j| *j == i)?;
            (ring.len() > 3).then(|| (k, ring[(k + ring.len() - 1) % ring.len()], ring[(k + 1) % ring.len()]))
        };
        let (Some((k, a, b)), Some((l, c, d))) = (beside(places[0]), beside(places[1])) else { continue };
        if places[0] == places[1] || a != d || b != c || a == b {
            continue;
        }
        let [p, q, at] = [a, b, i].map(|i| positions[i as usize]);
        let run = q - p;
        let t = (at - p).dot(run) / run.length_squared();
        if t > 0.0 && t < 1.0 && (p + run * t).distance(at) < 0.01 * LINEAR_TOLERANCE {
            faces[places[0].0].rings[places[0].1].remove(k);
            faces[places[1].0].rings[places[1].1].remove(l);
        }
    }
}

#[cfg(test)]
fn report_open_edges(solid: &Solid) {
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for f in &solid.faces {
        for r in &f.rings {
            for k in 0..r.len() {
                *edges.entry((r[k], r[(k + 1) % r.len()])).or_default() += 1;
            }
        }
    }
    let bad: Vec<_> = edges.iter().filter(|(&(a, b), &n)| n != 1 || edges.get(&(b, a)) != Some(&1)).collect();
    eprintln!("{} faces, {} points, {} open edges, volume {}", solid.faces.len(), solid.positions.len(), bad.len(), solid.volume());
    for ((a, b), n) in bad.iter().take(16) {
        eprintln!("  {a} -> {b} x{n}  {:?} {:?}", solid.positions[*a as usize], solid.positions[*b as usize]);
    }
}

/// Gives points within `weld` of each other one index.
struct Welder {
    weld: f64,
    points: Vec<DVec3>,
    cells: HashMap<[i64; 3], Vec<u32>>,
}

impl Welder {
    fn new(weld: f64) -> Self {
        Self { weld, points: Vec::new(), cells: HashMap::new() }
    }

    fn cell(&self, p: DVec3) -> [i64; 3] {
        let size = 4.0 * self.weld;
        [(p.x / size).floor() as i64, (p.y / size).floor() as i64, (p.z / size).floor() as i64]
    }

    fn index(&mut self, p: DVec3) -> u32 {
        // the cells a point that close may lie in: mostly its own only
        let reach = DVec3::splat(1.01 * self.weld);
        let (lo, hi) = (self.cell(p - reach), self.cell(p + reach));
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    if let Some(found) = self.cells.get(&[x, y, z]) {
                        if let Some(&i) = found.iter().find(|&&i| self.points[i as usize].distance(p) <= self.weld) {
                            return i;
                        }
                    }
                }
            }
        }
        let i = self.points.len() as u32;
        self.points.push(p);
        self.cells.entry(self.cell(p)).or_default().push(i);
        i
    }
}

#[cfg(test)]
mod hard_cases;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile;
    use crate::solid::Axes;

    /// The box from `lo` to `hi`.
    fn cuboid(lo: DVec3, hi: DVec3) -> Solid {
        let size = hi - lo;
        let axes = Axes::new(DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z), DVec3::X, DVec3::Z).unwrap();
        Solid::extrude(&Profile::rectangle(size.x, size.y).unwrap(), &axes, size.z).unwrap()
    }

    /// A box `size` centred on `centre`, turned `angle` radians about the vertical.
    fn turned(centre: DVec3, size: DVec3, angle: f64) -> Solid {
        let (s, c) = angle.sin_cos();
        let axes = Axes::new(centre - DVec3::Z * size.z / 2.0, DVec3::new(c, s, 0.0), DVec3::Z).unwrap();
        Solid::extrude(&Profile::rectangle(size.x, size.y).unwrap(), &axes, size.z).unwrap()
    }

    fn v(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn overlapping_boxes_give_the_volumes_they_should() {
        let a = cuboid(v(0.0, 0.0, 0.0), v(2.0, 2.0, 2.0));
        let b = cuboid(v(1.0, 1.0, 1.0), v(3.0, 3.0, 3.0));
        assert!(close(boolean(&a, &b, BooleanOp::Union).unwrap().volume(), 15.0));
        assert!(close(boolean(&a, &b, BooleanOp::Difference).unwrap().volume(), 7.0));
        assert!(close(boolean(&a, &b, BooleanOp::Intersection).unwrap().volume(), 1.0));
    }

    #[test]
    fn a_hole_right_through_a_wall() {
        let wall = cuboid(v(0.0, 0.0, 0.0), v(5.0, 0.2, 3.0));
        let cutter = cuboid(v(1.0, -0.1, 1.0), v(2.0, 0.3, 2.0));
        let s = boolean(&wall, &cutter, BooleanOp::Difference).unwrap();
        assert!(close(s.volume(), 3.0 - 0.2), "{}", s.volume());
    }

    #[test]
    fn a_face_with_a_hole_in_it_stays_one_face() {
        let slab = cuboid(v(0.0, 0.0, 0.0), v(5.0, 4.0, 0.25));
        let mut drilled = slab.clone();
        for (x, y) in [(1.2, 2.9), (3.0, 1.1), (3.15, 2.0)] {
            let axes = Axes::new(v(x, y, -0.1), DVec3::X, DVec3::Z).unwrap();
            let ring = (0..16).map(|k| glam::DVec2::from_angle(std::f64::consts::TAU * k as f64 / 16.0) * 0.06).collect();
            let hole = Solid::extrude(&Profile::new(ring, Vec::new()).unwrap(), &axes, 0.5).unwrap();
            drilled = boolean_whole(&drilled, &hole, BooleanOp::Difference).unwrap();
        }
        // four sides, a top and a bottom with three holes each, and the walls of the holes
        assert_eq!(drilled.faces.len(), 4 + 2 + 3 * 16);
        assert_eq!(drilled.faces.iter().filter(|f| f.rings.len() == 4 && f.rings[0].len() == 4).count(), 2);
        assert_eq!(drilled.positions.len(), 8 + 3 * 32);
    }

    #[test]
    fn a_cutter_flush_with_both_faces_of_the_wall() {
        // the hard case: the cutter's faces lie exactly in the wall's
        let wall = cuboid(v(0.0, 0.0, 0.0), v(5.0, 0.2, 3.0));
        let cutter = cuboid(v(1.0, 0.0, 1.0), v(2.0, 0.2, 2.0));
        let s = boolean(&wall, &cutter, BooleanOp::Difference).unwrap();
        assert!(close(s.volume(), 3.0 - 0.2), "{}", s.volume());
    }

    #[test]
    fn boxes_touching_on_a_face_unite_into_one() {
        let a = cuboid(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0));
        let b = cuboid(v(1.0, 0.0, 0.0), v(2.0, 1.0, 1.0));
        let s = boolean(&a, &b, BooleanOp::Union).unwrap();
        assert!(close(s.volume(), 2.0), "{}", s.volume());
        // a box sharing only part of a face, offset in two directions
        let c = cuboid(v(1.0, 0.5, 0.25), v(2.0, 1.5, 0.75));
        assert!(close(boolean(&a, &c, BooleanOp::Union).unwrap().volume(), 1.5));
    }

    #[test]
    fn several_cutters_at_once_give_what_one_after_another_does() {
        let deck = cuboid(v(0.0, 0.0, 0.0), v(1.2, 6.0, 0.2));
        let slots: Vec<Solid> = [0.2, 0.5, 0.55, 0.9].iter().flat_map(|x| [cuboid(v(*x, -0.1, 0.1), v(x + 0.1, 0.6, 0.3)), turned(v(*x, 5.8, 0.2), v(0.1, 1.0, 0.1), 0.2)]).collect();
        let one_by_one = slots.iter().fold(deck.clone(), |s, t| boolean(&s, t, BooleanOp::Difference).unwrap());
        let at_once = difference(&deck, &slots).unwrap();
        assert!(close(at_once.volume(), one_by_one.volume()), "{} vs {}", at_once.volume(), one_by_one.volume());
        // no more faces than there are to see: twelve recesses' worth, not the pieces of the work
        assert!(at_once.faces.len() < 45, "{}", at_once.faces.len());
        // the faces no cutter comes near stay whole
        assert!(at_once.faces.iter().any(|f| f.rings[0].iter().all(|&p| at_once.positions[p as usize].x == 1.2)), "the side");
        // one of them inside the deck, clear of its faces, or beside it
        for odd in [cuboid(v(0.4, 3.0, 0.05), v(0.6, 3.2, 0.15)), cuboid(v(3.0, 0.0, 0.0), v(4.0, 1.0, 1.0))] {
            let took = boolean(&deck, &odd, BooleanOp::Difference).unwrap().volume();
            let all: Vec<Solid> = slots.iter().cloned().chain([odd]).collect();
            assert!(close(difference(&deck, &all).unwrap().volume(), one_by_one.volume() - (deck.volume() - took)));
        }
        assert_eq!(difference(&deck, &[slots[0].clone(), cuboid(v(-1.0, -1.0, -1.0), v(9.0, 9.0, 9.0))]), Err(Refusal::Empty));
    }

    #[test]
    fn a_cutter_that_misses_leaves_the_solid_whole() {
        let a = cuboid(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0));
        let far = cuboid(v(5.0, 5.0, 5.0), v(6.0, 6.0, 6.0));
        assert!(close(boolean(&a, &far, BooleanOp::Difference).unwrap().volume(), 1.0));
        assert!(close(boolean(&a, &far, BooleanOp::Union).unwrap().volume(), 2.0), "two lumps");
        assert_eq!(boolean(&a, &far, BooleanOp::Intersection), Err(Refusal::Empty));
    }

    #[test]
    fn a_cutter_that_takes_everything_is_refused() {
        let a = cuboid(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0));
        let big = cuboid(v(-1.0, -1.0, -1.0), v(2.0, 2.0, 2.0));
        assert_eq!(boolean(&a, &big, BooleanOp::Difference), Err(Refusal::Empty));
    }

    #[test]
    fn a_wall_with_twelve_openings() {
        // Open BIM Studio's torture case: twelve openings, cut one after another
        let mut wall = cuboid(v(0.0, 0.0, 0.0), v(12.4, 0.3, 3.0));
        for i in 0..12 {
            let x = 0.4 + i as f64;
            let cutter = cuboid(v(x, -0.05, 0.9), v(x + 0.6, 0.35, 2.1));
            wall = boolean(&wall, &cutter, BooleanOp::Difference).unwrap_or_else(|e| panic!("opening {i}: {e}"));
        }
        let expected = 12.4 * 0.3 * 3.0 - 12.0 * 0.6 * 1.2 * 0.3;
        assert!(close(wall.volume(), expected), "{} vs {expected}", wall.volume());
    }

    #[test]
    fn turned_boxes_keep_the_volume_identities() {
        // whatever the angle: |A − B| + |A ∩ B| = |A| and |A ∪ B| = |A| + |B| − |A ∩ B|
        let a = cuboid(v(0.0, 0.0, 0.0), v(4.0, 0.3, 3.0));
        for (k, angle) in [0.1f64, 0.5, std::f64::consts::FRAC_PI_4, 1.2, 2.9].into_iter().enumerate() {
            let b = turned(v(2.0 + 0.1 * k as f64, 0.15, 1.5), v(1.0, 0.8, 1.2), angle);
            let diff = boolean(&a, &b, BooleanOp::Difference).unwrap_or_else(|e| panic!("{angle}: {e}")).volume();
            let both = boolean(&a, &b, BooleanOp::Intersection).unwrap_or_else(|e| panic!("{angle}: {e}")).volume();
            let union = boolean(&a, &b, BooleanOp::Union).unwrap_or_else(|e| panic!("{angle}: {e}")).volume();
            assert!(close(diff + both, a.volume()), "{angle}: {diff} + {both} vs {}", a.volume());
            assert!(close(union, a.volume() + b.volume() - both), "{angle}: {union}");
        }
    }

    #[test]
    fn a_beam_through_a_column_corner() {
        // a cutter whose edge runs through the corner of the other: crossings at shared points
        let column = cuboid(v(0.0, 0.0, 0.0), v(0.3, 0.3, 3.0));
        let beam = turned(v(0.3, 0.3, 2.5), v(2.0, 0.2, 0.4), std::f64::consts::FRAC_PI_4);
        let diff = boolean(&column, &beam, BooleanOp::Difference).unwrap().volume();
        let both = boolean(&column, &beam, BooleanOp::Intersection).unwrap().volume();
        assert!(close(diff + both, column.volume()), "{diff} + {both}");
    }

    #[test]
    fn a_second_cutter_overlapping_the_first_hole() {
        let wall = cuboid(v(0.0, 0.0, 0.0), v(5.0, 0.2, 3.0));
        let first = cuboid(v(1.0, -0.1, 1.0), v(2.0, 0.3, 2.0));
        let second = cuboid(v(1.5, -0.1, 1.5), v(2.5, 0.3, 2.5));
        let once = boolean(&wall, &first, BooleanOp::Difference).unwrap();
        let twice = boolean(&once, &second, BooleanOp::Difference).unwrap();
        // the two holes overlap in a 0.5 × 0.5 square
        assert!(close(twice.volume(), 3.0 - (1.0 + 1.0 - 0.25) * 0.2), "{}", twice.volume());
    }

    #[test]
    fn a_face_within_the_tolerance_counts_as_flush() {
        // the cutter's faces lie 1e-7 m inside the wall's: the same plane, so a clean hole
        let wall = cuboid(v(0.0, 0.0, 0.0), v(5.0, 0.2, 3.0));
        let cutter = cuboid(v(1.0, 1e-7, 1.0), v(2.0, 0.2 - 1e-7, 2.0));
        let s = boolean(&wall, &cutter, BooleanOp::Difference).unwrap();
        assert!((s.volume() - 2.8).abs() < 1e-6, "{}", s.volume());
    }

    #[test]
    fn a_skin_just_thicker_than_the_tolerance_is_kept_or_refused_never_wrong() {
        // 3 µm of wall left on one side: either it is kept, closed and with the right volume, or
        // the cut is refused
        let wall = cuboid(v(0.0, 0.0, 0.0), v(5.0, 0.2, 3.0));
        let cutter = cuboid(v(1.0, 3e-6, 1.0), v(2.0, 0.3, 2.0));
        match boolean(&wall, &cutter, BooleanOp::Difference) {
            Ok(s) => assert!((s.volume() - (3.0 - (0.2 - 3e-6))).abs() < 1e-6, "{}", s.volume()),
            Err(e) => assert_eq!(e, Refusal::BooleanFailed),
        }
    }

    #[test]
    fn far_out_in_a_tile_frame_the_result_is_the_same() {
        // the kernel only sees tile-local coordinates; this checks the operation does not depend on
        // where the frame is (all coordinates within 1 km of the tile origin)
        let shift = v(999.0, 999.0, 0.0);
        let a = cuboid(v(0.0, 0.0, 0.0), v(2.0, 2.0, 2.0));
        let b = cuboid(v(1.0, 1.0, 1.0), v(3.0, 3.0, 3.0));
        let near = boolean(&a, &b, BooleanOp::Difference).unwrap().volume();
        let far = boolean(&a.translated(shift), &b.translated(shift), BooleanOp::Difference).unwrap().volume();
        assert!((near - far).abs() < 1e-9, "{near} vs {far}");
    }
}
