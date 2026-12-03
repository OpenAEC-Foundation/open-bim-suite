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
    app.set_model_tool(Some((ModelTool::Column, "Column")));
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
