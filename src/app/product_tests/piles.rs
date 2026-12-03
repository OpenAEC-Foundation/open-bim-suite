//! Piles and driving zones through the project file: what a saved and reopened model keeps,
//! and what another program reads from it.

use crate::app::ext::*;
use crate::app::App;
use crate::loaders::{load_with, Progress, Source};
use bim_core::pile::{DrivingZone, PileData, ZoneLink};
use bim_core::{Element, LinearDef, ProfileDef, Shape};
use glam::{DVec2, DVec3};
use std::sync::Arc;

fn pile(app: &mut App, level: &str, x: f64) -> bim_core::ElementId {
    let l = LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, -18.93), end: DVec3::new(x, 0.0, -0.93), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 };
    let mut e = Element::in_project(&app.modeller.model.grid, "Pile", Some(level.into()), Shape::Linear(l));
    e.pile = Some(PileData { kind: Some("precast-concrete".into()), ..Default::default() });
    app.modeller.model.add(e).unwrap()
}

#[test]
fn a_zone_with_locked_and_unlocked_piles_is_saved_and_read_back() {
    let mut app = App::default();
    app.new_model("Ground");
    let level = app.document.levels()[0].path.clone();
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(6.0, -1.0), DVec2::new(6.0, 2.0), DVec2::new(-1.0, 2.0)];
    let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: Some("CPT-01".into()) }
        .element(&app.modeller.model.grid, "Zone A", Some(level.clone()), outline, 0.1);
    let zone = app.modeller.model.add(zone).unwrap();
    let (a, b) = (pile(&mut app, &level, 0.0), pile(&mut app, &level, 2.0));
    app.modeller.model.assign_to_zone(a, zone, true).unwrap();
    app.modeller.model.assign_to_zone(b, zone, false).unwrap();
    app.show_modelled();

    let encoded = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "zone.ifcx").unwrap();
    // what another program reads: classes and properties, not only the definition
    let file: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
    let node = |class: &str, name: &str| file["data"].as_array().unwrap().iter().find(|n| n["attributes"]["bsi::ifc::class"]["code"] == class && n["attributes"]["bsi::ifc::prop::Name"] == name)
        .unwrap_or_else(|| panic!("{class} {name}"))["attributes"].clone();
    let z = node("IfcSpatialZone", "Zone A");
    assert_eq!((z["bsi::ifc::prop::Zone type"].as_str(), z["bsi::ifc::prop::Piles"].as_str(), z["bsi::ifc::prop::Piles locked"].as_str()), (Some("Driving zone"), Some("2"), Some("1")));
    assert_eq!(z["bsi::ifc::prop::Tip level"], "-16.000");
    let piles: Vec<_> = file["data"].as_array().unwrap().iter().filter(|n| n["attributes"]["bsi::ifc::class"]["code"] == "IfcPile").collect();
    assert_eq!(piles.len(), 2);
    let locks: Vec<_> = piles.iter().map(|n| n["attributes"]["bsi::ifc::prop::Zone locked"].as_str().unwrap().to_owned()).collect();
    assert!(locks.contains(&"true".into()) && locks.contains(&"false".into()));
    // the locked pile: 15.5 m between head -0.500 and tip -16.000; the other keeps its 18 m
    let pile_of = |lock: &str| piles.iter().find(|n| n["attributes"]["bsi::ifc::prop::Zone locked"] == lock).unwrap()["attributes"].clone();
    assert_eq!((pile_of("true")["bsi::ifc::prop::Head level"].as_str(), pile_of("true")["bsi::ifc::prop::Tip level"].as_str()), (Some("-0.500"), Some("-16.000")));
    assert_eq!((pile_of("false")["bsi::ifc::prop::Head level"].as_str(), pile_of("false")["bsi::ifc::prop::Tip level"].as_str()), (Some("-0.930"), Some("-18.930")));
    assert_eq!(pile_of("true")["bsi::ifc::prop::Driving zone"], "Zone A");

    // opened again it is the same zone and the same piles, locked or not
    let source = Source::Bytes { name: "zone.ifcx".into(), data: Arc::new(encoded) };
    let mut back = App::default();
    back.set_model(Arc::new(load_with(&source, &Progress::default()).unwrap()));
    let m = &back.modeller.model;
    assert_eq!(m.get(zone).unwrap().class(), "IfcSpatialZone");
    assert_eq!(m.get(zone).unwrap().zone, app.modeller.model.get(zone).unwrap().zone);
    assert_eq!(m.piles_of_zone(zone), vec![(a, true), (b, false)]);
    assert_eq!(m.pile_values(a).unwrap().zone, Some(ZoneLink { zone, locked: true }));
    assert_eq!(m.pile_values(a), app.modeller.model.pile_values(a));
    assert_eq!(m.pile_values(b), app.modeller.model.pile_values(b));
    assert_eq!(m.get(a).unwrap().class(), "IfcPile");
}

#[test]
fn a_pile_and_a_zone_are_written_as_ifc_classes() {
    let mut app = App::default();
    app.new_model("Ground");
    let level = app.document.levels()[0].path.clone();
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(6.0, -1.0), DVec2::new(6.0, 2.0)];
    let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: None }.element(&app.modeller.model.grid, "Zone A", Some(level.clone()), outline, 0.1);
    app.modeller.model.add(zone).unwrap();
    pile(&mut app, &level, 0.0);
    app.show_modelled();
    let ifc = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "zone.ifc").unwrap();
    let text = String::from_utf8_lossy(&ifc);
    let line = |class: &str| text.lines().find(|l| l.contains(&format!("={class}("))).unwrap_or_else(|| panic!("{class}")).to_owned();
    // IFC 4: a pile's predefined type, then its construction type
    assert_eq!(text.matches("=IFCPILE(").count(), 1);
    assert!(line("IFCPILE").ends_with(",.NOTDEFINED.,$);"), "{}", line("IFCPILE"));
    // a driving zone is a spatial zone of a type of its own: user defined, named in its object type
    assert_eq!(text.matches("=IFCSPATIALZONE(").count(), 1);
    let zone = line("IFCSPATIALZONE");
    assert!(zone.contains("'Driving zone'") && zone.ends_with(",.USERDEFINED.);"), "{zone}");
    // IFC 4x3 has no construction type
    let x3 = crate::export::to_bytes_schema(app.model.as_ref().unwrap(), &app.document_now(), "zone.ifc", crate::export::IfcSchema::Ifc4x3).unwrap();
    let x3 = String::from_utf8_lossy(&x3).into_owned();
    let pile = x3.lines().find(|l| l.contains("=IFCPILE(")).unwrap();
    assert!(pile.ends_with(",.NOTDEFINED.);"), "{pile}");
}
