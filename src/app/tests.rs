use super::*;
use crate::app::ext::*;

/// The interface of `app` at `size` in a test, laid out and drawn on the CPU (tiny-skia).
///
/// iced_test tries its wgpu renderer first. Then every test that builds the interface opened a
/// device on the graphics card, dozens in parallel, and brought the graphics drivers, hundreds of
/// threads of theirs and the overlays that hook into them into the test process; now and then
/// the suite died on Windows with an access violation on a thread without a name, as theirs are.
/// On the CPU no driver is loaded and the suite runs three times as fast. The GPU stays for the
/// window and `--screenshot`.
#[cfg(test)]
pub(crate) fn test_ui(app: &App, size: iced::Size) -> iced_test::Simulator<'_, Message> {
    test_ui_of(size, app.view())
}

/// A part of the interface at `size` in a test, drawn on the CPU as [`test_ui`] is.
#[cfg(test)]
pub(crate) fn test_ui_of<'a>(size: iced::Size, part: Element<'a, Message>) -> iced_test::Simulator<'a, Message> {
    static CPU: std::sync::Once = std::sync::Once::new();
    let settings = |fonts| iced::Settings { fonts, default_font: openaec_ui::fonts::BODY, ..Default::default() };
    // iced_test reads the variable for each simulator; all of them are made here
    CPU.call_once(|| {
        std::env::set_var("ICED_TEST_BACKEND", "tiny-skia");
        // the window's own fonts, loaded once for all: without them a text is as wide as the fonts
        // of the computer make it, and what fits on one wraps out of sight on another
        let fonts = [crate::INTER_REGULAR, crate::INTER_SEMIBOLD].into_iter().chain(openaec_ui::fonts::FILES.iter().copied()).map(std::borrow::Cow::Borrowed).collect();
        let nothing: Element<'_, Message> = iced::widget::text("").into();
        let _ = iced_test::Simulator::with_size(settings(fonts), size, nothing);
    });
    iced_test::Simulator::with_size(settings(Vec::new()), size, part)
}

#[test]
fn the_interface_in_tests_is_drawn_on_the_cpu() {
    let dir = std::env::temp_dir().join(format!("o3v-test-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let app = App::default();
    let mut ui = test_ui(&app, iced::Size::new(320.0, 200.0));
    let snapshot = ui.snapshot(&iced::Theme::Light).expect("a snapshot");
    // iced_test names the hash file after the renderer that drew it
    snapshot.matches_hash(dir.join("ui")).expect("the hash is written");
    let drawn_by: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(drawn_by, [std::ffi::OsString::from("ui-tiny-skia.sha256")]);
}

#[test]
fn layer_groups_split_on_the_arrow() {
    assert_eq!(layer_group("Panel Be1 › STUD"), (Some("Panel Be1"), "STUD"));
    assert_eq!(layer_group("Walls"), (None, "Walls"));
    // A name that only starts or ends with the separator is not grouped.
    assert_eq!(layer_group(" › STUD"), (None, " › STUD"));
}

fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
    crate::app::test_ui(app, iced::Size::new(1400.0, 900.0))
}

#[test]
fn the_right_click_menu_sends_its_items() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(10)), false);
    app.context_menu = Some(Vec2::new(300.0, 200.0));
    let mut ui = simulator(&app);
    ui.click("Hide in view").expect("the menu is shown");
    ui.click("Clear selection").expect("its items");
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        matches!(messages[..], [Message::ContextMenu(MenuItem::Hide), Message::ContextMenu(MenuItem::ClearSelection)]),
        "{messages:?}"
    );
}

#[test]
fn ribbon_buttons_send_messages() {
    let mut app = App::default();
    app.set_model(two_squares());
    let mut ui = simulator(&app);
    ui.click("Wireframe").expect("Wireframe button");
    ui.click("Grid").expect("Grid button");
    ui.click("Save as").expect("Save as button");
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(matches!(messages[0], Message::Mode(RenderMode::Wireframe)), "{messages:?}");
    assert!(matches!(messages[1], Message::ToggleGrid), "{messages:?}");
    assert!(matches!(messages[2], Message::SaveDialog), "{messages:?}");
}

#[test]
fn an_ifcx_file_added_to_an_ifcx_model_layers_over_it() {
    fn source(name: &str, text: &str) -> loaders::Source {
        loaders::Source::Bytes { name: name.into(), data: Arc::new(text.as_bytes().to_vec()) }
    }
    // the load the task would run, done here
    fn finish(app: &mut App) {
        let model = loaders::load_stack(&app.loading_stack.0, &loaders::Progress::default()).map(Arc::new);
        let _ = app.update(Message::Loaded(model));
    }
    let base = r#"{"header": {"ifcxVersion": "ifcx_alpha"}, "imports": [], "schemas": {}, "data": [
            {"path": "w", "attributes": {"bsi::ifc::class": {"code": "IfcWall"},
             "usd::usdgeom::mesh": {"points": [[0,0,0],[1,0,0],[0,0,1]], "faceVertexIndices": [0,1,2]}}}]}"#;
    let overlay = r#"{"header": {"ifcxVersion": "ifcx_alpha"}, "imports": [], "schemas": {}, "data": [
            {"path": "w", "attributes": {"bsi::ifc::prop::FireRating": "R60"}}]}"#;
    let mut app = App::default();
    let _ = app.update(Message::Picked(Some(source("base.ifcx", base))));
    finish(&mut app);
    let _ = app.update(Message::AddPicked(Some(source("rating.ifcx", overlay))));
    assert_eq!(app.loading_stack.0.len(), 2);
    finish(&mut app);
    assert_eq!(app.models.len(), 1, "composed into the open model");
    let model = app.model.clone().unwrap();
    assert_eq!(model.triangle_count(), 1);
    assert!(model.props.values().any(|p| p.contains("R60")));
    // after another kind of file the next IFCX stands on its own
    let _ = app.update(Message::AddPicked(Some(loaders::Source::Bytes {
        name: "tri.obj".into(),
        data: Arc::new(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec()),
    })));
    finish(&mut app);
    assert_eq!(app.models.len(), 2, "{:?}", app.status);
    let _ = app.update(Message::AddPicked(Some(source("rating.ifcx", overlay))));
    assert_eq!(app.loading_stack.0.len(), 1);
}

#[test]
fn add_keeps_models_separate_and_open_replaces_them() {
    fn source(name: &str, x: f32) -> Arc<Model> {
        let layer = crate::model::Layer {
            name: "Walls".into(),
            positions: vec![x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x, 1.0, 0.0],
            indices: vec![0, 1, 2],
            elements: vec![(7, 0, 3)],
            props: vec![(7, serde_json::json!({"source": name}).to_string())],
            ..Default::default()
        };
        Arc::new(Model::new(name.into(), "OBJ", vec![layer]))
    }
    let mut app = App::default();
    app.set_model(source("first.obj", 0.0));
    let _ = app.update(Message::Layer(0, false));
    app.add_model(source("second.obj", 2.0));
    assert_eq!(app.models.len(), 2);
    assert_eq!(app.visible, vec![false, true]);
    let scene = app.model.as_ref().unwrap();
    let first_id = scene.layers[0].elements[0].0;
    let second_id = scene.layers[1].elements[0].0;
    assert_ne!(first_id, second_id, "IDs from separate files must not collide");
    assert!(scene.props[&first_id].contains("first.obj"));
    assert!(scene.props[&second_id].contains("second.obj"));
    let _ = app.update(Message::ModelVisible(1, false));
    assert_eq!(app.visible, vec![false, false]);
    let _ = app.update(Message::ModelVisible(1, true));
    assert_eq!(app.visible, vec![false, true]);
    let _ = app.update(Message::ModelVisible(0, false));
    let _ = app.update(Message::ModelVisible(0, true));
    assert!(!app.visible[0], "a model toggle preserves its hidden layers");
    let mut ui = simulator(&app);
    ui.click("second.obj").expect("model row");
    assert!(ui.into_messages().any(|m| matches!(m, Message::PickModel(1))));
    app.set_model(source("replacement.obj", 4.0));
    assert_eq!(app.models.len(), 1);
    assert_eq!(app.model.as_ref().unwrap().file_name(), "replacement.obj");
    assert_eq!(app.visible, vec![true]);
}

#[test]
fn dragging_and_scrolling_the_viewport_navigates() {
    use iced::mouse;
    let mut app = App::default();
    app.status = Status::Loaded(String::new()); // no overlay over the viewport
    app.model = None;
    let mut ui = simulator(&app);
    let start = iced::Point::new(700.0, 300.0);
    ui.point_at(start);
    ui.simulate([iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))]);
    // the drag grabs where it began, then orbits
    for at in [iced::Point::new(740.0, 310.0), iced::Point::new(780.0, 320.0)] {
        ui.point_at(at);
        ui.simulate([iced::Event::Mouse(mouse::Event::CursorMoved { position: at })]);
    }
    ui.simulate([iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))]);
    ui.simulate([iced::Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 } })]);
    let nav: Vec<Navigate> = ui
        .into_messages()
        .filter_map(|m| match m {
            Message::Navigate(n) => Some(n),
            _ => None,
        })
        .collect();
    assert!(nav.iter().any(|n| matches!(n, Navigate::Grab { orbit: true, .. })), "{nav:?}");
    assert!(nav.iter().any(|n| matches!(n, Navigate::Orbit { dx, dy } if *dx == 80.0 && *dy == 20.0)), "{nav:?}");
    assert!(nav.iter().any(|n| matches!(n, Navigate::Release)), "{nav:?}");
    assert!(nav.iter().any(|n| matches!(n, Navigate::Zoom { steps, .. } if *steps == 1.0)), "{nav:?}");
}

