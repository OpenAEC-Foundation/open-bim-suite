#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::curtain::*;
use crate::app::App;
use bim_core::{BayPanel, ElementId, Shape, SystemDef};
use glam::{DVec3};

use super::modeller_lib::{click, modelling};

use suite_modeller::ModelTool;


use crate::app::Message;

use crate::viewport::Navigate;

/// A curtain wall of 6 m along x, 3 m high, in bays of 1.5, and its id.
pub fn wall() -> (App, ElementId) {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
    app.place_message(suite_modeller::placement::PlaceMessage::Field(suite_modeller::placement::PlaceField::Height, "3".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    app.set_model_tool(None);
    app.modeller.points.clear();
    let id = app.modeller.model.iter().next().unwrap().id;
    (app, id)
}

pub fn system(app: &App, id: ElementId) -> SystemDef {
    let Shape::System(s) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    s
}

/// A click on the wall's face at `u` along and `v` up, seen from the front.
pub fn face_click(app: &mut App, u: f64, v: f64, add: bool) {
    let (sx, sy) = app.on_screen(DVec3::new(u, 0.0, v), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add }));
}

#[test]
fn curtain_members_become_regular_lines_without_duplicate_solids() {
    let (mut app, id) = wall();
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    let count = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcMember").count();
    let n = count(&app);
    let _ = app.update(Message::CurtainTool(CurtainTool::Member));
    face_click(&mut app, 1.5, 0.6, false);
    assert_eq!(count(&app), n - 1);
    let first = app.selected_modelled()[0];
    let linear = |app: &App, id| {
        let Shape::Linear(line) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        line
    };
    let upright = linear(&app, first);
    assert!((upright.start.x - 1.5).abs() < 1e-6 && upright.end.z > upright.start.z);
    let _ = app.update(Message::CurtainTool(CurtainTool::Member));
    face_click(&mut app, 0.7, 1.5, false);
    assert_eq!(count(&app), n - 2);
    let rail = linear(&app, app.selected_modelled()[0]);
    assert!((rail.end.x - 1.5).abs() < 1e-6 && (rail.start.z - 1.5).abs() < 1e-6);
    let grid = system(&app, id).grid.unwrap();
    assert_eq!(grid.released, vec![(1, None), (0, Some(1))]);
    let encoded = serde_json::to_string(&grid).unwrap();
    assert_eq!(serde_json::from_str::<bim_core::OwnGrid>(&encoded).unwrap(), grid);
}

#[test]
fn grid_lines_are_added_taken_away_and_typed_and_a_bay_gets_a_panel_of_its_own() {
    let (mut app, id) = wall();
    assert_eq!(system(&app, id).grid, None);
    // from above a click on the wall adds an upright line there
    let _ = app.update(Message::CurtainTool(CurtainTool::Line));
    click(&mut app, 2.2, 0.1);
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 3.0, 4.5]);
    // from the front: near the foot an upright line, in the middle of a bay near its side a level one
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    face_click(&mut app, 5.2, 0.1, false);
    face_click(&mut app, 0.1, 2.0, false);
    let own = system(&app, id).grid.unwrap();
    assert_eq!((own.along.clone(), own.up.clone()), (vec![1.5, 2.2, 3.0, 4.5, 5.2], vec![1.5, 2.0]));
    // Shift and a click takes the line nearest away
    face_click(&mut app, 3.05, 0.6, true);
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 4.5, 5.2]);
    // the Panel tool steps a bay through closed, open and glass again
    let plates = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| matches!(p.class, "IfcPlate" | "IfcCovering" | "IfcDoor")).count();
    let all = plates(&app);
    let _ = app.update(Message::CurtainTool(CurtainTool::Panel));
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!((system(&app, id).grid.unwrap().panels, plates(&app)), (vec![(0, 0, BayPanel::Solid)], all));
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!(system(&app, id).grid.unwrap().panels, vec![(0, 0, BayPanel::Door)]);
    assert_eq!(app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcDoor").count(), 1);
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!((system(&app, id).grid.unwrap().panels, plates(&app)), (vec![(0, 0, BayPanel::Open)], all - 1));
    face_click(&mut app, 0.7, 0.7, false);
    assert_eq!(plates(&app), all);
    // a drag with the Grid line tool moves the line it began on: the one at 4.5 to 4.0
    let _ = app.update(Message::CurtainTool(CurtainTool::Line));
    let (a, b) = (app.on_screen(DVec3::new(4.52, 0.0, 0.8), 1000.0, 800.0).unwrap(), app.on_screen(DVec3::new(4.0, 0.0, 0.9), 1000.0, 800.0).unwrap());
    for done in [false, true] {
        let _ = app.update(Message::Navigate(Navigate::Box { x0: a.0, y0: a.1, x1: b.0, y1: b.1, width: 1000.0, height: 800.0, done, add: false }));
    }
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 4.0, 5.2]);
    assert!(app.box_select.is_none());
    let _ = app.update(Message::CurtainTool(CurtainTool::Line));
    // a line is typed where it stands and removed in the properties; one step back each
    let _ = app.update(Message::CurtainTool(CurtainTool::Panel));
    app.select_modelled(id);
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::GridAlong(1), "2.4".into()));
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.4, 4.0, 5.2]);
    let _ = app.update(Message::RemoveGridLine(false, 0));
    assert_eq!(system(&app, id).grid.unwrap().up, [2.0]);
    let _ = app.update(Message::Undo);
    assert_eq!(system(&app, id).grid.unwrap().up, [1.5, 2.0]);
    app.select_modelled(id);
    // a line closer to the next than a member is wide is refused, and the wall stays
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::GridAlong(1), "1.52".into()));
    assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.4, 4.0, 5.2]);
    assert!(app.modeller.refusal.is_some(), "and it is told why");
    // Equal bays gives the grid of its spacing back
    let _ = app.update(Message::EqualGrid);
    assert_eq!(system(&app, id).grid, None);
}
