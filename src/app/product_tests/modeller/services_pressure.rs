//! What the fittings and the appliances lose of the pressure, typed in the pane, listed with the
//! properties, selected as a way and shown in colours.

use super::modeller_lib::modelling;
use crate::app::kinds::modeller::element_props::ElementField;
use crate::app::kinds::modeller::pressure::RunColour;
use crate::app::{App, Message};
use bim_core::{ConnectionKind, Element, ElementId, LinearDef, LinearRole, PointDef, PointRole, ProfileDef, Service, Shape};
use crate::remote::RemoteExt as _;
use glam::DVec3;
use serde_json::json;
use std::collections::BTreeSet;
use suite_modeller::*;

/// A unit, a duct of 8 m from it with a grille at its end, and halfway a branch of 2 m to a
/// second one; both grilles ask 648 m³/h.
struct Net {
    unit: ElementId,
    main: ElementId,
    branch: ElementId,
    tee: ElementId,
    far: ElementId,
    near: ElementId,
}

fn net() -> (App, Net) {
    let mut app = modelling();
    let point = |app: &mut App, role: PointRole, at: [f64; 3], size: [f64; 3]| {
        let shape = Shape::Point(PointDef { at: at.into(), rotation: 0.0, size: size.into(), opening: None, mirrored: false, role });
        app.add_element_served("Thing", None, None, None, shape).unwrap()
    };
    let unit = point(&mut app, PointRole::AirHandlingUnit, [-1.0, -0.25, 2.5], [2.0, 1.0, 1.0]);
    let run = |app: &mut App, a: DVec3, b: DVec3| {
        let shape = Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: LinearRole::Duct });
        app.add_element_served("Duct", None, None, Some(Service::SupplyAir), shape).unwrap()
    };
    let z = DVec3::Z * 3.0;
    let main = run(&mut app, z, z + DVec3::X * 8.0);
    let branch = run(&mut app, z + DVec3::X * 4.0, z + DVec3::new(4.0, 2.0, 0.0));
    let [far, near] = [[8.0, 0.0, 2.9], [4.0, 2.0, 2.9]].map(|at| point(&mut app, PointRole::AirTerminal, at, [0.3, 0.3, 0.1]));
    let series = app.library.service_types.iter().find(|t| t.carrier == bim_library::service::Carrier::Duct && t.section != bim_library::service::Section::Round && t.roughness().is_some()).expect("a rectangular duct").id.clone();
    let changed: Vec<Element> = [main, branch, far, near]
        .into_iter()
        .map(|id| {
            let e = app.modeller.model.get(id).unwrap().clone();
            if id == main || id == branch { Element { service_type: Some(series.clone()), ..e } } else { Element { flow: Some(648.0), ..e } }
        })
        .collect();
    for e in changed {
        app.modeller.model.replace(e).unwrap();
    }
    app.show_modelled();
    app.keep_model_history();
    let tee = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Tee(_)))).expect("a tee").id;
    (app, Net { unit, main, branch, tee, far, near })
}

