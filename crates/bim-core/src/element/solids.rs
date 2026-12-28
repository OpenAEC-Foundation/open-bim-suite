//! The solids of the base elements: of a linear member, a point, a wall or a slab with its layers
//! and openings, and the parts of a system.

use super::*;

/// The IFC class of a linear member running along `axis` (see [`LinearKind::of_axis`]).
pub fn linear_class(axis: DVec3) -> &'static str {
    LinearKind::of_axis(axis).ifc_class()
}

/// A solid of an element and the IFC class of what it is (a curtain wall's members and panels have
/// classes of their own), and what it is made of when that is known (a material key of the
/// project's library).
#[derive(Debug, Clone, PartialEq)]
pub struct PartSolid {
    pub class: &'static str,
    pub solid: Solid,
    pub material: Option<String>,
}

/// The frame of a linear element: at its start, `z` along it, the profile's `x` square to it
/// (horizontal, or the project's x for a vertical member), turned by `roll`; and its length.
pub fn linear_axes(l: &LinearDef) -> Result<(Axes, f64), Refusal> {
    let axis = l.end - l.start;
    let length = axis.length();
    if !positive(length) {
        return Err(Refusal::ZeroLength);
    }
    let z = axis / length;
    let x = if z.z.abs() > 1.0 - 1e-12 { DVec3::X } else { DVec3::Z.cross(z).normalize() };
    let (sin, cos) = l.roll.sin_cos();
    let x = x * cos + z.cross(x) * sin;
    Ok((Axes::new(l.start, x, z)?, length))
}

/// The planes across a linear element at its two ends.
pub fn square_ends(axes: &Axes, length: f64) -> (Plane, Plane) {
    (Plane { point: axes.origin, normal: -axes.z }, Plane { point: axes.origin + axes.z * length, normal: axes.z })
}

/// The solid of a linear element between end planes (its own square ends where `None`).
pub fn linear_solid(l: &LinearDef, start: Option<Plane>, end: Option<Plane>) -> Result<Solid, Refusal> {
    let (axes, length) = linear_axes(l)?;
    let (s, e) = square_ends(&axes, length);
    Solid::sweep_between(&l.profile.profile()?, &axes, start.unwrap_or(s), end.unwrap_or(e))
}

/// The solid of a point element.
pub fn point_solid(p: &PointDef) -> Result<Solid, Refusal> {
    if !positive(p.size.z) {
        return Err(Refusal::NotPositive);
    }
    let (sin, cos) = p.rotation.sin_cos();
    let axes = Axes::new(p.at, DVec3::new(cos, sin, 0.0), DVec3::Z)?;
    Solid::extrude(&Profile::rectangle(p.size.x, p.size.y)?, &axes, p.size.z)
}

/// Where a run of a building service connects to an appliance or a terminal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Connector {
    pub at: DVec3,
    /// The way a run leaves it (a unit vector).
    pub out: DVec3,
    /// The kind of run it takes.
    pub role: LinearRole,
    /// The service it is of; with none it takes the service of its appliance (the two sides of a
    /// pump or a valve).
    pub service: Option<Service>,
    /// The diameter of its stub.
    pub size: f64,
}

/// How far a connector's stub stands out of its appliance.
pub const STUB: f64 = 0.04;

