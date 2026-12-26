//! The solids, regions, bodies and surfaces of a DWG or DXF drawing. Their exact geometry is a
//! stream of its own (text up to the 2004 drawing, binary after that) that the codec takes apart
//! into records; these are put as the records of a boundary representation that the library for
//! mechanical parts makes triangles of. A face it cannot make is left out and counted.

use glam::DVec3;
use inventor_read::brep::{Brep, End, Record, Tok};
use inventor_read::tess::{self, Options};
use opencaddocument::acadrust::entities::acis::*;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// The faces of the bodies of one drawing entity, in its own units.
#[derive(Default)]
pub struct Solid {
    pub points: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The faces that are left out.
    pub missing: usize,
}

pub fn solid(document: &SatDocument) -> Solid {
    let brep = records(document);
    let mut out = Solid::default();
    let mut used = HashSet::new();
    for body in brep.bodies() {
        let (faces, stats) = tess::body(&brep, body, &Options::default(), &mut used);
        out.missing += stats.faces - stats.tessellated.min(stats.faces);
        for face in faces {
            let sound = face.positions.iter().chain(&face.normals).flatten().all(|v| v.is_finite()) && face.normals.len() == face.positions.len();
            let Some(base) = u32::try_from(out.points.len()).ok().filter(|base| sound && base.checked_add(face.positions.len() as u32).is_some()) else {
                out.missing += 1;
                continue;
            };
            out.points.extend(face.positions.iter().copied().map(DVec3::from_array));
            out.normals.extend(face.normals.iter().copied().map(DVec3::from_array));
            out.triangles.extend(face.triangles.iter().map(|t| t.map(|k| base + k)));
        }
    }
    out
}

fn position(p: (f64, f64, f64)) -> Tok {
    Tok::Pos([p.0, p.1, p.2])
}

fn vector(p: (f64, f64, f64)) -> Tok {
    Tok::Vec([p.0, p.1, p.2])
}

fn sense(sense: Sense) -> Tok {
    if sense == Sense::Reversed { Tok::False } else { Tok::True }
}

/// The records of the document with the fields the triangulation reads, whatever the version of
/// the stream they come from.
fn records(document: &SatDocument) -> Brep {
    let at: HashMap<i32, i32> = document.records.iter().enumerate().map(|(k, record)| (record.index, k as i32)).collect();
    let to = |p: SatPointer| Tok::Ptr(at.get(&p.0).copied().unwrap_or(-1));
    let none = Tok::Ptr(-1);
    let transforms = document.records.iter().filter(|r| r.entity_type == "transform").count();
    let records = document
        .records
        .iter()
        .map(|record| {
            // attribute, number, history
            let mut fields = vec![none.clone(), Tok::Int(-1), none.clone()];
            let mut name = record.entity_type.as_str();
            if let Some(body) = SatBody::from_record(record) {
                name = "body";
                fields.extend([to(body.lump()), none.clone(), to(body.transform())]);
            } else if let Some(lump) = SatLump::from_record(record) {
                name = "lump";
                fields.extend([to(lump.next_lump()), to(lump.shell())]);
            } else if let Some(shell) = SatShell::from_record(record) {
                name = "shell";
                fields.extend([to(shell.next_shell()), none.clone(), to(shell.face())]);
            } else if let Some(face) = SatFace::from_record(record) {
                name = "face";
                fields.extend([to(face.next_face()), to(face.first_loop()), none.clone(), none.clone(), to(face.surface()), sense(face.sense())]);
            } else if let Some(ring) = SatLoop::from_record(record) {
                name = "loop";
                fields.extend([to(ring.next_loop()), to(ring.first_coedge())]);
            } else if let Some(coedge) = SatCoedge::from_record(record) {
                name = "coedge";
                fields.extend([to(coedge.next()), to(coedge.prev()), to(coedge.partner()), to(coedge.edge()), sense(coedge.sense())]);
            } else if let Some(edge) = SatEdge::from_record(record) {
                name = "edge";
                let [from, until] = interval(document, &edge);
                fields.extend([to(edge.start_vertex()), Tok::Real(from), to(edge.end_vertex()), Tok::Real(until), to(edge.coedge()), to(edge.curve()), sense(edge.sense())]);
            } else if let Some(vertex) = SatVertex::from_record(record) {
                name = "vertex";
                fields.extend([to(vertex.edge()), Tok::Int(0), to(vertex.point())]);
            } else if let Some(point) = SatPoint::from_record(record) {
                fields.push(position(point.position()));
            } else if let Some(transform) = SatTransform::from_record(record) {
                let (rows, shift, scale) = if transforms == 1 {
                    document.placement()
                } else {
                    let row = |r: (f64, f64, f64)| [r.0, r.1, r.2];
                    ([row(transform.row0()), row(transform.row1()), row(transform.row2())], row(transform.translation()), transform.scale())
                };
                fields.extend(rows.map(Tok::Vec));
                fields.extend([Tok::Vec(shift), Tok::Real(scale)]);
            } else if let Some(line) = SatStraightCurve::from_record(record) {
                fields.extend([position(line.root_point()), vector(line.direction())]);
            } else if let Some(ellipse) = SatEllipseCurve::from_record(record) {
                fields.extend([position(ellipse.center()), vector(ellipse.normal()), vector(ellipse.major_axis()), Tok::Real(ellipse.ratio())]);
            } else if let Some(curve) = SatIntCurve::from_record(record) {
                name = "intcurve-curve";
                fields.push(Tok::True);
                fields.extend(spline_curve(document, record, &curve).unwrap_or_default());
            } else if let Some(plane) = SatPlaneSurface::from_record(record) {
                fields.extend([position(plane.root_point()), vector(plane.normal()), vector(plane.u_direction())]);
            } else if let Some(cone) = SatConeSurface::from_record(record) {
                fields.extend([position(cone.center()), vector(cone.axis()), vector(cone.major_axis()), Tok::Real(cone.ratio())]);
                fields.extend([Tok::True, Tok::True, Tok::Real(cone.sin_half_angle()), Tok::Real(cone.cos_half_angle())]);
            } else if let Some(sphere) = SatSphereSurface::from_record(record) {
                fields.extend([position(sphere.center()), Tok::Real(sphere.radius()), vector(sphere.u_direction()), vector(sphere.pole())]);
            } else if let Some(torus) = SatTorusSurface::from_record(record) {
                fields.extend([position(torus.center()), vector(torus.normal()), Tok::Real(torus.major_radius()), Tok::Real(torus.minor_radius()), vector(torus.u_direction())]);
            } else if let Some(spline) = SatSplineSurface::from_record(record) {
                name = "spline-surface";
                fields.push(sense(spline.sense()));
                fields.extend(spline.bspline(document).and_then(|s| spline_surface(&s)).unwrap_or_default());
            }
            Record { name: name.to_owned(), fields }
        })
        .collect();
    Brep { version: 22800, header_strings: Vec::new(), mm_per_unit: 1.0, records, end: End::EndRecord, definitions: Vec::new() }
}