/// What property `key` of `id` says in the model shown.
fn told(app: &App, id: ElementId, key: &str) -> Option<String> {
    let shown = app.shown_modelled(id).expect("shown");
    app.model.as_ref().unwrap().element_props(shown).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn pascals(app: &App, id: ElementId, key: &str) -> f64 {
    let said = told(app, id, key).unwrap_or_else(|| panic!("{key} of {id:?}"));
    said.strip_suffix(" Pa").expect("pascals").parse().unwrap()
}

fn typed(app: &mut App, ids: &[ElementId], field: ElementField, text: &str) {
    app.select_modelled_all(ids);
    let _ = app.update(Message::ElementTyping(field, text.into()));
    let _ = app.update(Message::ElementFieldDone);
}

#[test]
fn what_a_fitting_and_a_terminal_lose_is_typed_and_told_on_the_whole_way() {
    let (mut app, n) = net();
    // 1296 m³/h up to the branch, 648 past it: 4 × 0.671 + 2 × 0.188 = 3.06 Pa in the ducts to the
    // near grille and 4 × 0.671 + 4 × 0.188 = 3.44 Pa to the far one, and into the branch 0.985 ×
    // 2.4 = 2.36 Pa (all by hand in the tests of `flow::loss`)
    let close = |found: f64, by_hand: f64| assert!((found - by_hand).abs() < 0.1, "{found} {by_hand}");
    close(pascals(&app, n.near, "Route loss"), 5.42);
    close(pascals(&app, n.far, "Route loss"), 3.44);
    assert_eq!(pascals(&app, n.near, "To throttle"), 0.0);
    close(pascals(&app, n.far, "To throttle"), 1.98);
    assert_eq!(told(&app, n.tee, "Loss factor").as_deref(), Some("0.98"));
    assert_eq!((told(&app, n.main, "Speed").as_deref(), told(&app, n.branch, "Speed").as_deref()), (Some("4.00 m/s"), Some("2.00 m/s")));
    assert_eq!(told(&app, n.main, "Friction").as_deref(), Some("0.67 Pa/m"));
    assert_eq!(told(&app, n.near, "Without figures").as_deref(), Some("1"), "what the grille loses");
    assert_eq!(told(&app, n.near, "Kv"), None, "no valve in a duct");

    // the factor the maker says: not before Enter, and one step
    app.select_modelled(n.tee);
    let _ = app.update(Message::ElementTyping(ElementField::LossFactor, "2".into()));
    let factor = |app: &App| app.modeller.model.get(n.tee).unwrap().fitting.as_ref().and_then(|f| f.factor);
    assert_eq!(factor(&app), None);
    let _ = app.update(Message::ElementFieldDone);
    assert_eq!((factor(&app), app.selected_modelled()), (Some(2.0), vec![n.tee]));
    close(pascals(&app, n.near, "Route loss"), 3.06 + 4.8);
    let _ = app.update(Message::Undo);
    assert_eq!(factor(&app), None);
    close(pascals(&app, n.near, "Route loss"), 5.42);
    let _ = app.update(Message::Redo);
    assert_eq!(factor(&app), Some(2.0));
    // no figure changes nothing, an empty field gives back the estimate
    typed(&mut app, &[n.tee], ElementField::LossFactor, "much");
    assert_eq!(factor(&app), Some(2.0));
    typed(&mut app, &[n.tee], ElementField::LossFactor, "");
    assert_eq!(app.modeller.model.get(n.tee).unwrap().fitting, None);

    // both grilles together, one step
    let pressure = |app: &App, id| app.modeller.model.get(id).unwrap().fitting.as_ref().and_then(|f| f.pressure);
    typed(&mut app, &[n.far, n.near], ElementField::PressureLoss, "25");
    assert_eq!([n.far, n.near].map(|id| pressure(&app, id)), [Some(25.0); 2]);
    close(pascals(&app, n.near, "Route loss"), 30.42);
    assert_eq!(told(&app, n.near, "Without figures"), None);
    let _ = app.update(Message::Undo);
    assert_eq!([n.far, n.near].map(|id| pressure(&app, id)), [None; 2]);

    // a number to order by, of a fitting and an appliance alike; a duct has none of the three
    typed(&mut app, &[n.tee, n.far], ElementField::Article, "T-300");
    assert_eq!([n.tee, n.far].map(|id| told(&app, id, "Article number")), [Some("T-300".to_string()), Some("T-300".to_string())]);
    let before = app.modeller.model.clone();
    for field in [ElementField::LossFactor, ElementField::PressureLoss, ElementField::Article] {
        typed(&mut app, &[n.main, n.tee], field, "3");
    }
    assert_eq!(app.modeller.model, before);
}

#[test]
fn a_fitting_loses_and_is_ordered_as_its_type_says_until_it_says_so_itself() {
    use crate::app::kinds::library::connections::{ConnectionMessage, Field};
    let (mut app, n) = net();
    let close = |found: f64, by_hand: f64| assert!((found - by_hand).abs() < 0.1, "{found} {by_hand}");
    // 3.06 Pa in the ducts to the near grille, and 2.4 Pa for each 1 of the factor of the tee
    close(pascals(&app, n.near, "Route loss"), 5.42);
    let _ = app.update(Message::Connection(ConnectionMessage::Pick("services.tee.duct".into())));
    let say = |app: &mut App, field: Field, text: &str| {
        let _ = app.update(Message::Connection(ConnectionMessage::Typed(field, text.into())));
    };
    say(&mut app, Field::LossFactor, "2");
    say(&mut app, Field::Article, "T-300");
    assert_eq!(app.modeller.model.get(n.tee).unwrap().fitting, None, "the tee keeps no copy of it");
    close(pascals(&app, n.near, "Route loss"), 3.06 + 4.8);
    assert_eq!(told(&app, n.tee, "Article number").as_deref(), Some("T-300"));
    // what is no factor is not taken
    say(&mut app, Field::LossFactor, "-1");
    assert!(app.connection_view.refused.is_some());
    close(pascals(&app, n.near, "Route loss"), 3.06 + 4.8);

    // what is typed on the tee goes first, and gone it is that of the type again
    typed(&mut app, &[n.tee], ElementField::LossFactor, "0.5");
    typed(&mut app, &[n.tee], ElementField::Article, "T-9");
    close(pascals(&app, n.near, "Route loss"), 3.06 + 1.2);
    assert_eq!(told(&app, n.tee, "Article number").as_deref(), Some("T-9"));
    for field in [ElementField::LossFactor, ElementField::Article] {
        typed(&mut app, &[n.tee], field, "");
    }
    close(pascals(&app, n.near, "Route loss"), 3.06 + 4.8);
    assert_eq!(told(&app, n.tee, "Article number").as_deref(), Some("T-300"));

    // a change of the type is a step to take back, with what follows from it
    app.keep_model_history();
    let _ = app.update(Message::Connection(ConnectionMessage::Pick("services.tee.duct".into())));
    say(&mut app, Field::LossFactor, "");
    close(pascals(&app, n.near, "Route loss"), 5.42);
    let _ = app.update(Message::Undo);
    assert_eq!(app.library.connection_type("services.tee.duct").unwrap().loss_factor, Some(2.0));
    close(pascals(&app, n.near, "Route loss"), 3.06 + 4.8);
}

#[test]
fn the_way_that_loses_most_is_selected_and_the_runs_show_their_speed() {
    let (mut app, n) = net();
    let selected = |app: &App| app.selected_modelled().into_iter().collect::<BTreeSet<_>>();
    let near_way = BTreeSet::from([n.unit, n.main, n.tee, n.branch, n.near]);
    app.select_modelled(n.far);
    let _ = app.update(Message::SelectRoute);
    assert_eq!(selected(&app), BTreeSet::from([n.unit, n.main, n.far]));
    // through the main the way to the near grille loses most; so it is of all
    app.select_modelled(n.main);
    let _ = app.update(Message::SelectRoute);
    assert_eq!(selected(&app), near_way);
    app.sel.set(None);
    assert!(app.selected_modelled().is_empty());
    let _ = app.update(Message::SelectRoute);
    assert_eq!(selected(&app), near_way);

    app.sel.set(None);
    let look = |app: &App, id: ElementId| {
        let unit = app.explode_index.as_ref().unwrap().element_unit(app.shown_modelled(id).unwrap()).unwrap();
        app.unit_looks.get(unit).copied().unwrap_or([0.0; 4])
    };
    let of = |part: f32| {
        let [r, g, b] = crate::cloud_color::ramp(part);
        [((u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)) + 1) as f32, 0.0, 0.0, 0.0]
    };
    typed(&mut app, &[n.far], ElementField::Article, "G-1");
    let _ = app.update(Message::ColourRuns(Some(RunColour::Speed)));
    // the fastest in the last colour, the slowest in the first; the tee as its fastest run
    assert_eq!([n.main, n.tee, n.branch].map(|id| look(&app, id)), [of(1.0), of(1.0), of(0.0)]);
    assert_eq!(look(&app, n.unit), [0.0, 0.0, 0.0, 1.0], "all else is faint");
    let &[(kind, low, high)] = &app.modeller.run_colours.ranges[..] else { panic!("the ducts alone") };
    assert!(kind == bim_core::LinearKind::Duct && (low - 2.0).abs() < 1e-9 && (high - 4.0).abs() < 1e-9);
    assert!(app.run_colour_rows(app.theme.palette(), openaec_ui::Language::English).is_some());
    // they follow the flow
    typed(&mut app, &[n.near], ElementField::Flow, "1296");
    assert_eq!([n.main, n.branch].map(|id| look(&app, id)), [of(1.0), of(0.0)]);
    let _ = app.update(Message::Undo);
    // looking is no step to take back: what was typed before it is
    let _ = app.update(Message::Undo);
    assert_eq!(told(&app, n.far, "Article number"), None);
    let _ = app.update(Message::ColourRuns(None));
    assert_eq!([n.main, n.unit].map(|id| look(&app, id)), [[0.0; 4]; 2]);
    assert!(app.run_colour_rows(app.theme.palette(), openaec_ui::Language::English).is_none());
}

