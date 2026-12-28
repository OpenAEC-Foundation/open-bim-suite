#![allow(dead_code)]
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{ConnectionDef, ConnectionKind, LinearDef, PlanarDef, ProfileDef, Shape, WallFinish};
use glam::{DVec2, DVec3};
use openaec_ui::Language;
use suite_modeller::element_props::ElementField;
use suite_modeller::*;

fn wall(start: DVec2, end: DVec2) -> Shape {
    Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
}

/// Two walls 2° apart at (5, 0): not even a bevel fits, so the corner stays unjoined.
fn sharp_corner() -> (App, bim_core::ElementId, bim_core::ElementId) {
    let mut app = App::default();
    app.new_model("Level 0");
    let back = 2f64.to_radians();
    let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0 - 5.0 * back.cos(), 5.0 * back.sin()))).unwrap();
    (app, a, b)
}

fn i_column_and_beam() -> (App, bim_core::ElementId, bim_core::ElementId) {
    let mut app = App::default();
    app.new_model("Level 0");
    let column = app
        .add_element("Column", None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::ISection { height: 0.3, width: 0.3, web: 0.01, flange: 0.02 }, roll: 0.0, role: Default::default() }))
        .unwrap();
    let beam = app
        .add_element("Beam", None, Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.5), end: DVec3::new(5.0, 0.0, 2.5), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() }))
        .unwrap();
    (app, column, beam)
}

#[test]
fn a_butt_to_the_profile_is_made_from_the_selection_and_changed_back_to_the_square_butt() {
    let (mut app, column, beam) = i_column_and_beam();
    app.select_modelled(column);
    app.select_modelled_all(&[column, beam]);
    let volume = |app: &App| app.modeller.model.evaluate(beam).unwrap()[0].solid.volume();
    let _ = app.update(Message::Connect(ConnectionKind::ButtToProfile, "Connection"));
    let joint = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(_))).map(|e| e.id).expect("a join");
    let kind = |app: &App| match &app.modeller.model.get(joint).unwrap().shape {
        Shape::Connection(ConnectionDef { kind, .. }) => *kind,
        _ => unreachable!(),
    };
    assert_eq!(kind(&app), ConnectionKind::ButtToProfile);
    assert!((volume(&app) - 4.995 * 0.2 * 0.4).abs() < 1e-9, "the beam runs on to the web: {}", volume(&app));
    // the join's properties offer it beside the square butt, which stays the default
    app.select_modelled(joint);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Butt to profile").is_ok() && ui.find("Butt").is_ok());
    }
    let _ = app.update(Message::JoinKind(ConnectionKind::Butt));
    assert_eq!(kind(&app), ConnectionKind::Butt);
    assert!((volume(&app) - 4.85 * 0.2 * 0.4).abs() < 1e-9, "the square butt stops at the flange tips: {}", volume(&app));
}

fn pick_connector(app: &mut App, key: &str) {
    use crate::app::kinds::modeller::connectors::ConnectorMessage;
    let _ = app.update(Message::Connector(ConnectorMessage::Pick(key.into(), Language::English)));
}

/// The connectors in the model, as they are.
fn connectors(app: &App) -> Vec<(bim_core::ElementId, bim_library::joint::Joint)> {
    app.modeller.model.iter().filter_map(|e| match &e.shape {
        Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) => Some((e.id, *j)),
        _ => None,
    }).collect()
}

#[test]
fn one_pick_joins_the_beams_on_every_column_selected_and_undoes_in_one_step() {
    let mut app = App::default();
    app.new_model("Level 0");
    let mut add = |start: glam::DVec3, end: glam::DVec3, height: f64| {
        app.add_element("member", None, Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.4, height }, roll: 0.0, role: Default::default() })).unwrap()
    };
    let at = |k: i32, z: f64| glam::DVec3::new(f64::from(k) * 5.0, 0.0, z);
    let mut ids: Vec<_> = (0..4).map(|k| add(at(k, 0.0), at(k, 3.0), 0.4)).collect();
    ids.extend((0..3).map(|k| add(at(k, 3.27), at(k + 1, 3.27), 0.5)));
    // of three beams in a row the list has what joins two of them, after what joins three
    app.annotates = true;
    app.select_modelled_all(&ids[4..]);
    let _ = app.update(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Open(true)));
    let _ = app.update(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Typed("halved onto".into())));
    let lap = bim_library::joint::entry("precast.lap.beams").unwrap();
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find(lap.en.as_str()).is_ok() || ui.find(lap.nl.as_str()).is_ok(), "the list shows it");
    }
    app.select_modelled_all(&ids);
    pick_connector(&mut app, "precast.head.two");
    assert_eq!(connectors(&app).len(), 2, "refused: {:?}", app.modeller.refusal);
    let _ = app.update(Message::Undo);
    assert!(connectors(&app).is_empty(), "one step");
}

#[test]
fn a_beam_picked_with_the_columns_at_both_its_ends_gets_a_corbel_on_each() {
    use crate::app::kinds::modeller::connectors::ConnectorMessage;
    let mut app = App::default();
    app.new_model("Level 0");
    let mut add = |start: [f64; 3], end: [f64; 3], height: f64| {
        app.add_element("member", None, Shape::Linear(LinearDef { start: start.into(), end: end.into(), profile: ProfileDef::Rectangle { width: 0.4, height }, roll: 0.0, role: Default::default() })).unwrap()
    };
    let ids = [add([0.0; 3], [0.0, 0.0, 4.0], 0.4), add([5.0, 0.0, 0.0], [5.0, 0.0, 4.0], 0.4), add([0.2, 0.0, 3.0], [4.8, 0.0, 3.0], 0.5)];
    app.annotates = true;
    app.select_modelled_all(&ids);
    let shows = |app: &App, key: &str| {
        let entry = bim_library::joint::entry(key).unwrap();
        let mut ui = crate::app::test_ui(app, iced::Size::new(1400.0, 900.0));
        ui.find(entry.en.as_str()).is_ok() || ui.find(entry.nl.as_str()).is_ok()
    };
    let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
    let _ = app.update(Message::Connector(ConnectorMessage::Typed("on a corbel with a dowel".into())));
    assert!(shows(&app, "precast.corbel.dapped"), "one of two elements, with three selected");
    // what cannot be made of these three is shown too, instead of that nothing was found
    let _ = app.update(Message::Connector(ConnectorMessage::Typed("four short slots".into())));
    assert!(shows(&app, "precast.slot.four"));
    pick_connector(&mut app, "precast.corbel.dowel");
    assert_eq!(connectors(&app).len(), 2, "refused: {:?}", app.modeller.refusal);
    let _ = app.update(Message::Undo);
    assert!(connectors(&app).is_empty(), "one step");
}

