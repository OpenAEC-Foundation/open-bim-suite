//! Edit mode, as in Blender's and in Open BIM Studio's: Tab on a selected modelled element shows
//! the points of its definition (a member's ends, a wall's or a curtain wall's axis ends, a slab's
//! corners, an object's place).
//!
//! - Drag a point to move it, and the other picked points with it; a click picks a point, Ctrl adds.
//! - G grabs the picked points: they follow the cursor until a click puts them down. X, Y or Z holds
//!   the move to that axis.
//! - A picks every point. A slab has no points here: Tab opens the sketch of its outline
//!   (`modeller::sketch`).
//! - Tab leaves; Esc drops a move under way, else leaves.
//!
//! A move snaps to the points of the other modelled elements and is rounded to 10 mm. It is
//! evaluated by the kernel when it is put down; a refusal leaves the element as it was and shows
//! why.
//!
//! Without Tab, a selected wall or curtain wall shows grips: its ends and its middle (see
//! [`crate::app::grips`]). A drag of a grip is a move of edit mode that ends when the button comes
//! up, and the walls joined to it follow.

use crate::app::{App, Message};
use crate::selection::Pickable;
use bim_core::element::PlanarForm;
use bim_core::{BaseKind, Element, ElementId, PlanarDef, Shape};
use glam::{DVec3, Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path};
use iced::{keyboard, mouse, Color, Point, Rectangle, Size};

/// An axis a move is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// A move under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Grab {
    /// The element's points when the move began (scene coordinates).
    pub from: Vec<DVec3>,
    /// Where the point the cursor holds was when the move began: one of `from`, or a grip's middle.
    pub origin: DVec3,
    /// How far the picked points have moved.
    pub delta: DVec3,
    pub axis: Option<Axis>,
    /// Begun with G: it follows the cursor and a click puts it down (a drag ends when the button
    /// comes up).
    pub by_key: bool,
    /// The distance typed for the move (see `modeller::typed_move`); empty: the cursor says.
    pub typed: String,
}

/// Edit mode on a modelled element.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub element: ElementId,
    pub(in crate::app) mesh: Option<Box<super::mesh_edit::Mesh>>,
    /// The picked points (indices into [`edit_points`]).
    pub picked: Vec<usize>,
    pub grab: Option<Grab>,
    /// A drag of a grip, not edit mode: it ends when the move is put down or dropped.
    pub grips: bool,
}

/// What the edit overlay reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditEvent {
    /// The button went down on point `index` (`add`: with Ctrl).
    Press { index: usize, add: bool },
    /// The cursor moved while a point is dragged, to (x, y) in a viewport of width × height.
    Drag { x: f32, y: f32, width: f32, height: f32 },
    /// The button came up after dragging.
    Release,
}

/// A press on point `index` (for renders and tests outside the app module).
#[cfg(test)]
pub fn press(index: usize) -> EditEvent {
    EditEvent::Press { index, add: false }
}

/// The button coming up after a press (for renders and tests outside the app module).
#[cfg(test)]
pub fn release() -> EditEvent {
    EditEvent::Release
}

impl From<EditEvent> for Message {
    fn from(e: EditEvent) -> Self {
        Message::Edit(e)
    }
}

/// The points of a definition that edit mode moves (in its coordinates), and whether they close
/// a loop (a slab's outline).
pub fn edit_points(shape: &Shape) -> (Vec<DVec3>, bool) {
    match shape {
        Shape::Point(p) => (vec![p.at], false),
        Shape::Linear(l) => (vec![l.start, l.end], false),
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => (vec![start.extend(*base), end.extend(*base)], false),
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => (outline.iter().map(|p| p.extend(*top)).collect(), true),
        // a stair's line, or its outline and then its foot and its head
        Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, shape, .. }, .. }) => (shape.clone().points_mut().map(|p| p.extend(*base)).collect(), false),
        Shape::System(s) => (vec![s.start.extend(s.base), s.end.extend(s.base)], false),
        Shape::Connection(_) => (Vec::new(), false),
    }
}

/// `shape` with its edit points moved to `points` (as many as [`edit_points`] gives, or fewer
/// for a slab whose corners were removed). Planar elements and systems keep one height: their first
/// point's.
pub fn with_points(shape: &Shape, points: &[DVec3]) -> Shape {
    let mut shape = shape.clone();
    let flat = |p: &DVec3| p.truncate();
    match &mut shape {
        Shape::Point(p) => p.at = points[0],
        Shape::Linear(l) => {
            l.start = points[0];
            l.end = points[1];
        }
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, openings, .. }) => {
            // its doors and windows stay where they stand: counted from the start, they are as
            // much nearer to it as the start came along the wall
            if let Some(along) = (*end - *start).try_normalize() {
                let came = (flat(&points[0]) - *start).dot(along);
                for o in openings.iter_mut() {
                    o.along -= came;
                }
            }
            *start = flat(&points[0]);
            *end = flat(&points[1]);
            *base = points[0].z;
        }
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, bulges, .. }, .. }) => {
            // other corners than before: the bows of the edges between them are no longer theirs
            if points.len() != outline.len() {
                bulges.clear();
            }
            *outline = points.iter().map(flat).collect();
            *top = points[0].z;
        }
        Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, shape, .. }, .. }) => {
            for (p, to) in shape.points_mut().zip(points) {
                *p = flat(to);
            }
            *base = points[0].z;
        }
        Shape::System(s) => {
            // its openings stay where they stand, as a wall's do
            if let Some(along) = (s.end - s.start).try_normalize().filter(|_| !s.lies()) {
                let came = (flat(&points[0]) - s.start).dot(along);
                for o in s.openings.iter_mut() {
                    o.along -= came;
                }
            }
            s.start = flat(&points[0]);
            s.end = flat(&points[1]);
            s.base = points[0].z;
        }
        Shape::Connection(_) => {}
    }
    shape
}

