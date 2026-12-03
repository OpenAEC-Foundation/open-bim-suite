//! Move, Copy, Rotate and Mirror: the selected modelled elements follow a few clicks on the work
//! plane, as the modify tools of the reference modeller do. Move and Copy take a start and an end point; Rotate a
//! centre, a point to turn from and a point to turn to; Mirror two points of its axis, and leaves
//! a mirrored copy. The clicks snap as a tool's do, the joins follow, and the whole is one step
//! to take back. Joins themselves are not transformed: they are found again where members meet.

use crate::ext::modeller::*;
use crate::app::App;
use crate::selection::Pickable;
use bim_core::element::{Opening, PlanarForm};
use bim_core::{ElementId, Shape};
use glam::{DVec2, DVec3};

pub use crate::app::kinds::modeller::transform::TransformKind;

pub use crate::app::kinds::modeller::transform::Transform;

/// How points go from where they are to where they come: in plan, heights as they are but for a
/// shift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Map {
    Shift(DVec3),
    /// Turned `angle` radians anticlockwise about `about`.
    Turn { about: DVec2, angle: f64 },
    /// Mirrored in the line through `on` along the unit vector `along`.
    Flip { on: DVec2, along: DVec2 },
}

impl Map {
    /// The map the clicked `points` of a `kind` make; none while they do not say one (the two
    /// points of an axis in one place).
    pub fn of(kind: TransformKind, points: &[DVec3]) -> Option<Map> {
        match (kind, points) {
            (TransformKind::Move | TransformKind::Copy, [from, to]) => Some(Map::Shift(*to - *from)),
            (TransformKind::Rotate, [about, from, to]) => {
                let (a, b) = ((*from - *about).truncate(), (*to - *about).truncate());
                (a.length() > 1e-9 && b.length() > 1e-9).then(|| Map::Turn { about: about.truncate(), angle: b.y.atan2(b.x) - a.y.atan2(a.x) })
            }
            (TransformKind::Mirror, [a, b]) => (b.truncate() - a.truncate()).try_normalize().map(|along| Map::Flip { on: a.truncate(), along }),
            _ => None,
        }
    }

    pub fn plan(&self, p: DVec2) -> DVec2 {
        match *self {
            Map::Shift(d) => p + d.truncate(),
            Map::Turn { about, angle } => about + DVec2::from_angle(angle).rotate(p - about),
            Map::Flip { on, along } => {
                let v = p - on;
                on + along * (2.0 * v.dot(along)) - v
            }
        }
    }

    /// How much higher everything comes.
    fn lift(&self) -> f64 {
        match self {
            Map::Shift(d) => d.z,
            _ => 0.0,
        }
    }

    fn point(&self, p: DVec3) -> DVec3 {
        self.plan(p.truncate()).extend(p.z + self.lift())
    }

    fn flips(&self) -> bool {
        matches!(self, Map::Flip { .. })
    }

    /// A direction in plan (radians from x) after the map.
    fn direction(&self, angle: f64) -> f64 {
        match *self {
            Map::Shift(_) => angle,
            Map::Turn { angle: by, .. } => angle + by,
            Map::Flip { along, .. } => 2.0 * along.y.atan2(along.x) - angle,
        }
    }
}

/// The ends and openings of a wall or a system after `map`. Mirrored, it would stand with its
/// other face outward: its ends change places, so it keeps its sides, and its openings are
/// counted from the other end.
fn run(map: &Map, start: DVec2, end: DVec2, openings: &mut [Opening]) -> (DVec2, DVec2) {
    let (a, b) = (map.plan(start), map.plan(end));
    if !map.flips() {
        return (a, b);
    }
    let length = start.distance(end);
    for o in openings.iter_mut() {
        o.along = length - o.along - o.width;
    }
    (b, a)
}

