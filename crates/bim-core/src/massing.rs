//! A building from its mass: the floors, the walls and the roof planes a closed body stands for,
//! read from its faces and from what the levels cut of it.

use crate::solid::Solid;
use glam::{DVec2, DVec3};

/// How far above a level its section is taken, so that a face lying on the level counts.
const LIFT: f64 = 1e-3;
/// Points this near are one.
const NEAR: f64 = 1e-5;
/// A storey lower than this is not made one of its own.
const LEAST_STOREY: f64 = 0.5;
/// A face that rises more steeply than this (the sine of its angle to upright) is a roof.
const ROOF: f64 = 0.17;

/// A floor: its outline (anticlockwise) and holes, and its area.
#[derive(Clone, Debug, PartialEq)]
pub struct Floor {
    /// The storey it is the floor of, counted from the lowest.
    pub storey: usize,
    pub top: f64,
    pub outline: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
}

/// A wall on its axis, its outside on the right of its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub storey: usize,
    pub start: DVec2,
    pub end: DVec2,
    pub base: f64,
    pub height: f64,
    /// Its elevation in fractions of its length and height, when it is no rectangle.
    pub profile: Vec<DVec2>,
}

/// A roof plane: its outline in plan, the height of its top along edge `eave`, and the angle it
/// rises at from there (radians).
#[derive(Clone, Debug, PartialEq)]
pub struct Roof {
    pub outline: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
    pub top: f64,
    pub slope: Option<(usize, f64)>,
}

/// What a mass becomes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Building {
    pub floors: Vec<Floor>,
    pub walls: Vec<Wall>,
    pub roofs: Vec<Roof>,
    /// Faces that are neither: they lean, or a roof plane without a level edge.
    pub left: usize,
}

/// How thick what is made will be (metres).
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub wall: f64,
    pub roof: f64,
}

/// The area `ring` surrounds, above zero when it runs anticlockwise.
fn area(ring: &[DVec2]) -> f64 {
    (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>() / 2.0
}

fn holds(ring: &[DVec2], p: DVec2) -> bool {
    let n = ring.len();
    (0..n).filter(|&i| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
    }).count() % 2 == 1
}

/// The corners of a face: its outer ring, then its holes.
fn rings(solid: &Solid, face: &crate::solid::Face) -> Vec<Vec<DVec3>> {
    face.rings.iter().map(|r| r.iter().map(|&i| solid.positions[i as usize]).collect()).collect()
}

/// The way a face looks, of length one.
fn outward(ring: &[DVec3]) -> Option<DVec3> {
    let n = ring.len();
    (0..n).map(|i| (ring[i] - ring[0]).cross(ring[(i + 1) % n] - ring[0])).sum::<DVec3>().try_normalize()
}

/// An edge of a section and the face it lies in.
#[derive(Clone, Copy)]
struct Edge {
    a: DVec2,
    b: DVec2,
    face: usize,
}

/// The closed rings a level plane at `z` cuts of `solid`, with material on the left of their way.
fn section(solid: &Solid, z: f64) -> Vec<Vec<Edge>> {
    let mut edges: Vec<Edge> = Vec::new();
    for (face, f) in solid.faces.iter().enumerate() {
        let rings = rings(solid, f);
        let Some(normal) = rings.first().and_then(|r| outward(r)) else { continue };
        let Some(way) = DVec2::new(-normal.y, normal.x).try_normalize() else { continue };
        let mut crossed: Vec<DVec2> = Vec::new();
        for ring in &rings {
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                if (a.z > z) != (b.z > z) {
                    crossed.push(a.lerp(b, (z - a.z) / (b.z - a.z)).truncate());
                }
            }
        }
        crossed.sort_by(|p, q| p.dot(way).total_cmp(&q.dot(way)));
        edges.extend(crossed.chunks_exact(2).filter(|c| c[0].distance(c[1]) > NEAR).map(|c| Edge { a: c[0], b: c[1], face }));
    }
    let mut out = Vec::new();
    while let Some(first) = edges.pop() {
        let mut ring = vec![first];
        while ring.last().is_some_and(|e| e.b.distance(first.a) > NEAR) {
            let at = ring[ring.len() - 1].b;
            let next = (0..edges.len()).min_by(|&i, &j| edges[i].a.distance(at).total_cmp(&edges[j].a.distance(at)));
            match next.filter(|&i| edges[i].a.distance(at) < 10.0 * NEAR) {
                Some(i) => ring.push(edges.swap_remove(i)),
                None => break,
            }
        }
        // (a ring that does not close is no section)
        if ring.len() > 2 && ring[ring.len() - 1].b.distance(first.a) < 10.0 * NEAR {
            out.push(ring);
        }
    }
    out
}

