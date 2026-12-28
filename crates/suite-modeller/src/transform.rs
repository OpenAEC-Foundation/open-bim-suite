//! Move, Copy, Rotate and Mirror: the selected modelled elements follow a few clicks on the work
//! plane, as the modify tools of the reference modeller do. Move and Copy take a start and an end point; Rotate a
//! centre, a point to turn from and a point to turn to; Mirror two points of its axis, and leaves
//! a mirrored copy. The clicks snap as a tool's do, the joins follow, and the whole is one step
//! to take back. Joins themselves are not transformed: they are found again where members meet.

use crate::ext::modeller::*;
use crate::groups::GroupsExt;
use crate::app::kinds::modeller::base::DimensionReference;
use crate::app::App;
use crate::dim_refs::Plane;
use crate::selection::Pickable;
use bim_core::element::{Opening, PlanarForm};
use bim_core::{ElementId, Shape};
use glam::{DVec2, DVec3};

pub use crate::app::kinds::modeller::transform::TransformKind;

pub use crate::app::kinds::modeller::transform::Transform;

/// The most an array makes at once: a number typed by mistake does not fill the model.
pub const ARRAY_MOST: usize = 500;

/// How points go from where they are to where they come: in plan, heights as they are but for a
/// shift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Map {
    Shift(DVec3),
    /// Turned `angle` radians anticlockwise about `about`.
    Turn { about: DVec2, angle: f64 },
    /// Mirrored in the line through `on` along the unit vector `along`.
    Flip { on: DVec2, along: DVec2 },
    /// `factor` times as far from `about`: every way, or only along the unit vector `along`.
    Scale { about: DVec2, factor: f64, along: Option<DVec2> },
    /// Turned `angle` radians about the line through `about` along the unit vector `axis`, which
    /// is not the vertical. A linear element runs that way then, any other is tilted: see
    /// [`tipped`].
    Spin { about: DVec3, axis: DVec3, angle: f64 },
}

/// The turn of `angle` radians about `about`: about the vertical, or about `axis`.
pub(crate) fn turn_map(axis: Option<DVec3>, about: DVec3, angle: f64) -> Map {
    match axis {
        Some(axis) if axis.z < 1.0 - 1e-9 => Map::Spin { about, axis, angle },
        _ => Map::Turn { about: about.truncate(), angle },
    }
}

/// A turn about `axis` in its own plane: two unit vectors square to it and to each other, the
/// second anticlockwise from the first.
pub(crate) fn plane_of(axis: DVec3) -> (DVec3, DVec3) {
    let u = if axis.z.abs() > 1.0 - 1e-9 { DVec3::X } else { DVec3::Z.cross(axis).normalize() };
    (u, axis.cross(u))
}

/// The map the points of `t` make, `points` clicked (see [`Map::of`]).
pub(crate) fn map_of(t: &Transform, points: &[DVec3]) -> Option<Map> {
    if let (Some(along), TransformKind::Scale, [about, from, to]) = (t.along, t.kind, points) {
        // only how far the points are along the axis counts
        let far = |p: &DVec3| (*p - *about).truncate().dot(along).abs();
        return (far(from) > 1e-9 && far(to) > 1e-9).then(|| Map::Scale { about: about.truncate(), factor: far(to) / far(from), along: Some(along) });
    }
    let (Some(axis), TransformKind::Rotate) = (t.upright, t.kind) else { return Map::of(t.kind, points) };
    let [about, from, to] = points else { return None };
    let (u, v) = plane_of(axis);
    let flat = |p: DVec3| DVec2::new((p - *about).dot(u), (p - *about).dot(v));
    let (a, b) = (flat(*from), flat(*to));
    (a.length() > 1e-9 && b.length() > 1e-9).then(|| turn_map(Some(axis), *about, a.angle_to(b)))
}

impl Map {
    /// A turn of `angle` radians about the line through `about` along the unit vector `axis`.
    pub fn turn(axis: DVec3, about: DVec3, angle: f64) -> Map {
        turn_map(Some(axis), about, angle)
    }

    /// The map the clicked `points` of a `kind` make; none while they do not say one (the two
    /// points of an axis in one place).
    pub(crate) fn of(kind: TransformKind, points: &[DVec3]) -> Option<Map> {
        match (kind, points) {
            (TransformKind::Move | TransformKind::Copy | TransformKind::Array | TransformKind::Stretch, [from, to]) => Some(Map::Shift(*to - *from)),
            (TransformKind::Rotate | TransformKind::ArrayRadial, [about, from, to]) => {
                let (a, b) = ((*from - *about).truncate(), (*to - *about).truncate());
                (a.length() > 1e-9 && b.length() > 1e-9).then(|| Map::Turn { about: about.truncate(), angle: b.y.atan2(b.x) - a.y.atan2(a.x) })
            }
            (TransformKind::Scale, [about, from, to]) => {
                let (was, becomes) = (from.truncate().distance(about.truncate()), to.truncate().distance(about.truncate()));
                (was > 1e-9 && becomes > 1e-9).then(|| Map::Scale { about: about.truncate(), factor: becomes / was, along: None })
            }
            (TransformKind::Mirror, [a, b]) => (b.truncate() - a.truncate()).try_normalize().map(|along| Map::Flip { on: a.truncate(), along }),
            _ => None,
        }
    }

    /// The map of copy `k` of an array of `count` (the first, which stays, is 0) whose points
    /// said this map: `k` times it, or with `last` the share of it that brings the last copy
    /// where the points say. A turn of nothing to the last is the whole circle, spread evenly.
    pub(crate) fn step(&self, k: usize, count: usize, last: bool) -> Map {
        let share = if last { k as f64 / (count.max(2) - 1) as f64 } else { k as f64 };
        match *self {
            Map::Shift(by) => Map::Shift(by * share),
            Map::Turn { about, angle } if last && angle.sin().abs() < 1e-9 && angle.cos() > 0.0 => Map::Turn { about, angle: std::f64::consts::TAU * k as f64 / count.max(1) as f64 },
            Map::Turn { about, angle } => Map::Turn { about, angle: angle * share },
            Map::Spin { about, axis, angle } => Map::Spin { about, axis, angle: angle * share },
            flip => flip,
        }
    }

    pub(crate) fn plan(&self, p: DVec2) -> DVec2 {
        match *self {
            Map::Shift(d) => p + d.truncate(),
            Map::Turn { about, angle } => about + DVec2::from_angle(angle).rotate(p - about),
            Map::Flip { on, along } => {
                let v = p - on;
                on + along * (2.0 * v.dot(along)) - v
            }
            Map::Scale { about, factor, along: None } => about + (p - about) * factor,
            Map::Scale { about, factor, along: Some(along) } => p + along * ((p - about).dot(along) * (factor - 1.0)),
            // (what lies in plan is not turned out of it: see [`transformed`])
            Map::Spin { .. } => p,
        }
    }

    /// How much higher everything comes.
    fn lift(&self) -> f64 {
        match self {
            Map::Shift(d) => d.z,
            _ => 0.0,
        }
    }

    pub(crate) fn point(&self, p: DVec3) -> DVec3 {
        if let Map::Spin { about, axis, angle } = *self {
            return about + glam::DQuat::from_axis_angle(axis, angle) * (p - about);
        }
        self.plan(p.truncate()).extend(p.z + self.lift())
    }

    fn flips(&self) -> bool {
        matches!(self, Map::Flip { .. })
    }

    /// A direction in plan (radians from x) after the map.
    fn direction(&self, angle: f64) -> f64 {
        match *self {
            Map::Shift(_) | Map::Spin { .. } => angle,
            Map::Turn { angle: by, .. } => angle + by,
            Map::Flip { along, .. } => 2.0 * along.y.atan2(along.x) - angle,
            Map::Scale { .. } => angle,
        }
    }
}

/// The ends and openings of a wall or a system after `map`. Mirrored, it would stand with its
/// other face outward: its ends change places, so it keeps its sides, and its openings are
/// counted from the other end.
fn run(map: &Map, start: DVec2, end: DVec2, openings: &mut [Opening]) -> (DVec2, DVec2) {
    let (a, b) = (map.plan(start), map.plan(end));
    // scaled, an opening keeps its width and its middle goes along with the wall (which grows
    // less than the factor when it runs askew to the one axis it is scaled along)
    if let (Map::Scale { .. }, true) = (map, start.distance(end) > 1e-9) {
        let longer = a.distance(b) / start.distance(end);
        for o in openings.iter_mut() {
            o.along = ((o.along + o.width / 2.0) * longer - o.width / 2.0).max(0.0);
        }
    }
    if !map.flips() {
        return (a, b);
    }
    let length = start.distance(end);
    for o in openings.iter_mut() {
        o.along = length - o.along - o.width;
    }
    (b, a)
}

/// The covers of a slab or a wall after it is mirrored: a side with a cover of its own keeps it,
/// though the outline is then counted the other way round. A wall's ends change places (see
/// [`run`]), so the covers there do too.
fn flipped_cover(mut cover: bim_core::reinforcement::Cover, before: &Shape, after: &Shape, map: &Map) -> bim_core::reinforcement::Cover {
    let form = |shape: &Shape| match shape {
        Shape::Planar(p) => Some(p.form.clone()),
        _ => None,
    };
    match (form(before), form(after)) {
        (Some(PlanarForm::Slab { outline, .. }), Some(PlanarForm::Slab { outline: after, .. })) => {
            let before: Vec<DVec2> = outline.iter().map(|q| map.plan(*q)).collect();
            cover.matched(&before, &after)
        }
        (Some(PlanarForm::Wall { .. }), _) => {
            cover.renumber(|k| Some([0, 3, 2, 1].get(k).copied().unwrap_or(k)));
            cover
        }
        _ => cover,
    }
}

