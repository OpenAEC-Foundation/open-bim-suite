#![allow(dead_code)]
use suite_modeller::*;
use crate::app::{App};
use crate::selection::Pickable;
use bim_core::element::PlanarForm;
use bim_core::{ConnectionKind, Element, ElementId, LinearDef, PlanarDef, Refusal, Shape, SystemDef};
use glam::{DVec2, DVec3, Vec3};
use openaec_ui::Language;
use std::sync::Arc;


use crate::viewport::Navigate;

use crate::app::Message;

/// An app with a new model, seen from the top, the viewport 1000 × 800 with the origin in
/// its middle and 10 px per metre.
pub fn modelling() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    // ortho framing: half height = distance · tan(fov / 2) = 40 m for 400 px
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app
}

/// Clicks at scene point (x, y) on the work plane.
pub fn click(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

#[test]
fn a_change_makes_only_what_it_touches_again() {
    let mut app = modelling();
    let wall = |a: (f64, f64), b: (f64, f64)| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let near = app.add_element("Wall", None, wall((0.0, 0.0), (5.0, 0.0))).unwrap();
    let far = app.add_element("Wall", None, wall((20.0, 0.0), (25.0, 0.0))).unwrap();
    let shown = |app: &App, id: ElementId| app.modeller.kept.shown[&id].clone().expect("a wall shows");
    let (near_before, far_before) = (shown(&app, near), shown(&app, far));
    // a wall at the corner of the first: that one is cut to the corner, the far one is kept
    // as it was made (every change is checked against the model made anew, see `show_modelled`)
    app.add_element("Wall", None, wall((5.0, 0.0), (5.0, 4.0))).unwrap();
    assert!(!Arc::ptr_eq(&near_before, &shown(&app, near)), "the wall at the corner is made again");
    assert!(Arc::ptr_eq(&far_before, &shown(&app, far)), "the wall away from it is kept");
    // a material's colour changed: everything is made again
    app.library.materials[0].colour = [1, 2, 3];
    app.show_modelled();
    assert!(!Arc::ptr_eq(&far_before, &shown(&app, far)));
    // and a wall removed is no longer kept
    app.select_modelled(far);
    let _ = app.update(Message::DeletePicked);
    assert!(!app.modeller.kept.shown.contains_key(&far));
}

#[test]
fn service_entry_is_atomic_and_uses_the_same_joins_as_the_ribbon() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    let mut data = serde_json::json!({"runs":[
        {"start":[0,0,2.7],"end":[5,0,2.7],"width":0.3},
        {"start":[5,0,2.7],"end":[5,0,2.7],"width":0.3}
    ]});
    assert!(app.place_service_runs(&data).is_err());
    assert_eq!(app.modeller.model.iter().count(), 0);
    data["runs"][1]["end"] = serde_json::json!([5,0,6.1]);
    app.annotates = false;
    assert!(app.place_service_runs(&data).is_err());
    app.annotates = true;
    let result = app.place_service_runs(&data).unwrap();
    assert_eq!(result["connections"].as_array().unwrap().len(), 1);
    assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcDuctSegment").count(), 2);
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_service_points(&serde_json::json!({
        "class":"IfcLightFixture","size":[0.6,0.6,0.015],"points":[{"at":[1,1,2.635]}]
    })).unwrap();
    assert!(app.modeller.model.iter().any(|e| e.class() == "IfcLightFixture"));
}

#[test]
fn a_flat_oval_duct_is_drawn_and_a_rectangular_one_becomes_oval_by_its_type() {
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    let oval = |app: &App| -> Vec<(bool, Option<String>)> {
        app.modeller.model.iter().filter_map(|e| match &e.shape {
            Shape::Linear(l) => Some((matches!(&l.profile, bim_core::ProfileDef::Catalogue { shape, .. } if shape.is_flat_oval()), e.service_type.clone())),
            _ => None,
        }).collect()
    };
    let ty = "duct.oval-galvanised";
    // offered with the ducts that have a width and a height, and drawn with its round ends
    let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, false));
    assert!(app.type_choices(openaec_ui::Language::Dutch).is_some_and(|c| c.options.iter().any(|c| c.id.as_deref() == Some(ty))));
    app.place_message(PlaceMessage::Kind(Some(ty.into())));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    app.set_model_tool(None);
    assert_eq!(oval(&app), [(true, Some(ty.to_string()))]);
    // a rectangular one takes the type from the list, in one step
    let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, false));
    app.place_message(PlaceMessage::Kind(Some("duct.rectangular-galvanised".into())));
    click(&mut app, 0.0, 5.0);
    click(&mut app, 4.0, 5.0);
    app.set_model_tool(None);
    assert!(!oval(&app)[1].0);
    let id = app.modeller.model.iter().last().unwrap().id;
    app.select_modelled(id);
    let _ = app.update(Message::TypeSelect(suite_modeller::type_select::TypeSelectMessage::Pick(Some(ty.into()))));
    assert_eq!(oval(&app)[1], (true, Some(ty.to_string())));
    let _ = app.update(Message::Undo);
    assert!(!oval(&app)[1].0);
}

#[test]
fn ducts_drawn_one_after_another_get_a_bend_where_they_turn_and_a_branch_gets_a_tee() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 0.0);
    // the chain goes on from the end of the first
    click(&mut app, 10.0, 8.0);
    let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, true));
    click(&mut app, 5.0, 0.0);
    click(&mut app, 5.0, -6.0);
    app.set_model_tool(None);
    let classes = |app: &App| {
        let mut c: Vec<&'static str> = app.modeller.model.iter().map(|e| e.class()).collect();
        c.sort();
        c
    };
    // two ducts and their bend; the round branch is a duct too, and ends on the first in a tee
    assert_eq!(classes(&app), ["IfcDuctFitting", "IfcDuctFitting", "IfcDuctSegment", "IfcDuctSegment", "IfcDuctSegment"]);
    let grid = app.modeller.model.grid;
    let duct = app.modeller.model.iter().find(|e| e.class() == "IfcDuctSegment").unwrap();
    let Shape::Linear(l) = duct.shape_in_project(&grid) else { panic!() };
    assert_eq!((l.start.z, l.role, l.profile.name().as_str()), (SERVICE_HEIGHT, bim_core::LinearRole::Duct, "400×200"));
    // every fitting has a body
    for e in app.modeller.model.iter().filter(|e| e.class() == "IfcDuctFitting") {
        assert!(!app.modeller.model.evaluate(e.id).unwrap().is_empty(), "{}", e.name);
    }
    // a pipe and a cable tray are runs of their own kind, and get no fitting to a duct
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    click(&mut app, -20.0, 5.0);
    click(&mut app, -10.0, 5.0);
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::CableTray), "Cable tray")));
    click(&mut app, -20.0, 9.0);
    click(&mut app, -10.0, 9.0);
    app.set_model_tool(None);
    let all = classes(&app);
    assert!(all.contains(&"IfcPipeSegment") && all.contains(&"IfcCableCarrierSegment"), "{all:?}");
}

#[test]
fn the_linear_tool_places_the_kind_the_pane_switched_it_to() {
    use bim_core::LinearKind as K;
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    let last = |app: &App| {
        let e = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Linear).last().unwrap().clone();
        (e.linear_kind(), e.shape_in_project(&app.modeller.model.grid))
    };
    // two clicks as a beam make a beam
    app.set_model_tool(Some((ModelTool::Linear(K::Beam), "Beam")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    assert_eq!(last(&app).0, Some(K::Beam));
    // the pane switches the kind: the tool stays on, and the same clicks make a duct
    app.place_message(PlaceMessage::Linear(K::Duct, false));
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(K::Duct)));
    click(&mut app, 0.0, 10.0);
    click(&mut app, 4.0, 10.0);
    let (kind, shape) = last(&app);
    let Shape::Linear(duct) = shape else { panic!() };
    assert_eq!((kind, duct.role, duct.start.z), (Some(K::Duct), bim_core::LinearRole::Duct, SERVICE_HEIGHT));
    // a round section is a parameter of the same tool
    app.place_message(PlaceMessage::Linear(K::Duct, true));
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(K::Duct)));
    click(&mut app, 0.0, 20.0);
    click(&mut app, 4.0, 20.0);
    let Shape::Linear(round) = last(&app).1 else { panic!() };
    assert!(matches!(round.profile, bim_core::ProfileDef::Catalogue { shape: bim_library::ProfileShape::Chs { .. }, .. }), "{:?}", round.profile);
    // and back to a beam: the beam's own settings are there again
    app.place_message(PlaceMessage::Linear(K::Beam, false));
    click(&mut app, 0.0, 30.0);
    click(&mut app, 4.0, 30.0);
    let (kind, shape) = last(&app);
    let Shape::Linear(beam) = shape else { panic!() };
    assert_eq!((kind, beam.role), (Some(K::Beam), bim_core::LinearRole::Member));
    // the ribbon commands keep their ids and start the tool as their kind
    let _ = app.update(Message::LinearTool(K::Pipe, false));
    assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(K::Pipe)));
    let _ = app.update(Message::LinearTool(K::Pipe, false));
    assert!(app.modeller.tool.is_none(), "pressed again, it stops");
    assert_eq!(ModelTool::LINEAR.map(|p| p.id), ["model.column", "model.beam", "mep.duct", "mep.round-duct", "mep.pipe", "mep.cable-tray", "model.pile"]);
    // a pile is the same element, its head at the level clicked on
    let _ = app.update(Message::LinearTool(K::Pile, false));
    click(&mut app, 20.0, 0.0);
    let (kind, shape) = last(&app);
    let Shape::Linear(pile) = shape else { panic!() };
    assert_eq!(kind, Some(K::Pile));
    assert!(pile.end.z.abs() < 1e-9 && (pile.start.z + 10.0).abs() < 1e-9, "{pile:?}");
}

