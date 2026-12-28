use super::*;

/// What is drawn by hand on the views, and what was chosen for them: per view its path, its
/// lines, the shapes among them and its choices.
pub type Drawn = Vec<(String, Vec<[[f64; 2]; 2]>, Vec<Shape>, ViewChoices)>;

/// What was picked or typed for a view that is part of its history: its kind of drawing and its
/// scale, where a floor plan is cut and how deep it looks, how it shows bars, what a pile legend says that no pile does, and the own lines of the
/// general notes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewChoices {
    drawing: Option<String>,
    scale: f64,
    /// A floor plan's cut and depth.
    range: Option<(f64, f64)>,
    lines: Option<Value>,
    bars: BarChoices,
    legend: [Option<Value>; LEGEND_CHOICES.len()],
}

/// The keys of a pile legend that are typed or picked; the others are made from the piles.
const LEGEND_CHOICES: [&str; 8] = ["layout", "report", "advice", "execution", "datum", "cutoffs", "foot", "uncut"];

/// What was picked for how a view shows its members, for each of [`BAR_CHOICES`].
pub type BarChoices = [Option<String>; BAR_CHOICES.len()];

/// The keys of a view's presentation that say how it shows bars: as lines or as thick as they
/// are, and what they are coloured by; which members a plan seen from below names; what a
/// structural plan says of its floors and its walls, and whether it says the same once; and how high a table is before it goes on beside itself.
pub const BAR_CHOICES: [&str; 7] = ["bar_look", "bar_colours", "member_names", "floor_names", "wall_names", "label_repeat", "table_high"];

fn bar_choices(presentation: &Value) -> [Option<&str>; BAR_CHOICES.len()] {
    BAR_CHOICES.map(|key| presentation[key].as_str())
}

fn legend_choices(presentation: &Value) -> [Option<&Value>; LEGEND_CHOICES.len()] {
    LEGEND_CHOICES.map(|key| presentation.get("legend")?.get(key))
}

fn own_lines(presentation: &Value) -> Option<&Value> {
    presentation.get("schedule")?.get("lines")
}

fn kept_choices(presentation: &Value, drawing: &Option<String>, scale: f64, range: Option<(f64, f64)>) -> ViewChoices {
    ViewChoices { drawing: drawing.clone(), scale, range, lines: own_lines(presentation).cloned(), bars: bar_choices(presentation).map(|c| c.map(str::to_string)), legend: legend_choices(presentation).map(|c| c.cloned()) }
}

fn put_choices(presentation: &mut Value, choices: &ViewChoices) {
    let Some(all) = presentation.as_object_mut() else { return };
    if let (Some(lines), Some(notes)) = (&choices.lines, all.get_mut("schedule").and_then(Value::as_object_mut)) {
        notes.insert("lines".into(), lines.clone());
    }
    if let Some(legend) = all.get_mut("legend").and_then(Value::as_object_mut) {
        for (key, choice) in LEGEND_CHOICES.into_iter().zip(&choices.legend) {
            match choice {
                Some(choice) => legend.insert(key.to_string(), choice.clone()),
                None => legend.remove(key),
            };
        }
    }
    for (key, choice) in BAR_CHOICES.into_iter().zip(&choices.bars) {
        match choice {
            Some(choice) => all.insert(key.to_string(), choice.as_str().into()),
            None => all.remove(key),
        };
    }
}

/// A spline drawn on a view, as its lines say: the points that make it, whether it is closed,
/// and whether those are control points it is drawn towards (else points it goes through).
#[derive(Debug, Clone, PartialEq)]
pub struct SplineForm {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
    pub control: bool,
}

impl SplineForm {
    /// The spline these lines are, found again from their corners; none when they are none.
    pub fn of(lines: &[[[f64; 2]; 2]]) -> Option<SplineForm> {
        let corners: Vec<glam::DVec2> = lines.first().map(|l| glam::DVec2::from(l[0])).into_iter().chain(lines.iter().map(|l| glam::DVec2::from(l[1]))).collect();
        let flat = |points: Vec<glam::DVec2>| points.into_iter().map(|p| p.to_array()).collect();
        if let Some((points, closed)) = bim_core::curve::fit_points(&corners) {
            return Some(SplineForm { points: flat(points), closed, control: false });
        }
        bim_core::curve::control_points(&corners).map(|points| SplineForm { points: flat(points), closed: false, control: true })
    }

