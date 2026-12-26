//! A sheet fitted in its tab: where the paper and each placed view lie on screen, what is under
//! the pointer, and the points the pointer snaps to.

use super::*;

impl PaperDrawing {
    /// A placed view's frame on the paper (lower left, upper right) and the middle of its cut in
    /// the model.
    pub fn frame(&self, i: usize) -> ([f64; 2], [f64; 2], [f64; 2]) {
        let view = &self.sheet.views[i];
        let middle = self.middle(i);
        // a crop is the frame itself; the whole cut gets a margin
        if let Some((lo, hi)) = self.placed.get(i).and_then(|p| p.crop) {
            return (self.to_paper(i, lo), self.to_paper(i, hi), middle);
        }
        let extent = self.placed.get(i).and_then(|p| p.cut.as_ref()?.extent);
        if let Some((lo, hi)) = extent {
            return (self.to_paper(i, lo.map(f64::from)).map(|x| x - FRAME), self.to_paper(i, hi.map(f64::from)).map(|x| x + FRAME), middle);
        }
        ([view.at[0] - 0.02, view.at[1] - 0.015], [view.at[0] + 0.02, view.at[1] + 0.015], middle)
    }

    /// The model point that placed view `i`'s position on the paper stands for: the middle of
    /// its whole cut, so cropping never moves what is drawn.
    pub(crate) fn middle(&self, i: usize) -> [f64; 2] {
        if let Some(origin) = self.placed.get(i).and_then(|p| p.origin) { return origin; }
        match self.placed.get(i).and_then(|p| p.cut.as_ref()?.extent) {
            Some((lo, hi)) => [(lo[0] + hi[0]) as f64 / 2.0, (lo[1] + hi[1]) as f64 / 2.0],
            None => [0.0, 0.0],
        }
    }

    /// A model point (x, y) of placed view `i` on the paper.
    pub fn to_paper(&self, i: usize, q: [f64; 2]) -> [f64; 2] {
        let view = &self.sheet.views[i];
        let middle = self.middle(i);
        view.to_paper(middle, q)
    }

    /// A paper point in the model of placed view `i`.
    pub fn to_model(&self, i: usize, at: [f64; 2]) -> [f64; 2] {
        let view = &self.sheet.views[i];
        let middle = self.middle(i);
        view.to_model(middle, at)
    }

    /// The crop handles of placed view `i`: the middles of its frame's sides (paper).
    pub fn handles(&self, i: usize) -> [(Side, [f64; 2]); 4] {
        let (lo, hi, _) = self.frame(i);
        let (mx, my) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        [(Side::Left, [lo[0], my]), (Side::Right, [hi[0], my]), (Side::Bottom, [mx, lo[1]]), (Side::Top, [mx, hi[1]])]
    }

    /// The crop handle of the picked view under `pointer` (within [`SNAP`] pixels).
    pub fn handle_at(&self, fit: &Fit, pointer: Point) -> Option<(usize, Side)> {
        let Some(SheetPick::View(i)) = self.pick else { return None };
        (i < self.sheet.views.len()).then_some(())?;
        self.handles(i).into_iter().find(|(_, at)| fit.point(*at).distance(pointer) <= SNAP).map(|(side, _)| (i, side))
    }

    /// The crop of placed view `i` with `side` moved to the paper point `at` (model, at least
    /// 10 cm each way).
    pub(crate) fn crop_to(&self, i: usize, side: Side, at: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let (lo, hi, _) = self.frame(i);
        let (mut lo, mut hi) = (self.to_model(i, lo), self.to_model(i, hi));
        let q = self.to_model(i, at);
        match side {
            Side::Left => lo[0] = q[0].min(hi[0] - 0.1),
            Side::Right => hi[0] = q[0].max(lo[0] + 0.1),
            Side::Bottom => lo[1] = q[1].min(hi[1] - 0.1),
            Side::Top => hi[1] = q[1].max(lo[1] + 0.1),
        }
        (lo, hi)
    }

    /// The model point a click at `at` (paper) on view `i` means: the nearest end of a cut line
    /// within [`SNAP`] pixels, else the point itself.
    pub fn snap(&self, i: usize, at: [f64; 2], fit: &Fit) -> [f64; 2] {
        let pointer = fit.point(at);
        let ends = self.placed.get(i).and_then(|p| p.cut.as_ref()).into_iter().flat_map(|c| c.segments.iter().flatten());
        ends.map(|q| [q[0] as f64, q[1] as f64])
            .map(|q| (q, fit.point(self.to_paper(i, q)).distance(pointer)))
            .filter(|(_, d)| *d <= SNAP)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(|| self.to_model(i, at), |(q, _)| q)
    }

