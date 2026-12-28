//! What the air terminals bring into the rooms they are in and take out of them.

use super::modeller_lib::{click, modelling};
use crate::app::{App, Message};
use bim_core::{Element, ElementId, LinearDef, LinearRole, PointDef, PointRole, ProfileDef, Service, Shape};
use glam::DVec3;
use suite_modeller::spaces::{AirNeeded, AirWay, RoomAir, SPACE_LAYER};
use suite_modeller::*;

/// A room of 5.8 by 3.8 m between its walls, and what puts an air terminal somewhere.
fn room() -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    app
}

fn grille(app: &mut App, at: [f64; 3], service: Option<Service>, flow: Option<f64>) -> ElementId {
    let shape = Shape::Point(PointDef { at: at.into(), rotation: 0.0, size: DVec3::new(0.3, 0.3, 0.1), opening: None, mirrored: false, role: PointRole::AirTerminal });
    let id = app.add_element_served("Grille", None, None, service, shape).unwrap();
    let e = app.modeller.model.get(id).unwrap().clone();
    app.modeller.model.replace(Element { flow, ..e }).unwrap();
    app.show_modelled();
    id
}

/// What the room says in the model shown.
fn told(app: &App, key: &str) -> Option<String> {
    let scene = app.model.as_ref().unwrap();
    let layer = scene.layers.iter().find(|l| l.name == SPACE_LAYER).expect("a layer of spaces");
    scene.element_props(layer.elements[0].0).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

#[test]
fn a_room_says_what_its_air_terminals_bring_in_and_take_out() {
    let mut app = room();
    assert_eq!((app.spaces()[0].air, told(&app, "Supply air")), (None, None), "nothing is said of a room without air");
    // two that bring in, one that takes out; one outside, one a storey down, one that says nothing
    grille(&mut app, [1.0, 1.0, 2.6], Some(Service::SupplyAir), Some(75.0));
    let second = grille(&mut app, [4.0, 1.0, 2.6], Some(Service::SupplyAir), Some(90.0));
    grille(&mut app, [3.0, 3.0, 2.6], Some(Service::ExhaustAir), Some(115.2));
    grille(&mut app, [9.0, 1.0, 2.6], Some(Service::SupplyAir), Some(500.0));
    grille(&mut app, [2.0, 2.0, -0.4], Some(Service::SupplyAir), Some(500.0));
    grille(&mut app, [2.0, 3.0, 2.6], Some(Service::SupplyAir), None);
    assert_eq!(app.spaces()[0].air, Some(RoomAir { supplied: 165.0, extracted: 115.2 }));
    // 165 m³/h over 5.8 x 3.8 = 22.04 m² is 7.486 m³/h on each
    let said = ["Supply air", "Extract air", "Air balance", "Air by area"].map(|key| told(&app, key).unwrap_or_default());
    assert_eq!(said, ["165 m³/h", "115.2 m³/h", "49.8 m³/h", "7.49 m³/h per m²"]);
    // it follows a terminal that goes, in the same step
    app.keep_model_history();
    app.select_modelled(second);
    let _ = app.update(Message::DeletePicked);
    assert!(app.modeller.model.get(second).is_none());
    assert_eq!((told(&app, "Supply air").as_deref(), told(&app, "Air balance").as_deref()), (Some("75 m³/h"), Some("-40.2 m³/h")));
    let _ = app.update(Message::Undo);
    assert_eq!(told(&app, "Supply air").as_deref(), Some("165 m³/h"));
}

#[test]
fn a_room_says_the_air_it_needs_and_what_its_terminals_leave_short() {
    let mut app = room();
    grille(&mut app, [1.0, 1.0, 2.6], Some(Service::SupplyAir), Some(75.0));
    app.keep_model_history();
    app.select_space(0);
    assert!(app.space_properties(app.theme.palette(), openaec_ui::Language::English).is_some());
    let _ = app.update(Message::SpaceAir(AirWay::In, "100".into()));
    let _ = app.update(Message::SpaceAirDone);
    assert_eq!(app.selected_space(), Some(0), "it stays selected");
    let _ = app.update(Message::SpaceAir(AirWay::Out, "50".into()));
    let _ = app.update(Message::SpaceAirDone);
    let said = |app: &App| ["Supply air needed", "Supply air short", "Extract air needed", "Extract air short"].map(|key| told(app, key));
    assert_eq!(said(&app), ["100 m³/h", "25 m³/h", "50 m³/h", "50 m³/h"].map(|v| Some(v.to_string())));
    // it keeps its number for a name, and what it needs stays when it gets one
    assert_eq!(app.spaces()[0].name, "Space 1");
    app.name_space(0, "Kitchen");
    app.name_space(0, "");
    assert_eq!((app.spaces()[0].name.as_str(), app.spaces()[0].needs.supply), ("Space 1", Some(100.0)));
    // each is one step, and a terminal more makes up for it
    let _ = app.update(Message::Undo);
    assert_eq!(app.spaces()[0].needs, AirNeeded { supply: Some(100.0), extract: None });
    grille(&mut app, [4.0, 1.0, 2.6], Some(Service::SupplyAir), Some(25.0));
    assert_eq!(said(&app)[1], None);
}

#[test]
fn the_rooms_of_a_zone_are_weighed_together() {
    use suite_modeller::spaces::SpaceField;
    let mut app = room();
    // a second room beside the first
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for (x, y) in [(6.0, 0.0), (10.0, 0.0), (10.0, 4.0), (6.0, 4.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    assert_eq!(app.spaces().len(), 2);
    // what is around the first: three sides outside, one to the other room, each over 2.6 m
    let sides = ["Walls to outside", "Walls to other spaces", "Openings to outside"].map(|key| told(&app, key));
    assert_eq!(sides, [Some(format!("{:.2} m²", (5.8 * 2.0 + 3.8) * 2.6)), Some(format!("{:.2} m²", 3.8 * 2.6)), None]);
    // and what another program asks of it: which wall it is, and what is behind it
    let rooms = app.rooms_said();
    assert_eq!(rooms.as_array().map(Vec::len), Some(2));
    let walls = rooms[0]["walls"].as_array().unwrap();
    let shared: Vec<_> = walls.iter().filter(|w| !w["beyond"].is_null()).collect();
    assert_eq!((walls.len(), shared.len()), (4, 1), "{walls:?}");
    assert_eq!((&shared[0]["beyond"], shared[0]["wall"].as_f64()), (&rooms[1]["id"], Some(9.88)));
    let other = rooms[1]["walls"].as_array().unwrap().iter().find(|w| !w["beyond"].is_null()).unwrap();
    assert_eq!((&other["element"], &other["beyond"]), (&shared[0]["element"], &rooms[0]["id"]), "the same wall from the other side");
    // nothing lies over it yet; a roof over one half that rises, and one over the other half
    assert_eq!((&rooms[0]["ceiling"][0]["element"], &rooms[0]["ceiling"][0]["area"]), (&serde_json::Value::Null, &rooms[0]["area"]));
    let roof = |x0: f64, x1: f64, slope| {
        let outline = [(x0, -1.0), (x1, -1.0), (x1, 5.0), (x0, 5.0)].map(|(x, y)| glam::DVec2::new(x, y)).to_vec();
        let form = bim_core::element::PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::element::SlabRole::Roof, slope };
        Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })
    };
    let steep = app.add_element("R", None, roof(-1.0, 3.0, Some(bim_core::element::Slope { edge: 0, angle: 30.0_f64.to_radians() }))).unwrap();
    let flat = app.add_element("R", None, roof(3.0, 7.0, None)).unwrap();
    let ceiling = app.rooms_said()[0]["ceiling"].clone();
    let part = |id: bim_core::ElementId| ceiling.as_array().unwrap().iter().find(|c| c["element"] == id.0).map(|c| [c["area"].as_f64().unwrap(), c["slope"].as_f64().unwrap()]).unwrap();
    let half = rooms[0]["area"].as_f64().unwrap() / 2.0;
    let near = |a: f64, b: f64| (a - b).abs() < 0.06 * b.max(0.01);
    assert!(near(part(steep)[0], half / 30.0_f64.to_radians().cos()) && (part(steep)[1] - 30.0).abs() < 1e-3, "{ceiling}");
    assert!(near(part(flat)[0], half) && part(flat)[1] == 0.0, "{ceiling}");
    for id in [steep, flat] {
        app.modeller.model.remove(id);
    }
    grille(&mut app, [1.0, 1.0, 2.6], Some(Service::SupplyAir), Some(75.0));
    grille(&mut app, [8.0, 2.0, 2.6], Some(Service::ExhaustAir), Some(60.0));
    app.keep_model_history();
    for k in [0, 1] {
        app.select_space(k);
        let _ = app.update(Message::SpaceSaid(SpaceField::Zone, "North ".into()));
        let _ = app.update(Message::SpaceSaidDone);
        assert_eq!(app.selected_space(), Some(k), "it stays selected");
    }
    let _ = app.update(Message::SpaceSaid(SpaceField::People, "3".into()));
    let _ = app.update(Message::SpaceSaidDone);
    let said = ["Zone", "Zone supply air", "Zone extract air", "Zone air balance", "Zone occupancy"].map(|key| told(&app, key).unwrap_or_default());
    assert_eq!(said, ["North", "75 m³/h", "60 m³/h", "15 m³/h", "3"]);
    // each is one step
    let _ = app.update(Message::Undo);
    assert_eq!(app.spaces()[1].people, None);
    let _ = app.update(Message::Undo);
    assert_eq!((app.spaces()[1].zone.as_str(), told(&app, "Zone supply air").as_deref(), told(&app, "Zone extract air").as_deref()), ("", Some("75 m³/h"), Some("0 m³/h")));
}

