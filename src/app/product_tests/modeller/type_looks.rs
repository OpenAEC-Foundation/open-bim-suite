//! How a view draws the elements of one type, and whether it draws those of a class by a symbol
//! or by their geometry.

use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::document::PlanKind;
use crate::drawing::view_look::{ClassPart, Field};
use bim_core::{Element, ElementId, LinearDef, ProfileDef, Shape};
use glam::DVec3;
use openaec_ui::Language::English;
use std::sync::Arc;
use suite_modeller::ModelTool;

/// Two walls of 4 m, 2 m apart, each of a type of its own, and the floor plan of their level open.
fn two_types() -> (App, Arc<str>, [String; 2]) {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for y in [0.0, 2.0] {
        click(&mut app, 0.0, y);
        click(&mut app, 4.0, y);
        let _ = app.update(Message::Escape);
    }
    app.select_tool();
    let types: Vec<String> = app.library.buildups.iter().filter(|b| b.role == bim_library::Role::Wall).map(|b| b.id.clone()).take(2).collect();
    for (k, id) in types.iter().enumerate() {
        let mut wall = app.modeller.model.get(ElementId(k as u64 + 1)).unwrap().clone();
        let Shape::Planar(p) = wall.shape else { panic!("a wall") };
        wall.shape = Shape::Planar(p.with_build_up(bim_core::BuildUpDef::from_library(&app.library, id)));
        app.modeller.model.replace(wall).unwrap();
    }
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    app.show_modelled();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    app.settle_modelled();
    let names = [0, 1].map(|k| app.library.name(&types[k], bim_library::Lang::En).unwrap_or_else(|| types[k].clone()));
    assert_ne!(names[0], names[1]);
    (app, plan.as_str().into(), names)
}

fn say(app: &mut App, plan: &Arc<str>, field: Field, text: &str) {
    let _ = app.update(Message::ViewLook(plan.clone(), field, text.into()));
}

/// The elements the drawing of view `plan` leaves out one by one.
fn left_out(app: &mut App, plan: &str) -> Vec<u64> {
    let job = app.cut_job(plan).unwrap();
    let index = job.index.clone().unwrap();
    (1..index.len()).filter(|&u| job.units.get(u) == Some(&true)).filter_map(|u| match index.owner(u) {
        Some(crate::explode::UnitOwner::Element(id)) => Some(id),
        _ => None,
    }).collect()
}

fn lines(app: &mut App, plan: &str) -> usize {
    app.cut_view(plan);
    crate::drawing::drawn(&app.cuts[plan]).count()
}

#[test]
fn a_type_of_wall_is_left_out_of_one_view_alone_and_comes_back_in_one_step() {
    let (mut app, plan, [first, second]) = two_types();
    let level = app.document.levels()[0].path.clone();
    let other = app.document.add_plan(&level).unwrap();
    let all = lines(&mut app, &plan);
    assert!(all > 0 && left_out(&mut app, &plan).is_empty());
    let hidden = Field::Type("IfcWall".into(), first.clone(), ClassPart::Hidden);
    say(&mut app, &plan, hidden.clone(), "on");
    assert_eq!(left_out(&mut app, &plan), [1], "the wall of that type");
    let one = lines(&mut app, &plan);
    assert!(0 < one && one < all, "{one} of {all}");
    assert_eq!(lines(&mut app, &other), all, "the other plan shows both");
    // it stays so in the file
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "walls.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "walls.ifcx".into(), data: Arc::new(bytes) };
    let mut back = App::default();
    back.set_model(Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap()));
    assert_eq!(back.document.view_presentation(&plan)["class_looks"]["IfcWall"]["types"][&first]["hidden"], true);
    assert_eq!(left_out(&mut back, &plan).len(), 1);
    let _ = app.update(Message::Undo);
    assert!(left_out(&mut app, &plan).is_empty(), "one step");
    assert_eq!(lines(&mut app, &plan), all);
    let _ = app.update(Message::Redo);
    assert_eq!(left_out(&mut app, &plan), [1]);
    // another type is another wall
    say(&mut app, &plan, hidden, "");
    say(&mut app, &plan, Field::Type("IfcWall".into(), second, ClassPart::Hidden), "on");
    assert_eq!(left_out(&mut app, &plan), [2]);
}

