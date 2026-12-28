#![allow(dead_code)]
use suite_modeller::*;
use super::modeller_lib::*;
use crate::app::{App, Message};
use bim_core::{ConnectionDef, ConnectionKind, LinearDef, Shape};
use suite_modeller::ModelTool;


use suite_modeller::placement::PlaceMessage;

use bim_core::{PointRole, Service};

use glam::DVec3;

#[test]
fn a_basin_of_the_library_takes_a_cold_a_hot_and_a_waste_pipe() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Appliance(PointRole::Sanitary));
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.basin".into()))));
    click(&mut app, 2.0, 3.0);
    let basin = app.modeller.model.iter().next().unwrap().id;
    assert_eq!(app.modeller.model.connectors(basin).len(), 3);
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    for (service, at, end) in [(Service::ColdWater, DVec3::new(2.08, 3.225, 0.84), [5.0, 7.0]), (Service::HotWater, DVec3::new(1.92, 3.225, 0.84), [-1.0, 7.0]), (Service::Waste, DVec3::new(2.0, 3.225, 0.75), [2.0, 9.0])] {
        app.modeller.points.clear();
        app.place_message(PlaceMessage::Service(Some(service)));
        let open = app.open_connectors(ModelTool::Linear(bim_core::LinearKind::Pipe));
        assert!(open.len() == 1 && open[0].at.distance(at) < 1e-9, "{service:?}: {open:?}");
        click(&mut app, at.x, at.y);
        click(&mut app, end[0], end[1]);
        let taken = app.modeller.model.connectors(basin).into_iter().find(|(c, _)| c.service == Some(service)).unwrap().1;
        assert!(taken.is_some(), "{service:?}: {:?}", app.modeller.refusal);
    }
    assert!(app.modeller.model.connectors(basin).iter().all(|(_, run)| run.is_some()));
}

#[test]
fn a_pipe_lands_on_the_connector_of_its_service_and_gets_a_riser_to_it() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    click(&mut app, 2.0, 3.0);
    let radiator = app.modeller.model.iter().next().unwrap().id;
    // the supply pipe sees the supply connector only, and a click near it lands on it
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(Service::HeatingSupply)));
    let open = app.open_connectors(ModelTool::Linear(bim_core::LinearKind::Pipe));
    assert_eq!(open.len(), 1);
    assert!((open[0].at - DVec3::new(1.5, 3.0, 0.21)).length() < 1e-9, "{:?}", open[0].at);
    click(&mut app, 1.53, 3.04);
    click(&mut app, 1.5, 8.0);
    let lines = |app: &App| -> Vec<(DVec3, DVec3)> {
        app.modeller.model.iter().filter_map(|e| if let Shape::Linear(l) = e.shape_in_project(&app.modeller.model.grid) { Some((l.start, l.end)) } else { None }).collect()
    };
    let h = suite_modeller::SERVICE_HEIGHT;
    assert_eq!(lines(&app), [(DVec3::new(1.5, 3.0, h), DVec3::new(1.5, 8.0, h)), (DVec3::new(1.5, 3.0, h), DVec3::new(1.5, 3.0, 0.21))]);
    assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcPipeFitting").count(), 1, "a bend at the top of the riser");
    // the return pipe ends over its connector: a riser down, and the chain stops
    app.modeller.points.clear();
    app.place_message(PlaceMessage::Service(Some(Service::HeatingReturn)));
    assert!(app.open_connectors(ModelTool::Linear(bim_core::LinearKind::Pipe)).iter().all(|c| c.service == Some(Service::HeatingReturn)));
    click(&mut app, 6.0, 3.0);
    click(&mut app, 2.5, 3.0);
    assert!(app.modeller.points.is_empty());
    assert_eq!(lines(&app).len(), 4);
    assert!(app.modeller.model.connectors(radiator).iter().all(|(_, run)| run.is_some()));
    assert!(app.open_connectors(ModelTool::Linear(bim_core::LinearKind::Pipe)).is_empty());
    // the radiator's network is all of it, selected as one
    app.set_model_tool(None);
    app.select_modelled(radiator);
    app.select_network();
    assert_eq!(app.selected_modelled().len(), 7, "a radiator, four pipes and two bends");
    assert_eq!(PointRole::Radiator.class(), "IfcSpaceHeater");
    // in IFC: each part with its ports, connected, in a system for the supply and one for the
    // return that both hold the radiator
    let ifc = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "heating.ifc").unwrap();
    let ifc = String::from_utf8(ifc).unwrap();
    let count = |what: &str| ifc.lines().filter(|line| line.contains(what)).count();
    assert_eq!([count("=IFCDISTRIBUTIONPORT("), count("=IFCRELNESTS("), count("=IFCRELCONNECTSPORTS(")], [14, 7, 6]);
    assert!(ifc.contains(",.NOTDEFINED.,.PIPE.,.HEATING.)"), "{ifc}");
    let of = |line: &str| line.split('=').next().unwrap().to_string();
    let heater = ifc.lines().find(|line| line.contains("=IFCSPACEHEATER(")).map(of).unwrap();
    for name in ["Heating supply", "Heating return"] {
        let system = ifc.lines().find(|line| line.contains("=IFCDISTRIBUTIONSYSTEM(") && line.contains(&format!("'{name}'"))).map(of).unwrap_or_else(|| panic!("{name} in {ifc}"));
        let group = ifc.lines().find(|line| line.contains("=IFCRELASSIGNSTOGROUP(") && line.ends_with(&format!(",$,{system});"))).unwrap();
        let members = group.split('(').nth(2).unwrap().split(')').next().unwrap();
        assert_eq!(members.split(',').count(), 4, "two pipes, a bend and the radiator: {group}");
        assert!(members.split(',').any(|m| m == heater), "{group}");
    }
}

