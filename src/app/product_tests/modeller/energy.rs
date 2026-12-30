//! The energy model of the rooms, held against a small building worked out by hand.

use super::modeller_lib::modelling;
use crate::app::{App, Message};
use crate::remote::RemoteExt as _;
use bim_core::element::{PlanarForm, SlabRole, Slope};
use bim_core::{BuildUpDef, ElementId, LayerDef, OpeningKind, PlanarDef, PointDef, Shape};
use bim_library::physics::Physics;
use glam::{DVec2, DVec3};
use suite_modeller::energy::{Beyond, FaceKind, Missing};
use suite_modeller::spaces::SpaceField;
use suite_modeller::*;

const HIGH: f64 = 2.6;

/// Two rooms of 4 by 3 m inside, side by side, of walls 0.3 m thick: outside 0.1 m of a stone that
/// conducts 1.0 W/(mK), then 0.2 m of insulation that conducts 0.04.
fn two_rooms() -> (App, Vec<String>) {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let keys: Vec<String> = [bim_library::HatchKind::Brick, bim_library::HatchKind::Insulation].iter().map(|h| app.library.materials.iter().find(|m| m.hatch == *h).unwrap().key.clone()).collect();
    let origin = || bim_library::aspect::Origin { source: "a test".into(), date: "2026-12-30".into(), region: None };
    for (key, conducts) in keys.iter().zip([1.0, 0.04]) {
        app.library.set_physics(key, &Physics { conductivity: Some(conducts), ..Physics::default() }, origin()).unwrap();
    }
    let layers = |thick: [f64; 2]| Some(BuildUpDef { id: "test".into(), layers: keys.iter().zip(thick).map(|(m, t)| LayerDef { material: m.clone(), thickness: t, cavity: false }).collect() });
    let half = 0.15;
    let (x, y) = ([-half, 4.0 + half, 8.0 + 3.0 * half], [-half, 3.0 + half]);
    // (the layers start at the right hand of the way a wall runs: clockwise round the building)
    let mut wall = |a: [f64; 2], b: [f64; 2]| {
        let form = PlanarForm::Wall { start: DVec2::from(a), end: DVec2::from(b), base: 0.0, height: HIGH };
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: layers([0.1, 0.2]) })).unwrap()
    };
    wall([x[0], y[0]], [x[2], y[0]]);
    wall([x[2], y[0]], [x[2], y[1]]);
    wall([x[2], y[1]], [x[0], y[1]]);
    wall([x[0], y[1]], [x[0], y[0]]);
    wall([x[1], y[0]], [x[1], y[1]]);
    let mut slab = |top: f64, role, slope| {
        let outline = [(-1.0, -1.0), (10.0, -1.0), (10.0, 4.0), (-1.0, 4.0)].map(DVec2::from).to_vec();
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role, slope };
        app.add_element("Slab", None, Shape::Planar(PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: layers([0.1, 0.2]) })).unwrap()
    };
    slab(0.0, SlabRole::Floor, None);
    slab(HIGH + 0.3, SlabRole::Roof, None);
    app.show_modelled();
    let _ = app.update(Message::GroundHeight("0".into()));
    (app, keys)
}

fn window(app: &mut App, at: [f64; 3]) -> ElementId {
    let id = app.add_element("Window", None, Shape::Point(PointDef { at: DVec3::from(at), rotation: 0.0, size: DVec3::new(1.2, 0.1, 1.5), opening: Some(OpeningKind::Window), mirrored: false, role: Default::default() })).unwrap();
    app.show_modelled();
    id
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3 * b.abs().max(1.0)
}

