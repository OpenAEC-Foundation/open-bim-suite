//! Circuits: which board and which circuit of it feeds the appliances selected and what they take,
//! and of a board its circuits with what each carries (see [`bim_core::electric`]).

use crate::app::kinds::modeller::circuits::{CircuitField, CircuitMessage};
use crate::app::{App, Message};
use crate::document::own_schedule::{Only, OwnColumn, OwnSchedule, COUNT};
use crate::element_props::number;
use crate::theme::Palette;
use bim_core::electric::{Cable, Circuit, Electric};
use bim_core::{Element, ElementId, PointDef, PointRole, Shape};
use iced::widget::{column, row, text, text_input};
use iced::{Center, Element as Widget, Length, Task};
use openaec_ui::design::a11y::{action::button, menu::pick_list};
use openaec_ui::Language;

/// What the breaker of a new circuit lets through (amperes).
const BREAKER: f64 = 16.0;

fn role_of(e: &Element) -> Option<PointRole> {
    match &e.shape {
        Shape::Point(PointDef { opening: None, role, .. }) => Some(*role),
        _ => None,
    }
}

/// Whether `e` is a run of cable tray or conduit.
fn is_tray(e: &Element) -> bool {
    e.linear_kind() == Some(bim_core::LinearKind::CableTray)
}

/// The part of tray `e` its cables take.
fn filled(e: &Element) -> Option<f64> {
    let Shape::Linear(l) = &e.shape else { return None };
    bim_core::electric::filled(&l.profile, &e.electric.as_ref()?.cables)
}

/// `e` with its electric side changed; one that says nothing any more has none.
fn with(e: &Element, change: impl FnOnce(&mut Electric)) -> Element {
    let mut changed = e.clone();
    let mut said = changed.electric.take().map(|x| *x).unwrap_or_default();
    change(&mut said);
    changed.electric = (said != Electric::default()).then(|| Box::new(said));
    changed
}

/// A figure with one decimal, without it when it is nothing.
fn figure(v: f64) -> String {
    crate::document::short_number(v, 1)
}

/// What an element says of the installation, as properties.
pub fn properties(model: &bim_core::Model, e: &Element) -> Vec<(&'static str, String)> {
    let Some(said) = &e.electric else { return Vec::new() };
    let mut all = Vec::new();
    if said.watts > 0.0 {
        all.push(("Power", format!("{} W", figure(said.watts))));
    }
    if let Some((board, circuit)) = model.circuit_of(e.id) {
        all.extend([("Board", board.name.clone()), ("Circuit", circuit.number.to_string())]);
        if !circuit.name.is_empty() {
            all.push(("CircuitName", circuit.name.clone()));
        }
        all.push(("Breaker", format!("{} A", figure(circuit.amps))));
    }
    if !said.cables.is_empty() {
        all.push(("Cables", Cable::write(&said.cables)));
        if let Some(part) = filled(e) {
            all.push(("CableFill", format!("{:.0} %", part * 100.0)));
        }
    }
    if !said.circuits.is_empty() {
        all.push(("Circuits", said.circuits.len().to_string()));
    }
    all
}

/// The layer the wires of a plan are switched by.
pub(crate) const WIRES: &str = "IfcCableSegment";

