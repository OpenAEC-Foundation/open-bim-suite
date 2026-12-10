//! Frames of the opened files: selecting the windows, doors and curtain walls, and taking them
//! over as a model of their own beside the files they came from.

use crate::app::{App, Status};
use crate::model::{ElementKey, Model};
use crate::selection::Pickable;
use std::sync::Arc;
use suite_domain::scene::frame_candidate::{frames_model, FrameCandidate};
use suite_domain::scene::frame_filter::{said_of, FrameFilter};

/// The format of a model of frames taken over; its elements are not taken over again.
const FRAMES: &str = "frames";

impl App {
    /// The opened files with their place among the models, the frames model left out.
    fn frame_sources(&self) -> Vec<(u32, Arc<Model>)> {
        let files: Vec<(u32, Arc<Model>)> = if self.models.is_empty() {
            self.model.iter().map(|m| (0, m.clone())).collect()
        } else {
            self.models.iter().enumerate().map(|(i, entry)| (i as u32, entry.model.clone())).collect()
        };
        files.into_iter().filter(|(_, m)| m.format != FRAMES).collect()
    }

    /// The frames `filter` takes, as the scene numbers them, each with what to say of it and the
    /// frame it makes where it is shown.
    fn frames_found(&self, filter: &FrameFilter) -> Vec<(u64, FrameCandidate, Vec<(String, String)>)> {
        let Some(scene) = self.model.clone() else { return Vec::new() };
        let mut out = Vec::new();
        for (index, file) in self.frame_sources() {
            for found in filter.find(&file) {
                let Some(shown) = scene.element_with_key(ElementKey { model: index, source: found.id }) else { continue };
                // measured where it is shown: a file may have been moved or turned
                let Some(frame) = scene.frame_candidate(shown, None) else { continue };
                out.push((shown, frame, said_of(&found, &file, &file.file_name())));
            }
        }
        out
    }

    /// Selects the windows, doors and curtain walls of the opened files.
    pub(in crate::app) fn select_frames(&mut self) {
        let found = self.frames_found(&FrameFilter::default());
        self.sel.clear();
        self.sel.extend(found.iter().map(|f| Pickable::Element(f.0)));
        self.selection_changed();
        self.status = Status::Loaded(format!("{} frames selected", found.len()));
    }

    /// Takes the frames over as a model of their own: those of the selection, or with nothing
    /// selected every window, door and curtain wall. The new frames are left selected.
    pub(in crate::app) fn take_frames_over(&mut self) {
        let mut found = self.frames_found(&FrameFilter::default());
        let picked: std::collections::HashSet<u64> = self.sel.items().iter().filter_map(|i| if let Pickable::Element(id) = i { Some(*id) } else { None }).collect();
        if !picked.is_empty() {
            found.retain(|f| picked.contains(&f.0));
        }
        if found.is_empty() {
            self.status = Status::Error("No windows, doors or curtain walls to take over".into());
            return;
        }
        let ids: Vec<u64> = found.iter().map(|f| f.0).collect();
        self.add_model(Arc::new(frames_model("Frames", &found)));
        let (Some(scene), Some(index)) = (self.model.clone(), self.models.len().checked_sub(1)) else { return };
        self.sel.clear();
        self.sel.extend(ids.iter().filter_map(|id| scene.element_with_key(ElementKey { model: index as u32, source: *id })).map(Pickable::Element));
        self.selection_changed();
        self.status = Status::Loaded(format!("{} frames taken over", ids.len()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layer;

    /// A box along x of `size` (width, depth, height) with its lower corner at `at`.
    fn boxed(layer: &mut Layer, id: u64, at: [f32; 3], size: [f32; 3], class: &str) {
        let base = layer.vertex_count() as u32;
        let first = layer.indices.len() as u32;
        for i in 0..8u32 {
            layer.positions.extend([at[0] + size[0] * (i & 1) as f32, at[1] + size[1] * ((i >> 1) & 1) as f32, at[2] + size[2] * ((i >> 2) & 1) as f32]);
        }
        const QUADS: [[u32; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        for q in QUADS {
            layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i| base + i));
        }
        layer.elements.push((id, first, 36));
        layer.props.push((id, serde_json::json!({"IfcType": class, "Name": format!("{class} {id}")}).to_string()));
    }

    fn building() -> Arc<Model> {
        let mut layer = Layer { name: "Building".into(), ..Layer::default() };
        boxed(&mut layer, 1, [1.0, 0.0, 0.9], [1.2, 0.1, 1.5], "IfcWindow");
        boxed(&mut layer, 2, [4.0, 0.0, 0.9], [2.4, 0.1, 1.5], "IfcWindow");
        boxed(&mut layer, 3, [8.0, 0.0, 0.0], [0.93, 0.1, 2.315], "IfcDoor");
        boxed(&mut layer, 4, [0.0, 0.1, 0.0], [10.0, 0.3, 3.0], "IfcWall");
        Arc::new(Model::new("building.ifc".into(), "IFC", vec![layer]))
    }

    fn selected(app: &App) -> Vec<u64> {
        app.sel.items().iter().filter_map(|i| if let Pickable::Element(id) = i { Some(*id) } else { None }).collect()
    }

    #[test]
    fn selects_the_frames_and_leaves_the_wall() {
        let mut app = App::default();
        app.set_model(building());
        app.select_frames();
        assert_eq!(selected(&app), [1, 2, 3]);
    }

    #[test]
    fn takes_every_frame_over_as_a_model_of_its_own_and_not_twice() {
        let mut app = App::default();
        app.set_model(building());
        app.take_frames_over();
        assert_eq!(app.models.len(), 2);
        let frames = app.models[1].model.clone();
        assert_eq!(frames.format, FRAMES);
        assert_eq!(frames.layers[0].elements.len(), 3);
        let window = frames.frame_candidate(1, None).unwrap();
        assert!((window.width - 1.2).abs() < 1e-4 && (window.height - 1.5).abs() < 1e-4, "{window:?}");
        assert_eq!(selected(&app).len(), 3, "the new frames are selected");
        // the frames model is not a source of frames itself
        app.sel.clear();
        app.select_frames();
        assert_eq!(selected(&app).len(), 3);
    }

    #[test]
    fn takes_only_the_selected_frames_over() {
        let mut app = App::default();
        app.set_model(building());
        app.sel.extend([Pickable::Element(3), Pickable::Element(4)]);
        app.take_frames_over();
        let frames = app.models[1].model.clone();
        assert_eq!(frames.layers[0].elements.len(), 1, "the door; a wall is no frame");
        let door = frames.frame_candidate(3, None).unwrap();
        assert!((door.width - 0.93).abs() < 1e-4, "{door:?}");
    }

    #[test]
    fn says_so_when_there_is_nothing_to_take_over() {
        let mut app = App::default();
        let mut layer = Layer { name: "Walls".into(), ..Layer::default() };
        boxed(&mut layer, 4, [0.0, 0.0, 0.0], [10.0, 0.3, 3.0], "IfcWall");
        app.set_model(Arc::new(Model::new("walls.ifc".into(), "IFC", vec![layer])));
        app.take_frames_over();
        assert!(app.models.len() <= 1);
        assert!(matches!(app.status, Status::Error(_)));
    }
}