#[test]
fn the_pressure_lost_is_listed_per_route_and_per_run() {
    let (mut app, net) = net();
    for (runs, listed, column) in [(false, vec![net.far, net.near], "Route loss"), (true, vec![net.main, net.branch], "Friction")] {
        let before = app.schedules.len();
        let _ = app.update(Message::PressureSchedule(runs));
        assert_eq!(app.schedules.len(), before + 1);
        let table = app.schedules.last().expect("it is there");
        let at = table.columns.iter().position(|c| c.starts_with(column)).unwrap_or_else(|| panic!("{:?}", table.columns));
        // (a run may be cut in two at its branch: what is asked is that each is there with a figure)
        assert!(table.rows.len() >= listed.len(), "{} rows", table.rows.len());
        for id in listed {
            let said = told(&app, id, column).expect("a figure");
            assert!(table.rows.iter().any(|r| r.cells[at].as_deref() == Some(said.as_str())), "{column}: {said}");
        }
        let _ = app.update(Message::Undo);
        assert_eq!(app.schedules.len(), before, "one step");
    }
}

#[test]
fn the_pieces_a_run_is_cut_of_follow_its_fittings_and_its_type() {
    let (mut app, n) = net();
    let metres = |app: &App, id: ElementId, key: &str| told(app, id, key).unwrap_or_else(|| panic!("{key}")).strip_suffix(" m").expect("metres").parse::<f64>().unwrap();
    // the branch runs 2 m from the middle of the main duct: the tee takes its part of it
    let long = metres(&app, n.branch, "Cut length");
    assert!(long > 1.5 && long < 1.9, "{long}");
    // sold by 3 m, it is one piece sawn off
    assert_eq!(told(&app, n.branch, "Whole lengths").as_deref(), Some("0"));
    assert_eq!(metres(&app, n.branch, "Rest length"), long);
    // by its type's name, beside the key a view tells types apart by
    assert!(told(&app, n.branch, "Run type").is_some_and(|name| !name.contains("duct.")) && told(&app, n.branch, "Service type").is_some_and(|key| key.contains("duct.")));
    // sold in other lengths, it is cut otherwise
    let series = app.modeller.model.get(n.branch).unwrap().service_type.clone().unwrap();
    app.library.service_types.iter_mut().find(|t| t.id == series).unwrap().length = Some(0.5);
    app.show_modelled();
    assert_eq!(told(&app, n.branch, "Whole lengths").as_deref(), Some("3"));
    assert!((metres(&app, n.branch, "Rest length") - (long - 1.5)).abs() < 0.0011);
    app.library.service_types.iter_mut().find(|t| t.id == series).unwrap().length = None;
    app.show_modelled();
    assert_eq!((told(&app, n.branch, "Whole lengths"), metres(&app, n.branch, "Cut length")), (None, long));
    // all pieces are in the list, taken back as one step
    let before = app.schedules.len();
    let _ = app.update(Message::CuttingList);
    let table = app.schedules.last().expect("it is there");
    let said = told(&app, n.branch, "Cut length");
    assert!(table.rows.iter().any(|r| r.cells.contains(&said)), "{:?}", table.rows);
    assert_eq!(app.schedules.len(), before + 1);
    let _ = app.update(Message::Undo);
    assert_eq!(app.schedules.len(), before, "one step");
    // one without a type is cut as well: only what it is sold in is not known
    let mut plain = app.modeller.model.get(n.branch).unwrap().clone();
    plain.service_type = None;
    app.modeller.model.replace(plain).unwrap();
    app.show_modelled();
    assert_eq!((metres(&app, n.branch, "Cut length"), told(&app, n.branch, "Run type"), told(&app, n.branch, "Whole lengths")), (long, None, None));
    let _ = app.update(Message::CuttingList);
    assert!(app.schedules.last().unwrap().rows.iter().any(|r| r.cells.contains(&said)));
    // one drawn for the time being is not cut yet
    let mut later = app.modeller.model.get(n.branch).unwrap().clone();
    later.laid = bim_core::Laid::Provisional;
    app.modeller.model.replace(later).unwrap();
    app.show_modelled();
    assert_eq!(told(&app, n.branch, "Cut length"), None);
}

