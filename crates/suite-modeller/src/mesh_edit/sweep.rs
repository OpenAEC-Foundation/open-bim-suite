//! Recover paired profile vertices only when both caps and every side agree.
//! Changing these groups retains the original IFCX triangle correspondence.
use super::{Mesh, Mode, Sweep};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

pub fn detect(points: &[DVec3], corners: &[usize]) -> Option<Arc<Sweep>> {
    if points.len() < 6 || points.len() % 2 != 0 || points.len() > 25_000 || corners.len() > 180_000
    {
        return None;
    }
    let mut normals = vec![DVec3::Z, DVec3::X, DVec3::Y];
    for tri in corners.chunks_exact(3) {
        let p = points[tri[0]];
        if let Some(mut n) = (points[tri[1]] - p)
            .cross(points[tri[2]] - p)
            .try_normalize()
        {
            if n.dot(DVec3::new(1., 2., 3.)) < 0. {
                n = -n;
            }
            if !normals.iter().any(|a| a.dot(n).abs() > 1. - 1e-10) {
                normals.push(n);
            }
            if normals.len() >= 12 {
                break;
            }
        }
    }
    normals
        .into_iter()
        .find_map(|n| along(points, corners, n).map(Arc::new))
}

fn along(points: &[DVec3], corners: &[usize], normal: DVec3) -> Option<Sweep> {
    let depths: Vec<_> = points.iter().map(|p| normal.dot(*p - points[0])).collect();
    let lo = depths.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = depths.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let eps = (hi - lo).max(1.) * 1e-5;
    if hi - lo < eps * 4. || depths.iter().any(|&v| v > lo + eps && v < hi - eps) {
        return None;
    }
    let mut upper = HashMap::new();
    let bin = |p: DVec3| (p / eps).floor().as_i64vec3();
    for (i, p) in points
        .iter()
        .enumerate()
        .filter(|(i, _)| depths[*i] > hi - eps)
    {
        if upper.insert(bin(*p), i).is_some() {
            return None;
        }
    }
    if upper.len() * 2 != points.len() {
        return None;
    }
    let mut pairs = Vec::new();
    let mut index = vec![usize::MAX; points.len()];
    for (i, p) in points
        .iter()
        .enumerate()
        .filter(|(i, _)| depths[*i] < lo + eps)
    {
        let q = *p + normal * (hi - lo);
        let mut found = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(&j) = upper.get(&(bin(q) + glam::I64Vec3::new(dx, dy, dz))) {
                        if points[j].distance(q) < eps * 2. {
                            found = Some(j);
                        }
                    }
                }
            }
        }
        let j = found?;
        if index[j] != usize::MAX {
            return None;
        }
        index[i] = pairs.len();
        index[j] = pairs.len();
        pairs.push([i, j]);
    }
    let mut cuts = [BTreeSet::new(), BTreeSet::new()];
    let mut sides = BTreeMap::new();
    let mut incidence = HashMap::new();
    for tri in corners.chunks_exact(3) {
        let high = tri.iter().filter(|&&i| depths[i] > hi - eps).count();
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            *incidence.entry([a.min(b), a.max(b)]).or_insert(0usize) += 1;
            if high == 0 || high == 3 {
                let (a, b) = (index[a], index[b]);
                let edge = [a.min(b), a.max(b)];
                let cap = &mut cuts[high / 3];
                if !cap.insert(edge) {
                    cap.remove(&edge);
                }
            }
        }
        if high > 0 && high < 3 {
            let mut ids = [index[tri[0]], index[tri[1]], index[tri[2]]];
            ids.sort();
            if ids[0] != ids[1] && ids[1] != ids[2] {
                return None;
            }
            *sides.entry([ids[0], ids[2]]).or_insert(0usize) += 1;
        }
    }
    if incidence.values().any(|&v| v != 2)
        || cuts[0] != cuts[1]
        || cuts[0].len() != pairs.len()
        || sides.len() != cuts[0].len()
        || cuts[0].iter().any(|e| sides.get(e) != Some(&2))
    {
        return None;
    }
    let mut adj = vec![Vec::new(); pairs.len()];
    for &[a, b] in &cuts[0] {
        adj[a].push(b);
        adj[b].push(a);
    }
    if adj.iter().any(|v| v.len() != 2) {
        return None;
    }
    let mut seen = vec![false; pairs.len()];
    let mut loops = Vec::new();
    for start in 0..pairs.len() {
        if seen[start] {
            continue;
        }
        let mut ring = Vec::new();
        let mut i = start;
        while !seen[i] {
            seen[i] = true;
            ring.push(i);
            i = if !seen[adj[i][0]] {
                adj[i][0]
            } else {
                adj[i][1]
            };
        }
        if ring.len() < 3 || !adj[*ring.last()?].contains(&start) {
            return None;
        }
        loops.push(ring);
    }
    let area = |ring: &Vec<usize>| {
        let at = |i: usize| points[pairs[i][0]] - points[0];
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(&a, &b)| normal.dot(at(a).cross(at(b))))
            .sum::<f64>()
            .abs()
    };
    loops.sort_by(|a, b| area(b).total_cmp(&area(a)));
    // A disconnected second solid is not a void. Each inner boundary must
    // be inside the outer ring in the profile plane.
    let x = normal.any_orthonormal_vector();
    let y = normal.cross(x);
    let xy = |i: usize| {
        let v = points[pairs[i][0]];
        (v.dot(x), v.dot(y))
    };
    for ring in loops.iter().skip(1) {
        let (u, v) = xy(ring[0]);
        let outer = &loops[0];
        if outer
            .iter()
            .zip(outer.iter().cycle().skip(1))
            .filter(|&(&a, &b)| {
                let (ax, ay) = xy(a);
                let (bx, by) = xy(b);
                (ay > v) != (by > v) && u < ax + (bx - ax) * (v - ay) / (by - ay)
            })
            .count()
            % 2
            == 0
        {
            return None;
        }
    }
    Some(Sweep {
        normal,
        pairs,
        loops,
    })
}

