//! In 3D an orbit keeps the selection steady, then falls back to a marked pivot or the
//! surface under the pointer. With a section box on it turns about the point pressed on: the
//! middle of what is selected may well be cut away. Panning uses the depth under the pointer. The wheel moves
//! towards the point under the cursor at a speed that follows how far away it is, not the size of
//! the model, and still gets through a surface close by.
//!
//! What lies under the cursor is looked up once per gesture, never per mouse move: at the start
//! of a drag, and for the wheel when the cursor moved, the wheel rested a moment, the camera
//! changed otherwise or the eye passed the point. Only what is shown counts: the section box and
//! plane cut away what lies outside them, hidden elements are passed through. Where nothing lies
//! under the cursor, the point is in the middle of what the ray crosses of the section box (or
//! the model), else at the target's depth.
//!
//! A 2D drawing in the model (plan lines, contours, boundaries: line segments that lie flat at
//! one height) counts as a sheet at that height: the rectangle around its lines, the white space
//! between them included, is something to grab, orbit about and zoom to, as a surface is.

use crate::app::{face_at, App};
use crate::model::Model;
use crate::viewport::camera::{Camera, MIN_STEP};
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use iced::widget::canvas::{self, Frame, Path};
use iced::{mouse, Color, Point, Rectangle};
use web_time::{Duration, Instant};

/// How far the cursor may move (logical pixels) while the wheel turns before the point under it
/// is looked up again.
pub(crate) const WHEEL_SLOP: f32 = 3.0;
/// A wheel detent closes about 28% of the gap in perspective. Keeping the
/// gain on the exponent makes fractional touchpad deltas compose naturally.
const WHEEL_GAIN: f32 = 1.5;
/// Turned out quickly, one detent within this time after the other, the wheel takes larger steps:
/// up to twice as large, so that the whole model is back in view after a flick of it. Inwards
/// every step stays the same: a larger one would shoot past what is aimed at.
const WHEEL_QUICK: Duration = Duration::from_millis(120);
/// How long the wheel may rest before the point under the cursor is looked up again.
pub(crate) const WHEEL_PAUSE: Duration = Duration::from_millis(180);
/// The viewport height (logical pixels) at which a pixel of drag turns the view by the camera's
/// own rate; a taller viewport turns less a pixel, a smaller one more, so a drag across the
/// whole view turns as far on a phone as on a large screen (issue #324). Below 250 pixels it
/// turns no faster.
pub(crate) const REFERENCE_HEIGHT: f32 = 900.0;
/// How far apart in height the two ends of a segment, and two segments, may lie and still be
/// one level of 2D drawing: this share of the model's size.
pub(crate) const FLAT_SHARE: f32 = 1e-5;

/// What the navigation under way holds on to.
#[derive(Default)]
pub struct Navigation {
    /// The point (world) the drag under way orbits about, shown while it does.
    pub pivot: Option<Vec3>,
    /// The point (world) a double click or the menu marked: every orbit turns about it, and it
    /// stays shown, until a double click in empty space or the menu lets it go.
    pub marked: Option<Vec3>,
    /// The depth the drag under way pans at, and how fast: half as fast where it grabbed
    /// nothing, as that depth is a guess (issue #324, B).
    pub pan: Option<(f32, f32)>,
    /// The point the wheel moves towards, while the wheel keeps turning.
    pub wheel: Option<WheelAnchor>,
    /// The last detent the wheel turned out, and how many came quickly before it.
    pub spin: Option<(Instant, u32)>,
    /// The levels of 2D drawing of the model shown, found once per model.
    pub flat: Option<FlatLevels>,
    /// Where looking around holds the hidden cursor (viewport, logical pixels): a crosshair.
    pub held: Option<(f32, f32)>,
}

