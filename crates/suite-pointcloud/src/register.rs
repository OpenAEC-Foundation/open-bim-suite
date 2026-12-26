//! Laying one open cloud over another.
//!
//! Two clouds that were scanned apart do not lie on each other. Points that are the same place in
//! both (a corner, a bolt, a mark) are picked, one on the cloud that moves and one on the cloud
//! that stays; from three pairs on, the library fits the turn and the shift that bring them
//! together, and the distance left between the pairs is shown. The fit is one step like a move of
//! points: Ctrl+Z takes it back. A fine fit by the surfaces of the two clouds (point to plane,
//! from the place the pairs gave) can follow.
//!
//! The pairs are picked in the scene, in the coordinates the 3D view draws the points in, and the
//! move is made on the points the view draws; the files are not touched.

use crate::app::widgets::generated_language;
use crate::app::{App, Message, Status};
use crate::cloud_register::{self, Rigid};
use crate::{Done, Event, Fit, PointcloudExt};
use glam::Vec3;
use iced::widget::{column, row, text};
use iced::{Element, Length, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use pointcloud_core::registration::{refine_point_to_plane, register_correspondences, IcpOptions};
use pointcloud_core::scene_transform::SceneTransform;
use pointcloud_core::LoadError;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many points of each cloud the fine fit is given.
pub const REFINE_POINTS: usize = 100_000;

/// How near to a click, in pixels, a point must lie to be picked.
pub const PICK_RADIUS: f32 = 14.0;

/// The turn and the shift that bring the moving point of each pair onto its fixed point, and how
/// far apart the pairs are left. At least three pairs that do not lie on one line.
pub fn fit_pairs(pairs: &[([f32; 3], [f32; 3])]) -> Result<(Rigid, Fit), String> {
    let both: Vec<([f64; 3], [f64; 3])> = pairs.iter().map(|(a, b)| (a.map(f64::from), b.map(f64::from))).collect();
    let fit = register_correspondences(&both).map_err(|e| e.to_string())?;
    let rigid = Rigid { rotation: fit.rotation, translation: fit.translation };
    Ok((rigid, Fit { rms: fit.rms_error, largest: fit.max_error, count: fit.correspondences, refined: false }))
}

/// The fine fit of `moving` to `fixed` (points of the two clouds in the scene), from where they lie:
/// the move that is still needed, and what is left between the surfaces (the root mean square and
/// what 95 % of the points stay within). `reach` is how far from a point of the fixed cloud a point
/// of the moving one may lie and still be matched with it.
pub fn refine_fit(fixed: &[[f64; 3]], moving: &[[f64; 3]], reach: f64, stop: &AtomicBool) -> Result<(Rigid, Fit), String> {
    let options = IcpOptions { max_distance: reach, ..IcpOptions::default() };
    let mut progress = |_: usize, _: f64| if stop.load(Ordering::Relaxed) { Err(LoadError::Cancelled) } else { Ok(()) };
    let result = refine_point_to_plane(fixed, moving, SceneTransform::default(), options, &mut progress).map_err(|e| e.to_string())?;
    let t = result.transform;
    if (t.scale - 1.0).abs() > 1e-9 {
        return Err("the fine fit changed the scale".to_string());
    }
    Ok((Rigid { rotation: t.rotation, translation: t.translation }, Fit { rms: result.rms, largest: result.p95, count: result.matched, refined: true }))
}

/// The reach of the fine fit for a cloud of which the points lie within `extent` metres: a fiftieth
/// of it, between 10 cm and 2 m.
pub fn reach_for(extent: f64) -> f64 {
    (extent / 50.0).clamp(0.1, 2.0)
}

/// Millimetres, as a figure to read.
fn millimetres(metres: f64) -> String {
    crate::document::millimetres_text(metres, 1)
}

#[easy_ext::ext(RegisterExt)]
pub impl App {
    /// Where the layers of the cloud of `file` lie among those of the scene.
    fn cloud_layers(&self, file: &Path) -> Option<Range<usize>> {
        self.models.iter().find(|e| e.model.path == file).map(|e| e.layers.clone())
    }

    /// The clouds open: their files.
    fn open_clouds(&self) -> Vec<std::path::PathBuf> {
        self.models.iter().filter(|e| e.model.layers.iter().any(|l| l.points)).map(|e| e.model.path.clone()).collect()
    }

    /// A click on the 3D view while pairs are picked: the point of the cloud that is next lies
    /// nearest to it. The first click of a pair is on the cloud that moves, the second on the cloud
    /// that stays.
    fn register_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let l = generated_language();
        let state = &self.cloud.register;
        let (Some(moving), Some(fixed)) = (state.moving.clone(), state.fixed.clone()) else {
            self.status = Status::Error(l.text("Kies eerst de wolk die beweegt en de wolk die blijft", "Choose the cloud that moves and the cloud that stays first").to_string());
            return;
        };
        let wanted = if state.pending.is_none() { moving } else { fixed };
        let (Some(scene), Some(range)) = (self.model.clone(), self.cloud_layers(&wanted)) else { return };
        let (width, height) = (width.max(1.0), height.max(1.0));
        let matrix = self.model_matrix();
        let view_proj = self.camera.view_proj(width / height) * matrix;
        let (shown, visible) = (self.shown(), self.visible.clone());
        let found = cloud_register::nearest_on_screen(
            &scene.layers,
            range,
            |layer, p| {
                if !visible.get(layer).copied().unwrap_or(true) || !shown(matrix.transform_point3(Vec3::from(p))) {
                    return None;
                }
                crate::points::on_screen(view_proj, (width, height), p)
            },
            [x, y],
            PICK_RADIUS,
        );
        let Some(point) = found else {
            self.status = Status::Error(l.text("Geen punt van die wolk dicht bij de klik", "No point of that cloud near the click").to_string());
            return;
        };
        let state = &mut self.cloud.register;
        match state.pending.take() {
            None => {
                state.pending = Some(point);
                self.status = Status::Loaded(l.text("Punt gekozen op de wolk die beweegt: kies nu hetzelfde punt op de wolk die blijft", "Point picked on the cloud that moves: now pick the same point on the cloud that stays").to_string());
            }
            Some(first) => {
                state.pairs.push((first, point));
                state.last = None;
                let n = state.pairs.len();
                self.status = Status::Loaded(l.text("Paar {n} gekozen", "Pair {n} picked").replace("{n}", &n.to_string()));
            }
        }
        self.refresh_register_marks();
    }

    /// Makes the marks of the pairs the 3D view draws.
    fn refresh_register_marks(&mut self) {
        let extent = self.model.as_ref().map_or(1.0, |m| m.bounds.radius() * 2.0);
        let size = cloud_register::mark_size(extent);
        let matrix = self.model_matrix();
        let world = |p: [f32; 3]| matrix.transform_point3(Vec3::from(p)).to_array();
        let state = &self.cloud.register;
        let (lines, names) = cloud_register::marks(&state.pairs, state.pending, size);
        let lines = lines.into_iter().map(|([a, b], color)| ([world(a), world(b)], color)).collect();
        let names = names.into_iter().map(|(name, at)| (name, world(at))).collect();
        self.cloud.register.drawn = lines;
        self.cloud.register.names = names;
        self.refresh_overlay();
    }

    /// Lays the moving cloud by `rigid` as one step of editing, and moves the pairs along.
    fn lay_over(&mut self, rigid: Rigid, fit: Fit) -> bool {
        let l = generated_language();
        let Some(range) = self.cloud.register.moving.clone().and_then(|f| self.cloud_layers(&f)) else { return false };
        let moved = self
            .edit_cloud(|layers, points| {
                std::mem::take(&mut points.painted).restore(layers);
                let target = crate::cloud_edit::Selection::of_range(&*layers, range);
                let n = points.edits.transform(layers, &target, &rigid);
                if !points.picked.is_empty() {
                    points.painted = points.picked.paint(layers, crate::PICKED);
                }
                n
            })
            .unwrap_or(0);
        if moved == 0 {
            return false;
        }
        let state = &mut self.cloud.register;
        for (moving, _) in &mut state.pairs {
            *moving = rigid.apply_f32(*moving);
        }
        state.pending = None;
        state.last = Some(fit);
        let said = if fit.refined {
            l.text("Fijn gepast: {n} punten, rest {rms} (95 % binnen {max})", "Fine fit: {n} points, {rms} left (95 % within {max})")
        } else {
            l.text("Wolk gelegd op {n} paren: rest {rms}, grootste {max}", "Cloud laid over by {n} pairs: {rms} left, largest {max}")
        };
        self.status = Status::Loaded(said.replace("{n}", &crate::grouped(fit.count as u64)).replace("{rms}", &millimetres(fit.rms)).replace("{max}", &millimetres(fit.largest)));
        self.refresh_register_marks();
        true
    }

    /// What the events of laying one cloud over another do.
    fn register_event(&mut self, event: Event) -> Task<Message> {
        let l = generated_language();
        match event {
            Event::RegisterRole(file, moving) => {
                let state = &mut self.cloud.register;
                let (this, other) = if moving { (&mut state.moving, &mut state.fixed) } else { (&mut state.fixed, &mut state.moving) };
                if other.as_ref() == Some(&file) {
                    *other = None;
                }
                *this = if this.as_ref() == Some(&file) { None } else { Some(file) };
                state.pairs.clear();
                state.pending = None;
                state.last = None;
                if state.moving.is_none() || state.fixed.is_none() {
                    state.picking = false;
                }
                self.refresh_register_marks();
            }
            Event::RegisterPicking => {
                let state = &mut self.cloud.register;
                state.picking = !state.picking && state.moving.is_some() && state.fixed.is_some();
                state.pending = None;
                self.refresh_register_marks();
            }
            Event::RegisterDelete(i) => {
                let state = &mut self.cloud.register;
                if i < state.pairs.len() {
                    state.pairs.remove(i);
                    state.last = None;
                }
                self.refresh_register_marks();
            }
            Event::RegisterClear => {
                let state = &mut self.cloud.register;
                state.pairs.clear();
                state.pending = None;
                state.last = None;
                self.refresh_register_marks();
            }
            Event::RegisterApply => match fit_pairs(&self.cloud.register.pairs) {
                Ok((rigid, fit)) => {
                    self.lay_over(rigid, fit);
                }
                Err(e) => self.status = Status::Error(e),
            },
            Event::RegisterRefine => {
                if self.meshing {
                    return Task::none();
                }
                let state = &self.cloud.register;
                let (Some(moving), Some(fixed)) = (state.moving.as_ref().and_then(|f| self.cloud_layers(f)), state.fixed.as_ref().and_then(|f| self.cloud_layers(f))) else {
                    self.status = Status::Error(l.text("Kies eerst de wolk die beweegt en de wolk die blijft", "Choose the cloud that moves and the cloud that stays first").to_string());
                    return Task::none();
                };
                let Some(scene) = self.model.clone() else { return Task::none() };
                let moving = cloud_register::sample(&scene.layers, moving, REFINE_POINTS);
                let fixed = cloud_register::sample(&scene.layers, fixed, REFINE_POINTS);
                let reach = reach_for(f64::from(scene.bounds.radius()) * 2.0);
                return self.cloud_job(l.text("Fijn passen op de vlakken…", "Fitting by the surfaces…").to_string(), move |stop| {
                    refine_fit(&fixed, &moving, reach, stop).map(|(rigid, fit)| Done::Refined(rigid, fit))
                });
            }
            _ => {}
        }
        Task::none()
    }

    /// The fine fit came back: it is laid over as one more step.
    fn register_done(&mut self, rigid: Rigid, fit: Fit) {
        let l = generated_language();
        if !self.lay_over(rigid, fit) {
            self.status = Status::Error(l.text("De wolk die beweegt is niet meer open", "The cloud that moves is no longer open").to_string());
        }
    }

    /// Laying one cloud over another in the right pane: which cloud moves and which stays, the pairs
    /// picked (each to be taken out), the fit and what it leaves, and the fine fit.
    fn register_card(&self, look: Look, l: Language) -> Element<'_, Message> {
        let go = |e: Event| Message::Pointcloud(e);
        let state = &self.cloud.register;
        let clouds = self.open_clouds();
        let mut card = column![w::mono_label(look, l.text("Wolken over elkaar leggen", "Lay clouds over each other"))].spacing(6);
        if clouds.len() < 2 {
            return card
                .push(w::secondary(look, l.text("Open twee wolken om de ene over de andere te leggen.", "Open two clouds to lay one over the other.")))
                .width(Length::Fill)
                .into();
        }
        card = card.push(w::secondary(
            look,
            l.text(
                "Kies welke wolk beweegt en welke blijft. Kies daarna paren: hetzelfde punt op beide wolken, vanaf drie paren is de wolk te leggen.",
                "Choose which cloud moves and which stays. Then pick pairs: the same point on both clouds; from three pairs the cloud can be laid over.",
            ),
        ));
        for file in clouds.into_iter().take(8) {
            let name = crate::file_name(&file);
            let moving = state.moving.as_ref() == Some(&file);
            let fixed = state.fixed.as_ref() == Some(&file);
            card = card.push(
                row![
                    text(name).size(look.text.body).width(Length::Fill),
                    w::button(look, l.text("Beweegt", "Moves"), if moving { K::Secondary } else { K::Quiet }, D::Compact, None, Some(go(Event::RegisterRole(file.clone(), true)))),
                    w::button(look, l.text("Blijft", "Stays"), if fixed { K::Secondary } else { K::Quiet }, D::Compact, None, Some(go(Event::RegisterRole(file, false)))),
                ]
                .spacing(4),
            );
        }
        let ready = state.moving.is_some() && state.fixed.is_some();
        card = card.push(w::button(look, l.text("Punten van paren kiezen", "Pick the points of pairs"), if state.picking { K::Secondary } else { K::Quiet }, D::Compact, None, ready.then(|| go(Event::RegisterPicking))));
        if state.picking {
            card = card.push(w::secondary(
                look,
                if state.pending.is_none() {
                    l.text("Klik op een punt van de wolk die beweegt.", "Click a point of the cloud that moves.")
                } else {
                    l.text("Klik op hetzelfde punt van de wolk die blijft.", "Click the same point of the cloud that stays.")
                },
            ));
        }
        for (i, (a, b)) in state.pairs.iter().enumerate() {
            let apart = Vec3::from(*a).distance(Vec3::from(*b)) as f64;
            let label = l.text("Paar {i}: {d} uit elkaar", "Pair {i}: {d} apart").replace("{i}", &(i + 1).to_string()).replace("{d}", &crate::document::metres_text(apart, 3));
            card = card.push(row![text(label).size(look.text.body).width(Length::Fill), w::button(look, l.text("Verwijderen", "Delete"), K::Danger, D::Compact, None, Some(go(Event::RegisterDelete(i))))].spacing(4));
        }
        let enough = state.pairs.len() >= 3;
        let busy = self.meshing;
        card = card.push(
            row![
                w::button(look, l.text("Wolk leggen", "Lay the cloud over"), K::Secondary, D::Compact, None, (enough && ready).then(|| go(Event::RegisterApply))),
                w::button(look, l.text("Paren wissen", "Clear the pairs"), K::Quiet, D::Compact, None, (!state.pairs.is_empty()).then(|| go(Event::RegisterClear))),
            ]
            .spacing(4),
        );
        if !enough {
            card = card.push(w::secondary(look, l.text("Het leggen vraagt minstens drie paren.", "Laying over needs at least three pairs.")));
        }
        if let Some(fit) = state.last {
            let said = if fit.refined {
                l.text("Na de fijne pasvorm: rest {rms}, 95 % binnen {max}, {n} punten gepast", "After the fine fit: {rms} left, 95 % within {max}, {n} points matched")
            } else {
                l.text("Na het leggen: rest {rms}, grootste {max}, {n} paren", "After laying over: {rms} left, largest {max}, {n} pairs")
            };
            card = card.push(w::secondary(look, said.replace("{rms}", &millimetres(fit.rms)).replace("{max}", &millimetres(fit.largest)).replace("{n}", &crate::grouped(fit.count as u64))));
        }
        card = card.push(w::button(look, l.text("ICP verfijnen", "Refine with ICP"), K::Secondary, D::Compact, None, (ready && !busy).then(|| go(Event::RegisterRefine))));
        card = card.push(w::secondary(
            look,
            l.text(
                "Leg de wolk eerst op paren; verfijnen past daarna de vlakken van beide wolken op elkaar. Ctrl+Z maakt de laatste stap ongedaan. Het bestand blijft ongemoeid.",
                "Lay the cloud over by pairs first; refining then fits the surfaces of both clouds to each other. Ctrl+Z takes the last step back. The file is left as it is.",
            ),
        ));
        card.width(Length::Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The turn about z by `degrees` and the shift `by`.
    fn rigid(degrees: f64, by: [f64; 3]) -> Rigid {
        let (s, c) = degrees.to_radians().sin_cos();
        Rigid { rotation: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]], translation: by }
    }

    /// Points of a room corner: a floor and two walls, each a grid.
    fn corner() -> Vec<[f64; 3]> {
        let mut points = Vec::new();
        for i in 0..20 {
            for j in 0..20 {
                let (a, b) = (f64::from(i) * 0.2, f64::from(j) * 0.2);
                points.push([a, b, 0.0]);
                points.push([a, 0.0, b]);
                points.push([0.0, a, b]);
            }
        }
        points
    }

    #[test]
    fn four_pairs_of_a_known_move_are_fitted_back_with_nothing_left() {
        let by = rigid(30.0, [4.0, -2.0, 0.5]);
        let fixed: Vec<[f32; 3]> = vec![[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [0.0, 2.0, 0.0], [1.0, 1.0, 2.0]];
        // the moving cloud saw the same points where the inverse of the move puts them
        let inverse = Rigid { rotation: std::array::from_fn(|i| std::array::from_fn(|j| by.rotation[j][i])), translation: [0.0; 3] };
        let back = |p: [f32; 3]| {
            let shifted: [f64; 3] = std::array::from_fn(|k| f64::from(p[k]) - by.translation[k]);
            inverse.apply(shifted).map(|v| v as f32)
        };
        let pairs: Vec<_> = fixed.iter().map(|&f| (back(f), f)).collect();
        let (found, fit) = fit_pairs(&pairs).unwrap();
        assert!(fit.rms < 1e-4 && fit.largest < 1e-4, "{fit:?}");
        assert_eq!(fit.count, 4);
        for (moving, fixed) in &pairs {
            let at = found.apply_f32(*moving);
            assert!((0..3).all(|k| (at[k] - fixed[k]).abs() < 1e-3), "{at:?} {fixed:?}");
        }
    }

    #[test]
    fn pairs_that_do_not_agree_leave_a_residual_and_two_pairs_are_refused() {
        let mut pairs = vec![([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]), ([2.0, 0.0, 0.0], [2.0, 0.0, 0.0]), ([0.0, 2.0, 0.0], [0.0, 2.0, 0.0]), ([0.0, 0.0, 2.0], [0.0, 0.0, 2.0])];
        pairs[3].1 = [0.0, 0.0, 2.1];
        let (_, fit) = fit_pairs(&pairs).unwrap();
        assert!(fit.rms > 0.005 && fit.largest >= fit.rms, "{fit:?}");
        assert!(fit_pairs(&pairs[..2]).is_err());
    }

    #[test]
    fn the_fine_fit_brings_a_cloud_that_lies_a_little_off_back_onto_the_other() {
        let fixed = corner();
        let off = rigid(1.0, [0.04, -0.03, 0.02]);
        let moving: Vec<[f64; 3]> = fixed.iter().map(|&p| off.apply(p)).collect();
        let stop = AtomicBool::new(false);
        let (found, fit) = refine_fit(&fixed, &moving, reach_for(4.0), &stop).unwrap();
        assert!(fit.refined && fit.rms < 0.005, "{fit:?}");
        // the move found takes the moving points back to where they were
        let worst = fixed.iter().zip(&moving).map(|(f, m)| found.apply(*m).iter().zip(f).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt()).fold(0.0, f64::max);
        assert!(worst < 0.03, "{worst}");
        // stopped, it gives nothing
        stop.store(true, Ordering::Relaxed);
        assert!(refine_fit(&fixed, &moving, 0.1, &stop).is_err());
    }

    #[test]
    fn the_reach_grows_with_the_cloud_within_limits() {
        assert_eq!(reach_for(1.0), 0.1);
        assert_eq!(reach_for(50.0), 1.0);
        assert_eq!(reach_for(10_000.0), 2.0);
    }
}