impl PointRole {
    /// Its connectors in the box of its element: where (across the width and the depth from
    /// −0.5 to 0.5, up the height from 0 to 1), the way out, and what connects.
    pub(super) fn connections(self) -> &'static [([f64; 3], [f64; 3], LinearRole, Option<Service>)] {
        use LinearRole::{CableTray, Duct, Pipe};
        const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];
        const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];
        const BACK: [f64; 3] = [0.0, 1.0, 0.0];
        const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
        const UP: [f64; 3] = [0.0, 0.0, 1.0];
        match self {
            PointRole::Object | PointRole::Railing | PointRole::CastIn => &[],
            // a cable comes to an outlet from the wall behind it (power or data: as the outlet
            // is of), to a light from above
            PointRole::Outlet => &[([0.0, 0.5, 0.5], BACK, CableTray, None)],
            PointRole::Light | PointRole::Board => &[([0.0, 0.0, 1.0], UP, CableTray, Some(Service::Power))],
            PointRole::Radiator => &[([-0.5, 0.0, 0.1], LEFT, Pipe, Some(Service::HeatingSupply)), ([0.5, 0.0, 0.1], RIGHT, Pipe, Some(Service::HeatingReturn))],
            PointRole::Boiler => &[
                ([-0.36, 0.0, 0.0], DOWN, Pipe, Some(Service::HeatingSupply)),
                ([-0.18, 0.0, 0.0], DOWN, Pipe, Some(Service::HotWater)),
                ([0.0, 0.0, 0.0], DOWN, Pipe, Some(Service::Gas)),
                ([0.18, 0.0, 0.0], DOWN, Pipe, Some(Service::ColdWater)),
                ([0.36, 0.0, 0.0], DOWN, Pipe, Some(Service::HeatingReturn)),
                ([0.0, 0.0, 1.0], UP, Duct, Some(Service::ExhaustAir)),
            ],
            PointRole::HeatPump => &[([-0.25, 0.5, 0.2], BACK, Pipe, Some(Service::HeatingSupply)), ([0.25, 0.5, 0.2], BACK, Pipe, Some(Service::HeatingReturn))],
            PointRole::FloorDrain => &[([0.0, 0.0, 0.0], DOWN, Pipe, Some(Service::Waste))],
            PointRole::Switch => &[([0.0, 0.5, 0.5], BACK, CableTray, Some(Service::Power))],
            PointRole::Thermostat | PointRole::Sensor => &[([0.0, 0.5, 0.5], BACK, CableTray, Some(Service::Data))],
            // (fed as the other appliances are, and with what reports to it)
            PointRole::Controller => &[([-0.25, 0.0, 1.0], UP, CableTray, Some(Service::Power)), ([0.25, 0.0, 1.0], UP, CableTray, Some(Service::Data))],
            PointRole::Sprinkler => &[([0.0, 0.0, 1.0], UP, Pipe, Some(Service::FireWater))],
            PointRole::Pump | PointRole::Valve | PointRole::Meter => &[([-0.5, 0.0, 0.5], LEFT, Pipe, None), ([0.5, 0.0, 0.5], RIGHT, Pipe, None)],
            PointRole::Fan | PointRole::Damper | PointRole::FireDamper | PointRole::Silencer => &[([-0.5, 0.0, 0.5], LEFT, Duct, None), ([0.5, 0.0, 0.5], RIGHT, Duct, None)],
            PointRole::AirHandlingUnit => &[
                ([-0.5, -0.25, 0.5], LEFT, Duct, Some(Service::ReturnAir)),
                ([-0.5, 0.25, 0.5], LEFT, Duct, Some(Service::ExhaustAir)),
                ([0.5, 0.25, 0.5], RIGHT, Duct, Some(Service::SupplyAir)),
            ],
            PointRole::AirTerminal => &[([0.0, 0.0, 1.0], UP, Duct, None)],
            PointRole::Sanitary => &[
                ([-0.25, 0.5, 0.8], BACK, Pipe, Some(Service::ColdWater)),
                ([0.25, 0.5, 0.8], BACK, Pipe, Some(Service::HotWater)),
                ([0.0, 0.5, 0.2], BACK, Pipe, Some(Service::Waste)),
            ],
            PointRole::Tank => &[([0.5, 0.0, 0.1], RIGHT, Pipe, Some(Service::ColdWater)), ([0.0, 0.0, 1.0], UP, Pipe, Some(Service::HotWater))],
        }
    }
}

impl PointDef {
    /// Its connectors: where the runs of the building services connect to it, by its role. A
    /// door, a window or an object has none.
    pub fn connectors(&self) -> Vec<Connector> {
        self.connectors_as(&[])
    }

