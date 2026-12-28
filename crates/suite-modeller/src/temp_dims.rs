//! Temporary dimensions, as in the reference modeller: a selected wall (or standing system) shows how far it stands
//! from what runs beside it, and a value typed there moves the wall.
//!
//! - **What is measured.** From the wall's axis, square to it, to the nearest parallel line on
//!   either side: the axis of another wall or standing system that the wall's middle lies
//!   beside, or a grid line. At most one dimension to each side.
//! - **How it shows.** A line from the middle of the wall to the foot on the other line, with a
//!   field holding the distance in metres.
//! - **Typing a value** and Enter moves the selected wall, square to itself, until it stands that
//!   far from the other line; what it is measured to stays. The walls joined to it follow, as
//!   when its middle grip is dragged. It is one step to take back; what the kernel refuses moves
//!   nothing and the banner says why.
//! - **Length and height.** Besides those, the wall shows its length (along its axis, from its start
//!   to its end) and, where its top handle shows (not from straight above), its height, upright
//!   at its start. Typing a length moves the end along the wall's own direction, as dragging the
//!   end grip would; typing a height gives it that height, as dragging the top handle does (a top
//!   that lands on a level follows it).
//! - **A grid line of a curtain wall** that is picked shows how far it is from its neighbours in
//!   place of those; typing either moves the line.
//! - They show with the Select tool, outside edit mode and sketches, while nothing is dragged.

use crate::ext::modeller::*;
use crate::edit::{edit_points, Edit};
use crate::app::{App, Message};
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3, Mat4, Vec3};
use openaec_ui::design::a11y;
use iced::widget::canvas::{self, Frame, Path};
use iced::widget::{container, stack, text_input};
use iced::{mouse, Color, Element, Fill, Padding, Point, Rectangle};

/// Lines run parallel when the sine of the angle between them is at most this.
const PARALLEL: f64 = 0.01;
/// A wall is measured to another when its middle lies beside that one, or this far past its end
/// (metres).
const BESIDE: f64 = 0.5;
/// The width of a dimension's field (logical pixels).
const FIELD: f32 = 64.0;

pub use crate::app::kinds::modeller::temp_dims::{TempDim, TempDimKind};

pub use crate::app::kinds::modeller::temp_dims::TempDimMessage;

fn dimension_id(index: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("temporary-dimension-{index}"))
}

/// The axis of a wall or a standing system in plan, and its base; `None` for anything else.
fn axis(shape: &Shape) -> Option<(DVec2, DVec2, f64)> {
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => Some((*start, *end, *base)),
        Shape::System(s) if !s.lies() => Some((s.start, s.end, s.base)),
        _ => None,
    }
}

#[easy_ext::ext(TempDimsExt)]
pub impl App {
    /// The wall whose temporary dimensions show: the one element with grips, when nothing of it
    /// is being dragged and no move or copy waits for a point, which a field would lie over.
    fn temp_dimmed(&self) -> Option<ElementId> {
        if !self.modeller.in_modeller || self.modeller.slab_drag.is_some() || self.modeller.transform.is_some() {
            return None;
        }
        self.gripped()
    }