#[test]
fn what_is_not_right_in_the_services_is_listed_and_goes_when_it_is_mended() {
    let (mut app, n) = net();
    let before = app.schedules.len();
    // all is joined and fed: there is nothing to list
    assert_eq!(told(&app, n.far, "To check"), None);
    let _ = app.update(Message::CheckServices);
    assert_eq!(app.schedules.len(), before);
    // without its unit the duct is open there
    app.select_modelled(n.unit);
    let _ = app.update(Message::DeletePicked);
    assert_eq!(told(&app, n.main, "To check").as_deref(), Some("1 open end"));
    let _ = app.update(Message::CheckServices);
    let table = app.schedules.last().expect("it is there");
    assert_eq!((app.schedules.len(), table.rows.len(), table.rows[0].cells[1].as_deref()), (before + 1, 1, Some("1 open end")));
    // taken back twice: the schedule, and that the unit went
    let _ = app.update(Message::Undo);
    assert_eq!(app.schedules.len(), before);
    let _ = app.update(Message::Undo);
    assert_eq!(told(&app, n.main, "To check"), None);
}

#[test]
fn a_type_that_cannot_carry_what_is_asked_of_it_is_to_be_looked_at() {
    use bim_library::object::ObjectGroup;
    let (mut app, n) = net();
    let of = |app: &App, group: ObjectGroup| app.library.object_types.iter().position(|t| t.group == group).expect("the starter library has one");
    let (grille, unit) = (of(&app, ObjectGroup::AirTerminal), of(&app, ObjectGroup::VentilationUnit));
    for (id, at) in [(n.far, grille), (n.near, grille), (n.unit, unit)] {
        let ty = app.library.object_types[at].id.clone();
        let e = app.modeller.model.get(id).unwrap().clone();
        app.modeller.model.replace(Element { object_type: Some(ty), ..e }).unwrap();
    }
    app.show_modelled();
    assert!([n.far, n.near, n.unit].iter().all(|id| told(&app, *id, "To check").is_none()), "a type that says no limit has none");
    // both grilles ask 648 m³/h, the unit has to give the two together
    (app.library.object_types[grille].most_flow, app.library.object_types[unit].most_flow) = (Some(648.0), Some(1200.0));
    app.show_modelled();
    assert_eq!((told(&app, n.far, "To check"), told(&app, n.unit, "To check").as_deref()), (None, Some("too much flow: 1296 > 1200 m³/h")));
    app.library.object_types[grille].most_flow = Some(600.0);
    (app.library.object_types[unit].most_flow, app.library.object_types[unit].most_pressure) = (Some(1296.0), Some(0.5));
    app.show_modelled();
    assert_eq!(told(&app, n.near, "To check").as_deref(), Some("too much flow: 648 > 600 m³/h"));
    assert!(told(&app, n.unit, "To check").is_some_and(|said| said.starts_with("too little pressure: ") && said.ends_with(" > 0.5 Pa")));
}

