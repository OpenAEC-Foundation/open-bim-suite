//! Where the cursor is in a sketch: the point on its plane, the guides of the face sketched on,
//! what it snaps to and the line under it.

use super::*;

#[easy_ext::ext(SketchCursorExt)]
pub impl App {
    /// The straight line of the model under viewport point (x, y), to take over into the sketch:
    /// a side of a wall, an edge of a floor, the axis of a beam or a grid line; the nearest on the
    /// screen within reach.
    fn traceable_under(&self, x: f32, y: f32, width: f32, height: f32) -> Option<Segment> {
        let sketch = self.modeller.sketch.as_ref()?;
        let at = self.plane_point(x, y, width, height, sketch.top)?.truncate();
        let grid = self.modeller.model.grid;
        let mut lines: Vec<Segment> = Vec::new();
        // a click on a wall itself takes its face on the side clicked, whatever else lies there
        // (a grid line along its middle, the other face a pixel off): the wall nearest its middle
        let on_wall = self.modeller.model.iter().filter(|e| Some(e.id) != sketch.element).filter_map(|e| {
            let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = e.shape_in_project(&grid) else { return None };
            let (along, length) = ((end - start).try_normalize()?, (end - start).length());
            let half = p.total_thickness() / 2.0;
            let (t, off) = ((at - start).dot(along), (at - start).dot(along.perp()));
            (t >= 0.0 && t <= length && off.abs() <= half && half > 0.0).then(|| {
                let side = along.perp() * if off >= 0.0 { half } else { -half };
                (Segment::line(start + side, end + side), off.abs() / half)
            })
        });
        if let Some((face, _)) = on_wall.min_by(|a, b| a.1.total_cmp(&b.1)) {
            return Some(face);
        }
        for e in self.modeller.model.iter().filter(|e| Some(e.id) != sketch.element) {
            match e.shape_in_project(&grid) {
                Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => {
                    let Some(along) = (end - start).try_normalize() else { continue };
                    let side = along.perp() * (p.total_thickness() / 2.0);
                    lines.extend([Segment::line(start + side, end + side), Segment::line(start - side, end - side)]);
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) => {
                    let n = outline.len();
                    lines.extend((0..n).filter(|&i| bulges.get(i).copied().unwrap_or(0.0) == 0.0).map(|i| Segment::line(outline[i], outline[(i + 1) % n])));
                    for hole in &holes {
                        lines.extend((0..hole.len()).map(|i| Segment::line(hole[i], hole[(i + 1) % hole.len()])));
                    }
                }
                Shape::Linear(l) if (l.end - l.start).truncate().length() > MEET => lines.push(Segment::line(l.start.truncate(), l.end.truncate())),
                Shape::System(s) if !s.lies() => lines.push(Segment::line(s.start, s.end)),
                _ => {}
            }
        }
        lines.extend(self.modeller.model.grids().iter().map(|g| Segment { a: g.start, b: g.end, bulge: -2.0 * g.rise / g.start.distance(g.end).max(1e-9), curve: false }));
        let reach = |s: &Segment| {
            let (sx, sy) = self.on_screen(s.at(s.along(at)).extend(sketch.top), width, height)?;
            Some((sx - x).hypot(sy - y)).filter(|d| *d <= REACH)
        };
        lines.into_iter().filter(|s| s.length() > MEET).filter_map(|s| reach(&s).map(|d| (s, d))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(s, _)| s)
    }

    /// Where the cursor's ray at viewport point (x, y) meets the sketch's plane, as a point of
    /// the sketch: none where the view looks along the plane.
    fn sketch_plane_point(&self, x: f32, y: f32, width: f32, height: f32) -> Option<DVec2> {
        let sketch = self.modeller.sketch.as_ref()?;
        let (origin, normal) = if let Some(f) = sketch.face {
            (f.origin, f.along.cross(DVec3::Z))
        } else if let Some((a, gradient)) = sketch.rise {
            (a.extend(sketch.top), (-gradient).extend(1.0))
        } else {
            return self.plane_point(x, y, width, height, sketch.top).map(|p| p.truncate());
        };
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(glam::Vec3::new(nx, ny, 0.0)).as_dvec3();
        let b = inv.project_point3(glam::Vec3::new(nx, ny, 0.5)).as_dvec3();
        let d = b - a;
        if d.dot(normal).abs() < 1e-9 * d.length() {
            return None;
        }
        let t = (origin - a).dot(normal) / d.dot(normal);
        let hit = a + d * t;
        (t >= 0.0).then(|| match sketch.face {
            Some(f) => DVec2::new((hit - origin).dot(f.along), hit.z - origin.z),
            None => hit.truncate(),
        })
    }

