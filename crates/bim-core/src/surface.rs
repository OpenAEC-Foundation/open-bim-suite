//! Parametric slab planes. The primary contour owns the cut-outs. A region
//! overrides its part of that contour, so moving a step cannot leave a gap.
use crate::{
    element::{bowed, PlanarForm},
    Axes, PlanarDef, Profile, Refusal, Solid,
};
use glam::{DVec2, DVec3};
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
use serde::{Deserialize, Serialize};

mod falls;
mod recover;
pub use falls::Falls;
pub use recover::recover;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub base: Grade,
    pub regions: Vec<Region>,
    /// It falls to drains: its planes follow from them and its outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falls: Option<Falls>,
}

/// Elevation and depth at the first point, gradients in metres per metre.
/// Depth is measured vertically unless the side faces run along the normal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grade {
    pub gradient: DVec2,
    pub extra: f64,
    pub taper: DVec2,
    pub normal: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub outline: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
    pub bulges: Vec<f64>,
    pub offset: f64,
    pub grade: Grade,
    #[serde(default)]
    pub detached: bool,
}

type Polygon = Vec<Vec<[f64; 2]>>;
type Polygons = Vec<Polygon>;

fn polygon(profile: &Profile) -> Polygon {
    profile
        .rings()
        .map(|ring| ring.iter().map(|p| p.to_array()).collect())
        .collect()
}
fn profile(poly: &Polygon) -> Result<Profile, Refusal> {
    let points = |ring: &Vec<[f64; 2]>| ring.iter().copied().map(DVec2::from_array).collect();
    let (outer, holes) = poly.split_first().ok_or(Refusal::Degenerate)?;
    Profile::new(points(outer), holes.iter().map(points).collect())
}

/// The area of a polygon with its holes.
fn area(poly: &Polygon) -> f64 {
    let of = |ring: &Vec<[f64; 2]>| {
        let n = ring.len();
        (0..n).map(|i| DVec2::from_array(ring[i]).perp_dot(DVec2::from_array(ring[(i + 1) % n]))).sum::<f64>().abs() / 2.0
    };
    poly.first().map_or(0.0, of) - poly.iter().skip(1).map(of).sum::<f64>()
}

impl Surface {
    /// Keep the plane equations and relative coordinates through rotation and reflection.
    pub fn map(&mut self, old: DVec2, new: DVec2, map: impl Fn(DVec2) -> DVec2, mirror: bool) {
        let origin = map(old);
        let vector = |p| map(old + p) - origin;
        let turn = |g: &mut Grade| {
            g.gradient = vector(g.gradient);
            g.taper = vector(g.taper);
        };
        turn(&mut self.base);
        let delta = new - origin;
        self.base.extra += delta.dot(self.base.taper);
        for p in self.falls.iter_mut().flat_map(|f| &mut f.drains) {
            *p = map(old + *p) - new;
        }
        for region in &mut self.regions {
            turn(&mut region.grade);
            region.offset -= delta.dot(self.base.gradient);
            for p in region
                .outline
                .iter_mut()
                .chain(region.holes.iter_mut().flatten())
            {
                *p = map(old + *p) - new;
            }
            if mirror {
                for b in &mut region.bulges {
                    *b = -*b;
                }
            }
        }
    }

