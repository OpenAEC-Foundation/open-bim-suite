//! Meshes as terrain, and library objects: where one stands, its size and parameters, and the
//! simplified furniture drawn for it.

use super::*;

/// §8.11 (v0.8): the ID string that ends at q: the smallest n (0 to 255) with `01 00` and a u32
/// n before n UTF-16LE units, any characters. The text and the offset of its length field.
pub(super) fn id_ending_at(data: &[u8], q: usize) -> Option<(String, usize)> {
    (0..=255usize).find_map(|n| {
        let i = q.checked_sub(4 + 2 * n)?;
        if i < 2 || data.get(i - 2..i)? != [1, 0] || u32_at(data, i)? != n as u32 {
            return None;
        }
        let units: Vec<u16> = data.get(i + 4..q)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some((String::from_utf16_lossy(&units), i))
    })
}

/// §8.11: a mesh's triangulation cache: its vertices (x, y, z above the reference plane) and the
/// triangles that read, counter-clockwise from above, and how many did not.
#[derive(Debug, Clone)]
pub(super) struct MeshCache {
    pub(super) vertices: Vec<[f64; 3]>,
    pub(super) triangles: Vec<[usize; 3]>,
    pub(super) bad_triangles: usize,
}

/// §8.11: 5 bytes, nV vertices (3 f64), nT triangles (status, e0, e1, e2), nE edges (kind, -, -,
/// -, va, vb, -), ending exactly at the end of the data. A triangle (status 0) runs along its
/// edges: edge |e| − 1 from va to vb (e > 0) or back (e < 0), not of kind 1, each ending where
/// the next starts; its corners are where they start.
pub(super) fn mesh_cache(data: &[u8]) -> Option<MeshCache> {
    let count = |at: usize| u32_at(data, at).map(|n| n as usize).filter(|&n| n <= 1_000_000);
    let vertices_at = 9;
    let nv = count(5)?;
    let nt_at = vertices_at + nv * 24;
    let nt = count(nt_at)?;
    let ne_at = nt_at + 4 + nt * 16;
    let ne = count(ne_at)?;
    if ne_at + 4 + ne * 28 != data.len() {
        return None;
    }
    let vertices: Vec<[f64; 3]> = (0..nv).map(|k| [0, 8, 16].map(|c| f64_at(data, vertices_at + 24 * k + c).unwrap())).collect();
    if vertices.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let i32_of = |at: usize| i32_at(data, at).unwrap();
    // the directed edge e: from, to
    let edge = |e: i32| -> Option<(usize, usize)> {
        let k = (e.unsigned_abs() as usize).checked_sub(1).filter(|&k| k < ne)?;
        let at = ne_at + 4 + 28 * k;
        let (kind, a, b) = (i32_of(at), i32_of(at + 12), i32_of(at + 16));
        let ok = |v: i32| usize::try_from(v).ok().filter(|&v| v < nv);
        let (a, b) = (ok(a)?, ok(b)?);
        (kind != 1).then_some(if e > 0 { (a, b) } else { (b, a) })
    };
    let (mut triangles, mut bad_triangles) = (Vec::new(), 0);
    for t in 0..nt {
        let at = nt_at + 4 + 16 * t;
        if u32_at(data, at) != Some(0) {
            continue; // a free cell
        }
        let edges: Option<Vec<(usize, usize)>> = (1..4).map(|j| edge(i32_of(at + 4 * j))).collect();
        match edges {
            Some(d) if d[0].1 == d[1].0 && d[1].1 == d[2].0 && d[2].1 == d[0].0 => triangles.push([d[0].0, d[1].0, d[2].0]),
            _ => bad_triangles += 1,
        }
    }
    Some(MeshCache { vertices, triangles, bad_triangles })
}

