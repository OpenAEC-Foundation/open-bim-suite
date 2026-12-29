#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::element_props::*;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{ConnectionDef, ConnectionKind, Opening, PlanarDef, ProfileDef, Shape};


use suite_modeller::ModelTool;

use bim_core::{ElementId, LinearDef, Refusal};

use glam::{DVec2, DVec3};

pub fn type_in(app: &mut App, field: ElementField, typed: &str) {
    let _ = app.update(Message::ElementField(field, typed.into()));
}

/// A new model with a 5 m wall, selected.
pub fn wall_selected() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }))
        .unwrap();
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    app
}

pub fn wall(app: &App) -> PlanarDef {
    let Shape::Planar(p) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    p
}

pub fn wall_selected_def() -> PlanarDef {
    wall(&wall_selected())
}

/// A new model with a timber frame 7.2 m long with a window in it, selected.
pub fn frame_selected() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let generic = bim_core::SystemDef { start: DVec2::ZERO, end: DVec2::new(7.2, 0.0), base: 0.0, height: 2.7, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: vec![window], breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let frame = generic.typed_from(&bim_library::Library::starter(), "system.timber-frame-140").unwrap();
    app.add_element("Frame", None, Shape::System(frame)).unwrap();
    app.select_modelled(ElementId(1));
    app
}

pub fn frame(app: &App) -> bim_core::SystemDef {
    let Shape::System(s) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    s
}


/// The pane of an element is about that element: the section box, the file, its geometry and its
/// bounds are the model's, and stand there when nothing is picked and no tool places anything.
#[test]
fn the_pane_of_an_element_has_nothing_of_the_file_or_the_section_box() {
    let mut app = wall_selected();
    app.side_tab = crate::app::SideTab::Properties;
    if !app.section_on {
        let _ = app.update(Message::ToggleSection);
    }
    let shows = |app: &App| ["Z max", "Format", "Vertices", "Up axis"].map(|row| crate::app::test_ui(app, iced::Size::new(1400.0, 3000.0)).find(row).is_ok());
    app.select_modelled(ElementId(1));
    assert!(app.section_on && app.has_selection());
    assert_eq!(shows(&app), [false; 4], "a wall is selected");
    let _ = app.update(Message::Escape);
    assert!(!app.has_selection());
    assert_eq!(shows(&app), [true; 4], "nothing is selected");
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    assert_eq!(shows(&app), [false; 4], "a wall is about to be placed");
}
#[test]
fn a_thickness_typed_changes_nothing_its_type_gives_it_and_a_height_typed_changes_the_wall() {
    let mut app = wall_selected();
    assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Thickness), "0.200");
    // the thickness is what the type gives: typing in it changes nothing
    type_in(&mut app, ElementField::Thickness, "0,3");
    assert_eq!(wall(&app).thickness, 0.2);
    // the height is the wall's own
    type_in(&mut app, ElementField::Height, "2,5");
    assert!(app.defined().is_some(), "still selected");
    let volume = app.modeller.model.evaluate(ElementId(1)).unwrap()[0].solid.volume();
    assert!((volume - 5.0 * 2.5 * 0.2).abs() < 1e-9);
}

#[test]
fn a_value_the_kernel_refuses_is_kept_in_the_field_and_not_used() {
    let mut app = wall_selected();
    for typed in ["0", "-1", "abc", ""] {
        type_in(&mut app, ElementField::Height, typed);
        assert_eq!(wall(&app), wall_selected_def(), "{typed:?}");
        assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), typed);
    }
    type_in(&mut app, ElementField::Height, "0");
    assert_eq!(app.modeller.refusal, Some(Refusal::NotPositive));
    let _ = app.update(Message::ElementFieldDone);
    assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), "3.000");
}

