//! The editing of the points of a cloud, through the messages the ribbon, the right pane and the
//! 3D view send.
#![allow(dead_code)]
use crate::app::pointcloud::points::on_screen;
use crate::app::pointcloud::{Event, Pick, Typed};
use crate::app::{App, Message};
use crate::model::{Layer, Model};
use crate::viewport::camera::ViewPreset;
use crate::viewport::Navigate;
use std::sync::Arc;

const SIZE: (f32, f32) = (800.0, 600.0);

/// A row of ten ground points along x at y = 0, and a row of four building points at y = 3.
fn cloud() -> App {
    let row = |name: &str, y: f32, n: usize| Layer {
        name: name.into(),
        points: true,
        positions: (0..n).flat_map(|i| [i as f32, y, 0.0]).collect(),
        colors: Some(vec![[10, 20, 30, 255]; n]),
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new("cloud.las".into(), "LAS", vec![row("Ground", 0.0, 10), row("Building", 3.0, 4)])));
    app.viewport_size = SIZE;
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    app
}

fn counts(app: &App) -> Vec<usize> {
    app.model.as_ref().unwrap().layers.iter().map(|l| l.vertex_count()).collect()
}

/// Drags a box between two scene points (as pixels of the viewport), widened by a few pixels.
fn drag(app: &mut App, a: [f32; 3], b: [f32; 3], add: bool) {
    let view_proj = app.camera.view_proj(SIZE.0 / SIZE.1) * app.model_matrix();
    let (a, b) = (on_screen(view_proj, SIZE, a).unwrap(), on_screen(view_proj, SIZE, b).unwrap());
    let (x0, y0, x1, y1) = (a[0].min(b[0]) - 4.0, a[1].min(b[1]) - 4.0, a[0].max(b[0]) + 4.0, a[1].max(b[1]) + 4.0);
    for done in [false, true] {
        let _ = app.update(Message::Navigate(Navigate::Box { x0, y0, x1, y1, width: SIZE.0, height: SIZE.1, done, add }));
    }
}

#[test]
fn points_picked_in_a_box_are_deleted_and_undo_and_redo_take_them_back_and_forth() {
    let mut app = cloud();
    assert!(!app.cloud_picking());
    let _ = app.update(Message::Pointcloud(Event::Picking));
    assert!(app.cloud_picking());
    // the four points of the building row, not the ground row three metres from it
    drag(&mut app, [0.0, 3.0, 0.0], [3.0, 3.0, 0.0], false);
    assert_eq!(app.cloud.points.picked.len(), 4);
    // they show in colour while they are picked
    assert_eq!(app.model.as_ref().unwrap().layers[1].colors.as_ref().unwrap()[0][..3], crate::app::pointcloud::PICKED);
    let _ = app.update(Message::Pointcloud(Event::Delete));
    assert_eq!(counts(&app), vec![10, 0]);
    assert!(app.cloud.points.picked.is_empty());
    let _ = app.update(Message::Undo);
    assert_eq!(counts(&app), vec![10, 4]);
    assert_eq!(app.model.as_ref().unwrap().layers[1].colors.as_ref().unwrap()[0], [10, 20, 30, 255]);
    let _ = app.update(Message::Redo);
    assert_eq!(counts(&app), vec![10, 0]);
    let _ = app.update(Message::Undo);
    assert_eq!(counts(&app), vec![10, 4]);
}

#[test]
fn a_second_box_with_shift_adds_and_without_it_replaces() {
    let mut app = cloud();
    let _ = app.update(Message::Pointcloud(Event::Picking));
    drag(&mut app, [0.0, 3.0, 0.0], [1.0, 3.0, 0.0], false);
    assert_eq!(app.cloud.points.picked.len(), 2);
    drag(&mut app, [3.0, 3.0, 0.0], [3.0, 3.0, 0.0], true);
    assert_eq!(app.cloud.points.picked.len(), 3);
    drag(&mut app, [8.0, 0.0, 0.0], [9.0, 0.0, 0.0], false);
    assert_eq!(app.cloud.points.picked.len(), 2);
    // a layer that is switched off is not picked
    app.visible[0] = false;
    drag(&mut app, [8.0, 0.0, 0.0], [9.0, 0.0, 0.0], false);
    assert!(app.cloud.points.picked.is_empty());
}

#[test]
fn a_class_is_picked_whole_and_moved_by_a_typed_number_and_undo_puts_it_back() {
    let mut app = cloud();
    let _ = app.update(Message::Pointcloud(Event::Pick(Pick::Class("Building".into()))));
    assert_eq!(app.cloud.points.picked.len(), 4);
    for (axis, text) in ["", "", "2,5"].into_iter().enumerate() {
        let _ = app.update(Message::Pointcloud(Event::Type(Typed::Shift(axis), text.into())));
    }
    let _ = app.update(Message::Pointcloud(Event::Shift));
    let z = |app: &App, layer: usize| app.model.as_ref().unwrap().layers[layer].positions.chunks_exact(3).map(|p| p[2]).collect::<Vec<_>>();
    assert_eq!(z(&app, 1), vec![2.5; 4]);
    assert_eq!(z(&app, 0), vec![0.0; 10]);
    // still picked, and still in colour
    assert_eq!(app.cloud.points.picked.len(), 4);
    let _ = app.update(Message::Undo);
    assert_eq!(z(&app, 1), vec![0.0; 4]);
    assert_eq!(app.model.as_ref().unwrap().layers[1].colors.as_ref().unwrap()[0], [10, 20, 30, 255]);
}

#[test]
fn with_nothing_picked_a_scale_covers_the_whole_cloud_about_its_centre() {
    let mut app = cloud();
    let _ = app.update(Message::Pointcloud(Event::Type(Typed::Factor, "2".into())));
    let _ = app.update(Message::Pointcloud(Event::Scale));
    let layers = &app.model.as_ref().unwrap().layers;
    // x ran 0..9 and y 0..3: about (4.5, 1.5)
    assert_eq!(&layers[0].positions[..3], &[-4.5, -1.5, 0.0]);
    assert_eq!(&layers[1].positions[9..], &[1.5, 4.5, 0.0]);
    let _ = app.update(Message::Undo);
    assert_eq!(&app.model.as_ref().unwrap().layers[0].positions[..3], &[0.0, 0.0, 0.0]);
}

#[test]
fn deleting_with_nothing_picked_does_nothing() {
    let mut app = cloud();
    let _ = app.update(Message::Pointcloud(Event::Delete));
    assert_eq!(counts(&app), vec![10, 4]);
    assert!(!app.can_undo());
}