/// Clicks within this of a point (logical pixels) take it.
const HANDLE_PIXELS: f32 = 9.0;
/// Moves off every snap are rounded to this (metres).
const ROUND: f64 = 0.01;

impl App {
    /// The modelled element that edit mode would open: the one selected, alone, with points.
    fn editable(&self) -> Option<ElementId> {
        let [id] = self.selected_modelled()[..] else { return None };
        let e = self.modeller.model.get(id)?;
        (!edit_points(&e.shape).0.is_empty()).then_some(id)
    }

    /// Whether Tab means edit mode now: in it, or with one modelled element selected.
    pub(crate) fn wants_tab(&self) -> bool {
        self.annotates && (self.modeller.grid_edit.is_some() || self.can_edit_grid_ends() || self.modeller.rebar_edit.is_some() || self.selected_rebar_key().is_some() || self.modeller.edit.is_some() || self.modeller.sketch.is_some() || self.editable().is_some() || self.can_edit_mesh())
    }

    /// Keep point editing available separately for moving an axis in plan.
    pub(in crate::app) fn toggle_profile(&mut self) {
        if self.mesh_box_ready() {
            return self.edit_key('g');
        }
        if self.modeller.edit.is_none() && self.modeller.sketch.is_none() && self.modeller.grid_edit.is_none()
            && self.modeller.rebar_edit.is_none() && self.selected_rebar_key().is_none() && !self.can_edit_grid_ends()
        {
            if let Some(id) = self.editable() {
                if self.modeller.model.get(id).is_some_and(|e| matches!(e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }))) {
                    return self.open_sketch(id);
                }
            }
        }
        self.toggle_edit();
    }

    /// Toggle the selected element's point or contour editor.
    pub(in crate::app) fn toggle_edit(&mut self) {
        if self.modeller.edit.as_ref().is_some_and(|e| e.mesh.is_some()) {
            return self.finish_mesh();
        }
        if self.modeller.grid_edit.is_some() {
            if !self.finish_grid_move() { return; }
            self.modeller.grid_edit = None;
            self.modeller.grid_drag = None;
            return;
        }
        if self.can_edit_grid_ends() {
            let indices = self.picked_modelled_grids();
            if indices.iter().all(|&i| self.modeller.model.grid_locked(i)) {
                self.modeller.refusal = Some(bim_core::Refusal::Locked);
                return;
            }
            self.modeller.grid_edit = Some(super::grids::GridEdit { before: indices.into_iter().map(|i| (i, self.modeller.model.grids()[i].clone())).collect(), ..Default::default() });
            return;
        }
        if self.modeller.rebar_edit.is_some() { return self.rebar_action(crate::app::reinforcement::Action::Finish); }
        if let Some((wall,name)) = self.selected_rebar_key() { return self.rebar_action(crate::app::reinforcement::Action::Edit(wall,name)); }
        // the sketch of a floor: Tab finishes it, and Tab on a floor opens it
        if self.modeller.sketch.is_some() {
            return self.finish_sketch();
        }
        if let Some(floor) = self.editable().filter(|id| self.modeller.edit.is_none() && self.sketchable(*id)) {
            return self.open_sketch(floor);
        }
        if self.modeller.edit.is_some() {
            self.modeller.edit = None;
            return;
        }
        if let Some(element) = self.editable() {
            self.modeller.tool = None;
            self.modeller.points.clear();
            self.modeller.refusal = None;
            self.measure.tool = None;
            self.modeller.edit = Some(Edit { element, mesh: None, picked: Vec::new(), grab: None, grips: false });
        } else {
            self.open_mesh();
        }
    }

    /// The edited element and its definition in scene coordinates.
    pub(in crate::app) fn edited(&self) -> Option<(&Element, Shape)> {
        let e = self.modeller.model.get(self.modeller.edit.as_ref()?.element)?;
        Some((e, e.shape_in_project(&self.modeller.model.grid)))
    }

    /// The edited element's points as shown: moved where a move under way has them.
    pub(in crate::app) fn edit_points_now(&self) -> Option<(Vec<DVec3>, bool)> {
        let edit = self.modeller.edit.as_ref()?;
        if let Some(mesh) = &edit.mesh {
            let mut points = mesh.points.clone();
            if let Some(g) = &edit.grab {
                for &i in &edit.picked { points[i] = g.from[i] + g.delta; }
            }
            return Some((points, false));
        }
        let (e, shape) = self.edited()?;
        let (mut points, closed) = edit_points(&shape);
        if let Some(g) = &edit.grab {
            // up or down, a planar element or a system goes as a whole: it has one height
            let whole = g.axis == Some(Axis::Z) && matches!(e.base(), BaseKind::Planar | BaseKind::System);
            for (i, p) in points.iter_mut().enumerate() {
                if whole || edit.picked.contains(&i) {
                    *p = g.from[i] + g.delta;
                }
            }
        }
        Some((points, closed))
    }

    /// Something the edit overlay reports.
    pub(in crate::app) fn edit_event(&mut self, event: EditEvent) {
        // the sketch of a floor; a floor with grips, or one of them dragged
        if self.rebar_event(event) { return; }
        if self.sketch_event(event) || (self.modeller.edit.is_none() && self.slab_event(event)) {
            return;
        }
        if self.modeller.edit.is_none() {
            // a press on a grip of the selected element begins a drag of it
            if let EditEvent::Press { index, .. } = event {
                self.grip_press(index);
            }
            return;
        }
        let Some(edit) = self.modeller.edit.as_mut() else { return };
        match event {
            EditEvent::Press { index, add } => {
                if add {
                    if let Some(k) = edit.picked.iter().position(|&i| i == index) {
                        edit.picked.remove(k);
                        return;
                    }
                    edit.picked.push(index);
                } else if !edit.picked.contains(&index) {
                    edit.picked = vec![index];
                }
                self.begin_grab(index, false);
            }
            EditEvent::Drag { x, y, width, height } => self.grab_to(x, y, width, height),
            EditEvent::Release => {
                if edit.grab.as_ref().is_some_and(|g| !g.by_key) {
                    self.put_down();
                }
            }
        }
    }

    /// Begins a move held at point `anchor` (a grip's middle past the element's points).
    pub(in crate::app) fn begin_grab(&mut self, anchor: usize, by_key: bool) {
        let Some((points, _)) = self.edit_points_now() else { return };
        let origin = points.get(anchor).copied().unwrap_or_else(|| points.iter().sum::<DVec3>() / points.len().max(1) as f64);
        if let Some(edit) = self.modeller.edit.as_mut() {
            if let Some(mesh) = &mut edit.mesh {
                mesh.anchor_pending = by_key;
                if by_key { mesh.boxed = false; }
            }
            edit.grab = Some(Grab { from: points, origin, delta: DVec3::ZERO, axis: None, by_key, typed: String::new() });
        }
        self.modeller.refusal = None;
    }

    pub(in crate::app) fn mesh_press(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) {
        if self.edit_follows_cursor() { return self.put_down(); }
        if !self.mesh_pick(x, y, width, height, add) || add { return; }
        let Some(edit) = &self.modeller.edit else { return };
        let Some(&first) = edit.picked.first() else { return };
        self.begin_grab(first, false);
        self.mesh_anchor(x, y, width, height);
    }

    /// Keep the grabbed point's offset from the mouse, including for a keyboard move.
    fn mesh_anchor(&mut self, x: f32, y: f32, width: f32, height: f32) {
        if let Some(mesh) = self.modeller.edit.as_mut().and_then(|e| e.mesh.as_mut()) { mesh.anchor_pending = false; }
        let vp = self.camera.view_proj(width / height) * self.model_matrix();
        let inv = vp.inverse();
        if let Some(g) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            let z = vp.project_point3(g.origin.as_vec3()).z;
            g.origin = inv.project_point3(Vec3::new(2.0*x/width-1.0, 1.0-2.0*y/height, z)).as_dvec3();
        }
    }

    /// A key in edit mode: G grabs the picked points, X, Y and Z hold the move to an axis, A picks
    /// every point.
    pub(in crate::app) fn edit_key(&mut self, key: char) {
        // elements grabbed with G take the axis keys and the digits
        if self.grid_edit_key(key) || self.grab_key(key) {
            return;
        }
        if self.modeller.sketch.is_some() {
            return self.sketch_key(key);
        }
        if let Some(edit) = self.modeller.edit.as_mut().filter(|e| e.grab.is_none()) {
            if let Some(mesh) = edit.mesh.as_mut() {
                use super::mesh_edit::Mode;
                let mode = match key {
                    '1' => Mode::Vertex, '2' => Mode::Edge, '3' => Mode::Face, _ => mesh.mode,
                };
                if mode != mesh.mode {
                    edit.picked.clear();
                    mesh.mode = mode;
                    mesh.boxed = false;
                }
            }
        }
        // a digit, a point, a comma or a minus: the distance of the move under way
        if crate::app::modeller::typed_move::DIGITS.contains(key) {
            return self.edit_type(key);
        }
        if self.height_drag().is_some() { return; }
        let Some(edit) = self.modeller.edit.as_mut() else { return };
        match key.to_ascii_lowercase() {
            'g' if edit.grab.is_none() && !edit.picked.is_empty() => {
                let anchor = edit.picked[0];
                self.begin_grab(anchor, true);
            }
            'x' | 'y' | 'z' => {
                if let Some(g) = edit.grab.as_mut() {
                    let axis = match key.to_ascii_lowercase() {
                        'x' => Axis::X,
                        'y' => Axis::Y,
                        _ => Axis::Z,
                    };
                    g.axis = if g.axis == Some(axis) { None } else { Some(axis) };
                }
                // a distance typed runs along the axis now held
                if self.typed_distance().is_some() {
                    self.edit_type_again();
                }
            }
            'a' => {
                if let Some(n) = self.edit_points_now().map(|(points, _)| points.len()) {
                    if let Some(edit) = self.modeller.edit.as_mut() {
                        if let Some(mesh) = &mut edit.mesh { mesh.boxed = false; }
                        edit.picked = if edit.picked.len() == n { Vec::new() } else { (0..n).collect() };
                    }
                }
            }
            _ => {}
        }
    }

    /// The cursor rests at (x, y) while G's move follows it.
    pub(in crate::app) fn edit_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let follows = self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).is_some_and(|g| g.by_key);
        if follows {
            if self.modeller.edit.as_ref().and_then(|e| e.mesh.as_ref()).is_some_and(|mesh| mesh.anchor_pending) {
                self.mesh_anchor(x, y, width, height);
                return true;
            }
            self.grab_to(x, y, width, height);
        }
        follows
    }

    /// Whether the viewport must report where the cursor rests (G's move follows it).
    pub(crate) fn edit_follows_cursor(&self) -> bool {
        self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).is_some_and(|g| g.by_key)
    }

    /// A click in the viewport in edit mode (not on a point): puts G's move down, else drops the
    /// picked points. Always taken.
    pub(in crate::app) fn edit_click(&mut self) {
        let Some(edit) = self.modeller.edit.as_mut() else { return };
        if edit.grab.is_some() {
            self.put_down();
        } else {
            edit.picked.clear();
        }
    }

    /// Esc in edit mode: drops a move under way, else leaves. False when not in edit mode.
    pub(in crate::app) fn edit_escape(&mut self) -> bool {
        let Some(edit) = self.modeller.edit.as_mut() else { return false };
        if edit.grab.take().is_none() || edit.grips {
            self.modeller.edit = None;
        }
        true
    }

    /// Moves the held point to under the cursor at (x, y): on the horizontal plane through it, or
    /// along the vertical with Z; onto a point of another element near the cursor, else rounded,
    /// and held to the axis chosen.
    fn grab_to(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let Some(edit) = self.modeller.edit.as_ref() else { return };
        let Some(g) = edit.grab.as_ref() else { return };
        // a distance typed says how far: the cursor does not
        if !g.typed.is_empty() {
            return;
        }
        let anchor = g.origin;
        let mm = self.model_matrix();
        let inv = (self.camera.view_proj(width / height) * mm).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let dir = inv.project_point3(Vec3::new(nx, ny, 0.5)).as_dvec3() - a;
        let target = if edit.mesh.is_some() {
            // Drag in the screen plane, or on an explicit axis. No scene-wide snap search.
            let axis = match g.axis { Some(Axis::X) => Some(DVec3::X), Some(Axis::Y) => Some(DVec3::Y), Some(Axis::Z) => Some(DVec3::Z), None => None };
            if let Some(axis) = axis {
                let b = dir.dot(axis);
                let c = dir.length_squared();
                let r = a - anchor;
                if c - b*b < 1e-14 { return; }
                anchor + axis * ((c * axis.dot(r) - b * dir.dot(r)) / (c - b*b))
            } else {
                let z = (self.camera.view_proj(width / height) * mm).project_point3(anchor.as_vec3()).z;
                inv.project_point3(Vec3::new(nx,ny,z)).as_dvec3()
            }
        } else if g.axis == Some(Axis::Z) {
            // the point of the vertical through the anchor nearest the cursor's ray
            let w = DVec3::Z;
            let (b, c) = (dir.dot(w), dir.dot(dir));
            let r = a - anchor;
            let denom = c - b * b;
            if denom.abs() < 1e-12 {
                return;
            }
            let t = (c * w.dot(r) - b * dir.dot(r)) / denom;
            anchor + w * ((t / ROUND).round() * ROUND)
        } else {
            // over the floor in a view from above; along the view in an elevation or a section,
            // where the point keeps its height
            let Some(p) = self.drag_plane_point(x, y, width, height, anchor) else { return };
            let near = self
                .snap_points_except(edit.element)
                .into_iter()
                .filter_map(|q| self.on_screen(q, width, height).map(|s| (q, (s.0 - x).hypot(s.1 - y))))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let mut p = match near {
                Some((q, _)) => DVec3::new(q.x, q.y, anchor.z),
                None => DVec3::new((p.x / ROUND).round() * ROUND, (p.y / ROUND).round() * ROUND, anchor.z),
            };
            match g.axis {
                Some(Axis::X) => p.y = anchor.y,
                Some(Axis::Y) => p.x = anchor.x,
                _ => {}
            }
            p
        };
        if let Some(g) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            g.delta = target - anchor;
        }
    }

    /// Puts a move down: the element takes the moved points, if the kernel can make it.
    pub(in crate::app) fn put_down(&mut self) {
        // a drag of a wall's top grip changes its height
        if self.put_height_down() {
            return;
        }
        let Some((points, _)) = self.edit_points_now() else { return };
        let moved = self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).is_some_and(|g| g.delta != DVec3::ZERO);
        if self.modeller.edit.as_ref().is_some_and(|e| e.grips) {
            return self.put_grip_down(points, moved);
        }
        if let Some(edit) = self.modeller.edit.as_mut() {
            edit.grab = None;
            if let Some(mesh) = &mut edit.mesh {
                if moved { mesh.boxed = false; }
                mesh.points = points;
                self.modeller.refusal = None;
                return;
            }
        }
        if moved {
            if let Some((_, shape)) = self.edited() {
                self.change_edited(with_points(&shape, &points));
            }
        }
    }

    /// Gives the edited element `shape` (scene coordinates), if the kernel can make it; else keeps
    /// it and shows why. Whether it changed.
    pub(in crate::app) fn change_edited(&mut self, shape: Shape) -> bool {
        let Some(old) = self.edited().map(|(e, _)| e.clone()) else { return false };
        let (id, grid) = (old.id, self.modeller.model.grid);
        let element = old.reshaped(&grid, shape);
        match self.modeller.model.replace(element) {
            Ok(()) => {
                self.joins_follow(&[id]);
                self.show_modelled();
                self.select_modelled(id);
                true
            }
            Err(refusal) => {
                self.modeller.refusal = Some(refusal);
                false
            }
        }
    }

    /// The edit overlay: the edited element's points and the lines between them.
    pub(in crate::app) fn edit_overlay(&self, ink: Color, fill: Color) -> Option<EditOverlay> {
        if let Some(overlay) = self.rebar_area_overlay(ink,fill) { return Some(overlay); }
        if let Some(overlay) = self.sketch_overlay(ink, fill) {
            return Some(overlay);
        }
        if let Some(overlay) = self.height_drag_overlay(ink, fill) {
            return Some(overlay);
        }
        let edit = self.modeller.edit.as_ref()?;
        let (mut points, closed) = self.edit_points_now()?;
        if edit.grips {
            // a grip drag shows the grips where the move has them
            let centre = points.iter().sum::<DVec3>() / points.len().max(1) as f64;
            points.push(edit.grab.as_ref().filter(|_| edit.picked.len() == 2).map_or(centre, |g| g.origin + g.delta));
        }
        let mut picked = vec![false; points.len()];
        for &i in &edit.picked { if let Some(mark) = picked.get_mut(i) { *mark = true; } }
        let mesh = edit.mesh.as_ref().map(|m| (m.edges.clone(), m.mode, edit.grab.is_some()));
        let selected_sketch_line = edit.mesh.as_ref().map(|_| Vec::new());
        Some(EditOverlay {
            wall_edges: None,
            selected_sketch_line,
            points: points.iter().map(|p| p.as_vec3()).collect(),
            closed,
            mesh,
            lines: None,
            picked,
            view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
            ink,
            fill,
        })
    }

    /// Where the handles the viewport shows are (viewport pixels; `None` for one behind the
    /// camera): edit mode's points, a sketch's, or the grips of the selected element. `None` when
    /// it shows none. For the remote control.
    pub(crate) fn handles_shown(&self) -> Option<Vec<Option<(f32, f32)>>> {
        if self.modeller.grid_edit.is_some() {
            return Some(self.grid_end_handles(self.viewport_size).into_iter().map(|(_,_,p)| Some((p.x,p.y))).collect());
        }
        let overlay = self.edit_overlay(Color::BLACK, Color::BLACK).or_else(|| self.grip_overlay(Color::BLACK, Color::BLACK))?;
        let size = Size::new(self.viewport_size.0, self.viewport_size.1);
        Some(overlay.points.iter().map(|p| project(&overlay.view_proj, size, *p).map(|s| (s.x, s.y))).collect())
    }

    /// The handle at viewport point `from` pressed, dragged to `to` and let go, as the mouse
    /// does; which handle it was, or `None` when none lies within reach of `from`.
    pub(crate) fn drag_handle(&mut self, from: (f32, f32), to: (f32, f32)) -> Option<usize> {
        if self.modeller.grid_edit.is_some() {
            let (w,h) = self.viewport_size;
            let index = self.grid_end_handles((w,h)).iter().position(|(_,_,p)| p.distance(Point::new(from.0,from.1)) <= 9.)?;
            self.drag_grids(from,to,w,h,true).then_some(())?;
            self.keep_model_history();
            return Some(index);
        }
        let overlay = self.edit_overlay(Color::BLACK, Color::BLACK).or_else(|| self.grip_overlay(Color::BLACK, Color::BLACK))?;
        let (width, height) = self.viewport_size;
        let index = overlay.handle_at(Size::new(width, height), Point::new(from.0, from.1))?;
        self.edit_event(EditEvent::Press { index, add: false });
        self.edit_event(EditEvent::Drag { x: to.0, y: to.1, width, height });
        self.edit_event(EditEvent::Release);
        // as after every message: the step is kept to take back
        self.keep_model_history();
        Some(index)
    }

    /// Selects modelled element `id` alone.
    pub(crate) fn select_modelled(&mut self, id: ElementId) {
        if let Some(shown) = self.shown_modelled(id) {
            self.click(Some(Pickable::Element(shown)), false);
        }
    }

    /// The element of the scene that modelled element `id` shows as.
    pub(crate) fn shown_modelled(&self, id: ElementId) -> Option<u64> {
        let scene = self.model.as_ref()?;
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        scene.element_with_key(crate::model::ElementKey { model: entry, source: id.0 })
    }
}

