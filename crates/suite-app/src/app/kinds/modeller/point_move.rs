use super::edit::Axis;

use glam::{DVec2, DVec3};
use openaec_ui::Language;

#[derive(Clone, Debug, Default)]
pub struct GridEdit {
    pub before: Vec<(usize, bim_core::GridDef)>,
    pub selected: Vec<(usize, usize)>, // displayed grid and endpoint
    pub moving: Option<PointMove>,
}

#[derive(Clone, Debug, Default)]
pub struct PointMove {
    /// Grid inputs use millimetres. Cursor vectors and model geometry stay in metres.
    pub millimetres: bool,
    pub axis: Option<Axis>,
    pub typed: String,
    pub origin: Option<DVec2>,
    pub cursor: DVec3,
}

impl PointMove {
    pub fn key(&mut self, key: char) {
        let axis = match key.to_ascii_lowercase() {
            'x' => Axis::X,
            'y' => Axis::Y,
            'z' => Axis::Z,
            '-' if self.typed.is_empty() => return self.typed.push(key),
            '.' | ',' if !self.typed.contains(['.', ',']) => return self.typed.push(key),
            c if c.is_ascii_digit() => return self.typed.push(c),
            _ => return,
        };
        self.axis = (self.axis != Some(axis)).then_some(axis);
    }

    pub fn delta(&self) -> Option<DVec3> {
        let dir = match self.axis {
            Some(Axis::X) => DVec3::X,
            Some(Axis::Y) => DVec3::Y,
            Some(Axis::Z) => DVec3::Z,
            None if self.typed.is_empty() => return Some(self.cursor),
            None => self.cursor.try_normalize()?,
        };
        let d = if self.typed.is_empty() {
            self.cursor.dot(dir)
        } else {
            let distance = crate::document::parse_elevation(&self.typed)?;
            if self.millimetres { distance / 1000. } else { distance }
        };
        Some(dir * d)
    }

    pub fn hint(&self, l: Language) -> String {
        let axis = self
            .axis
            .map_or_else(|| "X/Y/Z".to_owned(), |a| format!("{a:?}"));
        let unit = if self.millimetres { "mm" } else { "m" };
        let distance = if self.typed.is_empty() {
            let d = self.delta().unwrap_or_default();
            if self.millimetres {
                let v = match self.axis {
                    Some(Axis::X) => d.x,
                    Some(Axis::Y) => d.y,
                    Some(Axis::Z) => d.z,
                    None => d.length(),
                };
                format!("{:.0}", v * 1000.)
            } else {
                format!("{:.3}", d.length())
            }
        } else {
            self.typed.clone()
        };
        format!(
            "G · {axis} · {distance} {unit} · {}",
            l.text("Enter bevestigen · Esc terug", "Enter confirm · Esc cancel")
        )
    }
}
