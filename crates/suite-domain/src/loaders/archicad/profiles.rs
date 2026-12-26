//! Own profiles, stairs, railings and morphs: their shapes read from the records and drawn as
//! solids.

use super::*;

/// A fill of a profile: its contours, the outer edge first.
pub(super) type Fill = Vec<Vec<[f64; 2]>>;

/// §8.13 (v0.8): the shape of a profile: the bounding box of its header and its fills.
#[derive(Debug, Clone)]
pub(super) struct ProfileShape {
    /// xmin, ymin, xmax, ymax (local, m).
    pub(super) bbox: [f64; 4],
    /// The K fills, each its contours (outer first, closing point dropped, arcs as segments);
    /// `None` when they do not read (fewer than K, or one not closed): drawn as the box.
    pub(super) fills: Option<Vec<Fill>>,
    /// The points of the fills as in the file (the sum of n − 1).
    pub(super) points: usize,
}

impl ProfileShape {
    /// The fills to draw: those of the profile, or the box.
    pub(super) fn fills(&self) -> Vec<Fill> {
        let [x0, y0, x1, y1] = self.bbox;
        self.fills.clone().unwrap_or_else(|| vec![vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]])
    }
}

/// §8.13: the header ("$mm" or "$WW" at 366, else the first from 40): the bounding box 3 bytes after it
/// and K 64 bytes after it, then the first K fills from 68 bytes after it.
pub(super) fn profile_shape(data: &[u8]) -> Option<ProfileShape> {
    // The marker can also occur in the preamble at byte 27, before the actual section.
    let marker = |bytes: &[u8]| bytes == b"$mm" || bytes == b"$WW";
    let base = if data.get(366..369).is_some_and(marker) {
        366
    } else {
        40 + data.get(40..)?.windows(3).position(marker)?
    };
    let bbox = [3, 11, 19, 27].map(|k| f64_at(data, base + k).unwrap_or(f64::NAN));
    let k = u32_at(data, base + 64)? as usize;
    if !bbox.iter().all(|v| v.is_finite()) || bbox[0] > bbox[2] || bbox[1] > bbox[3] || !(1..=1000).contains(&k) {
        return None;
    }
    let (mut fills, mut points, mut closed) = (Vec::with_capacity(k), 0, true);
    let mut budget = SEARCH_BUDGET;
    let mut at = base + 68;
    while fills.len() < k && at < data.len() {
        match profile_fill(data, at, &mut budget) {
            Some((contours, end, n)) => {
                closed &= contours.is_some();
                fills.push(contours.unwrap_or_default());
                points += n - 1;
                at = end;
            }
            None => at += 1,
        }
    }
    let fills = (fills.len() == k && closed).then_some(fills);
    Some(ProfileShape { bbox, fills, points })
}

