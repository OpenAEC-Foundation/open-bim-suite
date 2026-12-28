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
fn a_drawing_view_shows_the_slab_square_on_and_its_box_is_its_crop() {
    use crate::app::pointcloud::{Setting, View};
    use crate::section::SectionBox;
    let mut app = cloud();
    // without a section box nothing says where it cuts
    let _ = app.update(Message::Pointcloud(Event::DrawingView));
    assert!(app.document.views_3d().is_empty());
    let within = SectionBox { min: glam::Vec3::new(1.0, -1.0, -1.0), max: glam::Vec3::new(8.0, 4.0, 1.0), turn: 0.3, pivot: glam::Vec3::new(4.5, 1.5, 0.0) };
    (app.section, app.section_on) = (Some(within), true);
    let _ = app.update(Message::Pointcloud(Event::Set(Setting::View(View::Front))));
    let _ = app.update(Message::Pointcloud(Event::Set(Setting::Slab(50))));
    let _ = app.update(Message::Pointcloud(Event::DrawingView));
    let path = app.document.views_3d()[0].path.clone();
    assert_eq!(app.active_plan.as_deref(), Some(path.as_str()));
    let slab = app.active_section().expect("its box");
    assert!((slab.max.y - -0.5).abs() < 1e-4 && (slab.min.y - within.min.y).abs() < 1e-4 && (slab.max.x - 8.0).abs() < 1e-4, "{slab:?}");
    // square to the face of the turned box, from its outside
    let away = (app.camera.eye() - app.camera.target).normalize();
    assert!(app.camera.ortho && away.distance(-slab.axis(1)) < 1e-3, "{away:?}");
    // its crop is kept with it, and the 3D tab has the box it had
    app.section.as_mut().unwrap().move_face(0, false, -2.0);
    let _ = app.update(Message::SelectTab(0));
    assert_eq!(app.section, Some(within));
    let _ = app.update(Message::OpenPlan(Arc::from(path.as_str())));
    assert!((app.active_section().unwrap().max.x - 6.0).abs() < 1e-4);
    let _ = app.update(Message::SelectTab(0));
    let _ = app.update(Message::Undo);
    assert!(app.document.views_3d().is_empty());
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
fn a_cloud_is_thinned_out_to_the_distance_typed_in_one_step() {
    let mut app = cloud();
    // the points are a metre apart: nothing lies within the distance it starts with
    let _ = app.update(Message::Pointcloud(Event::Thin));
    assert_eq!((counts(&app), app.can_undo()), (vec![10, 4], false));
    let _ = app.update(Message::Pointcloud(Event::Type(Typed::Spacing, "2000".into())));
    // of the picked points alone
    let _ = app.update(Message::Pointcloud(Event::Pick(Pick::Class("Building".into()))));
    let _ = app.update(Message::Pointcloud(Event::Thin));
    assert_eq!((counts(&app), app.cloud.points.picked.is_empty()), (vec![10, 2], true));
    // of the whole cloud with nothing picked
    let _ = app.update(Message::Pointcloud(Event::Thin));
    assert_eq!(counts(&app), vec![5, 2]);
    assert!(matches!(&app.status, crate::app::Status::Loaded(said) if said.starts_with('5')), "{:?}", app.status);
    let _ = app.update(Message::Undo);
    // what was said of the step goes with it
    assert!(matches!(app.status, crate::app::Status::Ready));
    let _ = app.update(Message::Undo);
    assert_eq!(counts(&app), vec![10, 4]);
    let _ = app.update(Message::Redo);
    assert_eq!(counts(&app), vec![10, 2]);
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
use crate::app::ext::pointcloud::{BuildingsExt, PointcloudExt};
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

#[test]
fn a_view_with_no_points_in_it_leaves_the_cloud_as_it_is() {
    let mut app = cloud();
    let file = app.model.as_ref().unwrap().path.clone();
    let nothing = crate::app::pointcloud::Detailed { file, layers: Vec::new(), points: 0, total: 14 };
    let _ = app.update(Message::Pointcloud(Event::Done(Ok(crate::app::pointcloud::Done::Detailed(nothing)))));
    assert_eq!(counts(&app), vec![10, 4]);
    assert!(matches!(&app.status, crate::app::Status::Error(_)), "{:?}", app.status);
}

// ---- one cloud laid over another ------------------------------------------------------------

/// The corner points of a room, and the same points as a second scan saw them: turned a quarter
/// about z and shifted, far enough along x that the two clouds do not overlap on screen.
fn two_clouds() -> (App, std::path::PathBuf, std::path::PathBuf, Vec<[f32; 3]>) {
    let room: Vec<[f32; 3]> = vec![[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0], [2.0, 2.0, 3.0], [4.0, 4.0, 1.0]];
    let layer = |points: &[[f32; 3]]| Layer { name: "Scan".into(), points: true, positions: points.iter().flatten().copied().collect(), colors: Some(vec![[9, 9, 9, 255]; points.len()]), ..Layer::default() };
    let seen: Vec<[f32; 3]> = room.iter().map(|p| [-p[1] + 20.0, p[0] + 5.0, p[2] + 1.0]).collect();
    let mut app = App::default();
    app.add_model(Arc::new(Model::new("fixed.las".into(), "LAS", vec![layer(&room)])));
    app.add_model(Arc::new(Model::new("moving.las".into(), "LAS", vec![layer(&seen)])));
    app.viewport_size = SIZE;
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    (app, "fixed.las".into(), "moving.las".into(), room)
}

fn cloud_points(app: &App, file: &std::path::Path) -> Vec<[f32; 3]> {
    let range = app.models.iter().find(|e| e.model.path == file).unwrap().layers.clone();
    app.model.as_ref().unwrap().layers.iter().skip(range.start).take(range.len()).flat_map(|l| l.positions.chunks_exact(3).map(|p| [p[0], p[1], p[2]])).collect()
}

fn click(app: &mut App, at: [f32; 3]) {
    let view_proj = app.camera.view_proj(SIZE.0 / SIZE.1) * app.model_matrix();
    let [x, y] = on_screen(view_proj, SIZE, at).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: SIZE.0, height: SIZE.1, add: false }));
}

