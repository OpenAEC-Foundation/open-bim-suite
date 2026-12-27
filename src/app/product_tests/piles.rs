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
    *e.kind_data.pile_data_mut() = PileData { kind: Some("precast-concrete".into()), ..Default::default() };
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
fn an_ifc_file_says_which_piles_belong_to_a_zone_and_their_levels_against_nap() {
    let mut app = App::default();
    app.new_model("Ground");
    let level = app.document.levels()[0].path.clone();
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(6.0, -1.0), DVec2::new(6.0, 2.0), DVec2::new(-1.0, 2.0)];
    let mut zone = |tip: f64, name: &str| {
        let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(tip), cone_resistance: None }.element(&app.modeller.model.grid, name, Some(level.clone()), outline.clone(), 0.1);
        app.modeller.model.add(zone).unwrap()
    };
    let (zone, _empty) = (zone(-16.0, "Zone A"), zone(-14.0, "Zone B"));
    let (a, b, _alone) = (pile(&mut app, &level, 0.0), pile(&mut app, &level, 2.0), pile(&mut app, &level, 4.0));
    app.modeller.model.assign_to_zone(a, zone, true).unwrap();
    app.modeller.model.assign_to_zone(b, zone, false).unwrap();
    app.document.set_reference_height(Some(1.25)).unwrap();
    app.show_modelled();
    for schema in [crate::export::IfcSchema::Ifc4, crate::export::IfcSchema::Ifc4x3] {
        let bytes = crate::export::to_bytes_schema(app.model.as_ref().unwrap(), &app.document_now(), "zone.ifc", schema).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        // one relation: the locked pile and the other in Zone A, none for the empty zone
        let relations: Vec<&str> = text.lines().filter(|l| l.contains("=IFCRELREFERENCEDINSPATIALSTRUCTURE(")).collect();
        assert_eq!(relations.len(), 1, "{relations:?}");
        let zone = text.lines().find(|l| l.contains("=IFCSPATIALZONE(") && l.contains("'Zone A'")).unwrap().split('=').next().unwrap();
        assert!(relations[0].ends_with(&format!(",{zone});")), "{}", relations[0]);
        let piles = relations[0].rsplit_once("),#").unwrap().0.rsplit_once('(').unwrap().1;
        let of: Vec<&str> = piles.split(',').collect();
        assert_eq!(of.len(), 2);
        assert!(of.iter().all(|id| text.lines().any(|l| l.starts_with(&format!("{id}=IFCPILE(")))));
        // the tips against NAP: the locked one at the zone's, the other its own
        assert!(text.contains("'Tip level NAP'") && text.contains("'-14.750'") && text.contains("'-17.680'"));
        // read back the piles are in the zone, locked or not
        let source = Source::Bytes { name: "zone.ifc".into(), data: Arc::new(bytes) };
        let mut back = App::default();
        back.set_model(Arc::new(load_with(&source, &Progress::default()).unwrap()));
        let model = &back.modeller.model;
        let zone = model.iter().find(|e| e.is_zone() && e.name == "Zone A").expect("the zone is read as one").id;
        let mut locks: Vec<bool> = model.piles_of_zone(zone).into_iter().map(|(_, locked)| locked).collect();
        locks.sort_unstable();
        assert_eq!(locks, [false, true]);
    }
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
    // IFC 4x3 advises against the construction type, but its schema still has the attribute: a pile
    // without it is one attribute short, and a strict reader refuses the file
    let x3 = crate::export::to_bytes_schema(app.model.as_ref().unwrap(), &app.document_now(), "zone.ifc", crate::export::IfcSchema::Ifc4x3).unwrap();
    let x3 = String::from_utf8_lossy(&x3).into_owned();
    let pile = x3.lines().find(|l| l.contains("=IFCPILE(")).unwrap();
    assert!(pile.ends_with(",.NOTDEFINED.,$);"), "{pile}");
}

mod properties {
    use super::pile;
    use crate::app::ext::*;
    use crate::app::{App, Message};
    use bim_core::{ElementId, LevelBasis, Refusal};
    use openaec_ui::Language;
    use suite_modeller::element_props::{ElementField as F, LevelDatum::{Nap, Zero}};

