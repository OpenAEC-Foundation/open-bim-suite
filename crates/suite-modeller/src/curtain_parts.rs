//! The parts of the selected curtain wall, picked one by one as the reference modeller picks them.
//!
//! - **A grid line.** A click on a mullion or a transom of the curtain wall that is selected picks
//!   the line of its grid there, over the whole wall. A drag of it, or G or MV, moves it between
//!   its neighbours; a level line that comes near a level of the project goes to it. The two
//!   distances to its neighbours show and can be typed. Delete takes the line away.
//! - **A member.** A click on the picked line picks the one mullion or transom under the cursor,
//!   with a pin: it is held by its wall. A click on the pin lets it go: it becomes a linear element
//!   of its own, in the same place, to be moved and to be given another section. Such an element
//!   shows the pin struck through; a click on that puts it back into its wall. Another click on a
//!   pinned member picks its line again.
//! - Esc, or a click beside, goes back to the whole wall.
//!
//! Each is one step to take back.

use crate::app::{App, Message};
use crate::curtain::{has_grid, own_grid};
use crate::edit::project;
use crate::ext::modeller::*;
use bim_core::{Element, ElementId, LinearDef, OwnGrid, Shape, SystemDef};
use glam::{DVec2, DVec3, Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path};
use iced::{mouse, Color, Point, Rectangle, Size, Vector};
use openaec_ui::Language;

pub use crate::app::kinds::modeller::curtain::{CurtainPart, LineMove, PartEvent, PickedPart};

/// A line moved is rounded to this (metres).
const ROUND: f64 = 0.01;
/// A level line this near a level of the project goes to it (metres).
const LEVEL_SNAP: f64 = 0.1;
/// A member let go goes back into the place of its wall it is nearest to, within this (metres).
const PLACE: f64 = 1.0;
/// A member this close to the place it left stands in it still (metres).
const IN_PLACE: f64 = 1e-3;
/// A click this near a line takes it (logical pixels), and at most [`FAR`] metres.
const NEAR_PIXELS: f32 = 7.0;
const FAR: f64 = 0.3;
/// How far beside a member its pin stands, and how near a click takes it (logical pixels).
const PIN_BESIDE: f32 = 24.0;
const PIN_NEAR: f32 = 13.0;
/// A pressed line stays until the cursor has gone this far (logical pixels).
const DRAG_PIXELS: f32 = 4.0;

/// Where a ray from `a` along `ray` comes on the face of `s`: along its line and up from its base,
/// also beside the face. Seen from above it says no height: where it passes the wall's line.
pub(crate) fn on_face_of(s: &SystemDef, a: DVec3, ray: DVec3) -> Option<(f64, Option<f64>)> {
    let dir = (s.end - s.start).try_normalize()?;
    let facing = ray.dot(DVec3::new(-dir.y, dir.x, 0.0));
    let origin = s.start.extend(s.base);
    if facing.abs() > 0.05 {
        let p = a + ray * ((origin - a).dot(DVec3::new(-dir.y, dir.x, 0.0)) / facing) - origin;
        Some((p.truncate().dot(dir), Some(p.z)))
    } else {
        (ray.z.abs() > 0.5).then(|| ((a + ray * ((s.base - a.z) / ray.z)).truncate() - s.start).dot(dir)).map(|u| (u, None))
    }
}

/// The member of `s` on line `column` (`row` none), or on line `row` in bay `column`, also one
/// that was let go.
fn member_line(s: &SystemDef, column: usize, row: Option<usize>) -> Option<LinearDef> {
    let mut held = s.clone();
    let mut own = own_grid(s);
    own.released.retain(|slot| *slot != (column, row));
    held.grid = Some(own);
    bim_core::system::grid_linear(&held, column, row)
}

/// How far the axes of two members lie apart, whichever way round they run.
fn apart(a: &LinearDef, b: &LinearDef) -> f64 {
    let ends = |p: DVec3, q: DVec3| a.start.distance(p).max(a.end.distance(q));
    ends(b.start, b.end).min(ends(b.end, b.start))
}

