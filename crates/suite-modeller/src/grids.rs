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
//! - **Copying.** Move and Copy slide grid lines square to themselves: what a click says along
//!   them is let go. With Copy under way, distances can be typed at once (`5400, 5400, 3600`, or
//!   `3*5400` for a count and a spacing): every grid line picked is copied once per distance, each
//!   that far from the copy before, to the side the cursor is on. It is one step to take back.
//!   A copy gets the next free name; the properties pane has a Name field to change it.
//! - **Dragging.** A drag moves a grid line square to its own direction only, and a drag by a
//!   bubble changes its length along its own direction only.
//! - **Origin.** The Modeller marks the project's zero point (0, 0, 0) in 3D and in every plan; a
//!   click snaps to it as to the ends and crossings of grid lines.
//!
//! They are kept in the kernel's model beside the elements, so undo takes a grid line back as it
//! takes back an element, and the project's IFCX file holds them.

use crate::model::GridLine;
use crate::ext::modeller::*;
use crate::placing::PlacingOverlay;
pub use crate::point_move::GridEdit;
use crate::app::App;
use glam::{DVec2, DVec3};
use iced::Color;
use openaec_ui::Language;

/// The plus of a picked grid line: its size, and how far past the line's end it stands (pixels).
const PLUS: f32 = 24.0;
const PLUS_PAST: f32 = 56.0;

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

/// The distances a row of copies is typed as, in metres: millimetres, separated by commas,
/// semicolons or spaces (`5400, 5400, 3600`), `N*D` or `NxD` for N times D (`3*5400`). A point is
/// the decimal mark. Each distance is from the copy before it. `None` when the text is no such
/// list, or empty.
pub fn distances(typed: &str) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    for word in typed.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|w| !w.is_empty()) {
        let lower = word.to_ascii_lowercase();
        let (times, each) = match lower.split_once(['*', 'x']) {
            Some((n, d)) => (n.parse::<usize>().ok().filter(|n| (1..=200).contains(n))?, d),
            None => (1, lower.as_str()),
        };
        let each = each.parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0)? / 1000.0;
        out.extend(std::iter::repeat_n(each, times));
    }
    (!out.is_empty() && out.len() <= 500).then_some(out)
}

/// The way a copy of the grid line from `start` to `end` goes: a unit vector square to it. Towards
/// the side `toward` (the cursor) lies on; when that is on the line itself, or none is given, to
/// the right of a line that runs up the plan and above one that runs across it.
pub fn side(start: DVec2, end: DVec2, toward: Option<DVec2>) -> DVec2 {
    let perp = (end - start).normalize_or_zero().perp();
    if let Some(c) = toward {
        let off = (c - start).dot(perp);
        if off.abs() > 1e-9 {
            return if off > 0.0 { perp } else { -perp };
        }
    }
    if perp.x < -1e-9 || (perp.x.abs() <= 1e-9 && perp.y < 0.0) { -perp } else { perp }
}

