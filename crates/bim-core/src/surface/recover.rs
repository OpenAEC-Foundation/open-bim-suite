//! Recover planar top and underside fields independently of triangle winding.
//! Two faces can have different triangulations or different step boundaries.
use super::*;
use crate::{element::PlanarForm, SlabRole};
use i_overlay::float::simplify::SimplifyShape;

const EPS: f64 = 0.00002;

#[derive(Clone, Copy)]
struct Plane {
    at: DVec3,
    g: DVec2,
}
impl Plane {
    fn z(self, p: DVec2) -> f64 {
        self.at.z + (p - self.at.truncate()).dot(self.g)
    }
}
struct Face {
    plane: Plane,
    polygons: Polygons,
}
struct Piece {
    polygon: Polygon,
    upper: Plane,
    lower: Plane,
}

fn area(poly: &Polygon) -> f64 {
    poly.iter()
        .map(|r| {
            let o = DVec2::from_array(r[0]);
            r.windows(2)
                .map(|w| (DVec2::from_array(w[0]) - o).perp_dot(DVec2::from_array(w[1]) - o))
                .sum::<f64>()
                * 0.5
        })
        .sum::<f64>()
        .abs()
}
fn total(polys: &Polygons) -> f64 {
    polys.iter().map(area).sum()
}
fn points(ring: &[[f64; 2]]) -> Vec<DVec2> {
    ring.iter().copied().map(DVec2::from_array).collect()
}
fn slab(poly: &Polygon, top: f64, thickness: f64, role: SlabRole) -> PlanarDef {
    PlanarDef {
        form: PlanarForm::Slab {
            outline: points(&poly[0]),
            holes: poly[1..].iter().map(|p| points(p)).collect(),
            top,
            role,
            slope: None,
            bulges: vec![],
        },
        thickness,
        openings: vec![],
        build_up: None,
    }
}

fn normal_slab(
    faces: &[Face],
    triangles: &[[DVec3; 3]],
    role: SlabRole,
) -> Option<(PlanarDef, Surface)> {
    // A perpendicular extrusion has matching end profiles after translation
    // along the normal, and all its side faces run parallel to that normal.
    // A rectangular slab can also be swept across its width. Prefer the
    // broad faces even if the file happens to list the side triangles first.
    let mut candidates: Vec<_> = faces.iter().filter(|a| a.polygons.len() == 1).collect();
    let size = |f: &Face| total(&f.polygons) * f.plane.g.extend(1.).length();
    candidates.sort_by(|a, b| size(b).total_cmp(&size(a)));
    for a in candidates {
        if a.plane.g.length() < 1e-6 {
            continue;
        }
        let n = (-a.plane.g).extend(1.).normalize();
        for b in faces {
            if !a.plane.g.abs_diff_eq(b.plane.g, EPS) || b.polygons.len() != 1 {
                continue;
            }
            let depth = (a.plane.at - b.plane.at).dot(n);
            if depth <= EPS {
                continue;
            }
            let shift = n.truncate() * depth;
            let other: Polygon = b.polygons[0]
                .iter()
                .map(|r| {
                    points(r)
                        .into_iter()
                        .map(|p| (p + shift).to_array())
                        .collect()
                })
                .collect();
            let poly = &a.polygons[0];
            if total(&poly.overlay(&other, OverlayRule::Xor, FillRule::EvenOdd))
                > EPS * area(poly).sqrt() * 8.
            {
                continue;
            }
            if !triangles.iter().all(|tri| {
                let t = (tri[1] - tri[0])
                    .cross(tri[2] - tri[0])
                    .normalize_or_zero()
                    .dot(n)
                    .abs();
                (t < EPS || t > 1. - EPS)
                    && tri.iter().all(|v| {
                        let d = (a.plane.at - *v).dot(n);
                        d.abs() < EPS || (d - depth).abs() < EPS
                    })
            }) {
                continue;
            }
            let top = a.plane.z(DVec2::from_array(poly[0][0]));
            let surface = Surface {
                base: Grade {
                    gradient: a.plane.g,
                    normal: true,
                    ..Default::default()
                },
                regions: vec![],
                falls: None,
            };
            let slab = slab(poly, top, depth, role);
            surface.parts(&slab).ok()?;
            return Some((slab, surface));
        }
    }
    None
}

