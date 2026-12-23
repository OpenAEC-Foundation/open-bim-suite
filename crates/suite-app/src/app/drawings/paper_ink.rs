//! What is written and drawn on a sheet over the cuts of its views (see [`PaperInk`]).

use super::*;

/// What is written and drawn on a sheet over its cuts: the title block, and of each placed view
/// its lines, signs, dimensions, texts and title. Kept from frame to frame while the sheet is only
/// moved or zoomed.
pub(crate) struct PaperInk(pub std::rc::Rc<PaperDrawing>);

impl crate::kept_ink::Ink for PaperInk {
    fn name(&self) -> &'static str {
        "PaperInk"
    }

    fn key(&self, _size: Size) -> u64 {
        let d = &self.0;
        let b = &d.block;
        let mut key = crate::kept_ink::KeyOf::default();
        key.say(format_args!("{:?}{:?}{:?}{}{:?}", d.sheet.paper, d.palette.dark, d.pick, d.empty, d.styles));
        if let Some(logo) = &b.logo {
            key.say(format_args!("{:?}{:?}{:?}", logo.bounds, logo.clip, logo.pixels));
            key.bytes(&logo.bytes);
        }
        key.say(format_args!("{}{:?}{:?}{:?}", b.owns_frame, b.polygons, b.lines, b.texts));
        for (i, view) in d.sheet.views.iter().enumerate() {
            key.say(format_args!("{view:?}{:?}{:?}", d.middle(i), d.frame(i)));
            if let Some(p) = d.placed.get(i) {
                key.say(format_args!("{:?}{:?}{:?}{:?}{:?}", p.cut.as_ref().map(|c| c.stamp.0), p.dimensions, p.notes, p.lines, p.pens));
                key.say(format_args!("{:?}{:?}{:?}{:?}{:?}", p.crop, p.datums, p.art, p.shapes, p.sections));
                key.say(format_args!("{:?}{}{}{:?}{:?}", p.name, p.frame, p.caption, p.title, p.rules));
            }
        }
        key.done()
    }

    fn lie(&self, size: Size) -> [f32; 3] {
        let fit = Fit::of(self.0.sheet.paper, size).navigated(size, self.0.zoom, self.0.pan);
        [fit.scale as f32, fit.left as f32, fit.top as f32]
    }

    fn draw(&self, frame: &mut Frame, size: Size) {
        self.0.draw_ink(frame, Fit::of(self.0.sheet.paper, size).navigated(size, self.0.zoom, self.0.pan));
    }
}

/// A text of a sheet, standing on `position`.
pub(super) fn label(frame: &mut Frame, content: String, position: Point, size: f32, color: Color, align: alignment::Horizontal) {
    crate::typeface::fill_text(frame, canvas::Text {
        content,
        position,
        align_x: align.into(),
        align_y: alignment::Vertical::Bottom,
        size: iced::Pixels(size),
        color,
        font: openaec_ui::fonts::MEDIUM,
        ..canvas::Text::default()
    });
}

impl PaperDrawing {
    /// See [`PaperInk`].
    pub(crate) fn draw_ink(&self, frame: &mut Frame, fit: Fit) {
        let p = self.palette;
        let rect = |lo: [f64; 2], hi: [f64; 2]| {
            let a = fit.point([lo[0], hi[1]]);
            let b = fit.point([hi[0], lo[1]]);
            (a, Size::new(b.x - a.x, b.y - a.y))
        };
        let paper = if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE };
        let ink = if p.dark { Color::from_rgb(0.9, 0.9, 0.92) } else { Color::from_rgb(0.08, 0.08, 0.1) };
        let faint = Color { a: 0.35, ..p.text_secondary };