/// Both roles chosen and pairs picked, a moving point then its fixed partner, for each of `which`.
fn picked_pairs(app: &mut App, which: &[usize]) {
    let _ = app.update(Message::Pointcloud(Event::RegisterRole("moving.las".into(), true)));
    let _ = app.update(Message::Pointcloud(Event::RegisterRole("fixed.las".into(), false)));
    let _ = app.update(Message::Pointcloud(Event::RegisterPicking));
    let (fixed, moving) = (cloud_points(app, "fixed.las".as_ref()), cloud_points(app, "moving.las".as_ref()));
    for &i in which {
        click(app, moving[i]);
        click(app, fixed[i]);
    }
}

#[test]
fn picked_pairs_are_listed_and_a_pair_can_be_taken_out() {
    let (mut app, ..) = two_clouds();
    // without the two roles, clicks pick nothing and say why
    let _ = app.update(Message::Pointcloud(Event::RegisterPicking));
    assert!(!app.cloud_registering());
    picked_pairs(&mut app, &[0, 1, 2, 3]);
    assert!(app.cloud_registering());
    assert_eq!(app.cloud.register.pairs.len(), 4);
    assert!(app.cloud.register.pending.is_none());
    // each pair is a point of the moving cloud and its partner on the fixed one
    let (fixed, moving) = (cloud_points(&app, "fixed.las".as_ref()), cloud_points(&app, "moving.las".as_ref()));
    assert_eq!(app.cloud.register.pairs[1], (moving[1], fixed[1]));
    // the marks are drawn: three arms for each of the eight points
    assert_eq!(app.cloud.register.drawn.len(), 3 * 8);
    let _ = app.update(Message::Pointcloud(Event::RegisterDelete(1)));
    assert_eq!(app.cloud.register.pairs.len(), 3);
    assert_eq!(app.cloud.register.pairs[1], (moving[2], fixed[2]));
    assert_eq!(app.cloud.register.drawn.len(), 3 * 6);
    // a click on the moving cloud waits for its partner
    click(&mut app, moving[4]);
    assert_eq!(app.cloud.register.pending, Some(moving[4]));
    let _ = app.update(Message::Pointcloud(Event::RegisterClear));
    assert!(app.cloud.register.pairs.is_empty() && app.cloud.register.pending.is_none() && app.cloud.register.drawn.is_empty());
}

