//! Blocks on the drawings: made of what is picked, placed by clicks, and changed in a tab of
//! their own, where every change is at once in every place the block stands
//! (`crate::document::Block`).

use super::marks::{DrawKind, MarkPick};
use crate::app::{App, Message};
use crate::theme::Palette;
use iced::widget::{container, row, Column};
use iced::Element;
use openaec_ui::design::widgets::{self as w, ButtonKind, Density};
use openaec_ui::Language;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum BlockMessage {
    /// Make block: what is picked becomes one, its base point clicked next.
    Begin,
    /// The base point was clicked on this view.
    Make(Arc<str>, [f64; 2]),
    /// The tool that places blocks: on with this one (or the first), or off again.
    Tool(Option<u32>),
    Place(Arc<str>, u32, [f64; 2]),
    /// The block opens in a tab of its own.
    Edit(u32),
    Rename(u32, String),
    /// Done with the block: back to the drawing it was opened from.
    Done,
}

impl App {
    /// Whether Make block has something to take: lines or shapes picked on the view shown.
    pub fn block_can_begin(&self) -> bool {
        self.annotates && !self.lines_picked().is_empty()
    }

    pub fn block_message(&mut self, message: BlockMessage) {
        if !self.annotates {
            return;
        }
        match message {
            BlockMessage::Begin => {
                let picked = self.lines_picked();
                if !picked.is_empty() {
                    let _ = self.set_draw_tool(Some(DrawKind::BlockBase));
                    self.block_of = picked;
                }
            }
            BlockMessage::Make(view, base) => {
                self.draw_tool = None;
                let picked = std::mem::take(&mut self.block_of);
                let name = crate::app::standalone_language().text("Blok", "Block");
                let name = format!("{name} {}", self.document.blocks().len() + 1);
                if let Some((_, first)) = self.document.make_block(&view, &picked, base, &name) {
                    self.set_lines_picked(vec![first]);
                }
            }
            BlockMessage::Tool(chosen) => {
                let on = matches!(self.draw_tool, Some(DrawKind::Block(_)));
                let number = chosen.or_else(|| self.document.blocks().first().map(|b| b.number));
                self.set_draw_tool(number.filter(|_| chosen.is_some() || !on).map(DrawKind::Block));
            }
            // (the tool stays on: the next click places one more)
            BlockMessage::Place(view, number, at) => {
                self.document.place_block(&view, number, at);
            }
            BlockMessage::Edit(number) => {
                let Some(block) = self.document.block(number) else { return };
                let from = self.shown_view().map(str::to_string).filter(|v| self.document.block_of_view(v).is_none());
                self.block_from = from.or(self.block_from.take());
                self.set_draw_tool(None);
                self.set_lines_picked(Vec::new());
                self.open_plan(&block.view);
            }
            BlockMessage::Rename(number, name) => {
                if let Some(block) = self.document.block(number).filter(|_| !name.trim().is_empty()) {
                    self.document.set_view_name(&block.view, &name);
                }
            }
            BlockMessage::Done => {
                let Some(view) = self.shown_view().map(str::to_string) else { return };
                self.set_draw_tool(None);
                self.set_lines_picked(Vec::new());
                self.close_plan(&view);
                if let Some(from) = self.block_from.take().filter(|v| self.document.view_name(v).is_some()) {
                    self.open_plan(&from);
                }
            }
        }
    }

    /// Switches a drawing tool on, or all of them off.
    fn set_draw_tool(&mut self, kind: Option<DrawKind>) {
        self.draw_tool = kind;
        self.block_of.clear();
        self.modeller.mark_typed = None;
        if kind.is_some() {
            (self.dimension_tool, self.section_tool, self.note_tool) = (false, false, false);
            self.mark_pick = None::<MarkPick>;
        }
    }

    /// The rows of the right pane for the placed block that is picked, or for the block whose
    /// view is shown.
    pub fn block_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let view = self.shown_view().filter(|_| self.annotates && self.draw_tool.is_none())?;
        let (number, placed) = match self.mark_pick {
            Some(MarkPick::Line(k)) if self.document.block_at(view, k).is_some() => (self.document.block_at(view, k)?, true),
            _ => (self.document.block_of_view(view)?, false),
        };
        Some(container(self.block_rows(Column::new().spacing(6), number, placed, p, l)).padding([2, 8]).into())
    }

    /// Of a block: its name, how often it stands on the drawings, and what is done with it, for
    /// one that is picked (`placed`) or on the view it is made on.
    fn block_rows(&self, rows: Column<'static, Message>, number: u32, placed: bool, p: Palette, l: Language) -> Column<'static, Message> {
        let look = p.look;
        let send = |m| Some(Message::Block(m));
        let act = |label: &str, kind, message| w::button(look, label, kind, Density::Compact, None, message);
        let Some(block) = self.document.block(number) else {
            // (its view was removed: what stands on the drawings is all there is of it)
            return rows.push(w::empty_note(look, l.text("Van dit blok is de tekening verwijderd", "The drawing of this block was removed"))).push(act(l.text("Exploderen", "Explode"), ButtonKind::Secondary, Some(Message::ExplodeDrawn)));
        };
        let times = self.document.block_places(number);
        let rows = rows
            .push(w::text_row(look, l.text("Blok", "Block"), "", &block.name, move |name| Message::Block(BlockMessage::Rename(number, name)), None))
            .push(w::empty_note(look, &format!("{times}× {}", l.text("geplaatst", "placed"))));
        if placed {
            return rows.push(row![
                act(l.text("Blok bewerken", "Edit block"), ButtonKind::Primary, send(BlockMessage::Edit(number))),
                act(l.text("Exploderen", "Explode"), ButtonKind::Secondary, Some(Message::ExplodeDrawn)),
                act(l.text("Verwijderen", "Remove"), ButtonKind::Secondary, Some(Message::RemoveMark)),
            ].spacing(4).wrap());
        }
        rows.push(w::empty_note(look, l.text("Teken en wijzig hier het blok. Elke wijziging staat meteen op alle plekken waar het blok is geplaatst. (0, 0) is het basispunt.", "Draw and change the block here. Every change is at once in every place the block stands. (0, 0) is the base point.")))
            .push(act(l.text("Klaar", "Finish"), ButtonKind::Primary, send(BlockMessage::Done)))
    }

    /// The blocks to choose from while one is placed.
    pub(crate) fn block_choices(&self, mut rows: Column<'static, Message>, chosen: u32, p: Palette, _l: Language) -> Column<'static, Message> {
        for block in self.document.blocks() {
            let pick = Message::Block(BlockMessage::Tool(Some(block.number)));
            rows = rows.push(w::toggle_chip(p.look, &block.name, block.number == chosen, Some(pick)));
        }
        rows
    }
}