    /// Its connectors when its type has `own` ones; with none, those of its role.
    pub fn connectors_as(&self, own: &[TypeConnector]) -> Vec<Connector> {
        if self.opening.is_some() {
            return Vec::new();
        }
        let (sin, cos) = self.rotation.sin_cos();
        // (mirrored, what is at its right is at its left)
        let hand = if self.mirrored { -1.0 } else { 1.0 };
        let turned = |v: DVec3| DVec3::new(hand * v.x * cos - v.y * sin, hand * v.x * sin + v.y * cos, v.z);
        if !own.is_empty() {
            return own
                .iter()
                .map(|c| {
                    let (at, out) = c.placed(self.size.to_array());
                    let service = c.service.as_deref().and_then(Service::of_key);
                    Connector { at: self.at + turned(DVec3::from_array(at)), out: turned(DVec3::from_array(out)), role: LinearRole::of_library(c.role), service, size: c.size }
                })
                .collect();
        }
        self.role
            .connections()
            .iter()
            .map(|(at, out, role, service)| {
                let out = DVec3::from_array(*out);
                // the stub fits the face it stands on
                let face = [self.size.x, self.size.y, self.size.z].into_iter().zip(out.to_array()).filter(|(_, o)| o.abs() < 0.5).map(|(s, _)| s).fold(f64::INFINITY, f64::min);
                let widest: f64 = if *role == LinearRole::Duct { 0.25 } else { 0.04 };
                Connector { at: self.at + turned(DVec3::from_array(*at) * self.size), out: turned(out), role: *role, service: *service, size: widest.min(0.6 * face) }
            })
            .collect()
    }
}

/// The stubs of a point element's connectors: a short round piece standing out of it at each.
pub(super) fn stub_solids(p: &PointDef, own: &[TypeConnector]) -> Vec<Solid> {
    p.connectors_as(own)
        .into_iter()
        .filter_map(|c| {
            let across = if c.out.z.abs() > 0.5 { DVec3::X } else { DVec3::Z };
            let axes = Axes::new(c.at, across, c.out).ok()?;
            Solid::extrude(&Profile::circle(c.size).ok()?, &axes, STUB).ok()
        })
        .collect()
}

/// How wide the members of a door or window frame are, how deep at least, and how thick a pane.
pub const FRAME_WIDTH: f64 = 0.06;
pub const FRAME_DEPTH: f64 = 0.09;
pub const PANE: f64 = 0.02;

/// The solids of a door or a window: its frame (a door has none under its leaf) and what fills
/// it, a leaf or a pane of glass (marked true). One too small for a frame is a single block, and
/// so is an object, with its connectors (`own`: those of its type, see [`PointDef::connectors_as`]).
pub fn opening_solids(p: &PointDef, own: &[TypeConnector]) -> Result<Vec<(Solid, bool)>, Refusal> {
    let (w, h, f) = (p.size.x, p.size.z, FRAME_WIDTH);
    let Some(kind) = p.opening.filter(|k| *k != OpeningKind::Void && w > 3.0 * f && h > 3.0 * f) else {
        // a block, and the stubs of its connectors when it is an appliance
        return Ok(std::iter::once(point_solid(p)?).chain(stub_solids(p, own)).map(|solid| (solid, false)).collect());
    };
    let depth = p.size.y.max(FRAME_DEPTH);
    let (sin, cos) = p.rotation.sin_cos();
    let along = DVec3::new(cos, sin, 0.0);
    // a block: its middle along the width, its foot above the sill, and its sizes
    let block = |x: f64, z: f64, size: DVec3| point_solid(&PointDef { at: p.at + along * x + DVec3::Z * z, rotation: p.rotation, size, opening: None, mirrored: false, role: Default::default() });
    let side = w / 2.0 - f / 2.0;
    let mut solids = Vec::new();
    match kind {
        // (its sides are made with its form, see `crate::void`)
        OpeningKind::Void => {}
        OpeningKind::Window => {
            solids.push((block(0.0, 0.0, DVec3::new(w, depth, f))?, false));
            solids.push((block(0.0, h - f, DVec3::new(w, depth, f))?, false));
            for x in [-side, side] {
                solids.push((block(x, f, DVec3::new(f, depth, h - 2.0 * f))?, false));
            }
            solids.push((block(0.0, f, DVec3::new(w - 2.0 * f, PANE, h - 2.0 * f))?, true));
        }
        OpeningKind::Door => {
            solids.push((block(0.0, h - f, DVec3::new(w, depth, f))?, false));
            for x in [-side, side] {
                solids.push((block(x, 0.0, DVec3::new(f, depth, h - f))?, false));
            }
            solids.push((block(0.0, 0.0, DVec3::new(w - 2.0 * f, p.size.y.min(depth), h - f))?, false));
        }
    }
    Ok(solids)
}

