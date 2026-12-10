//! A frame candidate: where an element of a loaded file sits as a window, door or curtain wall,
//! read from its mesh alone. Whatever the element is called in its file, it has a width along
//! its wall, a height, a depth through the wall and a sill above a level.
//!
//! The box of an element ([`super::model::Model::element_bounds`]) follows the axes of the model,
//! so a frame in a wall that runs at an angle gets a width and a depth that are both wrong. This
//! finds the frame's own axes: Z is up, and the horizontal axes come from the directions its
//! upright faces look in.
//!
//! Nothing here knows which side of the frame is outside: the normal is one of the two.

/// How sure the horizontal axes are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sureness {
    /// The wall's direction was given.
    Given,
    /// The mesh is clearly wider than it is deep.
    Clear,
    /// Width and depth are close (a post, a square bay): the axes may be swapped.
    Unsure,
}

/// An element as a frame in a wall plane. Lengths in the model's unit (metres), Z up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameCandidate {
    /// The lower corner at the start of the width axis, on the middle of the depth.
    pub origin: [f64; 3],
    /// The unit direction of the width, horizontal. Of the two it is the one with x > 0, or
    /// with y > 0 when it runs along Y.
    pub along: [f64; 2],
    /// The unit direction through the wall, horizontal: `along` turned a quarter to the right.
    pub normal: [f64; 2],
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub sureness: Sureness,
}

impl FrameCandidate {
    /// The turn of the width axis about Z, in degrees, in (-90, 90].
    pub fn rotation_degrees(&self) -> f64 {
        self.along[1].atan2(self.along[0]).to_degrees()
    }

    /// The height of the underside.
    pub fn sill(&self) -> f64 {
        self.origin[2]
    }

    /// The level the frame stands on and its sill above it: the highest level at or below the
    /// underside, with `slack` for a frame that starts a little under its floor. `levels` is
    /// name and elevation, in any order. `None` when every level is above the frame.
    pub fn on_level<'a>(&self, levels: &'a [(String, f32)], slack: f64) -> Option<(&'a str, f64)> {
        levels
            .iter()
            .filter(|(_, z)| f64::from(*z) <= self.origin[2] + slack)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(name, z)| (name.as_str(), self.origin[2] - f64::from(*z)))
    }
}

/// Width over depth above which the axes are [`Sureness::Clear`].
const CLEAR_RATIO: f64 = 1.5;

