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
