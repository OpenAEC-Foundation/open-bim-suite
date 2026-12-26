//! The faces Align picks: the face of an element under the cursor, and what the element becomes
//! when that face comes onto a reference.
//!
//! Align takes a reference first (a line of the plan, or a face of an element: its plane), then
//! the face of the element that is to come onto it. That second face is either
//!
//! - one that moves the whole element: a wall's side, a floor's top or underside (what the type
//!   gives, its thickness, stays), a member's side; or
//! - one a shape handle has: a wall's top, foot and ends, a linear element's ends. It goes onto
//!   the reference as its handle would be dragged there, and the rest of the element stays.
//!
//! A face that does not run as the reference runs brings the point clicked on it onto the
//! reference, by a move of the whole element square to the reference.

use bim_core::element::PlanarForm;
use bim_core::{ElementId, LinearDef, PlanarDef, Shape};
use glam::{DVec2, DVec3};

/// What a face of an element is to Align.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// A face whose element moves as a whole.
    Moves,
    WallTop,
    WallFoot,
    WallStart,
    WallEnd,
    LinearStart,
    LinearEnd,
}

/// A face of an element: its corners (a polygon, project coordinates), its outward normal
/// and what it is to Align.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub element: ElementId,
    pub corners: Vec<DVec3>,
    pub normal: DVec3,
    pub side: Side,
}

impl Face {
    fn new(element: ElementId, corners: Vec<DVec3>, normal: DVec3, side: Side) -> Face {
        Face { element, corners, normal, side }
    }

    /// Where a ray from `o` along `d` meets it, as a multiple of `d`, when it meets it in front.
    pub fn hit(&self, o: DVec3, d: DVec3) -> Option<f64> {
        let p0 = *self.corners.first()?;
        let n = self.normal;
        let across = d.dot(n);
        if across.abs() < 1e-12 {
            return None;
        }
        let t = (p0 - o).dot(n) / across;
        if t < 0.0 {
            return None;
        }
        let q = o + d * t;
        // inside the polygon, which an L-shaped floor makes a hollow one: a line from the point
        // along the first edge crosses its outline an odd number of times
        let k = self.corners.len();
        let u = (0..k).find_map(|i| (self.corners[(i + 1) % k] - self.corners[i]).try_normalize())?;
        let v = n.cross(u);
        let flat = |p: DVec3| DVec2::new((p - q).dot(u), (p - q).dot(v));
        let mut within = false;
        for i in 0..k {
            let (a, b) = (flat(self.corners[i]), flat(self.corners[(i + 1) % k]));
            let edge = b - a;
            // (on the outline is inside)
            let near = a + edge * (-a.dot(edge) / edge.length_squared().max(1e-24)).clamp(0.0, 1.0);
            if near.length() < 1e-9 {
                return Some(t);
            }
            if (a.y > 0.0) != (b.y > 0.0) && a.x - a.y * edge.x / edge.y > 0.0 {
                within = !within;
            }
        }
        within.then_some(t)
    }
}

/// A box of `w` by `h` across axis `a` from `s` to `e` (`x`, `y` the ways across): its six faces.
fn box_faces(id: ElementId, s: DVec3, e: DVec3, x: DVec3, y: DVec3, w: f64, h: f64, sides: [Side; 6]) -> Vec<Face> {
    let (hx, hy) = (x * w / 2.0, y * h / 2.0);
    let a = (e - s).normalize_or_zero();
    let ring = |c: DVec3| [c - hx - hy, c + hx - hy, c + hx + hy, c - hx + hy];
    let (lo, hi) = (ring(s), ring(e));
    let quad = |i: usize, j: usize| vec![lo[i], lo[j], hi[j], hi[i]];
    vec![
        Face::new(id, lo.to_vec(), -a, sides[0]),
        Face::new(id, hi.to_vec(), a, sides[1]),
        Face::new(id, quad(0, 1), -y, sides[2]),
        Face::new(id, quad(1, 2), x, sides[3]),
        Face::new(id, quad(2, 3), y, sides[4]),
        Face::new(id, quad(3, 0), -x, sides[5]),
    ]
}

/// The outside width and height of a linear element's section.
fn section_size(l: &LinearDef) -> Option<DVec2> {
    let profile = l.profile.profile().ok()?;
    let (lo, hi) = profile.outer().iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    Some(hi - lo)
}

