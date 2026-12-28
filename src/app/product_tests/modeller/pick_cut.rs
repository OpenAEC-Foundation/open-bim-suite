//! Picking in a drawing view what the view cuts: the element whose cut lies under the cursor,
//! before what shows beneath it.
use super::modeller_lib::modelling;
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::viewport::Navigate;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};

/// A floor with its top at 0, a wall along x through it (from 0.4 m under its top), and the
/// floor plan of the level shown: (app, wall, floor).
fn wall_through_floor() -> (App, ElementId, ElementId) {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    let p = DVec2::new;
    let slab = PlanarForm::Slab { outline: vec![p(-2.0, -2.0), p(8.0, -2.0), p(8.0, 4.0), p(-2.0, 4.0)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
    let floor = app.add_element("Floor", level.clone(), Shape::Planar(PlanarDef { form: slab, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    let form = PlanarForm::Wall { start: p(0.0, 1.0), end: p(6.0, 1.0), base: -0.4, height: 3.4 };
    let wall = app.add_element("Wall", level, Shape::Planar(PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
    let path = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&path).expect("a floor plan");
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    assert!(app.shown_view().is_some());
    (app, wall, floor)
}

fn pick(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).expect("on screen");
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

#[test]
fn a_click_on_the_cut_of_a_wall_that_goes_through_the_floor_picks_the_wall() {
    let (mut app, wall, floor) = wall_through_floor();
    for x in [0.5, 1.7, 3.0, 4.4, 5.5] {
        let _ = app.update(Message::Escape);
        pick(&mut app, x, 1.05);
        assert_eq!(app.selected_modelled(), [wall], "at x = {x}");
    }
    // beside the wall the floor is what lies there
    let _ = app.update(Message::Escape);
    pick(&mut app, 3.0, 2.5);
    assert_eq!(app.selected_modelled(), [floor]);
    // and a second click on the wall goes on to the floor under it
    let _ = app.update(Message::Escape);
    pick(&mut app, 3.0, 1.05);
    pick(&mut app, 3.0, 1.05);
    assert_eq!(app.selected_modelled(), [floor]);
}

#[test]
fn a_box_of_a_few_pixels_is_a_click_where_it_ended() {
    let (mut app, wall, _) = wall_through_floor();
    let (x, y) = app.on_screen(DVec3::new(3.0, 1.05, 0.0), 1000.0, 800.0).expect("on screen");
    let _ = app.update(Message::Navigate(Navigate::Box { x0: x - 6.0, y0: y - 1.0, x1: x, y1: y, width: 1000.0, height: 800.0, done: true, add: false }));
    assert_eq!(app.selected_modelled(), [wall]);
    assert!(app.box_select.is_none());
}

#[test]
fn a_click_beside_the_wall_and_under_nothing_that_is_cut_picks_as_before() {
    let (mut app, _, floor) = wall_through_floor();
    // the plan cuts nothing over the floor there: the floor is what shows
    let model = app.model.clone().unwrap();
    let (o, d, _) = { let (x, y) = app.on_screen(DVec3::new(3.0, 2.5, 0.0), 1000.0, 800.0).unwrap(); app.cast(&model, x, y, 1000.0, 800.0) };
    assert!(app.cut_under(&model, o, d).is_none());
    pick(&mut app, 3.0, 2.5);
    assert_eq!(app.selected_modelled(), [floor]);
}

#[test]
fn what_lies_under_the_cursor_is_marked_as_what_a_click_would_select() {
    use crate::units::{UNIT_HOVERED, UNIT_SELECTED};
    let (mut app, wall, floor) = wall_through_floor();
    let flags = |app: &App, id: ElementId| {
        let scene = app.model.clone().unwrap();
        let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: id.0 }).expect("it shows");
        let unit = app.explode_index.as_ref().unwrap().element_unit(shown).unwrap();
        app.units[unit][3] as u8
    };
    let hover = |app: &mut App, x: f64, y: f64| {
        app.hovered_last = None;
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).expect("on screen");
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    };
    // over the cut of the wall: the wall, as a click there takes it, and not the floor under it
    hover(&mut app, 3.0, 1.05);
    assert_eq!((flags(&app, wall) & UNIT_HOVERED, flags(&app, floor) & UNIT_HOVERED), (UNIT_HOVERED, 0));
    // on to the floor: the wall is let go
    hover(&mut app, 3.0, 2.5);
    assert_eq!((flags(&app, wall) & UNIT_HOVERED, flags(&app, floor) & UNIT_HOVERED), (0, UNIT_HOVERED));
    // what is selected keeps the colour of the selection
    pick(&mut app, 3.0, 2.5);
    hover(&mut app, 3.0, 2.5);
    assert_eq!(flags(&app, floor) & (UNIT_HOVERED | UNIT_SELECTED), UNIT_SELECTED);
    // moved on before the next look-up is due: a frame later it is right where the cursor rests
    app.hovered_last = Some((std::time::Instant::now(), std::time::Duration::from_secs(60)));
    let (sx, sy) = app.on_screen(DVec3::new(3.0, 1.05, 0.0), 1000.0, 800.0).expect("on screen");
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    assert!(app.hover_due.is_some() && flags(&app, wall) & UNIT_HOVERED == 0);
    app.hovered_last = None;
    let _ = app.update(Message::Tick);
    assert!(app.hover_due.is_none() && flags(&app, wall) & UNIT_HOVERED != 0);
    // the cursor off the view: nothing is marked; nor while a tool follows the cursor
    hover(&mut app, 3.0, 1.05);
    let _ = app.update(Message::Navigate(Navigate::HoverOff));
    assert!(app.hovered.is_none() && flags(&app, wall) & UNIT_HOVERED == 0);
    let _ = app.update(Message::SplitTool);
    hover(&mut app, 3.0, 1.05);
    assert!(app.hovered.is_none());
}

#[test]
fn a_wall_far_higher_than_the_view_shows_is_picked_by_its_cut() {
    // from twenty metres under the floor to forty over it, and no floor: no face of it shows in the plan
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    let form = PlanarForm::Wall { start: DVec2::new(0.0, 1.0), end: DVec2::new(6.0, 1.0), base: -20.0, height: 60.0 };
    let wall = app.add_element("Wall", level, Shape::Planar(PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
    let path = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&path).expect("a floor plan");
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    let model = app.model.clone().unwrap();
    let (x, y) = app.on_screen(DVec3::new(3.0, 1.1, 0.0), 1000.0, 800.0).unwrap();
    let (origin, dir, _) = app.cast(&model, x, y, 1000.0, 800.0);
    assert!(app.cut_under(&model, origin, dir).is_some());
    pick(&mut app, 3.0, 1.1);
    assert_eq!(app.selected_modelled(), [wall]);
}
