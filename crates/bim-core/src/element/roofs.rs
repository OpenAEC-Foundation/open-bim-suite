//! A slab that rises: its slope, and the planes of a roof over an outline with a pitch per edge.

use super::*;

/// How a slab rises: from edge `edge` of its outline (the eave, where its top is at the slab's
/// `top`) inwards, at `angle` radians to the level. Its thickness is measured square to it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Slope {
    pub edge: usize,
    pub angle: f64,
}

/// The planes of a roof over `outline`, as a roof by footprint has them: every edge with an angle
/// above zero in `angles` (radians, an entry per edge) is an eave a plane rises from at that
/// angle, and each plane covers the part of the outline where it is the lowest. An edge without
/// an angle is a gable: the planes beside it run on to it. Gives each plane's outline in plan
/// (anticlockwise) with its slope, the eave being the edge the slope names. With no angle at all
/// the roof is flat: the outline itself, without a slope.
///
/// An outline that turns inwards (an L, a T, a U) is roofed wing by wing: at every inner corner
/// it is cut along each of the two edges that meet there, run on to the far side, and each wing
/// so cut off gets the roof of its own outline, the cut taking the slope of the edge it runs on
/// from. The wings overlap, and so do their roofs: where two meet, the higher one is the roof
/// and the lower one ends under it, so the valleys lie where the planes cross.
pub fn roof_planes(outline: &[DVec2], angles: &[f64]) -> Result<Vec<(Vec<DVec2>, Option<Slope>)>, Refusal> {
    let n = outline.len();
    if n < 3 || outline.iter().any(|p| !p.is_finite()) {
        return Err(Refusal::NotPositive);
    }
    let area: f64 = (0..n).map(|k| outline[k].perp_dot(outline[(k + 1) % n])).sum();
    let ring: Vec<DVec2> = if area >= 0.0 { outline.to_vec() } else { outline.iter().rev().copied().collect() };
    let angle_of = |i: usize| angles.get(if area >= 0.0 { i } else { (2 * n - 2 - i) % n }).copied().unwrap_or(0.0);
    // an edge of no length rises nowhere: gone, with its angle
    let (ring, angles): (Vec<DVec2>, Vec<f64>) = (0..n).filter(|i| ring[*i].distance(ring[(*i + 1) % n]) > LINEAR_TOLERANCE).map(|i| (ring[i], angle_of(i))).unzip();
    if ring.len() < 3 {
        return Err(Refusal::Degenerate);
    }
    if angles.iter().all(|a| *a <= 1e-9) {
        return roof_of_wing(&ring, &angles);
    }
    let mut planes = Vec::new();
    for (wing, slopes) in roof_wings(ring, angles, 0)? {
        for plane in roof_of_wing(&wing, &slopes)? {
            // a plane two wings share is the roof's once
            let same = |other: &(Vec<DVec2>, Option<Slope>)| other.1 == plane.1 && other.0.len() == plane.0.len() && other.0.iter().zip(&plane.0).all(|(a, b)| a.distance(*b) <= LINEAR_TOLERANCE);
            if !planes.iter().any(same) {
                planes.push(plane);
            }
        }
    }
    Ok(planes)
}

/// The most wings an outline is roofed in.
pub(super) const MOST_WINGS: usize = 64;

/// The wings of an outline (anticlockwise, an angle per edge): itself when it does not turn
/// inwards; else, at its first inner corner, the two parts cut off along the edges that meet
/// there, each cut again in the same way.
pub(super) fn roof_wings(ring: Vec<DVec2>, angles: Vec<f64>, depth: usize) -> Result<Vec<(Vec<DVec2>, Vec<f64>)>, Refusal> {
    let tol = LINEAR_TOLERANCE;
    let n = ring.len();
    let turn = |i: usize| (ring[i] - ring[(i + n - 1) % n]).perp_dot(ring[(i + 1) % n] - ring[i]);
    let Some(r) = (0..n).find(|i| turn(*i) < -tol) else { return Ok(vec![(ring, angles)]) };
    if depth > 16 {
        return Err(Refusal::NotConvex);
    }
    // where the ray from corner r along `way` first meets the outline: the point, and the edge
    let hit = |way: DVec2| -> Option<(DVec2, usize)> {
        let mut best: Option<(f64, DVec2, usize)> = None;
        for m in (0..n).filter(|m| *m != r && (*m + 1) % n != r) {
            let (a, b) = (ring[m], ring[(m + 1) % n]);
            let det = way.perp_dot(b - a);
            if det.abs() < 1e-12 {
                continue;
            }
            let (t, u) = ((a - ring[r]).perp_dot(b - a) / det, (a - ring[r]).perp_dot(way) / det);
            if t > tol && (-1e-9..=1.0 + 1e-9).contains(&u) && best.is_none_or(|(least, ..)| t < least) {
                best = Some((t, ring[r] + way * t, m));
            }
        }
        best.map(|(_, q, m)| (q, m))
    };
    // corners of a wing that fell together are one, their edge of no length gone
    let tidy = |points: Vec<DVec2>, slopes: Vec<f64>| -> (Vec<DVec2>, Vec<f64>) {
        let mut out: (Vec<DVec2>, Vec<f64>) = (Vec::new(), Vec::new());
        for k in 0..points.len() {
            if points[k].distance(points[(k + 1) % points.len()]) > tol {
                out.0.push(points[k]);
                out.1.push(slopes[k]);
            }
        }
        out
    };
    let (before, after) = ((r + n - 1) % n, (r + 1) % n);
    let mut wings = Vec::new();
    // along the edge that comes in at the corner, run on: the wing that edge is of
    let way = (ring[r] - ring[before]).try_normalize().ok_or(Refusal::ZeroLength)?;
    let (q, m) = hit(way).ok_or(Refusal::NotConvex)?;
    let (mut points, mut slopes) = (vec![q], vec![angles[m]]);
    let mut k = (m + 1) % n;
    while k != r {
        points.push(ring[k]);
        slopes.push(angles[k]);
        k = (k + 1) % n;
    }
    points.push(ring[r]);
    slopes.push(angles[before]);
    wings.push(tidy(points, slopes));
    // along the edge that goes out from the corner, run back: the wing that edge is of
    let way = (ring[r] - ring[after]).try_normalize().ok_or(Refusal::ZeroLength)?;
    let (q, m) = hit(way).ok_or(Refusal::NotConvex)?;
    let (mut points, mut slopes) = (Vec::new(), Vec::new());
    let mut k = r;
    loop {
        points.push(ring[k]);
        slopes.push(angles[k]);
        if k == m {
            break;
        }
        k = (k + 1) % n;
    }
    points.push(q);
    slopes.push(angles[r]);
    wings.push(tidy(points, slopes));
    let mut out = Vec::new();
    for (points, slopes) in wings {
        if points.len() < 3 {
            continue;
        }
        out.extend(roof_wings(points, slopes, depth + 1)?);
        if out.len() > MOST_WINGS {
            return Err(Refusal::NotConvex);
        }
    }
    Ok(out)
}