/// A mirrored wall is counted from its other end: the outline of its elevation is too.
fn mirror_profile(e: &mut bim_core::Element) {
    let flip = |p: DVec2| DVec2::new(1.0 - p.x, p.y);
    for ring in &mut e.wall_profile {
        ring.iter_mut().for_each(|p| *p = flip(*p));
        ring.reverse();
    }
    for ring in &mut e.wall_curves {
        let n = ring.len();
        // the edge that leaves a corner is the one that came to it
        *ring = (0..n).rev().map(|i| bim_core::element::WallCorner { at: flip(ring[i].at), through: ring[(i + n - 1) % n].through.map(flip) }).collect();
    }
}

fn mapped_surface(e: &bim_core::Element, grid: &bim_core::TileGrid, shape: &mut Shape, map: &Map) -> Option<Box<bim_core::surface::Surface>> {
    let mut surface = e.surface.clone()?;
    let Shape::Planar(p) = e.shape_in_project(grid) else { return None };
    let PlanarForm::Slab { outline: original, .. } = p.form else { return None };
    let Shape::Planar(p) = shape else { return None };
    let PlanarForm::Slab { outline, bulges, slope, .. } = &mut p.form else { return None };
    if map.flips() {
        // Keep the plane's elevation and thickness datum at the same vertex.
        outline.rotate_right(1);
        if !bulges.is_empty() { bulges.rotate_right(1); }
        if let Some(slope) = slope { slope.edge = (slope.edge + 1) % outline.len().max(1); }
    }
    surface.map(original[0], outline[0], |v| map.plan(v), map.flips());
    Some(surface)
}

/// The roll of the linear element `was` once it runs as `now`: its profile goes along with
/// `map`, so a column turned in plan turns about its own axis too.
fn rolled(was: &bim_core::LinearDef, now: &bim_core::LinearDef, map: &Map) -> Option<f64> {
    use bim_core::element::linear_axes;
    let (before, _) = linear_axes(was).ok()?;
    let (flat, _) = linear_axes(&bim_core::LinearDef { roll: 0.0, ..now.clone() }).ok()?;
    let side = map.point(was.start + before.x) - map.point(was.start);
    Some(side.dot(flat.z.cross(flat.x)).atan2(side.dot(flat.x)))
}

/// `shape` (project coordinates) after `map`; none for a join, which is not moved but found again,
/// and for what cannot be turned out of the plan.
pub fn transformed(shape: &Shape, map: &Map) -> Option<Shape> {
    if matches!(map, Map::Spin { .. }) && !matches!(shape, Shape::Linear(_)) {
        return None;
    }
    let mut shape = shape.clone();
    match &mut shape {
        Shape::Point(p) => {
            p.at = map.point(p.at);
            p.rotation = map.direction(p.rotation);
            // what is mirrored keeps its front and its back: its width runs the other way and its
            // left and its right change places (an opening says itself which side is its left, and
            // what is cast in lies along its own axis)
            if map.flips() && p.opening != Some(bim_core::OpeningKind::Void) && p.role != bim_core::PointRole::CastIn {
                let turned = p.rotation + std::f64::consts::PI;
                p.rotation = turned.sin().atan2(turned.cos());
                p.mirrored = !p.mirrored;
            }
        }
        Shape::Linear(l) => {
            let was = l.clone();
            (l.start, l.end) = (map.point(l.start), map.point(l.end));
            let upright = (l.end - l.start).truncate().length() < 1e-9;
            if map.flips() && !upright && l.profile.sided() {
                // its profile cannot be mirrored: run the other way it is its own image
                std::mem::swap(&mut l.start, &mut l.end);
            } else if map.flips() && !upright {
                l.roll = -l.roll;
            } else if !matches!(map, Map::Shift(_) | Map::Scale { .. }) {
                // (scaled, its section stays and stands about its axis as it did)
                l.roll = rolled(&was, l, map).map_or(was.roll, |r| if (r - was.roll).abs() < 1e-12 { was.roll } else { r });
            }
        }
        Shape::Planar(p) => match &mut p.form {
            PlanarForm::Wall { start, end, base, .. } => {
                (*start, *end) = run(map, *start, *end, &mut p.openings);
                *base += map.lift();
            }
            PlanarForm::Slab { outline, holes, top, bulges, slope, .. } => {
                // mirrored, the outline runs the other way round: a roof still rises from its own
                // eave, and each edge keeps its bow, which is then the bulge of the edge that
                // takes its place
                if let (Some(slope), true) = (slope.as_mut(), map.flips()) {
                    let n = outline.len().max(1);
                    slope.edge = (2 * n - 2 - slope.edge % n) % n;
                }
                if map.flips() && !bulges.is_empty() {
                    let n = outline.len();
                    bulges.resize(n, 0.0);
                    *bulges = (0..n).map(|i| bulges[(2 * n - 2 - i) % n]).collect();
                }
                for ring in std::iter::once(&mut *outline).chain(holes.iter_mut()) {
                    for q in ring.iter_mut() {
                        *q = map.plan(*q);
                    }
                    // mirrored, a ring runs the other way round: turned back
                    if map.flips() {
                        ring.reverse();
                    }
                }
                *top += map.lift();
            }
            PlanarForm::Stair { base, shape, .. } => {
                shape.points_mut().for_each(|q| *q = map.plan(*q));
                // mirrored, a spiral stair turns the other way
                if let (bim_core::StairShape::Spiral { turn, .. }, true) = (&mut *shape, map.flips()) {
                    *turn = -*turn;
                }
                *base += map.lift();
            }
        },
        // a lying system keeps its line as it is turned and mirrored: its width and its
        // openings are measured to its left, so mirrored it is laid from its far side
        Shape::System(s) if s.lies() => {
            let (a, b) = (map.plan(s.start), map.plan(s.end));
            if map.flips() && s.pitch != 0.0 {
                // a roof's plane rises to the left of its eave: mirrored, its eave runs the other way
                let length = s.start.distance(s.end);
                s.outline.iter_mut().for_each(|q| *q = map.plan(*q));
                s.outline.reverse();
                for o in s.openings.iter_mut() {
                    o.along = length - o.along - o.width;
                }
                (s.start, s.end) = (b, a);
                s.base += map.lift();
                return Some(shape);
            }
            if map.flips() {
                if s.outline.is_empty() {
                    if let Some(dir) = (b - a).try_normalize() {
                        // the rectangle now lies to the right of its line: its outline says where
                        let across = -dir.perp() * s.height;
                        s.outline = vec![a, b, b + across, a + across];
                    }
                } else {
                    s.outline.iter_mut().for_each(|q| *q = map.plan(*q));
                    s.outline.reverse();
                }
                for o in s.openings.iter_mut() {
                    o.sill = -o.sill - if o.framing.is_some_and(|f| f.round) { o.width } else { o.height };
                }
            } else {
                s.outline.iter_mut().for_each(|q| *q = map.plan(*q));
            }
            (s.start, s.end) = (a, b);
            s.base += map.lift();
        }
        Shape::System(s) => {
            (s.start, s.end) = run(map, s.start, s.end, &mut s.openings);
            s.base += map.lift();
        }
        Shape::Connection(_) => return None,
    }
    Some(shape)
}

/// The reinforcement of `e` that is counted from its start, once a mirror turned it end for end.
fn turn_extras(e: &mut bim_core::Element) {
    if let (true, Shape::Linear(l)) = (e.ends_swap(), &e.shape) {
        let length = l.start.distance(l.end);
        e.extras.iter_mut().for_each(|x| *x = x.turned_end_for_end(length));
    }
}

/// The tilt of `e` once its definition has gone through `map`.
pub(crate) fn carried(e: &bim_core::Element, map: &Map) -> Option<bim_core::tilt::Tilt> {
    e.tilt.map(|t| t.carried(|p| map.point(p), map.flips()))
}

/// `e` turned about a line that is not the vertical: its definition stays as it is and its tilt
/// turns on. When that brings it upright again, its definition says where it stands and the tilt
/// goes.
fn tipped(e: &bim_core::Element, grid: &bim_core::TileGrid, about: DVec3, axis: DVec3, angle: f64) -> bim_core::Element {
    let tilt = e.tilt.unwrap_or_default().turned(about, axis, angle);
    let mut out = e.clone();
    let Some(round) = tilt.upright() else {
        out.tilt = Some(tilt);
        return out;
    };
    out.tilt = None;
    let steps = [
        (round.abs() > 1e-12).then_some(Map::Turn { about: DVec2::ZERO, angle: round }),
        (tilt.shift.length() > 1e-9).then_some(Map::Shift(tilt.shift)),
    ];
    for map in steps.iter().flatten() {
        let now = out.shape_in_project(grid);
        let Some(mut shape) = transformed(&now, map) else { continue };
        let surface = mapped_surface(&out, grid, &mut shape, map);
        if let (Shape::Point(p), Shape::Point(was), Some(cast)) = (&mut shape, &now, &mut out.cast_in) {
            let inward = crate::recesses::inward(was, cast, map);
            cast.axis = (map.point(was.at + cast.axis) - map.point(was.at)).normalize_or_zero();
            if cast.axis.z.abs() < 0.999 { p.rotation = was.rotation; }
            if let Some(way) = inward { bim_core::recess::face(p, cast, way); }
        }
        out = out.reshaped(grid, shape);
        out.surface = surface;
    }
    out
}