#[test]
fn touch_orbits_pinches_pans_and_taps() {
    use iced::touch::{Event as T, Finger};
    let navigation = |events: &[T], wait: bool| -> Vec<Navigate> {
        let mut app = App::default();
        app.status = Status::Loaded(String::new());
        app.model = None;
        let mut ui = simulator(&app);
        for (i, event) in events.iter().enumerate() {
            if wait && i == 1 {
                std::thread::sleep(std::time::Duration::from_millis(550));
            }
            ui.simulate([iced::Event::Touch(*event)]);
        }
        ui.into_messages().filter_map(|m| if let Message::Navigate(n) = m { Some(n) } else { None }).collect()
    };
    let (one, two) = (Finger(1), Finger(2));
    let p = |x, y| iced::Point::new(x, y);

    // one finger drags: grabs where it went down, orbits from there, and no pick
    let nav = navigation(&[T::FingerPressed { id: one, position: p(700.0, 300.0) }, T::FingerMoved { id: one, position: p(730.0, 310.0) }, T::FingerMoved { id: one, position: p(760.0, 320.0) }, T::FingerLifted { id: one, position: p(760.0, 320.0) }], false);
    assert!(nav.iter().any(|n| matches!(n, Navigate::Orbit { dx, dy } if *dx == 60.0 && *dy == 20.0)), "{nav:?}");
    assert!(!nav.iter().any(|n| matches!(n, Navigate::Pick { .. })), "{nav:?}");

    // a tap picks where the finger went down
    let nav = navigation(&[T::FingerPressed { id: one, position: p(700.0, 300.0) }, T::FingerLifted { id: one, position: p(702.0, 301.0) }], false);
    assert!(nav.iter().any(|n| matches!(n, Navigate::Pick { .. })), "{nav:?}");

    // a long press, then a drag: pan (as a right drag)
    let nav = navigation(&[T::FingerPressed { id: one, position: p(700.0, 300.0) }, T::FingerMoved { id: one, position: p(720.0, 300.0) }, T::FingerMoved { id: one, position: p(740.0, 300.0) }, T::FingerLifted { id: one, position: p(740.0, 300.0) }], true);
    assert!(nav.iter().any(|n| matches!(n, Navigate::Pan { dx, .. } if *dx == 40.0)), "{nav:?}");
    assert!(!nav.iter().any(|n| matches!(n, Navigate::Orbit { .. } | Navigate::Pick { .. })), "{nav:?}");

    // two fingers spread: zoom in about their middle; the last finger alone does not orbit
    let nav = navigation(
        &[
            T::FingerPressed { id: one, position: p(600.0, 300.0) },
            T::FingerPressed { id: two, position: p(800.0, 300.0) },
            T::FingerMoved { id: two, position: p(1000.0, 300.0) },
            T::FingerLifted { id: one, position: p(600.0, 300.0) },
            T::FingerMoved { id: two, position: p(900.0, 350.0) },
            T::FingerLifted { id: two, position: p(900.0, 350.0) },
        ],
        false,
    );
    assert!(nav.iter().any(|n| matches!(n, Navigate::Pinch { steps, dx, .. } if *steps > 0.0 && *dx == 100.0)), "{nav:?}");
    assert!(!nav.iter().any(|n| matches!(n, Navigate::Orbit { .. } | Navigate::Pick { .. })), "{nav:?}");
}

