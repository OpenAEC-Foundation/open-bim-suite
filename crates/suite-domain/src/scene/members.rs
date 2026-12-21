//! Recover straight, constant-section sweeps shared by file conversion and the modeller.
use crate::model::{Layer, Model};
use bim_core::{LinearDef, ProfileDef};
use bim_library::{LinearRole as Role, ProfileShape};
use glam::{DVec2, DVec3};

pub const SOURCE_TYPE: &str = "openaec::sourceType";
pub const SWEEP: &str = "openaec::linearSweep";

#[derive(Clone, Debug)]
pub struct SourceType {
    pub category: String,
    pub family: String,
    pub name: String,
    pub material: String,
    pub symbol: String,
    pub role: Option<Role>,
}

impl SourceType {
    pub fn read(props: &[(String, String)]) -> Option<Self> {
        let get = |key: &str| {
            props
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.trim())
                .filter(|v| !v.is_empty())
        };
        let class = get("IfcType").or_else(|| get("Class")).unwrap_or("");
        let category = get("category").unwrap_or(class);
        let family = get("family").unwrap_or("");
        let name = get("type")
            .or_else(|| get("ObjectType"))
            .or_else(|| get("TypeName"))?;
        let pile = [family, name].iter().any(|n| {
            let n = n.to_lowercase();
            n.contains("paal") || n.contains("pile")
        });
        let role = match class.to_ascii_lowercase().as_str() {
            "ifcpile" => Some(Role::Pile),
            "ifccolumn" | "ifccolumnstandardcase" => Some(Role::Column),
            "ifcbeam" | "ifcbeamstandardcase" => Some(Role::Beam),
            "ifcmember" => Some(Role::Member),
            _ => match category.to_ascii_lowercase().as_str() {
                "structural framing" | "beams" => Some(Role::Beam),
                "structural columns" | "columns" => Some(Role::Column),
                "piles" => Some(Role::Pile),
                "structural foundations" | "ifcfooting" if pile => Some(Role::Pile),
                _ => None,
            },
        };
        Some(Self {
            category: category.into(),
            family: family.into(),
            name: name.into(),
            symbol: get("SourceTypeId").unwrap_or("").into(),
            material: get("materials")
                .or_else(|| get("Material"))
                .unwrap_or("")
                .into(),
            role,
        })
    }
    pub fn hint(&self) -> Option<ProfileDef> {
        named_profile(&[self.name.clone(), self.family.clone()])
    }
    pub fn class(&self) -> Option<&'static str> {
        if self.role.is_none() {
            return Some(match self.category.as_str() {
                "Walls" => "IfcWall",
                "Floors" => "IfcSlab",
                "Doors" => "IfcDoor",
                "Windows" => "IfcWindow",
                "Furniture" => "IfcFurniture",
                "Roofs" => "IfcRoof",
                "Stairs" => "IfcStair",
                "Structural foundations" => "IfcFooting",
                _ => return None,
            });
        }
        Some(match self.role? {
            Role::Beam => "IfcBeam",
            Role::Column => "IfcColumn",
            Role::Pile => "IfcPile",
            Role::Member => "IfcMember",
            _ => return None,
        })
    }
    pub fn upright(&self) -> bool {
        matches!(self.role, Some(Role::Column | Role::Pile))
    }
}

pub fn section(p: &ProfileDef) -> Option<ProfileShape> {
    Some(match p {
        ProfileDef::Catalogue { shape, .. } => shape.clone(),
        ProfileDef::Rectangle { width, height } => ProfileShape::Rectangle {
            width: *width,
            depth: *height,
        },
        ProfileDef::Circle { diameter } => ProfileShape::Circle {
            diameter: *diameter,
        },
        _ => return None,
    })
}

