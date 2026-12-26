#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::edit::*;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec3, Vec3};


use bim_core::{LinearDef, ProfileDef, Refusal};

use glam::DVec2;

use suite_modeller::ModelTool;

use crate::viewport::Navigate;

pub(super) fn check_tab_navigation(app: &App) {
    use iced::{Size, Point, mouse, keyboard};
    use crate::app::ext::*;
    use iced_test::runtime::UserInterface;
    let size = Size::new(1000., 800.);
    let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(12.)));
    let view = app.viewport_view(app.theme.palette(), openaec_ui::Language::English);
    let mut ui = UserInterface::build(view, size, Default::default(), &mut renderer);
    let mut messages = Vec::new();
    if app.edit_follows_cursor() || app.modeller.sketch.is_some() {
        let position = Point::new(480.,355.);
        let redraw = || iced::Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()));
        let events = [redraw(), iced::Event::Mouse(mouse::Event::CursorMoved { position }), redraw()];
        let _ = ui.update(&events, mouse::Cursor::Available(position), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
        assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Hover { .. }))), "preview blocked: {messages:?}");
    }
    let mut send = |event, x| {
        let cursor = mouse::Cursor::Available(Point::new(x, 355.));
        let _ = ui.update(&[iced::Event::Mouse(event)], cursor, &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
    };
    send(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0., y: 1. } }, 480.);
    send(mouse::Event::ButtonPressed(mouse::Button::Middle), 480.);
    for x in [490., 500., 510.] {
        send(mouse::Event::CursorMoved { position: Point::new(x, 355.) }, x);
    }
    send(mouse::Event::ButtonReleased(mouse::Button::Middle), 510.);
    assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Zoom { .. }))), "wheel blocked: {messages:?}");
    assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Pan { .. }))), "middle drag must pan: {messages:?}");
    messages.clear();
    let cursor = mouse::Cursor::Available(Point::new(520., 355.));
    let events = [
        iced::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)),
    ];
    let _ = ui.update(&events, cursor, &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
    for x in [540.,560.,580.] {
        let position = Point::new(x,355.);
        let event = iced::Event::Mouse(mouse::Event::CursorMoved { position });
        let _ = ui.update(&[event], mouse::Cursor::Available(position), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
    }
    assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Orbit { .. }))), "Shift + middle must orbit: {messages:?}");
}

/// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
pub fn modelling() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app
}