#[test]
fn two_pairs_are_not_enough_and_three_lay_the_cloud_over_in_one_step_that_undo_takes_back() {
    let (mut app, ..) = two_clouds();
    picked_pairs(&mut app, &[0, 1]);
    let before = cloud_points(&app, "moving.las".as_ref());
    let _ = app.update(Message::Pointcloud(Event::RegisterApply));
    assert!(matches!(&app.status, crate::app::Status::Error(_)), "{:?}", app.status);
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), before);
    assert_eq!(app.cloud_steps(), 0);

    click(&mut app, before[2]);
    let partner = cloud_points(&app, "fixed.las".as_ref())[2];
    click(&mut app, partner);
    assert_eq!(app.cloud.register.pairs.len(), 3);
    let _ = app.update(Message::Pointcloud(Event::RegisterApply));
    // the moving cloud now lies on the fixed one, the fixed one has not moved
    let (fixed, moved) = (cloud_points(&app, "fixed.las".as_ref()), cloud_points(&app, "moving.las".as_ref()));
    for (a, b) in fixed.iter().zip(&moved) {
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-3), "{a:?} {b:?}");
    }
    // and says how far apart the pairs were left
    let fit = app.cloud.register.last.expect("the fit is kept");
    assert!(fit.rms < 1e-3 && fit.count == 3 && !fit.refined, "{fit:?}");
    assert_eq!(app.cloud_steps(), 1);
    // one undo takes the whole move back
    let _ = app.update(Message::Undo);
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), before);
    assert_eq!(cloud_points(&app, "fixed.las".as_ref()), fixed);
    let _ = app.update(Message::Redo);
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), moved);
}

#[test]
fn the_pairs_go_back_with_the_cloud_so_it_can_be_laid_over_again() {
    let (mut app, ..) = two_clouds();
    picked_pairs(&mut app, &[0, 1, 2]);
    let (before, drawn) = (app.cloud.register.pairs.clone(), app.cloud.register.drawn.clone());
    let _ = app.update(Message::Pointcloud(Event::RegisterApply));
    let laid = cloud_points(&app, "moving.las".as_ref());
    assert_ne!(app.cloud.register.pairs, before);
    let _ = app.update(Message::Undo);
    assert_eq!(app.cloud.register.pairs, before, "the pairs mark the points where they are again");
    assert_eq!(app.cloud.register.drawn, drawn);
    assert_eq!(app.cloud.register.last, None, "and nothing is laid over any more");
    let _ = app.update(Message::Pointcloud(Event::RegisterApply));
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), laid);
}

#[test]
fn a_cloud_moved_by_hand_takes_the_points_picked_on_it_along() {
    let (mut app, ..) = two_clouds();
    picked_pairs(&mut app, &[0, 1]);
    let before = app.cloud.register.pairs.clone();
    let _ = app.update(Message::Pointcloud(Event::Type(Typed::Shift(2), "1,5".into())));
    // nothing picked: both clouds move
    let _ = app.update(Message::Pointcloud(Event::Shift));
    for ((a, b), (c, d)) in before.iter().zip(&app.cloud.register.pairs) {
        assert_eq!(([a[0], a[1], a[2] + 1.5], [b[0], b[1], b[2] + 1.5]), (*c, *d));
    }
}

