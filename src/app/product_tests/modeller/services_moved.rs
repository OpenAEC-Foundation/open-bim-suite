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

#[test]
fn what_carries_cables_is_a_tray_a_ladder_or_a_conduit_by_its_type() {
    use suite_modeller::placement::PlaceMessage;
    use suite_modeller::type_select::TypeSelectMessage;
    let round = |e: &Element| matches!(&e.shape, Shape::Linear(LinearDef { profile: ProfileDef::Catalogue { shape: bim_library::ProfileShape::Chs { d, .. }, .. }, .. }) if (*d - 0.019).abs() < 1e-9 || (*d - 0.025).abs() < 1e-9);
    let mut app = modelling();
    let tool = ModelTool::Linear(LinearKind::CableTray);
    app.set_model_tool(Some((tool, "Cable tray")));
    // the tool offers them all
    let offered = |app: &App| -> Vec<String> { app.type_choices(openaec_ui::Language::English).unwrap().options.into_iter().filter_map(|c| c.id).collect() };
    let all = ["tray.cable-tray-60", "tray.cable-tray-110", "tray.cable-ladder-60", "tray.cable-ladder-100", "conduit.pvc", "conduit.steel"];
    assert_eq!(offered(&app), all);
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("conduit.pvc".into()))));
    let _ = app.update(Message::Place(PlaceMessage::Size("19".into())));
    for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)] {
        super::modeller_lib::click(&mut app, x, y);
    }
    let runs: Vec<Element> = app.modeller.model.iter().filter(|e| e.linear_kind() == Some(LinearKind::CableTray)).cloned().collect();
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().all(|e| round(e) && e.service_type.as_deref() == Some("conduit.pvc")), "{runs:?}");
    // round the corner with the bend of its type
    let radii: Vec<f64> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(bim_core::ConnectionDef { kind: ConnectionKind::Bend(b), .. }) => Some(b.radius), _ => None }).collect();
    assert_eq!(radii, [4.0]);
    // back to no type: a tray again, of its usual size
    let _ = app.update(Message::Place(PlaceMessage::Kind(None)));
    assert!(!app.modeller.placement.of(tool).round);
    assert!((app.modeller.placement.of(tool).width - 0.3).abs() < 1e-9);
    app.set_model_tool(None);

    // the same list for one that stands: a ladder and a conduit again, each one step
    let id = runs[0].id;
    app.select_modelled(id);
    assert_eq!(offered(&app), all);
    app.keep_model_history();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some("tray.cable-ladder-60".into()))));
    assert_eq!(app.modeller.refusal, None);
    let e = app.modeller.model.get(id).unwrap();
    assert_eq!((round(e), e.service_type.as_deref()), (false, Some("tray.cable-ladder-60")));
    let _ = app.update(Message::Undo);
    assert!(round(app.modeller.model.get(id).unwrap()));
}

