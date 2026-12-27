//! The grid of a curtain wall, edited as the reference modeller edits it.
//!
//! - **Grid line** (the tool): a click on a curtain wall puts a line there. Near its foot, its
//!   head or a horizontal line the line stands upright through the click; near an end or an
//!   upright line it lies level through it. Seen from above, where a click says no height, it
//!   stands upright. Shift and a click takes the nearest line away.
//!   A drag that starts on a line moves it to where the button is let go.
//! - **Panel** (the tool): a click on a bay gives it the next of glass, a closed panel, a door
//!   and nothing at all.
//! - A curtain wall whose grid was touched keeps its lines as its own (see `bim_core::OwnGrid`);
//!   its properties list them, each to be typed where it stands or removed, and "Equal bays"
//!   gives it back the equal grid of its spacing.
//!
//! Without a tool the lines and the members of the curtain wall selected are picked by a click, see
//! [`crate::curtain_parts`].
//!
//! Each change is one step to take back; what the kernel refuses (a line closer to the next than
//! a member is wide) is told and leaves the wall as it was.

use crate::ext::modeller::*;
use crate::app::App;
use bim_core::{BayPanel, ElementId, OwnGrid, Shape, SystemDef};
use glam::Vec3;
use openaec_ui::Language;

pub use crate::app::kinds::modeller::curtain::CurtainTool;

/// A click is rounded to this (metres).
const ROUND: f64 = 0.01;
/// Shift and a click takes a line this near away (metres).
const TAKE: f64 = 0.3;
/// Seen from above, a click this near a curtain wall's line is on it (metres).
const BESIDE: f64 = 0.4;

/// The grid of `s` as lines of its own: its own, else the equal one of its spacing.
pub fn own_grid(s: &SystemDef) -> OwnGrid {
    bim_core::system::editable_grid(s)
}

/// Whether `s` is a curtain wall whose grid can be its own: upright, with members on a stacked
/// grid (not a timber or steel frame, not a bond).
pub fn has_grid(s: &SystemDef) -> bool {
    !s.lies() && s.system_type.as_ref().is_none_or(|t| t.framing.is_none() && t.pattern == bim_library::system::Pattern::Stack)
}

/// Puts a line in `lines` at `at`, in order; the panels of the bays from there on count one on.
fn insert(lines: &mut Vec<f64>, at: f64) -> usize {
    let k = lines.iter().position(|u| *u > at).unwrap_or(lines.len());
    lines.insert(k, at);
    k
}

#[easy_ext::ext(CurtainExt)]
pub impl App {
    /// Switches a tool on the grid of curtain walls on, or off when it is on.
    fn toggle_curtain_tool(&mut self, tool: CurtainTool) {
        let on = self.modeller.curtain == Some(tool);
        self.select_tool();
        self.modeller.curtain = (!on).then_some(tool);
        self.modeller.refusal = None;
    }

    /// The banner while a curtain tool is on.
    fn curtain_hint(&self, l: Language) -> Option<String> {
        let tool = self.modeller.curtain?;
        Some(match self.modeller.refusal {
            Some(refusal) => format!("{} · {}", l.translate(refusal.reason()), tool.hint(l)),
            None => tool.hint(l).to_string(),
        })
    }

