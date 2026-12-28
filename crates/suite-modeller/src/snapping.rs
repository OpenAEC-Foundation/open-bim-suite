//! Where the cursor lands while modelling: the plane a drag runs in, the points and lines of what
//! is modelled, and the point a click or a line's end snaps to.

use super::*;

#[easy_ext::ext(ModellerSnapExt)]
pub impl App {
    /// Where the cursor's ray meets the plane a drag runs in, through `through`: the level plane
    /// when the view looks down on it, else (an elevation, a section) the upright plane that
    /// faces the view. So what is dragged in a floor plan moves over the floor, and what is
    /// dragged in a section moves along the section and up and down.
    fn drag_plane_point(&self, x: f32, y: f32, width: f32, height: f32, through: DVec3) -> Option<DVec3> {
        /// A view looks from the side when its rays rise or fall less than this (the sine of
        /// their slope).
        const FROM_THE_SIDE: f64 = 0.2;
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let d = inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - a;
        let along = d.try_normalize()?;
        let normal = if along.z.abs() >= FROM_THE_SIDE { DVec3::Z } else { DVec3::new(along.x, along.y, 0.0).try_normalize()? };
        let denom = d.dot(normal);
        if denom.abs() < 1e-12 {
            return None;
        }
        let t = (through - a).dot(normal) / denom;
        (t >= 0.0).then(|| a + d * t)
    }

    /// Where a scene point shows in the viewport (logical pixels), if in front of the camera.
    fn on_screen(&self, p: DVec3, width: f32, height: f32) -> Option<(f32, f32)> {
        let c = (self.camera.view_proj(width / height) * self.model_matrix()).project_point3(p.as_vec3());
        ((0.0..=1.0).contains(&c.z)).then(|| ((c.x + 1.0) / 2.0 * width, (1.0 - c.y) / 2.0 * height))
    }

    /// The points of the modelled elements a click snaps to (scene coordinates): ends, corners
    /// and placements.
    fn snap_points(&self) -> Vec<DVec3> {
        self.snap_points_except(ElementId(0))
    }

    /// The points a click snaps to, of every modelled element but `except` (ids start at 1).
    fn snap_points_except(&self, except: ElementId) -> Vec<DVec3> {
        self.snap_marks_except(except).into_iter().map(|(p, _)| p).collect()
    }

