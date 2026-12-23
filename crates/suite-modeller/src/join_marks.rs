//! The marks of joins: a small diamond where the members of a join of modelled linear elements
//! meet. A click on one selects its join, so a mitre or a butt (which has no body of its own)
//! can be picked as an end plate can by its plate. A fitting between service runs (a bend, a tee,
//! a transition) is a body of its own and is picked by it, and so is a connector of slabs and
//! walls: it gets a mark only while selected, so a network of pipes or a floor with its recesses
//! is not hidden under its marks. The marks are those of the elements selected: in a building
//! those of every join at once would lie over all there is to see. In 3D the ones behind the
//! element, seen from where the camera stands, are left out, and so are those a floor hides, but
//! for the ones just under it ([`UNDER_FLOOR`]). Over a floor plan only the joins within
//! the plan's range show: those of the other storeys are no part of it.
//!
//! The joints of walls are told as the kernel made them ([`bim_core::Model::wall_joints`]): the
//! right pane lists those of a selected wall with their finish, and a corner that could not be
//! joined (a wall end left square) is marked by a ring with a cross in the viewport, and said
//! in the hint, as a refusal is.

use crate::app::kinds::modeller::base::Floor;
use crate::EditExt;
use crate::app::{App, Message};
use crate::theme::Palette;
use bim_core::{Element, ElementId, PlanarDef, Shape, WallFinish, WallJointAt};
use bim_core::element::PlanarForm;
use glam::{Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path};
use iced::{mouse, Color, Element as Widget, Point, Rectangle, Size};
use openaec_ui::Language;

/// Clicks within this of a mark (logical pixels) take it.
const MARK_PIXELS: f32 = 8.0;

/// How far beyond a floor a join may lie for its mark to show through it (metres): what carries the
/// floor is still found from above.
const UNDER_FLOOR: f64 = 0.5;

/// The marks of the joins over the viewport.
pub struct JoinMarks {
    /// Every join's id, where its members meet (scene coordinates) and whether it is selected.
    pub marks: Vec<(ElementId, Vec3, bool)>,
    /// The corners of walls that could not be joined (scene coordinates).
    pub unjoined: Vec<Vec3>,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
    pub fill: Color,
}

