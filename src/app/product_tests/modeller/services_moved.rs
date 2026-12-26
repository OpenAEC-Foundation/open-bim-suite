//! Runs of the building services moved, copied and mirrored with what is on them.

use super::modeller_lib::modelling;
use crate::app::{App, Message};
use bim_core::join::{Bend, BendMake};
use bim_core::{ConnectionKind, Element, ElementId, LinearDef, LinearKind, LinearRole, PointDef, PointRole, ProfileDef, Service, Shape};
use glam::{DVec2, DVec3};
use suite_modeller::transform::Map;
use suite_modeller::*;

const DUCT: ProfileDef = ProfileDef::Rectangle { width: 0.3, height: 0.2 };

fn run(app: &mut App, a: DVec3, b: DVec3) -> ElementId {
    let shape = Shape::Linear(LinearDef { start: a, end: b, profile: DUCT, roll: 0.0, role: LinearRole::Duct });
    app.add_element_served("Duct", None, None, Some(Service::SupplyAir), shape).unwrap()
}

fn joints(app: &App, of: impl Fn(&ConnectionKind) -> bool) -> Vec<ElementId> {
    app.modeller.model.iter().filter(|e| matches!(&e.shape, Shape::Connection(c) if of(&c.kind))).map(|e| e.id).collect()
}

/// A duct round a corner, closed at its start, to a grille at its end; the bend is made of two
/// straight pieces, which is not what is found of itself.
fn ducts() -> (App, [ElementId; 2], ElementId) {
    let mut app = modelling();
    let corner = DVec3::new(6.0, 0.0, 3.0);
    let end = DVec3::new(6.0, 5.0, 3.0);
    let a = run(&mut app, DVec3::new(0.0, 0.0, 3.0), corner);
    let b = run(&mut app, corner, end);
    let bends = joints(&app, |k| matches!(k, ConnectionKind::Bend(_)));
    assert_eq!(bends.len(), 1);
    let mut bend = app.modeller.model.get(bends[0]).unwrap().clone();
    if let Shape::Connection(c) = &mut bend.shape {
        c.kind = ConnectionKind::Bend(Bend { radius: 0.75, role: LinearRole::Duct, make: BendMake::Mitre });
    }
    app.modeller.model.replace(bend).unwrap();
    let size = DVec3::new(0.3, 0.3, 0.1);
    let grille = Shape::Point(PointDef { at: end - DVec3::Z * size.z, rotation: 0.0, size, opening: None, mirrored: false, role: PointRole::AirTerminal });
    let grille = app.add_element_served("Grille", None, None, Some(Service::SupplyAir), grille).unwrap();
    let e = Element { flow: Some(120.0), ..app.modeller.model.get(grille).unwrap().clone() };
    app.modeller.model.replace(e).unwrap();
    app.select_modelled(a);
    app.cap_open_ends();
    assert_eq!(app.modeller.refusal, None);
    app.show_modelled();
    app.keep_model_history();
    (app, [a, b], grille)
}

#[test]
fn a_run_copied_or_mirrored_keeps_its_fittings_its_caps_and_its_flow() {
    let maps = [Map::Shift(DVec3::new(0.0, 10.0, 0.0)), Map::Flip { on: DVec2::new(-1.0, 0.0), along: DVec2::Y }, Map::Turn { about: DVec2::new(-3.0, 0.0), angle: 1.0 }];
    for map in maps {
        let (mut app, [a, b], grille) = ducts();
        let before = app.modeller.model.iter().count();
        let made = app.transform_elements(&[a, b, grille], &map, true);
        app.keep_model_history();
        assert_eq!(app.modeller.refusal, None);
        let &[a2, b2, grille2] = &made[..] else { panic!("{made:?}") };
        let model = &app.modeller.model;
        assert_eq!(model.iter().count(), 2 * before, "{map:?}: the bend and the cap were copied too, once");
        // the bend is of two pieces at both corners
        let mitred = joints(&app, |k| matches!(k, ConnectionKind::Bend(Bend { radius: 0.75, make: BendMake::Mitre, .. })));
        assert_eq!(mitred.len(), 2, "{map:?}");
        assert_eq!(model.connections_of(b2).map(|e| e.id).collect::<Vec<_>>(), mitred[1..]);
        assert_eq!(joints(&app, |k| matches!(k, ConnectionKind::Cap(_))).len(), 2, "{map:?}");
        let names: std::collections::HashSet<&str> = model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).map(|e| e.name.as_str()).collect();
        assert_eq!(names.len(), 4, "each a name of its own: {names:?}");
        // closed at one side and on the grille at the other, which gives as much air
        assert!([a2, b2].iter().all(|id| model.open_service_ends(*id).is_empty()), "{map:?}");
        assert_eq!(model.get(grille2).unwrap().flow, Some(120.0));
        let flows = model.flows();
        assert_eq!([a, b, a2, b2].map(|id| flows[&id].hourly), [120.0; 4]);
        assert_eq!(app.modeller.systems.len(), 2);
        // all of it is one step
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.iter().count(), before);
    }
}

#[test]
fn a_grille_moved_with_its_duct_still_says_its_flow() {
    let (mut app, [a, b], grille) = ducts();
    for map in [Map::Shift(DVec3::new(2.0, 1.0, 0.5)), Map::Turn { about: DVec2::ZERO, angle: 0.5 }] {
        app.transform_elements(&[a, b, grille], &map, false);
        let model = &app.modeller.model;
        assert_eq!(model.get(grille).unwrap().flow, Some(120.0), "{map:?}");
        assert_eq!(model.connectors(grille)[0].1, Some(b));
        assert_eq!(model.flows()[&a].hourly, 120.0);
        assert_eq!(joints(&app, |k| matches!(k, ConnectionKind::Bend(Bend { make: BendMake::Mitre, .. }))).len(), 1);
    }
}

#[test]
fn a_cable_tray_mirrored_is_closed_at_the_same_end() {
    let mut app = modelling();
    let shape = app.shape_for(ModelTool::Linear(LinearKind::CableTray), DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0));
    let tray = app.add_element_served("Tray", None, None, Some(Service::Power), shape).unwrap();
    app.select_modelled(tray);
    app.cap_open_ends();
    // open again at x = 5: closed at x = 0 alone
    let cap = joints(&app, |k| matches!(k, ConnectionKind::Cap(c) if c.at_end))[0];
    app.modeller.model.remove(cap);
    let made = app.transform_elements(&[tray], &Map::Flip { on: DVec2::new(-1.0, 0.0), along: DVec2::Y }, true);
    let open = app.modeller.model.open_service_ends(made[0]);
    assert_eq!(open.len(), 1);
    assert!((open[0].x + 7.0).abs() < 1e-9, "closed at x = -2, where the mirror has the closed end: {open:?}");
}