#[test]
fn runs_are_drawn_by_their_side_and_at_the_height_of_their_top_or_bottom() {
    use suite_modeller::placement::{LevelOn, LocationLine, PlaceField};
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    app.place_message(PlaceMessage::Location(LocationLine::Exterior));
    app.place_message(PlaceMessage::LevelOn(LevelOn::Bottom));
    app.place_message(PlaceMessage::Field(PlaceField::Height, "2.5".into()));
    for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 8.0)] {
        click(&mut app, x, y);
    }
    let runs = |app: &App| -> Vec<(DVec3, DVec3)> {
        let model = &app.modeller.model;
        model.iter().filter_map(|e| match e.shape_in_project(&model.grid) { Shape::Linear(l) => Some((l.start, l.end)), _ => None }).collect()
    };
    let near = |a: DVec3, x: f64, y: f64, z: f64| assert!(a.distance(DVec3::new(x, y, z)) < 1e-6, "{a} for {x} {y} {z}");
    // 400 × 200, its right side on the line and its underside at 2.5
    let made = runs(&app);
    assert_eq!(made.len(), 2, "no riser between them");
    near(made[0].0, 0.0, 0.2, 2.6);
    near(made[0].1, 9.8, 0.2, 2.6);
    near(made[1].0, 9.8, 0.2, 2.6);
    near(made[1].1, 9.8, 8.0, 2.6);
    let fittings = |app: &App| app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => c.kind.meeting().map(bim_library::meeting::Meeting::english), _ => None }).collect::<Vec<_>>();
    assert_eq!(fittings(&app), ["Bend"]);
    // straight on in a smaller size: on the axis of the one before, with a transition
    app.place_message(PlaceMessage::Field(PlaceField::Width, "0.2".into()));
    app.place_message(PlaceMessage::Field(PlaceField::Depth, "0.1".into()));
    click(&mut app, 10.0, 16.0);
    let made = runs(&app);
    near(made[2].0, 9.8, 8.0, 2.6);
    near(made[2].1, 9.8, 16.0, 2.6);
    assert_eq!(fittings(&app), ["Bend", "Transition"]);
    // a new run that starts on another keeps to that point; one that starts free has its
    // own underside at the height
    app.modeller.points.clear();
    click(&mut app, 20.0, 0.0);
    click(&mut app, 20.0, 5.0);
    near(runs(&app)[3].0, 19.9, 0.0, 2.55);
    app.modeller.points.clear();
    click(&mut app, 9.8, 16.0);
    click(&mut app, 14.0, 16.0);
    near(runs(&app)[4].0, 9.8, 16.0, 2.6);
}

#[test]
fn a_bend_has_the_radius_of_the_type_of_its_runs() {
    let mut app = modelling();
    // a type with a bend of its own radius
    let mut series = app.library.service_types_of(bim_library::service::Carrier::Pipe).next().unwrap().clone();
    series.id = "service.pipe.long".into();
    series.fittings.radius = 2.5;
    app.library.add_service_type(series).unwrap();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    let radii = |app: &App| -> Vec<f64> {
        app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(b), .. }) => Some(b.radius), _ => None }).collect()
    };
    for (x, y) in [(0.0, 0.0), (3.0, 0.0), (3.0, 3.0)] {
        click(&mut app, x, y);
    }
    assert_eq!(radii(&app), [1.0], "a pipe of no type has the kernel's own bend");
    app.modeller.points.clear();
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("service.pipe.long".into()))));
    for (x, y) in [(0.0, 10.0), (3.0, 10.0), (3.0, 13.0)] {
        click(&mut app, x, y);
    }
    assert_eq!(radii(&app), [1.0, 2.5]);
}