#[easy_ext::ext(JoinMarksExt)]
pub impl App {
    /// The marks of the modelled joins; none while a tool or edit mode is on.
    fn join_marks(&self, ink: Color, fill: Color) -> Option<JoinMarks> {
        if self.models.iter().any(|entry| Some(entry.model.id) == self.modeller.shown && !entry.visible) {
            return None;
        }
        let geometry = self.modeller.join_geometry.get_or_init(|| {
            let mut geometry = crate::app::kinds::modeller::base::JoinGeometry::default();
            geometry.unjoined = self.unjoined_corners();
            geometry.nodes = self.modeller.model.iter().filter_map(|e| {
                let Shape::Connection(c) = &e.shape else { return None };
                let at = self.modeller.model.join_node(e.id).or_else(|| self.planar_join_node(e))?;
                // one with a body of its own in every slab or wall it joins is picked by that
                let own = matches!(c.kind, bim_core::ConnectionKind::Joint(j) if bim_core::precast::joins_blocks(j.form));
                Some((e.id, at.as_vec3(), own || c.kind.is_fitting()))
            }).collect();
            geometry.floors = self.modeller.model.iter().filter_map(|e| {
                let (outline, holes, bottom, top) = match e.shape_in_project(&self.modeller.model.grid) {
                    Shape::Planar(d) => {
                        let thick = d.total_thickness();
                        let PlanarForm::Slab { outline, holes, top, slope: None, .. } = d.form else { return None };
                        (outline, holes, top - thick, top)
                    }
                    // a floor of slabs (hollow-core); a ceiling is no floor
                    Shape::System(s) if s.system_type.as_ref().is_some_and(|t| !t.ceiling) => {
                        let deck = bim_core::system::deck(&s)?;
                        (deck.outline, bim_core::system::deck_holes(&s), deck.bottom, deck.top)
                    }
                    _ => return None,
                };
                let first = *outline.first()?;
                let bounds = outline.iter().fold([first; 2], |[lo, hi], p| [lo.min(*p), hi.max(*p)]);
                Some(Floor { id: e.id, outline, holes, bounds, bottom, top })
            }).collect();
            geometry
        });
        let view_proj = self.camera.view_proj(self.aspect()) * self.model_matrix();
        let range = self.shown_view().and_then(|view| self.document.plan(view)).and_then(|plan| self.document.plan_range(plan));
        let section = self.section.filter(|_| self.section_on);
        let matrix = self.model_matrix();
        let within = |p: Vec3| range.is_none_or(|(low, high)| (low..=high).contains(&f64::from(p.z)))
            && section.is_none_or(|b| b.contains(matrix.transform_point3(p)));
        let walls_visible = self.models.iter().find(|e| Some(e.model.id) == self.modeller.shown)
            .is_none_or(|entry| entry.model.layers.iter().enumerate().any(|(i, layer)| {
                layer.name == "IfcWall" && self.visible.get(entry.layers.start + i).copied().unwrap_or(true)
            }));
        // no mark of what Hide or Isolate took away: a join that is hidden, or all it joins
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        let hidden = |id: ElementId| !self.hidden.is_empty() && self.hidden.contains(&crate::units::UnitKey::Element(crate::model::ElementKey { model: entry, source: id.0 }));
        let gone = |id: ElementId| {
            hidden(id) || !self.hidden.is_empty() && matches!(self.modeller.model.get(id).map(|e| &e.shape), Some(Shape::Connection(c)) if c.members().all(hidden))
        };
        // what a floor that is shown hides, in 3D; through a wire model everything is seen
        let slabs_visible = self.mode != crate::viewport::render::RenderMode::Wireframe && self.models.iter().find(|e| Some(e.model.id) == self.modeller.shown)
            .is_none_or(|entry| entry.model.layers.iter().enumerate().any(|(i, layer)| layer.name == "IfcSlab" && self.visible.get(entry.layers.start + i).copied().unwrap_or(true)));
        let floors: Vec<&Floor> = if self.shown_view().is_none() && slabs_visible && section.is_none() { geometry.floors.iter().filter(|f| !hidden(f.id)).collect() } else { Vec::new() };
        let back = matrix.inverse();
        let behind = |p: Vec3| {
            // (without perspective every line of sight runs the same way)
            let eye = if self.camera.ortho { p + back.transform_vector3(self.camera.eye() - self.camera.target) * 1.0e3 } else { back.transform_point3(self.camera.eye()) };
            floors.iter().any(|f| f.hides(p.as_dvec3(), eye.as_dvec3(), UNDER_FLOOR))
        };
        let unjoined: Vec<_> = geometry.unjoined.iter().filter(|(wall, p)| walls_visible && within(*p) && !hidden(*wall) && !behind(*p)).map(|(_, p)| *p).collect();
        if self.modeller.tool.is_some() || self.modeller.edit.is_some() || geometry.nodes.is_empty() {
            return (!unjoined.is_empty()).then(|| JoinMarks { marks: Vec::new(), unjoined, view_proj, ink, fill });
        }
        let picked = self.selected_modelled();
        let bodies: Vec<_> = picked.iter().map(|id| (*id, self.body_box(*id))).collect();
        let eye = self.shown_view().is_none().then(|| matrix.inverse().transform_point3(self.camera.eye()));
        // a join of what is selected, on the side of it that is seen
        let of_picked = |id: ElementId, at: Vec3| {
            let Some(Shape::Connection(c)) = self.modeller.model.get(id).map(|e| &e.shape) else { return false };
            let members: Vec<ElementId> = c.members().collect();
            bodies.iter().any(|(of, body)| members.contains(of) && eye.zip(*body).is_none_or(|(eye, body)| body.shows(at, eye)))
        };
        let marks: Vec<_> = geometry.nodes.iter().filter_map(|&(id, at, fitting)| {
            let selected = picked.contains(&id);
            // (a join that is all there is selected shows wherever it lies)
            (within(at) && (selected || !fitting && of_picked(id, at)) && !gone(id) && (selected && picked.len() == 1 || !behind(at))).then_some((id, at, selected))
        }).collect();
        (!marks.is_empty() || !unjoined.is_empty()).then(|| JoinMarks { marks, unjoined, view_proj, ink, fill })
    }

    /// The box about an element as it is shown, along the way it runs.
    fn body_box(&self, id: ElementId) -> Option<BodyBox> {
        let scene = self.model.as_ref()?;
        let points = crate::labels::read_points(scene, self.shown_modelled(id)?, &Mat4::IDENTITY);
        let along = match self.modeller.model.get(id)?.shape_in_project(&self.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => (end - start).extend(0.0).as_vec3(),
            Shape::Linear(line) => (line.end - line.start).as_vec3(),
            _ => Vec3::X,
        };
        BodyBox::of(&points, along)
    }

