use crate::app::{App, ext::*};
use crate::{model::Model,selection::Pickable};
use glam::DVec3;
use std::sync::Arc;
use crate::app::Message;
use iced::{mouse, widget::canvas::Program, Color, Point, Rectangle, Size};

#[test]
fn g_on_an_imported_component_is_a_single_reversible_move() {
    let layer = crate::model::Layer {
        positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![layer])));
    app.click(Some(Pickable::Layer(0)), false);
    assert!(!app.begin_grab_objects());
    app.modeller.in_modeller = true;
    assert!(app.begin_grab_objects());
    for key in "z1000".chars() { let _ = app.update(Message::EditKey(key)); }
    let (preview, _) = app.edit_points_now().unwrap();
    assert!(preview.iter().all(|p| p.z == 1.));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.edit.is_none());
    assert!(app.modeller.mesh_changes.is_empty());
    assert!(app.begin_grab_objects());
    for key in "x-1500".chars() { let _ = app.update(Message::EditKey(key)); }
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.edit.is_none());
    assert_eq!(app.modeller.mesh_changes.len(), 1);
    app.open_mesh();
    assert_eq!(app.edit_points_now().unwrap().0, [
        DVec3::new(-1.5, 0., 0.), DVec3::new(2.5, 0., 0.), DVec3::new(-1.5, 4., 0.)
    ]);
    app.edit_escape();
    let _ = app.update(Message::Undo);
    assert!(app.modeller.mesh_changes.is_empty());
}

#[test]
fn an_imported_component_moved_in_3d_goes_over_the_floor_and_keeps_its_height() {
    let layer = crate::model::Layer { positions: vec![0., 0., 1., 4., 0., 1., 0., 4., 3.], indices: vec![0, 1, 2], ..Default::default() };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![layer])));
    app.modeller.in_modeller = true;
    app.viewport_size = (1000.0, 800.0);
    app.anim = None;
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Iso);
    app.fit();
    app.click(Some(Pickable::Layer(0)), false);
    let hover = |x: f32, y: f32| Message::Navigate(crate::viewport::Navigate::Hover { x, y, width: 1000.0, height: 800.0 });
    let click = |x: f32, y: f32| Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false });
    let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::Move, openaec_ui::Language::English));
    for message in [hover(500.0, 400.0), click(500.0, 400.0), hover(560.0, 520.0), click(560.0, 520.0)] {
        let _ = app.update(message);
    }
    assert_eq!(app.modeller.mesh_changes.len(), 1);
    app.open_mesh();
    let points = app.edit_points_now().unwrap().0;
    let by = points[0] - DVec3::new(0., 0., 1.);
    assert!(by.z.abs() < 1e-6 && by.length() > 0.1, "{by}");
    assert!((by * 100.0 - (by * 100.0).round()).length() < 1e-3, "in whole centimetres: {by}");
    assert!((points[2] - DVec3::new(0., 4., 3.) - by).length() < 1e-5);
}

#[test]
fn dragging_in_mesh_edit_then_tab_moves_only_the_boxed_corner() {
    let layer = crate::model::Layer {
        positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![layer])));
    app.modeller.in_modeller = true;
    app.viewport_size = (1000., 800.);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.fit();
    app.click(Some(Pickable::Layer(0)), false);
    let _ = app.update(Message::EditProfile);
    let (x, y) = app.on_screen(DVec3::ZERO, 1000., 800.).unwrap();
    let start = Point::new(x + 24., y + 24.);
    let end = Point::new(x - 24., y - 24.);
    let mut state = Default::default();
    for (event, at) in [
        (mouse::Event::ButtonPressed(mouse::Button::Left), start),
        (mouse::Event::CursorMoved { position: end }, end),
        (mouse::Event::ButtonReleased(mouse::Button::Left), end),
    ] {
        let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(1000., 800.));
        let action = overlay.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(at)).unwrap();
        if let Some(message) = action.into_inner().0 { let _ = app.update(message); }
    }
    assert_eq!(app.mesh_selection_count(), 1);
    assert!(app.mesh_box_ready());
    let _ = app.update(Message::EditProfile);
    assert!(app.edit_follows_cursor());
    for key in "z1000".chars() { let _ = app.update(Message::EditKey(key)); }
    let _ = app.update(Message::MeasureFinish);
    let (points, _) = app.edit_points_now().unwrap();
    assert_eq!(points, [DVec3::Z, DVec3::X * 4., DVec3::Y * 4.]);
    assert!(!app.mesh_box_ready());
    let _ = app.update(Message::EditProfile);
    assert!(!app.editing_mesh());
}
