//! The layer of marks of a view: its widget, where a point of the drawing is on screen, and what
//! lies under the pointer.

use super::*;

impl ViewMarks {
    pub fn widget(self) -> iced::Element<'static, Message> {
        use iced::widget::canvas;
        use iced::Length::Fill;
        let dark = self.palette.dark;
        let paper_color = if dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE };
        // the cut in its hatch and its lines: a layer of its own under the marks, kept while the
        // view only moves or zooms
        let under = CutUnder { pens: self.pens_of_cut, hatch: self.hatch, frame: self.frame, camera: self.camera, scale: self.scale, crop: self.crop, cut: self.cut.clone(), fills: self.fills.clone(), on_paper: self.on_paper, ink: self.palette.text };
        // the photo under the view, then the images laid on it, each within the view's crop
        let crop = self.crop;
        let images: Vec<crate::raster::PlacedImage> = self.image.iter().cloned().chain(self.images.iter().filter_map(|i| i.placed(crop, |q| q))).collect();
        if images.is_empty() {
            let paper = self.on_paper.then_some(paper_color);
            return crate::clip::clip(iced::widget::stack![crate::kept_canvas::moved(under, paper), canvas(self).width(Fill).height(Fill)]);
        }
        let (camera, plane, paper) = (self.camera, self.frame, self.on_paper);
        let background = crate::raster::Backdrop(move |frame: &mut Frame, bounds: Rectangle| {
            if paper { frame.fill_rectangle(Point::ORIGIN, bounds.size(), paper_color); }
            let screen = Screen { view_proj: camera.view_proj(bounds.width / bounds.height.max(1.0)), size: (bounds.width, bounds.height) };
            for image in &images {
                image.draw(frame, |q| screen.project(plane.world(q)).map(|p| Point::new(p.x, p.y)));
            }
        });
        crate::clip::clip(iced::widget::stack![canvas(background).width(Fill).height(Fill), crate::kept_canvas::moved(under, None), canvas(self).width(Fill).height(Fill)])
    }

    pub fn screen(&self, bounds: Rectangle) -> Screen {
        Screen { view_proj: self.camera.view_proj(bounds.width / bounds.height.max(1.0)), size: (bounds.width, bounds.height) }
    }

    /// A drawing point on screen.
    pub fn px(&self, screen: &Screen, q: [f64; 2]) -> Option<Point> {
        screen.project(self.frame.world(q)).map(|p| Point::new(p.x, p.y))
    }

    /// The drawing point under the pointer.
    pub fn at(&self, screen: &Screen, pointer: Point) -> Option<[f64; 2]> {
        self.frame.drawing(screen.ray(Vec2::new(pointer.x, pointer.y)))
    }

    /// The drawing point a click at `pointer` means: the nearest end of one of the view's lines
    /// within [`SNAP`] pixels; for a dimension, else the nearest point of a grid line or of a line
    /// of the view (the face of what it cuts or shows) that near; else the point under it.
    /// The end of a section drawn from `from`, where the pointer is at `q`: held to a direction
    /// as a line that is drawn is, by Shift, Ortho, Polar and Square only.
    pub(crate) fn section_end(&self, from: [f64; 2], q: [f64; 2]) -> [f64; 2] {
        use glam::DVec2;
        let (start, at) = (DVec2::from(from), DVec2::from(q));
        let Some(angles) = self.tracking else { return q };
        if self.shift || (self.snaps.ortho && !self.snaps.polar) {
            angles.lock(start, at, None).to_array()
        } else if self.snaps.polar {
            self.snaps.track(Some(start), at).0.to_array()
        } else if self.snaps.square {
            crate::app::kinds::modeller::snaps::squared(start, at).to_array()
        } else {
            q
        }
    }

    pub fn snap(&self, screen: &Screen, pointer: Point) -> Option<[f64; 2]> {
        let ends = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).flatten();
        let mut near: Vec<([f64; 2], f32)> = ends
            .map(|q| [q[0] as f64, q[1] as f64])
            .filter_map(|q| Some((q, self.px(screen, q)?.distance(pointer))))
            .filter(|(_, d)| *d <= SNAP)
            .collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.dedup_by(|a, b| a.0 == b.0);
        near.into_iter()
            .map(|(q, _)| q)
            .find(|q| !self.goes_straight_on(*q))
            .or_else(|| self.snap_on_line(screen, pointer))
            .or_else(|| self.at(screen, pointer))
    }

    /// Whether `q` is only where two pieces of one straight line of the cut meet: a face is cut
    /// triangle by triangle, so its line comes in pieces, and no corner is to be seen there.
    pub(super) fn goes_straight_on(&self, q: [f64; 2]) -> bool {
        use glam::DVec2;
        let at = DVec2::from_array(q);
        let point = |p: [f32; 2]| DVec2::new(p[0] as f64, p[1] as f64);
        let away = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).filter_map(|[a, b]| {
            let (a, b) = (point(*a), point(*b));
            let to = if a.distance(at) < 1e-4 { b } else if b.distance(at) < 1e-4 { a } else { return None };
            (to - at).try_normalize()
        });
        let (mut first, mut on, mut back) = (None, false, false);
        for d in away {
            let u = *first.get_or_insert(d);
            if u.perp_dot(d).abs() > 1e-3 {
                return false;
            }
            if u.dot(d) > 0.0 { on = true } else { back = true }
        }
        on && back
    }

    /// The point of a grid line or of a line of the view nearest to `pointer`, within [`SNAP`]
    /// pixels of it: where an end of a dimension lands, so it measures to that line exactly. A
    /// grid line about as near as a face goes first. None while no dimension is being made.
    pub(super) fn snap_on_line(&self, screen: &Screen, pointer: Point) -> Option<[f64; 2]> {
        use glam::DVec2;
        if !(self.measuring || self.reference_index.is_some() || matches!(self.pick, Some(MarkPick::Dimension(_)))) || !self.snaps.line {
            return None;
        }
        let at = DVec2::from_array(self.at(screen, pointer)?);
        let grids = self.snap_grids.iter().map(|[a, b]| (DVec2::from_array(*a), DVec2::from_array(*b), 0.0_f32));
        let faces = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).map(|[a, b]| (DVec2::new(a[0] as f64, a[1] as f64), DVec2::new(b[0] as f64, b[1] as f64), 2.0_f32));
        grids
            .chain(faces)
            .filter_map(|(a, b, yields)| {
                if a.distance_squared(b) < 1e-12 {
                    return None;
                }
                let c = a + (b - a) * bim_core::predicates::along_segment(at, a, b);
                Some((c, self.px(screen, c.to_array())?.distance(pointer), yields))
            })
            .filter(|(_, off, _)| *off <= SNAP)
            .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)))
            .map(|(c, _, _)| c.to_array())
    }

    /// How many logical pixels a metre of paper is at drawing point `q`: the view's scale times
    /// what a metre of the model is on screen there.
    pub(crate) fn paper(&self, screen: &Screen, q: [f64; 2]) -> f32 {
        match (self.px(screen, q), self.px(screen, [q[0] + 1.0, q[1]])) {
            (Some(a), Some(b)) => {
                let paper = a.distance(b) * self.scale as f32;
                // in perspective what lies near the eye would fill the screen: there the writing,
                // the bubbles and the pens grow no larger than they are read at
                if self.camera.ortho { paper } else { paper.min(LARGEST_IN_PERSPECTIVE) }
            }
            _ => 0.0,
        }
    }

    /// The size of a text of `height` on paper standing on `q` (logical pixels).
    pub(crate) fn note_size(&self, screen: &Screen, q: [f64; 2], height: f64) -> f32 {
        (self.paper(screen, q) * height as f32).max(SMALLEST)
    }

    pub(crate) fn note_font_size(&self, screen: &Screen, note: &Note) -> f32 {
        if note.face.family.is_empty() { self.note_size(screen, note.at, note.size) }
        else { self.paper(screen, note.at) * note.size as f32 }
    }

    /// The sizes of a dimension from `q` as drawn.
    pub fn look(&self, screen: &Screen, q: [f64; 2], style: usize) -> DimensionLook<'_> {
        let paper = self.paper(screen, q);
        let style = self.styles.get(style).unwrap_or(&self.styles[0]);
        DimensionLook { offset: paper * OFFSET as f32, paper, size: if style.label_family().is_some() { paper * style.paper_font_size() as f32 } else { (paper * style.size as f32).max(SMALLEST) }, shift: 0.0, behind: None, kept: false, style }
    }

    /// The ends of dimension `k`'s line on screen, [`OFFSET`] on paper to the left of what it
    /// measures.
    pub fn dimension_line(&self, screen: &Screen, k: usize) -> Option<(Point, Point)> {
        let d = self.dimensions.get(k)?;
        let offset = self.paper(screen, d.from) * d.paper_offset() as f32;
        let [from,to] = d.measured_ends();
        let (a, b) = (self.px(screen, from)?, self.px(screen, to)?);
        let run = a.distance(b);
        (run > 0.0).then(|| {
            let n = iced::Vector::new((b.y - a.y) / run * offset, -(b.x - a.x) / run * offset);
            (a + n, b + n)
        })
    }

    /// The witness lines of dimension `k` on screen (see [`witnesses`]).
    pub(crate) fn witness_lines(&self, screen: &Screen, k: usize) -> Vec<Option<[Point; 2]>> {
        self.dimensions.get(k).map_or(Vec::new(), |d| witnesses(d, &|q| self.px(screen, q), self.paper(screen, d.from) * d.paper_offset() as f32))
    }

    /// The witness line of dimension `k` under the pointer.
    pub(crate) fn witness_hit(&self, screen: &Screen, k: usize, pointer: Point) -> Option<usize> {
        let d = self.dimensions.get(k)?;
        witness_at(d, &|q| self.px(screen, q), self.paper(screen, d.from) * d.paper_offset() as f32, pointer)
    }

    /// The grips of dimension `d` on screen: one on every point it measures and one on the middle
    /// of its line.
    pub(super) fn grips_of(&self, screen: &Screen, d: &Dimension) -> Vec<(DimensionGrip, Point)> {
        let lines = witnesses(d, &|q| self.px(screen, q), self.paper(screen, d.from) * d.paper_offset() as f32);
        let middle = lines.first().copied().flatten().zip(lines.last().copied().flatten())
            .map(|([_, a], [_, b])| (DimensionGrip::Line, Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)));
        lines.iter().enumerate().filter_map(|(i, l)| Some((DimensionGrip::Reference(i), (*l)?[0]))).chain(middle).collect()
    }

    /// The grips of the picked dimension; none while a tool is on, its witness lines are edited or
    /// more is picked than it.
    pub fn dimension_grips(&self, screen: &Screen) -> Option<(usize, Vec<(DimensionGrip, Point)>)> {
        let Some(MarkPick::Dimension(k)) = self.pick else { return None };
        if self.busy() || self.transforming || self.reference_index.is_some() || self.also.len() > 1 {
            return None;
        }
        Some((k, self.grips_of(screen, self.dimensions.get(k)?)))
    }

    /// The grip a picked text is turned by: past the end of its first line. Which text, and where
    /// the grip is on screen for a text turned `angle`.
    pub fn turn_grip(&self, screen: &Screen, angle: Option<f64>) -> Option<(usize, Point)> {
        let k = self.turnable.filter(|_| !self.busy() && !self.transforming && self.also.len() <= 1)?;
        let note = self.notes.get(k)?;
        let (at, [x, y]) = (self.px(screen, note.at)?, self.turn_arm(screen, note));
        let (s, c) = (angle.unwrap_or(note.angle) as f32).sin_cos();
        Some((k, Point::new(at.x + c * x + s * y, at.y - s * x + c * y)))
    }

    /// The grip the leader of the picked label is pulled by: on its end, or before the start of the
    /// text of a label that has none, which a pull gives it one.
    pub fn leader_grip(&self, screen: &Screen) -> Option<Point> {
        let leads = self.leads.filter(|_| !self.busy() && !self.transforming && self.also.len() <= 1)?;
        if let Some(end) = leads.end {
            return self.px(screen, end);
        }
        let note = self.notes.get(leads.text)?;
        let (at, r) = (self.px(screen, note.at)?, text_rect(note, self.note_font_size(screen, note)));
        let (x, y) = (r.x - TURN_GRIP, -0.35 * self.note_font_size(screen, note));
        let (s, c) = (note.angle as f32).sin_cos();
        Some(Point::new(at.x + c * x + s * y, at.y - s * x + c * y))
    }

    /// Where that grip is from the point of `note` when it lies level (pixels, y down).
    pub(super) fn turn_arm(&self, screen: &Screen, note: &Note) -> [f32; 2] {
        let r = text_rect(note, self.note_font_size(screen, note));
        [if note.align == Align::Right { r.x - TURN_GRIP } else { r.x + r.width + TURN_GRIP }, -0.35 * self.note_font_size(screen, note)]
    }

    /// The way text `k` comes with its grip at `p`: near a step of 15 degrees it is that step.
    pub(super) fn turned_to(&self, screen: &Screen, k: usize, p: Point) -> Option<f64> {
        let note = self.notes.get(k)?;
        let (at, [x, y]) = (self.px(screen, note.at)?, self.turn_arm(screen, note));
        if at.distance(p) < 2.0 {
            return None;
        }
        let angle = f64::from((at.y - p.y).atan2(p.x - at.x) - (-y).atan2(x)).to_degrees().rem_euclid(360.0);
        let step = (angle / 15.0).round() * 15.0;
        Some((if (angle - step).abs() < 3.0 { step.rem_euclid(360.0) } else { angle }).to_radians())
    }

    /// Dimension `k` as the drag has it now.
    pub(super) fn dimension_dragged(&self, state: &MarksState, k: usize) -> Option<Dimension> {
        let drag = state.dimension_drag.filter(|d| d.dimension == k)?;
        let (d, to) = (self.dimensions.get(k)?, drag.to?);
        match drag.grip {
            DimensionGrip::Line => {
                let mut d = d.clone();
                d.shift_baseline([to[0] - drag.from[0], to[1] - drag.from[1]]);
                Some(d)
            }
            DimensionGrip::Reference(i) => d.with_reference(i, to, None),
        }
    }

    /// Where text `k` is on screen: from its point to the right and up.
    pub(crate) fn note_box(&self, screen: &Screen, k: usize) -> Option<Rectangle> {
        let note = self.notes.get(k)?;
        let at = self.px(screen, note.at)?;
        let size = self.note_font_size(screen, note);
        Some(note_bounds(note, at, size))
    }

    /// The text or dimension under the pointer, the texts first.
    pub fn mark_at(&self, screen: &Screen, pointer: Point) -> Option<MarkPick> {
        self.marks_at(screen, pointer).into_iter().next()
    }

    /// The texts under the pointer, the one on top first.
    pub(crate) fn notes_at(&self, screen: &Screen, pointer: Point) -> Vec<MarkPick> {
        (0..self.notes.len()).rev().filter(|&k| {
            let note = &self.notes[k];
            self.px(screen, note.at).is_some_and(|at| note_contains(note, at, self.note_font_size(screen, note), pointer, PICK))
        }).map(MarkPick::Note).collect()
    }

    /// The dimensions and the view's own lines within reach of the pointer and how far each is,
    /// nearest first: a shape once, by one of its lines.
    pub(crate) fn lines_at(&self, screen: &Screen, pointer: Point) -> Vec<(f32, MarkPick)> {
        let mut out: Vec<(f32, MarkPick)> = (0..self.dimensions.len())
            .filter_map(|k| Some((self.dimension_near(screen, k, pointer)?, MarkPick::Dimension(k))))
            .collect();
        // At high zoom a true curve can be many pixels away from its chord.
        if let Some(q) = self.at(screen, pointer) {
            for s in &self.shapes {
                if !matches!(s.kind, crate::document::ShapeKind::Circle | crate::document::ShapeKind::Arc) { continue; }
                let Some(c) = self.lines.get(s.run()).and_then(crate::document::Circular::from_edges) else { continue };
                let angle = (q[1] - c.center[1]).atan2(q[0] - c.center[0]);
                let part = ((angle - c.start) * c.sweep.signum()).rem_euclid(std::f64::consts::TAU);
                if part <= c.sweep.abs() + 1e-8 {
                    out.extend(self.px(screen, c.point(part / c.sweep.abs())).map(|p| (p.distance(pointer), MarkPick::Line(s.first))));
                }
            }
        }
        out.extend((0..self.own_lines.min(self.lines.len()))
            .filter_map(|k| Some((near(self.px(screen, self.lines[k][0])?, self.px(screen, self.lines[k][1])?, pointer), MarkPick::Line(k)))));
        out.retain(|(d, _)| *d <= PICK);
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut runs = Vec::new();
        out.retain(|(_, m)| {
            let MarkPick::Line(k) = m else { return true };
            let start = self.run_of(*k).start;
            let new = !runs.contains(&start);
            runs.push(start);
            new
        });
        out
    }

    /// The corners of the picked image, in the drawing: lower left, lower right, upper right,
    /// upper left. None while no image is picked or a tool is on.
    pub fn image_corners(&self) -> Option<(usize, [[f64; 2]; 4])> {
        let Some(MarkPick::Image(k)) = self.pick.filter(|_| !self.busy() && !self.transforming) else { return None };
        let [lo, hi] = self.images.get(k)?.bounds;
        Some((k, [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]))
    }

    /// Image `k` with corner `corner` dragged to `q`: the opposite corner stays, and it keeps its
    /// proportions, no smaller than a centimetre.
    pub fn image_sized(&self, k: usize, corner: usize, q: [f64; 2]) -> Option<[[f64; 2]; 2]> {
        let (_, corners) = self.image_corners().filter(|(picked, _)| *picked == k)?;
        let fixed = corners[(corner + 2) % 4];
        let was = corners[corner];
        let (w, h) = ((was[0] - fixed[0]).abs(), (was[1] - fixed[1]).abs());
        if w < 1e-9 || h < 1e-9 { return None; }
        // the larger of the two ways the pointer went says how large
        let factor = ((q[0] - fixed[0]).abs() / w).max((q[1] - fixed[1]).abs() / h).max(0.01 / w.min(h));
        let to = [fixed[0] + (was[0] - fixed[0]) * factor, fixed[1] + (was[1] - fixed[1]) * factor];
        Some([[fixed[0].min(to[0]), fixed[1].min(to[1])], [fixed[0].max(to[0]), fixed[1].max(to[1])]])
    }

    /// The section whose mark is under the pointer, and where it is on the screen: its start and
    /// its end.
    pub(crate) fn section_at(&self, screen: &Screen, pointer: Point) -> Option<(usize, [Point; 2])> {
        self.sections.iter().zip(&self.section_marks)
            .filter_map(|((_, from, to), k)| {
                let (a, b) = (self.px(screen, *from)?, self.px(screen, *to)?);
                Some((*k, [a, b], near(a, b, pointer)))
            })
            .filter(|(_, _, d)| *d <= PICK)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(k, ends, _)| (k, ends))
    }

    /// The line of the section at place `k` of the document's, as this layer has it.
    pub(crate) fn section_line(&self, k: usize) -> Option<([f64; 2], [f64; 2])> {
        let i = self.section_marks.iter().position(|m| *m == k)?;
        let (_, from, to) = self.sections.get(i)?;
        Some((*from, *to))
    }

    /// The grips of the crop's frame: the middle of each side, in the drawing. None while the
    /// frame does not stand or a tool is on.
    pub fn crop_grips(&self) -> Option<[(crate::app::paper::Side, [f64; 2]); 4]> {
        use crate::app::paper::Side;
        let (lo, hi) = self.crop_region.filter(|_| self.crop_frame && !self.busy() && !self.transforming)?;
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        Some([(Side::Left, [lo[0], mid[1]]), (Side::Right, [hi[0], mid[1]]), (Side::Bottom, [mid[0], lo[1]]), (Side::Top, [mid[0], hi[1]])])
    }

    /// The side of the crop's frame whose grip is under the pointer.
    pub(crate) fn crop_grip_at(&self, screen: &Screen, pointer: Point) -> Option<crate::app::paper::Side> {
        self.crop_grips()?.into_iter().find(|(_, q)| self.px(screen, *q).is_some_and(|p| p.distance(pointer) <= GRIP)).map(|(side, _)| side)
    }

    /// The crop with `side` taken to drawing point `q`: no narrower than a decimetre.
    pub(crate) fn crop_with(&self, side: crate::app::paper::Side, q: [f64; 2]) -> Option<([f64; 2], [f64; 2])> {
        use crate::app::paper::Side;
        let (mut lo, mut hi) = self.crop_region?;
        match side {
            Side::Left => lo[0] = q[0].min(hi[0] - 0.1),
            Side::Right => hi[0] = q[0].max(lo[0] + 0.1),
            Side::Bottom => lo[1] = q[1].min(hi[1] - 0.1),
            Side::Top => hi[1] = q[1].max(lo[1] + 0.1),
        }
        Some((lo, hi))
    }

    pub fn busy(&self) -> bool {
        self.measuring || self.cutting || self.noting.is_some() || self.labelling.is_some() || self.drawing.is_some() || self.level_copying
    }

    /// Ends the polyline being drawn: through the points clicked, and back to the first when it
    /// is closed. One point alone is let go.
    pub(crate) fn end_polyline(&self, state: &mut MarksState, closed: bool) -> Option<canvas::Action<Message>> {
        let mut points = std::mem::take(&mut state.points);
        let kind = self.drawing.filter(|_| self.goes_through()).unwrap_or(DrawKind::Polyline);
        // a region or a mask is always closed, and has three corners at least
        if points.len() < self.least_points() {
            return Some(canvas::Action::request_redraw().and_capture());
        }
        if closed || kind.fills() {
            points.push(points[0]);
        }
        Some(self.drew(kind, &points))
    }

    /// The spline picked: its first line and what it is, the points it goes through or is drawn
    /// towards. Those points are its grips: one dragged, the curve follows where it is put.
    pub fn spline_picked(&self) -> Option<(usize, crate::document::SplineForm)> {
        let MarkPick::Line(k) = self.pick.filter(|_| self.edits && !self.busy() && !self.transforming)? else { return None };
        let shape = self.shapes.iter().find(|s| s.kind == crate::document::ShapeKind::Spline && s.run().contains(&k) && s.run().end <= self.own_lines)?;
        Some((shape.first, crate::document::SplineForm::of(self.lines.get(shape.run())?)?))
    }

    /// The point of the spline picked whose grip is under the pointer.
    pub(crate) fn spline_grip_at(&self, screen: &Screen, pointer: Point) -> Option<usize> {
        let (_, spline) = self.spline_picked()?;
        spline.points.iter().position(|q| self.px(screen, *q).is_some_and(|p| p.distance(pointer) <= GRIP))
    }

    /// Where a point of the shape line `k` is of goes when its grip is dragged to the pointer:
    /// onto what the drawing tools snap to, but not onto that shape itself, whose old place
    /// would hold it there; else where the pointer is.
    pub(crate) fn grip_to(&self, screen: &Screen, pointer: Point, k: usize) -> Option<[f64; 2]> {
        use glam::DVec2;
        let own = self.lines.get(self.run_of(k)).unwrap_or_default();
        let of_it = |q: DVec2| own.iter().any(|[a, b]| {
            let (a, b) = (DVec2::from(*a), DVec2::from(*b));
            q.distance(a + (b - a) * bim_core::predicates::along_segment(q, a, b)) < 1e-6
        });
        self.object_snap(screen, pointer, None).map(|(q, _)| q).filter(|q| !of_it(DVec2::from(*q))).or_else(|| self.at(screen, pointer))
    }

    /// The lines that are one thing with line `k` of the view: its shape's, or itself.
    pub fn run_of(&self, k: usize) -> std::ops::Range<usize> {
        let group = self.groups.iter().find(|g| g.contains(&k)).cloned();
        group.or_else(|| self.shapes.iter().find(|s| s.run().contains(&k)).map(|s| s.run())).unwrap_or(k..k + 1)
    }

    /// The tools of two clicks (dimension, section, drawing), which snap to the view's lines.
    pub(crate) fn two_clicks(&self) -> bool {
        self.measuring || self.cutting || self.drawing.is_some()
    }

    /// Where a drawing tool's click lands: on an object snap of what is drawn there (see
    /// [`Osnap`]), `from` being the point clicked before; else on the point under the pointer.
    pub(crate) fn draw_snap(&self, screen: &Screen, pointer: Point, points: &[[f64; 2]]) -> Option<([f64; 2], Option<Osnap>)> {
        use glam::DVec2;
        let from = points.last().copied();
        let lined = matches!(self.drawing, Some(DrawKind::Line | DrawKind::Polyline | DrawKind::Spline | DrawKind::SplineControl | DrawKind::Region | DrawKind::Mask | DrawKind::Sign(SignKind::Section | SignKind::Bars | SignKind::Pen | SignKind::Joint | SignKind::Area | SignKind::Repeat | SignKind::Cloud)));
        let (point, mark) = match self.object_snap(screen, pointer, from) {
            Some((q, kind)) => (q, Some(kind)),
            None if self.tracking.is_some() => {
                let at = DVec2::from(self.at(screen, pointer)?);
                let (q, kind) = self.snaps.track(from.filter(|_| lined).map(DVec2::from), at);
                (q.to_array(), kind.map(|_| Osnap::Tracking))
            }
            None => (self.at(screen, pointer)?, None),
        };
        let Some(start) = from.filter(|_| lined).map(DVec2::from) else { return Some((point, mark)) };
        let at = DVec2::from(point);
        let held = if let Some(angles) = self.tracking.filter(|_| self.shift || (self.snaps.ortho && !self.snaps.polar)) {
            let last = points.iter().rev().nth(1).map(|p| {
                let d = start - DVec2::from(*p);
                d.y.atan2(d.x).to_degrees()
            });
            angles.lock(start, at, last)
        } else if self.snaps.square {
            crate::app::kinds::modeller::snaps::squared(start, at)
        } else {
            return Some((point, mark));
        };
        Some((held.to_array(), mark.filter(|_| held.distance(at) < 1e-9).or(Some(Osnap::Tracking))))
    }

    /// The object snap under the pointer, as a drafting program has them: the nearest of the
    /// ends, middles and crossings of the straight lines there, the centres and quadrants of the
    /// circles, arcs and ellipses (a centre is taken from on its curve too) and where a line from
    /// `from` touches a circle or an arc; else the foot of the
    /// perpendicular from `from` on the line under the pointer; else the nearest point of that
    /// line. Of two as near, the one named first wins.
    pub fn object_snap(&self, screen: &Screen, pointer: Point, from: Option<[f64; 2]>) -> Option<([f64; 2], Osnap)> {
        let s = self.snaps;
        if !(s.end || s.middle || s.center || s.grid || s.line || s.intersection || s.perpendicular || s.tangent) { return None; }
        let reach = 2.0 * PICK;
        let own = self.own_lines.min(self.lines.len());
        // the view's own lines that are a round shape are no straight lines
        let round = |k: usize| self.shapes.iter().find(|s| s.run().contains(&k)).filter(|s| matches!(s.kind, crate::document::ShapeKind::Circle | crate::document::ShapeKind::Arc | crate::document::ShapeKind::Ellipse | crate::document::ShapeKind::Spline));
        let straight: Vec<[[f64; 2]; 2]> = (0..own).filter(|k| round(*k).is_none()).map(|k| self.lines[k]).collect();
        let away = |q: [f64; 2]| self.px(screen, q).map(|c| c.distance(pointer));
        let on_line = |g: &[[f64; 2]; 2]| self.px(screen, g[0]).zip(self.px(screen, g[1])).map(|(a, b)| near(a, b, pointer));
        // the lines under the pointer: only those can give it a point
        let mut under: Vec<[[f64; 2]; 2]> = straight.iter().copied().filter(|g| on_line(g).is_some_and(|d| d <= reach)).collect();
        let drawn_here = under.len();
        // and what the view shows of the model there; its own lines are in that too, and are had
        // already (a circle's chords are no lines)
        let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
        let owned = |g: &[[f64; 2]; 2]| self.lines[..own].iter().any(|o| (same(o[0], g[0]) && same(o[1], g[1])) || (same(o[0], g[1]) && same(o[1], g[0])));
        let shown = self.cut.iter().flat_map(|c| crate::drawing::drawn(c)).map(|g| [[g[0][0] as f64, g[0][1] as f64], [g[1][0] as f64, g[1][1] as f64]]);
        under.extend(shown.filter(|g| on_line(g).is_some_and(|d| d <= reach)).filter(|g| !owned(g)));
        let mut points: Vec<([f64; 2], Osnap)> = Vec::new();
        for (k, g) in under.iter().enumerate() {
            // (the view's own lines keep the ends they were drawn with)
            points.extend(g.iter().filter(|q| k < drawn_here || !self.goes_straight_on(**q)).map(|q| (*q, Osnap::End)));
            points.extend([([(g[0][0] + g[1][0]) / 2.0, (g[0][1] + g[1][1]) / 2.0], Osnap::Middle)]);
        }
        let ordinary = under.len();
        under.extend(self.snap_grids.iter().copied().filter(|g| on_line(g).is_some_and(|d| d <= reach)));
        for g in &under[ordinary..] {
            points.extend([(g[0], Osnap::Grid), (g[1], Osnap::Grid)]);
        }
        for (i, g) in under.iter().enumerate() {
            for (j, h) in under.iter().enumerate().skip(i + 1) {
                if !s.intersection && j < ordinary { continue; }
                let (u, v) = ([g[1][0] - g[0][0], g[1][1] - g[0][1]], [h[1][0] - h[0][0], h[1][1] - h[0][1]]);
                let det = u[0] * v[1] - u[1] * v[0];
                if det.abs() < 1e-12 {
                    continue;
                }
                let w = [h[0][0] - g[0][0], h[0][1] - g[0][1]];
                let (t, r) = ((w[0] * v[1] - w[1] * v[0]) / det, (w[0] * u[1] - w[1] * u[0]) / det);
                if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&r) {
                    points.push(([g[0][0] + u[0] * t, g[0][1] + u[1] * t], Osnap::Crossing));
                }
            }
        }
        // the round shapes: their centre, their quadrants (a circle's), their ends (an arc's)
        let mut centre_of_curve = None;
        for shape in self.shapes.iter().filter(|s| s.run().end <= own) {
            use crate::document::ShapeKind as K;
            let lines = &self.lines[shape.run()];
            if shape.kind == K::Spline {
                points.extend(lines.first().map(|g| (g[0], Osnap::End)).into_iter().chain(lines.last().map(|g| (g[1], Osnap::End))));
            }
            let Some(centre) = (match shape.kind {
                K::Circle | K::Ellipse => Some(mean(lines.iter().map(|g| g[0]))),
                K::Arc => lines.first().zip(lines.get(lines.len() / 2)).zip(lines.last()).and_then(|((a, m), b)| circumcentre(a[0], m[0], b[1])),
                _ => None,
            }) else {
                continue;
            };
            points.push((centre, Osnap::Centre));
            if let (true, Some(from)) = (s.tangent && shape.kind != K::Ellipse, from) {
                let radius = lines.first().map_or(0.0, |g| (g[0][0] - centre[0]).hypot(g[0][1] - centre[1]));
                // (an arc is touched only where it runs: within what its chords leave of it)
                let touched = crate::app::kinds::modeller::snaps::tangent_points(from.into(), centre.into(), radius);
                points.extend(touched.into_iter().flatten().map(|q| q.to_array()).filter(|q| lines.iter().any(|g| bim_core::predicates::to_segment(*q, g[0], g[1]) < 0.01 * radius)).map(|q| (q, Osnap::Tangent)));
            }
            if shape.kind == K::Circle {
                let radius = lines.first().map_or(0.0, |g| (g[0][0] - centre[0]).hypot(g[0][1] - centre[1]));
                points.extend([[radius, 0.0], [0.0, radius], [-radius, 0.0], [0.0, -radius]].map(|d| ([centre[0] + d[0], centre[1] + d[1]], Osnap::Quadrant)));
            }
            if shape.kind == K::Arc {
                points.extend(lines.first().map(|g| (g[0], Osnap::End)).into_iter().chain(lines.last().map(|g| (g[1], Osnap::End))));
            }
            if centre_of_curve.is_none() && lines.iter().any(|g| on_line(g).is_some_and(|d| d <= reach)) {
                centre_of_curve = Some(centre);
            }
        }
        let nearest = points
            .into_iter()
            .filter(|(_, kind)| match kind {
                Osnap::End => s.end,
                Osnap::Middle => s.middle,
                Osnap::Centre | Osnap::Quadrant => s.center,
                _ => true,
            })
            .filter_map(|(q, kind)| Some((q, kind, away(q)?)))
            .filter(|(_, _, d)| *d <= reach)
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)));
        if let Some((q, kind, _)) = nearest {
            return Some((q, kind));
        }
        if let Some(centre) = centre_of_curve.filter(|_| s.center) {
            return Some((centre, Osnap::Centre));
        }
        // on a line, away from its points: square to it from the last point, else the nearest on it
        let here = self.at(screen, pointer)?;
        let foot = |g: &[[f64; 2]; 2], q: [f64; 2]| {
            let u = [g[1][0] - g[0][0], g[1][1] - g[0][1]];
            let t = ((q[0] - g[0][0]) * u[0] + (q[1] - g[0][1]) * u[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-300);
            ((0.0..=1.0).contains(&t)).then(|| [g[0][0] + u[0] * t, g[0][1] + u[1] * t])
        };
        let line = under.iter().min_by(|a, b| on_line(a).unwrap_or(f32::MAX).total_cmp(&on_line(b).unwrap_or(f32::MAX)))?;
        if let Some(square) = from.filter(|_| s.perpendicular).and_then(|q| foot(line, q)).filter(|q| away(*q).is_some_and(|d| d <= reach)) {
            return Some((square, Osnap::Square));
        }
        if !s.line { return None; }
        foot(line, here).map(|q| (q, Osnap::Nearest))
    }

    /// A section's mark on the floor plan, as a sheet draws it: its line dash-dotted, at each end
    /// an arrow the way it looks (to the left of `from` -> `to`) and its letter past it.
    pub(crate) fn draw_section(&self, frame: &mut Frame, screen: &Screen, from: [f64; 2], to: [f64; 2], letter: String, color: Color) {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let run = dx.hypot(dy);
        let (Some(a), Some(b)) = (self.px(screen, from), self.px(screen, to)) else { return };
        if run <= 0.0 {
            return;
        }
        let mut line = Stroke::default().with_color(color).with_width(1.0);
        line.line_dash = canvas::LineDash { segments: &[10.0, 3.0, 2.0, 3.0], offset: 0 };
        frame.stroke(&Path::line(a, b), line);
        let look = [-dy / run, dx / run];
        for (end, at) in [(from, a), (to, b)] {
            // the way it looks, on screen
            let Some(ahead) = self.px(screen, [end[0] + look[0], end[1] + look[1]]) else { continue };
            let d = ahead - at;
            let length = (d.x * d.x + d.y * d.y).sqrt().max(1e-3);
            let unit = iced::Vector::new(d.x / length, d.y / length);
            frame.stroke(&Path::line(at, at + unit * SECTION_ARROW), Stroke::default().with_color(color).with_width(1.6));
            if !letter.is_empty() {
                frame.fill_text(canvas::Text {
                    content: letter.clone(),
                    position: at + unit * (SECTION_ARROW * 1.8),
                    align_x: alignment::Horizontal::Center.into(),
                    align_y: alignment::Vertical::Center,
                    size: iced::Pixels(12.0),
                    color,
                    font: openaec_ui::fonts::MEDIUM,
                    ..canvas::Text::default()
                });
            }
        }
    }
}