    /// Where the members of a join of planar elements (walls, slabs) meet, in the project frame:
    /// the middle of the box their bodies have in common, else the middle of their middles.
    /// `None` for any other element, or members that have no body.
    fn planar_join_node(&self, e: &Element) -> Option<glam::DVec3> {
        let Shape::Connection(c) = &e.shape else { return None };
        let model = &self.modeller.model;
        // walls: the end of one of their axes that lies nearest the axes of all of them
        let walls: Vec<(glam::DVec2, glam::DVec2, f64, f64)> = c
            .members()
            .filter_map(|id| match model.get(id)?.shape_in_project(&model.grid) {
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => Some((start, end, base, height)),
                _ => None,
            })
            .collect();
        if walls.len() == c.members().count() {
            let away = |p: glam::DVec2, (a, b, ..): &(glam::DVec2, glam::DVec2, f64, f64)| {
                let run = (*b - *a).length_squared().max(1e-12);
                (p - (*a + (*b - *a) * ((p - *a).dot(*b - *a) / run).clamp(0.0, 1.0))).length()
            };
            let total = |p: glam::DVec2| walls.iter().map(|w| away(p, w)).sum::<f64>();
            let at = walls.iter().flat_map(|w| [w.0, w.1]).min_by(|a, b| total(*a).total_cmp(&total(*b)))?;
            let (low, high) = walls.iter().fold((f64::NEG_INFINITY, f64::INFINITY), |(lo, hi), w| (lo.max(w.2), hi.min(w.2 + w.3)));
            let z = if low <= high { (low + high) / 2.0 } else { walls[0].2 + walls[0].3 / 2.0 };
            return Some(at.extend(z));
        }
        let boxes: Vec<(glam::DVec3, glam::DVec3)> = c
            .members()
            .map(|id| {
                let parts = model.evaluate(id).ok()?;
                let (mut lo, mut hi) = (glam::DVec3::splat(f64::INFINITY), glam::DVec3::splat(f64::NEG_INFINITY));
                for part in &parts {
                    let origin = model.grid.origin(part.tile);
                    let (a, b) = part.solid.bounds();
                    lo = lo.min(a + origin);
                    hi = hi.max(b + origin);
                }
                (lo.cmple(hi).all()).then_some((lo, hi))
            })
            .collect::<Option<_>>()?;
        if boxes.len() < 2 {
            return None;
        }
        let lo = boxes.iter().fold(glam::DVec3::splat(f64::NEG_INFINITY), |m, b| m.max(b.0));
        let hi = boxes.iter().fold(glam::DVec3::splat(f64::INFINITY), |m, b| m.min(b.1));
        if lo.cmple(hi).all() {
            return Some((lo + hi) / 2.0);
        }
        Some(boxes.iter().map(|b| (b.0 + b.1) / 2.0).sum::<glam::DVec3>() / boxes.len() as f64)
    }

    /// The corners of walls that could not be joined, where their ends lie (scene coordinates):
    /// the end that is left square as it is. Each corner once, whichever wall tells it.
    fn unjoined_corners(&self) -> Vec<(ElementId, Vec3)> {
        let grid = self.modeller.model.grid;
        let mut corners: Vec<(ElementId, Vec3)> = Vec::new();
        for e in self.modeller.model.iter() {
            let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) = e.shape_in_project(&grid) else { continue };
            for joint in self.modeller.model.wall_joints(e.id).into_iter().filter(|j| j.finish == WallFinish::Unjoined) {
                let at = match joint.at {
                    WallJointAt::Start => start,
                    WallJointAt::End => end,
                    WallJointAt::Crossing => continue,
                };
                let corner = at.extend(base.max(joint.base)).as_vec3();
                if !corners.iter().any(|(_, c)| c.distance(corner) < 1e-3) {
                    corners.push((e.id, corner));
                }
            }
        }
        corners
    }

    /// What a finish is called.
    fn finish_word(&self, finish: WallFinish, l: Language) -> &'static str {
        match finish {
            WallFinish::Mitre => l.text("Verstek", "Mitre"),
            WallFinish::Bevel => l.text("Afgeschuind verstek", "Bevelled mitre"),
            WallFinish::RunsThrough => l.text("Loopt door", "Runs through"),
            WallFinish::Stops => l.text("Stopt ertegen", "Stops against it"),
            WallFinish::Cut => l.text("Doorgesneden", "Cut through"),
            WallFinish::Lap => l.text("Liplas", "Half lap"),
            WallFinish::Unjoined => l.text("Niet aangesloten", "Not joined"),
        }
    }

    /// The joints of a wall in the properties: for each wall it meets, where (at its start, its
    /// end or across it) and how it is finished. Nothing for what is no wall or meets none.
    fn wall_joint_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let joints = self.wall_joint_lines(e, l);
        if joints.is_empty() {
            return None;
        }
        let mut rows = iced::widget::column![iced::widget::text(l.text("Aansluitingen", "Joints")).size(12).color(p.text_secondary)].spacing(5);
        for (label, finish) in joints {
            rows = rows.push(crate::app::prop_row(p, label, finish));
        }
        Some(rows.into())
    }

    /// The lines of [`App::wall_joint_rows`]: the other wall with where it meets this one, and the
    /// finish. A joint that holds over several bands of height is told once.
    fn wall_joint_lines(&self, e: &Element, l: Language) -> Vec<(String, String)> {
        let mut lines: Vec<(String, String)> = Vec::new();
        for joint in self.modeller.model.wall_joints(e.id) {
            let at = match joint.at {
                WallJointAt::Start => l.text("begin", "start"),
                WallJointAt::End => l.text("eind", "end"),
                WallJointAt::Crossing => l.text("kruising", "crossing"),
            };
            let other = self.modeller.model.get(joint.other).map_or_else(|| joint.other.0.to_string(), |o| o.name.clone());
            let line = (format!("{other} · {at}"), self.finish_word(joint.finish, l).to_string());
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        lines
    }

    /// What the hint says while a wall with a corner that could not be joined is selected, as a
    /// refusal is said: which two walls, and what becomes of the end.
    fn unjoined_hint(&self, l: Language) -> Option<String> {
        let name = |id: ElementId| self.modeller.model.get(id).map_or_else(|| id.0.to_string(), |e| e.name.clone());
        self.selected_modelled().into_iter().find_map(|id| {
            let joint = self.modeller.model.wall_joints(id).into_iter().find(|j| j.finish == WallFinish::Unjoined)?;
            Some(format!("{} / {}: {}", name(id), name(joint.other), l.text("de hoek is te scherp om aan te sluiten; het eind blijft recht", "the corner is too sharp to join; the end is left square")))
        })
    }
}