    /// What stands and lies in the face of the wall whose profile is open: the corners near it (as
    /// points of the sketch), and the lines plumb and level that a point lands on, each with the
    /// place it is at and the stretch it runs over. The grid lines that cross the face, the levels,
    /// and the edges of what stands within [`BESIDE`] of it.
    fn face_guides(&self, face: Face, except: ElementId) -> FaceGuides {
        let snaps = self.modeller.snaps;
        let (origin, along) = (face.origin.truncate(), face.along.truncate());
        let mut guides = FaceGuides::default();
        const ALL: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);
        if snaps.grid {
            for course in self.shown_grid_courses() {
                let points = course.points();
                for w in points.windows(2) {
                    let (a, r) = (w[0], w[1] - w[0]);
                    let across = along.perp_dot(r);
                    // (a straight one runs on past its ends, a curved one only as far as it goes)
                    let on = |s: f64| !course.is_curved() || (0.0..=1.0).contains(&s);
                    if across.abs() <= 1e-6 * r.length() || !on((a - origin).perp_dot(along) / across) {
                        continue;
                    }
                    guides.plumb.push(((a - origin).perp_dot(r) / across, ALL));
                }
            }
        }
        if snaps.line {
            guides.level.extend(self.document.levels().iter().map(|l| (l.elevation - face.origin.z, ALL)));
        }
        let mut rings = super::super::snaps::SnapsExt::face_outlines_except(self, except);
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            if let Shape::Planar(p) = e.shape_in_project(&self.modeller.model.grid) {
                let thick = p.total_thickness();
                if let bim_core::element::PlanarForm::Slab { outline, top, .. } = p.form {
                    rings.push((outline, top - thick, top));
                }
            }
        }
        for (ring, foot, top) in rings {
            let (foot, top) = (foot - face.origin.z, top - face.origin.z);
            // (how far along the face, how far off it)
            let there: Vec<(f64, f64)> = ring.iter().map(|q| ((*q - origin).dot(along), (*q - origin).perp_dot(along))).collect();
            // it crosses the face, or a side of it is near
            let (lo, hi) = there.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (_, off)| (lo.min(*off), hi.max(*off)));
            if lo > BESIDE || hi < -BESIDE {
                continue;
            }
            for k in 0..there.len() {
                let (a, b) = (there[k], there[(k + 1) % there.len()]);
                if snaps.line {
                    let run = (a.0.min(b.0), a.0.max(b.0));
                    guides.level.extend([(foot, run), (top, run)]);
                }
                if a.1.abs() <= BESIDE {
                    if snaps.line {
                        guides.plumb.push((a.0, (foot, top)));
                    }
                    if snaps.end {
                        guides.corners.extend([DVec2::new(a.0, foot), DVec2::new(a.0, top)]);
                    }
                }
                // where the side goes through the face
                if a.1 * b.1 < 0.0 {
                    let at = a.0 + (b.0 - a.0) * a.1 / (a.1 - b.1);
                    if snaps.line {
                        guides.plumb.push((at, (foot, top)));
                    }
                    if snaps.end {
                        guides.corners.extend([DVec2::new(at, foot), DVec2::new(at, top)]);
                    }
                }
            }
        }
        guides
    }

    /// Where a click at viewport point (x, y) lands in the sketch: on a point of the sketch or of
    /// another element near the cursor, else on the sketch's plane, rounded; and with Shift
    /// held, straight on from the last point of the line being drawn.
    fn sketch_point(&self, x: f32, y: f32, width: f32, height: f32, but: Option<DVec2>) -> Option<DVec2> {
        let sketch = self.modeller.sketch.as_ref()?;
        // (of a drag: the points that do not move with it, where they were, so a point brought onto
        // another stays there)
        let own: Vec<DVec2> = match sketch.held.as_ref().or(sketch.moving.as_ref().map(|m| &m.drag)).filter(|_| but.is_some()) {
            Some(drag) => drag.before.iter().flat_map(|s| [s.a, s.b]).filter(|p| !drag.targets.iter().chain(&drag.with).any(|t| t.distance(*p) <= MEET)).collect(),
            None => sketch.points().into_iter().filter(|p| but.is_none_or(|b| b.distance(*p) > MEET)).collect(),
        };
        // a floor's sketch takes the points of other elements too, in plan; a wall's its own
        let others: Vec<DVec2> = if sketch.face.is_none() { self.snap_points_except(sketch.element.unwrap_or(ElementId(0))).into_iter().map(|q| q.truncate()).collect() } else { Vec::new() };
        // in plan the model is there to draw to: the corners of the faces of its elements and the
        // middles of their sides, seen at the element's foot or at its top (with perspective the
        // top of a wall does not lie over its foot)
        let plan = sketch.face.is_none();
        let except = sketch.element.unwrap_or(ElementId(0));
        let mut guides = sketch.face.map(|face| self.face_guides(face, except)).unwrap_or_default();
        // a point that is dragged also lands level with and plumb to the others
        if but.is_some() && (self.modeller.snaps.ortho || self.modeller.snaps.line) {
            guides.plumb.extend(own.iter().map(|p| (p.x, (f64::NEG_INFINITY, f64::INFINITY))));
            guides.level.extend(own.iter().map(|p| (p.y, (f64::NEG_INFINITY, f64::INFINITY))));
        }
        let level = sketch.lift(DVec2::ZERO).z;
        let seen = |q: DVec2, heights: [f64; 3]| heights.into_iter().filter_map(|z| self.on_screen(q.extend(z), width, height)).map(|s| (s.0 - x).hypot(s.1 - y)).min_by(f32::total_cmp);
        let mut corners: Vec<(DVec2, f32)> = Vec::new();
        if plan && (self.modeller.snaps.end || self.modeller.snaps.middle) {
            for (ring, foot, top) in super::super::snaps::SnapsExt::face_outlines_except(self, except) {
                for k in 0..ring.len() {
                    let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                    let middle = (self.modeller.snaps.middle && a.distance(b) >= 0.3).then_some((a + b) / 2.0);
                    for q in self.modeller.snaps.end.then_some(a).into_iter().chain(middle) {
                        if let Some(d) = seen(q, [level, foot, top]) {
                            corners.push((q, d));
                        }
                    }
                }
            }
        }
        let near = own
            .into_iter()
            .chain(others)
            .chain(std::mem::take(&mut guides.corners))
            .filter_map(|q| self.on_screen(sketch.lift(q), width, height).map(|s| (q, (s.0 - x).hypot(s.1 - y))))
            .chain(corners)
            .filter(|(_, d)| *d <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let pointed = near.is_some();
        // a line of the model under the cursor: a grid line, an axis or an edge, or the face of
        // an element. The point lies on it, on whole centimetres along it.
        let on_model = || -> Option<DVec2> {
            if !plan || !self.modeller.snaps.line {
                return None;
            }
            let lines = self.snap_lines_except(except).into_iter().map(|l| (l.0, l.1, [level; 3]));
            let faces = super::super::snaps::SnapsExt::face_lines_except(self, except).into_iter().map(|(a, b, foot, top)| (a, b, [level, foot, top]));
            lines
                .chain(faces)
                .flat_map(|(a, b, heights)| {
                    heights.into_iter().filter_map(move |z| {
                        let (sa, sb) = (self.on_screen(a.extend(z), width, height)?, self.on_screen(b.extend(z), width, height)?);
                        let (dx, dy) = (sb.0 - sa.0, sb.1 - sa.1);
                        let long = dx * dx + dy * dy;
                        if long < 1e-6 {
                            return None;
                        }
                        let t = (((x - sa.0) * dx + (y - sa.1) * dy) / long).clamp(0.0, 1.0);
                        let off = (sa.0 + dx * t - x).hypot(sa.1 + dy * t - y);
                        Some((super::super::snaps::on_whole_cm(a, b, a + (b - a) * t as f64, self.modeller.snaps.round), off))
                    })
                })
                .filter(|(_, off)| *off <= REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(c, _)| c)
        };
        let free = match near {
            Some((q, _)) => Some(q),
            // on a line of the sketch under the cursor, so a line drawn to it meets it; a point
            // that is dragged stays free of its own lines
            None => {
                let rounded = self.sketch_plane_point(x, y, width, height).map(|p| DVec2::new((p.x / ROUND).round() * ROUND, (p.y / ROUND).round() * ROUND));
                match self.sketch_line_within(x, y, width, height, ON_LINE).filter(|_| but.is_none()) {
                    // the rounded point brought onto the line, so it stays on round figures
                    Some((index, at)) => sketch.segments.get(index).map(|s| s.at(s.along(rounded.unwrap_or(at)))),
                    None => on_model().or_else(|| rounded.map(|p| self.on_guides(p, &guides, width, height))),
                }
            }
        }?;
        // What holds a line, and a stair's climb line, to a direction from their last point,
        // whatever the point landed on: Shift held (the angle steps, strictly, as it holds a
        // tool's clicks), in a floor's sketch and in a wall's face alike, where the steps are
        // level and plumb; and square only (along x or y, in plan). Ortho does not hold it, as
        // an outline is as often cut askew as not, but it draws it straight: a line that runs
        // nearly along x or y (as a wall's does, within a few degrees) and lands on no point runs
        // exactly so, and then stops level with or plumb under a point of the sketch near it, so
        // the outline closes square.
        let from = match sketch.tool {
            SketchTool::Line => sketch.first,
            SketchTool::Path => sketch.path.last().copied(),
            _ => None,
        };
        let snaps = self.modeller.snaps;
        Some(match from.filter(|_| but.is_none()) {
            Some(from) if self.modifiers.shift() => self.modeller.angles.lock(from, free, None),
            Some(from) if snaps.square && sketch.face.is_none() => super::super::snaps::squared(from, free),
            Some(from) if snaps.ortho && !pointed => match snaps.track(Some(from), free) {
                (at, Some(super::super::snaps::Snap::Ortho)) => {
                    let level = (at.y - from.y).abs() < 1e-9;
                    let beside = |q: DVec2| if level { DVec2::new(q.x, at.y) } else { DVec2::new(at.x, q.y) };
                    let here = self.on_screen(sketch.lift(at), width, height);
                    sketch
                        .points()
                        .into_iter()
                        .map(beside)
                        .filter(|c| c.distance(from) > MEET)
                        .filter_map(|c| {
                            let (s, h) = (self.on_screen(sketch.lift(c), width, height)?, here?);
                            Some((c, (s.0 - h.0).hypot(s.1 - h.1)))
                        })
                        .filter(|(_, d)| *d <= REACH)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map_or(at, |(c, _)| c)
                }
                _ => free,
            },
            _ => free,
        })
    }

    /// How far the points being moved (G) go with the cursor at `p`, when one of them then lands on
    /// something: the one nearest to what it lands on. None while a distance is typed.
    fn snapped_move(&self, p: DVec2, width: f32, height: f32) -> Option<DVec2> {
        let m = self.modeller.sketch.as_ref()?.moving.as_ref()?;
        let origin = m.motion.origin.filter(|_| m.motion.typed.is_empty())?;
        let round = |q: DVec2| (q / ROUND).round() * ROUND;
        let mut points: Vec<DVec2> = Vec::new();
        for q in m.drag.targets.iter().chain(&m.drag.with) {
            if points.len() < 4 && !points.iter().any(|k| k.distance(*q) <= MEET) {
                points.push(*q);
            }
        }
        points
            .into_iter()
            .filter_map(|from| {
                let to = from + (p - origin);
                let (x, y) = self.on_screen(self.modeller.sketch.as_ref()?.lift(to), width, height)?;
                let on = self.sketch_point(x, y, width, height, Some(from))?;
                // (a point that lands on nothing comes back rounded)
                (on.distance(round(to)) > 1e-6).then(|| (on - from, on.distance(to)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(by, _)| by)
    }

    /// `p` brought onto the nearest plumb and the nearest level line of `guides` within
    /// [`ON_LINE`] on the screen (nearer than a corner needs, or no point could be put beside one): onto their crossing where both are.
    fn on_guides(&self, p: DVec2, guides: &FaceGuides, width: f32, height: f32) -> DVec2 {
        let Some(sketch) = self.modeller.sketch.as_ref() else { return p };
        let seen = |q: DVec2| self.on_screen(sketch.lift(q), width, height).map(|(x, y)| Vec2::new(x, y));
        let Some(here) = seen(p) else { return p };
        let nearest = |lines: &[(f64, (f64, f64))], across: f64, put: &dyn Fn(f64) -> DVec2| {
            lines
                .iter()
                .filter(|(_, (lo, hi))| across >= *lo - ROUND && across <= *hi + ROUND)
                .filter_map(|(at, _)| Some((*at, seen(put(*at))?.distance(here))))
                .filter(|(_, d)| *d <= ON_LINE)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(at, _)| at)
        };
        let x = nearest(&guides.plumb, p.y, &|x| DVec2::new(x, p.y));
        let y = nearest(&guides.level, p.x, &|y| DVec2::new(p.x, y));
        DVec2::new(x.unwrap_or(p.x), y.unwrap_or(p.y))
    }

    /// The line of the sketch under viewport point (x, y), and the point of the sketch's plane
    /// there.
    fn sketch_line_under(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(usize, DVec2)> {
        self.sketch_line_within(x, y, width, height, REACH)
    }

    /// The line of the sketch within `reach` pixels of viewport point (x, y), and the point of
    /// the sketch's plane there.
    fn sketch_line_within(&self, x: f32, y: f32, width: f32, height: f32, reach: f32) -> Option<(usize, DVec2)> {
        let sketch = self.modeller.sketch.as_ref()?;
        let at = self.sketch_plane_point(x, y, width, height)?;
        let (index, s) = sketch.segments.iter().enumerate().min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))?;
        // near enough on the screen: the nearest point of the line against the cursor
        let (sx, sy) = self.on_screen(sketch.lift(s.at(s.along(at))), width, height)?;
        ((sx - x).hypot(sy - y) <= reach).then_some((index, at))
    }

    /// A point of the sketch given in metres (see `place_model_point`): the tool on takes it as
    /// it takes a click there, the point as given and not rounded to the centimetre a cursor is
    /// rounded to. Trim cuts the line at the point, and with no tool that line is selected.
    /// Gives the number of lines the sketch has then; None when no sketch is open, its tool takes
    /// no points or no line lies there.
    fn sketch_place_at(&mut self, p: DVec2) -> Option<usize> {
        /// How near a point given in metres lies to the line it means.
        const NEAR: f64 = 0.05;
        let sketch = self.modeller.sketch.as_mut()?;
        if matches!(sketch.tool, SketchTool::Trim | SketchTool::Pick) {
            let near = sketch.segments.iter().map(|s| s.distance(p)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
            let (index, _) = near.filter(|(_, d)| *d <= NEAR)?;
            if sketch.tool == SketchTool::Pick {
                sketch.corners.clear();
                sketch.vertex = None;
                sketch.choose(vec![index]);
            } else {
                sketch.segments = trimmed(&sketch.segments, index, p);
                sketch.picked = None;
                sketch.error = None;
            }
            self.modeller.refusal = None;
            return Some(self.modeller.sketch.as_ref()?.segments.len());
        }
        if !matches!(sketch.tool, SketchTool::Line | SketchTool::Rectangle | SketchTool::Circle | SketchTool::Arc | SketchTool::Ellipse | SketchTool::Spline | SketchTool::Path) {
            return None;
        }
        self.modeller.refusal = None;
        sketch.place(p);
        Some(sketch.segments.len())
    }

    fn profile_moving(&self) -> bool {
        self.modeller.sketch.as_ref().is_some_and(|s| s.moving.is_some())
    }

    fn confirm_profile_move(&mut self) -> bool {
        self.modeller.sketch.as_mut().is_some_and(Sketch::confirm_move)
    }
}