pub fn grouped(mode: Mode) -> bool {
    matches!(mode, Mode::Profile | Mode::Depth | Mode::Void)
}
pub fn expand(mesh: &Mesh, hit: &mut Vec<usize>) {
    if !grouped(mesh.mode) {
        return;
    }
    let Some(s) = &mesh.sweep else { return };
    let mut selected = vec![false; mesh.points.len()];
    for &i in hit.iter() {
        selected[i] = true
    }
    hit.clear();
    match mesh.mode {
        Mode::Depth => {
            for k in 0..2 {
                if s.pairs.iter().any(|p| selected[p[k]]) {
                    hit.extend(s.pairs.iter().map(|p| p[k]));
                }
            }
        }
        Mode::Void => {
            for ring in s.loops.iter().skip(1) {
                if ring
                    .iter()
                    .any(|&i| s.pairs[i].iter().any(|&v| selected[v]))
                {
                    hit.extend(ring.iter().flat_map(|&i| s.pairs[i]));
                }
            }
        }
        _ => {
            for pair in &s.pairs {
                if pair.iter().any(|&i| selected[i]) {
                    hit.extend(pair);
                }
            }
        }
    }
}

pub fn select(mesh: &mut Mesh, mode: Mode, picked: &mut Vec<usize>) {
    if grouped(mode) && mesh.sweep.is_none() {
        return;
    }
    let repeat = mesh.mode == mode;
    let mut selection = Vec::new();
    if let Some(s) = &mesh.sweep {
        if mode == Mode::Depth {
            let side = usize::from(!repeat || !picked.contains(&s.pairs[0][1]));
            selection.extend(s.pairs.iter().map(|p| p[side]));
        }
        if mode == Mode::Void {
            if s.loops.len() < 2 {
                return;
            }
            let i = if repeat {
                s.loops
                    .iter()
                    .skip(1)
                    .position(|r| picked.contains(&s.pairs[r[0]][0]))
                    .map_or(0, |i| (i + 1) % (s.loops.len() - 1))
            } else {
                0
            };
            selection.extend(s.loops[1 + i].iter().flat_map(|&j| s.pairs[j]));
        }
    }
    mesh.mode = mode;
    mesh.boxed = false;
    *picked = selection;
}

pub fn constrain(mesh: &Mesh, d: DVec3) -> DVec3 {
    let Some(s) = &mesh.sweep else { return d };
    let axial = s.normal * s.normal.dot(d);
    match mesh.mode {
        Mode::Depth => axial,
        Mode::Profile | Mode::Void => d - axial,
        _ => d,
    }
}

/// Preserve orientation and nonzero area of every triangle. With a fixed
/// triangulation this also prevents dragging the void through the rim.
pub fn valid(mesh: &Mesh, next: &[DVec3]) -> bool {
    if !grouped(mesh.mode) {
        return true;
    }
    let cross = |v: &[DVec3], t: &[usize]| (v[t[1]] - v[t[0]]).cross(v[t[2]] - v[t[0]]);
    mesh.corners
        .chunks_exact(3)
        .all(|t| cross(&mesh.points, t).dot(cross(next, t)) > 1e-20)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_rotated_hollow_sweep_has_paired_vertices_and_one_void() {
        let mut points = vec![];
        let mut faces = vec![];
        for z in [0., 1.] {
            for size in [3., 1.] {
                for (u, v) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                    points.push(
                        glam::DQuat::from_rotation_x(0.7) * DVec3::new(size * u, size * v, z),
                    );
                }
            }
        }
        let mut quad = |a, b, c, d| faces.extend([a, b, c, a, c, d]);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad(i, j, j + 4, i + 4);
            quad(i + 8, i + 12, j + 12, j + 8);
            quad(i, i + 8, j + 8, j);
            quad(i + 4, j + 4, j + 12, i + 12);
        }
        let s = detect(&points, &faces).unwrap();
        assert_eq!(s.pairs.len(), 8);
        assert_eq!(s.loops.len(), 2);
        assert!(s.loops[1]
            .iter()
            .all(|i| points[s.pairs[*i][0]].length() < 2.));
        assert!(detect(&points, &faces[3..]).is_none());
        points[1].x += 0.1;
        assert!(detect(&points, &faces).is_none());
    }
}