/// The levels of 2D drawing of a model (model space): per layer, the line segments that lie
/// flat at one height, as the rectangle around them at that height.
pub struct FlatLevels {
    pub model: u64,
    pub levels: Vec<FlatLevel>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlatLevel {
    pub layer: usize,
    pub z: f32,
    pub min: Vec2,
    pub max: Vec2,
}

impl FlatLevels {
    pub fn new(model: &Model) -> Self {
        let step = (model.bounds.radius() * FLAT_SHARE).max(f32::MIN_POSITIVE);
        // per layer and height: the rectangle so far and how many segments lie in it
        let mut found: HashMap<(usize, i64), (f32, Vec2, Vec2, usize)> = HashMap::new();
        for (l, layer) in model.layers.iter().enumerate() {
            let pos = &layer.positions;
            let at = |i: u32| pos.get(3 * i as usize..3 * i as usize + 3).map(|p| Vec3::new(p[0], p[1], p[2]));
            for pair in layer.lines.chunks_exact(2) {
                let (Some(a), Some(b)) = (at(pair[0]), at(pair[1])) else { continue };
                if (a.z - b.z).abs() > step {
                    continue;
                }
                let entry = found.entry((l, (a.z / step).round() as i64)).or_insert((a.z, Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY), 0));
                entry.1 = entry.1.min(a.truncate()).min(b.truncate());
                entry.2 = entry.2.max(a.truncate()).max(b.truncate());
                entry.3 += 1;
            }
        }
        // a lone segment, or segments along one line, make no sheet
        let mut levels: Vec<FlatLevel> = found
            .into_iter()
            .filter(|(_, (_, min, max, n))| *n >= 2 && (*max - *min).min_element() > step)
            .map(|((layer, _), (z, min, max, _))| FlatLevel { layer, z, min, max })
            .collect();
        levels.sort_by(|a, b| (a.layer, a.z).partial_cmp(&(b.layer, b.z)).unwrap_or(std::cmp::Ordering::Equal));
        Self { model: model.id, levels }
    }