/// The solids of a planar element, each through all its layers: one, or one per piece of a wall
/// that openings through its whole height (or width) split.
pub fn planar_solids(p: &PlanarDef) -> Result<Vec<Solid>, Refusal> {
    if let Some(build_up) = &p.build_up {
        build_up.check()?;
    }
    let thickness = p.total_thickness();
    if !positive(thickness) {
        return Err(Refusal::NotPositive);
    }
    if let PlanarForm::Stair { base, height, risers, shape, railing } = &p.form {
        let mut solids = stair_solids(thickness, *base, *height, *risers, shape)?;
        if *railing {
            solids.extend(stair_railing(*base, *height, *risers, shape)?);
        }
        return Ok(solids);
    }
    if let Some(b) = &p.build_up {
        b.check()?;
    }
    let (profiles, axes) = planar_base(p, thickness, [0.0; 2])?;
    profiles.iter().map(|profile| Solid::extrude(profile, &axes, thickness)).collect()
}

/// The solids of a planar element with their materials: one per layer of its build-up (none for a
/// cavity), or its one solid without a material.
pub fn planar_parts(p: &PlanarDef) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
    planar_parts_extended(p, [0.0; 2])
}

/// The solids of a planar element as [`planar_parts`] makes them, a wall reaching `extend` metres
/// past its start and its end (to be cut back to its corners, see `joins`); a slab as it is.
pub fn planar_parts_extended(p: &PlanarDef, extend: [f64; 2]) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
    // a stair is its treads, of one material
    if let PlanarForm::Stair { .. } = &p.form {
        return Ok(planar_solids(p)?.into_iter().map(|solid| (None, solid)).collect());
    }
    if let Some(build_up) = &p.build_up {
        build_up.check()?;
    }
    let thickness = p.total_thickness();
    if !positive(thickness) {
        return Err(Refusal::NotPositive);
    }
    let (profiles, axes) = planar_base(p, thickness, extend)?;
    extrude_layers(p, &profiles, axes)
}

pub(crate) fn extrude_layers(p: &PlanarDef, profiles: &[Profile], axes: Axes) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
    let thickness = p.total_thickness();
    let Some(b) = &p.build_up else {
        return profiles.iter().map(|profile| Ok((None, Solid::extrude(profile, &axes, thickness)?))).collect();
    };
    b.check()?;
    let mut parts = Vec::new();
    let mut from = 0.0;
    for layer in &b.layers {
        let to = from + layer.thickness;
        if !layer.cavity {
            // a wall's layers from its exterior (its right face, at z = thickness) in; a slab's
            // from its top (at z = thickness) down
            let at = Axes::new(axes.origin + axes.z * (thickness - to), axes.x, axes.z)?;
            for profile in profiles {
                parts.push((Some(layer.material.clone()), Solid::extrude(profile, &at, layer.thickness)?));
            }
        }
        from = to;
    }
    Ok(parts)
}

