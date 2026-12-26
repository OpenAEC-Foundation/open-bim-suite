#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::edit::{edit_points};
use crate::app::{App};
use bim_core::{ElementId};
use glam::{DVec2};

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
fn a_wall_between_two_others_has_a_dimension_to_each_and_the_joined_walls_follow() {
    let mut app = modelling();
    // seen from this far a click is near every line: the walls go where they are clicked
    app.modeller.snaps.line = false;
    app.modeller.snaps.middle = false;
    // a U open to the east: south wall 1, west wall 2, north wall 3; and a loose wall 4 in between
    walls(&mut app, &[(6.0, 0.0), (0.0, 0.0), (0.0, 4.0), (6.0, 4.0)]);
    walls(&mut app, &[(1.0, 1.5), (5.0, 1.5)]);
    app.select_modelled(ElementId(4));
    let dims = app.temp_dims();
    let mut distances: Vec<f64> = dims.iter().filter(|d| d.kind == suite_modeller::temp_dims::TempDimKind::Distance).map(|d| d.distance).collect();
    distances.sort_by(f64::total_cmp);
    assert_eq!(distances, vec![1.5, 2.5], "to the south wall and to the north wall");
    // the dimension to the north wall set to 1 m: the loose wall moves north by 1.5
    let north = dims.iter().position(|d| (d.distance - 2.5).abs() < 1e-9).unwrap();
    assert!(app.set_temp_dim(north, 1.0));
    assert_eq!(ends(&app, 4), (DVec2::new(1.0, 3.0), DVec2::new(5.0, 3.0)));
    // the west wall is not parallel to it: no dimension to it; a value below zero is refused
    assert!(!app.set_temp_dim(0, -1.0));
    // the north wall moved by its dimension to the loose one: the west wall's corner follows
    app.select_modelled(ElementId(3));
    let to_loose = app.temp_dims().iter().position(|d| (d.distance - 1.0).abs() < 1e-9).expect("to the loose wall");
    assert!(app.set_temp_dim(to_loose, 2.0));
    assert_eq!(ends(&app, 3), (DVec2::new(0.0, 5.0), DVec2::new(6.0, 5.0)));
    assert_eq!(ends(&app, 2).1, DVec2::new(0.0, 5.0), "the corner goes with it");
}
