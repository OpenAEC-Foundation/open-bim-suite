//! The gizmo of a selection: three arrows, a square and rings at the middle of a group, or of
//! several elements picked together.
//!
//! - **A drag of an arrow** moves the selection along that axis, a drag of the square over the
//!   floor (in a section: in the plane of the drawing), by steps of 10 mm.
//! - **A click on an arrow** without a drag starts the move held to that axis: the cursor says how
//!   far, or a distance is typed; a click or Enter puts it down and Esc drops it.
//! - **A drag of a ring** turns the selection about that axis, by steps of a degree; a click on it
//!   starts the turn, which then follows the cursor or takes a typed angle. Everything turns about
//!   x, y or z: beams, columns and bars by themselves then run another way, anything else is
//!   tilted (see `bim_core::tilt`).
//! - **It stands at the middle, or at the origin of the group** when that was put elsewhere. While
//!   the origin itself is moved, the arrows and the square move it alone.
//! - **Each part can be left out** (see [`GizmoParts`]): the arrows, the square, each ring, or all.
//! - All are the Move and Rotate of the ribbon, so what is moved shows where it would come, what is joined
//!   follows, and it is one step to take back.

use crate::ext::modeller::*;
use crate::app::{App, Message};
use crate::transform::{Transform, TransformKind};
use glam::{DVec3, Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path};
use iced::{mouse, Color, Point, Rectangle, Size};

pub use crate::app::kinds::modeller::gizmo::{Gizmo, GizmoEvent, GizmoParts, GizmoSwitch, Part};

/// A move by the gizmo is rounded to this (metres).
const ROUND: f64 = 0.01;
/// How long the arrows are, how far beside one a press still takes it, and half the size of the
/// square in the middle (logical pixels).
const ARROW: f32 = 40.0;
pub(crate) const NEAR: f32 = 7.0;
const SQUARE: f32 = 4.0;
/// How large the rings are (logical pixels).
const RING: f32 = 52.0;

const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

/// The colours of the axes: x red, y green, z blue, as they are everywhere in the program.
const COLOURS: [Color; 3] = [Color::from_rgb8(214, 60, 52), Color::from_rgb8(56, 158, 72), Color::from_rgb8(52, 106, 214)];

/// Where `at` shows and the tips of the arrows from there along `ways`; none for one the view
/// looks along.
pub(crate) fn arrow_tips(at: Vec3, ways: &[Vec3], project: impl Fn(Vec3) -> Option<Point>) -> Option<(Point, Vec<Option<Point>>)> {
    let middle = project(at)?;
    // a metre along each way as it shows (less where that lies behind the eye), drawn at the
    // arrows' own length: the longest is whole, the others as much shorter as they are turned
    // from the view
    let shown = [1.0, 0.05].into_iter().map(|far| ways.iter().map(|w| project(at + *w * far).map(|p| p - middle)).collect::<Vec<_>>()).find(|all| all.iter().all(Option::is_some))?;
    let longest = shown.iter().flatten().map(|v| v.x.hypot(v.y)).fold(0.0f32, f32::max);
    let tips = shown.into_iter().map(|v| {
        let v = v?;
        let share = v.x.hypot(v.y) / longest;
        (longest > 1e-6 && share > 0.15).then(|| {
            let to = ARROW * share.max(0.5) / (share * longest);
            Point::new(middle.x + v.x * to, middle.y + v.y * to)
        })
    });
    Some((middle, tips.collect()))
}

/// Draws an arrow of the gizmo in the colour of axis `k`.
pub(crate) fn draw_arrow(frame: &mut Frame, middle: Point, tip: Point, k: usize, lit: bool) {
    let d = tip - middle;
    let length = d.x.hypot(d.y).max(1.0);
    let u = iced::Vector::new(d.x / length, d.y / length);
    let foot = Point::new(tip.x - u.x * 12.0, tip.y - u.y * 12.0);
    frame.stroke(&Path::line(middle, foot), canvas::Stroke::default().with_color(COLOURS[k]).with_width(if lit { 4.0 } else { 2.5 }));
    let head = Path::new(|p| {
        p.move_to(tip);
        p.line_to(Point::new(foot.x - u.y * 5.5, foot.y + u.x * 5.5));
        p.line_to(Point::new(foot.x + u.y * 5.5, foot.y - u.x * 5.5));
        p.close();
    });
    frame.fill(&head, COLOURS[k]);
}