/// What a planar element `thickness` thick extrudes, and the frame it extrudes in along its z: a
/// wall's elevation from its left face (reaching `extend` past its start and end), a profile per
/// piece of wall; a slab's outline from its underside.
pub(super) fn planar_base(p: &PlanarDef, thickness: f64, extend: [f64; 2]) -> Result<(Vec<Profile>, Axes), Refusal> {
    match &p.form {
        PlanarForm::Wall { start, end, base, height } => {
            let (axes, length) = wall_axes(*start, *end, *base, thickness)?;
            if !positive(*height) {
                return Err(Refusal::NotPositive);
            }
            // the openings must fit the wall itself, not only its reach past its ends
            let elevation = wall_elevation(length, *height, &p.openings)?;
            if extend == [0.0; 2] {
                return Ok((elevation, axes));
            }
            // an opening that reaches an end goes on through the reach past it
            let tol = LINEAR_TOLERANCE;
            let reach_length = length + extend[0] + extend[1];
            let shifted: Vec<Opening> = p
                .openings
                .iter()
                .map(|o| {
                    let from = if o.along <= tol { 0.0 } else { o.along + extend[0] };
                    let to = if o.along + o.width >= length - tol { reach_length } else { o.along + o.width + extend[0] };
                    Opening { along: from, width: to - from, ..*o }
                })
                .collect();
            let reach = Axes::new(axes.origin - axes.x * extend[0], axes.x, axes.z)?;
            Ok((wall_elevation(reach_length, *height, &shifted)?, reach))
        }
        PlanarForm::Slab { outline, holes, top, bulges, slope, .. } => {
            let ring = bowed(outline, bulges);
            let Some(s) = slope.filter(|s| s.angle.abs() > 1e-9 && outline.len() >= 3) else {
                let axes = Axes::new(DVec3::new(0.0, 0.0, top - thickness), DVec3::X, DVec3::Z)?;
                return Ok((vec![Profile::new(ring, holes.clone())?], axes));
            };
            if !(s.angle.abs() <= STEEPEST) {
                return Err(Refusal::NotPositive);
            }
            // the eave, and the way in from it: to the left of an outline that runs anticlockwise
            let n = outline.len();
            let (a, b) = (outline[s.edge % n], outline[(s.edge + 1) % n]);
            let along = (b - a).normalize_or_zero();
            if along == DVec2::ZERO {
                return Err(Refusal::ZeroLength);
            }
            let area: f64 = (0..n).map(|k| outline[k].perp_dot(outline[(k + 1) % n])).sum();
            let d = if area >= 0.0 { along.perp() } else { -along.perp() };
            // the plane it lies in: x up the slope, y level along the eave, z square to it
            let (sin, cos) = s.angle.sin_cos();
            let x = (d * cos).extend(sin);
            let normal = (-d * sin).extend(cos);
            let level = d.perp();
            let on = |q: &DVec2| DVec2::new((*q - a).dot(d) / cos, (*q - a).dot(level));
            let axes = Axes::new(a.extend(*top) - normal * thickness, x, normal)?;
            let profile = Profile::new(ring.iter().map(on).collect(), holes.iter().map(|h| h.iter().map(on).collect()).collect())?;
            Ok((vec![profile], axes))
        }
        // a stair is no one profile extruded (see `stair_solids`)
        PlanarForm::Stair { .. } => Err(Refusal::Degenerate),
    }
}

/// The frame of a wall's elevation: at the axis start, `thickness / 2` to its left, at `base`;
/// `x` along the axis, `y` up, `z` across to the right. And the axis length.
pub(crate) fn wall_axes(start: DVec2, end: DVec2, base: f64, thickness: f64) -> Result<(Axes, f64), Refusal> {
    let d = end - start;
    let length = d.length();
    if !positive(length) {
        return Err(Refusal::ZeroLength);
    }
    let dir = (d / length).extend(0.0);
    let right = dir.cross(DVec3::Z);
    Ok((Axes::new(start.extend(base) - right * (thickness / 2.0), dir, right)?, length))
}