#[test]
fn a_connector_is_picked_from_the_catalogue_and_its_sizes_are_typed_in_millimetres() {
    use bim_library::joint::Param;
    use crate::app::kinds::modeller::connectors::ConnectorMessage;
    // selected in either order, the beam comes against the column
    for turned in [false, true] {
        let (mut app, column, beam) = i_column_and_beam();
        app.select_modelled(column);
        app.select_modelled_all(&if turned { [beam, column] } else { [column, beam] });
        let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
        // (the beam comes at the web of this column)
        let entry = bim_library::joint::entry("steel.web.fin").unwrap();
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find(entry.en.as_str()).is_ok() || ui.find(entry.nl.as_str()).is_ok(), "the list shows it");
        }
        let before = app.modeller.model.iter().count();
        pick_connector(&mut app, "timber.bracket.beam");
        let made = connectors(&app);
        assert_eq!(made.len(), 1, "refused: {:?}", app.modeller.refusal);
        assert_eq!(app.selected_modelled(), [made[0].0], "it is selected");
        assert!(!app.modeller.connectors.open, "and the list is closed");
        let was = made[0].1.shown(Param::Thickness);
        let _ = app.update(Message::ElementField(ElementField::Joint(Param::Thickness), format!("{}", was + 2.0)));
        assert!((connectors(&app)[0].1.shown(Param::Thickness) - was - 2.0).abs() < 1e-6, "typed in millimetres");
        // each is a step of its own
        let _ = app.update(Message::Undo);
        assert!((connectors(&app)[0].1.shown(Param::Thickness) - was).abs() < 1e-6);
        // typed a key at a time it is one step, and typed anew another
        let shown = |app: &App| connectors(app)[0].1.shown(Param::Height);
        let high = shown(&app);
        app.select_modelled(made[0].0);
        for typed in ["1", "15", "150", "1", "14", "140"] {
            let _ = app.update(Message::ElementField(ElementField::Joint(Param::Height), typed.into()));
        }
        assert!((shown(&app) - 140.0).abs() < 1e-6, "{:?}", app.modeller.refusal);
        let _ = app.update(Message::Undo);
        assert!((shown(&app) - 150.0).abs() < 1e-6, "{}", shown(&app));
        let _ = app.update(Message::Undo);
        assert!((shown(&app) - high).abs() < 1e-6, "{}", shown(&app));
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty());
        assert_eq!(app.modeller.model.iter().count(), before);
    }
}

#[test]
fn a_connection_shows_and_lists_its_bolts_and_another_class_is_picked_from_a_list() {
    use bim_library::joint::Param;
    let (mut app, column, beam) = i_column_and_beam();
    app.select_modelled(column);
    app.select_modelled_all(&[column, beam]);
    pick_connector(&mut app, "steel.end-plate.extended");
    let id = connectors(&app).first().unwrap_or_else(|| panic!("refused: {:?}", app.modeller.refusal)).0;
    let listed = |app: &App| {
        let s = app.schedules.iter().find(|s| ["Boutenstaat", "Bolt schedule"].contains(&s.name.as_str())).expect("a bolt schedule");
        assert_eq!(s.columns.len(), 9);
        s.rows.iter().map(|r| (r.cells.iter().take(3).map(|c| c.clone().unwrap_or_default()).collect::<Vec<_>>(), r.elements.clone())).collect::<Vec<_>>()
    };
    let bolts = app.modeller.model.bolts(id);
    let first = listed(&app);
    assert_eq!(first[0], (vec![bolts.len().to_string(), bolts[0].name(), "8.8".to_string()], vec![id.0]));
    // the pane says them, with what one carries
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1600.0));
        let said = format!("{} × {} – 8.8", bolts.len(), bolts[0].name());
        assert!(ui.find(said.as_str()).is_ok(), "{said}");
        assert!(ui.find(format!("Fv,Rd {:.0} kN · Ft,Rd {:.0} kN", bolts[0].shear(), bolts[0].tension()).as_str()).is_ok());
    }
    // its plate and its welds are in a schedule of their own, each row with the connection
    let table = app.schedules.iter().find(|s| ["Platen- en lassenstaat", "Plate and weld schedule"].contains(&s.name.as_str())).expect("a schedule of plates").clone();
    let rows: Vec<Vec<String>> = table.rows.iter().map(|r| r.cells.iter().map(|c| c.clone().unwrap_or_default()).collect()).collect();
    assert_eq!((table.columns.len(), rows[0][0].as_str(), rows[0][5].as_str(), &table.rows[0].elements), (8, "1", "1", &vec![id.0]));
    assert!(rows[0][2].ends_with(" × 15"), "{rows:?}");
    let weld = rows.iter().find(|r| r[2] == "a = 5").expect("the welds");
    assert!(weld[0] == "4" && weld[4].parse::<f64>().unwrap() > 0.4, "{weld:?}");
    // another class and another diameter, each one step; the hole goes with the diameter
    let _ = app.update(Message::ElementField(ElementField::Joint(Param::BoltGrade), "3".into()));
    assert_eq!(listed(&app)[0].0[2], "10.9");
    let _ = app.update(Message::ElementField(ElementField::Joint(Param::Bolt), "16".into()));
    assert!(listed(&app)[0].0[1].starts_with("M16 × "), "{:?} {:?}", listed(&app), app.modeller.refusal);
    assert_eq!(connectors(&app)[0].1.shown(Param::Hole), 18.0);
    let _ = app.update(Message::Undo);
    assert!(listed(&app)[0].0[1].starts_with(bolts[0].name().split(' ').next().unwrap()) && listed(&app)[0].0[2] == "10.9");
    let _ = app.update(Message::Undo);
    assert_eq!(listed(&app), first);
    // and without the connection nothing is listed
    let _ = app.update(Message::Undo);
    assert!(connectors(&app).is_empty() && listed(&app).is_empty());
}

#[test]
fn a_connector_picked_with_nothing_selected_waits_for_its_members_and_another_takes_its_place() {
    let (mut app, column, beam) = i_column_and_beam();
    app.select_modelled_all(&[]);
    pick_connector(&mut app, "timber.bracket.beam");
    assert!(connectors(&app).is_empty());
    assert_eq!(app.modeller.connectors.wanted.as_deref(), Some("timber.bracket.beam"));
    app.select_modelled(column);
    app.select_modelled_all(&[column, beam]);
    pick_connector(&mut app, "timber.bracket.beam");
    let (id, first) = connectors(&app)[0];
    // with the connector selected, another is made of the same members
    app.select_modelled(id);
    pick_connector(&mut app, "timber.hanger.plain");
    let now = connectors(&app);
    assert_eq!(now.len(), 1, "one in the place of the other: {:?}", app.modeller.refusal);
    assert_ne!(now[0].1.form, first.form);
}

#[test]
fn a_search_finds_a_connector_of_another_material_than_the_members() {
    use crate::app::kinds::modeller::connectors::ConnectorMessage;
    use bim_library::joint::Material;
    let (mut app, column, beam) = i_column_and_beam();
    app.select_modelled_all(&[column, beam]);
    let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
    assert_eq!(app.connectors_listed().1, Some(Material::Steel));
    let _ = app.update(Message::Connector(ConnectorMessage::Typed("cast strip".into())));
    let (_, of, listed) = app.connectors_listed();
    assert_eq!(of, None);
    assert!(listed.iter().any(|e| e.key == "precast.infill.middle"), "{}", listed.len());
    // with steel chosen by hand only what is of steel is looked through
    let _ = app.update(Message::Connector(ConnectorMessage::Of(Some(Material::Steel))));
    assert!(app.connectors_listed().2.is_empty());
}