#[easy_ext::ext(GizmoExt)]
pub impl App {
    /// The middle of the selected elements, when they are more than one (a group, or several
    /// picked together) and nothing else is under way.
    fn gizmo_at(&self) -> Option<DVec3> {
        let m = &self.modeller;
        if !m.in_modeller {
            return None;
        }
        if let Some(t) = m.transform.as_ref().filter(|_| m.gizmo.is_some()) {
            // a turn leaves its middle where it is
            if t.kind == TransformKind::Rotate {
                return t.points.first().copied();
            }
            return Some(m.cursor.or(t.points.first().copied())?);
        }
        // the origin of a group being moved
        if let Some(t) = m.transform.as_ref().filter(|t| t.origin.is_some()) {
            return t.points.first().copied();
        }
        let busy = m.transform.is_some() || m.grab.is_some() || m.edit.is_some() || m.tool.is_some() || m.sketch.is_some() || m.rebar_tool.is_some() || m.grid_tool || self.measure.tool.is_some();
        if busy || self.selected_modelled().len() < 2 {
            return None;
        }
        self.gizmo_middle()
    }

    /// The origin of the selected group when it was set, else the middle of what is selected.
    fn gizmo_middle(&self) -> Option<DVec3> {
        use crate::groups::GroupsExt;
        if let Some(at) = self.selected_group().and_then(|id| self.modeller.model.group(id)).and_then(|g| g.origin) {
            return Some(at);
        }
        let index = self.explode_index.as_deref()?;
        let mut all = crate::model::Bounds::empty();
        for item in self.sel.items() {
            let crate::selection::Pickable::Element(id) = item else { continue };
            if let Some(b) = index.element_unit(*id).and_then(|u| index.unit_bounds(u as u32)).filter(|b| b.is_valid()) {
                all.extend(b.min);
                all.extend(b.max);
            }
        }
        all.is_valid().then(|| Vec3::from_array(all.center()).as_dvec3())
    }

    /// What the gizmo's canvas says.
    fn gizmo_event(&mut self, event: GizmoEvent) {
        match event {
            GizmoEvent::Press(part) => {
                let Some(at) = self.gizmo_at() else { return };
                // the origin of a group: it goes along the arrow, the group stays
                if let Some(t) = self.modeller.transform.as_mut().filter(|t| t.origin.is_some()) {
                    if matches!(part, Part::Ring(_)) { return }
                    t.points = vec![at];
                    (self.modeller.cursor, self.modeller.snap_mark, self.modeller.gizmo) = (Some(at), None, Some(Gizmo { part }));
                    return;
                }
                // an arrow of a move under way: the move goes on from there along that arrow
                if self.modeller.gizmo.is_some() {
                    self.modeller.transform = None;
                }
                self.begin_transform(if matches!(part, Part::Ring(_)) { TransformKind::Rotate } else { TransformKind::Move });
                let Some(t) = self.modeller.transform.as_mut() else { return };
                if t.elements.is_empty() {
                    self.modeller.transform = None;
                    return;
                }
                t.points = vec![at];
                if let Part::Ring(k) = part {
                    t.upright = Some(AXES[k]);
                }
                // (a ring is turned from where the first drag finds the cursor)
                self.modeller.cursor = if matches!(part, Part::Ring(_)) { None } else { Some(at) };
                self.modeller.snap_mark = None;
                self.modeller.gizmo = Some(Gizmo { part });
            }
            GizmoEvent::Drag { x, y, width, height } => {
                self.gizmo_drag(x, y, width.max(1.0), height.max(1.0));
            }
            GizmoEvent::Release => {
                let Some(gizmo) = self.modeller.gizmo else { return };
                let Some(t) = self.modeller.transform.as_ref() else { return self.modeller.gizmo = None };
                if let Part::Ring(_) = gizmo.part {
                    self.modeller.gizmo = None;
                    let (Some(&[about, from]), Some(to)) = (t.points.first_chunk::<2>(), self.modeller.cursor) else { return };
                    // a click: the turn goes on as Rotate does, from its middle
                    if from.distance(to) < 1e-9 {
                        return;
                    }
                    if let Some(t) = self.modeller.transform.take() {
                        self.modeller.cursor = None;
                        self.finish_transform(Transform { points: vec![about, from, to], ..t });
                    }
                    return;
                }
                let (Some(&from), Some(to)) = (t.points.first(), self.modeller.cursor) else { return };
                if from == to {
                    // a click: the move waits for the cursor or a distance along the arrow
                    if gizmo.part == Part::Square {
                        (self.modeller.gizmo, self.modeller.transform) = (None, None);
                    }
                    return;
                }
                self.modeller.gizmo = None;
                if let Some(t) = self.modeller.transform.take() {
                    self.finish_transform(Transform { points: vec![from, to], ..t });
                }
            }
        }
    }

