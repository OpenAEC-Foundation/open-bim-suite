//! Which bars of an element lie in its concrete: those nobody sees while the concrete is closed.
//!
//! A building has bars by the hundred thousand and nearly all of them are cast in. A frame that
//! draws them draws, for the most part, what is behind concrete on every side. So it is told
//! once, when the element is made, which of its bars lie wholly within: the view leaves those
//! out until the concrete is cut, seen through or switched off.

use glam::DVec3;

/// The bodies of an element round its bars: the corners and the indices of each.
pub type Body<'a> = (&'a [f32], &'a [u32]);

struct Triangle {
    corners: [DVec3; 3],
    normal: DVec3,
    low: DVec3,
    high: DVec3,
}

fn triangle(positions: &[f32], ids: &[u32]) -> Option<Triangle> {
    let point = |i: u32| {
        let k = i as usize * 3;
        positions.get(k..k + 3).map(|p| DVec3::new(p[0].into(), p[1].into(), p[2].into()))
    };
    let corners = [point(ids[0])?, point(ids[1])?, point(ids[2])?];
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let low = corners[0].min(corners[1]).min(corners[2]);
    Some(Triangle { corners, normal, low, high: corners[0].max(corners[1]).max(corners[2]) })
}

fn triangles(positions: &[f32], indices: &[u32]) -> Vec<Triangle> {
    indices.chunks_exact(3).filter_map(|t| triangle(positions, t)).collect()
}

/// Whether the three `points` lie on one side of the plane of `t`, none of them in it.
fn beside(t: &Triangle, points: &[DVec3; 3]) -> bool {
    let away = points.map(|p| (p - t.corners[0]).dot(t.normal));
    away.iter().all(|d| *d > 0.0) || away.iter().all(|d| *d < 0.0)
}

/// Whether two triangles certainly do not touch.
fn apart(a: &Triangle, b: &Triangle) -> bool {
    a.low.cmpgt(b.high).any() || b.low.cmpgt(a.high).any() || beside(a, &b.corners) || beside(b, &a.corners)
}

/// How many of `body` a ray from `p` passes through.
fn passes(body: &[Triangle], p: DVec3, way: DVec3) -> usize {
    body.iter()
        .filter(|t| {
            let [a, b, c] = t.corners;
            let (u, v) = (b - a, c - a);
            let h = way.cross(v);
            let det = u.dot(h);
            if det == 0.0 {
                return false;
            }
            let s = p - a;
            let along = s.dot(h) / det;
            let q = s.cross(u);
            let across = way.dot(q) / det;
            along >= 0.0 && across >= 0.0 && along + across <= 1.0 && v.dot(q) / det > 0.0
        })
        .count()
}

