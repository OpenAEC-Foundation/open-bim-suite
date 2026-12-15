//! The pattern of a material on its surfaces, as lines in the model: the joints of brickwork,
//! the boards of a cladding, the tiles of a roof. A pattern is a set of grids of parallel lines,
//! each with the angle its lines run at, the distance to the next line, how far each next line
//! is shifted along itself and the dashes it is drawn in (none: unbroken), all in metres on the
//! surface. On an upright face the pattern's x runs level along the face and its y up; on a
//! floor or a roof it lies as the model's x and y.

use glam::{DVec2, DVec3};

/// One grid of parallel lines of a pattern (metres, the angle in radians).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PatternGrid {
    pub angle: f64,
    pub origin: [f64; 2],
    /// How far each next line is moved along itself.
    pub shift: f64,
    /// The distance to the next line.
    pub offset: f64,
    /// Dash, gap, dash, gap, ... along the line; empty: unbroken.
    pub dashes: Vec<f64>,
}

/// The pattern a material shows on its surfaces.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SurfacePattern {
    /// The colour of its lines (sRGB).
    pub line: [u8; 3],
    pub grids: Vec<PatternGrid>,
}

/// The lines the patterns make on a model, in the model's own coordinates.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawn {
    /// Each line's ends, its colour (sRGB, alpha) and the unit it lies on ([`crate::units`]):
    /// it is hidden and moved with that unit.
    pub lines: Vec<([[f32; 3]; 2], [u8; 4], u32)>,
    /// The lines of a layer: the layer, the first line and how many; off with the layer.
    pub runs: Vec<(usize, u32, u32)>,
}

impl Drawn {
    /// Adds lines of one colour on a unit of layer `layer`.
    pub fn add(&mut self, layer: usize, unit: u32, colour: [u8; 4], lines: Vec<[[f32; 3]; 2]>) {
        if lines.is_empty() {
            return;
        }
        let (first, count) = (self.lines.len() as u32, lines.len() as u32);
        self.lines.extend(lines.into_iter().map(|l| (l, colour, unit)));
        match self.runs.last_mut().filter(|r| r.0 == layer) {
            Some(run) => run.2 += count,
            None => self.runs.push((layer, first, count)),
        }
    }
}

/// Lines nearer to each other than this are not drawn: the surface would only turn dark.
const FINEST: f64 = 0.01;
/// How far off the surface the lines lie, so the surface does not hide them.
const LIFT: f64 = 0.002;
/// The most lines one triangle is crossed by: a larger count is a pattern too fine for it.
const MOST_PER_TRIANGLE: i64 = 20_000;

/// The axes of the pattern on a face with normal `n` (unit): x and y on the face.
fn axes(n: DVec3) -> (DVec3, DVec3) {
    if n.z.abs() > 0.9 {
        // a floor or a roof: as the model's x and y, laid on the face
        let u = (DVec3::X - n * n.x).normalize_or_zero();
        return (u, n.cross(u) * n.z.signum());
    }
    // an upright face: level along it, and up
    let u = DVec3::Z.cross(n).normalize_or_zero();
    let v = n.cross(u);
    if v.z < 0.0 { (u, -v) } else { (u, v) }
}

/// The stretch of the line `m · q = c` (running along `d`) inside the triangle `t`, as its
/// places along `d`.
fn inside(t: &[DVec2; 3], d: DVec2, m: DVec2, c: f64) -> Option<(f64, f64)> {
    let mut hits: Vec<f64> = Vec::with_capacity(3);
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        let (sa, sb) = (a.dot(m) - c, b.dot(m) - c);
        if (sa > 0.0) != (sb > 0.0) {
            let f = sa / (sa - sb);
            hits.push((a + (b - a) * f).dot(d));
        }
    }
    if hits.len() < 2 {
        return None;
    }
    let (lo, hi) = (hits.iter().copied().fold(f64::MAX, f64::min), hits.iter().copied().fold(f64::MIN, f64::max));
    (hi - lo > 1e-6).then_some((lo, hi))
}

