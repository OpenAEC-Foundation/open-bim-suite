//! The grid lines and the members of a curtain wall picked and moved, and the pin of a member.

use super::curtain::{face_click, system, wall};
use crate::app::{App, Message};
use crate::viewport::camera::ViewPreset;
use crate::viewport::Navigate;
use bim_core::{ElementId, LinearDef, OwnGrid, Shape};
use glam::DVec3;
use iced::widget::canvas::Program;
use iced::{mouse, Color, Point, Rectangle, Size};
use suite_modeller::curtain_parts::*;
use suite_modeller::temp_dims::TempDimKind;
use suite_modeller::*;

const W: f32 = 1000.0;
const H: f32 = 800.0;

/// The curtain wall of 6 by 3 m in bays of 1.5, selected, seen from the front.
fn front() -> (App, ElementId) {
    let (mut app, id) = wall();
    app.camera.set_preset(ViewPreset::Front);
    app.keep_model_history();
    app.select_modelled(id);
    (app, id)
}

/// Where (`u`, `v`) of its face shows.
fn at(app: &App, u: f64, v: f64) -> (f32, f32) {
    app.on_screen(DVec3::new(u, 0.0, v), W, H).unwrap()
}

fn part(app: &App) -> Option<CurtainPart> {
    app.picked_curtain_part().map(|p| p.part)
}

/// The picked line dragged from one place of the face to another.
fn drag(app: &mut App, from: (f64, f64), to: (f64, f64)) {
    let ((x, y), (tx, ty)) = (at(app, from.0, from.1), at(app, to.0, to.1));
    let _ = app.update(Message::CurtainPart(PartEvent::Press { x, y, width: W, height: H }));
    let _ = app.update(Message::CurtainPart(PartEvent::Drag { x: tx, y: ty, width: W, height: H }));
    let _ = app.update(Message::CurtainPart(PartEvent::Release));
}

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
}

fn along(app: &App, id: ElementId) -> Vec<f64> {
    curtain::own_grid(&system(app, id)).along
}

fn line(app: &App, id: ElementId) -> LinearDef {
    let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!("a line") };
    l
}

#[test]
fn a_click_on_a_member_of_the_selected_curtain_wall_picks_its_line_then_the_member_and_back() {
    let (mut app, id) = front();
    let upright = CurtainPart::Line { upright: true, index: 0 };
    face_click(&mut app, 1.5, 0.7, false);
    assert_eq!((part(&app), app.selected_modelled()), (Some(upright), vec![id]));
    assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "the grips of the whole wall make place");
    // again: that mullion alone; and again: its line
    face_click(&mut app, 1.5, 0.7, false);
    assert_eq!(part(&app), Some(CurtainPart::Member { column: 1, row: None }));
    face_click(&mut app, 1.5, 0.7, false);
    assert_eq!(part(&app), Some(upright));
    // the transom in the second bay: its level line, then the rail between two mullions
    face_click(&mut app, 2.2, 1.5, false);
    assert_eq!(part(&app), Some(CurtainPart::Line { upright: false, index: 0 }));
    face_click(&mut app, 2.2, 1.5, false);
    assert_eq!(part(&app), Some(CurtainPart::Member { column: 1, row: Some(1) }));
    // the edge of the wall is no line of its grid: the member there at once
    face_click(&mut app, 0.01, 0.7, false);
    assert_eq!(part(&app), Some(CurtainPart::Member { column: 0, row: None }));
    // in the glass: the whole wall again, and Esc does the same
    face_click(&mut app, 0.75, 0.75, false);
    assert_eq!((part(&app), app.selected_modelled()), (None, vec![id]));
    face_click(&mut app, 1.5, 0.7, false);
    let _ = app.update(Message::Escape);
    assert_eq!((part(&app), app.selected_modelled()), (None, vec![id]));
    // a wall that was not selected yet is selected whole
    app.sel.clear();
    app.selection_changed();
    face_click(&mut app, 1.5, 0.7, false);
    assert_eq!((part(&app), app.selected_modelled()), (None, vec![id]));
}

