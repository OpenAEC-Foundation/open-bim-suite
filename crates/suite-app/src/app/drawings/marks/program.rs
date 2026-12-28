//! The layer of marks as a canvas: what the mouse and the keyboard do on it, and how it is drawn.

use super::*;
use crate::document::SplineEdit;

impl App {
    /// Clicks on the drawing shown, one after the other, as the mouse does on its layer of marks:
    /// with the section, dimension, text or a drawing tool on they place what that tool places
    /// (two clicks a section or a dimension), else they pick a mark. `points` are viewport pixels.
    /// Returns what each click that did something sent; none when no drawing is shown.
    pub fn click_marks(&mut self, points: &[(f32, f32)]) -> Option<Vec<String>> {
        let mut state = MarksState::default();
        let mut sent = Vec::new();
        let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0)));
        let event = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        for &(x, y) in points {
            // the layer anew for every click: what the click before made is in it
            let marks = self.marks_layer(self.theme.palette(), crate::app::standalone_language())?;
            let action = canvas::Program::update(&marks, &mut state, &event, bounds, mouse::Cursor::Available(Point::new(x, y)));
            if let Some(message) = action.and_then(|a| a.into_inner().0) {
                sent.push(format!("{message:?}"));
                let _ = self.update(message);
            }
        }
        Some(sent)
    }
}

impl canvas::Program<Message> for ViewMarks {
    type State = MarksState;

