//! The points of a cloud in the scene, edited in place: picking, deleting, moving and scaling
//! (see [`crate::cloud_edit`]). The steps go with what is shown in the view's own undo: Ctrl+Z
//! takes back the last of them in the order they were made with hiding and showing.

use crate::app::App;
use crate::explode::ExplodeIndex;
use crate::model::{Bounds, Layer};
use std::sync::Arc;

/// The colour the picked points show in (the selection amber).
pub const PICKED: [u8; 3] = [217, 119, 6];

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use crate::app::kinds::pointcloud::base::Points;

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
    /// them up. `None` when there is no scene.
    pub fn edit_cloud<R>(&mut self, edit: impl FnOnce(&mut [Layer], &mut Points) -> R) -> Option<R> {
        let mut scene = self.model.take()?;
        // when the one open model is the scene itself, let go of its second hold on the points,
        // so that editing does not copy them
        let single = self.models.len() == 1 && Arc::ptr_eq(&self.models[0].model, &scene);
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
        if single {
            self.models[0].model = scene.clone();
        }
        self.cloud.points = points;
        self.explode_index = Some(Arc::new(ExplodeIndex::new(&scene)));
        self.model = Some(scene);
        self.update_units();
        self.refresh_surface_patterns();
        self.retag_read_labels();
        Some(result)
    }

    /// Puts `layers`, points read again from the cloud's index, in the place of the layers of the
    /// model of `file`: its place and turn stay. The steps taken on the old points are let go (they
    /// could not be taken back on these). `false` when no model has that file.
    pub fn replace_cloud_layers(&mut self, file: &std::path::Path, layers: Vec<Layer>) -> bool {
        let Some(i) = self.models.iter().position(|e| e.model.path == file) else { return false };
        let mut model = (*self.models[i].model).clone();
        model.layers = layers.into();
        model.id = crate::model::fresh_id();
        let mut bounds = Bounds::empty();
        for p in model.layers.iter().flat_map(|l| l.positions.chunks_exact(3)) {
            bounds.extend([p[0], p[1], p[2]]);
        }
        if bounds.is_valid() {
            model.bounds = bounds;
        }
        self.replace_model(i, Arc::new(model));
        self.cloud.points = Points::default();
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

#[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
impl App {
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