#[test]
fn an_upright_duct_drawn_on_the_end_of_a_level_one_lies_as_that_one_does() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 8.0);
    // both clicks on its end, with a rise: a riser, its width across the run it stands on
    app.place_message(PlaceMessage::Field(PlaceField::Offset, "1.5".into()));
    click(&mut app, 0.0, 8.0);
    let grid = app.modeller.model.grid;
    let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
    assert_eq!(runs.len(), 2, "{runs:?}");
    let (level, riser) = (&runs[0], &runs[1]);
    assert!((riser.end - riser.start).truncate().length() < 1e-9 && (riser.end.z - riser.start.z - 1.5).abs() < 1e-9, "{riser:?}");
    let (across, _) = bim_core::element::linear_axes(riser).unwrap();
    let (lying, _) = bim_core::element::linear_axes(level).unwrap();
    assert!(across.x.cross(lying.x).length() < 1e-9, "the widths lie the same way: {:?} {:?}", across.x, lying.x);
    // so the bend between them is one body that does not twist
    let bends: Vec<_> = app.modeller.model.iter().filter(|e| e.class() == "IfcDuctFitting").map(|e| e.id).collect();
    assert_eq!(bends.len(), 1);
    assert_eq!(app.modeller.model.evaluate(bends[0]).unwrap().len(), 1);
    // one step to take back
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.iter().filter(|e| e.linear_kind().is_some()).count(), 1);
    // given by their coordinates, the upright one first: the same
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    let made = app.place_service_runs(&serde_json::json!({ "runs": [{ "start": [0, 8, 2.6], "end": [0, 8, 4.1] }, { "start": [0, 0, 2.6], "end": [0, 8, 2.6] }] })).unwrap();
    assert_eq!(made["created"].as_array().map(Vec::len), Some(2), "{made}");
    let grid = app.modeller.model.grid;
    let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
    let (across, _) = bim_core::element::linear_axes(&runs[0]).unwrap();
    let (lying, _) = bim_core::element::linear_axes(&runs[1]).unwrap();
    assert!(across.x.cross(lying.x).length() < 1e-9, "{:?} {:?}", across.x, lying.x);
}

#[test]
fn a_duct_drawn_on_at_another_height_gets_a_riser_and_at_another_size_a_transition() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 0.0);
    // the chain goes on 0.9 higher: a riser at the end of the first, a bend at its foot and top
    app.place_message(PlaceMessage::Field(PlaceField::Height, "3.5".into()));
    click(&mut app, 20.0, 0.0);
    let grid = app.modeller.model.grid;
    let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
    assert_eq!(runs.len(), 3);
    let riser = &runs[1];
    assert!((riser.start - DVec3::new(10.0, 0.0, 2.6)).length() < 1e-9 && (riser.end - DVec3::new(10.0, 0.0, 3.5)).length() < 1e-9, "{riser:?}");
    let fittings: Vec<_> = app.modeller.model.iter().filter(|e| e.class() == "IfcDuctFitting").map(|e| e.id).collect();
    assert_eq!(fittings.len(), 2);
    for id in fittings {
        assert_eq!(app.modeller.model.evaluate(id).unwrap().len(), 1, "a bend is one body");
    }
    // and on, at the same height but smaller: a transition
    app.place_message(PlaceMessage::Field(PlaceField::Width, "0.2".into()));
    click(&mut app, 30.0, 0.0);
    let kinds: Vec<_> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some(c.kind), _ => None }).collect();
    assert!(matches!(kinds.last(), Some(bim_core::ConnectionKind::Transition(_))), "{kinds:?}");
    // a pipe with a rise typed and both clicks on one point is a riser; the next starts at its top
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    app.place_message(PlaceMessage::Field(PlaceField::Height, "0.3".into()));
    app.place_message(PlaceMessage::Field(PlaceField::Offset, "2.5".into()));
    click(&mut app, 0.0, 20.0);
    click(&mut app, 0.0, 20.0);
    click(&mut app, 6.0, 20.0);
    let pipes: Vec<LinearDef> = app.modeller.model.iter().filter(|e| e.class() == "IfcPipeSegment").filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
    assert_eq!(pipes.len(), 2);
    assert!((pipes[0].start - DVec3::new(0.0, 20.0, 0.3)).length() < 1e-9 && (pipes[0].end - DVec3::new(0.0, 20.0, 2.8)).length() < 1e-9, "{:?}", pipes[0]);
    assert!((pipes[1].start.z - 2.8).abs() < 1e-9 && (pipes[1].end.z - 2.8).abs() < 1e-9, "{:?}", pipes[1]);
    assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcPipeFitting").count(), 1);
    // a pipe drawn in a service is of it, as is the fitting to the next; one of another service
    // ending at the same point is not joined to them
    use bim_core::Service;
    app.place_message(PlaceMessage::Field(PlaceField::Offset, "0".into()));
    app.modeller.points.clear();
    app.place_message(PlaceMessage::Service(Some(Service::HeatingSupply)));
    click(&mut app, 0.0, 40.0);
    click(&mut app, 6.0, 40.0);
    click(&mut app, 6.0, 46.0);
    app.modeller.points.clear();
    app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
    click(&mut app, 6.0, 46.0);
    click(&mut app, 12.0, 46.0);
    let served: Vec<(&str, Option<Service>)> = app.modeller.model.iter().filter(|e| e.service.is_some()).map(|e| (e.class(), e.service)).collect();
    let (pipe, fitting) = ("IfcPipeSegment", "IfcPipeFitting");
    assert_eq!(served, [(pipe, Some(Service::HeatingSupply)), (pipe, Some(Service::HeatingSupply)), (fitting, Some(Service::HeatingSupply)), (pipe, Some(Service::ColdWater))]);
    let scene = app.model.as_ref().unwrap();
    assert_eq!(scene.elements_with("System type", "HEATING").len(), 3);
    // fittings are named for what they are, and have no mark over them: they are picked by their body
    let names: Vec<&str> = app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Bend 1", "Bend 2", "Transition 1", "Bend 3", "Bend 4"]);
    app.set_model_tool(None);
    assert!(app.join_marks(iced::Color::BLACK, iced::Color::WHITE).is_none());
}

#[test]
fn the_appliance_tool_places_a_radiator_of_its_usual_size_in_a_service() {
    use suite_modeller::placement::PlaceMessage;
    use bim_core::{PointRole, Service};
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Service(Some(Service::HeatingSupply)));
    click(&mut app, 2.0, 3.0);
    // another kind takes its own usual size and class, and keeps the service
    app.place_message(PlaceMessage::Appliance(PointRole::Boiler));
    click(&mut app, 5.0, 3.0);
    let placed: Vec<(&str, &str, Option<Service>, DVec3, f64)> = app
        .modeller
        .model
        .iter()
        .filter_map(|e| match &e.shape {
            Shape::Point(p) => Some((e.name.as_str(), e.class(), e.service, p.size, p.at.z)),
            _ => None,
        })
        .collect();
    assert_eq!(
        placed,
        [
            ("Radiator 1", "IfcSpaceHeater", Some(Service::HeatingSupply), DVec3::new(1.0, 0.1, 0.6), 0.15),
            ("Boiler 1", "IfcBoiler", Some(Service::HeatingSupply), DVec3::new(0.45, 0.35, 0.7), 1.2),
        ]
    );
    // the remote control picks in the strip's lists by name, in English or as shown
    assert!(app.pick_tool_option("kind", "pomp", Language::Dutch) && app.pick_tool_option("service", "Cold water", Language::Dutch));
    assert_eq!(app.tool_settings().map(|(_, s)| (s.appliance, s.service, s.width)), Some((PointRole::Pump, Some(Service::ColdWater), 0.18)));
    assert!(!app.pick_tool_option("kind", "sofa", Language::Dutch));
    assert!(app.pick_tool_option("service", "verwarming aanvoer", Language::Dutch));
    // picked up again, the tool takes its kind, size and service
    let boiler = app.modeller.model.iter().last().unwrap().id;
    app.place_message(PlaceMessage::Appliance(PointRole::Pump));
    app.set_model_tool(None);
    app.select_modelled(boiler);
    app.create_similar(Language::English);
    assert_eq!(app.tool_settings().map(|(tool, s)| (tool, s.appliance, s.service, s.width)), Some((ModelTool::Appliance, PointRole::Boiler, Some(Service::HeatingSupply), 0.45)));
}

