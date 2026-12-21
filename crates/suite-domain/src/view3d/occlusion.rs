//! Conservative, current-frame visibility of complete batches. A real triangle must
//! cover the whole box. Neither a wall's bounds nor its footprint prove coverage:
//! both could contain windows. No GPU readback or previous camera state is needed.

use crate::units::UNIT_HIDDEN;
use glam::{Mat4, Vec2, Vec3, Vec4};

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub points: [Vec3; 3],
    pub unit: u32,
}

#[derive(Default)]
pub struct Occlusion {
    blockers: Vec<Blocker>,
}

struct Blocker {
    area: f32,
    planes: [Vec4; 4],
}

impl Occlusion {
    /// Only use faces from the guaranteed first element of a visible opaque batch.
    /// The caller excludes cuts, displaced geometry and transparency overrides.
    pub fn consider(&mut self, face: &Face, clip: Mat4, offsets: &[[f32; 4]]) {
        if offsets
            .get(face.unit as usize)
            .is_some_and(|o| o[3] as u8 & UNIT_HIDDEN != 0)
        {
            return;
        }
        let corners = face.points.map(|p| clip * p.extend(1.0));
        if corners
            .iter()
            .any(|p| !p.is_finite() || p.w <= 1e-4 || p.z <= 0.0 || p.z >= p.w)
        {
            return;
        }
        let ndc = corners.map(|p| p.truncate() / p.w);
        let [a, b, c] = ndc.map(|p| p.truncate());
        let lo = a.min(b).min(c).max(Vec2::NEG_ONE);
        let hi = a.max(b).max(c).min(Vec2::ONE);
        let area = (b - a).perp_dot(c - a);
        if (hi - lo).min_element() < 0.04 || area.abs() < 0.01 || !area.is_finite() {
            return;
        }
        let weight = area.abs().min(2.0 * (hi.x - lo.x) * (hi.y - lo.y));
        // Bound the work even for a view full of equally large walls.
        const LIMIT: usize = 32;
        if self.blockers.len() == LIMIT && self.blockers[LIMIT - 1].area >= weight {
            return;
        }
        let to_model = clip.transpose();
        let edge = |from: Vec2, to: Vec2| {
            let n = (to - from).perp().normalize() * area.signum();
            to_model * Vec4::new(n.x, n.y, 0.0, -n.dot(from) - 0.0005)
        };
        // Require the nearest part of the box to be farther than even the farthest
        // vertex. Leave coplanar faces and depth-buffer ties in their original order.
        let far = ndc[0].z.max(ndc[1].z).max(ndc[2].z);
        let planes = [
            to_model * Vec4::new(0.0, 0.0, 1.0, -far - 0.000002),
            edge(a, b),
            edge(b, c),
            edge(c, a),
        ];
        if self.blockers.len() == LIMIT {
            self.blockers.pop();
        }
        let slot = self.blockers.partition_point(|p| p.area >= weight);
        self.blockers.insert(
            slot,
            Blocker {
                area: weight,
                planes,
            },
        );
    }

    pub fn hides(&self, min: Vec3, max: Vec3) -> bool {
        let centre = (min + max) * 0.5;
        let half = (max - min) * 0.5;
        // The minimum signed distance over an axis-aligned box, with a rounding
        // margin for large project coordinates. All four half-spaces must agree.
        self.blockers.iter().any(|b| {
            b.planes.iter().all(|p| {
                let n = p.truncate();
                let tolerance = 8.0 * f32::EPSILON * (n.abs().dot(centre.abs() + half) + p.w.abs());
                n.dot(centre) + p.w > n.abs().dot(half) + tolerance
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(z: f32) -> Face {
        Face {
            unit: 1,
            points: [
                Vec3::new(-1., -1., z),
                Vec3::new(1., -1., z),
                Vec3::new(0., 1., z),
            ],
        }
    }

    #[test]
    fn coverage_requires_the_whole_box_and_positive_depth_separation() {
        let mut mask = Occlusion::default();
        mask.consider(&face(0.25), Mat4::IDENTITY, &[]);
        let behind = Vec3::new(-0.1, -0.1, 0.5);
        assert!(mask.hides(behind, Vec3::new(0.1, 0.1, 0.8)));
        assert!(!mask.hides(behind, Vec3::new(0.7, 0.1, 0.8)));
        assert!(!mask.hides(Vec3::new(0., 0., 0.25), Vec3::new(0.1, 0.1, 0.8)));
        assert!(!mask.hides(Vec3::new(0., 0., 0.1), Vec3::new(0.1, 0.1, 0.2)));
    }

    #[test]
    fn hidden_or_near_clipped_faces_never_block_a_view() {
        let mut mask = Occlusion::default();
        mask.consider(
            &face(0.25),
            Mat4::IDENTITY,
            &[[0.; 4], [0., 0., 0., UNIT_HIDDEN as f32]],
        );
        let mut cut = face(0.25);
        cut.points[0].z = -0.01;
        mask.consider(&cut, Mat4::IDENTITY, &[]);
        assert!(mask.blockers.is_empty());
    }

    #[test]
    fn perspective_coverage_works_from_either_winding() {
        let clip = Mat4::perspective_rh(1.0, 1.0, 0.1, 100.);
        let mut triangle = face(-2.);
        for _ in 0..2 {
            let mut mask = Occlusion::default();
            mask.consider(&triangle, clip, &[]);
            assert!(mask.hides(Vec3::new(-0.2, -0.2, -8.), Vec3::new(0.2, 0.2, -4.)));
            assert!(!mask.hides(Vec3::new(-0.2, -0.2, -8.), Vec3::new(0.2, 0.2, -1.)));
            triangle.points.swap(0, 1);
        }
    }
}