#[test]
fn the_list_offers_the_connectors_that_suit_the_elements_and_says_what_the_others_ask_for() {
    use crate::app::kinds::modeller::connectors::ConnectorMessage;
    let mut app = App::default();
    app.new_model("Level 0");
    let mut add = |end: [f64; 3], profile: &str| app.add_element(profile, None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: end.into(), profile: ProfileDef::steel(profile).unwrap(), roll: 0.0, role: Default::default() })).unwrap();
    let (column, beam, across) = (add([0.0, 0.0, 4.0], "HEA 200"), add([5.0, 0.0, 0.0], "IPE 240"), add([0.0, 5.0, 0.0], "IPE 200"));
    let places = |app: &App| {
        let (fit, not) = app.connectors_fitting(app.connectors_listed().2);
        assert!(!fit.is_empty() && !not.is_empty());
        (fit.iter().map(|e| e.joint.place.key()).collect::<std::collections::BTreeSet<_>>(), not.len())
    };
    app.select_modelled_all(&[column, beam]);
    let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
    let on_column = places(&app).0;
    assert!(on_column.contains("column_web") && !on_column.contains("column_flange") && !on_column.contains("beam_to_beam") && !on_column.contains("line"), "{on_column:?}");
    // the column turned a quarter, the beam comes at its flange
    let mut turned = app.modeller.model.get(column).unwrap().clone();
    let Shape::Linear(l) = &mut turned.shape else { panic!("a column") };
    l.roll = std::f64::consts::FRAC_PI_2;
    app.modeller.model.replace(turned).unwrap();
    let on_flange = places(&app).0;
    assert!(on_flange.contains("column_flange") && !on_flange.contains("column_web") && !on_flange.contains("beam_to_beam") && !on_flange.contains("line"), "{on_flange:?}");
    app.select_modelled_all(&[beam, across]);
    let on_beam = places(&app).0;
    assert!(on_beam.contains("beam_to_beam") && !on_beam.contains("column_flange"), "{on_beam:?}");
    // the others are shown when asked for, with what they are for
    let _ = app.update(Message::Connector(ConnectorMessage::Typed("cover plate".into())));
    let _ = app.update(Message::Connector(ConnectorMessage::Of(None)));
    let said = |app: &App, text: &str| crate::app::test_ui(app, iced::Size::new(1400.0, 2400.0)).find(text).is_ok();
    assert!(said(&app, "None of these fit the selection."));
    let _ = app.update(Message::Connector(ConnectorMessage::Typed("fin plate".into())));
    let reason = "2 elements · steel · asks for an upright member";
    assert!(!said(&app, reason));
    let _ = app.update(Message::Connector(ConnectorMessage::Misfits(true)));
    assert!(said(&app, reason));
    // with nothing selected all of them are there
    app.sel.set(None);
    assert!(app.connectors_fitting(app.connectors_listed().2).1.is_empty());
}

#[test]
fn a_connection_shows_what_each_member_does_and_another_of_three_runs_through_in_one_step() {
    let mut app = App::default();
    app.new_model("Level 0");
    let mut add = |name: &str, start: [f64; 3], end: [f64; 3]| app.add_element(name, None, Shape::Linear(LinearDef { start: start.into(), end: end.into(), profile: ProfileDef::Rectangle { width: 0.2, height: 0.2 }, roll: 0.0, role: Default::default() })).unwrap();
    let ids = [add("Post", [0.0; 3], [0.0, 0.0, 3.0]), add("East", [0.0; 3], [3.0, 0.0, 0.0]), add("North", [0.0; 3], [0.0, 3.0, 0.0])];
    let made = ConnectionDef::of(ConnectionKind::Butt, &ids).unwrap();
    let joint = app.add_element("Connection", None, Shape::Connection(made)).unwrap();
    app.keep_model_history();
    app.select_modelled(joint);
    let first = |app: &App| match &app.modeller.model.get(joint).unwrap().shape {
        Shape::Connection(c) => c.primary,
        _ => unreachable!(),
    };
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1600.0));
        assert!(ui.find("Runs through").is_ok() && ui.find("Stops").is_ok());
        ui.click("Let it run through").expect("a button beside a member that stops");
        for message in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(message);
        }
    }
    assert_eq!(first(&app), ids[1], "refused: {:?}", app.modeller.refusal);
    let _ = app.update(Message::Undo);
    assert_eq!(first(&app), ids[0]);
}

#[test]
fn a_connector_of_one_member_goes_on_its_end() {
    let (mut app, column, _) = i_column_and_beam();
    app.select_modelled(column);
    pick_connector(&mut app, "steel.cap.over");
    assert_eq!(connectors(&app).len(), 1, "refused: {:?}", app.modeller.refusal);
    let _ = app.update(Message::Undo);
    assert!(connectors(&app).is_empty());
}

#[test]
fn a_hollow_core_floor_gets_hammerhead_recesses_in_its_joints_from_the_list() {
    use crate::app::kinds::modeller::connectors::ConnectorMessage;
    use bim_library::joint::Param;
    let mut app = super::slab_handles::lying_selected().0;
    let floor = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(floor);
    let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
    let (members, of, listed) = app.connectors_listed();
    assert_eq!((members, of), (Some(1), Some(bim_library::joint::Material::Precast)), "a floor asks for the connectors of precast concrete");
    assert!(listed.iter().any(|e| e.key == "precast.hammer.floor"));
    pick_connector(&mut app, "precast.hammer.floor");
    let made = connectors(&app);
    assert_eq!(made.len(), 1, "refused: {:?}", app.modeller.refusal);
    let bars = |app: &App| app.modeller.model.evaluate(made[0].0).unwrap().iter().filter(|p| p.class == "IfcReinforcingBar").count();
    assert_eq!(bars(&app), 24, "two recesses in both joints of the three slabs");
    let _ = app.update(Message::ElementField(ElementField::Joint(Param::Seam), "1".into()));
    assert_eq!(bars(&app), 12, "in the first joint only");
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    assert!(connectors(&app).is_empty());
}

