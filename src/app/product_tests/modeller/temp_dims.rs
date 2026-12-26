#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::temp_dims::*;
use suite_modeller::edit::{edit_points};
use crate::app::{App, Message};
use crate::app::view::ViewportExt;
use bim_core::{ElementId};
use glam::{DVec2, DVec3};
use iced::{Color, Point};

use super::modeller_lib::click;

use suite_modeller::ModelTool;


/// A new model in the Modeller, seen from above.
pub fn modelling() -> App {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    app
}

pub fn walls(app: &mut App, points: &[(f64, f64)]) {
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for &(x, y) in points {
        click(app, x, y);
    }
    app.set_model_tool(None);
}

pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
    let (p, _) = edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
    (p[0].truncate(), p[1].truncate())
}

#[test]
fn a_wall_3_m_from_a_grid_line_is_put_at_3_60_by_typing_in_one_step() {
    let mut app = modelling();
    // a grid line along x at y = 0, a wall along x at y = 3
    app.modeller.model.add_grid(DVec2::new(-2.0, 0.0), DVec2::new(10.0, 0.0)).unwrap();
    walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
    app.keep_model_history();
    assert!(app.temp_dims().is_empty(), "nothing selected");
    app.select_modelled(ElementId(1));
    let dims: Vec<TempDim> = app.temp_dims().into_iter().filter(|d| d.kind == TempDimKind::Distance).collect();
    assert_eq!(dims.len(), 1);
    assert!((dims[0].distance - 3.0).abs() < 1e-9);
    assert_eq!((dims[0].from, dims[0].to), (DVec3::new(3.0, 3.0, 0.0), DVec3::new(3.0, 0.0, 0.0)));
    assert!(app.temp_dim_marks(Color::BLACK).is_some());
    // 3.60 typed in its field, Enter
    let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "3,60".into())));
    let _ = app.update(Message::TempDim(TempDimMessage::Apply(0)));
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, 3.6), DVec2::new(6.0, 3.6)));
    assert!((app.temp_dims()[0].distance - 3.6).abs() < 1e-9, "it stays selected, its dimension the new value");
    // one step to take back
    let _ = app.update(Message::Undo);
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, 3.0), DVec2::new(6.0, 3.0)));
}

#[test]
fn a_click_in_a_dimensions_field_types_there_and_leaves_the_selection() {
    let mut app = modelling();
    app.modeller.model.add_grid(DVec2::new(-2.0, 0.0), DVec2::new(10.0, 0.0)).unwrap();
    walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
    app.select_modelled(ElementId(1));
    // the viewport alone, at the size the app knows it has: the field at the middle of the line
    let (x, y) = app.on_screen(DVec3::new(3.0, 1.5, 0.0), 1000.0, 800.0).unwrap();
    let p = app.theme.palette();
    let messages: Vec<Message> = {
        let settings = iced::Settings::default();
        let mut ui = iced_test::Simulator::with_size(settings, iced::Size::new(1000.0, 800.0), app.viewport_view(p, openaec_ui::Language::English));
        ui.point_at(Point::new(x, y));
        let _ = ui.simulate(iced_test::simulator::click());
        let _ = ui.typewrite("7");
        ui.into_messages().collect()
    };
    let typed: Vec<&Message> = messages.iter().filter(|m| matches!(m, Message::TempDim(_))).collect();
    assert!(!typed.is_empty(), "the field takes what is typed: {messages:?}");
    assert!(!messages.iter().any(|m| matches!(m, Message::Navigate(crate::viewport::Navigate::Pick { .. }))), "the click is the field's, not the viewport's: {messages:?}");
}

fn dim_of(app: &App, kind: TempDimKind) -> Option<usize> {
    app.temp_dims().iter().position(|d| d.kind == kind)
}

fn type_dim(app: &mut App, index: usize, text: &str) {
    let _ = app.update(Message::TempDim(TempDimMessage::Typed(index, text.into())));
    let _ = app.update(Message::TempDim(TempDimMessage::Apply(index)));
}

