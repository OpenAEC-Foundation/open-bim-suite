//! The Modeller's input behaviour as a whole: the two-letter commands, the function keys, Enter
//! and Space repeating the last command, Esc, and the snaps with their marks.

use crate::app::ext::*;
use crate::app::marks::{DrawKind, MarkPick};
use crate::app::{App, Message};
use openaec_ui::Language;
use suite_modeller::keys::ModelKey;

/// A new model with a floor plan shown from above, and a drawn rectangle on it.
fn plan_with_a_rectangle() -> (App, std::sync::Arc<str>) {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
    let _ = app.update(Message::NewPlan(level));
    app.anim = None;
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = glam::Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
    let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[0.0, 0.0], [4.0, 2.0]])));
    (app, plan)
}

#[test]
fn the_letters_of_the_drawing_commands_start_them_on_a_floor_plan_and_do_nothing_elsewhere() {
    let l = Language::English;
    let mut app = App::default();
    app.new_model("Level 0");
    // no drawing shown: the tools have nowhere to work
    for key in [ModelKey::Trim, ModelKey::Extend, ModelKey::Offset, ModelKey::Label] {
        let _ = app.update(Message::ModelKey(key, l));
    }
    assert!(app.modeller.pair_edit.is_none() && app.modeller.offset.is_none() && app.label_tool.is_none());

    let (mut app, _) = plan_with_a_rectangle();
    let _ = app.update(Message::ModelKey(ModelKey::Trim, l));
    assert_eq!(app.modeller.pair_edit.as_ref().map(|e| e.kind), Some(crate::app::drawn_edit::PairKind::Trim));
    let _ = app.update(Message::ModelKey(ModelKey::Extend, l));
    assert_eq!(app.modeller.pair_edit.as_ref().map(|e| e.kind), Some(crate::app::drawn_edit::PairKind::Extend));
    // the same letters again end the tool, as its button does
    let _ = app.update(Message::ModelKey(ModelKey::Extend, l));
    assert!(app.modeller.pair_edit.is_none());
    let _ = app.update(Message::ModelKey(ModelKey::Label, l));
    assert_eq!(app.label_tool, Some(false));
    let _ = app.update(Message::ModelKey(ModelKey::LevelMark, l));
    assert!(app.note_tool && app.level_tool);
    // Offset takes the shape picked
    let _ = app.update(Message::ModelKey(ModelKey::Offset, l));
    assert!(app.modeller.offset.is_none(), "nothing is picked");
    let _ = app.update(Message::PickMark(Some(MarkPick::Line(0))));
    let _ = app.update(Message::ModelKey(ModelKey::Offset, l));
    assert!(app.modeller.offset.is_some());
}

#[test]
fn esc_puts_a_tool_that_draws_or_labels_on_a_view_away() {
    let l = Language::English;
    let (mut app, _) = plan_with_a_rectangle();
    app.modeller.in_modeller = true;
    let _ = app.update(Message::ModelKey(ModelKey::Label, l));
    assert!(app.label_tool.is_some());
    let _ = app.update(Message::Escape);
    assert!(app.label_tool.is_none());
    app.draw_tool = Some(DrawKind::Rectangle);
    let _ = app.update(Message::Escape);
    assert!(app.draw_tool.is_none());
}

/// A new model in the Modeller.
fn modelling() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.modeller.in_modeller = true;
    app.viewport_size = (1000.0, 800.0);
    app
}

#[test]
fn enter_and_space_run_the_last_command_again_once_nothing_is_running() {
    use suite_modeller::ModelTool;
    let l = Language::English;
    let mut app = modelling();
    // nothing run yet: nothing to repeat
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.tool.is_none());
    // WA: the wall tool; Esc ends it; Enter starts it again, and so does the space bar
    let _ = app.update(Message::ModelKey(ModelKey::Wall, l));
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.tool.is_none());
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
    // while it runs Enter does what it did (it ends the tool), and does not start another
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.tool.is_none());
    let _ = app.update(Message::RepeatCommand);
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
    // a command started from the ribbon is the last one too
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::ModelTool(Some((ModelTool::Slab, "Slab"))));
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::RepeatCommand);
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Slab));
    // Space with a tool on does not start another
    let _ = app.update(Message::ModelKey(ModelKey::Wall, l));
    let _ = app.update(Message::RepeatCommand);
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
}