#[test]
fn a_row_of_edge_beams_is_connected_at_once_and_the_sizes_are_changed_together() {
    use bim_library::joint::Param;
    let mut app = App::default();
    app.new_model("Level 0");
    let ring = ProfileDef::Catalogue { designation: "ring".into(), shape: bim_library::ProfileShape::Ledge { h: 1.03, b: 0.5, web: 0.25, left: 0.1, left_seat: 0.413, right_seat: 0.68, nib: 0.07, nib_h: 0.15 } };
    let beam = |x: f64| Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 3.0), end: DVec3::new(x + 4.0, 0.0, 3.0), profile: ring.clone(), roll: 0.0, role: Default::default() });
    let beams: Vec<_> = (0..4).map(|i| app.add_element("Beam", None, beam(f64::from(i) * 4.0)).unwrap()).collect();
    let _ = app.update(Message::Escape);
    app.select_modelled_all(&beams);
    assert_eq!(app.connectors_listed().1, Some(bim_library::joint::Material::Precast), "a beam with ledges is of concrete");
    pick_connector(&mut app, "precast.lap.beams");
    let made = connectors(&app);
    assert_eq!(made.len(), 3, "one at every joint: {:?}", app.modeller.refusal);
    // the three are selected: a size typed goes to all of them, as one step a time
    assert!(app.connectors_together(app.theme.palette(), Language::English).is_some());
    let size = |app: &App, p: Param| connectors(app).iter().map(|(_, j)| (j.get(p) * 1000.0).round()).collect::<Vec<_>>();
    let was = size(&app, Param::Gauge);
    let _ = app.update(Message::ElementField(ElementField::Joint(Param::Gauge), "150".into()));
    assert_eq!(size(&app, Param::Gauge), vec![150.0; 3], "{:?}", app.modeller.refusal);
    assert_eq!(app.selected_modelled().len(), 3);
    // one that does not fit changes none
    let _ = app.update(Message::ElementField(ElementField::Joint(Param::Anchor), "2500".into()));
    assert!(app.modeller.refusal.is_some());
    assert_eq!(size(&app, Param::Anchor), vec![400.0; 3]);
    let _ = app.update(Message::Undo);
    assert_eq!(size(&app, Param::Gauge), was);
    let _ = app.update(Message::Undo);
    assert!(connectors(&app).is_empty(), "one step back takes them all");
}

#[test]
fn a_connector_of_one_element_is_made_on_each_of_those_selected_in_one_step() {
    let mut app = App::default();
    app.new_model("Level 0");
    let post = |x: f64| Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 0.0), end: DVec3::new(x, 0.0, 3.0), profile: ProfileDef::steel("HEA 200").unwrap(), roll: 0.0, role: Default::default() });
    let posts: Vec<_> = (0..3).map(|i| app.add_element("Column", None, post(f64::from(i) * 4.0)).unwrap()).collect();
    let _ = app.update(Message::Escape);
    app.select_modelled_all(&posts);
    let entry = bim_library::joint::find(Some(1), Some(bim_library::joint::Material::Steel), "").into_iter().next().unwrap();
    pick_connector(&mut app, &entry.key);
    assert_eq!(connectors(&app).len(), 3, "refused: {:?}", app.modeller.refusal);
    assert_eq!(app.selected_modelled().len(), 3, "the connectors made are selected");
    let _ = app.update(Message::Undo);
    assert!(connectors(&app).is_empty(), "one step back takes them all");
    assert_eq!(app.modeller.model.len(), 3);
}

#[test]
fn the_finish_of_a_selected_walls_joints_shows_in_its_properties() {
    let mut app = App::default();
    app.new_model("Level 0");
    let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
    let wall_a = app.modeller.model.get(a).unwrap().clone();
    // a plain corner of walls of one thickness is a mitre, seen from either wall
    assert_eq!(app.wall_joint_lines(&wall_a, Language::English), [("Wall 2 · end".to_string(), "Mitre".to_string())]);
    let wall_b = app.modeller.model.get(b).unwrap().clone();
    assert_eq!(app.wall_joint_lines(&wall_b, Language::Dutch), [("Wall 1 · begin".to_string(), "Verstek".to_string())]);
    // and the pane lists it
    app.select_modelled(a);
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Joints").is_ok() && ui.find("Mitre").is_ok(), "the joints are listed");
    // a lone wall has no joints to list
    let mut app = App::default();
    app.new_model("Level 0");
    let alone = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    app.select_modelled(alone);
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Joints").is_err());
}

#[test]
fn join_marks_reuse_geometry_until_the_next_edit() {
    let (mut app, _, b) = sharp_corner();
    let marks = |app: &App| app.join_marks(iced::Color::BLACK, iced::Color::WHITE);
    assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
    let cached = app.modeller.join_geometry.clone();
    assert!(cached.get().is_some());
    app.camera.yaw += 0.3;
    app.select_modelled(b);
    assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
    assert!(std::sync::Arc::ptr_eq(&cached, &app.modeller.join_geometry));
    assert!(app.delete_modelled());
    assert!(!std::sync::Arc::ptr_eq(&cached, &app.modeller.join_geometry));
    assert!(marks(&app).is_none());
}

#[test]
fn the_marks_of_hidden_elements_are_hidden_with_them() {
    let (mut app, a, _) = sharp_corner();
    let marks = |app: &App| app.join_marks(iced::Color::BLACK, iced::Color::WHITE);
    assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
    // one mark tells the corner of both walls: it is of the first, and goes with it
    app.select_modelled(a);
    let _ = app.update(Message::HideSelection);
    assert!(marks(&app).is_none(), "{:?}", marks(&app).map(|m| m.unjoined));
    let _ = app.update(Message::ShowAllElements);
    assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
    // a connection goes with what it joins, or by itself
    let mut app = App::default();
    app.new_model("Level 0");
    let line = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.1, height: 0.2 }, roll: 0.0, role: Default::default() });
    let one = app.add_element("Beam", None, line(DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 3.0))).unwrap();
    let two = app.add_element("Beam", None, line(DVec3::new(4.0, 0.0, 3.0), DVec3::new(4.0, 4.0, 3.0))).unwrap();
    // the two are joined where they are drawn: marked while one of them is selected
    app.sel.clear();
    assert!(marks(&app).is_none());
    app.select_modelled(one);
    assert_eq!(marks(&app).unwrap().marks.len(), 1);
    app.select_modelled(one);
    let _ = app.update(Message::HideSelection);
    app.select_modelled(two);
    assert_eq!(marks(&app).map(|m| m.marks.len()), Some(1), "one of its members still shows");
    let _ = app.update(Message::HideSelection);
    assert!(marks(&app).is_none());
}

#[test]
fn a_corner_left_unjoined_is_marked_and_said_as_a_refusal_is() {
    let (mut app, a, b) = sharp_corner();
    // the kernel tells it, and the pane says so
    assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Unjoined);
    let wall_a = app.modeller.model.get(a).unwrap().clone();
    assert_eq!(app.wall_joint_lines(&wall_a, Language::English), [("Wall 2 · end".to_string(), "Not joined".to_string())]);
    // one mark for the corner, where the two ends lie, though both walls tell it
    let corners = app.unjoined_corners();
    assert_eq!(corners.len(), 1);
    assert!((corners[0].1 - glam::Vec3::new(5.0, 0.0, 0.0)).length() < 1e-3, "{}", corners[0].1);
    let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("the mark is drawn");
    assert_eq!(marks.unjoined.len(), 1);
    // it stays while a tool is on, as a refusal does
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    assert_eq!(app.join_marks(iced::Color::BLACK, iced::Color::WHITE).map(|m| m.unjoined.len()), Some(1));
    app.set_model_tool(None);
    // and the hint names both walls while one is selected
    assert!(app.unjoined_hint(Language::English).is_none());
    app.select_modelled(b);
    let hint = app.unjoined_hint(Language::English).unwrap();
    assert!(hint.starts_with("Wall 2 / Wall 1") && hint.contains("too sharp"), "{hint}");
    // a good corner has none of it
    let mut ok = App::default();
    ok.new_model("Level 0");
    ok.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    ok.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
    assert!(ok.unjoined_corners().is_empty() && ok.join_marks(iced::Color::BLACK, iced::Color::WHITE).is_none());
}