        // the paper and its frame (10 mm, 20 mm on the binding side), the title at the lower right
        let [w, h] = self.sheet.paper;
        let (at, size) = rect([0.0, 0.0], [w, h]);
        let border = if self.pick == Some(SheetPick::Paper) { p.accent } else { faint };
        frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(border).with_width(1.0));
        let (inner, inner_size) = rect([0.02, 0.01], [w - 0.01, h - 0.01]);
        if !self.block.owns_frame {
            frame.stroke(&Path::rectangle(inner, inner_size), Stroke::default().with_color(ink).with_width(1.4));
        }
        if let Some(logo) = &self.block.logo {
            logo.draw(frame, |point| Some(fit.point(point)));
        }
        for polygon in &self.block.polygons {
            let path = Path::new(|builder| {
                if let Some((first, rest)) = polygon.points.split_first() {
                    builder.move_to(fit.point(*first));
                    for &p in rest { builder.line_to(fit.point(p)); }
                    builder.close();
                }
            });
            let [r,g,b] = polygon.color;
            frame.fill(&path, Color::from_rgb8(r,g,b));
        }
        for line in &self.block.lines {
            let color = line.color.map_or(ink, |[r,g,b]| Color::from_rgb8(r,g,b));
            frame.stroke(&Path::line(fit.point(line.a), fit.point(line.b)), Stroke::default().with_color(color).with_width((line.width * fit.scale / 1000.0).max(0.25) as f32));
        }
        for t in &self.block.texts {
            let align = match t.align {
                crate::drawing2d::Align::Left => alignment::Horizontal::Left,
                crate::drawing2d::Align::Right => alignment::Horizontal::Right,
                crate::drawing2d::Align::Center => alignment::Horizontal::Center,
            };
            let font = t.family.as_deref().map_or_else(|| if t.bold { FONT_BOLD } else { openaec_ui::fonts::MEDIUM }, |name| {
                let mut face = crate::typeface::Face::of(name);
                face.bold = t.bold;
                face.italic = t.italic;
                face.font()
            });
            let size = t.height * fit.scale / if t.family.is_some() {1.0} else {0.72};
            crate::typeface::fill_text(frame, canvas::Text {
                content: t.text.clone(), position: fit.point(t.at), size: crate::kept_canvas::text_size(size as f32),
                font, align_x: align.into(),
                align_y: alignment::Vertical::Bottom, color: t.color.map_or(ink, |[r,g,b]| Color::from_rgb8(r,g,b)),
                ..canvas::Text::default()
            });
        }

        // the placed floor plans: their cut lines and dimensions, a frame when hovered or
        // dragged, the title under it
        for i in 0..self.sheet.views.len() {
            let (lo, hi, _) = self.frame(i);
            let (at, size) = rect(lo, hi);
            let placed = self.placed.get(i).cloned().unwrap_or_default();
            match placed.cut.filter(|c| crate::drawing::drawn(c).next().is_some()) {
                Some(_) => {
                    let crop = placed.crop;
                    if placed.frame && crop.is_some() {
                        frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(faint).with_width(0.8));
                    }
                }
                None => {
                    if placed.frame {
                        frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(faint).with_width(1.0));
                    }
                    if placed.frame && placed.lines.is_empty() && placed.notes.is_empty() && placed.dimensions.is_empty() {
                        label(frame, self.empty.clone(), Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0), 11.0, p.text_muted, alignment::Horizontal::Center);
                    }
                }
            }
            crate::app::marks::draw_detail_lines(frame, &placed.lines, &placed.shapes, &placed.pens, placed.crop, ink, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale / 1000.0) as f32);
            crate::app::marks::draw_art(frame, &placed.art, ink, paper, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale / 1000.0) as f32);
            for (k, d) in placed.dimensions.iter().enumerate() {
                let color = if self.pick == Some(SheetPick::Dimension(i, k)) { p.accent } else { ink };
                let style = &self.styles[d.style.min(self.styles.len() - 1)];
                let screen = |q| fit.point(self.to_paper(i, q));
                for (interval, (actual, [a,b])) in d.intervals().enumerate() {
                    let mut look = dimension_look(&fit, style);
                    look.offset = (fit.scale * d.paper_offset()) as f32;
                    look.shift = (fit.scale * d.figure_shift(interval)) as f32;
                    look.behind = Some(paper);
                    crate::app::marks::draw_interval_px(frame, screen(a), screen(b), actual.map(screen), interval == 0,
                        d.interval_value(a,b,style), color, look);
                }
            }
            for d in &placed.datums {
                let (da, db) = if d.level.is_none() { crate::annotations::extended_2d(d.a, d.b) } else { (d.a, d.b) };
                let (a, b) = (fit.point(self.to_paper(i, da)), fit.point(self.to_paper(i, db)));
                crate::app::marks::draw_datum(frame, a, b, &d.name, d.level.is_some(), d.one_head, (fit.scale / 1000.0) as f32, &placed.rules.grid, ink, Color::WHITE, crate::app::marks::GridMark::default());
            }
            for (k, note) in placed.notes.iter().enumerate() {
                if crate::drawing2d::crop_segment(note.at, note.at, placed.crop).is_none() { continue; }
                let picked = self.pick == Some(SheetPick::Note(i, k));
                let at = fit.point(self.to_paper(i, note.at));
                let at = if note.level { crate::app::marks::draw_level_mark(frame, at, Self::note_size(&fit, note), if picked { p.accent } else { ink }) } else { at };
                crate::app::marks::draw_paper_note(frame, at, note, Self::note_size(&fit, note), if picked { p.accent } else { ink }, note.angle as f32);
                if let Some(b) = self.note_box(&fit, i, k).filter(|_| picked) {
                    frame.stroke(&Path::rectangle(b.position(), b.size()), Stroke::default().with_color(p.accent).with_width(1.0));
                }
            }
            // the sections drawn on this floor plan
            for (label, from, to) in &placed.sections {
                draw_section_mark(frame, &fit, self.to_paper(i, *from), self.to_paper(i, *to), label.clone(), &placed.rules.section, ink);
            }
            self.draw_caption(frame, &fit, i, false);
        }
    }

    /// The title of placed view `i` under it; `hot` in the colour of what the pointer is on.
    pub(super) fn draw_caption(&self, frame: &mut Frame, fit: &Fit, i: usize, hot: bool) {
        let p = self.palette;
        let ink = if p.dark { Color::from_rgb(0.9, 0.9, 0.92) } else { Color::from_rgb(0.08, 0.08, 0.1) };
        let (Some(placed), Some(view)) = (self.placed.get(i), self.sheet.views.get(i)) else { return };
        if !placed.caption {
            return;
        }
        if let Some((pos, note)) = &placed.title {
            crate::app::marks::draw_paper_note(frame, fit.point(*pos), note, Self::note_size(fit, note), if hot { p.accent } else { ink }, 0.);
            return;
        }
        let (lo, _, _) = self.frame(i);
        label(frame, placed.name.clone(), fit.point([lo[0], lo[1] - 0.009]), (0.003 * fit.scale / 0.72) as f32, if hot && !self.busy() { p.accent } else { ink }, alignment::Horizontal::Left);
        if !hot {
            label(frame, format!("1:{}", view.scale), fit.point([lo[0], lo[1] - 0.0135]), (0.0022 * fit.scale / 0.72) as f32, p.text_secondary, alignment::Horizontal::Left);
        }
    }
}