    /// Its curve, as corners of short lines.
    pub fn curve(&self) -> Vec<[f64; 2]> {
        let points: Vec<glam::DVec2> = self.points.iter().map(|q| glam::DVec2::from(*q)).collect();
        let curve = if self.control { bim_core::curve::towards(&points) } else { bim_core::curve::through(&points, self.closed) };
        curve.into_iter().map(|p| p.to_array()).collect()
    }

    /// Its lines.
    pub fn lines(&self) -> Vec<[[f64; 2]; 2]> {
        self.curve().windows(2).map(|w| [w[0], w[1]]).collect()
    }

    /// The same with a point more near `at`: where the curve passes nearest it, after the point
    /// that span starts at; of control points, on the leg between two of them nearest it.
    pub fn with_point_at(&self, at: [f64; 2]) -> SplineForm {
        let at = glam::DVec2::from(at);
        let near = |a: glam::DVec2, b: glam::DVec2| {
            let along = (b - a).length_squared();
            let t = if along > 1e-18 { ((at - a).dot(b - a) / along).clamp(0.0, 1.0) } else { 0.0 };
            a + (b - a) * t
        };
        let mut next = self.clone();
        let legs: Vec<[glam::DVec2; 2]> = if self.control {
            self.points.windows(2).map(|w| [w[0].into(), w[1].into()]).collect()
        } else {
            self.curve().windows(2).map(|w| [w[0].into(), w[1].into()]).collect()
        };
        let Some((leg, on)) = legs.iter().enumerate().map(|(k, [a, b])| (k, near(*a, *b))).min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at))) else { return next };
        // of a curve through points: the span that chord is of, counted along the points
        let after = if self.control {
            leg
        } else {
            let n = self.points.len();
            let spans = if self.closed { n } else { n - 1 };
            let mut passed = 0;
            (0..spans).find(|k| {
                let (a, b) = (glam::DVec2::from(self.points[*k]), glam::DVec2::from(self.points[(*k + 1) % n]));
                passed += ((a.distance(b) / 0.5).ceil() as usize).clamp(8, 24);
                leg < passed
            }).unwrap_or(spans.saturating_sub(1))
        };
        next.points.insert(after + 1, on.to_array());
        next
    }
}

/// The points a spline of these lines was drawn through or towards, and whether it is closed.
pub fn spline_fit(lines: &[[[f64; 2]; 2]]) -> Option<(Vec<[f64; 2]>, bool)> {
    SplineForm::of(lines).map(|s| (s.points, s.closed))
}

impl Document {
    /// The lines of a view that are no model: the shapes and leaders of its tags.
    pub fn view_lines(&self, path: &str) -> &[[[f64; 2]; 2]] {
        if let Some(p) = self.plan(path) {
            return &p.lines;
        }
        self.section(path).map_or(&[], |s| &s.lines[..])
    }

    /// The shapes drawn on a view: the runs of its lines that are one thing each.
    pub fn view_shapes(&self, path: &str) -> &[Shape] {
        if let Some(p) = self.plan(path) {
            return &p.shapes;
        }
        self.section(path).map_or(&[], |s| &s.shapes[..])
    }

    /// What is drawn by hand on every view: its path, its lines and the shapes among them. For
    /// the history, which takes a line drawn or removed back as it takes back an element.
    pub fn drawn(&self) -> Drawn {
        let plans = self.plans.iter().map(|p| (p.path.clone(), p.lines.clone(), p.shapes.clone(), kept_choices(&p.presentation, &p.drawing, p.scale, Some((p.cut, p.depth)))));
        plans.chain(self.sections.iter().map(|s| (s.path.clone(), s.lines.clone(), s.shapes.clone(), kept_choices(&s.presentation, &s.drawing, s.scale, None)))).collect()
    }