#[test]
fn escape_ends_the_running_command_and_then_clears_the_selection() {
    use suite_modeller::ModelTool;
    let mut app = modelling();
    app.add_demo_building();
    let wall = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(wall);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    assert!(!app.selected_modelled().is_empty());
    // the first Esc ends the command and leaves the selection
    let _ = app.update(Message::Escape);
    assert!(app.modeller.tool.is_none() && !app.selected_modelled().is_empty());
    // the second clears it
    let _ = app.update(Message::Escape);
    assert!(app.selected_modelled().is_empty());
}

#[test]
fn f3_puts_the_snaps_of_objects_off_and_back_as_they_were() {
    use suite_modeller::snaps::Snap;
    let mut app = modelling();
    let before = app.modeller.snaps;
    assert!(before.is(Snap::End) && before.is(Snap::Ortho));
    // one switch of the status bar was off already: it stays off after the round trip
    let _ = app.update(Message::SnapToggle(Snap::Middle));
    let before = app.modeller.snaps;
    let _ = app.update(Message::SnapsMaster);
    for snap in [Snap::End, Snap::Middle, Snap::Grid, Snap::Line] {
        assert!(!app.modeller.snaps.is(snap), "{snap:?}");
    }
    // Ortho and the rest are no snaps of objects
    assert!(app.modeller.snaps.is(Snap::Ortho) && app.modeller.snaps.is(Snap::Round));
    assert!(app.modeller.snaps_saved.is_some());
    let _ = app.update(Message::SnapsMaster);
    assert_eq!(app.modeller.snaps, before);
    assert!(app.modeller.snaps_saved.is_none());
}

/// A new model seen from above, 10 px per metre, the origin in the middle of 1000 x 800.
fn modelling_from_above() -> App {
    let mut app = modelling();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = glam::Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app
}

