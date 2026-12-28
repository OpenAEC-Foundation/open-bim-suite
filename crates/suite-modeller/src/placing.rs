//! The preview of what a modelling tool places. While a tool is on, the element the next click
//! would make is drawn over the viewport at its full size: from the points clicked so far to the
//! point under the cursor, snapped as that click would be. A column or an object shows under the
//! cursor before any click; a wall, beam, slab or curtain wall from its first click on.
//!
//! The preview is the kernel's own evaluation of that element on its own, so it has the thickness,
//! height and layers the placed element gets; its corners with other walls show once it is placed.

use crate::ext::modeller::*;
use crate::groups::GroupsExt;
use crate::app::App;
use crate::ModelTool;
use bim_core::{Element, Shape};
use glam::{Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path};
use iced::{mouse, Color, Point, Rectangle, Size};

pub use crate::app::kinds::modeller::placing::Faces;

pub(crate) fn part_faces(grid: &bim_core::TileGrid, part: &bim_core::Part) -> Faces {
    let origin = grid.origin(part.tile);
    let at = |i: &u32| (origin + part.solid.positions[*i as usize]).as_vec3();
    part.solid.faces.iter().map(|f| f.rings.iter().map(|r| r.iter().map(at).collect()).collect()).collect()
}

#[easy_ext::ext(PlacingExt)]
pub impl App {
    fn copying(&self) -> bool {
        self.modeller.transform.as_ref().is_some_and(|t| t.kind == crate::transform::TransformKind::Copy)
    }

    /// A move, copy, turn or mirror is under way: what it takes is drawn where it would come.
    fn following(&self) -> bool {
        use crate::transform::TransformKind::*;
        self.modeller.transform.as_ref().is_some_and(|t| matches!(t.kind, Move | Copy | Rotate | Mirror | Scale | Stretch))
    }

    fn copy_source_faces(&self, ids: &[bim_core::ElementId], grid: Option<usize>, drawn: Option<&(std::sync::Arc<str>, std::ops::Range<usize>)>) -> Faces {
        let model = &self.modeller.model;
        let (z, ..) = self.work_plane();
        let segment = |a: glam::DVec2, b: glam::DVec2| vec![vec![a.extend(z).as_vec3(), b.extend(z).as_vec3()]];
        if let Some((view, run)) = drawn {
            let lines = self.document.view_lines(view);
            return self.drawn_runs(view, run.clone()).into_iter().flat_map(|run| &lines[run]).map(|[a, b]| segment((*a).into(), (*b).into())).collect();
        }
        if let Some(line) = grid.and_then(|i| model.grids().get(i)) {
            return line.course().points().windows(2).map(|w| segment(w[0], w[1])).collect();
        }
        let mut faces = Vec::new();
        for id in ids {
            // (the bars in concrete are left out: thousands of lines inside its own outline)
            let bar = model.get(*id).is_some_and(|e| e.class() == bim_core::reinforcement::BAR_CLASS);
            if let Ok(parts) = model.evaluate(*id) {
                for part in parts.into_iter().filter(|p| bar || p.class != bim_core::reinforcement::BAR_CLASS) { faces.extend(part_faces(&model.grid, &part)); }
            }
        }
        faces
    }