#[easy_ext::ext(CurtainPartsExt)]
pub impl App {
    /// The curtain wall `id` and its definition in scene coordinates.
    fn curtain_of(&self, id: ElementId) -> Option<(&Element, SystemDef)> {
        let e = self.modeller.model.get(id)?;
        match e.shape_in_project(&self.modeller.model.grid) {
            Shape::System(s) if e.tilt.is_none() && has_grid(&s) => Some((e, s)),
            _ => None,
        }
    }

    /// The part picked, while its curtain wall is what is selected and still has it.
    fn picked_curtain_part(&self) -> Option<PickedPart> {
        let picked = self.modeller.curtain_part?;
        if self.gripped() != Some(picked.element) {
            return None;
        }
        let (_, s) = self.curtain_of(picked.element)?;
        let there = match picked.part {
            CurtainPart::Line { upright, index } => {
                let own = own_grid(&s);
                index < if upright { own.along.len() } else { own.up.len() }
            }
            CurtainPart::Member { column, row } => bim_core::system::grid_linear(&s, column, row).is_some(),
        };
        there.then_some(picked)
    }

    /// The line picked: its wall, its grid, whether it stands upright, which it is, and where it
    /// is now, on the move too.
    fn picked_curtain_line(&self) -> Option<(PickedPart, SystemDef, OwnGrid, bool, usize, f64)> {
        let picked = self.picked_curtain_part()?;
        let CurtainPart::Line { upright, index } = picked.part else { return None };
        let (_, s) = self.curtain_of(picked.element)?;
        let own = own_grid(&s);
        let at = picked.moving.map_or(if upright { own.along[index] } else { own.up[index] }, |m| m.at);
        Some((picked, s, own, upright, index, at))
    }

    /// Where the cursor at (x, y) is on the face of `s` (see [`on_face_of`]).
    fn on_curtain(&self, s: &SystemDef, x: f32, y: f32, width: f32, height: f32) -> Option<(f64, Option<f64>)> {
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let at = |z: f32| inv.project_point3(Vec3::new(2.0 * x / width - 1.0, 1.0 - 2.0 * y / height, z)).as_dvec3();
        let (a, b) = (at(0.0), at(1.0));
        on_face_of(s, a, (b - a).try_normalize()?)
    }

    /// A click on what shows element `on` (none: beside every body) with `had` selected before it:
    /// on a member of that same curtain wall it picks the grid line there, and on the line picked
    /// the one member. False leaves the click to the selection.
    fn curtain_part_click(&mut self, had: Option<ElementId>, on: Option<u64>, x: f32, y: f32, width: f32, height: f32) -> bool {
        let before = self.modeller.curtain_part.take();
        let Some(id) = had.filter(|id| on.is_none() || on == self.shown_modelled(*id)) else { return false };
        // (another curtain wall in front of it is what is clicked)
        if !self.curtain_under(x, y, width, height).is_some_and(|(under, ..)| under == id) {
            return false;
        }
        let Some((_, s)) = self.curtain_of(id) else { return false };
        let Some((u, v)) = self.on_curtain(&s, x, y, width, height) else { return false };
        let (length, own) = (s.start.distance(s.end), own_grid(&s));
        let (us, vs) = own.stops(length, s.height);
        let nearest = |stops: &[f64], at: f64| stops.iter().enumerate().map(|(i, q)| (i, (at - q).abs())).min_by(|a, b| a.1.total_cmp(&b.1));
        // a few pixels beside a member is on it, how far that is on the wall
        let foot = |u: f64| self.on_screen((s.start + (s.end - s.start) * (u / length)).extend(s.base), width, height);
        let pixel = match (foot(0.0), foot(length)) {
            (Some(a), Some(b)) => length / f64::from((a.0 - b.0).hypot(a.1 - b.1)).max(1.0),
            _ => 0.0,
        };
        let reach = (s.member.x / 2.0 + 0.02).max(f64::from(NEAR_PIXELS) * pixel).min(FAR.max(s.member.x / 2.0));
        let Some((i, du)) = nearest(&us, u) else { return false };
        let level = v.and_then(|v| nearest(&vs, v)).filter(|(_, dv)| *dv < du);
        let (upright, k, distance) = level.map_or((true, i, du), |(j, dv)| (false, j, dv));
        if distance > reach {
            return false;
        }
        let member = if upright {
            Some((k, None))
        } else {
            us.windows(2).position(|w| w[0] <= u && u <= w[1]).map(|bay| (bay, Some(k)))
        };
        let member = member.filter(|(c, r)| bim_core::system::grid_linear(&s, *c, *r).is_some()).map(|(column, row)| CurtainPart::Member { column, row });
        // (an edge of the wall is no line of its grid)
        let inside = k > 0 && k + 1 < if upright { us.len() } else { vs.len() };
        let line = inside.then_some(CurtainPart::Line { upright, index: k.wrapping_sub(1) });
        let was = before.filter(|b| b.element == id).map(|b| b.part);
        let Some(part) = (if line.is_some() && was == line { member.or(line) } else { line.or(member) }) else { return false };
        self.modeller.refusal = None;
        self.modeller.curtain_part = Some(PickedPart { element: id, part, moving: None });
        true
    }