#[test]
fn a_run_takes_a_size_of_its_type_from_the_list_of_the_strip() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
    let sizes = |app: &App| app.tool_options(Language::Dutch).into_iter().find(|(name, ..)| *name == "size").map(|(_, sizes, picked)| (sizes.len(), picked));
    assert_eq!(sizes(&app), None, "a pipe of no type is typed");
    let series = app.library.service_types_of(bim_library::service::Carrier::Pipe).find(|t| t.sizes.len() > 2).unwrap().clone();
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some(series.id.clone()))));
    let last = series.sizes.last().unwrap();
    let _ = app.update(Message::Place(PlaceMessage::Size(last.nominal.clone())));
    assert_eq!(sizes(&app), Some((series.sizes.len(), last.nominal.clone())));
    assert_eq!(app.tool_settings().unwrap().1.width, last.width);
    // the remote control picks in the list too; what the type is not made in is not there
    let first = &series.sizes[0];
    assert!(app.pick_tool_option("size", &first.nominal, Language::Dutch) && !app.pick_tool_option("size", "9999", Language::Dutch));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 3.0, 0.0);
    let run = app.modeller.model.iter().last().unwrap();
    assert_eq!(run.service_type.as_deref(), Some(series.id.as_str()));
    let Shape::Linear(l) = &run.shape else { panic!("a run") };
    assert!((l.profile.profile().unwrap().outer().iter().map(|p| p.x).fold(f64::MIN, f64::max) * 2.0 - first.width).abs() < 1e-3);
    // the list is in the pane while the type is, and goes with it
    let shows = |app: &App| iced_test::simulator(app.placement_bar(crate::theme::ThemeKind::Light.palette(), Language::Dutch).unwrap()).find("Maat").is_ok();
    assert!(shows(&app));
    app.place_message(PlaceMessage::Field(PlaceField::Width, "0.0333".into()));
    assert!(!shows(&app));
}

#[test]
fn a_pile_is_placed_of_a_type_of_the_library_and_changed_to_another() {
    use suite_modeller::placement::PlaceMessage;
    use suite_modeller::type_select::{Current, TypeSelectMessage};
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
    let offered = app.tool_types(Language::English).unwrap().0;
    for wanted in ["pile.precast-320x320", "pile.in-situ-round-500", "pile.steel-tube-273x10", "pile.screw-410"] {
        assert!(offered.iter().any(|(id, _)| id.as_deref() == Some(wanted)), "{wanted} in {offered:?}");
    }
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("pile.precast-320x320".into()))));
    click(&mut app, 2.0, 3.0);
    app.set_model_tool(None);
    let id = app.modeller.model.iter().last().unwrap().id;
    assert!(app.modeller.model.get(id).unwrap().is_pile());
    let name = |app: &App| {
        let Shape::Linear(l) = &app.modeller.model.get(id).unwrap().shape else { panic!("a pile is linear") };
        l.profile.name()
    };
    assert_eq!(name(&app), "Precast concrete 320x320");
    app.select_modelled(id);
    assert!(matches!(app.type_choices(Language::English).unwrap().current, Current::Type(t) if t.id.as_deref() == Some("pile.precast-320x320")));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some("pile.in-situ-round-500".into()))));
    assert_eq!(name(&app), "Concrete, cast in situ round 500");
    let _ = app.update(Message::Undo);
    assert_eq!(name(&app), "Precast concrete 320x320", "one step");
}

#[test]
fn a_pile_plan_and_its_legend_show_the_symbol_of_the_pile_type() {
    use crate::app::profiles::ProfileMessage;
    use bim_library::PileSymbol;
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
    for (id, x) in [("pile.precast-320x320", 0.0), ("pile.in-situ-round-500", 3.0)] {
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some(id.into()))));
        click(&mut app, x, 0.0);
    }
    app.set_model_tool(None);
    let level = app.document.levels()[0].path.clone();
    let legend = app.add_pile_legend(&level, "Legend").unwrap();
    let fills = |app: &App| app.document.plan(&legend).unwrap().symbol_fills.len();
    assert_eq!(fills(&app), 1, "a cross by its size, and the quarter of a cast pile");
    for (id, symbol) in [("pile.precast-320x320", PileSymbol::Solid), ("pile.in-situ-round-500", PileSymbol::Hourglass)] {
        let _ = app.update(Message::Profile(ProfileMessage::Pick(id.into())));
        let _ = app.update(Message::Profile(ProfileMessage::Symbol(Some(symbol))));
    }
    assert_eq!(fills(&app), 3, "one filled shaft and two quarters");
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), suite_library::profiles::ProfilesExt::profile_pane(&app, app.theme.palette(), Language::English));
        assert!(pane.find("Symbol on a pile plan").is_ok());
    }
    // the legend names both types
    let text: String = app.document.plan(&legend).unwrap().tags.iter().map(|n| n.text.clone() + "\n").collect();
    assert!(text.contains("Precast concrete 320x320") && text.contains("Concrete, cast in situ round 500"), "{text}");
    // kept with the type in the library's file
    let file = bim_library::ifcx::file(&app.library, "a", "b", "2026-01-01T00:00:00Z");
    assert_eq!(bim_library::ifcx::read(&file).unwrap().linear_type("pile.in-situ-round-500").unwrap().symbol, Some(PileSymbol::Hourglass));
    let _ = app.update(Message::Undo);
    assert_eq!((app.library.linear_type("pile.in-situ-round-500").unwrap().symbol, fills(&app)), (Some(PileSymbol::Quarter), 2), "one step");
    // how it is made names it, here and on the legend
    let _ = app.update(Message::Profile(ProfileMessage::PileKind(Some(bim_library::PileKind::Bored))));
    let text: String = app.document.plan(&legend).unwrap().tags.iter().map(|n| n.text.clone() + "\n").collect();
    assert!(text.contains("Bored pile 500"), "{text}");
}

#[test]
fn a_pile_plan_without_grids_gives_the_places_of_its_piles_and_the_whole() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
    for (x, y) in [(0.0, 0.0), (2.0, 0.0), (5.0, 0.0), (0.0, 3.0), (5.0, 3.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    app.new_plan_of(&level, crate::document::PlanKind::StructuralUp, "Pile plan");
    let plan: Arc<str> = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::StructuralUp).map(|p| Arc::from(p.path.as_str())).unwrap();
    let _ = app.update(Message::StandardDimensions(plan.clone()));
    let mut lengths: Vec<i64> = app.document.plan(&plan).unwrap().dimensions.iter().flat_map(|d| d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect::<Vec<_>>()).collect();
    lengths.sort();
    assert_eq!(lengths, [2000, 3000, 3000, 5000], "between the piles, the depth and the whole width");
}

#[test]
fn a_pile_plan_goes_on_a_sheet_with_its_grids_symbols_numbers_and_dimensions() {
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    for (name, start, end) in [("1", [0.0, -2.0], [0.0, 8.0]), ("2", [5.4, -2.0], [5.4, 8.0]), ("A", [-2.0, 0.0], [8.0, 0.0]), ("B", [-2.0, 6.0], [8.0, 6.0])] {
        app.modeller.model.insert_grid(bim_core::GridDef { name: name.into(), start: start.into(), end: end.into(), z_offsets: [0.0; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
    }
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
    for (id, x) in [("pile.steel-tube-273x10", 0.0), ("pile.screw-410", 5.4)] {
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some(id.into()))));
        for y in [0.0, 6.0] {
            click(&mut app, x, y);
        }
    }
    app.set_model_tool(None);
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    app.new_plan_of(&level, crate::document::PlanKind::StructuralUp, "Pile plan");
    let plan: Arc<str> = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::StructuralUp).map(|p| Arc::from(p.path.as_str())).expect("the pile plan");
    let _ = app.update(Message::StandardDimensions(plan.clone()));
    app.new_sheet("Piles");
    let sheet: Arc<str> = Arc::from(app.document.sheets()[0].path.as_str());
    let _ = app.update(Message::PlaceOnSheet(sheet.clone(), plan.clone()));
    let drawn = app.sheet_drawing(&crate::app::drawings::sheet_export::SheetRef::Doc(sheet.to_string())).expect("the sheet as it is exported");
    let texts: Vec<&str> = drawn.texts.iter().map(|t| t.text.as_str()).collect();
    for grid in ["1", "2", "A", "B"] {
        assert!(texts.contains(&grid), "grid {grid}: {texts:?}");
    }
    for number in ["01", "02", "03", "04"] {
        assert!(texts.iter().any(|t| t.lines().any(|l| l.trim() == number)), "pile {number}: {texts:?}");
    }
    // the distances between the piles, and the marks of the two types: half a shaft filled for
    // each of the two screwed piles
    let lengths: Vec<i64> = app.document.plan(&plan).unwrap().dimensions.iter().flat_map(|d| d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect::<Vec<_>>()).collect();
    assert!(lengths.contains(&5400) && lengths.contains(&6000), "{lengths:?}");
    assert!(!drawn.dimensions.is_empty() || drawn.texts.iter().any(|t| t.text.contains("5400")), "the dimensions go along");
    assert!(drawn.polygons.len() >= 2, "{} filled marks", drawn.polygons.len());
}