    /// A model whose zero lies 1.25 m above NAP, with one pile selected: head -0.930, tip
    /// -18.930 against the zero.
    fn piled() -> (App, ElementId) {
        let mut app = App::default();
        app.new_model("Ground");
        app.document.set_reference_height(Some(1.25)).unwrap();
        let level = app.document.levels()[0].path.clone();
        let id = pile(&mut app, &level, 0.0);
        app.show_modelled();
        // what was set up is where the history starts
        app.settle_modelled();
        app.select_modelled(id);
        (app, id)
    }

    fn type_in(app: &mut App, field: F, typed: &str) {
        let _ = app.update(Message::ElementField(field, typed.into()));
    }

    fn text(app: &App, field: F) -> String {
        app.element_field_text(app.defined().unwrap(), field)
    }

    fn shows(app: &App, label: &str, language: Language) -> bool {
        let pane = app.element_properties(crate::theme::ThemeKind::Light.palette(), language).expect("the definition");
        iced_test::simulator(pane).find(label).is_ok()
    }

    fn levels(app: &App, id: ElementId) -> (f64, f64) {
        let l = app.modeller.model.pile_values(id).unwrap().levels;
        (l.head, l.tip)
    }

    #[test]
    fn a_pile_shows_its_type_levels_and_profile_and_takes_them_typed_one_step_each() {
        let (mut app, id) = piled();
        // the pane says what a pile has, in both languages
        for label in ["Pile type", "Head level (m)", "Tip level (m)", "Cone resistance (sounding)"] {
            assert!(shows(&app, label, Language::English), "{label}");
        }
        for label in ["Paaltype", "Paalkopniveau (m)", "Paalpuntniveau (m)", "Conusweerstand (sondering)"] {
            assert!(shows(&app, label, Language::Dutch), "{label}");
        }
        assert_eq!(text(&app, F::PileKind), "precast-concrete");
        assert_eq!((text(&app, F::PileHead(Zero)), text(&app, F::PileTip(Zero))), ("-0.930".into(), "-18.930".into()));

        // the type and the profile are text
        type_in(&mut app, F::PileKind, " steel-tube ");
        type_in(&mut app, F::PileCone, "CPT-02");
        let values = app.modeller.model.pile_values(id).unwrap();
        assert_eq!((values.kind.as_deref(), values.cone_resistance.as_deref()), (Some("steel-tube"), Some("CPT-02")));
        assert!(app.can_undo());
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.pile_values(id).unwrap().cone_resistance, None, "one step took the profile back");
        assert_eq!(app.modeller.model.pile_values(id).unwrap().kind.as_deref(), Some("steel-tube"));
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.pile_values(id).unwrap().kind.as_deref(), Some("precast-concrete"));

        // a level typed against the zero moves that end only
        app.select_modelled(id);
        type_in(&mut app, F::PileTip(Zero), "-20,5");
        assert_eq!(levels(&app, id), (-0.93, -20.5));
        let _ = app.update(Message::Undo);
        assert_eq!(levels(&app, id), (-0.93, -18.93));
    }

    #[test]
    fn levels_are_shown_and_typed_on_the_basis_the_project_shows() {
        let (mut app, id) = piled();
        // the zero is the basis until it is told otherwise: no NAP fields
        assert!(!shows(&app, "Head level (m NAP)", Language::English));
        let _ = app.update(Message::LevelBasis(LevelBasis::Nap));
        assert!(shows(&app, "Head level (m NAP)", Language::English) && !shows(&app, "Head level (m)", Language::English));
        assert!(shows(&app, "Paalkopniveau (m NAP)", Language::Dutch) && shows(&app, "Paalpuntniveau (m NAP)", Language::Dutch));
        assert_eq!((text(&app, F::PileHead(Nap)), text(&app, F::PileTip(Nap))), ("+0.320".into(), "-17.680".into()));
        // typed against NAP: the head at NAP +0.50 lies 0.75 m under the zero
        type_in(&mut app, F::PileHead(Nap), "0,5");
        let (head, tip) = levels(&app, id);
        assert!((head + 0.75).abs() < 1e-9 && (tip + 18.93).abs() < 1e-9, "{head} {tip}");
        // both bases: both fields, one pile
        let _ = app.update(Message::LevelBasis(LevelBasis::Both));
        assert!(shows(&app, "Head level (m)", Language::English) && shows(&app, "Head level (m NAP)", Language::English));
        type_in(&mut app, F::PileTip(Zero), "-19");
        assert_eq!(text(&app, F::PileTip(Nap)), "-17.750");
        let (_, tip) = levels(&app, id);
        assert!((tip + 19.0).abs() < 1e-9);
    }

    #[test]
    fn a_head_under_the_tip_is_refused_and_a_half_typed_number_waits() {
        let (mut app, id) = piled();
        type_in(&mut app, F::PileHead(Zero), "-");
        assert_eq!(levels(&app, id), (-0.93, -18.93));
        assert_eq!(app.modeller.refusal, None);
        type_in(&mut app, F::PileHead(Zero), "-30");
        assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
        assert_eq!(levels(&app, id), (-0.93, -18.93), "the pile stays as it was");
        assert_eq!(text(&app, F::PileHead(Zero)), "-30", "what was typed stays in the field");
        let _ = app.update(Message::ElementFieldDone);
        assert_eq!(text(&app, F::PileHead(Zero)), "-0.930");
    }
}

