//! What the Draw tab does with what is picked on a drawing: all of it picked at once or let go,
//! cut, copied and pasted, kept together as a group, and the texts of the drawing searched.

use crate::app::marks::MarkPick;
use crate::app::{App, Message, Palette};
use crate::document::{DrawnClip, Find, ShapeKind};
use iced::widget::column;
use iced::Element;
use openaec_ui::design::widgets as w;
use openaec_ui::Language;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipEdit {
    /// Everything the view shown shows: its elements and grid lines, and all that is drawn on it.
    SelectAll,
    Deselect,
    Cut,
    Copy,
    Paste,
    /// What is picked of the lines and shapes drawn is one group.
    Group,
    /// The region picked is filled so: in a shade, or with lines.
    Fill(ShapeKind),
    Find(FindEvent),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindEvent {
    Open,
    Close,
    Text(String),
    By(String),
    Case(bool),
    /// On every view, not only the one shown.
    Everywhere(bool),
    Replace,
}

/// The search of texts while its window is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindText {
    pub find: Find,
    pub by: String,
    pub everywhere: bool,
    /// How many were replaced the last time.
    pub done: Option<usize>,
}

/// What was copied, the view it is of, and how many times it was pasted there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Copied {
    pub clip: DrawnClip,
    pub of: String,
    pub times: usize,
}

/// How far a copy lies from what it is of, on the view that has both (metres on paper).
const BESIDE: f64 = 0.005;

impl App {
    /// What is picked on the drawing shown as it can be laid down again. A detail frame is no part
    /// of it: that belongs to the view it is of.
    fn drawn_clip(&self) -> DrawnClip {
        let Some(view) = self.shown_view() else { return DrawnClip::default() };
        let mut clip = DrawnClip { pieces: self.lines_picked().into_iter().filter_map(|k| self.document.view_piece(view, k)).collect(), ..DrawnClip::default() };
        for mark in self.marks_picked() {
            match mark {
                MarkPick::Note(k) => clip.notes.extend(self.document.view_notes(view).and_then(|n| n.get(k)).cloned()),
                MarkPick::Dimension(k) => clip.dimensions.extend(self.document.view_marks(view).and_then(|(d, _)| d.get(k)).cloned()),
                _ => {}
            }
        }
        match self.mark_pick {
            Some(MarkPick::Sign(k)) => clip.signs.extend(self.document.view_signs(view).get(k).filter(|s| s["view"].is_null()).cloned()),
            Some(MarkPick::Fill(k)) => clip.fills.extend(self.document.own_fills(view).get(k).cloned()),
            _ => {}
        }
        clip
    }

    /// Whether something drawn is picked that can be copied.
    pub fn can_copy_drawn(&self) -> bool {
        match self.mark_pick {
            None => false,
            Some(MarkPick::Line(_)) => !self.lines_picked().is_empty(),
            Some(MarkPick::Note(_) | MarkPick::Dimension(_)) => !self.marks_picked().is_empty(),
            Some(MarkPick::Sign(_) | MarkPick::Fill(_)) => !self.drawn_clip().is_empty(),
            Some(_) => false,
        }
    }

    pub fn can_paste_drawn(&self) -> bool {
        self.shown_view().is_some() && !self.copied.clip.is_empty()
    }

    pub fn clip_edit(&mut self, edit: ClipEdit) {
        match edit {
            ClipEdit::SelectAll => self.select_all_shown(),
            ClipEdit::Deselect => self.let_all_go(),
            ClipEdit::Copy => {
                self.copy_drawn();
            }
            ClipEdit::Cut => {
                if self.copy_drawn() {
                    // the texts and dimensions first: the lines are what the pick is about
                    let more = !self.lines_picked().is_empty() && self.remove_marks_picked();
                    if more {
                        self.remove_lines_picked();
                    } else {
                        self.remove_mark();
                    }
                }
            }
            ClipEdit::Paste => self.paste_drawn(),
            ClipEdit::Group => {
                let Some(view) = self.shown_view().map(str::to_string) else { return };
                if let Some(first) = self.document.group_view_lines(&view, &self.lines_picked()) {
                    self.set_lines_picked(vec![first]);
                }
            }
            ClipEdit::Fill(kind) => {
                if let (Some(view), Some(MarkPick::Line(k))) = (self.shown_view().map(str::to_string), self.mark_pick) {
                    self.document.fill_region(&view, k, kind);
                }
            }
            ClipEdit::Find(event) => self.find_event(event),
        }
    }

    fn copy_drawn(&mut self) -> bool {
        let clip = self.drawn_clip();
        let some = !clip.is_empty();
        if some {
            self.copied = Copied { clip, of: self.shown_view().unwrap_or_default().to_string(), times: 0 };
        }
        some
    }