#[test]
fn runs_that_go_on_from_each_other_get_a_coupling_when_their_type_joins_with_a_coupler() {
    let mut app = modelling();
    let plain = app.library.service_types_of(bim_library::service::Carrier::Pipe).next().unwrap().clone();
    assert!(plain.fittings.joint != bim_library::service::Joint::Coupler);
    let mut coupled = plain.clone();
    coupled.id = "service.pipe.coupled".into();
    coupled.fittings.joint = bim_library::service::Joint::Coupler;
    app.library.add_service_type(coupled.clone()).unwrap();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    let joints = |app: &App| -> Vec<(String, bool)> {
        app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some((e.name.clone(), matches!(c.kind, ConnectionKind::Coupling(_)))), _ => None }).collect()
    };
    let runs = |app: &App| app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Linear(_))).map(|e| e.id).collect::<Vec<_>>();
    // one that joins another way goes on as it did, without a fitting
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some(plain.id.clone()))));
    for x in [0.0, 3.0, 6.0] {
        click(&mut app, x, 0.0);
    }
    assert_eq!((runs(&app).len(), joints(&app).len()), (2, 0));
    app.modeller.points.clear();
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some(coupled.id.clone()))));
    for x in [0.0, 3.0] {
        click(&mut app, x, 10.0);
    }
    app.keep_model_history();
    click(&mut app, 6.0, 10.0);
    app.keep_model_history();
    let there = [("Coupling 1".to_string(), true)];
    assert_eq!((runs(&app).len(), joints(&app)), (4, there.to_vec()));
    // in IFC a pipe fitting that is a connector
    let mut out = Vec::new();
    let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
    crate::export::ifc::write(&shown, &app.document, "coupling.ifc", &mut out).unwrap();
    let ifc = String::from_utf8(out).unwrap();
    let fittings: Vec<&str> = ifc.lines().filter(|line| line.contains("=IFCPIPEFITTING(")).collect();
    assert!(fittings.len() == 1 && fittings[0].contains(".CONNECTOR."), "{fittings:?}");
    // of the type of the library that makes it
    let joint = app.modeller.model.iter().find(|e| matches!(e.shape, Shape::Connection(_))).unwrap();
    assert_eq!(crate::app::joined::type_of_fitting(&app.library, &app.modeller.model, joint).map(|t| t.id.as_str()), Some("services.coupling.pipe"));
    // the run and its coupling are one step
    let _ = app.update(Message::Undo);
    assert_eq!((runs(&app).len(), joints(&app).len()), (3, 0));
    let _ = app.update(Message::Redo);
    assert_eq!(joints(&app), there);
    // of another type since, the run has none; and that is one step too
    use suite_modeller::type_select::TypeSelectMessage;
    app.set_model_tool(None);
    app.select_modelled(*runs(&app).last().unwrap());
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(plain.id.clone()))));
    assert!(joints(&app).is_empty());
    app.keep_model_history();
    let _ = app.update(Message::Undo);
    assert_eq!(joints(&app), there);
}

#[test]
fn a_smaller_duct_goes_on_with_its_top_in_line_when_its_type_reduces_eccentrically() {
    let mut app = modelling();
    let series = app.library.service_types_of(bim_library::service::Carrier::Duct).find(|t| t.fittings.transition == bim_library::service::TransitionStyle::Eccentric).unwrap().clone();
    let size = |height: f64| series.sizes.iter().find(|s| (s.height - height).abs() < 1e-6).unwrap().nominal.clone();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some(series.id.clone()))));
    let _ = app.update(Message::Place(PlaceMessage::Size(size(0.3))));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let _ = app.update(Message::Place(PlaceMessage::Size(size(0.2))));
    click(&mut app, 8.0, 0.0);
    // and round a corner in the same size
    click(&mut app, 8.0, 4.0);
    let runs: Vec<(f64, f64)> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&app.modeller.model.grid) {
        Shape::Linear(l) => Some((l.start.z, l.end.z)),
        _ => None,
    }).collect();
    assert_eq!(runs.len(), 3, "no riser of 50 mm between them");
    for (start, end) in &runs[1..] {
        assert!((start - runs[0].0 - 0.05).abs() < 1e-6 && (end - start).abs() < 1e-9, "{runs:?}");
    }
    let kinds: Vec<&ConnectionKind> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some(&c.kind), _ => None }).collect();
    assert!(matches!(kinds[..], [ConnectionKind::Transition(bim_core::join::Transition { offset: Some(bim_core::join::Offset::Straight), .. }), ConnectionKind::Bend(_)]), "{kinds:?}");
}

