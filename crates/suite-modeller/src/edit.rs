//! Edit mode, as in the reference modeller: Tab on a selected modelled element shows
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
//! [`crate::grips`]), and arrows at the ends (see [`crate::ends`]). A drag of a grip is a move of edit mode that ends when the button comes
//! up, and the walls joined to it follow. A click on an end (with Ctrl or without) picks that
//! end, for G or MV; a click beside it lets it go.

use crate::ext::modeller::*;
use crate::GroupsExt;
use crate::app::{App, Message};
use crate::selection::Pickable;
use bim_core::element::PlanarForm;
use bim_core::{BaseKind, Element, ElementId, PlanarDef, Shape};
use glam::{DVec3, Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path};
use iced::{keyboard, mouse, Color, Point, Rectangle, Size};

pub use crate::app::kinds::modeller::edit::Axis;

pub use crate::app::kinds::modeller::edit::{Grab, GrabBase};

pub use crate::app::kinds::modeller::edit::Edit;

pub use crate::app::kinds::modeller::edit::EditEvent;

/// A press on point `index` (for renders and tests outside the app module).
pub fn press(index: usize) -> EditEvent {
    EditEvent::Press { index, add: false }
}

/// The button coming up after a press (for renders and tests outside the app module).
pub fn release() -> EditEvent {
    EditEvent::Release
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
            let up = l.end.z > l.start.z;
            l.start = points[0];
            l.end = points[1];
            // a drawn section pulled through its foot stays the way it was drawn: it is still
            // counted from its lower end
            if up && l.end.z < l.start.z && (l.end - l.start).truncate().length() < 1e-9 && matches!(l.profile, bim_core::profile::ProfileDef::Polygon { .. }) {
                std::mem::swap(&mut l.start, &mut l.end);
            }
        }
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, openings, .. }) => {
            // its doors and windows stay where they stand: counted from the start, they are as
            // much nearer to it as the start came along the wall
            // (moved as a whole it takes them along)
            let whole = ((flat(&points[0]) - *start) - (flat(&points[1]) - *end)).length() < 1e-9;
            if let Some(along) = (*end - *start).try_normalize().filter(|_| !whole) {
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
            // its openings stay where they stand, as a wall's do, and the lines of its own grid
            *s = s.on_face(flat(&points[0]), flat(&points[1]), points[0].z, s.height);
        }
        Shape::Connection(_) => {}
    }
    shape
}

/// Clicks within this of a point (logical pixels) take it.
const HANDLE_PIXELS: f32 = 9.0;
/// How long the arrow of a grip is (logical pixels).
const ARROW_PIXELS: f32 = 13.0;
/// A pressed grip stays where it is until the cursor has gone this far (pixels): a click is
/// rarely free of a pixel of movement, and that is a decimetre of a whole plan.
const DRAG_PIXELS: f32 = 4.0;
/// Moves off every snap are rounded to this (metres).
const ROUND: f64 = 0.01;

#[easy_ext::ext(EditExt)]
pub impl App {
    /// The modelled element that edit mode would open: the one selected, alone, with points.
    fn editable(&self) -> Option<ElementId> {
        let [id] = self.selected_modelled()[..] else { return None };
        let e = self.modeller.model.get(id)?;
        (!edit_points(&e.shape).0.is_empty() || self.modeller.model.movable_node(id).is_some()).then_some(id)
    }

    /// Whether Tab means edit mode now: in it, or with one modelled element or a group selected.
    fn wants_tab(&self) -> bool {
        self.group_tab() || self.annotates && (self.modeller.grid_edit.is_some() || self.can_edit_grid_ends() || self.modeller.rebar_edit.is_some() || self.selected_rebar_key().is_some() || self.modeller.edit.is_some() || self.modeller.sketch.is_some() || self.editable().is_some() || self.can_edit_mesh())
    }