#[test]
fn doors_and_windows_are_added_typed_and_removed() {
    let mut app = wall_selected();
    let _ = app.update(Message::AddOpening(true));
    let _ = app.update(Message::AddOpening(false));
    // the window in the middle overlaps the door there: refused, the wall keeps one opening
    assert_eq!(wall(&app).openings.len(), 1);
    assert_eq!(app.modeller.refusal, Some(Refusal::OpeningsOverlap));
    type_in(&mut app, ElementField::Along(0), "0.5");
    assert_eq!(wall(&app).openings[0], Opening { along: 0.5, sill: 0.0, width: 0.9, height: 2.1, framing: None });
    let _ = app.update(Message::AddOpening(false));
    assert_eq!(wall(&app).openings.len(), 2);
    assert_eq!(wall(&app).openings[1], Opening { along: 1.9, sill: 0.9, width: 1.2, height: 1.2, framing: None });
    let volume = app.modeller.model.evaluate(ElementId(1)).unwrap()[0].solid.volume();
    assert!((volume - (15.0 - 0.9 * 2.1 - 1.2 * 1.2) * 0.2).abs() < 1e-9);
    let _ = app.update(Message::RemoveOpening(0));
    assert_eq!(wall(&app).openings.len(), 1);
}

#[test]
fn a_join_changes_kind_and_its_end_plate_takes_typed_sizes() {
    let mut app = App::default();
    app.new_model("Level 0");
    let column = app
        .add_element("Column", None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }))
        .unwrap();
    let beam = app
        .add_element("Beam", None, Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.5), end: DVec3::new(5.0, 0.0, 2.5), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() }))
        .unwrap();
    let joint = app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, beam))).unwrap();
    let kind = |app: &App| match &app.modeller.model.get(joint).unwrap().shape {
        Shape::Connection(c) => c.kind,
        _ => unreachable!(),
    };
    // a butt to an end plate, in the Definition section: the join gets a body of its own
    app.select_modelled(joint);
    let _ = app.update(Message::JoinKind(ConnectionKind::EndPlate(bim_core::join::EndPlate::default())));
    assert!(matches!(kind(&app), ConnectionKind::EndPlate(_)));
    assert_eq!(app.modeller.model.evaluate(joint).unwrap().len(), 9, "a plate, four bolts and the four welds of the member on the plate");
    assert_eq!(app.defined().map(|e| e.id), Some(joint), "still selected");
    type_in(&mut app, ElementField::PlateThickness, "0,02");
    type_in(&mut app, ElementField::BoltRows, "3");
    let ConnectionKind::EndPlate(plate) = kind(&app) else { panic!() };
    assert_eq!((plate.thickness, plate.rows), (0.02, 3));
    type_in(&mut app, ElementField::BoltRows, "2,5");
    let ConnectionKind::EndPlate(plate) = kind(&app) else { panic!() };
    assert_eq!(plate.rows, 3, "not a whole number of bolts: kept");
    // to a fin plate: a plate, three bolts and a weld on each side of the plate, a hinge; two bolts typed
    let _ = app.update(Message::JoinKind(ConnectionKind::FinPlate(bim_core::join::FinPlate::default())));
    assert_eq!((app.modeller.model.evaluate(joint).unwrap().len(), kind(&app).fixity()), (6, Some(bim_core::Fixity::Pinned)));
    type_in(&mut app, ElementField::BoltRows, "2");
    type_in(&mut app, ElementField::PlateMargin, "0.05");
    let ConnectionKind::FinPlate(plate) = kind(&app) else { panic!() };
    assert_eq!((plate.rows, plate.edge), (2, 0.05));
    assert_eq!(app.modeller.model.evaluate(joint).unwrap().len(), 5, "a plate, two bolts and its two welds");
    // and back to a mitre
    let _ = app.update(Message::JoinKind(ConnectionKind::Butt));
    assert_eq!(kind(&app), ConnectionKind::Butt);
}

