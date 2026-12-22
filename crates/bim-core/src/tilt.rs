//! What an element is turned by out of its upright place: about x, y, or any axis that is not the
//! vertical. A wall, a floor or an object is defined standing (its line in plan, its height
//! upright), so a turn over is kept beside the definition: the element is made as it is defined,
//! and what is made is turned.
//!
//! - **A turn about the vertical, a move and a mirror change the definition**, as they do without
//!   a tilt, and the tilt goes along with them ([`Tilt::carried`]).
//! - **Elements turned over together have one tilt**, so what joins them (corners, starter bars,
//!   what is cast in) is made where they are defined and turned with them. Elements whose tilts
//!   differ do not meet: see [`same`].

use crate::solid::Solid;
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// A turn about the origin of the project and then a shift, in metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tilt {
    pub turn: DQuat,
    pub shift: DVec3,
}

impl Default for Tilt {
    fn default() -> Self {
        Self { turn: DQuat::IDENTITY, shift: DVec3::ZERO }
    }
}

impl Tilt {
    pub fn point(&self, p: DVec3) -> DVec3 {
        self.turn * p + self.shift
    }

    /// Turned on by `angle` radians about the line through `about` along the unit vector `axis`.
    pub fn turned(&self, about: DVec3, axis: DVec3, angle: f64) -> Self {
        let by = DQuat::from_axis_angle(axis, angle);
        Self { turn: (by * self.turn).normalize(), shift: about + by * (self.shift - about) }
    }

    /// The tilt of what was tilted by this once its definition has gone through `map` (a move, a
    /// turn about the vertical, or with `mirrors` a mirror): it comes where `map` brings what was.
    pub fn carried(&self, map: impl Fn(DVec3) -> DVec3, mirrors: bool) -> Self {
        let origin = map(DVec3::ZERO);
        let mut axis = map(self.turn.xyz()) - origin;
        if mirrors {
            axis = -axis;
        }
        let turn = DQuat::from_xyzw(axis.x, axis.y, axis.z, self.turn.w).normalize();
        Self { turn, shift: map(self.shift) - turn * origin }
    }

    /// The turn about the vertical this is, when what it tilts stands upright: then the
    /// definition can say it, and no tilt is needed.
    pub fn upright(&self) -> Option<f64> {
        let x = self.turn * DVec3::X;
        ((self.turn * DVec3::Z).z > 1.0 - 1e-14).then(|| x.y.atan2(x.x))
    }

    /// `solid`, whose frame has its origin at `origin` in the project, tilted.
    pub fn solid(&self, solid: &Solid, origin: DVec3) -> Solid {
        Solid { positions: solid.positions.iter().map(|p| self.point(*p + origin) - origin).collect(), faces: solid.faces.clone() }
    }

    /// `solid` as it is before the tilt: what [`Tilt::solid`] brings back to it.
    pub fn undone(&self, solid: &Solid, origin: DVec3) -> Solid {
        let back = self.turn.conjugate();
        Solid { positions: solid.positions.iter().map(|p| back * (*p + origin - self.shift) - origin).collect(), faces: solid.faces.clone() }
    }
}

/// Whether two elements are tilted alike, so that they meet as they are defined.
pub fn same(a: Option<&Tilt>, b: Option<&Tilt>) -> bool {
    if a.is_none() && b.is_none() {
        return true;
    }
    let (a, b) = (a.copied().unwrap_or_default(), b.copied().unwrap_or_default());
    a.turn.dot(b.turn).abs() > 1.0 - 1e-12 && a.shift.distance(b.shift) < 1e-6
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn a_tilt_goes_along_with_a_move_a_turn_and_a_mirror() {
        let tilt = Tilt::default().turned(DVec3::new(1.0, 2.0, 0.5), DVec3::X, 0.7).turned(DVec3::ZERO, DVec3::Y, -0.3);
        let p = DVec3::new(3.0, -1.0, 2.0);
        let quarter = |p: DVec3| DVec3::new(5.0 - p.y, 1.0 + p.x, p.z);
        let moved = |p: DVec3| p + DVec3::new(155_000.0, 463_000.0, 1.0);
        let mirror = |p: DVec3| DVec3::new(8.0 - p.x, p.y, p.z);
        for (map, mirrors) in [(&quarter as &dyn Fn(DVec3) -> DVec3, false), (&moved, false), (&mirror, true)] {
            let carried = tilt.carried(map, mirrors);
            assert!(carried.point(map(p)).distance(map(tilt.point(p))) < 1e-8);
        }
    }

    #[test]
    fn turned_over_and_back_is_upright_again() {
        let about = DVec3::new(2.0, 0.0, 1.0);
        let over = Tilt::default().turned(about, DVec3::X, FRAC_PI_2);
        assert_eq!(over.upright(), None);
        assert!(over.turned(about, DVec3::X, -FRAC_PI_2).upright().is_some_and(|a| a.abs() < 1e-12));
        // half round about x and then about y is half round about z
        let half = Tilt::default().turned(about, DVec3::X, 2.0 * FRAC_PI_2).turned(about, DVec3::Y, 2.0 * FRAC_PI_2);
        assert!(half.upright().is_some_and(|a| (a.abs() - 2.0 * FRAC_PI_2).abs() < 1e-9));
        assert!(!same(Some(&over), None) && same(Some(&over), Some(&over)));
    }
}
