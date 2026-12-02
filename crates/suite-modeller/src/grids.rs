//! Grid lines in the Modeller: the Grid tool, and what follows the grid lines of the modelled
//! project.
//!
//! - **The tool.** Two clicks on the work plane make a grid line; the second is put in line with
//!   the first when nearly so, as a wall's is. The line names itself (a number when it runs
//!   north-south, else a letter: see `bim_core::datum`), is picked, and the tool goes off.
//! - **Where they show.** The grid lines are part of what the modelled project shows, so the
//!   viewport draws them as it draws the grid lines of an opened file: in 3D at the lowest level,
//!   in a floor plan over its cut, in a section where it crosses them.
//! - **Snapping.** A click of any modelling tool snaps to the ends of the grid lines and to where
//!   they cross.
//! - **Picking.** A click picks a grid line; Shift and a click adds one or lets it go, and a
//!   selection box takes those in it (drawn to the left: those it touches). Picked grid lines
//!   show in light blue.
//! - **Moving.** A drag that starts on a picked grid line moves the picked ones with the cursor;
//!   Move, Copy, Rotate and Mirror take them as they take elements. Rotate has a field for the
//!   angle: Enter turns them by it about the centre clicked, else about their own middle.
//! - **All at once.** Ctrl+A, or All grid lines on the ribbon, picks every grid line.
//! - **Length.** A grid line has the length it was drawn with until it is changed: the properties
//!   pane has a Length field, which sets the length of every grid line picked (each keeps its
//!   start and its direction), and a drag that starts on a bubble of a picked grid line moves that
//!   end along its line, every grid line picked following by the same distance (to within 10 mm,
//!   and not past its other end).
//! - **Locking.** A locked (pinned) grid line keeps its place, its length and its name: it is not
//!   moved, turned, mirrored, dragged, lengthened or deleted, and the status line says so when
//!   such a change spared it. The Lock button (ribbon, properties pane) locks the picked grid
//!   lines, or unlocks them when all of them are locked; it is a step to take back. A copy or a new
//!   line is free, or locked as it is made when "Lock new grid lines" is on (off to begin with,
//!   kept while the app runs). Locked grid lines show in amber with a padlock at the bubbles.
//! - **Removing.** Delete (or Delete in the menu of the right button) removes the picked grid
//!   lines that are not locked.
//! - **A series.** A picked grid line has a plus past its end: it opens a field for the
//!   spacings of the lines to add beside it, in millimetres ("5000 3000 3x5400": 5 m on, 3 m
//!   further, then three times 5.4 m). The new lines are parallel copies with the next free
//!   names: to the right of a line that runs up the plan, above one that runs across it. The line
//!   stays picked, so more can be added from it.
//!
//! They are kept in the kernel's model beside the elements, so undo takes a grid line back as it
//! takes back an element, and the project's IFCX file holds them.

use crate::ext::modeller::*;
use crate::placing::PlacingOverlay;
use crate::app::App;
use crate::model::GridLine;
use glam::{DVec2, DVec3};
use iced::Color;
use openaec_ui::Language;

/// The plus of a picked grid line: its size, and how far past the line's end it stands (pixels).
const PLUS: f32 = 24.0;
const PLUS_PAST: f32 = 56.0;
/// How wide the series field's card is.
const CARD: f32 = 240.0;

/// A drag of grid lines is rounded to this (metres).
const DRAG_ROUND: f64 = 0.01;

pub use crate::app::kinds::modeller::grids::GridDrag;

pub use crate::app::kinds::modeller::grids::SeriesMessage;

/// The spacings a series is typed as, in metres: millimetres apart, `NxD` for N times D.
/// `None` when the text is no such list, or empty.
pub fn spacings(typed: &str) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    for word in typed.split_whitespace() {
        let (times, each) = match word.to_ascii_lowercase().split_once('x') {
            Some((n, d)) => (n.parse::<usize>().ok().filter(|n| (1..=200).contains(n))?, d.to_string()),
            None => (1, word.to_string()),
        };
        let each = each.replace(',', ".").parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0)? / 1000.0;
        out.extend(std::iter::repeat_n(each, times));
    }
    (!out.is_empty() && out.len() <= 500).then_some(out)
}