#[test]
fn a_timber_frame_takes_a_door_and_a_window_and_a_curtain_wall_none() {
    use bim_core::SystemDef;
    let mut app = App::default();
    app.new_model("Level 0");
    let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
    app.select_modelled(id);
    let system = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::System(s) => s,
        _ => panic!(),
    };
    // a curtain wall has no openings to add
    let _ = app.update(Message::AddOpening(false));
    assert!(system(&app).openings.is_empty());
    assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
    {
        // 5 m in prefab units of at most 3300, on the stud lines
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Prefab units").is_ok() && ui.find("2400 + 2600").is_ok());
    }
    let _ = app.update(Message::AddOpening(false));
    assert_eq!(system(&app).openings, [Opening { along: 1.9, sill: 0.9, width: 1.2, height: 1.2, framing: None }]);
    // its header: a member as deep as the studs, 200 high, over the window and its trimmers
    let header = |app: &App| {
        app.modeller.model.evaluate(id).unwrap().iter().any(|p| {
            let (lo, hi) = p.solid.bounds();
            p.material.as_deref() == Some("timber") && (hi.z - lo.z - 0.2).abs() < 1e-9 && (lo.z - 2.1).abs() < 1e-9
        })
    };
    assert!(header(&app));
    type_in(&mut app, ElementField::Along(0), "0.5");
    assert_eq!(system(&app).openings[0].along, 0.5);
    let _ = app.update(Message::AddOpening(true));
    assert_eq!(system(&app).openings.len(), 2, "a door in the middle beside the window");
    let _ = app.update(Message::RemoveOpening(0));
    assert_eq!(system(&app).openings, [Opening { along: 2.05, sill: 0.0, width: 0.9, height: 2.1, framing: None }]);
    // the right pane lists it with its fields and the buttons to add more
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Door 1").is_ok() && ui.find("Add window").is_ok());
}

#[test]
fn a_timber_frame_against_the_side_of_another_shows_its_t_junction() {
    use bim_core::system::tees;
    use bim_core::SystemDef;
    let mut app = App::default();
    app.new_model("Level 0");
    let frame = |app: &App, start: DVec2, end: DVec2, id: &str| {
        let s = SystemDef { start, end, base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        Shape::System(s.typed_from(&app.library, id).unwrap())
    };
    let outer = frame(&app, DVec2::ZERO, DVec2::new(4.8, 0.0), "system.timber-frame-140");
    let inner = frame(&app, DVec2::new(2.4, 0.0), DVec2::new(2.4, 3.0), "system.timber-frame-internal-89");
    let x = app.add_element("Timber frame", None, outer).unwrap();
    // alone nothing stands against it, and its two units meet in the middle
    app.select_modelled(x);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("2400 + 2400").is_ok() && ui.find("Frames against it").is_err());
    }
    let y = app.add_element("Inner wall", None, inner).unwrap();
    let model = &app.modeller.model;
    assert_eq!(tees(model, model.get(y).unwrap()).ends, [Some(x), None]);
    // the one that runs through: one frame against it, and its units meet clear of it
    app.select_modelled(x);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Frames against it").is_ok() && ui.find("T junction at start").is_err());
        assert!(ui.find("1800 + 3000").is_ok());
    }
    // what the viewer shows is the model's: its plywood left out across the other's frame
    let boarded = |app: &App| app.modeller.model.evaluate(x).unwrap().iter().filter(|p| p.material.as_deref() == Some("plywood")).map(|p| p.solid.bounds()).any(|(lo, hi)| lo.x < 2.44 && hi.x > 2.36);
    assert!(!boarded(&app));
    // the one that stands against it says at which end
    app.select_modelled(y);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("T junction at start").is_ok() && ui.find("Stands against the other").is_ok());
        assert!(ui.find("T junction at end").is_err() && ui.find("Frames against it").is_err());
    }
    // made higher it no longer stands against the other, which is whole again
    type_in(&mut app, ElementField::Height, "3");
    let model = &app.modeller.model;
    assert_eq!(tees(model, model.get(y).unwrap()).ends, [None, None]);
    assert!(boarded(&app));
    app.select_modelled(x);
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("2400 + 2400").is_ok() && ui.find("Frames against it").is_err());
}