    fn update(&self, state: &mut MarksState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let screen = self.screen(bounds);
        if !self.two_clicks() {
            state.first = None;
        }
        // another drawing tool, or none: what was clicked for the last one is gone
        if state.drawing != self.drawing {
            state.drawing = self.drawing;
            state.points.clear();
        }
        if !self.busy() && self.reference_index.is_none() {
            state.aim = None;
        }
        let pointer = cursor.position_in(bounds);
        let picked = self.pick.filter(|_| !self.busy() && !self.transforming && self.reference_index.is_none());
        let target = picked.and_then(|m| match m {
            MarkPick::Note(k) => Some((self.view.clone(), k, 0, 1)),
            MarkPick::Dimension(k) => Some((self.view.clone(), k, 0, 2)),
            MarkPick::Line(k) => Some((self.view.clone(), k, 0, 3)),
            MarkPick::Sign(k) => Some((self.view.clone(), k, 0, 4)),
            MarkPick::Fill(k) => Some((self.view.clone(), k, 0, 5)),
            MarkPick::Crop => Some((self.view.clone(), 0, 0, 6)),
            _ => None,
        });
        if let Some(a) = state.movement.update(event, pointer, target, |p| self.at(&screen,p),
            |d| Message::ShiftMark(self.view.clone(), picked.unwrap(), d)) { return Some(a); }
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                // a side of the crop's frame follows the pointer
                if let (Some(side), Some(p)) = (state.crop_drag, pointer) {
                    let crop = self.crop_with(side, self.at(&screen, p)?)?;
                    return Some(canvas::Action::publish(Message::CropPlan(self.view.clone(), Some(crop))).and_capture());
                }
                // the picked image: a corner dragged sizes it, the image itself moves
                if let (Some((k, corner, grip)), Some(p)) = (state.image_drag, pointer) {
                    let q = self.at(&screen, p)?;
                    let bounds = match corner {
                        Some(corner) => self.image_sized(k, corner, q)?,
                        None => {
                            let [lo, hi] = self.images.get(k)?.bounds;
                            let to = [q[0] + grip[0], q[1] + grip[1]];
                            [to, [to[0] + hi[0] - lo[0], to[1] + hi[1] - lo[1]]]
                        }
                    };
                    return Some(canvas::Action::publish(Message::PlaceImage(self.view.clone(), k, bounds)).and_capture());
                }
                if let (Some((k, grip, last)), Some(p)) = (state.section_drag, pointer) {
                    let (from, to) = self.section_line(k)?;
                    let q = if grip == SectionGrip::Line { self.at(&screen, p)? } else { self.snap(&screen, p)? };
                    let (from, to) = match grip {
                        SectionGrip::Start => (q, to),
                        SectionGrip::End => (from, q),
                        SectionGrip::Line => {
                            let step = [q[0] - last[0], q[1] - last[1]];
                            ([from[0] + step[0], from[1] + step[1]], [to[0] + step[0], to[1] + step[1]])
                        }
                    };
                    state.section_drag = Some((k, grip, q));
                    return Some(canvas::Action::publish(Message::SetSectionLine(k, from, to)).and_capture());
                }
                // a grip of the picked dimension: it shows where it comes, and changes when let go
                if let (Some(drag), Some(p)) = (state.dimension_drag.as_mut(), pointer) {
                    if drag.to.is_some() || drag.pressed.distance(p) > DRAG {
                        drag.to = if drag.grip == DimensionGrip::Line { self.at(&screen, p) } else { self.snap(&screen, p) };
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((k, _)), Some(p)) = (state.note_turn, pointer) {
                    state.note_turn = Some((k, self.turned_to(&screen, k, p)?));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((pressed, to)), Some(p)) = (state.leader_drag.as_mut(), pointer) {
                    if to.is_some() || pressed.distance(p) > DRAG {
                        *to = self.at(&screen, p);
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((_, _, u)), Some(p)) = (state.level_drag.as_mut(), pointer) {
                    *u = self.level_end_at(&screen, p)?;
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((name, end, by)), Some(p)) = (state.run_drag.as_mut(), pointer) {
                    *by = self.run_moved_by(&screen, name, *end, p)?;
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a point of the spline picked follows the pointer; the curve shows where it comes
                if let (Some((_, to)), Some(p)) = (state.spline_drag.as_mut(), pointer) {
                    *to = self.grip_to(&screen, p, self.spline_picked()?.0)?;
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some(drag), Some(p)) = (state.mark_drag.as_mut(), pointer) {
                    self.haul(&screen, drag, p)?;
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let (Some((k, grip)), Some(p)) = (state.drag, pointer) {
                    let q = self.at(&screen, p)?;
                    // it shows where it comes; it is moved once, when it is let go
                    let to = [q[0] + grip[0], q[1] + grip[1]];
                    let far = self.notes.get(k).and_then(|n| self.px(&screen, n.at)).zip(self.px(&screen, to)).is_some_and(|(a, b)| a.distance(b) > DRAG);
                    if state.drag_to.is_some() || far {
                        state.drag_to = Some(to);
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if self.reference_index.is_some() {
                    state.aim = pointer.and_then(|p| self.snap(&screen, p));
                    return Some(canvas::Action::request_redraw());
                }
                if self.busy() {
                    let drawn = if self.drawing.is_some() { pointer.and_then(|p| self.draw_snap(&screen, p, &state.points)) } else { None };
                    state.osnap = drawn.and_then(|(_, kind)| kind);
                    state.aim = pointer.and_then(|p| if self.drawing.is_some() { drawn.map(|(q, _)| q) } else if self.two_clicks() || self.levelling || self.level_copying { self.snap(&screen, p) } else { self.at(&screen, p) });
                    // a section follows the directions it is held to while it is aimed, too
                    if let (true, Some(from), Some(aim)) = (self.cutting, state.first, state.aim) {
                        state.aim = Some(self.section_end(from, aim));
                    }
                    return Some(canvas::Action::request_redraw());
                }
                let hover = pointer.and_then(|p| self.mark_at(&screen, p)).is_some();
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if self.transforming => None,
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = pointer?;
                // Split: a line drawn here is cut where it is clicked; else the click is the model's
                if self.splitting && !self.busy() {
                    return match (self.mark_at(&screen, p), self.at(&screen, p)) {
                        (Some(MarkPick::Line(k)), Some(q)) => Some(canvas::Action::publish(Message::SplitLine(self.view.clone(), k, q)).and_capture()),
                        _ => None,
                    };
                }
                // a grip of the crop's frame: a drag takes that side along
                if let Some(side) = self.crop_grip_at(&screen, p) {
                    state.crop_drag = Some(side);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a grip of the picked dimension; clicked twice, its witness lines are edited
                if let Some((k, grips)) = self.dimension_grips(&screen) {
                    let near = grips.into_iter().filter(|(_, at)| at.distance(p) <= GRIP).min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)));
                    if let (Some((grip, _)), Some(from)) = (near, self.at(&screen, p)) {
                        let again = state.last_click.replace((std::time::Instant::now(), MarkPick::Dimension(k)))
                            .is_some_and(|(when, last)| last == MarkPick::Dimension(k) && when.elapsed() < std::time::Duration::from_millis(500));
                        if again {
                            return Some(canvas::Action::publish(Message::ArmDimensionReference(Some((self.view.clone(), k)))).and_capture());
                        }
                        state.dimension_drag = Some(DimensionDrag { dimension: k, grip, pressed: p, from, to: None });
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                }
                // the end of the picked label's leader: a drag takes it along
                if self.leader_grip(&screen).is_some_and(|at| at.distance(p) <= GRIP) {
                    state.leader_drag = Some((p, None));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // the grip of the picked text: a drag turns it about its point
                if let Some((k, _)) = self.turn_grip(&screen, None).filter(|(_, at)| at.distance(p) <= GRIP) {
                    state.note_turn = Some((k, self.notes[k].angle));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a corner of the picked image, or the image itself: a drag takes it along
                if let Some((k, corners)) = self.image_corners() {
                    let q = self.at(&screen, p)?;
                    let corner = (0..4).find(|c| self.px(&screen, corners[*c]).is_some_and(|at| at.distance(p) <= GRIP));
                    if corner.is_some() || (self.images[k].contains(q) && self.mark_at(&screen, p) == Some(MarkPick::Image(k))) {
                        state.image_drag = Some((k, corner, [corners[0][0] - q[0], corners[0][1] - q[1]]));
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                }
                if let Some(i) = self.reference_index {
                    let d = self.dimensions.get(i)?;
                    return Some(match witness_click(&self.view, i, d, self.witness_hit(&screen, i, p), self.snap(&screen, p)?) {
                        Some(message) => canvas::Action::publish(message).and_capture(),
                        None => canvas::Action::capture(),
                    });
                }
                if let Some(kind) = self.drawing {
                    let (q, _) = self.draw_snap(&screen, p, &state.points)?;
                    // a polyline: a click on its last point ends it, one on its first closes it
                    if self.goes_through() {
                        let on = |a: [f64; 2]| self.px(&screen, a).zip(self.px(&screen, q)).is_some_and(|(a, b)| a.distance(b) <= 2.0 * PICK);
                        let (first, last) = (state.points.first().copied(), state.points.last().copied());
                        if state.points.len() >= self.least_points() && last.is_some_and(on) {
                            return self.end_polyline(state, false);
                        }
                        if state.points.len() >= 3 && self.closes() && first.is_some_and(on) {
                            return self.end_polyline(state, true);
                        }
                    }
                    state.points.push(q);
                    if self.takes().is_none_or(|n| state.points.len() < n) {
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                    let points = std::mem::take(&mut state.points);
                    // a line goes on from its end; the others start anew
                    if kind == DrawKind::Line {
                        state.points.push(q);
                    }
                    return Some(self.drew(kind, &points));
                }
                if let (true, Some(i)) = (self.measuring, self.chain) {
                    return Some(canvas::Action::publish(Message::InsertDimensionReference(self.view.clone(), i, self.snap(&screen, p)?)).and_capture());
                }
                if self.two_clicks() {
                    let q = self.snap(&screen, p)?;
                    return match state.first.take() {
                        None => {
                            state.first = Some(q);
                            Some(canvas::Action::request_redraw().and_capture())
                        }
                        Some(from) if self.cutting => Some(canvas::Action::publish(Message::NewSection(from, self.section_end(from, q), self.word)).and_capture()),
                        // the same point again measures nothing: the first one stays
                        Some(from) if (from[0] - q[0]).abs().max((from[1] - q[1]).abs()) < 0.001 => {
                            state.first = Some(from);
                            Some(canvas::Action::request_redraw().and_capture())
                        }
                        Some(from) => Some(canvas::Action::publish(Message::AddDimension(self.view.clone(), from, q)).and_capture()),
                    };
                }
                if self.level_copying {
                    let q = self.snap(&screen, p)?;
                    return Some(canvas::Action::publish(Message::LevelCopyAt(self.view.clone(), q)).and_capture());
                }
                if self.levelling {
                    // on the end of a line when near one, so it says that corner's height exactly
                    let q = self.snap(&screen, p)?;
                    return Some(canvas::Action::publish(Message::AddLevelMark(self.view.clone(), q)).and_capture());
                }
                if self.labelling.is_some() {
                    let q = self.at(&screen, p)?;
                    return Some(canvas::Action::publish(Message::LabelAt(self.view.clone(), q)).and_capture());
                }
                if self.coordinating {
                    // on the end of a line when near one, so it says that corner exactly
                    let q = self.snap(&screen, p).or_else(|| self.at(&screen, p))?;
                    return Some(canvas::Action::publish(Message::AddNote(self.view.clone(), q, coordinate_text(q))).and_capture());
                }
                if let Some(wording) = &self.noting {
                    let q = self.at(&screen, p)?;
                    return Some(canvas::Action::publish(Message::AddNote(self.view.clone(), q, wording.clone())).and_capture());
                }
                // a grip of the level picked: that end follows the pointer
                if let Some((path, right, at)) = self.level_grips(&screen).into_iter().find(|(.., at)| at.distance(p) <= GRIP) {
                    state.level_drag = Some((path, right, self.at(&screen, at)?[0]));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a grip of the grid lines picked, on a view with a look of its own: the same
                if let Some((name, end, _)) = self.run_grips(&screen).into_iter().find(|(.., at)| at.distance(p) <= GRIP) {
                    state.run_drag = Some((name, end, 0.0));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a point of the spline picked: it is dragged, and the curve goes through it
                if let Some(k) = self.spline_grip_at(&screen, p) {
                    // pressed twice in a row: the point is taken out
                    let again = state.spline_pressed.take().is_some_and(|(last, when)| last == k && when.elapsed() < std::time::Duration::from_millis(500));
                    if let (true, Some((first, _))) = (again, self.spline_picked()) {
                        return Some(canvas::Action::publish(Message::EditSpline(self.view.clone(), first, SplineEdit::Remove(k))).and_capture());
                    }
                    state.spline_pressed = Some((k, std::time::Instant::now()));
                    state.spline_drag = Some((k, self.at(&screen, p)?));
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // a side of the crop picked, or a point of what else is picked
                if let Some(side) = self.crop_hold(&screen, p) {
                    state.crop_drag = Some(side);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let Some(drag) = self.hold(&screen, p, None) {
                    state.mark_drag = Some(drag);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let all = self.marks_at(&screen, p);
                let under = all.first().copied();
                state.cycle = self.at(&screen, p).filter(|_| !all.is_empty()).map(|q| (q, all, 0));
                match under {
                    Some(MarkPick::Section(k)) => {
                        let again = state.last_click.is_some_and(|(when, last)| last == MarkPick::Section(k) && when.elapsed() < std::time::Duration::from_millis(500));
                        state.last_click = Some((std::time::Instant::now(), MarkPick::Section(k)));
                        // a double click goes to the section; one click picks its mark, and a drag
                        // from there takes an end of it (when it was picked) or all of it along
                        if again {
                            return Some(canvas::Action::publish(Message::OpenSection(k)).and_capture());
                        }
                        // (on an elevation the mark only says where the section is)
                        if let (true, Some(q), Some((_, [a, b]))) = (self.sections_move, self.at(&screen, p), self.section_at(&screen, p)) {
                            let picked = self.pick == Some(MarkPick::Section(k));
                            let grip = if picked && a.distance(p) <= GRIP { SectionGrip::Start } else if picked && b.distance(p) <= GRIP { SectionGrip::End } else { SectionGrip::Line };
                            state.section_drag = Some((k, grip, q));
                        }
                        Some(canvas::Action::publish(Message::PickMark(Some(MarkPick::Section(k)))).and_capture())
                    }
                    Some(pick) => {
                        let before = state.last_click;
                        let again = before.is_some_and(|(when, last)| last == pick && when.elapsed() < std::time::Duration::from_millis(500));
                        state.last_click = Some((std::time::Instant::now(), pick));
                        // a double click on a text types into it where it stands
                        if let (true, MarkPick::Note(k)) = (again, pick) {
                            state.last_click = None;
                            return Some(canvas::Action::publish(Message::EditNote(k)).and_capture());
                        }
                        // one on a placed block opens the block, to change it
                        if let (Some((when, MarkPick::Line(last))), MarkPick::Line(k)) = (before, pick) {
                            let block = self.blocks.iter().find(|(run, _)| run.contains(&k) && run.contains(&last)).map(|(_, n)| *n);
                            if let Some(n) = block.filter(|_| self.edits && when.elapsed() < std::time::Duration::from_millis(500)) {
                                state.last_click = None;
                                return Some(canvas::Action::publish(Message::Block(super::super::blocks::BlockMessage::Edit(n))).and_capture());
                            }
                        }
                        // one on the spline picked gives it a point more there
                        // (by whichever of its lines the two clicks took it)
                        if let (Some((when, MarkPick::Line(last))), MarkPick::Line(k), Some((first, _)), Some(q)) = (before, pick, self.spline_picked(), self.at(&screen, p)) {
                            if when.elapsed() < std::time::Duration::from_millis(500) && [last, k].iter().all(|k| self.run_of(*k).start == first) {
                                state.last_click = None;
                                return Some(canvas::Action::publish(Message::EditSpline(self.view.clone(), first, SplineEdit::Add(q))).and_capture());
                            }
                        }
                        // one on the sign of a section or a detail goes to that view
                        if let (true, MarkPick::Sign(_), Some(of)) = (again && self.pick == Some(pick), pick, self.picked_sign.as_ref().and_then(|s| s["view"].as_str())) {
                            state.last_click = None;
                            return Some(canvas::Action::publish(Message::OpenPlan(Arc::from(of))).and_capture());
                        }
                        // one on a dimension edits its witness lines; a drag takes its line along
                        if let (MarkPick::Dimension(k), Some(from)) = (pick, self.at(&screen, p)) {
                            if again && self.pick == Some(pick) {
                                return Some(canvas::Action::publish(Message::ArmDimensionReference(Some((self.view.clone(), k)))).and_capture());
                            }
                            state.dimension_drag = Some(DimensionDrag { dimension: k, grip: DimensionGrip::Line, pressed: p, from, to: None });
                        }
                        // on another mark that was picked already: a drag takes it along
                        state.mark_drag = self.hold(&screen, p, Some(pick));
                        if let (MarkPick::Note(k), Some(q)) = (pick, self.at(&screen, p)) {
                            let at = self.notes[k].at;
                            state.drag = Some((k, [at[0] - q[0], at[1] - q[1]]));
                            state.drag_to = None;
                        }
                        Some(canvas::Action::publish(Message::PickMark(Some(pick))).and_capture())
                    }
                    // a level line or its mark picks the level
                    None => match self.level_at(&screen, p) {
                        Some(path) => Some(canvas::Action::publish(Message::PickLevel(Some(path))).and_capture()),
                        // not taken: the click still picks in the model
                        None if self.picked_level.is_some() => Some(canvas::Action::publish(Message::PickLevel(None))),
                        None => self.pick.is_some().then(|| canvas::Action::publish(Message::PickMark(None))),
                    },
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some((path, right, u)) = state.level_drag.take() {
                    return Some(canvas::Action::publish(Message::LevelEnd(self.view.clone(), path, right, u)).and_capture());
                }
                if let Some((k, to)) = state.spline_drag.take() {
                    return Some(match self.spline_picked() {
                        Some((first, spline)) if spline.points.get(k).zip(self.px(&screen, to)).is_some_and(|(was, now)| self.px(&screen, *was).is_some_and(|then| then.distance(now) > 1.0)) => canvas::Action::publish(Message::EditSpline(self.view.clone(), first, SplineEdit::Move(k, to))).and_capture(),
                        _ => canvas::Action::request_redraw().and_capture(),
                    });
                }
                if let Some((_, end, by)) = state.run_drag.take() {
                    return Some(if by == 0.0 { canvas::Action::request_redraw() } else { canvas::Action::publish(Message::GridRun(self.view.clone(), end, by)) }.and_capture());
                }
                if let Some(drag) = state.mark_drag.take() {
                    return Some(match drag.by {
                        Some(by) => canvas::Action::publish(Message::DragMark(self.view.clone(), drag.pick, drag.grip, by)).and_capture(),
                        None => canvas::Action::request_redraw(),
                    });
                }
                if let Some(drag) = state.dimension_drag.take() {
                    let view = self.view.clone();
                    return Some(match (drag.to, drag.grip) {
                        (Some(to), DimensionGrip::Line) => canvas::Action::publish(Message::ShiftDimensionLine(view, drag.dimension, [to[0] - drag.from[0], to[1] - drag.from[1]])).and_capture(),
                        (Some(to), DimensionGrip::Reference(i)) => canvas::Action::publish(Message::MoveDimensionReference(view, drag.dimension, i, to)).and_capture(),
                        (None, _) => canvas::Action::request_redraw(),
                    });
                }
                if let Some((_, to)) = state.leader_drag.take() {
                    return Some(match (to, self.leads) {
                        (Some(to), Some(leads)) => canvas::Action::publish(Message::ChangeLabel(self.view.clone(), leads.label, crate::app::LabelChange::Point(to))).and_capture(),
                        _ => canvas::Action::request_redraw(),
                    });
                }
                if let Some((k, angle)) = state.note_turn.take() {
                    return Some(if (self.notes.get(k)?.angle - angle).abs() < 1e-9 { canvas::Action::request_redraw() } else {
                        canvas::Action::publish(Message::TurnNote(self.view.clone(), k, angle)).and_capture()
                    });
                }
                if let (Some((k, _)), Some(to)) = (state.drag, state.drag_to.take()) {
                    state.drag = None;
                    return Some(canvas::Action::publish(Message::MoveNote(self.view.clone(), k, to)).and_capture());
                }
                // (the crop follows the pointer: all of that is one step)
                if state.crop_drag.take().is_some() {
                    return Some(canvas::Action::publish(Message::DragDone));
                }
                let dragged = state.section_drag.take().is_some() | state.image_drag.take().is_some();
                state.drag.take().map(|_| canvas::Action::request_redraw()).or_else(|| dragged.then(canvas::Action::request_redraw))
            }
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Tab), modifiers, .. })
                if pointer.is_some() && !modifiers.command() && !modifiers.alt() && !modifiers.shift() => {
                self.next_mark(state, &screen, bounds.size()).map(|m| canvas::Action::publish(m).and_capture())
            }
            // the right button and Enter end the witness lines being edited, the chain being
            // made, or the polyline being drawn
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.reference_index.is_some() && pointer.is_some() => Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. }) if self.reference_index.is_some() => Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()),
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.chain.is_some() && pointer.is_some() => Some(canvas::Action::publish(Message::EndDimensionChain).and_capture()),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. }) if self.chain.is_some() => Some(canvas::Action::publish(Message::EndDimensionChain).and_capture()),
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.goes_through() && !state.points.is_empty() && pointer.is_some() => self.end_polyline(state, false),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. }) if self.goes_through() && !state.points.is_empty() => self.end_polyline(state, false),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => {
                let text = (state.drag_to.take().is_some() && state.drag.take().is_some()) | state.note_turn.take().is_some() | state.leader_drag.take().is_some();
                if state.dimension_drag.take().is_some_and(|d| d.to.is_some()) || text { return Some(canvas::Action::request_redraw().and_capture()); }
                if self.level_copying { return Some(canvas::Action::publish(Message::LevelCopyCancel).and_capture()); }
                if self.reference_index.is_some() { return Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()); }
                if self.chain.is_some() { return Some(canvas::Action::publish(Message::EndDimensionChain).and_capture()); }
                // Esc keeps the polyline drawn so far, and lets go of any other shape begun
                if self.goes_through() && state.points.len() >= 2 {
                    return self.end_polyline(state, false);
                }
                if !state.points.is_empty() {
                    state.points.clear();
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if state.first.take().is_some() {
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if self.drawing.is_some() {
                    return Some(canvas::Action::publish(Message::DrawTool(None)).and_capture());
                }
                if self.measuring {
                    return Some(canvas::Action::publish(Message::DimensionTool(false)).and_capture());
                }
                if self.cutting {
                    return Some(canvas::Action::publish(Message::SectionTool(false)).and_capture());
                }
                if self.labelling.is_some() {
                    return Some(canvas::Action::publish(Message::LabelTool(self.labelling)).and_capture());
                }
                self.noting.is_some().then(|| canvas::Action::publish(Message::NoteTool(false)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &MarksState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("ViewMarks");
        let p = self.palette;
        let screen = self.screen(bounds);
        let ink = p.text;
        let mut frame = Frame::new(renderer, bounds.size());
        // the regions and masks drawn on the view, under all its marks: a mask in the colour of
        // what the view stands on, so what lies under it no longer shows; a region in its ink
        draw_shape_fills(&mut frame, &self.lines, &self.shapes, self.scale, ink, if self.on_paper { Color::WHITE } else { p.viewport }, &|q| self.px(&screen, q));
        // the sections drawn on the plan
        for ((name, from, to), k) in self.sections.iter().zip(&self.section_marks) {
            let letter = name.rsplit(' ').next().unwrap_or(name).to_string();
            // the picked section, and those open in a tab, show in the accent colour
            let picked = self.pick == Some(MarkPick::Section(*k));
            let lit = picked || self.open_sections.contains(k);
            self.draw_section(&mut frame, &screen, *from, *to, letter, if lit { p.accent } else { ink });
            if picked && self.sections_move {
                for end in [*from, *to] {
                    if let Some(at) = self.px(&screen, end) {
                        frame.fill_rectangle(Point::new(at.x - 3.5, at.y - 3.5), Size::new(7.0, 7.0), p.accent);
                    }
                }
            }
        }
        // the grid lines and levels of the view, as its drawing has them
        for d in &self.datums {
            // a grid line runs on past its ends to its bubbles
            let mut line = d.extended(crate::annotations::GRID_EXTENSION as f64);
            let last = line.len() - 1;
            // an end being dragged shows where it is going
            if let Some((_, right, u)) = state.level_drag.as_ref().filter(|_| d.level.is_some() && self.picked_level.as_deref() == Some(d.name.as_str())) {
                let end = if (line[0][0] > line[last][0]) == *right { 0 } else { last };
                line[end][0] = *u;
            }
            if let Some(line) = line.iter().map(|q| self.px(&screen, *q)).collect::<Option<Vec<Point>>>() {
                let mark = GridMark { picked: if d.level.is_none() { self.picked_grids.contains(&d.name) } else { self.picked_level.as_deref() == Some(d.name.as_str()) }, locked: d.level.is_none() && self.locked_grids.contains(&d.name) };
                // a level says its name and its height, on the basis the document shows heights on
                let label = datum_label(&d.name, d.level, self.heights);
                draw_datum(&mut frame, &line, &label, d.level.is_some(), d.bare, self.paper(&screen, d.a) / 1000.0, &self.grid, ink, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE }, mark);
            }
        }
        // over the model the viewport draws the levels; the one picked is lit here
        if let (false, Some(name)) = (self.on_paper, &self.picked_level) {
            for (_, label, a, b) in self.level_hits.iter().filter(|(_, label, ..)| label.starts_with(name.as_str())) {
                let _ = label;
                if let (Some(a), Some(b)) = (self.px(&screen, *a), self.px(&screen, *b)) {
                    frame.stroke(&Path::line(a, b), Stroke::default().with_color(crate::annotations::PICKED).with_width(2.0));
                }
            }
        }
        // the grips of the level picked, on its ends
        for (_, right, at) in self.level_grips(&screen) {
            let at = match state.level_drag.as_ref().filter(|(_, r, _)| *r == right).and_then(|(_, _, u)| self.px(&screen, [*u, self.at(&screen, at)?[1]])) {
                Some(moved) => moved,
                None => at,
            };
            let grip = Path::rectangle(Point::new(at.x - 5.0, at.y - 5.0), Size::new(10.0, 10.0));
            frame.fill(&grip, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(2.0));
        }
        for (at, selected) in &self.grid_grips {
            if let Some(at) = self.px(&screen, *at) {
                let grip = Path::rectangle(Point::new(at.x - 5.0, at.y - 5.0), Size::new(10.0, 10.0));
                frame.fill(&grip, if *selected { p.accent } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
                frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(2.0));
            }
        }
        for (k, d) in self.dimensions.iter().enumerate() {
            let dragged = self.dimension_dragged(state, k);
            let d = dragged.as_ref().unwrap_or(d);
            let lost = d.broken() || d.references().filter_map(|(_, a)| a).any(|a| a.lost);
            let color = if self.pick == Some(MarkPick::Dimension(k)) || self.also.contains(&MarkPick::Dimension(k)) { p.accent } else if lost { Color::from_rgb8(200, 40, 40) } else { ink };
            for (i, (actual, [from, to])) in d.intervals().enumerate() {
                let [Some(a), Some(b)] = [from, to].map(|q| self.px(&screen, q)) else { continue };
                let [Some(first), Some(last)] = actual.map(|q| self.px(&screen, q)) else { continue };
                let mut look = self.look(&screen, from, d.style);
                look.offset = look.paper * d.paper_offset() as f32;
                look.shift = look.paper * d.figure_shift(i) as f32;
                look.behind = Some(if !self.on_paper { p.viewport } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
                draw_interval_px(&mut frame, a, b, [first, last], i == 0, d.interval_value(from,to,look.style), color, look);
            }
        }
        // the grips of the picked dimension: a square on every point it measures (filled where that
        // holds on to the model), a round one on its line
        if let Some((k, grips)) = self.dimension_grips(&screen) {
            let dragged = self.dimension_dragged(state, k);
            let held: Vec<bool> = self.dimensions[k].references().map(|(_, a)| a.is_some_and(|a| !a.lost)).collect();
            for (grip, at) in dragged.map_or(grips, |d| self.grips_of(&screen, &d)) {
                let (shape, full) = match grip {
                    DimensionGrip::Line => (Path::circle(at, 5.0), true),
                    DimensionGrip::Reference(i) => (Path::rectangle(Point::new(at.x - 4.5, at.y - 4.5), Size::new(9.0, 9.0)), held.get(i) == Some(&true)),
                };
                frame.fill(&shape, if full { p.accent } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
                frame.stroke(&shape, Stroke::default().with_color(p.accent).with_width(1.5));
            }
        }
        // the picked image: its frame, and a grip on each corner
        if let Some((_, corners)) = self.image_corners() {
            let on: Vec<Point> = corners.iter().filter_map(|q| self.px(&screen, *q)).collect();
            if on.len() == 4 {
                let boxed = Path::new(|b| {
                    b.move_to(on[0]);
                    for q in &on[1..] { b.line_to(*q); }
                    b.close();
                });
                frame.stroke(&boxed, Stroke::default().with_color(p.accent).with_width(1.5));
                for at in &on {
                    let grip = Path::rectangle(Point::new(at.x - 4.5, at.y - 4.5), Size::new(9.0, 9.0));
                    frame.fill(&grip, Color::WHITE);
                    frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(1.5));
                }
            }
        }
        if let Some(k) = self.reference_index {
            let lit = cursor.position_in(bounds).and_then(|at| self.witness_hit(&screen, k, at));
            draw_witness_grips(&mut frame, &self.witness_lines(&screen, k), lit, p.accent, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            if let (None, Some(c)) = (lit, state.aim.and_then(|q| self.px(&screen, q))) {
                frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5));
            }
        }
        // what lies under the cursor: the whole of it, its cut faces and the lines of its symbol
        // in the colour of what a click would select
        // (not where a click takes a mark of the drawing that lies over it)
        let over_mark = || cursor.position_in(bounds).is_some_and(|at| !self.marks_at(&screen, at).is_empty());
        if let Some(under) = self.hovered.filter(|_| !over_mark()) {
            let blue = Color::from_rgb8(0x2F, 0x80, 0xED);
            let ring = |path: &mut canvas::path::Builder, on: &[Point]| {
                path.move_to(on[0]);
                for q in &on[1..] {
                    path.line_to(*q);
                }
                path.close();
            };
            let shape = Path::new(|path| {
                for points in self.hover_outlines.iter().flat_map(|(_, loops)| loops) {
                    let points = match self.crop {
                        Some((lo, hi)) => crate::app::sheets::clip_outline(points, lo, hi),
                        None => points.clone(),
                    };
                    let on: Vec<Point> = points.iter().filter_map(|q| self.px(&screen, *q)).collect();
                    if on.len() >= 3 && on.len() == points.len() {
                        ring(path, &on);
                    }
                }
                for fill in self.cut.iter().flat_map(|cut| cut.fills.iter()).filter(|f| f.element == Some(under) && self.hover_outlines.is_empty()) {
                    for points in &fill.loops {
                        let on: Vec<Point> = points.iter().filter_map(|q| self.px(&screen, q.map(f64::from))).collect();
                        if on.len() >= 3 && on.len() == points.len() {
                            ring(path, &on);
                        }
                    }
                }
            });
            frame.fill(&shape, canvas::Fill { style: canvas::Style::Solid(Color { a: 0.22, ..blue }), rule: canvas::fill::Rule::EvenOdd });
            frame.stroke(&shape, Stroke::default().with_color(blue).with_width(1.5));
            for hit in self.symbol_hits.iter().filter(|hit| hit.element == under) {
                if let Some(lines) = self.lines.get(self.own_lines + hit.lines.start..self.own_lines + hit.lines.end) {
                    let symbol = Path::new(|path| {
                        for line in lines {
                            if let (Some(a), Some(b)) = (self.px(&screen, line[0]), self.px(&screen, line[1])) {
                                path.move_to(a);
                                path.line_to(b);
                            }
                        }
                    });
                    frame.stroke(&symbol, Stroke::default().with_color(blue).with_width(2.0));
                }
            }
        }
        // what is selected: the whole of it filled and outlined, whether the view cuts it or not
        for (_, loops) in self.outlines.iter() {
            let whole = Path::new(|path| {
                for points in loops {
                    let points = match self.crop {
                        Some((lo, hi)) => crate::app::sheets::clip_outline(points, lo, hi),
                        None => points.clone(),
                    };
                    let on: Vec<Point> = points.iter().filter_map(|q| self.px(&screen, *q)).collect();
                    if on.len() < 3 || on.len() != points.len() {
                        continue;
                    }
                    path.move_to(on[0]);
                    for q in &on[1..] {
                        path.line_to(*q);
                    }
                    path.close();
                }
            });
            frame.fill(&whole, canvas::Fill { style: canvas::Style::Solid(Color { a: 0.35, ..p.accent }), rule: canvas::fill::Rule::EvenOdd });
            frame.stroke(&whole, Stroke::default().with_color(p.accent).with_width(2.0));
        }
        // and its cut faces outlined (filled too where it has no outline of its own)
        if let Some(cut) = self.cut.as_ref().filter(|_| !self.selected.is_empty()) {
            let faces = |filled: bool| Path::new(|path| {
                for fill in cut.fills.iter().filter(|f| f.element.is_some_and(|e| self.selected.contains(&e) && filled == !self.outlines.iter().any(|(id, _)| *id == e))) {
                    for points in &fill.loops {
                        let on: Vec<Point> = points.iter().filter_map(|q| self.px(&screen, q.map(f64::from))).collect();
                        if on.len() < 3 || on.len() != points.len() {
                            continue;
                        }
                        path.move_to(on[0]);
                        for q in &on[1..] {
                            path.line_to(*q);
                        }
                        path.close();
                    }
                }
            });
            frame.fill(&faces(true), canvas::Fill { style: canvas::Style::Solid(Color { a: 0.35, ..p.accent }), rule: canvas::fill::Rule::EvenOdd });
            for filled in [true, false] {
                frame.stroke(&faces(filled), Stroke::default().with_color(p.accent).with_width(2.0));
            }
        }
        draw_detail_lines(&mut frame, &self.lines, &self.shapes, &self.pens, self.marks_crop, ink, &|q| self.px(&screen, q), self.paper(&screen, [0.0, 0.0]) / 1000.0);
        draw_art(&mut frame, &self.art, ink, if !self.on_paper { p.viewport } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE }, &|q| self.px(&screen, q), self.paper(&screen, [0.0, 0.0]) / 1000.0);
        self.draw_picked_runs(&mut frame, &screen, state.run_drag.as_ref().map(|(_, end, by)| (*end, *by)));
        // the spline picked: a grip on every point it goes through, and while one is dragged
        // the curve as it would run
        if let Some((_, mut spline)) = self.spline_picked() {
            let paper = if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE };
            let through = |points: &[[f64; 2]]| {
                let on: Vec<Point> = points.iter().filter_map(|q| self.px(&screen, *q)).collect();
                Path::new(|path| {
                    if let Some(start) = on.first() {
                        path.move_to(*start);
                        for q in &on[1..] {
                            path.line_to(*q);
                        }
                    }
                })
            };
            if let Some((k, to)) = state.spline_drag.filter(|(k, _)| *k < spline.points.len()) {
                spline.points[k] = to;
                frame.stroke(&through(&spline.curve()), Stroke::default().with_color(p.accent).with_width(1.5));
            }
            // control points do not lie on the curve: the legs between them show whose they are
            if spline.control {
                let mut legs = Stroke::default().with_color(Color { a: 0.7, ..p.accent }).with_width(1.0);
                legs.line_dash = canvas::LineDash { segments: &[5.0, 4.0], offset: 0 };
                frame.stroke(&through(&spline.points), legs);
            }
            let lit = state.spline_drag.map(|(k, _)| k).or_else(|| cursor.position_in(bounds).and_then(|at| self.spline_grip_at(&screen, at)));
            for (k, at) in spline.points.iter().enumerate().filter_map(|(k, q)| Some((k, self.px(&screen, *q)?))) {
                let grip = Path::rectangle(Point::new(at.x - 4.0, at.y - 4.0), Size::new(8.0, 8.0));
                frame.fill(&grip, if lit == Some(k) { p.accent } else { paper });
                frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(1.5));
            }
        }
        // the line picked, with the shape it is part of, and what a drawing tool would draw to
        // where the pointer is
        let through = |lines: &[[[f64; 2]; 2]]| {
            Path::new(|path| {
                for line in lines {
                    let (Some(a), Some(b)) = (self.px(&screen, line[0]), self.px(&screen, line[1])) else { continue };
                    path.move_to(a);
                    path.line_to(b);
                }
            })
        };
        for hit in &self.symbol_hits {
            if !self.selected.contains(&hit.element) { continue; }
            if let Some(lines) = self.lines.get(self.own_lines+hit.lines.start..self.own_lines+hit.lines.end) {
                frame.stroke(&through(lines), Stroke::default().with_color(p.accent).with_width(2.0));
            }
        }
        let first = self.pick.and_then(|pick| if let MarkPick::Line(k) = pick { Some(k) } else { None });
        for k in first.into_iter().chain(self.more.iter().copied().filter(|k| Some(*k) != first)).filter(|k| *k < self.own_lines.min(self.lines.len())) {
            let run = self.run_of(k);
            let path = self.shapes.iter().find(|s| s.run()==run)
                .and_then(|s| curve_path(s,&self.lines,self.crop,&|q| self.px(&screen,q)))
                .unwrap_or_else(|| {
                    // no further than the view shows them
                    let shown: Vec<_> = self.lines[run.start..run.end.min(self.lines.len())].iter().filter_map(|&[a, b]| match self.crop {
                        Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi).map(|(a, b)| [a, b]),
                        None => Some([a, b]),
                    }).collect();
                    through(&shown)
                });
            frame.stroke(&path, Stroke::default().with_color(p.accent).with_width(2.5));
        }
        self.draw_picked_mark(&mut frame, &screen, state.mark_drag.as_ref());
        if let Some(aim) = state.aim.filter(|_| self.sign_ready.is_some()) {
            self.draw_sign_ready(&mut frame, &screen, &state.points, aim);
        } else if let (Some(kind), Some(aim), false) = (self.drawing, state.aim, state.points.is_empty() && self.takes() != Some(1)) {
            let mut points = state.points.clone();
            points.push(aim);
            frame.stroke(&through(&kind.shape_lines(&points)), Stroke::default().with_color(p.accent).with_width(1.5));
            // the block that a click there places
            if let (DrawKind::Block(_), Some([x, y])) = (kind, points.last()) {
                let there: Vec<[[f64; 2]; 2]> = self.block_ready.iter().map(|l| l.map(|q| [q[0] + x, q[1] + y])).collect();
                frame.stroke(&through(&there), Stroke::default().with_color(p.accent).with_width(1.5));
            }
            for a in state.points.iter().filter_map(|q| self.px(&screen, *q)) {
                frame.fill(&Path::circle(a, 3.0), p.accent);
            }
        }
        if let (Some(_), Some(aim)) = (self.drawing, state.aim) {
            if let Some(c) = self.px(&screen, aim) {
                // on an object snap its mark, else a small ring where the click lands
                match state.osnap {
                    Some(kind) => draw_osnap(&mut frame, c, kind, OSNAP),
                    None => frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5)),
                }
            }
        }
        // the crop's frame: a dashed box, and a grip in the middle of each side
        if let Some((lo, hi)) = self.crop_region.filter(|_| self.crop_frame) {
            let corners: Option<Vec<Point>> = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]].iter().map(|q| self.px(&screen, *q)).collect();
            if let Some(c) = corners {
                let boxed = Path::new(|b| {
                    b.move_to(c[0]);
                    for q in &c[1..] { b.line_to(*q); }
                    b.close();
                });
                let mut line = Stroke::default().with_color(p.accent).with_width(1.5);
                line.line_dash = canvas::LineDash { segments: &[8.0, 4.0], offset: 0 };
                frame.stroke(&boxed, line);
            }
            for (_, q) in self.crop_grips().into_iter().flatten() {
                if let Some(at) = self.px(&screen, q) {
                    let grip = Path::rectangle(Point::new(at.x - 4.5, at.y - 4.5), Size::new(9.0, 9.0));
                    frame.fill(&grip, Color::WHITE);
                    frame.stroke(&grip, Stroke::default().with_color(p.accent).with_width(1.5));
                }
            }
        }
        for (k, note) in self.notes.iter().enumerate() {
            // one being dragged shows where it comes, a level mark with the height it has there
            let moved = state.drag.filter(|(i, _)| *i == k).and(state.drag_to).map(|at| {
                let text = if note.level { bim_core::nap::level_label(at[1], self.heights.0, crate::document::level_text_basis(&note.text)) } else { note.text.clone() };
                Note { at, text, ..note.clone() }
            });
            let moved = moved.or_else(|| state.note_turn.filter(|(i, _)| *i == k).map(|(_, angle)| Note { angle, ..note.clone() }));
            let note = moved.as_ref().unwrap_or(note);
            let Some(at) = self.px(&screen, note.at) else { continue };
            let picked = self.pick == Some(MarkPick::Note(k)) || self.also.contains(&MarkPick::Note(k));
            let size = self.note_font_size(&screen, note);
            if self.clears_texts {
                clear_behind(&mut frame, at, note, size, if !self.on_paper { p.viewport } else if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            }
            let at = if note.level { draw_level_mark(&mut frame, at, size, if picked { p.accent } else { ink }) } else { at };
            draw_paper_note(&mut frame, at, note, size, if picked { p.accent } else { ink }, note.angle as f32);
            if picked {
                if let Some(b) = self.px(&screen, note.at).map(|at| note_bounds(note, at, size)) {
                    frame.stroke(&Path::rectangle(b.position(), b.size()), Stroke::default().with_color(p.accent).with_width(1.0));
                }
            }
        }
        // the grip on the end of the picked label's leader, and the leader as it is pulled
        if let Some(grip) = self.leader_grip(&screen) {
            let pulled = state.leader_drag.and_then(|(_, to)| self.px(&screen, to?));
            if let (Some(to), Some(b)) = (pulled, self.leads.and_then(|leads| self.note_box(&screen, leads.text))) {
                frame.stroke(&Path::line(b.center(), to), Stroke::default().with_color(Color { a: 0.6, ..p.accent }).with_width(1.0));
            }
            let at = pulled.unwrap_or(grip);
            let square = Path::rectangle(Point::new(at.x - 4.0, at.y - 4.0), iced::Size::new(8.0, 8.0));
            frame.fill(&square, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            frame.stroke(&square, Stroke::default().with_color(p.accent).with_width(1.5));
        }
        // the grip the picked text turns by, with its arm
        if let Some((k, grip)) = self.turn_grip(&screen, state.note_turn.map(|(_, angle)| angle)) {
            if state.note_turn.is_some() {
                if let Some(at) = self.px(&screen, self.notes[k].at) {
                    frame.stroke(&Path::line(at, grip), Stroke::default().with_color(Color { a: 0.5, ..p.accent }).with_width(1.0));
                }
            }
            let round = Path::circle(grip, 5.0);
            frame.fill(&round, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            frame.stroke(&round, Stroke::default().with_color(p.accent).with_width(1.5));
        }
        // the dimension or text being made, where the pointer is
        if let Some(q) = state.aim.and_then(|q| Some((q, self.px(&screen, q)?))) {
            let (aim, c) = q;
            match (&self.noting, state.first) {
                (Some(_), _) if self.levelling => {
                    let (size, ink) = (self.note_size(&screen, aim, self.level_height), Color { a: 0.6, ..p.accent });
                    let at = draw_level_mark(&mut frame, c, size, ink);
                    draw_note(&mut frame, at, &bim_core::nap::level_label(aim[1], self.heights.0, self.spot_basis.unwrap_or(self.heights.1)), size, ink, Align::Left, 0.0);
                }
                // the copy of a level: a line at the height the pointer is at
                (None, None) if self.level_copying => {
                    let ink = Color { a: 0.8, ..p.accent };
                    let dash = [6.0, 4.0];
                    let mut stroke = Stroke::default().with_color(ink).with_width(1.5);
                    stroke.line_dash = canvas::LineDash { segments: &dash, offset: 0 };
                    frame.stroke(&Path::line(Point::new(0.0, c.y), Point::new(bounds.width, c.y)), stroke);
                    draw_note(&mut frame, Point::new(c.x + 6.0, c.y - 4.0), &bim_core::nap::level_label(aim[1], self.heights.0, self.heights.1), 12.0, ink, Align::Left, 0.0);
                }
                (Some(wording), _) => draw_note(&mut frame, c, wording, self.note_size(&screen, aim, self.note_height), Color { a: 0.6, ..p.accent }, Align::Left, 0.0),
                (None, Some(from)) if self.cutting => self.draw_section(&mut frame, &screen, from, aim, String::new(), p.accent),
                (None, Some(from)) => {
                    if let Some(a) = self.px(&screen, from) {
                        let length = Dimension { from, to: aim, style: 0, anchors: [None, None], chain: None }.length();
                        draw_dimension_px(&mut frame, a, c, length, p.accent, self.look(&screen, from, 0));
                    }
                }
                // the chain: from its last reference
                (None, None) => {
                    if let Some(from) = self.chain.and_then(|i| self.dimensions.get(i)).map(|d| d.to) {
                        if let Some(a) = self.px(&screen, from) {
                            let length = Dimension { from, to: aim, style: 0, anchors: [None, None], chain: None }.length();
                            draw_dimension_px(&mut frame, a, c, length, p.accent, self.look(&screen, from, 0));
                        }
                    }
                }
            }
            if self.two_clicks() {
                frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5));
            }
        }
        if let Some(a) = state.first.and_then(|q| self.px(&screen, q)) {
            frame.fill(&Path::circle(a, 3.0), p.accent);
        }
        state.movement.draw(&mut frame,p.accent);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &MarksState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        // nothing (the viewport's own) unless on a dimension or text, so the viewport still zooms
        // and pans under the tools
        match (state.drag.is_some() || state.mark_drag.is_some(), state.hover && !self.busy() && cursor.is_over(bounds)) {
            (true, _) => mouse::Interaction::Grabbing,
            (false, true) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }
}