#[easy_ext::ext(GridsExt)]
pub impl App {
    /// A message of the series field.
    fn series_message(&mut self, message: SeriesMessage) {
        match message {
            SeriesMessage::Toggle => self.modeller.grid_series = if self.modeller.grid_series.is_some() { None } else { Some(String::new()) },
            SeriesMessage::Typed(text) => self.modeller.grid_series = Some(text),
            SeriesMessage::Create => {
                let Some(apart) = self.modeller.grid_series.as_deref().and_then(spacings) else { return };
                if self.add_grid_series(&apart) {
                    self.modeller.grid_series = None;
                }
            }
        }
    }

    /// Adds grid lines beside the picked one, each `apart` further than the one before: to the
    /// right of a line that runs up the plan, above one that runs across it. The picked line
    /// stays picked. False when no modelled grid line is picked.
    fn add_grid_series(&mut self, apart: &[f64]) -> bool {
        let Some(index) = self.picked_modelled_grid() else { return false };
        let Some(line) = self.modeller.model.grids().get(index).cloned() else { return false };
        let along = (line.end - line.start).normalize_or_zero();
        // square to the line, towards the right, or upwards for a line that runs across
        let mut side = along.perp();
        if side.x < -1e-9 || (side.x.abs() <= 1e-9 && side.y < 0.0) {
            side = -side;
        }
        let mut offset = 0.0;
        for d in apart {
            offset += d;
            if let Ok(made) = self.modeller.model.add_grid(line.start + side * offset, line.end + side * offset) {
                self.lock_if_asked(made);
            }
        }
        self.show_modelled();
        let shown = self.shown_grid(index);
        self.pick_grid(shown);
        true
    }

    /// The modelled grid lines `indices` go through `map`: moved, turned or mirrored, or (`copy`)
    /// left where they are with a line made there under the next name of its kind. The lines
    /// moved or made are picked, so they can be moved or copied on.
    fn map_grids(&mut self, indices: &[usize], map: &crate::transform::Map, copy: bool) {
        if indices.is_empty() {
            return;
        }
        let mut now = Vec::new();
        let mut refused = false;
        for &index in indices {
            let Some(line) = self.modeller.model.grids().get(index).cloned() else { continue };
            let (start, end) = (map.plan(line.start), map.plan(line.end));
            let made = if copy {
                // a copy is a line of its own: free, or locked at once when new ones are
                let made = self.modeller.model.add_grid(start, end).ok();
                if let Some(made) = made {
                    self.lock_if_asked(made);
                }
                made
            } else {
                match self.modeller.model.set_grid(index, bim_core::GridDef { start, end, ..line }) {
                    Ok(()) => Some(index),
                    // a locked line stays where it is, and stays picked
                    Err(bim_core::Refusal::Locked) => {
                        refused = true;
                        Some(index)
                    }
                    Err(_) => None,
                }
            };
            now.extend(made);
        }
        self.modeller.refusal = refused.then_some(bim_core::Refusal::Locked);
        self.show_modelled();
        self.pick_modelled_grids(&now);
    }

    /// Locks grid line `index` of the modelled project when new grid lines are locked as they are
    /// made.
    fn lock_if_asked(&mut self, index: usize) {
        if self.modeller.lock_new_grids {
            let _ = self.modeller.model.lock_grid(index, true);
        }
    }

    /// Locks (pins) the picked grid lines of the modelled project, or unlocks them when every one
    /// of them is locked. False when none is picked.
    fn toggle_grid_lock(&mut self) -> bool {
        let indices = self.picked_modelled_grids();
        if indices.is_empty() {
            return false;
        }
        let lock = !self.picked_grids_locked();
        for &index in &indices {
            let _ = self.modeller.model.lock_grid(index, lock);
        }
        self.modeller.refusal = None;
        self.show_modelled();
        self.pick_modelled_grids(&indices);
        true
    }

    /// Whether every picked grid line of the modelled project is locked (and one is picked).
    fn picked_grids_locked_impl(&self) -> bool {
        let indices = self.picked_modelled_grids();
        !indices.is_empty() && indices.iter().all(|&i| self.modeller.model.grid_locked(i))
    }