#[test]
fn an_object_type_has_connectors_of_its_own_and_its_elements_follow_them() {
    use crate::app::kinds::library::objects::{Field, ObjectMessage};
    use bim_core::{PointRole, Service};
    use bim_library::object::Side;
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Appliance(PointRole::Light));
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
    click(&mut app, 2.0, 3.0);
    let first = app.modeller.model.iter().last().unwrap().id;
    let connectors = |app: &App, id| -> Vec<(DVec3, Option<Service>)> { app.modeller.model.connectors(id).into_iter().map(|(c, _)| (c.at, c.service)).collect() };
    let at_only = |found: Vec<(DVec3, Option<Service>)>, at: DVec3| assert!(found.len() == 1 && found[0].0.distance(at) < 1e-9, "{found:?}");
    at_only(connectors(&app, first), DVec3::new(2.0, 3.0, 2.6));
    // one of its own takes the place of that one, on the side and of the service picked
    let send = |app: &mut App, message: ObjectMessage| drop(app.update(Message::Object(message)));
    send(&mut app, ObjectMessage::Pick("object.luminaire".into()));
    send(&mut app, ObjectMessage::RemoveConnector(0));
    send(&mut app, ObjectMessage::AddConnector);
    at_only(connectors(&app, first), DVec3::new(2.0, 3.3, 2.56));
    send(&mut app, ObjectMessage::ConnectorSide(0, Side::Left));
    send(&mut app, ObjectMessage::ConnectorService(0, Some(Service::Data)));
    send(&mut app, ObjectMessage::Typed(Field::Connector(0, 0), "100".into()));
    let near = |found: Vec<(DVec3, Option<Service>)>, at: DVec3| assert!(found.len() == 1 && found[0].0.distance(at) < 1e-9 && found[0].1 == Some(Service::Data), "{found:?}");
    near(connectors(&app, first), DVec3::new(1.7, 3.1, 2.56));
    // outside the side it is on it is not taken
    send(&mut app, ObjectMessage::Typed(Field::Connector(0, 0), "900".into()));
    assert!(app.object_view.refused.is_some());
    near(connectors(&app, first), DVec3::new(1.7, 3.1, 2.56));
    // a cable to a pipe: the service does not go along
    send(&mut app, ObjectMessage::ConnectorRole(0, bim_library::LinearRole::Pipe));
    assert_eq!(app.library.object_type("object.luminaire").unwrap().connectors[0].service, None);
    // one step takes the change of the type and of its elements back
    let _ = app.update(Message::Undo);
    near(connectors(&app, first), DVec3::new(1.7, 3.1, 2.56));
    assert_eq!(app.library.object_type("object.luminaire").unwrap().connectors[0].service.as_deref(), Some("data"));
    // the next one placed has it at once (a tool that is on goes off when it is picked again)
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Appliance(PointRole::Light));
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
    click(&mut app, 6.0, 3.0);
    let second = app.modeller.model.iter().last().unwrap().id;
    assert_ne!(first, second);
    near(connectors(&app, second), DVec3::new(5.7, 3.1, 2.56));
}

#[test]
fn a_heat_pump_a_floor_drain_a_switch_and_a_control_device_are_placed_as_what_they_are_and_take_the_types_of_their_kind() {
    use bim_core::PointRole;
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    for (k, (role, class, kind, z)) in [(PointRole::HeatPump, "IfcEnergyConversionDevice", "object.heat-source", 0.0), (PointRole::FloorDrain, "IfcWasteTerminal", "object.floor-gully", -0.1), (PointRole::Switch, "IfcSwitchingDevice", "object.switch", 1.05), (PointRole::Thermostat, "IfcUnitaryControlElement", "object.thermostat", 1.5), (PointRole::Sensor, "IfcSensor", "object.co2-sensor", 1.5), (PointRole::Controller, "IfcController", "object.controller", 1.3)].into_iter().enumerate() {
        app.place_message(PlaceMessage::Appliance(role));
        let offered: Vec<String> = app.type_choices(Language::English).unwrap().options.into_iter().filter_map(|c| c.id).collect();
        assert!(offered.iter().any(|id| id == kind), "{role:?}: {offered:?}");
        assert!(!offered.iter().any(|id| id == "object.luminaire"), "{role:?}: {offered:?}");
        click(&mut app, 3.0 * k as f64, 3.0);
        assert_eq!(app.modeller.model.len(), k + 1);
        let e = app.modeller.model.iter().last().unwrap();
        let Shape::Point(p) = e.shape_in_project(&app.modeller.model.grid) else { panic!("{role:?}") };
        assert_eq!((e.class(), p.role), (class, role));
        assert!((p.at.z - z).abs() < 1e-9, "{role:?}: {}", p.at.z);
    }
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 5, "each is one step");
}

#[test]
fn a_fire_damper_is_put_in_the_duct_under_the_cursor_and_the_flow_goes_through_it() {
    use crate::app::kinds::modeller::element_props::ElementField;
    use bim_core::{ElementId, PointRole, Service};
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
    app.place_message(PlaceMessage::Service(Some(Service::SupplyAir)));
    app.place_service_runs(&serde_json::json!({"runs":[
        {"start":[0,0,2.7],"end":[8,0,2.7],"width":0.5},
        {"start":[4,0,2.7],"end":[4,3,2.7],"width":0.2},
        {"start":[8,0,2.7],"end":[8,3,2.7],"width":0.2}
    ]})).unwrap();
    let of = |app: &App, class: &str| -> Vec<ElementId> { app.modeller.model.iter().filter(|e| e.class() == class).map(|e| e.id).collect() };
    let at = |app: &mut App, x: f64, y: f64, z: f64| {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, z), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    };
    let main = of(&app, "IfcDuctSegment")[0];
    // (the ducts were not made by a message: a step of their own)
    app.keep_model_history();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Appliance(PointRole::FireDamper));
    // it is shown in the duct before it is clicked
    let (sx, sy) = app.on_screen(DVec3::new(2.0, 0.0, 2.7), 1000.0, 800.0).unwrap();
    app.model_hover(sx, sy, 1000.0, 800.0);
    assert!(matches!(app.placing(), Some(Shape::Point(p)) if (p.at.x - 2.0).abs() < 0.02 && p.at.z > 2.0), "{:?}", app.placing());
    at(&mut app, 2.0, 0.0, 2.7);
    assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (4, 1), "{:?}", app.modeller.refusal);
    let damper = app.modeller.model.get(of(&app, "IfcDamper")[0]).unwrap().clone();
    let Shape::Point(p) = damper.shape_in_project(&app.modeller.model.grid) else { panic!("a point") };
    assert!((p.at.x - 2.0).abs() < 0.02 && p.at.y.abs() < 1e-6 && (p.at.z + p.size.z / 2.0 - 2.7).abs() < 1e-6 && p.size.y >= 0.5, "{p:?}");
    assert_eq!((damper.name.as_str(), damper.service), ("Fire damper 1", Some(Service::SupplyAir)));
    assert!(app.modeller.model.connectors(damper.id).iter().all(|(_, run)| run.is_some()), "a duct ends on either side");
    // one step takes it out and makes the duct whole again
    let _ = app.update(Message::Undo);
    assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (3, 0));
    let _ = app.update(Message::Redo);
    assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (4, 1));
    // too near the end: refused, nothing is placed; beside the ducts it stands by itself
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Appliance(PointRole::Damper));
    at(&mut app, 0.05, 0.0, 2.7);
    assert_eq!((app.modeller.refusal, of(&app, "IfcDamper").len()), (Some(bim_core::Refusal::TooShortForFitting), 1));
    at(&mut app, 2.0, 5.0, 0.0);
    assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (4, 2));
    // two terminals at the ends of the branches, given their flow together
    app.place_message(PlaceMessage::Appliance(PointRole::AirTerminal));
    app.place_service_points(&serde_json::json!({"size":[0.3,0.3,0.1],"points":[{"at":[4,3,2.6]},{"at":[8,3,2.6]}]})).unwrap();
    app.set_model_tool(None);
    let terminals = of(&app, "IfcAirTerminal");
    app.select_modelled_all(&terminals);
    let _ = app.update(Message::ElementField(ElementField::Flow, "150".into()));
    assert!(app.modeller.flows.is_empty(), "not before Enter");
    let _ = app.update(Message::ElementFieldDone);
    let hourly = |app: &App, id| app.modeller.flows.get(&id).map(|f| f.hourly);
    assert_eq!(hourly(&app, main), Some(300.0), "{:?}", app.modeller.flows);
    assert_eq!(app.modeller.flows.values().filter(|f| f.hourly == 150.0).count(), 2);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.flows.is_empty());
    let _ = app.update(Message::Redo);
    // a text that is no figure changes nothing, an empty one takes the flow away
    app.select_modelled_all(&terminals);
    for (typed, left) in [("much", Some(300.0)), ("", None)] {
        let _ = app.update(Message::ElementField(ElementField::Flow, typed.into()));
        let _ = app.update(Message::ElementFieldDone);
        assert_eq!(hourly(&app, main), left, "{typed}");
    }
}