    /// Whether what is drawn on the views is `drawn` (see [`Document::drawn`]), without copying.
    pub fn drawn_is(&self, drawn: &Drawn) -> bool {
        let plans = self.plans.iter().map(|p| (&p.path, &p.lines, &p.shapes, &p.presentation, &p.drawing, (p.scale, Some((p.cut, p.depth)))));
        let mut now = plans.chain(self.sections.iter().map(|s| (&s.path, &s.lines, &s.shapes, &s.presentation, &s.drawing, (s.scale, None))));
        let mut then = drawn.iter();
        loop {
            match (now.next(), then.next()) {
                (None, None) => return true,
                (Some((path, lines, shapes, shown, drawing, scale)), Some((p, l, s, kept)))
                    if path == p && lines == l && shapes == s && *drawing == kept.drawing && scale == (kept.scale, kept.range) && own_lines(shown) == kept.lines.as_ref() && bar_choices(shown) == kept.bars.each_ref().map(Option::as_deref) && legend_choices(shown) == kept.legend.each_ref().map(Option::as_ref) => {}
                _ => return false,
            }
        }
    }

    /// Puts back what was drawn on the views (see [`Document::drawn`]): a view that is still
    /// there gets its lines as they were then; one made since has none.
    pub fn set_drawn(&mut self, drawn: &Drawn) {
        let then = |path: &str| drawn.iter().find(|(p, ..)| p == path).map(|(_, lines, shapes, _)| (lines.clone(), shapes.clone())).unwrap_or_default();
        // (a view made since keeps how it shows bars)
        let bars = |path: &str| drawn.iter().find(|(p, ..)| p == path).map(|(.., bars)| bars);
        for p in self.plans.iter_mut() {
            (p.lines, p.shapes) = then(&p.path);
            if let Some(bars) = bars(&p.path) {
                put_choices(&mut p.presentation, bars);
                (p.drawing, p.scale) = (bars.drawing.clone(), bars.scale);
                (p.cut, p.depth) = bars.range.unwrap_or((p.cut, p.depth));
            }
        }
        for s in self.sections.iter_mut() {
            (s.lines, s.shapes) = then(&s.path);
            if let Some(bars) = bars(&s.path) {
                put_choices(&mut s.presentation, bars);
                (s.drawing, s.scale) = (bars.drawing.clone(), bars.scale);
            }
        }
    }

    /// A view's lines and the shapes among them.
    fn drawn_mut(&mut self, path: &str) -> Option<(&mut Vec<[[f64; 2]; 2]>, &mut Vec<Shape>)> {
        // (the line types of the lines go with them: see `copy_line_types` and `remove_view_line`)
        if let Some(p) = self.plans.iter_mut().find(|p| p.path == path) {
            return Some((&mut p.lines, &mut p.shapes));
        }
        self.sections.iter_mut().find(|s| s.path == path).map(|s| (&mut s.lines, &mut s.shapes))
    }

    /// Adds lines to a view's drawing (its own points, metres), each a line of its own; one
    /// without length or with a point that is not finite is left out. How many were added.
    pub fn add_view_lines(&mut self, view: &str, lines: &[[[f64; 2]; 2]]) -> usize {
        let Some((own, _)) = self.drawn_mut(view) else { return 0 };
        let before = own.len();
        own.extend(lines.iter().filter(|l| l.iter().flatten().all(|v| v.is_finite()) && l[0] != l[1]));
        own.len() - before
    }

    /// Adds a shape to a view's drawing: its lines, kept together as one thing. A shape of one
    /// line is that line. How many lines were added.
    pub fn add_view_shape(&mut self, view: &str, kind: ShapeKind, lines: &[[[f64; 2]; 2]]) -> usize {
        let Some((own, shapes)) = self.drawn_mut(view) else { return 0 };
        let first = own.len();
        own.extend(lines.iter().filter(|l| l.iter().flatten().all(|v| v.is_finite()) && l[0] != l[1]));
        let count = own.len() - first;
        if count > 1 {
            shapes.push(Shape { kind, first, count });
        }
        count
    }

    /// The lines of a view that are one thing with its line `index`: the run of its shape and
    /// what that is, or the line alone.
    pub fn shape_of(&self, view: &str, index: usize) -> (std::ops::Range<usize>, Option<ShapeKind>) {
        match self.view_shapes(view).iter().find(|s| s.run().contains(&index)) {
            Some(s) => (s.run(), Some(s.kind)),
            None => (index..index + 1, None),
        }
    }

