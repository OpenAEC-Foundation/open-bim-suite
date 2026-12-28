//! Small pictures of what the kernel makes where elements meet: a connector of the catalogue on
//! its example ([`crate::connector::picture`]), and any other connection between two members or
//! two walls ([`connection`]). For a list to pick from.

use crate::element::{ConnectionDef, ConnectionKind, Element, ElementId, LinearDef, LinearRole, PartSolid, PlanarDef, PlanarForm, Shape};
use crate::{LineJoin, Model, ProfileDef, Refusal, TileGrid};
use bim_library::joint::Material;
use bim_library::ProfileShape;
use glam::{DVec2, DVec3};

/// Which way is right and which is up in a picture seen from `out`.
pub(crate) fn across(out: DVec3) -> (DVec3, DVec3) {
    let right = DVec3::Z.cross(out).normalize();
    (right, out.cross(right))
}

/// `parts` seen from `out`, `size` × `size` in RGBA on a clear ground, framed round what lies
/// between `lo` and `hi` (right and up). The first `members` of them are what is joined.
pub(crate) fn draw(parts: &[PartSolid], members: usize, out: DVec3, (lo, hi): (DVec2, DVec2), size: usize) -> Result<Vec<u8>, Refusal> {
    // twice as fine, brought down at the end
    let n = 2 * size;
    let (right, up) = across(out);
    let (mid, scale) = ((lo + hi) / 2.0, n as f64 / ((hi - lo).max_element() * 1.7));
    let mut depth = vec![f64::NEG_INFINITY; n * n];
    // which part, and which way its face looks: where either changes there is an edge
    let mut seen: Vec<(u32, DVec3)> = vec![(0, DVec3::ZERO); n * n];
    let mut colour = vec![[0u8; 3]; n * n];
    let light = (out * 0.6 + up * 0.7 + right * -0.35).normalize();
    for (id, part) in parts.iter().enumerate() {
        let member = id < members;
        let base: [f64; 3] = match (part.class, part.material.as_deref().unwrap_or("")) {
            ("IfcFastener", _) => [214.0, 96.0, 40.0],
            (crate::connector::BOLT, "hardwood") => [120.0, 78.0, 44.0],
            (crate::connector::BOLT, _) => [70.0, 74.0, 84.0],
            (_, "timber") => [222.0, 184.0, 134.0],
            (_, "hardwood") => [150.0, 100.0, 60.0],
            (_, "concrete") => [196.0, 197.0, 194.0],
            (_, crate::precast::IN_SITU) => [138.0, 148.0, 156.0],
            (_, "grout") => [170.0, 166.0, 156.0],
            (_, "rubber") => [60.0, 60.0, 64.0],
            (_, "aluminium") => [168.0, 190.0, 206.0],
            _ if member => [186.0, 196.0, 208.0],
            _ => [92.0, 132.0, 184.0],
        };
        let mesh = crate::mesh::Mesh::of(&part.solid)?;
        for t in mesh.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| mesh.positions[t[k] as usize])) {
            let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            if normal.dot(out) <= 0.0 {
                continue;
            }
            let p = t.map(|c| DVec2::new((c.dot(right) - mid.x) * scale + n as f64 / 2.0, n as f64 / 2.0 - (c.dot(up) - mid.y) * scale));
            let z = t.map(|c| c.dot(out));
            let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
            if area.abs() < 1e-9 {
                continue;
            }
            let shade = 0.55 + 0.45 * normal.dot(light).max(0.0);
            let rgb = base.map(|c| (c * shade).round().clamp(0.0, 255.0) as u8);
            let (a, b) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            let clampi = |v: f64| v.clamp(0.0, n as f64) as usize;
            for y in clampi(a.y)..clampi(b.y.ceil()) {
                for x in clampi(a.x)..clampi(b.x.ceil()) {
                    let q = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                    let w1 = (q - p[0]).perp_dot(p[2] - p[0]) / area;
                    let w2 = (p[1] - p[0]).perp_dot(q - p[0]) / area;
                    if w1 < 0.0 || w2 < 0.0 || w1 + w2 > 1.0 {
                        continue;
                    }
                    let deep = z[0] + w1 * (z[1] - z[0]) + w2 * (z[2] - z[0]);
                    let i = y * n + x;
                    if deep > depth[i] {
                        depth[i] = deep;
                        seen[i] = (id as u32 + 1, normal);
                        colour[i] = rgb;
                    }
                }
            }
        }
    }
    let mut image = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut cover) = ([0u32; 3], 0u32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = (2 * y + dy) * n + 2 * x + dx;
                let edge = [(1usize, 0usize), (0, 1)].iter().any(|(ax, ay)| {
                    let (bx, by) = (2 * x + dx + ax, 2 * y + dy + ay);
                    bx < n && by < n && (seen[by * n + bx].0 != seen[i].0 || seen[by * n + bx].1.dot(seen[i].1) < 0.8 && seen[i].0 != 0)
                });
                if seen[i].0 != 0 || edge {
                    cover += 1;
                    let c = if edge { [40, 44, 52] } else { colour[i] };
                    (0..3).for_each(|k| sum[k] += u32::from(c[k]));
                }
            }
            let c = sum.map(|v| v.checked_div(cover).unwrap_or(0) as u8);
            image.extend([c[0], c[1], c[2], (cover * 255 / 4) as u8]);
        }
    }
    Ok(image)
}