#[test]
fn a_duct_takes_the_smallest_size_of_its_type_for_the_speed_typed() {
    use crate::app::kinds::modeller::element_props::ElementField;
    use bim_core::{ElementId, PointRole, Service};
    use suite_modeller::placement::PlaceMessage;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, true));
    let ty = app.library.service_types.iter().find(|t| t.carrier == bim_library::service::Carrier::Duct && t.section == bim_library::service::Section::Round).expect("a round duct").id.clone();
    app.place_message(PlaceMessage::Kind(Some(ty.clone())));
    app.place_message(PlaceMessage::Service(Some(Service::SupplyAir)));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    app.set_model_tool(None);
    let duct = app.modeller.model.iter().find(|e| e.class() == "IfcDuctSegment").unwrap().id;
    let end = match app.modeller.model.get(duct).unwrap().shape_in_project(&app.modeller.model.grid) { Shape::Linear(l) => l.end, _ => panic!("a duct") };
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Appliance(PointRole::AirTerminal));
    let terminal = ElementId(app.place_service_points(&serde_json::json!({"size":[0.3,0.3,0.1],"points":[{"at":[end.x,end.y,end.z - 0.1]}]})).unwrap()["created"][0].as_u64().unwrap());
    app.set_model_tool(None);
    app.select_modelled(terminal);
    let _ = app.update(Message::ElementField(ElementField::Flow, "600".into()));
    let _ = app.update(Message::ElementFieldDone);
    let air = app.modeller.model.get(terminal).unwrap();
    assert!(app.modeller.flows.contains_key(&duct), "{:?} {:?} {:?} {end}", air.flow, air.service, air.connectors());
    let state = |app: &App| -> (f64, f64) {
        let Shape::Linear(l) = &app.modeller.model.get(duct).unwrap().shape else { panic!("a duct") };
        (bim_core::flow::clear_area(&l.profile), app.modeller.flows[&duct].speed.unwrap())
    };
    let areas: Vec<f64> = app.library.service_type(&ty).unwrap().sizes.iter().map(|s| std::f64::consts::PI * (s.width / 2.0 - s.wall).powi(2)).collect();
    // (a circle is drawn as a polygon a little smaller)
    let smallest = |limit: f64| areas.iter().copied().filter(|a| 600.0 / 3600.0 / a <= limit * 0.99).fold(f64::INFINITY, f64::min);
    // it starts in a size that is neither of the two asked for after
    app.select_modelled(duct);
    let _ = app.update(Message::ElementField(ElementField::SpeedLimit, "1".into()));
    let _ = app.update(Message::SizeRuns);
    let was = state(&app);
    assert!(was.1 <= 1.0, "{was:?}");
    // what it loses to friction follows from that speed, the wall of its type and air
    let e = app.modeller.model.get(duct).unwrap().clone();
    let friction = |e: &bim_core::Element| app.friction_in(e);
    let by_hand = {
        let (d, re) = (2.0 * (was.0 / std::f64::consts::PI).sqrt(), was.1 * 2.0 * (was.0 / std::f64::consts::PI).sqrt() / 15.1e-6);
        // (an explicit approximation of the same friction factor)
        let factor = 0.25 / (0.15e-3 / (3.7 * d) + 5.74 / re.powf(0.9)).log10().powi(2);
        factor / d * 1.2 * was.1 * was.1 / 2.0
    };
    assert!((friction(&e).unwrap() / by_hand - 1.0).abs() < 0.03, "{:?} {by_hand}", friction(&e));
    assert_eq!(friction(&bim_core::Element { service_type: None, ..e }), None);
    for (typed, limit) in [("4", 4.0), ("2.5", 2.5)] {
        let _ = app.update(Message::ElementField(ElementField::SpeedLimit, typed.into()));
        let _ = app.update(Message::SizeRuns);
        let (area, speed) = state(&app);
        assert!(speed <= limit && (area / smallest(limit) - 1.0).abs() < 0.03, "{typed}: {area} {speed} {}", smallest(limit));
        assert_eq!(app.modeller.model.get(duct).unwrap().service_type.as_deref(), Some(ty.as_str()));
    }
    // where a friction is typed it counts too: a larger duct than the speed alone asks for
    let _ = app.update(Message::ElementField(ElementField::SpeedLimit, "4".into()));
    let _ = app.update(Message::ElementField(ElementField::FrictionLimit, "0.2".into()));
    let _ = app.update(Message::SizeRuns);
    let lost = app.friction_in(app.modeller.model.get(duct).unwrap()).unwrap();
    assert!(lost <= 0.2 && state(&app).1 < 2.5, "{lost} {:?}", state(&app));
    let _ = app.update(Message::ElementField(ElementField::FrictionLimit, String::new()));
    let _ = app.update(Message::Undo);
    // each time one step
    let _ = app.update(Message::Undo);
    assert!(state(&app).1 > 2.5);
    let _ = app.update(Message::Undo);
    assert_eq!(state(&app), was);
}

#[test]
fn an_appliance_is_placed_of_a_type_of_the_library_that_gives_its_size() {
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    use bim_core::PointRole;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
    app.place_message(PlaceMessage::Appliance(PointRole::Light));
    // only the lights are offered for a light
    let (types, picked) = app.tool_types(Language::English).unwrap();
    assert_eq!((types, picked), (vec![(None, "Generic".to_string()), (Some("object.luminaire".to_string()), "luminaire".to_string())], None));
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
    click(&mut app, 2.0, 3.0);
    let e = app.modeller.model.iter().last().unwrap().clone();
    let Shape::Point(p) = &e.shape else { panic!("a point") };
    assert_eq!((e.object_type.as_deref(), p.size, p.at.z, e.class()), (Some("object.luminaire"), DVec3::new(0.6, 0.6, 0.08), 2.52, "IfcLightFixture"));
    assert_eq!(app.modeller.model.connectors(e.id).len(), 1, "a cable comes to it");
    // another size is no longer of the type, and another kind of thing neither
    app.place_message(PlaceMessage::Field(PlaceField::Width, "1.2".into()));
    assert_eq!(app.tool_settings().unwrap().1.kind, None);
    let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
    app.place_message(PlaceMessage::Appliance(PointRole::Outlet));
    assert_eq!(app.tool_settings().unwrap().1.kind, None);
    click(&mut app, 5.0, 3.0);
    assert_eq!(app.modeller.model.iter().last().unwrap().object_type, None);
}

#[test]
fn a_column_snaps_to_where_a_grid_line_crosses_the_inside_of_a_wall() {
    let mut app = modelling();
    // a wall along x, 0.3 thick: its sides at y = -0.15 and 0.15; a grid line across it at x = 4
    let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(8.0, 0.0), base: 0.0, height: 3.0 };
    app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
    app.add_grid_line(DVec2::new(4.0, -3.0), DVec2::new(4.0, 5.0)).unwrap();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    // a click a few centimetres off lands on the crossing with the inner side
    click(&mut app, 4.04, 0.19);
    let column = app.modeller.model.iter().last().unwrap().shape_in_project(&app.modeller.model.grid);
    let Shape::Linear(l) = column else { panic!() };
    assert!((l.start.truncate() - DVec2::new(4.0, 0.15)).length() < 1e-9, "{:?}", l.start);
}