fn click_at(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(glam::DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

#[test]
fn a_column_is_snapped_to_by_its_centre_and_the_switch_of_that_snap_puts_it_off() {
    use glam::DVec3;
    use suite_modeller::snaps::Snap;
    use suite_modeller::ModelTool;
    let mut app = modelling_from_above();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    click_at(&mut app, 6.0, 4.0);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let cursor = DVec3::new(6.2, 4.1, 0.0);
    let (x, y) = app.on_screen(cursor, 1000.0, 800.0).unwrap();
    let (p, kind) = app.snapped_as(cursor, x, y, 1000.0, 800.0);
    assert_eq!(kind, Some(Snap::Center));
    assert!((p - DVec3::new(6.0, 4.0, 0.0)).length() < 1e-6, "{p:?}");
    // the switch of the snap at the right of the status bar
    let _ = app.update(Message::SnapToggle(Snap::Center));
    let (p, kind) = app.snapped_as(cursor, x, y, 1000.0, 800.0);
    assert_ne!(kind, Some(Snap::Center));
    assert!((p - DVec3::new(6.0, 4.0, 0.0)).length() > 0.05, "{p:?}");
}

#[test]
fn each_snap_has_its_own_name_and_mark() {
    use suite_modeller::snaps::Snap;
    let dutch: Vec<_> = Snap::ALL.iter().map(|s| s.label(Language::Dutch)).collect();
    let english: Vec<_> = Snap::ALL.iter().map(|s| s.label(Language::English)).collect();
    for names in [&dutch, &english] {
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "{names:?}");
    }
    assert!(dutch.contains(&"Middelpunt") && english.contains(&"Centre") && english.contains(&"Nearest"));
}

/// The ends of the walls of the model, in the order they were made.
fn wall_ends(app: &App) -> Vec<(glam::DVec2, glam::DVec2)> {
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape};
    let grid = app.modeller.model.grid;
    app.modeller
        .model
        .iter()
        .filter_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_typed_distance_may_be_a_sum_and_tab_moves_on_to_the_angle() {
    use glam::{DVec2, DVec3};
    use suite_modeller::ModelTool;
    let mut app = modelling_from_above();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click_at(&mut app, 1.0, 1.0);
    // the cursor points east
    app.modeller.cursor = Some(DVec3::new(5.0, 1.0, 0.0));
    for c in "3*50".chars() {
        assert!(app.tool_digit(c), "{c}");
    }
    // a product, a quotient and a bracket are sums too; what is no sum places nothing
    assert_eq!(app.tool_readout().as_deref(), Some("3*50 = 150 mm"));
    let _ = app.update(Message::ToolTab);
    for c in "90".chars() {
        assert!(app.tool_digit(c));
    }
    assert_eq!(app.modeller.length_typed, "3*50<90");
    assert_eq!(app.tool_readout().as_deref(), Some("3*50 = 150 mm  <90°"));
    // Tab again stays in the angle: one angle only
    let _ = app.update(Message::ToolTab);
    assert_eq!(app.modeller.length_typed, "3*50<90");
    let _ = app.update(Message::MeasureFinish);
    let (a, b) = wall_ends(&app)[0];
    assert!((a - DVec2::new(1.0, 1.0)).length() < 1e-9 && (b - DVec2::new(1.0, 1.15)).length() < 1e-9, "{a} {b}");
    // the chain goes on: 6000/4 and (2+1)*500 east
    app.modeller.cursor = Some(DVec3::new(9.0, 1.15, 0.0));
    for c in "6000/4".chars() {
        assert!(app.tool_digit(c), "{c}");
    }
    assert_eq!(app.tool_readout().as_deref(), Some("6000/4 = 1500 mm"));
    let _ = app.update(Message::MeasureFinish);
    let (_, b) = wall_ends(&app)[1];
    assert!((b - DVec2::new(2.5, 1.15)).length() < 1e-9, "{b}");
    for c in "(2+1)*500".chars() {
        assert!(app.tool_digit(c), "{c}");
    }
    assert_eq!(app.tool_readout().as_deref(), Some("(2+1)*500 = 1500 mm"));
    // an unbalanced or unfinished sum is no length: Enter takes it for typed on, and places nothing
    app.modeller.length_typed = "3*".into();
    let before = wall_ends(&app).len();
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(wall_ends(&app).len(), before);
    // an operator cannot begin a distance or follow another
    app.modeller.length_typed.clear();
    assert!(!app.tool_digit('*') && !app.tool_digit('/') && !app.tool_digit(')'));
    assert!(app.tool_digit('2') && app.tool_digit('+') && !app.tool_digit('*'));
}

#[test]
fn the_right_button_ends_the_command_running_and_returns_to_select() {
    use crate::viewport::Navigate;
    use suite_modeller::ModelTool;
    let right = |app: &mut App| {
        let _ = app.update(Message::Navigate(Navigate::Context { x: 500.0, y: 400.0, width: 1000.0, height: 800.0 }));
    };
    // a wall chain: one click ends it for good, the menu stays shut
    let mut app = modelling_from_above();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click_at(&mut app, 1.0, 1.0);
    click_at(&mut app, 4.0, 1.0);
    assert!(!app.modeller.points.is_empty(), "the chain goes on from the last end");
    right(&mut app);
    assert!(app.modeller.tool.is_none() && app.modeller.points.is_empty() && app.context_menu.is_none());
    assert_eq!(wall_ends(&app).len(), 1);
    // the grid line tool, the offset and a copy end the same way
    app.toggle_grid_tool();
    right(&mut app);
    assert!(!app.modeller.grid_tool && app.context_menu.is_none());
    let wall = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(wall);
    let _ = app.update(Message::ModelKey(ModelKey::Copy, Language::English));
    assert!(app.modeller.transform.is_some());
    right(&mut app);
    assert!(app.modeller.transform.is_none() && app.context_menu.is_none());
    // the selection stays: the menu is for what no command is running
    assert!(!app.selected_modelled().is_empty());
    // with nothing running the right button opens the menu as before
    right(&mut app);
    assert!(app.context_menu.is_some());
}

#[test]
fn the_right_button_ends_the_level_mark_and_the_other_annotation_tools_too() {
    use crate::viewport::Navigate;
    let right = |app: &mut App| {
        let _ = app.update(Message::Navigate(Navigate::Context { x: 500.0, y: 400.0, width: 1000.0, height: 800.0 }));
    };
    let mut app = modelling_from_above();
    let _ = app.update(Message::LevelTool(true));
    assert!(app.note_tool && app.level_tool);
    // the tool stays on after a click: marks go on until the right button or Esc ends it
    right(&mut app);
    assert!(!app.note_tool && app.context_menu.is_none());
    let _ = app.update(Message::DimensionTool(true));
    right(&mut app);
    assert!(!app.dimension_tool && app.context_menu.is_none());
    let _ = app.update(Message::NoteTool(true));
    right(&mut app);
    assert!(!app.note_tool && app.context_menu.is_none());
    // Esc ends the level mark tool as well
    let _ = app.update(Message::LevelTool(true));
    let _ = app.update(Message::Escape);
    assert!(!app.note_tool);
}

/// A model seen from above with one wall from (1, 1) to (4, 1), selected.
fn one_wall_selected() -> App {
    use suite_modeller::ModelTool;
    let mut app = modelling_from_above();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click_at(&mut app, 1.0, 1.0);
    click_at(&mut app, 4.0, 1.0);
    app.set_model_tool(None);
    let wall = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(wall);
    app
}

fn near_ends(app: &App, k: usize, a: (f64, f64), b: (f64, f64)) {
    let (s, e) = wall_ends(app)[k];
    assert!((s - glam::DVec2::new(a.0, a.1)).length() < 1e-6 && (e - glam::DVec2::new(b.0, b.1)).length() < 1e-6, "{s} {e}");
}

#[test]
fn a_distance_typed_in_a_move_goes_the_way_the_cursor_points() {
    use glam::DVec3;
    let l = Language::English;
    let mut app = one_wall_selected();
    let _ = app.update(Message::ModelKey(ModelKey::Move, l));
    assert!(!app.tool_digit('5'), "no distance before the base point");
    click_at(&mut app, 0.0, 6.0);
    // the cursor points east; 500 mm typed
    app.modeller.cursor = Some(DVec3::new(3.0, 6.0, 0.0));
    for c in "500".chars() {
        assert!(app.tool_digit(c));
    }
    assert_eq!(app.tool_readout().as_deref(), Some("500 mm"));
    let _ = app.update(Message::MeasureFinish);
    near_ends(&app, 0, (1.5, 1.0), (4.5, 1.0));
    assert!(app.modeller.transform.is_none(), "a move is done with its one step");
    // and the same way with a typed angle: 1000 north-east by 90
    let _ = app.update(Message::ModelKey(ModelKey::Move, l));
    click_at(&mut app, 0.0, 6.0);
    app.modeller.cursor = Some(DVec3::new(3.0, 6.0, 0.0));
    for c in "1000<90".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    near_ends(&app, 0, (1.5, 2.0), (4.5, 2.0));
    // one step to take back
    let _ = app.update(Message::Undo);
    near_ends(&app, 0, (1.5, 1.0), (4.5, 1.0));
}

#[test]
fn a_move_waits_for_its_first_point_also_with_the_3d_cursor_placed() {
    let l = Language::English;
    let mut app = one_wall_selected();
    app.modeller.cursor3d.at = glam::DVec3::new(9.0, 9.0, 0.0);
    app.modeller.cursor3d.placed = true;
    app.modeller.cursor3d.fresh = true;
    let _ = app.update(Message::ModelKey(ModelKey::Move, l));
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty()), "the first click says the base point");
    click_at(&mut app, 1.0, 1.0);
    near_ends(&app, 0, (1.0, 1.0), (4.0, 1.0));
    // (well clear of the wall itself, which the cursor snaps to as well)
    click_at(&mut app, 3.0, 6.0);
    near_ends(&app, 0, (3.0, 6.0), (6.0, 6.0));
    let _ = app.update(Message::Undo);
    near_ends(&app, 0, (1.0, 1.0), (4.0, 1.0));
}