fn slab(outline: [(f64, f64); 4], top: f64) -> Shape {
    let outline = outline.iter().map(|(x, y)| DVec2::new(*x, *y)).collect();
    Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None })
}

fn line_of(app: &App, join: bim_core::ElementId) -> (ConnectionKind, bim_core::LineJoin) {
    match &app.modeller.model.get(join).unwrap().shape {
        Shape::Connection(c) => (c.kind, c.line),
        _ => unreachable!(),
    }
}

fn joins(app: &App) -> Vec<bim_core::ElementId> {
    app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
}

#[test]
fn trim_brings_two_walls_together_and_selects_their_join_which_takes_a_filled_gap() {
    use super::grips::{click, ends, modelling};
    use bim_core::EdgeFinish;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let b = app.add_element("Wall", None, wall(DVec2::new(8.0, 2.0), DVec2::new(8.0, 6.0))).unwrap();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlan(level.as_str().into()));
    app.finish_animation();
    app.viewport_size = (1000.0, 800.0);
    app.keep_model_history();
    let before = app.modeller.model.clone();
    let _ = app.update(Message::ModelKey(crate::app::modeller::keys::ModelKey::Trim, Language::English));
    click(&mut app, 1.0, 0.0);
    assert_eq!(app.modeller.pair_edit.as_ref().and_then(|e| e.element).map(|e| e.0), Some(a));
    assert!(app.pair_hint(Language::English).unwrap().contains("second wall"));
    click(&mut app, 8.0, 5.0);
    assert_eq!((ends(&app, a.0), ends(&app, b.0)), ((DVec2::ZERO, DVec2::new(8.0, 0.0)), (DVec2::new(8.0, 0.0), DVec2::new(8.0, 6.0))));
    let join = app.selected_modelled()[0];
    assert_eq!(line_of(&app, join).0, ConnectionKind::Mitre);
    app.keep_model_history();
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1200.0));
        for word in ["Half lap", "No gap", "Prefab, 10 mm"] {
            assert!(ui.find(word).is_ok(), "{word}");
        }
    }
    let _ = app.update(Message::JoinGap(Some(0.01)));
    assert_eq!(app.modeller.model.evaluate(join).unwrap().len(), 1, "the filling");
    let _ = app.update(Message::JoinFinish(EdgeFinish::Lap));
    assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Lap);
    let _ = app.update(Message::JoinFilled(false));
    assert!(app.modeller.model.evaluate(join).unwrap().is_empty());
    let _ = app.update(Message::ElementField(ElementField::JoinGap, "0,02".into()));
    assert_eq!(line_of(&app, join).1.gap, Some(0.02));
    // every change one step back, the trim with its join too
    for _ in 0..5 {
        let _ = app.update(Message::Undo);
    }
    assert_eq!(app.modeller.model, before);
}

#[test]
fn the_finish_and_the_bevel_of_a_selected_join_are_set_in_its_properties() {
    use bim_core::EdgeFinish;
    let mut app = App::default();
    app.new_model("Level 0");
    let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
    let join = app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b))).unwrap();
    app.select_modelled(join);
    app.keep_model_history();
    // the pane offers the three finishes
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        for word in ["Square", "Mitre", "Bevel"] {
            assert!(ui.find(word).is_ok(), "{word}");
        }
    }
    let _ = app.update(Message::JoinFinish(EdgeFinish::Square));
    assert_eq!(line_of(&app, join).1.finish, Some(EdgeFinish::Square));
    // one step back
    let _ = app.update(Message::Undo);
    assert_eq!(line_of(&app, join).1, bim_core::LineJoin::default());
    app.select_modelled(join);
    let _ = app.update(Message::JoinFinish(EdgeFinish::Bevel));
    // a bevel as far out as the corner reaches is a plain mitre
    assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Mitre);
    // the distance shows once it is a bevel, in millimetres
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Bevel distance (mm)").is_ok());
    }
    let _ = app.update(Message::ElementField(ElementField::Bevel, "0,05".into()));
    assert_eq!(line_of(&app, join).1, bim_core::LineJoin { finish: Some(EdgeFinish::Bevel), bevel: Some(0.05), ..Default::default() });
    assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Bevel);
    // nothing at or below zero
    let _ = app.update(Message::ElementField(ElementField::Bevel, "0".into()));
    assert_eq!(line_of(&app, join).1.bevel, Some(0.05));
}

#[test]
fn a_wall_and_a_slab_or_two_slabs_are_joined_from_the_selection() {
    let mut app = App::default();
    app.new_model("Level 0");
    let w = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let floor = app.add_element("Slab", None, slab([(-1.0, -1.0), (6.0, -1.0), (6.0, 1.0), (-1.0, 1.0)], 0.1)).unwrap();
    let far = app.add_element("Slab", None, slab([(20.0, 20.0), (26.0, 20.0), (26.0, 24.0), (20.0, 24.0)], 0.1)).unwrap();
    app.keep_model_history();
    // a wall and a slab: one join, the slab running through
    app.select_modelled_all(&[w, floor]);
    assert!(app.selected_planars());
    let _ = app.update(Message::JoinPlanes("Connection"));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let made = joins(&app);
    assert_eq!(made.len(), 1);
    let primary = |app: &App| match &app.modeller.model.get(made[0]).unwrap().shape {
        Shape::Connection(c) => c.primary,
        _ => unreachable!(),
    };
    assert_eq!(primary(&app), floor);
    // the join is selected, to be turned or finished in the pane; its mark lies where they meet
    assert_eq!(app.selected_modelled(), made);
    let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
    let at = marks.marks.iter().find(|m| m.0 == made[0]).expect("the mark of the join").1;
    assert!(at.x > 0.0 && at.x < 5.0 && at.y.abs() < 0.2, "{at}");
    // pressed again, it is the same join, not another
    app.select_modelled_all(&[w, floor]);
    let _ = app.update(Message::JoinPlanes("Connection"));
    assert_eq!(joins(&app).len(), 1);
    // its properties swap who runs through
    app.select_modelled(made[0]);
    let _ = app.update(Message::SwapJoin);
    assert_eq!(primary(&app), w);
    // not touching: refused as other refusals are, and nothing is made
    app.select_modelled_all(&[floor, far]);
    let _ = app.update(Message::JoinPlanes("Connection"));
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotTouching));
    assert_eq!(joins(&app).len(), 1);
    // two slabs that lie over each other run parallel: square, but no mitre
    let upper = app.add_element("Slab", None, slab([(0.0, -1.0), (7.0, -1.0), (7.0, 1.0), (0.0, 1.0)], 0.2)).unwrap();
    app.select_modelled_all(&[floor, upper]);
    let _ = app.update(Message::JoinPlanes("Connection"));
    let second = *joins(&app).iter().find(|j| **j != made[0]).expect("a join of two slabs");
    app.select_modelled(second);
    let _ = app.update(Message::JoinFinish(bim_core::EdgeFinish::Mitre));
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Parallel));
    assert_eq!(line_of(&app, second).1.finish, None);
    // a column is no planar element
    let (mut app, column, beam) = i_column_and_beam();
    app.select_modelled_all(&[column, beam]);
    assert!(!app.selected_planars());
}