#[test]
fn picks_the_nearest_triangle_and_its_element() {
    use crate::model::Layer;
    // two unit squares facing +Z, at z = 0 (element 10) and z = 1 (element 20)
    let mut positions = Vec::new();
    for z in [0.0, 1.0] {
        positions.extend_from_slice(&[0.0, 0.0, z, 1.0, 0.0, z, 1.0, 1.0, z, 0.0, 1.0, z]);
    }
    let indices = vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    let layer = Layer {
        name: "Walls".into(),
        positions,
        indices,
        elements: vec![(10, 0, 6), (20, 6, 6)],
        props: vec![(20, r#"{"id":"20","category":"Walls","level":"00 begane grond"}"#.into())],
        ..Layer::default()
    };
    let model = Model::new(PathBuf::from("x.rvt"), "Revit", vec![layer]);
    let still = |_: usize, _: u32| Vec3::ZERO;
    let hit = pick_triangle(&model, &[true], Vec3::new(0.3, 0.6, 5.0), Vec3::new(0.0, 0.0, -1.0), &still, &|_| true, &|_, _| false, None);
    let (l, t) = hit.expect("hit");
    assert_eq!(model.layers[l].element_at(t), Some(20));
    let index = PickIndex::new(&model);
    assert_eq!(pick_triangle(&model, &[true], Vec3::new(0.3, 0.6, 5.0), Vec3::new(0.0, 0.0, -1.0), &still, &|_| true, &|_, _| false, Some(&index)), hit);
    assert_eq!(model.element_ranges(20), vec![(0, 6, 6)]);
    let props = model.element_props(20);
    assert!(props.contains(&("level".to_string(), "00 begane grond".to_string())), "{props:?}");
    assert!(pick_triangle(&model, &[false], Vec3::new(0.3, 0.6, 5.0), Vec3::new(0.0, 0.0, -1.0), &still, &|_| true, &|_, _| false, None).is_none());
    assert!(pick_triangle(&model, &[true], Vec3::new(3.0, 0.6, 5.0), Vec3::new(0.0, 0.0, -1.0), &still, &|_| true, &|_, _| false, None).is_none());
    // a section box below z = 0.5 cuts the upper square away: the lower one is hit
    let below = |p: Vec3| p.z < 0.5;
    let (l, t) = pick_triangle(&model, &[true], Vec3::new(0.3, 0.6, 5.0), Vec3::new(0.0, 0.0, -1.0), &still, &below, &|_, _| false, None).expect("hit");
    assert_eq!(model.layers[l].element_at(t), Some(10));
}

#[test]
fn the_pick_index_skips_blocks_and_finds_the_same_triangle() {
    use crate::model::Layer;
    // 1000 unit squares in a row at x = 2i, facing +Z, and a ray down onto each of a few
    let mut layer = Layer { name: "Row".into(), ..Layer::default() };
    for i in 0..1000u32 {
        let x = 2.0 * i as f32;
        layer.positions.extend_from_slice(&[x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0]);
        layer.indices.extend_from_slice(&[4 * i, 4 * i + 1, 4 * i + 2, 4 * i, 4 * i + 2, 4 * i + 3]);
    }
    let model = Model::new(PathBuf::from("row.obj"), "OBJ", vec![layer]);
    let index = PickIndex::new(&model);
    assert_eq!(index.layers[0].len(), 2000_usize.div_ceil(TRI_BLOCK));
    let still = |_: usize, _: u32| Vec3::ZERO;
    let down = Vec3::new(0.0, 0.0, -1.0);
    for x in [0.3, 255.5, 256.7, 1400.2, 1998.9, 1999.5] {
        let origin = Vec3::new(x, 0.6, 5.0);
        let plain = pick_triangle(&model, &[true], origin, down, &still, &|_| true, &|_, _| false, None);
        assert_eq!(pick_triangle(&model, &[true], origin, down, &still, &|_| true, &|_, _| false, Some(&index)), plain, "x = {x}");
        assert_eq!(plain.is_some(), x.rem_euclid(2.0) < 1.0, "x = {x}");
    }
    // a slanted ray, across many blocks
    let slanted = Vec3::new(-0.3, 0.0, -1.0);
    let origin = Vec3::new(1001.0, 0.5, 2.0);
    assert_eq!(
        pick_triangle(&model, &[true], origin, slanted, &still, &|_| true, &|_, _| false, Some(&index)),
        pick_triangle(&model, &[true], origin, slanted, &still, &|_| true, &|_, _| false, None),
    );
}

#[test]
fn the_pick_index_finds_what_a_walk_past_every_triangle_finds_and_looks_at_few() {
    use crate::model::Layer;
    // three layers of triangles strewn about, from numbers that are the same every time
    let mut seed = 7u32;
    let mut next = move || { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 8) as f32 / (1u32 << 24) as f32 };
    let layers: Vec<Layer> = (0..3).map(|l| {
        let mut layer = Layer { name: format!("{l}"), ..Layer::default() };
        for i in 0..12_000u32 {
            let at = [100.0 * (i / 300) as f32 / 40.0 + next(), 100.0 * next(), 20.0 * next()];
            for _ in 0..3 { layer.positions.extend(at.map(|v| v + 3.0 * next())); }
            layer.indices.extend([3 * i, 3 * i + 1, 3 * i + 2]);
        }
        layer
    }).collect();
    let model = Model::new(PathBuf::from("strewn.obj"), "OBJ", layers);
    let index = PickIndex::new(&model);
    let still = |_: usize, _: u32| Vec3::ZERO;
    let (looked, mut hits) = (std::cell::Cell::new(0usize), 0);
    let hidden = |_: usize, _: u32| { looked.set(looked.get() + 1); false };
    let all = |_: usize, _: u32| false;
    for n in 0..300 {
        let from = Vec3::new(150.0 * next() - 25.0, 150.0 * next() - 25.0, 40.0 * next() - 10.0);
        let dir = Vec3::new(next() - 0.5, next() - 0.5, 0.4 * (next() - 0.5));
        let visible = [true, n % 3 != 0, true];
        let keep = |p: Vec3| n % 4 != 0 || p.x < 60.0;
        let plain = pick_triangle(&model, &visible, from, dir, &still, &keep, &|_, _| false, None);
        assert_eq!(pick_triangle(&model, &visible, from, dir, &still, &keep, &hidden, Some(&index)), plain, "ray {n}");
        hits += usize::from(plain.is_some());
        // whether something stands before a place on the ray: the nearest hit lies before it
        let Some((l, t)) = plain else {
            assert!(blocks_ray(&model, &visible, from, dir, &still, &keep, &all, Some(&index), f32::INFINITY).is_none(), "ray {n}");
            continue;
        };
        let at = face_at(&model.layers[l], t, from, dir).unwrap().0;
        let way = (at - from).dot(dir) / dir.length_squared();
        for (until, stands) in [(way * 0.99, false), (way * 1.01, true)] {
            for index in [Some(&index), None] {
                assert_eq!(blocks_ray(&model, &visible, from, dir, &still, &keep, &all, index, until).is_some(), stands, "ray {n} until {until}");
            }
        }
    }
    assert!(hits > 50, "{hits}");
    assert!(looked.get() < 300 * 36_000 / 4, "looked at {}", looked.get());
}

/// Two unit squares facing +Z side by side: element 10 at x 0..1, element 20 at x 2..3.
fn two_squares() -> Arc<Model> {
    use crate::model::Layer;
    let mut positions = Vec::new();
    for x in [0.0, 2.0] {
        positions.extend_from_slice(&[x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0]);
    }
    let layer = Layer {
        name: "Walls".into(),
        positions,
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        elements: vec![(10, 0, 6), (20, 6, 6)],
        ..Layer::default()
    };
    Arc::new(Model::new(PathBuf::from("x.rvt"), "Revit", vec![layer]))
}

/// Where world point `p` is in the viewport of `app`, as the viewport reports a click.
fn screen_point(app: &App, p: Vec3) -> (f32, f32) {
    let (w, h) = app.viewport_size;
    let n = (app.camera.view_proj(w / h) * app.model_matrix()).project_point3(p);
    ((n.x + 1.0) * 0.5 * w, (1.0 - n.y) * 0.5 * h)
}

/// A model of one square, element `id`, at x, named `name`.
fn named_square(name: &str, id: u64, x: f32) -> Arc<Model> {
    use crate::model::Layer;
    let layer = Layer {
        name: "Walls".into(),
        positions: vec![x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0],
        indices: vec![0, 1, 2, 0, 2, 3],
        elements: vec![(id, 0, 6)],
        props: vec![(id, format!(r#"{{"Name":"{name}"}}"#))],
        ..Layer::default()
    };
    Arc::new(Model::new(PathBuf::from(format!("{name}.rvt")), "Revit", vec![layer]))
}

#[test]
fn a_file_written_again_can_be_read_again_in_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("structure.obj");
    let square = |x: f32| format!("v {x} 0 0\nv {} 0 0\nv {x} 1 0\nf 1 2 3\n", x + 1.0);
    std::fs::write(&path, square(0.0)).unwrap();
    let mut app = App::default();
    app.set_model(named_square("architect", 7, 0.0));
    app.add_model(Arc::new(loaders::load(&path).unwrap()));
    app.models[1].placed.moved = glam::DVec3::new(5.0, 0.0, 0.0);
    let _ = app.update(Message::LookAtFiles);
    assert!(!app.newer_file(0) && !app.newer_file(1));
    // another program writes it
    std::fs::write(&path, square(3.0)).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
    let _ = app.update(Message::LookAtFiles);
    assert!(app.newer_file(1) && !app.newer_file(0));
    let mut ui = test_ui(&app, iced::Size::new(1400.0, 1000.0));
    assert!(ui.find("Newer version on disk").is_ok());
    drop(ui);
    let _ = app.update(Message::RereadModel(1));
    assert_eq!(app.replacing, Some(1));
    let _ = app.update(Message::Loaded(loaders::load(&path).map(Arc::new)));
    assert_eq!((app.models.len(), app.models[1].placed.moved.x), (2, 5.0), "in its place, moved as it was");
    assert!(!app.newer_file(1));
    // what this program writes itself is not news
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(later + std::time::Duration::from_secs(5)).unwrap();
    app.saved_to(&path);
    let _ = app.update(Message::LookAtFiles);
    assert!(!app.newer_file(1));
}

#[test]
fn a_hidden_or_detached_distant_model_does_not_change_the_fit() {
    use serde_json::json;
    let mut app = App::default();
    app.set_model(named_square("building", 7, 0.0));
    let target = app.camera.target;
    app.add_model(named_square("map", 8, 65000.0));
    let _ = app.update(Message::ModelVisible(1, false));
    app.fit();
    assert!(app.camera.target.distance(target) < 0.01);
    app.place_model_command(&json!({"action":"remove","model":1})).unwrap();
    assert_eq!(app.models.len(), 1);
    assert_eq!(app.visible.len(), 1);
    assert!(app.place_model_command(&json!({"action":"remove","model":0})).is_err());
}

#[test]
fn a_picked_model_moves_by_two_points_its_zero_point_along() {
    let mut app = App::default();
    app.set_model(named_square("architect", 7, 0.0));
    app.add_model(named_square("structure", 8, 5.0));
    let _ = app.update(Message::PickModel(1));
    let _ = app.update(Message::MoveModelByPoints);
    assert_eq!(app.moving_model, Some((1, 0)));
    assert_eq!(app.measure.tool, Some(Tool::Line));
    // the line from a corner of the second square to the first square's corner
    app.measure.results.push(crate::measure::Measurement::Mark { kind: crate::measure::MarkKind::Line, points: vec![Vec3::new(5.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0)] });
    app.move_model_by_line();
    assert_eq!(app.models[1].placed.moved, glam::DVec3::new(-5.0, 0.0, 0.0));
    assert!(app.moving_model.is_none() && app.measure.tool.is_none() && app.measure.results.is_empty(), "the line is not kept");
    let scene = app.model.clone().unwrap();
    assert_eq!(scene.layers[1].positions[0], scene.layers[0].positions[0], "the squares lie on each other");
    let Status::Loaded(said) = &app.status else { panic!("{:?}", app.status) };
    assert!(said.contains("structure.rvt moved by -5.000"), "{said}");
    // Esc stops a move begun
    let _ = app.update(Message::MoveModelByPoints);
    let _ = app.update(Message::Escape);
    assert!(app.moving_model.is_none() && app.measure.tool.is_none());
}

#[test]
fn a_picked_model_is_aligned_by_two_pairs_of_points_turning_it() {
    let mut app = App::default();
    app.set_model(named_square("architect", 7, 0.0));
    app.add_model(named_square("structure", 8, 5.0));
    let _ = app.update(Message::PickModel(1));
    let _ = app.update(Message::AlignModelByPairs);
    assert!(app.align_pairs && app.moving_model == Some((1, 0)));
    let line = |a: Vec3, b: Vec3| crate::measure::Measurement::Mark { kind: crate::measure::MarkKind::Line, points: vec![a, b] };
    // where the second square's corners are, before
    let scene = app.model.clone().unwrap();
    let p = |layer: usize, k: usize| Vec3::new(scene.layers[layer].positions[3 * k], scene.layers[layer].positions[3 * k + 1], scene.layers[layer].positions[3 * k + 2]);
    let (a0, a1) = (p(1, 0), p(1, 1));
    // the first line alone does not move it yet
    let (b0, b1) = (Vec3::new(20.0, 10.0, 0.0), Vec3::new(20.0, 10.0, 0.0) + Vec3::new(-(a1 - a0).y, (a1 - a0).x, 0.0));
    app.measure.results.push(line(a0, b0));
    app.move_model_by_line();
    assert!(app.moving_model.is_some(), "it waits for the second pair");
    app.measure.results.push(line(a1, b1));
    app.move_model_by_line();
    assert!(app.moving_model.is_none() && !app.align_pairs && app.measure.results.is_empty());
    assert!((app.models[1].placed.turned - 90.0).abs() < 1e-6, "{}", app.models[1].placed.turned);
    // its corners lie on the points they were laid on
    let scene = app.model.clone().unwrap();
    let p = |layer: usize, k: usize| Vec3::new(scene.layers[layer].positions[3 * k], scene.layers[layer].positions[3 * k + 1], scene.layers[layer].positions[3 * k + 2]);
    assert!(p(1, 0).distance(b0) < 1e-3 && p(1, 1).distance(b1) < 1e-3, "{:?} {:?}", p(1, 0), p(1, 1));
}

#[test]
fn the_remote_lists_places_and_aligns_the_models() {
    use serde_json::json;
    let mut app = App::default();
    app.set_model(named_square("architect", 7, 0.0));
    app.add_model(named_square("structure", 8, 5.0));
    let listed = app.place_model_command(&json!({ "action": "list" })).unwrap();
    assert_eq!(listed["models"][1]["file"], "structure.rvt");
    // set by file name: moved and turned
    let set = app.place_model_command(&json!({ "action": "set", "model": "structure.rvt", "moved": [1.0, 2.0, 0.0], "turned": 10.0 })).unwrap();
    assert_eq!(set["models"][1]["moved"], json!([1.0, 2.0, 0.0]));
    assert_eq!(app.models[1].placed.turned, 10.0);
    // aligned by two pairs of points, as the viewport has them
    let scene = app.model.clone().unwrap();
    let p = |k: usize| Vec3::new(scene.layers[1].positions[3 * k], scene.layers[1].positions[3 * k + 1], scene.layers[1].positions[3 * k + 2]);
    let (a0, a1) = (p(0), p(1));
    let to = |v: Vec3| [v.x as f64 + 3.0, v.y as f64, v.z as f64];
    let aligned = app.place_model_command(&json!({ "action": "align", "model": 1, "pairs": [{ "from": [a0.x, a0.y, a0.z], "to": to(a0) }, { "from": [a1.x, a1.y, a1.z], "to": to(a1) }] })).unwrap();
    assert!(aligned["said"].as_str().unwrap().contains("aligned"), "{aligned}");
    assert!((app.models[1].placed.turned - 10.0).abs() < 1e-4, "a pure shift keeps the turn: {} {a0:?} {a1:?}", app.models[1].placed.turned);
    let scene = app.model.clone().unwrap();
    let moved = Vec3::new(scene.layers[1].positions[0], scene.layers[1].positions[1], scene.layers[1].positions[2]);
    assert!(moved.distance(a0 + Vec3::X * 3.0) < 1e-3, "{moved:?}");
    assert!(app.place_model_command(&json!({ "action": "set", "model": 5 })).is_err());
}

/// A square of a file whose world origin and information (site placement, map conversion) are given.
fn square_in_the_world(name: &str, id: u64, anchor: glam::DVec3, info: &[(&str, &str)]) -> Arc<Model> {
    let mut model = Arc::try_unwrap(named_square(name, id, 0.0)).ok().expect("a fresh model");
    model.origins = vec![crate::model::Origin { anchor: Some(anchor), shift: glam::DVec3::ZERO }];
    model.project.info = info.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    Arc::new(model)
}

#[test]
fn a_coordinate_base_places_each_model_by_its_internal_origin_site_or_map_point() {
    use glam::DVec3;
    use serde_json::json;
    let mut app = App::default();
    app.set_model(square_in_the_world("architect", 7, DVec3::new(100.0, 200.0, 0.0), &[
        ("IFC site placement (metres)", "1, 2, 0"), ("Georeference eastings, northings (m)", "155000.000, 463000.000"), ("Georeference height (m)", "0.000"),
    ]));
    app.add_model(square_in_the_world("structure", 8, DVec3::new(110.0, 205.0, 0.0), &[
        ("IFC site placement (metres)", "4, 5, 0"), ("IFC true north (degrees)", "30.0000"), ("Georeference eastings, northings (m)", "155010.500, 463005.000"), ("Georeference height (m)", "1.000"),
    ]));
    // as loaded, meshes lie by their internal origins
    assert_eq!(app.models[1].placed.moved, DVec3::ZERO);
    assert_eq!(app.model.as_ref().unwrap().origins[1].shift, DVec3::ZERO);
    // by the world: the second file puts its origin 10, 5 from the first's
    assert!(app.set_base(1, origin::Base::World).unwrap().contains("structure.rvt placed by world"));
    assert_eq!(app.models[1].placed.moved, DVec3::new(10.0, 5.0, 0.0));
    assert_eq!(app.model.as_ref().unwrap().origins[1].shift, DVec3::new(10.0, 5.0, 0.0));
    // internal origins on one spot again: worked out from the file, not from the move before
    app.set_base(1, origin::Base::Internal).unwrap();
    assert_eq!(app.models[1].placed.moved, DVec3::ZERO);
    // the site placements on one spot: the second's site comes where the first's origin lies
    app.set_base(1, origin::Base::Site).unwrap();
    assert_eq!(app.models[1].placed.moved, DVec3::new(106.0, 200.0, 0.0));
    assert_eq!(app.models[1].placed.base, "site");
    // the map: the second file's zero lies 10.5, 5, 1 from the first's, and its internal origin
    // 10, 5 further from that zero than the first's from its own
    app.set_base(1, origin::Base::Map).unwrap();
    assert_eq!(app.models[1].placed.moved, DVec3::new(20.5, 10.0, 1.0));
    assert_eq!(app.models[1].placed.turned, 0.0);
    // a typed move is no base any more; the file's own coordinates are the base 'as loaded'
    app.set_base(1, origin::Base::Loaded).unwrap();
    assert_eq!((app.models[1].placed.moved, app.models[1].placed.base.as_str()), (DVec3::ZERO, ""));
    // the remote reports what the files hold and places by a base
    let listed = app.place_model_command(&json!({ "action": "list" })).unwrap();
    assert_eq!(listed["models"][1]["file_holds"]["site_placement"], json!([4.0, 5.0, 0.0]));
    assert_eq!(listed["models"][1]["file_holds"]["true_north"], json!(30.0));
    assert_eq!(listed["models"][0]["file_holds"]["true_north"], json!(null));
    let placed = app.place_model_command(&json!({ "action": "base", "model": "structure.rvt", "base": "world" })).unwrap();
    assert_eq!(placed["models"][1]["moved"], json!([10.0, 5.0, 0.0]));
    assert_eq!(placed["models"][1]["base"], "world");
    assert!(app.place_model_command(&json!({ "action": "base", "model": 1, "base": "nowhere" })).is_err());
    let typed = app.place_model_command(&json!({ "action": "set", "model": 1, "moved": [1.0, 0.0, 0.0] })).unwrap();
    assert_eq!(typed["models"][1]["base"], "", "a move typed after is no base");
    // why the second lies off: its origin in the world, its site, its map point and its north are
    // not those of the first, and by the world it comes nearest
    app.set_base(1, origin::Base::Loaded).unwrap();
    let report = app.place_model_command(&json!({ "action": "report" })).unwrap();
    let second = &report["models"][1];
    assert_eq!((second["file"].as_str(), second["world_origin"].clone()), (Some("structure.rvt"), json!([110.0, 205.0, 0.0])));
    let said = second["findings"].to_string();
    assert!(said.contains("difference 10; 5; 0 m") && said.contains("Site placement: 4; 5; 0") && said.contains("Choose ‘World coordinates’"), "{said}");
    assert!((second["distance_by_base"]["world"].as_f64().unwrap() - 125.0f64.sqrt()).abs() < 1e-3, "{second}");
    assert_eq!(report["models"][0]["findings"], json!([]));
    assert!(report["text"].as_str().unwrap().contains("True north (°)\t–\t30"), "{}", report["text"]);
    // in the right pane: the reasons at once, the places side by side on request
    app.picked_model = Some(1);
    let shows = |app: &App, words: &str| {
        let look = openaec_ui::design::Look::new(Default::default(), openaec_ui::design::WorkspaceSetting::Theme, openaec_ui::design::StatusbarSetting::Theme);
        test_ui_of(iced::Size::new(400.0, 1600.0), app.placement_section(look, Language::English, app.picked_model).unwrap()).find(words).is_ok()
    };
    assert!(shows(&app, "Compare the placements") && !shows(&app, "Placed by"));
    let _ = app.update(Message::Origin(origin::Message::Report(true)));
    assert!(shows(&app, "Placed by") && shows(&app, "structure.rvt: 110; 205; 0 ≠") && shows(&app, "architect.rvt: 100; 200; 0"));
    let _ = app.update(Message::Origin(origin::Message::CopyReport(Language::English)));
    // a file without a map conversion says so
    let mut bare = App::default();
    bare.set_model(named_square("architect", 7, 0.0));
    assert!(bare.set_base(0, origin::Base::Map).unwrap_err().contains("no map conversion"));
}

#[test]
fn each_placing_of_a_model_is_one_step_to_take_back() {
    use glam::DVec3;
    use origin::{Message as Origin, Moves};
    let mut app = App::default();
    app.set_model(square_in_the_world("architect", 7, DVec3::ZERO, &[]));
    app.add_model(square_in_the_world("structure", 8, DVec3::new(10.0, 5.0, 0.0), &[]));
    let _ = app.update(Message::PickModel(1));
    assert!(!app.can_undo(), "a model that is added is no step");
    let stands = |app: &App| {
        let e = &app.models[1];
        (e.placed.moved, e.placed.turned, e.placed.zero, e.placed.base.clone(), e.discipline.clone())
    };
    let line = |a: Vec3, b: Vec3| crate::measure::Measurement::Mark { kind: crate::measure::MarkKind::Line, points: vec![a, b] };
    let typed = |app: &mut App, moves, text: &str| {
        let _ = app.update(Message::Origin(Origin::Typed(moves, 0, text.into())));
        let _ = app.update(Message::Origin(Origin::Done(moves)));
    };
    let ways: [(&str, &dyn Fn(&mut App)); 8] = [
        ("a move typed", &|app| typed(app, Moves::Model, "3")),
        ("the zero point typed", &|app| typed(app, Moves::Zero, "2")),
        ("a turn typed", &|app| {
            let _ = app.update(Message::Origin(Origin::Turn("30".into())));
            let _ = app.update(Message::Origin(Origin::Turned));
        }),
        ("a base", &|app| { let _ = app.update(Message::Origin(Origin::Base(origin::Base::World))); }),
        ("who made it", &|app| {
            let _ = app.update(Message::Origin(Origin::Label(0, "Structure".into())));
            let _ = app.update(Message::Origin(Origin::Labelled(0)));
        }),
        ("two points", &|app| {
            let _ = app.update(Message::MoveModelByPoints);
            app.measure.results.push(line(Vec3::ZERO, Vec3::new(0.0, 4.0, 0.0)));
            app.move_model_by_line();
            app.keep_model_history();
        }),
        ("two pairs", &|app| {
            let _ = app.update(Message::AlignModelByPairs);
            app.measure.results.push(line(Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0)));
            app.measure.results.push(line(Vec3::X, Vec3::new(1.0, 2.0, 0.0)));
            app.move_model_by_line();
            app.keep_model_history();
        }),
        ("a base for all", &|app| { let _ = app.update(Message::Origin(Origin::ProjectBase(origin::Base::Internal))); }),
    ];
    let mut stood = vec![(stands(&app), app.model.as_ref().unwrap().origins[1].shift)];
    for (how, place) in &ways {
        let mark = app.step_mark();
        place(&mut app);
        assert_eq!(app.step_mark().0, mark.0 + 1, "{how} is one step");
        stood.push((stands(&app), app.model.as_ref().unwrap().origins[1].shift));
        assert_ne!(stood[stood.len() - 1].0, stood[stood.len() - 2].0, "{how} changes something");
    }
    // back to how it was opened, one at a time, the scene with it; and all of it again
    for (k, (how, _)) in ways.iter().enumerate().rev() {
        let _ = app.update(Message::Undo);
        assert_eq!((stands(&app), app.model.as_ref().unwrap().origins[1].shift), stood[k], "{how} taken back");
    }
    assert!(!app.can_undo() && app.models_base.is_empty());
    for (k, (how, _)) in ways.iter().enumerate() {
        let _ = app.update(Message::Redo);
        assert_eq!((stands(&app), app.model.as_ref().unwrap().origins[1].shift), stood[k + 1], "{how} made again");
    }
    assert_eq!(app.models_base, "internal");
    // the same place typed again is no step, and neither is a model added after it
    let mark = app.step_mark();
    let _ = app.update(Message::Origin(Origin::Base(origin::Base::Internal)));
    app.add_model(named_square("other", 9, 40.0));
    app.keep_model_history();
    assert_eq!(app.step_mark(), mark);
}

#[test]
fn the_base_of_the_project_places_every_model_and_those_added_later() {
    use glam::DVec3;
    use serde_json::json;
    let world = |name: &str, id: u64, x: f64| square_in_the_world(name, id, DVec3::new(100.0 + x, 200.0, 0.0), &[]);
    let mut app = App::default();
    app.set_model(world("architect", 7, 0.0));
    app.add_model(world("structure", 8, 10.0));
    assert_eq!(app.models[1].placed.moved, DVec3::ZERO);
    let set = app.place_model_command(&json!({ "action": "base", "all": true, "base": "world" })).unwrap();
    assert_eq!((set["models"][0]["moved"].clone(), set["models"][1]["moved"].clone()), (json!([0.0, 0.0, 0.0]), json!([10.0, 0.0, 0.0])));
    // the pane of a model says so
    let _ = app.update(Message::PickModel(1));
    assert!(test_ui(&app, iced::Size::new(1400.0, 1400.0)).find("All models, new ones too").is_ok());
    // one that is added takes it, in the scene too
    app.add_model(world("services", 9, 25.0));
    assert_eq!((app.models[2].placed.moved, app.models[2].placed.base.as_str()), (DVec3::new(25.0, 0.0, 0.0), "world"));
    assert_eq!(app.model.as_ref().unwrap().origins[2].shift, DVec3::new(25.0, 0.0, 0.0));
    // one without a world origin stays as it was loaded, and that is said
    app.add_model(named_square("sketch", 10, 3.0));
    assert_eq!(app.models[3].placed.moved, DVec3::ZERO);
    let Status::Loaded(said) = &app.status else { panic!("{:?}", app.status) };
    assert!(said.contains("sketch.rvt: The file holds no world origin"), "{said}");
    // the project keeps it, and a file added to the project opened again is placed by it; one the
    // project holds stands where it was put by hand
    app.models[2].placed.moved = DVec3::new(7.0, 0.0, 0.0);
    let folder = std::env::temp_dir();
    let mut project = app.project_now(&folder);
    assert_eq!(project.base, "world");
    let place = |name: &str, moved: [f64; 3]| crate::app::project_file::Source { path: format!("{name}.rvt"), visible: true, moved, zero: [0.0; 3], turned: 0.0, discipline: String::new(), party: String::new(), pattern: String::new(), base: String::new(), metadata: Default::default() };
    project.models = vec![place("architect", [0.0; 3]), place("structure", [7.0, 0.0, 0.0])];
    let mut again = App::default();
    again.project_opening = Some(crate::app::project_file::Opening { project, folder: PathBuf::new(), missing: Vec::new() });
    again.set_model(world("architect", 7, 0.0));
    again.add_model(world("structure", 8, 10.0));
    again.settle_project();
    assert_eq!(again.models[1].placed.moved, DVec3::new(7.0, 0.0, 0.0));
    again.add_model(world("services", 9, 25.0));
    assert_eq!(again.models[2].placed.moved, DVec3::new(25.0, 0.0, 0.0));
    // another project has no base of its own yet
    again.set_model(world("architect", 7, 0.0));
    assert!(again.models_base.is_empty());
}

#[test]
fn a_model_moved_in_a_project_is_a_change_to_save() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = App::default();
    for (name, id) in [("architect", 7), ("structure", 8)] {
        let mut model = Arc::try_unwrap(named_square(name, id, 0.0)).ok().unwrap();
        model.path = folder.path().join(format!("{name}.ifc"));
        app.add_model(Arc::new(model));
    }
    let _ = app.update(Message::PickModel(1));
    let step = |app: &mut App, x: &str| {
        let _ = app.update(Message::Origin(origin::Message::Typed(origin::Moves::Model, 0, x.into())));
        let _ = app.update(Message::Origin(origin::Message::Done(origin::Moves::Model)));
    };
    // with no project there is nothing that would keep it
    step(&mut app, "1");
    assert!(!app.unsaved());
    app.write_project(&folder.path().join("site.project.ifcx"), true).unwrap();
    assert!(!app.unsaved());
    step(&mut app, "2");
    assert!(app.unsaved());
    let _ = app.update(Message::Undo);
    assert!(!app.unsaved(), "back as it was saved");
    let _ = app.update(Message::Redo);
    app.write_project(&folder.path().join("site.project.ifcx"), true).unwrap();
    assert!(!app.unsaved());
}

#[test]
fn a_new_revision_takes_the_place_and_turn_of_the_model_it_replaces() {
    let mut app = App::default();
    app.set_model(named_square("architect", 7, 0.0));
    app.add_model(named_square("structure", 8, 5.0));
    app.models[1].placed.moved = glam::DVec3::new(1.0, 2.0, 0.0);
    app.models[1].placed.turned = 15.0;
    app.models[1].visible = false;
    app.replace_model(1, named_square("structure_rev2", 9, 5.0));
    let entry = &app.models[1];
    assert_eq!(entry.model.file_name(), "structure_rev2.rvt");
    assert_eq!((entry.placed.moved, entry.placed.turned, entry.visible), (glam::DVec3::new(1.0, 2.0, 0.0), 15.0, false));
    assert_eq!(app.models[0].layers, 0..1);
    assert_eq!(app.models[1].layers, 1..2);
    let Status::Loaded(said) = &app.status else { panic!("{:?}", app.status) };
    assert!(said.contains("replaced by structure_rev2.rvt"), "{said}");
}

#[test]
fn a_new_revision_keeps_who_made_the_model_and_says_what_changed_from_the_old_one() {
    use crate::model::Layer;
    // a square per element, each with its GlobalId: the file numbers differ between the revisions
    let revision = |name: &str, items: &[(u64, &str, f32)]| {
        let mut layer = Layer { name: "Walls".into(), ..Layer::default() };
        for (k, (id, guid, x)) in items.iter().enumerate() {
            let base = (k * 4) as u32;
            layer.positions.extend([*x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, *x, 1.0, 0.0]);
            layer.elements.push((*id, layer.indices.len() as u32, 6));
            layer.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            layer.props.push((*id, format!(r#"{{"GlobalId":"{guid}"}}"#)));
        }
        Arc::new(Model::new(PathBuf::from(format!("{name}.rvt")), "Revit", vec![layer]))
    };
    let mut app = App::default();
    app.set_model(named_square("architect", 7, 0.0));
    app.add_model(revision("structure", &[(1, "wall", 0.0), (2, "slab", 3.0), (3, "beam", 6.0)]));
    app.models[1].discipline = "Structure".into();
    app.models[1].party = "Engineer BV".into();
    app.models[1].placed.pattern = "structure*.rvt".into();
    app.replace_model(1, revision("structure_rev2", &[(11, "wall", 0.0), (12, "slab", 4.0), (14, "column", 9.0)]));
    let entry = &app.models[1];
    assert_eq!((entry.discipline.as_str(), entry.party.as_str(), entry.placed.pattern.as_str()), ("Structure", "Engineer BV", "structure*.rvt"), "who made it and which revisions fit stay");
    let Status::Loaded(said) = &app.status else { panic!("{:?}", app.status) };
    assert!(said.contains("1 new, 1 gone, 1 changed, 1 the same"), "{said}");
}

#[test]
fn an_added_model_is_laid_on_the_first_by_the_grids_they_share() {
    use crate::model::GridLine;
    let with_grids = |name: &str, id: u64, x: f32, off: [f32; 2]| {
        let mut model = (*named_square(name, id, x)).clone();
        let g = |n: &str, a: [f32; 2], b: [f32; 2]| GridLine { name: n.into(), a: [a[0] + off[0], a[1] + off[1], 0.0], b: [b[0] + off[0], b[1] + off[1], 0.0], rise: 0.0, bare: [false; 2] };
        model.project.grids = vec![g("1", [0.0, -5.0], [0.0, 5.0]), g("A", [-5.0, 0.0], [5.0, 0.0]), g("2", [6.0, -5.0], [6.0, 5.0])];
        Arc::new(model)
    };
    let mut app = App::default();
    // the architect's square at x 10 with its grids from 10; the structural engineer's the same
    // square at x 0 with its grids from 0: once laid on each other the squares coincide
    app.set_model(with_grids("architect", 7, 10.0, [10.0, 3.0]));
    app.add_model(with_grids("structure", 8, 0.0, [0.0, 0.0]));
    assert_eq!(app.models[1].placed.moved, glam::DVec3::new(10.0, 3.0, 0.0));
    let Status::Loaded(said) = &app.status else { panic!("{:?}", app.status) };
    assert!(said.contains("structure.rvt laid on the first model by 3 grids"), "{said}");
    let scene = app.model.clone().unwrap();
    let x = |layer: usize| scene.layers[layer].positions[0];
    assert_eq!(x(1), x(0), "the squares lie on each other");
    // a model without shared grids stays where it is
    app.add_model(named_square("other", 9, 40.0));
    assert_eq!(app.models[2].placed.moved, glam::DVec3::ZERO);
}

/// Two unit squares facing +Z, element 10 at z = 0 under element 20 at z = 1.
fn stacked_squares() -> Arc<Model> {
    use crate::model::Layer;
    let mut positions = Vec::new();
    for z in [0.0, 1.0] {
        positions.extend_from_slice(&[0.0, 0.0, z, 1.0, 0.0, z, 1.0, 1.0, z, 0.0, 1.0, z]);
    }
    let layer = Layer {
        name: "Slabs".into(),
        positions,
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        elements: vec![(10, 0, 6), (20, 6, 6)],
        ..Layer::default()
    };
    Arc::new(Model::new(PathBuf::from("x.rvt"), "Revit", vec![layer]))
}

/// The flags of the unit of element `id`.
fn element_flags(app: &App, id: u64) -> u8 {
    let unit = app.explode_index.as_ref().and_then(|i| i.element_unit(id)).expect("unit");
    app.units.get(unit).map_or(0, |s| s[3] as u8)
}

#[test]
fn hide_hides_selected_units_and_clears_selection() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(20)), false);
    let _ = app.update(Message::HideSelection);
    assert_eq!(element_flags(&app, 20) & UNIT_HIDDEN, UNIT_HIDDEN);
    assert_eq!(element_flags(&app, 10), 0);
    assert!(app.sel.is_empty());
}

#[test]
fn isolate_hides_everything_else() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(20)), false);
    let _ = app.update(Message::IsolateSelection);
    assert_eq!(element_flags(&app, 10) & UNIT_HIDDEN, UNIT_HIDDEN);
    assert_eq!(element_flags(&app, 20) & UNIT_HIDDEN, 0);
    assert!(app.sel.contains(Pickable::Element(20)));
}