    /// Lays what was copied on the view shown, and picks it: on another view in the same place, on
    /// its own beside it, each time a step further.
    fn paste_drawn(&mut self) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        let mut by = [0.0; 2];
        if self.copied.of == view {
            self.copied.times += 1;
            let step = BESIDE * self.document.view_scale(&view).unwrap_or(crate::document::SHEET_SCALE) * self.copied.times as f64;
            by = [step, -step];
        }
        let clip = std::mem::take(&mut self.copied.clip);
        let laid = self.document.lay_clip(&view, &clip, by);
        self.copied.clip = clip;
        self.let_all_go();
        let marks: Vec<MarkPick> = laid.notes.iter().map(|k| MarkPick::Note(*k)).chain(laid.dimensions.iter().map(|k| MarkPick::Dimension(*k))).collect();
        let alone = laid.signs.last().map(|k| MarkPick::Sign(*k)).or(laid.fills.last().map(|k| MarkPick::Fill(*k)));
        match alone {
            Some(mark) if laid.lines.is_empty() && marks.is_empty() => self.pick_mark(Some(mark)),
            _ => self.set_marks_picked(laid.lines, marks),
        }
    }

    /// Lets go of all that is selected or picked.
    pub fn let_all_go(&mut self) {
        self.sel.clear();
        self.selection_changed();
        self.set_structural_selection(Vec::new());
        self.set_picked_grids(Vec::new());
        self.pick_mark(None);
    }

    /// Selects all that a drawing shows, also what lies outside the window now; in 3D every
    /// element that is not hidden.
    fn select_all_shown(&mut self) {
        let (w, h) = (1000.0, 1000.0);
        let far = 1e7;
        self.select_box((glam::Vec2::splat(-far), glam::Vec2::splat(far)), w, h, false);
    }

    fn find_event(&mut self, event: FindEvent) {
        if event == FindEvent::Open {
            // the text picked is what is looked for
            let picked = match (self.mark_pick, self.shown_view()) {
                (Some(MarkPick::Note(k)), Some(view)) => self.document.view_notes(view).and_then(|n| n.get(k)).filter(|n| !n.level).map(|n| n.text.clone()),
                _ => None,
            };
            self.find_text = Some(FindText { find: Find { text: picked.unwrap_or_default(), case: false }, everywhere: self.shown_view().is_none(), ..FindText::default() });
            return;
        }
        if event == FindEvent::Close {
            self.find_text = None;
            return;
        }
        let view = self.shown_view().map(str::to_string);
        let Some(ui) = self.find_text.as_mut() else { return };
        ui.done = None;
        match event {
            FindEvent::Text(typed) => ui.find.text = typed,
            FindEvent::By(typed) => ui.by = typed,
            FindEvent::Case(on) => ui.find.case = on,
            FindEvent::Everywhere(on) => ui.everywhere = on,
            FindEvent::Replace => {
                let on = view.as_deref().filter(|_| !ui.everywhere);
                ui.done = Some(self.document.replace_texts(on, &ui.find, &ui.by));
            }
            FindEvent::Open | FindEvent::Close => {}
        }
    }

    /// How many texts the search finds.
    pub fn texts_found(&self) -> usize {
        let Some(ui) = &self.find_text else { return 0 };
        self.document.texts_with(self.shown_view().filter(|_| !ui.everywhere), &ui.find)
    }

    /// What the window of the search holds.
    pub fn find_text_card(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let ui = self.find_text.as_ref()?;
        let send = |e: FindEvent| Message::ClipEdit(ClipEdit::Find(e));
        let field = |name: &'static str, now: &str, said: fn(String) -> FindEvent| -> Element<'static, Message> {
            w::text_row(p.look, name, "", now, move |t| send(said(t)), Some(send(FindEvent::Replace)))
        };
        let found = self.texts_found();
        let said = match ui.done {
            Some(times) => format!("{times} {}", l.text("vervangen", "replaced")),
            None if ui.find.text.is_empty() => String::new(),
            None => format!("{found} {}", l.text("gevonden", "found")),
        };
        let mut rows = column![
            field(l.text("Zoeken", "Find"), &ui.find.text, FindEvent::Text),
            field(l.text("Vervangen door", "Replace with"), &ui.by, FindEvent::By),
            w::checkbox(p.look, l.text("Hoofdletters en kleine letters verschillen", "Match case"), ui.find.case, Some(move |on| send(FindEvent::Case(on)))),
        ]
        .spacing(8)
        .width(360);
        if self.shown_view().is_some() {
            rows = rows.push(w::checkbox(p.look, l.text("In alle weergaven", "In every view"), ui.everywhere, Some(move |on| send(FindEvent::Everywhere(on)))));
        }
        Some(rows.push(w::secondary(p.look, said)).into())
    }
}
