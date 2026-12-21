//! Modal movement shared by profile points and grid ends. Only the preview
//! changes on mouse movement or typing. Commit once on click or Enter.
use super::edit::Axis;
use crate::app::App;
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
    millimetres: bool,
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

impl App {
    pub(in crate::app) fn grid_end_pick(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        add: bool,
    ) -> bool {
        let Some(edit) = &self.modeller.grid_edit else {
            return false;
        };
        if edit.moving.is_some() {
            self.finish_grid_move();
            return true;
        }
        let p = iced::Point::new(x, y);
        let hit = self
            .grid_end_handles((w, h))
            .into_iter()
            .filter(|(_, _, a)| a.distance(p) <= 9.)
            .min_by(|a, b| a.2.distance(p).total_cmp(&b.2.distance(p)));
        let selected = &mut self.modeller.grid_edit.as_mut().unwrap().selected;
        if !add {
            selected.clear();
        }
        if let Some((g, end, _)) = hit {
            if let Some(k) = selected.iter().position(|v| *v == (g, end)) {
                selected.remove(k);
            } else {
                selected.push((g, end));
            }
        }
        true
    }

    pub(in crate::app) fn grid_end_box(
        &mut self,
        (a, b): (glam::Vec2, glam::Vec2),
        w: f32,
        h: f32,
        add: bool,
    ) -> bool {
        if self.modeller.grid_edit.is_none() {
            return false;
        }
        let handles = self.grid_end_handles((w, h));
        let selected = &mut self.modeller.grid_edit.as_mut().unwrap().selected;
        if !add {
            selected.clear();
        }
        for (g, end, p) in handles {
            let at = glam::Vec2::new(p.x, p.y);
            if at.cmpge(a.min(b)).all() && at.cmple(a.max(b)).all() && !selected.contains(&(g, end))
            {
                selected.push((g, end));
            }
        }
        true
    }

    pub(in crate::app) fn grid_edit_key(&mut self, key: char) -> bool {
        let Some(edit) = &mut self.modeller.grid_edit else {
            return false;
        };
        if let Some(m) = &mut edit.moving {
            m.key(key);
        } else if key.eq_ignore_ascii_case(&'g') && !edit.selected.is_empty() {
            edit.moving = Some(PointMove { millimetres: true, ..Default::default() });
            self.modeller.refusal = None;
        }
        true
    }

    pub(in crate::app) fn grid_move_hover(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let Some(m) = self
            .modeller
            .grid_edit
            .as_ref()
            .and_then(|e| e.moving.as_ref())
        else {
            return false;
        };
        if !m.typed.is_empty() {
            return true;
        }
        let at = DVec2::new(x as f64, y as f64);
        let start = m.origin.unwrap_or(at);
        let z = self.work_plane().0;
        let hit = |p: DVec2| {
            self.plane_point(p.x as f32, p.y as f32, w, h, z)
                .map(|p| p.truncate())
        };
        let delta = hit(at).zip(hit(start)).map_or(DVec2::ZERO, |(b, a)| b - a);
        // Find the closest position on the vertical through the starting
        // point. Looking straight down, height can still be entered by key.
        let mut cursor = delta.extend(0.);
        if m.axis == Some(Axis::Z) {
            if let Some(base) = hit(start) {
                let inv = (self.camera.view_proj(w / h) * self.model_matrix()).inverse();
                let ray = |depth| {
                    inv.project_point3(glam::Vec3::new(2. * x / w - 1., 1. - 2. * y / h, depth))
                        .as_dvec3()
                };
                let a = ray(0.);
                let d = ray(0.5) - a;
                let len = d.truncate().length_squared();
                if len > 1e-14 {
                    let t = (base - a.truncate()).dot(d.truncate()) / len;
                    cursor.z = a.z + d.z * t - z;
                }
            }
        }
        let m = self
            .modeller
            .grid_edit
            .as_mut()
            .unwrap()
            .moving
            .as_mut()
            .unwrap();
        m.origin = Some(start);
        m.cursor = (cursor * 100.).round() / 100.;
        true
    }

    pub(in crate::app) fn finish_grid_move(&mut self) -> bool {
        let Some(edit) = &self.modeller.grid_edit else {
            return true;
        };
        let Some(m) = &edit.moving else { return true };
        let Some(delta) = m.delta() else {
            return false;
        };
        let picked: Vec<_> = edit.before.iter().map(|(i, _)| *i).collect();
        let mut changes = Vec::new();
        for &i in &picked {
            let Some(g) = self.shown_grid(i) else {
                continue;
            };
            let mut line = self.modeller.model.grids()[i].clone();
            if line.locked {
                continue;
            }
            for end in 0..2 {
                if edit.selected.contains(&(g, end)) {
                    if end == 0 {
                        line.start += delta.truncate();
                    } else {
                        line.end += delta.truncate();
                    }
                    line.z_offsets[end] += delta.z;
                }
            }
            if line != self.modeller.model.grids()[i] {
                changes.push((i, line));
            }
        }
        // Validate the entire selection before replacing any grid.
        let mut model = self.modeller.model.clone();
        for (i, line) in changes.iter() {
            if let Err(r) = model.set_grid(*i, line.clone()) {
                self.modeller.refusal = Some(r);
                return false;
            }
        }
        self.modeller.grid_edit.as_mut().unwrap().moving = None;
        self.modeller.refusal = None;
        if !changes.is_empty() {
            self.modeller.model = model;
            self.refresh_grid_ends();
            self.pick_modelled_grids(&picked);
            self.modeller.touched = true;
        }
        true
    }
}