    /// The paper ends of the dimension line of dimension `k` on placed view `i`.
    pub fn dimension_line(&self, i: usize, k: usize) -> Option<([f64; 2], [f64; 2])> {
        let d = self.placed.get(i)?.dimensions.get(k)?;
        let [from,to] = d.measured_ends().map(|q| self.to_paper(i,q));
        let run = (to[0] - from[0]).hypot(to[1] - from[1]);
        (run > 0.0).then(|| {
            let n = [-(to[1] - from[1]) / run * d.paper_offset(), (to[0] - from[0]) / run * d.paper_offset()];
            ([from[0] + n[0], from[1] + n[1]], [to[0] + n[0], to[1] + n[1]])
        })
    }

    /// The witness line of dimension `k` of placed view `i` under the pointer.
    pub(crate) fn witness_hit(&self, fit: &Fit, i: usize, k: usize, pointer: Point) -> Option<usize> {
        let d = self.placed.get(i)?.dimensions.get(k)?;
        crate::app::marks::witness_at(d, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale * d.paper_offset()) as f32, pointer)
    }

    /// The dimension whose line passes within [`PICK`] pixels of `pointer`.
    pub(crate) fn dimension_at(&self, fit: &Fit, pointer: Point) -> Option<(usize, usize)> {
        let near = |a: Point, b: Point| {
            let (ab, ap) = (b - a, pointer - a);
            let t = ((ap.x * ab.x + ap.y * ab.y) / (ab.x * ab.x + ab.y * ab.y).max(1e-6)).clamp(0.0, 1.0);
            (a + ab * t).distance(pointer)
        };
        (0..self.placed.len()).rev().find_map(|i| {
            (0..self.placed[i].dimensions.len()).find_map(|k| {
                let (a, b) = self.dimension_line(i, k)?;
                (near(fit.point(a), fit.point(b)) <= PICK).then_some((i, k))
            })
        })
    }

    /// A tool that takes clicks is on (dimension, section or text).
    pub fn busy(&self) -> bool {
        self.tool || self.section_tool || self.noting.is_some()
    }

    /// Whether the title block or its frame is at `at`: within the block, or within `near` of a line
    /// of the frame, where no view lies.
    pub(crate) fn block_at(&self, at: [f64; 2], near: f64) -> bool {
        if self.view_at(at).is_some() {
            return false;
        }
        let [lo, hi] = self.block.bounds;
        let within = (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1]);
        within || self.frame_lines().any(|(a, b)| {
            let d = [b[0] - a[0], b[1] - a[1]];
            let long = d[0] * d[0] + d[1] * d[1];
            let t = if long > 0.0 { (((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
            (at[0] - a[0] - t * d[0]).hypot(at[1] - a[1] - t * d[1]) <= near
        })
    }

    /// The lines of the frame around the drawing and of the title block.
    pub(super) fn frame_lines(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
        let [w, h] = self.sheet.paper;
        let c = [[0.02, 0.01], [w - 0.01, 0.01], [w - 0.01, h - 0.01], [0.02, h - 0.01]];
        // (a block without lines of its own is a picture of the whole sheet: its edge)
        let own = self.block.owns_frame && !self.block.lines.is_empty();
        (0..4).filter(move |_| !own).map(move |i| (c[i], c[(i + 1) % 4])).chain(self.block.lines.iter().map(|l| (l.a, l.b)))
    }

    /// The field of the title block at paper point `at`, with what it says.
    pub(crate) fn field_at(&self, at: [f64; 2]) -> Option<(bim_library::house::Field, &str)> {
        self.block.fields.iter().find(|(_, [lo, hi], _)| (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])).map(|(f, _, v)| (*f, v.as_str()))
    }

    /// The text's paper capitals in canvas font pixels.
    pub(crate) fn note_size(fit: &Fit, note: &crate::document::Note) -> f32 {
        (note.size * fit.scale) as f32
    }

    /// Where text `k` of placed view `i` is on the canvas.
    pub(crate) fn note_box(&self, fit: &Fit, i: usize, k: usize) -> Option<Rectangle> {
        let note = self.placed.get(i)?.notes.get(k)?;
        let size = Self::note_size(fit, note);
        let at = fit.point(self.to_paper(i, note.at));
        Some(crate::app::marks::note_bounds(note, at, size))
    }

    /// The text under `pointer`, the topmost view first.
    pub(crate) fn note_at(&self, fit: &Fit, pointer: Point) -> Option<(usize, usize)> {
        (0..self.placed.len())
            .rev()
            .find_map(|i| (0..self.placed[i].notes.len()).rev().find(|&k| {
                let note = &self.placed[i].notes[k];
                crate::app::marks::note_contains(note, fit.point(self.to_paper(i,note.at)), Self::note_size(fit,note), pointer, PICK)
            }).map(|k| (i, k)))
    }

    /// The title of placed view `i` as its type draws it; none without a title, or with a custom
    /// caption.
    pub fn title(&self, i: usize) -> Option<crate::document::PlacedTitle> {
        let placed = self.placed.get(i).filter(|p| p.caption && p.title.is_none())?;
        let view = &self.sheet.views[i];
        let at = placed.title_words.1.unwrap_or_else(|| view.title_place(self.frame(i).0));
        Some(crate::document::PlacedTitle::of(&placed.title_type, &placed.title_words.0, view.scale, at))
    }

    /// What the title of placed view `i` takes up on the paper (lower left, upper right).
    pub fn title_box(&self, i: usize) -> Option<([f64; 2], [f64; 2])> {
        let placed = self.placed.get(i).filter(|p| p.caption)?;
        if let Some((p, n)) = &placed.title {
            return Some(([p[0], p[1] - 0.001], [p[0] + n.text.chars().count() as f64 * n.size * 0.53, p[1] + n.size * 1.25]));
        }
        self.title(i).map(|t| (t.lo, t.hi))
    }

    /// The placed view whose title is under a paper point, the topmost first.
    pub fn title_at(&self, at: [f64; 2]) -> Option<usize> {
        (0..self.sheet.views.len()).rev().find(|&i| self.title_box(i).is_some_and(|(lo, hi)| (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])))
    }

    /// The placed view under a paper point, the topmost (last placed) first.
    pub fn view_at(&self, at: [f64; 2]) -> Option<usize> {
        (0..self.sheet.views.len()).rev().find(|&i| {
            let (lo, hi, _) = self.frame(i);
            if self.title_box(i).is_some_and(|(lo, hi)| (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])) { return true; }
            (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])
        })
    }
}