#[test]
fn a_building_loses_what_it_does_by_hand() {
    let (mut app, _) = two_rooms();
    let id = window(&mut app, [2.0, -0.15, 0.9]);
    let ty = app.library.object_types.iter().find(|t| t.group == bim_library::object::ObjectGroup::Window).expect("a type of window").id.clone();
    let e = app.modeller.model.get(id).unwrap().clone();
    app.modeller.model.replace(bim_core::Element { object_type: Some(ty.clone()), ..e }).unwrap();
    let model = app.energy_model();
    assert_eq!(model.rooms.len(), 2);
    assert!(model.missing.iter().any(|m| matches!(m, Missing::Transmittance(_))), "{:?}", model.missing);
    // said on its type, as IFC names it
    let set = |rows: &[(&str, &str)]| bim_library::sets::PropertySet { name: "Pset_WindowCommon".into(), properties: rows.iter().map(|(n, v)| bim_library::sets::Property { name: (*n).into(), value: (*v).into() }).collect() };
    app.library.set_property_sets(&bim_library::object::path(&ty), &[set(&[("ThermalTransmittance", "1,1 W/(m²K)"), ("SolarHeatGainTransmittance", "0.6")])]).unwrap();
    for k in 0..2 {
        app.select_space(k);
        let _ = app.update(Message::SpaceSaid(SpaceField::Temperature, "20".into()));
        let _ = app.update(Message::SpaceSaidDone);
    }
    let model = app.energy_model();
    assert_eq!(model.missing.iter().collect::<Vec<_>>(), [&Missing::North]);

    // by hand: R = 0.1/1.0 + 0.2/0.04 = 5.1; with the air at the surfaces
    let (wall, roof, floor, inner) = (1.0 / (5.1 + 0.17), 1.0 / (5.1 + 0.14), 1.0 / (5.1 + 0.17), 1.0 / (5.1 + 0.26));
    let glass = 1.2 * 1.5;
    let k = model.rooms.iter().position(|r| r.faces.iter().any(|f| f.kind == FaceKind::Window)).unwrap();
    let outside = |glass: f64| ((4.0 + 4.0 + 3.0) * HIGH - glass) * wall + 12.0 * roof + glass * 1.1;
    for (at, glass) in [(k, glass), (1 - k, 0.0)] {
        let loss = model.loss(at);
        assert!(near(loss["exterior"], outside(glass)), "{loss:?} {}", outside(glass));
        assert!(near(loss["ground"], 12.0 * floor) && near(loss["adjacent_room"], 3.0 * HIGH * inner), "{loss:?}");
    }
    // the wall between them is one, the same from both sides
    let between: Vec<_> = model.rooms.iter().flat_map(|r| r.faces.iter().filter(|f| matches!(f.beyond, Beyond::Room(..)))).collect();
    assert_eq!(between.len(), 2);
    assert_eq!((between[0].element, between[0].transmittance), (between[1].element, between[1].transmittance));
    assert!(near(between[0].area, between[1].area));
    // the ground floor: 24 m² with 22 m of wall to the outside, on the ground
    let grounded: Vec<f64> = model.rooms.iter().flat_map(|r| &r.faces).filter_map(|f| f.in_ground).collect();
    let by_hand = suite_modeller::energy::in_ground(true, floor + 0.1, 2.0 * 24.0 / 22.0, 0.0);
    assert!(grounded.len() == 2 && grounded.iter().all(|u| near(*u, by_hand)) && by_hand < floor + 0.1, "{grounded:?} {by_hand}");
    // the layers run from inside the room out
    let of = |f: &suite_modeller::energy::Face| model.constructions[f.construction.unwrap()].layers.iter().map(|l| l.thickness).collect::<Vec<_>>();
    let outer: Vec<_> = model.rooms[k].faces.iter().filter(|f| f.kind == FaceKind::Wall && f.beyond == Beyond::Outside).map(of).collect();
    assert_eq!(outer, vec![vec![0.2, 0.1]; 3]);
    let glass = model.rooms[k].faces.iter().find(|f| f.kind == FaceKind::Window).unwrap();
    assert_eq!((glass.transmittance, glass.solar, glass.azimuth), (Some(1.1), Some(0.6), None), "north is not said");

    // a room that is not heated: what lies between is lost to it, from the heated side
    app.select_space(1 - k);
    let _ = app.update(Message::SpaceHeated(false));
    let loss = app.energy_model().loss(k);
    assert!(near(loss["unheated_space"], 3.0 * HIGH * inner) && !loss.contains_key("adjacent_room"), "{loss:?}");
    app.undo_step();
    assert!(app.energy_model().loss(k).contains_key("adjacent_room"), "one step to take back");
}