fn height_of(app: &App, id: u64) -> f64 {
    suite_modeller::shape_handles::stands(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap().1
}

#[test]
fn a_selected_wall_shows_its_length_and_only_from_aside_its_height() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
    app.select_modelled(ElementId(1));
    let length = app.temp_dims()[dim_of(&app, TempDimKind::Length).expect("a length")];
    assert!((length.distance - 6.0).abs() < 1e-9);
    assert_eq!((length.from, length.to), (DVec3::new(0.0, 0.0, 0.0), DVec3::new(6.0, 0.0, 0.0)));
    assert!(dim_of(&app, TempDimKind::Height).is_none(), "not from straight above");
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let height = app.temp_dims()[dim_of(&app, TempDimKind::Height).expect("a height")];
    assert!((height.distance - height_of(&app, 1)).abs() < 1e-9);
    assert_eq!((height.to - height.from).truncate(), DVec2::ZERO);
    assert!((height.to.z - height.from.z - height.distance).abs() < 1e-9);
    assert!(app.temp_dim_marks(Color::BLACK).is_some());
}

#[test]
fn a_length_typed_moves_only_the_end_along_the_wall_in_one_step() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
    walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
    app.keep_model_history();
    app.select_modelled(ElementId(1));
    let k = dim_of(&app, TempDimKind::Length).unwrap();
    type_dim(&mut app, k, "4,5");
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(4.5, 0.0)));
    assert_eq!(ends(&app, 2), (DVec2::new(0.0, 3.0), DVec2::new(6.0, 3.0)), "the other wall stays");
    assert_eq!(app.selected_modelled(), vec![ElementId(1)]);
    assert!((app.temp_dims()[dim_of(&app, TempDimKind::Length).unwrap()].distance - 4.5).abs() < 1e-9);
    let _ = app.update(Message::Undo);
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0)));
}

#[test]
fn a_height_typed_changes_the_height_in_one_step() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
    app.keep_model_history();
    app.select_modelled(ElementId(1));
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let before = height_of(&app, 1);
    let k = dim_of(&app, TempDimKind::Height).unwrap();
    type_dim(&mut app, k, "3,5");
    assert!((height_of(&app, 1) - 3.5).abs() < 1e-9, "{}", height_of(&app, 1));
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0)));
    assert!(app.modeller.edit.is_none());
    let _ = app.update(Message::Undo);
    assert!((height_of(&app, 1) - before).abs() < 1e-9);
}

#[test]
fn a_length_or_height_the_kernel_refuses_changes_nothing() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
    app.keep_model_history();
    app.select_modelled(ElementId(1));
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let before = height_of(&app, 1);
    let (l, h) = (dim_of(&app, TempDimKind::Length).unwrap(), dim_of(&app, TempDimKind::Height).unwrap());
    type_dim(&mut app, l, "0");
    assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0)));
    assert!(app.modeller.refusal.is_some(), "the banner says why");
    app.modeller.refusal = None;
    type_dim(&mut app, h, "0");
    assert!((height_of(&app, 1) - before).abs() < 1e-9);
    assert!(app.modeller.refusal.is_some(), "the banner says why");
}

#[test]
fn esc_drops_what_was_typed_and_a_text_that_is_no_number_moves_nothing() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
    walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "4".into())));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.temp_dim.is_none());
    assert_eq!(app.selected_modelled(), vec![ElementId(2)], "Esc took the typing, not the selection");
    let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "abc".into())));
    let _ = app.update(Message::TempDim(TempDimMessage::Apply(0)));
    assert_eq!(ends(&app, 2), (DVec2::new(0.0, 3.0), DVec2::new(6.0, 3.0)));
}

#[test]
fn a_distance_typed_for_one_wall_is_not_given_to_the_next_one_selected() {
    let mut app = modelling();
    walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
    walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
    let at = |app: &App, id| ends(app, id).0.y;
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "4".into())));
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::TempDim(TempDimMessage::Apply(0)));
    assert_eq!((at(&app, 1), at(&app, 2)), (0.0, 3.0), "nothing was typed for this wall");
    // and Esc lets this wall go at once, not first what was typed for the other
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "4".into())));
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::Escape);
    assert!(app.selected_modelled().is_empty());
}