/// §8.11, without a cache: after the polygon, the vertex number of each polygon point and, at the
/// end, the heights of the vertices (above the reference plane). The height of each polygon point
/// (1-based; 0 when it has none). `None` when the layout does not hold.
pub(super) fn mesh_outline_heights(data: &[u8], end: usize, coords: usize) -> Option<Vec<f64>> {
    struct Reader<'a> {
        data: &'a [u8],
        at: usize,
    }
    impl Reader<'_> {
        /// The offset of the next `n` bytes, when they are there.
        fn take(&mut self, n: usize) -> Option<usize> {
            let start = self.at;
            self.at = self.at.checked_add(n).filter(|&e| e <= self.data.len())?;
            Some(start)
        }
        /// A count of at most 100 000.
        fn count(&mut self) -> Option<usize> {
            let at = self.take(4)?;
            u32_at(self.data, at).map(|n| n as usize).filter(|&n| n <= 100_000)
        }
        /// `u16 1` and a count.
        fn list(&mut self) -> Option<usize> {
            let one = self.take(2)?;
            if u16_at(self.data, one)? != 1 {
                return None;
            }
            self.count()
        }
    }
    let mut r = Reader { data, at: end };
    let m = r.list()?;
    if m != coords + 1 {
        return None;
    }
    let ids_at = r.take(4 * m)?;
    let ids: Vec<u32> = (0..m).map(|k| u32_at(data, ids_at + 4 * k).unwrap()).collect();
    for _ in 0..2 {
        let n = r.list()?;
        r.take(4 * n)?;
    }
    if r.list()? != 1 {
        return None;
    }
    let zeros = r.take(16)?;
    if data[zeros..zeros + 16].iter().any(|&b| b != 0) {
        return None;
    }
    r.take(16)?;
    for _ in 0..r.count()? {
        let one = r.take(30)?;
        if u16_at(data, one)? != 1 {
            return None;
        }
    }
    let n = r.list()?;
    r.take(4 * n)?;
    r.take(10)?;
    let mut z: HashMap<u32, f64> = HashMap::new();
    for _ in 0..r.count()? {
        let item = r.take(12)?;
        z.insert(u32_at(data, item)?, f64_at(data, item + 4).filter(|v| v.is_finite())?);
    }
    Some(ids.iter().map(|id| z.get(id).copied().unwrap_or(0.0)).collect())
}

/// A surface of terrain: points (x, y, absolute height of the top) and its triangles.
pub(super) struct Surface {
    pub(super) points: Vec<[f64; 3]>,
    pub(super) triangles: Vec<[usize; 3]>,
}

/// §8.11: a mesh as a closed body: its triangles at their heights (facing up), the same at the
/// flat `bottom` (facing down) and a side face along every outer edge (an edge of one triangle
/// only). Only the top when `top_only`. The number of outer edges, or `None` when nothing could be
/// drawn.
pub(super) fn push_terrain(layer: &mut Layer, surface: &Surface, bottom: f64, top_only: bool) -> Option<usize> {
    let p = &surface.points;
    // counter-clockwise from above; flat ones left out
    let triangles: Vec<[usize; 3]> = surface
        .triangles
        .iter()
        .filter(|t| t.iter().all(|&i| i < p.len()))
        .filter_map(|&[a, b, c]| {
            let cross = (p[b][0] - p[a][0]) * (p[c][1] - p[a][1]) - (p[b][1] - p[a][1]) * (p[c][0] - p[a][0]);
            (cross.abs() > 1e-12).then_some(if cross > 0.0 { [a, b, c] } else { [a, c, b] })
        })
        .collect();
    if triangles.is_empty() {
        return None;
    }
    let face = |layer: &mut Layer, corners: &[[f64; 3]]| {
        let (u, v) = ([0, 1, 2].map(|k| corners[1][k] - corners[0][k]), [0, 1, 2].map(|k| corners[2][k] - corners[0][k]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if length.is_nan() || length <= 1e-15 {
            return;
        }
        let base = (layer.positions.len() / 3) as u32;
        for c in corners {
            layer.positions.extend(c.map(|v| v as f32));
            layer.normals.extend(n.map(|v| (v / length) as f32));
        }
        for i in 1..corners.len() as u32 - 1 {
            layer.indices.extend([base, base + i, base + i + 1]);
        }
    };
    let low = |i: usize| [p[i][0], p[i][1], bottom];
    for &[a, b, c] in &triangles {
        face(layer, &[p[a], p[b], p[c]]);
        if !top_only {
            face(layer, &[low(a), low(c), low(b)]);
        }
    }
    let mut uses: HashMap<(usize, usize), usize> = HashMap::new();
    for t in &triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut outer = 0;
    for t in &triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if uses[&(a.min(b), a.max(b))] == 1 {
                outer += 1;
                if !top_only {
                    face(layer, &[low(a), low(b), p[b], p[a]]);
                }
            }
        }
    }
    Some(outer)
}