/// The corners of a section's ring, `inset` further in, one at the start of every edge.
fn inset(ring: &[Edge], inset: f64) -> Vec<DVec2> {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (before, after) = (&ring[(i + n - 1) % n], &ring[i]);
            let (Some(u), Some(v)) = ((before.b - before.a).try_normalize(), (after.b - after.a).try_normalize()) else { return after.a };
            // where the two edges, each moved to its left, meet
            let turn = u.perp_dot(v);
            if turn.abs() < 1e-6 {
                return after.a + v.perp() * inset;
            }
            let (p, q) = (after.a + u.perp() * inset, after.a + v.perp() * inset);
            p + u * ((q - p).perp_dot(v) / turn)
        })
        .collect()
}

/// Corners on a straight stretch say nothing.
fn plain(ring: Vec<DVec2>) -> Vec<DVec2> {
    let n = ring.len();
    let kept: Vec<DVec2> = (0..n)
        .filter(|&i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (u, v) = (b - a, c - b);
            u.perp_dot(v).abs() > 1e-6 * u.length() * v.length() || u.dot(v) < 0.0
        })
        .map(|i| ring[i])
        .collect();
    if kept.len() < 3 { ring } else { kept }
}

/// `ring` with what lies above (`up`) or below `v` cut away.
fn cut(ring: &[DVec2], v: f64, up: bool) -> Vec<DVec2> {
    let inside = |p: &DVec2| if up { p.y <= v + NEAR } else { p.y >= v - NEAR };
    let mut out = Vec::new();
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if inside(&a) {
            out.push(a);
        }
        if inside(&a) != inside(&b) {
            out.push(a.lerp(b, (v - a.y) / (b.y - a.y)));
        }
    }
    out
}

/// The heights the storeys of `solid` stand at: its own foot and every level well within it.
fn storeys(solid: &Solid, levels: &[f64]) -> Vec<f64> {
    let (lo, hi) = solid.bounds();
    let mut at = vec![lo.z];
    let mut levels = levels.to_vec();
    levels.sort_by(f64::total_cmp);
    for z in levels {
        if (z - lo.z).abs() < LIFT {
            at[0] = z;
        } else if z > at[at.len() - 1] + LEAST_STOREY && z < hi.z - LEAST_STOREY {
            at.push(z);
        }
    }
    at
}

/// The floors of `solid` on `levels`, `inset` within its faces.
pub fn floors(solid: &Solid, levels: &[f64], inside: f64) -> Vec<Floor> {
    let mut out: Vec<Floor> = Vec::new();
    for (storey, top) in storeys(solid, levels).into_iter().enumerate() {
        let sections = section(solid, top + LIFT);
        let rings: Vec<Vec<DVec2>> = sections.iter().map(|r| plain(inset(r, inside))).collect();
        let first = out.len();
        // (a ring turned over by the inset was too narrow)
        out.extend(sections.iter().zip(&rings).filter(|(s, r)| area(&s.iter().map(|e| e.a).collect::<Vec<_>>()) > 0.0 && area(r) > 0.01).map(|(_, r)| Floor { storey, top, outline: r.clone(), holes: Vec::new() }));
        for hole in rings.iter().filter(|r| area(r) < 0.0) {
            if let Some(floor) = out[first..].iter_mut().find(|f| holds(&f.outline, hole[0])) {
                floor.holes.push(hole.clone());
            }
        }
    }
    out
}

/// The area the floors of `solid` on `levels` measure to its outside, a storey each.
pub fn floor_areas(solid: &Solid, levels: &[f64]) -> Vec<f64> {
    storeys(solid, levels).into_iter().map(|z| section(solid, z + LIFT).iter().map(|r| area(&r.iter().map(|e| e.a).collect::<Vec<_>>())).sum()).collect()
}

/// The area of the upright faces of `solid`.
pub fn wall_area(solid: &Solid) -> f64 {
    solid.faces.iter().map(|f| {
        let rings = rings(solid, f);
        let Some(normal) = rings.first().and_then(|r| outward(r)).filter(|n| n.z.abs() < 1e-3) else { return 0.0 };
        rings.iter().map(|r| (0..r.len()).map(|i| (r[i] - r[0]).cross(r[(i + 1) % r.len()] - r[0])).sum::<DVec3>().dot(normal) / 2.0).sum()
    }).sum()
}

