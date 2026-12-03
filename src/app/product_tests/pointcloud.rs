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

// ---- scanner stations --------------------------------------------------------------------

use crate::app::pointcloud::{Found, PhotoRef};
use crate::app::ext::pointcloud::PointcloudExt;
use crate::scene::cloud_stations::{Station, MARK, PICKED_MARK};

/// A cloud shown from a file that exists, drawn with the origin 1000, 2000, 50 taken off, with two
/// stations read and the second one photographed twice.
fn scanned() -> (App, std::path::PathBuf) {
    // a file of its own for each test, which run side by side
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let file = std::env::temp_dir().join(format!("o3v-stations-{}-{}.e57", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::write(&file, b"x").unwrap();
    let layer = Layer { name: "Scan".into(), points: true, positions: (0..10).flat_map(|i| [i as f32, 0.0, 0.0]).collect(), colors: Some(vec![[10, 20, 30, 255]; 10]), ..Layer::default() };
    let mut model = Model::new(file.clone(), "E57", vec![layer]);
    model.project.info.push(("world origin (source coordinates)".into(), "1000, 2000, 50".into()));
    let mut app = App::default();
    app.set_model(Arc::new(model));
    app.viewport_size = SIZE;
    app.fit();
    let image = |station: usize| crate::app::pointcloud::ScanImage {
        station: Some(station),
        position: [0.0; 3],
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        width: 8,
        height: 8,
        focal: [8.0, 8.0],
        principal: [4.0, 4.0],
        format: crate::app::pointcloud::ScanImageFormat::Jpeg,
        offset: 0,
        length: 1,
    };
    let found = Found {
        list: vec![Station { name: "Scan 1".into(), position: [1001.0, 2002.0, 53.0] }, Station { name: "Scan 2".into(), position: [1011.0, 2002.0, 53.0] }],
        images: vec![image(1), image(1)],
        panoramas: Vec::new(),
    };
    let _ = app.update(Message::Pointcloud(Event::StationsRead(file.clone(), Ok(found))));
    (app, file)
}

fn marks_in(app: &App, color: [u8; 4]) -> usize {
    app.overlay_lines.iter().filter(|(_, c)| *c == color).count()
}

#[test]
fn the_stations_of_a_scan_are_marked_in_the_view_with_their_names() {
    let (app, file) = scanned();
    assert_eq!(app.cloud_file().as_deref(), Some(file.as_path()));
    assert_eq!(marks_in(&app, MARK), 6);
    let names: Vec<&str> = app.views_3d_labels.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["Scan 1", "Scan 2"]);
    // the first mast stands at its position less the origin of the cloud: 1, 2, 3
    assert!(app.overlay_lines.iter().any(|([a, b], _)| a[..2] == [1.0, 2.0] && a[2] == 3.0 && b[2] > 3.0 && b[..2] == [1.0, 2.0]));
    let _ = std::fs::remove_file(file);
}

#[test]
fn the_marks_go_out_and_come_back_with_the_switch() {
    let (mut app, file) = scanned();
    let _ = app.update(Message::Pointcloud(Event::StationMarks));
    assert_eq!(marks_in(&app, MARK), 0);
    assert!(app.views_3d_labels.is_empty());
    let _ = app.update(Message::Pointcloud(Event::StationMarks));
    assert_eq!(marks_in(&app, MARK), 6);
    let _ = std::fs::remove_file(file);
}

#[test]
fn picking_a_station_puts_the_camera_where_the_scanner_stood_and_marks_it() {
    let (mut app, file) = scanned();
    let _ = app.update(Message::Pointcloud(Event::StationPick(1)));
    let stood = app.model_matrix().transform_point3(glam::Vec3::new(11.0, 2.0, 3.0));
    assert!((app.camera.eye() - stood).length() < 1e-3, "{:?} {:?}", app.camera.eye(), stood);
    assert!(!app.camera.ortho);
    assert_eq!(marks_in(&app, PICKED_MARK), 3);
    assert_eq!(marks_in(&app, MARK), 3);
    assert_eq!(app.cloud.stations.picked, Some((file.clone(), 1)));
    // a station that is not there changes nothing
    let eye = app.camera.eye();
    let _ = app.update(Message::Pointcloud(Event::StationPick(7)));
    assert_eq!(app.camera.eye(), eye);
    let _ = std::fs::remove_file(file);
}

#[test]
fn the_photo_read_for_the_picked_station_shows_and_one_read_late_for_another_does_not() {
    let (mut app, file) = scanned();
    let _ = app.update(Message::Pointcloud(Event::StationPick(1)));
    assert!(app.cloud.stations.photo.is_none());
    let _ = app.update(Message::Pointcloud(Event::StationPhotoRead(file.clone(), 1, 0, Ok(b"first".to_vec()))));
    let photo = app.cloud.stations.photo.as_ref().unwrap();
    assert_eq!((photo.index, photo.of, photo.what), (0, 2, PhotoRef::Image(0)));
    let _ = app.update(Message::Pointcloud(Event::StationPhotoRead(file.clone(), 1, 1, Ok(b"second".to_vec()))));
    assert_eq!(app.cloud.stations.photo.as_ref().unwrap().what, PhotoRef::Image(1));
    // the answer for the other station comes after the pick moved on: it is let go
    let _ = app.update(Message::Pointcloud(Event::StationPhotoRead(file.clone(), 0, 0, Ok(b"late".to_vec()))));
    assert_eq!(app.cloud.stations.photo.as_ref().unwrap().station, 1);
    // picking another station lets go of the photo of the one before
    let _ = app.update(Message::Pointcloud(Event::StationPick(0)));
    assert!(app.cloud.stations.photo.is_none());
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_cloud_without_stations_has_no_marks() {
    let (mut app, file) = scanned();
    let _ = app.update(Message::Pointcloud(Event::StationsRead(file.clone(), Ok(Found::default()))));
    assert_eq!(marks_in(&app, MARK), 0);
    assert!(app.views_3d_labels.is_empty());
    let _ = std::fs::remove_file(file);
}

// ---- the cloud read again from its index ---------------------------------------------------

#[test]
fn points_read_again_from_the_index_take_the_place_of_the_points_shown_and_the_steps_are_let_go() {
    let mut app = cloud();
    let file = app.model.as_ref().unwrap().path.clone();
    let _ = app.update(Message::Pointcloud(Event::Pick(Pick::Class("Building".into()))));
    let _ = app.update(Message::Pointcloud(Event::Delete));
    assert!(app.can_undo());
    let fresh = |n: usize| Layer { name: "Scan".into(), points: true, positions: (0..n).flat_map(|i| [i as f32, 1.0, 2.0]).collect(), colors: Some(vec![[1, 2, 3, 255]; n]), ..Layer::default() };
    assert!(app.replace_cloud_layers(&file, vec![fresh(7)]));
    assert_eq!(counts(&app), vec![7]);
    assert_eq!(app.cloud.points.edits.applied(), 0);
    assert!(app.cloud.points.picked.is_empty());
    // the bounds follow the new points
    assert_eq!(app.model.as_ref().unwrap().bounds.max[0], 6.0);
    // another file is not this cloud
    assert!(!app.replace_cloud_layers(std::path::Path::new("other.las"), vec![fresh(1)]));
    assert_eq!(counts(&app), vec![7]);
}

#[test]
fn the_detail_of_a_view_without_an_index_asks_for_the_index_first() {
    let (mut app, file) = scanned();
    let before = app.model.as_ref().unwrap().layers.len();
    let _ = app.update(Message::Pointcloud(Event::Detail));
    assert!(matches!(&app.status, crate::app::Status::Error(e) if e.contains("index")), "{:?}", app.status);
    assert!(!app.meshing);
    assert_eq!(app.model.as_ref().unwrap().layers.len(), before);
    let _ = std::fs::remove_file(file);
}