#[test]
fn runs_get_a_sleeve_or_an_opening_where_they_go_through_a_wall_in_one_step() {
    use suite_modeller::placement::PlaceField;
    use crate::app::kinds::modeller::element_props::ElementField;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 2.0, -4.0);
    click(&mut app, 2.0, 4.0);
    app.modeller.points.clear();
    app.set_model_tool(None);
    let wall = app.modeller.model.iter().next().unwrap().id;
    let mut runs = Vec::new();
    for (kind, y) in [(bim_core::LinearKind::Pipe, -2.0), (bim_core::LinearKind::Duct, 2.0)] {
        let _ = app.update(Message::LinearTool(kind, false));
        app.place_message(PlaceMessage::Field(PlaceField::Height, "1".into()));
        click(&mut app, 0.0, y);
        click(&mut app, 5.0, y);
        app.modeller.points.clear();
        app.set_model_tool(None);
        runs.push(app.modeller.model.iter().find(|e| e.linear_kind() == Some(kind)).unwrap().id);
    }
    let volume = |app: &App| -> f64 { app.modeller.model.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum() };
    let (whole, count) = (volume(&app), app.modeller.model.iter().count());
    app.select_modelled_all(&runs);
    let _ = app.update(Message::SleeveRuns);
    assert_eq!(app.modeller.refusal, None);
    let made = |app: &App| (app.modeller.model.cast_ins_of(wall).len(), app.modeller.model.iter().filter(|e| e.void_form().is_some()).count());
    assert_eq!((made(&app), app.modeller.model.iter().count()), ((1, 1), count + 2), "the pipe a sleeve, the duct an opening");
    assert_eq!(app.selected_modelled(), runs, "the runs stay selected");
    // the hole of the opening is that of the duct with a centimetre all round
    let opening = app.modeller.model.iter().find(|e| e.void_form().is_some()).unwrap();
    let Shape::Point(hole) = opening.shape_in_project(&app.modeller.model.grid) else { panic!("an opening") };
    let Shape::Linear(duct) = app.modeller.model.get(runs[1]).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!("a duct") };
    assert!((hole.at.z + hole.size.z / 2.0 - duct.start.z).abs() < 1e-3 && (hole.at.y - 2.0).abs() < 1e-3, "{hole:?} {duct:?}");
    assert!(volume(&app) < whole - 1e-3);
    // once is enough
    let _ = app.update(Message::SleeveRuns);
    assert_eq!((made(&app), app.modeller.refusal), ((1, 1), Some(bim_core::Refusal::HasRoom)));
    // a duct made larger gets an opening that fits in place of the one too tight for it
    let hole = |app: &App| match app.modeller.model.iter().find(|e| e.void_form().is_some()).unwrap().shape {
        Shape::Point(ref p) => p.size.x,
        _ => panic!("an opening"),
    };
    let was = hole(&app);
    app.select_modelled(runs[1]);
    let _ = app.update(Message::ElementField(ElementField::Width, "0.8".into()));
    let _ = app.update(Message::ElementFieldDone);
    let _ = app.update(Message::SleeveRuns);
    assert_eq!((made(&app), app.modeller.refusal), ((1, 1), None));
    assert!((hole(&app) - 0.82).abs() < 1e-3 && was < 0.8, "{was} {}", hole(&app));
    for _ in 0..2 {
        let _ = app.update(Message::Undo);
    }
    assert!((hole(&app) - was).abs() < 1e-9);
    let _ = app.update(Message::Undo);
    assert_eq!((made(&app), app.modeller.model.iter().count()), ((0, 0), count), "both are one step");
    assert!((volume(&app) - whole).abs() < 1e-9);
}

#[test]
fn the_open_ends_of_a_run_are_capped_in_one_step() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    app.modeller.points.clear();
    app.set_model_tool(None);
    let run = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(run);
    let caps = |app: &App| -> Vec<(String, Option<Service>)> {
        app.modeller.model.iter().filter(|e| matches!(&e.shape, Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(_), .. }))).map(|e| (e.name.clone(), e.service)).collect()
    };
    assert!(app.selected_open_runs());
    let _ = app.update(Message::CapOpenEnds);
    assert_eq!(caps(&app), [("Cap 1".to_string(), Some(Service::ColdWater)), ("Cap 2".to_string(), Some(Service::ColdWater))]);
    assert!(app.modeller.model.open_service_ends(run).is_empty() && !app.selected_open_runs());
    assert_eq!(app.selected_modelled(), [run], "the run stays selected");
    // a cap says what it is and takes a type of the library, on the end it is on
    let cap = app.modeller.model.iter().find(|e| e.name == "Cap 1").unwrap().id;
    app.select_modelled(cap);
    let pane = app.element_properties(crate::theme::ThemeKind::Light.palette(), openaec_ui::Language::Dutch).expect("the definition");
    assert!(iced_test::simulator(pane).find("Lengte (mm)").is_ok());
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::FittingLength, "0,05".into()));
    let kind = |app: &App| match &app.modeller.model.get(cap).unwrap().shape { Shape::Connection(c) => c.kind, _ => panic!("a connection") };
    let ConnectionKind::Cap(typed) = kind(&app) else { panic!("a cap") };
    assert_eq!(typed.length, 0.05);
    let _ = app.update(Message::JoinType("services.cap.pipe".into()));
    assert_eq!(kind(&app), ConnectionKind::Cap(bim_core::join::Cap { length: 0.02, ..typed }));
    for _ in 0..3 {
        let _ = app.update(Message::Undo);
    }
    assert!(caps(&app).is_empty(), "both caps are one step");
}