/// The roof planes of `solid`, and how many of its faces become nothing.
fn roofs(solid: &Solid) -> (Vec<Roof>, usize) {
    let (mut out, mut left) = (Vec::new(), 0);
    for f in &solid.faces {
        let rings = rings(solid, f);
        let Some(normal) = rings.first().and_then(|r| outward(r)) else { continue };
        if normal.z.abs() < 1e-3 || normal.z < -1.0 + 1e-6 {
            continue;
        }
        if normal.z < ROOF {
            left += 1;
            continue;
        }
        let flat = |r: &Vec<DVec3>| r.iter().map(|p| p.truncate()).collect::<Vec<_>>();
        let holes = rings[1..].iter().map(flat).collect();
        if normal.z > 1.0 - 1e-9 {
            out.push(Roof { outline: plain(flat(&rings[0])), holes, top: rings[0][0].z, slope: None });
            continue;
        }
        // the lowest level edge is the eave
        let ring = &rings[0];
        let n = ring.len();
        let level = (0..n).filter(|&i| (ring[i].z - ring[(i + 1) % n].z).abs() < NEAR && ring[i].truncate().distance(ring[(i + 1) % n].truncate()) > NEAR);
        // (it must rise from it, not fall)
        let rises = |i: &usize| ring.iter().all(|p| p.z > ring[*i].z - NEAR);
        match level.filter(rises).min_by(|&i, &j| ring[i].z.total_cmp(&ring[j].z)) {
            Some(eave) => out.push(Roof { outline: flat(ring), holes, top: ring[eave].z, slope: Some((eave, normal.z.clamp(-1.0, 1.0).acos())) }),
            None => left += 1,
        }
    }
    (out, left)
}

/// The underside of the roof over `p`: the lowest there is, none beside every roof.
fn under(roofs: &[Roof], p: DVec2, thickness: f64) -> Option<f64> {
    roofs
        .iter()
        .filter(|r| {
            let n = r.outline.len();
            holds(&r.outline, p) || (0..n).any(|i| {
                let (a, b) = (r.outline[i], r.outline[(i + 1) % n]);
                let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                p.distance(a.lerp(b, t)) < 1e-3
            })
        })
        .map(|r| match r.slope {
            None => r.top - thickness,
            Some((eave, angle)) => {
                let a = r.outline[eave];
                let way = (r.outline[(eave + 1) % r.outline.len()] - a).normalize();
                r.top + (p - a).dot(way.perp()) * angle.tan() - thickness / angle.cos()
            }
        })
        .min_by(f64::total_cmp)
}