mod zones {
    use super::pile;
    use crate::app::ext::*;
    use crate::app::{App, Message};
    use bim_core::pile::DrivingZone;
    use bim_core::{ElementId, LevelBasis, PlanarDef, Refusal, Shape};
    use glam::DVec2;
    use openaec_ui::Language;
    use suite_modeller::element_props::{ElementField as F, LevelDatum::{Nap, Zero}};

    /// A driving zone drawn as a rectangle from one corner to the other, as a slab's outline is.
    fn draw(app: &mut App, from: (f64, f64), to: (f64, f64)) -> ElementId {
        let _ = app.update(Message::ZoneTool);
        assert!(app.modeller.sketch.is_some(), "the zone is sketched");
        app.sketch_key('r');
        app.sketch_key('c');
        app.sketch_place_at(DVec2::new(from.0, from.1));
        app.sketch_place_at(DVec2::new(to.0, to.1));
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
        app.selected_modelled()[0]
    }

    fn text(app: &App, field: F) -> String {
        app.element_field_text(app.defined().unwrap(), field)
    }

    fn type_in(app: &mut App, field: F, typed: &str) {
        let _ = app.update(Message::ElementField(field, typed.into()));
    }

    fn shows(app: &App, label: &str, language: Language) -> bool {
        let pane = app.element_properties(crate::theme::ThemeKind::Light.palette(), language).expect("the definition");
        iced_test::simulator(pane).find(label).is_ok()
    }

    fn levels(app: &App, id: ElementId) -> (f64, f64) {
        let l = app.modeller.model.pile_values(id).unwrap().levels;
        (l.head, l.tip)
    }

