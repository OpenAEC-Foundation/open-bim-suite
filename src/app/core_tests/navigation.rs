#![allow(unused_imports)]
use suite_app::app::common::navigation::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{face_at, App};
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use iced::widget::canvas::{self, Frame, Path};
use iced::{mouse, Color, Point, Rectangle};
use web_time::{Duration, Instant};

use crate::model::{Layer, Model};
use crate::viewport::camera::ViewPreset;
use crate::viewport::Navigate;
use crate::app::{MenuItem, Message};
use std::sync::Arc;

pub mod tests {
    use super::*;

    /// A floor of 100 × 100 m at z = 2, seen from above in a viewport of 1000 × 800.
    fn floor() -> App {
        let layer = Layer {
            name: "Floors".into(),
            positions: vec![-50.0, -50.0, 2.0, 50.0, -50.0, 2.0, 50.0, 50.0, 2.0, -50.0, 50.0, 2.0],
            indices: vec![0, 1, 2, 0, 2, 3],
            elements: vec![(1, 0, 6)],
            ..Layer::default()
        };
        let mut app = App::default();
        app.set_model(Arc::new(Model::new("floor.obj".into(), "OBJ", vec![layer])));
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(ViewPreset::Top);
        app.fit();
        app
    }

    #[test]
    fn a_flat_drawing_is_a_sheet_to_grab_white_space_and_all() {
        // a floor at z = 2, and beside it a plan of four lines at z = 0
        let mut app = floor();
        let plan = Layer {
            name: "Plan".into(),
            positions: vec![60.0, -40.0, 0.0, 140.0, -40.0, 0.0, 140.0, 40.0, 0.0, 60.0, 40.0, 0.0, 60.0, -40.0, 0.0],
            lines: vec![0, 1, 1, 2, 2, 3, 3, 4],
            ..Layer::default()
        };
        let mut model = (**app.model.as_ref().unwrap()).clone();
        model.layers.push(plan);
        app.set_model(Arc::new(model));
        app.camera.set_preset(ViewPreset::Top);
        app.fit();
        // between the plan's lines, nothing is drawn: the sheet is grabbed at its height
        let (x, y) = app.on_screen(glam::DVec3::new(100.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Grab { x, y, width: 1000.0, height: 800.0, orbit: true }));
        let pivot = app.nav.pivot.unwrap();
        assert!(pivot.z.abs() < 1e-3 && (pivot.x - 100.0).abs() < 0.5, "{pivot}");
        // hidden, it is grabbed no more
        let _ = app.update(Message::Navigate(Navigate::Release));
        let _ = app.update(Message::Layer(1, false));
        let _ = app.update(Message::Navigate(Navigate::Grab { x, y, width: 1000.0, height: 800.0, orbit: true }));
        assert!(app.nav.pivot.unwrap().z.abs() > 1e-3 || (app.nav.pivot.unwrap().x - 100.0).abs() > 0.5);
    }
}