#[test]
fn two_timber_frames_at_a_corner_show_which_runs_through() {
    use bim_core::system::{corners, Meeting};
    use bim_core::SystemDef;
    let mut app = App::default();
    app.new_model("Level 0");
    let frame = |app: &App, start: DVec2, end: DVec2| {
        let s = SystemDef { start, end, base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        Shape::System(s.typed_from(&app.library, "system.timber-frame-140").unwrap())
    };
    let (long, short) = (frame(&app, DVec2::ZERO, DVec2::new(4.8, 0.0)), frame(&app, DVec2::new(4.8, 0.0), DVec2::new(4.8, 3.0)));
    let x = app.add_element("Timber frame", None, long).unwrap();
    // alone it has no corner, and is as long as it is drawn
    app.select_modelled(x);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("2400 + 2400").is_ok() && ui.find("Corner at end").is_err());
    }
    let y = app.add_element("Timber frame", None, short).unwrap();
    let model = &app.modeller.model;
    assert_eq!(corners(model, model.get(x).unwrap()), [None, Some(Meeting { with: y, through: true })]);
    // the longer one runs on to the outer face of the other's frame: 70 mm longer
    app.select_modelled(x);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Corner at end").is_ok() && ui.find("Runs through").is_ok() && ui.find("Corner at start").is_err());
        assert!(ui.find("2400 + 2470").is_ok());
    }
    // the other stops at its inner face: 70 mm shorter
    app.select_modelled(y);
    {
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Corner at start").is_ok() && ui.find("Stops against the other").is_ok());
        assert!(ui.find("2930").is_ok());
    }
    // what the viewer shows is the model's: the frame that runs through, redrawn to the corner
    let reach = |app: &App, id| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.material.as_deref() == Some("timber")).map(|p| p.solid.bounds().1.x).fold(f64::MIN, f64::max);
    assert!((reach(&app, x) - 4.87).abs() < 1e-9);
    // a frame made higher no longer makes the corner
    type_in(&mut app, ElementField::Height, "3");
    let model = &app.modeller.model;
    assert_eq!(corners(model, model.get(x).unwrap()), [None, None]);
    assert!((reach(&app, x) - 4.8).abs() < 1e-9);
}

#[test]
fn a_grade_typed_is_kept_with_the_member_and_shown_in_its_properties() {
    let mut app = App::default();
    app.new_model("Level 0");
    let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.8), end: DVec3::new(4.0, 0.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
    let id = app.add_element("Beam", None, beam).unwrap();
    app.select_modelled(id);
    type_in(&mut app, ElementField::Grade, " S355 ");
    assert_eq!(app.modeller.model.get(id).unwrap().grade.as_deref(), Some("S355"));
    // emptied: not given
    type_in(&mut app, ElementField::Grade, "");
    assert_eq!(app.modeller.model.get(id).unwrap().grade, None);
}

#[test]
fn a_name_typed_renames_the_element() {
    let mut app = wall_selected();
    type_in(&mut app, ElementField::Name, "Party wall");
    assert_eq!(app.modeller.model.get(ElementId(1)).unwrap().name, "Party wall");
    type_in(&mut app, ElementField::Name, "  ");
    assert_eq!(app.modeller.model.get(ElementId(1)).unwrap().name, "Party wall");
}

