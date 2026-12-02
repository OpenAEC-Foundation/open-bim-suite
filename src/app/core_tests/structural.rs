#![allow(unused_imports)]
use suite_app::app::common::structural::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::loaders;
use crate::viewport::Navigate;
use crate::structural::display::Marks;
use glam::Vec3;
use std::path::PathBuf;
use std::sync::Arc;
use web_time::Instant;

pub mod tests {
    use super::*;

    fn portal() -> App {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("crates/bim-structural/tests/fixtures/portal_frame.samjson");
        let mut app = App::default();
        app.viewport_size = (800.0, 600.0);
        app.set_model(Arc::new(loaders::load(&path).expect("portal frame")));
        app
    }

    /// Viewport point of display point `p` (model space) as the app draws it now.
    fn screen(app: &App, p: [f32; 3]) -> (f32, f32) {
        let (w, h) = app.viewport_size;
        let c = app.camera.view_proj(w / h) * app.model_matrix() * Vec3::from(p).extend(1.0);
        ((c.x / c.w + 1.0) * 0.5 * w, (1.0 - c.y / c.w) * 0.5 * h)
    }

    /// The camera has rested long enough for the hover.
    fn rest(app: &mut App) {
        app.structural.camera_seen = Some((app.camera, Instant::now() - HOVER_REST * 2));
    }

    /// Hovers (x, y); a grid the hover starts building is built here and handed back, as its task
    /// would.
    fn hover(app: &mut App, x: f32, y: f32) {
        let (w, h) = app.viewport_size;
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: w, height: h }));
        if let Some(key) = app.structural.building.clone() {
            let grid = key.scene().grid();
            let _ = app.update(Message::StructuralGrid(Some(Arc::new((key, grid)))));
        }
    }

    /// Hiding a model of a combined set, or every layer, hides its structural objects: not drawn
    /// (the renderer draws the shown ranges) and not picked.
    #[test]
    fn hidden_models_hide_their_structural_objects() {
        let mut app = portal();
        app.add_model(Arc::new(crate::bench::synthetic(4)));
        assert_eq!(app.models.len(), 2);
        let display = app.model.as_ref().unwrap().structural_display.clone().unwrap();
        let (w, h) = app.viewport_size;
        let g = 0;
        let (x, y) = screen(&app, display.glyphs[g].pos);
        let node = display.items[display.glyph_item[g] as usize].element;
        assert!(app.structural.shown_marks.is_none());
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        assert_eq!(app.structural.selected, vec![node]);
        // the analysis model is the first of the list
        let _ = app.update(Message::ModelVisible(0, false));
        assert_eq!(app.structural.shown_marks.as_deref(), Some(&Marks::default()), "nothing of it drawn");
        assert!(app.structural.selected.is_empty());
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        assert!(app.structural.selected.is_empty(), "not picked while hidden");
        rest(&mut app);
        hover(&mut app, x, y);
        assert_eq!(app.structural.hovered, None);
        // the other model hidden instead: the analysis model is back
        let _ = app.update(Message::ModelVisible(0, true));
        let _ = app.update(Message::ModelVisible(1, false));
        assert!(app.structural.shown_marks.is_none());
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        assert_eq!(app.structural.selected, vec![node]);
        // hide all, show all
        let _ = app.update(Message::AllLayers(false));
        assert_eq!(app.structural.shown_marks.as_deref(), Some(&Marks::default()));
        assert!(app.structural.selected.is_empty());
        let _ = app.update(Message::AllLayers(true));
        assert!(app.structural.shown_marks.is_none());
        // a model of only structural objects: hide all hides them
        let mut app = portal();
        let (x, y) = screen(&app, display.glyphs[g].pos);
        assert!(app.pick_structural(x, y, w, h, None).is_some());
        let _ = app.update(Message::AllLayers(false));
        assert!(app.pick_structural(x, y, w, h, None).is_none());
        let _ = app.update(Message::AllLayers(true));
        assert!(app.structural.shown_marks.is_none());
    }
}