    /// Keep point editing available separately for moving an axis in plan.
    fn toggle_profile(&mut self) {
        if self.group_tab() {
            return self.toggle_group();
        }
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
    fn toggle_edit(&mut self) {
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
        if self.modeller.rebar_edit.is_some() { return self.rebar_action(crate::reinforcement::Action::Finish); }
        if let Some((wall,name)) = self.selected_rebar_key() { return self.rebar_action(crate::reinforcement::Action::Edit(wall,name)); }
        // the sketch of a floor: Tab finishes it, and Tab on a floor opens it
        if self.modeller.sketch.is_some() {
            return self.finish_sketch();
        }
        if let Some(floor) = self.editable().filter(|id| self.modeller.edit.is_none() && self.outlined(*id)) {
            return self.open_sketch(floor);
        }
        if self.modeller.edit.is_some() {
            self.modeller.edit = None;
            return;
        }
        if let Some(element) = self.editable() {
            self.open_edit_mode(element);
        } else if let Some(shown) = self.selected_floor_id() {
            self.open_floor_sketch(shown);
        } else if let Some(source) = self.source_gripped().filter(|s| matches!(s.shape, Shape::Linear(_))) {
            if let Some(id) = self.take_over(source) { self.open_edit_mode(id); }
        } else {
            self.open_mesh();
        }
    }

    /// Edit mode on `element`: its points can be picked, grabbed and moved. Tab opens it on every
    /// element but a floor or a wall, which Tab opens as a sketch.
    fn open_edit_mode(&mut self, element: ElementId) {
        self.modeller.tool = None;
        self.modeller.points.clear();
        self.modeller.refusal = None;
        self.measure.tool = None;
        self.modeller.edit = Some(Edit { element, mesh: None, picked: Vec::new(), grab: None, grips: false, ends: false });
    }

    /// The edited element and its definition in scene coordinates.
    fn edited(&self) -> Option<(&Element, Shape)> {
        let e = self.modeller.model.get(self.modeller.edit.as_ref()?.element)?;
        Some((e, e.shape_in_project(&self.modeller.model.grid)))
    }

    /// The edited element's points as shown: moved where a move under way has them.
    fn edit_points_now(&self) -> Option<(Vec<DVec3>, bool)> {
        let edit = self.modeller.edit.as_ref()?;
        if let Some(mesh) = &edit.mesh {
            let mut points = mesh.points.clone();
            if let Some(g) = &edit.grab {
                let delta=super::mesh_edit::sweep::constrain(mesh,g.delta);
                for &i in &edit.picked { points[i] = g.from[i] + delta; }
            }
            return Some((points, false));
        }
        let (e, shape) = self.edited()?;
        let (mut points, closed) = edit_points(&shape);
        if let Some(p) = self.modeller.model.movable_node(e.id) {points.push(p);}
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
    fn edit_event(&mut self, event: EditEvent) {
        // the sketch of a floor; a floor with grips, or one of them dragged
        if self.rebar_event(event) { return; }
        if self.sketch_event(event) || (self.modeller.edit.is_none() && self.slab_event(event)) {
            return;
        }
        if self.modeller.edit.is_none() {
            // with Ctrl it picks that end, to move with G or MV
            if let EditEvent::Press { index: index @ 0..=1, add: true } = event {
                if let Some(element) = self.gripped().filter(|id| self.modeller.model.movable_node(*id).is_none()) {
                    return self.pick_end(element, index);
                }
            }
            // a press on a grip of the selected element begins a drag of it
            if let EditEvent::Press { index, .. } | EditEvent::PressWay { index, .. } = event {
                self.grip_press(index);
            }
            if let EditEvent::PressWay { way, .. } = event {
                self.hold_way(way);
            }
            return;
        }
        // a click on the point that follows the cursor puts it down, as a click beside it does
        if self.edit_follows_cursor() && matches!(event, EditEvent::Press { .. } | EditEvent::PressWay { .. }) {
            return self.put_down();
        }
        let Some(edit) = self.modeller.edit.as_mut() else { return };
        match event {
            EditEvent::PressWay { index, way } => {
                edit.picked = vec![index];
                self.begin_grab(index, false);
                self.hold_way(way);
            }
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
                    // an end pressed and let go where it was: a click, which picks that end; on an
                    // arrow of its gizmo the move goes on along that
                    let way = edit.grab.as_ref().and_then(|g| g.way);
                    let clicked = match edit.picked[..] {
                        [index @ 0..=1] if (edit.grips || way.is_some()) && edit.grab.as_ref().is_some_and(|g| g.delta == DVec3::ZERO && g.typed.is_empty()) => Some((edit.element, index)),
                        _ => None,
                    };
                    // (the arrow of a pile or a column on a plan moves the whole: that goes on too)
                    let whole = edit.grab.as_ref().filter(|g| edit.grips && edit.picked[..] == [0, 1] && g.delta == DVec3::ZERO && g.typed.is_empty())
                        .and_then(|g| g.way).map(|way| (edit.element, way));
                    self.put_down();
                    if let Some((element, way)) = whole {
                        self.modeller.edit = Some(Edit { element, mesh: None, picked: vec![0, 1], grab: None, grips: true, ends: false });
                        self.begin_grab(2, true);
                        self.hold_way(way);
                    }
                    if let Some((element, index)) = clicked.filter(|(id, _)| self.modeller.model.movable_node(*id).is_none()) {
                        self.pick_end(element, index);
                        if let Some(way) = way {
                            self.begin_grab(index, true);
                            self.hold_way(way);
                        }
                    }
                }
            }
        }
    }