    /// The nearest level the ray `origin + t·dir` (model space) meets ahead, among the visible
    /// layers and where `keep` (the section box) shows it: t and the point.
    pub fn hit(&self, origin: Vec3, dir: Vec3, visible: &[bool], keep: &dyn Fn(Vec3) -> bool) -> Option<(f32, Vec3)> {
        if dir.z.abs() < 1e-12 {
            return None;
        }
        self.levels
            .iter()
            .filter(|lv| visible.get(lv.layer).copied().unwrap_or(true))
            .filter_map(|lv| {
                let t = (lv.z - origin.z) / dir.z;
                let p = origin + dir * t;
                let inside = p.x >= lv.min.x && p.x <= lv.max.x && p.y >= lv.min.y && p.y <= lv.max.y;
                (t > 0.0 && inside && keep(p)).then_some((t, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

#[derive(Clone, Copy)]
pub struct WheelAnchor {
    /// Where the cursor was (viewport, logical pixels).
    pub at: (f32, f32),
    /// The point under it (world).
    pub point: Vec3,
    /// The least a step moves: a share of how far the point was when it was found.
    pub min: f32,
    /// The camera after the last step: another one means the view moved otherwise.
    pub camera: Camera,
    pub when: Instant,
}

impl App {
    /// A drawing view (not a 3D one) is shown: dragging it moves it, it does not turn.
    pub fn drawing_view_shown(&self) -> bool {
        self.active_plan.as_deref().is_some_and(|p| self.document.view_3d(p).is_none())
    }

    /// The centre of the selection in world space, including structural items and grids.
    fn selection_pivot(&self) -> Option<Vec3> {
        if self.drawing_view_shown() { return None; }
        if self.picked_grid.is_some() {
            let grids = &self.model.as_ref()?.project.grids;
            let mut bounds = crate::model::Bounds::empty();
            for index in self.grids_picked() {
                if let Some(line) = grids.get(index) {
                    line.points().into_iter().for_each(|p| bounds.extend(p));
                }
            }
            return bounds.is_valid().then(|| Vec3::from_array(bounds.center()));
        }
        self.selection_bounds().map(|b| Vec3::from_array(b.center()))
    }

    /// What an orbit turns about whatever the pointer is on. Never a point the section box cuts
    /// away: then the middle of the box.
    pub fn orbit_anchor(&self) -> Option<Vec3> {
        let Some(section) = self.active_section() else { return self.selection_pivot().or(self.nav.marked) };
        let marked = self.nav.marked.filter(|p| section.contains(*p));
        marked.or_else(|| self.selection_pivot().filter(|p| section.contains(*p))).or_else(|| Some(section.to_world((section.min + section.max) * 0.5)))
    }

    /// The point (world) the pointer is on with a section box on: the surface shown there or the
    /// cut through it, else the middle of what the ray crosses of the box. None beside the box.
    fn section_point(&mut self, x: f32, y: f32, width: f32, height: f32) -> Option<Vec3> {
        let section = self.active_section()?;
        let (origin, dir) = self.camera.ray((2.0 * x / width - 1.0, 1.0 - 2.0 * y / height), width / height);
        let from = section.to_local(origin);
        let (near, far) = ray_box(from, section.to_local(origin + dir) - from, section.min, section.max)?;
        let Some(point) = self.surface_at(x, y, width, height) else { return Some(origin + dir * (near.max(0.0) + far) * 0.5) };
        // seen from within, the element is cut open there: its cut face lies on the box
        let model = self.model.clone()?;
        let (eye, along, hit) = self.cast(&model, x, y, width, height);
        let inside = hit.and_then(|(l, t, s)| face_at(&model.layers[l], t, eye - s, along)).is_some_and(|(_, normal)| normal.dot(along) > 0.0);
        Some(if inside && self.section_fill && near > 0.0 { origin + dir * near } else { point })
    }

    /// Resolve the pivot once per gesture. Panning still uses the depth under the pointer.
    pub fn grab(&mut self, x: f32, y: f32, width: f32, height: f32, orbit: bool) {
        self.anim = None;
        let (width, height) = (width.max(1.0), height.max(1.0));
        if orbit && !self.drawing_view_shown() {
            let marked = self.nav.marked.filter(|p| self.active_section().is_some_and(|s| s.contains(*p)));
            if let Some(pivot) = marked.or_else(|| self.section_point(x, y, width, height)).or_else(|| self.orbit_anchor()) {
                self.nav.pivot = Some(pivot);
                self.nav.pan = None;
                self.nav.wheel = None;
                return;
            }
        }
        let hit = self.surface_at(x, y, width, height);
        let point = hit.unwrap_or_else(|| {
            let (origin, dir) = self.camera.ray((2.0 * x / width - 1.0, 1.0 - 2.0 * y / height), width / height);
            self.virtual_point(origin, dir)
        });
        let depth = (point - self.camera.eye()).dot(self.camera.forward());
        // not nearer than a few times the near plane (issue #324, B)
        self.nav.pan = Some((depth.max(self.camera.near() * 5.0), if hit.is_some() { 1.0 } else { 0.5 }));
        self.nav.pivot = (orbit && !self.drawing_view_shown()).then_some(point);
        self.nav.wheel = None;
    }

    /// A double click at (x, y): the surface there is the point to orbit about from now on, shown
    /// without moving the view; in empty space, every drag orbits about its own point again.
    pub fn mark_pivot(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.nav.marked = self.surface_at(x, y, width.max(1.0), height.max(1.0));
    }

    /// The menu's "pivot here" at (x, y) in the viewport: the surface there, or else the point
    /// the ray finds inside what is shown.
    pub fn place_pivot(&mut self, x: f32, y: f32) {
        let (width, height) = self.viewport_size;
        self.nav.marked = Some(self.nav_anchor_at(x, y, width, height));
    }

    /// The menu lets the marked pivot go.
    pub fn clear_pivot(&mut self) {
        self.nav.marked = None;
    }

    pub fn has_marked_pivot(&self) -> bool {
        self.nav.marked.is_some()
    }

    /// How far a pixel of drag turns, against the camera's own rate (`REFERENCE_HEIGHT`).
    pub(crate) fn turn_scale(&self) -> f32 {
        REFERENCE_HEIGHT / self.viewport_size.1.max(250.0)
    }

    pub fn look_drag(&mut self, dx: f32, dy: f32) {
        self.anim = None;
        let s = self.turn_scale();
        self.camera.look_around(dx * s, dy * s);
    }

    /// A click goes to a tool (measuring, modelling, a drawing view's tools, placing a plane):
    /// two quick clicks there are two clicks, not a double click marking the pivot.
    pub fn clicks_go_to_a_tool(&self) -> bool {
        let m = &self.modeller;
        m.grab.is_some()
            || m.sketch.is_some()
            || m.transform.is_some()
            || m.offset.is_some()
            || m.pair_edit.is_some()
            || m.grid_tool
            || m.tool.is_some()
            || m.edit.is_some()
            || self.measure.tool.is_some()
            || self.plane_picking
            || self.cloud_registering()
            || self.drawing_view_shown()
            || self.shown_view().is_some()
    }

    /// Looking around holds the cursor at (x, y): the crosshair shows there.
    pub fn hold(&mut self, x: f32, y: f32) {
        self.nav.held = Some((x, y));
    }

    /// The crosshair where looking around holds the cursor.
    pub fn crosshair_overlay(&self) -> Option<Crosshair> {
        self.nav.held.map(|(x, y)| Crosshair { at: Point::new(x, y) })
    }

    /// The drag ended.
    pub fn release(&mut self) {
        self.nav.pivot = None;
        self.nav.pan = None;
        self.nav.held = None;
    }

    /// Whether the view shown looks one way only: a floor plan, a section or an elevation. A drag
    /// that would turn it moves it instead, and it has no view cube.
    pub fn fixed_view(&self) -> bool {
        self.active_plan.as_deref().is_some_and(|p| self.document.plan(p).is_some() || self.document.section(p).is_some())
    }

    pub fn orbit_drag(&mut self, dx: f32, dy: f32) {
        if self.fixed_view() {
            return self.pan_drag(dx, dy, self.viewport_size.1.max(1.0));
        }
        self.anim = None;
        self.orbit_pixels(dx * self.turn_scale(), dy * self.turn_scale());
    }

    pub fn orbit_pixels(&mut self, dx: f32, dy: f32) {
        // The view cube has no surface grab event. Lock its pivot on the first delta.
        if self.nav.pivot.is_none() {
            self.nav.pivot = self.orbit_anchor();
        }
        match self.nav.pivot {
            Some(pivot) => self.camera.orbit_about(pivot, dx, dy),
            None => self.camera.orbit(dx, dy),
        }
    }

    pub fn pan_drag(&mut self, dx: f32, dy: f32, height: f32) {
        self.anim = None;
        match self.nav.pan {
            Some((depth, rate)) => self.camera.pan_at(dx * rate, dy * rate, height, depth),
            None => self.camera.pan(dx, dy, height),
        }
    }

    /// Wheel steps (positive = closer) at (x, y) in a viewport of width × height: towards the
    /// point under the cursor (a parallel view scales about it).
    pub fn wheel_zoom(&mut self, steps: f32, x: f32, y: f32, width: f32, height: f32) {
        // (a touchpad sends many small parts of a step: those are taken as they are)
        let out = steps <= -1.0;
        let now = Instant::now();
        let quick = self.nav.spin.filter(|(last, _)| out && now.saturating_duration_since(*last) < WHEEL_QUICK).map_or(0, |(_, n)| n + 1);
        self.nav.spin = out.then_some((now, quick));
        let gain = WHEEL_GAIN * (1.0 + 0.25 * quick.min(4) as f32);
        self.zoom_towards(steps.clamp(-32.0, 32.0) * gain, x, y, width, height);
    }

    /// Pinches already encode the change in fingertip spacing.
    pub fn zoom_towards(&mut self, steps: f32, x: f32, y: f32, width: f32, height: f32) {
        if steps == 0.0 || !steps.is_finite() {
            return;
        }
        self.anim = None;
        let (width, height) = (width.max(1.0), height.max(1.0));
        if self.camera.ortho {
            let ndc = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
            self.camera.zoom_at(steps, ndc, width / height);
            return;
        }
        let now = Instant::now();
        let kept = self.nav.wheel.filter(|w| {
            Camera { scene_radius: self.camera.scene_radius, ..w.camera } == self.camera && (w.at.0 - x).hypot(w.at.1 - y) <= WHEEL_SLOP && now.saturating_duration_since(w.when) < WHEEL_PAUSE
        });
        let (point, min) = match kept {
            Some(w) => (w.point, w.min),
            None => {
                let point = self.nav_anchor_at(x, y, width, height);
                (point, (point - self.camera.eye()).length() * MIN_STEP)
            }
        };
        let passed = self.camera.dolly_to(point, steps, min);
        // past the point, the next step looks what lies behind it
        self.nav.wheel = (!passed).then_some(WheelAnchor { at: (x, y), point, min, camera: self.camera, when: Instant::now() });
    }

    /// The point (world) to navigate about at (x, y): the surface shown there, else a point on
    /// the ray inside what is shown.
    pub(crate) fn nav_anchor_at(&mut self, x: f32, y: f32, width: f32, height: f32) -> Vec3 {
        let (width, height) = (width.max(1.0), height.max(1.0));
        if let Some(point) = self.surface_at(x, y, width, height) {
            return point;
        }
        let ndc = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let (origin, dir) = self.camera.ray(ndc, width / height);
        self.virtual_point(origin, dir)
    }

    /// The nearest point (world) of the model shown at (x, y): not cut away, not hidden.
    /// A level of 2D drawing counts as a sheet (`FlatLevels`): the nearer of it and the
    /// triangle hit is taken.
    pub(crate) fn surface_at(&mut self, x: f32, y: f32, width: f32, height: f32) -> Option<Vec3> {
        let model = self.model.clone()?;
        let (origin, dir, hit) = self.cast(&model, x, y, width, height);
        let along = |p: Vec3| (p - origin).dot(dir) / dir.length_squared().max(1e-20);
        let surface = hit.and_then(|(l, t, s)| face_at(&model.layers[l], t, origin - s, dir)).map(|(p, _)| p);
        let surface = hit.zip(surface).map(|((_, _, s), p)| (along(p + s), p + s));
        let mm = self.model_matrix();
        if self.nav.flat.as_ref().is_none_or(|f| f.model != model.id) {
            self.nav.flat = Some(FlatLevels::new(&model));
        }
        let shown = self.shown();
        let keep = |p: Vec3| shown(mm.transform_point3(p));
        let flat = self.nav.flat.as_ref().and_then(|f| f.hit(origin, dir, &self.visible, &keep));
        let nearest = match (surface, flat) {
            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
            (a, b) => a.or(b),
        };
        nearest.map(|(_, p)| mm.transform_point3(p))
    }

    /// Where the ray (world, `dir` a unit vector) meets nothing: the middle of the part of it
    /// inside the section box, or else the model's bounds; past them, at the target's depth.
    pub(crate) fn virtual_point(&self, origin: Vec3, dir: Vec3) -> Vec3 {
        let span = match self.active_section() {
            Some(s) => {
                let o = s.to_local(origin);
                ray_box(o, s.to_local(origin + dir) - o, s.min, s.max)
            }
            None => self.world_bounds().and_then(|b| ray_box(origin, dir, Vec3::from_array(b.min), Vec3::from_array(b.max))),
        };
        if let Some((near, far)) = span {
            return origin + dir * (near.max(0.0) + far) * 0.5;
        }
        let along = dir.dot(self.camera.forward()).max(0.1);
        origin + dir * (self.camera.distance / along)
    }

    /// The point a drag orbits about, while it does.
    pub fn pivot_overlay(&self) -> Option<PivotMark> {
        let at = self.nav.pivot.or(self.nav.marked)?;
        Some(PivotMark { at, camera: self.camera, fixed: self.nav.marked == Some(at) })
    }
}

/// Where the ray `origin + t·dir` enters and leaves the box from `min` to `max`, if it meets it
/// ahead of `origin` (slabs).
pub(crate) fn ray_box(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<(f32, f32)> {
    let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
    for i in 0..3 {
        if dir[i].abs() < 1e-12 {
            if origin[i] < min[i] || origin[i] > max[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((min[i] - origin[i]) / dir[i], (max[i] - origin[i]) / dir[i]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (far >= near.max(0.0)).then_some((near, far))
}

/// The orbit anchor, with a centre distinct from the modelling cursor.
pub struct PivotMark {
    pub at: Vec3,
    pub camera: Camera,
    /// The pivot was marked (double click, menu) and stays.
    pub fixed: bool,
}

/// Project a small tripod in model space. Its radius is measured in logical pixels
/// at the anchor depth. Projecting the endpoints preserves foreshortening.
fn tripod(matrix: glam::Mat4, at: Vec3, size: iced::Size, radius: f32) -> Option<(Point, [(Point, Color, f32); 3])> {
    let clip = matrix * at.extend(1.);
    if !clip.is_finite() || clip.w <= 0. || clip.z < 0. || clip.z > clip.w { return None; }
    let project = |v: glam::Vec4| Point::new(
        (1. + v.x / v.w) * size.width * 0.5,
        (1. - v.y / v.w) * size.height * 0.5,
    );
    let middle = project(clip);
    let scale = 2. * radius * clip.w / (size.height.max(1.) * matrix.row(1).truncate().length());
    let mut arms = [
        (Vec3::X, Color::from_rgb8(221, 51, 52)),
        (Vec3::Y, Color::from_rgb8(17, 157, 83)),
        (Vec3::Z, Color::from_rgb8(32, 112, 232)),
    ].map(|(axis, color)| {
        let delta = matrix * (axis * scale).extend(0.);
        let tip = clip + delta;
        let end = if tip.w > 0. { project(tip) } else { middle };
        (end, color, delta.z)
    });
    arms.sort_by(|a, b| b.2.total_cmp(&a.2));
    Some((middle, arms))
}

/// Draw over the scene with a contrasting rim on both light and dark surfaces.
pub fn draw_tripod(frame: &mut Frame, matrix: glam::Mat4, at: Vec3, radius: f32) -> Option<Point> {
    let (middle, arms) = tripod(matrix, at, frame.size(), radius)?;
    let ink = Color::from_rgb8(28, 35, 48);
    for (tip, color, _) in arms {
        if middle.distance(tip) < 7. { continue; }
        let arm = Path::line(middle, tip);
        for (tint, width) in [(Color::WHITE, 5.), (color, 2.6)] {
            frame.stroke(&arm, canvas::Stroke::default().with_color(tint).with_width(width));
        }
        frame.fill(&Path::circle(tip, 5.3), Color::WHITE);
        frame.fill(&Path::circle(tip, 4.2), ink);
        frame.fill(&Path::circle(tip, 3.5), color);
        frame.fill(&Path::circle(Point::new(tip.x - 1., tip.y - 1.), 1.), Color::WHITE);
    }
    Some(middle)
}

impl<M> canvas::Program<M> for PivotMark {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("PivotMark");
        let mut frame = Frame::new(renderer, bounds.size());
        let view_proj = self.camera.view_proj(bounds.width / bounds.height.max(1.0));
        if let Some(middle) = draw_tripod(&mut frame, view_proj, self.at, 32.) {
            frame.fill(&Path::circle(middle, 7.), Color::WHITE);
            frame.fill(&Path::circle(middle, 5.5), Color::from_rgb8(28, 35, 48));
            frame.fill(&Path::circle(middle, 3.5), if self.fixed { Color::WHITE } else { Color::from_rgb8(255, 158, 30) });
        }
        vec![frame.into_geometry()]
    }
}

/// Where looking around holds the hidden cursor, as a game shows it: a horizontal and a vertical
/// stroke with an open middle, white with a dark edge so it shows on light and dark alike.
pub struct Crosshair {
    pub at: Point,
}

/// The open middle of the crosshair and the length of its strokes (logical pixels).
pub(crate) const CROSS_GAP: f32 = 4.0;
pub(crate) const CROSS_ARM: f32 = 9.0;

impl<M> canvas::Program<M> for Crosshair {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("Crosshair");
        let mut frame = Frame::new(renderer, bounds.size());
        let c = self.at;
        let arms = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].map(|(dx, dy): (f32, f32)| {
            Path::line(Point::new(c.x + dx * CROSS_GAP, c.y + dy * CROSS_GAP), Point::new(c.x + dx * (CROSS_GAP + CROSS_ARM), c.y + dy * (CROSS_GAP + CROSS_ARM)))
        });
        for arm in &arms {
            frame.stroke(arm, canvas::Stroke::default().with_color(Color::from_rgba8(0, 0, 0, 0.75)).with_width(4.0));
        }
        for arm in &arms {
            frame.stroke(arm, canvas::Stroke::default().with_color(Color::WHITE).with_width(2.0));
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    use crate::model::{Layer, Model};

    #[test]
    fn cursor_arms_turn_with_the_view_and_keep_their_size_on_zoom() {
        let mut camera = Camera::default();
        camera.target = Vec3::ZERO;
        let size = iced::Size::new(1000., 800.);
        for ortho in [true, false] {
            camera.ortho = ortho;
            for distance in [3., 1000.] {
                camera.distance = distance;
                for yaw in [0., 1.2, 3.5] {
                    camera.yaw = yaw;
                    camera.pitch = 0.35;
                    let matrix = camera.view_proj(1.25);
                    let (p, tips) = tripod(matrix, Vec3::ZERO, size, 36.).unwrap();
                    assert!(p.distance(Point::new(500., 400.)) < 0.01);
                    assert!(tips.iter().all(|(tip, _, _)| p.distance(*tip) < 38.));
                    let blue = tips.iter().find(|(_, c, _)| c.b > c.r && c.b > c.g).unwrap().0;
                    assert!(blue.y < p.y - 32. && (blue.x - p.x).abs() < 0.01);
                    let red = tips.iter().find(|(_, c, _)| c.r > c.g && c.r > c.b).unwrap().0;
                    assert!(((red.x - p.x) + 36. * yaw.sin()).abs() < 1.);
                }
            }
        }
    }

    #[test]
    fn a_lone_line_or_a_slanted_one_makes_no_sheet() {
        let layer = Layer {
            name: "Lines".into(),
            positions: vec![0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 10.0, 5.0],
            lines: vec![0, 1, 1, 2, 3, 4],
            ..Layer::default()
        };
        let levels = FlatLevels::new(&Model::new("lines.dxf".into(), "DXF", vec![layer]));
        assert!(levels.levels.is_empty(), "{:?}", levels.levels);
    }

    #[test]
    fn a_ray_meets_a_box_ahead_only() {
        let (min, max) = (Vec3::ZERO, Vec3::ONE);
        assert_eq!(ray_box(Vec3::new(-1.0, 0.5, 0.5), Vec3::X, min, max), Some((1.0, 2.0)));
        assert_eq!(ray_box(Vec3::new(2.0, 0.5, 0.5), Vec3::X, min, max), None);
        // from inside: it leaves ahead
        assert_eq!(ray_box(Vec3::splat(0.5), Vec3::Z, min, max), Some((-0.5, 0.5)));
    }
}