/// The points of the edited element over the viewport, to pick and drag.
pub struct EditOverlay {
    pub(in crate::app) mesh: Option<(std::sync::Arc<Vec<[usize; 2]>>, super::mesh_edit::Mode, bool)>,
    /// The points (a grip's middle last).
    pub points: Vec<Vec3>,
    pub closed: bool,
    /// Lines drawn in place of those between the points (a floor with grips: its outline; a
    /// sketch: its lines).
    pub lines: Option<Vec<[Vec3; 2]>>,
    /// Projected as a heavier stroke. An open sketch owns left clicks even before a line is picked.
    pub selected_sketch_line: Option<Vec<Vec3>>,
    /// A wall profile, with its draggable straight segments in pick mode.
    pub wall_edges: Option<Vec<(usize, [Vec3; 2])>>,
    pub picked: Vec<bool>,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
    pub fill: Color,
}

/// What the overlay keeps between events.
#[derive(Default)]
pub struct EditState {
    dragging: bool,
    drag_offset: iced::Vector,
    /// An empty-space drag stays local to the canvas until the mouse is released.
    mesh_box: Option<(Point, Point, bool)>,
    hover: Option<usize>,
    ctrl: bool,
}

/// Where a model point shows in a viewport of `size`, if in front of the camera.
pub(crate) fn project(view_proj: &Mat4, size: Size, p: Vec3) -> Option<Point> {
    let c = view_proj.project_point3(p);
    ((0.0..=1.0).contains(&c.z)).then(|| Point::new((c.x + 1.0) / 2.0 * size.width, (1.0 - c.y) / 2.0 * size.height))
}