#[test]
fn what_is_typed_of_one_room_after_another_is_a_step_each() {
    let mut app = room();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for (x, y) in [(6.0, 0.0), (10.0, 0.0), (10.0, 4.0), (6.0, 4.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    app.keep_model_history();
    let names = |app: &App| app.spaces().into_iter().map(|s| s.name).collect::<Vec<_>>();
    let before = names(&app);
    // (the name of a room keystroke by keystroke, and nothing pressed when the next is selected)
    for (k, typed) in [(0, ["K", "Ki"]), (1, ["H", "Ha"])] {
        app.select_space(k);
        for typed in typed {
            let _ = app.update(Message::SpaceName(typed.into()));
        }
    }
    assert_eq!(names(&app), ["Ki", "Ha"]);
    let _ = app.update(Message::Undo);
    assert_eq!(names(&app), ["Ki", before[1].as_str()]);
    let _ = app.update(Message::Undo);
    assert_eq!(names(&app), before);
}

#[test]
fn a_terminal_that_says_no_service_brings_what_the_duct_at_it_carries() {
    let mut app = room();
    grille(&mut app, [3.0, 2.0, 2.5], None, Some(50.0));
    assert_eq!(app.spaces()[0].air, None, "it is not known which way its air goes");
    let duct = Shape::Linear(LinearDef { start: DVec3::new(3.0, 2.0, 2.6), end: DVec3::new(3.0, 2.0, 3.6), profile: ProfileDef::Circle { diameter: 0.16 }, roll: 0.0, role: LinearRole::Duct });
    app.add_element_served("Duct", None, None, Some(Service::ReturnAir), duct).unwrap();
    assert_eq!(app.spaces()[0].air, Some(RoomAir { supplied: 0.0, extracted: 50.0 }));
    assert_eq!(told(&app, "Air balance").as_deref(), Some("-50 m³/h"));
}

#[test]
fn a_room_is_as_high_as_what_lies_over_it() {
    use bim_core::{PlanarDef, PlanarForm, SlabRole, Slope};
    use crate::document::metres_text;
    use glam::DVec2;
    let mut app = room();
    app.keep_model_history();
    let said = |app: &App| ["Height", "Volume"].map(|key| told(app, key).unwrap());
    let over = |x: f64, y: f64| [(-1.0, -1.0), (x, -1.0), (x, y), (-1.0, y)].map(|(x, y)| DVec2::new(x, y)).to_vec();
    let slab = |outline: Vec<DVec2>, holes: Vec<Vec<DVec2>>, top: f64, role: SlabRole, slope: Option<Slope>| {
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, top, bulges: Vec::new(), role, slope }, thickness: 0.2, openings: Vec::new(), build_up: None })
    };
    let area = 5.8 * 3.8;
    let high = |height: f64| [metres_text(height, 3), format!("{:.2} m³", area * height)];
    assert_eq!(said(&app), high(2.6), "nothing lies over it: as high as it is taken to be");
    // the floor above, and one on the ground, which is not over it
    app.add_element("Floor", None, slab(over(7.0, 5.0), vec![], 3.4, SlabRole::Floor, None)).unwrap();
    app.add_element("Floor", None, slab(over(7.0, 5.0), vec![], 0.25, SlabRole::Floor, None)).unwrap();
    app.show_modelled();
    assert_eq!(said(&app), high(3.2));
    assert!((app.spaces()[0].height - 3.2).abs() < 1e-9);
    // a ceiling under it
    let ceiling = app.add_element("Ceiling", None, slab(over(7.0, 5.0), vec![], 2.9, SlabRole::Ceiling, None)).unwrap();
    app.show_modelled();
    assert_eq!(said(&app), high(2.7));
    // with a hole over the middle of the room it is open up to the floor above
    let hole = [(2.0, 1.0), (4.0, 1.0), (4.0, 3.0), (2.0, 3.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
    // (its shape is given in the project's own coordinates)
    let e = Element { tile: Default::default(), ..app.modeller.model.get(ceiling).unwrap().clone() };
    app.modeller.model.replace(Element { shape: slab(over(7.0, 5.0), vec![hole], 2.9, SlabRole::Ceiling, None), ..e.clone() }).unwrap();
    app.show_modelled();
    assert_eq!(said(&app), high(3.2));
    // under a slope it is as high as in the middle: 3 m up its foot at y = -1, at 45 degrees
    let slope = Some(Slope { edge: 0, angle: std::f64::consts::FRAC_PI_4 });
    app.modeller.model.replace(Element { shape: slab(over(7.0, 5.0), vec![], 0.0, SlabRole::Roof, slope), ..e }).unwrap();
    app.show_modelled();
    let under = 3.0 - 0.2 * 2f64.sqrt();
    assert!((app.spaces()[0].height - under).abs() < 1e-9, "{} and not {under}", app.spaces()[0].height);
}

#[test]
fn a_space_boundary_makes_two_rooms_of_one_and_is_no_wall() {
    use suite_modeller::placement::PlaceMessage;
    let mut app = room();
    app.keep_model_history();
    let volumes = app.modeller.model.volumes();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    app.place_message(PlaceMessage::Kind(Some("wall.space-boundary-10".into())));
    click(&mut app, 3.0, 0.0);
    click(&mut app, 3.0, 4.0);
    app.set_model_tool(None);
    assert_eq!(app.component_counts(), [("IfcWall", 4), ("IfcVirtualElement", 1)]);
    // each room up to the boundary, which is 10 mm wide
    let areas: Vec<f64> = app.spaces().iter().map(|s| s.area).collect();
    assert!(areas.len() == 2 && areas.iter().all(|a| (a - (3.0 - 0.1 - 0.005) * 3.8).abs() < 1e-6), "{areas:?}");
    // there is no wall between them, the walls are as they were and so is their volume
    assert_eq!(told(&app, "Walls to other spaces"), None);
    assert!((app.modeller.model.volumes().0 - volumes.0).abs() < 1e-9);
    // it is one step to take back and to do again
    let _ = app.update(Message::Undo);
    assert_eq!(app.spaces().len(), 1);
    let _ = app.update(Message::Redo);
    assert_eq!(app.spaces().len(), 2);
    // a plan has a thin dashed line for it from wall to wall, and nothing of it cut
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    app.settle_modelled();
    app.cut_view(&plan);
    let dashes: Vec<_> = app.cuts[plan.as_str()].inked.iter().filter(|i| i.cut && i.ink.width == Some(0.18)).flat_map(|i| i.lines.iter()).copied().collect();
    let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
    assert!(dashes.len() > 5 && dashes.iter().flatten().all(|p| close(p[0], 3.0)), "{dashes:?}");
    assert!(close(dashes[0][0][1], 0.0) && close(dashes[dashes.len() - 1][1][1], 4.0), "{dashes:?}");
    let sides = |p: &[f32; 2]| close(p[0], 2.995) || close(p[0], 3.005);
    assert!(!app.cuts[plan.as_str()].segments.iter().any(|l| l.iter().all(sides)), "it has no sides");
    let ifc = String::from_utf8(crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "rooms.ifc").unwrap()).unwrap();
    assert_eq!(ifc.matches("=IFCVIRTUALELEMENT(").count(), 1);
    // and it is in the file of the project
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "rooms.ifcx").unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains("IfcVirtualElement"));
}