    /// The names of the grid lines picked, for a view drawn on paper.
    fn picked_grid_names_impl(&self) -> Vec<String> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        self.grids_picked().into_iter().filter_map(|g| model.project.grids.get(g)).map(|g| g.name.clone()).collect()
    }

    /// The names of the locked grid lines of the modelled project, for a view drawn on paper.
    fn locked_grid_names_impl(&self) -> Vec<String> {
        self.modeller.model.grids().iter().filter(|g| g.locked).map(|g| g.name.clone()).collect()
    }

    /// Which of the grid lines shown are locked ones of the modelled project, for the viewport.
    fn locked_shown_grids(&self) -> Vec<usize> {
        (0..self.modeller.model.grids().len()).filter(|&i| self.modeller.model.grid_locked(i)).filter_map(|i| self.shown_grid(i)).collect()
    }

    /// Picks every grid line of the modelled project, instead of what is selected. False when it
    /// has none.
    fn select_all_grids(&mut self) -> bool {
        let all: Vec<usize> = (0..self.modeller.model.grids().len()).collect();
        if all.is_empty() {
            return false;
        }
        self.pick_grid(None);
        self.modeller.grid_length = None;
        self.pick_modelled_grids(&all);
        true
    }

    /// The length of the picked grid lines as the field shows it: the length typed, else theirs
    /// when they have one length, else nothing.
    fn grid_length_text_impl(&self) -> String {
        if let Some(typed) = &self.modeller.grid_length {
            return typed.clone();
        }
        let lengths: Vec<f64> = self.picked_modelled_grids().iter().filter_map(|&i| self.modeller.model.grids().get(i)).map(|g| (g.end - g.start).length()).collect();
        match lengths.first() {
            Some(first) if lengths.iter().all(|l| (l - first).abs() < 0.0005) => format!("{first:.3}"),
            _ => String::new(),
        }
    }

    /// Enter in the length field: sets what was typed (metres).
    fn apply_grid_length(&mut self) {
        let Some(typed) = self.modeller.grid_length.take() else { return };
        let Ok(length) = typed.trim().replace(',', ".").parse::<f64>() else { return };
        self.set_picked_grid_length(length);
    }

    /// Gives the picked grid lines of the modelled project the length `length` (metres): each keeps
    /// its start and its direction, its end moves. The locked ones stay as they are; the rest
    /// change in one step to take back.
    fn set_picked_grid_length(&mut self, length: f64) {
        let indices = self.picked_modelled_grids();
        if indices.is_empty() {
            return;
        }
        if !length.is_finite() || length <= 0.0 {
            self.modeller.refusal = Some(bim_core::Refusal::NotPositive);
            return;
        }
        let (mut changed, mut refused) = (false, false);
        for &index in &indices {
            let Some(line) = self.modeller.model.grids().get(index).cloned() else { continue };
            let along = (line.end - line.start).normalize_or_zero();
            match self.modeller.model.set_grid(index, bim_core::GridDef { end: line.start + along * length, ..line }) {
                Ok(()) => changed = true,
                Err(bim_core::Refusal::Locked) => refused = true,
                Err(_) => {}
            }
        }
        self.modeller.refusal = refused.then_some(bim_core::Refusal::Locked);
        if changed {
            self.show_modelled();
            self.pick_modelled_grids(&indices);
        }
    }

    /// Picks the modelled grid lines `indices`, beside what is selected.
    fn pick_modelled_grids(&mut self, indices: &[usize]) {
        let shown: Vec<usize> = indices.iter().filter_map(|&i| self.shown_grid(i)).collect();
        self.set_picked_grids(shown);
    }

    /// The grid lines a selection box takes (indices among the grid lines shown): drawn to the
    /// right those that lie in it whole, drawn to the left those it touches too, as with elements.
    fn grids_in_box_impl(&self, rect: (glam::Vec2, glam::Vec2), width: f32, height: f32) -> Vec<usize> {
        if !self.show_grids {
            return Vec::new();
        }
        let (width, height) = (width.max(1.0), height.max(1.0));
        let view_proj = self.camera.view_proj(width / height);
        let (lo, hi) = (rect.0.min(rect.1), rect.0.max(rect.1));
        let touching = rect.1.x < rect.0.x;
        let inside = |p: glam::Vec2| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
        let on_screen = |q: [f32; 3]| {
            let c = view_proj.project_point3(glam::Vec3::from_array(q));
            (0.0..=1.0).contains(&c.z).then(|| glam::Vec2::new((c.x + 1.0) / 2.0 * width, (1.0 - c.y) / 2.0 * height))
        };
        // whether segment a-b crosses segment c-d
        let crosses = |a: glam::Vec2, b: glam::Vec2, c: glam::Vec2, d: glam::Vec2| {
            let side = |p: glam::Vec2, q: glam::Vec2, r: glam::Vec2| (q - p).perp_dot(r - p);
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        };
        let corners = [lo, glam::Vec2::new(hi.x, lo.y), hi, glam::Vec2::new(lo.x, hi.y)];
        let mut taken = Vec::new();
        for datum in self.datums() {
            let crate::annotations::DatumKind::Grid(g) = datum.kind else { continue };
            let (Some(a), Some(b)) = (on_screen(datum.line.a), on_screen(datum.line.b)) else { continue };
            let whole = inside(a) && inside(b);
            let touched = whole || inside(a) || inside(b) || (0..4).any(|k| crosses(a, b, corners[k], corners[(k + 1) % 4]));
            if (whole || (touching && touched)) && !taken.contains(&g) {
                taken.push(g);
            }
        }
        taken
    }

    /// A drag in the viewport from `from` to `to` (pixels), `done` when the button is let go: when
    /// it began on a picked grid line of the modelled project, the picked grid lines follow the
    /// cursor over the work plane, rounded to 10 mm, and it is one step to take back. False when
    /// it is no such drag (the drag then draws a selection box).
    fn drag_grids(&mut self, from: (f32, f32), to: (f32, f32), width: f32, height: f32, done: bool) -> bool {
        let (width, height) = (width.max(1.0), height.max(1.0));
        let (z, _, _) = self.work_plane();
        if self.modeller.grid_drag.is_none() {
            if !self.drag_selects() {
                return false;
            }
            let Some(under) = self.grid_under(from.0, from.1, width, height, None) else { return false };
            // a grid line not picked is taken as it is grabbed: it alone moves
            if !self.grids_picked().contains(&under) {
                self.pick_grid(Some(under));
            }
            let picked = self.picked_modelled_grids();
            if !self.grids_picked().contains(&under) || picked.is_empty() {
                return false;
            }
            // the locked ones among the picked stay where they are
            let (indices, locked): (Vec<usize>, Vec<usize>) = picked.iter().copied().partition(|&i| !self.modeller.model.grid_locked(i));
            if indices.is_empty() {
                // nothing could move: the drag is theirs, so no selection box starts, and the status line says why
                self.modeller.refusal = Some(bim_core::Refusal::Locked);
                return true;
            }
            self.modeller.refusal = (!locked.is_empty()).then_some(bim_core::Refusal::Locked);
            let Some(origin) = self.plane_point(from.0, from.1, width, height, z) else { return false };
            let held = self.model.as_ref().and_then(|m| m.project.grids.get(under)).and_then(|line| self.modelled_grid_lines().iter().position(|g| g == line)).filter(|h| indices.contains(h)).unwrap_or(indices[0]);
            let end = self.grid_end_at(under, from.0, from.1, width, height);
            self.modeller.grid_drag = Some(GridDrag { held, indices, picked, before: self.modeller.model.grids().to_vec(), origin: origin.truncate(), end });
        }
        let Some(drag) = self.modeller.grid_drag.clone() else { return false };
        if let Some(at) = self.plane_point(to.0, to.1, width, height, z) {
            match drag.end {
                None => {
                    let by = ((at.truncate() - drag.origin) / DRAG_ROUND).round() * DRAG_ROUND;
                    // near the axis or a side of a wall that runs its way (or the edge of a floor), the
                    // line held lands on it
                    let by = by + drag.before.get(drag.held).map_or(DVec2::ZERO, |line| self.onto_parallel(line, by, width, height, z));
                    for &index in &drag.indices {
                        let Some(line) = drag.before.get(index).cloned() else { continue };
                        let _ = self.modeller.model.set_grid(index, bim_core::GridDef { start: line.start + by, end: line.end + by, ..line });
                    }
                }
                Some(end) => {
                    // the bubble of one end: that end of every grid line follows along its own line by the
                    // distance the cursor went along the one held, rounded to 10 mm
                    let way = |line: &bim_core::GridDef| {
                        let along = (line.end - line.start).normalize_or_zero();
                        if end == 1 { along } else { -along }
                    };
                    let outward = drag.before.get(drag.held).map_or(DVec2::ZERO, way);
                    let by = ((at.truncate() - drag.origin).dot(outward) / DRAG_ROUND).round() * DRAG_ROUND;
                    for &index in &drag.indices {
                        let Some(line) = drag.before.get(index).cloned() else { continue };
                        let moved = match end {
                            1 => bim_core::GridDef { end: line.end + way(&line) * by, ..line.clone() },
                            _ => bim_core::GridDef { start: line.start + way(&line) * by, ..line.clone() },
                        };
                        // it may shorten to a hand's width, not to nothing or past its other end
                        if (moved.end - moved.start).dot((line.end - line.start).normalize_or_zero()) < 0.01 {
                            continue;
                        }
                        let _ = self.modeller.model.set_grid(index, moved);
                    }
                }
            }
            self.show_modelled();
            self.pick_modelled_grids(&drag.picked);
        }
        if done {
            self.modeller.grid_drag = None;
            self.modeller.touched = true;
        }
        true
    }

    /// Which end of the shown grid line `shown` (0: start, 1: end) the viewport point (x, y) lies
    /// on by its bubble; `None` when it lies on the line.
    fn grid_end_at(&self, shown: usize, x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
        let view_proj = self.camera.view_proj(width / height);
        let datum = self.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown))?;
        let ends = crate::annotations::bubble_centres(&view_proj, (width, height), &datum.line)?;
        ends.iter().position(|c| c.distance(iced::Point::new(x, y)) <= crate::annotations::RADIUS)
    }

    /// How much further grid line `line`, moved by `by`, goes to lie on the nearest line of an
    /// element that runs its way: the axis or a side of a wall or a curtain wall, the edge of a
    /// floor. Nothing when none is within the snap's reach on the screen.
    fn onto_parallel(&self, line: &bim_core::GridDef, by: DVec2, width: f32, height: f32, z: f64) -> DVec2 {
        let Some(along) = (line.end - line.start).try_normalize() else { return DVec2::ZERO };
        let across = along.perp();
        let at = (line.start + line.end) / 2.0 + by;
        let mut best: Option<(f64, f32)> = None;
        for (a, b, _) in self.outline_lines(bim_core::ElementId(0)) {
            let Some(way) = (b - a).try_normalize() else { continue };
            if way.perp_dot(along).abs() > 1e-6 {
                continue;
            }
            // how far across the grid line's way that line lies from it, and that on the screen
            let off = (a - at).dot(across);
            let (Some(p), Some(q)) = (self.on_screen(at.extend(z), width, height), self.on_screen((at + across * off).extend(z), width, height)) else { continue };
            let pixels = (p.0 - q.0).hypot(p.1 - q.1);
            if pixels <= super::SNAP_PIXELS && best.is_none_or(|(_, least)| pixels < least) {
                best = Some((off, pixels));
            }
        }
        best.map_or(DVec2::ZERO, |(off, _)| across * off)
    }

    /// The middle of what the turn under way takes: of its grid lines, else of its elements'
    /// places. The centre a typed angle turns about when none was clicked.
    fn turn_centre(&self, t: &crate::transform::Transform) -> Option<DVec2> {
        let mut points: Vec<DVec2> = t.grids.iter().filter_map(|&i| self.modeller.model.grids().get(i)).flat_map(|g| [g.start, g.end]).collect();
        if points.is_empty() {
            let grid = self.modeller.model.grid;
            points = t.elements.iter().filter_map(|&id| self.modeller.model.get(id)?.shape_in_project(&grid).placement()).map(|p| p.truncate()).collect();
        }
        (!points.is_empty()).then(|| points.iter().copied().sum::<DVec2>() / points.len() as f64)
    }

    /// Enter in the angle field of Rotate: what the turn takes turns by the angle typed (degrees,
    /// anticlockwise; a comma or a point) about the centre clicked, else about its own middle.
    /// An angle that is no number leaves everything as it is.
    fn turn_by_typed(&mut self) {
        use crate::transform::{Map, TransformKind};
        let Some(t) = self.modeller.transform.clone().filter(|t| t.kind == TransformKind::Rotate) else { return };
        let Ok(degrees) = self.modeller.turn_typed.trim().trim_end_matches('°').replace(',', ".").parse::<f64>() else { return };
        let Some(about) = t.points.first().map(|p| p.truncate()).or_else(|| self.turn_centre(&t)) else { return };
        if !degrees.is_finite() {
            return;
        }
        self.modeller.transform = None;
        self.modeller.turn_typed.clear();
        self.transform_picked(&t, &Map::Turn { about, angle: degrees.to_radians() });
    }

    /// The angle field of Rotate, at the top of the view while a turn is under way.
    fn turn_overlay(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'_, crate::app::Message>> {
        use crate::app::Message;
        use iced::widget::{button, column, container, row, text, text_input};
        use iced::Fill;
        let t = self.modeller.transform.as_ref().filter(|t| t.kind == crate::transform::TransformKind::Rotate)?;
        let typed = &self.modeller.turn_typed;
        let valid = typed.trim().trim_end_matches('°').replace(',', ".").parse::<f64>().is_ok_and(f64::is_finite);
        let field = text_input("90", typed).on_input(Message::TurnTyped).on_submit(Message::TurnApply).size(12).padding([3, 6]).width(90);
        let turn = button(text(l.text("Draaien", "Turn")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(valid, s)).on_press_maybe(valid.then_some(Message::TurnApply));
        let about = if t.points.is_empty() { l.text("om het midden van de selectie", "about the middle of the selection") } else { l.text("om het geklikte draaipunt", "about the centre clicked") };
        let card = container(
            column![
                text(l.text("Hoek in graden (tegen de klok in)", "Angle in degrees (anticlockwise)")).size(12).color(p.text_secondary),
                row![field, turn].spacing(6),
                text(about).size(11).color(p.text_muted),
            ]
            .spacing(6),
        )
        .padding(8)
        .width(CARD)
        .style(move |_| p.panel());
        Some(container(card).padding(iced::Padding { top: 56.0, ..iced::Padding::ZERO }).center_x(Fill).into())
    }

    /// The plus past the end of the picked grid line, and the series field it opens.
    fn grid_series_overlay(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'_, crate::app::Message>> {
        use crate::app::Message;
        use iced::widget::{button, column, container, row, stack, text, text_input};
        use iced::{Center, Fill, Padding};
        let line = self.modelled_grid_lines().into_iter().nth(self.picked_modelled_grid()?)?;
        let (width, height) = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
        let (a, b) = (glam::Vec3::from_array(line.a).as_dvec3(), glam::Vec3::from_array(line.b).as_dvec3());
        let (a, b) = (self.on_screen(a, width, height)?, self.on_screen(b, width, height)?);
        // past the end and its bubble, along the line on screen
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy).max(1.0);
        let (x, y) = (b.0 + dx / length * PLUS_PAST, b.1 + dy / length * PLUS_PAST);
        let at = |w: f32, h: f32| Padding { left: (x - PLUS / 2.0).clamp(0.0, (width - w).max(0.0)), top: (y - PLUS / 2.0).clamp(0.0, (height - h).max(0.0)), ..Padding::ZERO };
        let plus = button(text("+").size(16).color(iced::Color::WHITE).align_x(Center).align_y(Center).width(Fill).height(Fill))
            .width(PLUS)
            .height(PLUS)
            .padding(0)
            .style(move |_, _| iced::widget::button::Style {
                background: Some(p.accent.into()),
                border: iced::Border { radius: (PLUS / 2.0).into(), width: 1.0, color: iced::Color::WHITE },
                ..Default::default()
            })
            .on_press(Message::GridSeries(SeriesMessage::Toggle));
        let mut layers = stack![container(plus).padding(at(PLUS, PLUS))].width(Fill).height(Fill);
        if let Some(typed) = &self.modeller.grid_series {
            let valid = spacings(typed).is_some();
            let field = text_input("5000 3000 3x5400", typed)
                .on_input(|t| Message::GridSeries(SeriesMessage::Typed(t)))
                .on_submit(Message::GridSeries(SeriesMessage::Create))
                .size(12)
                .padding([3, 6]);
            let create = button(text(l.text("Maken", "Create")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(valid, s)).on_press_maybe(valid.then_some(Message::GridSeries(SeriesMessage::Create)));
            let cancel = button(text(l.text("Annuleren", "Cancel")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::GridSeries(SeriesMessage::Toggle));
            let card = container(
                column![
                    text(l.text("Reeks stramienen: afstanden in mm", "Series of grid lines: spacings in mm")).size(12).color(p.text_secondary),
                    field,
                    row![create, cancel].spacing(6),
                ]
                .spacing(6),
            )
            .padding(8)
            .width(CARD)
            .style(move |_| p.panel());
            let mut place = at(CARD, 96.0);
            place.left = (x + PLUS).clamp(0.0, (width - CARD).max(0.0));
            layers = layers.push(container(card).padding(place));
        }
        Some(layers.into())
    }

    /// Switches the Grid tool on or off; a tool that places elements goes off.
    fn toggle_grid_tool(&mut self) {
        let on = !self.modeller.grid_tool;
        self.set_model_tool(None);
        self.modeller.grid_tool = on;
        self.modeller.rebar_tool = None;
        if on {
            self.measure.tool = None;
            self.plane_picking = false;
        }
    }

    /// Esc while the Grid tool is on: drop the point clicked, else switch the tool off.
    fn escape_grid_tool(&mut self) {
        self.modeller.refusal = None;
        if self.modeller.points.is_empty() {
            self.modeller.grid_tool = false;
            self.modeller.cursor = None;
        } else {
            self.modeller.points.clear();
        }
    }

    /// The cursor rests at (x, y) while the Grid tool is on: the preview follows it. False when
    /// the tool is off.
    fn grid_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if !self.modeller.grid_tool {
            return false;
        }
        let (width, height) = (width.max(1.0), height.max(1.0));
        let (z, _, _) = self.work_plane();
        let at = self.plane_point(x, y, width, height, z).map(|p| self.snapped_as(p, x, y, width, height));
        self.modeller.cursor = at.map(|(p, _)| p);
        self.modeller.snap_mark = at.and_then(|(_, kind)| kind);
        true
    }

    /// A click in the viewport while the Grid tool is on: the line's start, then its end.
    fn grid_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let (z, _, _) = self.work_plane();
        let Some(p) = self.plane_point(x, y, width, height, z) else { return };
        let p = self.snapped(p, x, y, width, height);
        self.modeller.refusal = None;
        let Some(first) = self.modeller.points.first().copied() else {
            self.modeller.points.push(p);
            return;
        };
        self.modeller.points.clear();
        match self.add_grid_line(first.truncate(), p.truncate()) {
            Ok(_) => {
                self.modeller.grid_tool = false;
                self.modeller.cursor = None;
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Adds a grid line from `start` to `end` (scene coordinates) to the modelled project, shows
    /// it and picks it; returns its index among the project's grid lines.
    fn add_grid_line(&mut self, start: DVec2, end: DVec2) -> Result<usize, bim_core::Refusal> {
        let index = self.modeller.model.add_grid(start, end)?;
        self.lock_if_asked(index);
        self.show_modelled();
        let shown = self.shown_grid(index);
        self.pick_grid(shown);
        Ok(index)
    }

    /// The grid lines of the modelled project as the viewport draws them: at the lowest level.
    fn modelled_grid_lines(&self) -> Vec<GridLine> {
        let z = self.document.levels().iter().map(|l| l.elevation).fold(f64::INFINITY, f64::min);
        let z = if z.is_finite() { z as f32 } else { 0.0 };
        self.modeller.model.grids().iter().map(|g| GridLine { name: g.name.clone(), a: [g.start.x as f32, g.start.y as f32, z], b: [g.end.x as f32, g.end.y as f32, z] }).collect()
    }

    /// Which of the grid lines shown modelled grid line `index` is: the scene may hold those of
    /// opened files too.
    fn shown_grid(&self, index: usize) -> Option<usize> {
        let line = self.modelled_grid_lines().into_iter().nth(index)?;
        self.model.as_ref()?.project.grids.iter().position(|g| *g == line)
    }

    /// Which modelled grid line the grid line picked in the viewport is; `None` when none is
    /// picked or it is one of an opened file.
    fn picked_modelled_grid_impl(&self) -> Option<usize> {
        let picked = self.model.as_ref()?.project.grids.get(self.picked_grid?)?;
        self.modelled_grid_lines().iter().position(|g| g == picked)
    }

    /// Which modelled grid lines the grid lines picked in the viewport are; those of an opened
    /// file are left out.
    fn picked_modelled_grids_impl(&self) -> Vec<usize> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        let modelled = self.modelled_grid_lines();
        self.grids_picked().into_iter().filter_map(|g| model.project.grids.get(g)).filter_map(|picked| modelled.iter().position(|g| g == picked)).collect()
    }

    /// Removes the picked grid lines of the modelled project. False when none was picked.
    fn delete_picked_grid(&mut self) -> bool {
        let mut indices = self.picked_modelled_grids();
        if indices.is_empty() {
            return false;
        }
        // from the last on, so the others keep their place
        indices.sort_unstable();
        indices.dedup();
        // a locked grid line stays, picked, and the status line says why
        let (kept, removed): (Vec<usize>, Vec<usize>) = indices.iter().copied().partition(|&i| self.modeller.model.grid_locked(i));
        for &index in removed.iter().rev() {
            self.modeller.model.remove_grid(index);
        }
        self.modeller.refusal = (!kept.is_empty()).then_some(bim_core::Refusal::Locked);
        self.modeller.grid_length = None;
        // the places of those that stay, after the others went
        let kept: Vec<usize> = kept.iter().map(|&i| i - removed.iter().filter(|&&r| r < i).count()).collect();
        self.set_picked_grids(Vec::new());
        self.show_modelled();
        if !kept.is_empty() {
            self.pick_modelled_grids(&kept);
        }
        true
    }

    /// The points of the grid lines a click snaps to, on the work plane: their ends and where
    /// they cross.
    fn grid_snap_points(&self) -> Vec<DVec3> {
        let grids = self.modeller.model.grids();
        if grids.is_empty() {
            return Vec::new();
        }
        let (z, _, _) = self.work_plane();
        let mut points: Vec<DVec3> = grids.iter().flat_map(|g| [g.start.extend(z), g.end.extend(z)]).collect();
        for (i, g) in grids.iter().enumerate() {
            points.extend(grids[i + 1..].iter().filter_map(|other| g.crossing(other)).map(|p| p.extend(z)));
        }
        points
    }

    /// What to click next with the Grid tool, for the status line; `None` when the tool is off.
    fn grid_hint(&self, l: Language) -> Option<String> {
        if !self.modeller.grid_tool {
            return None;
        }
        let hint = if self.modeller.points.is_empty() {
            l.text("Klik het beginpunt · Esc: stoppen", "Click the start point · Esc: stop")
        } else {
            l.text("Klik het eindpunt · Esc: opnieuw", "Click the end point · Esc: start again")
        };
        let tool = l.text("Stramien", "Grid");
        Some(match self.modeller.refusal {
            Some(refusal) => format!("{tool}: {} · {hint}", l.translate(refusal.reason())),
            None => format!("{tool}: {hint}"),
        })
    }

    /// The preview of the grid line being drawn: from the point clicked to the cursor's point.
    /// `None` when the tool is off or the cursor is away.
    fn grid_overlay(&self, ink: Color) -> Option<PlacingOverlay> {
        if !self.modeller.grid_tool {
            return None;
        }
        let cursor = self.modeller.cursor?;
        let points: Vec<glam::Vec3> = self.modeller.points.iter().map(|p| p.as_vec3()).collect();
        // the line as a face of two corners: its outline is the line
        let faces = points.first().map(|first| vec![vec![vec![*first, cursor.as_vec3()]]]).unwrap_or_default();
        Some(PlacingOverlay { faces, points, cursor: cursor.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: self.snap_mark(), readout: self.tool_readout() })
    }
}
