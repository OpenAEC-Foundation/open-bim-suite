//! G, as in the reference modeller: the selected elements are grabbed and follow the cursor at once.
//!
//! - **G** with modelled elements selected (outside edit mode, where G grabs points) starts the
//!   grab. Where the cursor is then is where the move starts from; the elements move as far as the
//!   cursor goes from there, rounded to 10 mm, and show where they would stand. In a view from
//!   above they move over the floor; in an elevation or a section they move along the view and
//!   up and down.
//! - **X** or **Y** holds the move to that axis (the same key again lets it go).
//! - **Digits** type the distance along the axis held, in millimetres (a point or a comma, a minus
//!   in front); while a distance is typed the cursor moves nothing. Backspace takes a character
//!   back.
//! - **A click or Enter** puts the elements down: one step to take back. **Esc** puts them back
//!   where they were.
//! - The walls joined to a moved wall follow, as with Move; what the kernel refuses stays where it
//!   was and the banner says why.

use crate::ext::modeller::*;
use crate::edit::Axis;
use crate::transform::Map;
use crate::app::App;
use bim_core::{ElementId, Shape};
use glam::DVec3;
use openaec_ui::Language;
use std::sync::Arc;

/// A grabbed move is rounded to this (metres).
const ROUND: f64 = 0.01;

pub use crate::app::kinds::modeller::grab::ObjectGrab;

#[easy_ext::ext(GrabExt)]
pub impl App {
    /// Grab selected elements and movable connection nodes together.
    fn begin_grab_objects(&mut self) -> bool {
        // a part of a curtain wall picked: that, and not the wall
        if self.grab_curtain_line(false) {
            return true;
        }
        let grid = self.modeller.model.grid;
        let elements: Vec<ElementId> = self
            .selected_modelled()
            .into_iter()
            .filter(|id| self.modeller.model.get(*id).is_some_and(|e| !matches!(e.shape_in_project(&grid), Shape::Connection(_)) || self.modeller.model.movable_node(*id).is_some()))
            .collect();
        if elements.is_empty() {
            return self.grab_imported();
        }
        if self.modeller.tool.is_some() {
            self.set_model_tool(None);
        }
        self.modeller.transform = None;
        self.modeller.refusal = None;
        self.modeller.grab = Some(ObjectGrab { elements, before: Arc::new(self.modeller.model.clone()), origin: None, delta: DVec3::ZERO, axis: None, typed: String::new() });
        true
    }

    /// The elements as the grab has them now: from where they were, moved by its delta.
    fn show_grabbed(&mut self) {
        let Some(grab) = self.modeller.grab.clone() else { return };
        self.modeller.model = (*grab.before).clone();
        if grab.delta == DVec3::ZERO {
            self.modeller.refusal = None;
            self.show_modelled();
            if let [one] = grab.elements[..] {
                self.select_modelled(one);
            }
        } else {
            self.modeller.refusal = None;
            self.transform_elements(&grab.elements, &Map::Shift(grab.delta), false);
        }
    }

    /// The move the grab's typed distance gives, along the axis held; `None` when nothing is
    /// typed, it is no number yet, or no axis is held.
    fn typed_grab(&self) -> Option<DVec3> {
        let grab = self.modeller.grab.as_ref()?;
        let distance = crate::document::parse_elevation(&grab.typed)? / 1000.0;
        Some(match grab.axis? {
            Axis::X => DVec3::X,
            Axis::Y => DVec3::Y,
            Axis::Z => DVec3::Z,
        } * distance)
    }