    /// The temporary dimensions of the selected wall: to the nearest parallel line on its left,
    /// then on its right, where there is one.
    fn temp_dims(&self) -> Vec<TempDim> {
        let Some(id) = self.temp_dimmed() else { return Vec::new() };
        // a line of a curtain wall picked: how far it is from its neighbours
        if self.picked_curtain_part().is_some() {
            return self.curtain_line_bays().map_or_else(Vec::new, |bays| [true, false].into_iter().zip(bays).map(|(before, (from, to))| TempDim { kind: TempDimKind::Bay(before), from, to, distance: from.distance(to), toward: DVec2::ZERO }).collect());
        }
        let grid = self.modeller.model.grid;
        let Some((a, b, base)) = self.modeller.model.get(id).and_then(|e| axis(&e.shape_in_project(&grid))) else { return Vec::new() };
        let Some(along) = (b - a).try_normalize() else { return Vec::new() };
        let (left, middle) = (along.perp(), (a + b) / 2.0);
        // how far to the left of the wall's middle each parallel line runs
        let mut offsets: Vec<f64> = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.id != id) {
            let Some((c, d, _)) = axis(&e.shape_in_project(&grid)) else { continue };
            let Some(theirs) = (d - c).try_normalize() else { continue };
            let beside = (middle - c).dot(theirs);
            if along.perp_dot(theirs).abs() <= PARALLEL && beside >= -BESIDE && beside <= c.distance(d) + BESIDE {
                offsets.push((c - middle).dot(left));
            }
        }
        for g in self.modeller.model.grids().iter().filter(|g| !g.course().is_curved()) {
            if (g.end - g.start).try_normalize().is_some_and(|theirs| along.perp_dot(theirs).abs() <= PARALLEL) {
                offsets.push((g.start - middle).dot(left));
            }
        }
        let nearest = |side: f64| offsets.iter().copied().filter(|s| s * side > 1e-6).min_by(|x, y| x.abs().total_cmp(&y.abs()));
        let mut dims: Vec<TempDim> = [1.0, -1.0]
            .into_iter()
            .filter_map(|side| {
                let s = nearest(side)?;
                Some(TempDim { kind: TempDimKind::Distance, from: middle.extend(base), to: (middle + left * s).extend(base), distance: s.abs(), toward: left * side })
            })
            .collect();
        // its length along its axis, and its height upright at its start where the top handle shows
        let length = a.distance(b);
        dims.push(TempDim { kind: TempDimKind::Length, from: a.extend(base), to: b.extend(base), distance: length, toward: along });
        let shape = self.modeller.model.get(id).map(|e| e.shape_in_project(&grid));
        if let Some((height, true)) = shape.as_ref().and_then(|s| Some((crate::shape_handles::stands(s)?.1, self.height_grip(s).is_some()))) {
            dims.push(TempDim { kind: TempDimKind::Height, from: a.extend(base), to: a.extend(base + height), distance: height, toward: DVec2::ZERO });
        }
        dims
    }

    /// Gives temporary dimension `index` the value `distance` (metres): a distance moves the
    /// selected wall square to itself until it stands that far from the line measured to; a length
    /// moves its end along its direction; a height gives it that height. False when there is no
    /// such dimension or the value is below zero.
    fn set_temp_dim(&mut self, index: usize, distance: f64) -> bool {
        let (Some(element), Some(dim)) = (self.temp_dimmed(), self.temp_dims().get(index).copied()) else { return false };
        if distance < 0.0 {
            return false;
        }
        let Some(shape) = self.modeller.model.get(element).map(|e| e.shape_in_project(&self.modeller.model.grid)) else { return false };
        match dim.kind {
            TempDimKind::Distance => {}
            TempDimKind::Bay(before) => {
                self.set_curtain_bay(before, distance);
                return true;
            }
            TempDimKind::Length => {
                let (points, _) = edit_points(&shape);
                let mut moved: Vec<DVec3> = points.to_vec();
                moved[1] = points[0] + (points[1] - points[0]).normalize_or_zero() * distance;
                // as the end grip dragged along the wall: only this wall changes, the kernel recuts the joins
                self.modeller.edit = Some(Edit { element, mesh: None, picked: vec![1], grab: None, grips: true, ends: false });
                self.put_grip_down(moved.clone(), moved[1] != points[1]);
                return true;
            }
            TempDimKind::Height => {
                // as the top handle dragged to that height: a top near a level goes to the level
                self.begin_height_drag(element);
                if let Some(grab) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
                    grab.delta.z = distance - dim.distance;
                }
                self.put_height_down();
                return true;
            }
        }
        let step = (dim.toward * (dim.distance - distance)).extend(0.0);
        let (points, _) = edit_points(&shape);
        let moved: Vec<DVec3> = points.iter().map(|p| *p + step).collect();
        // as the middle grip dragged that far: the walls joined to it follow
        self.modeller.edit = Some(Edit { element, mesh: None, picked: vec![0, 1], grab: None, grips: true, ends: false });
        self.put_grip_down(moved, step != DVec3::ZERO);
        true
    }

    /// A temporary dimension's field was typed in, or Enter pressed there.
    fn temp_dim_message(&mut self, message: TempDimMessage) -> iced::Task<Message> {
        match message {
            TempDimMessage::Select(index) => {
                let id = dimension_id(index);
                return iced::widget::operation::focus(id.clone()).chain(iced::widget::operation::select_all(id));
            }
            TempDimMessage::Typed(index, text) => self.modeller.temp_dim = self.temp_dimmed().map(|id| (id, index, text)),
            TempDimMessage::Apply(index) => {
                let typed = self.modeller.temp_dim.take().filter(|(id, i, _)| *i == index && self.temp_dimmed() == Some(*id));
                if let Some(value) = typed.and_then(|(.., text)| crate::document::parse_elevation(&text)) {
                    self.set_temp_dim(index, value);
                }
            }
        }
        iced::Task::none()
    }

    /// Esc while a value is typed: what was typed goes. False when nothing was, or for a wall that
    /// is no longer the one selected.
    fn temp_dim_escape(&mut self) -> bool {
        self.modeller.temp_dim.take().is_some_and(|(id, ..)| self.temp_dimmed() == Some(id))
    }

    /// The lines of the temporary dimensions over the viewport.
    fn temp_dim_marks(&self, ink: Color) -> Option<TempDimMarks> {
        if !self.annotates { return None; }
        let dims = self.temp_dims();
        (!dims.is_empty()).then(|| TempDimMarks { lines: dims.iter().map(|d| [d.from.as_vec3(), d.to.as_vec3()]).collect(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink })
    }

    /// The fields of the temporary dimensions, each at the middle of its line: the distance, to
    /// type another over.
    fn temp_dim_fields(&self, _p: Palette) -> Option<Element<'_, Message>> {
        if !self.annotates { return None; }
        let dims = self.temp_dims();
        if dims.is_empty() {
            return None;
        }
        let l = crate::app::widgets::standalone_language();
        let (width, height) = self.viewport_size;
        let mut layers = stack![].width(Fill).height(Fill);
        let grips: Vec<_> = self.handles_shown().unwrap_or_default().into_iter().flatten().collect();
        let mut fields = Vec::new();
        let element = self.temp_dimmed();
        for (i, d) in dims.iter().enumerate() {
            let Some((x, y)) = self.on_screen((d.from + d.to) / 2.0, width.max(1.0), height.max(1.0)) else { continue };
            // (what was typed for another wall does not go on to this one)
            let typed = self.modeller.temp_dim.as_ref().filter(|(id, k, _)| *k == i && element == Some(*id)).map(|(.., text)| text.clone());
            let value = typed.unwrap_or_else(|| format!("{:.3}", d.distance));
            let label = match d.kind {
                TempDimKind::Distance | TempDimKind::Bay(_) => l.text("Afstand", "Distance"),
                TempDimKind::Length => l.text("Lengte", "Length"),
                TempDimKind::Height => l.text("Hoogte", "Height"),
            };
            let node = a11y::Node::new(a11y::Role::TextField, label).value(value.clone());
            let field = text_input("", &value)
                .id(dimension_id(i))
                .on_input(move |text| Message::TempDim(TempDimMessage::Typed(i, text)))
                .on_submit(Message::TempDim(TempDimMessage::Apply(i)))
                .size(12)
                .padding([2, 6])
                .width(FIELD);
            let Some((left, top)) = field_position(x, y, width, height, &grips, &fields) else { continue };
            // The input places its caret on press. Select after that native action.
            let field = a11y::node(iced::widget::mouse_area(field).on_release(Message::TempDim(TempDimMessage::Select(i))), node);
            fields.push((left, top));
            layers = layers.push(container(field).padding(Padding { left, top, ..Padding::ZERO }));
        }
        Some(layers.into())
    }
}