#[test]
fn a_picked_line_is_dragged_between_its_neighbours_in_one_step_and_typed_by_its_distances() {
    let (mut app, id) = front();
    face_click(&mut app, 1.5, 0.7, false);
    drag(&mut app, (1.52, 0.7), (2.02, 1.0));
    assert!(close(&along(&app, id), &[2.0, 3.0, 4.5]), "{:?}", along(&app, id));
    assert_eq!(part(&app), Some(CurtainPart::Line { upright: true, index: 0 }), "it stays picked");
    // how far it is from the edge and from the next line
    let bays = |app: &App| app.temp_dims().into_iter().map(|d| (d.kind, (d.distance * 1000.0).round())).collect::<Vec<_>>();
    assert_eq!(bays(&app), [(TempDimKind::Bay(true), 2000.0), (TempDimKind::Bay(false), 1000.0)]);
    let _ = app.update(Message::Undo);
    assert_eq!(system(&app, id).grid, None, "one step back");
    let _ = app.update(Message::Redo);
    // (in the glass first: the line would be picked still)
    face_click(&mut app, 0.75, 0.75, false);
    face_click(&mut app, 2.0, 0.7, false);
    assert_eq!(part(&app), Some(CurtainPart::Line { upright: true, index: 0 }));
    // typed from the next line
    assert!(app.set_temp_dim(1, 1.25));
    assert!(close(&along(&app, id), &[1.75, 3.0, 4.5]), "{:?}", along(&app, id));
    // past its neighbour it stops beside it, and is not refused
    drag(&mut app, (1.75, 0.7), (3.7, 0.7));
    let now = along(&app, id);
    assert!(now[0] > 2.8 && now[0] < 3.0 && app.modeller.refusal.is_none(), "{now:?}");
    // a level line goes up and down
    face_click(&mut app, 0.7, 1.5, false);
    drag(&mut app, (0.7, 1.5), (0.9, 2.1));
    assert!(close(&curtain::own_grid(&system(&app, id)).up, &[2.1]));
    // a press that moves nothing is a click: the member there
    let (x, y) = at(&app, 0.7, 2.1);
    let _ = app.update(Message::CurtainPart(PartEvent::Press { x, y, width: W, height: H }));
    let _ = app.update(Message::CurtainPart(PartEvent::Release));
    assert_eq!(part(&app), Some(CurtainPart::Member { column: 0, row: Some(1) }));
}

#[test]
fn g_and_mv_move_the_picked_line_and_delete_takes_it_away_and_not_the_wall() {
    use crate::app::modeller::keys::ModelKey;
    for key in [ModelKey::Grab, ModelKey::Move] {
        let (mut app, id) = front();
        face_click(&mut app, 3.0, 0.7, false);
        let _ = app.update(Message::ModelKey(key, openaec_ui::Language::English));
        assert!(app.edit_follows_cursor() && app.modeller.transform.is_none() && app.modeller.grab.is_none());
        let hover = |app: &mut App, u: f64| {
            let (x, y) = at(app, u, 0.7);
            let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: W, height: H }));
        };
        // MV: nothing moves before the click on its base point
        hover(&mut app, 2.6);
        if key == ModelKey::Move {
            hover(&mut app, 3.0);
            assert!((app.modeller.curtain_part.unwrap().moving.unwrap().at - 3.0).abs() < 1e-9);
            face_click(&mut app, 3.0, 0.7, false);
            hover(&mut app, 3.4);
            face_click(&mut app, 3.5, 0.7, false);
        } else {
            face_click(&mut app, 3.1, 0.7, false);
        }
        assert!(close(&along(&app, id), &[1.5, 3.5, 4.5]), "{:?}", along(&app, id));
        assert!(!app.edit_follows_cursor() && part(&app).is_some());
        // Esc drops a move under way, and keeps the line picked
        let _ = app.update(Message::ModelKey(key, openaec_ui::Language::English));
        hover(&mut app, 3.5);
        hover(&mut app, 3.9);
        let _ = app.update(Message::Escape);
        assert!(close(&along(&app, id), &[1.5, 3.5, 4.5]) && part(&app).is_some() && !app.edit_follows_cursor());
        let _ = app.update(Message::DeletePicked);
        assert!(close(&along(&app, id), &[1.5, 4.5]) && app.selected_modelled() == [id] && part(&app).is_none());
        let _ = app.update(Message::Undo);
        assert!(close(&along(&app, id), &[1.5, 3.5, 4.5]));
        // a member held by its wall is not moved, and the wall is not deleted with it
        app.select_modelled(id);
        face_click(&mut app, 1.5, 0.7, false);
        face_click(&mut app, 1.5, 0.7, false);
        let before = app.modeller.model.clone();
        let _ = app.update(Message::ModelKey(key, openaec_ui::Language::English));
        let _ = app.update(Message::DeletePicked);
        assert!(app.modeller.model == before && app.modeller.grab.is_none() && app.modeller.transform.is_none());
    }
}