    #[test]
    fn a_driving_zone_is_drawn_as_an_outline_and_named_in_turn() {
        let mut app = App::default();
        app.new_model("Ground");
        let a = draw(&mut app, (-1.0, -1.0), (10.0, 4.0));
        let zone = app.modeller.model.get(a).unwrap();
        assert!(zone.is_zone() && zone.class() == "IfcSpatialZone", "{} {} {:?} {}", zone.name, zone.class(), zone.zone, app.modeller.model.iter().count());
        assert_eq!(zone.name, "Zone A");
        // it asks no thickness: the usual one of a slab
        let Shape::Planar(PlanarDef { thickness, .. }) = zone.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!(thickness, suite_modeller::SLAB_THICKNESS);
        assert!(app.modeller.tool.is_none(), "no tool strip with a thickness is open");
        let b = draw(&mut app, (12.0, -1.0), (20.0, 4.0));
        assert_eq!(app.modeller.model.get(b).unwrap().name, "Zone B");
        // pressed again while it is being drawn, the button stops it
        let _ = app.update(Message::ZoneTool);
        let _ = app.update(Message::ZoneTool);
        assert!(app.modeller.sketch.is_none());
        // a zone is one step to take back
        assert!(app.modeller.model.get(b).is_some());
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.get(b).is_none() && app.modeller.model.get(a).is_some());
    }

    #[test]
    fn a_zone_shows_its_values_and_its_piles_and_its_values_reach_the_locked_piles() {
        let mut app = App::default();
        app.new_model("Ground");
        app.document.set_reference_height(Some(1.25)).unwrap();
        let level = app.document.levels()[0].path.clone();
        let (p, q) = (pile(&mut app, &level, 0.0), pile(&mut app, &level, 2.0));
        let zone = draw(&mut app, (-1.0, -1.0), (6.0, 2.0));
        app.modeller.model.assign_to_zone(p, zone, true).unwrap();
        app.modeller.model.assign_to_zone(q, zone, false).unwrap();
        app.show_modelled();
        app.settle_modelled();
        app.select_modelled(zone);

        for label in ["Name", "Driving level (m)", "Tip level (m)", "Cone resistance (sounding)", "Piles in zone", "Locked piles"] {
            assert!(shows(&app, label, Language::English), "{label}");
        }
        for label in ["Naam", "Kopniveau (m)", "Paalpuntniveau (m)", "Conusweerstand (sondering)", "Palen in zone", "Vergrendelde palen"] {
            assert!(shows(&app, label, Language::Dutch), "{label}");
        }
        // the counts of its piles
        {
            let pane = app.element_properties(crate::theme::ThemeKind::Light.palette(), Language::English).unwrap();
            let mut ui = iced_test::simulator(pane);
            assert!(ui.find("2").is_ok() && ui.find("1").is_ok());
        }

        // what the zone gives, typed: the locked pile follows, the other keeps its own
        type_in(&mut app, F::ZoneHead(Zero), "-0,5");
        type_in(&mut app, F::ZoneTip(Zero), "-16");
        type_in(&mut app, F::ZoneCone, "CPT-01");
        assert_eq!(app.modeller.model.get(zone).unwrap().zone, Some(DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: Some("CPT-01".into()) }));
        assert_eq!(levels(&app, p), (-0.5, -16.0));
        assert_eq!(app.modeller.model.pile_values(p).unwrap().cone_resistance.as_deref(), Some("CPT-01"));
        assert_eq!(levels(&app, q), (-0.93, -18.93));
        // a head under the tip is refused, and nothing moves
        type_in(&mut app, F::ZoneHead(Zero), "-20");
        assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
        assert_eq!(levels(&app, p), (-0.5, -16.0));
        let _ = app.update(Message::ElementFieldDone);
        assert_eq!(text(&app, F::ZoneHead(Zero)), "-0.500");
        // against NAP, the zero 1.25 m above it
        let _ = app.update(Message::LevelBasis(LevelBasis::Nap));
        assert_eq!((text(&app, F::ZoneHead(Nap)), text(&app, F::ZoneTip(Nap))), ("+0.750".into(), "-14.750".into()));
        type_in(&mut app, F::ZoneHead(Nap), "1");
        assert!((levels(&app, p).0 + 0.25).abs() < 1e-9);
        // one step takes the zone's change and the pile that followed it back together
        let _ = app.update(Message::Undo);
        assert_eq!(levels(&app, p), (-0.5, -16.0));
        assert_eq!(app.modeller.model.get(zone).unwrap().zone.as_ref().unwrap().driving_level, Some(-0.5));
        // a value emptied is not given any more
        app.select_modelled(zone);
        type_in(&mut app, F::ZoneCone, "");
        assert_eq!(app.modeller.model.get(zone).unwrap().zone.as_ref().unwrap().cone_resistance, None);
        // what is shown of a zone and its piles follows them as they come and go
        app.modeller.model.leave_zone(q).unwrap();
        app.show_modelled();
        app.modeller.model.remove(zone);
        app.show_modelled();
        assert_eq!(app.modeller.model.pile_values(p).unwrap().zone, None);
    }
}

mod assigning {
    use super::pile;
    use crate::app::ext::*;
    use crate::app::{App, Message};
    use bim_core::pile::{DrivingZone, ZoneLink};
    use bim_core::ElementId;
    use glam::DVec2;
    use openaec_ui::Language;
    use suite_modeller::element_props::{ElementField as F, LevelDatum::Zero};