/// §8.10: the fields of a placed library object.
#[derive(Debug, Clone, Copy)]
pub(super) struct ObjectFields {
    /// x, y: its anchor point; rotation (rad); z: its bottom above its story; A and B.
    pub(super) at: [f64; 2],
    pub(super) rotation: f64,
    pub(super) z: f64,
    pub(super) size: [f64; 2],
}

/// Why a library object is not drawn (§8.10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ObjectSkip {
    /// No single place for its fields.
    Ambiguous,
    /// ZZYZX is 0: a 2D object.
    Flat,
    Unreadable,
}

/// §8.10: x, y, rotation, z, A and B at p, all finite.
pub(super) fn object_fields_at(data: &[u8], p: usize) -> Option<ObjectFields> {
    let f: Vec<f64> = (0..6).map(|k| f64_at(data, p + 8 * k)).collect::<Option<_>>()?;
    f.iter().all(|v| v.is_finite()).then_some(ObjectFields { at: [f[0], f[1]], rotation: f[2], z: f[3], size: [f[4], f[5]] })
}

/// §8.10: where the fields of an object are. With an outline cache, where its (x, y) (cache @75)
/// is in the object's data; otherwise (or when it is not there) the only place behind the marks
/// `01 00 00 00 00 00 01 00` (17 bytes before) with 0 < A, B < 1000 and |rotation| < 7.
pub(super) fn object_fields(data: &[u8], outline: Option<&[u8; 16]>) -> Result<ObjectFields, ObjectSkip> {
    if let Some(xy) = outline {
        if let Some(f) = data.windows(16).position(|w| w == xy).and_then(|p| object_fields_at(data, p)) {
            return Ok(f);
        }
    }
    const MARKS: [u8; 8] = [1, 0, 0, 0, 0, 0, 1, 0];
    let mut found = (17..data.len().saturating_sub(47)).filter(|&p| data[p - 17..p - 9] == MARKS).filter_map(|p| object_fields_at(data, p)).filter(|f| {
        f.size.iter().all(|v| *v > 0.0 && *v < 1000.0) && f.rotation.abs() < 7.0
    });
    match (found.next(), found.next()) {
        (Some(f), None) => Ok(f),
        _ => Err(ObjectSkip::Ambiguous),
    }
}

/// §8.10: the 2D outline cache: xmin, xmax, ymin, ymax at 9 (data of 91 bytes or more).
pub(super) fn object_outline(data: &[u8]) -> Option<[f64; 4]> {
    if data.len() < 91 {
        return None;
    }
    let v = [9, 17, 25, 33].map(|at| f64_at(data, at).unwrap_or(f64::NAN));
    (v.iter().all(|x| x.is_finite()) && v[0] <= v[1] && v[2] <= v[3]).then_some(v)
}

/// §8.10: keep only the fields used for display. Parameter names are case insensitive.
pub(super) type ObjectParameters = HashMap<&'static str, f64>;

pub(super) fn object_parameters(data: &[u8]) -> ObjectParameters {
    const KEYS: &[&str] = &[
        "zzyzx", "gs_seat_height", "cushthk", "gs_bed_height", "frh", "leg_h", "legwidth",
        "tablew", "tabled", "tableh", "gs_top_thk", "gs_leg", "chairw", "chaird", "chairh",
        "numchairsx", "numchairsy", "chairtabledist", "tbo", "tboy",
    ];
    let mut result = ObjectParameters::new();
    for n in 40..data.len().saturating_sub(31) {
        let field = &data[n..n + 32];
        if !field[0].is_ascii_alphabetic() || field[31] != 0 {
            continue;
        }
        let len = field.iter().position(|&b| b == 0).unwrap();
        if field[len..].iter().any(|&b| b != 0) {
            continue;
        }
        let Some(&key) = KEYS.iter().find(|k| field[..len].eq_ignore_ascii_case(k.as_bytes())) else { continue };
        let v = match key {
            "numchairsx" | "numchairsy" => u32_at(data, n - 8).unwrap() as f64,
            _ => f64_at(data, n - 8).unwrap(),
        };
        if v.is_finite() {
            result.entry(key).or_insert(v);
        }
    }
    result
}