#[test]
fn show_all_clears_hidden() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(20)), false);
    let _ = app.update(Message::HideSelection);
    let _ = app.update(Message::ShowAllElements);
    assert!(app.hidden.is_empty());
    assert_eq!(element_flags(&app, 20), 0);
}

#[test]
fn hidden_elements_revealed_show_in_their_colour_and_are_made_to_show_again() {
    let mut app = App::default();
    app.set_model(two_squares());
    let look = |app: &App, id: u64| {
        let unit = app.explode_index.as_ref().and_then(|i| i.element_unit(id)).expect("unit");
        app.unit_looks.get(unit).copied().unwrap_or([0.0; 4])
    };
    app.click(Some(Pickable::Element(20)), false);
    let _ = app.update(Message::HideSelection);
    assert_eq!(element_flags(&app, 20) & UNIT_HIDDEN, UNIT_HIDDEN);
    assert!(!app.selection_hidden(), "nothing is selected");
    // revealed: the hidden one is drawn again, in magenta; the one that shows is faint
    let _ = app.update(Message::ToggleRevealHidden);
    assert!(app.reveal_hidden);
    assert_eq!(element_flags(&app, 20) & UNIT_HIDDEN, 0, "drawn, to be seen and picked");
    let [r, g, b] = suite_app::app::selecting::REVEALED;
    let magenta = ((u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)) + 1) as f32;
    assert_eq!(look(&app, 20), [magenta, magenta, 0.0, 0.0]);
    assert_eq!(look(&app, 10), [0.0, 0.0, 0.0, 1.0], "halftone");
    assert!(app.hidden.len() == 1, "it is still hidden in the view itself");
    // hiding the other one while revealed turns it magenta too
    app.click(Some(Pickable::Element(10)), false);
    assert!(!app.selection_hidden());
    let _ = app.update(Message::HideSelection);
    assert_eq!(look(&app, 10)[0], magenta);
    // Unhide brings the selected hidden one back: faint as the rest, and no longer hidden
    app.click(Some(Pickable::Element(20)), false);
    assert!(app.selection_hidden());
    let _ = app.update(Message::UnhideSelection);
    assert_eq!(look(&app, 20), [0.0, 0.0, 0.0, 1.0]);
    assert!(app.hidden.len() == 1 && !app.selection_hidden());
    // the mode off: the view as it is now, one shown as it was and one hidden
    let _ = app.update(Message::ToggleRevealHidden);
    assert!(!app.reveal_hidden);
    assert_eq!(element_flags(&app, 20) & UNIT_HIDDEN, 0);
    assert_eq!(look(&app, 20), [0.0; 4]);
    assert_eq!(element_flags(&app, 10) & UNIT_HIDDEN, UNIT_HIDDEN);
}

