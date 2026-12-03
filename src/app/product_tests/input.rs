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
