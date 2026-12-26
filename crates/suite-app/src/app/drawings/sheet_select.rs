//! What is picked on a sheet, one thing or several: a selection box takes views, or the titles,
//! texts and dimensions in a view, Ctrl or Shift adds to and takes from what is picked, and all of
//! it moves and goes as one.

use super::paper::{Fit, PaperDrawing, SheetPick};
use crate::app::marks::MarkPick;
use crate::app::{App, Message};
use crate::drawing2d::clip;
use crate::theme::Palette;
use crate::viewport::box_select::BoxOverlay;
use glam::Vec2;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::{button, column, text};
use iced::{Color, Element, Point, Rectangle, Size};
use openaec_ui::Language;
use std::sync::Arc;

/// The blue of what is picked on a sheet, or lies under the pointer there.
pub(crate) const PICKED: Color = Color::from_rgb(0.0, 0.47, 0.84);
/// The green of the outline of a box that takes what it touches.
const TOUCHES: Color = Color::from_rgb(0.0, 0.55, 0.2);
/// How far the pointer goes before a press is a drag (pixels).
const DRAGGED: f32 = 4.0;

impl SheetPick {
    /// The placed view it is a part of; none for a view itself, the paper and the title block.
    fn part_of(self) -> Option<usize> {
        match self {
            Self::Dimension(i, _) | Self::Note(i, _) | Self::Title(i) => Some(i),
            Self::View(_) | Self::Paper | Self::Block => None,
        }
    }
}

/// What is dragged from a press on: a selection box over the sheet, or all that is picked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SheetDrag {
    /// From where to where (canvas pixels), and whether it adds to what is picked.
    Box { from: Point, to: Point, adds: bool },
    /// What was pressed on, where that was (canvas pixels), and the paper point it is moved to so
    /// far, once it moves.
    Picked { on: SheetPick, from: Point, last: Option<[f64; 2]> },
}

impl App {
    /// All that is picked on the sheet shown.
    pub fn picked_on_sheet(&self) -> Vec<SheetPick> {
        if self.sheet_picks.is_empty() { self.sheet_pick.into_iter().collect() } else { self.sheet_picks.clone() }
    }

    /// Picks all of `picks` on the sheet shown: each once, and of a picked view not its parts too,
    /// which go along with it.
    pub fn pick_all_on_sheet(&mut self, picks: Vec<SheetPick>) {
        let mut all: Vec<SheetPick> = Vec::new();
        for &pick in &picks {
            let along = pick.part_of().is_some_and(|i| picks.contains(&SheetPick::View(i)));
            if !along && !all.contains(&pick) && (!matches!(pick, SheetPick::Paper | SheetPick::Block) || picks.len() == 1) {
                all.push(pick);
            }
        }
        self.pick_on_sheet(all.first().copied());
        if all.len() > 1 {
            // (none of them alone has its fields in the right pane)
            self.sheet_pick = None;
            self.cut_edit = None;
            self.sheet_picks = all;
        }
    }

    /// The dimensions and texts that are picked, each with its view, and once where that view is
    /// placed twice: the last of a view first, so taking one away leaves the numbers of the others.
    fn picked_marks(&self) -> Vec<(String, MarkPick, f64)> {
        let mut picks = self.picked_on_sheet();
        picks.sort_by_key(|p| std::cmp::Reverse(match p { SheetPick::Dimension(_, k) | SheetPick::Note(_, k) => *k, _ => 0 }));
        let sheet = self.active_doc_sheet.as_deref().and_then(|s| self.document.sheet(s));
        let mut marks: Vec<(String, MarkPick, f64)> = Vec::new();
        for pick in picks {
            let (i, mark) = match pick {
                SheetPick::Dimension(i, k) => (i, MarkPick::Dimension(k)),
                SheetPick::Note(i, k) => (i, MarkPick::Note(k)),
                _ => continue,
            };
            let Some(view) = sheet.and_then(|s| s.views.get(i)) else { continue };
            if !marks.iter().any(|(plan, m, _)| *plan == view.plan && *m == mark) {
                marks.push((view.plan.clone(), mark, view.scale));
            }
        }
        marks
    }

    /// Moves all that is picked by `d` (paper metres).
    pub fn shift_picked_on_sheet(&mut self, d: [f64; 2]) {
        let Some(sheet) = self.active_doc_sheet.clone() else { return };
        for pick in self.picked_on_sheet() {
            let (SheetPick::View(i) | SheetPick::Title(i)) = pick else { continue };
            let Some(view) = self.document.sheet(&sheet).and_then(|s| s.views.get(i)) else { continue };
            let to = |at: [f64; 2]| [at[0] + d[0], at[1] + d[1]];
            let (at, title) = (to(view.at), to(view.title_offset));
            if matches!(pick, SheetPick::View(_)) {
                self.document.put_placed(&sheet, i, at);
            } else {
                self.document.move_placed_title(&sheet, i, title);
            }
        }
        for (view, mark, scale) in self.picked_marks() {
            self.shift_mark(&view, mark, d.map(|x| x * scale));
        }
    }