/// Another cloud, of one point.
fn one_point(file: &str) -> Arc<Model> {
    Arc::new(Model::new(file.into(), "LAS", vec![Layer { name: "Scan".into(), points: true, positions: vec![50.0, 50.0, 1.0], ..Layer::default() }]))
}

#[test]
fn a_model_added_after_points_were_changed_leaves_them_changed_and_undo_still_takes_them_back() {
    let (mut app, ..) = two_clouds();
    let before = cloud_points(&app, "moving.las".as_ref());
    picked_pairs(&mut app, &[0, 1, 2]);
    let _ = app.update(Message::Pointcloud(Event::RegisterApply));
    let laid = cloud_points(&app, "moving.las".as_ref());
    app.add_model(one_point("third.las"));
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), laid);
    assert_eq!(app.cloud.register.pairs.len(), 3, "the pairs are still on their points");
    let _ = app.update(Message::Undo);
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), before);
    // and what is taken back stays so as well
    app.replace_models();
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), before);
}

#[test]
fn points_of_a_cloud_that_was_moved_and_turned_are_changed_where_it_lies() {
    let (mut app, ..) = two_clouds();
    app.models[1].placed.moved = glam::DVec3::new(100.0, -30.0, 2.0);
    app.models[1].placed.turned = 30.0;
    app.replace_models();
    let placed = cloud_points(&app, "moving.las".as_ref());
    let _ = app.update(Message::Pointcloud(Event::Type(Typed::Shift(0), "0,25".into())));
    let _ = app.update(Message::Pointcloud(Event::Shift));
    let shifted = cloud_points(&app, "moving.las".as_ref());
    assert!((shifted[0][0] - placed[0][0] - 0.25).abs() < 1e-4);
    app.replace_models();
    let near = |a: &[[f32; 3]], b: &[[f32; 3]]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-3));
    assert!(near(&cloud_points(&app, "moving.las".as_ref()), &shifted));
    // the steps are of the points where they lay: moved elsewhere they are not taken back
    app.models[1].placed.moved.x += 10.0;
    app.replace_models();
    let elsewhere = cloud_points(&app, "moving.las".as_ref());
    let _ = app.update(Message::Undo);
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), elsewhere);
}

#[test]
fn a_model_can_be_added_after_a_whole_class_was_deleted() {
    let mut app = cloud();
    let _ = app.update(Message::Pointcloud(Event::Pick(Pick::Class("Ground".into()))));
    let _ = app.update(Message::Pointcloud(Event::Delete));
    assert_eq!(counts(&app), vec![0, 4]);
    app.add_model(one_point("other.las"));
    assert_eq!(counts(&app), vec![0, 4, 1]);
    let _ = app.update(Message::Undo);
    assert_eq!(counts(&app), vec![10, 4, 1]);
}

#[test]
fn points_picked_keep_their_own_colours_in_a_scene_that_is_built_again() {
    let mut app = cloud();
    let _ = app.update(Message::Pointcloud(Event::Pick(Pick::Class("Building".into()))));
    app.add_model(one_point("other.las"));
    assert!(app.cloud.points.picked.is_empty());
    assert_eq!(app.model.as_ref().unwrap().layers[1].colors, Some(vec![[10, 20, 30, 255]; 4]));
}

#[test]
fn another_file_opened_has_nothing_picked_and_no_steps_of_the_one_before() {
    let mut app = cloud();
    let _ = app.update(Message::Pointcloud(Event::Pick(Pick::Class("Ground".into()))));
    let _ = app.update(Message::Pointcloud(Event::Type(Typed::Shift(0), "1".into())));
    let _ = app.update(Message::Pointcloud(Event::Shift));
    let scan = Layer { name: "Scan".into(), points: true, positions: (0..12).flat_map(|i| [i as f32, 7.0, 0.0]).collect(), ..Layer::default() };
    app.set_model(Arc::new(Model::new("next.las".into(), "LAS", vec![scan])));
    assert!(app.cloud.points.picked.is_empty() && !app.cloud.points.edits.can_undo());
    // a delete with nothing picked takes nothing out of it
    let _ = app.update(Message::Pointcloud(Event::Delete));
    let _ = app.update(Message::Undo);
    assert_eq!(counts(&app), vec![12]);
    assert_eq!(app.model.as_ref().unwrap().layers[0].positions[..3], [0.0, 7.0, 0.0]);
    assert_eq!(app.model.as_ref().unwrap().layers[0].colors, None);
}

