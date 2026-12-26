//! The fields of the building elements: the polygon of an element, and what a wall, a column, a
//! beam and a roof say of themselves.

use super::*;

/// §7: the polygon of an element: contour 0 the outer edge, the rest holes (closing point
/// dropped), and the absolute bottom and top it caches, if any.
pub(super) struct Polygon {
    /// Where it starts and ends in the data (§8.8, §8.11 read fields before and after it).
    pub(super) at: usize,
    pub(super) end: usize,
    pub(super) contours: Vec<Vec<[f64; 2]>>,
    /// The number of each point in the polygon (1-based, as in the file), per contour.
    pub(super) indices: Vec<Vec<usize>>,
    pub(super) coords: usize,
    pub(super) z: Option<(f64, f64)>,
}

/// §7, §8.16.1 (v0.9): the first polygon in the data: a bounding box, the counts, the points (point
/// 0 unused), then, with arcs, the arcs (an empty item first), and the contour ends. Without arcs
/// valid when the points span exactly the box; with arcs, when they lie in it (an arc may bulge
/// past the points). Arcs are drawn as segments (counter-clockwise for a positive angle).
pub(super) fn find_polygon(data: &[u8]) -> Option<Polygon> {
    if data.len() > MAX_ELEMENT_DATA {
        return None;
    }
    // values read for candidates past the cheap checks: a bound on the work for any data
    let mut budget = 1usize << 24;
    for i in 0..data.len().saturating_sub(43) {
        if let Some(polygon) = polygon_at(data, i, &mut budget) {
            return Some(polygon);
        }
        if budget == 0 {
            return None;
        }
    }
    None
}

/// §7, §8.16.1: the polygon at offset i, when there is a valid one (`budget`: values left to read
/// for the expensive checks; 0 when spent).
pub(super) fn polygon_at(data: &[u8], i: usize, budget: &mut usize) -> Option<Polygon> {
    let n = u32_at(data, i + 32).map(|n| n as usize).filter(|n| (2..=20_000).contains(n))?;
    let arcs = u32_at(data, i + 36).map(|n| n as usize).filter(|&a| a <= n)?;
    let subs = u32_at(data, i + 40).map(|n| n as usize).filter(|&s| (1..=n).contains(&s))?;
    let bbox = [0, 8, 16, 24].map(|k| f64_at(data, i + k).unwrap_or(f64::NAN));
    if !bbox.iter().all(|v| v.is_finite()) || bbox[0] > bbox[2] || bbox[1] > bbox[3] {
        return None;
    }
    let points_at = i + 44;
    let arcs_at = points_at + (n + 1) * 16;
    let ends_at = if arcs > 0 { arcs_at + 16 * (arcs + 1) } else { arcs_at };
    let end = ends_at + (subs + 1) * 4;
    if end > data.len() {
        return None;
    }
    // the first and last contour end before the rest: most offsets fail here
    let end_at = |k: usize| u32_at(data, ends_at + 4 * k).unwrap() as usize;
    if end_at(0) != 0 || end_at(subs) != n {
        return None;
    }
    let Some(left) = budget.checked_sub(subs + 2 * n) else {
        *budget = 0;
        return None;
    };
    *budget = left;
    let ends: Vec<usize> = (0..=subs).map(end_at).collect();
    if ends.windows(2).any(|w| w[0] > w[1]) || (arcs > 0 && data[arcs_at..arcs_at + 16].iter().any(|&b| b != 0)) {
        return None;
    }
    let points: Vec<[f64; 2]> = (0..=n).map(|k| [0, 8].map(|c| f64_at(data, points_at + 16 * k + c).unwrap())).collect();
    let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &points[1..] {
        for c in 0..2 {
            min[c] = min[c].min(p[c]);
            max[c] = max[c].max(p[c]);
        }
    }
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let fits = if arcs == 0 {
        close(min[0], bbox[0]) && close(min[1], bbox[1]) && close(max[0], bbox[2]) && close(max[1], bbox[3])
    } else {
        min[0] >= bbox[0] - 1e-9 && min[1] >= bbox[1] - 1e-9 && max[0] <= bbox[2] + 1e-9 && max[1] <= bbox[3] + 1e-9
    };
    if !fits {
        return None;
    }
    // §8.16.1: the arcs, from point `begin` to point `end`
    let mut bows: HashMap<(usize, usize), f64> = HashMap::new();
    let mut arcs_fit = true;
    for k in 1..=arcs {
        let at = arcs_at + 16 * k;
        let (from, to, angle) = (u32_at(data, at).unwrap() as usize, u32_at(data, at + 4).unwrap() as usize, f64_at(data, at + 8).unwrap());
        let fits = |p: usize| (1..=n).contains(&p);
        arcs_fit &= fits(from) && fits(to) && angle.is_finite() && angle != 0.0 && angle.abs() < std::f64::consts::TAU;
        bows.insert((from, to), angle);
    }
    if !arcs_fit {
        return None;
    }
    // contour k: points ends[k]+1 ..= ends[k+1]; the last repeats the first. The points an arc
    // adds carry the number of the point it starts at.
    let mut indices = Vec::with_capacity(subs);
    let contours = (0..subs)
        .map(|k| {
            let mut numbers: Vec<usize> = (ends[k] + 1..=ends[k + 1]).collect();
            if numbers.len() > 1 && points[numbers[0]] != points[*numbers.last().unwrap()] {
                numbers.push(numbers[0]);
            }
            let (mut c, mut at) = (Vec::with_capacity(numbers.len()), Vec::with_capacity(numbers.len()));
            for w in numbers.windows(2) {
                c.push(points[w[0]]);
                at.push(w[0]);
                let angle = bows.get(&(w[0], w[1])).copied().or_else(|| bows.get(&(w[1], w[0])).map(|a| -a));
                for p in angle.map(|a| arc_points(points[w[0]], points[w[1]], a)).unwrap_or_default() {
                    c.push(p);
                    at.push(w[0]);
                }
            }
            if numbers.len() == 1 {
                c.push(points[numbers[0]]);
                at.push(numbers[0]);
            }
            indices.push(at);
            c
        })
        .collect();
    Some(Polygon { at: i, end, contours, indices, coords: n, z: z_cache(data, i, end) })
}