/// The lines of `pattern` on the triangles of a mesh (`positions` xyz per vertex, `indices` a
/// triangle list), in the mesh's own coordinates, lifted a little off the surface. At most
/// `most` lines: a pattern that would take more stops there, and the second value says so.
pub fn lines(positions: &[f32], indices: &[u32], pattern: &SurfacePattern, most: usize) -> (Vec<[[f32; 3]; 2]>, bool) {
    let mut out = Vec::new();
    let point = |i: u32| {
        let k = i as usize * 3;
        positions.get(k..k + 3).map(|p| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
    };
    for tri in indices.chunks_exact(3) {
        let (Some(a), Some(b), Some(c)) = (point(tri[0]), point(tri[1]), point(tri[2])) else { continue };
        let n = (b - a).cross(c - a);
        if n.length_squared() < 1e-12 {
            continue;
        }
        let n = n.normalize();
        let (u, v) = axes(n);
        if u == DVec3::ZERO {
            continue;
        }
        let flat = [a, b, c].map(|p| DVec2::new(p.dot(u), p.dot(v)));
        // where the face lies along its normal, with the lift off it
        let base = n * (a.dot(n) + LIFT);
        let world = |q: DVec2| {
            let p = u * q.x + v * q.y + base;
            [p.x as f32, p.y as f32, p.z as f32]
        };
        for grid in pattern.grids.iter().filter(|g| g.offset.abs() >= FINEST) {
            let d = DVec2::new(grid.angle.cos(), grid.angle.sin());
            let m = DVec2::new(-d.y, d.x);
            let origin = DVec2::from(grid.origin);
            let (c0, t0) = (origin.dot(m), origin.dot(d));
            let across = flat.map(|q| q.dot(m));
            let (lo, hi) = (across.iter().copied().fold(f64::MAX, f64::min), across.iter().copied().fold(f64::MIN, f64::max));
            let (first, last) = (((lo - c0) / grid.offset).min((hi - c0) / grid.offset).ceil() as i64, ((lo - c0) / grid.offset).max((hi - c0) / grid.offset).floor() as i64);
            if last - first > MOST_PER_TRIANGLE {
                continue;
            }
            let period: f64 = grid.dashes.iter().map(|d| d.abs()).sum();
            for k in first..=last {
                // a line along an edge of the triangle is the edge itself: not drawn
                let across = c0 + k as f64 * grid.offset;
                if across <= lo + 1e-9 || across >= hi - 1e-9 {
                    continue;
                }
                let Some((from, to)) = inside(&flat, d, m, across) else { continue };
                let at = |t: f64| world(d * t + m * (c0 + k as f64 * grid.offset));
                if grid.dashes.is_empty() || period < FINEST {
                    out.push([at(from), at(to)]);
                } else {
                    // the dashes begin where this line begins: shifted with every next line
                    let start = t0 + k as f64 * grid.shift;
                    let mut t = start + ((from - start) / period).floor() * period;
                    while t < to {
                        let mut s = t;
                        for (i, len) in grid.dashes.iter().enumerate() {
                            let e = s + len.abs();
                            // a dash, or a dot where its length is nothing
                            if i % 2 == 0 && *len >= 0.0 && e > from && s < to {
                                let (x, y) = (s.max(from), e.min(to));
                                if y - x > 1e-6 {
                                    out.push([at(x), at(y)]);
                                }
                            }
                            s = e;
                        }
                        t += period;
                    }
                }
                if out.len() >= most {
                    return (out, true);
                }
            }
        }
    }
    (out, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall face 2 m long and 1 m high in the plane y = 0, looking to -y.
    fn wall() -> (Vec<f32>, Vec<u32>) {
        (vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 0.0, 1.0, 0.0, 0.0, 1.0], vec![0, 1, 2, 0, 2, 3])
    }

    #[test]
    fn level_joints_run_along_a_wall_and_lie_off_it() {
        let (positions, indices) = wall();
        let courses = SurfacePattern { line: [0; 3], grids: vec![PatternGrid { angle: 0.0, offset: 0.25, ..Default::default() }] };
        let (lines, cut) = lines(&positions, &indices, &courses, 1000);
        assert!(!cut);
        // joints at 0.25, 0.5 and 0.75 m (those on the edges belong to no triangle's inside), each
        // in two stretches, one per triangle, together the length of the wall
        let heights: std::collections::BTreeSet<i32> = lines.iter().map(|l| (l[0][2] * 100.0).round() as i32).collect();
        assert_eq!(heights.into_iter().collect::<Vec<_>>(), [25, 50, 75]);
        let length: f32 = lines.iter().map(|l| (l[1][0] - l[0][0]).abs()).sum();
        assert!((length - 6.0).abs() < 1e-3, "{length}");
        assert!(lines.iter().all(|l| (l[0][2] - l[1][2]).abs() < 1e-5 && (l[0][1] + LIFT as f32).abs() < 1e-5), "{lines:?}");
    }

    #[test]
    fn head_joints_are_dashes_that_shift_every_course() {
        let (positions, indices) = wall();
        // upright dashes of a course high, a course of gap, every 0.5 m, each next line half a course up: a
        // stretcher bond's head joints
        let heads = SurfacePattern { line: [0; 3], grids: vec![PatternGrid { angle: std::f64::consts::FRAC_PI_2, offset: 0.5, shift: 0.25, dashes: vec![0.25, 0.25], ..Default::default() }] };
        let (lines, _) = lines(&positions, &indices, &heads, 1000);
        assert!(!lines.is_empty());
        // every piece stands upright and is no longer than a course
        assert!(lines.iter().all(|l| (l[0][0] - l[1][0]).abs() < 1e-5 && (l[1][2] - l[0][2]).abs() <= 0.25 + 1e-4), "{lines:?}");
        // half of the height of every line is drawn
        let drawn: f32 = lines.iter().map(|l| (l[1][2] - l[0][2]).abs()).sum();
        let upright_lines = 3.0; // at x = 0.5, 1.0 and 1.5
        assert!((drawn - upright_lines * 0.5).abs() < 1e-3, "{drawn}");
    }

    #[test]
    fn a_floor_takes_the_pattern_as_the_model_lies_and_a_fine_one_is_left() {
        let positions = vec![0.0, 0.0, 3.0, 2.0, 0.0, 3.0, 2.0, 2.0, 3.0];
        let tiles = SurfacePattern { line: [0; 3], grids: vec![PatternGrid { angle: 0.0, offset: 0.5, ..Default::default() }, PatternGrid { angle: 0.0, offset: 0.001, ..Default::default() }] };
        let (lines, _) = lines(&positions, &[0, 1, 2], &tiles, 1000);
        // lines along x at y = 0.5, 1.0 and 1.5, just above the floor; the grid of a millimetre draws nothing
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| (l[0][1] - l[1][1]).abs() < 1e-5 && (l[0][2] - 3.002).abs() < 1e-4), "{lines:?}");
        let (few, cut) = super::lines(&positions, &[0, 1, 2], &tiles, 2);
        assert!(cut && few.len() == 2);
    }
}