#[test]
fn a_room_says_how_much_of_its_ceiling_and_floor_lies_against_other_rooms() {
    use bim_core::{element::PlanarForm, PlanarDef};
    use glam::DVec2;
    let mut app = room();
    let said = |app: &App, key: &str| {
        let mut all: Vec<String> = app.model.as_ref().unwrap().props.values().filter_map(|p| serde_json::from_str::<serde_json::Value>(p).ok()?[key].as_str().map(str::to_string)).collect();
        all.sort();
        all
    };
    let area = format!("{:.2} m²", 5.8 * 3.8);
    assert_eq!((said(&app, "Ceiling to outside"), said(&app, "Floor to the ground or outside")), (vec![area.clone()], vec![area.clone()]));
    assert!(said(&app, "Ceiling to other spaces").is_empty() && said(&app, "Floor to other spaces").is_empty());
    // two rooms over the left 4 m of it, on a level of their own, with a wall of 0.2 m between them
    let wall = |a: (f64, f64), b: (f64, f64)| {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 3.0, height: 2.8 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    };
    let first = app.document.add_level("First", 3.0).unwrap();
    let first = app.document.levels()[first].path.clone();
    for (a, b) in [((0.0, 0.0), (4.0, 0.0)), ((4.0, 0.0), (4.0, 4.0)), ((4.0, 4.0), (0.0, 4.0)), ((0.0, 4.0), (0.0, 0.0)), ((2.0, 0.0), (2.0, 4.0))] {
        app.add_element("Wall", Some(first.clone()), wall(a, b)).unwrap();
    }
    app.show_modelled();
    assert_eq!(app.spaces().len(), 3);
    // the wall between them is no strip that lies outside, nor is what stands at the edge
    let (under, over) = (format!("{:.2} m²", 4.0 * 3.8), format!("{:.2} m²", 1.8 * 3.8));
    assert_eq!(said(&app, "Ceiling to other spaces"), [under]);
    assert_eq!(said(&app, "Floor to other spaces"), [over.clone(), over.clone()]);
    let mut outside = vec![over.clone(), over, format!("{:.2} m²", (5.8 - 4.0) * 3.8)];
    outside.sort();
    assert_eq!(said(&app, "Ceiling to outside"), outside);
    assert_eq!(said(&app, "Floor to the ground or outside"), [area]);
}