/// The frame an element's triangles make. `triangles` are corner positions, three per triangle;
/// `wall` is the direction its wall runs in, when the file says so. `None` for no triangles or a
/// mesh without size.
pub fn frame_of(triangles: &[[f64; 3]], wall: Option<[f64; 2]>) -> Option<FrameCandidate> {
    if triangles.len() < 3 {
        return None;
    }
    let (axis, sureness) = match wall.and_then(unit) {
        Some(along) => (along, Sureness::Given),
        None => {
            let first = faces_axis(triangles).or_else(|| points_axis(triangles))?;
            let second = [-first[1], first[0]];
            let (e1, e2) = (extent(triangles, first), extent(triangles, second));
            // The wider of the two is the width; the faces only say how the frame is turned.
            let (along, wide, deep) = if e1 >= e2 { (first, e1, e2) } else { (second, e2, e1) };
            let sure = if wide >= CLEAR_RATIO * deep { Sureness::Clear } else { Sureness::Unsure };
            (along, sure)
        }
    };
    let along = upright(axis);
    let normal = [along[1], -along[0]];
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in triangles {
        let local = [p[0] * along[0] + p[1] * along[1], p[0] * normal[0] + p[1] * normal[1], p[2]];
        for i in 0..3 {
            lo[i] = lo[i].min(local[i]);
            hi[i] = hi[i].max(local[i]);
        }
    }
    let (width, depth, height) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
    if !(width.is_finite() && depth.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let middle = 0.5 * (lo[1] + hi[1]);
    let origin = [lo[0] * along[0] + middle * normal[0], lo[0] * along[1] + middle * normal[1], lo[2]];
    Some(FrameCandidate { origin, along, normal, width, height, depth, sureness })
}

fn unit(v: [f64; 2]) -> Option<[f64; 2]> {
    let len = v[0].hypot(v[1]);
    (len.is_finite() && len > 1e-12).then(|| [v[0] / len, v[1] / len])
}

/// Of a direction and its opposite, the one that points to +X (or to +Y along Y).
fn upright(v: [f64; 2]) -> [f64; 2] {
    let flip = v[0] < -1e-9 || (v[0].abs() <= 1e-9 && v[1] < 0.0);
    if flip { [-v[0], -v[1]] } else { v }
}

fn extent(triangles: &[[f64; 3]], axis: [f64; 2]) -> f64 {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in triangles {
        let d = p[0] * axis[0] + p[1] * axis[1];
        lo = lo.min(d);
        hi = hi.max(d);
    }
    hi - lo
}

/// The main axis of a symmetric 2 x 2 matrix `[[xx, xy], [xy, yy]]`; `None` when it has none
/// (all zero, or the same in every direction).
fn main_axis(xx: f64, xy: f64, yy: f64) -> Option<[f64; 2]> {
    let scale = xx.abs().max(yy.abs()).max(xy.abs());
    if !(scale > 0.0) || !scale.is_finite() {
        return None;
    }
    let (half_diff, mean) = (0.5 * (xx - yy), 0.5 * (xx + yy));
    let root = half_diff.hypot(xy);
    if root <= 1e-9 * scale {
        return None;
    }
    let top = mean + root;
    // (A - top I) v = 0 has two rows; the larger one is the steadier.
    let v = if (xx - top).abs() >= (yy - top).abs() { [xy, top - xx] } else { [top - yy, xy] };
    unit(v).or(Some(if xx >= yy { [1.0, 0.0] } else { [0.0, 1.0] }))
}

/// The horizontal direction most of the upright surface looks in, or the one square to it: the
/// faces of a frame look through the wall and along it, so either is an axis of the frame.
fn faces_axis(triangles: &[[f64; 3]]) -> Option<[f64; 2]> {
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for t in triangles.chunks_exact(3) {
        let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let twice_area = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if twice_area <= 0.0 || !twice_area.is_finite() {
            continue;
        }
        // The area times the horizontal part of the unit normal, squared.
        xx += n[0] * n[0] / twice_area;
        xy += n[0] * n[1] / twice_area;
        yy += n[1] * n[1] / twice_area;
    }
    main_axis(xx, xy, yy)
}

/// The direction the corners spread most in, seen from above: for a mesh without upright faces.
fn points_axis(triangles: &[[f64; 3]]) -> Option<[f64; 2]> {
    let n = triangles.len() as f64;
    let (cx, cy) = triangles.iter().fold((0.0, 0.0), |(x, y), p| (x + p[0] / n, y + p[1] / n));
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in triangles {
        let (dx, dy) = (p[0] - cx, p[1] - cy);
        xx += dx * dx;
        xy += dx * dy;
        yy += dy * dy;
    }
    main_axis(xx, xy, yy).or(Some([1.0, 0.0]))
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of `size` (along, through, up) with its lower corner at `at`, turned `degrees`
    /// about Z around that corner.
    fn boxed(at: [f64; 3], size: [f64; 3], degrees: f64) -> Vec<[f64; 3]> {
        let (s, c) = degrees.to_radians().sin_cos();
        let corner = |i: usize| {
            let (x, y, z) = (size[0] * (i & 1) as f64, size[1] * ((i >> 1) & 1) as f64, size[2] * ((i >> 2) & 1) as f64);
            [at[0] + c * x - s * y, at[1] + s * x + c * y, at[2] + z]
        };
        const QUADS: [[usize; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        QUADS.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).map(corner).collect()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    }

    #[test]
    fn a_box_along_x_is_its_own_frame() {
        let f = frame_of(&boxed([2.0, 5.0, 0.9], [1.2, 0.114, 1.5], 0.0), None).unwrap();
        near(f.width, 1.2);
        near(f.depth, 0.114);
        near(f.height, 1.5);
        near(f.rotation_degrees(), 0.0);
        near(f.origin[0], 2.0);
        near(f.origin[1], 5.057);
        near(f.sill(), 0.9);
        assert_eq!(f.sureness, Sureness::Clear);
    }

    #[test]
    fn a_frame_in_a_wall_at_an_angle_keeps_its_width_and_depth() {
        let mesh = boxed([10.0, 3.0, 0.0], [0.93, 0.114, 2.315], 30.0);
        let f = frame_of(&mesh, None).unwrap();
        near(f.width, 0.93);
        near(f.depth, 0.114);
        near(f.height, 2.315);
        near(f.rotation_degrees(), 30.0);
        // The box along the model's axes would have made it 0.862 wide and 0.564 deep.
        let wide = mesh.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max) - mesh.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        assert!((wide - 0.93).abs() > 0.05);
    }

    #[test]
    fn a_frame_along_y_runs_to_plus_y() {
        let f = frame_of(&boxed([0.0, 0.0, 0.0], [1.0, 0.1, 1.0], 90.0), None).unwrap();
        near(f.rotation_degrees(), 90.0);
        near(f.width, 1.0);
        let back = frame_of(&boxed([0.0, 0.0, 0.0], [1.0, 0.1, 1.0], -90.0), None).unwrap();
        near(back.rotation_degrees(), 90.0);
    }

    /// Four members without glass: most of the upright surface looks along the wall, not through it.
    #[test]
    fn an_empty_frame_of_deep_members_is_still_as_wide_as_it_is() {
        let (w, h, member, deep, turn) = (1.2, 1.2, 0.067, 0.139, -40.0);
        let (s, c) = (turn as f64).to_radians().sin_cos();
        let place = |x: f64, z: f64, size: [f64; 3]| boxed([4.0 + c * x, 1.0 + s * x, z], size, turn);
        let mut mesh = place(0.0, 0.0, [member, deep, h]);
        mesh.extend(place(w - member, 0.0, [member, deep, h]));
        mesh.extend(place(member, 0.0, [w - 2.0 * member, deep, member]));
        mesh.extend(place(member, h - member, [w - 2.0 * member, deep, member]));
        let f = frame_of(&mesh, None).unwrap();
        near(f.width, w);
        near(f.depth, deep);
        near(f.rotation_degrees(), -40.0);
        assert_eq!(f.sureness, Sureness::Clear);
    }

    #[test]
    fn a_curtain_wall_of_deep_mullions_is_one_frame() {
        let turn = 15.0_f64;
        let (s, c) = turn.to_radians().sin_cos();
        let mut mesh = Vec::new();
        for i in 0..7 {
            let x = i as f64;
            mesh.extend(boxed([c * x, s * x, 0.0], [0.05, 0.15, 3.0], turn));
        }
        let f = frame_of(&mesh, None).unwrap();
        near(f.width, 6.05);
        near(f.depth, 0.15);
        near(f.height, 3.0);
        near(f.rotation_degrees(), 15.0);
    }

    #[test]
    fn a_post_is_unsure_and_the_walls_direction_settles_it() {
        let mesh = boxed([0.0, 0.0, 0.0], [0.2, 0.18, 2.6], 20.0);
        assert_eq!(frame_of(&mesh, None).unwrap().sureness, Sureness::Unsure);
        let (s, c) = 20.0_f64.to_radians().sin_cos();
        let f = frame_of(&mesh, Some([-3.0 * c, -3.0 * s])).unwrap();
        assert_eq!(f.sureness, Sureness::Given);
        near(f.width, 0.2);
        near(f.depth, 0.18);
        near(f.rotation_degrees(), 20.0);
    }

    #[test]
    fn a_sheet_without_upright_faces_follows_its_corners() {
        // One upright quad has faces; a flat one lying down has none.
        let flat = [[0.0, 0.0, 1.0], [2.0, 2.0, 1.0], [1.9, 2.1, 1.0], [0.0, 0.0, 1.0], [1.9, 2.1, 1.0], [-0.1, 0.1, 1.0]];
        assert!(frame_of(&flat, None).is_none(), "no height, no frame");
        let pane = [[0.0, 0.0, 0.0], [2.0, 2.0, 0.0], [2.0, 2.0, 1.5], [0.0, 0.0, 0.0], [2.0, 2.0, 1.5], [0.0, 0.0, 1.5]];
        let f = frame_of(&pane, None).unwrap();
        near(f.rotation_degrees(), 45.0);
        near(f.width, 8.0_f64.sqrt());
        near(f.depth, 0.0);
    }

    #[test]
    fn nothing_makes_no_frame() {
        assert!(frame_of(&[], None).is_none());
        assert!(frame_of(&[[f64::NAN; 3]; 3], None).is_none());
    }

    #[test]
    fn the_sill_is_above_the_highest_level_under_the_frame() {
        let f = frame_of(&boxed([0.0, 0.0, 3.85], [1.0, 0.1, 1.4], 0.0), None).unwrap();
        let levels = vec![("02".to_string(), 5.9), ("00".to_string(), 0.0), ("01".to_string(), 2.95)];
        let (name, sill) = f.on_level(&levels, 0.05).unwrap();
        assert_eq!(name, "01");
        assert!((sill - 0.9).abs() < 1e-5);
        // A door that starts 20 mm under its floor still stands on it.
        let door = frame_of(&boxed([0.0, 0.0, 2.93], [0.93, 0.1, 2.3], 0.0), None).unwrap();
        assert_eq!(door.on_level(&levels, 0.05).unwrap().0, "01");
        assert!(frame_of(&boxed([0.0, 0.0, -3.0], [1.0, 0.1, 1.0], 0.0), None).unwrap().on_level(&levels, 0.05).is_none());
    }
}