#[test]
fn the_pin_lets_a_mullion_go_to_be_moved_by_itself_and_puts_it_back() {
    let (mut app, id) = front();
    let members = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcMember").count();
    let all = members(&app);
    assert!(app.pin_overlay(Color::BLACK, Color::WHITE).is_none());
    face_click(&mut app, 1.5, 0.7, false);
    assert!(app.pin_overlay(Color::BLACK, Color::WHITE).is_none(), "a grid line has no pin");
    face_click(&mut app, 1.5, 0.7, false);
    let pin = app.pin_overlay(Color::BLACK, Color::WHITE).expect("a pin");
    assert!(pin.held);
    // a click on the pin is taken by it, one beside it is not
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(W, H));
    let on = pin.at(bounds.size()).unwrap();
    let press = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let sent = |p: Point| pin.update(&mut false, &press, bounds, mouse::Cursor::Available(p)).and_then(|a| a.into_inner().0);
    assert!(sent(on + iced::Vector::new(40.0, 0.0)).is_none());
    let message = sent(on).expect("the pin takes the click");
    let _ = app.update(message);
    let [loose] = app.selected_modelled()[..] else { panic!("the mullion is selected") };
    assert!(loose != id && members(&app) == all - 1);
    assert!((line(&app, loose).start.x - 1.5).abs() < 1e-6);
    // struck through now; the mullion has its own grips and moves by itself
    assert!(!app.pin_overlay(Color::BLACK, Color::WHITE).unwrap().held);
    assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_some());
    app.transform_elements(&[loose], &suite_modeller::transform::Map::Shift(DVec3::new(0.2, 0.0, 0.0)), false);
    app.keep_model_history();
    assert!((line(&app, loose).start.x - 1.7).abs() < 1e-6 && close(&along(&app, id), &[1.5, 3.0, 4.5]));
    // the pin puts it back: the wall makes it again, on its line
    app.select_modelled(loose);
    let _ = app.update(Message::CurtainPart(PartEvent::Pin));
    assert!(app.modeller.model.get(loose).is_none() && members(&app) == all);
    assert_eq!((part(&app), app.selected_modelled()), (Some(CurtainPart::Member { column: 1, row: None }), vec![id]));
    assert!(system(&app, id).grid.unwrap().released.is_empty());
    // each is one step back
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(loose).is_some() && members(&app) == all - 1);
    let _ = app.update(Message::Undo);
    assert!((line(&app, loose).start.x - 1.5).abs() < 1e-6);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(loose).is_none() && members(&app) == all);
}