impl EditOverlay {
    // Use the visible midpoint even in perspective. Keep the corner grips clear on short edges.
    fn edge_grips(&self, size: Size) -> impl Iterator<Item = (usize, Point)> + '_ {
        self.wall_edges.iter().flatten().filter_map(move |&(i, [a, b])| {
            let a = project(&self.view_proj, size, a)?;
            let b = project(&self.view_proj, size, b)?;
            (a.distance(b) >= 44.).then(|| (self.points.len() + i, a + (b - a) * 0.5))
        })
    }

    /// The point under `at` (viewport pixels), the nearest within reach.
    pub(crate) fn handle_at(&self, size: Size, at: Point) -> Option<usize> {
        if self.mesh.as_ref().is_some_and(|(_, mode, moving)| *moving || *mode != super::mesh_edit::Mode::Vertex) { return None; }
        self.points
            .iter()
            .enumerate()
            .filter_map(|(i, p)| project(&self.view_proj, size, *p).map(|s| (i, s.distance(at))))
            .chain(self.edge_grips(size).map(|(i, p)| (i, p.distance(at))))
            .filter(|(_, d)| *d <= if self.wall_edges.is_some() { 11. } else { HANDLE_PIXELS })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
}

impl canvas::Program<Message> for EditOverlay {
    type State = EditState;