/// What of the shift `by` a move or copy of the grid `lines` keeps: when they all run the same way,
/// only what is square to them (a grid line slides sideways as a whole, never along itself); else
/// the shift as it is.
pub fn across_shift(lines: &[(DVec2, DVec2)], by: DVec2) -> DVec2 {
    let Some(first) = lines.first().and_then(|(a, b)| (*b - *a).try_normalize()) else { return by };
    let alike = lines.iter().all(|(a, b)| (*b - *a).try_normalize().is_some_and(|d| d.perp_dot(first).abs() < 1e-9));
    if !alike {
        return by;
    }
    let across = first.perp();
    across * by.dot(across)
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
        // square to the line, towards the right, or upwards for a line that runs across
        let side = side(line.start, line.end, None);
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

    /// Enter in the name field: the picked grid line takes the name typed (trimmed). A name that
    /// is empty or in use by another grid line is not taken; a locked line keeps its name.
    fn apply_grid_name(&mut self) {
        let Some(typed) = self.modeller.grid_name.take() else { return };
        let Some(index) = self.picked_modelled_grid() else { return };
        let name = typed.trim().to_string();
        let Some(line) = self.modeller.model.grids().get(index).cloned() else { return };
        let in_use = self.modeller.model.grids().iter().enumerate().any(|(i, g)| i != index && g.name == name);
        if name.is_empty() || in_use || name == line.name {
            return;
        }
        match self.modeller.model.set_grid(index, bim_core::GridDef { name, ..line }) {
            Ok(()) => {
                self.modeller.refusal = None;
                self.show_modelled();
                self.pick_modelled_grids(&[index]);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// A copy of the picked grid lines is under way with no element: a row of copies can be typed.
    fn grid_copying(&self) -> bool {
        self.modeller.transform.as_ref().is_some_and(|t| t.kind == crate::transform::TransformKind::Copy && !t.grids.is_empty() && t.elements.is_empty() && t.drawn.is_none())
    }

    /// Enter in a copy of grid lines with distances typed (see [`distances`]): every grid line
    /// picked is copied once per distance, each a distance further than the one before, square to
    /// itself and to the side the cursor is on. All of it is one step to take back; the last
    /// copies are picked. True when something was typed, whether or not it was a list.
    fn copy_grids_typed(&mut self) -> bool {
        let Some(apart) = distances(&self.modeller.length_typed) else { return !self.modeller.length_typed.is_empty() };
        let Some(t) = self.modeller.transform.clone() else { return false };
        let lines: Vec<bim_core::GridDef> = t.grids.iter().filter_map(|&i| self.modeller.model.grids().get(i).cloned()).collect();
        let toward = self.modeller.cursor.map(|c| c.truncate());
        let mut last = Vec::new();
        let mut offset = 0.0;
        for d in &apart {
            offset += d;
            last.clear();
            for line in &lines {
                let way = side(line.start, line.end, toward) * offset;
                if let Ok(made) = self.modeller.model.add_grid(line.start + way, line.end + way) {
                    self.lock_if_asked(made);
                    last.push(made);
                }
            }
        }
        self.modeller.transform = None;
        self.modeller.length_typed.clear();
        self.modeller.refusal = None;
        self.show_modelled();
        self.pick_modelled_grids(&last);
        true
    }


    /// The project's own zero point, drawn in the 3D view and in every floor plan as the zero
    /// point of an opened model is: its three axes at (0, 0, 0), the place grid lines are laid
    /// from and a file is exchanged against. Only in the Modeller.
    fn project_origin_mark(&self, l: Language) -> Option<(glam::Vec3, String, bool)> {
        self.modeller.in_modeller.then(|| (glam::Vec3::ZERO, l.text("Oorsprong", "Origin").to_string(), false))
    }

    /// What the status line adds to the hint of a copy of grid lines: the distances typed, or how
    /// to type them. Nothing when no such copy is under way.
    fn copy_grids_hint(&self, l: Language) -> String {
        if !self.grid_copying() {
            return String::new();
        }
        match self.modeller.length_typed.as_str() {
            "" => l.text(" · of typ afstanden in mm, bijvoorbeeld 5400, 5400 of 3*5400, en druk Enter", " · or type distances in mm, for example 5400, 5400 or 3*5400, and press Enter").to_string(),
            typed if distances(typed).is_some() => format!(" · {typed} mm · Enter"),
            typed => format!(" · {typed} mm · {}", l.text("geen geldige afstanden", "not valid distances")),
        }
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
    fn grid_length_text(&self) -> String {
        if let Some(typed) = &self.modeller.grid_length {
            return typed.clone();
        }
        let lengths: Vec<f64> = self.picked_modelled_grids().iter().filter_map(|&i| self.modeller.model.grids().get(i)).map(|g| (g.end - g.start).length()).collect();
        match lengths.first() {
            Some(first) if lengths.iter().all(|l| (l - first).abs() < 0.0005) => format!("{:.3}", first * 1000.).trim_end_matches('0').trim_end_matches('.').to_owned(),
            _ => String::new(),
        }
    }

    /// Enter in the length field: sets what was typed (millimetres).
    fn apply_grid_length(&mut self) {
        let Some(typed) = self.modeller.grid_length.take() else { return };
        let Ok(length) = typed.trim().replace(',', ".").parse::<f64>() else { return };
        self.set_picked_grid_length(length / 1000.);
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
    fn grids_in_box(&self, rect: (glam::Vec2, glam::Vec2), width: f32, height: f32) -> Vec<usize> {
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

    fn can_edit_grid_ends(&self) -> bool {
        self.modeller.in_modeller && self.selecting() && self.sel.items().is_empty()
            && self.picked_grid.is_some() && !self.picked_modelled_grids().is_empty()
    }

    fn grid_end_handles(&self, size: (f32,f32)) -> Vec<(usize, usize, iced::Point)> {
        let view = self.camera.view_proj(size.0 / size.1.max(1.));
        let picked = self.grids_picked();
        let locked = self.locked_shown_grids();
        let mut handles = Vec::new();
        for datum in self.datums() {
            let crate::annotations::DatumKind::Grid(g) = datum.kind else { continue };
            if !picked.contains(&g) || locked.contains(&g) { continue; }
            for (end, p) in [datum.line.a,datum.line.b].into_iter().enumerate() {
                if let Some(at) = crate::annotations::project(&view, size, glam::Vec3::from_array(p)) {
                    handles.push((g, end, at));
                }
            }
        }
        handles
    }

    /// Endpoint edits change only datums. Keep the scene id, GPU buffers,
    /// spatial index, active selection and visibility of the solids intact.
    fn refresh_grid_ends(&mut self) {
        use std::sync::Arc;
        let Some(k) = self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown) else {
            return self.show_modelled();
        };
        let Some(scene) = self.model.as_ref() else { return self.show_modelled() };
        let entry = &self.models[k];
        let first = self.models[..k].iter().map(|m| m.model.project.grids.len()).sum::<usize>();
        let old = &entry.model.project.grids;
        let range = first..first + old.len();
        let grids = self.modelled_grid_lines();
        // Fall back for a transformed federation or a changed grid layout.
        if entry.placed.moved != DVec3::ZERO || entry.placed.turned != 0.
            || old.len() != grids.len() || scene.project.grids.get(range.clone()) != Some(old.as_slice())
            || old.iter().zip(&grids).any(|(a,b)| a.name != b.name && (a.a != b.a || a.b != b.b))
        {
            return self.show_modelled();
        }
        let single = self.models.len() == 1;
        let source = &mut self.models[k].model;
        Arc::make_mut(source).project.grids = grids;
        if single {
            self.model = Some(source.clone());
        } else if let Some(scene) = &mut self.model {
            Arc::make_mut(scene).project.grids[range].clone_from_slice(&source.project.grids);
        }
        self.modeller.touched = true;
        self.heads_seen = (None, Vec::new());
    }

    fn cancel_grid_ends(&mut self) {
        if let Some(edit) = self.modeller.grid_edit.as_mut() {
            if edit.moving.take().is_some() { return; }
        }
        let Some(GridEdit { before, .. }) = self.modeller.grid_edit.take() else { return };
        self.modeller.grid_drag = None;
        let mut picked = Vec::new();
        let mut changed = false;
        for (index,line) in before {
            let Some(current) = self.modeller.model.grids().get(index) else { continue };
            if current.name != line.name { continue; }
            picked.push(index);
            if *current != line && self.modeller.model.set_grid(index,line).is_ok() { changed = true; }
        }
        if changed {
            self.refresh_grid_ends();
            self.pick_modelled_grids(&picked);
        }
    }

    /// A drag in the viewport from `from` to `to` (pixels), `done` when the button is let go: when
    /// it began on a picked grid line of the modelled project, the picked grid lines follow the
    /// cursor over the work plane, rounded to 10 mm, and it is one step to take back. False when
    /// it is no such drag (the drag then draws a selection box).
    fn drag_grids(&mut self, from: (f32, f32), to: (f32, f32), width: f32, height: f32, done: bool) -> bool {
        let (width, height) = (width.max(1.0), height.max(1.0));
        let (z, _, _) = self.work_plane();
        if self.modeller.grid_edit.as_ref().is_some_and(|e| e.moving.is_some()) {
            self.grid_move_hover(to.0,to.1,width,height);
            if done { self.finish_grid_move(); }
            return true;
        }
        if self.modeller.grid_drag.is_none() {
            if !self.drag_selects() {
                return false;
            }
            let (under, end) = if self.modeller.grid_edit.is_some() {
                let cursor = iced::Point::new(from.0,from.1);
                let handle = self.grid_end_handles((width,height)).into_iter()
                    .filter(|(_,_,p)| p.distance(cursor) <= 9.)
                    .min_by(|a,b| a.2.distance(cursor).total_cmp(&b.2.distance(cursor)));
                if let Some((g,end,_)) = handle {
                    let edit = self.modeller.grid_edit.as_mut().unwrap();
                    if !edit.selected.is_empty() && !edit.selected.contains(&(g,end)) { edit.selected=vec![(g,end)]; }
                    (g, Some(end))
                } else {
                    let locked = self.locked_shown_grids();
                    let bubble = self.grids_picked().into_iter().filter(|g| !locked.contains(g)).find_map(|g|
                        self.grid_end_at(g, from.0, from.1, width, height).map(|end| (g,Some(end))));
                    let Some(hit) = bubble else { return false };
                    hit
                }
            } else {
                let Some(g) = self.grid_under(from.0, from.1, width, height, None) else { return false };
                let end = self.grid_end_at(g, from.0, from.1, width, height);
                // In perspective a datum can be far behind the objects being boxed.
                if !self.camera.ortho && end.is_none() && !self.grids_picked().contains(&g) {
                    return false;
                }
                (g,end)
            };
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
            let indices = indices.into_iter().filter_map(|i| self.shown_grid(i).map(|shown| (i, shown))).collect();
            self.modeller.grid_drag = Some(GridDrag { held, indices, preview: Default::default(), picked, before: self.modeller.model.grids().to_vec(), origin: origin.truncate(), end });
        }
        let Some(mut drag) = self.modeller.grid_drag.take() else { return false };
        drag.preview.clear();
        if let Some(at) = self.plane_point(to.0, to.1, width, height, z) {
            match drag.end {
                None => {
                    // a grid line slides sideways as a whole: only what is square to its own
                    // direction of the cursor's way counts, rounded to 10 mm, so it neither shears
                    // nor drifts along its length
                    let raw = at.truncate() - drag.origin;
                    let across = |line: &bim_core::GridDef| (line.end - line.start).normalize_or_zero().perp();
                    let held = drag.before.get(drag.held).cloned();
                    let held_across = held.as_ref().map_or(DVec2::ZERO, across);
                    let mut held_by = (raw.dot(held_across) / DRAG_ROUND).round() * DRAG_ROUND;
                    // near the axis or a side of a wall that runs its way (or the edge of a floor), the
                    // line held lands on it
                    if let Some(line) = &held {
                        held_by += self.onto_parallel(line, held_across * held_by, width, height, z).dot(held_across);
                    }
                    for &(index, shown) in &drag.indices {
                        let Some(line) = drag.before.get(index).cloned() else { continue };
                        let own = across(&line);
                        // the lines that run as the one held keep its distance, the others their own
                        let by = if own.perp_dot(held_across).abs() < 1e-9 { own * (held_by * own.dot(held_across)) } else { own * ((raw.dot(own) / DRAG_ROUND).round() * DRAG_ROUND) };
                        drag.preview.insert(shown, bim_core::GridDef { start: line.start + by, end: line.end + by, ..line });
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
                    for &(index, shown) in &drag.indices {
                        let Some(line) = drag.before.get(index).cloned() else { continue };
                        let mut moved = line.clone();
                        if let Some(edit) = self.modeller.grid_edit.as_ref().filter(|e| !e.selected.is_empty()) {
                            let delta = outward * by;
                            if edit.selected.contains(&(shown,0)) { moved.start += delta; }
                            if edit.selected.contains(&(shown,1)) { moved.end += delta; }
                        } else if end == 1 { moved.end += way(&line) * by; }
                        else { moved.start += way(&line) * by; }
                        // it may shorten to a hand's width, not to nothing or past its other end
                        if (moved.end - moved.start).dot((line.end - line.start).normalize_or_zero()) < 0.01 {
                            continue;
                        }
                        drag.preview.insert(shown, moved);
                    }
                }
            }
        }
        if !done {
            self.modeller.grid_drag = Some(drag);
            return true;
        }
        let mut changed = false;
        for (index, shown) in drag.indices {
            let Some(line) = drag.preview.remove(&shown) else { continue };
            if line != drag.before[index] && self.modeller.model.set_grid(index, line).is_ok() {
                changed = true;
            }
        }
        if changed {
            self.refresh_grid_ends();
            self.pick_modelled_grids(&drag.picked);
            self.modeller.touched = true;
        }
        true
    }

    /// Which end of the shown grid line `shown` (0: start, 1: end) the viewport point (x, y) lies
    /// on by its bubble; `None` when it lies on the line.
    fn grid_end_at(&self, shown: usize, x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
        let view_proj = self.camera.view_proj(width / height);
        let datum = self.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown))?;
        let ends = crate::annotations::bubbles(&view_proj, (width, height), &datum.line)?;
        ends.iter().position(|(c, radius)| c.distance(iced::Point::new(x, y)) <= radius.max(6.0))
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

    /// The angle field of Rotate, for the right pane, while a turn is under way.
    fn turn_options(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'_, crate::app::Message>> {
        use crate::app::Message;
        use openaec_ui::design::a11y::action::button;
        use iced::widget::{column, container, row, text, text_input};
        let t = self.modeller.transform.as_ref().filter(|t| t.kind == crate::transform::TransformKind::Rotate)?;
        let typed = &self.modeller.turn_typed;
        let valid = typed.trim().trim_end_matches('°').replace(',', ".").parse::<f64>().is_ok_and(f64::is_finite);
        let field = text_input("90", typed).on_input(Message::TurnTyped).on_submit(Message::TurnApply).size(12).padding([3, 6]).width(90);
        let turn = button(text(l.text("Draaien", "Turn")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(valid, s)).on_press_maybe(valid.then_some(Message::TurnApply));
        let about = if t.points.is_empty() { l.text("om het midden van de selectie", "about the middle of the selection") } else { l.text("om het geklikte draaipunt", "about the centre clicked") };
        Some(
            container(
                column![
                    text(l.text("Hoek in graden (tegen de klok in)", "Angle in degrees (anticlockwise)")).size(12).color(p.text_secondary),
                    row![field, turn].spacing(6),
                    text(about).size(11).color(p.text_muted),
                ]
                .spacing(6),
            )
            .padding([2, 8])
            .into(),
        )
    }

    /// The plus past the end of the picked grid line; the series field it opens is in the right pane.
    fn grid_series_overlay(&self, p: crate::theme::Palette, _l: Language) -> Option<iced::Element<'_, crate::app::Message>> {
        use crate::app::Message;
        use openaec_ui::design::a11y::action::button;
        use iced::widget::{container, stack, text};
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
        let layers = stack![container(plus).padding(at(PLUS, PLUS))].width(Fill).height(Fill);
        Some(layers.into())
    }

    /// The series field the plus opens, for the right pane: the spacings, and Create and Cancel.
    fn grid_series_options(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'_, crate::app::Message>> {
        use crate::app::Message;
        use iced::widget::{button, column, container, row, text, text_input};
        self.picked_modelled_grid()?;
        let typed = self.modeller.grid_series.as_ref()?;
        let valid = spacings(typed).is_some();
        let field = text_input("5000 3000 3x5400", typed)
            .id(SERIES_FIELD)
            .on_input(|t| Message::GridSeries(SeriesMessage::Typed(t)))
            .on_submit(Message::GridSeries(SeriesMessage::Create))
            .size(12)
            .padding([3, 6]);
        let spacing = l.text("Afstanden (mm)", "Spacings (mm)");
        let field = openaec_ui::design::a11y::node(field, openaec_ui::design::a11y::Node::new(openaec_ui::design::a11y::Role::TextField, spacing).value(typed.clone()));
        let create = button(text(l.text("Maken", "Create")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(valid, s)).on_press_maybe(valid.then_some(Message::GridSeries(SeriesMessage::Create)));
        let cancel = button(text(l.text("Annuleren", "Cancel")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::GridSeries(SeriesMessage::Toggle));
        Some(
            container(column![text(l.text("Reeks stramienen: afstanden in mm", "Series of grid lines: spacings in mm")).size(12).color(p.text_secondary), field, row![create, cancel].spacing(6)].spacing(6))
                .padding([2, 8])
                .into(),
        )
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
        let (p, snap) = self.snapped_as(p, x, y, width, height);
        // a point given in metres (see `place_model_point`) is taken as given where no snap
        // moved it: the way through the screen and back costs it its last digits
        let p = match self.modeller.exact.take() {
            Some(given) if snap.is_none() && p.distance(given) < 1e-4 => given,
            _ => p,
        };
        self.grid_point(p);
    }

    fn grid_point(&mut self, p: DVec3) -> DVec3 {
        self.modeller.refusal = None;
        let Some(first) = self.modeller.points.first().copied() else {
            self.modeller.points.push(p);
            return p;
        };
        let p = self.drawing_end(Some(p)).unwrap_or(p);
        self.modeller.length_typed.clear();
        self.modeller.points.clear();
        match self.add_grid_line(first.truncate(), p.truncate()) {
            Ok(_) => {
                self.modeller.grid_tool = false;
                self.modeller.cursor = None;
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        p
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
        self.modeller.model.grids().iter().map(|g| GridLine { name: g.name.clone(), a: [g.start.x as f32, g.start.y as f32, z + g.z_offsets[0] as f32], b: [g.end.x as f32, g.end.y as f32, z + g.z_offsets[1] as f32] }).collect()
    }

    /// Which of the grid lines shown modelled grid line `index` is: the scene may hold those of
    /// opened files too.
    fn shown_grid(&self, index: usize) -> Option<usize> {
        let line = self.modelled_grid_lines().into_iter().nth(index)?;
        self.model.as_ref()?.project.grids.iter().position(|g| *g == line)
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
        let cursor = self.drawing_end(self.modeller.cursor)?;
        let points: Vec<glam::Vec3> = self.modeller.points.iter().map(|p| p.as_vec3()).collect();
        // the line as a face of two corners: its outline is the line
        // a length typed gives the line's end, not the cursor
        let end = self.typed_end().unwrap_or(cursor);
        let faces = points.first().map(|first| vec![vec![vec![*first, end.as_vec3()]]]).unwrap_or_default();
        Some(PlacingOverlay { faces, points, cursor: cursor.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: self.snap_mark(), readout: self.tool_readout() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_distances_are_separated_by_commas_semicolons_or_spaces_and_may_repeat() {
        assert_eq!(distances("5400"), Some(vec![5.4]));
        assert_eq!(distances("5400, 5400, 3600"), Some(vec![5.4, 5.4, 3.6]));
        assert_eq!(distances("5400,5400;3600 1200"), Some(vec![5.4, 5.4, 3.6, 1.2]));
        // a count and a spacing: 3 times 5400
        assert_eq!(distances("3*5400, 3600"), Some(vec![5.4, 5.4, 5.4, 3.6]));
        assert_eq!(distances("2x2500"), Some(vec![2.5, 2.5]));
        // a point is the decimal mark; a trailing separator is harmless
        assert_eq!(distances("1500.5,"), Some(vec![1.5005]));
        // nothing, zero, negative, or text is no list
        for bad in ["", " , ", "0", "-300", "abc", "5400, x", "0*100", "1000*100"] {
            assert_eq!(distances(bad), None, "{bad:?}");
        }
    }

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn the_side_a_copy_goes_to_is_square_to_the_grid_line_and_follows_the_cursor() {
        // by default: to the right of a line that runs up, above one that runs across
        assert_eq!(side(v(0.0, 0.0), v(0.0, 8.0), None), v(1.0, 0.0));
        assert_eq!(side(v(0.0, 8.0), v(0.0, 0.0), None), v(1.0, 0.0));
        assert_eq!(side(v(0.0, 0.0), v(8.0, 0.0), None), v(0.0, 1.0));
        assert_eq!(side(v(8.0, 0.0), v(0.0, 0.0), None), v(0.0, 1.0));
        // towards the cursor when it is to one side
        assert_eq!(side(v(0.0, 0.0), v(0.0, 8.0), Some(v(-3.0, 4.0))), v(-1.0, 0.0));
        assert_eq!(side(v(0.0, 0.0), v(8.0, 0.0), Some(v(4.0, -2.0))), v(0.0, -1.0));
        // on the line itself it is the default
        assert_eq!(side(v(0.0, 0.0), v(0.0, 8.0), Some(v(0.0, 4.0))), v(1.0, 0.0));
        // a diagonal one stays a unit vector, square to it
        let d = side(v(0.0, 0.0), v(4.0, 4.0), None);
        assert!((d.length() - 1.0).abs() < 1e-12 && d.dot(v(1.0, 1.0)).abs() < 1e-12);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn viewport_click_confirms_grid_move_in_empty_space() {
        let mut app = three_grid_lines();
        app.set_picked_grids(vec![0]);
        let _ = app.update(Message::EditProfile);
        let click = |app: &mut crate::app::App, (x, y): (f32, f32)| {
            let args = serde_json::json!({ "x": x, "y": y, "select": true });
            let (call, reply) = crate::remote::RemoteCall::new("pick", args);
            let _ = app.remote(call);
            reply.try_recv().unwrap().unwrap()
        };
        let end = app.handles_shown().unwrap()[1].unwrap();
        assert_eq!(click(&mut app, end)["selected_grid_ends"], 1);
        for c in "gz1000".chars() { let _ = app.update(Message::EditKey(c)); }
        assert!(app.modeller.grid_edit.as_ref().unwrap().moving.is_some());
        assert_eq!(click(&mut app, (1., 1.))["moving"], false);
        assert_eq!(app.modeller.model.grids()[0].z_offsets, [0., 1.]);
    }

    #[test]
    fn tab_box_moves_only_the_enclosed_ends_and_preserves_height() {
        use super::super::keys::ModelKey;
        use crate::viewport::Navigate;
        let mut app = three_grid_lines();
        app.set_picked_grids(vec![0,1,2]);
        let before = app.modeller.model.grids().to_vec();
        let original = app.model.clone().unwrap();
        let units = app.explode_index.clone().unwrap();
        let _ = app.update(Message::EditProfile);
        let hs = app.handles_shown().unwrap();
        let (a,b) = (hs[1].unwrap(),hs[5].unwrap());
        let (width,height) = app.viewport_size;
        let _ = app.update(Message::Navigate(Navigate::Box {
            x0:a.0.max(b.0)+14., y0:a.1-14., x1:a.0.min(b.0)-14., y1:b.1+14., width,height,done:true,add:false
        }));
        assert_eq!(app.modeller.grid_edit.as_ref().unwrap().selected.len(),2);
        for (command,value) in [(ModelKey::Grab,"x1000"),(ModelKey::Move,"y-500,0"),(ModelKey::Grab,"z2000")] {
            let _ = app.update(Message::ModelKey(command,openaec_ui::Language::English));
            for c in value.chars() { let _ = app.update(Message::EditKey(c)); }
            assert!(app.modeller.grid_edit.as_ref().unwrap().moving.is_some());
            let _ = app.update(Message::MeasureFinish);
        }
        let now = app.modeller.model.grids().to_vec();
        assert_eq!(original.id, app.model.as_ref().unwrap().id);
        assert!(std::sync::Arc::ptr_eq(&units, app.explode_index.as_ref().unwrap()));
        assert_ne!(original.project.grids,app.model.as_ref().unwrap().project.grids);
        assert_eq!(now[1],before[1]);
        for i in [0,2] {
            assert_eq!(now[i].start,before[i].start);
            assert_eq!(now[i].end,before[i].end + DVec2::new(1.,-0.5));
            assert_eq!(now[i].z_offsets,[0.,2.]);
        }
        for c in "gx2000".chars() {let _ = app.update(Message::EditKey(c));}
        let _ = app.update(Message::Escape);
        assert!(app.modeller.grid_edit.is_some());
        let _ = app.update(Message::EditProfile);
        assert_eq!(app.modeller.model.grids(),now);
        let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "grid.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name:"grid.ifcx".into(), data:std::sync::Arc::new(bytes) };
        let mut back = crate::app::App::default();
        back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source,&crate::loaders::Progress::default()).unwrap()));
        assert_eq!(back.modeller.model.grids(),now);
    }

    #[test]
    fn tab_edits_the_selected_grid_ends_and_escape_restores_them() {
        let mut app = three_grid_lines();
        app.modeller.touched = true;
        app.keep_model_history();
        app.set_picked_grids(vec![0, 1]);
        let before = app.modeller.model.grids().to_vec();
        assert!(app.wants_tab());
        let _ = app.update(Message::EditMode);
        let handles = app.handles_shown().unwrap();
        assert_eq!(handles.len(),4);
        let p = handles[1].unwrap();
        let (width, height) = app.viewport_size;
        let move_end = |done| Message::Navigate(crate::viewport::Navigate::Box {
            x0: p.0, y0: p.1, x1: p.0 + 5., y1: p.1 - 20., width, height, done, add: false,
        });
        let _ = app.update(move_end(false));
        assert_eq!(app.modeller.model.grids(), before.as_slice());
        assert!(app.handles_shown().unwrap()[1].unwrap().1 < p.1);
        let _ = app.update(move_end(true));
        let now = app.modeller.model.grids();
        assert_eq!(now[0].start,before[0].start);
        assert!(now[0].end.y > before[0].end.y);
        assert_eq!(now[0].end.x,before[0].end.x);
        assert_eq!(now[2],before[2]);
        let _ = app.update(Message::Escape);
        assert_eq!(app.modeller.model.grids(),before.as_slice());
        assert!(app.modeller.grid_edit.is_none());
        let _ = app.update(Message::EditMode);
        drag(&mut app,p,(p.0,p.1-20.));
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.grid_edit.is_none());
        assert_ne!(app.modeller.model.grids(),before.as_slice());
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids(), before.as_slice());
    }

    #[test]
    fn a_shift_of_parallel_grid_lines_keeps_only_what_is_square_to_them() {
        let up = [(v(0.0, 0.0), v(0.0, 8.0)), (v(5.0, 1.0), v(5.0, 9.0))];
        // 3 m sideways and 2 m along: only the 3 m stays
        assert_eq!(across_shift(&up, v(3.0, 2.0)), v(3.0, 0.0));
        assert_eq!(across_shift(&up, v(-3.0, 2.0)), v(-3.0, 0.0));
        let across = [(v(0.0, 0.0), v(8.0, 0.0))];
        assert_eq!(across_shift(&across, v(3.0, 2.0)), v(0.0, 2.0));
        // lines that do not run alike are shifted as they are
        let mixed = [(v(0.0, 0.0), v(0.0, 8.0)), (v(0.0, 0.0), v(8.0, 0.0))];
        assert_eq!(across_shift(&mixed, v(3.0, 2.0)), v(3.0, 2.0));
        assert_eq!(across_shift(&[], v(3.0, 2.0)), v(3.0, 2.0));
    }
}

/// The field of the spacings of a series of grid lines: the plus puts the cursor in it, to type at once.
pub const SERIES_FIELD: &str = "grid-series-spacings";