/// §8.10 (v0.7): the name of a library part, as Archicad shows it. The library reference holds
/// UTF-16 strings as in §8.2: the file name (ending in `.gsm`), then the same name without
/// `.gsm`, then the library's name. The second; without it, the first without `.gsm`.
pub(super) fn library_name(data: &[u8]) -> Option<String> {
    let mut names = id_strings(data).map(|(name, _)| name).filter(|name| !name.is_empty());
    let file = names.find(|name| name.to_ascii_lowercase().ends_with(".gsm"))?;
    Some(names.next().unwrap_or_else(|| file[..file.len() - 4].to_string()))
}

/// §8.10: the footprint of an object box. With an outline cache: A × B turned, around the middle
/// of the cache, when that fits the cache within 1 mm, else the cache itself; without: A × B
/// turned around (x, y). Also says which.
pub(super) fn object_footprint(f: &ObjectFields, outline: Option<[f64; 4]>) -> (Vec<[f64; 2]>, ObjectShape) {
    let (s, c) = f.rotation.sin_cos();
    let [a, b] = f.size;
    let turned = |m: [f64; 2]| {
        [(-a, -b), (a, -b), (a, b), (-a, b)].iter().map(|&(lx, ly)| [m[0] + lx / 2.0 * c - ly / 2.0 * s, m[1] + lx / 2.0 * s + ly / 2.0 * c]).collect()
    };
    match outline {
        Some([x0, x1, y0, y1]) => {
            let fits = (a * c.abs() + b * s.abs() - (x1 - x0)).abs() <= 1e-3 && (a * s.abs() + b * c.abs() - (y1 - y0)).abs() <= 1e-3;
            if fits {
                (turned([(x0 + x1) / 2.0, (y0 + y1) / 2.0]), ObjectShape::Turned)
            } else {
                (vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], ObjectShape::Outline)
            }
        }
        None => (turned(f.at), ObjectShape::Centred),
    }
}