#[easy_ext::ext(TransformExt)]
pub impl App {
    /// Starts a move, copy, turn or mirror of the selected modelled elements, or stops the one
    /// under way when it is chosen again. Nothing selected: nothing to do.
    fn begin_transform(&mut self, kind: TransformKind) {
        // a level picked on a section is copied to a height
        if kind == TransformKind::Copy && self.begin_level_copy() {
            return;
        }
        if self.editing_mesh() {
            if kind == TransformKind::Move && !self.edit_follows_cursor() { self.edit_key('g'); self.move_from_base(); }
            return;
        }
        if kind == TransformKind::Move && self.grab_curtain_line(true) {
            return;
        }
        if kind == TransformKind::Move && self.points_picked() {
            self.edit_key('g');
            return self.move_from_base();
        }
        if self.modeller.transform.as_ref().is_some_and(|t| t.kind == kind) {
            self.modeller.transform = None;
            return;
        }
        if kind == TransformKind::Stretch {
            return self.begin_stretch();
        }
        let grid = self.modeller.model.grid;
        let elements: Vec<ElementId> = self
            .selected_modelled()
            .into_iter()
            .filter(|id| self.modeller.model.get(*id).is_some_and(|e| !matches!(e.shape_in_project(&grid), Shape::Connection(_)) || (kind == TransformKind::Move && self.modeller.model.movable_node(*id).is_some())))
            .collect();
        // nothing of the model selected: the line or shape picked on the floor plan shown
        let drawn = if elements.is_empty() { self.drawn_picked() } else { None };
        // a dimension, a text or a section line picked on the drawing, moved or turned
        let mark = if elements.is_empty() && drawn.is_none() && matches!(kind, TransformKind::Move | TransformKind::Rotate) { self.mark_to_transform() } else { None };
        // a turn on a section or an elevation is in its plane
        let upright = if kind == TransformKind::Rotate { self.upright_axis() } else { None };
        // the picked grid lines go along: moved, copied, turned or mirrored
        let grids = if drawn.is_none() && mark.is_none() && kind != TransformKind::Align { self.picked_modelled_grids() } else { Vec::new() };
        // Imported solids have no local parametric id. Reuse whole-mesh movement
        // so their file identity and undo history survive a move from a drawing.
        if kind == TransformKind::Move && drawn.is_none() && grids.is_empty() && elements.is_empty()
            && mark.is_none() && self.selected.is_some() && self.grab_imported() { return self.move_from_base(); }
        let imported = kind == TransformKind::Rotate && upright.is_none() && drawn.is_none() && mark.is_none() && grids.is_empty() && elements.is_empty() && self.can_edit_mesh();
        // nothing selected: Align takes the element its second click is on, the others the one
        // their first click is on (which is their base point too)
        if self.modeller.tool.is_some() {
            self.set_model_tool(None);
        }
        self.modeller.edit = None;
        self.modeller.refusal = None;
        self.modeller.turn_typed.clear();
        self.modeller.length_typed.clear();
        self.modeller.axis_hold = None;
        let copy_component = if kind == TransformKind::Copy && elements.is_empty() && grids.is_empty() && drawn.is_none() {
            self.copy_file_component()
        } else { None };
        self.modeller.gizmo = None;
        let copy_faces = if kind != TransformKind::Align {
            self.modeller.cursor = None;
            self.modeller.snap_mark = None;
            if let Some((view, pick)) = &mark {
                self.mark_faces(view, *pick)
            } else if imported {
                self.imported_faces()
            } else if let Some(e) = copy_component.as_ref() {
                let mut preview = bim_core::Model::new(grid);
                let Ok(id) = preview.add((**e).clone()) else { return };
                let Ok(parts) = preview.evaluate(id) else { return };
                parts.iter().flat_map(|part| crate::placing::part_faces(&grid,part)).collect()
            } else {
                self.copy_source_faces(&elements, grids.first().copied(), drawn.as_ref())
            }
        } else {
            Vec::new()
        };
        self.modeller.transform = Some(Transform { kind, elements, grids, line: None, plane: None, points: Vec::new(), drawn, copy_component, copy_faces, mark, upright, along: None, imported, origin: None, ends: Vec::new() });
    }

    /// The line or shape picked on the floor plan shown, to move, copy, turn or mirror: the plan
    /// and the run of its lines. A section's drawing stands upright, where these clicks on the
    /// work plane say nothing.
    fn drawn_picked_impl(&self) -> Option<(std::sync::Arc<str>, std::ops::Range<usize>)> {
        let view = self.shown_view().filter(|v| self.document.plan(v).is_some())?;
        match self.mark_pick? {
            crate::app::drawings::marks::MarkPick::Line(k) if k < self.document.view_lines(view).len() => Some((std::sync::Arc::from(view), self.document.shape_of(view, k).0)),
            _ => None,
        }
    }

    /// The axis a turn is about on the section or elevation shown: square to it, so that it turns
    /// anticlockwise as the drawing is seen. None on a floor plan and in 3D.
    fn upright_axis(&self) -> Option<DVec3> {
        let view = self.shown_view().filter(|v| self.document.section(v).is_some())?;
        let frame = self.drawing_frame(view)?;
        frame.u.cross(frame.v).as_dvec3().try_normalize()
    }

    /// The dimension, text or section line picked on the drawing shown.
    fn mark_to_transform(&self) -> Option<(std::sync::Arc<str>, crate::app::drawings::marks::MarkPick)> {
        use crate::app::drawings::marks::MarkPick;
        let view = self.shown_view()?;
        self.mark_pick.filter(|m| !matches!(m, MarkPick::Line(_))).map(|m| (std::sync::Arc::from(view), m))
    }