/// §8.13: a fill at `p`: `u16 1`, n points (point 0 unused), `u16 1`, the arcs, `u16 1`, m
/// contour ends; coordinates finite and under 1e4, arcs between points 1 and n − 1 with an angle
/// between 0 and 2π. Its contours (`None` when one is not closed), its end and n.
pub(super) fn profile_fill(data: &[u8], p: usize, budget: &mut usize) -> Option<(Option<Fill>, usize, usize)> {
    let list = |at: usize| (u16_at(data, at)? == 1).then(|| u32_at(data, at + 2).map(|n| n as usize)).flatten();
    let n = list(p).filter(|n| (3..=20_000).contains(n))?;
    let points_at = p + 6;
    let arcs_head = points_at + 16 * n;
    let arcs = list(arcs_head).filter(|&a| a < n)?;
    let ends_head = arcs_head + 6 + 16 * arcs;
    let m = list(ends_head).filter(|m| (2..=n).contains(m))?;
    let end = ends_head + 6 + 4 * m;
    if end > data.len() {
        return None;
    }
    *budget = budget.checked_sub(n + arcs + m)?;
    let ends: Vec<usize> = (0..m).map(|k| u32_at(data, ends_head + 6 + 4 * k).unwrap() as usize).collect();
    if ends[0] != 0 || ends[m - 1] != n - 1 || ends.windows(2).any(|w| w[0] > w[1]) {
        return None;
    }
    let points: Vec<[f64; 2]> = (0..n).map(|k| [0, 8].map(|c| f64_at(data, points_at + 16 * k + c).unwrap())).collect();
    if points.iter().flatten().any(|v| !v.is_finite() || v.abs() >= 1e4) {
        return None;
    }
    let mut bows: HashMap<(usize, usize), f64> = HashMap::new();
    for a in 0..arcs {
        let at = arcs_head + 6 + 16 * a;
        let (from, to, angle) = (u32_at(data, at)? as usize, u32_at(data, at + 4)? as usize, f64_at(data, at + 8)?);
        let fits = |i: usize| (1..n).contains(&i);
        if !(fits(from) && fits(to) && angle.is_finite() && angle != 0.0 && angle.abs() < std::f64::consts::TAU) {
            return None;
        }
        bows.insert((from, to), angle);
    }
    let mut contours = Vec::with_capacity(m - 1);
    for k in 0..m - 1 {
        let numbers: Vec<usize> = (ends[k] + 1..=ends[k + 1]).collect();
        if numbers.len() < 2 || points[numbers[0]] != points[*numbers.last().unwrap()] {
            return Some((None, end, n));
        }
        let mut contour = Vec::with_capacity(numbers.len());
        for w in numbers.windows(2) {
            contour.push(points[w[0]]);
            let angle = bows.get(&(w[0], w[1])).copied().or_else(|| bows.get(&(w[1], w[0])).map(|a| -a));
            if let Some(angle) = angle {
                contour.extend(arc_points(points[w[0]], points[w[1]], angle));
            }
        }
        contours.push(contour);
    }
    Some((Some(contours), end, n))
}

/// §8.13: the points between `a` and `b` of a circular arc with central angle `angle` (positive:
/// counter-clockwise, the middle left of the chord), at least one segment per π/16.
pub(super) fn arc_points(a: [f64; 2], b: [f64; 2], angle: f64) -> Vec<[f64; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let chord = dx.hypot(dy);
    if chord < 1e-12 {
        return Vec::new();
    }
    let along = chord / 2.0 / (angle / 2.0).tan();
    let middle = [(a[0] + b[0]) / 2.0 - dy / chord * along, (a[1] + b[1]) / 2.0 + dx / chord * along];
    let radius = (a[0] - middle[0]).hypot(a[1] - middle[1]);
    let start = (a[1] - middle[1]).atan2(a[0] - middle[0]);
    let segments = (angle.abs() / (std::f64::consts::PI / 16.0)).ceil().max(1.0) as usize;
    (1..segments)
        .map(|i| {
            let t = start + angle * i as f64 / segments as f64;
            [middle[0] + radius * t.cos(), middle[1] + radius * t.sin()]
        })
        .collect()
}

/// §8.14: the fields of a stair.
#[derive(Debug, Clone)]
pub(super) struct StairFields {
    pub(super) id: String,
    /// n risers of r; the going g (for the properties); the height H.
    pub(super) risers: usize,
    pub(super) riser: f64,
    pub(super) going: f64,
    pub(super) height: f64,
    /// The origin of the scheme (world) and its matrix (rows of 3: m0, m1 the local x axis, m3,
    /// m4 the local y axis).
    pub(super) origin: [f64; 2],
    pub(super) bottom_offset: f64,
    pub(super) m: [f64; 9],
}

