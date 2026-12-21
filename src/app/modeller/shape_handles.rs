//! Vertical grips adjust one edge of a selected wall at a time. In plan the
//! ordinary axis grips remain available. A standing system has a top grip.

use crate::app::edit::{edit_points, Axis, Edit, EditOverlay, Grab};
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::DVec3;
use iced::Color;

/// The grip of the top comes after the two ends and the middle.
pub(in crate::app) const TOP_GRIP: usize = 3;
pub(in crate::app) const BASE_GRIP: usize = 4;
/// A top dragged to within this of a level (metres) goes to the level.
const LEVEL_SNAP: f64 = 0.1;
/// The top grip shows when it lies at least this far from the middle grip on screen (logical
/// pixels).
const APART_PIXELS: f32 = 14.0;

/// The base and the height of a wall or a standing system; `None` for anything else.
fn stands(shape: &Shape) -> Option<(f64, f64)> {
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) => Some((*base, *height)),
        Shape::System(s) if !s.lies() => Some((s.base, s.height)),
        _ => None,
    }
}

/// `shape` as high as `height`.
fn with_height(shape: &Shape, height: f64) -> Shape {
    let mut shape = shape.clone();
    match &mut shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { height: h, .. }, .. }) => *h = height,
        Shape::System(s) => s.height = height,
        _ => {}
    }
    shape
}

/// The middle of the top of a wall or a standing system (scene coordinates).
fn top_middle(shape: &Shape) -> Option<DVec3> {
    let (base, height) = stands(shape)?;
    let (ends, _) = edit_points(shape);
    let middle = (ends[0] + ends[1]) / 2.0;
    Some(DVec3::new(middle.x, middle.y, base + height))
}

impl App {
    /// The grip at the top of `shape` (the selected element's definition), where the viewport
    /// shows it apart from the middle grip.
    pub(in crate::app) fn height_grip(&self, shape: &Shape) -> Option<DVec3> {
        let top = top_middle(shape)?;
        let (base, _) = stands(shape)?;
        let (width, height) = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
        let (a, b) = (self.on_screen(DVec3::new(top.x, top.y, base), width, height)?, self.on_screen(top, width, height)?);
        ((a.0 - b.0).hypot(a.1 - b.1) >= APART_PIXELS).then_some(top)
    }

    /// Keep a distinct move grip halfway up the wall and a grip at its foot.
    pub(super) fn wall_grips(&self, shape: &Shape, points: &mut Vec<DVec3>) {
        let Some(top) = self.height_grip(shape) else { return };
        points.push(top);
        if matches!(shape, Shape::Planar(_)) {
            let foot = points[2];
            points[2] = (foot + top) * 0.5;
            points.push(foot);
        }
    }

    pub(in crate::app) fn begin_height_drag(&mut self, element: ElementId, index: usize) {
        let Some(shape) = self.modeller.model.get(element).map(|e| e.shape_in_project(&self.modeller.model.grid)) else { return };
        let Some(mut origin) = top_middle(&shape) else { return };
        let (from, _) = edit_points(&shape);
        if index == BASE_GRIP {
            origin.z = from[0].z;
        }
        let grab = Grab { from, origin, delta: DVec3::ZERO, axis: Some(Axis::Z), by_key: false, typed: String::new() };
        self.modeller.edit = Some(Edit { element, mesh: None, picked: vec![index], grab: Some(grab), grips: true });
        self.modeller.refusal = None;
    }

    pub(super) fn height_drag(&self) -> Option<(usize, f64)> {
        let edit = self.modeller.edit.as_ref().filter(|e| e.grips)?;
        let &[index @ (TOP_GRIP | BASE_GRIP)] = edit.picked.as_slice() else { return None };
        Some((index, edit.grab.as_ref()?.delta.z))
    }

    /// The base snaps to a nearby level without moving the top or changing its constraint.
    fn dragged_base(&self, base: f64, top: f64) -> f64 {
        self.document.levels().iter()
            .filter(|l| (l.elevation - base).abs() <= LEVEL_SNAP && l.elevation < top)
            .min_by(|a, b| (a.elevation - base).abs().total_cmp(&(b.elevation - base).abs()))
            .map_or(base, |l| l.elevation)
    }

