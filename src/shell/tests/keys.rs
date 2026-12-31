//! Keys in the window: commands by letters, walking, function keys, the splitter and the layout.

use super::*;

#[test]
fn keys_go_through_the_command_list() {
    use iced::keyboard::{Key, Modifiers};
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("g".into()), modifiers: Modifiers::empty() }));
    assert!(!studio.app.grid || App::default().grid != studio.app.grid);
    let left = studio.prefs.left;
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("1".into()), modifiers: Modifiers::CTRL }));
    assert_eq!(studio.prefs.left, !left);
}

#[test]
fn tab_on_a_modelled_element_opens_edit_mode_and_its_keys_are_its_own() {
    use iced::keyboard::{Key, Modifiers};
    use openaec_ui::keyboard::Navigation;
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    // a column: Tab on a floor or a wall opens its sketch, on any other element its points
    let column = studio.app.modeller.model.iter().find(|e| matches!(e.shape, bim_core::Shape::Linear(_))).map(|e| e.id).expect("the demo building has a column or a beam");
    studio.app.select_modelled(column);
    let before = studio.app.modeller.model.clone();
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    let _ = studio.update(Msg::App(Message::DeletePicked));
    let _ = studio.update(Msg::App(Message::Undo));
    assert!(studio.app.modeller.edit.is_none() && studio.app.handles_shown().is_none());
    assert_eq!(studio.app.modeller.model, before);
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::ContextMenu(crate::app::MenuItem::ClearSelection)));
    // nothing selected: Tab moves the focus, edit mode stays shut
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.edit.is_none());
    studio.app.select_modelled(column);
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.edit.is_some(), "Tab edits the points of a linear element");
    // G is edit mode's, not the grid's
    let grid = studio.app.grid;
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("a".into()), modifiers: Modifiers::empty() }));
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("g".into()), modifiers: Modifiers::empty() }));
    assert_eq!(studio.app.grid, grid);
    assert!(studio.app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_some()), "G grabbed the points A picked");
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Named(iced::keyboard::key::Named::Escape), modifiers: Modifiers::empty() }));
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.edit.is_none(), "Tab leaves");
}

#[test]
fn the_tab_key_opens_the_sketch_of_a_curtain_wall_and_a_timber_frame_and_closes_it() {
    use openaec_ui::keyboard::Navigation;
    let mut app = App::default();
    app.add_demo_building();
    let curtain = bim_core::SystemDef { grid: None, start: glam::DVec2::new(30.0, 0.0), end: glam::DVec2::new(36.0, 0.0), base: 0.0, height: 3.0, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
    let glass = curtain.clone().typed_from(&app.library, "system.curtain-wall-aluminium-1500").unwrap();
    let timber = curtain.clone().typed_from(&app.library, "system.timber-frame-140").unwrap();
    let grid = app.modeller.model.grid;
    let walls: Vec<_> = [curtain, glass, timber]
        .into_iter()
        .enumerate()
        .map(|(k, mut s)| {
            (s.start.y, s.end.y) = (k as f64 * 5.0, k as f64 * 5.0);
            app.modeller.model.add(bim_core::Element::in_project(&grid, "Wall", None, bim_core::Shape::System(s))).unwrap()
        })
        .collect();
    app.show_modelled();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    for wall in walls {
        studio.app.select_modelled(wall);
        let _ = studio.update(Msg::Navigate(Navigation::Next));
        let open = studio.app.modeller.sketch.as_ref().and_then(|s| s.element);
        assert_eq!(open, Some(wall));
        let _ = studio.update(Msg::Navigate(Navigation::Next));
        assert!(studio.app.modeller.sketch.is_none() && studio.app.modeller.edit.is_none());
    }
}

#[test]
fn w_a_s_d_walk_in_the_validator_and_in_the_modeller_while_looking_around() {
    use crate::viewport::Navigate;
    use iced::keyboard::{Key, Modifiers};
    let press = |c: &str| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: Modifiers::empty() });
    let mut app = App::default();
    app.set_model(std::sync::Arc::new(crate::model::Model::new(PathBuf::from("box.obj"), "OBJ", Vec::new())));
    let mut studio = Studio::new(app);
    for product in [Product::Viewer, Product::Validator] {
        studio.set_product(product);
        let mode = studio.app.mode;
        let _ = studio.update(press("w"));
        assert!(studio.app.is_walking(), "{product:?}: W walks");
        assert_eq!(studio.app.mode, mode, "{product:?}: W is no longer the wireframe");
        let _ = studio.update(Msg::App(Message::WalkStop));
    }
    // the render modes moved to 4, 5 and 6, beside the views on 0 to 3
    let _ = studio.update(press("5"));
    assert_eq!(studio.app.mode, RenderMode::Wireframe);
    // in the Modeller a letter is a tool, unless the right button looks around
    studio.set_product(Product::Modeller);
    let _ = studio.update(press("d"));
    assert!(!studio.app.is_walking());
    let _ = studio.update(Msg::App(Message::Navigate(Navigate::Hold { x: 100.0, y: 100.0 })));
    let _ = studio.update(press("d"));
    assert!(studio.app.is_walking(), "D walks while looking around");
}