#[test]
fn a_mullion_let_go_goes_along_with_its_line_while_it_stands_in_it() {
    let (mut app, id) = front();
    for _ in 0..2 {
        face_click(&mut app, 3.0, 0.7, false);
    }
    let _ = app.update(Message::CurtainPart(PartEvent::Pin));
    let loose = app.selected_modelled()[0];
    app.select_modelled(id);
    app.modeller.curtain_part = Some(PickedPart { element: id, part: CurtainPart::Line { upright: true, index: 1 }, moving: None });
    assert!(app.set_temp_dim(0, 1.0));
    assert!(close(&along(&app, id), &[1.5, 2.5, 4.5]) && (line(&app, loose).start.x - 2.5).abs() < 1e-6);
    app.keep_model_history();
    let _ = app.update(Message::Undo);
    assert!(close(&along(&app, id), &[1.5, 3.0, 4.5]) && (line(&app, loose).start.x - 3.0).abs() < 1e-6, "one step for both");
    // moved off its line it stays where it was put
    app.transform_elements(&[loose], &suite_modeller::transform::Map::Shift(DVec3::new(0.3, 0.0, 0.0)), false);
    app.select_modelled(id);
    app.modeller.curtain_part = Some(PickedPart { element: id, part: CurtainPart::Line { upright: true, index: 1 }, moving: None });
    assert!(app.set_temp_dim(0, 1.0));
    assert!(close(&along(&app, id), &[1.5, 2.5, 4.5]) && (line(&app, loose).start.x - 3.3).abs() < 1e-6);
}

#[test]
fn the_overlay_of_a_line_takes_a_press_on_it_and_leaves_the_shake_of_a_click() {
    let (mut app, _) = front();
    face_click(&mut app, 1.5, 0.7, false);
    let overlay = app.curtain_part_overlay(Color::BLACK, Color::WHITE).expect("the line shows");
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(W, H));
    let mut state = PartState::default();
    let mut send = |event: mouse::Event, p: Point| overlay.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(p)).and_then(|a| a.into_inner().0);
    let (x, y) = at(&app, 1.5, 0.7);
    let on = Point::new(x, y);
    let moved = |position| mouse::Event::CursorMoved { position };
    let left = mouse::Button::Left;
    assert!(send(mouse::Event::ButtonPressed(left), Point::new(x + 30.0, y)).is_none(), "beside it the view has the click");
    assert!(matches!(send(mouse::Event::ButtonPressed(left), on), Some(Message::CurtainPart(PartEvent::Press { .. }))));
    assert!(send(moved(Point::new(x + 2.0, y)), Point::new(x + 2.0, y)).is_none());
    assert!(matches!(send(moved(Point::new(x + 20.0, y)), Point::new(x + 20.0, y)), Some(Message::CurtainPart(PartEvent::Drag { .. }))));
    assert!(matches!(send(mouse::Event::ButtonReleased(left), on), Some(Message::CurtainPart(PartEvent::Release))));
    // a member held by its wall is not dragged
    face_click(&mut app, 1.5, 0.7, false);
    assert!(!app.curtain_part_overlay(Color::BLACK, Color::WHITE).unwrap().moves);
}

#[test]
fn from_above_an_upright_line_is_picked_and_dragged_too() {
    let (mut app, id) = wall();
    app.keep_model_history();
    app.select_modelled(id);
    super::modeller_lib::click(&mut app, 1.5, 0.0);
    assert_eq!(part(&app), Some(CurtainPart::Line { upright: true, index: 0 }));
    let ((x, y), (tx, ty)) = (app.on_screen(DVec3::new(1.5, 0.0, 0.0), W, H).unwrap(), app.on_screen(DVec3::new(2.0, 0.2, 0.0), W, H).unwrap());
    let _ = app.update(Message::CurtainPart(PartEvent::Press { x, y, width: W, height: H }));
    let _ = app.update(Message::CurtainPart(PartEvent::Drag { x: tx, y: ty, width: W, height: H }));
    let _ = app.update(Message::CurtainPart(PartEvent::Release));
    assert!(close(&along(&app, id), &[2.0, 3.0, 4.5]), "{:?}", along(&app, id));
}