#[test]
fn a_copy_stays_on_for_more_copies_and_the_last_copy_is_selected() {
    use glam::DVec3;
    let l = Language::English;
    let mut app = one_wall_selected();
    let _ = app.update(Message::ModelKey(ModelKey::Copy, l));
    click_at(&mut app, 0.0, 6.0);
    // by the mouse: a second base-relative click
    click_at(&mut app, 0.0, 8.0);
    assert_eq!(wall_ends(&app).len(), 2);
    near_ends(&app, 1, (1.0, 3.0), (4.0, 3.0));
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.len() == 1), "still on, from the same base point");
    // by a typed distance: the cursor points north
    app.modeller.cursor = Some(DVec3::new(0.0, 9.0, 0.0));
    for c in "2*1500".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(wall_ends(&app).len(), 3);
    near_ends(&app, 2, (1.0, 4.0), (4.0, 4.0));
    // the copies are the selection, and the right button ends the copy
    let newest = app.modeller.model.iter().last().unwrap().id;
    assert_eq!(app.selected_modelled(), vec![newest]);
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Context { x: 500.0, y: 400.0, width: 1000.0, height: 800.0 }));
    assert!(app.modeller.transform.is_none());
}

#[test]
fn a_rotation_takes_an_angle_typed_after_its_centre() {
    let l = Language::English;
    let mut app = one_wall_selected();
    let _ = app.update(Message::ModelKey(ModelKey::Rotate, l));
    click_at(&mut app, 1.0, 1.0);
    for c in "90".chars() {
        assert!(app.tool_digit(c));
    }
    assert_eq!(app.tool_readout().as_deref(), Some("90°"));
    let _ = app.update(Message::MeasureFinish);
    near_ends(&app, 0, (1.0, 1.0), (1.0, 4.0));
    // a minus in front turns the other way
    let _ = app.update(Message::ModelKey(ModelKey::Rotate, l));
    click_at(&mut app, 1.0, 1.0);
    for c in "-90".chars() {
        assert!(app.tool_digit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    near_ends(&app, 0, (1.0, 1.0), (4.0, 1.0));
}

#[test]
fn a_move_with_nothing_selected_takes_the_element_of_its_first_click_and_starts_from_there() {
    let l = Language::English;
    let mut app = one_wall_selected();
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Escape);
    assert!(app.selected_modelled().is_empty());
    let _ = app.update(Message::ModelKey(ModelKey::Move, l));
    assert!(app.modeller.transform.is_some(), "the command starts with nothing selected");
    // a click on nothing is not taken
    click_at(&mut app, 8.0, 8.0);
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.is_empty() && t.points.is_empty()));
    // the click on the wall picks it and is the base point
    click_at(&mut app, 2.5, 1.0);
    assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.len() == 1 && t.points.len() == 1));
    click_at(&mut app, 2.5, 3.0);
    near_ends(&app, 0, (1.0, 3.0), (4.0, 3.0));
}

#[test]
fn tw_joins_the_two_selected_walls_with_a_mitre_and_refuses_anything_else() {
    use suite_modeller::ModelTool;
    let l = Language::English;
    let mut app = modelling_from_above();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click_at(&mut app, 1.0, 1.0);
    click_at(&mut app, 4.0, 1.0);
    click_at(&mut app, 4.0, 4.0);
    app.set_model_tool(None);
    let ids: Vec<_> = app.modeller.model.iter().map(|e| e.id).collect();
    // one wall selected: refused
    app.select_modelled(ids[0]);
    let _ = app.update(Message::ModelKey(ModelKey::JoinMitre, l));
    assert!(app.modeller.refusal.is_some());
    // both: a mitre join of the two
    app.select_modelled_all(&ids[..2]);
    let _ = app.update(Message::ModelKey(ModelKey::JoinMitre, l));
    let mitres = app
        .modeller
        .model
        .iter()
        .filter(|e| matches!(&e.shape, bim_core::Shape::Connection(c) if c.kind == bim_core::ConnectionKind::Mitre && c.joins(ids[0]) && c.joins(ids[1])))
        .count();
    assert_eq!(mitres, 1, "{:?}", app.modeller.refusal);
}