/// The wire of every circuit on a plan drawn at 1 : `scale`, of what is `there`: what its note
/// goes by when it is dragged, the board and the number of the circuit, where that stands, and the
/// wire: a bow from one appliance to the next. It begins at the board, or where that is not there
/// at an arrow the way it lies.
pub(crate) fn wires(model: &bim_core::Model, scale: f64, there: impl Fn(&Element) -> bool) -> Vec<(String, String, glam::DVec2, Vec<[[f64; 2]; 2]>)> {
    let mut out = Vec::new();
    for board in model.boards() {
        let Shape::Point(p) = board.shape_in_project(&model.grid) else { continue };
        let foot = p.at.truncate();
        for circuit in board.electric.iter().flat_map(|x| &x.circuits) {
            let way: Vec<glam::DVec2> = model.circuit_way(board.id, circuit.number, &there).into_iter().map(|(_, at)| at.truncate()).collect();
            let Some(&first) = way.first() else { continue };
            let mut lines = Vec::new();
            // (said by the wire that comes from the board: what it feeds stands where a room is named)
            let mut said = foot.midpoint(first) + (first - foot).perp() * BOW;
            if there(board) {
                lines.extend(bow(foot, first));
            } else {
                // 12 mm of wire on paper, and a head of 2 mm
                let towards = (foot - first).try_normalize().unwrap_or(glam::DVec2::Y);
                let end = first + towards * 0.012 * scale;
                said = end;
                lines.push([first.to_array(), end.to_array()]);
                lines.extend([1.0, -1.0].map(|side| [end.to_array(), (end - (towards * 2.0 + towards.perp() * side) * 0.001 * scale).to_array()]));
            }
            lines.extend(way.windows(2).flat_map(|w| bow(w[0], w[1])));
            out.push((format!("circuit.{}.{}", board.id.0, circuit.number), format!("{} · {}", board.name, circuit.number), said + glam::DVec2::splat(0.0015 * scale), lines));
        }
    }
    out
}

/// How far a wire bows out, of its length.
const BOW: f64 = 0.15;

/// A wire from `a` to `b`, bowed to its left so that it does not lie along a wall.
fn bow(a: glam::DVec2, b: glam::DVec2) -> Vec<[[f64; 2]; 2]> {
    const STEPS: usize = 12;
    let out = (b - a).perp() * BOW;
    let at = |k: usize| {
        let t = k as f64 / STEPS as f64;
        (a.lerp(b, t) + out * 4.0 * t * (1.0 - t)).to_array()
    };
    (0..STEPS).filter(|_| a.distance_squared(b) > 1e-12).map(|k| [at(k), at(k + 1)]).collect()
}

#[easy_ext::ext(CircuitsExt)]
pub impl App {
    /// The appliances selected that a circuit can feed.
    fn powered_selection(&self) -> Vec<&Element> {
        self.selected_modelled().into_iter().filter_map(|id| self.modeller.model.get(id)).filter(|e| role_of(e).is_some_and(PointRole::takes_power)).collect()
    }

    /// The board selected, alone.
    fn selected_board(&self) -> Option<&Element> {
        self.defined().filter(|e| role_of(e) == Some(PointRole::Board))
    }

    fn circuit_update(&mut self, message: CircuitMessage) -> Task<Message> {
        use CircuitMessage as M;
        if let M::Typed(field, typed) = message {
            if self.modeller.circuit_typed.as_ref().is_some_and(|(f, _)| *f != field) {
                self.apply_circuit_typed();
            }
            self.modeller.circuit_typed = Some((field, typed));
            return Task::none();
        }
        self.apply_circuit_typed();
        match message {
            M::Board(board) => {
                let Some(board) = board else {
                    self.change_powered(|x| x.on = None);
                    return Task::none();
                };
                // on its first circuit, made when it has none
                let number = match self.modeller.model.get(board).and_then(|e| e.electric.as_ref()?.circuits.first()) {
                    Some(c) => c.number,
                    None => {
                        let selected = self.selected_modelled();
                        let number = self.add_circuit(board);
                        crate::groups::GroupsExt::select_modelled_group(self, &selected);
                        number
                    }
                };
                self.change_powered(|x| x.on = Some((board, number)));
            }
            M::Number(number) => self.change_powered(|x| x.on = x.on.map(|(board, _)| (board, number))),
            M::Add => {
                if let Some(board) = self.selected_board().map(|e| e.id) {
                    self.add_circuit(board);
                    self.select_modelled(board);
                }
            }
            M::Remove(number) => self.change_board(|x| x.circuits.retain(|c| c.number != number)),
            M::ThreePhase(number, on) => self.change_board(|x| x.circuits.iter_mut().filter(|c| c.number == number).for_each(|c| c.three_phase = on)),
            M::Select(number) => {
                let Some(board) = self.selected_board().map(|e| e.id) else { return Task::none() };
                let on = self.modeller.model.on_circuit(board, number);
                if !on.is_empty() {
                    self.sel.clear();
                    crate::groups::GroupsExt::select_modelled_group(self, &on);
                }
            }
            M::Schedule => return self.board_schedule(),
            M::Apply | M::Typed(..) => {}
        }
        Task::none()
    }

