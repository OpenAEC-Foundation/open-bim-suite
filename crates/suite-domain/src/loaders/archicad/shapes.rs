//! The shapes made of those fields: footprints, the ends of a beam, prisms, the openings cut
//! from a wall, and what is kept of each element for the model.

use super::*;

/// §8.5: the footprint of a column: its section around the middle, turned by the rotation; a
/// round one as an ellipse of 32 points.
pub(super) fn column_footprint(f: &ColumnFields, section: Section) -> Option<Vec<[f64; 2]>> {
    let (s, c) = f.rotation.sin_cos();
    let (u, v) = ([c, s], [-s, c]);
    let at = |a: f64, b: f64| [f.center[0] + u[0] * a + v[0] * b, f.center[1] + u[1] * a + v[1] * b];
    match section {
        Section::Rect(b, d) => Some(vec![at(-b / 2.0, -d / 2.0), at(b / 2.0, -d / 2.0), at(b / 2.0, d / 2.0), at(-b / 2.0, d / 2.0)]),
        Section::Round(b, d) => Some(
            (0..32)
                .map(|k| {
                    let t = k as f64 * std::f64::consts::TAU / 32.0;
                    at(b / 2.0 * t.cos(), d / 2.0 * t.sin())
                })
                .collect(),
        ),
        _ => None,
    }
}

/// Horizontal cuts through a sloping circular cylinder are ellipses.
pub(super) fn inclined_column(center: [f64; 2], [dx, dy, dz]: [f64; 3], radius: f64, bottom: f64, top: f64) -> [Vec<[f64; 3]>; 2] {
    let run = dx.hypot(dy);
    let (u, v) = (dx / run, dy / run);
    let major = radius * run.hypot(dz) / dz;
    [bottom, top].map(|z| {
        let t = (z - bottom) / dz;
        (0..32)
            .map(|k| {
                let (s, c) = (k as f64 * std::f64::consts::TAU / 32.0).sin_cos();
                [center[0] + t * dx + major * c * u - radius * s * v, center[1] + t * dy + major * c * v + radius * s * u, z]
            })
            .collect()
    })
}

/// §8.6: the two end faces of a beam (corners at the start, then at the end, in the same order),
/// from its top `e` + z1 / `e` + z2 down by its height, s − b/2 to s + b/2 beside its axis; a
/// round one as a cylinder of 32 points with its middle b/2 below the top.
pub(super) fn beam_ends(f: &BeamFields, e: f64, section: Section) -> Option<[Vec<[f64; 3]>; 2]> {
    let [x1, y1, x2, y2] = f.line;
    let length = (x2 - x1).hypot(y2 - y1);
    if length.is_nan() || length < 1e-9 {
        return None;
    }
    let n = [-(y2 - y1) / length, (x2 - x1) / length];
    let end = |x: f64, y: f64, top: f64| -> Option<Vec<[f64; 3]>> {
        let at = |side: f64, z: f64| [x + n[0] * (f.offset + side), y + n[1] * (f.offset + side), z];
        match section {
            Section::Rect(b, h) => Some(vec![at(-b / 2.0, top), at(b / 2.0, top), at(b / 2.0, top - h), at(-b / 2.0, top - h)]),
            Section::Round(b, _) => Some(
                (0..32)
                    .map(|k| {
                        let t = k as f64 * std::f64::consts::TAU / 32.0;
                        at(b / 2.0 * t.cos(), top - b / 2.0 + b / 2.0 * t.sin())
                    })
                    .collect(),
            ),
            _ => None,
        }
    };
    Some([end(x1, y1, e + f.top.0)?, end(x2, y2, e + f.top.1)?])
}