/// §8.14: the first ID string; the anchor a (≥ 29): u32 n (1 to 200) with the riser r (0.01 to 1)
/// and the going g (0.01 to 2) after it and H = n · r 21 bytes before it; the origin, the bottom
/// offset and the matrix after it, an orthonormal one (det ±1).
pub(super) fn stair_fields(data: &[u8]) -> Option<StairFields> {
    // the first ID string with a name (an empty one comes first in the samples; Q-I40)
    let id = id_strings(data).map(|(id, _)| id).find(|id| !id.is_empty()).unwrap_or_default();
    let a = (29..data.len().saturating_sub(129)).find(|&a| {
        let n = u32_at(data, a).unwrap();
        let (r, g, h) = (f64_at(data, a + 4).unwrap(), f64_at(data, a + 12).unwrap(), f64_at(data, a - 21).unwrap());
        (1..=200).contains(&n) && r > 0.01 && r < 1.0 && g > 0.01 && g < 2.0 && h > 0.0 && (n as f64 * r - h).abs() < 1e-6
    })?;
    let f = |at: usize| f64_at(data, at).unwrap();
    let m: [f64; 9] = std::array::from_fn(|k| f(a + 57 + 8 * k));
    let values = [f(a - 29), f(a + 25), f(a + 33), f(a + 41), f(a + 49)];
    let unit = |x: f64, y: f64| (x.hypot(y) - 1.0).abs() < 1e-6;
    let ok = values.iter().chain(&m).all(|v| v.is_finite())
        && unit(m[0], m[1])
        && unit(m[3], m[4])
        && (m[0] * m[3] + m[1] * m[4]).abs() < 1e-6
        && [m[2], m[5], m[6], m[7]].iter().all(|&v| v == 0.0)
        && m[8] == 1.0;
    ok.then(|| StairFields {
        id,
        risers: u32_at(data, a).unwrap() as usize,
        riser: f(a + 4),
        going: f(a + 12),
        height: f(a - 21),
        origin: [f(a + 33), f(a + 41)],
        bottom_offset: f(a + 49),
        m,
    })
}

/// §8.14: a stair's scheme in the plan (local): its riser lines and its treads without nosing
/// (L2), in walking order.
#[derive(Debug, Clone)]
pub(super) struct StairScheme {
    pub(super) risers: Vec<[f64; 4]>,
    pub(super) treads: Vec<Vec<Vec<[f64; 2]>>>,
}

/// §8.14: 9 bytes, nR riser lines of 318 bytes (`03 00 3D 00`, x1, y1, x2, y2), then the lists L1
/// (with nosing) and L2 (without), each a count and items (`02 01`, u32 len, `01 1F 00`, the
/// polygon at 9) of 6 + len bytes, as many in both.
pub(super) fn stair_scheme(data: &[u8]) -> Option<StairScheme> {
    let nr = u32_at(data, 9)? as usize;
    let mut at = 13usize;
    let mut risers = Vec::with_capacity(nr.min(1000));
    for _ in 0..nr {
        if data.get(at..at + 4)? != [3, 0, 0x3D, 0] || at + 318 > data.len() {
            return None;
        }
        risers.push(std::array::from_fn(|k| f64_at(data, at + 4 + 8 * k).unwrap()));
        at += 318;
    }
    let mut budget = 1usize << 24;
    let mut lists = Vec::with_capacity(2);
    for _ in 0..2 {
        let count = u32_at(data, at)? as usize;
        at += 4;
        let mut polygons = Vec::with_capacity(count.min(1000));
        for _ in 0..count {
            let len = u32_at(data, at + 2)? as usize;
            let end = at.checked_add(6 + len).filter(|&e| e <= data.len())?;
            if data.get(at..at + 2)? != [2, 1] || data.get(at + 6..at + 9)? != [1, 0x1F, 0] {
                return None;
            }
            polygons.push(polygon_at(data.get(at + 9..end)?, 0, &mut budget)?.contours);
            at = end;
        }
        lists.push(polygons);
    }
    let treads = lists.pop()?;
    (!treads.is_empty() && lists[0].len() == treads.len() && risers.iter().flatten().all(|v| v.is_finite())).then_some(StairScheme { risers, treads })
}

/// §8.15: the lines of a railing segment (absolute): its reference line (t 0), its lower line
/// (t 1) and its upper line (t 2, the lower one raised by h), from start to end.
#[derive(Debug, Clone, Copy)]
pub(super) struct SegmentLines {
    pub(super) lower: [[f64; 3]; 2],
    pub(super) upper: [[f64; 3]; 2],
}