#[test]
fn tapping_di_uses_dimensions_in_the_model_and_on_paper() {
    use iced::keyboard::{Key, Modifiers};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let di = |studio: &mut Studio| {
        let down = |key: &str| Msg::KeyDown(KeyPress { key: Key::Character(key.into()), modifiers: Modifiers::empty() });
        let _ = studio.update(down("d"));
        let _ = studio.update(Msg::App(Message::walk('d', false, false).unwrap()));
        let _ = studio.update(down("i"));
        assert!(!studio.app.is_walking() && !studio.app.modeller.grid_tool && studio.app.modeller.tool.is_none());
    };
    di(&mut studio);
    assert_eq!(studio.app.measure.tool, Some(crate::measure::Tool::Dimension));
    let _ = studio.update(Msg::App(Message::Escape));
    let level = studio.app.document.levels()[0].path.as_str().into();
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    di(&mut studio);
    assert!(studio.app.dimension_tool && studio.app.measure.tool.is_none());
}

#[test]
fn held_wasd_moves_in_3d_and_tapping_wa_still_draws_a_wall() {
    use iced::keyboard::{Key, Modifiers};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let down = |key: char| Msg::KeyDown(KeyPress { key: Key::Character(key.to_string().into()), modifiers: Modifiers::empty() });
    let up = |key: char| Msg::App(Message::walk(key, false, false).unwrap());
    for key in "wasd".chars() {
        let _ = studio.update(down(key));
        studio.start_movement(Instant::now() + Duration::from_millis(170));
        assert!(studio.app.is_walking());
        let _ = studio.update(up(key));
        assert!(!studio.app.is_walking());
        assert!(studio.app.modeller.tool.is_none());
    }
    let _ = studio.update(down('w'));
    let _ = studio.update(Msg::App(Message::WalkStop));
    assert!(studio.movement_keys.is_empty());
    for key in ['w', 'a'] {
        let _ = studio.update(down(key));
        let _ = studio.update(up(key));
    }
    assert!(matches!(studio.app.modeller.tool, Some((crate::app::modeller::ModelTool::Wall, _))));
}

#[test]
fn tl_shows_the_drawings_with_thin_lines_and_back_and_is_kept() {
    let mut studio = modeller();
    for on in [true, false] {
        letter(&mut studio, 't');
        letter(&mut studio, 'l');
        let _ = studio.view();
        assert_eq!((studio.app.thin_lines, studio.prefs.thin_lines, suite_app::pen::is_thin()), (on, on, on));
    }
    assert!(studio.command("view.thin-lines").description().contains("(TL)"));
}

#[test]
fn wt_lays_two_views_beside_each_other_and_one_again() {
    for product in [Product::Modeller, Product::Viewer] {
        let mut studio = modeller();
        let level = studio.app.document.levels()[0].path.clone();
        let _ = studio.app.update(Message::NewPlan(level.as_str().into()));
        let _ = studio.app.update(Message::SelectTab(0));
        studio.set_product(product);
        for on in [true, false] {
            letter(&mut studio, 'w');
            letter(&mut studio, 't');
            let _ = studio.app.update(Message::WalkStop);
            let _ = studio.view();
            assert_eq!((studio.app.beside.is_some(), studio.app.modeller.tool.is_none()), (on, true), "{product:?}");
        }
    }
}

#[test]
fn vv_and_vg_show_what_the_view_shows_with_nothing_picked() {
    for second in ['v', 'g'] {
        let mut studio = modeller();
        studio.app.add_demo_building();
        let id = studio.app.modeller.model.iter().next().unwrap().id;
        studio.app.select_modelled(id);
        studio.prefs.right = false;
        letter(&mut studio, 'v');
        letter(&mut studio, second);
        assert!(studio.prefs.right && studio.app.selected_modelled().is_empty(), "V{second}");
        let _ = studio.view();
    }
}