/// Adds a convex body between two faces with corresponding corners: the two faces and a side
/// per pair of corners, flat shaded and facing out. False when it has no volume.
pub(super) fn push_hull(layer: &mut Layer, ends: &[Vec<[f64; 3]>; 2]) -> bool {
    let all: Vec<[f64; 3]> = ends.iter().flatten().copied().collect();
    if all.iter().flatten().any(|v| !v.is_finite()) || ends[0].len() != ends[1].len() || ends[0].len() < 3 {
        return false;
    }
    let mean = |pts: &[[f64; 3]]| [0, 1, 2].map(|k| pts.iter().map(|p| p[k]).sum::<f64>() / pts.len() as f64);
    let middle = mean(&all);
    let first = layer.indices.len();
    let face = |layer: &mut Layer, mut pts: Vec<[f64; 3]>| {
        // Newell's normal, turned to point away from the middle of the body
        let mut n = [0.0f64; 3];
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if length.is_nan() || length <= 1e-12 {
            return;
        }
        let c = mean(&pts);
        if (0..3).map(|k| n[k] * (c[k] - middle[k])).sum::<f64>() < 0.0 {
            pts.reverse();
            n = n.map(|v| -v);
        }
        let base = (layer.positions.len() / 3) as u32;
        for p in &pts {
            layer.positions.extend(p.map(|v| v as f32));
            layer.normals.extend(n.map(|v| (v / length) as f32));
        }
        for i in 1..pts.len() as u32 - 1 {
            layer.indices.extend([base, base + i, base + i + 1]);
        }
    };
    face(layer, ends[0].clone());
    face(layer, ends[1].clone());
    let k = ends[0].len();
    for i in 0..k {
        let j = (i + 1) % k;
        face(layer, vec![ends[0][i], ends[0][j], ends[1][j], ends[1][i]]);
    }
    layer.indices.len() > first
}

/// An element ready to draw: footprint contours (outer first) extruded from `z.0` to `z.1`.
pub(super) struct Prism {
    pub(super) contours: Vec<Vec<[f64; 2]>>,
    pub(super) z: (f64, f64),
}

/// §8.3 (v0.2): wall bottom and top when the polygon caches none. `e` is the level of the wall's
/// own story; `linked` the level of the story its top is linked to, if any. The height B is out of
/// date for a linked top, so it is used only when the top is not linked.
pub(super) fn wall_heights(f: &WallFields, e: f64, linked: Option<f64>) -> (f64, f64) {
    let bottom = e + f.bottom_offset;
    let top = match linked {
        Some(level) => level + f.top_offset,
        None => bottom + f.height,
    };
    (bottom, top)
}

/// §8.4: the footprint of a wall without polygon (Archicad 25): a quadrilateral along the
/// reference line, on the side s[0] gives, moved by the reference line offset.
pub(super) fn wall_rectangle(f: &WallFields) -> Option<Vec<[f64; 2]>> {
    let [x1, y1, x2, y2] = f.line;
    let length = (x2 - x1).hypot(y2 - y1);
    if length.is_nan() || length < 1e-9 {
        return None;
    }
    let normal = [-(y2 - y1) / length, (x2 - x1) / length];
    let range = |t: f64| {
        let (a, b) = match f.side {
            1 => (0.0, t),
            3 => (-t, 0.0),
            _ => (-t / 2.0, t / 2.0),
        };
        (a + f.offset, b + f.offset)
    };
    let ((a1, b1), (a2, b2)) = (range(f.thickness[0]), range(f.thickness[1]));
    let at = |x: f64, y: f64, d: f64| [x + normal[0] * d, y + normal[1] * d];
    Some(vec![at(x1, y1, a1), at(x2, y2, a2), at(x2, y2, b2), at(x1, y1, b1)])
}