#[test]
fn what_of_a_room_lies_against_the_ground_is_told_apart_from_the_outside() {
    let mut app = room();
    app.settle_modelled();
    let (round, high) = (2.0 * (5.8 + 3.8), 2.6);
    let area = |v: f64| Some(format!("{v:.2} m²"));
    let all = area(round * high);
    let floor = area(5.8 * 3.8);
    assert_eq!((told(&app, "Walls to outside"), told(&app, "Floor to the ground or outside"), told(&app, "Floor to the ground")), (all.clone(), floor.clone(), None));
    assert!(app.rooms_said()[0]["walls"][0]["ground"].is_null() && app.rooms_said()[0]["floor"][0]["ground"].is_null());
    // the ground a metre over the zero: so much of the walls lies in it, and the floor on it
    for typed in ["1", "1,", "1,0"] {
        let _ = app.update(Message::GroundHeight(typed.into()));
    }
    assert_eq!(app.document.ground_height(), Some(1.0));
    assert_eq!((told(&app, "Walls to outside"), told(&app, "Walls to the ground")), (area(round * (high - 1.0)), area(round)));
    assert_eq!((told(&app, "Floor to the ground"), told(&app, "Floor to outside"), told(&app, "Floor to the ground or outside")), (floor.clone(), None, None));
    let rooms = app.rooms_said();
    let sunk: f64 = rooms[0]["walls"].as_array().unwrap().iter().map(|w| w["ground"].as_f64().unwrap()).sum();
    assert!((sunk - round).abs() < 1e-6, "{rooms}");
    assert_eq!((&rooms[0]["floor"][0]["ground"], &rooms[0]["ceiling"][0]["ground"]), (&rooms[0]["floor"][0]["area"], &serde_json::json!(0.0)));
    // it is in the file
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "ground.ifcx").unwrap();
    let loaded = crate::loaders::load_with(&crate::loaders::Source::Bytes { name: "ground.ifcx".into(), data: std::sync::Arc::new(bytes) }, &Default::default()).unwrap();
    assert_eq!(crate::document::Document::from_model(&loaded).ground_height(), Some(1.0));
    // typed in one go it is one step, and what the room says goes back with it
    app.undo_step();
    assert_eq!((app.document.ground_height(), told(&app, "Walls to outside"), told(&app, "Walls to the ground")), (None, all, None));
    assert!(!app.can_undo());
    app.redo_step();
    assert_eq!((app.document.ground_height(), told(&app, "Walls to the ground")), (Some(1.0), area(round)));
    // far under the floor: the air goes under it
    let _ = app.update(Message::GroundHeight("-0,8".into()));
    assert_eq!((told(&app, "Floor to the ground"), told(&app, "Floor to outside"), told(&app, "Walls to the ground")), (None, floor, None));
}