#[test]
fn a_type_has_pens_of_its_own_over_those_of_its_class() {
    let (mut app, plan, [first, _]) = two_types();
    say(&mut app, &plan, Field::Class("IfcWall".into(), ClassPart::Cut), "0.5");
    say(&mut app, &plan, Field::Class("IfcWall".into(), ClassPart::Colour), "#0000ff");
    say(&mut app, &plan, Field::Type("IfcWall".into(), first, ClassPart::Colour), "#ff0000");
    let looks = app.cut_job(&plan).unwrap().looks.unwrap();
    assert_eq!((looks[&1].color, looks[&2].color), (Some([255, 0, 0]), Some([0, 0, 255])));
    assert_eq!((looks[&1].cut_line.width, looks[&2].cut_line.width), (Some(0.5), Some(0.5)), "the rest is that of the class");
    let _ = app.update(Message::Undo);
    assert_eq!(app.cut_job(&plan).unwrap().looks.unwrap()[&1].color, Some([0, 0, 255]));
}

#[test]
fn the_pane_has_the_types_of_the_kind_picked_and_leaves_one_out_with_its_tick() {
    let (mut app, plan, [first, second]) = two_types();
    let rows = |app: &App| crate::app::test_ui_of(iced::Size::new(400.0, 2400.0), app.look_rows(&plan, app.theme.palette(), English)).find("Type visible").is_ok();
    let _ = app.update(Message::ViewLookClass("IfcWall".into()));
    assert!(!rows(&app), "all of the class first");
    let _ = app.update(Message::ViewLookType(second.clone()));
    assert!(rows(&app));
    let pressed: Vec<Message> = {
        let mut ui = crate::app::test_ui_of(iced::Size::new(400.0, 2400.0), app.look_rows(&plan, app.theme.palette(), English));
        ui.click("Type visible").expect("the tick");
        ui.into_messages().collect()
    };
    for message in pressed {
        let _ = app.update(message);
    }
    assert_eq!(left_out(&mut app, &plan), [2]);
    // a type is one of the class picked: another class starts with all of its own
    let _ = app.update(Message::ViewLookType(first));
    let _ = app.update(Message::ViewLookClass("IfcWall".into()));
    assert!(!rows(&app));
}

#[test]
fn a_door_is_drawn_by_its_swing_or_as_it_stands_and_not_at_all_when_it_is_off() {
    let (mut app, plan, _) = two_types();
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    app.place_opening_at(ModelTool::Door, 2.0, 0.0, 0.0, None);
    app.set_model_tool(None);
    app.settle_modelled();
    app.keep_model_history();
    let door = app.modeller.model.iter().find(|e| e.class() == "IfcDoor").unwrap().id;
    let swing = |app: &App| app.document.view_symbols(&plan).len();
    let by_symbol = (swing(&app), lines(&mut app, &plan));
    assert_eq!(by_symbol.0, 15);
    // as it stands: no swing, and the leaf cut in the wall
    let drawn = Field::Class("IfcDoor".into(), ClassPart::Drawn);
    say(&mut app, &plan, drawn.clone(), "geometry");
    let standing = (swing(&app), lines(&mut app, &plan));
    assert_eq!(standing.0, 0);
    assert!(standing.1 > by_symbol.1, "{standing:?} {by_symbol:?}");
    let _ = app.update(Message::Undo);
    assert_eq!((swing(&app), lines(&mut app, &plan)), by_symbol, "one step");
    // the pane has the choice for a door, and none for a wall
    let choice = |app: &mut App, class: &str| {
        let _ = app.update(Message::ViewLookClass(class.into()));
        crate::app::test_ui_of(iced::Size::new(400.0, 2400.0), app.look_rows(&plan, app.theme.palette(), English)).find("Drawn as").is_ok()
    };
    assert!(choice(&mut app, "IfcDoor") && !choice(&mut app, "IfcWall"));
    // its class off, hidden by itself, or its type left out: no swing stays behind
    let _ = app.update(Message::ClassShown("IfcDoor".into(), false));
    assert_eq!(swing(&app), 0, "the layer off");
    let _ = app.update(Message::ClassShown("IfcDoor".into(), true));
    assert_eq!(swing(&app), 15);
    app.select_modelled(door);
    let _ = app.update(Message::HideSelection);
    assert_eq!(swing(&app), 0, "hidden in the view");
    let _ = app.update(Message::ShowAllElements);
    assert_eq!(swing(&app), 15);
    let scene = app.model.clone().unwrap();
    let props = scene.element_props(door.0);
    if let Some(ty) = crate::drawing::view_look::type_name(&props) {
        say(&mut app, &plan, Field::Type("IfcDoor".into(), ty.into(), ClassPart::Hidden), "on");
        assert_eq!(swing(&app), 0, "its type");
    }
}