/// §8.15: from 9, every `u32 t (0..64) · u32 2 · six f64` (finite, under 1e5, not all 0), 56 bytes
/// on after each; the first line of each t. Lines 0, 1 and 2 must be there, line 2 above line 1
/// by the same h > 0 at both ends. A missing line 1 or 2 is taken from its copy, line 3 or 5: in
/// `DEMO.pln` one sloped segment has no line 2 (open question Q-I39).
pub(super) fn segment_lines(data: &[u8]) -> Option<SegmentLines> {
    let mut first: [Option<[[f64; 3]; 2]>; 6] = [None; 6];
    let mut at = 9;
    while at + 56 <= data.len() {
        let t = u32_at(data, at).unwrap();
        let v: [f64; 6] = std::array::from_fn(|k| f64_at(data, at + 8 + 8 * k).unwrap());
        if t <= 64 && u32_at(data, at + 4) == Some(2) && v.iter().all(|x| x.is_finite() && x.abs() < 1e5) && v.iter().any(|&x| x != 0.0) {
            if let Some(slot) = first.get_mut(t as usize).filter(|s| s.is_none()) {
                *slot = Some([[v[0], v[1], v[2]], [v[3], v[4], v[5]]]);
            }
            at += 56;
        } else {
            at += 1;
        }
    }
    first[0]?;
    let (lower, upper) = (first[1].or(first[3])?, first[2].or(first[5])?);
    let same = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
    let (h0, h1) = (upper[0][2] - lower[0][2], upper[1][2] - lower[1][2]);
    (same(lower[0], upper[0]) && same(lower[1], upper[1]) && h0 > 0.0 && (h0 - h1).abs() < 1e-6).then_some(SegmentLines { lower, upper })
}

/// §8.15: the bounding box of a railing (xmin, ymin, xmax, ymax, zmin, zmax) at 5 (data[0] = 2)
/// or 9 (data[0] = 1).
pub(super) fn railing_box(data: &[u8]) -> Option<[f64; 6]> {
    let at = match data.first()? {
        2 => 5,
        1 => 9,
        _ => return None,
    };
    let b: [f64; 6] = std::array::from_fn(|k| f64_at(data, at + 8 * k).unwrap_or(f64::NAN));
    (b.iter().all(|v| v.is_finite()) && b[0] <= b[2] && b[1] <= b[3] && b[4] < b[5]).then_some(b)
}

/// A box along a line from `a` to `b` in plan: `half` to both sides, from `low` to `high` above
/// the line's own heights (at `a` and at `b`). False when the line has no length in plan.
pub(super) fn push_along(layer: &mut Layer, a: [f64; 3], b: [f64; 3], half: f64, (low, high): (f64, f64)) -> bool {
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    if length.is_nan() || length < 1e-9 {
        return false;
    }
    let n = [-(b[1] - a[1]) / length * half, (b[0] - a[0]) / length * half];
    let end = |p: [f64; 3]| vec![[p[0] + n[0], p[1] + n[1], p[2] + low], [p[0] - n[0], p[1] - n[1], p[2] + low], [p[0] - n[0], p[1] - n[1], p[2] + high], [p[0] + n[0], p[1] + n[1], p[2] + high]];
    push_hull(layer, &[end(a), end(b)])
}

/// §8.16.3: a morph's body: its vertices (local) and faces, each a list of loops of vertex
/// indices (the outer loop counter-clockwise seen from outside, then the holes); open when an
/// edge has only one face.
#[derive(Debug, Clone)]
pub(super) struct Body {
    pub(super) vertices: Vec<[f64; 3]>,
    pub(super) faces: Vec<Vec<Vec<usize>>>,
    pub(super) open: bool,
}

/// §8.16.3: the body at 156 (else at the first offset from 40 where the whole layout holds; at
/// most 64 tries).
pub(super) fn morph_body(data: &[u8]) -> Option<Body> {
    if let Some(body) = morph_body_at(data, 156) {
        return Some(body);
    }
    (40..data.len().saturating_sub(4))
        .filter(|&at| at != 156 && u32_at(data, at).is_some_and(|n| (1..=2_000_000).contains(&n) && at + 4 + 24 * n as usize <= data.len()))
        .take(64)
        .find_map(|at| morph_body_at(data, at))
}