#[test]
fn what_the_model_does_not_say_is_named_and_never_filled_in() {
    let (mut app, keys) = two_rooms();
    let name = app.library.material(&keys[1]).unwrap().name(bim_library::Lang::En).to_string();
    let dutch = app.library.material(&keys[1]).unwrap().name(bim_library::Lang::Nl).to_string();
    app.library.set_physics(&keys[1], &Physics::default(), bim_library::aspect::Origin { source: "a test".into(), date: "2026-12-30".into(), region: None }).unwrap();
    let model = app.energy_model();
    assert!(!model.complete());
    assert!(model.missing.iter().any(|m| matches!(m, Missing::Conductivity(of) if *of == name || *of == dutch)), "{:?}", model.missing);
    assert_eq!(model.missing.iter().filter(|m| matches!(m, Missing::Temperature(_))).count(), 2);
    assert!(model.rooms[0].faces.iter().all(|f| f.transmittance.is_none()));
    // in the file such a surface says so in its name
    let file: serde_json::Value = serde_json::from_str(&app.energy_text(&model, "house")).unwrap();
    let nodes = file["data"].as_array().unwrap();
    let faces: Vec<_> = nodes.iter().filter(|n| !n["attributes"]["openaec::heatloss::element"].is_null()).collect();
    assert_eq!(faces.len(), model.rooms.iter().map(|r| r.faces.len()).sum::<usize>());
    assert!(faces.iter().all(|n| n["attributes"]["openaec::heatloss::element"]["u_value"] == 0.0 && n["attributes"]["bsi::ifc::prop::Name"].as_str().unwrap().contains('(') && n["attributes"]["openaec::obs::energySurface"]["transmittance"].is_null()));
    assert_eq!(nodes[0]["attributes"]["openaec::obs::energyModel"]["complete"], false);
    // without a roof the rooms are open above
    let roof = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { role: SlabRole::Roof, .. }, .. }))).unwrap().id;
    app.modeller.model.remove(roof);
    app.show_modelled();
    assert_eq!(app.energy_model().missing.iter().filter(|m| matches!(m, Missing::Cover { over: true, .. })).count(), 2);
}

#[test]
fn a_surface_looks_where_it_does_from_true_north() {
    let (mut app, _) = two_rooms();
    let roof = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { role: SlabRole::Roof, .. }, .. }))).unwrap().clone();
    let Shape::Planar(mut p) = roof.shape.clone() else { unreachable!() };
    if let PlanarForm::Slab { slope, .. } = &mut p.form {
        // it rises from the south to the north
        *slope = Some(Slope { edge: 0, angle: 30.0_f64.to_radians() });
    }
    app.modeller.model.replace(bim_core::Element { shape: Shape::Planar(p), ..roof }).unwrap();
    app.show_modelled();
    let mut model = (*app.models[0].model).clone();
    model.project.info.push(("IFC true north (degrees)".into(), "0".into()));
    app.models[0].model = std::sync::Arc::new(model);
    let found = app.energy_model();
    assert!(!found.missing.contains(&Missing::North));
    let mut ways: Vec<i64> = found.rooms.iter().flat_map(|r| &r.faces).filter(|f| f.kind == FaceKind::Wall && f.beyond == Beyond::Outside).map(|f| f.azimuth.unwrap().round() as i64 % 360).collect();
    ways.sort_unstable();
    assert_eq!(ways, [0, 0, 90, 180, 180, 270]);
    let over = found.rooms[0].faces.iter().find(|f| f.kind == FaceKind::Ceiling).unwrap();
    assert!((over.tilt - 30.0).abs() < 1e-6 && over.azimuth.unwrap().round() == 180.0, "{over:?}");
    assert!((over.area - 12.0 / 30.0_f64.to_radians().cos()).abs() < 0.05, "along its slope");
}

