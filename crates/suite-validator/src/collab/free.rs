//! Free space before and behind a device, for whoever maintains it: as wide and as high as the
//! device itself, and as deep as the test asks. What stands in it, and how far from the device.

use super::clash::Solid;
use super::measure::bearing;
use glam::Vec3;

/// Kept from the sides of the space: what only touches it, such as the floor it stands on, is
/// not in it.
const EDGE: f32 = 0.01;
/// How far within the face of the device a thing may begin and still stand before it.
const INTO: f32 = 0.02;

/// One side of a device: the way out of it, and the space there.
#[derive(Debug, Clone, Copy)]
pub struct Side {
    /// The middle of the face.
    pub face: Vec3,
    /// Out of the device, level.
    pub out: Vec3,
    half: f32,
    low: f32,
    high: f32,
}

/// The sides that may be the front and the back of a device, in pairs that lie opposite: those
/// of its broad side, whichever way it is turned. One that is as broad as it is deep has two
/// such pairs, as its mesh does not say which is the front.
pub fn sides(device: &Solid) -> Vec<[Side; 2]> {
    let size = device.max - device.min;
    let ways: Vec<Vec3> = match bearing(device, (device.min + device.max) / 2.0) {
        Some(degrees) => {
            let (east, north) = degrees.to_radians().sin_cos();
            vec![Vec3::new(east, north, 0.0)]
        }
        None if size.x < 0.9 * size.y => vec![Vec3::X],
        None if size.y < 0.9 * size.x => vec![Vec3::Y],
        None => vec![Vec3::Y, Vec3::X],
    };
    let extent = |way: Vec3| device.triangles.iter().flatten().map(|p| p.dot(way)).fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)));
    ways.into_iter()
        .map(|out| {
            let along = Vec3::new(-out.y, out.x, 0.0);
            let ((back, front), (left, right)) = (extent(out), extent(along));
            let middle = along * (left + right) / 2.0 + Vec3::Z * (device.min.z + device.max.z) / 2.0;
            let side = |out: Vec3, at: Vec3| Side { face: middle + at, out, half: (right - left) / 2.0, low: device.min.z, high: device.max.z };
            [side(out, out * front), side(-out, out * back)]
        })
        .collect()
}

impl Side {
    /// How far from this side `other` stands in the space of `depth` before it; none when it
    /// does not stand there.
    pub fn gap(&self, other: &Solid, depth: f32) -> Option<f32> {
        let along = Vec3::new(-self.out.y, self.out.x, 0.0);
        let edge = |size: f32| EDGE.min(size * 0.1);
        let (wide, high) = (self.half - edge(self.half), edge(self.high - self.low));
        // each triangle in the frame of the space (along, up, out), cut off at its sides
        let planes = [
            (Vec3::X, -wide),
            (-Vec3::X, -wide),
            (Vec3::Y, self.low + high),
            (-Vec3::Y, -(self.high - high)),
            (Vec3::Z, -INTO),
            (-Vec3::Z, -(depth - edge(depth))),
        ];
        let mut nearest: Option<f32> = None;
        for triangle in other.triangles.iter() {
            let mut shape: Vec<Vec3> = triangle.iter().map(|p| Vec3::new((*p - self.face).dot(along), p.z, (*p - self.face).dot(self.out))).collect();
            for (normal, from) in planes {
                shape = cut(&shape, normal, from);
                if shape.is_empty() {
                    break;
                }
            }
            if let Some(gap) = shape.iter().map(|p| p.z.max(0.0)).reduce(f32::min) {
                nearest = Some(nearest.map_or(gap, |n| n.min(gap)));
            }
        }
        nearest
    }
}

/// The part of a flat shape on the side of a plane its normal points to.
fn cut(shape: &[Vec3], normal: Vec3, from: f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(shape.len() + 1);
    for (k, &p) in shape.iter().enumerate() {
        let q = shape[(k + 1) % shape.len()];
        let (a, b) = (p.dot(normal) - from, q.dot(normal) - from);
        if a >= 0.0 {
            out.push(p);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            out.push(p + (q - p) * (a / (a - b)));
        }
    }
    out
}

/// What stands in the way of a device: the side, which of `others`, and how far from the device.
#[derive(Debug, Clone, Copy)]
pub struct InTheWay {
    pub side: Side,
    pub other: usize,
    pub gap: f32,
}