/// The steel profile a type or name names: its designation (HEA 200, IPE 300) as the library's
/// table has it.
pub fn named_profile(names: &[String]) -> Option<ProfileDef> {
    for name in names {
        let upper = name.to_ascii_uppercase();
        let words: Vec<&str> = upper
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        for pair in words.windows(2) {
            if pair[0].chars().all(|c| c.is_ascii_alphabetic())
                && pair[1].chars().all(|c| c.is_ascii_digit())
            {
                if let Some(p) = ProfileDef::steel(&format!("{} {}", pair[0], pair[1])) {
                    return Some(p);
                }
            }
        }
        // written together: HEA200
        for word in &words {
            let split = word.find(|c: char| c.is_ascii_digit());
            if let Some(i) = split.filter(|&i| i > 0) {
                if let Some(p) = ProfileDef::steel(&format!("{} {}", &word[..i], &word[i..])) {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn member_from_mesh(
    model: &Model,
    id: u64,
    upright: bool,
    named: Option<ProfileDef>,
) -> Option<LinearDef> {
    let ranges = model.element_ranges(id);
    from_ranges(model, &ranges, upright, named).map(|p| p.0)
}

pub fn from_ranges(
    model: &Model,
    ranges: &[(usize, u32, u32)],
    upright: bool,
    named: Option<ProfileDef>,
) -> Option<Recovered> {
    let mut triangles = Vec::new();
    for &(k, first, count) in ranges {
        let layer = model.layers.get(k)?;
        let indices = layer
            .indices
            .get(first as usize..first as usize + count as usize)?;
        append(&mut triangles, layer, indices)?;
    }
    recover(&triangles, upright, named)
}

pub fn from_range(layer: &Layer, indices: &[u32], source: &SourceType) -> Option<Recovered> {
    source.role?;
    let mut triangles = Vec::new();
    append(&mut triangles, layer, indices)?;
    recover(&triangles, source.upright(), source.hint())
}

fn append(triangles: &mut Vec<[DVec3; 3]>, layer: &Layer, indices: &[u32]) -> Option<()> {
    if indices.len() % 3 != 0 {
        return None;
    }
    let at = |i: u32| {
        let p = layer.positions.get(3 * i as usize..3 * i as usize + 3)?;
        let v = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        v.is_finite().then_some(v)
    };
    for t in indices.chunks_exact(3) {
        triangles.push([at(t[0])?, at(t[1])?, at(t[2])?]);
    }
    Some(())
}

// A long straight edge follows the extrusion even when intersections
// subdivide the other faces asymmetrically. Try multiple directions, verifying
// both end caps and the sides independently of triangle winding.
fn detect(triangles: &[[DVec3; 3]], upright: bool, named: Option<ProfileDef>) -> Option<LinearDef> {
    if triangles.len() < 8 {
        return None;
    }
    let mut ways = vec![DVec3::Z];
    if !upright {
        // A web or fillet can have many diagonals longer than the axis.
        // Rank directions by their total parallel edge length instead.
        let mut scores = std::collections::BTreeMap::new();
        for edge in triangles
            .iter()
            .flat_map(|[a, b, c]| [*b - *a, *c - *b, *a - *c])
        {
            let Some(mut d) = edge.try_normalize() else {
                continue;
            };
            if d.z.abs() > 0.99999 {
                continue;
            }
            if d.x + d.y * 1e-3 + d.z * 1e-6 < 0. {
                d = -d;
            }
            let key = (d * 1e5).round().as_i64vec3().to_array();
            *scores.entry(key).or_insert(DVec3::ZERO) += d * edge.length();
        }
        let mut ranks: Vec<_> = scores.into_values().collect();
        ranks.sort_by(|a, b| b.length_squared().total_cmp(&a.length_squared()));
        ways = ranks
            .into_iter()
            .take(16)
            .filter_map(DVec3::try_normalize)
            .collect();
    }
    let mut best: Option<LinearDef> = None;
    for way in ways {
        let axis = LinearDef {
            start: DVec3::ZERO,
            end: way,
            profile: ProfileDef::Circle { diameter: 1. },
            roll: 0.,
            role: Default::default(),
        };
        let frame = bim_core::element::linear_axes(&axis).ok()?.0;
        let local = |v: DVec3| DVec3::new(v.dot(frame.x), v.dot(frame.y), v.dot(way));
        let (lo, hi) = triangles.iter().flatten().map(|v| local(*v)).fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(a, b), p| (a.min(p), b.max(p)),
        );
        let size = hi - lo;
        if size.min_element() < 1e-4 {
            continue;
        }
        let centre = (lo + hi) * 0.5;
        let at = |z: f64| ((frame.x * centre.x + frame.y * centre.y + way * z) * 1e5).round() / 1e5;
        let mut areas = [0., 0.];
        let mut sides = 0.;
        let mut rect = true;
        let mut radial = Vec::new();
        let mut straight = true;
        for t in triangles {
            let [a, b, c] = t.map(local);
            let normal = (b - a).cross(c - a);
            let area = normal.length() * 0.5;
            if area < 1e-12 {
                continue;
            }
            let on = |z: f64| [a, b, c].iter().all(|p| (p.z - z).abs() < 2e-5);
            if on(lo.z) {
                areas[0] += area;
                continue;
            }
            if on(hi.z) {
                areas[1] += area;
                continue;
            }
            if normal.z.abs() > area * 0.001 {
                straight = false;
                break;
            }
            sides += area;
            let points = [a, b, c].map(|p| (p - centre).truncate());
            rect &= (0..2).any(|k| {
                [-0.5, 0.5]
                    .iter()
                    .any(|&sign| points.iter().all(|p| (p[k] - sign * size[k]).abs() < 2e-5))
            });
            radial.extend(points);
        }
        if !straight || radial.is_empty() || areas[0] <= 0. || areas[1] <= 0. {
            continue;
        }
        let fits = |area: f64, perimeter: f64, tol: f64| {
            areas.iter().all(|a| (a - area).abs() <= tol * area)
                && (sides - size.z * perimeter).abs() <= tol * size.z * perimeter
        };
        let round = |x: f64| (x * 1e5).round() / 1e5;
        let mut make = |profile, roll| {
            let l = LinearDef {
                start: at(lo.z),
                end: at(hi.z),
                profile,
                roll,
                role: Default::default(),
            };
            if best
                .as_ref()
                .is_none_or(|b| b.start.distance(b.end) < size.z - 1e-5)
            {
                best = Some(l);
            }
        };
        if let Some(ref profile) = named {
            let p = profile.profile().ok()?;
            let perimeter = |r: &[DVec2]| {
                r.iter()
                    .zip(r.iter().cycle().skip(1))
                    .map(|(a, b)| a.distance(*b))
                    .sum::<f64>()
            };
            let outer = p.outer();
            let wh = outer.iter().fold(DVec2::ZERO, |m, v| m.max(v.abs())) * 2.;
            if fits(
                p.area(),
                perimeter(outer) + p.holes().iter().map(|r| perimeter(r)).sum::<f64>(),
                0.025,
            ) {
                for (dims, roll) in [
                    (wh, 0.),
                    (DVec2::new(wh.y, wh.x), std::f64::consts::FRAC_PI_2),
                ] {
                    if dims.abs_diff_eq(size.truncate(), 0.001) {
                        let close = radial.iter().all(|v| {
                            let v = if roll == 0. {
                                *v
                            } else {
                                DVec2::new(v.y, -v.x)
                            };
                            outer
                                .iter()
                                .zip(outer.iter().cycle().skip(1))
                                .any(|(&a, &b)| {
                                    let ab = b - a;
                                    let q = a + ab
                                        * ((v - a).dot(ab) / ab.length_squared()).clamp(0., 1.);
                                    q.distance(v) < 0.0015
                                })
                        });
                        if close {
                            make(profile.clone(), roll);
                            break;
                        }
                    }
                }
            }
        }
        if rect && fits(size.x * size.y, 2. * (size.x + size.y), 0.0005) {
            make(
                ProfileDef::Rectangle {
                    width: round(size.x),
                    height: round(size.y),
                },
                0.,
            );
        } else {
            let r = radial.iter().map(|v| v.length()).sum::<f64>() / radial.len() as f64;
            if radial.iter().all(|v| (v.length() - r).abs() < 0.0001)
                && fits(
                    std::f64::consts::PI * r * r,
                    std::f64::consts::TAU * r,
                    0.025,
                )
            {
                make(
                    ProfileDef::Circle {
                        diameter: round(2. * r),
                    },
                    0.,
                );
            }
        }
    }
    best
}

type Recovered = (LinearDef, Option<bim_core::fitted::FittedForm>);

fn recover(
    triangles: &[[DVec3; 3]],
    upright: bool,
    named: Option<ProfileDef>,
) -> Option<Recovered> {
    if let Some(axis) = detect(triangles, upright, named.clone()) {
        return Some((axis, None));
    }
    if upright || named.is_some() || triangles.len() > 1024 {
        return None;
    }
    fitted_beam(triangles)
}

/// For straight rectangular beams trimmed by neighbouring elements, retain the
/// actual end cuts and recesses in host coordinates. Never fill a missing face.
fn fitted_beam(input: &[[DVec3; 3]]) -> Option<Recovered> {
    use std::collections::BTreeMap;
    let mut ids = BTreeMap::new();
    let mut points = Vec::new();
    let mut faces = Vec::new();
    for tri in input {
        let f = tri.map(|p| {
            let k = (p * 1e5).round().as_i64vec3().to_array();
            *ids.entry(k).or_insert_with(|| {
                points.push((p * 1e5).round() / 1e5);
                (points.len() - 1) as u32
            })
        });
        if f[0] != f[1] && f[1] != f[2] && f[0] != f[2] {
            faces.push(f);
        }
    }
    let (lo, hi) = points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(l, h), &p| (l.min(p), h.max(p)),
    );
    let size = hi - lo;
    if size.min_element() < 1e-4 || size.max_element() > 1e4 {
        return None;
    }
    let x = size.x >= size.y;
    let (len, width, way) = if x {
        (size.x, size.y, DVec3::X)
    } else {
        (size.y, size.x, DVec3::Y)
    };
    if len < width.max(size.z) * 1.5 {
        return None;
    }
    let centre = (lo + hi) * 0.5;
    let axis = LinearDef {
        start: centre - way * len * 0.5,
        end: centre + way * len * 0.5,
        roll: 0.,
        role: Default::default(),
        profile: ProfileDef::Rectangle {
            width,
            height: size.z,
        },
    };
    let verts: Vec<_> = points
        .iter()
        .map(|p| {
            let v = (*p - lo) / size;
            if x {
                v
            } else {
                DVec3::new(v.y, 1. - v.x, v.z)
            }
        })
        .collect();
    // Reject diagonal members, curved sections and shapes without a rectangular core.
    for k in [1, 2] {
        for side in [0., 1.] {
            if !verts
                .iter()
                .any(|v| (v[k] - side).abs() < 1e-6 && v.x < 0.25)
                || !verts
                    .iter()
                    .any(|v| (v[k] - side).abs() < 1e-6 && v.x > 0.75)
            {
                return None;
            }
        }
    }
    let pos = |i: u32| points[i as usize];
    let mut triangles = Vec::new();
    // A vertex of one face can lie along a single long edge of its neighbour.
    // Split the long edge without moving the surface.
    while let Some(t) = faces.pop() {
        if triangles.len() + faces.len() > input.len() * 5 {
            return None;
        }
        let mut split = false;
        for i in 0..3 {
            let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
            let ab = pos(b) - pos(a);
            if let Some((j, _)) = points.iter().enumerate().find(|(j, p)| {
                if t.contains(&(*j as u32)) {
                    return false;
                }
                let u = (**p - pos(a)).dot(ab) / ab.length_squared();
                u > 1e-7 && u < 1. - 1e-7 && (**p - pos(a) - u * ab).length() < 1e-6
            }) {
                faces.push([a, j as u32, c]);
                faces.push([j as u32, b, c]);
                split = true;
                break;
            }
        }
        if !split {
            triangles.push(t);
        }
    }
    let mut edges = BTreeMap::<_, Vec<_>>::new();
    for (i, t) in triangles.iter().enumerate() {
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((i, a < b));
        }
    }
    let mut adj = vec![Vec::new(); triangles.len()];
    for e in edges.values() {
        let &[(i, a), (j, b)] = e.as_slice() else {
            return None;
        };
        adj[i].push((j, a == b));
        adj[j].push((i, a == b));
    }
    let mut seen = vec![None; triangles.len()];
    // Each disconnected piece must close independently, with positive volume.
    for start in 0..triangles.len() {
        if seen[start].is_some() {
            continue;
        }
        let mut stack = vec![(start, false)];
        let mut piece = Vec::new();
        let mut volume = 0.;
        while let Some((i, flip)) = stack.pop() {
            if let Some(prev) = seen[i] {
                if prev != flip {
                    return None;
                }
                continue;
            }
            seen[i] = Some(flip);
            if flip {
                triangles[i].swap(1, 2);
            }
            let [a, b, c] = triangles[i].map(|j| verts[j as usize]);
            volume += a.dot(b.cross(c));
            piece.push(i);
            stack.extend(adj[i].iter().map(|&(j, reverse)| (j, flip ^ reverse)));
        }
        if volume < 0. {
            for i in piece {
                triangles[i].swap(1, 2);
            }
        }
    }
    let form = bim_core::fitted::FittedForm {
        vertices: verts,
        triangles,
    };
    let body = form.solid(&bim_core::Shape::Linear(axis.clone())).ok()?;
    let fraction = body.volume() / (len * width * size.z);
    if !(0.1..=1.00001).contains(&fraction) {
        return None;
    }
    Some((axis, Some(form)))
}
