//! Shape handles of a wall and of a standing system: besides the grips at its ends and its
//! middle (`crate::grips`), a selected one has a grip at the middle of its top and one at the
//! middle of its foot.
//!
//! - **Dragging the top** up or down changes the element's height; its base stays. The drag runs
//!   along the vertical through the grip and is rounded as other moves are. A top that comes
//!   within [`LEVEL_SNAP`] of a level goes to that level and reaches it from then on (it follows
//!   the level); dropped elsewhere the height is the element's own.
//! - **Dragging the foot** moves the base; the top stays where it is. A foot that comes within
//!   [`LEVEL_SNAP`] of a level goes to that level.
//! - **Where they show.** Only where they can be told apart: seen from straight above they lie on
//!   one point of the screen with the middle grip, and both are left out. Where they show, the
//!   middle grip (which moves the whole element) stands at half the height, between the two.
//! - **When it is put down** the kernel makes the element at its new height, with its corners and
//!   joins; a height it refuses leaves the element as it was and the banner says why. What lies
//!   in its face stays where it stands: its doors and windows, the lines of a curtain wall's own
//!   grid; the slope of a head that is drawn goes up and down with it.
//! - **How they look.** The top, the foot and the ends are arrows that point the way they are
//!   dragged; the middle, which moves the whole element, is a square.

use crate::ext::modeller::*;
use crate::edit::{edit_points, Axis, Edit, EditOverlay, Grab};
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::DVec3;
use iced::Color;

/// The grip of the top comes after the two ends and the middle.
pub const TOP_GRIP: usize = 3;
/// The grip of the foot comes after that of the top.
pub const BASE_GRIP: usize = 4;
/// A top dragged to within this of a level (metres) goes to the level.
const LEVEL_SNAP: f64 = 0.1;
/// The top grip shows when it lies at least this far from the middle grip on screen (logical
/// pixels).
const APART_PIXELS: f32 = 14.0;

/// The base and the height of a wall or a standing system; `None` for anything else.
pub fn stands(shape: &Shape) -> Option<(f64, f64)> {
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
        Shape::System(s) => *s = s.on_face(s.start, s.end, s.base, height),
        _ => {}
    }
    shape
}

/// `shape` with its base moved to `base`, its top and what is in its face where they were.
fn with_base(shape: &Shape, base: f64) -> Shape {
    let Some((old, height)) = stands(shape) else { return shape.clone() };
    let mut shape = shape.clone();
    match &mut shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { base: b, height: h, .. }, openings, .. }) => {
            (*b, *h) = (base, old + height - base);
            for o in openings.iter_mut() {
                *o = o.on_face(glam::DVec2::new(0.0, base - old));
            }
        }
        Shape::System(s) => *s = s.on_face(s.start, s.end, base, old + height - base),
        _ => {}
    }
    shape
}

/// The face of a wall or a standing system between the ends `a` and `b` at its foot, `height`
/// high: its four edges, as a move under way shows them.
pub(crate) fn face_lines(a: DVec3, b: DVec3, height: f64) -> Vec<[glam::Vec3; 2]> {
    let up = DVec3::Z * height;
    let ring = [a, b, b + up, a + up].map(|p| p.as_vec3());
    (0..4).map(|i| [ring[i], ring[(i + 1) % 4]]).collect()
}

/// The arrows of the grips of an element from `points[0]` to `points[1]`: at each end away from
/// the other, and at the top and the foot, where those show, up and down.
pub(crate) fn arrows(points: &[DVec3]) -> Vec<(usize, glam::Vec3)> {
    let out = (points[1] - points[0]).normalize_or_zero().as_vec3();
    let mut arrows = vec![(0, -out), (1, out)];
    if points.len() > BASE_GRIP {
        arrows.extend([(TOP_GRIP, glam::Vec3::Z), (BASE_GRIP, glam::Vec3::NEG_Z)]);
    }
    arrows
}

/// The middle of the top of a wall or a standing system (scene coordinates).
fn top_middle(shape: &Shape) -> Option<DVec3> {
    let (base, height) = stands(shape)?;
    let (ends, _) = edit_points(shape);
    let middle = (ends[0] + ends[1]) / 2.0;
    Some(DVec3::new(middle.x, middle.y, base + height))
}

#[easy_ext::ext(ShapeHandlesExt)]
pub impl App {
    /// The grip at the top of `shape` (the selected element's definition), where the viewport
    /// shows it apart from the middle grip.
    fn height_grip(&self, shape: &Shape) -> Option<DVec3> {
        let top = top_middle(shape)?;
        let (base, _) = stands(shape)?;
        let (width, height) = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
        let (a, b) = (self.on_screen(DVec3::new(top.x, top.y, base), width, height)?, self.on_screen(top, width, height)?);
        ((a.0 - b.0).hypot(a.1 - b.1) >= APART_PIXELS).then_some(top)
    }

    /// The grips of the top, the foot and the middle of `shape` where the top grip shows: the
    /// middle at half the height, so the three stand apart.
    fn standing_grips(&self, shape: &Shape) -> Option<[DVec3; 3]> {
        let top = self.height_grip(shape)?;
        let (base, height) = stands(shape)?;
        Some([DVec3::new(top.x, top.y, base + height / 2.0), top, DVec3::new(top.x, top.y, base)])
    }