/// What keeps a device from having its space: nothing when one side is free (with `both`: when
/// a side and the one opposite are). Else, with `both`, the nearest thing at each side that is
/// not; without it, the nearest at the side with the most room.
pub fn in_the_way<'a>(device: &Solid, others: impl Iterator<Item = (usize, &'a Solid)> + Clone, depth: f32, both: bool) -> Vec<InTheWay> {
    let nearest = |side: Side| {
        others.clone().filter_map(|(other, solid)| Some(InTheWay { side, other, gap: side.gap(solid, depth)? })).min_by(|a, b| a.gap.total_cmp(&b.gap))
    };
    let pairs: Vec<[Option<InTheWay>; 2]> = sides(device).into_iter().map(|pair| pair.map(nearest)).collect();
    if both {
        // the pair with the most room between its two sides
        let room = |pair: &[Option<InTheWay>; 2]| pair.iter().map(|side| side.map_or(depth, |w| w.gap)).sum::<f32>();
        return pairs.iter().max_by(|a, b| room(a).total_cmp(&room(b))).into_iter().flatten().filter_map(|side| *side).collect();
    }
    if pairs.iter().flatten().any(Option::is_none) {
        return Vec::new();
    }
    pairs.iter().flatten().filter_map(|side| *side).max_by(|a, b| a.gap.total_cmp(&b.gap)).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box about `middle`, turned `degrees` clockwise from north.
    fn turned(middle: [f32; 3], size: [f32; 3], degrees: f32) -> Solid {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let p = |i: usize| {
            let half = Vec3::from(size) / 2.0;
            let c = Vec3::new(if i & 1 == 0 { -half.x } else { half.x }, if i & 2 == 0 { -half.y } else { half.y }, if i & 4 == 0 { -half.z } else { half.z });
            Vec3::from(middle) + Vec3::new(c.x * cos + c.y * sin, -c.x * sin + c.y * cos, c.z)
        };
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        Solid::new(quads.iter().flat_map(|q| [[p(q[0]), p(q[1]), p(q[2])], [p(q[0]), p(q[2]), p(q[3])]]).collect()).unwrap()
    }

    fn found(device: &Solid, others: &[Solid], both: bool) -> Vec<(usize, i32)> {
        in_the_way(device, others.iter().enumerate(), 0.8, both).into_iter().map(|w| (w.other, (w.gap * 1000.0).round() as i32)).collect()
    }

    #[test]
    fn a_device_needs_one_side_free_or_both() {
        // a cabinet of 1 by 0.4, 2 high, its back against a wall, on a floor
        let cabinet = turned([0.0, 0.0, 1.0], [1.0, 0.4, 2.0], 0.0);
        let wall = turned([0.0, 0.3, 1.5], [4.0, 0.2, 3.0], 0.0);
        let floor = turned([0.0, 0.0, -0.1], [6.0, 6.0, 0.2], 0.0);
        let pipe = turned([0.2, -0.75, 1.0], [0.1, 0.1, 3.0], 0.0);
        let beside = turned([0.8, -0.5, 1.0], [0.4, 0.4, 2.0], 0.0);
        let far = turned([0.0, -1.2, 1.0], [1.0, 0.1, 2.0], 0.0);
        // the front is free: neither the floor, what stands beside nor what stands further counts
        assert!(found(&cabinet, &[wall.clone(), floor.clone(), beside, far], false).is_empty());
        // both sides asked: the wall is against it
        assert_eq!(found(&cabinet, &[wall.clone(), floor.clone()], true), [(0, 0)]);
        // a pipe half a metre before the front: no side is free, and the front has the most room
        assert_eq!(found(&cabinet, &[wall.clone(), pipe.clone()], false), [(1, 500)]);
        let mut two = found(&cabinet, &[wall, pipe], true);
        two.sort();
        assert_eq!(two, [(0, 0), (1, 500)]);
    }

    #[test]
    fn a_turned_device_has_its_space_turned_with_it() {
        let cabinet = turned([5.0, 5.0, 1.0], [1.0, 0.4, 2.0], 30.0);
        let at = |distance: f32| {
            let (east, north) = 30.0f32.to_radians().sin_cos();
            turned([5.0 + east * distance, 5.0 + north * distance, 1.0], [0.2, 0.2, 0.2], 30.0)
        };
        // a box whose near face lies 0.4 before the one side, and one 0.3 behind the other
        assert_eq!(found(&cabinet, &[at(0.7)], true), [(0, 400)]);
        assert_eq!(found(&cabinet, &[at(0.7), at(-0.6)], false), [(0, 400)]);
        assert!(found(&cabinet, &[at(0.7)], false).is_empty());
    }

    #[test]
    fn a_square_device_may_have_its_front_at_any_side() {
        let boiler = turned([0.0, 0.0, 1.0], [0.6, 0.6, 2.0], 0.0);
        let around = |x: f32, y: f32| turned([x, y, 1.0], [0.2, 0.2, 1.0], 0.0);
        let three = [around(0.6, 0.0), around(-0.6, 0.0), around(0.0, 0.7)];
        assert!(found(&boiler, &three, false).is_empty(), "the fourth side is free");
        assert!(found(&boiler, &three[..2], true).is_empty(), "one pair is free");
        assert_eq!(found(&boiler, &three, true), [(2, 300)]);
        let mut four = three.to_vec();
        four.push(around(0.0, -0.8));
        assert_eq!(found(&boiler, &four, false), [(3, 400)]);
    }
}
