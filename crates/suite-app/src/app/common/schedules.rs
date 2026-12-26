//! Schedules (Revit): the explorer group, the document tabs and the table under the viewport.
//! A click on a row selects its elements in the model. The table draws only the rows in sight,
//! so a schedule of a thousand walls keeps the viewport smooth.

use crate::app::{group_header, App, Message, FONT, FONT_BOLD};
use crate::model::Schedule;
use crate::selection::Pickable;
use crate::theme::Palette;
use iced::widget::operation::AbsoluteOffset;
use iced::widget::scrollable::{Direction, RelativeOffset, Scrollbar, Viewport};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use iced::widget::{column, container, operation, row, rule, scrollable, text, Column, Space};
use iced::{Center, Element, Fill, Padding, Task};
use openaec_ui::Language;
use serde_json::{json, Value};
use std::collections::HashSet;

/// The document tab of the 3D view.
pub const VIEW_3D: &str = "3d";
/// Height of a table row (logical pixels).
pub(crate) const ROW: f32 = 22.0;
/// The scrollable of the table rows, to show a schedule from its top, and that of the headings.
pub(crate) const TABLE: &str = "schedule-rows";
pub(crate) const HEADER: &str = "schedule-headings";

/// The document tab of a schedule.
pub fn tab_id(schedule: usize) -> String {
    format!("schedule:{schedule}")
}

/// The schedule of a document tab.
pub fn tab_schedule(id: &str) -> Option<usize> {
    id.strip_prefix("schedule:")?.parse().ok()
}

/// Runs the schedules a loader left (see [`crate::model::Later`]) on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn later_task(id: u64, work: Box<dyn FnOnce() -> Vec<Schedule> + Send>) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(work());
            });
            rx.await.unwrap_or_default()
        },
        move |schedules| Message::Schedules(id, schedules),
    )
}

/// The browser has no threads: the schedules are computed in the task.
#[cfg(target_arch = "wasm32")]
pub(crate) fn later_task(id: u64, work: Box<dyn FnOnce() -> Vec<Schedule> + Send>) -> Task<Message> {
    Task::perform(async move { work() }, move |schedules| Message::Schedules(id, schedules))
}

impl App {
    /// Tables embedded alongside drawing views open in the same table editor
    /// as tables supplied directly by a model loader.
    pub fn register_sheet_schedules(&mut self) {
        self.list_own_schedules();
        use crate::model::ScheduleRow;
        for plan in self.document.plans() {
            let data = &self.document.view_presentation(&plan.path)["schedule"];
            let (Some(cols),Some(records)) = (data["columns"].as_array(),data["rows"].as_array()) else { continue };
            if cols.is_empty() || self.schedules.iter().any(|s| s.name == plan.name) { continue; }
            let columns: Vec<_> = cols.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
            let mut rows: Vec<_> = records.iter().filter_map(|row| {
                let values = row.as_array()?;
                let cells = (0..columns.len()).map(|i| values.get(i).and_then(Value::as_str).map(str::to_string)).collect();
                Some(ScheduleRow { cells, ..Default::default() })
            }).collect();
            if let Some(i) = data["total"]["column"].as_u64().map(|i| i as usize).filter(|i| *i < columns.len()) {
                let mut cells = vec![None;columns.len()];
                cells[i] = Some(data["total"]["value"].to_string());
                rows.push(ScheduleRow { cells,total:true,..Default::default() });
            }
            self.schedules.push(Schedule { name:plan.name.clone(),title:plan.name.clone(),columns,rows,computed:true });
        }
    }

    /// Starts computing the schedules the loader left for after the model shows.
    pub fn compute_schedules(&mut self) -> Task<Message> {
        self.register_sheet_schedules();
        let Some(model) = &self.model else { return Task::none() };
        let Some(work) = model.project.schedules.take() else { return Task::none() };
        self.schedules_pending = true;
        later_task(model.id, work)
    }

