//! What a click of a tool lands on, each kind switched on or off at the right of the status bar:
//! the ends and corners of elements, the middles of their lines, the grid lines' ends and
//! crossings, the nearest point on a line, straight on from the last point, and whole
//! centimetres. The faces of the elements are lines and corners to land on as their axes are: a
//! wall drawn, moved or copied meets the side of another wall, of a column or of a stair.

use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use glam::DVec2;

pub use crate::app::kinds::modeller::snaps::Snap;

pub use crate::app::kinds::modeller::snaps::{parse_angle, parse_step, squared, AngleSettings, AxisHold};

pub use crate::app::kinds::modeller::snaps::Snaps;

/// Point `c` of the line from `a` to `b`, on whole centimetres as a free click is (`round`): a
/// line along x or y keeps its own coordinate and the other one is rounded, so the point is whole
/// in the project; a skew line is measured in whole centimetres from `a`. Never off the line.
pub fn on_whole_cm(a: DVec2, b: DVec2, c: DVec2, round: bool) -> DVec2 {
    let d = b - a;
    let long = d.length();
    if !round || long < 1e-9 {
        return c;
    }
    let whole = |v: f64, lo: f64, hi: f64| {
        let r = (v * 100.0).round() / 100.0;
        if r < lo.min(hi) - 1e-9 || r > lo.max(hi) + 1e-9 { v } else { r }
    };
    if d.x.abs() < 1e-9 {
        DVec2::new(c.x, whole(c.y, a.y, b.y))
    } else if d.y.abs() < 1e-9 {
        DVec2::new(whole(c.x, a.x, b.x), c.y)
    } else {
        let along = ((c - a).dot(d) / long * 100.0).round() / 100.0;
        a + d / long * along.clamp(0.0, long)
    }
}

/// Where on a line seen from `a` to `b` on the screen (0 to 1) the cursor at `at` is nearest, and
/// how many pixels off; none for a line seen on its end.
pub fn along_on_screen(at: (f32, f32), a: (f32, f32), b: (f32, f32)) -> Option<(f64, f32)> {
    use bim_core::predicates::{along_segment, to_segment};
    ((b.0 - a.0).hypot(b.1 - a.1) >= 1e-3).then(|| (along_segment(at, a, b), to_segment(at, a, b) as f32))
}

#[easy_ext::ext(SnapsExt)]
pub impl App {
    /// The lines a click can land on (in plan): the axes of walls, members and curtain walls, the
    /// edges of slabs and the grid lines.
    fn snap_lines(&self) -> Vec<(DVec2, DVec2)> {
        self.snap_lines_except(bim_core::ElementId(0))
    }