#[test]
fn a_click_beside_a_thin_element_still_selects_it() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    app.set_model_tool(None);
    app.modeller.points.clear();
    let id = app.modeller.model.iter().next().unwrap().id;
    // from above a curtain wall is a line 5 cm wide: a click 30 cm beside it (3 pixels here)
    // takes it, one a metre and a half away does not and clears the selection
    click(&mut app, 3.0, 0.3);
    assert_eq!(app.selected_modelled(), [id]);
    click(&mut app, 3.0, 1.5);
    assert!(app.selected_modelled().is_empty());
}

#[test]
fn square_only_draws_along_x_or_y_whatever_is_clicked_and_off_any_angle() {
    let mut app = modelling();
    let walls = |app: &App| -> Vec<(DVec2, DVec2)> {
        let grid = app.modeller.model.grid;
        app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)), _ => None }).collect()
    };
    // off (as it starts), with Ortho off too: a wall at any angle
    app.modeller.snaps.toggle(snaps::Snap::Ortho);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    app.modeller.placement.chain = false;
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 3.0);
    assert_eq!(walls(&app), [(DVec2::ZERO, DVec2::new(4.0, 3.0))]);
    // on: the same clicks give a wall along x, the longer way; and one mostly up a wall along y
    let _ = app.update(Message::SnapToggle(snaps::Snap::Square));
    click(&mut app, 0.0, 10.0);
    click(&mut app, 4.0, 13.0);
    click(&mut app, 10.0, 10.0);
    click(&mut app, 11.0, 15.0);
    assert_eq!(walls(&app)[1..], [(DVec2::new(0.0, 10.0), DVec2::new(4.0, 10.0)), (DVec2::new(10.0, 10.0), DVec2::new(10.0, 15.0))]);
    // even a click on the corner of another wall is held to the axis
    click(&mut app, 0.0, 20.0);
    click(&mut app, 4.0, 13.0);
    assert_eq!(walls(&app)[3], (DVec2::new(0.0, 20.0), DVec2::new(0.0, 13.0)));
}

#[test]
fn a_wall_lands_on_the_faces_and_corners_of_another_element() {
    let wall_start = |app: &App| {
        let grid = app.modeller.model.grid;
        app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, .. }, .. }) => Some(start),
            _ => None,
        }).expect("a wall")
    };
    // an object 8 by 8 about the origin, and a square column 6 by 6 at (20, 0): large, so that
    // a face, its middle and its corners are well apart on the screen
    let with = || {
        let mut app = modelling();
        let block = bim_core::PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::new(8.0, 8.0, 2.0), opening: None, mirrored: false, role: Default::default() };
        app.add_element("Block", None, Shape::Point(block)).unwrap();
        let column = bim_core::LinearDef { start: DVec3::new(20.0, 0.0, 0.0), end: DVec3::new(20.0, 0.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 6.0, height: 6.0 }, roll: 0.0, role: Default::default() };
        app.add_element("Column", None, Shape::Linear(column)).unwrap();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        app
    };
    // near the block's east face, well away from its middle and its corners: on that face
    let mut app = with();
    click(&mut app, 4.07, 2.0);
    click(&mut app, 9.0, 2.0);
    assert!(wall_start(&app).distance(glam::DVec2::new(4.0, 2.0)) < 1e-4, "{}", wall_start(&app));
    // near its corner: on the corner
    let mut app = with();
    click(&mut app, 4.06, 3.94);
    click(&mut app, 9.0, 4.0);
    assert!(wall_start(&app).distance(glam::DVec2::new(4.0, 4.0)) < 1e-6, "{}", wall_start(&app));
    // near the column's west face: on that face, not on its centre three metres away
    let mut app = with();
    click(&mut app, 16.94, 1.5);
    click(&mut app, 12.0, 1.5);
    assert!(wall_start(&app).distance(glam::DVec2::new(17.0, 1.5)) < 1e-4, "{}", wall_start(&app));
    // and at its centre the centre is still what a click takes
    let mut app = with();
    click(&mut app, 20.05, 0.04);
    click(&mut app, 30.0, 0.0);
    assert!(wall_start(&app).distance(glam::DVec2::new(20.0, 0.0)) < 1e-6, "{}", wall_start(&app));
}

#[test]
fn a_wall_on_a_grid_line_or_a_face_lies_on_whole_centimetres_along_it() {
    let wall = |app: &App| {
        let grid = app.modeller.model.grid;
        app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)),
            _ => None,
        }).expect("a wall")
    };
    // a grid line along x at y = 5.08, one along y at x = -8.16, and a block whose east face is
    // at x = 24.005: none of them on a round number
    let with = || {
        let mut app = modelling();
        app.add_grid_line(DVec2::new(-14.44, 5.08), DVec2::new(40.0, 5.08)).unwrap();
        app.add_grid_line(DVec2::new(-8.16, -7.47), DVec2::new(-8.16, 20.0)).unwrap();
        let block = bim_core::PointDef { at: DVec3::new(20.0, -10.0, 0.0), rotation: 0.0, size: DVec3::new(8.01, 8.0, 2.0), opening: None, mirrored: false, role: Default::default() };
        app.add_element("Block", None, Shape::Point(block)).unwrap();
        app.show_modelled();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        app
    };
    // both ends beside the grid line, at places that are no whole centimetres: on the line,
    // and whole along it
    let mut app = with();
    click(&mut app, 3.4567, 5.11);
    click(&mut app, 12.3421, 5.04);
    let (a, b) = wall(&app);
    assert!(a.distance(DVec2::new(3.46, 5.08)) < 1e-9 && b.distance(DVec2::new(12.34, 5.08)) < 1e-9, "{a} {b}");
    // from the line square down: the end keeps the start's x
    let mut app = with();
    click(&mut app, 3.4567, 5.11);
    click(&mut app, 3.49, -3.2468);
    let (a, b) = wall(&app);
    assert!(a.distance(DVec2::new(3.46, 5.08)) < 1e-9 && b.distance(DVec2::new(3.46, -3.25)) < 1e-9, "{a} {b}");
    // drawn along x towards the grid line that runs along y: it ends on that line, square
    let mut app = with();
    click(&mut app, 2.0, 1.0);
    click(&mut app, -8.11, 1.03);
    let (a, b) = wall(&app);
    assert!(a.distance(DVec2::new(2.0, 1.0)) < 1e-9 && b.distance(DVec2::new(-8.16, 1.0)) < 1e-9, "{a} {b}");
    // beside the block's east face: on the face, whole along it
    let mut app = with();
    click(&mut app, 24.06, -7.4321);
    click(&mut app, 30.0, -7.4321);
    let (a, _) = wall(&app);
    assert!(a.distance(DVec2::new(24.005, -7.43)) < 1e-9, "{a}");
}

#[test]
fn a_wall_lands_on_the_grid_line_of_a_file_open_beside_the_project() {
    let wall_start = |app: &App| match app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, .. }, .. }) => start,
        _ => panic!("a wall"),
    };
    // without a grid line the wall starts where it is clicked
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 3.04, 1.0);
    click(&mut app, 8.0, 1.0);
    assert!((wall_start(&app).x - 3.04).abs() < 1e-9, "{}", wall_start(&app));
    // a grid line of a file at x = 3: shown by the view, not one of the modelled project's
    let mut app = modelling();
    assert!(app.modeller.model.grids().is_empty());
    let scene = std::sync::Arc::make_mut(app.model.as_mut().expect("the project's scene"));
    scene.project.grids.push(crate::model::GridLine { name: "A".into(), a: [3.0, -5.0, 0.0], b: [3.0, 20.0, 0.0], rise: 0.0, bare: [false; 2] });
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 3.04, 1.0);
    click(&mut app, 8.0, 1.0);
    assert!((wall_start(&app).x - 3.0).abs() < 1e-6 && (wall_start(&app).y - 1.0).abs() < 1e-6, "{}", wall_start(&app));
    // and its end is a point to land on
    let mut app = modelling();
    let scene = std::sync::Arc::make_mut(app.model.as_mut().unwrap());
    scene.project.grids.push(crate::model::GridLine { name: "A".into(), a: [3.0, -5.0, 0.0], b: [3.0, 20.0, 0.0], rise: 0.0, bare: [false; 2] });
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 3.05, -4.96);
    click(&mut app, 8.0, -5.0);
    assert!(wall_start(&app).distance(glam::DVec2::new(3.0, -5.0)) < 1e-6, "{}", wall_start(&app));
}