    /// Takes away all that is picked, when that is more than one thing: views off the sheet, their
    /// titles, and dimensions and texts out of their drawings.
    pub(crate) fn remove_several_on_sheet(&mut self) -> bool {
        let Some(sheet) = self.active_doc_sheet.clone().filter(|_| !self.sheet_picks.is_empty()) else { return false };
        for (view, mark, _) in self.picked_marks() {
            match mark {
                MarkPick::Dimension(k) => self.document.remove_dimension(&view, k),
                MarkPick::Note(k) => self.document.remove_note(&view, k),
                _ => false,
            };
        }
        let mut views = Vec::new();
        for pick in self.picked_on_sheet() {
            match pick {
                SheetPick::Title(i) => self.document.set_placed_title(&sheet, i, Some(false)),
                SheetPick::View(i) => views.push(i),
                _ => {}
            }
        }
        // (the last first: the places of the others stay)
        views.sort_unstable();
        for i in views.into_iter().rev() {
            self.document.remove_placed(&sheet, i);
        }
        self.pick_on_sheet(None);
        true
    }

    /// What the right pane says when more than one thing is picked on the sheet shown.
    pub(crate) fn several_on_sheet(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let count = Some(self.sheet_picks.len()).filter(|n| *n > 1)?;
        let hint = l.text("Sleep er een om ze samen te verplaatsen.", "Drag one of them to move them together.");
        Some(column![
            text(format!("{count} {}", l.text("geselecteerd", "selected"))).size(13).font(crate::app::FONT_BOLD),
            text(hint).size(12).color(p.text_muted).wrapping(iced::widget::text::Wrapping::Word),
            button(text(l.text("Verwijderen", "Remove")).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::RemovePicked),
        ].spacing(6).into())
    }
}

/// The rectangle between two points of the canvas.
fn between(a: Point, b: Point) -> Rectangle {
    Rectangle::new(Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((a.x - b.x).abs(), (a.y - b.y).abs()))
}

impl PaperDrawing {
    pub(crate) fn is_picked(&self, pick: SheetPick) -> bool {
        self.picks.contains(&pick)
    }

    /// What a click at the paper point `at` picks: a title, a text, a dimension, else the view it
    /// lies in.
    pub fn pick_at(&self, fit: &Fit, at: [f64; 2]) -> Option<SheetPick> {
        let view = self.view_at(at);
        self.title_at(at).map(SheetPick::Title)
            .or_else(|| self.note_at(fit, fit.point(at)).filter(|(i, _)| !self.placed[*i].schedule && view == Some(*i)).map(|(i, k)| SheetPick::Note(i, k)))
            .or_else(|| self.dimension_at(fit, fit.point(at)).map(|(i, k)| SheetPick::Dimension(i, k)))
            .or(view.map(SheetPick::View))
    }

    /// What a box dragged from `from` to `to` (canvas pixels) takes. To the right it takes what
    /// lies wholly in it, to the left also what it touches. A view in which it lies gives its texts
    /// and dimensions; of a view it does not take, it may take the title.
    pub fn picks_in_box(&self, fit: &Fit, from: Point, to: Point) -> Vec<SheetPick> {
        let (area, touching) = (between(from, to), to.x < from.x);
        let whole = |r: &Rectangle| r.x >= area.x && r.y >= area.y && r.x + r.width <= area.x + area.width && r.y + r.height <= area.y + area.height;
        let takes = |r: &Rectangle| whole(r) || (touching && r.x <= area.x + area.width && area.x <= r.x + r.width && r.y <= area.y + area.height && area.y <= r.y + r.height);
        let on_canvas = |lo: [f64; 2], hi: [f64; 2]| between(fit.point(lo), fit.point(hi));
        let mut picks = Vec::new();
        for (i, placed) in self.placed.iter().enumerate().take(self.sheet.views.len()) {
            let (lo, hi, _) = self.frame(i);
            let frame = on_canvas(lo, hi);
            let within = frame.contains(area.position()) && frame.contains(Point::new(area.x + area.width, area.y + area.height));
            if !within && takes(&frame) {
                picks.push(SheetPick::View(i));
                continue;
            }
            if self.title_box(i).is_some_and(|(lo, hi)| takes(&on_canvas(lo, hi))) {
                picks.push(SheetPick::Title(i));
            }
            // (the texts of a table are the table)
            if !within || placed.schedule {
                continue;
            }
            for (k, note) in placed.notes.iter().enumerate() {
                let drawn = crate::drawing2d::crop_segment(note.at, note.at, placed.marks_crop).is_some();
                if drawn && self.note_box(fit, i, k).is_some_and(|r| takes(&r)) {
                    picks.push(SheetPick::Note(i, k));
                }
            }
            for k in 0..placed.dimensions.len() {
                let Some((a, b)) = self.dimension_line(i, k) else { continue };
                // (a line at a slant touches the box where it runs through it, not where its bounds do)
                let [a, b] = [a, b].map(|q| fit.point(q));
                let [p, q] = [a, b].map(|p| [f64::from(p.x), f64::from(p.y)]);
                let through = || clip(p, q, [f64::from(area.x), f64::from(area.y)], [f64::from(area.x + area.width), f64::from(area.y + area.height)]).is_some();
                if whole(&between(a, b)) || (touching && through()) {
                    picks.push(SheetPick::Dimension(i, k));
                }
            }
        }
        picks
    }