#[test]
fn an_opening_of_a_timber_frame_takes_a_framing_of_its_own() {
    use ElementField as F;
    let mut app = frame_selected();
    // it shows what its type gives it
    let nominal = frame(&app).system_type.unwrap().framing.unwrap().header;
    assert_eq!(value(&Shape::System(frame(&app)), F::OpeningHeader(0)), Some(nominal));
    assert_eq!(value(&Shape::System(frame(&app)), F::OpeningKings(0)), Some(1.0));
    type_in(&mut app, F::OpeningHeader(0), "0,3");
    type_in(&mut app, F::OpeningKings(0), "2");
    type_in(&mut app, F::OpeningTrimmers(0), "2");
    let own = frame(&app).openings[0].framing.expect("a framing of its own");
    assert_eq!((own.header, own.kings, own.trimmers), (Some(0.3), Some(2), Some(2)));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    // three either side is not a framing; back to one is the type's again
    type_in(&mut app, F::OpeningKings(0), "3");
    assert_eq!(frame(&app).openings[0].studs_beside(), (2, 2));
    type_in(&mut app, F::OpeningKings(0), "1");
    assert_eq!(frame(&app).openings[0].framing.unwrap().kings, None);
    let _ = app.update(Message::ResetOpeningFraming(0));
    assert_eq!(frame(&app).openings[0].framing, None);
}

#[test]
fn a_timber_frame_takes_the_unit_joints_asked_for() {
    use ElementField as F;
    let mut app = frame_selected();
    let units = |app: &App| bim_core::system::joined_units(&app.modeller.model, app.modeller.model.get(ElementId(1)).unwrap()).unwrap();
    let before = units(&app);
    let _ = app.update(Message::AddBreak);
    assert_eq!(frame(&app).breaks.len(), 1);
    assert_eq!(units(&app).len(), before.len() + 1, "{:?} after {before:?}", units(&app));
    // typed in: the joint goes there, and the first unit is as long
    type_in(&mut app, F::Break(0), "4,8");
    assert_eq!(frame(&app).breaks, vec![4.8]);
    assert!(units(&app).iter().scan(0.0, |at, u| { *at += u; Some(*at) }).any(|at| (at - 4.8).abs() < 1e-9), "{:?}", units(&app));
    // in the window's framing it cannot be made: refused, and the frame stays as it was
    type_in(&mut app, F::Break(0), "1,8");
    assert_eq!(frame(&app).breaks, vec![4.8]);
    assert_eq!(app.modeller.refusal, Some(Refusal::NoUnitJoint));
    let _ = app.update(Message::RemoveBreak(0));
    assert!(frame(&app).breaks.is_empty());
    assert_eq!(units(&app), before);
}

#[test]
fn a_floor_system_is_sketched_gets_openings_and_keeps_its_place_mirrored() {
    use suite_modeller::transform::{transformed, Map};
    let mut app = App::default();
    app.new_model("Level 0");
    let generic = bim_core::SystemDef { start: DVec2::ZERO, end: DVec2::new(4.8, 0.0), base: 3.0, height: 6.0, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let floor = generic.laid(app.library.system_type("system.hollow-core-200").unwrap()).unwrap();
    let id = app.add_element("Floor", None, Shape::System(floor)).unwrap();
    app.select_modelled(id);
    let system = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::System(s) => s,
        _ => panic!("a system"),
    };
    let volume = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let whole = volume(&app);
    // its sketch opens on its rectangle, and finished it is laid in that outline
    assert!(app.sketchable(id));
    app.open_sketch(id);
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 4);
    app.finish_sketch();
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none());
    assert_eq!(system(&app).outline.len(), 4);
    // an opening and a round one, in its middle
    let _ = app.update(Message::SetDivision(bim_core::Division::Centred));
    assert!(matches!(&app.modeller.model.get(id).unwrap().shape, Shape::System(s) if s.division == Some(bim_core::Division::Centred)));
    let _ = app.update(Message::AddRecess(false));
    let _ = app.update(Message::AddRecess(true));
    let s = system(&app);
    assert_eq!(s.openings.len(), 2);
    assert!((s.openings[0].along - 2.1).abs() < 1e-9 && (s.openings[0].sill - 2.7).abs() < 1e-9 && s.openings[1].framing.is_some_and(|f| f.round));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    // 600 wide in a floor of slabs: whole slabs stop at it, in trimmers
    assert!(volume(&app) < whole - 0.6 * 0.6 * 0.2);
    assert!(app.modeller.model.evaluate(id).unwrap().iter().any(|p| p.material.as_deref() == Some("steel")));
    // mirrored in the line x = 6 it covers 7.2 to 12, its openings mirrored with it
    let mirrored = transformed(&Shape::System(s.clone()), &Map::Flip { on: DVec2::new(6.0, 0.0), along: DVec2::Y }).unwrap();
    let Shape::System(m) = &mirrored else { panic!("a system") };
    let parts = bim_core::system::parts(m).unwrap();
    let (lo, hi) = parts.iter().map(|p| p.solid.bounds()).fold((glam::DVec3::splat(f64::INFINITY), glam::DVec3::splat(f64::NEG_INFINITY)), |acc, b| (acc.0.min(b.0), acc.1.max(b.1)));
    assert!((lo.x - 7.2).abs() < 0.02 && (hi.x - 12.0).abs() < 0.02 && lo.y.abs() < 0.02 && (hi.y - 6.0).abs() < 0.02, "{lo} {hi}");
    let before: f64 = bim_core::system::parts(&s).unwrap().iter().map(|p| p.solid.volume()).sum();
    let after: f64 = parts.iter().map(|p| p.solid.volume()).sum();
    assert!((before - after).abs() < 1e-6, "{before} {after}");
}