/// A picture of connection `kind` (with `line` between two walls) on an example of its own:
/// members of `of`, or runs of the service a fitting is for. `None` for one that joins nothing.
pub fn connection(kind: &ConnectionKind, line: LineJoin, of: Material, size: usize) -> Result<Option<Vec<u8>>, Refusal> {
    pictured(kind, line, &[], of, size)
}

/// A picture of the connection made of `steps`, on members of `of`.
pub fn of_steps(steps: &[bim_library::steps::Step], of: Material, size: usize) -> Result<Option<Vec<u8>>, Refusal> {
    pictured(&ConnectionKind::Steps, LineJoin::default(), steps, of, size)
}

fn pictured(kind: &ConnectionKind, line: LineJoin, steps: &[bim_library::steps::Step], of: Material, size: usize) -> Result<Option<Vec<u8>>, Refusal> {
    if let ConnectionKind::Joint(j) = kind {
        return crate::connector::picture(j, size).map(Some);
    }
    if *kind == ConnectionKind::Apart {
        return Ok(None);
    }
    // what is joined is as large as its plate and its bolts ask
    let mut refused = Refusal::Degenerate;
    for depth in [0.3, 0.45, 0.65, 0.9] {
        match example(kind, line, steps, of, depth) {
            Ok((parts, members)) => {
                let out = DVec3::new(0.62, -0.74, if line.finish.is_some() { 1.1 } else { 0.5 }).normalize();
                let half = match kind {
                    _ if line.finish.is_some() => 0.55,
                    ConnectionKind::Mitre | ConnectionKind::Butt | ConnectionKind::ButtToProfile => 0.5,
                    ConnectionKind::Bend(_) | ConnectionKind::Tee(_) | ConnectionKind::Transition(_) | ConnectionKind::Coupling(_) | ConnectionKind::Cut => 0.5,
                    // (one run, and what closes it is thin)
                    ConnectionKind::Cap(_) => 0.3,
                    _ => 0.35 + depth / 2.0,
                };
                let frame = DVec2::splat(half);
                return draw(&parts, members, out, (-frame, frame), size).map(Some);
            }
            Err(why) => refused = why,
        }
    }
    Err(refused)
}

