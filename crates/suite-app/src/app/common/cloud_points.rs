//! The points of a cloud in the scene, edited in place: picking, deleting, moving and scaling
//! (see [`crate::cloud_edit`]). The steps go with what is shown in the view's own undo: Ctrl+Z
//! takes back the last of them in the order they were made with hiding and showing.

use crate::app::App;

/// The colour the picked points show in (the selection amber).
pub const PICKED: [u8; 3] = [217, 119, 6];

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use crate::{
    app::kinds::pointcloud::base::Points,
    cloud_edit::Made,
    cloud_register,
    explode::ExplodeIndex,
    model::{Bounds, Layer, Model},
};
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use glam::{DVec3, Vec3};
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use std::sync::Arc;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use std::path::PathBuf;

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl App {
    /// How many steps on the points have been taken: what the view's undo keeps.
    pub fn cloud_steps(&self) -> usize {
        self.cloud.points.edits.applied()
    }

    /// Whether a drag over the 3D view picks points: the tool is on and the scene holds points.
    pub fn cloud_picking(&self) -> bool {
        self.cloud.points.picking && self.model.as_ref().is_some_and(|m| m.layers.iter().any(|l| l.points))
    }

    /// Whether a click on the 3D view picks a point of a pair for laying one cloud over another.
    pub fn cloud_registering(&self) -> bool {
        self.cloud.register.picking && self.models.iter().filter(|e| e.model.layers.iter().any(|l| l.points)).count() > 1
    }

    /// Runs `edit` on the layers of the scene and draws them again; the camera, the section and
    /// what is hidden stay. The points are made again with a new id, so the graphics card takes
    /// them up. What was done to them is done to the open model they came from as well, so that
    /// a scene built again (a model added or moved) shows them as they are. `None` when there is
    /// no scene.
    pub fn edit_cloud<R>(&mut self, edit: impl FnOnce(&mut [Layer], &mut Points) -> R) -> Option<R> {
        let mut scene = self.model.take()?;
        // when the one open model is the scene itself, let go of its second hold on the points,
        // so that editing does not copy them
        let single = self.models.len() == 1 && self.models[0].model.id == scene.id;
        if single {
            self.models[0].model = Arc::new(crate::model::Model::new(std::path::PathBuf::new(), "", Vec::new()));
        }
        let mut points = std::mem::take(&mut self.cloud.points);
        let model = Arc::make_mut(&mut scene);
        let result = model.layers.edit_slice(|layers| edit(layers, &mut points));
        model.id = crate::model::fresh_id();
        let mut bounds = Bounds::empty();
        for p in model.layers.iter().flat_map(|l| l.positions.chunks_exact(3)) {
            bounds.extend([p[0], p[1], p[2]]);
        }
        if bounds.is_valid() {
            model.bounds = bounds;
        }
        let made = points.edits.take_made();
        if single {
            // the model has the colours of its file, not that of the points picked
            self.models[0].model = if points.painted.is_empty() {
                scene.clone()
            } else {
                let mut own = (*scene).clone();
                points.painted.take_off(&mut own.layers);
                Arc::new(own)
            };
        } else {
            self.edit_sources(&made, &scene);
        }
        self.cloud.points = points;
        self.explode_index = Some(Arc::new(ExplodeIndex::new(&scene)));
        self.model = Some(scene);
        self.update_units();
        self.refresh_surface_patterns();
        self.refresh_finishes();
        self.retag_read_labels();
        self.pairs_follow(&made);
        Some(result)
    }

    /// Does the steps `made` in the scene to the open models the points came from, each in its own
    /// coordinates: a scene of several models draws a model turned about its zero point and moved.
    fn edit_sources(&mut self, made: &[Made], scene: &Model) {
        let mut first = 0;
        for entry in &mut self.models {
            let shift = scene.origins.get(first).map(|o| o.shift);
            first += entry.model.origins.len().max(1);
            if entry.layers.len() != entry.model.layers.len() || !made.iter().any(|m| m.touches(&entry.layers)) {
                continue;
            }
            let zero = entry.model.origins.first().map_or(DVec3::ZERO, |o| o.shift);
            let by = shift.map_or(DVec3::ZERO, |s| s - zero);
            let turned = entry.placed.turned;
            let (sin, cos) = turned.to_radians().sin_cos();
            let back = |p: [f32; 3]| {
                if by == DVec3::ZERO && turned == 0.0 {
                    return p;
                }
                let p = DVec3::from_array(p.map(f64::from)) - by - zero;
                (DVec3::new(p.x * cos + p.y * sin, p.y * cos - p.x * sin, p.z) + zero).as_vec3().to_array()
            };
            let model = Arc::make_mut(&mut entry.model);
            for step in made {
                step.repeat(&mut model.layers, &entry.layers, back);
            }
            if let Some(bounds) = bounds_of(model) {
                model.bounds = bounds;
            }
        }
    }

    /// The points of the pairs picked for laying one cloud over another go along with the points
    /// of the cloud they mark; what the last fit left between them no longer holds.
    fn pairs_follow(&mut self, made: &[Made]) {
        let layers = |file: &Option<PathBuf>| self.models.iter().find(|e| Some(&e.model.path) == file.as_ref()).map(|e| e.layers.clone());
        let (moving, fixed) = (layers(&self.cloud.register.moving), layers(&self.cloud.register.fixed));
        let state = &mut self.cloud.register;
        let mut followed = false;
        for step in made {
            let mut follow = |range: &Option<std::ops::Range<usize>>, at: &mut [f32; 3]| {
                if let Some(to) = range.as_ref().and_then(|r| step.moved(r, *at)) {
                    *at = to;
                    followed = true;
                }
            };
            for (a, b) in &mut state.pairs {
                follow(&moving, a);
                follow(&fixed, b);
            }
            if let Some(at) = &mut state.pending {
                follow(&moving, at);
            }
        }
        if followed {
            state.last = None;
            self.refresh_register_marks();
        }
    }

    /// Makes the marks of the pairs the 3D view draws.
    pub fn refresh_register_marks(&mut self) {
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

    /// The scene is another one than `before`: what was picked is let go, and the steps and the
    /// pairs stay only when every cloud of before still lies where it lay. A new file, a cloud
    /// moved to another place or one closed before it end them: they would change other points.
    pub(in crate::app) fn settle_cloud(&mut self, before: Option<&Model>) {
        let points = &mut self.cloud.points;
        points.picked = Default::default();
        points.painted = Default::default();
        let register = &self.cloud.register;
        let anything = points.edits.can_undo() || points.edits.can_redo() || !register.pairs.is_empty() || register.pending.is_some();
        if !anything || before.zip(self.model.as_deref()).is_some_and(|(before, now)| same_clouds(before, now)) {
            return;
        }
        points.edits.let_go();
        self.let_pairs_go();
    }

    fn let_pairs_go(&mut self) {
        let state = &mut self.cloud.register;
        state.pairs.clear();
        state.pending = None;
        state.last = None;
        let open = |file: &Option<PathBuf>| self.models.iter().any(|e| Some(&e.model.path) == file.as_ref());
        if !open(&state.moving) || !open(&state.fixed) {
            state.picking = false;
        }
        self.refresh_register_marks();
    }

    /// Puts `layers`, points read again from the cloud's index, in the place of the layers of the
    /// model of `file`: its place and turn stay. The steps taken on the old points are let go (they
    /// could not be taken back on these). `false` when no model has that file.
    pub fn replace_cloud_layers(&mut self, file: &std::path::Path, layers: Vec<Layer>) -> bool {
        let Some(i) = self.models.iter().position(|e| e.model.path == file) else { return false };
        // pairs picked on clouds nothing was done to still mark the same places
        let pairs = (self.cloud.points.edits.applied() == 0).then(|| self.cloud.register.clone());
        let mut model = (*self.models[i].model).clone();
        model.layers = layers.into();
        model.id = crate::model::fresh_id();
        if let Some(bounds) = bounds_of(&model) {
            model.bounds = bounds;
        }
        self.replace_model(i, Arc::new(model));
        self.cloud.points = Points::default();
        if let Some(pairs) = pairs {
            self.cloud.register = pairs;
            self.refresh_register_marks();
        }
        true
    }

    /// Shows the points as they stood after `steps` steps: what the view's undo went back or
    /// forward to. What was picked is let go.
    pub fn cloud_goto(&mut self, steps: usize) {
        if self.cloud.points.edits.applied() == steps {
            return;
        }
        self.edit_cloud(|layers, points| {
            std::mem::take(&mut points.painted).restore(layers);
            points.edits.goto(layers, steps);
            points.picked = Default::default();
        });
        // what the step was said to have done no longer holds
        self.status = crate::app::Status::Ready;
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
fn bounds_of(model: &Model) -> Option<Bounds> {
    let mut bounds = Bounds::empty();
    for p in model.layers.iter().flat_map(|l| l.positions.chunks_exact(3)) {
        bounds.extend([p[0], p[1], p[2]]);
    }
    bounds.is_valid().then_some(bounds)
}

/// Whether every layer of points of `before` is in `now` at the same place among the layers, with
/// its points where they were (but for the rounding of a model that is placed again).
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
fn same_clouds(before: &Model, now: &Model) -> bool {
    let near = |a: &f32, b: &f32| (a - b).abs() <= 1e-3_f32.max(a.abs() * 4.0 * f32::EPSILON);
    before.layers.iter().enumerate().filter(|(_, layer)| layer.points).all(|(i, was)| {
        now.layers.get(i).is_some_and(|is| is.points && is.positions.len() == was.positions.len() && was.positions.iter().zip(&is.positions).all(|(a, b)| near(a, b)))
    })
}

#[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
impl App {
    pub(in crate::app) fn settle_cloud(&mut self, _before: Option<&crate::model::Model>) {}

    pub fn cloud_steps(&self) -> usize {
        0
    }

    pub fn cloud_picking(&self) -> bool {
        false
    }

    pub fn cloud_registering(&self) -> bool {
        false
    }

    pub fn cloud_goto(&mut self, _steps: usize) {}
}