/// §8.16.3: nV vertices, c0 skipped items of 8 bytes, nE edges (-, -, va, vb, f1, f2), nP edge
/// references (±(k + 1) for edge k, 0 between loops), nN normals and nF faces (-, -, -, -, -,
/// normal, first, last, -, -), each loop closing.
pub(super) fn morph_body_at(data: &[u8], at: usize) -> Option<Body> {
    let mut r = at;
    let mut count = |size: usize, max: usize| -> Option<(usize, usize)> {
        let n = u32_at(data, r)? as usize;
        if n > max {
            return None;
        }
        let start = r + 4;
        r = start.checked_add(n.checked_mul(size)?).filter(|&e| e <= data.len())?;
        Some((n, start))
    };
    let (nv, vertices_at) = count(24, 2_000_000)?;
    let (_, _) = count(8, 64 * nv + 1000)?;
    let (ne, edges_at) = count(24, 2_000_000)?;
    let (np, refs_at) = count(4, usize::MAX >> 8)?;
    let (nn, _) = count(24, usize::MAX >> 8)?;
    let (nf, faces_at) = count(40, 2_000_000)?;
    if nv == 0 || ne == 0 || nf == 0 {
        return None;
    }
    let vertices: Vec<[f64; 3]> = (0..nv).map(|k| [0, 8, 16].map(|c| f64_at(data, vertices_at + 24 * k + c).unwrap())).collect();
    if vertices.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let u = |at: usize| u32_at(data, at).unwrap();
    let mut open = false;
    let mut edges = Vec::with_capacity(ne);
    for k in 0..ne {
        let at = edges_at + 24 * k;
        let (a, b) = (u(at + 8) as usize, u(at + 12) as usize);
        if a >= nv || b >= nv {
            return None;
        }
        open |= u(at + 16) == u32::MAX || u(at + 20) == u32::MAX;
        edges.push((a, b));
    }
    // the faces' ranges of references are contiguous, from 0 to nP − 1 (§8.16.3): each reference
    // is visited once, nP steps for all faces
    let mut faces = Vec::with_capacity(nf.min(1 << 16));
    let mut next = 0usize;
    for f in 0..nf {
        let at = faces_at + 40 * f;
        let (normal, first, last) = (u(at + 20) as usize, u(at + 24) as usize, u(at + 28) as usize);
        if !(1..=nn).contains(&normal) || first != next || first > last || last >= np {
            return None;
        }
        next = last + 1;
        let mut loops = Vec::new();
        let mut directed: Vec<(usize, usize)> = Vec::new();
        for j in first..=last + 1 {
            let x = if j <= last { i32_at(data, refs_at + 4 * j).unwrap() } else { 0 };
            if x != 0 {
                let k = x.unsigned_abs() as usize - 1;
                let &(a, b) = edges.get(k)?;
                directed.push(if x > 0 { (a, b) } else { (b, a) });
                continue;
            }
            // a loop ends: it must close
            if directed.is_empty() {
                continue;
            }
            if (0..directed.len()).any(|i| directed[i].1 != directed[(i + 1) % directed.len()].0) {
                return None;
            }
            loops.push(directed.iter().map(|d| d.0).collect());
            directed.clear();
        }
        faces.push(loops);
    }
    if next != np {
        return None;
    }
    Some(Body { vertices, faces, open })
}

/// §8.16.3: a morph's name and placement: the first ID string followed (at q+5) by 12 finite
/// f64 under 1e6 that form [R | t] with R a rotation (orthonormal, det > 0).
pub(super) fn morph_fields(data: &[u8]) -> Option<(String, [f64; 12])> {
    id_strings(data).find_map(|(id, q)| {
        let m: Vec<f64> = (0..12).map(|k| f64_at(data, q + 5 + 8 * k)).collect::<Option<_>>()?;
        if !m.iter().all(|v| v.is_finite() && v.abs() < 1e6) {
            return None;
        }
        let r = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
        let orthonormal = (0..3).all(|i| (0..3).all(|j| ((0..3).map(|k| r[k][i] * r[k][j]).sum::<f64>() - f64::from(u8::from(i == j))).abs() < 1e-6));
        let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1]) - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
            + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
        (orthonormal && det > 0.0).then(|| (id, m.try_into().unwrap()))
    })
}