#[test]
fn the_fine_fit_that_comes_back_is_one_more_step() {
    let (mut app, ..) = two_clouds();
    picked_pairs(&mut app, &[0, 1, 2]);
    let _ = app.update(Message::Pointcloud(Event::RegisterApply));
    assert_eq!(app.cloud_steps(), 1);
    let on = cloud_points(&app, "moving.las".as_ref());
    // a small shift the surfaces still ask for
    let rigid = crate::app::pointcloud::Rigid { translation: [0.0, 0.0, 0.02], ..crate::app::pointcloud::Rigid::IDENTITY };
    let fit = crate::app::pointcloud::Fit { rms: 0.001, largest: 0.002, count: 900, refined: true };
    let _ = app.update(Message::Pointcloud(Event::Done(Ok(crate::app::pointcloud::Done::Refined(rigid, fit)))));
    assert_eq!(app.cloud_steps(), 2);
    assert_eq!(app.cloud.register.last, Some(fit));
    assert!((cloud_points(&app, "moving.las".as_ref())[0][2] - on[0][2] - 0.02).abs() < 1e-5);
    let _ = app.update(Message::Undo);
    assert_eq!(cloud_points(&app, "moving.las".as_ref()), on);
}

#[test]
fn the_fine_fit_asks_for_the_two_clouds_first() {
    let (mut app, ..) = two_clouds();
    let _ = app.update(Message::Pointcloud(Event::RegisterRefine));
    assert!(matches!(&app.status, crate::app::Status::Error(_)), "{:?}", app.status);
    assert!(!app.meshing);
}

// ---- the buildings of the 3D BAG --------------------------------------------------------------