/// What the reader found, for the project information and the tests.
#[derive(Debug, Default)]
pub(super) struct Stats {
    pub(super) walls: usize,
    pub(super) walls_skipped: usize,
    /// Walls with a polygon footprint (§8.4-1), with stored heights (§8.3-1).
    pub(super) walls_polygon: usize,
    pub(super) walls_stored_heights: usize,
    /// Walls whose top is linked to a story (§8.3), and those whose top is not.
    pub(super) walls_linked: usize,
    pub(super) walls_unlinked: usize,
    /// Walls skipped as their top is not above their bottom (§8.3), part of `walls_skipped`.
    pub(super) walls_no_height: usize,
    pub(super) slabs: usize,
    pub(super) slabs_skipped: usize,
    /// The stories shown: name as in the file and level, low to high.
    pub(super) stories: Vec<(String, f64)>,
    /// All story levels (§6), with the one above the top story.
    pub(super) levels: Vec<f64>,
    pub(super) columns: Vec<ColumnOut>,
    pub(super) columns_skipped: usize,
    pub(super) beams: Vec<BeamOut>,
    pub(super) beams_skipped: usize,
    /// Columns and beams skipped for a profile section, or a section that is missing or does not
    /// read (§8.7); part of the skipped ones.
    pub(super) columns_profile: usize,
    pub(super) columns_no_section: usize,
    /// Columns and beams drawn from their profile (§8.13), those drawn as its box, and beams
    /// whose mirror flag is neither 0 nor 1 (taken as 0).
    pub(super) profiles: Vec<ProfileOut>,
    pub(super) profile_blocks: usize,
    pub(super) profile_odd_flags: usize,
    pub(super) beams_profile: usize,
    pub(super) beams_no_section: usize,
    pub(super) roofs: Vec<RoofOut>,
    /// Roof planes skipped (§8.8): all of them, those without a polygon (or one too near the
    /// start of the data), and those whose fields do not read.
    pub(super) roofs_skipped: usize,
    pub(super) roofs_no_polygon: usize,
    pub(super) roofs_unreadable: usize,
    pub(super) roofs_zero_thickness: usize,
    /// The slabs drawn, for the tests.
    pub(super) slab_list: Vec<SlabOut>,
    pub(super) openings: Vec<OpeningOut>,
    /// Windows and doors skipped (§8.9): all of them, those whose record is missing, those whose
    /// fields do not read, and those of a wall that is not drawn.
    pub(super) openings_skipped: usize,
    pub(super) openings_missing: usize,
    pub(super) openings_unreadable: usize,
    pub(super) openings_wall_skipped: usize,
    /// Openings past the first [`MAX_OPENINGS`] of one wall.
    pub(super) openings_too_many: usize,
    pub(super) objects: Vec<ObjectOut>,
    /// Library objects skipped (§8.10): all of them, those without a single place for their
    /// fields, the 2D ones (ZZYZX 0), and those whose fields do not read.
    pub(super) objects_skipped: usize,
    pub(super) objects_detailed: usize,
    pub(super) objects_scripted: usize,
    pub(super) objects_ambiguous: usize,
    pub(super) objects_flat: usize,
    pub(super) objects_unreadable: usize,
    pub(super) meshes: Vec<MeshOut>,
    /// Meshes skipped (§8.11): all, without a polygon, with fields or a layout that do not read;
    /// drawn from their outline (no cache), drawn as a top only; cache triangles left out.
    pub(super) meshes_skipped: usize,
    pub(super) meshes_no_polygon: usize,
    pub(super) meshes_unreadable: usize,
    pub(super) meshes_without_cache: usize,
    pub(super) meshes_top_only: usize,
    pub(super) mesh_bad_triangles: usize,
    pub(super) zones: Vec<ZoneOut>,
    /// Zones skipped (§8.12): all, without a polygon, without a number, with fields that do not
    /// read, without a height.
    pub(super) zones_skipped: usize,
    pub(super) zones_no_polygon: usize,
    pub(super) zones_no_number: usize,
    pub(super) zones_unreadable: usize,
    pub(super) zones_no_height: usize,
    pub(super) morphs: Vec<MorphOut>,
    /// Morphs skipped (§8.16.3): all, without a body that reads, without a placement; and the
    /// open ones drawn.
    pub(super) morphs_skipped: usize,
    pub(super) morphs_no_body: usize,
    pub(super) morphs_no_matrix: usize,
    pub(super) morphs_open: usize,
    pub(super) stairs: Vec<StairOut>,
    /// Stairs skipped (§8.14): all, whose fields, scheme or riser and tread sequence do not
    /// read; and the treads on the floor (the first one of a stair that starts with a tread).
    pub(super) stairs_skipped: usize,
    pub(super) stairs_fields: usize,
    pub(super) stairs_scheme: usize,
    pub(super) stairs_sequence: usize,
    pub(super) stairs_floor_treads: usize,
    pub(super) railings: Vec<RailingOut>,
    /// Railings skipped (§8.15): all (without a segment that reads, nor a bounding box); those
    /// drawn as their bounding box; segments that do not read.
    pub(super) railings_skipped: usize,
    pub(super) railings_boxed: usize,
    pub(super) railing_bad_segments: usize,
}

/// A column as drawn, for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct ColumnOut {
    pub(super) name: String,
    pub(super) center: [f64; 2],
    pub(super) anchor: [f64; 2],
    pub(super) section: Section,
    pub(super) z: (f64, f64),
    pub(super) linked: bool,
}

