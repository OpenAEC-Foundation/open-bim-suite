//! The Select tool of the Modeller: selecting is a tool of its own, as in the reference modeller.
//! It is on when no other tool is.

use crate::{GroupsExt, MeshEditExt};
use crate::app::App;
use openaec_ui::Language;

#[easy_ext::ext(SelectExt)]
pub impl App {
    /// Switches every tool off: what is clicked is then selected. The selection stays.
    fn select_tool(&mut self) {
        self.set_model_tool(None);
        self.modeller.grid_tool = false;
        self.modeller.curtain = None;
        self.modeller.rebar_tool = None;
        self.modeller.rebar_on = None;
        self.modeller.area_on = None;
        self.modeller.rebar_at = None;
        self.modeller.points.clear();
        self.modeller.cursor = None;
        self.modeller.transform = None;
        // edit mode too: a move under way in it is dropped, as Esc drops it
        self.modeller.edit = None;
        self.measure.tool = None;
        self.measure.picks.clear();
        self.measure.hover = None;
        self.dimension_tool = false;
        self.note_tool = false;
        self.section_tool = false;
        self.draw_tool = None;
        self.label_tool = None;
    }

    /// The right button: a command running (a tool, a chain of walls, the grid tool, a move or
    /// copy, the offset, a trim, a tool that marks a plan) ends and Select is back, and no menu opens. False when no such
    /// command runs, which leaves the right button to the menu.
    fn right_click_ends_command(&mut self) -> bool {
        let runs = |app: &App| {
            app.modeller.tool.is_some()
                || app.modeller.grid_tool
                || app.modeller.transform.is_some()
                || app.modeller.offset.is_some()
                || app.modeller.pair_edit.is_some()
                || app.modeller.matching.is_some()
                // the tools that mark a plan or a section: a level mark, a dimension, a text, a section
                || app.note_tool
                || app.dimension_tool
                || app.section_tool
                || app.draw_tool.is_some()
                || app.label_tool.is_some()
        };
        if !self.modeller.in_modeller || !runs(self) {
            return false;
        }
        // Esc steps back one stage at a time (the points of a chain, then the tool)
        for _ in 0..8 {
            if !runs(self) {
                break;
            }
            let _ = self.update(crate::app::Message::Escape);
        }
        true
    }

    /// Whether the Select tool is on: no other tool is.
    fn selecting(&self) -> bool {
        self.modeller.tool.is_none()
            && !self.modeller.grid_tool
            && self.modeller.curtain.is_none()
            && self.modeller.rebar_tool.is_none()
            && self.modeller.transform.is_none()
            && self.modeller.edit.is_none()
            && self.modeller.sketch.is_none()
            && self.modeller.rebar_edit.is_none()
            && self.modeller.grab.is_none()
            && self.measure.tool.is_none()
            && !self.dimension_tool
            && !self.note_tool
            && !self.section_tool
            && self.draw_tool.is_none()
            && !self.plane_picking
    }

    /// The mouse gestures under the viewport while the Select tool of the Modeller is on, where a
    /// drag draws a box; none elsewhere.
    fn modeller_gestures(&self, l: Language) -> Option<&'static str> {
        if self.modeller.in_modeller && !self.fixed_view() {
            return Some(l.text(
                "Klik om te selecteren · Sleep voor kruisselectie · Shift voegt toe · Middelste knop pannen · Shift + middelste draaien",
                "Click to select · Drag for crossing selection · Shift adds · Middle drag to pan · Shift + middle to orbit",
            ));
        }
        if self.modeller.grid_edit.is_some() || self.editing_mesh() {
            return Some(l.text(
                "Sleep naar links voor kruisen · Naar rechts voor insluiten · Shift voegt toe · Middelste knop pannen · Shift + middelste draaien",
                "Drag left to cross · Drag right to enclose · Shift adds · Middle drag to pan · Shift + middle to orbit",
            ));
        }
        if self.modeller.sketch.is_some() || self.modeller.edit.is_some() {
            return Some(l.text(
                "Middelste knop pannen · Shift + middelste draaien · Wiel zoomen",
                "Middle drag to pan · Shift + middle to orbit · Wheel to zoom",
            ));
        }
        self.drag_selects().then(|| {
            l.text(
                "Klik: selecteren · Slepen: kader (rechts: binnen, links: raakt) · Shift: erbij · Rechtsklik: menu · Middelste knop: pannen · Shift + middelste: orbit · Wiel: zoomen · F: passend",
                "Click: select · Drag: box (right: inside, left: touching) · Shift: add · Right click: menu · Middle drag: pan · Shift + middle: orbit · Wheel: zoom · F: fit",
            )
        })
    }

    /// Whether a left drag in the viewport draws a selection box: the Select tool of the Modeller.
    fn drag_selects(&self) -> bool {
        // (with the Grid line tool a drag moves a line of a curtain wall: it is no turn of the view)
        self.modeller.in_modeller && (self.modeller.shown.is_some() || self.model.is_some()) && (!self.fixed_view() || self.selecting() || self.modeller.curtain == Some(super::curtain::CurtainTool::Line))
    }

    /// The Modeller's Esc when the tools of its own (placing, the grid, a move) have let theirs go:
    /// a tool still on is switched off, back to Select. False when the Select tool was on already.
    fn modeller_escape(&mut self) -> bool {
        // (what draws or labels on a view is a tool too, also while the model itself is selected in)
        if self.selecting() && self.draw_tool.is_none() && self.label_tool.is_none() {
            return false;
        }
        self.select_tool();
        true
    }

    /// The status line of the Select tool in the Modeller; none elsewhere or with a tool on.
    fn select_hint(&self, l: Language) -> Option<String> {
        if let Some(edit) = &self.modeller.grid_edit {
            if let Some(m) = &edit.moving { return Some(m.hint(l)); }
            return Some(format!("{} · {}", edit.selected.len(), l.text("Eindpunten · klik of kader · G / MV · X/Y/Z · Tab klaar", "Endpoints · click or box · G / MV · X/Y/Z · Tab finish")));
        }
        (self.modeller.in_modeller && self.modeller.shown.is_some() && self.selecting())
            .then(|| {
                let level = self.work_plane().2.and_then(|p| self.document.level(&p).map(|l| l.name.clone()));
                let select = l.text("Selecteren (S): klik of sleep een kader · Shift: erbij · Esc: niets", "Select (S): click or drag a box · Shift: add · Esc: nothing");
                let select = if self.open_group().is_some() {
                    l.text("In de groep: klik een onderdeel, Tab om het te bewerken · Esc: uit de groep", "In the group: click an element, Tab to edit it · Esc: out of the group")
                } else if self.group_tab() {
                    l.text("Groep: Tab om erin te gaan en onderdelen te bewerken", "Group: Tab to go into it and edit its elements")
                } else {
                    select
                };
                match level {
                    Some(name) => format!("{select} · {name} (PgUp/PgDn)"),
                    None => select.to_string(),
                }
            })
    }
}