/// §8.16.3: a morph body placed by its matrix (and the level e of its story): each face
/// triangulated in its own plane (ear clipping, with holes), facing out. False when nothing could
/// be drawn.
pub(super) fn push_morph(layer: &mut Layer, body: &Body, m: &[f64; 12], e: f64) -> bool {
    let first = layer.indices.len();
    let world = |v: [f64; 3]| {
        [m[0] * v[0] + m[1] * v[1] + m[2] * v[2] + m[3], m[4] * v[0] + m[5] * v[1] + m[6] * v[2] + m[7], m[8] * v[0] + m[9] * v[1] + m[10] * v[2] + m[11] + e]
    };
    let points: Vec<[f64; 3]> = body.vertices.iter().map(|&v| world(v)).collect();
    for face in &body.faces {
        let Some(outer) = face.first().filter(|l| l.len() >= 3) else { continue };
        // Newell's normal of the outer loop: counter-clockwise seen from outside
        let mut n = [0.0f64; 3];
        for i in 0..outer.len() {
            let (a, b) = (points[outer[i]], points[outer[(i + 1) % outer.len()]]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        if n.iter().map(|v| v * v).sum::<f64>().sqrt() < 1e-15 {
            continue;
        }
        // project on the plane square to the largest component of the normal
        let axis = (0..3).max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs())).unwrap();
        let (u, v) = match axis {
            0 => (1, 2),
            1 => (2, 0),
            _ => (0, 1),
        };
        let loops: Vec<&Vec<usize>> = face.iter().filter(|l| l.len() >= 3).collect();
        let corners: Vec<usize> = loops.iter().flat_map(|l| l.iter().copied()).collect();
        let origin = points[corners[0]];
        let mut flat = Vec::with_capacity(2 * corners.len());
        let mut holes = Vec::new();
        for (k, l) in loops.iter().enumerate() {
            if k > 0 {
                holes.push(flat.len() / 2);
            }
            flat.extend(l.iter().flat_map(|&i| [points[i][u] - origin[u], points[i][v] - origin[v]]));
        }
        let Ok(triangles) = earcutr::earcut(&flat, &holes, 2) else { continue };
        for t in triangles.chunks_exact(3) {
            push_face(layer, &mut [points[corners[t[0]]], points[corners[t[1]]], points[corners[t[2]]]], n);
        }
    }
    layer.indices.len() > first
}

/// §8.13: a profile beam's point (px, py) at t along its axis: from P1 + s·N along P2 − P1, px
/// to the right of the axis (to the left when mirrored), py up from the axis heights z1, z2.
pub(super) struct ProfileBeam {
    pub(super) start: [f64; 3],
    pub(super) along: [f64; 3],
    pub(super) across: [f64; 2],
}

impl ProfileBeam {
    pub(super) fn new(f: &BeamFields, e: f64, mirrored: bool) -> Option<Self> {
        let [x1, y1, x2, y2] = f.line;
        let length = (x2 - x1).hypot(y2 - y1);
        if length.is_nan() || length < 1e-9 {
            return None;
        }
        let n = [-(y2 - y1) / length, (x2 - x1) / length];
        let across = if mirrored { n } else { [-n[0], -n[1]] };
        let start = [x1 + f.offset * n[0], y1 + f.offset * n[1], e + f.top.0];
        Some(Self { start, along: [x2 - x1, y2 - y1, f.top.1 - f.top.0], across })
    }

    pub(super) fn at(&self, p: [f64; 2], t: f64) -> [f64; 3] {
        [self.start[0] + t * self.along[0] + self.across[0] * p[0], self.start[1] + t * self.along[1] + self.across[1] * p[0], self.start[2] + t * self.along[2] + p[1]]
    }
}

/// Clean contours of a footprint or profile: no repeated points, at least 3 and an area, outer
/// counter-clockwise, holes clockwise. `None` when the outer contour does not hold.
pub(super) fn clean_contours(footprint: &[Vec<[f64; 2]>]) -> Option<Vec<Vec<[f64; 2]>>> {
    let mut contours: Vec<Vec<[f64; 2]>> = Vec::new();
    for (k, c) in footprint.iter().enumerate() {
        let mut clean: Vec<[f64; 2]> = Vec::with_capacity(c.len());
        for p in c {
            if !p.iter().all(|v| v.is_finite()) {
                return None;
            }
            if clean.last().is_none_or(|q| (q[0] - p[0]).abs() > 1e-9 || (q[1] - p[1]).abs() > 1e-9) {
                clean.push(*p);
            }
        }
        while clean.len() > 1 && (clean[0][0] - clean[clean.len() - 1][0]).abs() <= 1e-9 && (clean[0][1] - clean[clean.len() - 1][1]).abs() <= 1e-9 {
            clean.pop();
        }
        let a = area(&clean);
        if clean.len() < 3 || a.abs() < 1e-12 {
            if k == 0 {
                return None;
            }
            continue;
        }
        if (a > 0.0) != (k == 0) {
            clean.reverse();
        }
        contours.push(clean);
    }
    Some(contours)
}