impl PaperDrawing {
    /// The colour of its paper, and that of what is drawn on it.
    pub(super) fn colours(&self) -> (Color, Color) {
        if self.palette.dark { (Color::from_rgb(0.16, 0.16, 0.18), Color::from_rgb(0.9, 0.9, 0.92)) } else { (Color::WHITE, Color::from_rgb(0.08, 0.08, 0.1)) }
    }

    /// The sheet shows its own paper: no picture lies under it that a canvas below draws on its.
    pub(crate) fn paper_shows(&self) -> bool {
        self.sheet.background.is_none() && self.placed.iter().all(|v| v.image.is_none() && v.images.is_empty())
    }

    /// Where a grid line or level of view `i` runs on the canvas, a grid line up to its bubbles.
    pub(super) fn datum_line(&self, fit: &Fit, i: usize, d: &crate::drawing2d::Datum2) -> Vec<Point> {
        d.extended(crate::annotations::GRID_EXTENSION as f64).into_iter().map(|q| fit.point(self.to_paper(i, q))).collect()
    }

    /// See [`PaperUnder`].
    pub(crate) fn draw_under(&self, pen: &mut dyn Pen, fit: Fit) {
        let p = self.palette;
        let corners = |lo: [f64; 2], hi: [f64; 2]| (fit.point([lo[0], hi[1]]), fit.point([hi[0], lo[1]]));
        let ink = if p.dark { Color::from_rgb(0.9, 0.9, 0.92) } else { Color::from_rgb(0.08, 0.08, 0.1) };
        let [w, h] = self.sheet.paper;
        if self.paper_shows() {
            let (at, end) = corners([0.0, 0.0], [w, h]);
            pen.plane(Point::new(at.x + 3.0, at.y + 3.0), Point::new(end.x + 3.0, end.y + 3.0), Color { a: 0.12, ..Color::BLACK });
            pen.plane(at, end, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
        }
        if self.sheet.background.is_none() && !self.block.polygons.is_empty() {
            let [a, b] = self.block.bounds;
            let (at, end) = corners(a, b);
            pen.plane(at, end, Color::WHITE);
        }
        for i in 0..self.sheet.views.len() {
            let Some(placed) = self.placed.get(i) else { continue };
            for fill in &placed.fills {
                let [r, g, b] = fill.color;
                pen.area(&[fill.points.iter().map(|&q| fit.point(self.to_paper(i, q))).collect()], Color::from_rgb8(r, g, b));
            }
            let Some(cut) = placed.cut.as_ref().filter(|c| crate::drawing::drawn(c).next().is_some()) else { continue };
            // what is seen below the cut, thin and grey, then the cut itself within the crop,
            // when there is one
            let crop = placed.crop;
            let piece = |a: &[f32; 2], z: &[f32; 2]| {
                let (a, z) = ([a[0] as f64, a[1] as f64], [z[0] as f64, z[1] as f64]);
                match crop {
                    Some((lo, hi)) => clip(a, z, lo, hi),
                    None => Some((a, z)),
                }
            };
            let per_metre = (fit.scale / self.sheet.views[i].scale) as f32;
            // a picked view is blue in all its lines
            let picked = self.is_picked(SheetPick::View(i));
            let ink = if picked { PICKED } else { ink };
            let blue = |color: Color| if picked { Color { a: color.a, ..PICKED } } else { color };
            if placed.rules.hatched {
                crate::app::hatch::draw_fills(pen, cut, crop, &|q| Some(fit.point(self.to_paper(i, q))), per_metre, (fit.scale / 1000.0) as f32, None);
            } else {
                crate::app::hatch::draw_set_apart(pen, cut, crop, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale / 1000.0) as f32, None);
            }
            let mut lines = |segments: &[[[f32; 2]; 2]], line: Line| {
                let line = Line { color: blue(line.color), ..line };
                pen.lines(&mut segments.iter().filter_map(|[a, z]| piece(a, z)).map(|(a, z)| (fit.point(self.to_paper(i, a)), fit.point(self.to_paper(i, z)))), line);
            };
            // each as the view's kind of drawing draws it at the scale it is placed at
            let (cut_dash, beyond_dash) = (dashes_on_screen(&placed.rules.cut, fit.scale), dashes_on_screen(&placed.rules.beyond, fit.scale));
            lines(&cut.below, line_of(&placed.rules.beyond, Color { a: 0.55, ..ink }, fit.scale, &beyond_dash));
            lines(&cut.segments, line_of(&placed.rules.cut, ink, fit.scale, &cut_dash));
            // the lines the view's filters give a pen of their own
            for inked in &cut.inked {
                let (plain, width) = if inked.cut { (ink, on_screen(fit.scale, placed.rules.cut.width)) } else { (Color { a: 0.55, ..ink }, on_screen(fit.scale, placed.rules.beyond.width)) };
                let color = inked.ink.color.map_or(plain, |c| Color::from_rgb8(c[0], c[1], c[2]));
                lines(&inked.lines, Line::plain(color, inked.ink.wide(width, inked.cut)));
            }
            crate::app::hatch::draw_rounds(pen, cut, crop, &|q| Some(fit.point(self.to_paper(i, q))), per_metre, on_screen(fit.scale, placed.rules.cut.width), blue(placed.rules.cut.colour.map_or(ink, |c| Color::from_rgb8(c[0], c[1], c[2]))));
        }
        // the grid lines and levels, over what is cut
        for (i, placed) in self.placed.iter().enumerate().take(self.sheet.views.len()) {
            let ink = if self.is_picked(SheetPick::View(i)) { PICKED } else { ink };
            for d in &placed.datums {
                crate::app::marks::draw_datum_lines(pen, &self.datum_line(&fit, i, d), &d.name, d.level.is_some(), d.bare, (fit.scale / 1000.0) as f32, &placed.rules.grid, ink, Color::WHITE, crate::app::marks::GridMark::default());
            }
        }
        // what is drawn on the views: a mask covers what the model shows there
        let (paper, _) = self.colours();
        for (i, placed) in self.placed.iter().enumerate().take(self.sheet.views.len()) {
            let ink = if self.is_picked(SheetPick::View(i)) { PICKED } else { ink };
            let to = |q: [f64; 2]| Some(fit.point(self.to_paper(i, q)));
            crate::app::marks::draw_shape_fills(pen, &placed.lines, &placed.shapes, ink, paper, &to);
            crate::app::marks::draw_detail_lines(pen, &placed.lines, &placed.shapes, &placed.pens, placed.marks_crop, ink, &to, (fit.scale / 1000.0) as f32);
        }
    }
}