/// `shape` (project coordinates) after `map`; none for a join, which is not moved but found again.
pub fn transformed(shape: &Shape, map: &Map) -> Option<Shape> {
    let mut shape = shape.clone();
    match &mut shape {
        Shape::Point(p) => {
            p.at = map.point(p.at);
            p.rotation = map.direction(p.rotation);
        }
        Shape::Linear(l) => {
            (l.start, l.end) = (map.point(l.start), map.point(l.end));
            if map.flips() {
                l.roll = -l.roll;
            }
        }
        Shape::Planar(p) => match &mut p.form {
            PlanarForm::Wall { start, end, base, .. } => {
                (*start, *end) = run(map, *start, *end, &mut p.openings);
                *base += map.lift();
            }
            PlanarForm::Slab { outline, holes, top, bulges, .. } => {
                // mirrored, the outline runs the other way round: each edge keeps its bow, which
                // is then the bulge of the edge that takes its place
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
                *base += map.lift();
            }
        },
        // a lying system keeps its line as it is turned and mirrored: its width and its
        // openings are measured to its left, so mirrored it is laid from its far side
        Shape::System(s) if s.lies() => {
            let (a, b) = (map.plan(s.start), map.plan(s.end));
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

#[easy_ext::ext(TransformExt)]
pub impl App {
    /// Starts a move, copy, turn or mirror of the selected modelled elements, or stops the one
    /// under way when it is chosen again. Nothing selected: nothing to do.
    fn begin_transform(&mut self, kind: TransformKind) {
        if self.modeller.transform.as_ref().is_some_and(|t| t.kind == kind) {
            self.modeller.transform = None;
            return;
        }
        let grid = self.modeller.model.grid;
        let elements: Vec<ElementId> = self
            .selected_modelled()
            .into_iter()
            .filter(|id| self.modeller.model.get(*id).is_some_and(|e| !matches!(e.shape_in_project(&grid), Shape::Connection(_))))
            .collect();
        // nothing of the model selected: the line or shape picked on the floor plan shown
        let drawn = if elements.is_empty() { self.drawn_picked() } else { None };
        // the picked grid lines go along: moved, copied, turned or mirrored
        let grids = if drawn.is_none() && kind != TransformKind::Align { self.picked_modelled_grids() } else { Vec::new() };
        // nothing selected: Align takes the element its second click is on, the others the one
        // their first click is on (which is their base point too)
        if self.modeller.tool.is_some() {
            self.set_model_tool(None);
        }
        self.modeller.edit = None;
        self.modeller.refusal = None;
        self.modeller.turn_typed.clear();
        self.modeller.length_typed.clear();
        let copy_faces = if kind == TransformKind::Copy {
            self.modeller.cursor = None;
            self.copy_source_faces(&elements, grids.first().copied(), drawn.as_ref())
        } else {
            Vec::new()
        };
        self.modeller.transform = Some(Transform { kind, elements, grids, line: None, points: Vec::new(), drawn, copy_faces });
        // a fresh 3D cursor is the base point of a move; copying takes an explicit base point
        self.transform_from_cursor3d();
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

    /// Esc: the points clicked go, else the transform itself. False when none was under way.
    fn escape_transform(&mut self) -> bool {
        self.modeller.length_typed.clear();
        match self.modeller.transform.as_mut() {
            Some(t) if !t.points.is_empty() => t.points.clear(),
            Some(_) => self.modeller.transform = None,
            None => return false,
        }
        self.modeller.refusal = None;
        true
    }

    /// A click while a transform is under way: its next point, snapped as a tool's; with the
    /// last one the elements go where the points say.
    fn transform_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let (z, ..) = self.work_plane();
        let Some(p) = self.plane_point(x, y, width, height, z) else { return };
        let p = self.snapped(p, x, y, width, height);
        if self.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::Align) {
            return self.align_click(p, x, y, width, height);
        }
        let Some(t) = self.modeller.transform.as_ref() else { return };
        // nothing selected: the first click picks the element it is on, and is the base point
        if t.points.is_empty() && t.elements.is_empty() && t.grids.is_empty() && t.drawn.is_none() {
            let Some(anchor) = self.anchor_at(p.truncate().to_array()) else { return };
            let source = vec![ElementId(anchor.element)];
            let copy_faces = if t.kind == TransformKind::Copy { self.copy_source_faces(&source, None, None) } else { Vec::new() };
            if let Some(t) = self.modeller.transform.as_mut() {
                t.elements = source;
                t.copy_faces = copy_faces;
            }
        }
        let Some(t) = self.modeller.transform.as_mut() else { return };
        if t.kind == TransformKind::Copy { self.modeller.cursor = Some(p); }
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
        match Map::of(done.kind, &done.points) {
            // a floor plan's drawing has the model's x and y: its lines go through the same map
            Some(map) if done.drawn.is_some() => {
                let Some((view, run)) = done.drawn else { return };
                let moved = self.document.map_view_lines(&view, run, done.kind.copies(), &|q| map.plan(DVec2::new(q[0], q[1])).to_array());
                self.mark_pick = moved.map(|run| crate::app::drawings::marks::MarkPick::Line(run.start));
            }
            Some(map) => {
                self.transform_picked(&done, &map);
                // Copy goes on from the same base point: more copies of what was copied, the
                // newest of them selected, until the right button or Esc ends it
                if done.kind == TransformKind::Copy && !done.elements.is_empty() && done.grids.is_empty() && self.modeller.refusal.is_none() {
                    let base = done.points[0];
                    self.modeller.cursor = Some(base);
                    self.modeller.transform = Some(Transform { points: vec![base], ..done });
                }
            }
            // points that say nothing: clicked again
            None => self.modeller.transform = Some(Transform { points: Vec::new(), ..done }),
        }
    }

    /// Enter with a distance typed in a move or copy (the way the cursor points, or the angle
    /// typed), or an angle typed in a rotation: it is done as the clicks would have done it.
    fn transform_typed(&mut self) -> bool {
        let Some(t) = self.modeller.transform.clone() else { return false };
        let points = if t.kind == TransformKind::Rotate {
            let Some(degrees) = crate::typed_length::evaluate(&self.modeller.length_typed) else { return true };
            let about = t.points[0];
            let turned = DVec2::from_angle(degrees.to_radians());
            vec![about, about + DVec3::X, about + turned.extend(0.0)]
        } else {
            let Some(end) = self.typed_end() else { return true };
            vec![t.points[0], end]
        };
        self.modeller.length_typed.clear();
        self.modeller.transform = None;
        self.finish_transform(Transform { points, ..t });
        true
    }

    /// `map` for grid lines moved or copied alone: a shift keeps only what is square to the lines
    /// when they all run the same way (see [`crate::grids::across_shift`]); any other map as it is.
    fn grids_slide(&self, done: &Transform, map: &Map) -> Map {
        let alone = done.elements.is_empty() && done.drawn.is_none();
        match map {
            Map::Shift(by) if alone && !done.grids.is_empty() => {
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
        let map = &self.grids_slide(done, map);
        if !done.elements.is_empty() {
            self.transform_elements(&done.elements, map, done.kind.copies());
        }
        self.map_grids(&done.grids, map, done.kind.copies());
    }

    /// A click of Align: first the line to align to (the grid line, wall line or edge under the
    /// cursor; a click on none is not taken), then the point that comes onto it. The selected
    /// elements move square to the line; with none selected, the element the point lies on does.
    fn align_click(&mut self, p: DVec3, x: f32, y: f32, width: f32, height: f32) {
        let Some(t) = self.modeller.transform.as_ref() else { return };
        let Some((on, along)) = t.line else {
            let line = self.line_under(p, x, y, width, height);
            if let Some(t) = self.modeller.transform.as_mut().filter(|_| line.is_some()) {
                t.line = line;
                t.points.push(p);
            }
            return;
        };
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
                let d = b - a;
                let c = a + d * ((p.truncate() - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                let s = self.on_screen(c.extend(p.z), width, height)?;
                Some((a, d.try_normalize()?, (s.0 - x).hypot(s.1 - y)))
            })
            .filter(|(_, _, off)| *off <= crate::SNAP_PIXELS)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(a, along, _)| (a, along))
    }

    /// Puts `elements` through `map`: each takes its new place, or (`copy`) a new element is
    /// made there under the next number of its name. When the kernel refuses one, none changes
    /// and the banner says why. The joins follow, and what was moved or made is selected.
    fn transform_elements(&mut self, elements: &[ElementId], map: &Map, copy: bool) -> Vec<ElementId> {
        let before = self.modeller.model.clone();
        let grid = self.modeller.model.grid;
        let mut done = Vec::new();
        for &id in elements {
            let Some(e) = self.modeller.model.get(id).cloned() else { continue };
            let Some(shape) = transformed(&e.shape_in_project(&grid), map) else { continue };
            let mut changed = e.reshaped(&grid, shape);
            let result = if copy {
                // the next number of its name: Wall 3 copied is Wall 4 when there are three
                let base = e.name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(e.name.as_str(), |(base, _)| base);
                let number = self.modeller.model.iter().filter(|o| o.class() == changed.class()).count() + 1;
                changed.name = format!("{base} {number}");
                // Region members belong to the source wall. A wall copied alone owns none.
                changed.reinforcement_areas.clear();
                self.modeller.model.add(changed)
            } else {
                changed.id = e.id;
                self.modeller.model.replace(changed).map(|()| e.id)
            };
            match result {
                Ok(id) => done.push(id),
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
        self.modeller.refusal = None;
        self.joins_follow(&done);
        self.show_modelled();
        self.select_modelled_all(&done);
        done
    }

    /// Selects the modelled elements `ids` as they are shown.
    fn select_modelled_all(&mut self, ids: &[ElementId]) {
        let Some(scene) = self.model.clone() else { return };
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        let mut first = true;
        for id in ids {
            if let Some(shown) = scene.element_with_key(crate::model::ElementKey { model: entry, source: id.0 }) {
                self.click(Some(Pickable::Element(shown)), !first);
                first = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_core::PlanarDef;

    #[test]
    fn a_slab_mirrored_keeps_its_way_round() {
        let outline = vec![DVec2::new(0.0, 0.0), DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
        let slab = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let map = Map::Flip { on: DVec2::new(5.0, 0.0), along: DVec2::Y };
        let Some(Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. })) = transformed(&slab, &map) else { panic!() };
        let area: f64 = (0..outline.len()).map(|k| outline[k].perp_dot(outline[(k + 1) % outline.len()])).sum::<f64>() / 2.0;
        assert!((area - 12.0).abs() < 1e-9, "still anticlockwise: {area}");
        assert!(outline.iter().all(|p| p.x >= 6.0 - 1e-9 && p.x <= 10.0 + 1e-9));
    }
}