#[test]
fn two_clicks_place_a_wall_and_the_next_one_starts_at_its_end() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    assert_eq!(app.modeller.model.len(), 1);
    let wall = app.modeller.model.iter().next().unwrap();
    assert_eq!(wall.name, "Wall 1");
    assert_eq!(wall.class(), "IfcWall");
    assert_eq!(app.modeller.points.len(), 1, "chained: the next wall starts here");
    click(&mut app, 5.0, 4.0);
    assert_eq!(app.modeller.model.len(), 2);
    // shown: one layer of walls with two elements
    let scene = app.model.as_ref().unwrap();
    let walls = scene.layers.iter().find(|l| l.name.ends_with("IfcWall")).expect("a wall layer");
    assert_eq!(walls.elements.len(), 2);
    assert!(app.escape_model_tool() && app.modeller.tool.is_some(), "Esc drops the points first");
    assert!(app.escape_model_tool() && app.modeller.tool.is_none(), "then the tool");
}

#[test]
fn enter_finishes_a_wall_chain_without_placing_an_extra_segment() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    let _ = app.update(Message::MeasureFinish);
    assert!(app.modeller.tool.is_none() && app.modeller.points.is_empty());
    click(&mut app, 7.0, 2.0);
    assert_eq!(app.modeller.model.len(), 1);
}

#[test]
fn clicks_near_an_end_snap_to_it_and_nearly_straight_lines_straighten() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.15);
    let Shape::Linear(l) = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert_eq!((l.end - l.start).truncate(), DVec2::new(6.0, 0.0), "in line with the first point");
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    // 0.4 m off the beam's end is 4 px on screen: it snaps
    click(&mut app, 6.3, 0.2);
    let column = app.modeller.model.iter().find(|e| e.class() == "IfcColumn").expect("a column");
    let Shape::Linear(c) = column.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert_eq!(c.start.truncate(), DVec2::new(6.0, 0.0));
    // the beam's end on the column's side: joined, the column running through
    let join = app.modeller.model.iter().find_map(|e| match &e.shape {
        Shape::Connection(j) => Some(j.clone()),
        _ => None,
    });
    assert!(join.is_some_and(|j| j.kind == ConnectionKind::Butt && j.primary == column.id));
}

#[test]
fn every_tool_places_its_base_element() {
    let mut app = modelling();
    for (i, tool) in ModelTool::ALL.into_iter().chain(ModelTool::LINEAR.map(|p| ModelTool::Linear(p.kind))).enumerate() {
        app.set_model_tool(Some((tool, "E")));
        let y = 10.0 * i as f64;
        click(&mut app, 0.0, y);
        if tool.clicks() == 2 {
            click(&mut app, 6.0, y + 3.0);
        }
        app.set_model_tool(None);
    }
    let bases: std::collections::HashSet<_> = app.modeller.model.iter().map(|e| e.base()).collect();
    assert_eq!(bases.len(), 4, "point, linear, planar, system");
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
}

#[test]
fn two_selected_members_join_and_delete_takes_the_joint_along() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    click(&mut app, 4.0, 3.0);
    app.set_model_tool(None);
    let ids: Vec<u64> = app.modeller.model.iter().map(|e| e.id.0).collect();
    let scene = app.model.clone().unwrap();
    for id in &ids {
        let shown = scene.element_with_key(crate::model::ElementKey { model: if app.models.len() == 1 { 0 } else { (app.models.len() - 1) as u32 }, source: *id }).unwrap();
        app.sel.toggle(Pickable::Element(shown));
    }
    app.connect_selected(ConnectionKind::Mitre, "Joint");
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    assert_eq!(app.modeller.model.len(), 3);
    // select the first beam again and delete it: its joint goes with it
    let scene = app.model.clone().unwrap();
    let shown = scene.element_with_key(crate::model::ElementKey { model: if app.models.len() == 1 { 0 } else { (app.models.len() - 1) as u32 }, source: ids[0] }).unwrap();
    app.sel.set(Some(Pickable::Element(shown)));
    assert!(app.delete_modelled());
    assert_eq!(app.modeller.model.len(), 1);
}

#[test]
fn the_first_selected_element_cuts_the_second() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    click(&mut app, 3.0, -2.0);
    click(&mut app, 3.0, 2.0);
    app.set_model_tool(None);
    let (wall, beam) = (ElementId(1), ElementId(2));
    let before = app.modeller.model.evaluate(wall).unwrap()[0].solid.volume();
    app.select_modelled(beam);
    let scene = app.model.clone().unwrap();
    let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: wall.0 }).unwrap();
    app.sel.toggle(Pickable::Element(shown));
    assert_eq!(app.selected_bodies(), 2);
    app.connect_selected(ConnectionKind::Cut, "Cut-out");
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let after = app.modeller.model.evaluate(wall).unwrap()[0].solid.volume();
    assert!((before - after - 0.2 * 0.4 * 0.2).abs() < 1e-9, "the beam's section through the wall: {before} - {after}");
}

#[test]
fn a_pile_cap_sawed_by_a_beam_is_whole_again_when_it_is_joined_again() {
    let mut app = modelling();
    let member = |a: [f64; 3], b: [f64; 3], side: f64| Shape::Linear(bim_core::LinearDef { start: a.into(), end: b.into(), profile: bim_core::ProfileDef::Rectangle { width: side, height: side }, roll: 0.0, role: Default::default() });
    // the cap 1.2 high
    let block = Shape::Linear(bim_core::LinearDef { start: DVec3::new(0.0, 0.0, -1.47), end: DVec3::new(0.0, 0.0, -0.27), profile: bim_core::ProfileDef::Rectangle { width: 2.2, height: 2.2 }, roll: 0.0, role: Default::default() });
    let beam = app.add_element("Beam", None, member([-3.0, 0.0, -0.57], [3.0, 0.0, -0.57], 0.6)).unwrap();
    let cap = app.add_element("Cap", None, block).unwrap();
    let joints: Vec<ElementId> = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).map(|e| e.id).collect();
    for id in joints {
        app.modeller.model.remove(id);
    }
    app.modeller.model.add(Element::in_project(&bim_core::TileGrid::default(), "Old", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, beam, cap)))).unwrap();
    app.show_modelled();
    let volume = |app: &App, id| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let whole = 2.2 * 2.2 * 1.2;
    assert!(volume(&app, cap) < whole - 1.0, "sawed: {}", volume(&app, cap));
    // (as an opened file stands: the step below is its first)
    app.settle_modelled();
    app.select_modelled(cap);
    let _ = app.update(Message::JoinAgain);
    assert!((volume(&app, cap) - whole).abs() < 1e-9 && (volume(&app, beam) - 0.36 * 3.8).abs() < 1e-9, "{} {}", volume(&app, cap), volume(&app, beam));
    let _ = app.update(Message::Undo);
    assert!(volume(&app, cap) < whole - 1.0, "one step back");
}

#[test]
fn beams_drawn_corner_to_corner_are_joined_and_picked_by_their_mark() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    click(&mut app, 4.0, 3.0);
    app.set_model_tool(None);
    let joins: Vec<&Element> = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).collect();
    assert_eq!(joins.len(), 1, "the chained beams meet at a corner");
    let joint = joins[0].id;
    assert!(matches!(&joins[0].shape, Shape::Connection(c) if c.kind == ConnectionKind::Mitre));
    // nothing selected: no mark over the model; a member selected: the mark of its join, at the
    // corner and at the beams' height
    app.sel.clear();
    app.selection_changed();
    assert!(app.join_marks(iced::Color::BLACK, iced::Color::WHITE).is_none());
    let beam = app.modeller.model.iter().find(|e| e.base() == bim_core::BaseKind::Linear).unwrap().id;
    app.select_modelled(beam);
    let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
    assert_eq!(marks.marks.len(), 1);
    assert!((marks.marks[0].1 - Vec3::new(4.0, 0.0, 2.8)).length() < 1e-4, "{}", marks.marks[0].1);
    // a click on the mark picks the join; its kind can then change
    let _ = app.update(Message::PickJoin(joint));
    assert_eq!(app.selected_modelled(), vec![joint]);
    // the end plate on the same two beams changes that join, it adds none
    let scene = app.model.clone().unwrap();
    app.sel.clear();
    for id in [ElementId(1), ElementId(2)] {
        let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: id.0 }).unwrap();
        app.sel.toggle(Pickable::Element(shown));
    }
    app.connect_selected(ConnectionKind::Butt, "Joint");
    let joins: Vec<&Element> = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).collect();
    assert_eq!(joins.len(), 1);
    assert!(matches!(&joins[0].shape, Shape::Connection(c) if c.kind == ConnectionKind::Butt));
}