#[test]
fn a_floor_is_joined_in_one_step_with_every_wall_it_stands_into() {
    let mut app = App::default();
    app.new_model("Level 0");
    let along = app.add_element("Along", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let across = app.add_element("Across", None, wall(DVec2::ZERO, DVec2::new(0.0, 4.0))).unwrap();
    let floor = app.add_element("Slab", None, slab([(0.0, 0.0), (6.0, 0.0), (6.0, 5.0), (0.0, 5.0)], 0.1)).unwrap();
    app.settle_modelled();
    app.keep_model_history();
    app.select_modelled(floor);
    let _ = app.update(Message::JoinAgain);
    let joined = |app: &App| {
        let mut to: Vec<_> = app.modeller.model.connections_of(floor).flat_map(|e| match &e.shape { Shape::Connection(c) => c.members().filter(|m| *m != floor).collect::<Vec<_>>(), _ => Vec::new() }).collect();
        to.sort();
        to
    };
    assert_eq!(joined(&app), [along, across]);
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    // asked again, there is nothing left to join
    app.select_modelled_all(&[floor, along, across]);
    let _ = app.update(Message::JoinAgain);
    assert_eq!(joins(&app).len(), 2);
    let _ = app.update(Message::Undo);
    assert!(joins(&app).is_empty(), "one step back");
}

#[test]
fn a_floor_and_the_walls_at_its_edge_are_one_join_that_takes_a_gap_and_undoes_in_one_step() {
    let mut app = App::default();
    app.new_model("Level 0");
    let along = app.add_element("Along", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let across = app.add_element("Across", None, wall(DVec2::ZERO, DVec2::new(0.0, 4.0))).unwrap();
    let floor = app.add_element("Slab", None, slab([(0.0, 0.0), (6.0, 0.0), (6.0, 5.0), (0.0, 5.0)], 0.1)).unwrap();
    app.keep_model_history();
    app.select_modelled_all(&[across, along, floor]);
    assert!(app.selected_planars() && !app.selected_wall_node());
    let _ = app.update(Message::JoinPlanes("Connection"));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let made = joins(&app);
    assert_eq!(made.len(), 1);
    let members = |app: &App| match &app.modeller.model.get(made[0]).unwrap().shape {
        Shape::Connection(c) => c.members().collect::<Vec<_>>(),
        _ => unreachable!(),
    };
    // the floor runs through, the walls stop at it
    assert_eq!(members(&app)[0], floor);
    assert_eq!(members(&app).len(), 3);
    app.select_modelled(made[0]);
    let _ = app.update(Message::JoinGap(Some(0.01)));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    assert_eq!(line_of(&app, made[0]).1.gap, Some(0.01));
    assert!(!app.modeller.model.evaluate(made[0]).unwrap().is_empty(), "the gap is filled");
    let _ = app.update(Message::Undo);
    assert_eq!(line_of(&app, made[0]).1.gap, None);
    let _ = app.update(Message::Undo);
    assert!(joins(&app).is_empty());
}

#[test]
fn three_walls_meeting_at_one_point_are_one_join() {
    let mut app = App::default();
    app.new_model("Level 0");
    let east = app.add_element("East", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let north = app.add_element("North", None, wall(DVec2::ZERO, DVec2::new(0.0, 4.0))).unwrap();
    let west = app.add_element("West", None, wall(DVec2::ZERO, DVec2::new(-3.0, 0.0))).unwrap();
    app.keep_model_history();
    app.select_modelled_all(&[north, east, west]);
    assert!(app.selected_wall_node() && !app.selected_planars());
    let _ = app.update(Message::JoinWallsThrough("Connection"));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let made = joins(&app);
    assert_eq!(made.len(), 1, "one connection of all three");
    let members = |app: &App| match &app.modeller.model.get(made[0]).unwrap().shape {
        Shape::Connection(c) => (c.kind, c.members().collect::<Vec<_>>()),
        _ => unreachable!(),
    };
    // the one picked first runs through, the others stop at its face
    assert_eq!(members(&app), (ConnectionKind::Butt, vec![north, east, west]));
    // selected, and marked where the three meet
    assert_eq!(app.selected_modelled(), made);
    let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
    let at = marks.marks.iter().find(|m| m.0 == made[0]).expect("the mark of the join").1;
    assert!(at.x.abs() < 0.3 && at.y.abs() < 0.3, "{at}");
    let finishes = |app: &App, id| app.modeller.model.wall_joints(id).into_iter().map(|j| j.finish).collect::<Vec<_>>();
    assert!(finishes(&app, east).contains(&WallFinish::Stops), "{:?}", finishes(&app, east));
    // the wall's own list shows how the node is finished
    app.select_modelled(east);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Joints").is_ok() && ui.find("Stops against it").is_ok());
    }
    // another wall runs through: picked in the join's properties
    app.select_modelled(made[0]);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("One runs through").is_ok() && ui.find("All mitred").is_ok());
    }
    let _ = app.update(Message::JoinThrough(west));
    assert_eq!(members(&app).1[0], west);
    assert_eq!(members(&app).1.len(), 3);
    // or all are mitred to the centre
    let _ = app.update(Message::JoinKind(ConnectionKind::Mitre));
    assert_eq!(members(&app).0, ConnectionKind::Mitre);
    assert!(finishes(&app, east).iter().all(|f| *f == WallFinish::Mitre), "{:?}", finishes(&app, east));
    // asked for again with all mitred: the same join changes, no second is made
    app.select_modelled_all(&[north, east, west]);
    let _ = app.update(Message::JoinWallsThrough("Connection"));
    assert_eq!(joins(&app).len(), 1);
    assert_eq!(members(&app).0, ConnectionKind::Butt);
    app.select_modelled_all(&[north, east, west]);
    let _ = app.update(Message::JoinWallsMitre("Connection"));
    assert_eq!(joins(&app).len(), 1);
    assert_eq!(members(&app).0, ConnectionKind::Mitre);
    // walls that do not meet there are refused
    let apart = app.add_element("Apart", None, wall(DVec2::new(30.0, 0.0), DVec2::new(35.0, 0.0))).unwrap();
    app.select_modelled_all(&[north, east, apart]);
    let _ = app.update(Message::JoinWallsThrough("Connection"));
    assert!(app.modeller.refusal.is_some());
    assert_eq!(joins(&app).len(), 1);
}