    /// The lines that show where a mark comes while it is moved or turned.
    fn mark_faces(&self, view: &str, pick: crate::app::drawings::marks::MarkPick) -> crate::app::kinds::modeller::placing::Faces {
        use crate::app::drawings::marks::MarkPick;
        let Some(frame) = self.drawing_frame(view) else { return Vec::new() };
        let line = |a: [f64; 2], b: [f64; 2]| vec![vec![frame.world(a), frame.world(b)]];
        match pick {
            MarkPick::Dimension(k) => self.document.view_marks(view).and_then(|(d, _)| d.get(k)).map(|d| d.intervals().map(|(_, [a, b])| line(a, b)).collect()).unwrap_or_default(),
            MarkPick::Note(k) => {
                let tags = self.document.view_tags(view);
                let notes = self.document.view_notes(view).unwrap_or(&[]);
                let Some(n) = notes.get(k).or_else(|| k.checked_sub(notes.len()).and_then(|k| tags.get(k))) else { return Vec::new() };
                // about as long as its longest line is written
                let letters = n.text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
                let long = letters * n.size * 0.6 * self.document.view_scale(view).unwrap_or(50.0);
                let start = match n.align { crate::document::Align::Left => 0.0, crate::document::Align::Center => -0.5, crate::document::Align::Right => -1.0 };
                let at = |s: f64| [n.at[0] + n.angle.cos() * long * s, n.at[1] + n.angle.sin() * long * s];
                vec![line(at(start), at(start + 1.0))]
            }
            MarkPick::Section(k) => crate::drawing2d::plan_section_marks(&self.document, view).into_iter().find(|m| m.0 == k).map(|(_, _, from, to)| vec![line(from, to)]).unwrap_or_default(),
            MarkPick::Sign(k) => {
                let scale = self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE);
                let ops = self.document.view_signs(view).get(k).map(|s| crate::signs::edit::one(&self.document, s, scale)).unwrap_or_default();
                ops.iter().filter_map(|op| if let crate::signs::Op::Line(a, b, ..) = op { Some(line(*a, *b)) } else { None }).collect()
            }
            MarkPick::Fill(k) => self.document.own_fills(view).get(k).map(|f| f.loops.iter().flat_map(|l| l.iter().zip(l.iter().cycle().skip(1))).map(|(a, b)| line(*a, *b)).collect()).unwrap_or_default(),
            MarkPick::Line(_) | MarkPick::Image(_) | MarkPick::Crop => Vec::new(),
        }
    }

    /// The triangles of the imported object picked, which show where it comes.
    fn imported_faces(&self) -> crate::app::kinds::modeller::placing::Faces {
        let Some((shown, owner, source, file)) = self.imported_key() else { return Vec::new() };
        let Some(mesh) = self.model.as_ref().and_then(|scene| crate::mesh_edit::Mesh::from_scene(scene, shown, owner, source, file)) else { return Vec::new() };
        // (a mesh of many triangles shows its edges by a part of them)
        let every = (mesh.edges.len() / 4000).max(1);
        mesh.edges.iter().step_by(every).map(|&[a, b]| vec![vec![mesh.points[a].as_vec3(), mesh.points[b].as_vec3()]]).collect()
    }

    /// The dimensions and texts picked on the view shown, but `done`, go through `map`.
    fn transform_boxed_marks(&mut self, done: Option<crate::app::drawings::marks::MarkPick>, map: &Map) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        for pick in self.marks_picked().into_iter().filter(|m| Some(*m) != done) {
            self.transform_mark(&view, pick, map);
        }
    }

    /// The mark of `done` goes where its points say: one step to take back.
    fn transform_mark(&mut self, view: &str, pick: crate::app::drawings::marks::MarkPick, map: &Map) {
        use crate::app::drawings::marks::MarkPick;
        let Some(frame) = self.drawing_frame(view) else { return };
        let world = |q: [f64; 2]| frame.origin.as_dvec3() + frame.u.as_dvec3() * q[0] + frame.v.as_dvec3() * q[1];
        let onto = |q: [f64; 2]| {
            let d = map.point(world(q)) - frame.origin.as_dvec3();
            [d.dot(frame.u.as_dvec3()), d.dot(frame.v.as_dvec3())]
        };
        match (pick, map) {
            // (on an elevation the mark only says where the section is)
            (MarkPick::Section(_), _) if self.document.plan(view).is_none() => {}
            (MarkPick::Section(k), _) => {
                let Some((from, to)) = self.document.sections().get(k).map(|s| (onto(s.from), onto(s.to))) else { return };
                self.set_section_line_at(k, from, to);
            }
            (_, Map::Shift(_)) => {
                let (o, d) = (onto([0.0; 2]), [0.0; 2]);
                self.shift_mark(view, pick, [o[0] - d[0], o[1] - d[1]]);
            }
            (MarkPick::Dimension(k), Map::Turn { angle, .. } | Map::Spin { angle, .. }) => self.document.turn_dimension(view, k, *angle, &onto),
            (MarkPick::Note(k), Map::Turn { angle, .. } | Map::Spin { angle, .. }) => {
                self.document.turn_note(view, k, *angle, &onto);
            }
            (MarkPick::Sign(k), Map::Turn { .. } | Map::Spin { .. }) => {
                if let Some(sign) = self.document.view_signs(view).get(k).map(|s| crate::signs::edit::mapped(s, &onto)) {
                    self.document.set_sign(view, k, sign);
                }
            }
            (MarkPick::Fill(k), Map::Turn { .. } | Map::Spin { .. }) => {
                if let Some(mut fill) = self.document.own_fills(view).get(k).cloned() {
                    fill.loops.iter_mut().flatten().for_each(|q| *q = onto(*q));
                    self.document.set_fill(view, k, Some(fill));
                }
            }
            _ => {}
        }
    }

    /// Turns the imported object picked about a point in plan.
    fn turn_imported(&mut self, map: &Map) {
        self.open_mesh();
        let Some(mesh) = self.modeller.edit.as_mut().and_then(|e| e.mesh.as_mut()) else { return };
        mesh.whole = true;
        for p in &mut mesh.points {
            *p = map.point(*p);
        }
        self.finish_mesh();
        // a turn that cannot be made leaves the object as it was
        if self.modeller.refusal.is_some() {
            self.modeller.edit = None;
        }
    }

    /// Esc: the points clicked go, else the transform itself. False when none was under way.
    fn escape_transform(&mut self) -> bool {
        self.modeller.length_typed.clear();
        self.modeller.axis_hold = None;
        // a move by the gizmo is dropped whole
        if self.modeller.gizmo.take().is_some() {
            self.modeller.transform = None;
        }
        match self.modeller.transform.as_mut() {
            Some(t) if !t.points.is_empty() && t.origin.is_none() => t.points.clear(),
            Some(_) => self.modeller.transform = None,
            None => return false,
        }
        self.modeller.refusal = None;
        true
    }

    /// The point under (x, y) of a move, a copy, a row or a turn in an upright drawing, which has
    /// no unique intersection with the horizontal work plane: it goes in the drawing's own
    /// horizontal and vertical axes, and lands as a tool that draws there does (the snap says on
    /// what).
    fn upright_point(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(DVec3, Option<crate::snaps::Snap>)> {
        let t = self.modeller.transform.as_ref().filter(|t| matches!(t.kind, TransformKind::Move | TransformKind::Copy | TransformKind::Array | TransformKind::Rotate))?;
        // a turn in 3D about x or y: in the plane square to that axis, through the centre
        if let (None, Some(axis), Some(about), TransformKind::Rotate) = (self.shown_view(), t.upright, t.points.first(), t.kind) {
            let (from, way) = self.screen(width, height).ray(glam::Vec2::new(x, y));
            let (from, way) = (from.as_dvec3(), way.as_dvec3());
            let square = way.dot(axis);
            return (square.abs() > 0.05).then(|| (from + way * ((*about - from).dot(axis) / square), None));
        }
        let view = self.document.section(self.shown_view()?)?;
        if view.is_upright() {
            return self.on_section(view, t.points.first().copied(), x, y, width, height);
        }
        let frame = self.drawing_frame(&view.path)?;
        let q = frame.drawing(self.screen(width, height).ray(glam::Vec2::new(x, y)))?;
        Some((frame.world(q).as_dvec3(), None))
    }

    /// A click while a transform is under way: its next point, snapped as a tool's; with the
    /// last one the elements go where the points say.
    fn transform_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let (z, ..) = self.work_plane();
        // an arrow of the gizmo clicked: this click puts it down along that axis
        let p = if self.gizmo_drag(x, y, width.max(1.0), height.max(1.0)) {
            let Some(p) = self.modeller.cursor else { return };
            p
        } else if let Some(p) = self.origin_corner(x, y, width.max(1.0), height.max(1.0)).or_else(|| self.upright_point(x, y, width, height).map(|(p, _)| p)) {
            p
        } else {
            let Some(p) = self.plane_point(x, y, width, height, z) else { return };
            self.snapped(p, x, y, width, height)
        };
        // F3 switched every snap off for this click only, and X or Y held it to an axis until it
        // (typed before the base point it holds what goes from there)
        self.modeller.snaps_off_once = false;
        if self.modeller.transform.as_ref().is_none_or(|t| !t.points.is_empty()) {
            self.modeller.axis_hold = None;
        }
        if self.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::Align) {
            return self.align_click(p, x, y, width, height);
        }
        // an array with its points clicked waits for its number: a click makes it as it is
        if self.array_counting() {
            self.finish_array();
            return;
        }
        let Some(t) = self.modeller.transform.as_ref() else { return };
        // a stretch waits for its box
        if t.kind == TransformKind::Stretch && t.ends.is_empty() {
            return;
        }
        // nothing selected: the first click picks the element it is on, and is the base point
        if t.points.is_empty() && t.elements.is_empty() && t.grids.is_empty() && t.drawn.is_none() && t.copy_component.is_none() && t.mark.is_none() && !t.imported && t.ends.is_empty() {
            let Some(anchor) = self.anchor_at(p.truncate().to_array()) else { return };
            let source = vec![ElementId(anchor.element)];
            let copy_faces = if t.kind != TransformKind::Align { self.copy_source_faces(&source, None, None) } else { Vec::new() };
            if let Some(t) = self.modeller.transform.as_mut() {
                t.elements = source;
                t.copy_faces = copy_faces;
            }
        }
        // a distance, an angle or a factor typed is what the preview shows, and what a click makes
        if self.scale_typing() && self.scale_typed().is_some() {
            return self.scale_by_typed();
        }
        if !self.modeller.length_typed.is_empty() && self.transform_typing().is_some() {
            self.modeller.cursor = Some(p);
            if self.transform_typed() && self.modeller.length_typed.is_empty() {
                return;
            }
            self.modeller.length_typed.clear();
        }
        let Some(t) = self.modeller.transform.as_mut() else { return };
        if t.kind != TransformKind::Align { self.modeller.cursor = Some(p); }
        t.points.push(p);
        if t.points.len() < t.kind.clicks() {
            return;
        }
        let Some(done) = self.modeller.transform.take() else { return };
        self.finish_transform(done);
    }

    /// The points of `done` are all clicked (or typed): its elements, grid lines or drawn lines go
    /// where they say. A copy of elements stays on, with its base point, for the next copy.
    fn finish_transform(&mut self, done: Transform) {
        match map_of(&done, &done.points) {
            Some(Map::Shift(by)) if done.kind == TransformKind::Stretch => self.finish_stretch(&done.ends, by),
            Some(map) if done.mark.is_some() => {
                let Some((view, pick)) = done.mark else { return };
                self.transform_mark(&view, pick, &map);
                self.transform_boxed_marks(Some(pick), &map);
            }
            Some(map) if done.origin.is_some() => {
                if let Some(id) = done.origin { self.set_group_origin(id, done.points.first().map(|p| map.point(*p))); }
            }
            Some(map) if done.imported => self.turn_imported(&map),
            // an array has its points: it stays on for its number
            Some(_) if done.kind.arrays() => {
                self.modeller.length_typed.clear();
                self.modeller.transform = Some(done);
            }
            // a floor plan's drawing has the model's x and y: its lines go through the same map
            Some(map) if done.drawn.is_some() => {
                let Some((view, run)) = done.drawn else { return };
                if !done.kind.copies() {
                    self.transform_boxed_marks(None, &map);
                }
                self.map_drawn(&view, run, done.kind.copies(), &map);
            }
            Some(map) => {
                // the dimensions and texts selected with the elements go along
                if matches!(done.kind, TransformKind::Move | TransformKind::Rotate) {
                    self.transform_boxed_marks(None, &map);
                }
                self.transform_picked(&done, &map);
                // Copy goes on from the same base point: more copies of what was copied, the
                // newest of them selected, until the right button or Esc ends it
                if done.kind == TransformKind::Copy && (!done.elements.is_empty() || done.copy_component.is_some()) && done.grids.is_empty() && self.modeller.refusal.is_none() {
                    let base = done.points[0];
                    self.modeller.cursor = Some(base);
                    self.modeller.transform = Some(Transform { points: vec![base], ..done });
                }
            }
            // points that say nothing: clicked again
            None => self.modeller.transform = Some(Transform { points: Vec::new(), ..done }),
        }
    }

    /// The runs of the lines drawn on `view` that are picked: `run`, and what else a selection box
    /// took.
    fn drawn_runs(&self, view: &str, run: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
        let others = self.lines_picked().into_iter().filter(|k| *k != run.start).map(|k| self.document.shape_of(view, k).0);
        std::iter::once(run.clone()).chain(others).collect()
    }

    /// Every line and shape picked on `view` goes through `map`: where it is, or (`copy`) as a new
    /// one. What was moved or made is picked.
    fn map_drawn(&mut self, view: &str, run: std::ops::Range<usize>, copy: bool, map: &Map) {
        let runs = self.drawn_runs(view, run);
        let now: Vec<usize> = runs.into_iter().filter_map(|run| self.document.map_view_lines(view, run, copy, &|q| map.plan(DVec2::new(q[0], q[1])).to_array())).map(|run| run.start).collect();
        self.set_lines_picked(now);
    }

    /// Enter with a distance typed in a move or copy (the way the cursor points, or the angle
    /// typed), or an angle typed in a rotation: it is done as the clicks would have done it.
    fn transform_typed(&mut self) -> bool {
        let Some(t) = self.modeller.transform.clone() else { return false };
        let points = if t.kind.turns() {
            let Some(degrees) = crate::typed_length::evaluate(&self.modeller.length_typed) else { return true };
            let about = t.points[0];
            let (u, v) = plane_of(t.upright.unwrap_or(DVec3::Z));
            let (sin, cos) = degrees.to_radians().sin_cos();
            vec![about, about + u, about + u * cos + v * sin]
        } else {
            let Some(end) = self.typed_end() else { return true };
            vec![t.points[0], end]
        };
        self.modeller.length_typed.clear();
        self.modeller.axis_hold = None;
        self.modeller.transform = None;
        self.finish_transform(Transform { points, ..t });
        true
    }

    /// How many an array makes, the first one counted: what was typed last, three to begin with.
    fn array_count(&self) -> usize {
        if self.modeller.array_count < 2 { 3 } else { self.modeller.array_count }
    }

    /// An array is under way with all its points: its number is typed, Tab says whether the
    /// points were to the second or to the last, Enter or a click makes it.
    fn array_counting(&self) -> bool {
        self.modeller.transform.as_ref().is_some_and(|t| t.kind.arrays() && t.points.len() >= t.kind.clicks())
    }

    /// Whether a move, a copy, a rotation or a scaling of something selected still wants its first
    /// point: the axis can be typed already, and but for a move the number too, which goes about or
    /// from the middle of what is selected.
    fn types_from_middle(&self) -> bool {
        use TransformKind::*;
        self.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty() && matches!(t.kind, Move | Copy | Rotate | Scale) && !t.copy_faces.is_empty()) && !self.grid_copying()
    }

    /// The first character of a distance, an angle or a factor typed before the first point is
    /// clicked: the middle of what is taken is that point (the origin of the group selected, when
    /// it has one).
    fn type_from_middle(&mut self) {
        if !self.types_from_middle() {
            return;
        }
        let Some(t) = self.modeller.transform.as_ref() else { return };
        let model = &self.modeller.model;
        let own = self.selected_group().and_then(|id| model.group(id)).and_then(|g| g.origin);
        let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
        let mut reach = |p: DVec3| (lo, hi) = (lo.min(p), hi.max(p));
        for id in &t.elements {
            for part in model.evaluate(*id).unwrap_or_default() {
                let origin = model.grid.origin(part.tile);
                part.solid.positions.iter().for_each(|p| reach(origin + *p));
            }
        }
        // what is no modelled element, by the lines it is shown with
        if t.elements.is_empty() {
            t.copy_faces.iter().flatten().flatten().for_each(|p| reach(p.as_dvec3()));
        }
        // (to a micrometre: a middle is not a hair off)
        let Some(at) = own.or_else(|| (lo.x <= hi.x).then(|| ((lo + hi) / 2.0 * 1e6).round() / 1e6)) else { return };
        if let Some(t) = self.modeller.transform.as_mut() {
            t.points.push(at);
        }
        self.modeller.cursor.get_or_insert(at);
    }

    /// A scaling with its base point in: a factor can be typed for it in place of its two other
    /// points.
    fn scale_typing(&self) -> bool {
        self.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::Scale && !t.points.is_empty())
    }

    /// The factor typed for the scaling so far, when it is one: more than nothing, and no more
    /// than a thousand times.
    fn scale_typed(&self) -> Option<f64> {
        crate::document::typed_number(&self.modeller.length_typed).filter(|f| *f >= 0.001 && *f <= 1000.0)
    }

    /// Enter with a factor typed: what is scaled comes that many times as far from the base
    /// point. A factor that is none is typed again.
    fn scale_by_typed(&mut self) {
        let Some(factor) = self.scale_typed() else { return self.modeller.length_typed.clear() };
        self.modeller.length_typed.clear();
        let Some(done) = self.modeller.transform.take() else { return };
        let Some(about) = done.points.first().map(|p| p.truncate()) else { return };
        self.modeller.cursor = None;
        self.modeller.snap_mark = None;
        let map = Map::Scale { about, factor, along: done.along };
        if let Some((view, run)) = done.drawn.clone() {
            self.map_drawn(&view, run, false, &map);
        } else {
            self.transform_picked(&done, &map);
        }
    }

    /// Split on, or off again: with it on a click on a wall, a beam or a column cuts it in two.
    fn toggle_split(&mut self) {
        let on = !self.modeller.split;
        self.set_model_tool(None);
        self.modeller.transform = None;
        self.modeller.refusal = None;
        self.modeller.split = on;
    }

    /// What Split waits for, said over the view while it is on.
    fn split_hint(&self, l: openaec_ui::Language) -> Option<String> {
        self.modeller.split.then(|| l.text("Splitsen · klik op een wand, ligger, kolom of getekende lijn waar hij in tweeën moet · Esc: stoppen", "Split · click a wall, a beam, a column or a drawn line where it is to be cut in two · Esc: stop").to_string())
    }

    /// A click at (x, y) while Split is on: the wall, beam, column or system under it is cut in
    /// two there, each part with what the whole had; an opening goes with the part it is in.
    /// The tool stays on. False when the tool is off, so the click is another's.
    fn split_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if !self.modeller.split {
            return false;
        }
        self.modeller.refusal = None;
        let (plane, p) = if self.upright_shown().is_some() {
            // in a section or an elevation: a column too, at a height
            let at = self.upright_shown().and_then(|s| self.on_section(s, None, x, y, width, height));
            let (Some((p, _)), Some(plane)) = (at, self.shown_view().and_then(|view| self.dimension_plane(view))) else { return true };
            (plane, p)
        } else {
            let (z, ..) = self.work_plane();
            let Some(p) = self.plane_point(x, y, width, height, z) else { return true };
            (Plane::Plan, self.snapped(p, x, y, width, height))
        };
        let q = plane.project(p);
        let held = self.hold_in(plane, DimensionReference::AsClicked, q.to_array());
        let Some((_, anchor)) = held.filter(|(_, anchor)| !anchor.grid) else { return true };
        self.split_in(ElementId(anchor.element), plane, q);
        self.modeller.split = true;
        true
    }

    /// Cuts element `id` in two at the point of its line nearest `at`, seen from above.
    fn split_element(&mut self, id: ElementId, at: DVec2) -> Option<ElementId> {
        self.split_in(id, Plane::Plan, at)
    }

    /// Cuts element `id` in two at the point of its line nearest `at` in the drawing `plane`: it
    /// keeps the part from its start, and a new element like it is the part to its end. Each keeps
    /// the connections on its own part. Gives the new one; none when it has no line to cut, the
    /// point is at an end, or an opening stands on the cut.
    fn split_in(&mut self, id: ElementId, plane: Plane, at: DVec2) -> Option<ElementId> {
        /// How near an end a cut makes no two elements (metres).
        const END: f64 = 0.02;
        let grid = self.modeller.model.grid;
        let e = self.modeller.model.get(id).cloned()?;
        let shape = e.shape_in_project(&grid);
        // where along its line the cut comes (metres, and as a part of the whole), when that is
        // between its ends
        let along = |a: DVec3, b: DVec3| {
            let (p, q, length) = (plane.project(a), plane.project(b), a.distance(b));
            let part = (at - p).dot(q - p) / p.distance_squared(q).max(1e-12);
            let d = part * length;
            (p.distance(q) > 2.0 * END && d > END && d < length - END).then_some((d, part))
        };
        // the openings of the two parts; none when one stands on the cut
        let parted = |openings: &[Opening], d: f64| {
            if openings.iter().any(|o| o.along < d && o.along + o.width > d) {
                return None;
            }
            let (first, second): (Vec<Opening>, Vec<Opening>) = openings.iter().copied().partition(|o| o.along + o.width <= d);
            Some((first, second.into_iter().map(|mut o| { o.along -= d; o }).collect::<Vec<_>>()))
        };
        let (mut first, mut second) = (shape.clone(), shape.clone());
        let mut bows = [e.bow; 2];
        match (&mut first, &mut second) {
            (Shape::Linear(a), Shape::Linear(b)) => {
                let (_, part) = along(a.start, a.end)?;
                let cut = a.start + (a.end - a.start) * part;
                (a.end, b.start) = (cut, cut);
            }
            (Shape::Planar(a), Shape::Planar(b)) => {
                let (PlanarForm::Wall { start, end, base, .. }, PlanarForm::Wall { start: from, .. }) = (&mut a.form, &mut b.form) else { return None };
                let (mut d, part) = along(start.extend(*base), end.extend(*base))?;
                let mut cut = *start + (*end - *start) * part;
                // along an arc: over that place of the line between its ends, in two arcs
                if let Some(arc) = e.arc() {
                    let origin = grid.origin(e.tile).truncate();
                    d = arc.over_chord(cut - origin)?;
                    cut = arc.at(d).0 + origin;
                    bows = [d, arc.length() - d].map(|long| Some(arc.bulge_of(long / arc.length())));
                }
                (a.openings, b.openings) = parted(&a.openings, d)?;
                (*end, *from) = (cut, cut);
            }
            (Shape::System(a), Shape::System(b)) if !a.lies() => {
                let (d, part) = along(a.start.extend(a.base), a.end.extend(a.base))?;
                let cut = a.start + (a.end - a.start) * part;
                (a.openings, b.openings) = parted(&a.openings, d)?;
                (a.end, b.start) = (cut, cut);
            }
            _ => return None,
        }
        // a column cut at a height: its upper part stands on the level there
        let level = match &second {
            Shape::Linear(l) if (l.end - l.start).truncate().length() < END => self.plane_under(l.start.z.min(l.end.z)).2,
            _ => None,
        };
        let before = self.modeller.model.clone();
        // (of a linear element what is joined past the cut goes with the second part)
        let line_cut = match &first {
            Shape::Linear(a) => Some(a.end),
            _ => None,
        };
        let mut kept = e.reshaped(&grid, first);
        kept.id = e.id;
        let mut made = e.reshaped(&grid, second);
        made.level = level.clone().or(made.level);
        let base = e.name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(e.name.as_str(), |(base, _)| base);
        let number = self.modeller.model.iter().filter(|o| o.class() == made.class()).count() + 1;
        made.name = self.modeller.model.free_name(base, number);
        made.source = None;
        made.reinforcement_areas.clear();
        [kept.bow, made.bow] = bows;
        let result = match line_cut {
            Some(cut) => self.modeller.model.part_in_two(id, cut, cut, &made.name).and_then(|new| {
                let Some(mut upper) = self.modeller.model.get(new).filter(|_| level.is_some()).cloned() else { return Ok(new) };
                upper.level = level;
                self.modeller.model.replace(upper).map(|()| new)
            }),
            // the new part first: the connections that hold on to it go with it, and only then
            // does the one that stays let go of that end
            None => self.modeller.model.add(made).and_then(|new| {
                self.joints_go_to(id, new);
                self.modeller.model.replace(kept).map(|()| new)
            }),
        };
        match result {
            Ok(new) => {
                self.joins_follow(&[id, new]);
                self.show_modelled();
                self.keep_model_history();
                self.select_modelled(new);
                Some(new)
            }
            Err(refusal) => {
                self.modeller.model = before;
                self.modeller.refusal = Some(refusal);
                None
            }
        }
    }

    /// The connections of `id` that `new`, a part of it to its end, takes part in now: those
    /// that hold when it stands in the place of `id` in them.
    fn joints_go_to(&mut self, id: ElementId, new: ElementId) {
        let joints: Vec<_> = self.modeller.model.connections_of(id).cloned().collect();
        for mut joint in joints {
            let Shape::Connection(c) = &mut joint.shape else { continue };
            // (a cap closes an end, whatever stands there)
            if matches!(&c.kind, bim_core::ConnectionKind::Cap(cap) if !cap.at_end) {
                continue;
            }
            for member in [&mut c.primary, &mut c.secondary].into_iter().chain(&mut c.others).filter(|m| **m == id) {
                *member = new;
            }
            // refused: it is of the part that stays
            let _ = self.modeller.model.replace(joint);
        }
    }

    /// The number typed for the array so far, when it is one an array can have.
    fn array_typed(&self) -> Option<usize> {
        self.modeller.length_typed.parse::<usize>().ok().filter(|n| (2..=ARRAY_MOST).contains(n))
    }

    /// Enter or a click with the points of an array in: the copies are made, each a step further
    /// than the one before (or spread up to the last), as one step to take back. They are
    /// selected. When the kernel refuses one, none is made and the array stays on.
    fn finish_array(&mut self) {
        if !self.modeller.length_typed.is_empty() {
            // a number an array cannot have is typed again
            let Some(count) = self.array_typed() else { return self.modeller.length_typed.clear() };
            self.modeller.array_count = count;
            self.modeller.length_typed.clear();
        }
        let Some(done) = self.modeller.transform.clone() else { return };
        let Some(map) = Map::of(done.kind, &done.points) else { return };
        let (count, last) = (self.array_count(), self.modeller.array_last);
        let before = self.modeller.model.clone();
        let mut made = Vec::new();
        let runs = done.drawn.as_ref().map(|(view, run)| self.drawn_runs(view, run.clone())).unwrap_or_default();
        for k in 1..count {
            let step = map.step(k, count, last);
            if let Some((view, _)) = &done.drawn {
                for run in &runs {
                    self.document.map_view_lines(view, run.clone(), true, &|q| step.plan(DVec2::new(q[0], q[1])).to_array());
                }
                continue;
            }
            if !done.elements.is_empty() {
                let copies = self.transform_elements(&done.elements, &step, true);
                if self.modeller.refusal.is_some() {
                    self.modeller.model = before;
                    self.show_modelled();
                    return;
                }
                made.extend(copies);
            }
            let slid = self.grids_slide(&done, &step);
            self.map_grids(&done.grids, &slid, true);
        }
        self.modeller.transform = None;
        self.modeller.cursor = None;
        if !made.is_empty() {
            self.select_modelled_all(&made);
        }
    }

    /// What the bar says of the array under way, after its hint: its number and how its points
    /// are read.
    fn array_hint(&self, l: openaec_ui::Language) -> String {
        if !self.modeller.transform.as_ref().is_some_and(|t| t.kind.arrays()) {
            return String::new();
        }
        let count = self.array_typed().unwrap_or_else(|| self.array_count());
        let to = if self.modeller.array_last { l.text("tot de laatste", "to the last") } else { l.text("tot de tweede", "to the second") };
        format!(" · {} {count} · {to}", l.text("aantal", "number"))
    }

    /// `map` for grid lines moved or copied alone: a shift keeps only what is square to the lines
    /// when they all run the same way (see [`crate::grids::across_shift`]); any other map as it is.
    fn grids_slide(&self, done: &Transform, map: &Map) -> Map {
        let alone = done.elements.is_empty() && done.drawn.is_none();
        match map {
            Map::Shift(by) if alone && !done.grids.is_empty() => {
                // (a curved one goes where it is put)
                if done.grids.iter().filter_map(|&i| self.modeller.model.grids().get(i)).any(|g| g.course().is_curved()) {
                    return *map;
                }
                let lines: Vec<(DVec2, DVec2)> = done.grids.iter().filter_map(|&i| self.modeller.model.grids().get(i)).map(|g| (g.start, g.end)).collect();
                Map::Shift(crate::grids::across_shift(&lines, by.truncate()).extend(by.z))
            }
            other => *other,
        }
    }

    /// What transform `done` took goes through `map`: its elements, then its grid lines, which
    /// stay picked (the copies, when it copies).
    fn transform_picked(&mut self, done: &Transform, map: &Map) {
        // grid lines alone slide sideways: what is along them of a move or copy is let go
        if let Some(e) = &done.copy_component {
            let grid = &self.modeller.model.grid;
            let Some(mut shape) = transformed(&e.shape_in_project(grid), map) else { return };
            let surface = mapped_surface(&e, grid, &mut shape, map);
            match self.add_typed_element(&e.name, e.level.clone(), None, None, shape, e.kind_data.pile().is_some(), e.fitted.clone(), None, surface) {
                Ok(id) => {
                    self.modeller.refusal = None;
                    self.select_modelled(id);
                }
                Err(reason) => self.modeller.refusal = Some(reason),
            }
            return;
        }
        let map = &self.grids_slide(done, map);
        if !done.elements.is_empty() {
            self.transform_elements(&done.elements, map, done.kind.copies());
        }
        self.map_grids(&done.grids, map, done.kind.copies());
    }

    /// The faces Align can pick of `ids` (all modelled elements when `None`), project coordinates.
    fn align_faces_of(&self, ids: Option<&[ElementId]>) -> Vec<crate::align_faces::Face> {
        let grid = self.modeller.model.grid;
        self.modeller
            .model
            .iter()
            // (what is tilted has its faces elsewhere than its definition says)
            .filter(|e| e.tilt.is_none() && ids.is_none_or(|ids| ids.contains(&e.id)))
            .flat_map(|e| crate::align_faces::faces(e.id, &e.shape_in_project(&grid)))
            .collect()
    }

    /// The face of `faces` under viewport point (x, y), and where the ray meets it.
    fn align_face_under(&self, faces: Vec<crate::align_faces::Face>, x: f32, y: f32, width: f32, height: f32) -> Option<(crate::align_faces::Face, DVec3)> {
        let (o, d) = self.ray_under(x, y, width, height);
        crate::align_faces::nearest(faces, o, d)
    }

    /// An end of a wall or a linear element of `faces` whose face runs as `normal` and lies within
    /// a snap of the cursor in plan: the end Align lengthens or shortens when it is clicked on a
    /// floor plan, where the ray meets the top first. With where it is.
    fn align_end_near(&self, faces: &[crate::align_faces::Face], normal: DVec3, p: DVec3, x: f32, y: f32, width: f32, height: f32) -> Option<(crate::align_faces::Face, DVec3)> {
        use crate::align_faces::Side;
        faces
            .iter()
            .filter(|f| matches!(f.side, Side::WallStart | Side::WallEnd | Side::LinearStart | Side::LinearEnd) && f.normal.dot(normal).abs() > 1.0 - 1e-6)
            .filter_map(|f| {
                let (lo, hi) = f.corners.iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(lo, hi), c| (lo.min(c.truncate()), hi.max(c.truncate())));
                let q = p.truncate().clamp(lo, hi).extend(p.z);
                let s = self.on_screen(q, width, height)?;
                let off = (s.0 - x).hypot(s.1 - y);
                (off <= crate::SNAP_PIXELS).then(|| (off, f.clone(), f.corners[0].truncate().extend(p.z)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, f, at)| (f, at))
    }

    /// The face clicked of an Align brought onto its reference plane (`on`, `normal`): through
    /// the face's shape handle when it has one that runs as the reference (only that element
    /// changes), else by a move of the elements square to the reference: the selected ones, or the
    /// face's own when none are. One step of the history; the kernel may refuse it.
    fn align_face_onto(&mut self, face: &crate::align_faces::Face, at: DVec3, on: DVec3, normal: DVec3, selected: &[ElementId]) {
        use crate::align_faces::Side;
        let grid = self.modeller.model.grid;
        let Some(e) = self.modeller.model.get(face.element).cloned() else { return };
        let handle = face.side != Side::Moves && face.normal.dot(normal).abs() > 1.0 - 1e-6;
        self.modeller.transform = None;
        if !handle {
            let by = normal * (on - at).dot(normal);
            let elements = if selected.contains(&face.element) { selected.to_vec() } else { vec![face.element] };
            self.transform_elements(&elements, &Map::Shift(by), false);
            return;
        }
        let Some(shape) = crate::align_faces::aligned(&e.shape_in_project(&grid), face, at, on, normal) else { return };
        let mut changed = e.reshaped(&grid, shape);
        changed.id = e.id;
        match self.modeller.model.replace(changed) {
            Ok(()) => {
                self.modeller.refusal = None;
                self.joins_follow(&[e.id]);
                self.show_modelled();
                self.select_modelled_all(&[e.id]);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// A click of Align. First the reference: the line under the cursor (a grid line, a wall's
    /// face in plan, an edge), else the face of an element under it (a floor's top, a wall's
    /// side or top, in any view). A click on neither is not taken. Then the face that comes onto
    /// it (see [`crate::align_faces`]): a face with a shape handle, run as the reference (a wall's
    /// top onto a floor's underside, its end onto a grid line), goes there as the handle would be
    /// dragged; any other moves the selected elements (with none selected, the face's element)
    /// square to the reference. On a line, a click beside every face brings the point clicked
    /// onto it, as the elements the point lies on move.
    fn align_click(&mut self, p: DVec3, x: f32, y: f32, width: f32, height: f32) {
        let Some(t) = self.modeller.transform.as_ref() else { return };
        let Some((plane_on, normal)) = t.plane else {
            let line = self.line_under(p, x, y, width, height);
            let plane = match line {
                Some((on, along)) => Some((on.extend(p.z), along.perp().extend(0.0))),
                None => self.align_face_under(self.align_faces_of(None), x, y, width, height).map(|(f, at)| (at, f.normal)),
            };
            if let Some(t) = self.modeller.transform.as_mut().filter(|_| plane.is_some()) {
                t.line = line;
                t.plane = plane;
                t.points.push(p);
            }
            return;
        };
        let selected = t.elements.clone();
        let candidates = self.align_faces_of((!selected.is_empty()).then_some(selected.as_slice()));
        // the end of a wall or a member clicked in plan, then the face under the cursor
        let picked = self.align_end_near(&candidates, normal, p, x, y, width, height).or_else(|| self.align_face_under(candidates, x, y, width, height));
        let Some((on, along)) = t.line else {
            // a face as the reference: the face clicked comes onto its plane
            if let Some((face, at)) = picked {
                self.align_face_onto(&face, at, plane_on, normal, &selected);
            }
            return;
        };
        // a line as the reference: a face with a handle that runs as the line goes onto it
        if let Some((face, at)) = picked.filter(|(f, _)| f.side != crate::align_faces::Side::Moves && f.normal.dot(normal).abs() > 1.0 - 1e-6) {
            self.align_face_onto(&face, at, plane_on, normal, &selected);
            return;
        }
        let Some(t) = self.modeller.transform.as_ref() else { return };
        let elements = if t.elements.is_empty() { self.anchor_at(p.truncate().to_array()).map(|a| vec![ElementId(a.element)]).unwrap_or_default() } else { t.elements.clone() };
        // a click on a line that runs as the first does (a wall's face) brings that line onto it
        let p = match self.line_under(p, x, y, width, height) {
            Some((q, way)) if way.perp_dot(along).abs() < 1e-6 => q.extend(p.z),
            _ => p,
        };
        // a click on nothing: clicked again
        if elements.is_empty() {
            return;
        }
        self.modeller.transform = None;
        let across = along.perp();
        let by = across * (on - p.truncate()).dot(across);
        self.transform_elements(&elements, &Map::Shift(by.extend(0.0)), false);
    }

    /// The lines Align knows: those a click snaps to, and both faces of every wall.
    fn align_lines(&self) -> Vec<(DVec2, DVec2)> {
        let grid = self.modeller.model.grid;
        let mut lines = self.snap_lines();
        for e in self.modeller.model.iter() {
            if let Shape::Planar(w) = e.shape_in_project(&grid) {
                if let PlanarForm::Wall { start, end, .. } = w.form {
                    if let Some(along) = (end - start).try_normalize() {
                        let off = along.perp() * (w.total_thickness() / 2.0);
                        lines.extend([(start + off, end + off), (start - off, end - off)]);
                    }
                }
            }
        }
        lines
    }

    /// The line under the cursor: a point on it and the way it runs. `p` is the click on the
    /// work plane (snapped or not: the cursor itself says which line is nearest).
    fn line_under(&self, p: DVec3, x: f32, y: f32, width: f32, height: f32) -> Option<(DVec2, DVec2)> {
        let (z, ..) = self.work_plane();
        let p = self.plane_point(x, y, width, height, z).unwrap_or(p);
        self.align_lines()
            .into_iter()
            .filter_map(|(a, b)| {
                let c = a + (b - a) * bim_core::predicates::along_segment(p.truncate(), a, b);
                let s = self.on_screen(c.extend(p.z), width, height)?;
                Some((a, (b - a).try_normalize()?, (s.0 - x).hypot(s.1 - y)))
            })
            .filter(|(_, _, off)| *off <= crate::SNAP_PIXELS)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(a, along, _)| (a, along))
    }

    /// Puts `elements` through `map`: each takes its new place, or (`copy`) a new element is
    /// made there under the next number of its name. When the kernel refuses one, none changes
    /// and the banner says why. The joins follow, and what was moved or made is selected.
    fn transform_elements(&mut self, elements: &[ElementId], map: &Map, copy: bool) -> Vec<ElementId> {
        self.transform_shown(elements, map, copy, elements)
    }

    /// What is cast into `hosts` (put through `map`) goes with them, and its axis turns or
    /// mirrors with them; an item that was among `hosts` itself has been put through already
    /// and only its axis is set.
    fn cast_ins_follow(&mut self, hosts: &[ElementId], map: &Map) {
        let grid = self.modeller.model.grid;
        let held: Vec<ElementId> = hosts.iter().flat_map(|h| self.modeller.model.cast_ins_of(*h)).chain(hosts.iter().copied()).collect();
        let hosts: std::collections::HashSet<ElementId> = hosts.iter().copied().collect();
        let mut seen = std::collections::HashSet::new();
        for id in held {
            if !seen.insert(id) { continue }
            let Some(e) = self.modeller.model.get(id).cloned() else { continue };
            let Some(cast) = e.cast_in.as_ref() else { continue };
            let own = hosts.contains(&id);
            // turned over, an item is tilted with what holds it: its axis stays as defined
            if let Map::Spin { about, axis, angle } = *map {
                if !own { let _ = self.modeller.model.replace(tipped(&e, &grid, about, axis, angle)); }
                continue;
            }
            let now = e.shape_in_project(&grid);
            let Shape::Point(was) = &now else { continue };
            // where its axis points after the map (a map turns and mirrors directions the same
            // wherever it is taken)
            let axis = (map.point(was.at + cast.axis) - map.point(was.at)).normalize_or_zero();
            let Some(mut shape) = (if own { Some(now.clone()) } else { transformed(&now, map) }) else { continue };
            if let Shape::Point(p) = &mut shape {
                // a roll about a horizontal axis is not turned by the plan's turn
                if axis.z.abs() < 0.999 { p.rotation = was.rotation; }
                // a recess keeps opening at the edge it opened at
                if let Some(way) = crate::recesses::inward(was, cast, map) {
                    bim_core::recess::face(p, &bim_core::CastIn { axis, ..cast.clone() }, way);
                }
            }
            let mut item = e.reshaped(&grid, shape);
            if !own { item.tilt = carried(&e, map); }
            if let Some(c) = &mut item.cast_in { c.axis = axis; }
            let _ = self.modeller.model.replace(item);
        }
    }

    /// As `transform_elements`, what is cast into them left where it is.
    fn transform_elements_alone(&mut self, elements: &[ElementId], map: &Map, copy: bool) -> Vec<ElementId> {
        self.transform_shown(elements, map, copy, &[])
    }

    /// Puts `elements` through `map` with what is cast into `hosts` among them, and shows it: once,
    /// however many there are.
    fn transform_shown(&mut self, elements: &[ElementId], map: &Map, copy: bool, hosts: &[ElementId]) -> Vec<ElementId> {
        let before = self.modeller.model.clone();
        let grid = self.modeller.model.grid;
        if let (false, Map::Shift(by)) = (copy,map) {
            let mut changed = Vec::new();
            let mut nodes = Vec::new();
            let mut picked = Vec::new();
            for &id in elements {
                let Some(e) = before.get(id) else { continue };
                if before.movable_node(id).is_some() {
                    nodes.push((id,*by));
                } else if let Some(shape) = transformed(&e.shape_in_project(&grid),map) {
                    let mut moved = e.reshaped(&grid,shape);
                    moved.tilt = carried(e, map);
                    changed.push(moved);
                } else {continue}
                picked.push(id);
            }
            if picked.is_empty() {return picked}
            match self.modeller.model.edit_connected(changed,&nodes) {
                Ok(moved) => {
                    self.modeller.refusal = None;
                    self.modeller.model.group_origins_follow(&picked, |p| map.point(p));
                    self.joins_follow(&moved);
                    self.cast_ins_follow(hosts, map);
                    self.show_modelled();
                    self.select_modelled_all(&picked);
                    return picked;
                }
                Err(reason) => {
                    self.modeller.refusal = Some(reason);
                    if self.modeller.grab.is_some() {self.show_modelled();self.select_modelled_all(&picked);}
                    return Vec::new();
                }
            }
        }
        let mut done = Vec::new();
        // each element copied with its copy: a group copied whole becomes a group of the copies
        let mut pairs = Vec::new();
        // beams, columns and bars turned over by themselves run another way; with anything else
        // among them all are tilted, so what they are joined to stays joined
        let tips = matches!(map, Map::Spin { .. }) && elements.iter().any(|id| before.get(*id).is_some_and(|e| e.tilt.is_some() || !matches!(e.shape, Shape::Linear(_) | Shape::Connection(_))) || !before.cast_ins_of(*id).is_empty());
        // the doors and windows in a wall turned over go with it
        let mut elements = elements.to_vec();
        if tips && !copy {
            let mut there: std::collections::HashSet<ElementId> = elements.iter().copied().collect();
            for id in elements.clone() {
                elements.extend(before.standing_in(id).into_iter().filter(|door| there.insert(*door)));
            }
        }
        // how many there are of each class copied: counted once, not for every copy
        let mut numbers: std::collections::HashMap<&'static str, usize> = Default::default();
        // the runs of the building services and what they end on go together: one after the
        // other, the first would take the next along before that has its own turn
        let mut together = Vec::new();
        for id in elements {
            let Some(e) = self.modeller.model.get(id).cloned() else { continue };
            let served = e.linear_kind().is_some_and(bim_core::LinearKind::is_service) || !e.connectors().is_empty();
            let mut changed = match *map {
                Map::Spin { about, axis, angle } if tips => {
                    if matches!(e.shape, Shape::Connection(_)) { continue }
                    tipped(&e, &grid, about, axis, angle)
                }
                _ => {
                    let Some(mut shape) = transformed(&e.shape_in_project(&grid), map) else { continue };
                    let surface = mapped_surface(&e, &grid, &mut shape, map);
                    let mut changed = e.reshaped(&grid, shape);
                    changed.surface = surface;
                    changed.tilt = carried(&e, map);
                    changed
                }
            };
            if map.flips() {
                changed.cover = e.cover.clone().map(|c| flipped_cover(c, &e.shape_in_project(&grid), &changed.shape_in_project(&grid), map));
                // mirrored, the other side of an opening is its left
                if let Some(form) = &mut changed.void { form.left = !form.left; }
                mirror_profile(&mut changed);
                // what is drawn in a slab is mirrored with it
                if let (Shape::Planar(was), Shape::Planar(now)) = (e.shape_in_project(&grid), changed.shape_in_project(&grid)) {
                    (changed.bar_areas, changed.extras) = (e.bar_areas.clone(), e.extras.clone());
                    bim_core::reinforcement::carried(&mut changed.bar_areas, &mut changed.extras, &was.form, &now.form, |q| map.plan(q));
                }
                turn_extras(&mut changed);
            }
            let result = if copy {
                // the next number of its name: Wall 3 copied is Wall 4 when there are three
                let base = e.name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(e.name.as_str(), |(base, _)| base);
                let number = numbers.entry(changed.class()).or_insert_with(|| before.iter().filter(|o| o.class() == changed.class()).count());
                *number += 1;
                changed.name = self.modeller.model.free_name(base, *number);
                // Region members belong to the source wall. A wall copied alone owns none.
                changed.source = None;
                changed.reinforcement_areas.clear();
                self.modeller.model.add(changed)
            } else if served {
                together.push(changed);
                Ok(e.id)
            } else {
                changed.id = e.id;
                self.modeller.model.replace(changed).map(|()| e.id)
            };
            match result {
                Ok(made) => {
                    pairs.push((id, made));
                    done.push(made);
                }
                Err(refusal) => {
                    self.modeller.model = before;
                    self.modeller.refusal = Some(refusal);
                    return Vec::new();
                }
            }
        }
        if done.is_empty() {
            return done;
        }
        if !together.is_empty() {
            if let Err(refusal) = self.modeller.model.edit_connected(together, &[]) {
                self.modeller.model = before;
                self.modeller.refusal = Some(refusal);
                return Vec::new();
            }
        }
        if copy {
            // the copy of an opening is made for the copy of its door or window, when that came along
            let copy_of: std::collections::HashMap<ElementId, ElementId> = pairs.iter().copied().collect();
            for (_, made) in &pairs {
                let Some(mut e) = self.modeller.model.get(*made).filter(|e| e.void.is_some()).cloned() else { continue };
                let Some(form) = &mut e.void else { continue };
                form.around = form.around.and_then(|f| copy_of.get(&f).copied());
                let _ = self.modeller.model.replace(e);
            }
            // so are the connections between members copied together, and the piles of a zone
            let joints = self.modeller.model.connections_copied(&pairs, map.flips());
            pairs.extend(joints);
            self.modeller.model.zones_copied(&pairs);
            for id in self.modeller.model.groups_copied(&pairs) {
                let origin = self.modeller.model.group(id).and_then(|g| g.origin).map(|o| map.point(o));
                let _ = self.modeller.model.set_group_origin(id, origin);
            }
        } else {
            self.modeller.model.group_origins_follow(&done, |p| map.point(p));
        }
        if map.flips() {
            let turned: Vec<ElementId> = done.iter().copied().filter(|id| self.modeller.model.get(*id).is_some_and(bim_core::Element::ends_swap)).collect();
            self.modeller.model.connectors_turned(&turned);
        }
        self.modeller.refusal = None;
        self.joins_follow(&done);
        if !copy {
            self.cast_ins_follow(hosts, map);
        }
        self.show_modelled();
        self.select_modelled_all(&done);
        done
    }

    /// The members selected whose left and right side differ: those [`Self::flip_members`] flips.
    fn members_to_flip(&self) -> Vec<ElementId> {
        // (a cable tray is the same at its left and its right: turned end for end nothing shows)
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.ends_swap() && !e.linear_kind().is_some_and(bim_core::LinearKind::is_service))).collect()
    }

    /// Flips each selected member about its own axis: what stood out at its left stands out at
    /// its right. It stays where it is, with its reinforcement and its joints.
    fn flip_members(&mut self) {
        let (ids, before) = (self.members_to_flip(), self.modeller.model.clone());
        let grid = before.grid;
        for &id in &ids {
            let Some(e) = before.get(id) else { continue };
            let now = e.shape_in_project(&grid);
            let Shape::Linear(l) = &now else { continue };
            let Some(along) = (l.end - l.start).truncate().try_normalize() else { continue };
            let map = Map::Flip { on: l.start.truncate(), along };
            let Some(shape) = transformed(&now, &map) else { continue };
            let mut flipped = e.reshaped(&grid, shape);
            flipped.tilt = carried(e, &map);
            turn_extras(&mut flipped);
            if let Err(refusal) = self.modeller.model.replace(flipped) {
                self.modeller.model = before;
                self.modeller.refusal = Some(refusal);
                return;
            }
        }
        if ids.is_empty() { return }
        self.modeller.model.connectors_turned(&ids);
        self.modeller.refusal = None;
        self.joins_follow(&ids);
        self.show_modelled();
        self.select_modelled_all(&ids);
    }

    /// Selects the modelled elements `ids` as they are shown.
    fn select_modelled_all(&mut self, ids: &[ElementId]) {
        let Some(scene) = self.model.clone() else { return };
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        self.select_all(ids.iter().filter_map(|id| scene.element_with_key(crate::model::ElementKey { model: entry, source: id.0 })).map(Pickable::Element));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_core::PlanarDef;

    #[test]
    fn what_stands_mirrored_keeps_its_front_and_changes_its_left_and_right() {
        use bim_core::{OpeningKind, PointDef, PointRole};
        let map = Map::Flip { on: DVec2::new(5.0, 1.0), along: DVec2::from_angle(0.7) };
        // each connector of a basin and of an air handling unit comes where the mirror has it
        for role in [PointRole::Sanitary, PointRole::AirHandlingUnit, PointRole::Radiator, PointRole::Outlet] {
            let was = PointDef { at: DVec3::new(2.0, 1.0, 0.0), rotation: 0.4, size: DVec3::new(0.8, 0.5, 0.6), opening: None, mirrored: false, role };
            let Some(Shape::Point(now)) = transformed(&Shape::Point(was.clone()), &map) else { panic!() };
            for (a, b) in was.connectors().iter().zip(now.connectors()) {
                assert!(map.point(a.at).distance(b.at) < 1e-9, "{role:?}: {a:?} {b:?}");
                assert!((map.plan(DVec2::ZERO) + b.out.truncate()).distance(map.plan(a.out.truncate())) < 1e-9 && a.out.z == b.out.z, "{role:?}");
                assert_eq!((a.service, a.role), (b.service, b.role));
            }
            // twice mirrored it is as it was
            let Some(Shape::Point(back)) = transformed(&Shape::Point(now), &map) else { panic!() };
            assert!(back.at.distance(was.at) < 1e-9 && (back.rotation - was.rotation).abs() < 1e-9 && !back.mirrored);
        }
        // a door mirrored across the middle of its wall: hung at the other side, it opens to the
        // same side of the wall
        let door = PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::new(0.9, 0.04, 2.1), opening: Some(OpeningKind::Door), mirrored: false, role: PointRole::Object };
        let Some(Shape::Point(hung)) = transformed(&Shape::Point(door), &Map::Flip { on: DVec2::ZERO, along: DVec2::Y }) else { panic!() };
        assert!(hung.mirrored && hung.rotation.abs() < 1e-9, "{hung:?}");
    }

    #[test]
    fn a_slab_mirrored_keeps_its_way_round() {
        let outline = vec![DVec2::new(0.0, 0.0), DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
        let slab = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let map = Map::Flip { on: DVec2::new(5.0, 0.0), along: DVec2::Y };
        let Some(Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. })) = transformed(&slab, &map) else { panic!() };
        let area: f64 = (0..outline.len()).map(|k| outline[k].perp_dot(outline[(k + 1) % outline.len()])).sum::<f64>() / 2.0;
        assert!((area - 12.0).abs() < 1e-9, "still anticlockwise: {area}");
        assert!(outline.iter().all(|p| p.x >= 6.0 - 1e-9 && p.x <= 10.0 + 1e-9));
        // its right side (x = 4), with a cover of its own, is its left side now (x = 6)
        let mut cover = bim_core::reinforcement::Cover::default();
        cover.set(bim_core::reinforcement::CoverFace::Side(1), 0.05);
        let mirrored = transformed(&slab, &map).unwrap();
        let cover = flipped_cover(cover, &slab, &mirrored, &map);
        let [(k, depth)] = cover.sides[..] else { panic!("{cover:?}") };
        assert!(depth == 0.05 && (outline[k].x - 6.0).abs() < 1e-9 && (outline[(k + 1) % 4].x - 6.0).abs() < 1e-9, "{k}: {outline:?}");
    }

    #[test]
    fn a_sloping_roof_mirrored_still_rises_from_its_own_eave() {
        let outline = vec![DVec2::new(0.0, 0.0), DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
        for edge in 0..4 {
            let slope = Some(bim_core::Slope { edge, angle: 0.5 });
            let roof = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: outline.clone(), holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope }, thickness: 0.2, openings: Vec::new(), build_up: None });
            let map = Map::Flip { on: DVec2::new(5.0, 0.0), along: DVec2::Y };
            let Some(Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: after, slope: Some(slope), .. }, .. })) = transformed(&roof, &map) else { panic!() };
            let eave = [map.plan(outline[edge]), map.plan(outline[(edge + 1) % 4])];
            assert_eq!([after[(slope.edge + 1) % 4], after[slope.edge]], eave, "eave {edge}");
        }
    }
}