    pub fn parts(&self, slab: &PlanarDef) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
        let PlanarForm::Slab {
            outline,
            holes,
            top,
            bulges,
            ..
        } = &slab.form
        else {
            return Err(Refusal::NoBody);
        };
        let origin = *outline.first().ok_or(Refusal::TooFewPoints)?;
        let main = Profile::new(bowed(outline, bulges), holes.clone())?;
        let thickness = slab.total_thickness();
        let mut layers = Vec::new();
        if let Some(build) = &slab.build_up {
            build.check()?;
            let mut at = 0.;
            for layer in &build.layers {
                let next = at + layer.thickness / thickness;
                if !layer.cavity {
                    layers.push((Some(layer.material.clone()), at, next));
                }
                at = next;
            }
        } else {
            layers.push((None, 0., 1.));
        }
        if !thickness.is_finite() || thickness <= 0. {
            return Err(Refusal::NotPositive);
        }
        let mut parts = Vec::new();
        let mut add =
            |profile: &Profile, anchor: DVec2, z: f64, grade: Grade| -> Result<(), Refusal> {
                let g = grade.gradient;
                if !anchor.is_finite()
                    || !z.is_finite()
                    || !g.is_finite()
                    || !grade.extra.is_finite()
                    || !grade.taper.is_finite()
                    || (grade.normal && grade.taper != DVec2::ZERO)
                {
                    return Err(Refusal::Degenerate);
                }
                let axis = if grade.normal {
                    (-g).extend(1.).normalize()
                } else {
                    DVec3::Z
                };
                let axes = Axes::new(DVec3::ZERO, DVec3::X, DVec3::Z)?;
                for (material, from, to) in &layers {
                    let mut solid = Solid::extrude(profile, &axes, 1.)?;
                    for v in &mut solid.positions {
                        let d = v.truncate() - anchor;
                        let depth = thickness + grade.extra + d.dot(grade.taper);
                        if !depth.is_finite() || depth <= crate::LINEAR_TOLERANCE {
                            return Err(Refusal::EndsCross);
                        }
                        let fraction = if v.z == 0. { *to } else { *from };
                        *v = v.truncate().extend(z + d.dot(g)) - axis * (fraction * depth);
                    }
                    solid.check()?;
                    parts.push((material.clone(), solid));
                }
                Ok(())
            };
        if let Some(falls) = self.falls.as_ref().filter(|f| !f.drains.is_empty()) {
            let whole = vec![polygon(&main)];
            for plane in falls.planes(&bowed(outline, bulges))? {
                let mask = vec![polygon(&Profile::new(plane.corners.to_vec(), Vec::new())?)];
                for piece in whole.overlay(&mask, OverlayRule::Intersect, FillRule::EvenOdd) {
                    // (what rounding leaves along an edge is no plane)
                    if area(&piece) > 1e-6 {
                        add(&profile(&piece)?, plane.corners[0], *top, plane.grade)?;
                    }
                }
            }
            return Ok(parts);
        }
        if self.regions.is_empty() {
            add(&main, origin, *top, self.base)?;
            return Ok(parts);
        }
        let whole = vec![polygon(&main)];
        let mut rest = whole.clone();
        let mut occupied = whole.clone();
        for r in &self.regions {
            let anchor = origin + *r.outline.first().ok_or(Refusal::TooFewPoints)?;
            let shift = |v: Vec<DVec2>| v.into_iter().map(|p| origin + p).collect();
            let mask = vec![polygon(&Profile::new(
                shift(bowed(&r.outline, &r.bulges)),
                r.holes.iter().cloned().map(shift).collect(),
            )?)];
            let clipped = if r.detached {
                if !occupied
                    .overlay(&mask, OverlayRule::Intersect, FillRule::EvenOdd)
                    .is_empty()
                {
                    return Err(Refusal::SelfIntersecting);
                }
                occupied.extend(mask.clone());
                mask
            } else {
                let cut = rest.overlay(&mask, OverlayRule::Intersect, FillRule::EvenOdd);
                if cut.is_empty() {
                    return Err(Refusal::HoleOutside);
                }
                rest = rest.overlay(&mask, OverlayRule::Difference, FillRule::EvenOdd);
                cut
            };
            for polygon in clipped {
                add(&profile(&polygon)?, anchor, *top + r.offset, r.grade)?;
            }
        }
        if rest.is_empty() {
            return Err(Refusal::Degenerate);
        }
        for polygon in rest {
            add(&profile(&polygon)?, origin, *top, self.base)?;
        }
        Ok(parts)
    }
}