/// Types `typed` in a field of the right pane letter by letter, as its text field sends it.
fn by_letter(app: &mut App, field: ElementField, typed: &str) {
    for end in 1..=typed.len() {
        let _ = app.update(Message::ElementTyping(field, typed[..end].into()));
    }
}

#[test]
fn a_size_typed_waits_until_its_field_is_done_and_is_one_step() {
    let mut app = wall_selected();
    let before = app.modeller.model.clone();
    // 1200 mm, letter by letter: never 1 or 12 mm in between
    for typed in ["1 mm", "12 mm", "120 mm", "1200 mm"] {
        let _ = app.update(Message::ElementTyping(ElementField::Height, typed.into()));
        assert_eq!(app.modeller.model, before, "{typed}");
        assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), typed, "the field keeps it");
    }
    let _ = app.update(Message::ElementFieldDone);
    let PlanarForm::Wall { height, .. } = wall(&app).form else { panic!() };
    assert_eq!(height, 1.2);
    assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), "1.200");
    // one step, back and forth
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model, before);
    let _ = app.update(Message::Redo);
    let PlanarForm::Wall { height, .. } = wall(&app).form else { panic!() };
    assert_eq!(height, 1.2);
    // Escape drops what is typed; so does Escape of the window, and the wall stays selected
    app.select_modelled(ElementId(1));
    for drop in [Message::ElementFieldDrop, Message::Escape] {
        by_letter(&mut app, ElementField::Height, "2,8");
        let _ = app.update(drop);
        assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), "1.200");
        let _ = app.update(Message::ElementFieldDone);
        assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), "1.200");
    }
}

#[test]
fn a_size_typed_is_used_on_its_own_element_before_something_else_is_done() {
    let mut app = wall_selected();
    let two = app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, 4.0), end: DVec2::new(5.0, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    let height = |app: &App, id: ElementId| match &app.modeller.model.get(id).unwrap().shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) => *height,
        _ => panic!("a wall"),
    };
    app.select_modelled(ElementId(1));
    // the cursor over the view and the time do not use it
    by_letter(&mut app, ElementField::Height, "2,5");
    let _ = app.update(Message::Tick);
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Hover { x: 10.0, y: 10.0, width: 100.0, height: 100.0 }));
    assert_eq!(height(&app, ElementId(1)), 3.0);
    // the selection dropped: used first, on the wall it was typed for
    let _ = app.update(Message::DropSelection);
    assert_eq!((height(&app, ElementId(1)), height(&app, two)), (2.5, 3.0));
    // another field begun: the first is used, and the other waits
    app.select_modelled(two);
    by_letter(&mut app, ElementField::Height, "2,6");
    by_letter(&mut app, ElementField::Base, "0,5");
    assert_eq!(height(&app, two), 2.6);
    // Undo while the other waits takes that one back, and not the height with it
    let _ = app.update(Message::Undo);
    assert_eq!(height(&app, two), 2.6);
    let base = |app: &App| match app.modeller.model.get(two).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, .. }, .. }) => base,
        _ => panic!("a wall"),
    };
    assert_eq!(base(&app), 0.0);
    let _ = app.update(Message::Undo);
    assert_eq!(height(&app, two), 3.0);
}