#[test]
fn fitting_frames_the_model_not_a_stray_far_away() {
    use crate::model::Layer;
    // a slab of 200 triangles from 0,0 to 10,10, and one triangle a thousand kilometres away
    let mut positions = Vec::new();
    let mut elements = Vec::new();
    for k in 0..100 {
        let (x, y) = ((k % 10) as f32, (k / 10) as f32);
        elements.push((k as u64 + 1, 6 * k, 6));
        positions.extend_from_slice(&[x, y, 0.0, x + 1.0, y, 0.0, x + 1.0, y + 1.0, 0.0, x, y, 0.0, x + 1.0, y + 1.0, 0.0, x, y + 1.0, 0.0]);
    }
    elements.push((1000, 600, 3));
    positions.extend_from_slice(&[1.0e6, 0.0, 0.0, 1.0e6 + 1.0, 0.0, 0.0, 1.0e6, 1.0, 0.0]);
    let indices = (0..positions.len() as u32 / 3).collect();
    let layer = Layer { name: "Map".into(), positions, indices, elements, ..Layer::default() };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("map.blend"), "Blender", vec![layer])));
    app.fit();
    assert!(app.camera.target.distance(Vec3::new(5.0, 5.0, 0.0)) < 1e-3, "{:?}", app.camera.target);
    assert!(app.camera.scene_radius < 10.0, "{}", app.camera.scene_radius);
}