/// A column or beam drawn from its profile (§8.13), for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct ProfileOut {
    pub(super) name: String,
    pub(super) beam: bool,
    /// The mirror flag as in the file (beams).
    pub(super) flag: Option<u8>,
    pub(super) fills: usize,
    pub(super) points: usize,
    pub(super) bbox: [f64; 4],
    /// The area of the fills (outer edges minus holes).
    pub(super) area: f64,
    pub(super) block: bool,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    pub(super) z: (f64, f64),
}

/// The ranges of a set of points.
pub(super) fn ranges(points: impl Iterator<Item = [f64; 3]>) -> [(f64, f64); 3] {
    points.fold([(f64::INFINITY, f64::NEG_INFINITY); 3], |r, p| [0, 1, 2].map(|k| (r[k].0.min(p[k]), r[k].1.max(p[k]))))
}

/// The area of the fills of a profile: outer edges minus holes.
pub(super) fn fills_area(fills: &[Fill]) -> f64 {
    fills.iter().flat_map(|f| f.iter().enumerate().map(|(k, c)| if k == 0 { area(c).abs() } else { -area(c).abs() })).sum()
}

/// A beam as drawn, for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct BeamOut {
    pub(super) name: String,
    pub(super) start: [f64; 2],
    pub(super) end: [f64; 2],
    pub(super) section: Section,
    /// The top at the start and the end.
    pub(super) top: (f64, f64),
}

/// A mesh as drawn, for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct MeshOut {
    pub(super) name: String,
    /// From the triangulation cache (else from the outline).
    pub(super) cached: bool,
    /// Vertices used, triangles of the top and outer edges.
    pub(super) vertices: usize,
    pub(super) triangles: usize,
    pub(super) outer_edges: usize,
    pub(super) reference: f64,
    pub(super) thickness: f64,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    /// The lowest and highest point of the top, and the bottom.
    pub(super) top: (f64, f64),
    pub(super) bottom: f64,
}

/// A stair as drawn, for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct StairOut {
    pub(super) name: String,
    pub(super) risers: usize,
    pub(super) riser: f64,
    pub(super) going: f64,
    /// Bottom and top of the stair; whether it starts with a riser; the treads (L2).
    pub(super) z: (f64, f64),
    pub(super) starts_with_riser: bool,
    pub(super) treads: usize,
    /// The top of the first and the last tread.
    pub(super) tread_z: (f64, f64),
    pub(super) mirrored: bool,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
}

/// A railing as drawn, for the tests: its segments with a cache, the length of its lower lines in
/// plan, the ranges of its lower and upper lines, and h.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct RailingOut {
    pub(super) guid: String,
    pub(super) name: String,
    pub(super) segments: usize,
    pub(super) length: f64,
    pub(super) height: f64,
    pub(super) boxed: bool,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    pub(super) z: (f64, f64),
}

/// A morph as drawn, for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct MorphOut {
    pub(super) name: String,
    pub(super) faces: usize,
    pub(super) open: bool,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    pub(super) z: (f64, f64),
}

/// A zone as drawn, for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct ZoneOut {
    pub(super) number: String,
    pub(super) name: String,
    pub(super) linked: bool,
    pub(super) holes: usize,
    pub(super) z: (f64, f64),
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    pub(super) area: f64,
}

/// A library object as drawn, for the tests: A, B, H, whether H is known, and its ranges.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct ObjectOut {
    pub(super) name: String,
    pub(super) size: [f64; 3],
    pub(super) height_known: bool,
    pub(super) shape: ObjectShape,
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
    pub(super) z: (f64, f64),
}

/// A window or door as cut from its wall, for the tests.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct OpeningOut {
    pub(super) name: String,
    pub(super) door: bool,
    pub(super) wall: String,
    /// The length of the wall's reference line, and the middle of the opening along it.
    pub(super) wall_length: f64,
    pub(super) middle: f64,
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) sill: f64,
}

/// §8.9: the fields of a window or door.
#[derive(Debug, Clone)]
pub(super) struct OpeningFields {
    pub(super) id: String,
    /// b and h: width and height of the opening.
    pub(super) width: f64,
    pub(super) height: f64,
    /// m: the middle of the opening along the wall's reference line, from its start.
    pub(super) middle: f64,
    /// s: the sill, to the level of the wall's story.
    pub(super) sill: f64,
}

