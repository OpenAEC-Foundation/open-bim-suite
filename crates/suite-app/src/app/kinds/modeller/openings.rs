use bim_core::element::Opening;
use bim_core::ElementId;
use glam::{DVec2, DVec3, Vec3};

/// Where a door or window would go: the wall, the opening, the point of the wall under the cursor,
/// and the wall's frame to draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct Aim {
    pub wall: ElementId,
    pub opening: Opening,
    /// Where the cursor's ray meets the wall (scene coordinates).
    pub hit: DVec3,
    /// The wall's axis start, unit direction and square to it (in plan), its base and thickness.
    pub start: DVec2,
    pub along: DVec2,
    pub across: DVec2,
    pub base: f64,
    pub thickness: f64,
}

impl Aim {
    /// The opening as a box a little thicker than the wall: six faces of one ring each.
    pub fn faces(&self) -> Vec<Vec<Vec<Vec3>>> {
        let o = &self.opening;
        let half = self.thickness / 2.0 + 0.01;
        let corner = |s: f64, c: f64, z: f64| (self.start + self.along * s + self.across * c).extend(self.base + z).as_vec3();
        let (s0, s1, z0, z1) = (o.along, o.along + o.width, o.sill, o.sill + o.height);
        let box_corners = |i: usize| corner(if i & 1 == 0 { s0 } else { s1 }, if i & 2 == 0 { -half } else { half }, if i & 4 == 0 { z0 } else { z1 });
        // the corners of each face, by the bits of along (1), across (2) and up (4)
        [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]]
            .iter()
            .map(|f| vec![f.iter().map(|&i| box_corners(i)).collect()])
            .collect()
    }
}