#[test]
fn pick_passes_through_hidden_element() {
    let mut app = App::default();
    app.set_model(stacked_squares());
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let (x, y) = screen_point(&app, Vec3::new(0.5, 0.5, 1.0));
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
    assert_eq!(app.sel.primary(), Some(Pickable::Element(20)));
    let _ = app.update(Message::HideSelection);
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
    assert_eq!(app.sel.primary(), Some(Pickable::Element(10)));
}

#[test]
fn hide_works_for_formats_without_elements() {
    use crate::model::Layer;
    let layer = Layer { name: "Mesh".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0], indices: vec![0, 1, 2], ..Layer::default() };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.obj"), "OBJ", vec![layer])));
    app.click(Some(Pickable::Layer(0)), false);
    let _ = app.update(Message::HideSelection);
    let unit = app.explode_index.as_ref().and_then(|i| i.layer_rest_unit(0)).expect("unit");
    assert_eq!(app.units[unit][3] as u8 & UNIT_HIDDEN, UNIT_HIDDEN);
}

#[test]
fn hidden_survive_add_model() {
    let mut app = App::default();
    app.set_model(named_square("a", 7, 0.0));
    app.click(Some(Pickable::Element(7)), false);
    let _ = app.update(Message::HideSelection);
    app.add_model(named_square("b", 7, 2.0));
    let model = app.model.clone().unwrap();
    let id = model.element_with_key(crate::model::ElementKey { model: 0, source: 7 }).unwrap();
    let other = model.element_with_key(crate::model::ElementKey { model: 1, source: 7 }).unwrap();
    assert_eq!(element_flags(&app, id) & UNIT_HIDDEN, UNIT_HIDDEN);
    assert_eq!(element_flags(&app, other), 0);
}

#[test]
fn explode_and_hidden_combine() {
    let mut app = App::default();
    app.set_model(two_squares());
    let _ = app.update(Message::ToggleExplode);
    let _ = app.update(Message::Explode(0, 50.0));
    app.click(Some(Pickable::Element(20)), false);
    let _ = app.update(Message::HideSelection);
    let unit = app.explode_index.as_ref().and_then(|i| i.element_unit(20)).unwrap();
    assert_ne!(app.units[unit][0], 0.0, "still moved apart");
    assert_eq!(app.units[unit][3] as u8 & UNIT_HIDDEN, UNIT_HIDDEN);
}

#[test]
fn a_right_click_selects_what_lies_there_and_its_menu_hides_it() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let (x, y) = screen_point(&app, Vec3::new(0.5, 0.5, 0.0));
    let _ = app.update(Message::Navigate(Navigate::Context { x, y, width: w, height: h }));
    assert_eq!(app.sel.items(), &[Pickable::Element(10)]);
    assert_eq!(app.context_menu, Some(Vec2::new(x, y)));
    let _ = app.update(Message::ContextMenu(MenuItem::Hide));
    assert!(app.context_menu.is_none(), "choosing closes the menu");
    assert_eq!(app.hidden.len(), 1);
    assert!(app.sel.is_empty());
    let _ = app.update(Message::Undo);
    assert!(app.hidden.is_empty(), "undo brings it back");
}

#[test]
fn a_right_click_keeps_the_selection_it_lies_in() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let ((x1, y1), (x2, y2)) = (screen_point(&app, Vec3::new(0.5, 0.5, 0.0)), screen_point(&app, Vec3::new(2.5, 0.5, 0.0)));
    let _ = app.update(Message::Navigate(Navigate::Pick { x: x1, y: y1, width: w, height: h, add: false }));
    let _ = app.update(Message::Navigate(Navigate::Pick { x: x2, y: y2, width: w, height: h, add: true }));
    let both = [Pickable::Element(10), Pickable::Element(20)];
    let _ = app.update(Message::Navigate(Navigate::Context { x: x2, y: y2, width: w, height: h }));
    assert_eq!(app.sel.items(), &both, "a right click in the selection keeps it");
    // Esc closes the menu first, and keeps the selection
    let _ = app.update(Message::Escape);
    assert!(app.context_menu.is_none());
    assert_eq!(app.sel.items(), &both);
    // empty space keeps the selection too; moving the camera closes the menu
    let _ = app.update(Message::Navigate(Navigate::Context { x: 2.0, y: 2.0, width: w, height: h }));
    assert_eq!(app.sel.items(), &both);
    assert!(app.context_menu.is_some());
    let _ = app.update(Message::Navigate(Navigate::Orbit { dx: 5.0, dy: 0.0 }));
    assert!(app.context_menu.is_none());
    // isolating from the menu hides nothing of the selection
    let _ = app.update(Message::Navigate(Navigate::Context { x: x1, y: y1, width: w, height: h }));
    let _ = app.update(Message::ContextMenu(MenuItem::Isolate));
    assert!(app.hidden.is_empty() && app.context_menu.is_none());
}

#[test]
fn box_select_skips_what_the_section_cuts_away() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    // a section box around the first square only
    app.section = Some(SectionBox::around(&Bounds { min: [-0.5, -0.5, -1.0], max: [1.5, 1.5, 1.0] }));
    app.section_on = true;
    let (w, h) = app.viewport_size;
    let (x0, y0) = screen_point(&app, Vec3::new(-0.5, 1.5, 0.0));
    let (x1, y1) = screen_point(&app, Vec3::new(3.5, -0.5, 0.0));
    let _ = app.update(Message::Navigate(Navigate::Box { x0, y0, x1, y1, width: w, height: h, done: true, add: true }));
    assert_eq!(app.sel.items(), &[Pickable::Element(10)]);
}

#[test]
fn box_select_finds_structural_nodes_and_members() {
    use bim_structural::{sam_id, IdKind};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/bim-structural/tests/fixtures/portal_frame.samjson");
    let model = crate::loaders::load(&path).expect("portal frame");
    let el = |source| model.structural[0].element_of(source).expect("a structural object");
    let mut want = vec![el(sam_id(IdKind::Node, 1)), el(sam_id(IdKind::Node, 2)), el(sam_id(IdKind::Member, 1))];
    want.sort_unstable();
    let mut app = App::default();
    app.set_model(Arc::new(model));
    app.camera.set_preset(ViewPreset::Front);
    app.fit();
    // a window around the left column (x = 0): its two nodes and the column, wholly inside
    let (w, h) = app.viewport_size;
    let (ax, ay) = screen_point(&app, Vec3::new(-0.5, 0.0, 5.0));
    let (bx, by) = screen_point(&app, Vec3::new(0.5, 0.0, -1.0));
    let (x0, x1) = (ax.min(bx), ax.max(bx));
    let _ = app.update(Message::Navigate(Navigate::Box { x0, y0: ay, x1, y1: by, width: w, height: h, done: true, add: true }));
    let mut got: Vec<u64> = app.sel.items().iter().filter_map(|i| match i { Pickable::Element(id) => Some(*id), _ => None }).collect();
    got.sort_unstable();
    assert_eq!(got, want);
}

#[test]
fn hiding_drops_the_measure_highlight() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let _ = app.update(Message::Measure(Tool::Distance));
    let (x, y) = screen_point(&app, Vec3::new(0.5, 0.5, 0.0));
    let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: w, height: h }));
    app.hover_last = None;
    assert!(app.measure.hover.is_some());
    app.click(Some(Pickable::Element(10)), false);
    let _ = app.update(Message::HideSelection);
    assert!(app.measure.hover.is_none(), "looked again: nothing shown there");
}

#[test]
fn select_where_selects_all_matches() {
    use crate::model::Layer;
    let layer = Layer {
        name: "Walls".into(),
        positions: vec![0.0; 27],
        indices: (0..9).collect(),
        elements: vec![(1, 0, 3), (2, 3, 3), (3, 6, 3)],
        props: vec![(1, r#"{"level":"00"}"#.into()), (2, r#"{"level":"01"}"#.into()), (3, r#"{"level":"00"}"#.into())],
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.rvt"), "Revit", vec![layer])));
    app.click(Some(Pickable::Element(2)), false);
    let _ = app.update(Message::SelectWhere("level".into(), "00".into()));
    assert_eq!(app.sel.items(), &[Pickable::Element(1), Pickable::Element(3)]);
}

#[test]
fn select_layer_of_selection() {
    use crate::model::Layer;
    let walls = two_squares().layers[0].clone();
    let mesh = Layer { name: "Mesh".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0], indices: vec![0, 1, 2], ..Layer::default() };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.rvt"), "Revit", vec![walls, mesh])));
    app.click(Some(Pickable::Element(20)), false);
    let _ = app.update(Message::SelectLayerOfSelection);
    assert_eq!(app.sel.items(), &[Pickable::Element(20), Pickable::Element(10)]);
    app.click(Some(Pickable::Layer(1)), true);
    let _ = app.update(Message::SelectLayerOfSelection);
    assert_eq!(app.sel.len(), 3);
}

#[test]
fn ctrl_drag_box_adds_what_it_holds() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let (x0, y0) = screen_point(&app, Vec3::new(-0.5, 1.5, 0.0));
    let (x1, y1) = screen_point(&app, Vec3::new(3.5, -0.5, 0.0));
    let _ = app.update(Message::Navigate(Navigate::Box { x0, y0, x1, y1, width: w, height: h, done: false, add: true }));
    assert!(app.box_select.is_some(), "drawn while dragging");
    let _ = app.update(Message::Navigate(Navigate::Box { x0, y0, x1, y1, width: w, height: h, done: true, add: true }));
    assert!(app.box_select.is_none());
    assert_eq!(app.sel.len(), 2);
}

#[test]
fn undo_restores_hidden_and_layers() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(10)), false);
    let _ = app.update(Message::HideSelection);
    let _ = app.update(Message::Layer(0, false));
    assert!(!app.visible[0]);
    let _ = app.update(Message::Undo);
    assert!(app.visible[0]);
    assert_eq!(element_flags(&app, 10) & UNIT_HIDDEN, UNIT_HIDDEN);
    let _ = app.update(Message::Undo);
    assert_eq!(element_flags(&app, 10) & UNIT_HIDDEN, 0);
    let _ = app.update(Message::Redo);
    assert_eq!(element_flags(&app, 10) & UNIT_HIDDEN, UNIT_HIDDEN);
}