/// The box about an element's body: its axes, and how far it reaches along each.
#[derive(Debug, Clone, Copy)]
struct BodyBox {
    axes: [Vec3; 3],
    lo: Vec3,
    hi: Vec3,
}

impl BodyBox {
    fn of(points: &[Vec3], along: Vec3) -> Option<BodyBox> {
        let u = along.try_normalize().unwrap_or(Vec3::X);
        let v = Vec3::Z.cross(u).try_normalize().unwrap_or(Vec3::Y);
        let axes = [u, v, u.cross(v)];
        let own = |p: Vec3| Vec3::from_array(axes.map(|a| a.dot(p)));
        let first = own(*points.first()?);
        let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| (lo.min(own(*p)), hi.max(own(*p))));
        Some(BodyBox { axes, lo, hi })
    }

    /// Whether a node at `at`, on or in the body, is on a side of it that `eye` sees: not much
    /// more of the body lies between them than half of its thickness, as for a node on its axis.
    fn shows(&self, at: Vec3, eye: Vec3) -> bool {
        let own = |p: Vec3| Vec3::from_array(self.axes.map(|a| a.dot(p)));
        let (from, to) = (own(at), own(eye));
        let size = self.hi - self.lo;
        let thin = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
        // at an end or an edge a node is seen from every side, on whichever face its axis runs
        if (0..3).any(|k| k != thin && (from[k] - self.lo[k]).min(self.hi[k] - from[k]) <= size[thin]) {
            return true;
        }
        let Some(way) = (to - from).try_normalize() else { return true };
        let (mut enters, mut leaves) = (0.0_f32, from.distance(to));
        for k in 0..3 {
            if way[k].abs() < 1e-6 {
                if from[k] < self.lo[k] || from[k] > self.hi[k] {
                    return true;
                }
                continue;
            }
            let (a, b) = ((self.lo[k] - from[k]) / way[k], (self.hi[k] - from[k]) / way[k]);
            enters = enters.max(a.min(b));
            leaves = leaves.min(a.max(b));
        }
        leaves - enters <= 0.6 * size[thin].max(0.01) / way[thin].abs().max(0.2)
    }
}

/// Where a model point shows in a viewport of `size`, if in front of the camera.
fn project(view_proj: &Mat4, size: Size, p: Vec3) -> Option<Point> {
    let c = view_proj.project_point3(p);
    ((0.0..=1.0).contains(&c.z)).then(|| Point::new((c.x + 1.0) / 2.0 * size.width, (1.0 - c.y) / 2.0 * size.height))
}

impl JoinMarks {
    /// The join whose mark is under `at`, the nearest within reach.
    fn mark_at(&self, size: Size, at: Point) -> Option<ElementId> {
        self.marks
            .iter()
            .filter_map(|(id, p, _)| project(&self.view_proj, size, *p).map(|s| (*id, s.distance(at))))
            .filter(|(_, d)| *d <= MARK_PIXELS)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }
}