    /// Two driving zones giving their piles a head at -0.5 and a tip at -16, and one pile on
    /// its own, selected.
    fn piled() -> (App, ElementId, ElementId, ElementId) {
        let mut app = App::default();
        app.new_model("Ground");
        let level = app.document.levels()[0].path.clone();
        let outline = |x: f64| vec![DVec2::new(x, -1.0), DVec2::new(x + 6.0, -1.0), DVec2::new(x + 6.0, 2.0), DVec2::new(x, 2.0)];
        let values = || DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: Some("CPT-01".into()) };
        let a = values().element(&app.modeller.model.grid, "Zone A", Some(level.clone()), outline(-1.0), 0.25);
        let b = DrivingZone { driving_level: None, tip_level: Some(-14.0), cone_resistance: None }.element(&app.modeller.model.grid, "Zone B", Some(level.clone()), outline(10.0), 0.25);
        let (a, b) = (app.modeller.model.add(a).unwrap(), app.modeller.model.add(b).unwrap());
        let p = pile(&mut app, &level, 0.0);
        app.show_modelled();
        app.settle_modelled();
        app.select_modelled(p);
        (app, p, a, b)
    }

    fn shows(app: &App, label: &str, language: Language) -> bool {
        let pane = app.element_properties(crate::theme::ThemeKind::Light.palette(), language).expect("the definition");
        iced_test::simulator(pane).find(label).is_ok()
    }

    fn levels(app: &App, id: ElementId) -> (f64, f64) {
        let l = app.modeller.model.pile_values(id).unwrap().levels;
        (l.head, l.tip)
    }

    fn link(app: &App, id: ElementId) -> Option<ZoneLink> {
        app.modeller.model.pile_values(id).unwrap().zone
    }

    #[test]
    fn a_pile_is_given_a_zone_and_locked_to_it_and_a_locked_value_is_read_only() {
        let (mut app, p, a, b) = piled();
        for (label, language) in [("Driving zone", Language::English), ("Locked to zone", Language::English), ("Heizone", Language::Dutch), ("Vergrendeld aan zone", Language::Dutch)] {
            assert!(shows(&app, label, language), "{label}");
        }
        // the choices are none and the model's zones, by name
        assert_eq!(app.pile_zone_choices(Language::English), [(None, "None".to_string()), (Some(a), "Zone A".to_string()), (Some(b), "Zone B".to_string())]);

        // a zone given keeps the pile's own values until it is locked
        let _ = app.update(Message::PileZone(Some(a)));
        assert_eq!(link(&app, p), Some(ZoneLink { zone: a, locked: false }));
        assert_eq!(levels(&app, p), (-0.93, -18.93));
        assert!(!shows(&app, "Locked to the zone: this value comes from the zone.", Language::English));
        let _ = app.update(Message::PileLock(true));
        assert_eq!(link(&app, p), Some(ZoneLink { zone: a, locked: true }));
        assert_eq!(levels(&app, p), (-0.5, -16.0));
        assert_eq!(app.modeller.model.pile_values(p).unwrap().cone_resistance.as_deref(), Some("CPT-01"));
        // what the zone gives is shown, not typed, with the reason; the pile's type is its own
        assert!(shows(&app, "Locked to the zone: this value comes from the zone.", Language::English));
        assert!(shows(&app, "Vergrendeld aan de zone: deze waarde komt van de zone.", Language::Dutch));
        let _ = app.update(Message::ElementField(F::PileHead(Zero), "-1".into()));
        assert_eq!(levels(&app, p), (-0.5, -16.0));
        let _ = app.update(Message::ElementField(F::PileKind, "steel-tube".into()));
        assert_eq!(app.modeller.model.pile_values(p).unwrap().kind.as_deref(), Some("steel-tube"));
        // one step takes the lock back, and the levels the pile took with it
        let _ = app.update(Message::Undo);
        let _ = app.update(Message::Undo);
        assert_eq!(link(&app, p), Some(ZoneLink { zone: a, locked: false }));
        assert_eq!(levels(&app, p), (-0.93, -18.93));
        let _ = app.update(Message::Redo);
        app.select_modelled(p);
        assert_eq!(levels(&app, p), (-0.5, -16.0));

        // another zone keeps the lock; zone B gives a tip only, so the head stays typable
        let _ = app.update(Message::PileZone(Some(b)));
        assert_eq!(link(&app, p), Some(ZoneLink { zone: b, locked: true }));
        assert_eq!(levels(&app, p), (-0.5, -14.0));
        let _ = app.update(Message::ElementField(F::PileHead(Zero), "-0,7".into()));
        assert_eq!(levels(&app, p), (-0.7, -14.0));
        // unlocked it is free again; leaving the zone keeps what it has
        let _ = app.update(Message::PileLock(false));
        let _ = app.update(Message::ElementField(F::PileTip(Zero), "-15".into()));
        assert_eq!(levels(&app, p), (-0.7, -15.0));
        let _ = app.update(Message::PileZone(None));
        assert_eq!(link(&app, p), None);
        assert_eq!(levels(&app, p), (-0.7, -15.0));
        // a lock with no zone is nothing
        let _ = app.update(Message::PileLock(true));
        assert_eq!(link(&app, p), None);
    }
}