    fn update(&self, state: &mut EditState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.ctrl = m.control() || (self.mesh.is_some() && m.shift());
                None
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = cursor.position_in(bounds);
                if state.dragging {
                    if let Some((_, to, _)) = &mut state.mesh_box {
                        if self.mesh.as_ref().is_some_and(|(_, _, moving)| !moving) {
                            if let Some(p) = cursor.position() {
                                *to = Point::new(p.x - bounds.x, p.y - bounds.y);
                            }
                            return Some(canvas::Action::request_redraw().and_capture());
                        }
                        state.mesh_box = None;
                    }
                    let at = at? + state.drag_offset;
                    return Some(canvas::Action::publish(Message::from(EditEvent::Drag { x: at.x, y: at.y, width: bounds.width, height: bounds.height })).and_capture());
                }
                let hover = at.and_then(|p| self.handle_at(bounds.size(), p));
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                state.drag_offset = iced::Vector::ZERO;
                state.mesh_box = None;
                let Some(index) = self.handle_at(bounds.size(), at) else {
                    if let Some((_, _, moving)) = &self.mesh {
                        state.dragging = true;
                        if !moving { state.mesh_box = Some((at, at, state.ctrl)); }
                        let pick = Message::MeshPress { x: at.x, y: at.y, width: bounds.width, height: bounds.height, add: state.ctrl };
                        return Some(canvas::Action::publish(pick).and_capture());
                    }
                    self.selected_sketch_line.as_ref()?;
                    let pick = crate::viewport::Navigate::Pick { x: at.x, y: at.y, width: bounds.width, height: bounds.height, add: state.ctrl };
                    return Some(canvas::Action::publish(Message::Navigate(pick)).and_capture());
                };
                if let Some((_, centre)) = self.edge_grips(bounds.size()).find(|(i, _)| *i == index) {
                    state.drag_offset = centre - at;
                }
                state.dragging = true;
                Some(canvas::Action::publish(Message::from(EditEvent::Press { index, add: state.ctrl })).and_capture())
            }
            iced::Event::Window(iced::window::Event::Unfocused) => {
                state.ctrl = false;
                state.mesh_box = None;
                state.hover = None;
                std::mem::take(&mut state.dragging).then(|| canvas::Action::publish(Message::from(EditEvent::Release)))
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                if let Some((from, to, add)) = state.mesh_box.take() {
                    let end = cursor.position().map_or(to, |p| Point::new(p.x - bounds.x, p.y - bounds.y));
                    if from.distance(end) >= 4. && self.mesh.as_ref().is_some_and(|(_, _, moving)| !moving) {
                        let rect = crate::viewport::Navigate::Box {
                            x0: from.x, y0: from.y, x1: end.x, y1: end.y,
                            width: bounds.width, height: bounds.height, done: true, add,
                        };
                        return Some(canvas::Action::publish(Message::Navigate(rect)).and_capture());
                    }
                }
                Some(canvas::Action::publish(Message::from(EditEvent::Release)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &EditState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("EditOverlay");
        let mut frame = Frame::new(renderer, bounds.size());
        let shown: Vec<Option<Point>> = self.points.iter().map(|p| project(&self.view_proj, bounds.size(), *p)).collect();
        let n = shown.len();
        let lines = Path::new(|path| {
            if let Some((edges, _, _)) = &self.mesh {
                for &[i,j] in edges.iter() {
                    if let (Some(a), Some(b)) = (shown[i], shown[j]) {
                        path.move_to(a);
                        path.line_to(b);
                    }
                }
                return;
            }
            // the lines given, else those between the points
            if let Some(lines) = &self.lines {
                for [a, b] in lines {
                    if let (Some(a), Some(b)) = (project(&self.view_proj, bounds.size(), *a), project(&self.view_proj, bounds.size(), *b)) {
                        path.move_to(a);
                        path.line_to(b);
                    }
                }
                return;
            }
            let pairs = if self.closed { n } else { n.saturating_sub(1) };
            for i in 0..pairs {
                if let (Some(a), Some(b)) = (shown[i], shown[(i + 1) % n]) {
                    path.move_to(a);
                    path.line_to(b);
                }
            }
        });
        let wall = self.wall_edges.is_some();
        let ink = if wall { Color::from_rgb8(135, 23, 194) } else { self.ink };
        let active = if wall { Color::from_rgb8(0, 94, 201) } else { self.ink };
        let stroke = |color, width| canvas::Stroke::default().with_color(color).with_width(width);
        if wall {
            frame.stroke(&lines, stroke(Color::WHITE, 6.0));
        }
        frame.stroke(&lines, stroke(ink, if wall { 3.0 } else { 1.5 }));
        if let Some(line) = &self.selected_sketch_line {
            for segment in line.windows(2) {
                if let (Some(a), Some(b)) = (project(&self.view_proj, bounds.size(), segment[0]), project(&self.view_proj, bounds.size(), segment[1])) {
                    frame.stroke(&Path::line(a, b), stroke(active, if wall { 4.0 } else { 3.5 }));
                }
            }
        }
        if let Some((edges, mode, _)) = &self.mesh {
            let selected_ink = Color::from_rgb8(0, 94, 201);
            if *mode != super::mesh_edit::Mode::Vertex && self.picked.iter().any(|&v| v) {
                let selected = Path::new(|path| {
                    for &[i, j] in edges.iter() {
                        if self.picked[i] && self.picked[j] {
                            if let (Some(a), Some(b)) = (shown[i], shown[j]) {
                                path.move_to(a);
                                path.line_to(b);
                            }
                        }
                    }
                });
                frame.stroke(&selected, stroke(Color::WHITE, 5.));
                frame.stroke(&selected, stroke(selected_ink, 3.));
            }
            // Independent quads avoid tessellating one self-overlapping fill
            // when thousands of vertices project to the same few pixels.
            for selected in [false, true] {
                if !selected && *mode != super::mesh_edit::Mode::Vertex { continue; }
                for (i, p) in shown.iter().enumerate() {
                    let Some(p) = p else { continue };
                    if self.picked[i] != selected { continue; }
                    let r = if state.hover == Some(i) { 5.5 } else if n > 100 { 1.8 } else { 3.5 };
                    if p.x < -r || p.y < -r || p.x > bounds.width+r || p.y > bounds.height+r { continue; }
                    let mut square = |r:f32, color| frame.fill_rectangle(Point::new(p.x-r,p.y-r), Size::new(2.*r,2.*r), color);
                    if selected {
                        square(r + 1.8, Color::WHITE);
                        square(r + 0.5, selected_ink);
                    } else {
                        square(r + 0.5, self.ink);
                        square(r - 0.5, self.fill);
                    }
                }
            }
            if let Some((a, b, _)) = state.mesh_box.filter(|(a, b, _)| a.distance(*b) >= 4.) {
                let overlay = crate::viewport::box_select::BoxOverlay {
                    from: glam::Vec2::new(a.x, a.y), to: glam::Vec2::new(b.x, b.y),
                };
                let mut layers = vec![frame.into_geometry()];
                layers.extend(canvas::Program::<Message>::draw(&overlay, &(), renderer, _theme, bounds, _cursor));
                return layers;
            }
            return vec![frame.into_geometry()];
        }
        if wall {
            for (i, p) in self.edge_grips(bounds.size()) {
                let hover = state.hover == Some(i);
                let r = if hover { 9. } else { 7. };
                let diamond = Path::new(|path| {
                    path.move_to(Point::new(p.x, p.y - r));
                    path.line_to(Point::new(p.x + r, p.y));
                    path.line_to(Point::new(p.x, p.y + r));
                    path.line_to(Point::new(p.x - r, p.y));
                    path.close();
                });
                frame.fill(&diamond, if hover { active } else { ink });
                frame.stroke(&diamond, stroke(Color::WHITE, 2.));
            }
        }
        for (i, p) in shown.iter().enumerate() {
            let Some(p) = p else { continue };
            if wall {
                let hover = state.hover == Some(i);
                let r = if hover { 7. } else { 5.5 };
                let rect = Path::rectangle(Point::new(p.x-r, p.y-r), Size::new(2.*r, 2.*r));
                frame.stroke(&rect, stroke(Color::WHITE, 5.));
                frame.fill(&rect, if self.picked[i] || hover { active } else { Color::WHITE });
                frame.stroke(&rect, stroke(if self.picked[i] || hover { active } else { ink }, 2.));
                continue;
            }
            let half = if state.hover == Some(i) { 6.0 } else if n > 100 { 2.0 } else { 4.5 };
            let square = Path::rectangle(Point::new(p.x - half, p.y - half), Size::new(2.0 * half, 2.0 * half));
            frame.fill(&square, if self.picked[i] { self.ink } else { self.fill });
            frame.stroke(&square, canvas::Stroke::default().with_color(self.ink).with_width(1.5));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &EditState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.dragging {
            if state.mesh_box.is_some() { return mouse::Interaction::Crosshair; }
            return mouse::Interaction::Grabbing;
        }
        // An interaction on this full-size layer hides the pointer from the
        // scene below it. The scene supplies the crosshair in profile and mesh mode.
        if self.selected_sketch_line.is_some() && self.wall_edges.as_ref().is_none_or(Vec::is_empty) {
            return mouse::Interaction::None;
        }
        match cursor.position_in(bounds) {
            Some(p) if self.handle_at(bounds.size(), p).is_some() => mouse::Interaction::Grab,
            _ => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
pub(super) fn check_tab_navigation(app: &App) {
    use crate::viewport::Navigate;
    use iced_test::runtime::UserInterface;
    let size = Size::new(1000., 800.);
    let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(12.)));
    let view = app.viewport_view(app.theme.palette(), openaec_ui::Language::English);
    let mut ui = UserInterface::build(view, size, Default::default(), &mut renderer);
    let mut messages = Vec::new();
    if app.edit_follows_cursor() || app.modeller.sketch.is_some() {
        let position = Point::new(480.,355.);
        let redraw = || iced::Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()));
        let events = [redraw(), iced::Event::Mouse(mouse::Event::CursorMoved { position }), redraw()];
        let _ = ui.update(&events, mouse::Cursor::Available(position), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
        assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Hover { .. }))), "preview blocked: {messages:?}");
    }
    let mut send = |event, x| {
        let cursor = mouse::Cursor::Available(Point::new(x, 355.));
        let _ = ui.update(&[iced::Event::Mouse(event)], cursor, &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
    };
    send(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0., y: 1. } }, 480.);
    send(mouse::Event::ButtonPressed(mouse::Button::Middle), 480.);
    for x in [490., 500., 510.] {
        send(mouse::Event::CursorMoved { position: Point::new(x, 355.) }, x);
    }
    send(mouse::Event::ButtonReleased(mouse::Button::Middle), 510.);
    assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Zoom { .. }))), "wheel blocked: {messages:?}");
    assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Pan { .. }))), "middle drag must pan: {messages:?}");
    messages.clear();
    let cursor = mouse::Cursor::Available(Point::new(520., 355.));
    let events = [
        iced::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)),
    ];
    let _ = ui.update(&events, cursor, &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
    for x in [540.,560.,580.] {
        let position = Point::new(x,355.);
        let event = iced::Event::Mouse(mouse::Event::CursorMoved { position });
        let _ = ui.update(&[event], mouse::Cursor::Available(position), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
    }
    assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Orbit { .. }))), "Shift + middle must orbit: {messages:?}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_core::{LinearDef, PointDef, ProfileDef, Refusal, SystemDef};
    use glam::DVec2;

    use crate::app::modeller::ModelTool;
    use crate::viewport::Navigate;

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
    fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    fn screen(app: &App, x: f64, y: f64, z: f64) -> (f32, f32) {
        app.on_screen(DVec3::new(x, y, z), 1000.0, 800.0).unwrap()
    }

    fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = screen(app, x, y, 0.0);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    /// Drags point `index` of the edited element to scene point (x, y) at height z.
    fn drag(app: &mut App, index: usize, x: f64, y: f64, z: f64) {
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let (sx, sy) = screen(app, x, y, z);
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    /// An app with a wall from (0, 0) to (5, 0), selected, in edit mode.
    fn editing_a_wall() -> App {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        app.set_model_tool(None);
        app.select_modelled(ElementId(1));
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.edit.is_some());
        app
    }

    fn wall_ends(app: &App) -> (DVec2, DVec2) {
        let e = app.modeller.model.get(ElementId(1)).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        (start, end)
    }

    #[test]
    fn a_system_whose_start_moves_keeps_its_openings_where_they_stand() {
        let opening = bim_core::Opening { along: 2.0, sill: 0.9, width: 1.2, height: 1.2, framing: None };
        let system = Shape::System(SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::new(0.6, 2.7), member: DVec2::new(0.038, 0.14), panel: 0.14, system_type: None, openings: vec![opening], breaks: Vec::new(), outline: Vec::new(), grid: None, division: None });
        // the start half a metre along the line: the window is that much nearer to it
        let Shape::System(moved) = with_points(&system, &[DVec3::new(0.5, 0.0, 0.0), DVec3::new(6.0, 0.0, 0.0)]) else { panic!("a system") };
        assert!((moved.openings[0].along - 1.5).abs() < 1e-12, "{}", moved.openings[0].along);
        // the end moved: it stays where it is
        let Shape::System(moved) = with_points(&system, &[DVec3::ZERO, DVec3::new(7.0, 0.0, 0.0)]) else { panic!("a system") };
        assert_eq!(moved.openings[0].along, 2.0);
    }

    #[test]
    fn tab_opens_and_closes_edit_mode_on_the_selected_element() {
        let mut app = editing_a_wall();
        assert!(app.wants_tab());
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.edit.is_none());
        // nothing selected: Tab is not edit mode's
        app.sel.clear();
        assert!(!app.wants_tab());
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.edit.is_none());
    }

    #[test]
    fn dragging_a_wall_end_moves_it_and_the_wall_follows() {
        let mut app = editing_a_wall();
        drag(&mut app, 1, 8.0, 2.0, 0.0);
        assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(8.0, 2.0)));
        let volume = app.modeller.model.evaluate(ElementId(1)).unwrap()[0].solid.volume();
        assert!((volume - DVec2::new(8.0, 2.0).length() * 3.0 * 0.2).abs() < 1e-9);
        assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none()), "still in edit mode, the move put down");
    }

    #[test]
    fn a_move_the_kernel_refuses_leaves_the_element_as_it_was() {
        let mut app = editing_a_wall();
        drag(&mut app, 1, 0.0, 0.0, 0.0);
        assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
        assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
    }

    #[test]
    fn g_grabs_the_picked_points_and_a_click_puts_them_down_held_to_an_axis() {
        let mut app = editing_a_wall();
        // pick the end without moving it
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let _ = app.update(Message::EditKey('g'));
        assert!(app.edit_follows_cursor());
        let _ = app.update(Message::EditKey('x'));
        let (sx, sy) = screen(&app, 7.0, 3.0, 0.0);
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        click(&mut app, 7.0, 3.0);
        assert_eq!(wall_ends(&app).1, DVec2::new(7.0, 0.0), "held to X: y stays");
    }

    #[test]
    fn esc_drops_a_move_then_leaves() {
        let mut app = editing_a_wall();
        let _ = app.update(Message::Edit(EditEvent::Press { index: 0, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let _ = app.update(Message::EditKey('g'));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none()));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.edit.is_none());
        assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
    }

    #[test]
    fn a_drag_snaps_to_the_point_of_another_element() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Column, "Column")));
        click(&mut app, 6.0, 4.0);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        app.set_model_tool(None);
        let wall = ElementId(2);
        app.select_modelled(wall);
        let _ = app.update(Message::EditMode);
        // 0.3 m off the column is 3 px: the end lands on it
        drag(&mut app, 1, 6.2, 4.2, 0.0);
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end, .. }, .. }) = app.modeller.model.get(wall).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!(end, DVec2::new(6.0, 4.0));
    }

    #[test]
    fn z_lifts_a_column_end() {
        let mut app = modelling();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let id = app
            .add_element("Column", None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }))
            .unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::EditMode);
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let _ = app.update(Message::EditKey('z'));
        let (sx, sy) = screen(&app, 0.0, 0.0, 4.0);
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.end - DVec3::new(0.0, 0.0, 4.0)).length() < 1e-9, "{}", l.end);
    }

    #[test]
    fn every_shape_gives_its_points_back_unchanged() {
        let shapes = [
            Shape::Point(PointDef { at: DVec3::new(1.0, 2.0, 0.5), rotation: 0.3, size: DVec3::ONE, opening: None, mirrored: false, role: Default::default() }),
            Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(4.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() }),
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 1.0), base: 3.0, height: 2.7 }, thickness: 0.2, openings: Vec::new(), build_up: None }),
            Shape::Planar(PlanarDef {
                form: PlanarForm::Slab { outline: vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None },
                thickness: 0.25,
                openings: Vec::new(),
                build_up: None,
            }),
            Shape::System(SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None }),
        ];
        for shape in shapes {
            let (points, _) = edit_points(&shape);
            assert_eq!(with_points(&shape, &points), shape);
        }
    }
}