    /// Puts the lines `run` of a view's drawing through `map`: where they are, or (`copy`) as new
    /// lines after the others, a shape again when they were one. The run they are in now.
    pub fn map_view_lines(&mut self, view: &str, run: std::ops::Range<usize>, copy: bool, map: &dyn Fn([f64; 2]) -> [f64; 2]) -> Option<std::ops::Range<usize>> {
        let kind = self.view_shapes(view).iter().find(|s| s.run() == run).map(|s| s.kind);
        let (own, shapes) = self.drawn_mut(view)?;
        if run.is_empty() || run.end > own.len() {
            return None;
        }
        let mapped: Vec<[[f64; 2]; 2]> = own[run.clone()].iter().map(|l| [map(l[0]), map(l[1])]).collect();
        if !mapped.iter().flatten().flatten().all(|v| v.is_finite()) {
            return None;
        }
        if !copy {
            own[run.clone()].copy_from_slice(&mapped);
            return Some(run);
        }
        let first = own.len();
        own.extend(mapped);
        if let Some(kind) = kind {
            shapes.push(Shape { kind, first, count: run.len() });
        }
        // the copies hold the types of the lines they copy
        if let Some(held) = self.line_types_mut(view) {
            let types: Vec<Option<String>> = run.clone().map(|k| held.get(k).cloned().flatten()).collect();
            if types.iter().any(Option::is_some) {
                held.resize(first, None);
                held.extend(types);
            }
        }
        Some(first..first + run.len())
    }

    /// Gives line `index` of a view's drawing other ends. False for a line that is none.
    pub fn set_view_line(&mut self, view: &str, index: usize, line: [[f64; 2]; 2]) -> bool {
        let Some((own, _)) = self.drawn_mut(view) else { return false };
        if index >= own.len() || line[0] == line[1] || !line.iter().flatten().all(|v| v.is_finite()) {
            return false;
        }
        own[index] = line;
        true
    }

    /// Makes the shape that line `index` of a view is part of loose lines again. False when the
    /// line is of no shape.
    pub fn explode_view_shape(&mut self, view: &str, index: usize) -> bool {
        let Some((_, shapes)) = self.drawn_mut(view) else { return false };
        let before = shapes.len();
        shapes.retain(|s| !s.run().contains(&index));
        shapes.len() != before
    }

    /// Removes a line of a view's drawing, with the shape it is part of.
    pub fn remove_view_line(&mut self, view: &str, index: usize) -> bool {
        let (run, _) = self.shape_of(view, index);
        let Some((own, _)) = self.drawn_mut(view) else { return false };
        if run.end > own.len() {
            return false;
        }
        own.drain(run.clone());
        if let Some(held) = self.line_types_mut(view) {
            if run.start < held.len() {
                held.drain(run.start..run.end.min(held.len()));
            }
        }
        let Some((_, shapes)) = self.drawn_mut(view) else { return false };
        shapes.retain(|s| s.first != run.start || s.count != run.len());
        // the shapes after it count their lines from where they are now
        for s in shapes.iter_mut().filter(|s| s.first >= run.end) {
            s.first -= run.len();
        }
        true
    }

    /// The spline that line `index` of a view is part of, with the place of its first line;
    /// none for a line of anything else.
    pub fn spline_at(&self, view: &str, index: usize) -> Option<(usize, SplineForm)> {
        let (run, kind) = self.shape_of(view, index);
        if kind != Some(ShapeKind::Spline) {
            return None;
        }
        Some((run.start, SplineForm::of(self.view_lines(view).get(run)?)?))
    }

    /// Its points, with the place of its first line and whether it is closed.
    pub fn spline_points(&self, view: &str, index: usize) -> Option<(usize, Vec<[f64; 2]>, bool)> {
        self.spline_at(view, index).map(|(first, s)| (first, s.points, s.closed))
    }