    fn snap_lines_except(&self, except: bim_core::ElementId) -> Vec<(DVec2, DVec2)> {
        let grid = self.modeller.model.grid;
        let mut lines = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            match e.shape_in_project(&grid) {
                Shape::Linear(l) => lines.push((l.start.truncate(), l.end.truncate())),
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => lines.push((start, end)),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) => {
                    let n = outline.len();
                    lines.extend((0..n).map(|k| (outline[k], outline[(k + 1) % n])));
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape, .. }, .. }) => match shape {
                    bim_core::StairShape::Run { path, .. } => lines.extend(path.windows(2).map(|w| (w[0], w[1]))),
                    bim_core::StairShape::Outline { outline, .. } => {
                        let n = outline.len();
                        lines.extend((0..n).map(|k| (outline[k], outline[(k + 1) % n])));
                    }
                    bim_core::StairShape::Spiral { centre, foot, .. } => lines.push((centre, foot)),
                },
                Shape::System(s) => lines.push((s.start, s.end)),
                Shape::Point(_) | Shape::Connection(_) => {}
            }
        }
        lines.extend(self.shown_grid_courses().into_iter().filter(|c| !c.is_curved()).map(|c| (c.start, c.end)));
        lines.retain(|(a, b)| (*b - *a).length_squared() > 1e-12);
        lines
    }

    /// What stands upright and is round (piles, round columns): its centre and radius in plan, its
    /// foot and its top. Not element `except`.
    fn rounds_except(&self, except: bim_core::ElementId) -> Vec<(DVec2, f64, f64, f64)> {
        let grid = self.modeller.model.grid;
        self.modeller
            .model
            .iter()
            .filter(|e| e.id != except)
            .filter_map(|e| {
                let Shape::Linear(l) = e.shape_in_project(&grid) else { return None };
                if (l.end - l.start).truncate().length() > 1e-9 {
                    return None;
                }
                let (axes, _) = bim_core::element::linear_axes(&l).ok()?;
                let (centre, radius) = round_of(l.profile.profile().ok()?.outer())?;
                let centre = (axes.origin + axes.x * centre.x + axes.y * centre.y).truncate();
                Some((centre, radius, l.start.z.min(l.end.z), l.start.z.max(l.end.z)))
            })
            .collect()
    }

    /// The faces of the elements as a click can land on them, in plan: the outline of each as a
    /// closed ring. Both sides and both ends of a wall and of a standing system (as thick as
    /// all its layers), the outline of a column's profile (the rectangle that holds it when it
    /// is round or has many corners), both sides and both ends of a beam, a duct or a pipe, the
    /// sides of every flight of a stair, and the footprint of an object. A floor's edges are
    /// lines to land on already. Not those of element `except`. With each ring the heights of
    /// the element's foot and of its top: in a view with perspective the top of a wall is what
    /// the cursor points at, and it does not lie over its foot on the screen.
    fn face_outlines_except(&self, except: bim_core::ElementId) -> Vec<(Vec<DVec2>, f64, f64)> {
        let grid = self.modeller.model.grid;
        let mut rings: Vec<(Vec<DVec2>, f64, f64)> = Vec::new();
        // the rectangle from `a` to `b` that reaches `lo` to its right and `hi` to its left
        let band = |a: DVec2, b: DVec2, lo: f64, hi: f64| -> Option<Vec<DVec2>> {
            let left = (b - a).try_normalize()?.perp();
            (hi - lo > 1e-9).then(|| vec![a + left * lo, b + left * lo, b + left * hi, a + left * hi])
        };
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            match e.shape_in_project(&grid) {
                Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => {
                    let half = p.total_thickness() / 2.0;
                    rings.extend(band(start, end, -half, half).map(|r| (r, base, base + height)));
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, height, shape, .. }, .. }) => match shape {
                    bim_core::StairShape::Run { path, width, .. } => rings.extend(path.windows(2).filter_map(|w| band(w[0], w[1], -width / 2.0, width / 2.0)).map(|r| (r, base, base + height))),
                    bim_core::StairShape::Outline { outline, .. } => rings.push((outline, base, base + height)),
                    bim_core::StairShape::Spiral { centre, foot, .. } => {
                        let round = (0..32).map(|k| centre + glam::DVec2::from_angle(k as f64 * std::f64::consts::TAU / 32.0).rotate(foot - centre)).collect();
                        rings.push((round, base, base + height));
                    }
                },
                Shape::Planar(_) => {}
                // a standing system: from the face of its innermost layer to that of its outermost
                // (a layer's offset is to the exterior, which is to the right of its line)
                Shape::System(s) if !s.lies() => {
                    let own = s.member.y.max(s.panel) / 2.0;
                    let (inner, outer) = s.system_type.iter().flat_map(|t| &t.layers).fold((-own, own), |(lo, hi), l| (lo.min(l.offset - l.depth() / 2.0), hi.max(l.offset + l.depth() / 2.0)));
                    rings.extend(band(s.start, s.end, -outer, -inner).map(|r| (r, s.base, s.base + s.height)));
                }
                Shape::System(_) => {}
                Shape::Linear(l) => {
                    let (Ok((axes, _)), Ok(profile)) = (bim_core::element::linear_axes(&l), l.profile.profile()) else { continue };
                    let outer = profile.outer();
                    let (lo, hi) = outer.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                    let plan = |p: DVec2| (axes.origin + axes.x * p.x + axes.y * p.y).truncate();
                    if (l.end - l.start).truncate().length() < 1e-9 {
                        // upright: its profile as it stands
                        let simple = outer.len() <= 16;
                        let ring: Vec<DVec2> = if simple { outer.iter().map(|p| plan(*p)).collect() } else { [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)].map(plan).to_vec() };
                        rings.push((ring, l.start.z.min(l.end.z), l.start.z.max(l.end.z)));
                    } else {
                        // along its line: as wide as its profile is across it (its x lies level)
                        let (foot, top) = (l.start.z.min(l.end.z) + lo.y, l.start.z.max(l.end.z) + hi.y);
                        rings.extend(band(l.start.truncate(), l.end.truncate(), lo.x.min(-hi.x), hi.x.max(-lo.x)).map(|r| (r, foot, top)));
                    }
                }
                Shape::Point(p) => {
                    let (sin, cos) = p.rotation.sin_cos();
                    let (along, across) = (DVec2::new(cos, sin), DVec2::new(-sin, cos));
                    let (w, d) = (p.size.x / 2.0, p.size.y / 2.0);
                    if w > 1e-9 && d > 1e-9 {
                        let at = p.at.truncate();
                        rings.push((vec![at - along * w - across * d, at + along * w - across * d, at + along * w + across * d, at - along * w + across * d], p.at.z, p.at.z + p.size.z));
                    }
                }
                Shape::Connection(_) => {}
            }
        }
        // what the floor plan shown draws: a wall of a file open beside the project (a Revit or
        // an IFC file) has no axis here, but the plan cuts it, and the lines of that cut are its
        // faces. Each is a line to land on, with its ends and its middle.
        if let Some(cut) = self.shown_view().filter(|v| self.document.plan(v).is_some()).and_then(|v| self.cuts.get(v)) {
            let z = self.work_plane().0;
            let point = |q: &[f32; 2]| DVec2::new(q[0] as f64, q[1] as f64);
            rings.extend(crate::drawing::drawn(cut).map(|[a, b]| (point(a), point(b))).filter(|(a, b)| a.distance_squared(*b) > 1e-8).map(|(a, b)| (vec![a, b], z, z)));
        }
        rings
    }

    /// The sides of [`SnapsExt::face_outlines_except`] as lines to land on, each with the heights
    /// of its element's foot and top.
    fn face_lines_except(&self, except: bim_core::ElementId) -> Vec<(DVec2, DVec2, f64, f64)> {
        let mut lines: Vec<(DVec2, DVec2, f64, f64)> = self.face_outlines_except(except).iter().flat_map(|(ring, foot, top)| (0..ring.len()).map(|k| (ring[k], ring[(k + 1) % ring.len()], *foot, *top)).collect::<Vec<_>>()).collect();
        lines.retain(|(a, b, _, _)| (*b - *a).length_squared() > 1e-12);
        lines
    }

    /// Every grid line a click can land on, in plan: those of the modelled project, and those
    /// the view shows of the files open beside it (a Revit or an IFC file's own grids), but not
    /// those of a model that is switched off. A line of the project that the view shows too is
    /// there once.
    fn shown_grid_courses(&self) -> Vec<bim_core::Course> {
        let mut lines: Vec<bim_core::Course> = self.modeller.model.grids().iter().map(|g| g.course()).collect();
        let Some(scene) = self.model.as_ref().filter(|_| self.grids_shown()) else { return lines };
        // the grids of several models stand in the order of the models, each model's together
        let off: Vec<bool> = self.models.iter().flat_map(|e| std::iter::repeat(!e.visible).take(e.model.project.grids.len())).collect();
        let off = if off.len() == scene.project.grids.len() { off } else { Vec::new() };
        for (i, g) in scene.project.grids.iter().enumerate() {
            if off.get(i).copied().unwrap_or(false) {
                continue;
            }
            let (course, a, b) = (g.course(), g.course().start, g.course().end);
            // (a file's grid is kept in single precision: within a millimetre is the same line)
            let same = |l: &bim_core::Course| ((l.start.distance(a) < 1e-3 && l.end.distance(b) < 1e-3) || (l.start.distance(b) < 1e-3 && l.end.distance(a) < 1e-3)) && l.at(0.5).distance(course.at(0.5)) < 2e-3;
            if !lines.iter().any(same) {
                lines.push(course);
            }
        }
        lines
    }

    /// The curved grid lines a click can land on, in the short straight pieces they are drawn in;
    /// a point on one of them is put on the arc itself by [`SnapsExt::on_curved_grid`].
    fn curved_grid_pieces(&self) -> Vec<(DVec2, DVec2)> {
        self.shown_grid_courses().into_iter().filter(|c| c.is_curved()).flat_map(|c| c.points().windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()).collect()
    }

    /// Point `p`, on the arc of a curved grid line where it lies within two millimetres of one.
    fn on_curved_grid(&self, p: DVec2) -> DVec2 {
        self.shown_grid_courses()
            .into_iter()
            .filter(|c| c.is_curved())
            .map(|c| c.at(c.nearest(p)))
            .find(|q| q.distance(p) < 2e-3)
            .unwrap_or(p)
    }
}

