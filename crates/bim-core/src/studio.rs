//! Source projects are data only. Rectangles in elevation are fractions of
//! the outer dimensions, measured from the top left of the frame.
use crate::{
    element::{point_solid, PointDef},
    Refusal, Solid,
};
use glam::DVec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StudioDesign {
    /// The editor owns the parametric definition. Parts are its evaluated
    /// local coordinates, regenerated on every edit and independent of placement.
    Assembly {
        project: String,
        frame_id: Option<String>,
        parts: Vec<StudioPart>,
        #[serde(default)]
        outline: Vec<[f64; 2]>,
    },
    Stair {
        project: String,
    },
    Frame {
        project: String,
        selected: String,
        depth: f64,
        members: Vec<Panel>,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub rect: [f64; 4],
    pub glass: bool,
}

impl StudioDesign {
    pub fn frame_solids(&self, p: &PointDef) -> Result<Vec<(Solid, bool)>, Refusal> {
        let Self::Frame { depth, members, .. } = self else {
            return Err(Refusal::NoBody);
        };
        if members.is_empty() || !depth.is_finite() || *depth <= 0. {
            return Err(Refusal::NotPositive);
        }
        let (sin, cos) = p.rotation.sin_cos();
        let along = DVec3::new(cos, sin, 0.);
        members
            .iter()
            .map(|member| {
                let [x, y, w, h] = member.rect;
                if !member.rect.iter().all(|n| n.is_finite()) || w <= 0. || h <= 0. {
                    return Err(Refusal::Degenerate);
                }
                let dx = (x + w / 2. - 0.5) * p.size.x * if p.mirrored { -1. } else { 1. };
                let mut def = p.clone();
                def.at += along * dx + DVec3::Z * ((1. - y - h) * p.size.z);
                def.size = DVec3::new(
                    w * p.size.x,
                    if member.glass {
                        depth.min(0.024)
                    } else {
                        *depth
                    },
                    h * p.size.z,
                );
                def.opening = None;
                Ok((point_solid(&def)?, member.glass))
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioPart {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    #[serde(default)]
    pub glass: bool,
}

impl StudioDesign {
    pub fn assembly(&self, shape: &crate::Shape) -> Result<Vec<(Solid, bool)>, Refusal> {
        use crate::element::PlanarForm;
        let Self::Assembly {
            parts, frame_id, ..
        } = self
        else {
            return Err(Refusal::NoBody);
        };
        let (origin, x, mirrored) = match shape {
            crate::Shape::Point(p) if frame_id.is_some() && p.opening.is_some() => {
                let (s, c) = p.rotation.sin_cos();
                (p.at, DVec3::new(c, s, 0.), p.mirrored)
            }
            crate::Shape::Planar(p) if frame_id.is_none() => {
                let PlanarForm::Stair {
                    base,
                    shape: crate::StairShape::Run { path, .. },
                    ..
                } = &p.form
                else {
                    return Err(Refusal::NoBody);
                };
                let [a, b] = path.as_slice() else {
                    return Err(Refusal::Degenerate);
                };
                (
                    a.extend(*base),
                    (*b - *a)
                        .try_normalize()
                        .ok_or(Refusal::Degenerate)?
                        .extend(0.),
                    false,
                )
            }
            _ => return Err(Refusal::NoBody),
        };
        let y = DVec3::Z.cross(x);
        let x = if mirrored { -x } else { x };
        if parts.is_empty() || parts.len() > 16384 {
            return Err(Refusal::NoBody);
        }
        parts
            .iter()
            .map(|part| {
                let positions: Vec<_> = part
                    .vertices
                    .iter()
                    .map(|p| origin + x * p[0] as f64 + y * p[1] as f64 + DVec3::Z * p[2] as f64)
                    .collect();
                if positions.iter().any(|v| !v.is_finite()) {
                    return Err(Refusal::Degenerate);
                }
                let mut faces = Vec::with_capacity(part.triangles.len());
                for &[a, b, c] in &part.triangles {
                    let vertex = |i: u32| {
                        positions
                            .get(i as usize)
                            .copied()
                            .ok_or(Refusal::Degenerate)
                    };
                    let normal = (vertex(b)? - vertex(a)?).cross(vertex(c)? - vertex(a)?);
                    if normal.length_squared() < 1e-28 {
                        continue;
                    }
                    let ring = if mirrored {
                        vec![a, c, b]
                    } else {
                        vec![a, b, c]
                    };
                    faces.push(crate::solid::Face { rings: vec![ring] });
                }
                if faces.is_empty() {
                    return Err(Refusal::NoBody);
                }
                Ok((Solid { positions, faces }, part.glass))
            })
            .collect()
    }
}