#[test]
fn zoom_all_frames_a_model_of_grid_lines_alone() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.update(crate::app::Message::GridTool);
    let (x, y) = screen(&app, 0.0, 0.0, 0.0);
    let _ = app.update(crate::app::Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
    let (x, y) = screen(&app, 0.0, 30.0, 0.0);
    let _ = app.update(crate::app::Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
    assert_eq!(app.model.as_ref().unwrap().project.grids.len(), 1);
    // looking far away, Zoom All brings the line in view
    app.camera.target = Vec3::new(500.0, 500.0, 0.0);
    let _ = app.update(crate::app::Message::Fit);
    let t = app.camera.target;
    assert!(t.x.abs() < 1.0 && (t.y - 15.0).abs() < 1.0, "{t:?}");
}

#[test]
fn pick_lines_takes_the_face_of_the_wall_clicked_on_its_side_before_a_grid_line_and_shows_it_first() {
    use crate::app::Message;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    // four walls round 10.8 by 8 m, a grid line along the middle of the left one
    let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
    for (x, y) in [(0.0, 0.0), (10.8, 0.0), (10.8, 8.0), (0.0, 8.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    let _ = app.update(Message::ModelTool(None));
    let _ = app.update(Message::GridTool);
    click(&mut app, 0.0, -1.0);
    click(&mut app, 0.0, 9.0);
    assert_eq!(app.modeller.model.iter().count(), 4);
    // a floor by its outline, the walls' inner faces picked: a click just inside the middle
    let _ = app.update(Message::ModelTool(Some((ModelTool::Slab, "Slab"))));
    let _ = app.update(Message::SketchTool(crate::app::kinds::modeller::sketch::SketchTool::Trace));
    // resting on the left wall, its inner face lights up (not the grid line on its middle)
    let (x, y) = screen(&app, 0.03, 4.0, 0.0);
    let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
    let lit = app.modeller.sketch.as_ref().and_then(|s| s.tracing).expect("a line lit");
    assert!((lit.a.x - 0.1).abs() < 1e-9 && (lit.b.x - 0.1).abs() < 1e-9, "{lit:?}");
    for (x, y) in [(5.0, 0.03), (10.77, 4.0), (5.0, 7.97), (0.03, 4.0)] {
        click(&mut app, x, y);
    }
    let _ = app.update(Message::EditMode);
    let slab = app.modeller.model.iter().find(|e| matches!(&e.shape, bim_core::Shape::Planar(p) if matches!(p.form, bim_core::element::PlanarForm::Slab { .. }))).expect("a floor");
    let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Slab { outline, .. }, .. }) = slab.shape_in_project(&app.modeller.model.grid) else { unreachable!() };
    let (lo, hi) = outline.iter().fold((glam::DVec2::splat(f64::MAX), glam::DVec2::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    assert!(lo.distance(glam::DVec2::new(0.1, 0.1)) < 1e-6 && hi.distance(glam::DVec2::new(10.7, 7.9)) < 1e-6, "{outline:?}");
}

pub fn screen(app: &App, x: f64, y: f64, z: f64) -> (f32, f32) {
    app.on_screen(DVec3::new(x, y, z), 1000.0, 800.0).unwrap()
}

pub fn click(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = screen(app, x, y, 0.0);
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

/// Drags point `index` of the edited element to scene point (x, y) at height z.
pub fn drag(app: &mut App, index: usize, x: f64, y: f64, z: f64) {
    let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
    let (sx, sy) = screen(app, x, y, z);
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
}

/// An app with a wall from (0, 0) to (5, 0), selected, in edit mode.
pub fn editing_a_wall() -> App {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    app.open_edit_mode(ElementId(1));
    assert!(app.modeller.edit.is_some());
    app
}

pub fn wall_ends(app: &App) -> (DVec2, DVec2) {
    let e = app.modeller.model.get(ElementId(1)).unwrap();
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
    (start, end)
}

#[test]
fn tab_opens_and_closes_edit_mode_on_the_selected_element() {
    let mut app = editing_a_wall();
    assert!(app.wants_tab());
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.edit.is_none());
    // nothing selected: Tab is not edit mode's
    app.sel.clear();
    assert!(!app.wants_tab());
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.edit.is_none());
}

#[test]
fn dragging_a_wall_end_moves_it_and_the_wall_follows() {
    let mut app = editing_a_wall();
    drag(&mut app, 1, 8.0, 2.0, 0.0);
    assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(8.0, 2.0)));
    let volume = app.modeller.model.evaluate(ElementId(1)).unwrap()[0].solid.volume();
    assert!((volume - DVec2::new(8.0, 2.0).length() * 3.0 * 0.2).abs() < 1e-9);
    assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none()), "still in edit mode, the move put down");
}

#[test]
fn a_move_the_kernel_refuses_leaves_the_element_as_it_was() {
    let mut app = editing_a_wall();
    drag(&mut app, 1, 0.0, 0.0, 0.0);
    assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
    assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
}

#[test]
fn g_grabs_the_picked_points_and_a_click_puts_them_down_held_to_an_axis() {
    let mut app = editing_a_wall();
    // pick the end without moving it
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let _ = app.update(Message::EditKey('g'));
    assert!(app.edit_follows_cursor());
    let _ = app.update(Message::EditKey('x'));
    let (sx, sy) = screen(&app, 7.0, 3.0, 0.0);
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    click(&mut app, 7.0, 3.0);
    assert_eq!(wall_ends(&app).1, DVec2::new(7.0, 0.0), "held to X: y stays");
}

#[test]
fn esc_drops_a_move_then_leaves() {
    let mut app = editing_a_wall();
    let _ = app.update(Message::Edit(EditEvent::Press { index: 0, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let _ = app.update(Message::EditKey('g'));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none()));
    let _ = app.update(Message::Escape);
    assert!(app.modeller.edit.is_none());
    assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
}

#[test]
fn a_drag_snaps_to_the_point_of_another_element() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    click(&mut app, 6.0, 4.0);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    app.set_model_tool(None);
    let wall = ElementId(2);
    app.select_modelled(wall);
    app.open_edit_mode(wall);
    // 0.3 m off the column is 3 px: the end lands on it
    drag(&mut app, 1, 6.2, 4.2, 0.0);
    let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end, .. }, .. }) = app.modeller.model.get(wall).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert_eq!(end, DVec2::new(6.0, 4.0));
}

#[test]
fn z_lifts_a_column_end() {
    let mut app = modelling();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let id = app
        .add_element("Column", None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }))
        .unwrap();
    app.select_modelled(id);
    let _ = app.update(Message::EditMode);
    let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
    let _ = app.update(Message::EditKey('z'));
    let (sx, sy) = screen(&app, 0.0, 0.0, 4.0);
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((l.end - DVec3::new(0.0, 0.0, 4.0)).length() < 1e-9, "{}", l.end);
}