/// §7: the z cache: after the polygon, the last place the 32 bounding-box bytes occur again is
/// followed by the absolute bottom and top (none when both are 0).
pub(super) fn z_cache(data: &[u8], polygon: usize, end: usize) -> Option<(f64, f64)> {
    let key = &data[polygon..polygon + 32];
    let at = (end..=data.len().checked_sub(32)?).rev().find(|&j| &data[j..j + 32] == key)?;
    let (bottom, top) = (f64_at(data, at + 32)?, f64_at(data, at + 40)?);
    (bottom.is_finite() && top.is_finite() && (bottom != 0.0 || top != 0.0)).then_some((bottom, top))
}

/// §8.2: the fields of a wall, after its ID string.
pub(super) struct WallFields {
    pub(super) id: String,
    /// The reference line: x1, y1, x2, y2.
    pub(super) line: [f64; 4],
    /// s[0]: which side of the reference line the wall lies on.
    pub(super) side: i32,
    /// Thickness at the start and at the end.
    pub(super) thickness: [f64; 2],
    /// Offset of the reference line.
    pub(super) offset: f64,
    /// A: top offset to the linked story.
    pub(super) top_offset: f64,
    /// B: height (when the top is not linked).
    pub(super) height: f64,
    /// C: bottom offset to the own story.
    pub(super) bottom_offset: f64,
}

