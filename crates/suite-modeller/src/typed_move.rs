//! A typed distance in a move: while a point is grabbed (G in edit mode, or a grip dragged),
//! digits type how far it goes, as in the reference modeller.
//!
//! - The distance is in millimetres, as a length typed while drawing is, with a point or a comma, a minus allowed.
//! - It runs along the axis the move is held to (X, Y or Z), or the arrow taken at an end. With no axis, a member with one end
//!   picked grows along itself, away from its other end. Where neither says a direction, typing
//!   moves nothing.
//! - While a distance is typed the cursor does not move the points. Backspace takes a character
//!   back, Enter puts the move down (one step to take back), Esc drops it.

use crate::ext::modeller::*;
use crate::edit::Axis;
use crate::app::App;
use bim_core::Shape;
use glam::DVec3;

/// The characters a distance is typed with.
pub const DIGITS: &str = "0123456789.,-";

#[easy_ext::ext(TypedMoveExt)]
pub impl App {
    /// The distance being typed in the move under way; `None` when nothing is typed.
    fn typed_distance(&self) -> Option<&str> {
        let typed = &self.modeller.edit.as_ref()?.grab.as_ref()?.typed;
        (!typed.is_empty()).then_some(typed.as_str())
    }

    /// The way a typed distance runs: along the axis the move is held to, else, for a member with
    /// one end picked, along the member away from its other end.
    fn typed_direction(&self) -> Option<DVec3> {
        let edit = self.modeller.edit.as_ref()?;
        let grab = edit.grab.as_ref()?;
        if grab.way.is_some() {
            return grab.way;
        }
        match grab.axis {
            Some(Axis::X) => return Some(DVec3::X),
            Some(Axis::Y) => return Some(DVec3::Y),
            Some(Axis::Z) => return Some(DVec3::Z),
            None => {}
        }
        let (e, _) = self.edited()?;
        let (&[picked], Shape::Linear(_)) = (&edit.picked[..], &e.shape) else { return None };
        let along = *grab.from.get(picked)? - *grab.from.get(1 - picked)?;
        (along.length() > bim_core::LINEAR_TOLERANCE).then(|| along.normalize())
    }

    /// The move the typed distance gives, when it is a number and has a way to run.
    fn typed_delta(&self) -> Option<DVec3> {
        let distance = crate::document::parse_elevation(self.typed_distance()?)? / 1000.0;
        Some(self.typed_direction()? * distance)
    }

    /// The move under way follows what is typed: the distance where it is one, else nothing.
    fn follow_typed(&mut self) {
        let delta = self.typed_delta().unwrap_or(DVec3::ZERO);
        if let Some(grab) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            grab.delta = delta;
        }
    }

    /// The axis changed while a distance is typed: the move follows it.
    fn edit_type_again(&mut self) {
        self.follow_typed();
    }

    /// A character of a distance typed while a move is under way: a digit, a point or a comma,
    /// or a minus in front.
    fn edit_type(&mut self, c: char) {
        let Some(grab) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) else { return };
        let fits = match c {
            '-' => grab.typed.is_empty(),
            '.' | ',' => !grab.typed.contains(['.', ',']),
            c => c.is_ascii_digit(),
        };
        if fits {
            grab.typed.push(c);
            self.follow_typed();
        }
    }

    /// Backspace while a distance is typed: its last character goes. False when nothing is typed.
    fn edit_backspace(&mut self) -> bool {
        if self.typed_distance().is_none() {
            return false;
        }
        if let Some(grab) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            grab.typed.pop();
        }
        self.follow_typed();
        true
    }

    /// Enter while a distance is typed: the move is put down that far. What is typed and is no
    /// number yet stays to be typed on; a number with no way to run is dropped. False when
    /// nothing is typed.
    fn edit_enter(&mut self) -> bool {
        let Some(typed) = self.typed_distance() else { return false };
        if crate::document::parse_elevation(typed).is_none() {
            return true;
        }
        if self.typed_delta().is_some() {
            self.follow_typed();
            self.put_down();
        } else if let Some(grab) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            grab.typed.clear();
        }
        true
    }
}