    /// Writes the computed schedules to an Excel workbook: asks where, then writes it there (in
    /// the browser: to the downloads).
    pub fn export_schedules(&self) -> Task<Message> {
        let schedules: Vec<&Schedule> = self.schedules.iter().filter(|s| s.computed).collect();
        let Some(model) = self.model.as_ref().filter(|_| !schedules.is_empty()) else { return Task::none() };
        let name = format!("{}.xlsx", model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "schedules".into()));
        let workbook = crate::export::xlsx::workbook(&schedules).map_err(|e| format!("Cannot export {name}: {e}"));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut dialog = rfd::AsyncFileDialog::new().set_title("Export").set_file_name(name).add_filter("Excel", &["xlsx"]);
            if let Some(folder) = model.path.parent().filter(|f| f.is_dir()) {
                dialog = dialog.set_directory(folder);
            }
            Task::perform(
                async move {
                    let path = dialog.save_file().await?.path().to_path_buf();
                    let start = web_time::Instant::now();
                    // the dialog asked before replacing a file
                    let written = workbook.and_then(|bytes| crate::export::write_file(&path, true, |out| std::io::Write::write_all(out, &bytes)).map_err(|e| format!("Cannot export {}: {e}", path.display())));
                    Some(written.map(|()| (path, start.elapsed().as_secs_f32())))
                },
                Message::Exported,
            )
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mime = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
            let done = workbook.and_then(|bytes| crate::ui::host_io::download(&name, &bytes, mime));
            Task::done(Message::Exported(Some(done.map(|()| (std::path::PathBuf::from(name), 0.0)))))
        }
    }

    /// The bending schedule of the model written as a BVBS exchange file (`.abs`), asked where:
    /// what a bending shop reads into its machines. Nothing without reinforcement.
    pub fn export_bars(&self) -> Task<Message> {
        let Some(lines) = self.bar_exchange() else { return Task::none() };
        let stem = self.model.as_ref().and_then(|m| m.path.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "bending schedule".into());
        let name = format!("{stem}.abs");
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut dialog = rfd::AsyncFileDialog::new().set_title("Export").set_file_name(name).add_filter("BVBS", &["abs"]);
            if let Some(folder) = self.model.as_ref().and_then(|m| m.path.parent()).filter(|f| f.is_dir()) {
                dialog = dialog.set_directory(folder);
            }
            Task::perform(
                async move {
                    let path = dialog.save_file().await?.path().to_path_buf();
                    let start = web_time::Instant::now();
                    // the dialog asked before replacing a file
                    let written = crate::export::write_file(&path, true, |out| std::io::Write::write_all(out, lines.as_bytes())).map_err(|e| format!("Cannot export {}: {e}", path.display()));
                    Some(written.map(|()| (path, start.elapsed().as_secs_f32())))
                },
                Message::Exported,
            )
        }
        #[cfg(target_arch = "wasm32")]
        {
            let done = crate::ui::host_io::download(&name, lines.as_bytes(), "text/plain");
            Task::done(Message::Exported(Some(done.map(|()| (std::path::PathBuf::from(name), 0.0)))))
        }
    }

    /// Opens a schedule in its own tab, or shows its tab when it is open.
    pub fn open_schedule(&mut self, i: usize) -> Task<Message> {
        if !self.open_schedules.contains(&i) {
            self.open_schedules.push(i);
        }
        self.show_schedule(Some(i))
    }

    /// Shows a schedule's tab, from its top (`None`: the 3D view alone).
    pub fn show_schedule(&mut self, i: Option<usize>) -> Task<Message> {
        // a schedule's tab replaces a shown sheet, under the 3D view
        if i.is_some() {
            self.active_sheet = None; self.active_draft = None;
            self.active_doc_sheet = None; self.booklet.shown = false;
            self.ifc.shown = false;
            self.docs.shown = false;
            self.load_view(None);
        }
        if self.active_schedule == i {
            return Task::none();
        }
        self.active_schedule = i;
        self.schedule_scroll = (0.0, 0.0);
        Task::batch([operation::snap_to(TABLE, RelativeOffset::START), operation::snap_to(HEADER, RelativeOffset::START)])

    }

    /// Closes a schedule's tab; when it was shown, the tab before it (or the 3D view) shows.
    pub fn close_schedule(&mut self, i: usize) -> Task<Message> {
        let Some(k) = self.open_schedules.iter().position(|&s| s == i) else { return Task::none() };
        self.open_schedules.remove(k);
        if self.active_schedule != Some(i) {
            return Task::none();
        }
        let next = k.checked_sub(1).or((!self.open_schedules.is_empty()).then_some(0)).map(|k| self.open_schedules[k]);
        self.show_schedule(next)
    }

    /// Selects the drawn elements of a schedule row; the first of them shows its properties.
    pub fn select_row(&mut self, schedule: usize, row: usize) {
        let Some(model) = self.model.clone() else { return };
        self.set_structural_selection(Vec::new());
        let Some(r) = self.schedules.get(schedule).and_then(|s| s.rows.get(row)) else { return };
        let drawn: HashSet<u64> = model.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
        let ids: Vec<u64> = r.elements.iter().copied().filter(|id| drawn.contains(id)).collect();
        // with Ctrl or Shift the row's elements join those selected (rows taken together)
        let add = self.modifiers.control() || self.modifiers.shift();
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if self.collab.isolate {
            // the Validator isolates what is clicked: this row alone, another row in its place,
            // the same row again shows everything
            if !add && self.picked_row == Some((schedule, row)) {
                self.picked_row = None;
                self.sel.clear();
                self.selection_changed();
                self.show_all_elements();
                return;
            }
            self.picked_row = Some((schedule, row));
            let mut all: Vec<u64> = if add { self.sel.items().iter().filter_map(|i| if let Pickable::Element(id) = i { Some(*id) } else { None }).collect() } else { Vec::new() };
            all.extend(ids);
            self.collab_go_to(all);
            return;
        }
        if !add {
            self.sel.clear();
        }
        self.sel.extend(ids.into_iter().map(Pickable::Element));
        self.selection_changed();
    }

    /// The explorer group of the schedules, by name (Revit's "Schedules/Quantities").
    pub fn schedules_group<'a>(&self, p: Palette, l: Language, query: &str, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let schedules = &self.schedules;
        if self.schedules_pending {
            let tag = l.text("rekent…", "computing…");
            return body.push(group_header(p, l.text("Staten", "Schedules"), Some(tag), 0, false, Message::ToggleExplorer(3)));
        }
        if schedules.is_empty() {
            return body;
        }
        let shown: Vec<usize> = (0..schedules.len()).filter(|&i| query.is_empty() || schedules[i].name.to_lowercase().contains(query)).collect();
        let open = self.explorer_open[3] || !query.is_empty();
        body = body.push(group_header(p, l.text("Staten", "Schedules"), Some("beta"), shown.len(), open, Message::ToggleExplorer(3)));
        if !open {
            return body;
        }
        for i in shown {
            let active = self.active_schedule == Some(i);
            // schedules without computed rows (material takeoffs, key schedules) are muted
            let color = if active { p.accent } else if schedules[i].computed { p.text } else { p.text_muted };
            let item = button(text(schedules[i].name.clone()).size(12).color(color).wrapping(Wrapping::WordOrGlyph).width(Fill))
                .padding([3, 6])
                .width(Fill)
                .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
                .on_press(Message::OpenSchedule(i));
            body = body.push(container(item).padding(Padding { left: 14.0, ..Padding::ZERO }).width(Fill));
        }
        body
    }

    /// A schedule as a table: its title and row count, the headings, then the rows in sight.
    /// Columns are as wide as their longest value (up to a limit); a row with drawn elements
    /// selects them, the row of the selected element is marked.
    pub fn schedule_table<'a>(&'a self, p: Palette, l: Language, index: usize, s: &'a Schedule) -> Element<'a, Message> {
        let Some(model) = &self.model else { return Space::new().into() };
        let widths: Vec<f32> = (0..s.columns.len())
            .map(|c| {
                let longest = s.rows.iter().take(1000).filter_map(|r| r.cells.get(c)?.as_deref()).map(|v| v.chars().count());
                let chars = longest.chain([s.columns[c].chars().count()]).max().unwrap_or(1);
                (chars as f32 * 7.0 + 14.0).clamp(48.0, 320.0)
            })
            .collect();
        let width: f32 = widths.iter().sum();
        let cell = |t: iced::widget::Text<'a>, w: f32| container(t.wrapping(Wrapping::None)).width(w).padding([0, 6]).clip(true);

        let header = row(s.columns.iter().zip(&widths).map(|(h, &w)| cell(text(h.as_str()).size(11).font(FONT_BOLD).color(p.text_secondary), w).into()))
            .height(ROW + 4.0)
            .align_y(Center);

        // the rows in sight, with space for those above and below (the height is known after
        // the first scroll; until then, enough rows for a tall window)
        let (offset, height) = self.schedule_scroll;
        let first = ((offset / ROW).floor().max(0.0) as usize).min(s.rows.len());
        let last = (first + (height.max(1200.0) / ROW).ceil() as usize + 2).min(s.rows.len());
        let selected = self.selected.and_then(|(_, id)| id);
        let mut rows = column![Space::new().height(first as f32 * ROW)];
        for (k, r) in s.rows[first..last].iter().enumerate() {
            let active = selected.is_some_and(|id| r.elements.contains(&id));
            let font = if r.total { FONT_BOLD } else { FONT };
            let cells = row(r.cells.iter().zip(&widths).map(|(v, &w)| {
                let t = match v {
                    Some(v) => text(v.as_str()).color(if active { p.accent } else { p.text }),
                    None => text("?").color(p.text_muted),
                };
                cell(t.size(12).font(font), w).into()
            }))
            .height(ROW)
            .align_y(Center);
            let drawn = !r.total && r.elements.iter().any(|id| model.props.contains_key(id));
            rows = rows.push(if drawn {
                Element::from(
                    button(cells)
                        .padding(0)
                        .style(move |_, st| if active { p.ribbon_button(true, st) } else { p.row_button(st) })
                        .on_press(Message::ScheduleRow(index, first + k)),
                )
            } else {
                cells.into()
            });
        }
        rows = rows.push(Space::new().height((s.rows.len() - last) as f32 * ROW));

        let count = s.rows.iter().filter(|r| !r.total).count();
        let info = if s.computed {
            format!("{count} {}", l.text("rijen", "rows"))
        } else {
            l.text("rijen van materiaal- en sleutelstaten worden nog niet berekend", "rows of material takeoffs and key schedules are not computed yet")
                .to_string()
        };
        let close = button(text("×").size(14).color(p.text_secondary))
            .padding([0, 6])
            .style(move |_, st| p.row_button(st))
            .on_press(Message::CloseSchedule(index));
        let bar = row![
            text(s.title.as_str()).size(12).font(FONT_BOLD).color(p.text),
            text(info).size(11).color(p.text_muted),
            Space::new().width(Fill),
            close,
        ]
        .spacing(10)
        .align_y(Center)
        .padding([4, 8]);

        // the headings stay in place while the rows scroll, and follow them sideways (see
        // `scrolled`); both scrollbars sit at the edges of the pane
        let both = Direction::Both { vertical: Scrollbar::new(), horizontal: Scrollbar::new() };
        column![
            bar,
            scrollable(header.width(width)).id(HEADER).direction(Direction::Horizontal(Scrollbar::hidden())).width(Fill),
            rule::horizontal(1),
            scrollable(rows.width(width)).id(TABLE).direction(both).on_scroll(Message::ScheduleScroll).width(Fill).height(Fill),
        ]
        .into()
    }

    /// Whether a schedule's table shows, so the right pane offers the export of the schedules.
    pub fn schedule_export_shown(&self) -> bool {
        self.active_schedule.is_some_and(|i| i < self.schedules.len())
    }

    /// The export of every schedule of the file to an Excel workbook, a sheet each: for the
    /// right pane, so no button stands over the table.
    pub fn schedule_export_control(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let excel = button(text("Excel").size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(false, st)).on_press(Message::ExportSchedules);
        // with reinforcement in the model: its bending schedule for the bending machine
        let bars = self.bar_exchange().is_some().then(|| button(text("BVBS").size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(false, st)).on_press(Message::ExportBars));
        let mut controls = iced::widget::Row::new().spacing(6).push(excel);
        if let Some(bars) = bars {
            controls = controls.push(bars);
        }
        let mut all = iced::widget::Column::new().spacing(6).push(controls);
        if self.bar_exchange().is_some() {
            // what the bars are detailed with: a choice a row, the one in force marked
            let rules = self.document.bar_rules();
            let choice = move |label: String, on: bool, to: bim_core::reinforcement::detailing::Detailing| button(text(label).size(11)).padding([3, 8]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::BarRules(to));
            let named = |name: &'static str| text(name).size(11).color(p.text_secondary);
            let mut concrete = iced::widget::Row::new().spacing(4);
            for fck in [20.0, 25.0, 30.0, 35.0, 45.0] {
                concrete = concrete.push(choice(format!("C{fck:.0}"), rules.fck == fck, bim_core::reinforcement::detailing::Detailing { fck, ..rules }));
            }
            let mut stock = iced::widget::Row::new().spacing(4);
            for length in [6.0, 12.0, 14.0, 16.0] {
                stock = stock.push(choice(crate::document::metres_text(length, 0), rules.stock == length, bim_core::reinforcement::detailing::Detailing { stock: length, ..rules }));
            }
            let mut lapped = iced::widget::Row::new().spacing(4);
            for (share, label) in [(0.25, "25%"), (1.0 / 3.0, "33%"), (0.5, "50%"), (1.0, "100%")] {
                lapped = lapped.push(choice(label.to_string(), (rules.lapped - share).abs() < 1e-9, bim_core::reinforcement::detailing::Detailing { lapped: share, ..rules }));
            }
            all = all
                .push(named(l.text("Beton, waar een element geen klasse noemt", "Concrete, where an element names no class")))
                .push(concrete)
                .push(named(l.text("Handelslengte", "Stock length")))
                .push(stock)
                .push(named(l.text("Staven op één plek gelast", "Bars lapped at one place")))
                .push(lapped);
        }
        container(all).padding([2, 8]).into()
    }

    /// The rows scrolled: remembers which are in sight and moves the headings along.
    pub fn scrolled(&mut self, v: Viewport) -> Task<Message> {
        self.schedule_scroll = (v.absolute_offset().y, v.bounds().height);
        operation::scroll_to(HEADER, AbsoluteOffset { x: Some(v.absolute_offset().x), y: None })
    }
}

