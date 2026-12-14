//! Local shape of a measured component. Coordinates run from 0 to 1 along
//! the three dimensions of its editable host, independent of world placement.
use crate::element::{linear_axes, PlanarForm, Shape};
use crate::solid::Face;
use crate::{Refusal, Solid};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FittedForm {
    pub vertices: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl FittedForm {
    pub fn solid(&self, shape: &Shape) -> Result<Solid, Refusal> {
        let (origin, along, across, up) = match shape {
            Shape::Planar(p) => {
                let PlanarForm::Wall {
                    start,
                    end,
                    base,
                    height,
                } = p.form
                else {
                    return Err(Refusal::NoBody);
                };
                let axis = end - start;
                let side =
                    axis.try_normalize().ok_or(Refusal::ZeroLength)?.perp() * p.total_thickness();
                (
                    (start - side * 0.5).extend(base),
                    axis.extend(0.),
                    side.extend(0.),
                    DVec3::Z * height,
                )
            }
            Shape::Linear(l) => {
                let (axes, len) = linear_axes(l)?;
                let profile = l.profile.profile()?;
                let lo = DVec2::new(-profile.support(-DVec2::X), -profile.support(-DVec2::Y));
                let hi = DVec2::new(profile.support(DVec2::X), profile.support(DVec2::Y));
                (
                    axes.point(lo),
                    axes.z * len,
                    axes.x * (hi.x - lo.x),
                    axes.y * (hi.y - lo.y),
                )
            }
            Shape::Point(p) if p.opening.is_none() && p.role.is_object() => {
                let axis = DVec2::from_angle(p.rotation);
                let x = (axis * p.size.x).extend(0.);
                let y = (axis.perp() * p.size.y).extend(0.);
                (p.at - (x + y) * 0.5, x, y, DVec3::Z * p.size.z)
            }
            _ => return Err(Refusal::NoBody),
        };
        if !origin.is_finite()
            || !(along.cross(across).dot(up) > 0.)
            || self
                .vertices
                .iter()
                .any(|p| !p.is_finite() || p.min_element() < -1e-6 || p.max_element() > 1.000001)
        {
            return Err(Refusal::Degenerate);
        }
        let positions = self
            .vertices
            .iter()
            .map(|p| origin + along * p.x + across * p.y + up * p.z)
            .collect();
        let faces = self
            .triangles
            .iter()
            .map(|t| Face {
                rings: vec![t.to_vec()],
            })
            .collect();
        let solid = Solid { positions, faces };
        solid.check()?;
        Ok(solid)
    }
}