#[test]
fn the_smallest_type_that_can_carry_what_is_asked_is_chosen() {
    use bim_library::object::ObjectGroup;
    let (mut app, n) = net();
    // three sizes of a grille and two units; one that says no limit is never chosen
    let mut sizes = |group: ObjectGroup, of: &[(&str, f64, Option<f64>)]| {
        let base = app.library.object_types.iter().find(|t| t.group == group).expect("the starter library has one").clone();
        for (id, flow, pressure) in of {
            app.library.add_object_type(bim_library::object::ObjectType { id: id.to_string(), most_flow: Some(*flow), most_pressure: *pressure, ..base.clone() }).unwrap();
        }
    };
    sizes(ObjectGroup::AirTerminal, &[("own.large", 2000.0, None), ("own.middle", 700.0, None), ("own.small", 300.0, None)]);
    sizes(ObjectGroup::VentilationUnit, &[("own.weak", 1300.0, Some(0.1)), ("own.strong", 1500.0, Some(5000.0))]);
    app.show_modelled();
    app.keep_model_history();
    let kind = |app: &App, id| app.modeller.model.get(id).unwrap().object_type.clone();
    let before = kind(&app, n.far);
    app.sel.clear();
    app.select_modelled_group(&[n.far, n.near, n.unit]);
    let _ = app.update(Message::TypeByFlow);
    assert_eq!([n.far, n.near, n.unit].map(|id| kind(&app, id)), [Some("own.middle".to_string()), Some("own.middle".to_string()), Some("own.strong".to_string())], "the weak unit does not give the pressure");
    assert_eq!(app.selected_modelled().len(), 3, "they stay selected");
    let _ = app.update(Message::Undo);
    assert_eq!(kind(&app, n.far), before, "one step to take back");
    // none can carry it: it stays as it is, and that is said
    app.library.object_types.retain(|t| !["own.large", "own.middle"].contains(&t.id.as_str()));
    app.sel.clear();
    app.select_modelled_group(&[n.far]);
    let _ = app.update(Message::TypeByFlow);
    assert_eq!(kind(&app, n.far), before);
    assert!(matches!(&app.status, crate::app::Status::Loaded(said) if said.ends_with(": 1")));
}