/// §8.9: the last ID string candidate with a name; b and h 84 and 76 bytes before its length
/// field i, m and s 24 and 64 bytes after its end q.
pub(super) fn opening_fields(data: &[u8]) -> Option<OpeningFields> {
    let (id, q) = id_strings(data).filter(|(id, _)| !id.is_empty()).last()?;
    let i = q - 4 - 2 * id.len();
    if i < 84 || q + 72 > data.len() {
        return None;
    }
    let (width, height, middle, sill) = (f64_at(data, i - 84)?, f64_at(data, i - 76)?, f64_at(data, q + 24)?, f64_at(data, q + 64)?);
    let size = 0.0..50.0;
    let ok = [middle, sill].iter().all(|v| v.is_finite()) && size.contains(&width) && size.contains(&height) && width > 0.0 && height > 0.0;
    ok.then_some(OpeningFields { id, width, height, middle, sill })
}

/// The part of a contour where (p − origin) · dir ≤ c (`below`) or ≥ c (Sutherland–Hodgman).
pub(super) fn clip(contour: &[[f64; 2]], origin: [f64; 2], dir: [f64; 2], c: f64, below: bool) -> Vec<[f64; 2]> {
    let inside = |p: [f64; 2]| {
        let v = (p[0] - origin[0]) * dir[0] + (p[1] - origin[1]) * dir[1] - c;
        if below { -v } else { v }
    };
    let mut out = Vec::with_capacity(contour.len() + 2);
    for i in 0..contour.len() {
        let (p, q) = (contour[i], contour[(i + 1) % contour.len()]);
        let (a, b) = (inside(p), inside(q));
        if a >= 0.0 {
            out.push(p);
        }
        if (a >= 0.0) != (b >= 0.0) {
            let t = a / (a - b);
            out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
    out
}

/// A footprint (outer contour first) clipped to one side of a line square to `dir`: empty when
/// nothing of the outer contour is left.
pub(super) fn clip_footprint(contours: &[Vec<[f64; 2]>], origin: [f64; 2], dir: [f64; 2], c: f64, below: bool) -> Vec<Vec<[f64; 2]>> {
    let clipped: Vec<Vec<[f64; 2]>> = contours.iter().map(|k| clip(k, origin, dir, c, below)).collect();
    if clipped.first().is_none_or(|outer| outer.len() < 3) {
        return Vec::new();
    }
    clipped.into_iter().filter(|k| k.len() >= 3).collect()
}

/// §8.9: a wall body with its openings cut out, as prisms. Each opening is a block from `a` to
/// `b` along the reference line (from `origin` in direction `dir`), through the whole wall, from
/// `low` to `high`. The pieces it touches are cut in three square to the line; the middle one
/// keeps what is below and above the opening.
pub(super) fn cut_openings(wall: Prism, origin: [f64; 2], dir: [f64; 2], openings: &[[f64; 4]]) -> Vec<Prism> {
    // each piece with its range along the line, so that a piece an opening misses costs a compare
    let range = |piece: &Prism| {
        let along = piece.contours[0].iter().map(|p| (p[0] - origin[0]) * dir[0] + (p[1] - origin[1]) * dir[1]);
        along.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    let mut pieces = vec![(range(&wall), wall)];
    for &[a, b, low, high] in openings {
        let mut next = Vec::with_capacity(pieces.len() + 3);
        for ((first, last), piece) in pieces {
            let (z0, z1) = piece.z;
            if last <= a || first >= b || z1 <= low || z0 >= high {
                next.push(((first, last), piece));
                continue;
            }
            let mut keep = |piece: Prism| next.push((range(&piece), piece));
            for (side, c, below) in [(first < a, a, true), (last > b, b, false)] {
                let contours = if side { clip_footprint(&piece.contours, origin, dir, c, below) } else { Vec::new() };
                if !contours.is_empty() {
                    keep(Prism { contours, z: piece.z });
                }
            }
            let middle = clip_footprint(&clip_footprint(&piece.contours, origin, dir, a, false), origin, dir, b, true);
            if middle.is_empty() {
                continue;
            }
            for z in [(z0, z1.min(low)), (z0.max(high), z1)] {
                if z.1 - z.0 > 1e-6 {
                    keep(Prism { contours: middle.clone(), z });
                }
            }
        }
        pieces = next;
    }
    pieces.into_iter().map(|(_, piece)| piece).collect()
}