    /// A press on the top grip of selected element `element`: a drag of its height begins, along
    /// the vertical.
    fn begin_height_drag(&mut self, element: ElementId) {
        self.begin_stand_drag(element, false)
    }

    /// A press on the grip of the top (or, `foot`, of the foot) of `element`: a drag along the
    /// vertical begins.
    fn begin_stand_drag(&mut self, element: ElementId, foot: bool) {
        let Some(shape) = self.modeller.model.get(element).map(|e| e.shape_in_project(&self.modeller.model.grid)) else { return };
        let Some(mut top) = top_middle(&shape) else { return };
        if foot {
            top.z = stands(&shape).map_or(top.z, |(base, _)| base);
        }
        let (from, _) = edit_points(&shape);
        // no point picked: the element's points stay, only how far the top went is kept
        self.modeller.edit = Some(Edit { element, mesh: None, picked: Vec::new(), grab: Some(Grab { from, origin: top, delta: DVec3::ZERO, axis: Some(Axis::Z), way: None, by_key: false, typed: String::new(), base: Default::default() }), grips: true, ends: false });
        self.modeller.refusal = None;
    }

    /// How far a drag of the top grip under way has moved the top; `None` when no such drag is.
    fn height_drag(&self) -> Option<f64> {
        let edit = self.modeller.edit.as_ref().filter(|e| e.grips && e.picked.is_empty())?;
        let grab = edit.grab.as_ref().filter(|g| g.axis == Some(Axis::Z))?;
        Some(grab.delta.z)
    }

    /// Whether the drag under way is of the foot grip (it began at the element's base).
    fn foot_dragged(&self) -> bool {
        let origin = self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()).map(|g| g.origin.z);
        let base = self.edited().and_then(|(_, s)| stands(&s)).map(|(base, height)| (base, height));
        matches!((origin, base), (Some(z), Some((base, height))) if height > 0.0 && (z - base).abs() < (z - base - height).abs())
    }

    /// The base the element gets with its foot dragged by `dz`: on a level when it comes near one.
    fn dragged_base(&self, shape: &Shape, dz: f64) -> Option<f64> {
        let (base, height) = stands(shape)?;
        let foot = base + dz;
        let level = self.document.levels().iter().filter(|l| (l.elevation - foot).abs() <= LEVEL_SNAP && l.elevation < base + height).min_by(|a, b| (a.elevation - foot).abs().total_cmp(&(b.elevation - foot).abs()));
        Some(level.map_or(foot, |l| l.elevation))
    }

    /// The height the dragged element gets: its own and how far the top went, its top on a level
    /// when it comes near one.
    fn dragged_height(&self, shape: &Shape, dz: f64) -> Option<f64> {
        self.dragged_top(shape, dz).map(|(height, _)| height)
    }

    /// As [`App::dragged_height`], with the level the top came to (its path), if it came to one.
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
    fn put_height_down(&mut self) -> bool {
        let Some(dz) = self.height_drag() else { return false };
        let foot = self.foot_dragged();
        let edited = self.edited().map(|(e, s)| (e.clone(), s));
        self.modeller.edit = None;
        let Some((old, shape)) = edited.filter(|_| dz != 0.0) else { return true };
        let id = old.id;
        let grid = self.modeller.model.grid;
        let element = if foot {
            // the foot moved: the base is new, the top (and what it follows) as it was
            let Some(base) = self.dragged_base(&shape, dz) else { return true };
            old.reshaped(&grid, with_base(&shape, base))
        } else {
            let Some((height, level)) = self.dragged_top(&shape, dz) else { return true };
            let mut element = old.reshaped(&grid, with_height(&shape, height));
            // dropped on a level its top reaches that level from now on; elsewhere its height is its own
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

    /// The grips while the top grip is dragged: the ends and the middle where they are, the top
    /// where the drag has it. `None` when no such drag is under way.
    fn height_drag_overlay(&self, ink: Color, fill: Color) -> Option<EditOverlay> {
        let dz = self.height_drag()?;
        let (_, shape) = self.edited()?;
        let (base, height) = stands(&shape)?;
        let (mut points, _) = edit_points(&shape);
        let middle = (points[0] + points[1]) / 2.0;
        let foot = self.foot_dragged();
        let (low, high) = if foot { (self.dragged_base(&shape, dz)?, base + height) } else { (base, base + self.dragged_height(&shape, dz)?) };
        points.push(DVec3::new(middle.x, middle.y, (low + high) / 2.0));
        points.push(DVec3::new(middle.x, middle.y, high));
        points.push(DVec3::new(middle.x, middle.y, low));
        let held = if foot { BASE_GRIP } else { TOP_GRIP };
        Some(EditOverlay {
            mesh: None,
            wall_edges: None, arc_grips: Vec::new(), arrows: arrows(&points), ways: Vec::new(), fading: Vec::new(),
            selected_sketch_line: None,
            picked: (0..points.len()).map(|i| i == held).collect(),
            // the face it gets
            lines: Some(face_lines(points[0].with_z(low), points[1].with_z(low), high - low)),
            points: points.iter().map(|p| p.as_vec3()).collect(),
            closed: false,
            view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
            ink,
            fill,
        })
    }
}