/// The faces of element `id` of `shape` (project coordinates) that Align can pick: a straight
/// wall's six, a slab's top, underside and edges, a linear element's six. Others have none.
pub fn faces(id: ElementId, shape: &Shape) -> Vec<Face> {
    use Side::*;
    match shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => {
            let Some(along) = (*end - *start).try_normalize() else { return Vec::new() };
            let across = along.perp().extend(0.0);
            let mid = DVec3::new(0.0, 0.0, height / 2.0);
            let (s, e) = (start.extend(*base) + mid, end.extend(*base) + mid);
            // the faces: start end, far end, foot, one side, top, other side
            let mut out = box_faces(id, s, e, across, DVec3::Z, p.total_thickness(), *height, [WallStart, WallEnd, WallFoot, Moves, WallTop, Moves]);
            out.iter_mut().for_each(|f| f.element = id);
            out
        }
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
            let under = top - p.total_thickness();
            let n = outline.len();
            if n < 3 {
                return Vec::new();
            }
            let mut out = vec![Face::new(id, outline.iter().map(|q| q.extend(*top)).collect(), DVec3::Z, Moves), Face::new(id, outline.iter().rev().map(|q| q.extend(under)).collect(), -DVec3::Z, Moves)];
            // the outline runs anticlockwise: outward is to the right of each edge
            for i in 0..n {
                let (a, b) = (outline[i], outline[(i + 1) % n]);
                let Some(way) = (b - a).try_normalize() else { continue };
                out.push(Face::new(id, vec![a.extend(under), b.extend(under), b.extend(*top), a.extend(*top)], (-way.perp()).extend(0.0), Moves));
            }
            out
        }
        Shape::Linear(l) => {
            let Some(size) = section_size(l) else { return Vec::new() };
            let Some(a) = (l.end - l.start).try_normalize() else { return Vec::new() };
            // a standing member: its section in x and y; any other: across and up
            let (x, y) = if a.z.abs() > 0.999 { (DVec3::X, DVec3::Y) } else {
                let x = a.cross(DVec3::Z).normalize();
                (x, x.cross(a).normalize())
            };
            let mut out = box_faces(id, l.start, l.end, x, y, size.x, size.y, [LinearStart, LinearEnd, Moves, Moves, Moves, Moves]);
            out.iter_mut().for_each(|f| f.element = id);
            out
        }
        _ => Vec::new(),
    }
}

/// The face nearest along the ray from `o` along `d` among `all`, and where the ray meets it.
pub fn nearest(all: impl IntoIterator<Item = Face>, o: DVec3, d: DVec3) -> Option<(Face, DVec3)> {
    all.into_iter().filter_map(|f| Some((f.hit(o, d)?, f))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(t, f)| (f, o + d * t))
}

/// Whether two unit normals run the same way or opposite.
fn parallel(a: DVec3, b: DVec3) -> bool {
    a.dot(b).abs() > 1.0 - 1e-6
}