    /// The cursor rests at (x, y) while elements are grabbed: they follow it. False when no grab
    /// is under way.
    fn grab_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some(grab) = self.modeller.grab.as_ref() else { return false };
        // a distance typed says how far: the cursor does not
        if !grab.typed.is_empty() {
            return true;
        }
        // the plane the move runs in passes through the first element grabbed (from above: its
        // level; from the side: its distance from the view)
        let grid = self.modeller.model.grid;
        let through = grab.origin.or_else(|| grab.before.movable_node(*grab.elements.first()?).or_else(||grab.before.get(*grab.elements.first()?)?.shape_in_project(&grid).placement())).unwrap_or(DVec3::ZERO);
        let Some(p) = self.drag_plane_point(x, y, width.max(1.0), height.max(1.0), through) else { return true };
        let p = if let ([id], Some(from), None) = (&grab.elements[..],grab.origin,grab.axis) {
            if grab.before.movable_node(*id).is_some() || grab.before.get(*id).is_some_and(|e| e.linear_kind().is_some()) {
                let (point,mark)=self.snap_endpoint(p,(x,y),(width,height),Some(from),*id,true);
                self.modeller.snap_mark=mark;
                point
            } else {p}
        } else {p};
        let Some(grab) = self.modeller.grab.as_mut() else { return true };
        let origin = *grab.origin.get_or_insert(p);
        let round = |v: f64| (v / ROUND).round() * ROUND;
        let mut delta = DVec3::new(round(p.x - origin.x), round(p.y - origin.y), round(p.z - origin.z));
        match grab.axis {
            Some(Axis::X) => (delta.y, delta.z) = (0.0, 0.0),
            Some(Axis::Y) => (delta.x, delta.z) = (0.0, 0.0),
            Some(Axis::Z) => (delta.x, delta.y) = (0.0, 0.0),
            None => {}
        }
        if self.modeller.snap_mark.is_some() && grab.axis.is_none() {delta=p-origin;}
        if delta != grab.delta {
            grab.delta = delta;
            self.show_grabbed();
        }
        true
    }

    /// A key while elements are grabbed: X, Y or Z holds the move to that axis, a digit, a point,
    /// a comma or a minus types the distance along it. False when no grab is under way.
    fn grab_key(&mut self, key: char) -> bool {
        let Some(grab) = self.modeller.grab.as_mut() else { return false };
        match key.to_ascii_lowercase() {
            c @ ('x' | 'y' | 'z') => {
                let axis = match c {
                    'x' => Axis::X,
                    'y' => Axis::Y,
                    _ => Axis::Z,
                };
                grab.axis = if grab.axis == Some(axis) { None } else { Some(axis) };
                match grab.axis {
                    Some(Axis::X) => (grab.delta.y, grab.delta.z) = (0.0, 0.0),
                    Some(Axis::Y) => (grab.delta.x, grab.delta.z) = (0.0, 0.0),
                    Some(Axis::Z) => (grab.delta.x, grab.delta.y) = (0.0, 0.0),
                    None => {}
                }
            }
            c => {
                let fits = match c {
                    '-' => grab.typed.is_empty(),
                    '.' | ',' => !grab.typed.contains(['.', ',']),
                    c => c.is_ascii_digit(),
                };
                if !fits {
                    return true;
                }
                grab.typed.push(c);
            }
        }
        if let Some(delta) = self.typed_grab() {
            if let Some(grab) = self.modeller.grab.as_mut() {
                grab.delta = delta;
            }
        }
        self.show_grabbed();
        true
    }

    /// Backspace while a distance is typed in a grab: its last character goes. False when no grab
    /// is under way.
    fn grab_backspace(&mut self) -> bool {
        let Some(grab) = self.modeller.grab.as_mut() else { return false };
        if grab.typed.pop().is_some() {
            let delta = self.typed_grab().unwrap_or(DVec3::ZERO);
            if let Some(grab) = self.modeller.grab.as_mut() {
                grab.delta = delta;
            }
            self.show_grabbed();
        }
        true
    }

    /// A click or Enter while elements are grabbed: they are put down where they are. False when
    /// no grab is under way.
    fn put_grab_down(&mut self) -> bool {
        let Some(grab) = self.modeller.grab.take() else { return false };
        self.modeller.snap_mark = None;
        // what the kernel refused left the model as it was; else it is the move, one step
        self.modeller.touched = true;
        if let [one] = grab.elements[..] {
            self.select_modelled(one);
        }
        true
    }

    /// Esc while elements are grabbed: they go back where they were. False when no grab is under
    /// way.
    fn drop_grab(&mut self) -> bool {
        let Some(grab) = self.modeller.grab.as_mut() else { return false };
        grab.delta = DVec3::ZERO;
        self.show_grabbed();
        self.modeller.grab = None;
        self.modeller.snap_mark = None;
        self.modeller.refusal = None;
        true
    }

    /// The banner while elements are grabbed.
    fn grab_hint(&self, l: Language) -> Option<String> {
        let grab = self.modeller.grab.as_ref()?;
        let axis = match grab.axis {
            Some(Axis::X) => " · X",
            Some(Axis::Y) => " · Y",
            Some(Axis::Z) => " · Z",
            None => "",
        };
        let typed = if grab.typed.is_empty() { String::new() } else { format!(" · {} mm", grab.typed) };
        let hint = l.text(
            "Pakken: beweeg de muis · klik of Enter: neerzetten · X, Y, Z: as, daarna een afstand typen · Esc: annuleren",
            "Grab: move the mouse · click or Enter: put down · X, Y, Z: axis, then type a distance · Esc: cancel",
        );
        Some(match self.modeller.refusal {
            Some(refusal) => format!("{}{axis}{typed} · {}", l.translate(refusal.reason()), hint),
            None => format!("{hint}{axis}{typed}"),
        })
    }
}