#[test]
fn the_report_of_the_pressure_loss_names_every_place_on_the_critical_route() {
    use crate::export::report::Block;
    use openaec_ui::Language;
    let (mut app, n) = net();
    let blocks = |app: &App| app.modeller.routes.iter().flat_map(|all| app.network_blocks(all, Language::English)).collect::<Vec<_>>();
    let tables = |blocks: &[Block]| blocks.iter().filter_map(|b| if let Block::Table { rows, .. } = b { Some(rows.clone()) } else { None }).collect::<Vec<_>>();
    // the grilles do not say what they lose yet: that is named, and no figure is made up
    let [_, steps, routes] = &tables(&blocks(&app))[..] else { panic!("the basis, the critical route and all routes") };
    let [.., grille, together] = &steps[..] else { panic!("{steps:?}") };
    assert!(grille.cells[5] == "not known" && grille.mark.is_some());
    assert!(blocks(&app).iter().any(|b| matches!(b, Block::Text(said) if said.starts_with("Without figures"))));
    // the unit, the main duct, the branch in the tee, the branch itself, the grille
    assert_eq!((steps.len(), routes.len()), (6, 2));
    let most = app.modeller.routes[0].critical().unwrap();
    assert_eq!((most.terminal, together.cells[5].clone()), (n.near, format!("{:.1}", most.total())));
    // with their figures nothing is left open
    typed(&mut app, &[n.near, n.far], ElementField::PressureLoss, "20");
    let now = blocks(&app);
    assert!(!now.iter().any(|b| matches!(b, Block::Text(_))));
    assert!(tables(&now)[1..].iter().flatten().all(|row| row.mark.is_none()));
    // a program outside gets the same figures, and the PDF where it asks for it
    let figures = app.command("pressure_report", &json!({})).unwrap();
    let said = &figures["networks"][0];
    assert_eq!((said["critical"].as_u64(), said["terminals"].as_u64(), said["without_figures"].as_u64()), (Some(app.modeller.routes[0].critical().unwrap().terminal.0), Some(2), Some(0)));
    assert!(figures.get("saved").is_none());
    let file = std::env::temp_dir().join(format!("suite-pressure-{}.pdf", std::process::id()));
    let _ = std::fs::remove_file(&file);
    app.command("pressure_report", &json!({ "path": file })).unwrap();
    assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF"));
    assert!(app.command("pressure_report", &json!({ "path": file })).unwrap_err().contains("overwrite"));
    app.command("pressure_report", &json!({ "path": file, "overwrite": true })).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(app.command("pressure_report", &json!({ "path": file.with_extension("txt") })).unwrap_err().contains(".pdf"));
    // and it is a PDF; without anything that flows there is none
    assert!(app.pressure_report(Language::English).is_some_and(|pdf| pdf.starts_with(b"%PDF")));
    typed(&mut app, &[n.near, n.far], ElementField::Flow, "");
    assert!(app.pressure_report(Language::English).is_none());
    assert!(app.command("pressure_report", &json!({})).is_err());
}