    /// G, or MV (`asked`: its base point is clicked first), with a part of a curtain wall picked:
    /// its line follows the cursor. A member held by its wall stays. False when none is picked.
    fn grab_curtain_line(&mut self, asked: bool) -> bool {
        let Some(mut picked) = self.picked_curtain_part() else { return false };
        if let Some((.., at)) = self.picked_curtain_line() {
            self.modeller.refusal = None;
            picked.moving = Some(LineMove { from: None, at, by_key: true, asked, pressed: [0.0; 4] });
            self.modeller.curtain_part = Some(picked);
        }
        true
    }

    /// Whether a line of a curtain wall follows the cursor, after G or MV.
    fn curtain_line_follows(&self) -> bool {
        self.picked_curtain_part().and_then(|p| p.moving).is_some_and(|m| m.by_key)
    }

    /// The line on the move goes to under the cursor at (x, y): between its neighbours, a level
    /// one onto a level of the project that is near.
    fn curtain_line_to(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let Some((mut picked, s, own, upright, index, _)) = self.picked_curtain_line() else { return };
        let Some((mut moving, (u, v))) = picked.moving.zip(self.on_curtain(&s, x, y, width.max(1.0), height.max(1.0))) else { return };
        let Some(cursor) = (if upright { Some(u) } else { v }) else { return };
        let lines = if upright { &own.along } else { &own.up };
        let from = match moving.from {
            Some(from) if !moving.asked => from,
            _ => {
                moving.from = Some(cursor);
                picked.moving = Some(moving);
                self.modeller.curtain_part = Some(picked);
                return;
            }
        };
        let to = lines[index] + cursor - from;
        let level = self.document.levels().iter().map(|l| l.elevation - s.base).filter(|z| !upright && (z - to).abs() <= LEVEL_SNAP).min_by(|a, b| (a - to).abs().total_cmp(&(b - to).abs()));
        let extent = if upright { s.start.distance(s.end) } else { s.height };
        let (us, vs) = own.stops(s.start.distance(s.end), s.height);
        let stops = if upright { us } else { vs };
        let least = s.member.x + bim_core::LINEAR_TOLERANCE * 2.0;
        let (low, high) = (stops[index] + least, stops.get(index + 2).copied().unwrap_or(extent) - least);
        if low <= high {
            moving.at = level.unwrap_or((to / ROUND).round() * ROUND).clamp(low, high);
        }
        picked.moving = Some(moving);
        self.modeller.curtain_part = Some(picked);
    }