/// A flat-shaded face of three or more corners in this order (a fan), facing where `out` points.
pub(super) fn push_face(layer: &mut Layer, corners: &mut [[f64; 3]], out: [f64; 3]) {
    let (u, v) = ([0, 1, 2].map(|k| corners[1][k] - corners[0][k]), [0, 1, 2].map(|k| corners[2][k] - corners[0][k]));
    let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length.is_nan() || length <= 1e-15 {
        return;
    }
    if n[0] * out[0] + n[1] * out[1] + n[2] * out[2] < 0.0 {
        corners.reverse();
        n = n.map(|v| -v);
    }
    let base = (layer.positions.len() / 3) as u32;
    for c in corners.iter() {
        layer.positions.extend(c.map(|v| v as f32));
        layer.normals.extend(n.map(|v| (v / length) as f32));
    }
    for i in 1..corners.len() as u32 - 1 {
        layer.indices.extend([base, base + i, base + i + 1]);
    }
}

/// §8.13: a profile beam: each fill (with its holes) as a prism along the axis, with end faces
/// square to the axis in plan and the section vertical. False when nothing could be drawn.
pub(super) fn push_profile_beam(layer: &mut Layer, beam: &ProfileBeam, fills: &[Fill]) -> bool {
    let first = layer.indices.len();
    let axis = beam.along;
    for fill in fills {
        let Some(contours) = clean_contours(fill) else { continue };
        let origin = contours[0][0];
        let mut flat = Vec::new();
        let mut holes = Vec::new();
        for (k, c) in contours.iter().enumerate() {
            if k > 0 {
                holes.push(flat.len() / 2);
            }
            flat.extend(c.iter().flat_map(|p| [p[0] - origin[0], p[1] - origin[1]]));
        }
        let Ok(triangles) = earcutr::earcut(&flat, &holes, 2) else { continue };
        let points: Vec<[f64; 2]> = contours.iter().flatten().copied().collect();
        let back = axis.map(|v| -v);
        for t in triangles.chunks_exact(3) {
            push_face(layer, &mut [0, 1, 2].map(|k| beam.at(points[t[k]], 0.0)), back);
            push_face(layer, &mut [0, 1, 2].map(|k| beam.at(points[t[k]], 1.0)), axis);
        }
        for c in &contours {
            for i in 0..c.len() {
                let (p, q) = (c[i], c[(i + 1) % c.len()]);
                // outwards in the profile: right of the edge (outer counter-clockwise, holes clockwise)
                let (ox, oy) = (q[1] - p[1], -(q[0] - p[0]));
                let out = [beam.across[0] * ox, beam.across[1] * ox, oy];
                push_face(layer, &mut [beam.at(p, 0.0), beam.at(q, 0.0), beam.at(q, 1.0), beam.at(p, 1.0)], out);
            }
        }
    }
    layer.indices.len() > first
}

/// A profile for the properties: "profile, 512 × 317 mm" (its bounding box), and how it is drawn.
pub(super) fn profile_text(shape: &ProfileShape) -> String {
    let [x0, y0, x1, y1] = shape.bbox;
    let block = if shape.fills.is_none() { ", drawn as its bounding box" } else { "" };
    format!("profile, {:.0} × {:.0} mm{block}", (x1 - x0) * 1000.0, (y1 - y0) * 1000.0)
}

/// A section for the properties: "200 × 350 mm", "⌀ 200 mm" or "⌀ 200 × 300 mm".
pub(super) fn section_text(section: Section) -> String {
    let mm = |v: f64| format!("{:.0}", v * 1000.0);
    match section {
        Section::Rect(b, d) => format!("{} × {} mm", mm(b), mm(d)),
        Section::Round(b, d) if mm(b) == mm(d) => format!("⌀ {} mm", mm(b)),
        Section::Round(b, d) => format!("⌀ {} × {} mm", mm(b), mm(d)),
        _ => String::new(),
    }
}