/// The part of its curve an edge runs over. A drawing of before 2004 does not store it: it is
/// the part between the two vertices.
fn interval(document: &SatDocument, edge: &SatEdge) -> [f64; 2] {
    let stored = [edge.start_param(), edge.end_param()];
    if stored[0] != stored[1] {
        return stored;
    }
    let corner = |p: SatPointer| {
        let vertex = SatVertex::from_record(document.resolve(p)?)?;
        let (x, y, z) = SatPoint::from_record(document.resolve(vertex.point())?)?.position();
        Some(DVec3::new(x, y, z))
    };
    let along = || {
        let record = document.resolve(edge.curve())?;
        let backward = edge.sense() == Sense::Reversed;
        if let Some(ellipse) = SatEllipseCurve::from_record(record) {
            let v = |(x, y, z): (f64, f64, f64)| DVec3::new(x, y, z);
            let (centre, major) = (v(ellipse.center()), v(ellipse.major_axis()));
            let minor = v(ellipse.normal()).normalize_or_zero().cross(major) * ellipse.ratio();
            let angle = |p: DVec3| ((p - centre).dot(minor) / minor.length_squared()).atan2((p - centre).dot(major) / major.length_squared());
            let (from, until) = (angle(corner(edge.start_vertex())?), angle(corner(edge.end_vertex())?));
            let (from, until) = if backward { (-from, -until) } else { (from, until) };
            let turn = (until - from).rem_euclid(TAU);
            // the same corner at both ends: all the way round
            let turn = if !(1e-9..TAU - 1e-9).contains(&turn) { TAU } else { turn };
            return (from.is_finite() && turn.is_finite()).then_some([from, from + turn]);
        }
        let (degree, knots, _) = SatIntCurve::from_record(record)?.bspline_in(document)?;
        let (low, high) = (*knots.get(degree)?, *knots.get(knots.len().checked_sub(degree + 1)?)?);
        Some(if backward { [-high, -low] } else { [low, high] })
    };
    along().unwrap_or(stored)
}

/// A knot vector as values with their multiplicity, the outermost knot at either end left out.
fn knots(full: &[f64], out: &mut Vec<Tok>) -> Option<i32> {
    let mut runs: Vec<(f64, i32)> = Vec::new();
    for &knot in full.get(1..full.len().checked_sub(1)?)? {
        match runs.last_mut() {
            Some((value, times)) if *value == knot => *times += 1,
            _ => runs.push((knot, 1)),
        }
    }
    out.extend(runs.iter().flat_map(|(value, times)| [Tok::Real(*value), Tok::Int(*times)]));
    i32::try_from(runs.len()).ok()
}