    /// The cursor rests at (x, y) in a viewport of width × height while a tool is on: the preview
    /// follows it. False when no tool is on.
    fn model_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let arraying = self.modeller.transform.as_ref().is_some_and(|t| t.kind.arrays());
        if self.gizmo_drag(x, y, width.max(1.0), height.max(1.0)) { return true; }
        if self.modeller.tool.is_none() && !self.following() && !arraying && self.modeller.ramp.is_none() && self.modeller.path.is_none() { return false; }
        // an array with its points in stands still while its number is typed
        if self.array_counting() { return true; }
        let (width, height) = (width.max(1.0), height.max(1.0));
        if self.path_hover(x, y, width, height) { return true; }
        // a part of a run is shown in the run under the cursor
        self.modeller.in_run = self.part_under(x, y, width, height);
        if let Some(part) = &self.modeller.in_run {
            (self.modeller.cursor, self.modeller.snap_mark) = (Some(part.at + glam::DVec3::Z * part.size.z / 2.0), None);
            return true;
        }
        if let Some((tool, _)) = self.modeller.tool.filter(|(t, _)| t.opens()) {
            // a door or window aims at the wall under the cursor
            self.modeller.snap_mark = None;
            self.modeller.aim = self.opening_at(tool, x, y, width, height);
            self.modeller.cursor = self.modeller.aim.as_ref().map(|a| a.hit);
            // an opening goes through a floor too
            if let Some(hit) = self.floor_hit(tool, x, y, width, height) {
                (self.modeller.aim, self.modeller.cursor) = (None, Some(hit.point));
            }
            return true;
        }
        // a cast-in item aims at the face of the wall or slab under the cursor
        if let Some((tool, _)) = self.modeller.tool.filter(|t| t.0.on_face()) {
            self.modeller.snap_mark = None;
            self.modeller.aim = None;
            let hit = self.cast_in_hit(x, y, width, height);
            self.modeller.cursor = hit.map(|h| h.point);
            // a recess is shown where it would come, at the edge it opens at
            self.modeller.recess = hit.filter(|_| tool == ModelTool::Recess).and_then(|h| self.recess_on(&h).ok()).map(Box::new);
            return true;
        }
        if let Some(p) = self.origin_corner(x, y, width, height) {
            (self.modeller.cursor, self.modeller.snap_mark) = (Some(p), Some(crate::snaps::Snap::End));
            return true;
        }
        if let Some((p, landed)) = self.upright_point(x, y, width, height) {
            (self.modeller.cursor, self.modeller.snap_mark) = (Some(p), landed);
            return true;
        }
        if let Some((tool, _)) = self.modeller.tool.filter(|_| self.upright_shown().is_some()) {
            let at = self.section_point(tool, x, y, width, height);
            (self.modeller.cursor, self.modeller.snap_mark) = (at.map(|(p, _)| p), at.and_then(|(_, kind)| kind));
            return true;
        }
        let (z, _, _) = self.work_plane();
        let at = self.plane_point(x, y, width, height, z).map(|p| self.snapped_as(p, x, y, width, height));
        self.modeller.cursor = at.map(|(p, _)| p);
        self.modeller.snap_mark = at.and_then(|(_, kind)| kind);
        true
    }

    /// The mark of the snap the cursor's point is on, with what it is called.
    fn snap_mark(&self) -> Option<(crate::snaps::Snap, &'static str)> {
        use crate::snaps::Snap;
        let kind = self.modeller.snap_mark?;
        if self.drawing_end(self.modeller.cursor) != self.modeller.cursor && kind != crate::snaps::Snap::Square {
            return None;
        }
        let k = Snap::ALL.iter().position(|s| *s == kind)?;
        Some((kind, self.modeller.snap_words[k]))
    }

    /// The element the tool would place with a click where the cursor is (scene coordinates).
    fn placing(&self) -> Option<Shape> {
        let (tool, _) = self.modeller.tool.filter(|(t, _)| !t.opens() && !t.on_face())?;
        if let Some(part) = self.modeller.in_run.clone().filter(|_| tool == ModelTool::Appliance) {
            return Some(Shape::Point(part));
        }
        let cursor = self.drawing_end(self.modeller.cursor)?;
        if self.modeller.points.len() + 1 < tool.clicks() {
            return None;
        }
        let first = self.modeller.points.first().copied().unwrap_or(cursor);
        // a length typed gives the end, not the cursor
        Some(self.shape_for(tool, first, cursor))
    }

    /// The preview over the viewport: the faces of the element [`App::placing`] gives, the points
    /// clicked so far and the cursor's point. `None` when no tool is on or the cursor is away.
    fn placing_overlay(&self, ink: Color) -> Option<PlacingOverlay> {
        if let Some(g) = self.modeller.edit.as_ref().and_then(|e| e.grab.as_ref()) {
            let kind = self.modeller.snap_mark.filter(|_| g.typed.is_empty() && g.axis.is_none() && g.way.is_none())?;
            let k = crate::snaps::Snap::ALL.iter().position(|s| *s == kind)?;
            return Some(PlacingOverlay {
                faces: Vec::new(), points: Vec::new(), cursor: (g.origin + g.delta).as_vec3(),
                view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
                ink, mark: Some((kind, self.modeller.snap_words[k])), readout: None,
            });
        }
        // an array shows every copy it will make: the row or the ring grows with the cursor, and
        // stands still once the points are in and the number is typed
        if let Some(t) = self.modeller.transform.as_ref().filter(|t| t.kind.arrays() && !t.points.is_empty()) {
            let cursor = self.modeller.cursor.unwrap_or(t.points[0]);
            let end = if self.array_counting() { *t.points.last()? } else { self.typed_end().unwrap_or(cursor) };
            let mut points = t.points.clone();
            if points.len() < t.kind.clicks() {
                points.push(end);
            }
            let count = self.array_typed().unwrap_or_else(|| self.array_count());
            let mut faces = Vec::new();
            if let Some(map) = crate::transform::map_of(t, &points) {
                for k in 1..count {
                    let step = map.step(k, count, self.modeller.array_last);
                    faces.extend(t.copy_faces.iter().map(|face| face.iter().map(|r| r.iter().map(|p| step.point(p.as_dvec3()).as_vec3()).collect()).collect()));
                }
            }
            return Some(PlacingOverlay { faces, points: t.points.iter().map(|p| p.as_vec3()).collect(), cursor: end.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: self.snap_mark().filter(|_| !self.array_counting()), readout: self.tool_readout() });
        }
        if let Some(t) = self.modeller.transform.as_ref().filter(|_| self.following() || self.transform_typing().is_some()) {
            let cursor = self.modeller.cursor?;
            let Some(&base) = t.points.first() else {
                return Some(PlacingOverlay {
                    faces: Vec::new(), points: Vec::new(), cursor: cursor.as_vec3(),
                    view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
                    ink, mark: self.snap_mark(), readout: None,
                });
            };
            // a distance typed gives the end, not the cursor
            let cursor = self.typed_end().unwrap_or(cursor);
            // where a click here would bring it; an angle typed turns it that far. While a turn
            // still wants the point it turns from, nothing has moved
            let mut points = t.points.clone();
            points.push(cursor);
            let map = match crate::typed_length::evaluate(&self.modeller.length_typed).filter(|_| t.kind == crate::transform::TransformKind::Rotate) {
                Some(degrees) => Some(crate::transform::turn_map(t.upright, base, degrees.to_radians())),
                // a factor typed scales it that much
                None => match self.scale_typed().filter(|_| t.kind == crate::transform::TransformKind::Scale) {
                    Some(factor) => Some(crate::transform::Map::Scale { about: base.truncate(), factor, along: t.along }),
                    None => crate::transform::map_of(t, &points),
                },
            };
            // (an origin moves alone: the group stays where it is)
            let mut faces: Faces = map.filter(|_| t.origin.is_none()).map(|map| self.grids_slide(t, &map)).map(|map| {
                t.copy_faces.iter().map(|face| face.iter().map(|r| r.iter().map(|p| map.point(p.as_dvec3()).as_vec3()).collect()).collect()).collect()
            }).unwrap_or_default();
            if let Some(stretched) = self.stretched_faces(cursor - base) {
                faces = stretched;
            }
            // the line from the base point to the cursor: a move's way, a mirror's axis, a
            // rotation's or a scaling's arm
            faces.push(vec![vec![base.as_vec3(), cursor.as_vec3()]]);
            return Some(PlacingOverlay { faces, points: vec![base.as_vec3()], cursor: cursor.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: self.snap_mark(), readout: self.tool_readout() });
        }
        // a path tool: what it would make with the cursor where it is, and the points clicked
        if let Some(path) = &self.modeller.path {
            let cursor = self.modeller.cursor?;
            let grid = self.modeller.model.grid;
            let mut faces = Vec::new();
            for shape in self.path_preview() {
                let mut alone = bim_core::Model::new(grid);
                if let Ok(parts) = alone.add(Element::in_project(&grid, "", None, shape)).and_then(|id| alone.evaluate(id)) {
                    for part in &parts {
                        faces.extend(part_faces(&grid, part));
                    }
                }
            }
            // the path so far and on to the cursor, a stretch at a time (a ring of them would
            // be drawn as a face)
            let line: Vec<glam::Vec3> = path.points.iter().chain(std::iter::once(&cursor)).map(|p| p.as_vec3()).collect();
            faces.extend(line.windows(2).map(|w| vec![w.to_vec()]));
            return Some(PlacingOverlay { faces, points: path.points.iter().map(|p| p.as_vec3()).collect(), cursor: cursor.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: self.snap_mark(), readout: None });
        }
        // the ramp being drawn: its outline from where it starts to the cursor
        if let Some(first) = self.modeller.ramp {
            let cursor = self.modeller.cursor?;
            let grid = self.modeller.model.grid;
            let mut faces = Vec::new();
            if let Some(shape) = first.and_then(|from| crate::sketch::SketchByKindExt::ramp_shape(self, from, cursor)) {
                let mut alone = bim_core::Model::new(grid);
                if let Ok(parts) = alone.add(Element::in_project(&grid, "", None, shape)).and_then(|id| alone.evaluate(id)) {
                    for part in &parts {
                        faces.extend(part_faces(&grid, part));
                    }
                }
            }
            return Some(PlacingOverlay { faces, points: first.iter().map(|p| p.as_vec3()).collect(), cursor: cursor.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: self.snap_mark(), readout: None });
        }
        if self.modeller.grid_tool {
            return self.grid_overlay(ink);
        }
        if let Some(overlay) = self.rebar_overlay(ink) {
            return Some(overlay);
        }
        self.modeller.tool?;
        let cursor = self.drawing_end(self.modeller.cursor)?;
        let mut faces = Vec::new();
        if let Some(aim) = &self.modeller.aim {
            faces = aim.faces();
        }
        if let Some(recess) = self.modeller.recess.as_deref().filter(|_| self.modeller.tool.is_some_and(|t| t.0 == ModelTool::Recess)) {
            let grid = self.modeller.model.grid;
            let mut alone = bim_core::Model::new(grid);
            if let Ok(parts) = alone.add(recess.clone()).and_then(|id| alone.evaluate(id)) {
                parts.iter().for_each(|part| faces.extend(part_faces(&grid, part)));
            }
        }
        if let Some(shape) = self.placing() {
            let grid = self.modeller.model.grid;
            let mut alone = bim_core::Model::new(grid);
            // an element the kernel refuses (a wall of no length yet) shows no body
            let mut candidate = Element::in_project(&grid, "", None, shape);
            candidate.studio = self.modeller.placement.studio.clone();
            if let Ok(parts) = alone.add(candidate).and_then(|id| alone.evaluate(id)) {
                for part in &parts {
                    faces.extend(part_faces(&grid, part));
                }
            }
        }
        let points = self.modeller.points.iter().map(|p| p.as_vec3()).collect();
        Some(PlacingOverlay { faces, points, cursor: cursor.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: self.snap_mark(), readout: self.tool_readout() })
    }
}