/// What `solid` becomes with storeys on `levels`: its floors within its walls, a wall per storey
/// for every upright face (up to the next level, or to the underside of the roof), and its roof
/// planes with their tops in its faces.
pub fn building(solid: &Solid, levels: &[f64], sizes: Sizes) -> Building {
    let (roofs, mut left) = roofs(solid);
    let at = storeys(solid, levels);
    let mut walls = Vec::new();
    for (storey, &base) in at.iter().enumerate() {
        let next = at.get(storey + 1).copied();
        for ring in section(solid, base + LIFT) {
            let axes = inset(&ring, sizes.wall / 2.0);
            for (i, edge) in ring.iter().enumerate() {
                let corners = rings(solid, &solid.faces[edge.face]);
                if !outward(&corners[0]).is_some_and(|n| n.z.abs() < 1e-3) {
                    continue;
                }
                let way = (edge.b - edge.a).normalize();
                // its face in this storey, along the way and up, under the roof
                let face: Vec<DVec2> = corners[0].iter().map(|p| DVec2::new((p.truncate() - edge.a).dot(way), p.z)).collect();
                let mut face = cut(&face, base, false);
                if let Some(next) = next {
                    face = cut(&face, next, true);
                }
                // only the stretch the section shows: a face may stand on more than one
                let length = edge.a.distance(edge.b);
                if face.iter().any(|p| p.x < -1e-3 || p.x > length + 1e-3) {
                    face.iter_mut().for_each(|p| p.x = p.x.clamp(0.0, length));
                }
                for p in face.iter_mut().filter(|p| p.y > base + NEAR) {
                    if let Some(v) = under(&roofs, edge.a + way * p.x, sizes.roof) {
                        p.y = p.y.min(v).max(base);
                    }
                }
                face.dedup_by(|p, q| p.distance(*q) < NEAR);
                let high = face.iter().map(|p| p.y).fold(base, f64::max);
                let (start, end) = (axes[i], axes[(i + 1) % axes.len()]);
                if high - base < 0.01 || start.distance(end) < 0.01 || (end - start).dot(way) <= 0.0 {
                    left += 1;
                    continue;
                }
                let profile: Vec<DVec2> = plain(face.iter().map(|p| DVec2::new(p.x / length, (p.y - base) / (high - base)).clamp(DVec2::ZERO, DVec2::ONE)).collect());
                let whole = profile.len() == 4 && profile.iter().all(|p| [p.x, p.y].iter().all(|v| v.min(1.0 - v) < 1e-4));
                walls.push(Wall { storey, start, end, base, height: high - base, profile: if whole { Vec::new() } else { profile } });
            }
        }
    }
    Building { floors: floors(solid, levels, sizes.wall), walls, roofs, left }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ProfileDef;
    use crate::solid::Axes;

    fn body(points: &[(f64, f64)], axes: Axes, depth: f64) -> Solid {
        let outer = points.iter().map(|p| DVec2::new(p.0, p.1)).collect();
        Solid::extrude(&ProfileDef::Polygon { outer, holes: Vec::new() }.profile().unwrap(), &axes, depth).unwrap()
    }

    #[test]
    fn a_block_gets_a_floor_and_four_walls_a_storey_and_one_flat_roof() {
        let solid = body(&[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)], Axes::new(DVec3::ZERO, DVec3::X, DVec3::Z).unwrap(), 6.0);
        let made = building(&solid, &[0.0, 3.0, 6.0, 9.0], Sizes { wall: 0.3, roof: 0.25 });
        assert_eq!((made.floors.len(), made.walls.len(), made.roofs.len(), made.left), (2, 8, 1, 0));
        assert!(made.floors.iter().all(|f| (area(&f.outline) - 9.4 * 5.4).abs() < 1e-6 && f.outline.len() == 4));
        assert_eq!(floor_areas(&solid, &[0.0, 3.0, 6.0]).iter().map(|a| a.round()).collect::<Vec<_>>(), [60.0, 60.0]);
        assert!((wall_area(&solid) - 192.0).abs() < 1e-6);
        // each wall lies half its thickness within its face, its outside to the right
        for w in &made.walls {
            assert!(w.profile.is_empty(), "{w:?}");
            let right = -(w.end - w.start).normalize().perp();
            let face = (w.start + w.end) / 2.0 + right * 0.15;
            assert!([face.x, 10.0 - face.x, face.y, 6.0 - face.y].iter().any(|v| v.abs() < 1e-6), "{w:?}");
            assert!((w.height - if w.storey == 0 { 3.0 } else { 2.75 }).abs() < 1e-6, "{w:?}");
        }
        assert_eq!((made.roofs[0].top, made.roofs[0].slope), (6.0, None));
    }

    #[test]
    fn a_house_gets_gables_and_two_roof_planes() {
        // its gable in the plane of X and Z, run 8 m back
        let gable = [(0.0, 0.0), (6.0, 0.0), (6.0, 3.0), (3.0, 6.0), (0.0, 3.0)];
        let solid = body(&gable, Axes::new(DVec3::new(0.0, 8.0, 0.0), DVec3::X, -DVec3::Y).unwrap(), 8.0);
        let made = building(&solid, &[0.0], Sizes { wall: 0.3, roof: 0.2 });
        assert_eq!((made.floors.len(), made.walls.len(), made.roofs.len(), made.left), (1, 4, 2, 0));
        assert_eq!(made.walls.iter().filter(|w| w.profile.len() == 5).count(), 2, "two gables: {:?}", made.walls);
        let under = 0.2 * 2f64.sqrt();
        assert!(made.walls.iter().all(|w| (w.height - if w.profile.is_empty() { 3.0 } else { 6.0 } + under).abs() < 1e-6), "{:?}", made.walls);
        for r in &made.roofs {
            let (eave, angle) = r.slope.unwrap();
            assert!((angle.to_degrees() - 45.0).abs() < 1e-6 && (r.top - 3.0).abs() < 1e-9);
            let (a, b) = (r.outline[eave], r.outline[(eave + 1) % 4]);
            assert!((a.x - b.x).abs() < 1e-9 && (a.x.abs() < 1e-9 || (a.x - 6.0).abs() < 1e-9), "{r:?}");
            assert!(area(&r.outline) > 0.0);
        }
    }

    #[test]
    fn a_court_stays_open_in_every_floor() {
        let square = |lo: f64, hi: f64| vec![DVec2::new(lo, lo), DVec2::new(hi, lo), DVec2::new(hi, hi), DVec2::new(lo, hi)];
        let mut court = square(4.0, 8.0);
        court.reverse();
        let profile = ProfileDef::Polygon { outer: square(0.0, 12.0), holes: vec![court] }.profile().unwrap();
        let solid = Solid::extrude(&profile, &Axes::new(DVec3::ZERO, DVec3::X, DVec3::Z).unwrap(), 3.0).unwrap();
        let made = building(&solid, &[0.0], Sizes { wall: 0.2, roof: 0.2 });
        assert_eq!((made.floors.len(), made.walls.len(), made.roofs.len()), (1, 8, 1));
        // the walls of the court stand in the building, not in the court
        assert!((area(&made.floors[0].holes[0]).abs() - 4.4 * 4.4).abs() < 1e-6, "{:?}", made.floors[0].holes);
        assert_eq!(made.roofs[0].holes.len(), 1);
    }
}