    fn apply_circuit_typed(&mut self) {
        let Some((field, typed)) = self.modeller.circuit_typed.take() else { return };
        let typed = typed.trim().to_string();
        match field {
            CircuitField::Watts => {
                let watts = if typed.is_empty() { Some(0.0) } else { number(&typed).filter(|w| w.is_finite() && *w >= 0.0) };
                if let Some(watts) = watts {
                    self.change_powered(|x| x.watts = watts);
                }
            }
            CircuitField::Cables => {
                if let Some(cables) = Cable::read(&typed) {
                    let of: Vec<ElementId> = self.selected_trays().iter().map(|e| e.id).collect();
                    self.change_electric(&of, |x| x.cables = cables.clone());
                }
            }
            CircuitField::Name(number) => self.change_board(|x| x.circuits.iter_mut().filter(|c| c.number == number).for_each(|c| c.name = typed.clone())),
            CircuitField::Amps(of) => {
                if let Some(amps) = number(&typed).filter(|a| a.is_finite() && *a > 0.0) {
                    self.change_board(|x| x.circuits.iter_mut().filter(|c| c.number == of).for_each(|c| c.amps = amps));
                }
            }
        }
    }

    /// The runs of cable tray selected.
    fn selected_trays(&self) -> Vec<&Element> {
        self.selected_modelled().into_iter().filter_map(|id| self.modeller.model.get(id)).filter(|e| is_tray(e)).collect()
    }

    /// Changes the electric side of every appliance selected: one step.
    fn change_powered(&mut self, change: impl Fn(&mut Electric)) {
        let of: Vec<ElementId> = self.powered_selection().iter().map(|e| e.id).collect();
        self.change_electric(&of, change);
    }