#[test]
fn no_entry_for_noop() {
    let mut app = App::default();
    app.set_model(two_squares());
    let _ = app.update(Message::ShowAllElements);
    let _ = app.update(Message::Layer(0, true));
    assert!(!app.history.can_undo());
}

#[test]
fn undo_survives_add_model() {
    let mut app = App::default();
    app.set_model(named_square("a", 7, 0.0));
    app.click(Some(Pickable::Element(7)), false);
    let _ = app.update(Message::HideSelection);
    app.add_model(named_square("b", 7, 2.0));
    let id = app.model.as_ref().unwrap().element_with_key(crate::model::ElementKey { model: 0, source: 7 }).unwrap();
    assert_eq!(element_flags(&app, id) & UNIT_HIDDEN, UNIT_HIDDEN);
    let _ = app.update(Message::Undo);
    assert_eq!(element_flags(&app, id) & UNIT_HIDDEN, 0);
    assert_eq!(app.visible.len(), 2, "the added model's layer stays");
}

#[test]
fn ids_stay_the_same_after_add() {
    let mut app = App::default();
    let name = |app: &App, id: u64| app.model.as_ref().unwrap().element_props(id).first().map(|p| p.1.clone());
    app.set_model(named_square("a", 7, 0.0));
    app.add_model(named_square("b", 7, 2.0));
    assert_eq!(name(&app, 7).as_deref(), Some("a"), "the first model keeps its ids");
    let b = app.model.as_ref().unwrap().element_with_key(crate::model::ElementKey { model: 1, source: 7 }).unwrap();
    app.add_model(named_square("c", 7, 4.0));
    assert_eq!(name(&app, 7).as_deref(), Some("a"));
    assert_eq!(name(&app, b).as_deref(), Some("b"), "an added model keeps its ids when the next is added");
}

#[test]
fn keys_survive_add_model() {
    let mut app = App::default();
    app.set_model(named_square("a", 7, 0.0));
    let key = app.model.as_ref().unwrap().element_key(7);
    let before = app.model.as_ref().unwrap().element_props(7);
    app.add_model(named_square("b", 7, 2.0));
    let model = app.model.clone().unwrap();
    let id = model.element_with_key(key).expect("still there");
    // what the element had stays; the model it comes from is told besides
    let mut after = model.element_props(id);
    after.retain(|(key, value)| !(key == "SourceModel" && value == "a.rvt"));
    assert_eq!(after, before);
}

#[test]
fn unit_keys_round_trip_after_add() {
    let mut app = App::default();
    app.set_model(named_square("a", 7, 0.0));
    app.add_model(named_square("b", 7, 2.0));
    let index = app.explode_index.clone().unwrap();
    for unit in 1..index.len() {
        let key = app.unit_key(index.owner(unit).unwrap());
        assert_eq!(app.unit_of_key(key), Some(unit));
    }
    assert_eq!(app.unit_key(UnitOwner::LayerRest(1)), UnitKey::LayerRest { model: 1, layer: 0 });
}

#[test]
fn ctrl_click_adds_and_removes() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(20)), false);
    app.click(Some(Pickable::Element(10)), true);
    assert_eq!(app.sel.len(), 2);
    assert_eq!(app.sel.primary(), Some(Pickable::Element(20)));
    app.click(Some(Pickable::Element(10)), true);
    assert_eq!(app.sel.len(), 1);
}

#[test]
fn plain_click_on_empty_space_clears_but_ctrl_click_keeps() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(10)), false);
    app.click(None, true);
    assert_eq!(app.sel.len(), 1);
    assert_eq!(app.selected, Some((0, Some(10))));
    app.click(None, false);
    assert!(app.sel.is_empty());
    assert_eq!(app.selected, None);
    assert!(app.selection.is_empty());
}

#[test]
fn ctrl_pick_reaches_click_with_add() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let (x, y) = screen_point(&app, Vec3::new(0.5, 0.5, 0.0));
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
    let (x, y) = screen_point(&app, Vec3::new(2.5, 0.5, 0.0));
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: true }));
    assert_eq!(app.sel.items(), &[Pickable::Element(10), Pickable::Element(20)]);
    assert_eq!(app.selection, vec![(0, 0, 6), (0, 6, 6)]);
}

#[test]
fn selected_units_carry_the_selected_flag() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.click(Some(Pickable::Element(20)), false);
    let index = app.explode_index.clone().expect("units");
    let flags = |id: u64| app.units[index.element_unit(id).expect("unit")][3] as u8;
    assert_eq!(flags(20) & UNIT_SELECTED, UNIT_SELECTED);
    assert_eq!(flags(10), 0);
}

#[test]
fn orbit_holds_the_selection_on_screen_and_restores_the_marked_pivot() {
    for ortho in [false, true] {
        let mut app = App::default();
        app.set_model(two_squares());
        app.viewport_size = (1000., 800.);
        app.camera.ortho = ortho;
        app.camera.target = Vec3::new(1.2, 0.1, 0.);
        app.camera.distance = 6.;
        let mark = Vec3::new(0.3, 0.3, 0.);
        app.nav.marked = Some(mark);
        for (id, x) in [(20, 2.5), (10, 1.5)] {
            app.click(Some(Pickable::Element(id)), id == 10);
            let pivot = Vec3::new(x, 0.5, 0.);
            let screen = |app: &App| app.camera.view_proj(1.25).project_point3(pivot).truncate();
            let start = screen(&app);
            let eye = app.camera.eye();
            let _ = app.update(Message::Navigate(Navigate::Grab { x: 30., y: 40., width: 1000., height: 800., orbit: true }));
            assert_eq!(app.pivot_overlay().unwrap().at, pivot);
            for _ in 0..6 {
                let _ = app.update(Message::Navigate(Navigate::Orbit { dx: 55., dy: -9. }));
                assert!(screen(&app).distance(start) < 1e-4);
            }
            assert!(eye.distance(app.camera.eye()) > 1.);
            let _ = app.update(Message::Navigate(Navigate::Release));
            let _ = app.update(Message::Cube(CubeEvent::Orbit { dx: 50., dy: 20. }));
            assert!(screen(&app).distance(start) < 1e-4);
            let _ = app.update(Message::Cube(CubeEvent::OrbitEnd));
        }
        app.click(None, false);
        assert_eq!(app.orbit_anchor(), Some(mark));
    }
}

#[test]
fn with_a_section_box_an_orbit_turns_about_the_point_pressed_on() {
    let mut app = App::default();
    app.set_model(two_squares());
    app.viewport_size = (1000., 800.);
    app.camera.target = Vec3::new(1.2, 0.1, 0.);
    app.camera.distance = 6.;
    // the element selected lies outside the box
    app.click(Some(Pickable::Element(20)), false);
    app.section = Some(crate::section::SectionBox::around(&crate::model::Bounds { min: [0., 0., -0.5], max: [1., 1., 0.5] }));
    app.section_on = true;
    let pressed = Vec3::new(0.25, 0.75, 0.);
    let at = app.camera.view_proj(1.25).project_point3(pressed);
    let grab = |x: f32, y: f32| Message::Navigate(Navigate::Grab { x, y, width: 1000., height: 800., orbit: true });
    let _ = app.update(grab((at.x + 1.) * 500., (1. - at.y) * 400.));
    assert!(app.pivot_overlay().unwrap().at.distance(pressed) < 1e-2, "{:?}", app.nav.pivot);
    let _ = app.update(Message::Navigate(Navigate::Release));
    // beside the box: about its middle, not about what is cut away
    let _ = app.update(grab(1., 1.));
    assert!(app.pivot_overlay().unwrap().at.distance(Vec3::new(0.5, 0.5, 0.)) < 1e-3, "{:?}", app.nav.pivot);
}

#[test]
fn the_exploded_view_is_picked_and_framed_where_it_is_drawn() {
    let mut app = App::default();
    app.set_model(two_squares());
    let model = app.model.clone().unwrap();
    let _ = app.update(Message::ToggleExplode);
    let _ = app.update(Message::Explode(0, 100.0));
    // no levels: elements mode; the middle is x 1.5, so the squares move by -2 and +2
    let down = Vec3::new(0.0, 0.0, -1.0);
    let shift = |l: usize, i: u32| app.explode_offset(l, i);
    let hit = pick_triangle(&model, &[true], Vec3::new(4.5, 0.5, 5.0), down, &shift, &|_| true, &|_, _| false, None);
    assert_eq!(hit.map(|(l, t)| model.layers[l].element_at(t)), Some(Some(20)));
    assert!(pick_triangle(&model, &[true], Vec3::new(2.5, 0.5, 5.0), down, &shift, &|_| true, &|_, _| false, None).is_none());
    let b = app.world_bounds().unwrap();
    assert_eq!((b.min[0], b.max[0]), (-2.0, 5.0));
    app.selection = model.element_ranges(20);
    let s = app.selection_bounds().unwrap();
    assert_eq!((s.min[0], s.max[0]), (4.0, 5.0));
    // off: back at rest, the amounts kept for the next time
    let _ = app.update(Message::ToggleExplode);
    let b = app.world_bounds().unwrap();
    assert_eq!((b.min[0], b.max[0], app.explode[0]), (0.0, 3.0, 100.0));
    assert!(app.explode_offsets.iter().all(|o| *o == [0.0; 4]));
}

