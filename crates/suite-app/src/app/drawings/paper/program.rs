//! The sheet as a canvas: what the mouse and the keyboard do on it, and how it is drawn.

use super::*;

impl canvas::Program<Message> for PaperDrawing {
    type State = PaperState;

    fn update(&self, state: &mut PaperState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let fit = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), self.zoom, self.pan);
        if !self.busy() {
            state.first = None;
            state.aim = None;
        }
        // a view carried from the Views list: drawn under the pointer, placed where let go
        if self.carrying.is_none() {
            state.carry = None;
        }
        // a press beside the field of the title block being typed into leaves it, with what was typed
        if self.typing.is_some() && matches!(event, iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) {
            if let Some(at) = cursor.position_in(bounds) {
                if self.field_at(fit.paper(at)).is_none() {
                    return Some(canvas::Action::publish(Message::TitleTyped(true)).and_capture());
                }
            }
        }
        let several = self.picks.len() > 1;
        let target = self.picks.first().copied().filter(|_| !self.booklet && !self.busy() && self.reference_pick.is_none()).and_then(|pick| {
            if several { return Some((self.key.clone(), self.picks.len(), 0, 4)); }
            let (i,k,kind) = match pick {
                SheetPick::View(i) => (i,0,0),
                SheetPick::Note(i,k) => (i,k,1),
                SheetPick::Dimension(i,k) => (i,k,2),
                SheetPick::Title(i) => (i,0,3),
                _ => return None,
            };
            self.sheet.views.get(i).map(|_| (self.key.clone(),i,k,kind))
        });
        if let Some(a) = state.movement.update(event,cursor.position_in(bounds),target.clone(),|p| Some(fit.paper(p)), |d| {
            let (_,i,k,kind) = target.unwrap();
            if kind == 4 { return Self::shift_all(&self.key, d); }
            let v = &self.sheet.views[i];
            if kind == 0 {
                Message::MoveOnSheet(self.key.clone(),i,[v.at[0]+d[0],v.at[1]+d[1]])
            } else if kind == 3 {
                Message::MoveTitle(self.key.clone(),i,[v.title_offset[0]+d[0],v.title_offset[1]+d[1]])
            } else {
                use crate::app::marks::MarkPick;
                let mark = if kind == 1 { MarkPick::Note(k) } else { MarkPick::Dimension(k) };
                Message::ShiftMark(self.placed[i].plan.clone(), mark, d.map(|x| x*v.scale))
            }
        }) { return Some(a); }
        // a page of the booklet: the wheel and the middle button scroll the booklet, not the page
        if self.booklet && matches!(event, iced::Event::Mouse(mouse::Event::WheelScrolled { .. } | mouse::Event::ButtonPressed(mouse::Button::Middle))) {
            return None;
        }
        match event {
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = cursor.position_in(bounds)?;
                let steps = match delta { mouse::ScrollDelta::Lines { y, .. } => *y, mouse::ScrollDelta::Pixels { y, .. } => *y/50. };
                let zoom = (self.zoom * 1.2_f64.powf(f64::from(steps))).clamp(0.2, 400.);
                let anchor = fit.paper(at);
                let next = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), zoom, [0.;2]).point(anchor);
                Some(canvas::Action::publish(Message::NavigateSheet { zoom, pan: [f64::from(at.x-next.x), f64::from(at.y-next.y)] }).and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                state.panning = Some((cursor.position_in(bounds)?, self.pan));
                Some(canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)) => {
                state.panning.take().map(|_| canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.panning.is_some() => {
                let (start, original) = state.panning?;
                let at = cursor.position_from(bounds.position())?;
                Some(canvas::Action::publish(Message::NavigateSheet { zoom: self.zoom, pan: [original[0]+f64::from(at.x-start.x), original[1]+f64::from(at.y-start.y)] }).and_capture())
            }
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Character(c), .. }) if c.eq_ignore_ascii_case("f") && cursor.is_over(bounds) => {
                Some(canvas::Action::publish(Message::Fit).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if self.carrying.is_some() => {
                state.carry = cursor.position_in(bounds);
                Some(canvas::Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if self.carrying.is_some() => {
                let view = self.carrying.as_ref()?.0.clone();
                let at = fit.paper(cursor.position_in(bounds)?);
                Some(canvas::Action::publish(Message::DropOnSheet(view, at)).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(drag) = &mut state.over {
                    // (also beyond the edge of the canvas)
                    return Some(self.dragged(drag, &fit, cursor.position_from(bounds.position())?));
                }
                let at = cursor.position_in(bounds).map(|p| fit.paper(p));
                if let (Some((i, k, grip)), Some(at)) = (state.note_drag, at) {
                    let q = self.to_model(i, at);
                    let target = [q[0] + grip[0], q[1] + grip[1]];
                    return Some(canvas::Action::publish(Message::MoveNote(self.placed[i].plan.clone(), k, target)).and_capture());
                }
                if let (Some((i, side)), Some(at)) = (state.crop, at) {
                    let plan = self.placed.get(i)?.plan.clone();
                    return Some(canvas::Action::publish(Message::CropPlan(plan, Some(self.crop_to(i, side, at)))).and_capture());
                }
                if let (Some((i, grip)), Some(at)) = (state.title_drag, at) {
                    return Some(canvas::Action::publish(Message::MoveTitle(self.key.clone(), i, [at[0] + grip[0], at[1] + grip[1]])).and_capture());
                }
                if let (Some((i, grip)), Some(at)) = (state.drag, at) {
                    let to = [at[0] + grip[0], at[1] + grip[1]];
                    return Some(canvas::Action::publish(Message::DragOnSheet(self.key.clone(), i, to)).and_capture());
                }
                if self.reference_pick.is_some() { return Some(canvas::Action::request_redraw()); }
                let free = at.filter(|_| !self.busy());
                let over = free.and_then(|a| self.field_at(a)).map(|(f, _)| f);
                let block = !self.booklet && over.is_none() && free.is_some_and(|a| self.block_at(a, 5.0 / fit.scale));
                if (over, block) != (state.over_field, state.over_block) {
                    (state.over_field, state.over_block) = (over, block);
                    return Some(canvas::Action::request_redraw());
                }
                let hover = at.and_then(|a| self.view_at(a));
                if self.busy() {
                    // on the view of the first point, else on the view under the pointer
                    let view = state.first.map(|(i, _)| i).or(hover);
                    state.aim = view.zip(at).map(|(i, a)| (i, self.snap(i, a, &fit)));
                    state.hover = hover;
                    return Some(canvas::Action::request_redraw());
                }
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = fit.paper(cursor.position_in(bounds)?);
                if let Some((i, k)) = self.reference_pick {
                    if self.view_at(at) != Some(i) { return Some(canvas::Action::request_redraw().and_capture()); }
                    let placed = &self.placed[i];
                    let hit = self.witness_hit(&fit, i, k, fit.point(at));
                    return Some(match crate::app::marks::witness_click(&placed.plan, k, placed.dimensions.get(k)?, hit, self.snap(i, at, &fit)) {
                        Some(message) => canvas::Action::publish(message).and_capture(),
                        None => canvas::Action::capture(),
                    });
                }
                if let Some(wording) = &self.noting {
                    let i = self.view_at(at)?;
                    let view = self.placed.get(i)?.plan.clone();
                    return Some(canvas::Action::publish(Message::AddNote(view, self.to_model(i, at), wording.clone())).and_capture());
                }
                if self.busy() {
                    let i = state.first.map(|(i, _)| i).or_else(|| self.view_at(at))?;
                    // a section is drawn on a floor plan
                    if self.section_tool && !self.placed.get(i)?.is_plan {
                        return None;
                    }
                    let point = self.snap(i, at, &fit);
                    return match state.first.take() {
                        None => {
                            state.first = Some((i, point));
                            Some(canvas::Action::request_redraw().and_capture())
                        }
                        Some((_, from)) if self.section_tool => Some(canvas::Action::publish(Message::NewSection(from, point, self.word)).and_capture()),
                        Some((_, from)) => {
                            let plan = self.placed.get(i)?.plan.clone();
                            Some(canvas::Action::publish(Message::AddDimension(plan, from, point)).and_capture())
                        }
                    };
                }
                // a field of the title block: typed into from what it says
                if let Some((field, _)) = self.field_at(at) {
                    return Some(canvas::Action::publish(Message::TypeTitle(self.key.clone(), field)).and_capture());
                }
                // a page of the booklet: a double click opens the sheet in its tab
                if self.booklet {
                    let last = state.last_view_click.take().filter(|(sheet, _, _)| *sheet == self.key).map(|(_, _, click)| click);
                    let click = iced::advanced::mouse::Click::new(cursor.position_in(bounds)?, mouse::Button::Left, last);
                    if click.kind() == iced::advanced::mouse::click::Kind::Double {
                        return Some(canvas::Action::publish(Message::OpenDocSheet(self.key.clone())).and_capture());
                    }
                    state.last_view_click = Some((self.key.clone(), 0, click));
                    return None;
                }
                // a crop handle of the picked view, a dimension, else a view (which a drag then
                // moves), else nothing
                if let Some(handle) = self.handle_at(&fit, fit.point(at)) {
                    state.crop = Some(handle);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let press = cursor.position_in(bounds)?;
                // with Ctrl or Shift: a click adds or takes away, a drag draws a box, also over a view
                if self.adds {
                    state.over = Some(SheetDrag::Box { from: press, to: press, adds: true });
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let previous = state.last_view_click.take();
                if let Some(i) = self.view_at(at) {
                    let last = previous.filter(|(sheet, index, _)| sheet == &self.key && *index == i);
                    let click = iced::advanced::mouse::Click::new(cursor.position_in(bounds)?, mouse::Button::Left, last.map(|(_, _, click)| click));
                    if click.kind() == iced::advanced::mouse::click::Kind::Double {
                        state.drag = None;
                        state.title_drag = None;
                        state.note_drag = None;
                        return Some(canvas::Action::publish(Message::OpenPlan(self.placed[i].plan.clone())).and_capture());
                    }
                    state.last_view_click = Some((self.key.clone(), i, click));
                }
                let under = self.pick_at(&fit, at);
                // one of several that are picked: a drag moves all of them
                if let Some(on) = under.filter(|pick| several && self.is_picked(*pick)) {
                    state.over = Some(SheetDrag::Picked { on, from: press, last: None });
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                match under {
                    // a title: a drag moves it alone, along with its view it goes when that is dragged
                    Some(SheetPick::Title(i)) => {
                        let offset = self.sheet.views[i].title_offset;
                        state.title_drag = Some((i, [offset[0] - at[0], offset[1] - at[1]]));
                    }
                    Some(SheetPick::Note(i, k)) => {
                        let q = self.to_model(i, at);
                        let pos = self.placed[i].notes[k].at;
                        state.note_drag = Some((i, k, [pos[0] - q[0], pos[1] - q[1]]));
                    }
                    Some(SheetPick::View(i)) => {
                        let middle = self.sheet.views[i].at;
                        state.drag = Some((i, [middle[0] - at[0], middle[1] - at[1]]));
                    }
                    Some(_) => {}
                    // the title block and its frame are picked as one, beside the fields to type in
                    None if self.block_at(at, 5.0 / fit.scale) => {
                        return Some(canvas::Action::publish(Message::PickOnSheet(Some(SheetPick::Block))).and_capture());
                    }
                    // beside all of it: a drag draws a selection box
                    None => {
                        state.over = Some(SheetDrag::Box { from: press, to: press, adds: false });
                        let inside = at[0] >= 0. && at[1] >= 0. && at[0] <= self.sheet.paper[0] && at[1] <= self.sheet.paper[1];
                        let pick = inside.then_some(SheetPick::Paper);
                        return Some(if self.picks.as_slice() != pick.as_slice() {
                            canvas::Action::publish(Message::PickOnSheet(pick)).and_capture()
                        } else {
                            canvas::Action::capture()
                        });
                    }
                }
                Some(canvas::Action::publish(Message::PickOnSheet(under)).and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(drag) = state.over.take() {
                    return Some(self.let_go(drag, &fit));
                }
                // (a text and a crop follow the pointer: all of that is one step)
                if state.note_drag.take().is_some() | state.crop.take().is_some() {
                    state.drag = None;
                    return Some(canvas::Action::publish(Message::DragDone));
                }
                state.title_drag = None;
                state.drag.take().map(|_| canvas::Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) | iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. })
                if self.reference_pick.is_some() => Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => {
                if self.reference_pick.is_some() { return Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()); }
                if state.first.take().is_some() || state.over.take_if(|d| matches!(d, SheetDrag::Box { .. })).is_some() {
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if self.section_tool {
                    return Some(canvas::Action::publish(Message::SectionTool(false)).and_capture());
                }
                if self.noting.is_some() {
                    return Some(canvas::Action::publish(Message::NoteTool(false)).and_capture());
                }
                self.tool.then(|| canvas::Action::publish(Message::DimensionTool(false)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &PaperState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("PaperDrawing");
        let p = self.palette;
        let fit = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), self.zoom, self.pan);
        let mut frame = Frame::new(renderer, bounds.size());
        let label = |frame: &mut Frame, content: String, position: Point, size: f32, color: Color, align: alignment::Horizontal| {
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
        };
        let rect = |lo: [f64; 2], hi: [f64; 2]| {
            let a = fit.point([lo[0], hi[1]]);
            let b = fit.point([hi[0], lo[1]]);
            (a, Size::new(b.x - a.x, b.y - a.y))
        };
        let (paper, ink) = self.colours();
        let faint = Color { a: 0.35, ..p.text_secondary };

        // the paper and its frame (10 mm, 20 mm on the binding side), the title at the lower right
        let [w, h] = self.sheet.paper;
        let (at, size) = rect([0.0, 0.0], [w, h]);
        // (not while a box is drawn: that picks what lies in it)
        if self.is_picked(SheetPick::Paper) && !matches!(state.over, Some(SheetDrag::Box { from, to, .. }) if from != to) {
            // a glow round it, and its edge blue
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(Color { a: 0.25, ..PICKED }).with_width(8.0));
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(PICKED).with_width(2.0));
        } else {
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(faint).with_width(1.0));
        }
        let (inner, inner_size) = rect([0.02, 0.01], [w - 0.01, h - 0.01]);
        if !self.block.owns_frame {
            frame.stroke(&Path::rectangle(inner, inner_size), Stroke::default().with_color(ink).with_width(1.4));
        }
        if let Some(logo) = &self.block.logo {
            logo.draw(&mut frame, |point| Some(fit.point(point)));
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
            frame.stroke(&Path::line(fit.point(line.a), fit.point(line.b)), Stroke::default().with_color(color).with_width(crate::pen::thin((line.width * fit.scale / 1000.0).max(0.25) as f32)));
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
            crate::typeface::fill_text_near(&mut frame, canvas::Text {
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
            let picked = self.is_picked(SheetPick::View(i));
            let hot = state.hover == Some(i) || state.drag.is_some_and(|(d, _)| d == i) || picked;
            if hot && !self.busy() {
                let (tint, width) = if picked { (0.12, 2.5) } else { (0.04, 1.0) };
                frame.fill_rectangle(at, size, Color { a: tint, ..PICKED });
                frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(PICKED).with_width(width));
            }
            // a picked view is blue in all it shows
            let plain = ink;
            let ink = if picked { PICKED } else { plain };
            let none = Placed::default();
            let placed = self.placed.get(i).unwrap_or(&none);
            match placed.cut.as_ref().filter(|c| crate::drawing::drawn(c).next().is_some()) {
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
                        label(&mut frame, self.empty.clone(), Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0), 11.0, p.text_muted, alignment::Horizontal::Center);
                    }
                }
            }
            crate::app::marks::draw_shape_fills(&mut frame, &placed.lines, &placed.shapes, ink, paper, &|q| Some(fit.point(self.to_paper(i, q))));
            crate::app::marks::draw_detail_lines(&mut frame, &placed.lines, &placed.shapes, &placed.pens, placed.marks_crop, ink, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale / 1000.0) as f32);
            crate::app::marks::draw_art(&mut frame, &placed.art, ink, paper, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale / 1000.0) as f32);
            for (k, d) in placed.dimensions.iter().enumerate() {
                let color = if self.is_picked(SheetPick::Dimension(i, k)) { PICKED } else { ink };
                let style = &self.styles[d.style.min(self.styles.len() - 1)];
                let screen = |q| fit.point(self.to_paper(i, q));
                for (interval, (actual, [a,b])) in d.intervals().enumerate() {
                    // (a turned figure is in the layer over this canvas: [`PaperLetters`])
                    let look = crate::app::marks::DimensionLook { kept: true, ..interval_look(&fit, d, interval, style, paper) };
                    crate::app::marks::draw_interval_px(&mut frame, screen(a), screen(b), actual.map(screen), interval == 0,
                        d.interval_value(a,b,style), color, look);
                }
            }
            for d in &placed.datums {
                // (its line and bubbles are in the layer under this canvas: [`PaperUnder`])
                let line = self.datum_line(&fit, i, d);
                crate::app::marks::draw_datum_name(&mut frame, &line, &d.name, d.level.is_some(), d.bare, (fit.scale / 1000.0) as f32, &placed.rules.grid, ink, Color::WHITE, crate::app::marks::GridMark::default());
            }
            for (k, note) in placed.notes.iter().enumerate() {
                if crate::drawing2d::crop_segment(note.at, note.at, placed.marks_crop).is_none() { continue; }
                let picked = self.is_picked(SheetPick::Note(i, k));
                let at = fit.point(self.to_paper(i, note.at));
                // (a turned one is in the layer over this canvas: [`PaperLetters`])
                if !crate::app::marks::is_turned(note) {
                    if placed.clears_texts {
                        crate::app::marks::clear_behind(&mut frame, at, note, Self::note_size(&fit, note), paper);
                    }
                    let at = if note.level { crate::app::marks::draw_level_mark(&mut frame, at, Self::note_size(&fit, note), if picked { PICKED } else { ink }) } else { at };
                    crate::app::marks::draw_paper_note(&mut frame, at, note, Self::note_size(&fit, note), if picked { PICKED } else { ink }, note.angle as f32);
                }
                if let Some(b) = picked.then(|| self.note_box(&fit, i, k)).flatten() {
                    frame.stroke(&Path::rectangle(b.position(), b.size()), Stroke::default().with_color(PICKED).with_width(1.0));
                }
            }
            // the sections drawn on this floor plan
            for (label, from, to) in &placed.sections {
                draw_section_mark(&mut frame, &fit, self.to_paper(i, *from), self.to_paper(i, *to), label.clone(), &placed.rules.section, ink);
            }
            if !placed.caption { continue; }
            let chosen = self.is_picked(SheetPick::Title(i));
            if let Some((lo, hi)) = self.title_box(i).filter(|_| chosen) {
                let (at, size) = rect(lo, hi);
                frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(PICKED).with_width(1.0));
            }
            let lit = if chosen || (hot && !self.busy()) { PICKED } else { ink };
            if let Some((pos, note)) = &placed.title {
                crate::app::marks::draw_paper_note(&mut frame, fit.point(*pos), note, Self::note_size(&fit, note), lit, 0.);
                continue;
            }
            let Some(title) = self.title(i) else { continue };
            for (k, (at, size, words)) in title.rows.into_iter().enumerate() {
                label(&mut frame, words, fit.point(at), (size * fit.scale / 0.72) as f32, if k == 0 || chosen || picked { lit } else { p.text_secondary }, alignment::Horizontal::Left);
            }
            if let Some((a, b, width)) = title.line {
                frame.stroke(&Path::line(fit.point(a), fit.point(b)), Stroke::default().with_color(lit).with_width((width * fit.scale / 1000.0).max(0.5) as f32));
            }
        }

        // the crop handles of the picked view
        if let Some(SheetPick::View(i)) = self.pick.filter(|_| !self.busy()) {
            if i < self.sheet.views.len() {
                for (_, at) in self.handles(i) {
                    let c = fit.point(at);
                    frame.fill_rectangle(Point::new(c.x - 4.0, c.y - 4.0), Size::new(8.0, 8.0), paper);
                    frame.stroke(&Path::rectangle(Point::new(c.x - 4.0, c.y - 4.0), Size::new(8.0, 8.0)), Stroke::default().with_color(PICKED).with_width(1.5));
                }
            }
        }

        // the view carried from the Views list: its frame at 1:100 under the pointer
        if let (Some((_, name, extent)), Some(c)) = (&self.carrying, state.carry) {
            let half = match extent {
                Some((lo, hi)) => [(hi[0] - lo[0]) as f64 / 2.0 / crate::document::SHEET_SCALE + FRAME, (hi[1] - lo[1]) as f64 / 2.0 / crate::document::SHEET_SCALE + FRAME],
                None => [0.02, 0.015],
            };
            let at = fit.paper(c);
            let (corner, size) = rect([at[0] - half[0], at[1] - half[1]], [at[0] + half[0], at[1] + half[1]]);
            frame.fill_rectangle(corner, size, Color { a: 0.08, ..p.accent });
            let mut dashed = Stroke::default().with_color(p.accent).with_width(1.5);
            dashed.line_dash = canvas::LineDash { segments: &[6.0, 4.0], offset: 0 };
            frame.stroke(&Path::rectangle(corner, size), dashed);
            label(&mut frame, name.clone(), Point::new(corner.x, corner.y + size.height + 16.0), 12.0, p.accent, alignment::Horizontal::Left);
        }

        // the witness lines being edited
        if let Some((i, k)) = self.reference_pick {
            if let Some(d) = self.placed.get(i).and_then(|v| v.dimensions.get(k)) {
                let lines = crate::app::marks::witnesses(d, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale * d.paper_offset()) as f32);
                let lit = cursor.position_in(bounds).and_then(|at| self.witness_hit(&fit, i, k, at));
                crate::app::marks::draw_witness_grips(&mut frame, &lines, lit, p.accent, paper);
            }
        }

        // the dimension or section being made: from the first point to where the pointer snaps
        if self.busy() {
            if let Some((i, q)) = state.aim {
                let c = fit.point(self.to_paper(i, q));
                frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5));
                if let Some((j, from)) = state.first.filter(|(j, _)| *j == i) {
                    if self.section_tool {
                        draw_section_mark(&mut frame, &fit, self.to_paper(j, from), self.to_paper(i, q), String::new(), &crate::drawing2d::Rules::default().section, p.accent);
                    } else {
                        let length = Dimension { from, to: q, style: 0, anchors: [None, None], chain: None }.length();
                        draw_dimension(&mut frame, &fit, self.to_paper(j, from), self.to_paper(i, q), length, p.accent, &self.styles[0]);
                    }
                }
            }
            if let Some((i, from)) = state.first {
                frame.fill(&Path::circle(fit.point(self.to_paper(i, from)), 3.0), p.accent);
            }
        }
        // the title block and its frame as one, picked or under the pointer; picked, each field of
        // it that can be typed into
        let block = self.is_picked(SheetPick::Block);
        if block || state.over_block {
            let color = if block { PICKED } else { Color { a: 0.6, ..PICKED } };
            for (a, b) in self.frame_lines() {
                frame.stroke(&Path::line(fit.point(a), fit.point(b)), Stroke::default().with_color(color).with_width(if block { 2.0 } else { 1.5 }));
            }
            let [lo, hi] = self.block.bounds;
            let (at, size) = rect(lo, hi);
            frame.fill_rectangle(at, size, Color { a: 0.05, ..PICKED });
        }
        if block {
            for (_, [lo, hi], _) in &self.block.fields {
                let (at, size) = rect(*lo, *hi);
                frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(Color { a: 0.35, ..PICKED }).with_width(1.0));
            }
        }
        // the field of the title block under the pointer
        let shown = |field| self.block.fields.iter().find(|(f, _, _)| *f == field);
        if let Some((_, [lo, hi], _)) = state.over_field.filter(|f| self.typing != Some(*f)).and_then(shown) {
            let (at, size) = rect(*lo, *hi);
            frame.fill_rectangle(at, size, Color { a: 0.12, ..TYPED });
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(TYPED).with_width(1.0));
        }
        state.movement.draw(&mut frame, PICKED);
        if let Some(drag) = state.over {
            self.draw_box(&mut frame, drag);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &PaperState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let fit = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), self.zoom, self.pan);
        if state.panning.is_some() { return mouse::Interaction::Grabbing; }
        let handle = state.crop.map(|(_, side)| side).or_else(|| cursor.position_in(bounds).and_then(|p| self.handle_at(&fit, p)).map(|(_, side)| side));
        match handle.filter(|_| !self.busy()) {
            Some(Side::Left | Side::Right) => return mouse::Interaction::ResizingHorizontally,
            Some(Side::Bottom | Side::Top) => return mouse::Interaction::ResizingVertically,
            None => {}
        }
        if matches!(state.over, Some(SheetDrag::Box { .. })) {
            return mouse::Interaction::Crosshair;
        }
        if self.carrying.is_some() && cursor.is_over(bounds) {
            return mouse::Interaction::Grabbing;
        }
        if !self.busy() && state.drag.is_none() {
            if state.over_field.is_some() { return mouse::Interaction::Text; }
            if state.over_block { return mouse::Interaction::Pointer; }
        }
        match (self.busy(), state.drag, state.hover) {
            (true, _, _) => mouse::Interaction::Crosshair,
            (false, Some(_), _) => mouse::Interaction::Grabbing,
            (false, None, Some(_)) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}