// ---- remote control ----

/// Element ids listed per row at most (a group row can hold a thousand walls).
pub(crate) const REMOTE_IDS: usize = 100;

impl App {
    /// Remote `list_schedules`: every schedule with its columns and row count.
    pub fn schedules_json(&self) -> Result<Value, String> {
        self.model.as_ref().ok_or("no model is open: call open_file first")?;
        let list: Vec<Value> = self
            .schedules
            .iter()
            .enumerate()
            .map(|(i, s)| {
                json!({
                    "index": i,
                    "name": s.name,
                    "columns": s.columns,
                    "rows": s.rows.iter().filter(|r| !r.total).count(),
                    "computed": s.computed,
                    "shown": self.active_schedule == Some(i),
                })
            })
            .collect();
        Ok(json!({ "computing": self.schedules_pending, "count": list.len(), "schedules": list }))
    }

    /// Remote `get_schedule`: a schedule's rows (`offset`, `limit`); with `show`, its table opens
    /// under the viewport.
    pub fn remote_schedule(&mut self, a: &Value) -> (Result<Value, String>, Task<Message>) {
        let i = match self.find_schedule(a.get("schedule")) {
            Ok(i) => i,
            Err(e) => return (Err(e), Task::none()),
        };
        let s = &self.schedules[i];
        let (offset, limit) = crate::ui::host_io::page(a, 100, 200);
        let rows: Vec<Value> = s
            .rows
            .iter()
            .skip(offset)
            .take(limit)
            .map(|r| {
                let mut row = json!({ "cells": r.cells, "element_count": r.elements.len() });
                if r.total {
                    row["total"] = json!(true);
                } else {
                    row["elements"] = json!(r.elements.iter().take(REMOTE_IDS).collect::<Vec<_>>());
                }
                row
            })
            .collect();
        let answer = json!({
            "index": i,
            "name": s.name,
            "title": s.title,
            "columns": s.columns,
            "computed": s.computed,
            "row_count": s.rows.len(),
            "offset": offset,
            "rows": rows,
            "note": "cells are as Revit shows them; null means the reader could not work the value out",
        });
        let show = a.get("show").and_then(Value::as_bool).unwrap_or(false);
        (Ok(answer), if show { self.open_schedule(i) } else { Task::none() })
    }

    /// A schedule by index or name (exact, else the first containing it, ignoring case).
    pub(crate) fn find_schedule(&self, spec: Option<&Value>) -> Result<usize, String> {
        self.model.as_ref().ok_or("no model is open: call open_file first")?;
        if self.schedules_pending {
            return Err("the schedules are still being computed: try again in a few seconds".into());
        }
        let spec = spec.ok_or("schedule (index or name) is required")?;
        if let Some(i) = spec.as_u64() {
            return (i < self.schedules.len() as u64).then_some(i as usize).ok_or(format!("no schedule {i}"));
        }
        let name = spec.as_str().ok_or("schedule must be an index or a name")?.to_lowercase();
        let names: Vec<String> = self.schedules.iter().map(|s| s.name.to_lowercase()).collect();
        names
            .iter()
            .position(|n| *n == name)
            .or_else(|| names.iter().position(|n| n.contains(&name)))
            .ok_or(format!("no schedule named '{name}'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    

    #[test]
    fn tab_ids() {
        assert_eq!(tab_schedule(&tab_id(12)), Some(12));
        assert_eq!(tab_schedule(VIEW_3D), None);
    }

}