/// A cloud of which the file's coordinates start at `origin` and that spans `size` metres along x and y.
fn cloud_at(origin: &str, size: f32) -> App {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let file = std::env::temp_dir().join(format!("o3v-bag-{}-{}.las", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::write(&file, b"x").unwrap();
    let layer = Layer { name: "Scan".into(), points: true, positions: vec![0.0, 0.0, 0.0, size, size, 12.0], colors: Some(vec![[1, 2, 3, 255]; 2]), ..Layer::default() };
    let mut model = Model::new(file, "LAS", vec![layer]);
    model.project.info.push(("world origin (source coordinates)".into(), origin.into()));
    let mut app = App::default();
    app.set_model(Arc::new(model));
    app.viewport_size = SIZE;
    app.fit();
    app
}

#[test]
fn the_buildings_are_asked_for_the_extent_of_the_cloud_in_the_coordinates_of_its_file() {
    let app = cloud_at("155000, 463000, 0", 300.0);
    let (cloud, bounds) = app.buildings_area().unwrap();
    assert_eq!(cloud.origin, [155_000.0, 463_000.0, 0.0]);
    assert_eq!((bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y), (155_000.0, 463_000.0, 155_300.0, 463_300.0));
}

#[test]
fn a_cloud_outside_rd_new_or_longer_than_two_kilometres_is_refused_without_a_request() {
    for (origin, size, said) in [("0, 0, 0", 50.0, "RD New"), ("155000, 463000, 0", 2500.0, "2 km")] {
        let mut app = cloud_at(origin, size);
        let _ = app.update(Message::Pointcloud(Event::Buildings));
        assert!(matches!(&app.status, crate::app::Status::Error(e) if e.contains(said)), "{:?}", app.status);
        // no job was started
        assert!(!app.meshing);
    }
    // nothing open: nothing to ask for
    let mut app = App::default();
    let _ = app.update(Message::Pointcloud(Event::Buildings));
    assert!(matches!(&app.status, crate::app::Status::Error(_)));
    assert!(!app.meshing);
}

#[test]
fn the_level_of_detail_of_the_buildings_is_chosen_in_the_pane() {
    use crate::app::pointcloud::BagLod;
    let mut app = cloud_at("155000, 463000, 0", 100.0);
    assert_eq!(app.cloud.buildings, BagLod::Lod22);
    let _ = app.update(Message::Pointcloud(Event::BuildingsLod(BagLod::Lod12)));
    assert_eq!(app.cloud.buildings, BagLod::Lod12);
}

// ---- the steps that make a mesh ----------------------------------------------------------

/// The card of the product as the dialog shows it.
fn cloud_card(app: &App) -> iced_test::Simulator<'_, Message> {
    let look = openaec_ui::design::Look::new(Default::default(), openaec_ui::design::WorkspaceSetting::Theme, openaec_ui::design::StatusbarSetting::Theme);
    crate::app::test_ui_of(iced::Size::new(620.0, 1600.0), app.cloud_card(look, openaec_ui::Language::English))
}

fn press(app: &mut App, label: &str) -> Vec<Message> {
    let mut ui = cloud_card(app);
    ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
    let messages: Vec<Message> = ui.into_messages().collect();
    for m in messages.iter().filter(|m| !matches!(m, Message::Pointcloud(Event::Mesh(_)))) {
        let _ = app.update(m.clone());
    }
    messages
}

#[test]
fn a_mesh_is_made_in_three_steps_that_show_only_what_counts_for_the_way_picked() {
    use crate::app::pointcloud::{Mesh, MeshSteps, Setting};
    // (a radio button sends this; its label cannot be found by its text)
    let pick = |app: &mut App, kind: Mesh, says: &str| {
        let _ = app.update(Message::Pointcloud(Event::Set(Setting::Steps(MeshSteps { at: 0, kind }))));
        assert!(cloud_card(app).find(says).is_ok(), "{says}");
    };
    let (mut app, file) = scanned();
    assert!(cloud_card(&app).find("MESH, STEP 1 OF 3: THE WAY").is_ok());
    assert!(cloud_card(&app).find("Close gaps up to").is_err());
    pick(&mut app, Mesh::Closed, "Fits a surface to the points, closes small gaps and simplifies flat parts. The slowest and the best for buildings; put the section box around the part you need.");
    press(&mut app, "Next");
    let mut ui = cloud_card(&app);
    assert!(ui.find("Close gaps up to").is_ok() && ui.find("Voxel").is_ok());
    assert!(ui.find("Neighbours per vertex").is_err() && ui.find("Least face").is_err());
    drop(ui);
    press(&mut app, "Previous");
    assert_eq!(app.cloud.steps, MeshSteps { at: 0, kind: Mesh::Closed });
    pick(&mut app, Mesh::Terrain, "Makes a surface over the points as seen from above: ground, a site, a roof plane. Walls and overhangs are left out.");
    press(&mut app, "Next");
    assert!(cloud_card(&app).find("Vertices").is_ok() && cloud_card(&app).find("Voxel").is_err());
    press(&mut app, "Next");
    // what it covers is said before it is made
    assert!(cloud_card(&app).find("The whole point cloud: the section box is off.").is_ok());
    let sent = press(&mut app, "Make the mesh");
    assert!(matches!(sent[..], [Message::Pointcloud(Event::Mesh(Mesh::Terrain))]), "{sent:?}");
    // while one is being made it can be stopped, and not started twice
    app.meshing = true;
    assert!(cloud_card(&app).find("Make the mesh").is_err());
    assert!(matches!(press(&mut app, "Stop")[..], [Message::Pointcloud(Event::Cancel)]));
    let _ = std::fs::remove_file(file);
}

#[test]
fn without_a_cloud_the_last_step_makes_nothing() {
    let mut app = App::default();
    press(&mut app, "Next");
    press(&mut app, "Next");
    assert!(press(&mut app, "Make the mesh").is_empty());
}