    /// Holds the move under way to `way`, that of an arrow at an end.
    fn hold_way(&mut self, way: DVec3) {
        if let Some(g) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            g.way = way.try_normalize();
        }
    }

    /// Picks end `index` of selected element `element`, for G or MV. A click beside lets it go.
    fn pick_end(&mut self, element: ElementId, index: usize) {
        self.open_edit_mode(element);
        if let Some(edit) = self.modeller.edit.as_mut() {
            edit.picked = vec![index];
            edit.ends = true;
        }
    }

    /// Begins a move held at point `anchor` (a grip's middle past the element's points).
    fn begin_grab(&mut self, anchor: usize, by_key: bool) {
        self.modeller.snap_mark = None;
        let Some((points, _)) = self.edit_points_now() else { return };
        let origin = points.get(anchor).copied().unwrap_or_else(|| points.iter().sum::<DVec3>() / points.len().max(1) as f64);
        if let Some(edit) = self.modeller.edit.as_mut() {
            if let Some(mesh) = &mut edit.mesh {
                mesh.anchor_pending = by_key;
                if by_key { mesh.boxed = false; }
            }
            edit.grab = Some(Grab { from: points, origin, delta: DVec3::ZERO, axis: None, way: None, by_key, typed: String::new(), base: GrabBase::Point });
        }
        self.modeller.refusal = None;
    }

    /// MV on points, or on an imported part: as G, but the first click says the base point and
    /// only then the points follow the cursor.
    fn move_from_base(&mut self) {
        if let Some(g) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            g.base = GrabBase::Asked;
        }
    }

    /// Whether a move of points waits for the click on its base point.
    fn base_asked(&self) -> bool {
        self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).is_some_and(|g| g.base == GrabBase::Asked)
    }

    fn mesh_press(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) {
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
        let Some(origin) = self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).map(|g| g.origin) else { return };
        let at = self.mesh_point(x, y, width, height, origin);
        if let Some(g) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            g.origin = at;
        }
    }

    /// Where the cursor takes point `through` of the mesh being changed: a part of an opened file
    /// that moves whole goes over the floor, as the project's own elements do, and keeps its
    /// height; a point, an edge or a face of it goes with the screen.
    fn mesh_point(&self, x: f32, y: f32, width: f32, height: f32, through: DVec3) -> DVec3 {
        let over_the_floor = self.moving_imported().then(|| self.drag_plane_point(x, y, width, height, through)).flatten();
        over_the_floor.unwrap_or_else(|| {
            let vp = self.camera.view_proj(width / height) * self.model_matrix();
            let z = vp.project_point3(through.as_vec3()).z;
            vp.inverse().project_point3(Vec3::new(2.0 * x / width - 1.0, 1.0 - 2.0 * y / height, z)).as_dvec3()
        })
    }

    /// A key in edit mode: G grabs the picked points, X, Y and Z hold the move to an axis, A picks
    /// every point.
    fn edit_key(&mut self, key: char) {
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
                    '1' => Mode::Vertex, '2' => Mode::Edge, '3' => Mode::Face, '4'=>Mode::Profile, '5'=>Mode::Depth, '6'=>Mode::Void, _ => mesh.mode,
                };
                if matches!(key,'1'..='6') && !mesh.whole {
                    super::mesh_edit::sweep::select(mesh,mode,&mut edit.picked);
                    return;
                }
            }
        }
        // a digit, a point, a comma or a minus: the distance of the move under way
        if crate::typed_move::DIGITS.contains(key) {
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
                    (g.axis, g.way) = (if g.axis == Some(axis) { None } else { Some(axis) }, None);
                }
                // a distance typed runs along the axis now held
                if self.typed_distance().is_some() {
                    self.edit_type_again();
                }
            }
            'a' if edit.grab.is_none() => {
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
    fn edit_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if self.curtain_line_follows() {
            self.curtain_line_to(x, y, width, height);
            return true;
        }
        let follows = self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).is_some_and(|g| g.by_key);
        if follows {
            if self.modeller.edit.as_ref().and_then(|e| e.mesh.as_ref()).is_some_and(|mesh| mesh.anchor_pending || self.base_asked() && !mesh.points.is_empty()) {
                self.mesh_anchor(x, y, width, height);
                return true;
            }
            self.grab_to(x, y, width, height);
        }
        follows
    }

    /// Whether points of an element are picked and none is on the move: MV moves them, as G does.
    fn points_picked(&self) -> bool {
        self.modeller.edit.as_ref().is_some_and(|e| e.mesh.is_none() && e.grab.is_none() && !e.picked.is_empty())
    }

    /// Whether the viewport must report where the cursor rests (G's move follows it).
    fn edit_follows_cursor(&self) -> bool {
        self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).is_some_and(|g| g.by_key) || self.curtain_line_follows()
    }

    /// Leaves the ends of an element picked by a click, for a click beside them; false when it is
    /// edit mode itself, or a move is under way.
    fn leave_ends(&mut self) -> bool {
        let leaves = self.modeller.edit.as_ref().is_some_and(|e| e.ends && e.grab.is_none());
        if leaves {
            self.modeller.edit = None;
        }
        leaves
    }

    /// A click in the viewport in edit mode (not on a point): puts G's move down, else drops the
    /// picked points. Always taken.
    fn edit_click(&mut self) {
        let Some(edit) = self.modeller.edit.as_mut() else { return };
        if edit.grab.is_some() {
            self.put_down();
        } else {
            edit.picked.clear();
        }
    }

    /// Esc in edit mode: drops a move under way, else leaves. False when not in edit mode.
    fn edit_escape(&mut self) -> bool {
        self.modeller.snap_mark = None;
        let Some(edit) = self.modeller.edit.as_mut() else { return false };
        if edit.grab.take().is_none() || edit.grips || edit.mesh.as_ref().is_some_and(|m| m.whole) {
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
        let (anchor, base) = (g.origin, g.base);
        let mm = self.model_matrix();
        let inv = (self.camera.view_proj(width / height) * mm).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let dir = inv.project_point3(Vec3::new(nx, ny, 0.5)).as_dvec3() - a;
        let mut mark = None;
        let target = if edit.mesh.is_some() {
            // Over the floor or in the screen plane, or on an explicit axis. No scene-wide snap search.
            let axis = match g.axis { Some(Axis::X) => Some(DVec3::X), Some(Axis::Y) => Some(DVec3::Y), Some(Axis::Z) => Some(DVec3::Z), None => None };
            if let Some(axis) = axis {
                let b = dir.dot(axis);
                let c = dir.length_squared();
                let r = a - anchor;
                if c - b*b < 1e-14 { return; }
                anchor + axis * ((c * axis.dot(r) - b * dir.dot(r)) / (c - b*b))
            } else {
                let to = self.mesh_point(x, y, width, height, anchor);
                // (in whole centimetres, as the project's own elements go)
                if self.moving_imported() { anchor + ((to - anchor) / ROUND).round() * ROUND } else { to }
            }
        } else if let Some(way) = g.way.filter(|_| base != GrabBase::Asked) {
            // the point of the line along the arrow nearest the cursor's ray, or beside the point
            // of another element that shows under the cursor
            let (b, c) = (dir.dot(way), dir.dot(dir));
            let r = a - anchor;
            let denom = c - b * b;
            if denom.abs() < 1e-12 * c {
                return;
            }
            let by = (c * way.dot(r) - b * dir.dot(r)) / denom;
            let level = |q: DVec3| if way.z.abs() > 0.5 { q } else { q.with_z(anchor.z) };
            let near = self
                .snap_points_except(edit.element)
                .into_iter()
                .filter_map(|q| self.on_screen(level(q), width, height).map(|s| (q, (s.0 - x).hypot(s.1 - y))))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            anchor + way * near.map_or((by / ROUND).round() * ROUND, |(q, _)| (level(q) - anchor).dot(way))
        } else if g.axis == Some(Axis::Z) && base != GrabBase::Asked {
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
            if base == GrabBase::Point && g.from.len()==1 && g.axis.is_none() && self.modeller.model.movable_node(edit.element).is_some() {
                let (point,kind)=self.snap_endpoint(p.with_z(anchor.z),(x,y),(width,height),Some(anchor),edit.element,true);
                mark=kind;
                point
            } else if base == GrabBase::Point && matches!(edit.picked[..], [0 | 1])
                && g.from.len() == 2
                && g.axis.is_none()
                && self.modeller.model.get(edit.element).is_some_and(|e| matches!(&e.shape, Shape::System(s) if !s.lies()) || matches!(e.shape,Shape::Linear(_)))
            {
                let (point, kind) = self.snap_endpoint(p.with_z(anchor.z), (x, y), (width, height), Some(g.from[1 - edit.picked[0]]), edit.element, true);
                mark = kind;
                point
            } else {
                // (a point at another height is taken where it stands over or under the cursor at
                // this height: in perspective one of a storey below may show under it by chance)
                let near = self
                    .snap_points_except(edit.element)
                    .into_iter()
                    // (a base point is mostly one of the element's own)
                    .chain(g.from.iter().copied().filter(|_| base == GrabBase::Asked))
                    .filter_map(|q| self.on_screen(q.with_z(anchor.z), width, height).map(|s| (q, (s.0 - x).hypot(s.1 - y))))
                    .filter(|(_, d)| *d <= 12.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let mut p = match near {
                    Some((q, _)) => DVec3::new(q.x, q.y, anchor.z),
                    None => DVec3::new((p.x / ROUND).round() * ROUND, (p.y / ROUND).round() * ROUND, anchor.z),
                };
                match g.axis.filter(|_| base != GrabBase::Asked) {
                    Some(Axis::X) => p.y = anchor.y,
                    Some(Axis::Y) => p.x = anchor.x,
                    _ => {}
                }
                p
            }
        };
        self.modeller.snap_mark = mark;
        if let Some(g) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            if base == GrabBase::Asked { g.origin = target; } else { g.delta = target - anchor; }
        }
    }

    /// Puts a move down: the element takes the moved points, if the kernel can make it.
    fn put_down(&mut self) {
        self.modeller.snap_mark = None;
        // Enter in the move of a line of a curtain wall
        if self.curtain_line_follows() {
            return self.put_curtain_line();
        }
        // the click on the base point: from here on the points follow the cursor
        if let Some(g) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()).filter(|g| g.base == GrabBase::Asked && g.typed.is_empty()) {
            g.base = GrabBase::Clicked;
            return;
        }
        // a drag of a wall's top grip changes its height
        if self.put_height_down() {
            return;
        }
        let Some((points, _)) = self.edit_points_now() else { return };
        let moved = self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).is_some_and(|g| g.delta != DVec3::ZERO);
        if let Some(edit) = self.modeller.edit.as_ref().filter(|e| self.modeller.model.movable_node(e.element).is_some()) {
            let (id,grips)=(edit.element,edit.grips);
            let d=edit.grab.as_ref().map(|g|g.delta).unwrap_or_default();
            if grips {self.modeller.edit=None;} else if let Some(e)=self.modeller.edit.as_mut(){e.grab=None;}
            if moved {self.transform_elements(&[id],&crate::transform::Map::Shift(d),false);}
            return;
        }
        if self.modeller.edit.as_ref().is_some_and(|e| e.grips) {
            return self.put_grip_down(points, moved);
        }
        if let Some(edit) = self.modeller.edit.as_mut() {
            edit.grab = None;
            if let Some(mesh) = &mut edit.mesh {
                if moved { mesh.boxed = false; }
                if !super::mesh_edit::sweep::valid(mesh,&points) {
                    self.modeller.refusal=Some(bim_core::Refusal::Degenerate);
                    return;
                }
                mesh.points = points;
                if !super::mesh_edit::sweep::grouped(mesh.mode) && !mesh.whole {
                    mesh.sweep=super::mesh_edit::sweep::detect(&mesh.points,&mesh.corners);
                }
                self.modeller.refusal = None;
                if mesh.whole { self.finish_mesh(); }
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
    fn change_edited(&mut self, shape: Shape) -> bool {
        let Some(old) = self.edited().map(|(e, _)| e.clone()) else { return false };
        let (id, grid) = (old.id, self.modeller.model.grid);
        let element = old.reshaped(&grid, shape);
        match self.modeller.model.edit_connected(vec![element],&[]) {
            Ok(changed) => {
                self.joins_follow(&changed);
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
    fn edit_overlay(&self, ink: Color, fill: Color) -> Option<EditOverlay> {
        if let Some(overlay) = self.rebar_area_overlay(ink,fill) { return Some(overlay); }
        if let Some(overlay) = self.sketch_overlay(ink, fill) {
            return Some(overlay);
        }
        if let Some(overlay) = self.height_drag_overlay(ink, fill) {
            return Some(overlay);
        }
        let edit = self.modeller.edit.as_ref()?;
        if edit.mesh.as_ref().is_some_and(|m| m.whole) { return None; }
        let (mut points, closed) = self.edit_points_now()?;
        if edit.grips && points.len() > 1 {
            // a grip drag shows the grips where the move has them
            let centre = points.iter().sum::<DVec3>() / points.len().max(1) as f64;
            points.push(edit.grab.as_ref().filter(|_| edit.picked.len() == 2).map_or(centre, |g| g.origin + g.delta));
        }
        let mut picked = vec![false; points.len()];
        for &i in &edit.picked { if let Some(mark) = picked.get_mut(i) { *mark = true; } }
        let mesh = edit.mesh.as_ref().map(|m| (m.edges.clone(), m.mode, edit.grab.is_some()));
        let selected_sketch_line = edit.mesh.as_ref().map(|_| Vec::new());
        // the ends of an element with grips are arrows; a wall shows the face it gets
        let (mut arrows, mut ways, mut lines) = (Vec::new(), Vec::new(), None);
        if (edit.grips || edit.ends) && points.len() > 1 {
            arrows = crate::shape_handles::arrows(&points);
            ways = self.ways_now(edit);
            if !ways.is_empty() {
                arrows.retain(|(i, _)| *i > 1);
            }
            lines = self.edited().and_then(|(_, shape)| crate::shape_handles::stands(&shape)).map(|(_, height)| crate::shape_handles::face_lines(points[0], points[1], height));
        }
        Some(EditOverlay {
            wall_edges: None, arc_grips: Vec::new(), arrows, ways, fading: Vec::new(),
            selected_sketch_line,
            points: points.iter().map(|p| p.as_vec3()).collect(),
            closed,
            mesh,
            lines,
            picked,
            view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
            ink,
            fill,
        })
    }

    /// The arrows at the ends of `shape`, its axis between the first two of `points`; none where
    /// the arrows of the gizmo are switched off.
    fn end_ways(&self, shape: &Shape, points: &[DVec3]) -> Vec<crate::ends::Way> {
        let on = self.gizmo_parts.shown && self.gizmo_parts.arrows;
        points.first_chunk::<2>().filter(|_| on).map_or_else(Vec::new, |ends| crate::ends::at_both(shape, *ends))
    }

    /// The arrows at the ends of the element in `edit`: at both ends while nothing moves, at the
    /// end that moves (the arrow it is held to alone, where it is) while one does.
    fn ways_now(&self, edit: &Edit) -> Vec<crate::ends::Way> {
        let (Some((_, shape)), Some((points, _))) = (self.edited(), self.edit_points_now()) else { return Vec::new() };
        let Some(grab) = &edit.grab else { return self.end_ways(&shape, &points) };
        let mut ways = self.end_ways(&shape, if grab.way.is_some() { &grab.from } else { &points });
        ways.retain(|w| edit.picked[..] == [w.point]);
        if let Some(way) = grab.way {
            ways.retain(|w| w.way.as_dvec3().dot(way) > 0.999);
            ways.iter_mut().for_each(|w| w.held = true);
        }
        ways
    }

    /// Where the handles the viewport shows are (viewport pixels; `None` for one behind the
    /// camera): edit mode's points, a sketch's, or the grips of the selected element. `None` when
    /// it shows none. For the remote control.
    fn handles_shown(&self) -> Option<Vec<Option<(f32, f32)>>> {
        if self.modeller.grid_edit.is_some() {
            return Some(self.grid_end_handles(self.viewport_size).into_iter().map(|(_,_,p)| Some((p.x,p.y))).collect());
        }
        let overlay = self.edit_overlay(Color::BLACK, Color::BLACK).or_else(|| self.grip_overlay(Color::BLACK, Color::BLACK))?;
        let size = Size::new(self.viewport_size.0, self.viewport_size.1);
        Some(overlay.points.iter().map(|p| project(&overlay.view_proj, size, *p).map(|s| (s.x, s.y))).collect())
    }

    /// The handle at viewport point `from` pressed, dragged to `to` and let go, as the mouse
    /// does; which handle it was, or `None` when none lies within reach of `from`.
    fn drag_handle(&mut self, from: (f32, f32), to: (f32, f32)) -> Option<usize> {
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
    fn select_modelled_impl(&mut self, id: ElementId) {
        if let Some(shown) = self.shown_modelled(id) {
            self.click(Some(Pickable::Element(shown)), false);
        }
    }

    /// The element of the scene that modelled element `id` shows as.
    fn shown_modelled(&self, id: ElementId) -> Option<u64> {
        let scene = self.model.as_ref()?;
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        scene.element_with_key(crate::model::ElementKey { model: entry, source: id.0 })
    }
}

/// The points of the edited element over the viewport, to pick and drag.
pub struct EditOverlay {
    pub mesh: Option<(std::sync::Arc<Vec<[usize; 2]>>, super::mesh_edit::Mode, bool)>,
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
    /// The arcs of a sketch that can be bent, each with the middle of the arc: its grip.
    pub arc_grips: Vec<(usize, Vec3)>,
    /// The points drawn as an arrow, each with the way it points: the ends of an element, its top
    /// and its foot.
    pub arrows: Vec<(usize, Vec3)>,
    /// The arrows of the gizmo at the ends of an element (the points 0 and 1).
    pub ways: Vec<crate::ends::Way>,
    /// The lines of a sketch with one end selected, from that end on: lit there, and fading out
    /// towards the other.
    pub fading: Vec<Vec<Vec3>>,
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
    /// Where a grip was pressed, until the cursor has gone [`DRAG_PIXELS`] from there.
    pressed: Option<Point>,
    /// An empty-space drag stays local to the canvas until the mouse is released.
    mesh_box: Option<(Point, Point, bool)>,
    hover: Option<usize>,
    hover_way: Option<crate::ends::Way>,
    ctrl: bool,
}

/// Where a model point shows in a viewport of `size`, if in front of the camera.
pub fn project(view_proj: &Mat4, size: Size, p: Vec3) -> Option<Point> {
    let c = view_proj.project_point3(p);
    ((0.0..=1.0).contains(&c.z)).then(|| Point::new((c.x + 1.0) / 2.0 * size.width, (1.0 - c.y) / 2.0 * size.height))
}

impl EditOverlay {
    /// Whether this is the overlay of an open sketch: lines, and none of a mesh.
    fn is_sketch(&self) -> bool {
        self.mesh.is_none() && self.lines.is_some() && self.selected_sketch_line.is_some()
    }

    /// Whether a drag on empty space draws a box: in a mesh that is not being moved, and in a sketch.
    fn boxes(&self) -> bool {
        match &self.mesh {
            Some((_, _, moving)) => !moving,
            None => self.is_sketch(),
        }
    }

    // Use the visible midpoint even in perspective. Keep the corner grips clear on short edges.
    fn edge_grips(&self, size: Size) -> impl Iterator<Item = (usize, Point)> + '_ {
        self.wall_edges.iter().flatten().filter_map(move |&(i, [a, b])| {
            let a = project(&self.view_proj, size, a)?;
            let b = project(&self.view_proj, size, b)?;
            (a.distance(b) >= 44.).then(|| (self.points.len() + i, a + (b - a) * 0.5))
        })
        .chain(self.arc_grips.iter().filter_map(move |&(i, p)| Some((self.points.len() + i, project(&self.view_proj, size, p)?))))
    }

    /// The arrows of the grips on screen: which point, where it begins, and the way it points
    /// there; one that points at the eye has none, and is drawn as a square.
    fn arrows(&self, size: Size) -> impl Iterator<Item = (usize, Point, iced::Vector)> + '_ {
        self.arrows.iter().filter_map(move |&(i, way)| {
            let p = *self.points.get(i)?;
            let from = project(&self.view_proj, size, p)?;
            let v = project(&self.view_proj, size, p + way * 0.05)? - from;
            let length = v.x.hypot(v.y);
            // (seen along it, it is no arrow)
            (length > 1e-3).then(|| (i, from, iced::Vector::new(v.x / length, v.y / length)))
        })
    }

    /// The point under `at` (viewport pixels), the nearest within reach.
    fn handle_at(&self, size: Size, at: Point) -> Option<usize> {
        if self.mesh.as_ref().is_some_and(|(_, mode, moving)| *moving || *mode != super::mesh_edit::Mode::Vertex) { return None; }
        self.points
            .iter()
            .enumerate()
            .filter_map(|(i, p)| project(&self.view_proj, size, *p).map(|s| (i, s.distance(at))))
            .chain(self.edge_grips(size).map(|(i, p)| (i, p.distance(at))))
            .chain(self.arrows(size).map(|(i, p, way)| (i, (p + way * (ARROW_PIXELS / 2.0)).distance(at))))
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
                state.ctrl = m.control() || ((self.mesh.is_some() || self.is_sketch()) && m.shift());
                None
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = cursor.position_in(bounds);
                if state.dragging {
                    if let Some((_, to, _)) = &mut state.mesh_box {
                        if self.boxes() {
                            if let Some(p) = cursor.position() {
                                *to = Point::new(p.x - bounds.x, p.y - bounds.y);
                            }
                            return Some(canvas::Action::request_redraw().and_capture());
                        }
                        state.mesh_box = None;
                    }
                    if let Some(from) = state.pressed {
                        if from.distance(at?) < DRAG_PIXELS {
                            return Some(canvas::Action::capture());
                        }
                        state.pressed = None;
                    }
                    let at = at? + state.drag_offset;
                    return Some(canvas::Action::publish(Message::from(EditEvent::Drag { x: at.x, y: at.y, width: bounds.width, height: bounds.height })).and_capture());
                }
                let way = at.and_then(|p| self.way_at(bounds.size(), p));
                let hover = at.filter(|_| way.is_none()).and_then(|p| self.handle_at(bounds.size(), p));
                ((hover, way) != (state.hover, state.hover_way)).then(|| {
                    (state.hover, state.hover_way) = (hover, way);
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                state.drag_offset = iced::Vector::ZERO;
                state.pressed = None;
                state.mesh_box = None;
                // (the cursor holds an arrow where it took it, the end goes as far)
                let on_screen = |i: usize| self.points.get(i).and_then(|p| project(&self.view_proj, bounds.size(), *p));
                if let Some(way) = self.way_at(bounds.size(), at) {
                    state.drag_offset = on_screen(way.point)? - at;
                    (state.dragging, state.pressed) = (true, Some(at));
                    return Some(canvas::Action::publish(Message::from(EditEvent::PressWay { index: way.point, way: way.way.as_dvec3() })).and_capture());
                }
                let Some(index) = self.handle_at(bounds.size(), at) else {
                    if let Some((_, _, moving)) = &self.mesh {
                        state.dragging = true;
                        if !moving { state.mesh_box = Some((at, at, state.ctrl)); }
                        let pick = Message::MeshPress { x: at.x, y: at.y, width: bounds.width, height: bounds.height, add: state.ctrl };
                        return Some(canvas::Action::publish(pick).and_capture());
                    }
                    self.selected_sketch_line.as_ref()?;
                    // in a sketch the press picks at once, and a drag from it draws a box that
                    // takes the place of that pick when it is let go
                    if self.is_sketch() {
                        state.dragging = true;
                        state.mesh_box = Some((at, at, state.ctrl));
                    }
                    let pick = crate::viewport::Navigate::Pick { x: at.x, y: at.y, width: bounds.width, height: bounds.height, add: state.ctrl };
                    return Some(canvas::Action::publish(Message::Navigate(pick)).and_capture());
                };
                if let Some((_, centre)) = self.edge_grips(bounds.size()).chain(self.arrows(bounds.size()).map(|(i, p, _)| (i, p))).find(|(i, _)| *i == index) {
                    state.drag_offset = centre - at;
                } else if let Some(end) = self.ways.iter().find(|w| w.point == index).and_then(|w| on_screen(w.point)) {
                    state.drag_offset = end - at;
                }
                state.dragging = true;
                state.pressed = Some(at);
                Some(canvas::Action::publish(Message::from(EditEvent::Press { index, add: state.ctrl })).and_capture())
            }
            iced::Event::Window(iced::window::Event::Unfocused) => {
                state.ctrl = false;
                state.mesh_box = None;
                (state.hover, state.hover_way) = (None, None);
                std::mem::take(&mut state.dragging).then(|| canvas::Action::publish(Message::from(EditEvent::Release)))
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                if let Some((from, to, add)) = state.mesh_box.take() {
                    let end = cursor.position().map_or(to, |p| Point::new(p.x - bounds.x, p.y - bounds.y));
                    if from.distance(end) >= 4. && self.boxes() {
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
        // what is not selected in a sketch is grey, so what is stands out
        let plain = if self.fill.r + self.fill.g + self.fill.b > 1.5 { Color::from_rgb8(70, 70, 76) } else { Color::from_rgb8(190, 190, 196) };
        let ink = if wall { Color::from_rgb8(135, 23, 194) } else if self.is_sketch() { plain } else { self.ink };
        let active = if wall { Color::from_rgb8(0, 94, 201) } else { self.ink };
        let stroke = |color, width| canvas::Stroke::default().with_color(color).with_width(width);
        if wall {
            frame.stroke(&lines, stroke(Color::WHITE, 6.0));
        }
        frame.stroke(&lines, stroke(ink, if wall { 3.0 } else { 1.5 }));
        for line in &self.fading {
            let length: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>().max(1e-6);
            let mut along = 0.0;
            for w in line.windows(2) {
                let (from, to) = (along / length, (along + w[0].distance(w[1])) / length);
                along += w[0].distance(w[1]);
                let (Some(a), Some(b)) = (project(&self.view_proj, bounds.size(), w[0]), project(&self.view_proj, bounds.size(), w[1])) else { continue };
                if a.distance(b) < 0.5 { continue; }
                let fade = canvas::gradient::Linear::new(a, b)
                    .add_stop(0.0, Color { a: 1.0 - from, ..active })
                    .add_stop(1.0, Color { a: (1.0 - to).max(0.0), ..active });
                frame.stroke(&Path::line(a, b), canvas::Stroke { style: canvas::Style::Gradient(fade.into()), width: if wall { 4.0 } else { 3.5 }, ..Default::default() });
            }
        }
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
        {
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
        self.draw_ways(&mut frame, bounds.size(), state.hover_way);
        let arrows: Vec<_> = self.arrows(bounds.size()).collect();
        for (i, p) in shown.iter().enumerate() {
            let Some(p) = p else { continue };
            if let Some(&(_, from, way)) = arrows.iter().find(|(k, ..)| *k == i) {
                let hover = state.hover == Some(i);
                let (long, half) = if hover { (ARROW_PIXELS + 3.0, 8.5) } else { (ARROW_PIXELS, 7.0) };
                let across = iced::Vector::new(-way.y, way.x);
                let head = Path::new(|path| {
                    path.move_to(from + way * long);
                    path.line_to(from + across * half);
                    path.line_to(from - across * half);
                    path.close();
                });
                frame.stroke(&head, stroke(self.fill, 4.0));
                frame.fill(&head, if self.picked[i] || hover { self.ink } else { self.fill });
                frame.stroke(&head, stroke(self.ink, 1.5));
                continue;
            }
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
            frame.stroke(&square, canvas::Stroke::default().with_color(if self.picked[i] || state.hover == Some(i) { self.ink } else { ink }).with_width(1.5));
        }
        // the box a drag over empty space of a sketch draws
        if let Some((a, b, _)) = state.mesh_box.filter(|(a, b, _)| self.is_sketch() && a.distance(*b) >= 4.) {
            let overlay = crate::viewport::box_select::BoxOverlay { from: glam::Vec2::new(a.x, a.y), to: glam::Vec2::new(b.x, b.y) };
            let mut layers = vec![frame.into_geometry()];
            layers.extend(canvas::Program::<Message>::draw(&overlay, &(), renderer, _theme, bounds, _cursor));
            return layers;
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
        if self.selected_sketch_line.is_some() && self.wall_edges.as_ref().is_none_or(Vec::is_empty) && self.arc_grips.is_empty() {
            return mouse::Interaction::None;
        }
        match cursor.position_in(bounds) {
            Some(p) if self.way_at(bounds.size(), p).is_some() || self.handle_at(bounds.size(), p).is_some() => mouse::Interaction::Grab,
            _ => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_core::{LinearDef, PointDef, ProfileDef, SystemDef};
    use glam::DVec2;


    /// A click is rarely free of a pixel of movement, and a pixel of a whole plan is a decimetre.
    #[test]
    fn a_click_on_a_grip_moves_nothing_until_the_mouse_is_really_dragged() {
        use canvas::Program;
        let overlay = EditOverlay {
            wall_edges: None, arc_grips: Vec::new(), arrows: Vec::new(), ways: Vec::new(), fading: Vec::new(), mesh: None, selected_sketch_line: None,
            picked: vec![false], points: vec![Vec3::new(0.0, 0.0, 0.5)], closed: false, lines: None,
            view_proj: Mat4::IDENTITY, ink: Color::BLACK, fill: Color::WHITE,
        };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(200.0, 200.0));
        let mut state = EditState::default();
        // the grip stands in the middle; the events come at (x, y)
        let mut send = |event: mouse::Event, x: f32, y: f32| {
            let action = overlay.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(Point::new(x, y)))?;
            action.into_inner().0
        };
        let moved = |x, y| mouse::Event::CursorMoved { position: Point::new(x, y) };
        let left = mouse::Button::Left;
        assert!(send(mouse::Event::ButtonPressed(left), 105.0, 100.0).is_some(), "the grip is taken");
        assert!(send(moved(106.0, 101.0), 106.0, 101.0).is_none(), "the shake of a click is no drag");
        assert!(send(mouse::Event::ButtonReleased(left), 106.0, 101.0).is_some(), "and is let go");
        // a real drag follows the cursor, also when it comes back near where it began
        assert!(send(mouse::Event::ButtonPressed(left), 105.0, 100.0).is_some());
        assert!(send(moved(120.0, 100.0), 120.0, 100.0).is_some(), "a drag moves it");
        assert!(send(moved(106.0, 100.0), 106.0, 100.0).is_some(), "a small one too, once it is under way");
    }

    #[test]
    fn a_system_whose_start_moves_keeps_its_openings_where_they_stand() {
        let opening = bim_core::Opening { along: 2.0, sill: 0.9, width: 1.2, height: 1.2, framing: None };
        let system = Shape::System(SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::new(0.6, 2.7), member: DVec2::new(0.038, 0.14), panel: 0.14, system_type: None, openings: vec![opening], breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 });
        // the start half a metre along the line: the window is that much nearer to it
        let Shape::System(moved) = with_points(&system, &[DVec3::new(0.5, 0.0, 0.0), DVec3::new(6.0, 0.0, 0.0)]) else { panic!("a system") };
        assert!((moved.openings[0].along - 1.5).abs() < 1e-12, "{}", moved.openings[0].along);
        // the end moved: it stays where it is
        let Shape::System(moved) = with_points(&system, &[DVec3::ZERO, DVec3::new(7.0, 0.0, 0.0)]) else { panic!("a system") };
        assert_eq!(moved.openings[0].along, 2.0);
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
            Shape::System(SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 }),
        ];
        for shape in shapes {
            let (points, _) = edit_points(&shape);
            assert_eq!(with_points(&shape, &points), shape);
        }
    }
}