    /// Draws the spline that line `index` of a view is part of again as `next`, of the line type
    /// it had. Not when `next` is no spline of as many points as it says (two moved onto each
    /// other). Whether anything changed.
    fn redraw_spline(&mut self, view: &str, index: usize, next: &SplineForm) -> bool {
        let lines = next.lines();
        if lines.is_empty() || SplineForm::of(&lines).is_none_or(|found| found.points.len() != next.points.len()) {
            return false;
        }
        let (run, kind) = self.shape_of(view, index);
        if kind != Some(ShapeKind::Spline) {
            return false;
        }
        let (first, was, now) = (run.start, run.len(), lines.len());
        let Some((own, shapes)) = self.drawn_mut(view) else { return false };
        own.splice(run.clone(), lines);
        for s in shapes.iter_mut() {
            if s.first == first && s.count == was {
                s.count = now;
            } else if s.first >= run.end {
                s.first = s.first + now - was;
            }
        }
        if let Some(held) = self.line_types_mut(view) {
            if first < held.len() {
                let same = held[first].clone();
                let end = run.end.min(held.len());
                held.splice(first..end, std::iter::repeat_n(same, now));
            }
        }
        true
    }

    /// Moves point `k` of the spline that line `index` of a view is part of to `to`.
    pub fn set_spline_point(&mut self, view: &str, index: usize, k: usize, to: [f64; 2]) -> bool {
        let Some((_, mut spline)) = self.spline_at(view, index) else { return false };
        if k >= spline.points.len() || !to.iter().all(|v| v.is_finite()) || spline.points[k] == to {
            return false;
        }
        spline.points[k] = to;
        self.redraw_spline(view, index, &spline)
    }

    /// Gives that spline a point more near `at` (see [`SplineForm::with_point_at`]).
    pub fn add_spline_point(&mut self, view: &str, index: usize, at: [f64; 2]) -> bool {
        let Some((_, spline)) = self.spline_at(view, index) else { return false };
        at.iter().all(|v| v.is_finite()) && self.redraw_spline(view, index, &spline.with_point_at(at))
    }

    /// Takes point `k` out of that spline; it keeps two points at least.
    pub fn remove_spline_point(&mut self, view: &str, index: usize, k: usize) -> bool {
        let Some((_, mut spline)) = self.spline_at(view, index) else { return false };
        if k >= spline.points.len() || spline.points.len() <= 2 {
            return false;
        }
        spline.points.remove(k);
        // (three points do not close)
        spline.closed &= spline.points.len() >= 3;
        self.redraw_spline(view, index, &spline)
    }

    /// Cuts line `index` drawn on a view in two at the point of it nearest `at`: it ends there,
    /// and a new line right after it goes on to its end, of its line type and in its shape (a
    /// rectangle so cut is a polyline). Gives the place of the new line; none when there is no
    /// such line, the point is at an end of it, or it is a chord of a round shape.
    pub fn split_view_line(&mut self, view: &str, index: usize, at: [f64; 2]) -> Option<usize> {
        let (run, kind) = self.shape_of(view, index);
        if matches!(kind, Some(ShapeKind::Circle | ShapeKind::Arc | ShapeKind::Ellipse | ShapeKind::Spline)) {
            return None;
        }
        let [a, b] = *self.view_lines(view).get(index)?;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length2 = dx * dx + dy * dy;
        if length2 < 1e-12 {
            return None;
        }
        let t = ((at[0] - a[0]) * dx + (at[1] - a[1]) * dy) / length2;
        if !(0.01..=0.99).contains(&t) {
            return None;
        }
        let cut = [a[0] + dx * t, a[1] + dy * t];
        let (own, shapes) = self.drawn_mut(view)?;
        if index >= own.len() {
            return None;
        }
        own[index] = [a, cut];
        own.insert(index + 1, [cut, b]);
        for s in shapes.iter_mut() {
            if s.first == run.start && s.count == run.len() && kind.is_some() {
                s.count += 1;
                if s.kind == ShapeKind::Rectangle {
                    s.kind = ShapeKind::Polyline;
                }
            } else if s.first > index {
                s.first += 1;
            }
        }
        if let Some(held) = self.line_types_mut(view) {
            if index < held.len() {
                let same = held[index].clone();
                held.insert(index + 1, same);
            }
        }
        Some(index + 1)
    }
}
