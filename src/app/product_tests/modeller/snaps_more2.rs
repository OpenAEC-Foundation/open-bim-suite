#![allow(dead_code)]
use suite_modeller::*;
use super::modeller_lib::*;
use suite_modeller::snaps::*;
use crate::app::App;



use glam::DVec3;

#[test]
fn with_ortho_on_a_wall_runs_straight_from_its_last_point_whatever_the_click_lands_on() {
    let mut app = modelling();
    // a wall to snap to: its end off the line of the next one
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, -40.0, -30.0);
    click(&mut app, 60.0, -30.0);
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    let (w, h) = (800.0, 600.0);
    let at = |app: &App, p: DVec3| {
        let (x, y) = app.on_screen(p, w, h).unwrap();
        app.snapped(p, x, y, w, h)
    };
    // 15 degrees off: still along x, not only within a few degrees of it
    assert_eq!(at(&app, DVec3::new(5.0, 1.34, 0.0)), DVec3::new(5.0, 0.0, 0.0));
    // nearer upright: along y
    assert_eq!(at(&app, DVec3::new(1.2, 4.0, 0.0)), DVec3::new(0.0, 4.0, 0.0));
    // the end of the other wall, taken across onto the axis: its x, along x from the start
    let end = at(&app, DVec3::new(60.02, -29.98, 0.0));
    assert_eq!(end, DVec3::new(60.0, 0.0, 0.0), "the end's x along the first axis");
    // Ortho off: any angle; Polar on: the diagonals too, so not held to x or y
    app.modeller.snaps.toggle(Snap::Ortho);
    assert_eq!(at(&app, DVec3::new(5.0, 1.34, 0.0)), DVec3::new(5.0, 1.34, 0.0));
    app.modeller.snaps.toggle(Snap::Ortho);
    app.modeller.snaps.toggle(Snap::Polar);
    assert_eq!(at(&app, DVec3::new(5.0, 1.34, 0.0)), DVec3::new(5.0, 1.34, 0.0));
}

#[test]
fn a_click_lands_on_the_middle_of_a_wall_and_on_its_line_unless_switched_off() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, -20.0, 0.0);
    click(&mut app, 20.0, 0.0);
    app.set_model_tool(None);
    let (w, h) = (800.0, 600.0);
    let at = |app: &App, p: DVec3| {
        let (x, y) = app.on_screen(p, w, h).unwrap();
        app.snapped(p, x, y, w, h)
    };
    // near the middle: the middle; near the line elsewhere: on the line, and on whole
    // centimetres along it as a free click is
    assert_eq!(at(&app, DVec3::new(0.03, 0.04, 0.0)), DVec3::new(0.0, 0.0, 0.0));
    let on = at(&app, DVec3::new(10.513, 0.04, 0.0));
    assert!((on - DVec3::new(10.51, 0.0, 0.0)).length() < 1e-9, "{on}");
    // switched off, the click is where it is, in whole centimetres; and not even those (the
    // grid's off too: the wall's middle is on the origin, which the grid snaps to)
    app.modeller.snaps.toggle(Snap::Middle);
    app.modeller.snaps.toggle(Snap::Line);
    app.modeller.snaps.toggle(Snap::Grid);
    assert_eq!(at(&app, DVec3::new(0.03, 0.04, 0.0)), DVec3::new(0.03, 0.04, 0.0));
    assert_eq!(at(&app, DVec3::new(10.513, 0.044, 0.0)), DVec3::new(10.51, 0.04, 0.0));
    app.modeller.snaps.toggle(Snap::Round);
    assert_eq!(at(&app, DVec3::new(10.513, 0.044, 0.0)), DVec3::new(10.513, 0.044, 0.0));
    // the ends go with their own switch
    assert_eq!(at(&app, DVec3::new(20.02, 0.03, 0.0)), DVec3::new(20.0, 0.0, 0.0));
    app.modeller.snaps.toggle(Snap::End);
    assert_eq!(at(&app, DVec3::new(20.02, 0.03, 0.0)), DVec3::new(20.02, 0.03, 0.0));
    app.modeller.snaps.toggle(Snap::Intersection);
    app.modeller.snaps.toggle(Snap::Perpendicular);
    app.modeller.snaps.toggle(Snap::Center);
    app.modeller.snaps.toggle(Snap::Tangent);
    assert!(Snap::ALL.iter().filter(|s| app.modeller.snaps.is(**s)).count() == 1);
    // the cursor's point carries the mark of its snap: the grid, with all snaps on again
    app.modeller.snaps = Snaps::default();
    app.add_grid_line(glam::DVec2::new(5.0, -3.0), glam::DVec2::new(5.0, 9.0)).unwrap();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let hover = |app: &mut App, p: DVec3| {
        let (x, y) = app.on_screen(p, w, h).unwrap();
        app.model_hover(x, y, w, h);
        (app.modeller.cursor.unwrap(), app.modeller.snap_mark)
    };
    assert_eq!(hover(&mut app, DVec3::new(5.02, 9.03, 0.0)), (DVec3::new(5.0, 9.0, 0.0), Some(Snap::Grid)));
    assert_eq!(hover(&mut app, DVec3::new(-20.02, 0.03, 0.0)), (DVec3::new(-20.0, 0.0, 0.0), Some(Snap::End)));
    assert_eq!(hover(&mut app, DVec3::new(0.02, 0.03, 0.0)), (DVec3::new(0.0, 0.0, 0.0), Some(Snap::Middle)));
    assert_eq!(hover(&mut app, DVec3::new(-10.513, 0.04, 0.0)).1, Some(Snap::Line));
    assert_eq!(hover(&mut app, DVec3::new(-10.513, 7.0, 0.0)).1, None);
}

#[test]
fn a_click_lands_where_two_lines_cross_and_on_the_foot_of_a_perpendicular_from_the_last_point() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, -20.0, 0.0);
    click(&mut app, 20.0, 0.0);
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 3.0, -20.0);
    click(&mut app, 3.0, 30.0);
    app.set_model_tool(None);
    let (w, h) = (800.0, 600.0);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let hover = |app: &mut App, p: DVec3| {
        let (x, y) = app.on_screen(p, w, h).unwrap();
        app.model_hover(x, y, w, h);
        (app.modeller.cursor.unwrap(), app.modeller.snap_mark)
    };
    // the walls cross at (3, 0), away from their ends and their middles
    assert_eq!(hover(&mut app, DVec3::new(3.02, 0.03, 0.0)), (DVec3::new(3.0, 0.0, 0.0), Some(Snap::Intersection)));
    // switched off, it is a point on a line
    app.modeller.snaps.toggle(Snap::Intersection);
    assert_eq!(hover(&mut app, DVec3::new(3.02, 0.03, 0.0)).1, Some(Snap::Line));
    app.modeller.snaps.toggle(Snap::Intersection);
    // a first point at (8, 6): the foot of the perpendicular to the first wall is (8, 0)
    click(&mut app, 8.0, 6.0);
    assert_eq!(hover(&mut app, DVec3::new(8.03, 0.04, 0.0)), (DVec3::new(8.0, 0.0, 0.0), Some(Snap::Perpendicular)));
    app.modeller.snaps.toggle(Snap::Perpendicular);
    assert_eq!(hover(&mut app, DVec3::new(8.03, 0.04, 0.0)).1, Some(Snap::Line));
    // both have a name and a tip for their switches
    assert!(Snap::ALL.contains(&Snap::Intersection) && Snap::ALL.contains(&Snap::Perpendicular));
    assert_eq!(Snap::Perpendicular.label(openaec_ui::Language::Dutch), "Haaks");
}