fn along(app: &mut App, name: &str, from: DVec3, to: DVec3, profile: ProfileDef) -> ElementId {
    let level = app.document.levels()[0].path.clone();
    let grid = app.modeller.model.grid;
    let e = Element::in_project(&grid, name, Some(level), Shape::Linear(LinearDef { role: Default::default(), start: from, end: to, profile, roll: 0.0 }));
    app.modeller.model.add(e).unwrap()
}

#[test]
fn a_beam_is_drawn_as_one_line_when_the_view_says_so_and_a_column_seen_end_on_stays() {
    let (mut app, plan, _) = two_types();
    let profile = ProfileDef::Rectangle { width: 0.2, height: 0.2 };
    let beam = along(&mut app, "Beam", DVec3::new(0.5, 1.0, 0.6), DVec3::new(3.5, 1.0, 0.6), profile.clone());
    along(&mut app, "Column", DVec3::new(1.0, 1.5, 0.0), DVec3::new(1.0, 1.5, 3.0), profile);
    app.show_modelled();
    app.settle_modelled();
    let before = lines(&mut app, &plan);
    let one = |app: &App| app.cuts[&*plan].inked.iter().filter(|i| i.cut).flat_map(|i| i.lines.iter().map(|l| (l.map(|p| p.map(|v| (v * 1000.0).round())), i.ink))).collect::<Vec<_>>();
    assert!(one(&app).is_empty());
    say(&mut app, &plan, Field::Class("IfcBeam".into(), ClassPart::Colour), "#008000");
    say(&mut app, &plan, Field::Class("IfcBeam".into(), ClassPart::Drawn), "symbol");
    let after = lines(&mut app, &plan);
    let drawn = one(&app);
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert_eq!((drawn[0].0, drawn[0].1.color), ([[500.0, 1000.0], [3500.0, 1000.0]], Some([0, 128, 0])));
    assert_eq!(left_out(&mut app, &plan), [beam.0]);
    assert!(after < before, "{after} of {before}");
    // seen end on there is no line: the column is drawn as it is
    say(&mut app, &plan, Field::Class("IfcColumn".into(), ClassPart::Drawn), "symbol");
    assert_eq!((left_out(&mut app, &plan), lines(&mut app, &plan)), (vec![beam.0], after));
}