#[test]
fn connect_frame_joins_the_steel_members_that_meet_in_one_step() {
    let mut app = App::default();
    app.new_model("Level 0");
    let steel = |start: [f64; 3], end: [f64; 3], profile: &str, roll: f64| Shape::Linear(LinearDef { start: DVec3::from(start), end: DVec3::from(end), profile: ProfileDef::steel(profile).unwrap(), roll, role: Default::default() });
    let column = app.add_element("Column", None, steel([0.0, 0.0, 0.0], [0.0, 0.0, 4.0], "HEA 200", std::f64::consts::FRAC_PI_2)).unwrap();
    let beam = app.add_element("Beam", None, steel([0.0, 0.0, 3.0], [5.0, 0.0, 3.0], "IPE 300", 0.0)).unwrap();
    let _secondary = app.add_element("Secondary", None, steel([2.5, 0.0, 3.0], [2.5, 4.0, 3.0], "IPE 200", 0.0)).unwrap();
    app.keep_model_history();
    let before = app.modeller.model.len();
    let _ = app.update(Message::ConnectFrame);
    let kinds: Vec<ConnectionKind> = joins(&app).into_iter().map(|id| line_of(&app, id).0).collect();
    assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::EndPlate(_))).count(), 1, "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::FinPlate(_))).count(), 1, "{kinds:?}");
    // the end plate joins the column and the beam, and says so in the status line
    assert!(app.modeller.model.connections_of(column).any(|e| matches!(&e.shape, Shape::Connection(c) if c.joins(beam) && matches!(c.kind, ConnectionKind::EndPlate(_)))));
    assert!(matches!(&app.status, crate::app::Status::Loaded(said) if said.contains("1 end plate") && said.contains("1 fin plate")), "{:?}", app.status);
    assert!(app.modeller.refusal.is_none());
    // asked again there is nothing to join, and one undo takes all of it back
    let joined = app.modeller.model.clone();
    let _ = app.update(Message::ConnectFrame);
    assert_eq!(app.modeller.model, joined);
    app.keep_model_history();
    let _ = app.update(Message::Undo);
    assert!(joins(&app).iter().all(|id| !matches!(line_of(&app, *id).0, ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_))));
    assert!(app.modeller.model.len() <= before);
}

#[test]
fn a_beam_that_gets_a_smaller_profile_keeps_a_connection_with_bolts_that_fit() {
    use suite_modeller::type_select::TypeSelectMessage;
    let mut app = App::default();
    app.new_model("Level 0");
    let steel = |start: [f64; 3], end: [f64; 3], profile: &str, roll: f64| Shape::Linear(LinearDef { start: DVec3::from(start), end: DVec3::from(end), profile: ProfileDef::steel(profile).unwrap(), roll, role: Default::default() });
    app.add_element("Column", None, steel([0.0, 0.0, 0.0], [0.0, 0.0, 4.0], "HEA 200", std::f64::consts::FRAC_PI_2)).unwrap();
    let beam = app.add_element("Beam", None, steel([0.0, 0.0, 3.0], [5.0, 0.0, 3.0], "IPE 400", 0.0)).unwrap();
    let _ = app.update(Message::ConnectFrame);
    app.keep_model_history();
    let was = joins(&app);
    assert_eq!(was.len(), 1);
    let sizes = line_of(&app, was[0]).0;
    app.select_modelled(beam);
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some("IPE 120".into()))));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    assert_eq!(joins(&app), was);
    assert!(matches!(line_of(&app, was[0]).0, ConnectionKind::EndPlate(_)));
    let model = &app.modeller.model;
    let bolts = model.evaluate(was[0]).unwrap().iter().filter(|p| p.class == bim_core::bolt::CLASS).count();
    assert!(bolts >= 2, "{bolts}");
    // the beam ends at its plate, not at the axis of the column
    assert!(model.evaluate(beam).unwrap()[0].solid.bounds().0.x > 0.09);
    // the profile and the sizes of its connection are one step
    let _ = app.update(Message::Undo);
    assert_eq!(line_of(&app, was[0]).0, sizes);
}

#[test]
fn an_end_plate_goes_against_the_web_of_an_i_section_when_asked() {
    let (mut app, column, beam) = i_column_and_beam();
    app.select_modelled_all(&[column, beam]);
    let _ = app.update(Message::Connect(ConnectionKind::EndPlate(bim_core::join::EndPlate::default()), "End plate"));
    let join = joins(&app)[0];
    let follows = |app: &App| match line_of(app, join).0 {
        ConnectionKind::EndPlate(p) => p.follows_profile,
        _ => panic!("an end plate"),
    };
    assert!(!follows(&app));
    app.select_modelled(join);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Plate against the web").is_ok());
    }
    app.keep_model_history();
    let _ = app.update(Message::JoinOnWeb(true));
    assert!(follows(&app));
    let _ = app.update(Message::Undo);
    assert!(!follows(&app));
}

#[test]
fn a_connector_is_of_a_type_of_the_project_and_follows_a_change_of_it() {
    use bim_library::joint::Param;
    use suite_library::connections::{ConnectionMessage, Field};
    let (mut app, column, beam) = i_column_and_beam();
    app.annotates = true;
    let key = "timber.bracket.beam";
    let types = app.library.connection_types.len();
    app.select_modelled_all(&[column, beam]);
    pick_connector(&mut app, key);
    let of = |app: &App| app.modeller.model.iter().find_map(|e| match &e.shape {
        Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), type_id, .. }) => Some((*j, type_id.clone())),
        _ => None,
    }).expect("a connector");
    assert_eq!(of(&app), (bim_library::joint::entry(key).unwrap().joint, Some(key.to_string())), "made as the catalogue has it: {:?}", app.modeller.refusal);
    assert_eq!((app.library.connection_types.len(), app.library.link_of(key).is_some()), (types + 1, true), "the project has its type now");
    let shows = |app: &App, what: &str| crate::app::test_ui(app, iced::Size::new(1400.0, 1600.0)).find(what).is_ok();
    assert!(!shows(&app, "sizes of its own") && !shows(&app, "eigen maten"));
    // linked to the general library it is not changed here: the edit is taken back, and it is said why
    let _ = app.update(Message::Connection(ConnectionMessage::Pick(key.into())));
    let _ = app.update(Message::Connection(ConnectionMessage::Typed(Field::Size(Param::Thickness), "8".into())));
    assert_eq!((of(&app).0.shown(Param::Thickness), of(&app).1.as_deref()), (6.0, Some(key)));
    assert!(matches!(app.status, crate::app::Status::Error(_)), "{:?}", app.status);
    // its link broken, the type changes in the Library: the connector follows, in the same step
    let _ = app.update(Message::TypeSelect(crate::app::kinds::modeller::type_select::TypeSelectMessage::BreakLink(key.into())));
    let _ = app.update(Message::Connection(ConnectionMessage::Pick(key.into())));
    let _ = app.update(Message::Connection(ConnectionMessage::Typed(Field::Size(Param::Thickness), "8".into())));
    assert_eq!((of(&app).0.shown(Param::Thickness), of(&app).1.as_deref()), (8.0, Some(key)), "{:?}", app.follow_refused);
    let _ = app.update(Message::Undo);
    assert_eq!((of(&app).0.shown(Param::Thickness), of(&app).1.as_deref()), (6.0, Some(key)));
    let _ = app.update(Message::Redo);
    // one given a size of its own is of no type
    let id = connectors(&app)[0].0;
    app.select_modelled(id);
    let _ = app.update(Message::ElementField(ElementField::Joint(Param::Thickness), "10".into()));
    assert_eq!((of(&app).0.shown(Param::Thickness), of(&app).1), (10.0, None));
    assert!(shows(&app, "sizes of its own") || shows(&app, "eigen maten"));
    // the project's own type stands first in the list, and is made of it
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Open(true)));
    assert!(shows(&app, "Of the project") || shows(&app, "Van het project"));
    pick_connector(&mut app, key);
    assert_eq!((of(&app).0.shown(Param::Thickness), of(&app).1.as_deref()), (8.0, Some(key)));
}