    /// What is picked with `more` added to it; with one thing that was picked already, without it.
    fn and(&self, more: Vec<SheetPick>, clicked: bool) -> Vec<SheetPick> {
        let gone = |p: &SheetPick| clicked && more.contains(p) && self.is_picked(*p);
        self.picks.iter().chain(&more).copied().filter(|p| *p != SheetPick::Paper && !gone(p)).collect()
    }

    /// The pointer moved to `at` (canvas pixels) while `drag` is on.
    pub(crate) fn dragged(&self, drag: &mut SheetDrag, fit: &Fit, at: Point) -> canvas::Action<Message> {
        match drag {
            SheetDrag::Box { to, .. } => *to = at,
            SheetDrag::Picked { from, last, .. } => {
                if last.is_some() || from.distance(at) >= DRAGGED {
                    let (before, now) = (last.unwrap_or_else(|| fit.paper(*from)), fit.paper(at));
                    *last = Some(now);
                    return canvas::Action::publish(Message::ShiftPicked(self.key.clone(), [now[0] - before[0], now[1] - before[1]], true)).and_capture();
                }
            }
        }
        canvas::Action::request_redraw().and_capture()
    }

    /// The button went up and ended `drag`.
    pub(crate) fn let_go(&self, drag: SheetDrag, fit: &Fit) -> canvas::Action<Message> {
        let pick = |picks| canvas::Action::publish(Message::PickAllOnSheet(picks)).and_capture();
        match drag {
            SheetDrag::Box { from, to, adds } if from.distance(to) >= DRAGGED => {
                let taken = self.picks_in_box(fit, from, to);
                pick(if adds { self.and(taken, false) } else { taken })
            }
            // a click with Ctrl or Shift
            SheetDrag::Box { from, adds: true, .. } => pick(self.and(self.pick_at(fit, fit.paper(from)).into_iter().collect(), true)),
            SheetDrag::Box { .. } => canvas::Action::request_redraw(),
            // a click on one of what is picked: that alone
            SheetDrag::Picked { on, last: None, .. } => pick(vec![on]),
            SheetDrag::Picked { .. } => canvas::Action::publish(Message::DragDone),
        }
    }

    /// The selection box while it is dragged: blue and closed for one that takes what lies wholly
    /// in it, green and dashed for one that takes what it touches.
    pub(crate) fn draw_box(&self, frame: &mut Frame, drag: SheetDrag) {
        let SheetDrag::Box { from, to, .. } = drag else { return };
        if from.distance(to) < DRAGGED {
            return;
        }
        let look = BoxOverlay { from: Vec2::new(from.x, from.y), to: Vec2::new(to.x, to.y) };
        let area = between(from, to);
        let outline = Path::rectangle(area.position(), area.size());
        let mut stroke = Stroke::default().with_color(if look.crossing() { TOUCHES } else { PICKED }).with_width(1.0);
        if let Some(segments) = look.dash() {
            stroke.line_dash = canvas::LineDash { segments, offset: 0 };
        }
        frame.fill(&outline, look.fill());
        frame.stroke(&outline, stroke);
    }

    /// Where text `k` of view `i` is on the canvas.
    #[doc(hidden)]
    pub fn note_box_for_tests(&self, fit: &Fit, i: usize, k: usize) -> Rectangle {
        self.note_box(fit, i, k).unwrap()
    }

    /// What the layer under the sheet is drawn for.
    #[doc(hidden)]
    pub fn under_key_for_tests(self) -> u64 {
        self.under_for_tests().0
    }

    /// The same, and how many triangles that layer is.
    #[doc(hidden)]
    pub fn under_for_tests(self) -> (u64, usize) {
        Self::layer_for_tests(super::paper::PaperUnder(std::sync::Arc::new(self)))
    }

    fn layer_for_tests(layer: impl crate::kept_canvas::Drawing) -> (u64, usize) {
        let size = Size::new(800.0, 600.0);
        let mut pen = crate::pen::Triangles::within(Rectangle::new(Point::new(-800.0, -600.0), Size::new(2400.0, 1800.0)));
        layer.draw(&mut pen, size);
        (layer.key(size), pen.count())
    }

    /// What the layer of turned texts is drawn for, and how many triangles they are.
    #[doc(hidden)]
    pub fn letters_for_tests(self) -> (u64, usize) {
        Self::layer_for_tests(super::paper::PaperLetters(std::sync::Arc::new(self)))
    }

    /// The message that moves all that is picked at once.
    pub(crate) fn shift_all(key: &Arc<str>, d: [f64; 2]) -> Message {
        Message::ShiftPicked(key.clone(), d, false)
    }
}