/// The preview of the element being placed, drawn over the viewport; it takes no events.
pub struct PlacingOverlay {
    /// The element's faces, each its rings (the outer first), in model coordinates.
    pub faces: Vec<Vec<Vec<Vec3>>>,
    /// The points clicked so far.
    pub points: Vec<Vec3>,
    /// The point a click would place.
    pub cursor: Vec3,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
    /// The snap the cursor's point is on, and what it is called: its mark is drawn there.
    pub mark: Option<(crate::snaps::Snap, &'static str)>,
    /// What shows beside the cursor: the length and angle of what is drawn, or the length typed.
    pub readout: Option<String>,
}

/// Half the size of a snap's mark (pixels).
const MARK: f32 = 6.0;

/// Half the size of the cursor's crosshair (pixels).
const CROSSHAIR: f32 = 7.0;

/// A small crosshair at `p`: the cursor's point where no object is snapped to.
fn crosshair(p: Point) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(p.x - CROSSHAIR, p.y));
        b.line_to(Point::new(p.x + CROSSHAIR, p.y));
        b.move_to(Point::new(p.x, p.y - CROSSHAIR));
        b.line_to(Point::new(p.x, p.y + CROSSHAIR));
    })
}

impl PlacingOverlay {
    /// The mark of a snap at `p`: a square for an end, a triangle for a middle, a cross for the
    /// grid, a diamond for a point on a line; each in its own colour over a dark edge, with its
    /// name beside it.
    fn draw_mark(frame: &mut Frame, size: Size, p: Point, kind: crate::snaps::Snap, name: &str) {
        use crate::snaps::Snap;
        let (color, shape) = match kind {
            Snap::End => (Color::from_rgb8(0, 200, 80), Path::rectangle(Point::new(p.x - MARK, p.y - MARK), Size::new(2.0 * MARK, 2.0 * MARK))),
            Snap::Middle => (
                Color::from_rgb8(0, 190, 220),
                Path::new(|b| {
                    b.move_to(Point::new(p.x, p.y - MARK));
                    b.line_to(Point::new(p.x + MARK, p.y + MARK));
                    b.line_to(Point::new(p.x - MARK, p.y + MARK));
                    b.close();
                }),
            ),
            // a circle: the centre of a column, a pile or an object
            Snap::Center => (Color::from_rgb8(230, 0, 230), Path::circle(p, MARK)),
            // a plus: the grid and the origin
            Snap::Grid => (
                Color::from_rgb8(120, 120, 255),
                Path::new(|b| {
                    b.move_to(Point::new(p.x - MARK, p.y));
                    b.line_to(Point::new(p.x + MARK, p.y));
                    b.move_to(Point::new(p.x, p.y - MARK));
                    b.line_to(Point::new(p.x, p.y + MARK));
                }),
            ),
            Snap::Line => (
                Color::from_rgb8(235, 90, 160),
                Path::new(|b| {
                    b.move_to(Point::new(p.x, p.y - MARK));
                    b.line_to(Point::new(p.x + MARK, p.y));
                    b.line_to(Point::new(p.x, p.y + MARK));
                    b.line_to(Point::new(p.x - MARK, p.y));
                    b.close();
                }),
            ),
            // where two lines cross: a cross
            Snap::Intersection => (
                Color::from_rgb8(235, 205, 0),
                Path::new(|b| {
                    b.move_to(Point::new(p.x - MARK, p.y - MARK));
                    b.line_to(Point::new(p.x + MARK, p.y + MARK));
                    b.move_to(Point::new(p.x - MARK, p.y + MARK));
                    b.line_to(Point::new(p.x + MARK, p.y - MARK));
                }),
            ),
            // the foot of a perpendicular: a right angle
            Snap::Perpendicular => (
                Color::from_rgb8(255, 136, 0),
                Path::new(|b| {
                    b.move_to(Point::new(p.x - MARK, p.y + MARK));
                    b.line_to(Point::new(p.x - MARK, p.y - MARK));
                    b.line_to(Point::new(p.x + MARK, p.y - MARK));
                    b.move_to(Point::new(p.x - MARK, p.y));
                    b.line_to(Point::new(p.x, p.y));
                    b.line_to(Point::new(p.x, p.y - MARK));
                }),
            ),
            // a tangent: a circle with a line on it
            Snap::Tangent => (
                Color::from_rgb8(120, 200, 80),
                Path::new(|b| {
                    b.circle(Point::new(p.x, p.y + MARK * 0.2), MARK * 0.8);
                    b.move_to(Point::new(p.x - MARK, p.y - MARK * 0.6));
                    b.line_to(Point::new(p.x + MARK, p.y - MARK * 0.6));
                }),
            ),
            // held to an axis or rounded: the crosshair, no ring; rounding, as good as always on,
            // says nothing
            Snap::Ortho | Snap::Polar | Snap::Square => (Color::from_rgb8(240, 140, 0), crosshair(p)),
            Snap::Round => {
                frame.stroke(&crosshair(p), canvas::Stroke::default().with_color(Color::from_rgba8(255, 255, 255, 0.8)).with_width(3.0));
                frame.stroke(&crosshair(p), canvas::Stroke::default().with_color(Color::from_rgb8(30, 30, 34)).with_width(1.25));
                return;
            }
        };
        frame.stroke(&shape, canvas::Stroke::default().with_color(Color::from_rgba8(0, 0, 0, 0.75)).with_width(4.0));
        frame.stroke(&shape, canvas::Stroke::default().with_color(color).with_width(2.0));
        // its name on a dark box, up and to the right
        let width = name.chars().count() as f32 * 6.4 + 10.0;
        let x = if p.x + 12.0 + width > size.width { p.x - width - 12.0 } else { p.x + 12.0 };
        let at = Point::new(x.max(0.0), (p.y - 26.0).max(0.0));
        frame.fill(&Path::rectangle(at, Size::new(width, 16.0)), Color::from_rgba8(20, 20, 24, 0.85));
        frame.fill_text(canvas::Text { content: name.to_string(), position: Point::new(at.x + 5.0, at.y + 2.0), size: 11.0.into(), color: Color::WHITE, ..canvas::Text::default() });
    }