#[test]
fn a_bar_spacing_typed_makes_the_bars_once() {
    let mut app = App::default();
    app.new_model("Level 0");
    let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
    let id = app.add_element("Beam", None, beam).unwrap();
    app.select_modelled(id);
    let _ = app.update(Message::Reinforce(true));
    app.select_modelled(id);
    let spacing = |app: &App| app.modeller.model.get(id).unwrap().reinforcement.unwrap().spacing;
    let was = spacing(&app);
    let mut made = Vec::new();
    for typed in ["1 mm", "10 mm", "100 mm"] {
        let _ = app.update(Message::ElementTyping(ElementField::StirrupSpacing, typed.into()));
        made.push(spacing(&app));
    }
    assert_eq!(made, [was; 3], "no bars at 1 mm and none at 10 mm");
    let _ = app.update(Message::ElementFieldDone);
    assert_eq!(spacing(&app), 0.1);
}

/// A name is no size: it follows its letters, as one step.
#[test]
fn a_name_typed_follows_its_letters() {
    let mut app = wall_selected();
    // (drawing the wall is a step of its own)
    app.keep_model_history();
    let name = |app: &App| app.modeller.model.get(ElementId(1)).unwrap().name.clone();
    let was = name(&app);
    for typed in ["F", "Fr", "Fro"] {
        let _ = app.update(Message::ElementTyping(ElementField::Name, typed.into()));
        assert_eq!(name(&app), typed);
    }
    let _ = app.update(Message::ElementFieldDone);
    let _ = app.update(Message::Undo);
    assert_eq!(name(&app), was);
}

/// The field itself says when it is left: with a click elsewhere, with Tab and with Escape, and
/// not with a click in it.
#[test]
fn a_field_tells_that_it_is_left() {
    use iced::keyboard::{key::Named, Key};
    use iced::widget::{column, space, text_input};
    use iced_test::runtime::UserInterface;
    use iced_test::simulator::{click, tap_key};
    let said = |then: Vec<iced::Event>, at: iced::Point| {
        let field = text_input("", "150").on_input(|t| Message::ElementTyping(ElementField::Height, t)).on_submit(Message::ElementFieldDone);
        let field = suite_modeller::leaving::leaving(field, Message::ElementFieldDone, Message::ElementFieldDrop, Message::ElementFieldTab);
        let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(12.0)));
        let view: iced::Element<'_, Message> = column![field, space().height(100.0)].into();
        let mut ui = UserInterface::build(view, iced::Size::new(200.0, 200.0), Default::default(), &mut renderer);
        let mut messages = Vec::new();
        let mut send = |events: Vec<iced::Event>, at: iced::Point| {
            let _ = ui.update(&events, iced::mouse::Cursor::Available(at), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
        };
        send(click().collect(), iced::Point::new(20.0, 8.0));
        send(then, at);
        messages.iter().map(|m| format!("{m:?}")).collect::<Vec<_>>()
    };
    let (inside, beside) = (iced::Point::new(30.0, 8.0), iced::Point::new(30.0, 150.0));
    let key = |k: Named| tap_key(Key::Named(k), None).collect::<Vec<_>>();
    assert!(said(click().collect(), inside).is_empty());
    assert_eq!(said(click().collect(), beside), ["ElementFieldDone"]);
    assert_eq!(said(key(Named::Escape), inside), ["ElementFieldDrop"]);
    assert_eq!(said(key(Named::Tab), inside), ["ElementFieldTab(false)"]);
    assert_eq!(said(key(Named::Enter), inside), ["ElementFieldDone"]);
}