    /// The points of [`App::snap_points_except`], each with the kind of snap it is.
    fn snap_marks_except(&self, except: ElementId) -> Vec<(DVec3, snaps::Snap)> {
        use snaps::Snap;
        let grid = self.modeller.model.grid;
        // the 3D cursor, once placed, is a point to land on
        let mut points: Vec<(DVec3, Snap)> = self.cursor3d_snap().into_iter().map(|p| (p, Snap::End)).collect();
        let snaps = self.modeller.snaps;
        // the ends of a line when ends are on, its middle when middles are
        let mut line = |a: DVec3, b: DVec3| {
            if snaps.end {
                points.extend([(a, Snap::End), (b, Snap::End)]);
            }
            if snaps.middle {
                points.push(((a + b) / 2.0, Snap::Middle));
            }
        };
        let (mut corners, mut middles, mut centres) = (Vec::new(), Vec::new(), Vec::new());
        // a run of a building service lands on the open connectors of its kind and service
        if let Some((tool, _)) = self.modeller.tool {
            corners.extend(self.open_connectors(tool).into_iter().map(|c| c.at));
        }
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            match e.shape_in_project(&grid) {
                Shape::Point(p) => centres.push(p.at),
                // a column or a pile stands upright: in plan its ends are its centre
                Shape::Linear(l) if (l.end - l.start).truncate().length() < 1e-9 => centres.extend([l.start, l.end]),
                Shape::Linear(l) => line(l.start, l.end),
                // (along an arc: its ends, and the middle of the arc)
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) if e.arc().is_some() => {
                    corners.extend([start.extend(base), end.extend(base)]);
                    middles.extend(e.arc().map(|arc| (arc.at(arc.length() / 2.0).0 + grid.origin(e.tile).truncate()).extend(base)));
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => line(start.extend(base), end.extend(base)),
                // a stair: the ends of its line, or the corners of its outline
                Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, mut shape, .. }, .. }) => corners.extend(shape.points_mut().map(|p| p.extend(base))),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
                    let n = outline.len();
                    for k in 0..n {
                        // each corner once: as the start of its edge
                        corners.push(outline[k].extend(top));
                        middles.push(((outline[k] + outline[(k + 1) % n]) / 2.0).extend(top));
                    }
                }
                Shape::System(s) => line(s.start.extend(s.base), s.end.extend(s.base)),
                Shape::Connection(_) => {}
            }
        }
        if snaps.end {
            points.extend(corners.into_iter().map(|p| (p, Snap::End)));
        }
        if snaps.middle {
            points.extend(middles.into_iter().map(|p| (p, Snap::Middle)));
        }
        if snaps.center {
            points.extend(centres.into_iter().map(|p| (p, Snap::Center)));
        }
        if snaps.grid {
            // the project's origin, where a first grid line or wall usually starts
            points.push((DVec3::new(0.0, 0.0, self.work_plane().0), Snap::Grid));
            points.extend(self.grid_snap_points().into_iter().map(|p| (p, Snap::Grid)));
            // where a grid line crosses the side or the axis of a wall or the edge of a floor: a
            // column goes against the inside of a wall on its grid line
            let grids = snaps::SnapsExt::shown_grid_courses(self);
            for (a, b, z) in self.outline_lines(except) {
                for g in &grids {
                    if g.is_curved() {
                        points.extend(g.crossings(&bim_core::Course::straight(a, b)).into_iter().map(|p| (p.extend(z), Snap::Grid)));
                        continue;
                    }
                    let (u, v) = (b - a, g.end - g.start);
                    let det = u.perp_dot(v);
                    if det.abs() < 1e-9 * u.length() * v.length() {
                        continue;
                    }
                    let (t, w) = ((g.start - a).perp_dot(v) / det, (g.start - a).perp_dot(u) / det);
                    if (-1e-6..=1.0 + 1e-6).contains(&t) && (-1e-6..=1.0 + 1e-6).contains(&w) {
                        points.push(((a + u * t).extend(z), Snap::Grid));
                    }
                }
            }
        }
        // where two lines cross (the axes of walls and members, the edges of floors, the grid
        // lines): not for a model of so many lines that the pairs would be slow
        if snaps.intersection {
            let lines = self.snap_lines_except(except);
            if lines.len() <= MOST_CROSSING_LINES {
                let z = self.work_plane().0;
                for ring in snaps::SnapsExt::shown_grid_courses(self).iter().filter(|c| c.is_curved()) {
                    points.extend(lines.iter().flat_map(|(a, b)| ring.crossings(&bim_core::Course::straight(*a, *b))).map(|p| (p.extend(z), Snap::Intersection)));
                }
                for (k, (a, b)) in lines.iter().enumerate() {
                    for (c, d) in &lines[k + 1..] {
                        let (u, v) = (*b - *a, *d - *c);
                        let det = u.perp_dot(v);
                        if det.abs() < 1e-9 * u.length() * v.length() {
                            continue;
                        }
                        let (t, w) = ((*c - *a).perp_dot(v) / det, (*c - *a).perp_dot(u) / det);
                        let inside = |x: f64| (-1e-9..=1.0 + 1e-9).contains(&x);
                        if inside(t) && inside(w) {
                            points.push(((*a + u * t).extend(z), Snap::Intersection));
                        }
                    }
                }
            }
        }
        points
    }

    /// The modelled element whose line passes nearest viewport point (x, y), within
    /// [`NEAR_PIXELS`]: the axis of a wall, a curtain wall or a member (at its foot and at its
    /// top), the edge of a floor. For a click that hits no body: a curtain wall or a beam seen
    /// from above is a few pixels wide, too thin to click on.
    fn element_near(&self, x: f32, y: f32, width: f32, height: f32) -> Option<ElementId> {
        let grid = self.modeller.model.grid;
        let mut best: Option<(f32, ElementId)> = None;
        for e in self.modeller.model.iter() {
            let mut lines: Vec<(DVec3, DVec3)> = Vec::new();
            match e.shape_in_project(&grid) {
                Shape::Linear(l) => lines.push((l.start, l.end)),
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) if e.arc().is_some() => {
                    let origin = grid.origin(e.tile).truncate();
                    let points = e.arc().map_or(Vec::new(), |arc| arc.points(0.0));
                    lines.extend(points.windows(2).flat_map(|pair| [base, base + height].map(|z| ((pair[0] + origin).extend(z), (pair[1] + origin).extend(z)))));
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => lines.extend([(start.extend(base), end.extend(base)), (start.extend(base + height), end.extend(base + height))]),
                Shape::System(s) if !s.lies() => lines.extend([(s.start.extend(s.base), s.end.extend(s.base)), (s.start.extend(s.base + s.height), s.end.extend(s.base + s.height))]),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
                    let n = outline.len();
                    lines.extend((0..n).map(|k| (outline[k].extend(top), outline[(k + 1) % n].extend(top))));
                }
                _ => {}
            }
            for (a, b) in lines {
                let (Some(a), Some(b)) = (self.on_screen(a, width, height), self.on_screen(b, width, height)) else { continue };
                let d = bim_core::predicates::to_segment((x, y), a, b) as f32;
                if d <= NEAR_PIXELS && best.is_none_or(|(least, _)| d < least) {
                    best = Some((d, e.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// The lines of the outlines of the elements in plan, each with the height it lies at: both
    /// sides and the axis of a wall and of a standing system, the edges of a floor. Not those of
    /// element `except`.
    fn outline_lines(&self, except: ElementId) -> Vec<(DVec2, DVec2, f64)> {
        let grid = self.modeller.model.grid;
        let mut lines = Vec::new();
        let mut band = |start: DVec2, end: DVec2, half: f64, z: f64| {
            let Some(along) = (end - start).try_normalize() else { return };
            let side = along.perp() * half;
            lines.extend([(start, end, z), (start + side, end + side, z), (start - side, end - side, z)]);
        };
        let mut edges = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            match e.shape_in_project(&grid) {
                Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { base, .. }, .. }) if e.arc().is_some() => {
                    let origin = grid.origin(e.tile).truncate();
                    let half = p.total_thickness() / 2.0;
                    let sides = e.arc().map_or(Vec::new(), |arc| [0.0, half, -half].map(|left| arc.points(left)).to_vec());
                    edges.extend(sides.iter().flat_map(|side| side.windows(2)).map(|pair| (pair[0] + origin, pair[1] + origin, base)));
                }
                Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => band(start, end, p.total_thickness() / 2.0, base),
                Shape::System(s) if !s.lies() => band(s.start, s.end, s.member.max_element() / 2.0, s.base),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
                    let n = outline.len();
                    edges.extend((0..n).map(|k| (outline[k], outline[(k + 1) % n], top)));
                }
                _ => {}
            }
        }
        lines.extend(edges);
        lines
    }

    /// A click on the work plane at `p`: onto a point of an element near the cursor, else in line
    /// with the last point when nearly so, else rounded.
    fn snapped(&self, p: DVec3, x: f32, y: f32, width: f32, height: f32) -> DVec3 {
        self.snapped_as(p, x, y, width, height).0
    }

    /// The point of [`App::snapped`], and the kind of snap that took it there (none for a click
    /// that is where it is, rounded).
    fn snapped_as(&self, p: DVec3, x: f32, y: f32, width: f32, height: f32) -> (DVec3, Option<snaps::Snap>) {
        // (the point an arc goes through is held to no direction from the ends of it)
        let bows = self.modeller.grid_tool && self.modeller.grid_curved && self.modeller.points.len() == 2;
        // (what is moved, copied, turned or mirrored runs from its first point)
        let start = match self.modeller.transform.as_ref() {
            Some(t) if t.kind == crate::transform::TransformKind::Align => None,
            Some(t) => t.points.first().copied(),
            None => self.modeller.points.last().copied().filter(|_| !bows),
        };
        let constrain = !self.draws_a_rectangle();
        self.snap_endpoint(p, (x, y), (width, height), start, ElementId(0), constrain)
    }

    /// Placement and endpoint editing share snap priorities. During a drag, the
    /// opposite end anchors angular tracking and the original axis is excluded.
    fn snap_endpoint(&self, p: DVec3, (x, y): (f32, f32), (width, height): (f32, f32), start: Option<DVec3>, except: ElementId, constrain: bool) -> (DVec3, Option<snaps::Snap>) {
        let placing = except == ElementId(0);
        let axis = self.modeller.axis_hold.filter(|_| placing);
        let heading = self.drawn_heading().filter(|_| placing);
        // a move, a copy or a turn goes where it is put: Ortho pulls it straight when it is nearly
        // so, and holds it only with Shift
        let moving = placing && self.modeller.transform.is_some();
        let ortho = self.modeller.snaps.ortho && !self.modeller.snaps.polar && !moving;
        // every snap off for this one click (F3): the point as it is
        if self.modeller.snaps_off_once {
            return (p, None);
        }
        let (q, kind) = match self.snapped_free(p, (x, y), (width, height), start.filter(|_| !moving), except) {
            // (nothing to land on: straight on from its first point when it is nearly so)
            (_, None) if moving => {
                let (at, kind) = self.modeller.snaps.track(start.map(|v| v.truncate()), p.truncate());
                (at.extend(p.z), kind)
            }
            landed => landed,
        };
        // What holds the point to a direction from the last one, whatever it landed on (an end or
        // a line it snapped to is taken across onto it): X or Y typed (that axis), Shift held or
        // Ortho on (the angle steps, strictly, however far off the cursor is; Polar on lets its
        // own soft tracking do instead of Ortho), and Square only (along x or y). Not for what is
        // laid in the rectangle between two clicks.
        let snaps = self.modeller.snaps;
        let Some(from) = start.filter(|_| constrain).map(|f| f.truncate()) else { return (q, kind) };
        let held = if let Some(axis) = axis {
            Some((axis.hold(from, q.truncate()), snaps::Snap::Ortho))
        } else if self.modifiers.shift() || ortho {
            Some((self.modeller.angles.lock(from, q.truncate(), heading), snaps::Snap::Ortho))
        } else if snaps.square {
            Some((snaps::squared(from, q.truncate()), snaps::Snap::Square))
        } else {
            None
        };
        match held {
            Some((at, mark)) => (at.extend(q.z), kind.or(Some(mark))),
            None => (q, kind),
        }
    }

    /// The end or the middle of a line the floor plan shown draws, within reach of the cursor at
    /// `p` (seen at (x, y)).
    fn drawn_snap(&self, p: DVec2, x: f32, y: f32, width: f32, height: f32) -> Option<(DVec2, snaps::Snap)> {
        let snaps = self.modeller.snaps;
        let view = self.shown_view().filter(|view| (snaps.end || snaps.middle) && self.document.plan(view).is_some())?;
        let cut = self.cuts.get(view)?;
        let reach = self.plane_point(x + SNAP_PIXELS, y, width, height, self.work_plane().0)?.truncate().distance(p);
        let px = |d: f64| (d / reach) as f32 * SNAP_PIXELS;
        let near = |q: DVec2| Some(q.distance(p)).filter(|d| *d <= reach);
        snaps::best_snap(crate::drawing::drawn(cut).flat_map(|[a, b]| {
            let [a, b] = [a, b].map(|q| DVec2::new(q[0].into(), q[1].into()));
            [(a, snaps::Snap::End, snaps.end), (b, snaps::Snap::End, snaps.end), ((a + b) / 2.0, snaps::Snap::Middle, snaps.middle)]
        }).filter(|c| c.2).filter_map(|(q, kind, _)| near(q).map(|d| (q.extend(0.0), kind, px(d))))).map(|(q, kind, _)| (q.truncate(), kind))
    }

    /// Whether the tool on lays its element in the rectangle between its two clicks (a slab, a
    /// lying system, the Wall tool's four walls), whose second click is the far corner: Ortho
    /// does not hold that one to an axis.
    fn draws_a_rectangle(&self) -> bool {
        if self.modeller.grid_tool {
            return false;
        }
        match self.modeller.tool {
            Some((ModelTool::Slab, _)) => true,
            Some((ModelTool::Wall, _)) => self.modeller.placement.rectangle,
            Some((ModelTool::System, _)) => {
                let s = self.modeller.placement.of(ModelTool::System);
                s.kind.as_deref().and_then(|id| self.library.system_type(id)).is_some_and(|t| t.lying.is_some())
            }
            _ => false,
        }
    }

    /// The point of [`App::snapped_as`] before Square only holds it to an axis.
    fn snapped_free(&self, p: DVec3, (x, y): (f32, f32), (width, height): (f32, f32), start: Option<DVec3>, except: ElementId) -> (DVec3, Option<snaps::Snap>) {
        // the nearest point within reach; of those about as near, the kind that goes first
        let near = snaps::best_snap(
            self.snap_marks_except(except)
                .into_iter()
                .filter_map(|(q, kind)| self.on_screen(q, width, height).map(|s| (q, kind, (s.0 - x).hypot(s.1 - y))))
                .filter(|(_, _, d)| *d <= SNAP_PIXELS),
        );
        let snaps = self.modeller.snaps;
        // the corners of the faces of the elements, and the middles of their sides: taken when
        // clearly nearer than a point of an axis (an end, a centre), which goes first
        // (a corner is where the cursor is on the screen at the element's foot or at its top:
        // with perspective the top of a wall does not lie over its foot)
        let mut on_faces: Vec<(DVec2, f64, f64, snaps::Snap)> = Vec::new();
        if snaps.end || snaps.middle {
            for (ring, foot, top) in snaps::SnapsExt::face_outlines_except(self, except) {
                for k in 0..ring.len() {
                    let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                    if snaps.end {
                        on_faces.push((a, foot, top, snaps::Snap::End));
                    }
                    if snaps.middle && a.distance(b) >= 0.3 {
                        on_faces.push(((a + b) / 2.0, foot, top, snaps::Snap::Middle));
                    }
                }
            }
        }
        let seen = |q: DVec2, heights: [f64; 3]| heights.into_iter().filter_map(|z| self.on_screen(q.extend(z), width, height)).map(|s| (s.0 - x).hypot(s.1 - y)).min_by(f32::total_cmp);
        let face = snaps::best_snap(on_faces.into_iter().filter_map(|(q, foot, top, kind)| seen(q, [p.z, foot, top]).map(|d| (q.extend(p.z), kind, d))).filter(|(_, _, d)| *d <= SNAP_PIXELS));
        match (near, face) {
            (Some((_, _, d)), Some((q, kind, on_face))) if on_face + FACE_YIELDS < d => return (DVec3::new(q.x, q.y, p.z), Some(kind)),
            (Some((q, kind, _)), _) => return (DVec3::new(q.x, q.y, p.z), Some(kind)),
            (None, Some((q, kind, _))) => return (DVec3::new(q.x, q.y, p.z), Some(kind)),
            (None, None) => {}
        }
        // what a floor plan draws of the objects of opened files: they have no axes or faces here,
        // only the lines of their cut
        if let Some(found) = self.drawn_snap(p.truncate(), x, y, width, height) {
            return (found.0.extend(p.z), Some(found.1));
        }
        // the lines to land on: the axes and edges, and the faces of the elements
        // (an axis or an edge about as near as a face goes first: a wall drawn to a wall still
        // meets its axis, and its side when the cursor is clearly on that)
        let lines = || self.snap_lines_except(except).into_iter().chain(snaps::SnapsExt::curved_grid_pieces(self)).map(|l| (l.0, l.1, 0.0_f32));
        let faces = snaps::SnapsExt::face_lines_except(self, except);
        // the foot of the perpendicular from the last point to a line, when the cursor is near it
        if snaps.perpendicular {
            if let Some(from) = start.as_ref() {
                let foot = lines()
                    .filter_map(|(a, b, yields)| {
                        let d = b - a;
                        let t = (from.truncate() - a).dot(d) / d.length_squared();
                        // the foot must lie on the line, and not be the point itself
                        let c = a + d * t;
                        let s = self.on_screen(c.extend(p.z), width, height)?;
                        ((0.0..=1.0).contains(&t) && c.distance(from.truncate()) > 1e-6).then_some((c, (s.0 - x).hypot(s.1 - y), yields))
                    })
                    // the foot on a face, seen at the element's foot or at its top
                    .chain(faces.iter().filter_map(|(a, b, low, high)| {
                        let d = *b - *a;
                        let t = (from.truncate() - *a).dot(d) / d.length_squared();
                        let c = *a + d * t;
                        ((0.0..=1.0).contains(&t) && c.distance(from.truncate()) > 1e-6).then_some(())?;
                        Some((c, seen(c, [p.z, *low, *high])?, FACE_YIELDS))
                    }))
                    .filter(|(_, dist, _)| *dist <= SNAP_PIXELS)
                    .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)));
                if let Some((c, _, _)) = foot {
                    return (c.extend(p.z), Some(snaps::Snap::Perpendicular));
                }
            }
        }
        // where a line from the last point just touches something round
        if let Some(from) = start.filter(|_| snaps.tangent) {
            let touches = snaps::SnapsExt::rounds_except(self, except)
                .into_iter()
                .filter_map(|(centre, radius, foot, top)| Some((snaps::tangent_points(from.truncate(), centre, radius)?, foot, top)))
                .flat_map(|(points, foot, top)| points.map(|q| (q, foot, top)))
                .filter_map(|(q, foot, top)| Some((q, seen(q, [p.z, foot, top])?)))
                .filter(|(_, d)| *d <= SNAP_PIXELS)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((q, _)) = touches {
                return (q.extend(p.z), Some(snaps::Snap::Tangent));
            }
        }
        // the nearest point of a line under the cursor
        if snaps.line {
            // square from the last point onto a line: where the line being drawn, held along x
            // or y, meets it. Both of its coordinates are then exact.
            if let (true, Some(from)) = (snaps.ortho, start.map(|v| v.truncate())) {
                let met = lines()
                    .map(|(a, b, yields)| (a, b, yields, [p.z; 3]))
                    .chain(faces.iter().map(|(a, b, low, high)| (*a, *b, FACE_YIELDS, [p.z, *low, *high])))
                    .flat_map(|(a, b, yields, heights)| {
                        [DVec2::X, DVec2::Y].into_iter().filter_map(move |way| {
                            let d = b - a;
                            let across = d.perp_dot(way);
                            if across.abs() < 1e-9 * d.length() {
                                return None;
                            }
                            let t = (from - a).perp_dot(way) / across;
                            let c = a + d * t;
                            ((-1e-9..=1.0 + 1e-9).contains(&t) && c.distance(from) > 1e-6).then_some((c, yields, heights))
                        })
                    })
                    .filter_map(|(c, yields, heights)| Some((c, seen(c, heights)?, yields)))
                    .filter(|(_, d, _)| *d <= SNAP_PIXELS)
                    .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)));
                if let Some((c, _, _)) = met {
                    return (c.extend(p.z), Some(snaps::Snap::Line));
                }
            }
            let on_line = lines()
                .filter_map(|(a, b, yields)| {
                    let c = a + (b - a) * bim_core::predicates::along_segment(p.truncate(), a, b);
                    let c = snaps::on_whole_cm(a, b, c, snaps.round);
                    let s = self.on_screen(c.extend(p.z), width, height)?;
                    Some((c, (s.0 - x).hypot(s.1 - y), yields))
                })
                // the nearest point of a face, where the cursor is on it on the screen: at the
                // element's foot, at its top or on the work plane
                .chain(faces.iter().flat_map(|(a, b, low, high)| {
                    [p.z, *low, *high].into_iter().filter_map(move |z| {
                        let (sa, sb) = (self.on_screen(a.extend(z), width, height)?, self.on_screen(b.extend(z), width, height)?);
                        let (t, off) = snaps::along_on_screen((x, y), sa, sb)?;
                        // (on whole centimetres along the face, as a free click is)
                        let c = snaps::on_whole_cm(*a, *b, *a + (*b - *a) * t, snaps.round);
                        Some((c, off, FACE_YIELDS))
                    })
                }))
                .filter(|(_, d, _)| *d <= SNAP_PIXELS)
                .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)));
            if let Some((c, _, _)) = on_line {
                return (snaps::SnapsExt::on_curved_grid(self, c).extend(p.z), Some(snaps::Snap::Line));
            }
        }
        let (at, kind) = snaps.track(start.map(|v| v.truncate()), p.truncate());
        (at.extend(p.z), kind)
    }
}