/// Two snaps whose points lie within this many pixels of the cursor's distance to the nearer are
/// told apart by their priority, not by which is a hair nearer.
pub const TIE_PIXELS: f32 = 1.0;

/// The snap to take of the candidates within reach: the one nearest the cursor (the pixels it lies
/// off); of those within [`TIE_PIXELS`] of the nearest, the one of the highest priority.
pub fn best_snap<T: Copy>(candidates: impl IntoIterator<Item = (T, Snap, f32)>) -> Option<(T, Snap, f32)> {
    let all: Vec<(T, Snap, f32)> = candidates.into_iter().collect();
    let nearest = all.iter().map(|c| c.2).min_by(f32::total_cmp)?;
    // (the first of equals stays: `min_by_key` keeps the first it finds)
    all.into_iter().filter(|c| c.2 <= nearest + TIE_PIXELS).min_by(|a, b| a.1.priority().cmp(&b.1.priority()).then(a.2.total_cmp(&b.2)))
}

/// The circle an outline of many short sides goes round; none for one that is not round.
pub(crate) fn round_of(outline: &[DVec2]) -> Option<(DVec2, f64)> {
    if outline.len() < 12 {
        return None;
    }
    let centre = outline.iter().sum::<DVec2>() / outline.len() as f64;
    let radius = outline.iter().map(|p| p.distance(centre)).fold(0.0, f64::max);
    (radius > 1e-6 && outline.iter().all(|p| (p.distance(centre) - radius).abs() < radius * 1e-3)).then_some((centre, radius))
}