#[test]
fn f4_frees_the_next_click_of_snaps_and_the_snaps_and_angles_are_kept() {
    use crate::app::modeller::snaps::Snap;
    use iced::keyboard::{key::Named as NamedKey, Key, Modifiers};
    let mut studio = modeller();
    let press = |studio: &mut Studio, key: NamedKey| {
        let _ = studio.update(Msg::KeyDown(KeyPress { key: Key::Named(key), modifiers: Modifiers::empty() }));
    };
    press(&mut studio, NamedKey::F4);
    assert!(studio.app.modeller.snaps_off_once);
    press(&mut studio, NamedKey::F4);
    assert!(!studio.app.modeller.snaps_off_once);
    // a snap switched off and a step of 30 degrees are in the preferences
    let _ = studio.update(Msg::App(Message::SnapToggle(Snap::Middle)));
    let _ = studio.update(Msg::App(Message::AngleStep(30.0)));
    // what changed is written with the message after it
    let _ = studio.update(Msg::App(Message::WalkStop));
    assert!(!studio.prefs.snaps.is(Snap::Middle) && studio.prefs.snaps.is(Snap::End));
    assert_eq!(studio.prefs.angles.step, 30.0);
    // F3 puts them all off for now: what is kept stays
    press(&mut studio, NamedKey::F3);
    assert!(!studio.app.modeller.snaps.is(Snap::End) && studio.prefs.snaps.is(Snap::End));
    let kept: Prefs = serde_json::from_str(&serde_json::to_string(&studio.prefs).unwrap()).unwrap();
    assert_eq!((kept.snaps, kept.angles), (studio.prefs.snaps, studio.prefs.angles));
}

#[test]
fn shift_with_w_runs_at_once_and_shift_on_the_way_changes_the_pace() {
    use iced::keyboard::{Key, Modifiers};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let down = |key: &str, modifiers| Msg::KeyDown(KeyPress { key: Key::Character(key.into()), modifiers });
    let _ = studio.update(down("W", Modifiers::SHIFT));
    assert!(studio.app.is_walking() && studio.app.walking.fast, "no waiting for a second letter");
    // Shift let go: it walks on; pressed again: it runs
    let _ = studio.update(Msg::App(Message::Modifiers(Modifiers::empty())));
    assert!(studio.app.is_walking() && !studio.app.walking.fast);
    let _ = studio.update(Msg::App(Message::Modifiers(Modifiers::SHIFT)));
    assert!(studio.app.walking.fast);
    let _ = studio.update(Msg::App(Message::walk('W', false, true).unwrap()));
    assert!(!studio.app.is_walking() && studio.app.modeller.tool.is_none());
}

/// A drag from point to point of the window goes through the widgets, step by step.
#[test]
fn a_drag_over_the_window_pulls_the_splitter_under_it() {
    let mut studio = Studio::new(App::default());
    let size = iced::Size::new(1400.0, 900.0);
    let was = studio.prefs.left_width;
    // the splitter lies somewhere past the left panel: found by its first press
    let y = 500.0;
    let grip = (0..40).map(|k| was + k as f32 / 2.0 - 5.0).find(|x| {
        let (said, _) = studio.ui_drag(Point::new(*x, y), Point::new(*x, y), size);
        said.iter().any(|m| m.starts_with("SplitterPress"))
    }).expect("the splitter");
    let (said, _) = studio.ui_drag(Point::new(grip, y), Point::new(grip + 60.0, y), size);
    assert!(said.iter().any(|m| m.starts_with("SplitterRelease")), "{said:?}");
    assert!((studio.prefs.left_width - was - 60.0).abs() < 1.0, "{was} {}", studio.prefs.left_width);
}

#[test]
fn a_splitter_drag_follows_the_cursor_within_bounds() {
    let mut studio = Studio::new(App::default());
    let start = studio.prefs.left_width;
    let _ = studio.update(Msg::SplitterPress(Side::Left));
    let _ = studio.update(Msg::SplitterMove(Point::new(300.0, 10.0)));
    let _ = studio.update(Msg::SplitterMove(Point::new(340.0, 10.0)));
    assert_eq!(studio.prefs.left_width, start + 40.0);
    let _ = studio.update(Msg::SplitterMove(Point::new(5000.0, 10.0)));
    assert_eq!(studio.prefs.left_width, PANEL_MAX);
    let _ = studio.update(Msg::SplitterRelease);
    assert!(studio.drag.is_none());
}

#[test]
fn a_window_folded_to_the_taskbar_keeps_the_size_it_had() {
    let mut studio = Studio::new(App::default());
    let size = iced::Size::new(1536.0, 900.0);
    let _ = studio.update(Msg::Sized(size));
    let _ = studio.update(Msg::Sized(iced::Size::new(0.0, 0.0)));
    assert_eq!(studio.layout_size(), size);
    assert!(!studio.compact());
}

