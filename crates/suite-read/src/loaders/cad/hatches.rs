//! The hatches of a drawing: the outlines of the regions they fill, and the lines of their
//! patterns within those.

use acadrust::entities::hatch::{BoundaryEdge, BoundaryPathFlags, HatchPatternLine, HatchStyleType};
use acadrust::entities::{Arc, Ellipse, Hatch, LwPolyline, Spline};
use acadrust::{EntityType, Vector2, Vector3};
use glam::{DMat4, DVec3};
use opencaddocument::acadrust;

/// How many lines a pattern may take before it is left out: one that would is a grey patch.
const MAX_LINES: usize = 50_000;
/// How many crossings of its lines with the outlines are worked out at most.
const MAX_CROSSINGS: f64 = 3e7;

/// The points along a curve in the plane.
fn points(entity: EntityType) -> Vec<[f64; 2]> {
    let lines = crate::underlay::curves(&entity, &DMat4::IDENTITY).unwrap_or_default();
    let last = lines.last().map(|l| l[1]);
    lines.iter().map(|l| l[0]).chain(last).map(|p: DVec3| [p.x, p.y]).collect()
}

/// The points along an edge of an outline, in its direction.
fn edge(edge: &BoundaryEdge) -> Vec<[f64; 2]> {
    let flat = |p: &Vector2| Vector3::new(p.x, p.y, 0.0);
    match edge {
        BoundaryEdge::Line(line) => vec![[line.start.x, line.start.y], [line.end.x, line.end.y]],
        BoundaryEdge::CircularArc(arc) => {
            // (one that turns clockwise runs from minus its start to minus its end)
            let (start, end) = if arc.counter_clockwise { (arc.start_angle, arc.end_angle) } else { (-arc.end_angle, -arc.start_angle) };
            let mut round = Arc::new();
            (round.center, round.radius, round.start_angle, round.end_angle) = (flat(&arc.center), arc.radius, start, end);
            directed(points(EntityType::Arc(round)), arc.counter_clockwise)
        }
        BoundaryEdge::EllipticArc(arc) => {
            let (start, end) = if arc.counter_clockwise { (arc.start_angle, arc.end_angle) } else { (-arc.end_angle, -arc.start_angle) };
            let mut round = Ellipse::from_center_axes(flat(&arc.center), flat(&arc.major_axis_endpoint), arc.minor_axis_ratio);
            (round.start_parameter, round.end_parameter) = (start, end);
            directed(points(EntityType::Ellipse(round)), arc.counter_clockwise)
        }
        BoundaryEdge::Spline(curve) => {
            let mut spline = Spline::new();
            (spline.degree, spline.knots) = (curve.degree, curve.knots.clone());
            spline.control_points = curve.control_points.iter().map(|p| Vector3::new(p.x, p.y, 0.0)).collect();
            // (the weight of a point stands in its third coordinate)
            if curve.rational { spline.weights = curve.control_points.iter().map(|p| p.z).collect(); }
            spline.fit_points = curve.fit_points.iter().map(flat).collect();
            points(EntityType::Spline(spline))
        }
        BoundaryEdge::Polyline(line) => {
            let mut path = LwPolyline::new();
            for p in &line.vertices { path.add_point_with_bulge(Vector2::new(p.x, p.y), p.z); }
            path.is_closed = true;
            points(EntityType::LwPolyline(path))
        }
    }
}

fn directed(mut points: Vec<[f64; 2]>, forward: bool) -> Vec<[f64; 2]> {
    if !forward { points.reverse(); }
    points
}

/// The outlines of what a hatch fills, in its plane: even-odd, by the way it treats islands.
pub(super) fn outlines(hatch: &Hatch) -> Vec<Vec<[f64; 2]>> {
    let outer = |flags: &BoundaryPathFlags| flags.is_external() || flags.is_outermost();
    let marked = hatch.paths.iter().any(|path| outer(&path.flags));
    hatch.paths.iter()
        // one that ignores its islands fills its outside whole
        .filter(|path| hatch.style != HatchStyleType::Ignore || !marked || outer(&path.flags))
        .map(|path| {
            let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
            let mut edges: Vec<Vec<[f64; 2]>> = path.edges.iter().map(edge).filter(|points| points.len() > 1).collect();
            // each edge goes on where the last one ended, whichever way it is stored
            if let [first, second, ..] = &mut edges[..] {
                let near = |p: [f64; 2]| far(p, second[0]).min(far(p, second[second.len() - 1]));
                if near(first[0]) < near(first[first.len() - 1]) { first.reverse(); }
            }
            let mut outline: Vec<[f64; 2]> = Vec::new();
            for mut points in edges {
                if let Some(&end) = outline.last() {
                    if far(end, points[points.len() - 1]) < far(end, points[0]) { points.reverse(); }
                }
                outline.extend(points);
            }
            outline.dedup();
            outline
        })
        .filter(|outline| outline.len() > 2)
        .collect()
}