/// Of the bars whose vertices are `bars` (first and count) in `positions`: the stretches of
/// `indices` (first and count) of those that lie wholly within `around`, following stretches as
/// one. A bar that touches a surface, or comes out anywhere, is not among them.
pub fn inside(positions: &[f32], indices: &[u32], bars: &[(u32, u32)], around: &[Body]) -> Vec<(u32, u32)> {
    let body: Vec<Triangle> = around.iter().flat_map(|(positions, indices)| triangles(positions, indices)).collect();
    let mut out: Vec<(u32, u32)> = Vec::new();
    if body.is_empty() {
        return out;
    }
    let mut at = 0usize;
    for &(first, count) in bars {
        // the triangles of a bar follow each other, as its vertices do
        let of = first..first + count;
        while at < indices.len() && !of.contains(&indices[at]) {
            at += 3;
        }
        let from = at;
        while at < indices.len() && of.contains(&indices[at]) {
            at += 3;
        }
        let bar = triangles(positions, &indices[from..at]);
        let Some(p) = bar.first().map(|t| t.corners[0]) else { continue };
        let (low, high) = bar.iter().fold((p, p), |(lo, hi), t| (lo.min(t.low), hi.max(t.high)));
        let near: Vec<&Triangle> = body.iter().filter(|t| !(t.low.cmpgt(high).any() || low.cmpgt(t.high).any())).collect();
        if bar.iter().any(|b| near.iter().any(|t| !apart(t, b))) {
            continue;
        }
        // clear of every surface: in the concrete as a whole or out of it. Two rays, as one can
        // run through an edge
        let within = [DVec3::new(0.341, 0.213, 0.916), DVec3::new(-0.727, 0.517, 0.451)].iter().all(|way| passes(&body, p, *way) % 2 == 1);
        if within {
            match out.last_mut() {
                Some((f, n)) if *f + *n == from as u32 => *n += (at - from) as u32,
                _ => out.push((from as u32, (at - from) as u32)),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box as twelve triangles, added to `positions` and `indices`.
    fn block(positions: &mut Vec<f32>, indices: &mut Vec<u32>, low: [f32; 3], high: [f32; 3]) -> (u32, u32) {
        let base = (positions.len() / 3) as u32;
        for k in 0..8 {
            positions.extend((0..3).map(|a| if k >> a & 1 == 0 { low[a] } else { high[a] }));
        }
        indices.extend([0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5].map(|i| i + base));
        (base, 8)
    }

    #[test]
    fn bars_in_the_concrete_are_told_from_those_that_come_out() {
        let (mut concrete, mut faces) = (Vec::new(), Vec::new());
        block(&mut concrete, &mut faces, [0.0; 3], [5.0, 0.4, 0.6]);
        let (mut positions, mut indices) = (Vec::new(), Vec::new());
        let mut bar = |low, high| block(&mut positions, &mut indices, low, high);
        let bars = [
            bar([0.05, 0.05, 0.05], [4.95, 0.06, 0.06]),
            bar([0.05, 0.10, 0.05], [4.95, 0.11, 0.06]),
            // a starter bar, one in the surface, one beside the beam
            bar([4.0, 0.05, 0.05], [5.5, 0.06, 0.06]),
            bar([0.05, 0.0, 0.05], [4.95, 0.01, 0.06]),
            bar([0.05, 0.5, 0.05], [4.95, 0.51, 0.06]),
            bar([0.05, 0.3, 0.5], [4.95, 0.31, 0.51]),
        ];
        assert_eq!(inside(&positions, &indices, &bars, &[(&concrete, &faces)]), [(0, 72), (180, 36)]);
        assert!(inside(&positions, &indices, &bars, &[]).is_empty(), "without concrete every bar shows");
    }

    #[test]
    fn the_cage_of_a_round_pile_lies_within_it_and_takes_no_time() {
        use bim_core::solid::Axes;
        use bim_core::{Profile, Solid};
        let mesh = |solid: &Solid, positions: &mut Vec<f32>, indices: &mut Vec<u32>| {
            let mesh = bim_core::Mesh::of(solid).unwrap();
            let base = (positions.len() / 3) as u32;
            positions.extend(mesh.positions.iter().flat_map(|p| p.as_vec3().to_array()));
            indices.extend(mesh.indices.iter().map(|i| i + base));
            (base, mesh.positions.len() as u32)
        };
        let at = |x: f64, y: f64, z: f64| Axes::new(DVec3::new(x, y, z), DVec3::X, DVec3::Z).unwrap();
        let (mut concrete, mut faces) = (Vec::new(), Vec::new());
        mesh(&Solid::extrude(&Profile::circle(0.45).unwrap(), &at(0.0, 0.0, 0.0), 18.0).unwrap(), &mut concrete, &mut faces);
        let (mut positions, mut indices, mut bars) = (Vec::new(), Vec::new(), Vec::new());
        for k in 0..8 {
            let (s, c) = (f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos();
            let bar = Solid::extrude(&Profile::circle(0.016).unwrap(), &at(0.16 * c, 0.16 * s, 0.1), 17.8).unwrap();
            bars.push(mesh(&bar, &mut positions, &mut indices));
        }
        for k in 0..100 {
            let ring: Vec<_> = (0..24).map(|i| {
                let way = DVec3::new((f64::from(i) * std::f64::consts::TAU / 24.0).cos(), (f64::from(i) * std::f64::consts::TAU / 24.0).sin(), 0.0);
                (way * 0.172 + DVec3::Z * (0.2 + 0.17 * f64::from(k)), DVec3::Z.cross(way))
            }).collect();
            let hoop = bim_core::reinforcement::detailing::rod(&ring, DVec3::Z, 0.008, true).unwrap();
            bars.push(mesh(&hoop, &mut positions, &mut indices));
        }
        let start = std::time::Instant::now();
        let found = inside(&positions, &indices, &bars, &[(&concrete, &faces)]);
        println!("{} triangles in {:.2} ms", indices.len() / 3, start.elapsed().as_secs_f64() * 1e3);
        assert_eq!(found, [(0, indices.len() as u32)]);
    }

    #[test]
    fn a_bar_across_an_opening_shows_though_both_its_ends_are_cast_in() {
        let (mut concrete, mut faces) = (Vec::new(), Vec::new());
        block(&mut concrete, &mut faces, [0.0; 3], [2.0, 0.4, 0.6]);
        block(&mut concrete, &mut faces, [3.0, 0.0, 0.0], [5.0, 0.4, 0.6]);
        let (mut positions, mut indices) = (Vec::new(), Vec::new());
        let bars = [
            block(&mut positions, &mut indices, [0.05, 0.05, 0.05], [4.95, 0.06, 0.06]),
            block(&mut positions, &mut indices, [3.05, 0.05, 0.05], [4.95, 0.06, 0.06]),
        ];
        assert_eq!(inside(&positions, &indices, &bars, &[(&concrete, &faces)]), [(36, 36)]);
    }
}