#[test]
fn the_levels_of_piles_and_zones_are_written_against_nap_too_when_the_project_says_where_its_zero_lies() {
    let mut app = App::default();
    app.new_model("Ground");
    let level = app.document.levels()[0].path.clone();
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(6.0, -1.0), DVec2::new(6.0, 2.0), DVec2::new(-1.0, 2.0)];
    let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: None }.element(&app.modeller.model.grid, "Zone A", Some(level.clone()), outline, 0.1);
    let zone = app.modeller.model.add(zone).unwrap();
    let a = pile(&mut app, &level, 0.0);
    app.modeller.model.assign_to_zone(a, zone, false).unwrap();
    app.show_modelled();

    let attributes = |app: &App, name: &str| -> serde_json::Value {
        let encoded = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "nap.ifcx").unwrap();
        let file: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
        file["data"].as_array().unwrap().iter().find(|n| n["attributes"]["bsi::ifc::prop::Name"] == name).unwrap_or_else(|| panic!("{name}"))["attributes"].clone()
    };
    // no height of the zero given: the project zero is all that is known
    assert_eq!(attributes(&app, "Pile")["bsi::ifc::prop::Head level"], "-0.930");
    assert!(attributes(&app, "Pile")["bsi::ifc::prop::Head level NAP"].is_null());

    // the zero lies 1.25 m above NAP: the same levels against it, beside the first
    app.document.set_reference_height(Some(1.25)).unwrap();
    let pile_attrs = attributes(&app, "Pile");
    assert_eq!((pile_attrs["bsi::ifc::prop::Head level"].as_str(), pile_attrs["bsi::ifc::prop::Head level NAP"].as_str()), (Some("-0.930"), Some("+0.320")));
    assert_eq!((pile_attrs["bsi::ifc::prop::Tip level"].as_str(), pile_attrs["bsi::ifc::prop::Tip level NAP"].as_str()), (Some("-18.930"), Some("-17.680")));
    let zone_attrs = attributes(&app, "Zone A");
    assert_eq!(zone_attrs["bsi::ifc::prop::Driving level"], "-0.500");
    assert_eq!(zone_attrs["bsi::ifc::prop::Driving level NAP"], "+0.750");
    assert_eq!(zone_attrs["bsi::ifc::prop::Tip level NAP"], "-14.750");
    assert!(pile_attrs["bsi::ifc::prop::Zone locked"].is_string() && pile_attrs["bsi::ifc::prop::Piles"].is_null(), "only levels get a NAP twin");

    // opened again, the zero and the piles are as they were and write the same
    let encoded = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "nap.ifcx").unwrap();
    let source = Source::Bytes { name: "nap.ifcx".into(), data: Arc::new(encoded) };
    let mut back = App::default();
    back.set_model(Arc::new(load_with(&source, &Progress::default()).unwrap()));
    assert_eq!(back.document.reference_height(), Some(1.25));
    assert_eq!(back.modeller.model.pile_values(a), app.modeller.model.pile_values(a));
    let again = attributes(&back, "Pile");
    assert_eq!((again["bsi::ifc::prop::Head level NAP"].as_str(), again["bsi::ifc::prop::Tip level NAP"].as_str()), (Some("+0.320"), Some("-17.680")));
    assert_eq!(attributes(&back, "Zone A")["bsi::ifc::prop::Driving level NAP"], "+0.750");
}