/// The planes of the roof over a wing: an outline that does not turn inwards (see
/// [`roof_planes`]).
pub(super) fn roof_of_wing(outline: &[DVec2], angles: &[f64]) -> Result<Vec<(Vec<DVec2>, Option<Slope>)>, Refusal> {
    let n = outline.len();
    if n < 3 || outline.iter().any(|p| !p.is_finite()) {
        return Err(Refusal::NotPositive);
    }
    let area: f64 = (0..n).map(|k| outline[k].perp_dot(outline[(k + 1) % n])).sum();
    let ring: Vec<DVec2> = if area >= 0.0 { outline.to_vec() } else { outline.iter().rev().copied().collect() };
    // edge i of the ring, as it was numbered in the outline
    let angle_of = |i: usize| angles.get(if area >= 0.0 { i } else { (2 * n - 2 - i) % n }).copied().unwrap_or(0.0);
    if (0..n).any(|i| !(0.0..=STEEPEST).contains(&angle_of(i))) {
        return Err(Refusal::NotPositive);
    }
    let eaves: Vec<usize> = (0..n).filter(|i| angle_of(*i) > 1e-9).collect();
    if eaves.is_empty() {
        return Ok(vec![(ring, None)]);
    }
    let tol = LINEAR_TOLERANCE;
    if (0..n).any(|i| (ring[(i + 1) % n] - ring[i]).perp_dot(ring[(i + 2) % n] - ring[(i + 1) % n]) < -tol) {
        return Err(Refusal::NotConvex);
    }
    // how high the plane of eave i is over point p, the eave at 0
    let rise = |i: usize, p: DVec2| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (p - a).dot((b - a).normalize_or_zero().perp()) * angle_of(i).tan()
    };
    // two eaves in line at one angle rise in one plane: it is there once, from the first of them
    let as_one = |i: usize, j: usize| [ring[i], ring[(i + 1) % n], ring[(i + 2) % n], ring[(i + n - 1) % n]].into_iter().all(|p| (rise(i, p) - rise(j, p)).abs() <= tol) && [ring[i], ring[(i + 1) % n]].into_iter().all(|p| rise(j, p).abs() <= tol);
    let eaves: Vec<usize> = eaves.iter().copied().filter(|i| !eaves.iter().any(|j| j < i && as_one(*i, *j))).collect();
    let mut planes = Vec::new();
    for &i in &eaves {
        // the outline, cut to where this plane lies under every other
        let mut part = ring.clone();
        for &j in eaves.iter().filter(|j| **j != i) {
            let over = |p: DVec2| rise(j, p) - rise(i, p);
            let mut cut: Vec<DVec2> = Vec::with_capacity(part.len() + 2);
            for k in 0..part.len() {
                let (a, b) = (part[k], part[(k + 1) % part.len()]);
                let (da, db) = (over(a), over(b));
                if da >= -tol {
                    cut.push(a);
                }
                if (da > tol && db < -tol) || (da < -tol && db > tol) {
                    cut.push(a + (b - a) * (da / (da - db)));
                }
            }
            cut.dedup_by(|a, b| a.distance(*b) <= tol);
            if cut.len() > 1 && cut[0].distance(cut[cut.len() - 1]) <= tol {
                cut.pop();
            }
            part = cut;
            if part.len() < 3 {
                break;
            }
        }
        let size: f64 = (0..part.len()).map(|k| part[k].perp_dot(part[(k + 1) % part.len()])).sum::<f64>() / 2.0;
        if part.len() < 3 || size <= tol {
            continue;
        }
        // its eave: the edge of the part that lies on the outline's edge i
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let across = (b - a).normalize_or_zero().perp();
        let on = |p: DVec2| (p - a).dot(across).abs() <= 10.0 * tol;
        let Some(edge) = (0..part.len()).find(|k| on(part[*k]) && on(part[(*k + 1) % part.len()]) && part[*k].distance(part[(*k + 1) % part.len()]) > tol) else { continue };
        planes.push((part, Some(Slope { edge, angle: angle_of(i) })));
    }
    if planes.is_empty() {
        return Err(Refusal::Degenerate);
    }
    Ok(planes)
}

/// The steepest a slab rises (radians): 85°.
pub const STEEPEST: f64 = 1.4835298641951802;