pub fn recover(triangles: &[[DVec3; 3]], role: SlabRole) -> Option<(PlanarDef, Surface)> {
    let mut groups: Vec<(Plane, Polygon)> = Vec::new();
    let mut sides = 0;
    for &[a, b, c] in triangles {
        if !(a.is_finite() && b.is_finite() && c.is_finite()) {
            return None;
        }
        let n = (b - a).cross(c - a);
        if n.length_squared() < 1e-24 {
            continue;
        }
        if n.z.abs() < n.length() * 1e-7 {
            sides += 1;
            continue;
        }
        let g = -n.truncate() / n.z;
        let mut tri = vec![
            a.truncate().to_array(),
            b.truncate().to_array(),
            c.truncate().to_array(),
        ];
        if n.z < 0. {
            tri.reverse();
        }
        if let Some((_, tris)) = groups.iter_mut().find(|(p, _)| {
            g.abs_diff_eq(p.g, 0.0002)
                && [a, b, c]
                    .iter()
                    .all(|v| (p.z(v.truncate()) - v.z).abs() < EPS)
        }) {
            tris.push(tri);
        } else {
            groups.push((Plane { at: a, g }, vec![tri]));
        }
    }
    let faces: Vec<_> = groups
        .into_iter()
        .map(|(plane, tris)| Face {
            plane,
            polygons: tris.simplify_shape(FillRule::NonZero),
        })
        .collect();
    if faces.len() < 2 || faces.iter().any(|f| f.polygons.is_empty()) {
        return None;
    }
    if let Some(pair) = normal_slab(&faces, triangles, role) {
        return Some(pair);
    }
    if sides == 0 {
        return None;
    }
    let mut footprint: Polygons = faces
        .iter()
        .flat_map(|f| f.polygons.clone())
        .collect::<Polygons>()
        .simplify_shape(FillRule::NonZero);
    let whole = total(&footprint);
    let tol = whole * 1e-6 + 1e-9;
    if whole <= tol
        || (faces.iter().map(|f| total(&f.polygons)).sum::<f64>() - 2. * whole).abs() > tol
    {
        return None;
    }
    let mut pieces = Vec::new();
    let mut covered = 0.;
    let bounds: Vec<_> = faces
        .iter()
        .map(|f| {
            f.polygons
                .iter()
                .flatten()
                .flatten()
                .fold((DVec2::MAX, DVec2::MIN), |(lo, hi), &q| {
                    let p = DVec2::from_array(q);
                    (lo.min(p), hi.max(p))
                })
        })
        .collect();
    for (i, a) in faces.iter().enumerate() {
        for (j, b) in faces[..i].iter().enumerate() {
            if bounds[i].0.cmpge(bounds[j].1).any() || bounds[j].0.cmpge(bounds[i].1).any() {
                continue;
            }
            for polygon in
                a.polygons
                    .overlay(&b.polygons, OverlayRule::Intersect, FillRule::EvenOdd)
            {
                let q = DVec2::from_array(polygon[0][0]);
                let (upper, lower) = if a.plane.z(q) > b.plane.z(q) {
                    (a.plane, b.plane)
                } else {
                    (b.plane, a.plane)
                };
                if !polygon.iter().flatten().all(|p| {
                    let p = DVec2::from_array(*p);
                    upper.z(p) - lower.z(p) > EPS
                }) {
                    return None;
                }
                covered += area(&polygon);
                pieces.push(Piece {
                    polygon,
                    upper,
                    lower,
                });
            }
        }
    }
    if (covered - whole).abs() > tol {
        return None;
    }
    // Work from the largest connected footprint. Other islands must have a
    // single plane pair, or their boundaries would be ambiguous.
    footprint.sort_by(|a, b| area(b).total_cmp(&area(a)));
    let main = footprint.first()?;
    pieces.sort_by(|a, b| area(&b.polygon).total_cmp(&area(&a.polygon)));
    let inside = |piece: &Piece| {
        total(
            &piece
                .polygon
                .overlay(main, OverlayRule::Intersect, FillRule::EvenOdd),
        ) > tol
    };
    let base = pieces.remove(pieces.iter().position(inside)?);
    let origin = DVec2::from_array(main[0][0]);
    let top = base.upper.z(origin);
    let at = DVec2::from_array(base.polygon[0][0]);
    let depth = base.upper.z(at) - base.lower.z(at);
    let grade = |piece: &Piece, p: DVec2| Grade {
        gradient: piece.upper.g,
        extra: piece.upper.z(p) - piece.lower.z(p) - depth,
        taper: piece.upper.g - piece.lower.g,
        normal: false,
    };
    let mut surface = Surface {
        base: grade(&base, origin),
        regions: vec![],
        falls: None,
    };
    for piece in pieces {
        let local = |ring: &Vec<[f64; 2]>| {
            points(ring)
                .into_iter()
                .map(|v| v - origin)
                .collect::<Vec<_>>()
        };
        let p = DVec2::from_array(piece.polygon[0][0]);
        surface.regions.push(Region {
            outline: local(&piece.polygon[0]),
            holes: piece.polygon[1..].iter().map(local).collect(),
            bulges: vec![],
            offset: piece.upper.z(p) - top,
            grade: grade(&piece, p),
            detached: !inside(&piece),
        });
    }
    let def = slab(main, top, depth, role);
    surface.parts(&def).ok()?;
    Some((def, surface))
}