    /// Where a model point shows in a viewport of `size`, and its depth, if in front of the camera.
    fn project(&self, size: Size, p: Vec3) -> Option<(Point, f32)> {
        let c = self.view_proj.project_point3(p);
        ((0.0..=1.0).contains(&c.z)).then(|| (Point::new((c.x + 1.0) / 2.0 * size.width, (1.0 - c.y) / 2.0 * size.height), c.z))
    }
}

impl<M> canvas::Program<M> for PlacingOverlay {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("PlacingOverlay");
        let mut frame = Frame::new(renderer, bounds.size());
        let size = bounds.size();
        // the faces far to near, each filled lightly and outlined
        let mut shown: Vec<(f32, Vec<Vec<Point>>)> = self
            .faces
            .iter()
            .filter_map(|rings| {
                let projected: Option<Vec<Vec<(Point, f32)>>> = rings.iter().map(|r| r.iter().map(|p| self.project(size, *p)).collect()).collect();
                let projected = projected?;
                let outer = projected.first()?;
                let depth = outer.iter().map(|(_, z)| z).sum::<f32>() / outer.len().max(1) as f32;
                Some((depth, projected.into_iter().map(|r| r.into_iter().map(|(p, _)| p).collect()).collect()))
            })
            .collect();
        shown.sort_by(|a, b| b.0.total_cmp(&a.0));
        let fill = Color { a: 0.16, ..self.ink };
        let edge = canvas::Stroke::default().with_color(Color { a: 0.9, ..self.ink }).with_width(1.25);
        for (_, rings) in &shown {
            let path = Path::new(|path| {
                for ring in rings.iter().filter(|r| r.len() >= 2) {
                    path.move_to(ring[0]);
                    for p in &ring[1..] {
                        path.line_to(*p);
                    }
                    path.close();
                }
            });
            frame.fill(&path, canvas::Fill { style: canvas::Style::Solid(fill), rule: canvas::fill::Rule::EvenOdd });
            frame.stroke(&path, edge);
        }
        // the points clicked, and the cursor's point as a small crosshair
        for (p, _) in self.points.iter().filter_map(|p| self.project(size, *p)) {
            frame.fill(&Path::rectangle(Point::new(p.x - 3.5, p.y - 3.5), Size::new(7.0, 7.0)), self.ink);
        }
        if let Some((p, _)) = self.project(size, self.cursor) {
            match self.mark {
                Some((kind, name)) => Self::draw_mark(&mut frame, size, p, kind, name),
                None => {
                    frame.stroke(&crosshair(p), canvas::Stroke::default().with_color(Color::from_rgba8(255, 255, 255, 0.8)).with_width(3.0));
                    frame.stroke(&crosshair(p), canvas::Stroke::default().with_color(self.ink).with_width(1.25));
                }
            }
        }
        // the length and angle of what is drawn, or the length typed: below the cursor, to the right
        if let (Some(words), Some((p, _))) = (&self.readout, self.project(size, self.cursor)) {
            let width = words.chars().count() as f32 * 7.0 + 12.0;
            let x = if p.x + 20.0 + width > size.width { p.x - width - 18.0 } else { p.x + 20.0 };
            let at = Point::new(x.clamp(0.0, (size.width - width).max(0.0)), (p.y + 20.0).min(size.height - 21.0).max(0.0));
            frame.fill(&Path::rectangle(at, Size::new(width, 20.0)), Color::from_rgba8(20, 20, 24, 0.88));
            frame.fill_text(canvas::Text { content: words.clone(), position: Point::new(at.x + 6.0, at.y + 3.0), size: 12.0.into(), color: Color::from_rgb8(120, 230, 140), ..canvas::Text::default() });
        }
        vec![frame.into_geometry()]
    }
}