/// A short dimension often projects right onto the base grip. Leave room for
/// the entire mouse target, even when two distances share the same screen point.
fn field_position(x: f32, y: f32, width: f32, height: f32, grips: &[(f32, f32)], fields: &[(f32, f32)]) -> Option<(f32, f32)> {
    let offsets = [(0., 0.), (0., 30.), (0., -30.), (56., 0.), (-56., 0.), (0., 60.), (0., -60.)];
    offsets.into_iter().find_map(|(dx, dy)| {
        let left = (x + dx - FIELD / 2.0).clamp(0.0, (width - FIELD).max(0.0));
        let top = (y + dy - 11.0).clamp(0.0, (height - 22.0).max(0.0));
        let clear = grips.iter().all(|&(gx, gy)| gx < left - 11. || gx > left + FIELD + 11. || gy < top - 11. || gy > top + 33.);
        let separate = fields.iter().all(|&(a, b)| (a - left).abs() >= FIELD + 2. || (b - top).abs() >= 24.);
        (clear && separate).then_some((left, top))
    })
}

#[test]
fn short_dimensions_leave_the_base_grip_free() {
    let grips = [(400., 400.), (400., 370.)];
    let place = |fields: &[(f32, f32)]| field_position(400., 400., 800., 600., &grips, fields).unwrap();
    let first = place(&[]);
    assert_eq!(first, (368., 419.));
    assert_ne!(first, place(&[first]));
}

/// The lines of the temporary dimensions drawn over the viewport, each with a filled dot at its ends.
pub struct TempDimMarks {
    pub lines: Vec<[Vec3; 2]>,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
}

impl canvas::Program<Message> for TempDimMarks {
    type State = ();

    fn update(&self, _: &mut (), event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        if !matches!(event, iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) {
            return None;
        }
        let at = cursor.position_in(bounds)?;
        let hit = self.lines.iter().enumerate().filter_map(|(i, [a, b])| {
            let project = |p| crate::edit::project(&self.view_proj, bounds.size(), p);
            let (a, b) = (project(*a)?, project(*b)?);
            let d = b - a;
            let along = ((at.x - a.x) * d.x + (at.y - a.y) * d.y) / (d.x*d.x + d.y*d.y).max(0.001);
            let distance = at.distance(a + d * along.clamp(0.0, 1.0));
            (distance <= 4.0).then_some((i, distance))
        }).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(canvas::Action::publish(Message::TempDim(TempDimMessage::Select(hit.0))).and_capture())
    }

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("TempDimMarks");
        let mut frame = Frame::new(renderer, bounds.size());
        let shown = |p: Vec3| {
            let c = self.view_proj.project_point3(p);
            ((0.0..=1.0).contains(&c.z)).then(|| Point::new((c.x + 1.0) / 2.0 * bounds.width, (1.0 - c.y) / 2.0 * bounds.height))
        };
        let stroke = canvas::Stroke::default().with_color(self.ink).with_width(1.0);
        for [a, b] in &self.lines {
            let (Some(a), Some(b)) = (shown(*a), shown(*b)) else { continue };
            frame.stroke(&Path::line(a, b), stroke);
            for end in [a, b] {
                frame.fill(&Path::circle(end, crate::annotations::DIM_DOT_RADIUS), self.ink);
            }
        }
        vec![frame.into_geometry()]
    }
}