#[test]
fn what_a_room_is_for_says_the_air_it_needs() {
    use suite_modeller::spaces::SpaceField;
    let mut app = room();
    app.keep_model_history();
    app.select_space(0);
    // 22.04 m² at 0.9 dm³/s for each
    let _ = app.update(Message::SpaceUsage("nl.dwelling.living-area"));
    assert_eq!((told(&app, "Supply air needed").as_deref(), told(&app, "Extract air needed"), told(&app, "Air needed by").as_deref()), (Some("71.41 m³/h"), None, Some("Bbl 4.122")));
    // what is typed goes before it; only that is kept, and nothing typed gives it back
    let _ = app.update(Message::SpaceAir(AirWay::In, "90".into()));
    let _ = app.update(Message::SpaceAirDone);
    assert_eq!(told(&app, "Supply air needed").as_deref(), Some("90 m³/h"));
    let _ = app.update(Message::SpaceAir(AirWay::In, "".into()));
    let _ = app.update(Message::SpaceAirDone);
    assert_eq!((told(&app, "Supply air needed").as_deref(), app.modeller.rooms[0].needs), (Some("71.41 m³/h"), AirNeeded::default()));
    // a bathroom has it taken out
    let _ = app.update(Message::SpaceUsage("nl.dwelling.bathroom"));
    assert_eq!((told(&app, "Supply air needed"), told(&app, "Extract air needed").as_deref()), (None, Some("50.4 m³/h")));
    let _ = app.update(Message::Undo);
    assert_eq!(told(&app, "Supply air needed").as_deref(), Some("71.41 m³/h"));
    // an office asks by its people: nothing before they are said
    app.select_space(0);
    let _ = app.update(Message::SpaceUsage("nl.office"));
    assert_eq!((told(&app, "Supply air needed"), told(&app, "Air needed by").as_deref()), (None, Some("Bbl 4.122 (6.5 dm³/s p.p.)")));
    let _ = app.update(Message::SpaceSaid(SpaceField::People, "4".into()));
    let _ = app.update(Message::SpaceSaidDone);
    assert_eq!(told(&app, "Supply air needed").as_deref(), Some("93.6 m³/h"));
    let _ = app.update(Message::SpaceSaid(SpaceField::People, "".into()));
    let _ = app.update(Message::SpaceSaidDone);
    // and it is taken back
    app.select_space(0);
    let _ = app.update(Message::SpaceUsage(""));
    assert!(told(&app, "Supply air needed").is_none() && app.modeller.rooms.is_empty());
}
