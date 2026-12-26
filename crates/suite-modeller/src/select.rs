//! The Select tool of the Modeller: selecting is a tool of its own, as in the reference modeller.
//! It is on when no other tool is.

use crate::{GroupsExt, MeshEditExt};
use crate::app::App;
use openaec_ui::Language;

/// The commands that wait for clicks, one at a time: see [`SelectExt::commands_on`].
pub const COMMANDS: usize = 14;

#[easy_ext::ext(SelectExt)]
pub impl App {
    /// Which commands that wait for a click are on, each at its own place.
    fn commands_on(&self) -> [bool; COMMANDS] {
        let m = &self.modeller;
        [
            m.tool.is_some(),
            m.grid_tool,
            m.transform.is_some(),
            m.offset.is_some(),
            m.pair_edit.is_some(),
            m.matching.is_some(),
            m.split,
            m.ramp.is_some(),
            m.rebar_tool.is_some(),
            self.dimension_tool,
            self.note_tool,
            self.section_tool,
            self.draw_tool.is_some(),
            self.label_tool.is_some(),
        ]
    }

    /// Lets command `k` of [`Self::commands_on`] go, with the points clicked for it. What it made
    /// stays.
    fn let_command_go(&mut self, k: usize) {
        let m = &mut self.modeller;
        match k {
            0 => {
                m.tool = None;
                (m.rehosting, m.draining, m.dormer_on) = (None, None, None);
                m.placement.studio = None;
                m.placement.last_wall = None;
                m.aim = None;
                if m.sketch.as_ref().is_some_and(|s| s.new.is_some()) {
                    m.sketch = None;
                }
            }
            1 => m.grid_tool = false,
            2 => {
                m.transform = None;
                m.gizmo = None;
            }
            3 => m.offset = None,
            4 => m.pair_edit = None,
            5 => m.matching = None,
            6 => m.split = false,
            7 => m.ramp = None,
            8 => (m.rebar_tool, m.rebar_on, m.rebar_at) = (None, None, None),
            9 => self.dimension_tool = false,
            10 => self.note_tool = false,
            11 => self.section_tool = false,
            12 => self.draw_tool = None,
            _ => self.label_tool = None,
        }
    }

    /// After a step: a command begun ends the one that was on before it (`before`), so a click is
    /// never taken by a command thought to be over. In another view (`view` was the one shown) a
    /// tool stays on and starts anew: a wall begun on one storey does not end on the next.
    fn keep_one_command(&mut self, before: [bool; COMMANDS], view: Option<&str>) {
        let now = self.commands_on();
        if now.iter().zip(before).any(|(now, before)| *now && !before) {
            let old: Vec<usize> = (0..COMMANDS).filter(|&k| before[k] && now[k]).collect();
            if !old.is_empty() {
                self.modeller.points.clear();
                self.modeller.length_typed.clear();
                self.modeller.axis_hold = None;
                old.into_iter().for_each(|k| self.let_command_go(k));
            }
        }
        if self.active_plan.as_deref() != view {
            self.leave_points();
        }
    }

    /// Drops what was clicked and typed for the command that is on; the command itself stays on
    /// where it can go on in another view.
    fn leave_points(&mut self) {
        let m = &mut self.modeller;
        m.points.clear();
        m.length_typed.clear();
        (m.cursor, m.snap_mark, m.aim, m.axis_hold, m.last_heading) = (None, None, None, None, None);
        m.placement.last_wall = None;
        (m.rebar_on, m.rebar_at) = (None, None);
        m.ramp = m.ramp.map(|_| None);
        // the lines and marks of a view are its own, and so is the plane something turns in
        m.offset = None;
        m.pair_edit = None;
        m.gizmo = None;
        if m.transform.as_ref().is_some_and(|t| t.drawn.is_some() || t.mark.is_some() || t.upright.is_some() || t.origin.is_some() || t.imported || t.kind == crate::transform::TransformKind::Rotate) {
            m.transform = None;
        }
        if let Some(t) = m.transform.as_mut() {
            t.points.clear();
            (t.line, t.plane) = (None, None);
        }
    }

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
        let runs = |app: &App| app.commands_on().contains(&true);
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