/// The lines of a pattern within the outlines; none when they are too many to tell apart.
pub(super) fn pattern(outlines: &[Vec<[f64; 2]>], families: &[HatchPatternLine]) -> Option<Vec<[[f64; 2]; 2]>> {
    let edges: Vec<[[f64; 2]; 2]> = outlines.iter().flat_map(|o| (0..o.len()).map(|k| [o[k], o[(k + 1) % o.len()]])).collect();
    let mut out = Vec::new();
    for family in families {
        let (sin, cos) = family.angle.sin_cos();
        // along the lines and square to them, from the point the first runs through
        let along = |p: [f64; 2]| (p[0] - family.base_point.x) * cos + (p[1] - family.base_point.y) * sin;
        let across = |p: [f64; 2]| (p[1] - family.base_point.y) * cos - (p[0] - family.base_point.x) * sin;
        let apart = family.offset.y * cos - family.offset.x * sin;
        let slip = family.offset.x * cos + family.offset.y * sin;
        let (low, high) = edges.iter().map(|e| across(e[0])).fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)));
        if !(low.is_finite() && high.is_finite() && apart.is_finite() && slip.is_finite() && family.angle.is_finite()) { continue; }
        let (first, last) = if apart.abs() < 1e-12 { (0.0, 0.0) } else {
            let (a, b) = (low / apart, high / apart);
            (a.min(b).ceil(), a.max(b).floor())
        };
        if (last - first + 1.0).max(0.0) * edges.len() as f64 > MAX_CROSSINGS { return None; }
        let dashes: Vec<f64> = family.dash_lengths.iter().copied().filter(|d| d.is_finite()).collect();
        let round: f64 = dashes.iter().map(|d| d.abs()).sum();
        let mut k = first;
        while k <= last {
            // (a hair beside a corner that lies on the line, so that it is crossed once)
            let level = k * apart + apart.abs().max(1e-9) * 1e-7;
            let mut crossings: Vec<f64> = edges.iter().filter_map(|[a, b]| {
                let (p, q) = (across(*a), across(*b));
                ((p > level) != (q > level)).then(|| along(*a) + (along(*b) - along(*a)) * (level - p) / (q - p))
            }).collect();
            crossings.sort_by(f64::total_cmp);
            let point = |t: f64| [
                family.base_point.x + t * cos - k * apart * sin,
                family.base_point.y + t * sin + k * apart * cos,
            ];
            for span in crossings.chunks_exact(2) {
                let (from, to) = (span[0], span[1]);
                if dashes.is_empty() || round <= 0.0 {
                    out.push([point(from), point(to)]);
                } else {
                    if (to - from) / round * dashes.len() as f64 > MAX_LINES as f64 { return None; }
                    // the dashes start anew at the point of the line, that slips along with each
                    let mut at = k * slip + ((from - k * slip) / round).floor() * round;
                    while at < to {
                        for dash in &dashes {
                            // a dot is a very short dash
                            let long = if *dash == 0.0 { round * 0.01 } else { *dash };
                            let (a, b) = (at.max(from), (at + long).min(to));
                            if long > 0.0 && b > a { out.push([point(a), point(b)]); }
                            at += dash.abs();
                        }
                    }
                }
                if out.len() > MAX_LINES { return None; }
            }
            k += 1.0;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family(angle: f64, offset: [f64; 2], dashes: &[f64]) -> HatchPatternLine {
        HatchPatternLine { angle, base_point: Vector2::new(0.0, 0.0), offset: Vector2::new(offset[0], offset[1]), dash_lengths: dashes.to_vec() }
    }

    fn length(lines: &[[[f64; 2]; 2]]) -> f64 { lines.iter().map(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1])).sum() }

    #[test]
    fn the_lines_of_a_pattern_stop_at_the_outline_and_at_a_hole() {
        let square = |low: f64, high: f64| vec![[low, low], [high, low], [high, high], [low, high]];
        // lines a metre apart from half a metre up in a square of 10 with a hole of 4
        let mut lying = family(0.0, [0.0, 1.0], &[]);
        lying.base_point.y = 0.5;
        let lines = pattern(&[square(0.0, 10.0), square(3.0, 7.0)], &[lying]).unwrap();
        assert_eq!(lines.len(), 6 + 2 * 4);
        assert!((length(&lines) - (100.0 - 16.0)).abs() < 1e-4, "{}", length(&lines));
        assert!(lines.iter().flatten().all(|p| !(p[0] > 3.01 && p[0] < 6.99 && p[1] > 3.0 && p[1] < 7.0)));
        // standing ones, a dash of 2 and a gap of 3
        let mut standing = family(std::f64::consts::FRAC_PI_2, [-1.0, 0.0], &[2.0, -3.0]);
        standing.base_point.x = 0.5;
        let lines = pattern(&[square(0.0, 10.0)], &[standing]).unwrap();
        assert_eq!(lines.len(), 20);
        assert!((length(&lines) - 40.0).abs() < 1e-4);
        // one too dense to draw is none
        assert!(pattern(&[square(0.0, 10.0)], &[family(0.0, [0.0, 1e-5], &[])]).is_none());
    }

    #[test]
    fn an_outline_of_edges_stored_either_way_is_one_loop() {
        // half a disc: a line over its flat side, and its arc turning clockwise
        let line = |a: [f64; 2], b: [f64; 2]| BoundaryEdge::Line(acadrust::entities::hatch::LineEdge { start: Vector2::new(a[0], a[1]), end: Vector2::new(b[0], b[1]) });
        for (from, to) in [([-1.0, 0.0], [1.0, 0.0]), ([1.0, 0.0], [-1.0, 0.0])] {
            let mut path = acadrust::entities::hatch::BoundaryPath::external();
            path.edges.push(line(from, to));
            // from the left over the top to the right
            path.edges.push(BoundaryEdge::CircularArc(acadrust::entities::hatch::CircularArcEdge {
                center: Vector2::new(0.0, 0.0), radius: 1.0, start_angle: -std::f64::consts::PI, end_angle: 0.0, counter_clockwise: false,
            }));
            let mut hatch = Hatch::solid();
            hatch.paths.push(path);
            let outlines = outlines(&hatch);
            let area = super::super::super::polygon::region(&outlines);
            let area: f64 = area.1.iter().map(|t| t.map(|k| area.0[k as usize])).map(|[a, b, c]| ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0).sum();
            assert!((area - std::f64::consts::FRAC_PI_2).abs() < 0.01, "{area}");
            assert!(outlines[0].iter().all(|p| p[1] > -1e-9));
        }
    }
}
