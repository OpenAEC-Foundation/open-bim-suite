//! A length typed while a tool draws: after the first click of a wall, a beam, a curtain wall or
//! a grid line, digits type how long it becomes, in millimetres, and Enter places its end that
//! far from the first point, the way the cursor points. Backspace takes a digit back, Esc drops
//! what was typed. Beside the cursor the length and the angle of what is being drawn show, or
//! what is typed.

use crate::ext::modeller::*;
use crate::app::App;
use glam::DVec3;

/// The characters a length is typed with.
const DIGITS: &str = "0123456789.,";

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
        self.modeller.length_typed.push(c);
        true
    }

    /// Backspace: the last character typed goes. False when nothing is typed.
    fn tool_backspace(&mut self) -> bool {
        self.modeller.length_typed.pop().is_some()
    }

    /// The length typed, in metres.
    fn typed_length(&self) -> Option<f64> {
        self.modeller.length_typed.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0).map(|mm| mm / 1000.0)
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
        let Some(length) = self.typed_length() else { return true };
        let first = *self.modeller.points.last().unwrap();
        let way = self.modeller.cursor.map(|c| (c - first).truncate()).filter(|d| d.length() > 1e-9).map_or(glam::DVec2::X, |d| d.normalize());
        let end = first + (way * length).extend(0.0);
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

    /// What shows beside the cursor while a tool draws: what is typed, else how long and at what
    /// angle the element under way is.
    fn tool_readout(&self) -> Option<String> {
        if !self.tool_drawing() {
            return None;
        }
        if !self.modeller.length_typed.is_empty() {
            return Some(format!("{} mm", self.modeller.length_typed));
        }
        let first: DVec3 = *self.modeller.points.last()?;
        let d = (self.modeller.cursor? - first).truncate();
        Some(format!("{:.0} mm  {:.1}°", d.length() * 1000.0, d.y.atan2(d.x).to_degrees().rem_euclid(360.0)))
    }
}