/// A bounded display approximation for known parameter sets. Local coordinates
/// follow the rotated footprint, so each piece stays part of the same selectable object.
pub(super) fn furniture(name: &str, p: &ObjectParameters, outline: &Prism) -> Option<Vec<Prism>> {
    let v = &outline.contours[0];
    let length = |i: usize| (v[i][0] - v[0][0]).hypot(v[i][1] - v[0][1]);
    let (a, b, h) = (length(1), length(3), outline.z.1 - outline.z.0);
    if ![a, b, h].iter().all(|x| (0.1..=15.0).contains(x)) {
        return None;
    }
    let at = |x: f64, y: f64| [0, 1].map(|i| v[0][i] + (v[1][i] - v[0][i]) * x / a + (v[3][i] - v[0][i]) * y / b);
    let mut parts = Vec::new();
    let mut piece = |x: f64, y: f64, w: f64, d: f64, low: f64, high: f64| {
        if !(x >= -0.001
            && y >= -0.001
            && x + w <= a + 0.001
            && y + d <= b + 0.001
            && low >= 0.0
            && high <= h + 0.001
            && w > 0.001
            && d > 0.001
            && high - low > 0.001)
        {
            return None;
        }
        parts.push(Prism { contours: vec![vec![at(x, y), at(x + w, y), at(x + w, y + d), at(x, y + d)]], z: (outline.z.0 + low, outline.z.0 + high) });
        Some(())
    };
    let get = |key: &str| p.get(key).copied().filter(|v| (0.001..=15.0).contains(v));
    let name = name.to_ascii_lowercase();
    if name.starts_with("dining table rectangle ") {
        let (w, d, t) = (get("tablew")?, get("tabled")?, get("tableh")?);
        let (top, leg) = (get("gs_top_thk")?, get("gs_leg")?);
        let (x, y) = ((a - w) / 2.0, (b - d) / 2.0);
        let (dx, dy) = (get("tbo")?, get("tboy")?);
        piece(x, y, w, d, t - top, t)?;
        for i in [x + dx, x + w - dx - leg] {
            for j in [y + dy, y + d - dy - leg] {
                piece(i, j, leg, leg, 0.0, t - top)?;
            }
        }
        let (cw, cd, ch, seat) = (get("chairw")?, get("chaird")?, get("chairh")?, get("gs_seat_height")?);
        // Chairs can be tucked under the tabletop. An axis without clearance
        // has no end chairs, even when a default chair count is stored.
        let gap = *p.get("chairtabledist")?;
        if gap <= -cd || (gap < 0.0 && seat >= t - top) {
            return None;
        }
        // Only symmetric layouts for which the chairs explain the overall size.
        for (swap, count, margin, span) in [(false, "numchairsx", y, w), (true, "numchairsy", x, d)] {
            let count = if margin.abs() < 0.001 { 0.0 } else { *p.get(count)? };
            if count > 6.0 || (margin - if count == 0.0 { 0.0 } else { cd + gap }).abs() > 0.001 || count * cw > span + 0.001 {
                return None;
            }
            for n in 0..count as usize {
                let u = (if swap { y } else { x }) + (n as f64 + 0.5) * span / count - cw / 2.0;
                for far in [false, true] {
                    let v = if far { (if swap { a } else { b }) - cd } else { 0.0 };
                    let mut chair = |i, j, w, d, lo, hi| if swap { piece(j, i, d, w, lo, hi) } else { piece(i, j, w, d, lo, hi) };
                    chair(u, v, cw, cd, seat - leg, seat)?;
                    chair(u, if far { v + cd - leg } else { v }, cw, leg, seat, ch)?;
                    for i in [u, u + cw - leg] {
                        for j in [v, v + cd - leg] {
                            chair(i, j, leg, leg, 0.0, seat - leg)?;
                        }
                    }
                }
            }
        }
    } else if name.starts_with("bed ") {
        let (leg, width, frame, bed) = (get("leg_h")?, get("legwidth")?, get("frh")?, get("gs_bed_height")?);
        for x in [0.0, a - width] {
            for y in [0.0, b - width] {
                piece(x, y, width, width, 0.0, leg)?;
            }
        }
        piece(0.0, 0.0, a, b, leg, frame)?;
        piece(0.0, 0.0, a, b - width, frame, bed)?;
        piece(0.0, b - width, a, width, frame, h)?;
    } else if name.starts_with("armchair ") {
        let (seat, c) = (get("gs_seat_height")?, get("cushthk")?);
        piece(0.0, 0.0, a, b, 0.0, seat - c)?;
        piece(c, 0.0, a - 2.0 * c, b - c, seat - c, seat)?;
        piece(0.0, b - c, a, c, seat - c, h)?;
        for x in [0.0, a - c] {
            piece(x, 0.0, c, b - c, seat - c, (seat + h) / 2.0)?;
        }
    } else {
        return None;
    }
    Some(parts)
}

/// How the footprint of an object box was found (§8.10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ObjectShape {
    /// A × B turned, fitting the outline cache.
    Turned,
    /// The outline cache (larger than A × B).
    Outline,
    /// A × B turned around (x, y), without a cache.
    Centred,
}

/// A slab as drawn, for the tests: its identity, ranges and area (outer edge minus holes).
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct SlabOut {
    pub(super) guid: String,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    pub(super) z: (f64, f64),
    pub(super) area: f64,
}

/// A roof plane as drawn, for the tests: x, y and z (lowest underside, highest top) ranges.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct RoofOut {
    pub(super) name: String,
    pub(super) pitch: f64,
    pub(super) thickness: f64,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    pub(super) z: (f64, f64),
}

/// What keeps a column or beam from being drawn (§8.7).
pub(super) enum NoSection {
    Profile,
    Missing,
}

/// §8.7: element → segment → section, the first target each time.
pub(super) fn section_of(records: &Records, segment: Option<Guid>) -> Result<Section, NoSection> {
    let section = segment
        .and_then(|s| records.segments.get(&s).copied().flatten())
        .and_then(|s| records.sections.get(&s).copied())
        .ok_or(NoSection::Missing)?;
    match section {
        // §8.13: a profile whose header reads; else skipped as before
        Section::Profile(Some(p)) if records.profiles.get(&p).is_some_and(Option::is_some) => Ok(section),
        Section::Profile(_) => Err(NoSection::Profile),
        Section::Unreadable => Err(NoSection::Missing),
        s => Ok(s),
    }
}