fn points(points: &[[f64; 4]], rational: bool, out: &mut Vec<Tok>) {
    for p in points {
        out.extend(p[..3].iter().map(|v| Tok::Real(v / p[3])));
        out.extend(rational.then_some(Tok::Real(p[3])));
    }
}

fn definition(kind: &str, rational: bool, body: Vec<Tok>) -> Vec<Tok> {
    let mut out = vec![Tok::Open, Tok::Id(kind.into()), Tok::Id(if rational { "nurbs" } else { "nubs" }.into())];
    out.extend(body);
    out.push(Tok::Close);
    out
}

fn spline_curve(document: &SatDocument, record: &SatRecord, curve: &SatIntCurve) -> Option<Vec<Tok>> {
    let (degree, mut full, mut net) = curve.bspline_in(document)?;
    // a curve that is used backward runs over the negative of its parameters
    if record.token_sense(1) == Sense::Reversed {
        full = full.iter().rev().map(|knot| -knot).collect();
        net.reverse();
    }
    let rational = net.iter().any(|p| p[3] != 1.0);
    let mut values = Vec::new();
    let count = knots(&full, &mut values)?;
    let mut body = vec![Tok::Int(i32::try_from(degree).ok()?), Tok::Enum(i32::from(curve.is_closed_in(document))), Tok::Int(count)];
    body.extend(values);
    points(&net, rational, &mut body);
    Some(definition("exact_int_cur", rational, body))
}

fn spline_surface(surface: &SatBSplineSurface) -> Option<Vec<Tok>> {
    let closure = |name: &Option<String>| Tok::Enum(match name.as_deref() { Some("closed") => 1, Some("periodic") => 2, _ => 0 });
    let mut values = Vec::new();
    let counts = [knots(&surface.u_knots, &mut values)?, knots(&surface.v_knots, &mut values)?];
    let mut body = vec![Tok::Int(i32::try_from(surface.degree_u).ok()?), Tok::Int(i32::try_from(surface.degree_v).ok()?)];
    body.extend(surface.rational.then(|| Tok::Id("both".into())));
    body.extend([closure(&surface.u_closure), closure(&surface.v_closure), Tok::Enum(0), Tok::Enum(0)]);
    body.extend(counts.map(Tok::Int));
    body.extend(values);
    points(&surface.control_points, surface.rational, &mut body);
    Some(definition("exact_spl_sur", surface.rational, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size of the box round the solid, and its volume (positive when the faces look out).
    fn measure(solid: &Solid) -> (DVec3, f64) {
        let low = solid.points.iter().copied().fold(DVec3::INFINITY, DVec3::min);
        let high = solid.points.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
        let volume = solid.triangles.iter().map(|t| {
            let [a, b, c] = t.map(|k| solid.points[k as usize]);
            a.dot(b.cross(c)) / 6.0
        }).sum();
        (high - low, volume)
    }

    #[test]
    fn a_box_a_wedge_and_a_cylinder_are_closed_and_have_their_volume() {
        let pi = std::f64::consts::PI;
        for (what, document, size, volume) in [
            ("box", primitives::build_box([1.0, 2.0, 3.0], 4.0, 5.0, 6.0), DVec3::new(4.0, 5.0, 6.0), 120.0),
            ("wedge", primitives::build_wedge([0.0; 3], 4.0, 5.0, 6.0), DVec3::new(4.0, 5.0, 6.0), 60.0),
            ("cylinder", primitives::build_cylinder([0.0; 3], 2.0, 10.0), DVec3::new(4.0, 4.0, 10.0), 40.0 * pi),
        ] {
            // from the records, and written as text and as binary and read again
            let text = SatDocument::parse(&document.to_sat_string()).unwrap();
            let binary = SabReader::read(&SabWriter::write(&document)).unwrap();
            for (form, document) in [("records", &document), ("text", &text), ("binary", &binary)] {
                let solid = solid(document);
                let (extent, held) = measure(&solid);
                assert_eq!(solid.missing, 0, "{what} from {form}");
                assert!((extent - size).abs().max_element() < 0.02 * size.max_element(), "{what} from {form}: {extent}");
                assert!((held - volume).abs() < 0.01 * volume, "{what} from {form}: {held}");
            }
        }
    }

    /// In a drawing of before 2004 an edge does not say which part of its circle it is.
    #[test]
    fn an_edge_without_an_interval_is_the_part_between_its_corners() {
        let mut document = primitives::build_cylinder([0.0; 3], 2.0, 10.0);
        for record in document.records.iter_mut().filter(|record| record.entity_type == "edge") {
            for slot in [2, 4] {
                record.tokens[slot] = SatToken::Float(0.0);
            }
        }
        let solid = solid(&document);
        let (extent, held) = measure(&solid);
        assert_eq!(solid.missing, 0);
        assert!((extent - DVec3::new(4.0, 4.0, 10.0)).abs().max_element() < 0.05, "{extent}");
        assert!((held - 40.0 * std::f64::consts::PI).abs() < 2.0, "{held}");
    }
}