#[test]
fn the_command_gives_the_figures_and_writes_the_file() {
    let (mut app, _) = two_rooms();
    let answer = app.command("energy_model", &serde_json::json!({ "language": "en" })).unwrap();
    assert_eq!((answer["complete"].as_bool(), answer["rooms"].as_array().map(Vec::len)), (Some(false), Some(2)));
    assert!(answer["missing"].as_array().unwrap().iter().any(|m| m == "Where north is"), "{answer}");
    let file = std::env::temp_dir().join(format!("o3v-energy-{}.ifcx", std::process::id()));
    let _ = std::fs::remove_file(&file);
    app.command("energy_model", &serde_json::json!({ "path": file })).unwrap();
    assert!(app.command("energy_model", &serde_json::json!({ "path": file })).unwrap_err().contains("overwrite"));
    assert!(app.command("energy_model", &serde_json::json!({ "path": file.with_extension("json") })).is_err());
    // every place it points at is there, and every room has what a reader of it asks
    let said: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let nodes = said["data"].as_array().unwrap();
    let paths: std::collections::HashSet<&str> = nodes.iter().map(|n| n["path"].as_str().unwrap()).collect();
    assert_eq!(paths.len(), nodes.len(), "each path once");
    for n in nodes {
        assert!(n["children"].as_object().into_iter().flatten().all(|(_, p)| paths.contains(p.as_str().unwrap())));
        let element = &n["attributes"]["openaec::heatloss::element"];
        for of in ["adjacent_room_id", "project_construction_id"] {
            assert!(element[of].as_str().is_none_or(|p| paths.contains(p)), "{element}");
        }
    }
    let defined = said["schemas"].as_object().unwrap();
    let own = |k: &String| k.starts_with("openaec::heatloss::") || k.starts_with("openaec::obs::");
    assert!(nodes.iter().flat_map(|n| n["attributes"].as_object().unwrap().keys()).filter(|k| own(k)).all(|k| defined.contains_key(k)));
    // where another program is to be tried on it
    if let Some(keep) = std::env::var_os("O3V_KEEP_ENERGY") {
        std::fs::copy(&file, keep).unwrap();
    }
    let _ = std::fs::remove_file(&file);
}

/// One room of walls of a framed type, every material of them conducting.
fn framed(id: &str) -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    for (key, conducts) in [("timber", 0.13), ("mineral-wool", 0.035), ("insulation-pir", 0.022), ("plywood", 0.17), ("gypsum-board", 0.25), ("steel", 50.0)] {
        if app.library.material(key).is_some() {
            app.library.set_physics(key, &Physics { conductivity: Some(conducts), ..Physics::default() }, bim_library::aspect::Origin { source: "a test".into(), date: "2026-12-30".into(), region: None }).unwrap();
        }
    }
    let at = [(0.0, 0.0), (0.0, 4.0), (6.0, 4.0), (6.0, 0.0)].map(DVec2::from);
    for k in 0..4 {
        let system = bim_core::SystemDef { grid: None, start: at[k], end: at[(k + 1) % 4], base: 0.0, height: HIGH, spacing: DVec2::splat(0.6), member: DVec2::new(0.038, 0.14), panel: 0.14, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
        app.add_element("Frame", None, Shape::System(system.typed_from(&app.library, id).unwrap())).unwrap();
    }
    app.show_modelled();
    app
}

#[test]
fn a_timber_frame_counts_its_studs_plates_and_all() {
    let app = framed("system.timber-frame-140");
    let model = app.energy_model();
    assert!(!model.missing.iter().any(|m| matches!(m, Missing::Conductivity(_) | Missing::Layers(_) | Missing::Bridged(_))), "{:?}", model.missing);
    let walls: Vec<_> = model.rooms[0].faces.iter().filter(|f| f.kind == FaceKind::Wall).collect();
    assert_eq!(walls.len(), 4);
    for wall in walls {
        let layers = &model.constructions[wall.construction.unwrap()].layers;
        // from inside: gypsum, the battens of the service zone, a foil, plywood, the frame, a foil
        assert_eq!(layers.iter().map(|l| (l.thickness * 1e4).round()).collect::<Vec<_>>(), [125.0, 450.0, 2.0, 180.0, 1400.0, 5.0]);
        let part = |k: usize| layers[k].stud.as_ref().unwrap().part;
        let (battens, studs) = (part(1), part(4));
        // more than one stud in 600 mm: the plates, and the studs at the ends
        assert!(studs > 0.038 / 0.6 && studs < 0.25 && battens > 0.045 / 0.6 && battens < 0.35, "{studs} {battens}");
        // the two limits by hand
        let (inside, wood) = (0.0125 / 0.25 + 0.018 / 0.17 + 0.17, [0.045 / 0.13, 0.14 / 0.13]);
        let wool = [0.045 / 0.035, 0.14 / 0.035];
        let way = |a: f64, b: f64| 1.0 / (inside + a + b);
        let upper = 1.0 / (battens * (studs * way(wood[0], wood[1]) + (1.0 - studs) * way(wood[0], wool[1])) + (1.0 - battens) * (studs * way(wool[0], wood[1]) + (1.0 - studs) * way(wool[0], wool[1])));
        let lower = inside + 1.0 / (battens / wood[0] + (1.0 - battens) / wool[0]) + 1.0 / (studs / wood[1] + (1.0 - studs) / wool[1]);
        assert!(near(wall.transmittance.unwrap(), 2.0 / (upper + lower)), "{:?} {upper} {lower}", wall.transmittance);
    }
}

