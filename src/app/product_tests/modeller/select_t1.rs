#![allow(dead_code)]
use crate::app::ext::*;
use super::modeller_lib::{click, modelling};
use suite_modeller::ModelTool;
use suite_modeller::transform::TransformKind;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use glam::DVec2;

fn wall_shape(a: (f64, f64), b: (f64, f64)) -> Shape {
    let form = PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 };
    Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })
}

fn walls(app: &App) -> usize {
    app.modeller.model.iter().filter(|e| e.class() == "IfcWall").count()
}

#[test]
fn select_is_on_when_no_tool_is_and_the_command_switches_tools_off() {
    let mut app = modelling();
    assert!(app.selecting());
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    assert!(!app.selecting());
    let _ = app.update(Message::SelectTool);
    assert!(app.selecting() && app.modeller.tool.is_none());
    let _ = app.update(Message::GridTool);
    assert!(!app.selecting());
    let _ = app.update(Message::SelectTool);
    assert!(app.selecting());
    // the tools that draw on a view as well
    let _ = app.update(Message::DrawTool(Some(crate::app::marks::DrawKind::Line)));
    assert!(!app.selecting());
    let _ = app.update(Message::SelectTool);
    assert!(app.selecting() && app.draw_tool.is_none());
    let _ = app.update(Message::DrawTool(Some(crate::app::marks::DrawKind::Line)));
    app.modeller.in_modeller = true;
    assert!(app.right_click_ends_command() && app.draw_tool.is_none());
}

#[test]
fn select_ends_split_ramp_and_match_type_too_and_enter_starts_them_again() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    for tool in [Message::SplitTool, Message::RampTool, Message::MatchType] {
        let _ = app.update(tool);
        assert!(!app.selecting(), "a tool that waits for a click is on");
        let _ = app.update(Message::SelectTool);
        assert!(app.selecting() && !app.commands_on().contains(&true));
        let _ = app.update(Message::MeasureFinish);
        assert!(!app.selecting(), "Enter runs it again");
        let _ = app.update(Message::SelectTool);
    }
}

#[test]
fn esc_drops_the_step_then_the_tool_then_the_selection() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    let _ = app.update(Message::Escape);
    assert!(app.modeller.points.is_empty() && app.modeller.tool.is_some(), "the point goes first");
    let _ = app.update(Message::Escape);
    assert!(app.selecting(), "then the tool");
    let wall = app.add_element("Wall", None, wall_shape((0.0, 0.0), (4.0, 0.0))).unwrap();
    app.select_modelled(wall);
    // a tool on with a selection: Esc goes to Select and keeps the selection
    let _ = app.update(Message::GridTool);
    let _ = app.update(Message::Escape);
    assert!(app.selecting() && app.selected_modelled() == vec![wall]);
    let _ = app.update(Message::Escape);
    assert!(app.selected_modelled().is_empty(), "then the selection");
}

#[test]
fn tools_end_as_the_reference_modeller_ends_them() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    // Move: back to Select after its last click
    let wall = app.add_element("Wall", None, wall_shape((0.0, 0.0), (4.0, 0.0))).unwrap();
    app.select_modelled(wall);
    app.begin_transform(TransformKind::Move);
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 2.0);
    assert!(app.selecting(), "Move ends in Select");
    // Wall: chains until Esc
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 5.0);
    click(&mut app, 4.0, 5.0);
    click(&mut app, 4.0, 9.0);
    assert_eq!(walls(&app), 3);
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall), "the Wall tool stays on");
    // Door: stays on for the next
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    click(&mut app, 2.0, 5.05);
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Door));
}

#[test]
fn the_status_line_names_select_and_its_key() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let line = app.select_hint(openaec_ui::Language::English).unwrap_or_default();
    app.modeller.in_modeller = false;
    assert!(app.select_hint(openaec_ui::Language::English).is_none(), "not in the Viewer");
    assert!(line.contains("Select (S)"), "{line}");
}