#[test]
fn the_mark_of_a_join_behind_a_floor_is_left_out_but_for_one_just_under_it() {
    let mut app = modelling();
    // three frames of two beams: on the floor, just under it, far below it, beside each other
    // in plan so that none hides the one under it
    let mut beams = Vec::new();
    for (z, d) in [(4.0, 0.3), (2.7, -0.3), (1.0, 0.0)] {
        let line = |a: DVec3, b: DVec3| Shape::Linear(bim_core::LinearDef { start: a + DVec3::new(d, -d, 0.0), end: b + DVec3::new(d, -d, 0.0), profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.1 }, roll: 0., role: Default::default() });
        let one = app.add_element("Beam", None, line(DVec3::new(1.0, 1.0, z), DVec3::new(4.0, 1.0, z))).unwrap();
        let two = app.add_element("Beam", None, line(DVec3::new(4.0, 1.0, z), DVec3::new(4.0, 4.0, z))).unwrap();
        app.add_element("Joint", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, one, two))).unwrap();
        beams.extend([one, two]);
    }
    let slab = |outline: Vec<glam::DVec2>, holes| Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges: Vec::new(), top: 3.2, role: bim_core::SlabRole::Floor, slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let ring = |lo: f64, hi: f64| vec![glam::DVec2::new(lo, lo), glam::DVec2::new(hi, lo), glam::DVec2::new(hi, hi), glam::DVec2::new(lo, hi)];
    let floor = app.add_element("Slab", None, slab(ring(0.0, 9.0), Vec::new())).unwrap();
    let heights = |app: &mut App| {
        app.select_modelled_all(&beams);
        let mut z: Vec<i32> = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).map_or(Vec::new(), |m| m.marks.iter().map(|m| (m.1.z * 10.0).round() as i32).collect());
        z.sort_unstable();
        // (beams that meet are joined by themselves too)
        z.dedup();
        z
    };
    app.fit();
    // from above, without perspective and with it
    for ortho in [true, false] {
        app.camera.ortho = ortho;
        assert_eq!(heights(&mut app), [27, 40], "{ortho}");
    }
    // hidden, it hides nothing; nor does a wire model
    app.mode = crate::viewport::render::RenderMode::Wireframe;
    assert_eq!(heights(&mut app), [10, 27, 40]);
    app.mode = Default::default();
    // through a hole it is seen
    let mut e = app.modeller.model.get(floor).unwrap().clone();
    e.shape = slab(ring(0.0, 9.0), vec![ring(0.5, 4.5)]);
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    app.camera.ortho = true;
    assert_eq!(heights(&mut app), [10, 27, 40]);
    // a floor of hollow-core slabs hides as a cast one does, and is seen through at its opening
    app.modeller.model.remove(floor);
    let generic = SystemDef { start: glam::DVec2::ZERO, end: glam::DVec2::new(9.0, 0.0), base: 3.2, height: 9.0, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let mut laid = generic.laid(app.library.system_type("system.hollow-core-200").unwrap()).unwrap();
    let slabs = app.add_element("Slab", None, Shape::System(laid.clone())).unwrap();
    assert_eq!(heights(&mut app), [27, 40]);
    // (an opening as wide as the slabs beside it can carry, looked through from right above)
    laid.openings.push(bim_core::Opening { along: 3.55, sill: 0.5, width: 0.9, height: 1.0, framing: None });
    app.camera.pitch = 1.55;
    let mut e = app.modeller.model.get(slabs).unwrap().clone();
    e.shape = Shape::System(laid);
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    assert_eq!(heights(&mut app), [10, 27, 40]);
}

#[test]
fn the_mark_of_a_join_deep_behind_a_wall_is_left_out_from_every_side() {
    let mut app = modelling();
    // pairs of beams along a wall: against its back, 0.5 m and 3.2 m behind its face
    let mut beams = Vec::new();
    for y in [0.0, 0.3, 3.0] {
        let line = |a: f64, b: f64, z: f64| Shape::Linear(bim_core::LinearDef { start: DVec3::new(a, y, 1.5), end: DVec3::new(b, y, z), profile: bim_core::ProfileDef::Rectangle { width: 0.05, height: 0.05 }, roll: 0., role: Default::default() });
        let one = app.add_element("Beam", None, line(1.0, 4.0, 1.5)).unwrap();
        let two = app.add_element("Beam", None, line(4.0, 7.0, 2.5)).unwrap();
        app.add_element("Joint", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, one, two))).unwrap();
        beams.extend([one, two]);
    }
    app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: glam::DVec2::new(0.0, -0.1), end: glam::DVec2::new(8.0, -0.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.select_modelled_all(&beams);
    app.fit();
    let depths = |app: &App| {
        let mut y: Vec<i32> = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).map_or(Vec::new(), |m| m.marks.iter().map(|m| (m.1.y * 10.0).round() as i32).collect());
        y.sort_unstable();
        y.dedup();
        y
    };
    let (front, back) = (-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
    for ortho in [true, false] {
        app.camera.ortho = ortho;
        app.camera.pitch = 0.05;
        // before the wall only what lies against it, turned a little too; behind it everything
        for yaw in [front, front + 0.6] {
            app.camera.yaw = yaw;
            assert_eq!(depths(&app), [0, 3], "{ortho} {yaw}");
        }
        app.camera.yaw = back;
        app.camera.pitch = 0.3;
        assert_eq!(depths(&app), [0, 3, 30], "{ortho}");
    }
}

#[test]
fn two_timber_frames_are_connected_at_their_corner() {
    let mut app = modelling();
    let frame = |a: (f64, f64), b: (f64, f64)| {
        let s = SystemDef { start: glam::DVec2::new(a.0, a.1), end: glam::DVec2::new(b.0, b.1), base: 0.0, height: 2.7, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        Shape::System(s.typed_from(&bim_library::Library::starter(), "system.timber-frame-140").unwrap())
    };
    let long = app.add_element("Frame", None, frame((0.0, 0.0), (4.8, 0.0))).unwrap();
    let short = app.add_element("Frame", None, frame((4.8, 0.0), (4.8, 3.0))).unwrap();
    let through = |app: &App| bim_core::system::corners(&app.modeller.model, app.modeller.model.get(short).unwrap())[0].map(|m| m.through);
    assert_eq!(through(&app), Some(false), "the longer one runs through");
    // the short one picked first: it runs through
    let scene = app.model.clone().unwrap();
    app.sel.clear();
    for id in [short, long] {
        app.sel.toggle(Pickable::Element(scene.element_with_key(crate::model::ElementKey { model: 0, source: id.0 }).unwrap()));
    }
    assert!(app.selected_joinable());
    app.connect_selected(ConnectionKind::Butt, "Connection");
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    assert_eq!(through(&app), Some(true));
    app.select_modelled(long);
    // its mark at the corner, seen from outside, picks it; turned round, the long one runs
    // through again
    (app.camera.yaw, app.camera.pitch) = (-std::f32::consts::FRAC_PI_4, 0.3);
    let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
    assert!((marks.marks[0].1 - Vec3::new(4.8, 0.0, 1.35)).length() < 1e-4, "{}", marks.marks[0].1);
    let _ = app.update(Message::PickJoin(marks.marks[0].0));
    let _ = app.update(Message::SwapJoin);
    assert_eq!(through(&app), Some(false));
    // apart: no corner
    let _ = app.update(Message::JoinKind(ConnectionKind::Apart));
    assert_eq!(through(&app), None);
    // a frame and a beam are not joined
    app.sel.clear();
    assert!(!app.selected_joinable());
}

#[test]
fn a_saved_project_opens_again_as_one_model_under_its_name() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    app.set_model_tool(None);
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    // the project, not an empty file with a model beside it
    assert_eq!(back.models.len(), 1);
    assert_eq!(back.modeller.model.len(), 1);
    let shown = back.model.clone().unwrap();
    assert_eq!(shown.path.file_name().and_then(|n| n.to_str()), Some("house.ifcx"));
    assert!(back.title().starts_with("house.ifcx"), "{}", back.title());
    // and it stays so after a change
    back.set_model_tool(Some((ModelTool::Wall, "Wall")));
    back.viewport_size = (1000.0, 800.0);
    let again = back.modeller.model.iter().next().unwrap().shape.clone();
    let _ = back.add_element("Wall", None, again);
    assert_eq!(back.models.len(), 1);
    assert_eq!(back.model.as_ref().unwrap().path.file_name().and_then(|n| n.to_str()), Some("house.ifcx"));
}

#[test]
fn a_refusal_is_kept_to_show() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 1.0, 1.0);
    click(&mut app, 1.0, 1.0);
    assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
    assert!(app.modeller.model.is_empty());
}

#[test]
fn modelled_elements_show_their_definition_as_properties() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    let scene = app.model.clone().unwrap();
    let id = scene.layers.iter().flat_map(|l| &l.elements).next().unwrap().0;
    let props: std::collections::HashMap<String, String> = scene.element_props(id).into_iter().collect();
    assert_eq!(props["class"], "IfcWall");
    assert_eq!(props["Length"], "5.000 m");
    assert_eq!(props["Base element"], "Planar");
    assert_eq!(props["Volume"], "3.000 m³");
}
