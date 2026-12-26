//! The triangles of a face with holes in space, as the readers cut them.

/// Triangulates a planar polygon with holes in its best-fitting plane; the triangles and the
/// polygon's unit normal (from the exterior ring's orientation).
pub fn triangulate(rings: &[Vec<[f64; 3]>]) -> Option<(Vec<[usize; 3]>, [f64; 3])> {
    let outer = rings.first().filter(|r| r.len() >= 3)?;
    let anchor = outer[0];
    let local = |p: &[f64; 3]| [p[0] - anchor[0], p[1] - anchor[1], p[2] - anchor[2]];
    // Newell normal of the exterior
    let mut n = [0.0; 3];
    for i in 0..outer.len() {
        let (a, b) = (local(&outer[i]), local(&outer[(i + 1) % outer.len()]));
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if !(length > 1e-12) {
        return None;
    }
    let n = n.map(|v| v / length);
    let axis = (0..3).max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs()))?;
    let axes = match axis {
        0 => [1, 2],
        1 => [2, 0],
        _ => [0, 1],
    };
    let mut flat = Vec::new();
    let mut holes = Vec::new();
    for (i, ring) in rings.iter().enumerate() {
        if i > 0 {
            holes.push(flat.len() / 2);
        }
        for p in ring {
            let q = local(p);
            flat.extend([q[axes[0]], q[axes[1]]]);
        }
    }
    let triangles = earcutr::earcut(&flat, &holes, 2).ok()?;
    let points: Vec<[f64; 3]> = rings.iter().flatten().map(local).collect();
    let out = triangles
        .chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (points[t[0]], points[t[1]], points[t[2]]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let cross = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            // the same way round as the exterior ring
            if cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2] < 0.0 {
                [t[0], t[2], t[1]]
            } else {
                [t[0], t[1], t[2]]
            }
        })
        .collect();
    Some((out, n))
}