/// A wall's elevation, `length` × `height`, less its openings: a profile per piece of wall that is
/// left (from the start, bottom up), each outline with the holes in it.
///
/// An opening may reach the base (a door), the top or an end, and an opening through the wall's
/// whole height (or length) splits it; what lies past the wall's edges takes nothing. An opening
/// must take something from the wall, openings must not touch, and some wall must be left.
///
/// The elevation is cut on the grid of the wall's and the openings' edges (an edge within the
/// linear tolerance of another taken onto it): each cell is wall or opening, the cells of wall that
/// share a side are one piece, and a piece's outline and holes are the sides between wall and the
/// rest, run with the wall on their left.
pub(super) fn wall_elevation(length: f64, height: f64, openings: &[Opening]) -> Result<Vec<Profile>, Refusal> {
    let tol = LINEAR_TOLERANCE;
    for o in openings {
        if !positive(o.width) || !positive(o.height) || !o.along.is_finite() || !o.sill.is_finite() {
            return Err(Refusal::NotPositive);
        }
        if o.along >= length - tol || o.along + o.width <= tol || o.sill >= height - tol || o.sill + o.height <= tol {
            return Err(Refusal::OpeningOutside);
        }
    }
    for (i, a) in openings.iter().enumerate() {
        for b in &openings[i + 1..] {
            let apart_along = a.along + a.width < b.along - tol || b.along + b.width < a.along - tol;
            let apart_up = a.sill + a.height < b.sill - tol || b.sill + b.height < a.sill - tol;
            if !apart_along && !apart_up {
                return Err(Refusal::OpeningsOverlap);
            }
        }
    }
    // the grid lines: the wall's edges and the openings' within it, near ones taken as one
    let lines = |ends: Vec<f64>, max: f64| -> Vec<f64> {
        let mut values: Vec<f64> = ends.into_iter().map(|v| v.clamp(0.0, max)).chain([0.0, max]).collect();
        values.sort_by(f64::total_cmp);
        let mut kept: Vec<f64> = Vec::new();
        for v in values {
            if kept.last().is_none_or(|k| v - k > tol) {
                kept.push(v);
            }
        }
        // the far edge is the wall's own
        if let Some(last) = kept.last_mut() {
            *last = max;
        }
        kept
    };
    let xs = lines(openings.iter().flat_map(|o| [o.along, o.along + o.width]).collect(), length);
    let ys = lines(openings.iter().flat_map(|o| [o.sill, o.sill + o.height]).collect(), height);
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    // a cell is wall unless its middle lies in an opening
    let wall = |i: usize, j: usize| {
        let (x, y) = ((xs[i] + xs[i + 1]) / 2.0, (ys[j] + ys[j + 1]) / 2.0);
        !openings.iter().any(|o| o.along < x && x < o.along + o.width && o.sill < y && y < o.sill + o.height)
    };
    let solid: Vec<Vec<bool>> = (0..nx).map(|i| (0..ny).map(|j| wall(i, j)).collect()).collect();
    let mut piece = vec![vec![usize::MAX; ny]; nx];
    let mut pieces = Vec::new();
    for i0 in 0..nx {
        for j0 in 0..ny {
            if !solid[i0][j0] || piece[i0][j0] != usize::MAX {
                continue;
            }
            // the cells of this piece, and the sides it shares with the rest, wall on their left
            let k = pieces.len();
            // ordered, so every ring starts at its lowest corner and the result is the same every time
            let mut edges: std::collections::BTreeMap<(usize, usize), (usize, usize)> = std::collections::BTreeMap::new();
            let mut stack = vec![(i0, j0)];
            piece[i0][j0] = k;
            while let Some((i, j)) = stack.pop() {
                let neighbours = [(i.checked_sub(1), Some(j)), ((i + 1 < nx).then_some(i + 1), Some(j)), (Some(i), j.checked_sub(1)), (Some(i), (j + 1 < ny).then_some(j + 1))];
                for (a, b) in neighbours {
                    if let (Some(a), Some(b)) = (a, b) {
                        if solid[a][b] && piece[a][b] == usize::MAX {
                            piece[a][b] = k;
                            stack.push((a, b));
                        }
                    }
                }
                let open = |a: Option<usize>, b: Option<usize>| !matches!((a, b), (Some(a), Some(b)) if solid[a][b]);
                let sides = [
                    (open(Some(i), j.checked_sub(1)), (i, j), (i + 1, j)),
                    (open((i + 1 < nx).then_some(i + 1), Some(j)), (i + 1, j), (i + 1, j + 1)),
                    (open(Some(i), (j + 1 < ny).then_some(j + 1)), (i + 1, j + 1), (i, j + 1)),
                    (open(i.checked_sub(1), Some(j)), (i, j + 1), (i, j)),
                ];
                for (bounds, from, to) in sides {
                    // a corner two sides leave is a pinch, which only touching openings make
                    if bounds && edges.insert(from, to).is_some() {
                        return Err(Refusal::OpeningsOverlap);
                    }
                }
            }
            // the sides run into rings: the outline counter-clockwise, holes clockwise
            let mut outer = None;
            let mut holes = Vec::new();
            while let Some((&start, _)) = edges.first_key_value() {
                let mut ring = Vec::new();
                let mut at = start;
                while let Some(next) = edges.remove(&at) {
                    ring.push(DVec2::new(xs[at.0], ys[at.1]));
                    at = next;
                }
                let area: f64 = (0..ring.len()).map(|n| ring[n].perp_dot(ring[(n + 1) % ring.len()])).sum();
                if area > 0.0 {
                    outer = Some(ring);
                } else {
                    holes.push(ring);
                }
            }
            pieces.push(Profile::new(outer.ok_or(Refusal::Degenerate)?, holes)?);
        }
    }
    if pieces.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(pieces)
}

/// The members and panels of a system, by its type when it has one ([`crate::system`]).
pub fn system_parts(s: &SystemDef) -> Result<Vec<PartSolid>, Refusal> {
    crate::system::parts(s)
}
