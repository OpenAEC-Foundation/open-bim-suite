//! A length typed while a tool draws: after the first click of a wall, a beam, a curtain wall or
//! a grid line, digits type how long it becomes, in millimetres, and Enter places its end that
//! far from the first point, the way the cursor points. Backspace takes a digit back, Esc drops
//! what was typed. Beside the cursor the length and the angle of what is being drawn show, or
//! what is typed.

use crate::ext::modeller::*;
use crate::app::App;
use crate::snaps;
use glam::DVec3;

/// The characters a length is typed with, and a `<` that starts its angle (with a `-` for a
/// negative one).
const DIGITS: &str = "0123456789.,<-";

#[easy_ext::ext(TypedLengthExt)]
pub impl App {
    /// A tool has its first point and waits for the next: a length can be typed.
    fn tool_drawing(&self) -> bool {
        let tool = self.modeller.grid_tool || self.modeller.tool.is_some_and(|(t, _)| !t.opens() && t.clicks() > 1);
        // a copy of grid lines takes its distances at once, with or without a click
        self.grid_copying() || (tool && !self.modeller.points.is_empty())
    }

    /// A character typed while a tool draws. False when it is none of a length's, or no tool
    /// draws.
    fn tool_digit(&mut self, c: char) -> bool {
        // distances are told apart by a comma, a semicolon or a space, and a count by a star
        if !self.tool_drawing() || !(DIGITS.contains(c) || (self.grid_copying() && ";* ".contains(c))) {
            return false;
        }
        // an angle follows a `<` (typed once, not in a copy of grid lines), and may be negative: a
        // `-` only right after the `<`
        let typed = &self.modeller.length_typed;
        if (c == '<' && (typed.contains('<') || self.grid_copying())) || (c == '-' && !typed.ends_with('<')) {
            return false;
        }
        self.modeller.length_typed.push(c);
        true
    }

    /// Backspace: the last character typed goes. False when nothing is typed.
    fn tool_backspace(&mut self) -> bool {
        self.modeller.length_typed.pop().is_some()
    }

    /// The length typed, in metres, and the angle typed after a `<`, in degrees (counted as the
    /// angle setting says).
    fn typed_parts(&self) -> (Option<f64>, Option<f64>) {
        let (length, angle) = match self.modeller.length_typed.split_once('<') {
            Some((l, a)) => (l, Some(a)),
            None => (self.modeller.length_typed.as_str(), None),
        };
        let length = length.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0).map(|mm| mm / 1000.0);
        (length, angle.and_then(snaps::parse_angle))
    }

    /// X or Y typed while a tool draws: the line is held to that axis from the last point until
    /// the same key (or the click) lets it go.
    fn tool_axis(&mut self, c: char) {
        let axis = match c.to_ascii_lowercase() {
            'x' => snaps::AxisHold::X,
            'y' => snaps::AxisHold::Y,
            _ => return,
        };
        if self.tool_drawing() {
            self.modeller.axis_hold = if self.modeller.axis_hold == Some(axis) { None } else { Some(axis) };
        }
    }

    /// Enter: the end goes the typed length from the first point, the way the cursor points
    /// (along x when the cursor is on the first point). False when nothing is typed.
    fn tool_enter(&mut self) -> bool {
        if self.modeller.length_typed.is_empty() || !self.tool_drawing() {
            return false;
        }
        if self.grid_copying() {
            return self.copy_grids_typed();
        }
        let first = *self.modeller.points.last().unwrap();
        let Some(end) = self.typed_end() else { return true };
        self.modeller.length_typed.clear();
        if self.modeller.grid_tool {
            self.modeller.points.clear();
            match self.add_grid_line(first.truncate(), end.truncate()) {
                Ok(_) => {
                    self.modeller.grid_tool = false;
                    self.modeller.cursor = None;
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
        } else if let Some((tool, name)) = self.modeller.tool {
            let (_, _, level) = self.work_plane();
            self.model_point(tool, name, level, end);
        }
        true
    }

    /// Where the end of what is drawn lies when a length or an angle is typed: that far from the
    /// last point, the way the typed angle or else the cursor points (along x when the cursor is
    /// on the point). `None` when nothing usable is typed. The preview and Enter both use it.
    fn typed_end(&self) -> Option<DVec3> {
        if self.modeller.length_typed.is_empty() || !self.tool_drawing() || self.grid_copying() {
            return None;
        }
        let (length, angle) = self.typed_parts();
        let first = *self.modeller.points.last()?;
        let toward = self.modeller.cursor.map(|c| (c - first).truncate());
        // a typed angle gives the way, else the cursor does
        let way = match angle {
            Some(a) => {
                let radians = self.modeller.angles.direction(a, self.modeller.last_heading).to_radians();
                glam::DVec2::new(radians.cos(), radians.sin())
            }
            None => toward.filter(|d| d.length() > 1e-9).map_or(glam::DVec2::X, |d| d.normalize()),
        };
        // with only an angle typed the line is as long as the cursor is far
        let length = length.or_else(|| toward.map(|d| d.length()).filter(|l| *l > 1e-9 && angle.is_some()))?;
        Some(first + (way * length).extend(0.0))
    }

    /// What shows beside the cursor while a tool draws: what is typed, else how long and at what
    /// angle the element under way is.
    fn tool_readout(&self) -> Option<String> {
        if !self.tool_drawing() {
            return None;
        }
        if !self.modeller.length_typed.is_empty() {
            let (length, angle) = self.modeller.length_typed.split_once('<').map_or((self.modeller.length_typed.as_str(), None), |(l, a)| (l, Some(a)));
            return Some(match angle {
                Some(a) if length.is_empty() => format!("<{a}°"),
                Some(a) => format!("{length} mm  <{a}°"),
                None => format!("{length} mm"),
            });
        }
        let first: DVec3 = *self.modeller.points.last()?;
        let d = (self.modeller.cursor? - first).truncate();
        let shown = self.modeller.angles.shown(d.y.atan2(d.x).to_degrees(), self.modeller.last_heading);
        Some(format!("{:.0} mm  {:.1}°", d.length() * 1000.0, shown))
    }
}