#[test]
fn a_riser_through_several_levels_gets_a_branch_on_each_and_what_is_of_no_system_is_listed_apart() {
    use suite_modeller::placement::PlaceField;
    use bim_core::Service;
    use openaec_ui::Language::English;
    use suite_modeller::explorer::ExplorerMessage;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
    // nine metres up from one point, with both clicks on it
    app.place_message(PlaceMessage::Field(PlaceField::Height, "0".into()));
    app.place_message(PlaceMessage::Field(PlaceField::Offset, "9".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 0.0);
    app.place_message(PlaceMessage::Field(PlaceField::Offset, "0".into()));
    // a branch on two storeys, and a run on from its top
    for height in ["3", "6", "9"] {
        app.modeller.points.clear();
        app.place_message(PlaceMessage::Field(PlaceField::Height, height.into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
    }
    let grid = app.modeller.model.grid;
    let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
    let upright: Vec<&LinearDef> = runs.iter().filter(|l| (l.end - l.start).truncate().length() < 1e-6).collect();
    assert_eq!((runs.len(), upright.len()), (4, 1), "the riser stays one, and no branch needs another: {runs:?}");
    assert!((upright[0].end.z - upright[0].start.z - 9.0).abs() < 1e-9);
    let kinds: Vec<_> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some(c.kind), _ => None }).collect();
    assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::Tee(_))).count(), 2, "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::Bend(_))).count(), 1, "{kinds:?}");
    assert_eq!(app.modeller.systems.len(), 1, "all of it is one system");
    assert_eq!(app.modeller.refusal, None);
    // one pipe elsewhere, of nothing: the tree has it apart from the systems, and picks it
    app.modeller.points.clear();
    app.place_message(PlaceMessage::Service(None));
    click(&mut app, 0.0, 20.0);
    click(&mut app, 4.0, 20.0);
    app.set_model_tool(None);
    let _ = app.update(Message::Explorer(ExplorerMessage::Toggle("systems".into())));
    let rows = app.explorer_rows(English);
    let row = rows.iter().find(|r| r.label == "Of no system").expect("a row of its own");
    assert_eq!(row.beside, "1");
    let _ = app.update(Message::Explorer(row.on_click.clone()));
    let picked = app.selected_modelled();
    assert!(picked.len() == 1 && app.modeller.model.get(picked[0]).unwrap().service.is_none());
}

#[test]
fn a_run_takes_the_service_it_starts_on_and_a_network_changes_service_as_one() {
    use bim_core::Service;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    app.modeller.points.clear();
    // with no service in the strip the next one, from the end of the first, is of the first's
    app.place_message(PlaceMessage::Service(None));
    click(&mut app, 6.0, 0.0);
    click(&mut app, 6.0, 5.0);
    app.modeller.points.clear();
    // one that starts on nothing is of none, and one of another service is not of this network
    click(&mut app, 0.0, 20.0);
    click(&mut app, 6.0, 20.0);
    app.modeller.points.clear();
    app.set_model_tool(None);
    let services = |app: &App| app.modeller.model.iter().map(|e| (e.class(), e.service)).collect::<Vec<_>>();
    let (pipe, bend) = ("IfcPipeSegment", "IfcPipeFitting");
    let cold = Some(Service::ColdWater);
    assert_eq!(services(&app), [(pipe, cold), (pipe, cold), (bend, cold), (pipe, None)]);
    app.keep_model_history();
    // the service picked for one of them: the network follows, its bend too, the loose one not
    let first = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(first);
    let _ = app.update(Message::NetworkService(Some(Service::HotWater)));
    let hot = Some(Service::HotWater);
    assert_eq!(services(&app), [(pipe, hot), (pipe, hot), (bend, hot), (pipe, None)]);
    assert_eq!(app.modeller.refusal, None);
    let _ = app.update(Message::Undo);
    assert_eq!(services(&app), [(pipe, cold), (pipe, cold), (bend, cold), (pipe, None)], "one step back");
    // the tree lists them by what they are
    assert_eq!(app.component_counts(), [(pipe, 3), (bend, 1)]);
}