#[test]
fn explode_controls_send_messages() {
    let mut app = App::default();
    app.set_model(two_squares());
    let _ = app.update(Message::ToggleExplode);
    let _ = app.update(Message::Explode(2, 40.0));
    let mut ui = simulator(&app);
    // no levels: the storeys button is disabled
    ui.click("Storeys").expect("Storeys button");
    ui.click("Elements").expect("Elements button");
    ui.click("Reset").expect("Reset button");
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(matches!(messages[..], [Message::ExplodeMode(ExplodeMode::Elements), Message::ResetExplode]), "{messages:?}");
}

#[test]
fn dimension_in_3d_uses_two_snaps_then_an_offset_in_empty_space() {
    use crate::model::Layer;
    let layer = Layer {
        name: "Plate".into(),
        positions: vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.obj"), "OBJ", vec![layer])));
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let vp = app.camera.view_proj(w / h);
    let screen = |p: Vec3| {
        let n = vp.project_point3(p);
        ((n.x + 1.0) * 0.5 * w, (1.0 - n.y) * 0.5 * h)
    };

    app.modeller.in_modeller = true;
    let _ = app.update(Message::DimensionTool(true));
    let pick = |app: &mut App, (x, y)| {
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
    };
    let (ax, ay) = screen(Vec3::ZERO);
    let a = (ax - 2., ay + 2.);
    let b = screen(Vec3::new(1.99, 0.01, 0.));
    {
        pick(&mut app, a);
        pick(&mut app, a);
        assert_eq!(app.measure.picks.len(), 1);
        pick(&mut app, b);
        assert!(app.measure.placing_dimension() && app.measure.results.is_empty());
        assert!(app.hover_request.is_some());
        let _ = app.update(Message::Escape);
        assert!(app.measure.picks.is_empty() && app.measure.tool == Some(Tool::Dimension));
    }
    pick(&mut app, a);
    pick(&mut app, b);
    let (x, y) = screen(Vec3::new(1., -0.25, 0.));
    let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: w, height: h }));
    let preview = app.measure.dimension_at(vp, x, y, w, h).unwrap();
    pick(&mut app, (x, y));
    let _ = app.update(Message::Escape);
    assert!(app.measure.tool.is_none());
    let [saved] = app.document.dimensions_3d.as_slice() else { panic!("expected one placed dimension") };
    let dim = crate::measure::Measurement::from_dimension(saved);
    assert!((dim.value().1 - 2.).abs() < 1e-5);
    assert!(dim.anchor().distance(preview.anchor()) < 1e-5);
    assert!(dim.anchor().distance(Vec3::new(1., -0.25, 0.)) < 0.002);
    let placed = app.document.dimensions_3d.clone();
    let _ = app.update(Message::Undo);
    assert!(app.document.dimensions_3d.is_empty());
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.dimensions_3d, placed);
    let _ = app.update(Message::DeleteDimension3d(0));
    assert!(app.document.dimensions_3d.is_empty());
}

#[test]
fn measures_between_two_clicked_corners() {
    use crate::model::Layer;
    let layer = Layer {
        name: "Plate".into(),
        positions: vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.obj"), "OBJ", vec![layer])));
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let vp = app.camera.view_proj(w / h);
    let screen = |p: Vec3| {
        let n = vp.project_point3(p);
        ((n.x + 1.0) * 0.5 * w, (1.0 - n.y) * 0.5 * h)
    };
    let _ = app.update(Message::Measure(Tool::Distance));
    // a few pixels off the corners: they snap
    for (corner, off) in [(Vec3::new(0.0, 0.0, 0.0), 0.01), (Vec3::new(2.0, 1.0, 0.0), -0.01)] {
        let (x, y) = screen(corner + Vec3::new(off, off, 0.0));
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
    }
    assert_eq!(app.measure.results.len(), 1);
    let (_, d) = app.measure.results[0].value();
    assert!((d - 5f64.sqrt()).abs() < 1e-5, "{d}");
    assert!(app.selected.is_none(), "measuring does not select");
    let _ = app.update(Message::Escape);
    assert!(app.measure.tool.is_none());
}

#[test]
fn hovering_highlights_what_the_click_takes() {
    use crate::measure::hover::SnapKind;
    use crate::model::Layer;
    let layer = Layer {
        name: "Plate".into(),
        positions: vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.obj"), "OBJ", vec![layer])));
    app.camera.set_preset(ViewPreset::Top);
    app.fit();
    let (w, h) = app.viewport_size;
    let vp = app.camera.view_proj(w / h);
    let screen = |p: Vec3| {
        let n = vp.project_point3(p);
        ((n.x + 1.0) * 0.5 * w, (1.0 - n.y) * 0.5 * h)
    };
    let hover = |app: &mut App, x: f32, y: f32| {
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: w, height: h }));
        app.hover_last = None; // no pause between the looks of a test
    };
    // nothing to measure: nothing highlighted
    let (x, y) = screen(Vec3::new(1.0, 0.5, 0.0));
    hover(&mut app, x, y);
    assert!(app.measure.hover.is_none());

    let _ = app.update(Message::Measure(Tool::Distance));
    hover(&mut app, x, y);
    assert_eq!(app.measure.hover.as_ref().map(|h| h.kind), Some(SnapKind::Face));
    // 3 px from the corner (0, 0): the corner
    let (cx, cy) = screen(Vec3::ZERO);
    hover(&mut app, cx + 3.0, cy - 2.0);
    let highlighted = app.measure.hover.clone().expect("hover");
    assert_eq!(highlighted.kind, SnapKind::Corner);
    // the click lands a pixel or two off: it takes the highlighted corner
    let _ = app.update(Message::Navigate(Navigate::Pick { x: cx + 5.0, y: cy - 3.0, width: w, height: h, add: false }));
    assert_eq!(app.measure.picks, vec![highlighted.snap]);
    // orbiting drops the highlight; leaving the viewport too
    hover(&mut app, x, y);
    let _ = app.update(Message::Navigate(Navigate::Orbit { dx: 5.0, dy: 0.0 }));
    assert!(app.measure.hover.is_none());
    hover(&mut app, x, y);
    let _ = app.update(Message::Navigate(Navigate::HoverOff));
    assert!(app.measure.hover.is_none());
    // the layer under the cursor is hidden (a shortcut, remote control): the highlight goes,
    // and a click there measures nothing
    hover(&mut app, x, y);
    assert!(app.measure.hover.is_some());
    let _ = app.update(Message::Layer(0, false));
    assert!(app.measure.hover.is_none(), "looked again: nothing shown there");
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
    assert_eq!(app.measure.picks.len(), 1, "only the corner from before");
}

#[test]
fn load_fraction_grows_and_stays_below_one() {
    use loaders::Phase;
    let mut last = 0.0;
    for (phase, t) in [(Phase::Read, 0.0), (Phase::Read, 5.0), (Phase::Convert, 0.0), (Phase::Convert, 60.0), (Phase::Scene, 9.0)] {
        let f = load_fraction(phase, t, true);
        assert!(f >= last && f < 1.0, "{phase:?} {t}: {f}");
        last = f;
    }
}

#[test]
fn the_section_box_takes_over_a_level_or_upright_plane() {
    use crate::model::Layer;
    // a unit cube's top and bottom
    let layer = Layer {
        name: "Cube".into(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        indices: vec![0, 1, 2, 3, 4, 5],
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.obj"), "OBJ", vec![layer])));
    app.plane = Some(SectionPlane { normal: Vec3::Z, offset: 0.4 });
    let _ = app.update(Message::ToggleSection);
    let b = app.active_section().expect("box on");
    assert!(app.plane.is_none());
    assert!((b.max.z - 0.4).abs() < 1e-6, "{b:?}");
    // a sloped plane stays next to the box
    let _ = app.update(Message::ToggleSection);
    app.plane = Some(SectionPlane { normal: Vec3::new(0.0, 0.6, 0.8), offset: 0.4 });
    let _ = app.update(Message::ToggleSection);
    assert!(app.active_section().is_some() && app.plane.is_some());
}

#[test]
fn reset_puts_the_section_plane_back_where_it_was_placed() {
    use crate::model::Layer;
    let layer = Layer {
        name: "Cube".into(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        indices: vec![0, 1, 2, 3, 4, 5],
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("x.obj"), "OBJ", vec![layer])));
    let placed = SectionPlane { normal: Vec3::new(0.0, 0.6, 0.8), offset: 0.4 };
    (app.plane, app.plane_placed) = (Some(placed), Some(placed));
    let _ = app.update(Message::PlaneMove(0.2));
    let _ = app.update(Message::FlipPlane);
    assert_ne!(app.plane, Some(placed));
    let _ = app.update(Message::ResetSection);
    assert_eq!(app.plane, Some(placed));
    assert!(!app.plane_picking);
}

#[test]
fn save_writes_where_it_saved_last_and_another_model_forgets_it() {
    let mut app = App::default();
    app.set_model(two_squares());
    // nothing saved yet: Save asks where (a test has no dialog, it names the file)
    let _ = app.update(Message::Save);
    assert_eq!(app.save_target, None);
    let path = PathBuf::from("walls.ifc");
    let _ = app.update(Message::SavePicked(Some(path.clone())));
    assert_eq!(app.save_target, Some(SaveTarget::Model(path.clone(), export::IfcSchema::Ifc4)));
    assert!(matches!(app.status, Status::Saving { .. }));
    // saved: Save writes there again, in the same schema
    app.status = Status::Loaded(String::new());
    app.save_schema = export::IfcSchema::Ifc4x3;
    let _ = app.update(Message::Save);
    assert!(matches!(&app.status, Status::Saving { file, .. } if file == "walls.ifc"), "{:?}", app.status);
    assert_eq!(app.save_schema, export::IfcSchema::default(), "the schema saved with is taken for the save");
    // another model opened: Save asks again
    app.status = Status::Loaded(String::new());
    let _ = app.open(loaders::Source::File(PathBuf::from("other.obj")), false);
    assert_eq!(app.save_target, None);
}

#[test]
fn a_file_dropped_beside_an_open_model_is_added() {
    let mut app = App::default();
    let _ = app.update(Message::Dropped(PathBuf::from("first.obj")));
    assert!(!app.adding_model, "nothing open: it opens");
    app.status = Status::Loaded(String::new());
    app.set_model(two_squares());
    let _ = app.update(Message::Dropped(PathBuf::from("second.obj")));
    assert!(app.adding_model, "a model is open: the file is added to it");
    // a second file dropped while the first loads follows it
    let _ = app.update(Message::Dropped(PathBuf::from("third.obj")));
    assert_eq!(app.add_queue.len(), 1);
}

#[test]
fn counts_are_grouped() {
    assert_eq!(format_count(1234567), "1 234 567");
    assert_eq!(format_count(12), "12");
}