    fn change_electric(&mut self, of: &[ElementId], change: impl Fn(&mut Electric)) {
        let changed: Vec<Element> = of.iter().filter_map(|id| self.modeller.model.get(*id)).map(|e| (e, with(e, &change))).filter(|(was, now)| *was != now).map(|(_, now)| now).collect();
        if changed.is_empty() {
            return;
        }
        let selected = self.selected_modelled();
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.show_modelled();
                self.sel.clear();
                crate::groups::GroupsExt::select_modelled_group(self, &selected);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    fn change_board(&mut self, change: impl FnOnce(&mut Electric)) {
        let Some(e) = self.selected_board().cloned() else { return };
        let changed = with(&e, change);
        if changed == e {
            return;
        }
        match self.modeller.model.edit_connected(vec![changed], &[]) {
            Ok(_) => {
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// A circuit more on `board`, with the first number that is free there; its number. A board
    /// that is called as another is given a number with its first circuit: its schedule goes by
    /// its name.
    fn add_circuit(&mut self, board: ElementId) -> u16 {
        let Some(e) = self.modeller.model.get(board).cloned() else { return 1 };
        let mut number = 1;
        let mut changed = with(&e, |x| {
            number = (1..).find(|n| x.circuits.iter().all(|c| c.number != *n)).unwrap_or(1);
            x.circuits.push(Circuit { number, name: String::new(), amps: BREAKER, three_phase: false });
            x.circuits.sort_by_key(|c| c.number);
        });
        let taken = |name: &str| self.modeller.model.boards().any(|b| b.id != board && b.name == name);
        if taken(&e.name) {
            changed.name = bim_library::first_free(2, |n| format!("{} {n}", e.name), taken);
        }
        match self.modeller.model.edit_connected(vec![changed], &[]) {
            Ok(_) => self.show_modelled(),
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        number
    }

    /// The schedule of the board selected: a row for each circuit with what it carries.
    fn board_schedule(&mut self) -> Task<Message> {
        let Some(board) = self.selected_board().cloned() else { return Task::none() };
        let l = crate::app::generated_language();
        let Some(level) = board.level.clone().or_else(|| self.document.levels().first().map(|l| l.path.clone())) else { return Task::none() };
        let column = |heading: &str, says: &str| OwnColumn { heading: heading.to_string(), says: says.to_string() };
        let own = OwnSchedule {
            columns: vec![
                column(l.text("Groep", "Circuit"), "Circuit"),
                column(l.text("Omschrijving", "Description"), "CircuitName"),
                column(l.text("Beveiliging", "Breaker"), "Breaker"),
                column(l.text("Aantal", "Number"), COUNT),
                column(l.text("Vermogen (W)", "Power (W)"), "=[Power]"),
            ],
            only: vec![Only { says: "Board".into(), than: board.name.clone(), ..Default::default() }],
            group: true,
            total: true,
            ..Default::default()
        };
        self.add_own_schedule(&level, &own, &format!("{} {}", l.text("Groepenstaat", "Circuit schedule"), board.name))
    }

    /// The electric side of what is selected: of appliances what they take and what feeds them,
    /// of a board its circuits.
    fn circuit_rows(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        if !self.annotates {
            return None;
        }
        let send = Message::Circuit;
        let shown = |field: CircuitField, now: String| self.modeller.circuit_typed.as_ref().filter(|(f, _)| *f == field).map_or(now, |(_, t)| t.clone());
        let typing = move |field: CircuitField, value: String, label: &str| crate::app::common::view_props::said_field(text_input(label, &value).on_input(move |t| send(CircuitMessage::Typed(field, t))).on_submit(send(CircuitMessage::Apply)).size(12).padding([2, 6]), label, &value);
        let press = move |label: String, on: bool, message: CircuitMessage| button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(send(message));
        let label = |words: &'static str| text(words).size(12).color(p.text_secondary).width(Length::FillPortion(2));
        if let Some(board) = self.selected_board() {
            let mut rows = column![].spacing(5);
            let circuits = board.electric.as_ref().map(|x| x.circuits.as_slice()).unwrap_or_default();
            for (c, (watts, count)) in circuits.iter().zip(self.modeller.model.circuit_load(board.id)) {
                let used = c.used(watts);
                rows = rows.push(
                    row![
                        press(c.number.to_string(), false, CircuitMessage::Select(c.number)),
                        typing(CircuitField::Name(c.number), shown(CircuitField::Name(c.number), c.name.clone()), l.text("Omschrijving", "Description")),
                        iced::widget::container(typing(CircuitField::Amps(c.number), shown(CircuitField::Amps(c.number), figure(c.amps)), l.text("Beveiliging (A)", "Breaker (A)"))).width(48),
                        press("3~".into(), c.three_phase, CircuitMessage::ThreePhase(c.number, !c.three_phase)),
                        press("×".into(), false, CircuitMessage::Remove(c.number)),
                    ]
                    .spacing(4)
                    .align_y(Center),
                );
                let says = format!("{count} × · {} W · {} A · {:.0}%", figure(watts), figure(c.current(watts)), used * 100.0);
                rows = rows.push(text(says).size(11).color(if used > 1.0 { crate::theme::hex(0xDC2626) } else { p.text_muted }));
            }
            rows = rows.push(row![press(l.text("+ Groep", "+ Circuit").into(), false, CircuitMessage::Add), press(l.text("Groepenstaat maken", "Make circuit schedule").into(), false, CircuitMessage::Schedule)].spacing(4).wrap());
            return Some(rows.into());
        }
        let trays = self.selected_trays();
        if let Some(first) = trays.first() {
            let cables = |e: &Element| e.electric.as_ref().map(|x| x.cables.clone()).unwrap_or_default();
            let now = cables(first);
            let alike = trays.iter().all(|e| cables(e) == now);
            let title = l.text("Kabels (aantal x mm)", "Cables (number x mm)");
            let value = shown(CircuitField::Cables, if alike { Cable::write(&now) } else { String::new() });
            let mut rows = column![row![label(title), iced::widget::container(typing(CircuitField::Cables, value, "3x12, 1x20")).width(Length::FillPortion(3))].spacing(8).align_y(Center)].spacing(5);
            if let Some(part) = trays.iter().filter_map(|e| filled(e)).reduce(f64::max).filter(|_| !now.is_empty() || !alike) {
                rows = rows.push(text(format!("{} {:.0}%", l.text("Vulling", "Filled"), part * 100.0)).size(11).color(if part > 1.0 { crate::theme::hex(0xDC2626) } else { p.text_muted }));
            }
            return Some(rows.into());
        }
        let selected = self.powered_selection();
        let first = selected.first()?;
        let of = |e: &Element| e.electric.as_deref().cloned().unwrap_or_default();
        let now = of(first);
        let alike = |same: &dyn Fn(&Electric) -> bool| selected.iter().all(|e| same(&of(e)));
        let watts = if alike(&|x| x.watts == now.watts) && now.watts > 0.0 { figure(now.watts) } else { String::new() };
        let mut rows = column![row![label(l.text("Vermogen (W)", "Power (W)")), iced::widget::container(typing(CircuitField::Watts, shown(CircuitField::Watts, watts), l.text("Vermogen (W)", "Power (W)"))).width(Length::FillPortion(3))].spacing(8).align_y(Center)].spacing(5);
        let boards: Vec<(ElementId, String)> = self.modeller.model.boards().map(|b| (b.id, b.name.clone())).collect();
        if boards.is_empty() {
            rows = rows.push(text(l.text("Plaats eerst een groepenkast om dit op een groep te zetten.", "Place a distribution board first to put this on a circuit.")).size(11).color(p.text_muted).wrapping(text::Wrapping::Word));
            return Some(rows.into());
        }
        // (two boards of one name are told apart by where they stand in the list)
        let none = l.text("geen", "none").to_string();
        let said = |k: usize| if boards.iter().filter(|b| b.1 == boards[k].1).count() > 1 { format!("{} #{}", boards[k].1, boards[k].0 .0) } else { boards[k].1.clone() };
        let names: Vec<String> = std::iter::once(none.clone()).chain((0..boards.len()).map(said)).collect();
        let fed = now.on.filter(|_| alike(&|x| x.on.map(|o| o.0) == now.on.map(|o| o.0))).and_then(|(board, _)| boards.iter().position(|b| b.0 == board));
        let shown_board = if alike(&|x| x.on.is_none()) { Some(none) } else { fed.map(|k| names[k + 1].clone()) };
        let (all, ids) = (names.clone(), boards.clone());
        let various = l.text("Verschillend", "Various");
        let title = l.text("Groepenkast", "Distribution board");
        rows = rows.push(
            row![
                label(title),
                pick_list(names, shown_board, move |c: String| send(CircuitMessage::Board(all.iter().position(|a| *a == c).and_then(|k| k.checked_sub(1)).map(|k| ids[k].0)))).placeholder(various).label(title).text_size(12).padding([2, 6]).width(Length::FillPortion(3)),
            ]
            .spacing(8)
            .align_y(Center),
        );
        if let Some(board) = fed.and_then(|k| self.modeller.model.get(boards[k].0)) {
            let circuits: Vec<(u16, String)> = board.electric.iter().flat_map(|x| x.circuits.iter()).map(|c| (c.number, format!("{} {}", c.number, c.name).trim().to_string())).collect();
            let names: Vec<String> = circuits.iter().map(|c| c.1.clone()).collect();
            let on = now.on.filter(|_| alike(&|x| x.on == now.on)).and_then(|(_, n)| circuits.iter().find(|c| c.0 == n)).map(|c| c.1.clone());
            let title = l.text("Groep", "Circuit");
            rows = rows.push(
                row![
                    label(title),
                    pick_list(names, on, move |c: String| send(CircuitMessage::Number(circuits.iter().find(|a| a.1 == c).map_or(1, |a| a.0)))).placeholder(various).label(title).text_size(12).padding([2, 6]).width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center),
            );
        }
        Some(rows.into())
    }
}