#[test]
fn the_name_and_the_colour_typed_for_a_system_wait_until_the_field_is_done() {
    use bim_core::Service;
    use suite_modeller::element_props::ElementField as F;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
    for (x, y) in [(0.0, 0.0), (6.0, 0.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    let run = app.modeller.model.iter().find(|e| matches!(e.shape, Shape::Linear(_))).unwrap().id;
    app.keep_model_history();
    app.select_modelled(run);
    let said = |app: &App| app.modeller.model.named_system_of(run).map(|s| (s.name.clone(), s.colour));
    let by_letter = |app: &mut App, field: F, typed: &str| {
        for end in 1..=typed.len() {
            let _ = app.update(Message::ElementTyping(field, typed[..end].into()));
        }
    };
    by_letter(&mut app, F::SystemName, "Cold west");
    assert_eq!(said(&app), None, "no system called C");
    by_letter(&mut app, F::SystemColour, "#ff0080");
    assert_eq!(said(&app), Some(("Cold west".to_string(), None)));
    // Tab goes on to the next field
    let _ = app.update(Message::ElementFieldTab(false));
    assert_eq!(said(&app), Some(("Cold west".to_string(), Some([255, 0, 128]))));
    let _ = app.update(Message::Undo);
    assert_eq!(said(&app), Some(("Cold west".to_string(), None)), "the colour is one step");
    let _ = app.update(Message::Undo);
    assert_eq!(said(&app), None, "the name is one step");
}

#[test]
fn a_system_has_a_name_and_a_colour_and_a_run_gets_another_beside_it() {
    use bim_core::Service;
    use suite_modeller::element_props::ElementField as F;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 5.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    let runs = |app: &App| app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Linear(_))).map(|e| e.id).collect::<Vec<_>>();
    let first = runs(&app)[0];
    assert_eq!(app.modeller.systems.len(), 1);
    app.keep_model_history();
    app.select_modelled(first);
    // typed in the pane: the tree, the colour in 3D and the IFC follow
    for typed in 1..="Cold west".len() {
        let _ = app.update(Message::ElementField(F::SystemName, "Cold west"[..typed].into()));
    }
    let _ = app.update(Message::ElementFieldDone);
    let _ = app.update(Message::ElementField(F::SystemColour, "#ff0080".into()));
    let _ = app.update(Message::ElementFieldDone);
    assert_eq!(app.system_label(0, openaec_ui::Language::Dutch), "Cold west");
    let colours = |app: &App| app.model.as_ref().unwrap().layers.iter().filter(|l| l.name.contains("IfcPipe")).map(|l| l.colors.as_ref().and_then(|c| c.first()).map_or_else(|| l.color.map(|c| (c * 255.0).round() as u8), |c| [c[0], c[1], c[2]])).collect::<Vec<_>>();
    assert!(colours(&app).iter().all(|c| *c == [255, 0, 128]) && !colours(&app).is_empty(), "{:?}", colours(&app));
    let ifc = String::from_utf8(crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "water.ifc").unwrap()).unwrap();
    assert!(ifc.lines().any(|line| line.contains("=IFCDISTRIBUTIONSYSTEM(") && line.contains("'Cold west'")));
    let _ = app.update(Message::Undo);
    assert!(colours(&app).iter().all(|c| *c != [255, 0, 128]), "the colour is one step");
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.named_systems().is_empty(), "the name typed is one step");
    let _ = app.update(Message::Redo);
    // one beside it, 200 mm to its left, with a bend of its own and of the same service
    app.select_modelled(first);
    let _ = app.update(Message::ElementField(F::Beside, "200".into()));
    let _ = app.update(Message::RunBeside);
    assert_eq!(app.modeller.refusal, None);
    assert_eq!(app.component_counts(), [("IfcPipeSegment", 4), ("IfcPipeFitting", 2)]);
    let made = app.selected_modelled()[0];
    let grid = app.modeller.model.grid;
    let Shape::Linear(l) = app.modeller.model.get(made).unwrap().shape_in_project(&grid) else { panic!("a run") };
    assert!((l.start.y - 0.2).abs() < 1e-6 && (l.end.x - 5.8).abs() < 1e-6, "{l:?}");
    assert_eq!(app.modeller.model.get(made).unwrap().service, Some(Service::ColdWater));
    // the bend of the first is made of straight pieces, in one step
    let bend = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if c.primary == first || c.secondary == first)).unwrap().id;
    let make = |app: &App| match &app.modeller.model.get(bend).unwrap().shape { Shape::Connection(c) => match c.kind { ConnectionKind::Bend(b) => b, _ => panic!("a bend") }, _ => panic!("a join") };
    app.select_modelled(bend);
    let round = make(&app);
    let _ = app.update(Message::JoinKind(ConnectionKind::Bend(bim_core::join::Bend { make: bim_core::join::BendMake::Segments, ..round })));
    assert_eq!((make(&app).make, app.modeller.refusal), (bim_core::join::BendMake::Segments, None));
    let _ = app.update(Message::Undo);
    assert_eq!(make(&app), round);
    // it is a system of its own: the name stays with the first
    assert_eq!(app.modeller.systems.len(), 2);
    assert!(app.modeller.model.named_system_of(first).is_some() && app.modeller.model.named_system_of(made).is_none());
    let _ = app.update(Message::Undo);
    assert_eq!(runs(&app).len(), 2, "all of it is one step");
    // three at once, each as far from the one before it
    app.select_modelled(first);
    let _ = app.update(Message::ElementField(F::BesideCount, "3".into()));
    let _ = app.update(Message::RunBeside);
    assert_eq!(app.component_counts(), [("IfcPipeSegment", 8), ("IfcPipeFitting", 4)]);
    let far = |app: &App| match app.modeller.model.get(app.selected_modelled()[0]).unwrap().shape_in_project(&grid) { Shape::Linear(l) => l.start.y, _ => panic!("a run") };
    assert!((far(&app) - 0.6).abs() < 1e-6, "the farthest is selected: {}", far(&app));
    let _ = app.update(Message::Undo);
    assert_eq!(runs(&app).len(), 2, "they are one step as well");
}