/// The bodies of an example of connection `kind`: what it joins first, and how many those are.
fn example(kind: &ConnectionKind, line: LineJoin, steps: &[bim_library::steps::Step], of: Material, depth: f64) -> Result<(Vec<PartSolid>, usize), Refusal> {
    let long = 1.6;
    let v = DVec3::new;
    let named = |name: &str, shape| ProfileDef::Catalogue { designation: name.into(), shape };
    let role = match kind {
        ConnectionKind::Bend(b) => b.role,
        ConnectionKind::Tee(t) => t.role,
        ConnectionKind::Transition(t) => t.role,
        ConnectionKind::Cap(c) => c.role,
        ConnectionKind::Coupling(c) => c.role,
        _ => LinearRole::Member,
    };
    let run = |by: f64| match role {
        LinearRole::Duct => named("duct", ProfileShape::Rhs { h: 0.2 * by, b: 0.32 * by, t: 0.004, r_out: 0.0, r_in: 0.0 }),
        LinearRole::Pipe => named("pipe", ProfileShape::Chs { d: 0.2 * by, t: 0.01 }),
        _ => named("tray", ProfileShape::U { h: 0.3 * by, b: 0.1, tw: 0.004, tf: 0.004, r: 0.0, slope: 0.0 }),
    };
    let steel = |h: f64, b: f64| named("I", ProfileShape::I { h, b, tw: 0.012, tf: 0.02, r: 0.015, slope: 0.0 });
    let (post, beam) = match of {
        Material::Steel => (steel(0.3, 0.3), steel(depth, 0.17)),
        Material::Timber => (ProfileDef::Rectangle { width: 0.2, height: 0.2 }, ProfileDef::Rectangle { width: 0.12, height: depth }),
        Material::Precast => (ProfileDef::Rectangle { width: 0.3, height: 0.3 }, ProfileDef::Rectangle { width: 0.25, height: depth }),
    };
    // (away from the project's origin, where one tile ends and the next begins)
    let at = DVec3::splat(20.0);
    let member = |start: DVec3, end: DVec3, profile: &ProfileDef, roll| Shape::Linear(LinearDef { start: start + at, end: end + at, profile: profile.clone(), roll, role });
    let wall = |start: DVec2, end: DVec2, thickness| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: start + at.truncate(), end: end + at.truncate(), base: at.z - 0.4, height: 0.8 }, thickness, openings: Vec::new(), build_up: None });
    let (first, second) = match kind {
        // (a bevel at its usual distance leaves a square corner as it is: it shows on a sharp one)
        _ if line.finish == Some(crate::EdgeFinish::Bevel) => (wall(DVec2::new(-long, 0.0), DVec2::ZERO, 0.2), Some(wall(DVec2::ZERO, DVec2::from_angle(0.75 * std::f64::consts::PI) * long, 0.2))),
        _ if line.finish.is_some() => (wall(DVec2::new(-long, 0.0), DVec2::ZERO, 0.2), Some(wall(DVec2::ZERO, DVec2::new(0.0, long), 0.2))),
        // a pipe through a wall
        ConnectionKind::Cut => (
            member(v(0.0, -0.6, 0.0), v(0.0, 0.6, 0.0), &named("pipe", ProfileShape::Chs { d: 0.2, t: 0.01 }), 0.0),
            Some(wall(DVec2::new(-0.45, 0.0), DVec2::new(0.45, 0.0), 0.2)),
        ),
        ConnectionKind::Bend(_) => (member(v(-long, 0.0, 0.0), DVec3::ZERO, &run(1.0), 0.0), Some(member(DVec3::ZERO, v(0.0, long, 0.0), &run(1.0), 0.0))),
        ConnectionKind::Tee(_) => (member(v(-long, 0.0, 0.0), v(long, 0.0, 0.0), &run(1.0), 0.0), Some(member(DVec3::ZERO, v(0.0, -long, 0.0), &run(0.8), 0.0))),
        ConnectionKind::Transition(_) => (member(v(-long, 0.0, 0.0), DVec3::ZERO, &run(1.3), 0.0), Some(member(DVec3::ZERO, v(long, 0.0, 0.0), &run(0.8), 0.0))),
        ConnectionKind::Coupling(_) => (member(v(-long, 0.0, 0.0), DVec3::ZERO, &run(1.0), 0.0), Some(member(DVec3::ZERO, v(long, 0.0, 0.0), &run(1.0), 0.0))),
        ConnectionKind::Cap(_) => (member(v(-long, 0.0, 0.0), v(0.1, 0.0, 0.0), &run(1.0), 0.0), None),
        ConnectionKind::Mitre => (member(v(-long, 0.0, 0.0), DVec3::ZERO, &beam, 0.0), Some(member(DVec3::ZERO, v(0.0, long, 0.0), &beam, 0.0))),
        ConnectionKind::Splice(_) => (member(v(-long, 0.0, 0.0), DVec3::ZERO, &beam, 0.0), Some(member(DVec3::ZERO, v(long, 0.0, 0.0), &beam, 0.0))),
        ConnectionKind::BasePlate(_) => (
            member(v(-0.45, 0.0, -0.25), v(0.45, 0.0, -0.25), &ProfileDef::Rectangle { width: 0.8, height: 0.5 }, 0.0),
            Some(member(DVec3::ZERO, v(0.0, 0.0, long), &post, 0.0)),
        ),
        // a beam on the flange of a post, or into its web
        _ => {
            let turn = if *kind == ConnectionKind::ButtToProfile { 0.0 } else { std::f64::consts::FRAC_PI_2 };
            (member(v(0.0, 0.0, -long), v(0.0, 0.0, long), &post, turn), Some(member(DVec3::ZERO, v(long, 0.0, 0.0), &beam, 0.0)))
        }
    };
    let concrete = matches!(kind, ConnectionKind::BasePlate(_));
    let mut model = Model::new(TileGrid::default());
    let mut add = |shape: Shape| -> Result<ElementId, Refusal> {
        let grid = model.grid;
        model.add(Element::in_project(&grid, "example", None, shape))
    };
    let a = add(first)?;
    let b = second.map(&mut add).transpose()?.unwrap_or(a);
    let joint = add(Shape::Connection(ConnectionDef { line, steps: steps.to_vec(), ..ConnectionDef::new(*kind, a, b) }))?;
    let mut parts = Vec::new();
    for id in [a, b].into_iter().take(if a == b { 1 } else { 2 }) {
        let material = match of {
            _ if concrete && id == a || line.finish.is_some() || *kind == ConnectionKind::Cut && id == b => Some("concrete"),
            Material::Timber => Some("timber"),
            Material::Precast => Some("concrete"),
            Material::Steel => None,
        };
        parts.extend(model.evaluate(id)?.into_iter().map(|p| PartSolid { class: p.class, solid: p.solid.translated(-at), material: material.map(String::from) }));
    }
    let members = parts.len();
    parts.extend(model.evaluate(joint)?.into_iter().map(|p| PartSolid { class: p.class, solid: p.solid.translated(-at), material: p.material }));
    Ok((parts, members))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_of_the_library_has_a_picture_that_shows_its_own_parts() {
        use crate::join::{BasePlate, Bend, BendMake, Cap, Coupling, EndPlate, FinPlate, Tee, TeeMake, Transition};
        let plain = LineJoin::default();
        let line = |finish| LineJoin { finish: Some(finish), ..LineJoin::default() };
        let pipe = LinearRole::Pipe;
        let mut kinds = vec![
            (ConnectionKind::Butt, plain),
            (ConnectionKind::ButtToProfile, plain),
            (ConnectionKind::Mitre, plain),
            (ConnectionKind::Cut, plain),
            (ConnectionKind::EndPlate(EndPlate::default()), plain),
            (ConnectionKind::FinPlate(FinPlate::default()), plain),
            (ConnectionKind::Splice(EndPlate::default()), plain),
            (ConnectionKind::BasePlate(BasePlate::default()), plain),
            (ConnectionKind::Butt, line(crate::EdgeFinish::Square)),
            (ConnectionKind::Mitre, line(crate::EdgeFinish::Mitre)),
            (ConnectionKind::Mitre, line(crate::EdgeFinish::Bevel)),
            (ConnectionKind::Mitre, line(crate::EdgeFinish::Lap)),
        ];
        for role in [LinearRole::Duct, pipe, LinearRole::CableTray] {
            kinds.extend([ConnectionKind::Bend(Bend::of(role)), ConnectionKind::Tee(Tee::of(role)), ConnectionKind::Transition(Transition::of(role)), ConnectionKind::Cap(Cap::of(role)), ConnectionKind::Coupling(Coupling::of(role))].map(|k| (k, plain)));
        }
        kinds.push((ConnectionKind::Bend(Bend { make: BendMake::Mitre, ..Bend::of(pipe) }), plain));
        kinds.extend(TeeMake::ALL.into_iter().skip(1).map(|make| (ConnectionKind::Tee(Tee { make, ..Tee::of(LinearRole::Duct) }), plain)));
        let mut seen: Vec<Vec<u8>> = Vec::new();
        for (kind, line) in kinds {
            let picture = connection(&kind, line, Material::Steel, 48).unwrap_or_else(|why| panic!("{kind:?}: {why:?}")).expect("a picture");
            assert_eq!(picture.len(), 48 * 48 * 4);
            let drawn = picture.chunks_exact(4).filter(|p| p[3] > 0).count();
            assert!(drawn > 300, "{kind:?}: {drawn} pixels");
            assert!(!seen.contains(&picture), "{kind:?} looks like another");
            seen.push(picture);
        }
        assert_eq!(connection(&ConnectionKind::Apart, plain, Material::Steel, 48), Ok(None));
    }
}