    /// The cursor is at (x, y) while the gizmo moves: how far along its axis, or over the plane.
    /// False when the gizmo moves nothing.
    fn gizmo_drag(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some(gizmo) = self.modeller.gizmo else { return false };
        let Some(from) = self.modeller.transform.as_ref().and_then(|t| t.points.first().copied()) else {
            self.modeller.gizmo = None;
            return false;
        };
        let round = |v: f64| (v / ROUND).round() * ROUND;
        let to = match gizmo.part {
            Part::Ring(k) => {
                let Some(p) = self.on_ring(AXES[k], from, x, y, width, height) else { return true };
                let Some(t) = self.modeller.transform.as_mut() else { return true };
                let Some(&start) = t.points.get(1) else {
                    t.points.push(p);
                    self.modeller.cursor = Some(p);
                    return true;
                };
                // whole degrees from where the ring was taken
                let (u, v) = crate::transform::plane_of(AXES[k]);
                let flat = |p: DVec3| glam::DVec2::new((p - from).dot(u), (p - from).dot(v));
                let (a, b) = (flat(start), flat(p));
                let degrees = a.angle_to(b).to_degrees().round();
                let turned = glam::DVec2::from_angle(degrees.to_radians()).rotate(a);
                Some(from + u * turned.x + v * turned.y)
            }
            Part::Arrow(k) => self.along_axis(AXES[k], from, x, y, width, height).map(|by| from + AXES[k] * round(by)),
            Part::Square => self.drag_plane_point(x, y, width, height, from).map(|p| from + DVec3::from_array((p - from).to_array().map(round))),
        };
        if let Some(to) = to {
            self.modeller.cursor = Some(to);
            self.modeller.snap_mark = None;
        }
        true
    }

    /// Where the ray under (x, y) goes through the plane of the ring about `axis` round `middle`,
    /// a metre from it; none when it looks along that plane.
    fn on_ring(&self, axis: DVec3, middle: DVec3, x: f32, y: f32, width: f32, height: f32) -> Option<DVec3> {
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let way = (inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - a).try_normalize()?;
        let into = way.dot(axis);
        if into.abs() < 1e-3 {
            return None;
        }
        let p = a + way * ((middle - a).dot(axis) / into);
        Some(middle + (p - middle).try_normalize()?)
    }

    /// How far along `axis` from `from` the ray under (x, y) passes nearest to it; none when it
    /// looks along the axis.
    fn along_axis(&self, axis: DVec3, from: DVec3, x: f32, y: f32, width: f32, height: f32) -> Option<f64> {
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let way = (inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - a).try_normalize()?;
        let (across, apart) = (axis.dot(way), from - a);
        let square = 1.0 - across * across;
        (square > 1e-3).then(|| (across * way.dot(apart) - axis.dot(apart)) / square)
    }

    /// The gizmo over the viewport; none when it is not shown.
    fn gizmo_overlay(&self, ink: Color) -> Option<GizmoOverlay> {
        let _timed = crate::frame_log::canvas("gizmo");
        let at = self.gizmo_at()?;
        let parts = self.gizmo_parts;
        let of_origin = self.modeller.transform.as_ref().is_some_and(|t| t.origin.is_some());
        if !parts.shown && !of_origin {
            return None;
        }
        // in a drawing a ring would show as a line but for the one square to it
        let spatial = !self.drawing_view_shown();
        let plan = self.shown_view().is_some_and(|v| self.document.plan(v).is_some());
        let across = self.upright_axis();
        let rings = [0, 1, 2].map(|k| !of_origin && parts.rings[k] && (spatial || (k == 2 && plan) || across.is_some_and(|a| a.dot(AXES[k]).abs() > 0.999)));
        Some(GizmoOverlay { rings, arrows: parts.arrows || of_origin, square: parts.square || of_origin, at: at.as_vec3(), held: self.modeller.gizmo, view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink })
    }
}

/// The arrows and the square, drawn over the viewport: they take the presses on them.
pub struct GizmoOverlay {
    pub at: Vec3,
    /// Which rings show: about x, y and z.
    pub rings: [bool; 3],
    pub arrows: bool,
    pub square: bool,
    /// The arrow or the square that moves now.
    pub held: Option<Gizmo>,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
}

#[derive(Default)]
pub struct GizmoState {
    dragging: bool,
    hover: Option<Part>,
}

impl GizmoOverlay {
    fn project(&self, size: Size, p: Vec3) -> Option<Point> {
        let c = self.view_proj.project_point3(p);
        (0.0..=1.0).contains(&c.z).then(|| Point::new((c.x + 1.0) / 2.0 * size.width, (1.0 - c.y) / 2.0 * size.height))
    }

    /// The middle and the tips of the arrows; none for an axis the view looks along.
    pub fn tips(&self, size: Size) -> Option<(Point, [Option<Point>; 3])> {
        let middle = self.project(size, self.at)?;
        let tips = arrow_tips(self.at, &AXES.map(|a| a.as_vec3()), |p| self.project(size, p)).filter(|_| self.arrows);
        Some((middle, tips.map_or([None; 3], |(_, tips)| [tips[0], tips[1], tips[2]])))
    }