/// Where the two lines from `from` that just touch a circle meet it; none from inside it.
pub(crate) fn tangent_points(from: DVec2, centre: DVec2, radius: f64) -> Option<[DVec2; 2]> {
    let away = from - centre;
    let far = away.length();
    if far <= radius * (1.0 + 1e-9) {
        return None;
    }
    let (cos, out) = (radius / far, away / far);
    let sin = (1.0 - cos * cos).sqrt();
    Some([1.0, -1.0].map(|side| centre + (out * cos + out.perp() * (sin * side)) * radius))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_is_measured_to_a_line_as_it_is_seen_and_not_to_one_seen_on_its_end() {
        assert_eq!(along_on_screen((30.0, 14.0), (10.0, 10.0), (50.0, 10.0)), Some((0.5, 4.0)));
        assert_eq!(along_on_screen((7.0, 6.0), (10.0, 10.0), (50.0, 10.0)), Some((0.0, 5.0)));
        assert_eq!(along_on_screen((10.0, 10.0), (10.0, 10.0), (10.0, 10.0005)), None);
    }

    #[test]
    fn the_nearest_candidate_wins_and_the_priority_settles_a_tie() {
        assert_eq!(best_snap::<u8>([]), None);
        // clearly nearer wins, whatever its kind
        assert_eq!(best_snap([(1, Snap::Grid, 2.0), (2, Snap::End, 6.0)]).map(|c| c.0), Some(1));
        // within a pixel of each other: the end goes before the nearest point of a line
        assert_eq!(best_snap([(1, Snap::Line, 3.0), (2, Snap::End, 3.6)]).map(|c| c.0), Some(2));
        // and the crossing before the grid, however the candidates are listed
        assert_eq!(best_snap([(1, Snap::Grid, 4.0), (2, Snap::Intersection, 4.0)]).map(|c| c.0), Some(2));
        assert_eq!(best_snap([(2, Snap::Intersection, 4.0), (1, Snap::Grid, 4.0)]).map(|c| c.0), Some(2));
        // a tie is of the nearest and what lies within a pixel of it, not a chain of near ones
        assert_eq!(best_snap([(1, Snap::Grid, 4.0), (2, Snap::Middle, 4.9), (3, Snap::End, 5.8)]).map(|c| c.0), Some(2));
    }

    #[test]
    fn a_tangent_touches_the_circle_square_to_its_radius() {
        let (from, centre) = (DVec2::new(5.0, 0.0), DVec2::ZERO);
        let points = tangent_points(from, centre, 3.0).unwrap();
        for p in points {
            assert!((p.length() - 3.0).abs() < 1e-12 && (p - from).dot(p).abs() < 1e-9, "{p}");
        }
        assert!((points[0] - points[1]).length() > 1.0);
        assert!(tangent_points(DVec2::new(1.0, 0.0), centre, 3.0).is_none(), "from inside there is none");
        let ring: Vec<DVec2> = (0..32).map(|k| DVec2::from_angle(f64::from(k) * std::f64::consts::TAU / 32.0) * 0.25 + DVec2::new(1.0, 2.0)).collect();
        let (centre, radius) = round_of(&ring).unwrap();
        assert!(centre.distance(DVec2::new(1.0, 2.0)) < 1e-9 && (radius - 0.25).abs() < 1e-9);
        let square: Vec<DVec2> = (0..16).map(|k| DVec2::new(f64::from(k % 4), f64::from(k / 4))).collect();
        assert!(round_of(&square).is_none());
    }

    #[test]
    fn the_priorities_follow_the_order_of_the_kinds_of_point() {
        let order = [Snap::End, Snap::Middle, Snap::Center, Snap::Intersection, Snap::Perpendicular, Snap::Tangent, Snap::Line, Snap::Grid];
        assert!(order.windows(2).all(|w| w[0].priority() < w[1].priority()), "{order:?}");
        // the labels of the switches, and so of the marks, differ
        let names: std::collections::HashSet<_> = Snap::ALL.iter().map(|s| s.label(openaec_ui::Language::Dutch)).collect();
        assert_eq!(names.len(), Snap::ALL.len());
    }
}