    /// A click while a line follows the cursor: the base point of MV, else the line is put down
    /// where it is. False when none does.
    fn curtain_line_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if !self.curtain_line_follows() {
            return false;
        }
        self.curtain_line_to(x, y, width, height);
        match self.modeller.curtain_part.as_mut().and_then(|p| p.moving.as_mut()) {
            Some(m) if m.asked => m.asked = false,
            _ => self.put_curtain_line(),
        }
        true
    }

    /// The line on the move is put down where it is, and stays picked.
    fn put_curtain_line(&mut self) {
        let Some((mut picked, .., at)) = self.picked_curtain_line() else {
            self.modeller.curtain_part = None;
            return;
        };
        picked.moving = None;
        self.modeller.curtain_part = Some(picked);
        self.set_curtain_line(at);
    }

    /// Puts the picked line at `at` on the face, with the member let go that still stands in it.
    /// It stays picked; what the kernel refuses is told and changes nothing.
    fn set_curtain_line(&mut self, at: f64) {
        let Some((picked, mut s, mut own, upright, index, _)) = self.picked_curtain_line() else { return };
        let line = if upright { &mut own.along[index] } else { &mut own.up[index] };
        let by = at - *line;
        if by.abs() < 1e-9 {
            return;
        }
        *line = at;
        let step = if upright { ((s.end - s.start).normalize_or_zero() * by).extend(0.0) } else { DVec3::Z * by };
        // the members let go that stand in this line go along with it
        let slots: Vec<_> = own.released.iter().copied().filter(|(column, row)| if upright { row.is_none() && *column == index + 1 } else { *row == Some(index + 1) }).collect();
        let grid = self.modeller.model.grid;
        let mut next = self.modeller.model.clone();
        let mut changed = vec![picked.element];
        let mut moved = Vec::new();
        for (column, row) in slots {
            let Some(place) = member_line(&s, column, row) else { continue };
            for e in self.modeller.model.iter() {
                let Shape::Linear(mut l) = e.shape_in_project(&grid) else { continue };
                if apart(&l, &place) <= IN_PLACE {
                    (l.start, l.end) = (l.start + step, l.end + step);
                    let mut element = e.reshaped(&grid, Shape::Linear(l));
                    element.id = e.id;
                    changed.push(e.id);
                    moved.push(element);
                }
            }
        }
        s.grid = Some(own);
        let Some(mut wall) = self.modeller.model.get(picked.element).map(|e| e.reshaped(&grid, Shape::System(s))) else { return };
        wall.id = picked.element;
        match std::iter::once(wall).chain(moved).try_for_each(|e| next.replace(e)) {
            Ok(()) => self.take_curtain_change(next, &changed, picked.element, Some(picked.part)),
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// `next` is the model from now on: the `changed` elements show, `id` is selected, with
    /// `part` of it picked.
    fn take_curtain_change(&mut self, next: bim_core::Model, changed: &[ElementId], id: ElementId, part: Option<CurtainPart>) {
        self.modeller.refusal = None;
        self.modeller.model = next;
        self.joins_follow(changed);
        self.show_modelled();
        self.select_modelled(id);
        self.modeller.curtain_part = part.map(|part| PickedPart { element: id, part, moving: None });
    }

    /// Lets the member on (`column`, `row`) of curtain wall `id` go: a linear element of its own
    /// in the same place, which is selected.
    fn release_member(&mut self, id: ElementId, column: usize, row: Option<usize>) {
        let Some((e, mut s)) = self.curtain_of(id).map(|(e, s)| (e.clone(), s)) else { return };
        let Some(line) = bim_core::system::grid_linear(&s, column, row) else { return };
        let mut own = own_grid(&s);
        own.released.push((column, row));
        s.grid = Some(own);
        let grid = self.modeller.model.grid;
        let name = if row.is_some() { "Transom" } else { "Mullion" };
        let member = Element::in_project(&grid, name, e.level.clone(), Shape::Linear(line));
        // Commit the host and the editable line as one change, or neither.
        let mut next = self.modeller.model.clone();
        let mut wall = e.reshaped(&grid, Shape::System(s));
        wall.id = id;
        match next.replace(wall).and_then(|_| next.add(member)) {
            Ok(member) => self.take_curtain_change(next, &[id, member], member, None),
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The place in a curtain wall that linear element `id` was let go from: the nearest free one
    /// it still runs along, and which wall has it.
    fn place_left(&self, id: ElementId) -> Option<(ElementId, usize, Option<usize>)> {
        let grid = self.modeller.model.grid;
        let Shape::Linear(line) = self.modeller.model.get(id)?.shape_in_project(&grid) else { return None };
        let mut best: Option<(f64, (ElementId, usize, Option<usize>))> = None;
        for wall in self.modeller.model.iter() {
            // (most have none let go: told before anything is worked out)
            if !matches!(&wall.shape, Shape::System(s) if s.grid.as_ref().is_some_and(|g| !g.released.is_empty())) {
                continue;
            }
            let Some((_, s)) = self.curtain_of(wall.id) else { continue };
            for &(column, row) in s.grid.iter().flat_map(|g| &g.released) {
                let Some(place) = member_line(&s, column, row) else { continue };
                let off = apart(&line, &place);
                if off <= PLACE && best.as_ref().is_none_or(|(least, _)| off < *least) {
                    best = Some((off, (wall.id, column, row)));
                }
            }
        }
        best.map(|(_, place)| place)
    }

    /// Puts linear element `id` back into the curtain wall it was let go from: the wall makes that
    /// member again, and it is what is picked.
    fn hold_member(&mut self, id: ElementId) {
        let Some((wall, column, row)) = self.place_left(id) else { return };
        let Some((e, mut s)) = self.curtain_of(wall).map(|(e, s)| (e.clone(), s)) else { return };
        if let Some(own) = s.grid.as_mut() {
            own.released.retain(|slot| *slot != (column, row));
        }
        let grid = self.modeller.model.grid;
        let mut next = self.modeller.model.clone();
        next.remove_all(&[id]);
        let mut held = e.reshaped(&grid, Shape::System(s));
        held.id = wall;
        match next.replace(held) {
            Ok(()) => self.take_curtain_change(next, &[wall], wall, Some(CurtainPart::Member { column, row })),
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Something the overlay of a picked part reports.
    fn curtain_part_event(&mut self, event: PartEvent) {
        match event {
            PartEvent::Press { x, y, width, height } => {
                let Some((mut picked, .., at)) = self.picked_curtain_line() else { return };
                self.modeller.refusal = None;
                picked.moving = Some(LineMove { from: None, at, by_key: false, asked: false, pressed: [x, y, width, height] });
                self.modeller.curtain_part = Some(picked);
                self.curtain_line_to(x, y, width, height);
            }
            PartEvent::Drag { x, y, width, height } => self.curtain_line_to(x, y, width, height),
            PartEvent::Release => {
                let Some((picked, _, own, upright, index, at)) = self.picked_curtain_line() else { return };
                let Some(moving) = picked.moving.filter(|m| !m.by_key) else { return };
                if at == if upright { own.along[index] } else { own.up[index] } {
                    // no drag but a click: the one member there
                    let [x, y, width, height] = moving.pressed;
                    self.curtain_part_click(Some(picked.element), None, x, y, width, height);
                    return;
                }
                self.put_curtain_line();
            }
            PartEvent::Pin => match self.picked_curtain_part() {
                Some(PickedPart { element, part: CurtainPart::Member { column, row }, .. }) => self.release_member(element, column, row),
                _ => {
                    if let Some(id) = self.gripped() {
                        self.hold_member(id);
                    }
                }
            },
        }
    }

    /// Esc with a part of a curtain wall picked: its move is dropped, else the whole wall is what
    /// is selected again. False when none is picked.
    fn curtain_part_escape(&mut self) -> bool {
        let Some(mut picked) = self.picked_curtain_part() else {
            self.modeller.curtain_part = None;
            return false;
        };
        self.modeller.refusal = None;
        self.modeller.curtain_part = picked.moving.take().map(|_| picked);
        true
    }

    /// Delete with a part of a curtain wall picked: its line goes; a member held by its wall
    /// stays. False when none is picked.
    fn delete_curtain_part(&mut self) -> bool {
        let Some(picked) = self.picked_curtain_part() else { return false };
        if let CurtainPart::Line { upright, index } = picked.part {
            self.modeller.curtain_part = None;
            self.remove_grid_line(upright, index);
        }
        true
    }

    /// What can be done with the part picked, or on a curtain wall or a member of one that is
    /// selected, for the status line.
    fn curtain_part_hint(&self, l: Language) -> Option<&'static str> {
        Some(match self.picked_curtain_part() {
            Some(PickedPart { part: CurtainPart::Line { .. }, moving, .. }) => match moving.filter(|m| m.by_key) {
                Some(m) if m.asked => l.text("Klik het basispunt · Esc: annuleren", "Click the base point · Esc: cancel"),
                Some(_) => l.text("Klik: rasterlijn neerzetten · Esc: annuleren", "Click: put the grid line down · Esc: cancel"),
                None => l.text(
                    "Rasterlijn: sleep hem, of G / MV · klik nogmaals: alleen dit profiel · Del: weghalen · Esc: hele wand",
                    "Grid line: drag it, or G / MV · click again: this member alone · Del: take away · Esc: whole wall",
                ),
            },
            Some(_) => l.text("Profiel zit vast aan de vliesgevel: klik de punaise om het los te maken · Esc: hele wand", "The member is held by its curtain wall: click the pin to let it go · Esc: whole wall"),
            None => {
                let id = self.gripped()?;
                if self.curtain_of(id).is_some() {
                    l.text("Vliesgevel: klik een stijl of regel voor zijn rasterlijn · Tab: omtrek · Esc: niets", "Curtain wall: click a mullion or transom for its grid line · Tab: outline · Esc: nothing")
                } else if self.place_left(id).is_some() {
                    l.text("Los profiel: klik de punaise om het weer aan de vliesgevel vast te zetten · Esc: niets", "Loose member: click the pin to put it back into its curtain wall · Esc: nothing")
                } else {
                    return None;
                }
            }
        })
    }

    /// The picked part over the viewport: its line, which can be dragged when it is one of the
    /// grid.
    fn curtain_part_overlay(&self, ink: Color, fill: Color) -> Option<PartOverlay> {
        if !self.annotates {
            return None;
        }
        let view_proj = self.camera.view_proj(self.aspect()) * self.model_matrix();
        if let Some((_, s, _, upright, _, at)) = self.picked_curtain_line() {
            let length = s.start.distance(s.end);
            let on = |u: f64, v: f64| (s.start + (s.end - s.start) * (u / length)).extend(s.base + v).as_vec3();
            let line = if upright { [on(at, 0.0), on(at, s.height)] } else { [on(0.0, at), on(length, at)] };
            return Some(PartOverlay { line, moves: true, view_proj, ink, fill });
        }
        let PickedPart { element, part: CurtainPart::Member { column, row }, .. } = self.picked_curtain_part()? else { return None };
        let line = bim_core::system::grid_linear(&self.curtain_of(element)?.1, column, row)?;
        Some(PartOverlay { line: [line.start.as_vec3(), line.end.as_vec3()], moves: false, view_proj, ink, fill })
    }

    /// The pin of the picked member of a curtain wall, or of a linear element let go from one.
    fn pin_overlay(&self, ink: Color, fill: Color) -> Option<PinOverlay> {
        if !self.annotates {
            return None;
        }
        let grid = self.modeller.model.grid;
        let (line, held) = match self.picked_curtain_part() {
            Some(PickedPart { element, part: CurtainPart::Member { column, row }, .. }) => (bim_core::system::grid_linear(&self.curtain_of(element)?.1, column, row)?, true),
            Some(_) => return None,
            None => {
                let id = self.gripped()?;
                self.place_left(id)?;
                let Shape::Linear(line) = self.modeller.model.get(id)?.shape_in_project(&grid) else { return None };
                (line, false)
            }
        };
        Some(PinOverlay { line: [line.start.as_vec3(), line.end.as_vec3()], held, view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, fill })
    }

    /// The neighbours of the picked line and where the distances to them are measured: from the
    /// line, to the line or the edge before it and after it.
    fn curtain_line_bays(&self) -> Option<[(DVec3, DVec3); 2]> {
        let (_, s, own, upright, index, at) = self.picked_curtain_line()?;
        let length = s.start.distance(s.end);
        let (us, vs) = own.stops(length, s.height);
        let on = |p: DVec2| (s.start + (s.end - s.start) * (p.x / length)).extend(s.base + p.y);
        let stops = if upright { &us } else { &vs };
        let across = if upright { s.height / 2.0 } else { length / 2.0 };
        let point = |q: f64| on(if upright { DVec2::new(q, across) } else { DVec2::new(across, q) });
        Some([(point(at), point(stops[index])), (point(at), point(stops[index + 2]))])
    }

    /// The picked line goes to `distance` from its neighbour before it (`before`) or after it.
    fn set_curtain_bay(&mut self, before: bool, distance: f64) {
        let Some((_, s, own, upright, index, _)) = self.picked_curtain_line() else { return };
        let (us, vs) = own.stops(s.start.distance(s.end), s.height);
        let stops = if upright { us } else { vs };
        self.set_curtain_line(if before { stops[index] + distance } else { stops[index + 2] - distance });
    }
}

/// The line of a picked part over the viewport; a line of the grid takes the presses on it.
pub struct PartOverlay {
    pub line: [Vec3; 2],
    pub moves: bool,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
    pub fill: Color,
}

#[derive(Default)]
pub struct PartState {
    dragging: bool,
    pressed: Option<Point>,
    hover: bool,
}

impl PartOverlay {
    fn shown(&self, size: Size) -> Option<(Point, Point)> {
        Some((project(&self.view_proj, size, self.line[0])?, project(&self.view_proj, size, self.line[1])?))
    }

    fn hit(&self, size: Size, at: Point) -> bool {
        self.moves && self.shown(size).is_some_and(|(a, b)| crate::app::drawings::marks::near(a, b, at) <= NEAR_PIXELS)
    }
}

impl canvas::Program<Message> for PartOverlay {
    type State = PartState;

    fn update(&self, state: &mut PartState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let send = |event: PartEvent| Some(canvas::Action::publish(Message::CurtainPart(event)).and_capture());
        let (width, height) = (bounds.width, bounds.height);
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = cursor.position_in(bounds);
                if state.dragging {
                    let at = at?;
                    if state.pressed.is_some_and(|from| from.distance(at) < DRAG_PIXELS) {
                        return Some(canvas::Action::capture());
                    }
                    state.pressed = None;
                    return send(PartEvent::Drag { x: at.x, y: at.y, width, height });
                }
                let hover = at.is_some_and(|p| self.hit(bounds.size(), p));
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds).filter(|p| self.hit(bounds.size(), *p))?;
                (state.dragging, state.pressed) = (true, Some(at));
                send(PartEvent::Press { x: at.x, y: at.y, width, height })
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if std::mem::take(&mut state.dragging) => send(PartEvent::Release),
            iced::Event::Window(iced::window::Event::Unfocused) if std::mem::take(&mut state.dragging) => send(PartEvent::Release),
            _ => None,
        }
    }

    fn draw(&self, state: &PartState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if let Some((a, b)) = self.shown(bounds.size()) {
            let line = Path::line(a, b);
            let stroke = |color, width| canvas::Stroke::default().with_color(color).with_width(width);
            let wide = if state.hover || state.dragging { 5.0 } else { 4.0 };
            frame.stroke(&line, stroke(self.fill, wide + 3.0));
            frame.stroke(&line, stroke(self.ink, wide));
            if self.moves {
                // the grip of what is dragged across itself, as the edge of a sketch has it
                let (m, r) = (a + (b - a) * 0.5, if state.hover { 9.0 } else { 7.0 });
                let diamond = Path::new(|path| {
                    path.move_to(m + Vector::new(0.0, -r));
                    path.line_to(m + Vector::new(r, 0.0));
                    path.line_to(m + Vector::new(0.0, r));
                    path.line_to(m + Vector::new(-r, 0.0));
                    path.close();
                });
                frame.fill(&diamond, self.ink);
                frame.stroke(&diamond, stroke(self.fill, 2.0));
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &PartState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match cursor.position_in(bounds) {
            _ if state.dragging => mouse::Interaction::Grabbing,
            Some(p) if self.hit(bounds.size(), p) => mouse::Interaction::Grab,
            _ => mouse::Interaction::None,
        }
    }
}

/// The pin beside a member of a curtain wall: held by it, or struck through when it was let go.
pub struct PinOverlay {
    pub line: [Vec3; 2],
    pub held: bool,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
    pub fill: Color,
}

impl PinOverlay {
    /// Where the pin stands: beside the member, a third along it, so it is clear of the grip in
    /// its middle.
    pub fn at(&self, size: Size) -> Option<Point> {
        let (a, b) = (project(&self.view_proj, size, self.line[0])?, project(&self.view_proj, size, self.line[1])?);
        let (v, long) = (b - a, a.distance(b));
        let beside = if long < 1.0 { Vector::new(1.0, 0.0) } else { Vector::new(-v.y / long, v.x / long) };
        // to the right of an upright, over a rail
        let beside = if beside.x < -0.3 || (beside.x.abs() <= 0.3 && beside.y > 0.0) { beside * -1.0 } else { beside };
        Some(a + v * (2.0 / 3.0) + beside * PIN_BESIDE)
    }
}

impl canvas::Program<Message> for PinOverlay {
    type State = bool;

    fn update(&self, hover: &mut bool, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let over = self.at(bounds.size()).zip(cursor.position_in(bounds)).is_some_and(|(pin, p)| pin.distance(p) <= PIN_NEAR);
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => Some(canvas::Action::publish(Message::CurtainPart(PartEvent::Pin)).and_capture()),
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if over != *hover => {
                *hover = over;
                Some(canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(&self, hover: &bool, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if let Some(c) = self.at(bounds.size()) {
            let stroke = |color, width| canvas::Stroke::default().with_color(color).with_width(width);
            let disc = Path::circle(c, PIN_NEAR);
            let (paper, ink) = if *hover { (self.ink, self.fill) } else { (self.fill, self.ink) };
            frame.fill(&disc, paper);
            frame.stroke(&disc, stroke(self.ink, 1.5));
            // a pushpin: its head, its body, its collar and its needle
            let pin = Path::new(|path| {
                path.rectangle(c + Vector::new(-4.0, -8.0), Size::new(8.0, 2.5));
                path.rectangle(c + Vector::new(-2.5, -5.5), Size::new(5.0, 5.0));
                path.rectangle(c + Vector::new(-5.5, -0.5), Size::new(11.0, 2.0));
            });
            frame.fill(&pin, ink);
            frame.stroke(&Path::line(c + Vector::new(0.0, 1.5), c + Vector::new(0.0, 8.0)), stroke(ink, 1.5));
            if !self.held {
                let across = Path::line(c + Vector::new(-8.5, 8.5), c + Vector::new(8.5, -8.5));
                frame.stroke(&across, stroke(paper, 5.0));
                frame.stroke(&across, stroke(Color::from_rgb8(200, 30, 30), 2.0));
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _hover: &bool, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let over = self.at(bounds.size()).zip(cursor.position_in(bounds)).is_some_and(|(pin, p)| pin.distance(p) <= PIN_NEAR);
        if over { mouse::Interaction::Pointer } else { mouse::Interaction::None }
    }
}