#[test]
fn cladding_on_battens_does_not_insulate_and_studs_of_steel_ask_for_a_figure() {
    // behind the boards the air moves: the wall is the frame alone, as still outside as inside
    let (bare, clad) = (framed("system.timber-frame-140").energy_model(), framed("system.timber-frame-140-clad").energy_model());
    let wall = |m: &suite_modeller::energy::EnergyModel| m.rooms[0].faces.iter().find(|f| f.kind == FaceKind::Wall).unwrap().clone();
    assert!(clad.tiles && !bare.tiles);
    assert!((wall(&clad).surfaces - 0.26).abs() < 1e-9 && (wall(&bare).surfaces - 0.17).abs() < 1e-9);
    assert!((wall(&clad).resistance.unwrap() - wall(&bare).resistance.unwrap()).abs() < 0.03, "{:?} {:?}", wall(&clad), wall(&bare));

    let library = bim_library::Library::starter();
    let steel = library.system_types.iter().find(|t| t.members.gauge.is_some() && t.lying.is_none() && t.panels.material == "mineral-wool").expect("a frame of steel").id.clone();
    let mut app = framed(&steel);
    let model = app.energy_model();
    assert!(model.missing.iter().any(|m| matches!(m, Missing::Bridged(_))), "{steel}: {:?}", model.missing);
    assert!(wall(&model).transmittance.is_none());
    // said on the type it is known
    let set = bim_library::sets::PropertySet { name: "Pset_WallCommon".into(), properties: vec![bim_library::sets::Property { name: "ThermalTransmittance".into(), value: "0.35".into() }] };
    app.library.set_property_sets(&bim_library::ifcx::system_type_path(&steel), &[set]).unwrap();
    let model = app.energy_model();
    assert_eq!(wall(&model).transmittance, Some(0.35));
    assert!(!model.missing.iter().any(|m| matches!(m, Missing::Bridged(_) | Missing::Conductivity(_))), "{:?}", model.missing);
}

#[test]
fn a_click_on_the_name_of_a_room_selects_it() {
    use crate::app::drawings::marks::MarkPick;
    let (mut app, _) = two_rooms();
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    app.tag_plans();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let texts: Vec<String> = app.document.view_tags(&plan).iter().map(|n| n.text.clone()).collect();
    assert_eq!(texts.len(), 4, "{texts:?}");
    let p = crate::theme::ThemeKind::Light.palette();
    // its name and its area both do, and the text stays picked: it can be dragged
    for k in 0..4 {
        let _ = app.update(Message::PickMark(Some(MarkPick::Note(k))));
        let room = app.selected_space().expect("the room");
        assert_eq!(app.spaces()[room].name, texts[k / 2 * 2]);
        assert_eq!(app.mark_pick, Some(MarkPick::Note(k)));
        assert!(app.space_properties(p, openaec_ui::Language::English).is_some());
        // and a room has no type to choose
        assert!(app.type_selector(p, openaec_ui::Language::English).is_none());
    }
    // a text put there by hand is no name of a room
    app.document.add_note(&plan, [1.0, 1.0], &texts[0]);
    let _ = app.update(Message::PickMark(Some(MarkPick::Note(0))));
    assert_eq!(app.selected_space(), None);
}