#[test]
fn a_join_of_a_wall_and_a_floor_is_let_in_and_gets_a_profile_in_the_pane_one_step_each() {
    use crate::app::kinds::modeller::element_props::JoinInto;
    let mut app = App::default();
    app.new_model("Level 0");
    let w = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(0.0, 4.0))).unwrap();
    let f = app.add_element("Slab", None, slab([(-0.1, 0.0), (5.0, 0.0), (5.0, 4.0), (-0.1, 4.0)], 2.0)).unwrap();
    let join = app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, w, f))).unwrap();
    app.select_modelled(join);
    app.keep_model_history();
    let before = app.modeller.model.clone();
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1600.0));
        for word in ["Against the face", "Let in", "Core to core", "Profile along the edge", "Half lap"] {
            assert!(ui.find(word).is_ok(), "{word}");
        }
    }
    let line = |app: &App| line_of(app, join).1;
    let _ = app.update(Message::JoinGap(Some(0.01)));
    let _ = app.update(Message::JoinInto(JoinInto::Depth));
    assert_eq!((line(&app).gap, line(&app).rebate), (None, Some(0.05)), "{:?}", app.modeller.refusal);
    let _ = app.update(Message::ElementField(ElementField::Rebate, "0,08".into()));
    assert_eq!(line(&app).rebate, Some(0.08));
    let _ = app.update(Message::JoinInto(JoinInto::Core));
    assert_eq!((line(&app).rebate, line(&app).core), (None, Some([0, 0])));
    let _ = app.update(Message::JoinGap(Some(0.01)));
    assert_eq!((line(&app).core, line(&app).gap), (None, Some(0.01)));
    let _ = app.update(Message::JoinEdge(true));
    let edge = |app: &App| match &app.modeller.model.get(join).unwrap().shape {
        Shape::Connection(c) => c.edge.clone(),
        _ => unreachable!(),
    };
    assert!(edge(&app).is_some(), "{:?}", app.modeller.refusal);
    let _ = app.update(Message::ElementField(ElementField::EdgeWidth, "0,06".into()));
    assert_eq!(edge(&app).unwrap().profile, ProfileDef::Rectangle { width: 0.06, height: 0.1 });
    for _ in 0..7 {
        let _ = app.update(Message::Undo);
    }
    assert_eq!(app.modeller.model, before);
}

#[test]
fn the_bolts_in_the_wall_of_a_tube_can_be_set_from_one_side() {
    use bim_library::joint::Param;
    use bim_library::ProfileShape;
    let mut app = App::default();
    app.new_model("Level 0");
    let tube = bim_library::profile::steel_profiles().iter().find(|p| matches!(p.shape, ProfileShape::Rhs { h, b, t, .. } if (h - 0.2).abs() < 1e-9 && (b - 0.2).abs() < 1e-9 && t > 0.007)).expect("a tube of 200").designation.clone();
    let mut member = |name: &str, end: DVec3, start: DVec3, profile: &str| {
        app.add_element(name, None, Shape::Linear(LinearDef { start, end, profile: ProfileDef::steel(profile).unwrap(), roll: 0.0, role: Default::default() })).unwrap()
    };
    let column = member("Column", DVec3::new(0.0, 0.0, 4.0), DVec3::ZERO, &tube);
    let beam = member("Beam", DVec3::new(5.0, 0.0, 2.5), DVec3::new(0.0, 0.0, 2.5), "IPE 300");
    app.select_modelled(column);
    app.select_modelled_all(&[column, beam]);
    pick_connector(&mut app, "steel.end-plate.flush");
    let id = connectors(&app).first().unwrap_or_else(|| panic!("refused: {:?}", app.modeller.refusal)).0;
    let says = |app: &App, text: &str| crate::app::test_ui(app, iced::Size::new(1400.0, 1600.0)).find(text).is_ok();
    let shut_in = "The nuts are inside the hollow section, where they cannot be tightened. Pick blind bolts, or see to an opening.";
    let warned = |app: &App| says(app, shut_in) || says(app, "De moeren zitten in de koker en zijn daar niet aan te draaien. Kies blindbouten, of zorg voor een opening.");
    assert!(warned(&app));
    // the type is said at the top of the pane as well
    let entry = bim_library::joint::entry("steel.end-plate.flush").unwrap();
    assert!(matches!(app.type_choices(openaec_ui::Language::English).unwrap().current, suite_modeller::type_select::Current::Type(t) if t.name == entry.en));
    // one tick: another bolt in a wider hole, and the schedule says what it is
    let _ = app.update(Message::ElementField(ElementField::Joint(Param::Blind), "1".into()));
    let bolts = app.modeller.model.bolts(id);
    assert!(!bolts.is_empty() && bolts.iter().all(|b| b.kind == bim_library::bolt::Kind::Blind), "{bolts:?} {:?}", app.modeller.refusal);
    assert_eq!(connectors(&app)[0].1.shown(Param::Hole), 33.0);
    assert!(!warned(&app) && (says(&app, "Blind bolts") || says(&app, "Blindbouten")));
    let table = app.schedules.iter().find(|s| ["Boutenstaat", "Bolt schedule"].contains(&s.name.as_str())).unwrap();
    assert!(["blindbout", "blind bolt"].contains(&table.rows[0].cells[3].as_deref().unwrap()), "{:?}", table.rows[0]);
    // it has no nut, and its collar is its maker's
    assert!(table.rows[0].cells[4..6].iter().all(|c| c.as_deref().is_none_or(str::is_empty)), "{:?}", table.rows[0]);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.bolts(id).iter().all(|b| b.kind == bim_library::bolt::Kind::Through), "one step");
    app.select_modelled(id);
    assert!(warned(&app));
}