#[test]
fn the_compact_layout_follows_the_width_in_layout_units() {
    let mut studio = Studio::new(App::default());
    // a 1500 px window at interface size 1.5: iced reports 1000 layout units
    let _ = studio.update(Msg::Scale(1.5));
    let _ = studio.update(Msg::Resized(1000.0));
    assert!(!studio.compact());
    // twice the interface size on the same window: 750 units, still room for the panels
    let _ = studio.update(Msg::Scale(2.0));
    assert_eq!(studio.width, 750.0);
    assert!(!studio.compact());
    // a 412 px phone at size 1: compact; at 0.75 the same phone is 549 units wide
    let _ = studio.update(Msg::Scale(1.0));
    let _ = studio.update(Msg::Resized(412.0));
    assert!(studio.compact());
    let _ = studio.update(Msg::Scale(0.75));
    assert!((studio.width - 412.0 / 0.75).abs() < 0.01 && studio.compact());
}

#[test]
fn old_preferences_still_load() {
    let old = r#"{"theme":"Forge","language":"Dutch","scale":1.25,"explorer_visible":false}"#;
    let prefs: Prefs = serde_json::from_str(old).unwrap();
    assert_eq!((prefs.theme(), prefs.language, prefs.scale()), (ThemeId::Light, Language::Dutch, 1.25));
}

#[test]
fn escape_cancels_an_imported_component_grab_while_gr_is_still_possible() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    use crate::{model::{Layer, Model}, selection::Pickable};
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.app.set_model(std::sync::Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![Layer {
        positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.],
        indices: vec![0, 1, 2],
        ..Default::default()
    }])));
    studio.app.click(Some(Pickable::Layer(0)), false);
    let press = |key| Msg::Key(KeyPress { key, modifiers: Modifiers::empty() });
    for suffix in ["", "x1"] {
        let _ = studio.update(press(Key::Character("g".into())));
        assert!(studio.app.moving_imported());
        for c in suffix.chars() { let _ = studio.update(press(Key::Character(c.to_string().into()))); }
        let _ = studio.update(press(Key::Named(Named::Escape)));
        assert!(studio.app.modeller.edit.is_none());
        assert!(studio.app.modeller.mesh_changes.is_empty());
    }
}

#[test]
fn f8_switches_ortho_f10_polar_f3_the_snaps_of_objects_and_x_holds_the_line_while_drawing() {
    use crate::app::modeller::snaps::{AxisHold, Snap};
    use iced::keyboard::{key::Named, Key, Modifiers};
    let named = |n: Named| Msg::Key(KeyPress { key: Key::Named(n), modifiers: Modifiers::empty() });
    let press = |c: &str| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: Modifiers::empty() });
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.app.new_model("Level 0");
    assert!(studio.app.modeller.snaps.ortho);
    let _ = studio.update(named(Named::F8));
    assert!(!studio.app.modeller.snaps.ortho, "F8 switches Ortho off");
    let _ = studio.update(named(Named::F8));
    assert!(studio.app.modeller.snaps.ortho);
    assert!(!studio.app.modeller.snaps.polar);
    let _ = studio.update(named(Named::F10));
    assert!(studio.app.modeller.snaps.polar, "F10 switches polar tracking on");
    let _ = studio.update(named(Named::F10));
    assert!(!studio.app.modeller.snaps.polar);
    let _ = studio.update(named(Named::F3));
    assert!(!studio.app.modeller.snaps.end && !studio.app.modeller.snaps.grid, "F3 puts the snaps of objects off");
    let _ = studio.update(named(Named::F3));
    assert!(studio.app.modeller.snaps.end && studio.app.modeller.snaps.grid, "and back on");
    // X holds the line only while a tool draws
    let _ = studio.update(press("x"));
    assert!(studio.app.modeller.axis_hold.is_none());
    studio.app.set_model_tool(Some((suite_modeller::ModelTool::Wall, "Wall")));
    studio.app.modeller.points.push(glam::DVec3::ZERO);
    let _ = studio.update(press("x"));
    assert_eq!(studio.app.modeller.axis_hold, Some(AxisHold::X));
    assert!(studio.app.modeller.snaps.is(Snap::Ortho));
    // < starts the angle after a length
    let _ = studio.update(press("3"));
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("<".into()), modifiers: Modifiers::SHIFT }));
    assert_eq!(studio.app.modeller.length_typed, "3<");
}