/// Gives the curtain wall a head sloping from 3 m down to 1.8 m, and lines of its own.
fn sloped(app: &mut App, id: ElementId) {
    let mut s = system(app, id);
    s.outline = [(0.0, 0.0), (6.0, 0.0), (6.0, 1.8), (0.0, 3.0)].map(|(x, y)| glam::DVec2::new(x, y)).to_vec();
    s.grid = Some(OwnGrid { along: vec![1.0, 2.5, 4.0], up: vec![1.0], ..Default::default() });
    let grid = app.modeller.model.grid;
    let e = app.modeller.model.get(id).unwrap().reshaped(&grid, Shape::System(s));
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    app.keep_model_history();
    app.select_modelled(id);
}

#[test]
fn the_top_the_foot_and_the_ends_of_a_curtain_wall_with_a_drawn_head_are_dragged() {
    use suite_modeller::edit::EditEvent;
    use suite_modeller::shape_handles::{BASE_GRIP, TOP_GRIP};
    let (mut app, id) = front();
    // (near by: an end a metre further is no longer within reach of what it would snap to)
    app.camera.distance = 10.0 / (app.camera.fov_y * 0.5).tan();
    sloped(&mut app, id);
    let overlay = app.grip_overlay(Color::BLACK, Color::WHITE).unwrap();
    assert_eq!((overlay.points.len(), overlay.arrows.len(), overlay.ways.len()), (5, 2, 4), "arrows at the top and the foot, and two ways at both ends");
    let first = system(&app, id);
    let grip = |app: &mut App, index: usize, u: f64, v: f64| {
        let (x, y) = at(app, u, v);
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: W, height: H }));
        let shown = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!(shown.lines.map(|l| l.len()), Some(4), "the face it gets shows");
        let _ = app.update(Message::Edit(EditEvent::Release));
        assert!(app.modeller.refusal.is_none(), "{index}: {:?}", app.modeller.refusal);
    };
    let corners = |app: &App| system(app, id).outline.iter().map(|p| [(p.x * 100.0).round(), (p.y * 100.0).round()]).collect::<Vec<_>>();
    // half a metre higher: the slope goes up with it, the lines stay
    grip(&mut app, TOP_GRIP, 3.0, 3.5);
    assert!((system(&app, id).height - 3.5).abs() < 1e-9 && system(&app, id).grid == first.grid);
    assert_eq!(corners(&app), [[0.0, 0.0], [600.0, 0.0], [600.0, 230.0], [0.0, 350.0]]);
    let _ = app.update(Message::Undo);
    assert_eq!(system(&app, id), first, "one step back");
    app.select_modelled(id);
    // the foot half a metre up: the head stands where it stood
    grip(&mut app, BASE_GRIP, 3.0, 0.5);
    let s = system(&app, id);
    assert!((s.base - 0.5).abs() < 1e-9 && (s.height - 2.5).abs() < 1e-9 && close(&s.grid.unwrap().up, &[0.5]));
    assert_eq!(corners(&app), [[0.0, 0.0], [600.0, 0.0], [600.0, 130.0], [0.0, 250.0]]);
    let _ = app.update(Message::Undo);
    app.select_modelled(id);
    // each end along the wall: its lines stay where they stand
    grip(&mut app, 1, 7.0, 0.0);
    assert!((system(&app, id).end.x - 7.0).abs() < 1e-6 && corners(&app)[2] == [700.0, 180.0] && close(&along(&app, id), &[1.0, 2.5, 4.0]));
    grip(&mut app, 0, -1.0, 0.0);
    assert!((system(&app, id).start.x + 1.0).abs() < 1e-6 && close(&along(&app, id), &[2.0, 3.5, 5.0]), "{:?} {:?}", system(&app, id).start, along(&app, id));
    // its height typed in the properties does the same
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::Height, "4".into()));
    assert!((system(&app, id).height - 4.0).abs() < 1e-9 && corners(&app)[3] == [0.0, 400.0], "{:?}", corners(&app));
}