/// §8.2: the candidates for the ID string of an element, low to high: an i ≥ 40 with `01 00`
/// before it, a u32 length n ≤ 64 at i and n printable ASCII characters in UTF-16LE after it.
/// Gives the ID and its end q; the fields after q decide which candidate counts.
pub(super) fn id_strings(data: &[u8]) -> impl Iterator<Item = (String, usize)> + '_ {
    (40..data.len()).filter_map(move |i| {
        if data[i - 2..i] != [1, 0] {
            return None;
        }
        let n = u32_at(data, i).map(|n| n as usize).filter(|&n| n <= 64)?;
        let text = bytes_at(data, i + 4, 2 * n)?;
        if !text.chunks_exact(2).all(|c| (0x20..=0x7E).contains(&c[0]) && c[1] == 0) {
            return None;
        }
        Some((text.chunks_exact(2).map(|c| c[0] as char).collect(), i + 4 + 2 * n))
    })
}

/// §8.2: the first ID string followed by six small non-zero i32 at q+32.
pub(super) fn wall_fields(data: &[u8]) -> Option<WallFields> {
    id_strings(data).find_map(|(id, q)| {
        // every field must be in the data
        if q + 169 > data.len() {
            return None;
        }
        let s: Vec<i32> = (0..6).map(|k| i32_at(data, q + 32 + 4 * k).unwrap()).collect();
        if !s.iter().all(|&v| v != 0 && (-8..=8).contains(&v)) {
            return None;
        }
        let f = |at: usize| f64_at(data, q + at).unwrap();
        Some(WallFields {
            id,
            line: [f(0), f(8), f(16), f(24)],
            side: s[0],
            thickness: [f(77), f(85)],
            offset: f(93),
            top_offset: f(145),
            height: f(153),
            bottom_offset: f(161),
        })
    })
}

/// Comparisons allowed for the searches of §8.5 and §8.6 in one record: a bound on the work
/// for any data.
pub(super) const SEARCH_BUDGET: usize = 1 << 24;

/// The first offset o in `range` where `a` and, 24 bytes on, `b` are found: the axis of a column
/// or beam before its ID string. `None` when the budget runs out.
pub(super) fn find_axis(data: &[u8], range: std::ops::RangeInclusive<usize>, a: &[u8], b: &[u8], budget: &mut usize) -> Option<Option<usize>> {
    for o in range {
        *budget = budget.checked_sub(1)?;
        if &data[o..o + 16] == a && &data[o + 24..o + 40] == b {
            return Some(Some(o));
        }
    }
    Some(None)
}

/// §8.5: the fields of a column.
#[derive(Debug, Clone)]
pub(super) struct ColumnFields {
    pub(super) from_anchor: bool,
    pub(super) incline: Option<[f64; 3]>,
    pub(super) id: String,
    /// A: top offset to the linked story; H: height (top not linked); C: bottom offset.
    pub(super) top_offset: f64,
    pub(super) height: f64,
    pub(super) bottom_offset: f64,
    /// The anchor point and the middle of the cross-section.
    pub(super) anchor: [f64; 2],
    pub(super) center: [f64; 2],
    /// Rotation of the cross-section (rad, counter-clockwise).
    pub(super) rotation: f64,
}