#[test]
fn a_connection_is_given_to_every_meeting_alike_in_one_step() {
    use bim_core::join::FinPlate;
    let mut app = modelling();
    let member = |a: DVec3, b: DVec3, size: f64| Shape::Linear(bim_core::LinearDef { start: a, end: b, profile: bim_core::ProfileDef::Rectangle { width: size, height: size }, roll: 0.0, role: bim_core::LinearRole::Member });
    // a girder with three equal beams on its side, a heavier one, and one at a slant
    let girder = app.add_element("Beam", None, member(DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0), 0.4)).unwrap();
    let mut on = |x: f64, to: f64, size: f64| {
        let beam = app.add_element("Beam", None, member(DVec3::new(x, 0.0, 0.0), DVec3::new(to, 4.0, 0.0), size)).unwrap();
        let joined = app.modeller.model.connections_of(beam).next().map(|e| e.id);
        joined.unwrap_or_else(|| app.add_element("Connection", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, girder, beam))).unwrap())
    };
    let joints = [on(2.0, 2.0, 0.3), on(6.0, 6.0, 0.3), on(10.0, 10.0, 0.3), on(14.0, 14.0, 0.35), on(16.0, 18.0, 0.3)];
    let _ = app.update(Message::Escape);
    app.select_modelled(joints[0]);
    let plate = ConnectionKind::FinPlate(FinPlate::default());
    let _ = app.update(Message::JoinKind(plate));
    assert_eq!(app.modeller.refusal, None);
    let kinds = |app: &App| joints.map(|id| match &app.modeller.model.get(id).unwrap().shape { Shape::Connection(c) => c.kind == plate, _ => false });
    assert_eq!(kinds(&app), [true, false, false, false, false]);
    let _ = app.update(Message::JoinAlike);
    assert_eq!(kinds(&app), [true, true, true, false, false], "only those of the same members at the same angle");
    assert_eq!(app.selected_modelled(), [joints[0]]);
    let _ = app.update(Message::Undo);
    assert_eq!(kinds(&app), [true, false, false, false, false]);
}

#[test]
fn two_runs_beside_each_other_are_joined_by_one_fitting() {
    use bim_core::join::{Offset, Transition};
    let mut app = modelling();
    let pipe = |a: DVec3, b: DVec3| Shape::Linear(bim_core::LinearDef { start: a, end: b, profile: bim_core::ProfileDef::Circle { diameter: 0.1 }, roll: 0.0, role: bim_core::LinearRole::Pipe });
    let a = app.add_element("Pipe", None, pipe(DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0))).unwrap();
    let b = app.add_element("Pipe", None, pipe(DVec3::new(3.4, 0.5, 0.0), DVec3::new(6.0, 0.5, 0.0))).unwrap();
    let _ = app.update(Message::Escape);
    app.select_modelled_group(&[a, b]);
    let _ = app.update(Message::OffsetRuns);
    assert_eq!(app.modeller.refusal, None);
    let made = |app: &App| app.modeller.model.iter().find_map(|e| match &e.shape { Shape::Connection(c) => match c.kind { ConnectionKind::Transition(t) => Some((e.id, t)), _ => None }, _ => None });
    let (joint, round) = made(&app).expect("one fitting");
    assert_eq!((round.offset, app.selected_modelled()), (Some(Offset::Round), vec![joint]));
    // straight instead, in the pane, in one step
    let _ = app.update(Message::JoinKind(ConnectionKind::Transition(Transition { offset: Some(Offset::Straight), ..round })));
    assert_eq!(made(&app).unwrap().1.offset, Some(Offset::Straight));
    let _ = app.update(Message::Undo);
    assert_eq!(made(&app).unwrap().1.offset, Some(Offset::Round));
    let _ = app.update(Message::Undo);
    assert!(made(&app).is_none(), "the fitting is one step");
    // two that cross have no such fitting
    let c = app.add_element("Pipe", None, pipe(DVec3::new(0.0, 5.0, 0.0), DVec3::new(0.0, 9.0, 0.0))).unwrap();
    app.select_modelled_group(&[a, c]);
    let _ = app.update(Message::OffsetRuns);
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotInLine));
}

#[test]
fn the_inside_bottom_of_a_pipe_is_typed_and_takes_the_run_along() {
    use suite_modeller::element_props::ElementField as F;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(bim_core::Service::Waste)));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    app.set_model_tool(None);
    let id = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(id);
    let line = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) { Shape::Linear(l) => l, _ => unreachable!() };
    let before = line(&app);
    let bim_core::ProfileDef::Catalogue { shape: bim_library::ProfileShape::Chs { d, t }, .. } = before.profile else { panic!("{:?}", before.profile) };
    app.type_element_field(F::Invert, "-0.8".into());
    app.finish_element_field();
    let after = line(&app);
    assert!((after.start.z - (-0.8 + d / 2.0 - t)).abs() < 1e-9, "{after:?}");
    assert!(((after.end.z - after.start.z) - (before.end.z - before.start.z)).abs() < 1e-9, "its fall is kept");
    let e = app.defined().unwrap().clone();
    assert_eq!(app.element_field_text(&e, F::Invert), "-0.800");
}