    /// The ring about axis `k` on screen; empty when it does not show, or shows as a line.
    pub fn ring(&self, size: Size, k: usize) -> Vec<Point> {
        let Some(middle) = self.project(size, self.at).filter(|_| self.rings[k]) else { return Vec::new() };
        let per_metre = AXES.iter().filter_map(|a| self.project(size, self.at + a.as_vec3())).map(|p| p.distance(middle)).fold(0.0f32, f32::max);
        if per_metre < 1e-6 {
            return Vec::new();
        }
        let (u, v) = crate::transform::plane_of(AXES[k]);
        let radius = (RING / per_metre) as f64;
        let points: Option<Vec<Point>> = (0..=64).map(|i| {
            let (sin, cos) = (i as f64 / 64.0 * std::f64::consts::TAU).sin_cos();
            self.project(size, self.at + ((u * cos + v * sin) * radius).as_vec3())
        }).collect();
        points.unwrap_or_default()
    }

    /// What a press at `at` takes: the square, an arrow or a ring.
    fn hit(&self, size: Size, at: Point) -> Option<Part> {
        let (middle, tips) = self.tips(size)?;
        if self.square && (at.x - middle.x).abs() <= SQUARE + 2.0 && (at.y - middle.y).abs() <= SQUARE + 2.0 {
            return Some(Part::Square);
        }
        let near = crate::app::drawings::marks::near;
        let nearest = |parts: Vec<(Part, f32)>| parts.into_iter().filter(|(_, d)| *d <= NEAR).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(part, _)| part);
        // an arrow goes before the ring it crosses
        nearest(tips.iter().enumerate().filter_map(|(k, tip)| Some((Part::Arrow(k), near(middle, (*tip)?, at)))).collect()).or_else(|| {
            nearest((0..3).flat_map(|k| self.ring(size, k).windows(2).map(|w| (Part::Ring(k), near(w[0], w[1], at))).collect::<Vec<_>>()).collect())
        })
    }
}

impl canvas::Program<Message> for GizmoOverlay {
    type State = GizmoState;

    fn update(&self, state: &mut GizmoState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = cursor.position_in(bounds)?;
                if state.dragging {
                    return Some(canvas::Action::publish(Message::Gizmo(GizmoEvent::Drag { x: at.x, y: at.y, width: bounds.width, height: bounds.height })).and_capture());
                }
                let hover = self.hit(bounds.size(), at);
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let part = self.hit(bounds.size(), cursor.position_in(bounds)?)?;
                // the move under way is put down by the click itself
                if self.held.is_some() {
                    return None;
                }
                state.dragging = true;
                Some(canvas::Action::publish(Message::Gizmo(GizmoEvent::Press(part))).and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | iced::Event::Window(iced::window::Event::Unfocused) if state.dragging => {
                state.dragging = false;
                Some(canvas::Action::publish(Message::Gizmo(GizmoEvent::Release)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &GizmoState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("GizmoOverlay");
        let mut frame = Frame::new(renderer, bounds.size());
        let Some((middle, tips)) = self.tips(bounds.size()) else { return vec![frame.into_geometry()] };
        let lit = |part: Part| self.held.map_or(state.hover == Some(part), |g| g.part == part);
        for (k, colour) in COLOURS.iter().enumerate() {
            let ring = self.ring(bounds.size(), k);
            let Some((first, rest)) = ring.split_first() else { continue };
            let path = Path::new(|p| {
                p.move_to(*first);
                rest.iter().for_each(|q| p.line_to(*q));
            });
            frame.stroke(&path, canvas::Stroke::default().with_color(*colour).with_width(if lit(Part::Ring(k)) { 4.0 } else { 2.0 }));
        }
        for (k, tip) in tips.iter().enumerate() {
            if let Some(tip) = *tip {
                draw_arrow(&mut frame, middle, tip, k, lit(Part::Arrow(k)));
            }
        }
        if !self.square { return vec![frame.into_geometry()] }
        let square = Path::rectangle(Point::new(middle.x - SQUARE, middle.y - SQUARE), Size::new(2.0 * SQUARE, 2.0 * SQUARE));
        frame.fill(&square, Color { a: if lit(Part::Square) { 0.9 } else { 0.45 }, ..self.ink });
        frame.stroke(&square, canvas::Stroke::default().with_color(self.ink).with_width(1.5));
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &GizmoState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.dragging {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(bounds).and_then(|at| self.hit(bounds.size(), at)) {
            Some(_) if self.held.is_none() => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}