#[test]
fn a_structural_plan_draws_its_beams_as_a_line_from_1_to_200_unless_the_view_says_otherwise() {
    use crate::app::common::view_props::ViewField;
    use crate::drawing::view_look::Drawn;
    let (mut app, floor, _) = two_types();
    along(&mut app, "Beam", DVec3::new(0.5, 1.0, 0.6), DVec3::new(3.5, 1.0, 0.6), ProfileDef::Rectangle { width: 0.2, height: 0.2 });
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), PlanKind::Structural, "structure"));
    let plan: Arc<str> = app.document.plans().iter().find(|p| p.kind == PlanKind::Structural).unwrap().path.as_str().into();
    let _ = app.update(Message::OpenPlan(plan.clone()));
    app.settle_modelled();
    // the beam's line, and nothing of its sides, in the drawing as it was cut last
    let lined = |app: &mut App, plan: &str| {
        app.cut_view(plan);
        app.cuts[plan].inked.iter().filter(|i| i.cut).flat_map(|i| i.lines.iter()).any(|l| l.map(|p| p.map(|v| (v * 1000.0).round())) == [[500.0, 1000.0], [3500.0, 1000.0]])
    };
    let scaled = |app: &mut App, scale: &str| {
        let _ = app.update(Message::ViewField(ViewField::Scale, scale.into()));
        let _ = app.update(Message::ViewFieldDone);
    };
    scaled(&mut app, "100");
    assert!(!lined(&mut app, &plan));
    assert_eq!(app.usually_drawn(&plan, "IfcBeam"), Some(Drawn::Geometry));
    scaled(&mut app, "200");
    let small = lines(&mut app, &plan);
    assert!(lined(&mut app, &plan));
    assert_eq!(app.usually_drawn(&plan, "IfcBeam"), Some(Drawn::Symbol), "the pane says what is usual");
    // the scale taken back takes the outline back
    let _ = app.update(Message::Undo);
    assert!(!lined(&mut app, &plan) && lines(&mut app, &plan) > small);
    // what the view was told stays, whatever its scale
    say(&mut app, &plan, Field::Class("IfcBeam".into(), ClassPart::Drawn), "geometry");
    scaled(&mut app, "200");
    assert!(!lined(&mut app, &plan));
    say(&mut app, &plan, Field::Class("IfcBeam".into(), ClassPart::Drawn), "");
    assert!(lined(&mut app, &plan), "told nothing again");
    // another kind of plan draws a beam as it is
    app.document.set_view_scale(&floor, 200.0);
    app.cuts.clear();
    assert!(!lined(&mut app, &floor));
}

#[test]
fn the_piles_of_a_structural_plan_are_marks_or_what_they_are() {
    let mut app = App::default();
    app.new_model("Foundation");
    app.modeller.in_modeller = true;
    let round = ProfileDef::Circle { diameter: 0.3 };
    for x in [0.0, 2.0] {
        along(&mut app, "Pile", DVec3::new(x, 0.0, -18.93), DVec3::new(x, 0.0, -0.93), round.clone());
    }
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), PlanKind::Structural, "structure"));
    let plan: Arc<str> = app.document.plans().iter().find(|p| p.kind == PlanKind::Structural).unwrap().path.as_str().into();
    app.settle_modelled();
    let cut = |app: &mut App| {
        let job = app.cut_job(&plan).unwrap();
        let there = job.model.layers.iter().zip(&job.layers).any(|(layer, on)| layer.name == "IfcPile" && *on);
        there
    };
    let marks = app.document.view_symbols(&plan).len();
    assert!(marks > 0 && !cut(&mut app), "marks, and not the piles themselves");
    say(&mut app, &plan, Field::Class("IfcPile".into(), ClassPart::Drawn), "geometry");
    assert!(app.document.view_symbols(&plan).is_empty() && cut(&mut app), "the piles themselves");
    let _ = app.update(Message::Undo);
    assert_eq!((app.document.view_symbols(&plan).len(), cut(&mut app)), (marks, false), "one step");
}

