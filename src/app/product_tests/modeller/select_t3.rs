#![allow(dead_code)]
use crate::app::ext::*;
use super::modeller_lib::modelling;
use openaec_ui::Language;

#[test]
fn the_gestures_line_of_the_modeller_says_a_drag_draws_a_box() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let line = app.modeller_gestures(Language::English).unwrap();
    assert!(line.contains("crossing selection") && !line.contains("walk") && !line.contains("left drag: orbit"), "{line}");
    app.set_model_tool(Some((suite_modeller::ModelTool::Wall, "Wall")));
    assert_eq!(app.modeller_gestures(Language::English), Some(line));
    app.select_tool();
    app.modeller.in_modeller = false;
    assert!(app.modeller_gestures(Language::English).is_none());
}