/// §8.5: the first ID string followed by u32 k ≤ 16 and six finite f64 (A, H, C, -, x, y), with
/// the axis (x, y, z1, x, y, z2) earlier in the data; the middle of the section follows the axis.
pub(super) fn column_fields(data: &[u8]) -> Option<ColumnFields> {
    let mut budget = SEARCH_BUDGET;
    id_strings(data)
        .find_map(|(id, q)| {
            // Two consecutive 16-bit fields. The second can be set even with a valid axis.
            if u16_at(data, q)? > 16 || u16_at(data, q + 2)? > 1 || q + 95 > data.len() {
                return None;
            }
            let f: Vec<f64> = (0..6).map(|k| f64_at(data, q + 4 + 8 * k).unwrap()).collect();
            let xy = &data[q + 36..q + 52];
            if !f.iter().all(|v| v.is_finite()) || xy.iter().all(|&b| b == 0) {
                return None;
            }
            let axis = find_axis(data, 0..=q.checked_sub(96)?, xy, xy, &mut budget)?;
            let rotation = f64_at(data, q + 87)?;
            let mut incline = None;
            let (cx, cy) = if let Some(o) = axis {
                (f64_at(data, o + 48)?, f64_at(data, o + 56)?)
            } else {
                let slope = f64_at(data, q + 79)?;
                if id.is_empty()
                    || u32_at(data, q + 57)? != 1
                    || !rotation.is_finite()
                    || !slope.is_finite()
                    || !f.iter().all(|v| v.abs() < 1e7 && !v.is_subnormal())
                {
                    return None;
                }
                if (slope - std::f64::consts::FRAC_PI_2).abs() <= 1e-8 {
                    // Compact records with no axis cache. Only use the insertion
                    // point for the observed centred layout, never for a corner anchor.
                    if q < 152 || data[56..152].iter().any(|&b| b != 0) {
                        return None;
                    }
                } else {
                    // Sloping members repeat both endpoints, not just the first XY.
                    // Require matching copies and an independent match to the stored slope.
                    let mut found = None;
                    for o in 0..=q.checked_sub(96)? {
                        budget = budget.checked_sub(1)?;
                        if &data[o..o + 16] == xy && data[o..o + 48] == data[o + 48..o + 96] {
                            found = Some(o);
                            break;
                        }
                    }
                    let o = found?;
                    let dx = f64_at(data, o + 24)? - f[4];
                    let dy = f64_at(data, o + 32)? - f[5];
                    let dz = f64_at(data, o + 40)? - f64_at(data, o + 16)?;
                    if ![dx, dy, dz].iter().all(|x| x.is_finite()) || dz <= 1e-6 || dx.hypot(dy) <= 1e-6 || (dz.atan2(dx.hypot(dy)) - slope).abs() > 1e-7 {
                        return None;
                    }
                    incline = Some([dx, dy, dz]);
                }
                (f[4], f[5])
            };
            Some(ColumnFields {
                from_anchor: axis.is_none() && incline.is_none(),
                incline,
                id,
                top_offset: f[0],
                height: f[1],
                bottom_offset: f[2],
                anchor: [f[4], f[5]],
                center: [cx, cy],
                rotation: if rotation.is_finite() { rotation } else { 0.0 },
            })
        })
        .filter(|f| f.center.iter().all(|v| v.is_finite()))
}

/// §8.6: the fields of a beam.
#[derive(Debug, Clone)]
pub(super) struct BeamFields {
    pub(super) id: String,
    /// s: sideways offset of the axis.
    pub(super) offset: f64,
    /// The axis: x1, y1, x2, y2.
    pub(super) line: [f64; 4],
    /// The top of the beam at the start and the end, to its own story (both zr when the axis
    /// with its heights is not found: horizontal). For a profile beam, the axis (§8.13).
    pub(super) top: (f64, f64),
    /// The end of its ID string (§8.13 reads the mirror flag after it).
    pub(super) q: usize,
}

/// §8.6 (v0.4): an ID string followed by u8 k ≤ 16 and six f64 (s, zr, x1, y1, x2, y2) that are
/// 0 or between 1e-9 and 1e5; the heights z1 and z2 are with the axis earlier in the data, or zr
/// for both. The first candidate whose axis is found counts; when none has one, the first that
/// meets the conditions.
pub(super) fn beam_fields(data: &[u8]) -> Option<BeamFields> {
    let plausible = |v: &f64| *v == 0.0 || (1e-9..1e5).contains(&v.abs());
    let mut budget = SEARCH_BUDGET;
    let mut first = None;
    for (id, q) in id_strings(data) {
        if data.get(q).is_none_or(|&k| k > 16) || q + 49 > data.len() {
            continue;
        }
        let f: Vec<f64> = (0..6).map(|k| f64_at(data, q + 1 + 8 * k).unwrap()).collect();
        let (start, end) = (&data[q + 17..q + 33], &data[q + 33..q + 49]);
        if !f.iter().all(plausible) || start.iter().all(|&b| b == 0) {
            continue;
        }
        let axis = match q.checked_sub(48) {
            Some(last) => find_axis(data, 0..=last, start, end, &mut budget)?,
            None => None,
        };
        let beam = |top: (f64, f64)| BeamFields { id: id.clone(), offset: f[0], line: [f[2], f[3], f[4], f[5]], top, q };
        match axis {
            Some(o) => {
                let top = (f64_at(data, o + 16)?, f64_at(data, o + 40)?);
                if top.0.is_finite() && top.1.is_finite() {
                    return Some(beam(top));
                }
            }
            None if first.is_none() => first = Some(beam((f[1], f[1]))),
            None => {}
        }
    }
    first
}