#[test]
fn at_lod_200_a_steel_member_is_the_box_its_profile_fits_in_and_at_350_its_profile() {
    let (mut app, plan, _) = two_types();
    let steel = bim_library::profile::steel("HEA 200").expect("the profile");
    let profile = ProfileDef::Catalogue { designation: steel.designation.clone(), shape: steel.shape.clone() };
    let column = along(&mut app, "Column", DVec3::new(1.0, 1.0, 0.0), DVec3::new(1.0, 1.0, 3.0), profile.clone());
    let pipe = along(&mut app, "Post", DVec3::new(2.0, 1.0, 0.0), DVec3::new(2.0, 1.0, 3.0), ProfileDef::Circle { diameter: 0.2 });
    let tube = along(&mut app, "Tube", DVec3::new(3.0, 1.0, 0.0), DVec3::new(3.0, 1.0, 3.0), ProfileDef::steel("CHS 114.3x5").expect("the profile"));
    app.show_modelled();
    app.settle_modelled();
    // the area of the cut through an element, in square millimetres
    let area = |app: &mut App, id: ElementId| {
        app.cut_view(&plan);
        let loops: Vec<Vec<[f64; 2]>> = app.cuts[&*plan].fills.iter().filter(|f| f.element == Some(id.0)).flat_map(|f| &f.loops).map(|l| l.iter().map(|p| p.map(f64::from)).collect()).collect();
        (crate::caps::filled_area(&loops) * 1e6).round()
    };
    let (own, post) = (area(&mut app, column), area(&mut app, pipe));
    assert!((5000.0..6000.0).contains(&own), "{own}");
    say(&mut app, &plan, Field::Detail, "outline");
    let boxed = area(&mut app, column);
    assert!((boxed - 200.0 * 190.0).abs() < 50.0, "{boxed}");
    assert_eq!(area(&mut app, pipe), post, "what is round stays round");
    let full = area(&mut app, tube);
    assert!((10_000.0..10_270.0).contains(&full), "a tube is full, not hollow: {full}");
    let kept = app.outlined_model.as_ref().unwrap().2.clone();
    // the model itself is as it was, and another cut takes the same boxes
    app.cuts.clear();
    assert_eq!(area(&mut app, column), boxed);
    assert!(Arc::ptr_eq(&kept, &app.outlined_model.as_ref().unwrap().2));
    say(&mut app, &plan, Field::Detail, "layers");
    assert_eq!(area(&mut app, column), own);
    // one class alone at 200
    say(&mut app, &plan, Field::Class("IfcColumn".into(), ClassPart::Detail), "outline");
    assert_eq!(area(&mut app, column), boxed);
}

#[test]
fn at_lod_200_a_framed_wall_is_one_band_with_its_openings() {
    use bim_core::{Opening, SystemDef};
    let (mut app, plan, _) = two_types();
    let frame = SystemDef { start: glam::DVec2::new(20.0, 0.0), end: glam::DVec2::new(26.0, 0.0), base: 0.0, height: 3.0, spacing: glam::DVec2::ONE, member: glam::DVec2::new(0.05, 0.1), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, grid: None, pitch: 0.0 };
    let mut frame = frame.typed_from(&app.library, "system.timber-frame-140").unwrap();
    frame.openings = vec![Opening { along: 2.0, sill: 0.0, width: 1.0, height: 2.1, framing: None }];
    let deep = frame.thickness();
    let grid = app.modeller.model.grid;
    let id = app.modeller.model.add(bim_core::Element::in_project(&grid, "Frame", None, Shape::System(frame))).unwrap();
    app.show_modelled();
    app.settle_modelled();
    // how many loops the cut through it has, and the area they enclose
    let cut = |app: &mut App| {
        app.cut_view(&plan);
        let loops: Vec<Vec<[f64; 2]>> = app.cuts[&*plan].fills.iter().filter(|f| f.element == Some(id.0)).flat_map(|f| &f.loops).map(|l| l.iter().map(|p| p.map(f64::from)).collect()).collect();
        (loops.len(), crate::caps::filled_area(&loops))
    };
    let parts = cut(&mut app);
    assert!(parts.0 > 2 && parts.1 < 5.0 * deep, "{parts:?}");
    say(&mut app, &plan, Field::Detail, "outline");
    let band = cut(&mut app);
    // a stretch on either side of the opening
    assert!(band.0 == 2 && (band.1 - 5.0 * deep).abs() < 1e-3, "{band:?} {deep}");
    let kept = app.outlined_model.as_ref().unwrap().2.clone();
    app.cuts.clear();
    assert_eq!(cut(&mut app), band);
    assert!(Arc::ptr_eq(&kept, &app.outlined_model.as_ref().unwrap().2), "made once");
    say(&mut app, &plan, Field::Detail, "layers");
    assert_eq!(cut(&mut app), parts);
}