    /// The curtain wall under viewport point (x, y), and where on its face that is: along from
    /// its start and, when the view is not from above, up from its base. The nearest to the eye.
    fn curtain_under(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(ElementId, f64, Option<f64>)> {
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let (a, b) = (inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3(), inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3());
        let ray = (b - a).try_normalize()?;
        let grid = self.modeller.model.grid;
        let mut best: Option<(f64, ElementId, f64, Option<f64>)> = None;
        for e in self.modeller.model.iter() {
            let Shape::System(s) = e.shape_in_project(&grid) else { continue };
            if !has_grid(&s) {
                continue;
            }
            let length = (s.end - s.start).length();
            let Some((u, v)) = crate::curtain_parts::on_face_of(&s, a, ray).filter(|(u, _)| (0.0..=length).contains(u)) else { continue };
            let foot = s.start.lerp(s.end, u / length);
            let far = match v {
                // the ray meets the wall's face
                Some(v) if (0.0..=s.height).contains(&v) => (foot.extend(s.base + v) - a).dot(ray),
                Some(_) => continue,
                // seen from above: the point of the floor under the cursor, beside its line
                None => (a + ray * ((s.base - a.z) / ray.z)).truncate().distance(foot),
            };
            if (if v.is_some() { far > 0.0 } else { far <= BESIDE }) && best.as_ref().is_none_or(|(least, ..)| far < *least) {
                best = Some((far, e.id, u, v));
            }
        }
        best.map(|(_, id, u, v)| (id, u, v))
    }

    /// A click while a curtain tool is on. `take`: Shift is held.
    fn curtain_click(&mut self, x: f32, y: f32, width: f32, height: f32, take: bool) {
        let Some(tool) = self.modeller.curtain else { return };
        self.modeller.refusal = None;
        let Some((id, u, v)) = self.curtain_under(x, y, width, height) else { return };
        let Some(e) = self.modeller.model.get(id).cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        let (length, high) = ((s.end - s.start).length(), s.height);
        let mut own = own_grid(s);
        let (us, vs) = own.stops(length, high);
        let near = |stops: &[f64], at: f64| stops.iter().map(|q| (q - at).abs()).fold(f64::INFINITY, f64::min);
        let round = |q: f64| (q / ROUND).round() * ROUND;
        match tool {
            CurtainTool::Line if take => {
                // the nearest line of its own (not an edge), upright or level
                let nearest = |lines: &[f64], at: f64| lines.iter().enumerate().map(|(k, q)| (k, (q - at).abs())).min_by(|a, b| a.1.total_cmp(&b.1));
                let upright = nearest(&own.along, u);
                let level = v.and_then(|v| nearest(&own.up, v));
                match (upright, level) {
                    (Some((k, d)), level) if d <= TAKE && level.is_none_or(|(_, e)| d <= e) => {
                        own.along.remove(k);
                        own.shift_slots(true, k, false);
                        // the bay to its right joins the one to its left
                        own.panels.retain(|(c, ..)| *c != k + 1);
                        own.panels.iter_mut().filter(|(c, ..)| *c > k + 1).for_each(|(c, ..)| *c -= 1);
                    }
                    (_, Some((k, d))) if d <= TAKE => {
                        own.up.remove(k);
                        own.shift_slots(false, k, false);
                        own.panels.retain(|(_, r, _)| *r != k + 1);
                        own.panels.iter_mut().filter(|(_, r, _)| *r > k + 1).for_each(|(_, r, _)| *r -= 1);
                    }
                    _ => return,
                }
            }
            CurtainTool::Line => {
                // near a level line or edge it stands upright through the click, else it lies level
                let upright = v.is_none_or(|v| near(&vs, v) <= near(&us, u));
                if upright {
                    let k = insert(&mut own.along, round(u));
                    own.shift_slots(true, k, true);
                    own.panels.iter_mut().filter(|(c, ..)| *c > k).for_each(|(c, ..)| *c += 1);
                } else if let Some(v) = v {
                    let k = insert(&mut own.up, round(v));
                    own.shift_slots(false, k, true);
                    own.panels.iter_mut().filter(|(_, r, _)| *r > k).for_each(|(_, r, _)| *r += 1);
                }
            }
            CurtainTool::Member => {
                let nearest = |stops: &[f64], at: f64| {
                    stops.iter().enumerate().map(|(i, q)| (i, (at - q).abs())).min_by(|a, b| a.1.total_cmp(&b.1))
                };
                let Some((i, du)) = nearest(&us, u) else { return };
                let horizontal = v.and_then(|z| nearest(&vs, z)).filter(|(_, dv)| *dv < du);
                let (column, row, distance) = match horizontal {
                    Some((j, dv)) => {
                        let Some(bay) = us.windows(2).position(|w| w[0] <= u && u <= w[1]) else { return };
                        (bay, Some(j), dv)
                    }
                    None => (i, None, du),
                };
                if distance > (s.member.x * 0.5 + 0.06).min(TAKE) { return; }
                if bim_core::system::grid_linear(s, column, row).is_some() {
                    self.modeller.curtain = None;
                    self.release_member(id, column, row);
                }
                return;
            }
            CurtainTool::Panel => {
                let Some(v) = v else { return };
                let cell = |stops: &[f64], at: f64| stops.windows(2).position(|p| at >= p[0] && at <= p[1]);
                let (Some(column), Some(row)) = (cell(&us, u), cell(&vs, v)) else { return };
                let next = match own.panel(column, row) {
                    None => Some(BayPanel::Solid),
                    Some(BayPanel::Solid) => Some(BayPanel::Door),
                    Some(BayPanel::Door) => Some(BayPanel::Open),
                    Some(BayPanel::Open) => None,
                };
                own.panels.retain(|(c, r, _)| (*c, *r) != (column, row));
                own.panels.extend(next.map(|p| (column, row, p)));
            }
        }
        s.grid = Some(own);
        self.change_shape(&e, shape);
    }

    /// A drag in the viewport from `from` to `to` (pixels) while the Grid line tool is on, the
    /// button let go (`done`): the line of a curtain wall the drag began on goes to where it
    /// ended, on that wall. False when the tool is off.
    fn curtain_drag(&mut self, from: (f32, f32), to: (f32, f32), width: f32, height: f32, done: bool) -> bool {
        if self.modeller.curtain != Some(CurtainTool::Line) {
            return false;
        }
        if !done {
            return true;
        }
        let (width, height) = (width.max(1.0), height.max(1.0));
        self.modeller.refusal = None;
        let (Some((id, u0, v0)), Some((there, u1, v1))) = (self.curtain_under(from.0, from.1, width, height), self.curtain_under(to.0, to.1, width, height)) else { return true };
        if id != there {
            return true;
        }
        let Some(e) = self.modeller.model.get(id).cloned() else { return true };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return true };
        let mut own = own_grid(s);
        let nearest = |lines: &[f64], at: f64| lines.iter().enumerate().map(|(k, q)| (k, (q - at).abs())).min_by(|a, b| a.1.total_cmp(&b.1));
        let round = |q: f64| (q / ROUND).round() * ROUND;
        let upright = nearest(&own.along, u0);
        let level = v0.and_then(|v| nearest(&own.up, v));
        // the line the drag began on: the nearer of the upright and the level one, within reach;
        // it keeps its place among the others (one dragged past its neighbour is refused)
        match (upright, level, v1) {
            (Some((k, d)), level, _) if d <= TAKE && level.is_none_or(|(_, e)| d <= e) => own.along[k] = round(u1),
            (_, Some((k, d)), Some(v1)) if d <= TAKE => own.up[k] = round(v1),
            _ => return true,
        }
        s.grid = Some(own);
        self.change_shape(&e, shape);
        true
    }

    /// Removes grid line `index` of the selected curtain wall: an upright one, or a level one.
    fn remove_grid_line(&mut self, upright: bool, index: usize) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        let Some(own) = s.grid.as_mut() else { return };
        let lines = if upright { &mut own.along } else { &mut own.up };
        if index >= lines.len() {
            return;
        }
        lines.remove(index);
        own.shift_slots(upright, index, false);
        if upright {
            own.panels.retain(|(c, ..)| *c != index + 1);
            own.panels.iter_mut().filter(|(c, ..)| *c > index + 1).for_each(|(c, ..)| *c -= 1);
        } else {
            own.panels.retain(|(_, r, _)| *r != index + 1);
            own.panels.iter_mut().filter(|(_, r, _)| *r > index + 1).for_each(|(_, r, _)| *r -= 1);
        }
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }

    /// The selected curtain wall gets the equal grid of its spacing back: its own lines and
    /// panels go.
    fn equal_grid(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        // Resetting the subdivision would recreate released members.
        if s.grid.as_ref().is_some_and(|own| !own.released.is_empty()) { return; }
        s.grid = None;
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }
}