#[test]
fn a_waste_pipe_falls_as_it_runs_and_the_next_goes_on_from_where_it_ended() {
    use suite_modeller::placement::PlaceField;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Service(Some(Service::Waste)));
    app.place_message(PlaceMessage::Field(PlaceField::Height, "1".into()));
    // typed as 1:50 or as 50
    app.place_message(PlaceMessage::Field(PlaceField::Sill, "1:50".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    click(&mut app, 5.0, 10.0);
    let ends: Vec<(f64, f64)> = app.modeller.model.iter().filter_map(|e| if let Shape::Linear(l) = &e.shape { Some((l.start.z, l.end.z)) } else { None }).collect();
    assert_eq!(ends.len(), 2);
    assert!((ends[0].0 - 1.0).abs() < 1e-9 && (ends[0].1 - 0.9).abs() < 1e-9, "{ends:?}");
    assert!((ends[1].0 - 0.9).abs() < 1e-9 && (ends[1].1 - 0.7).abs() < 1e-9, "{ends:?}");
    assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcPipeFitting").count(), 1, "a bend where it turns");
    // its fall shows in its properties and is typed there: 1:100 keeps the high end
    app.set_model_tool(None);
    let first = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(first);
    let e = app.defined().unwrap().clone();
    assert_eq!(app.element_field_text(&e, suite_modeller::element_props::ElementField::Fall), "50");
    app.type_element_field(suite_modeller::element_props::ElementField::Fall, "100".into());
    app.finish_element_field();
    let Shape::Linear(l) = &app.modeller.model.get(first).unwrap().shape else { panic!() };
    assert!((l.start.z - 1.0).abs() < 1e-9 && (l.end.z - 0.95).abs() < 1e-9);
    let next = app.modeller.model.iter().find_map(|e| match &e.shape {
        Shape::Linear(axis) if e.id != first => Some(axis), _ => None,
    }).unwrap();
    assert!(l.end.distance(next.start) < 1e-9);
    assert_eq!(app.modeller.model.connections_of(first).count(), 1);
}

#[test]
fn a_sleeve_and_an_opening_are_fire_stopped_in_one_step_and_keep_it_when_made_anew() {
    use crate::app::kinds::modeller::element_props::ElementField;
    use crate::app::kinds::modeller::voids::VoidMessage;
    use suite_modeller::placement::PlaceField;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 2.0, -4.0);
    click(&mut app, 2.0, 4.0);
    app.modeller.points.clear();
    app.set_model_tool(None);
    let mut runs = Vec::new();
    for (kind, y) in [(bim_core::LinearKind::Pipe, -2.0), (bim_core::LinearKind::Duct, 2.0)] {
        let _ = app.update(Message::LinearTool(kind, false));
        app.place_message(PlaceMessage::Field(PlaceField::Height, "1".into()));
        click(&mut app, 0.0, y);
        click(&mut app, 5.0, y);
        app.modeller.points.clear();
        app.set_model_tool(None);
        runs.push(app.modeller.model.iter().find(|e| e.linear_kind() == Some(kind)).unwrap().id);
    }
    app.select_modelled_all(&runs);
    let _ = app.update(Message::SleeveRuns);
    let holes = |app: &App| -> Vec<bim_core::ElementId> { app.modeller.model.iter().filter(|e| e.takes_stop()).map(|e| e.id).collect() };
    let stopped = |app: &App| -> Vec<bool> {
        holes(app).into_iter().map(|id| { let e = app.modeller.model.get(id).unwrap(); app.modeller.model.evaluate(id).unwrap().iter().any(|p| e.is_stop(p)) }).collect()
    };
    let both = holes(&app);
    assert_eq!((both.len(), stopped(&app)), (2, vec![false, false]));
    app.select_modelled_all(&both);
    let _ = app.update(Message::Void(VoidMessage::Stop(Some("mineral-wool".into()))));
    assert_eq!(stopped(&app), [true, true]);
    let _ = app.update(Message::Undo);
    assert_eq!(stopped(&app), [false, false], "one step");
    let _ = app.update(Message::Redo);
    // how long it holds is typed, and goes with the depth into its properties
    let opening = both.iter().copied().find(|id| app.modeller.model.is_void(*id)).unwrap();
    app.select_modelled(opening);
    let _ = app.update(Message::ElementField(ElementField::StopRating, "EI 60".into()));
    let _ = app.update(Message::ElementFieldDone);
    let _ = app.update(Message::ElementField(ElementField::StopDepth, "30".into()));
    let _ = app.update(Message::ElementFieldDone);
    let stop = app.modeller.model.get(opening).unwrap().fire_stop.clone().unwrap();
    assert_eq!((stop.depth, stop.rating.as_deref()), (Some(0.03), Some("EI 60")));
    // in IFC each is a part of its own, that of the opening too
    let mut out = Vec::new();
    let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
    crate::export::ifc::write(&shown, &app.document, "stops.ifc", &mut out).unwrap();
    let ifc = String::from_utf8(out).unwrap();
    assert_eq!(ifc.lines().filter(|line| line.contains("IFCBUILDINGELEMENTPART(")).count(), 2, "{ifc}");
    assert!(ifc.contains("EI 60"));
    // the duct larger: its opening is made anew, and closed as it was
    app.select_modelled(runs[1]);
    let _ = app.update(Message::ElementField(ElementField::Width, "0.8".into()));
    let _ = app.update(Message::ElementFieldDone);
    let _ = app.update(Message::SleeveRuns);
    assert_eq!(stopped(&app), [true, true]);
    let opening = holes(&app).into_iter().find(|id| app.modeller.model.is_void(*id)).unwrap();
    assert_eq!(app.modeller.model.get(opening).unwrap().fire_stop, Some(stop));
}