/// §8.8: the fields of a roof plane, before its polygon.
#[derive(Debug, Clone)]
pub(super) struct RoofFields {
    pub(super) id: String,
    /// hp: height of the pivot line above the own story (the underside of the roof).
    pub(super) pivot_height: f64,
    /// α: pitch in degrees (0: flat).
    pub(super) pitch: f64,
    /// The pivot line: x1, y1, x2, y2.
    pub(super) line: [f64; 4],
    /// t: thickness, square to the roof plane.
    pub(super) thickness: f64,
}

/// §8.8: hp at p−62, α at p−53, the pivot line at p−45, and the thickness after the last ID
/// string candidate that ends 250 bytes or more before the polygon at p.
pub(super) fn roof_fields(data: &[u8], p: usize) -> Option<RoofFields> {
    let f = |back: usize| f64_at(data, p.checked_sub(back)?);
    let (pivot_height, pitch) = (f(62)?, f(53)?);
    let line = [f(45)?, f(37)?, f(29)?, f(21)?];
    let (id, q) = id_strings(data).take_while(|&(_, q)| q + 250 <= p).last()?;
    let thickness = f64_at(data, q + 1)?;
    let finite = [pivot_height, pitch, thickness].iter().chain(&line).all(|v| v.is_finite());
    // §8.16.2 (v0.9): thickness 0 reads (a helper body), and is skipped by the caller
    (finite && (0.0..5.0).contains(&thickness) && (0.0..90.0).contains(&pitch)).then_some(RoofFields { id, pivot_height, pitch, line, thickness })
}

/// §8.8: the underside and the top of a roof plane: the underside through the pivot line at
/// e + hp, rising by tan α towards the side of the line with the farthest point of the outer
/// edge; the top t / cos α above it.
pub(super) struct RoofPlanes {
    /// A point of the pivot line, its left normal (0 for a flat roof), and the rise per metre
    /// along the normal (signed towards the side the roof rises to).
    pub(super) origin: [f64; 2],
    pub(super) normal: [f64; 2],
    pub(super) rise: f64,
    pub(super) base: f64,
    pub(super) up: f64,
}

impl RoofPlanes {
    /// `None` for a sloped roof without a pivot line.
    pub(super) fn new(f: &RoofFields, e: f64, outer: &[[f64; 2]]) -> Option<Self> {
        let [x1, y1, x2, y2] = f.line;
        let length = (x2 - x1).hypot(y2 - y1);
        let flat = f.pitch == 0.0;
        if !flat && (length.is_nan() || length < 1e-9) {
            return None;
        }
        let normal = if flat { [0.0, 0.0] } else { [-(y2 - y1) / length, (x2 - x1) / length] };
        let mut planes = Self { origin: [x1, y1], normal, rise: f.pitch.to_radians().tan(), base: e + f.pivot_height, up: f.thickness / f.pitch.to_radians().cos() };
        let (low, high) = outer.iter().map(|&p| planes.distance(p)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        if high < -low {
            planes.rise = -planes.rise;
        }
        Some(planes)
    }

    /// d(P): the distance from the pivot line, positive to its left.
    pub(super) fn distance(&self, p: [f64; 2]) -> f64 {
        (p[0] - self.origin[0]) * self.normal[0] + (p[1] - self.origin[1]) * self.normal[1]
    }

    pub(super) fn bottom(&self, p: [f64; 2]) -> f64 {
        self.base + self.distance(p) * self.rise
    }

    pub(super) fn top(&self, p: [f64; 2]) -> f64 {
        self.bottom(p) + self.up
    }
}