#[test]
fn a_network_gets_insulation_in_one_step_and_says_so_apart_from_itself() {
    let (mut app, [a, b], _) = ducts();
    let of = |app: &App, id: ElementId| app.modeller.model.get(id).unwrap().insulation.clone();
    let said = |app: &App, id: ElementId, key: &str| -> Option<String> {
        app.model.as_ref()?.element_props(app.shown_modelled(id)?).into_iter().find(|(k, _)| k == key).map(|(_, value)| value)
    };
    let volume = said(&app, a, "Volume");
    assert!(volume.is_some() && said(&app, a, "Insulation").is_none());
    app.select_modelled(a);
    let _ = app.update(Message::SelectNetwork);
    let _ = app.update(Message::InsulateRuns(Some("insulation.mineral-wool-30".into())));
    assert_eq!(app.modeller.refusal, None);
    for id in [a, b] {
        let round = of(&app, id).unwrap();
        assert_eq!((round.kind.as_deref(), round.material.as_str(), round.thickness), (Some("insulation.mineral-wool-30"), "mineral-wool", 0.03));
    }
    assert!(app.selected_modelled().contains(&b), "what was selected still is");
    // the volume of the duct is still its own, that of the insulation is told by itself
    assert_eq!(said(&app, a, "Volume"), volume);
    assert_eq!(said(&app, a, "Insulation").as_deref(), Some("mineral wool 30 mm"));
    let bend = joints(&app, |k| matches!(k, ConnectionKind::Bend(_)))[0];
    assert_eq!(said(&app, bend, "Insulation").as_deref(), Some("mineral wool"));
    let around: f64 = said(&app, a, "InsulationVolume").unwrap().trim_end_matches(" m³").parse().unwrap();
    // 0.75 times the width of 0.3 taken by the bend
    let across = 0.36 * 0.26 - 0.3 * 0.2;
    assert!((around - across * (6.0 - 0.225)).abs() < 1e-4, "{around}");
    // a run beside it is insulated as well, and none is taken off again
    app.select_modelled(a);
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::Beside, "700".into()));
    let _ = app.update(Message::RunBeside);
    let made = app.selected_modelled()[0];
    assert!(made != a && of(&app, made) == of(&app, a));
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    assert_eq!([of(&app, a), of(&app, b)], [None, None], "one step");
    let _ = app.update(Message::Redo);
    app.select_modelled(a);
    let _ = app.update(Message::InsulateRuns(None));
    assert!(of(&app, a).is_none() && of(&app, b).is_some());
}

#[test]
fn a_duct_gets_a_lining_in_one_step_and_the_air_goes_faster_through_it() {
    let (mut app, [a, b], _) = ducts();
    let said = |app: &App, id: ElementId, key: &str| -> Option<String> {
        app.model.as_ref()?.element_props(app.shown_modelled(id)?).into_iter().find(|(k, _)| k == key).map(|(_, value)| value)
    };
    let speed = |app: &App| app.modeller.flows[&a].speed.unwrap();
    // (a duct of sheet: in one drawn solid there is no inside)
    let sheet = suite_modeller::service_profile(bim_core::LinearKind::Duct, false, 0.3, 0.2, Some(0.001));
    let walled = [a, b].map(|id| {
        let mut e = app.modeller.model.get(id).unwrap().clone();
        if let Shape::Linear(l) = &mut e.shape {
            l.profile = sheet.clone();
        }
        e
    });
    app.modeller.model.edit_connected(walled.to_vec(), &[]).unwrap();
    app.show_modelled();
    app.keep_model_history();
    let before = speed(&app);
    app.select_modelled(a);
    let _ = app.update(Message::SelectNetwork);
    // (what goes round a run is no lining)
    let _ = app.update(Message::LineRuns(Some("insulation.mineral-wool-30".into())));
    assert!(app.modeller.model.get(a).unwrap().lining.is_none());
    let _ = app.update(Message::LineRuns(Some("lining.mineral-wool-25".into())));
    assert_eq!(app.modeller.refusal, None);
    assert!([a, b].iter().all(|id| app.modeller.model.get(*id).unwrap().lined().is_some()));
    assert_eq!(said(&app, a, "Lining").as_deref(), Some("mineral wool 25 mm"));
    assert!(said(&app, a, "Insulation").is_none() && said(&app, a, "LiningVolume").is_some());
    assert!(speed(&app) > before * 1.2, "{before} {}", speed(&app));
    let _ = app.update(Message::Undo);
    assert!([a, b].iter().all(|id| app.modeller.model.get(*id).unwrap().lining.is_none()), "one step");
    assert_eq!(speed(&app), before);
}