    /// Height and optional level constraint after moving the top.
    fn dragged_top(&self, shape: &Shape, dz: f64) -> Option<(f64, Option<String>)> {
        let (base, height) = stands(shape)?;
        let top = base + height + dz;
        let level = self.document.levels().iter().filter(|l| (l.elevation - top).abs() <= LEVEL_SNAP && l.elevation > base).min_by(|a, b| (a.elevation - top).abs().total_cmp(&(b.elevation - top).abs()));
        Some(match level {
            Some(level) => (level.elevation - base, Some(level.path.clone())),
            None => (top - base, None),
        })
    }

    /// Puts a drag of the top grip down: the element takes its new height, if the kernel can make
    /// it. False when no such drag was under way.
    pub(in crate::app) fn put_height_down(&mut self) -> bool {
        let Some((index, dz)) = self.height_drag() else { return false };
        let edited = self.edited().map(|(e, s)| (e.clone(), s));
        self.modeller.edit = None;
        let Some((old, shape)) = edited.filter(|_| dz != 0.0) else { return true };
        let id = old.id;
        let grid = self.modeller.model.grid;
        let element = if index == BASE_GRIP {
            let mut changed = shape;
            let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, openings, .. }) = &mut changed else { return true };
            let top = *base + *height;
            let next = self.dragged_base(*base + dz, top);
            // Keep raised openings at their absolute sill. Doors stay on the base.
            for opening in openings.iter_mut().filter(|o| o.sill > 0.0) {
                opening.sill += *base - next;
            }
            *base = next;
            *height = top - next;
            old.reshaped(&grid, changed)
        } else {
            let Some((height, level)) = self.dragged_top(&shape, dz) else { return true };
            let mut element = old.reshaped(&grid, with_height(&shape, height));
            element.top = level.map(|level| bim_core::Top { level, offset: 0.0 });
            element
        };
        match self.modeller.model.replace(element) {
            Ok(()) => {
                self.modeller.refusal = None;
                self.joins_follow(&[id]);
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        true
    }

    /// Show the full proposed outline while dragging either edge.
    pub(in crate::app) fn height_drag_overlay(&self, ink: Color, fill: Color) -> Option<EditOverlay> {
        let (index, dz) = self.height_drag()?;
        let (_, shape) = self.edited()?;
        let (base, height) = stands(&shape)?;
        let (bottom, top) = if index == BASE_GRIP {
            (self.dragged_base(base + dz, base + height), base + height)
        } else {
            (base, base + self.dragged_top(&shape, dz)?.0)
        };
        let (ends, _) = edit_points(&shape);
        let a = ends[0].truncate().extend(bottom).as_vec3();
        let b = ends[1].truncate().extend(bottom).as_vec3();
        let c = ends[1].truncate().extend(top).as_vec3();
        let d = ends[0].truncate().extend(top).as_vec3();
        let mut points = vec![a, b, (a + b) * 0.5, (c + d) * 0.5];
        if matches!(shape, Shape::Planar(_)) {
            points.push(points[2]);
            points[2] = (a + c) * 0.5;
        }
        Some(EditOverlay {
            wall_edges: None,
            mesh: None,
            selected_sketch_line: None,
            picked: (0..points.len()).map(|i| i == index).collect(),
            points,
            closed: false,
            lines: Some(vec![[a,b], [b,c], [c,d], [d,a]]),
            view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
            ink,
            fill,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::modelling;
    use super::*;
    use crate::app::edit::EditEvent;
    use crate::app::Message;
    use glam::{DVec2, Vec3};

    /// A wall 4 m long and 3 m high on the ground, selected, seen from the front and above.
    fn wall_selected() -> (App, ElementId) {
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        // placing it is a step of its own, as it is when a tool places it
        app.keep_model_history();
        app.select_modelled(id);
        (app, id)
    }

    fn height_of(app: &App, id: ElementId) -> f64 {
        stands(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap().1
    }

    /// Drags the top grip to scene height `z` (above the wall's middle) and lets go.
    fn drag_top(app: &mut App, z: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(2.0, 0.0, z), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Press { index: TOP_GRIP, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    #[test]
    fn the_top_grip_shows_where_it_stands_apart_and_drags_the_height() {
        let (mut app, id) = wall_selected();
        // from straight above the top lies on the middle: three grips
        assert_eq!(app.grip_overlay(Color::BLACK, Color::WHITE).unwrap().points.len(), 3);
        // from the front: a fourth, at the middle of the top
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!(grips.points.len(), 5);
        assert_eq!(grips.lines, Some(vec![[grips.points[0], grips.points[1]]]));
        assert_eq!(grips.points[BASE_GRIP], Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(grips.points[2], Vec3::new(2.0, 0.0, 1.5));
        assert_eq!(grips.points[TOP_GRIP], Vec3::new(2.0, 0.0, 3.0));
        // dragged up to 3.5 m: the wall is that high, its base and its ends as they were
        drag_top(&mut app, 3.5);
        assert!((height_of(&app, id) - 3.5).abs() < 1e-9, "{}", height_of(&app, id));
        let (ends, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
        assert_eq!((ends[0], ends[1]), (DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        assert!(app.modeller.edit.is_none());
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
        // one step to take back
        let _ = app.update(Message::Undo);
        assert!((height_of(&app, id) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn base_drag_keeps_top_constraint_and_is_undoable() {
        let (mut app, id) = wall_selected();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let _ = app.document.add_level("Upper", 3.2);
        drag_top(&mut app, 3.2);
        let constraint = app.modeller.model.get(id).unwrap().top.clone();
        let p = app.handles_shown().unwrap()[BASE_GRIP].unwrap();
        assert_eq!(app.drag_handle(p, (p.0, p.1 + 6.0)), Some(BASE_GRIP));
        let e = app.modeller.model.get(id).unwrap();
        let (base, height) = stands(&e.shape_in_project(&app.modeller.model.grid)).unwrap();
        assert!((base + 0.6).abs() < 1e-6 && (base + height - 3.2).abs() < 1e-6);
        assert!(constraint.is_some());
        assert_eq!(e.top, constraint);
        let _ = app.update(Message::Undo);
        assert!((height_of(&app, id) - 3.2).abs() < 1e-6);
    }

    #[test]
    fn a_top_near_a_level_goes_to_it_and_a_height_refused_changes_nothing() {
        let (mut app, id) = wall_selected();
        let _ = app.document.add_level("Level 1", 2.8);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        // 2.76 m is within reach of the level at 2.8 m
        drag_top(&mut app, 2.76);
        assert!((height_of(&app, id) - 2.8).abs() < 1e-9, "{}", height_of(&app, id));
        // below its own base: refused, the wall as it was
        drag_top(&mut app, -1.0);
        assert!((height_of(&app, id) - 2.8).abs() < 1e-9);
        assert!(app.modeller.refusal.is_some());
        assert!(app.modeller.edit.is_none());
    }

    #[test]
    fn the_top_grip_takes_the_level_it_is_dropped_on_and_frees_the_top_elsewhere() {
        let (mut app, id) = wall_selected();
        let _ = app.document.add_level("Level 1", 2.8);
        let first = app.document.levels()[1].path.clone();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        // dropped near Level 1: the top reaches that level, and follows it
        drag_top(&mut app, 2.76);
        assert_eq!(app.modeller.model.get(id).unwrap().top, Some(bim_core::Top { level: first.clone(), offset: 0.0 }));
        app.set_level(&first, "Level 1", 3.1).unwrap();
        assert!((height_of(&app, id) - 3.1).abs() < 1e-9);
        // dropped away from any level: a height of its own
        app.select_modelled(id);
        drag_top(&mut app, 3.5);
        assert_eq!(app.modeller.model.get(id).unwrap().top, None);
        assert!((height_of(&app, id) - 3.5).abs() < 1e-9);
        // which a level's move then leaves alone
        app.set_level(&first, "Level 1", 3.2).unwrap();
        assert!((height_of(&app, id) - 3.5).abs() < 1e-9);
    }
}