/// What the marks keep between events: the one under the cursor.
#[derive(Default)]
pub struct MarksState {
    hover: Option<ElementId>,
}

impl canvas::Program<Message> for JoinMarks {
    type State = MarksState;

    fn update(&self, state: &mut MarksState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let hover = cursor.position_in(bounds).and_then(|p| self.mark_at(bounds.size(), p));
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let id = self.mark_at(bounds.size(), cursor.position_in(bounds)?)?;
                Some(canvas::Action::publish(Message::PickJoin(id)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &MarksState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("JoinMarks");
        let mut frame = Frame::new(renderer, bounds.size());
        for (id, p, picked) in &self.marks {
            let Some(at) = project(&self.view_proj, bounds.size(), *p) else { continue };
            let r = if state.hover == Some(*id) { 7.0 } else { 5.5 };
            let diamond = Path::new(|path| {
                path.move_to(Point::new(at.x, at.y - r));
                path.line_to(Point::new(at.x + r, at.y));
                path.line_to(Point::new(at.x, at.y + r));
                path.line_to(Point::new(at.x - r, at.y));
                path.close();
            });
            frame.fill(&diamond, if *picked { self.ink } else { self.fill });
            frame.stroke(&diamond, canvas::Stroke::default().with_color(self.ink).with_width(1.5));
        }
        // a corner that could not be joined: a ring with a cross, in the colour of a warning
        let warning = Color::from_rgb8(220, 60, 40);
        for p in &self.unjoined {
            let Some(at) = project(&self.view_proj, bounds.size(), *p) else { continue };
            frame.stroke(&Path::circle(at, 9.0), canvas::Stroke::default().with_color(warning).with_width(2.0));
            let cross = Path::new(|path| {
                path.move_to(Point::new(at.x - 5.0, at.y - 5.0));
                path.line_to(Point::new(at.x + 5.0, at.y + 5.0));
                path.move_to(Point::new(at.x - 5.0, at.y + 5.0));
                path.line_to(Point::new(at.x + 5.0, at.y - 5.0));
            });
            frame.stroke(&cross, canvas::Stroke::default().with_color(warning).with_width(2.0));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &MarksState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match cursor.position_in(bounds) {
            Some(p) if self.mark_at(bounds.size(), p).is_some() => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_behind_a_panel_is_not_shown_and_one_on_its_edge_is() {
        // a panel 7 long, 3.2 high and 0.2 thick, askew in plan
        let turn = glam::Quat::from_rotation_z(0.5);
        let corner = |k: usize| turn * Vec3::new([0.0, 7.0][k & 1], [-0.1, 0.1][k >> 1 & 1], [0.0, 3.2][k >> 2]);
        let panel = BodyBox::of(&(0..8).map(corner).collect::<Vec<_>>(), turn * Vec3::X).unwrap();
        let (front, back) = (turn * Vec3::new(20.0, -30.0, 15.0), turn * Vec3::new(20.0, 30.0, 15.0));
        // where a floor lands on its back
        let floor = turn * Vec3::new(3.0, 0.06, 1.6);
        assert!(!panel.shows(floor, front) && panel.shows(floor, back));
        // on its foot, in the middle of its thickness: seen from both sides, also from above
        let foot = turn * Vec3::new(3.0, 0.0, 0.0);
        assert!(panel.shows(foot, front) && panel.shows(foot, back));
        // on an end, with the axis on its back
        let end = turn * Vec3::new(7.0, 0.1, 1.6);
        assert!(panel.shows(end, front) && panel.shows(end, back) && panel.shows(end, turn * Vec3::new(0.0, 0.0, 90.0)));
        // just clear of it, before or behind
        let clear = turn * Vec3::new(3.0, 0.3, 1.6);
        assert!(!panel.shows(clear, front) && panel.shows(clear, back));
    }

    #[test]
    fn a_node_on_the_axis_of_a_column_shows_from_every_side() {
        let points: Vec<Vec3> = (0..8).map(|k| Vec3::new([-0.2, 0.2][k & 1], [-0.2, 0.2][k >> 1 & 1], [0.0, 3.0][k >> 2])).collect();
        let column = BodyBox::of(&points, Vec3::Z).unwrap();
        for k in 0..12 {
            let (s, c) = (k as f32 * 0.5).sin_cos();
            assert!(column.shows(Vec3::new(0.0, 0.0, 2.0), Vec3::new(20.0 * c, 20.0 * s, 9.0)), "{k}");
        }
    }
}