#[test]
fn a_run_is_laid_flexible_or_provisional_in_one_step_and_its_bend_goes_with_it() {
    use bim_core::Laid;
    let mut app = modelling();
    let round = |app: &mut App, a: DVec3, b: DVec3| {
        let shape = Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Circle { diameter: 0.2 }, roll: 0.0, role: LinearRole::Duct });
        app.add_element_served("Duct", None, None, Some(Service::SupplyAir), shape).unwrap()
    };
    let said = |app: &App, id: ElementId, key: &str| -> Option<String> {
        app.model.as_ref()?.element_props(app.shown_modelled(id)?).into_iter().find(|(k, _)| k == key).map(|(_, value)| value)
    };
    let (corner, end) = (DVec3::new(4.0, 0.0, 3.0), DVec3::new(6.0, 2.0, 3.0));
    round(&mut app, DVec3::new(0.0, 0.0, 3.0), corner);
    let hose = round(&mut app, corner, end);
    app.keep_model_history();
    let bends = |app: &App| joints(app, |k| matches!(k, ConnectionKind::Bend(_))).len();
    assert_eq!(bends(&app), 1);
    let straight = said(&app, hose, "Length").unwrap();
    app.select_modelled(hose);
    let _ = app.update(Message::LayRuns(Laid::Flexible));
    assert_eq!((app.modeller.refusal, bends(&app), app.modeller.model.get(hose).unwrap().laid), (None, 0, Laid::Flexible));
    assert_eq!((said(&app, hose, "Laid").as_deref(), said(&app, hose, "PredefinedType").as_deref()), (Some("flexible"), Some("FLEXIBLESEGMENT")));
    let long = said(&app, hose, "Length").unwrap();
    assert_ne!(long, straight, "it is as long as its curve");
    assert_eq!(app.selected_modelled(), [hose]);
    let _ = app.update(Message::Undo);
    assert_eq!((bends(&app), app.modeller.model.get(hose).unwrap().laid), (1, Laid::Rigid), "one step");
    let _ = app.update(Message::Redo);
    assert_eq!((bends(&app), said(&app, hose, "Length")), (0, Some(long)));
    // not worked out yet: a line; and then rigid, with its bend (a step made again selects nothing)
    app.select_modelled(hose);
    let _ = app.update(Message::LayRuns(Laid::Provisional));
    assert_eq!((bends(&app), said(&app, hose, "Laid").as_deref()), (0, Some("provisional")));
    let _ = app.update(Message::LayRuns(Laid::Rigid));
    assert_eq!((bends(&app), said(&app, hose, "Laid")), (1, None));
    // a rectangular duct is no hose
    let (mut app, [a, _], _) = ducts();
    app.select_modelled(a);
    let _ = app.update(Message::LayRuns(Laid::Flexible));
    assert!(app.modeller.model.get(a).unwrap().laid.is_rigid());
}

#[test]
fn a_run_cut_in_two_leaves_what_it_runs_on_into_where_it_is() {
    let (mut app, [a, b], grille) = ducts();
    let before = app.modeller.model.clone();
    let c = app.split_element(a, DVec2::new(2.0, 0.1)).expect("a cut");
    assert_eq!(app.modeller.refusal, None);
    let model = &app.modeller.model;
    let line = |id: ElementId| match model.get(id).unwrap().shape_in_project(&model.grid) { Shape::Linear(l) => [l.start.x, l.end.x], _ => panic!("a run") };
    assert_eq!((line(a), line(c)), ([0.0, 2.0], [2.0, 6.0]));
    // the next run and the grille have not moved, and the bend and the cap are where they were
    assert_eq!([b, grille].map(|id| model.get(id).unwrap().shape.clone()), [b, grille].map(|id| before.get(id).unwrap().shape.clone()));
    assert_eq!(model.iter().count(), before.iter().count() + 1);
    let on = |id: ElementId| model.connections_of(id).map(|e| match &e.shape { Shape::Connection(c) => matches!(c.kind, ConnectionKind::Bend(_)), _ => false }).collect::<Vec<_>>();
    assert_eq!((on(a), on(c)), (vec![false], vec![true]));
    // still one system, all of it with the flow of the grille
    let flows = model.flows();
    assert_eq!([a, b, c].map(|id| flows[&id].hourly), [120.0; 3]);
    assert!([a, b, c].iter().all(|id| model.open_service_ends(*id).is_empty()));
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model, before, "one step");
}