/// `shape` after `face`, met at `at`, comes onto the reference plane through `on` with unit
/// normal `normal`: through its shape handle when the face has one and runs as the reference,
/// else by a move of the whole element square to the reference (see the module). `None` when
/// nothing changes, or the face's handle would turn the element inside out.
pub fn aligned(shape: &Shape, face: &Face, at: DVec3, on: DVec3, normal: DVec3) -> Option<Shape> {
    let by = normal * (on - at).dot(normal);
    if by.length() < 1e-9 {
        return None;
    }
    let mut out = shape.clone();
    let handle = parallel(face.normal, normal);
    match (&mut out, face.side) {
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }), Side::WallTop) if handle => {
            *height += by.z;
            (*height > 1e-6).then_some(())?;
        }
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, openings, .. }), Side::WallFoot) if handle => {
            // a window stays where it is; a door stands on the foot
            openings.iter_mut().filter(|o| o.sill > 0.0).for_each(|o| o.sill -= by.z);
            *base += by.z;
            *height -= by.z;
            (*height > 1e-6).then_some(())?;
        }
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, openings, .. }), Side::WallStart | Side::WallEnd) if handle => {
            let along = (*end - *start).try_normalize()?;
            let step = along * by.truncate().dot(along);
            if face.side == Side::WallStart {
                *start += step;
                // its doors and windows stay where they stand, counted from the start
                let came = step.dot(along);
                openings.iter_mut().for_each(|o| o.along -= came);
            } else {
                *end += step;
            }
            (start.distance(*end) > 1e-6 && (*end - *start).dot(along) > 0.0).then_some(())?;
        }
        (Shape::Linear(l), Side::LinearStart | Side::LinearEnd) if handle => {
            let axis = (l.end - l.start).try_normalize()?;
            let step = axis * by.dot(axis);
            if face.side == Side::LinearStart { l.start += step } else { l.end += step }
            ((l.end - l.start).dot(axis) > 1e-6).then_some(())?;
        }
        _ => return crate::transform::transformed(shape, &crate::transform::Map::Shift(by)),
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall() -> Shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    fn face(side: Side) -> Face {
        faces(ElementId(1), &wall()).into_iter().find(|f| f.side == side).unwrap()
    }

    #[test]
    fn a_wall_has_six_faces_and_a_ray_from_above_meets_its_top() {
        let all = faces(ElementId(1), &wall());
        assert_eq!(all.len(), 6);
        let (f, at) = nearest(all, DVec3::new(2.0, 0.0, 10.0), -DVec3::Z).unwrap();
        assert_eq!(f.side, Side::WallTop);
        assert!((at.z - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_wall_side_onto_a_parallel_plane_moves_the_wall_and_keeps_its_thickness() {
        let side = faces(ElementId(1), &wall()).into_iter().find(|f| f.side == Side::Moves && f.normal.y > 0.5).unwrap();
        let moved = aligned(&wall(), &side, DVec3::new(2.0, 0.1, 1.0), DVec3::new(0.0, 1.0, 0.0), DVec3::Y).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, height, .. }, thickness, .. }) = moved else { panic!() };
        assert!((start.y - 0.9).abs() < 1e-9, "the face at 0.1 comes onto 1.0: {start}");
        assert_eq!((height, thickness), (3.0, 0.2));
    }

    #[test]
    fn a_wall_top_onto_a_level_above_is_a_shape_handle_and_the_foot_stays() {
        let up = aligned(&wall(), &face(Side::WallTop), DVec3::new(2.0, 0.0, 3.0), DVec3::new(0.0, 0.0, 3.5), DVec3::Z).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) = up else { panic!() };
        assert_eq!((base, height), (0.0, 3.5));
    }

    #[test]
    fn a_wall_foot_onto_a_plane_keeps_the_top_where_it_is() {
        let down = aligned(&wall(), &face(Side::WallFoot), DVec3::new(2.0, 0.0, 0.0), DVec3::new(0.0, 0.0, -0.5), -DVec3::Z).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) = down else { panic!() };
        assert_eq!((base, height), (-0.5, 3.5));
    }

    #[test]
    fn a_wall_end_onto_a_line_across_it_lengthens_the_wall() {
        let longer = aligned(&wall(), &face(Side::WallEnd), DVec3::new(4.0, 0.0, 1.0), DVec3::new(5.0, 3.0, 0.0), DVec3::X).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = longer else { panic!() };
        assert_eq!((start, end), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
    }

    #[test]
    fn a_handle_that_would_turn_the_wall_inside_out_is_refused() {
        assert!(aligned(&wall(), &face(Side::WallTop), DVec3::new(2.0, 0.0, 3.0), DVec3::new(0.0, 0.0, -1.0), DVec3::Z).is_none());
    }

    #[test]
    fn a_face_square_to_the_reference_brings_the_point_clicked_onto_it() {
        // the top of the wall clicked against a vertical plane: the wall moves across, not up
        let moved = aligned(&wall(), &face(Side::WallTop), DVec3::new(2.0, 0.0, 3.0), DVec3::new(3.0, 0.0, 0.0), DVec3::X).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, height, .. }, .. }) = moved else { panic!() };
        assert_eq!((start, end, height), (DVec2::new(1.0, 0.0), DVec2::new(5.0, 0.0), 3.0));
    }

    #[test]
    fn a_floor_top_onto_a_plane_moves_the_floor_as_its_thickness_is_its_type() {
        let slab = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let all = faces(ElementId(2), &slab);
        assert_eq!(all.len(), 6);
        let (top, at) = nearest(all, DVec3::new(1.0, 1.0, 5.0), -DVec3::Z).unwrap();
        let up = aligned(&slab, &top, at, DVec3::new(0.0, 0.0, 0.3), DVec3::Z).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, thickness, .. }) = up else { panic!() };
        assert_eq!((top, thickness), (0.3, 0.2));
    }

    #[test]
    fn what_is_in_a_wall_stays_where_it_is_when_its_start_or_its_foot_is_aligned() {
        let mut with = wall();
        let Shape::Planar(PlanarDef { openings, .. }) = &mut with else { panic!() };
        let window = bim_core::Opening { along: 2.0, sill: 0.9, width: 1.0, height: 1.2, framing: None };
        openings.extend([window, bim_core::Opening { along: 0.5, sill: 0.0, ..window }]);
        let opened = |s: &Shape| match s { Shape::Planar(p) => p.openings.clone(), _ => panic!() };
        let longer = aligned(&with, &face(Side::WallStart), DVec3::new(0.0, 0.0, 1.0), DVec3::new(-1.5, 0.0, 0.0), DVec3::X).unwrap();
        assert_eq!(opened(&longer).iter().map(|o| (o.along, o.sill)).collect::<Vec<_>>(), [(3.5, 0.9), (2.0, 0.0)]);
        let deeper = aligned(&with, &face(Side::WallFoot), DVec3::new(2.0, 0.0, 0.0), DVec3::new(0.0, 0.0, -0.5), DVec3::Z).unwrap();
        assert_eq!(opened(&deeper).iter().map(|o| (o.along, o.sill)).collect::<Vec<_>>(), [(2.0, 1.4), (0.5, 0.0)], "a door stays on the foot");
    }

    #[test]
    fn the_top_of_an_l_shaped_floor_is_met_in_both_its_arms_and_not_beside_them() {
        let outline = [(0.0, 0.0), (6.0, 0.0), (6.0, 2.0), (2.0, 2.0), (2.0, 5.0), (0.0, 5.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
        let slab = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let all = faces(ElementId(2), &slab);
        let down = |x: f64, y: f64| nearest(all.clone(), DVec3::new(x, y, 5.0), -DVec3::Z).map(|(f, _)| f.normal);
        for (x, y) in [(5.0, 1.0), (1.0, 4.0), (1.0, 1.0)] {
            assert_eq!(down(x, y), Some(DVec3::Z), "{x}, {y}");
        }
        assert_eq!(down(4.0, 4.0), None);
    }
}
