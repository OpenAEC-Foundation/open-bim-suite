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

/// Two walls of an opened file, 0.2 m thick and 3 m high along y from 0 to 4, at x = 0 and at
/// x = 2 (objects 10 and 20), with its floor plan shown: (app, plan).
fn file_in_plan() -> (App, Arc<str>) {
    let mut layer = crate::model::Layer { name: "Walls".into(), ..Default::default() };
    for (id, x) in [(10u64, 0.0f32), (20, 2.0)] {
        let first = layer.indices.len() as u32;
        let base = (layer.positions.len() / 3) as u32;
        for z in [0.0, 3.0] {
            for (px, py) in [(x - 0.1, 0.0), (x + 0.1, 0.0), (x + 0.1, 4.0), (x - 0.1, 4.0)] {
                layer.positions.extend([px, py, z]);
            }
        }
        // underside, top and four sides, each facing outward
        for q in [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]] {
            layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i: u32| base + i));
        }
        layer.elements.push((id, first, 36));
        layer.props.push((id, format!(r#"{{"Name":"Wall {id}","GlobalId":"g{id}","type":"Generic"}}"#)));
    }
    // (a file has them; what is copied gets its own)
    layer.normals = crate::model::smooth_normals(&layer.positions, &layer.indices);
    let mut app = App::default();
    app.set_model(Arc::new(Model::new("walls.ifc".into(), "IFC", vec![layer])));
    app.modeller.in_modeller = true;
    app.viewport_size = (1000., 800.);
    if app.document.levels().is_empty() {
        app.document.add_level("Ground", 0.0).unwrap();
    }
    let level = app.document.levels()[0].path.clone();
    let plan: Arc<str> = app.document.add_plan(&level).expect("a floor plan").as_str().into();
    let _ = app.update(Message::OpenPlan(plan.clone()));
    if let Some((_, to, _)) = app.anim.take() { app.camera = to; }
    app.keep_model_history();
    (app, plan)
}

fn click_at(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).expect("on screen");
    assert!((0.0..1000.0).contains(&sx) && (0.0..800.0).contains(&sy), "a click beside the window: {x}, {y} is at {sx}, {sy}");
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

/// Where every object of the scene lies: its least and greatest x, sorted.
fn lie(app: &App) -> Vec<(f64, f64)> {
    let scene = app.model.as_ref().unwrap();
    let ids: std::collections::BTreeSet<u64> = scene.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
    let round = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
    let mut all: Vec<(f64, f64)> = ids.into_iter().filter_map(|id| scene.element_bounds(id)).map(|b| (round(b.min[0]), round(b.max[0]))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

fn pick_both(app: &mut App) {
    let ids: Vec<u64> = app.model.as_ref().unwrap().layers[0].elements.iter().map(|e| e.0).collect();
    app.sel.set(None);
    app.sel.extend(ids.into_iter().map(Pickable::Element));
    app.selection_changed();
}

#[test]
fn objects_of_a_file_are_moved_together_by_two_clicks_in_a_plan() {
    use crate::app::transform::TransformKind;
    let (mut app, _) = file_in_plan();
    pick_both(&mut app);
    let _ = app.update(Message::Transform(TransformKind::Move));
    click_at(&mut app, 1.0, 1.3);
    assert_eq!(lie(&app), [(-0.1, 0.1), (1.9, 2.1)], "nothing moves at the base point");
    click_at(&mut app, 1.5, 1.3);
    assert_eq!(lie(&app), [(0.4, 0.6), (2.4, 2.6)]);
    assert!(app.modeller.transform.is_none() && app.modeller.edit.is_none());
    assert_eq!(app.sel.items().len(), 2, "both stay selected");
    let _ = app.update(Message::Undo);
    assert_eq!(lie(&app), [(-0.1, 0.1), (1.9, 2.1)], "one step back");
}

#[test]
fn an_object_of_a_file_is_mirrored_as_a_copy_that_faces_outward_and_is_an_object_like_any_other() {
    use crate::app::transform::TransformKind;
    let (mut app, _) = file_in_plan();
    // the wall clicked in the plan, then the axis x = 3 by two clicks
    click_at(&mut app, 2.0, 1.3);
    assert_eq!(app.sel.items().len(), 1);
    let _ = app.update(Message::Transform(TransformKind::Mirror));
    click_at(&mut app, 3.0, 0.7);
    click_at(&mut app, 3.0, 3.1);
    assert!(app.modeller.refusal.is_none() && app.modeller.transform.is_none());
    assert_eq!(lie(&app), [(-0.1, 0.1), (1.9, 2.1), (3.9, 4.1)], "the wall itself stays");
    // the copy is selected, has the properties of the wall but not its number, and its volume
    // counted by its triangles is that of a body that faces outward
    let scene = app.model.clone().unwrap();
    let [Pickable::Element(copy)] = app.sel.items()[..] else { panic!("{:?}", app.sel.items()) };
    let props = scene.element_props(copy);
    assert!(props.iter().any(|(k, v)| k == "type" && v == "Generic") && !props.iter().any(|(k, _)| k == "GlobalId"), "{props:?}");
    let mut volume = 0.0;
    for (l, first, n) in scene.element_ranges(copy) {
        let layer = &scene.layers[l];
        assert_eq!(layer.normals.len(), layer.positions.len());
        for t in layer.indices[first as usize..(first + n) as usize].chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| glam::Vec3::from_slice(&layer.positions[3 * i as usize..]));
            volume += a.dot(b.cross(c)) / 6.0;
        }
    }
    assert!((volume - 0.2 * 4.0 * 3.0).abs() < 1e-3, "{volume}");
    // it is moved as any other object, and stays where the wall it came from is deleted
    let _ = app.update(Message::Transform(TransformKind::Move));
    click_at(&mut app, 3.0, 0.7);
    click_at(&mut app, 2.5, 0.7);
    assert_eq!(lie(&app), [(-0.1, 0.1), (1.9, 2.1), (3.4, 3.6)]);
    click_at(&mut app, 2.0, 1.3);
    let _ = app.update(Message::DeletePicked);
    assert_eq!(lie(&app), [(-0.1, 0.1), (3.4, 3.6)]);
    // the copy itself deleted, and every step taken back
    click_at(&mut app, 3.5, 1.3);
    let _ = app.update(Message::DeletePicked);
    assert_eq!(lie(&app), [(-0.1, 0.1)]);
    for left in [2, 3, 3, 2] {
        let _ = app.update(Message::Undo);
        assert_eq!(lie(&app).len(), left);
    }
    let _ = app.update(Message::Redo);
    assert_eq!(lie(&app), [(-0.1, 0.1), (1.9, 2.1), (3.9, 4.1)]);
}

#[test]
fn with_nothing_selected_the_first_click_takes_the_object_of_a_file_under_it() {
    use crate::app::transform::TransformKind;
    let (mut app, _) = file_in_plan();
    let _ = app.update(Message::Transform(TransformKind::Move));
    // (beside everything nothing is taken, and the tool waits)
    click_at(&mut app, 1.0, 1.3);
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty()));
    click_at(&mut app, 2.0, 1.3);
    click_at(&mut app, 3.0, 1.3);
    assert_eq!(lie(&app), [(-0.1, 0.1), (2.9, 3.1)]);
}

#[test]
fn a_mirrored_object_of_a_file_is_saved_with_the_project() {
    use crate::app::transform::TransformKind;
    let (mut app, _) = file_in_plan();
    click_at(&mut app, 2.0, 1.3);
    let _ = app.update(Message::Transform(TransformKind::Mirror));
    click_at(&mut app, 4.0, 0.7);
    click_at(&mut app, 4.0, 3.1);
    let mut bytes = Vec::new();
    crate::export::ifcx::write(app.model.as_ref().unwrap(), &app.document_now(), "walls.ifcx", &mut bytes).unwrap();
    let back = crate::loaders::load_with(&crate::loaders::Source::Bytes { name: "walls.ifcx".into(), data: Arc::new(bytes) }, &Default::default()).unwrap();
    assert_eq!(back.layers.iter().map(|l| l.elements.len()).sum::<usize>(), 3);
    assert!((back.bounds.max[0] - 6.1).abs() < 1e-3);
}
