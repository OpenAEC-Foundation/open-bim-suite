#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::structure::*;
use bim_core::{ElementId, LinearDef, Model, Shape};


use bim_core::{Element, ProfileDef, TileGrid};

use glam::DVec3;

pub fn model() -> Model {
    let grid = TileGrid::default();
    let mut model = Model::new(grid);
    let mut add = |name: &str, grade: Option<&str>, start: DVec3, end: DVec3, profile: ProfileDef| {
        let mut e = Element::in_project(&grid, name, Some("ground".into()), Shape::Linear(LinearDef { start, end, profile, roll: 0.0, role: Default::default() }));
        e.grade = grade.map(str::to_string);
        model.add(e).unwrap()
    };
    let pile = |x: f64, y: f64| (DVec3::new(x, y, -18.93), DVec3::new(x, y, -0.93));
    let round = || ProfileDef::Circle { diameter: 0.3 };
    // two rows of piles, given out of order
    for (x, y) in [(6.0, 0.0), (0.0, 5.0), (0.0, 0.0), (6.0, 5.02)] {
        let (a, b) = pile(x, y);
        add("Pile", Some("C35/45"), a, b, round());
    }
    // a foundation beam over the lower row, its top 430 under the level, drawn from right to left
    add("Beam", Some("C30/37"), DVec3::new(6.0, 0.0, -0.68), DVec3::new(0.0, 0.0, -0.68), ProfileDef::Rectangle { width: 0.4, height: 0.5 });
    // a beam running up the sheet and a column standing on the level
    add("Beam", None, DVec3::new(3.0, 0.0, 2.6), DVec3::new(3.0, 5.0, 2.6), ProfileDef::Rectangle { width: 0.2, height: 0.4 });
    add("Column", Some("S355"), DVec3::new(3.0, 2.0, 0.0), DVec3::new(3.0, 2.0, 3.0), ProfileDef::steel("HEA 200").unwrap());
    model
}

/// A column that hangs under its storey and stands on the one below is no pile. Registered as
/// one by hand it is, until it is taken out again, one step each; a column that goes into the
/// ground is a pile by itself and offers no way out.
#[test]
fn a_column_of_a_storey_is_a_pile_only_when_registered_and_can_be_taken_out_again() {
    use crate::app::{App, Message};
    use bim_core::LinearKind;
    let mut app = App::default();
    app.new_model("Ground");
    let ground = app.document.levels()[0].elevation;
    let first = app.document.add_level("First", ground + 4.0).unwrap();
    let storey = app.document.levels()[first].path.clone();
    let grid = app.modeller.model.grid;
    let column = |x: f64, foot: f64, head: f64| Element::in_project(&grid, "Column", Some(storey.to_string()), Shape::Linear(LinearDef { role: Default::default(),
        start: DVec3::new(x, 0.0, ground + foot), end: DVec3::new(x, 0.0, ground + head), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0 }));
    let standing = app.modeller.model.add(column(0.0, 0.0, 3.4)).unwrap();
    let driven = app.modeller.model.add(column(5.0, -12.0, -0.5)).unwrap();
    app.show_modelled();
    app.settle_modelled();
    let kind = |app: &App, id| app.modeller.model.get(id).unwrap().linear_kind();
    assert_eq!((kind(&app, standing), kind(&app, driven)), (Some(LinearKind::Column), Some(LinearKind::Pile)));

    // with both selected there is something to register, and with that done to take out
    let switches = |app: &App| app.pile_switches(&[standing, driven], openaec_ui::Language::English).len();
    app.select_modelled(standing);
    assert_eq!((switches(&app), app.may_release_pile(app.modeller.model.get(standing).unwrap())), (1, false));
    let _ = app.update(Message::DesignatePiles);
    assert_eq!(kind(&app, standing), Some(LinearKind::Pile));
    assert_eq!(app.selected_modelled(), vec![standing], "it stays selected");
    assert_eq!((switches(&app), app.may_release_pile(app.modeller.model.get(standing).unwrap())), (1, true));
    assert!(!app.may_release_pile(app.modeller.model.get(driven).unwrap()));
    let _ = app.update(Message::ReleasePiles);
    assert_eq!(kind(&app, standing), Some(LinearKind::Column));
    let _ = app.update(Message::Undo);
    assert_eq!(kind(&app, standing), Some(LinearKind::Pile));
    let _ = app.update(Message::Redo);
    assert_eq!(kind(&app, standing), Some(LinearKind::Column));

    app.select_modelled(driven);
    let _ = app.update(Message::ReleasePiles);
    assert_eq!(kind(&app, driven), Some(LinearKind::Pile));
}

#[test]
fn pile_legend_renvooi_edits_print_and_survive_ifcx_reopening() {
    use crate::app::{App, Message};
    use crate::document::PileLegendField;
    use crate::loaders::{load_with, Progress, Source};
    use std::sync::Arc;
    let mut app = App::default();
    app.new_model("Foundation");
    let level = app.document.levels()[0].path.clone();
    let grid = app.modeller.model.grid;
    let mut e = Element::in_project(&grid, "Paal", Some(level.clone()), Shape::Linear(LinearDef { role: Default::default(),
        start: DVec3::new(0.0,0.0,-3.0), end: DVec3::new(0.0,0.0,1.0),
        profile: ProfileDef::Rectangle { width: 0.29,height: 0.29 }, roll: 0.0,
    }));
    e.kind_data.pile_mut().number = Some(0);
    app.modeller.model.add(e).unwrap();
    app.show_modelled();
    let path = app.add_pile_legend(&level,"Renvooi").unwrap();
    let plan = app.document.plan(&path).unwrap();
    let key = plan.presentation["legend"]["rows"][0]["key"].as_str().unwrap().to_string();
    assert!(plan.tags.iter().any(|n| n.text == "Rapport: —"));
    for (field,value) in [(PileLegendField::Report,"Advies R-12"),(PileLegendField::Datum,"+0,20 m"),(PileLegendField::Cutoff(key),"+0,85 m NAP")] {
        let _ = app.update(Message::PileLegendField(path.as_str().into(),field,value.into()));
    }
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(),&app.document_now(),"fundering.ifcx").unwrap();
    let mut back = App::default();
    back.set_model(Arc::new(load_with(&Source::Bytes{name:"fundering.ifcx".into(),data:Arc::new(bytes)},&Progress::default()).unwrap()));
    let sheet = back.document.add_sheet("Fundering");
    let plan = back.document.plan(&path).unwrap();
    let (lo, hi) = plan.crop.unwrap();
    let paper = back.document.sheet(&sheet).unwrap().paper;
    let centre = back.pile_legend_centre(&sheet, &path).unwrap();
    for i in 0..2 {
        assert!((paper[i] - centre[i] - (hi[i] - lo[i]) / (2.0 * plan.scale) - 0.015).abs() < 1e-9);
    }
    back.place_on_sheet(&sheet, &path);
    back.open_doc_sheet(&sheet);
    let drawing = back.drawing_to_export().unwrap();
    for expected in ["290 × 290","Rapport: Advies R-12","Peil t.o.v. NAP: +0,20 m","+0,85 m NAP","-3,00","+1,00"] {
        assert!(drawing.texts.iter().any(|n| n.text == expected), "{expected}");
    }
}

#[test]
fn the_pile_schedule_follows_the_model() {
    use suite_modeller::ModelTool;
    use suite_modeller::placement::{PlaceField, PlaceMessage};
    use crate::app::{App, Message};
    let mut app = App::default();
    app.new_model("Level 0");
    assert!(app.schedules.is_empty());
    // a round concrete column from 18.93 under the level, 18 long: a pile
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    for message in [PlaceMessage::Kind(Some("column.concrete-round-300".into())), PlaceMessage::Grade(Some("C35/45".into())), PlaceMessage::Field(PlaceField::Offset, "-18.93".into()), PlaceMessage::Field(PlaceField::Height, "18".into())] {
        let _ = app.update(Message::Place(message));
    }
    let level = app.document.levels()[0].path.clone();
    for (x, y) in [(2.0, 0.0), (0.0, 0.0)] {
        app.model_point(ModelTool::Linear(bim_core::LinearKind::Column), "Column", Some(level.clone()), DVec3::new(x, y, 0.0));
    }
    let [schedule] = &app.schedules[..] else { panic!("{:?}", app.schedules) };
    assert_eq!((schedule.name.as_str(), schedule.columns.len(), schedule.rows.len()), ("Pile schedule", 9, 2));
    let cells = |row: usize| schedule.rows[row].cells.iter().map(|c| c.clone().unwrap()).collect::<Vec<_>>();
    assert_eq!(cells(0), ["Level 0", "1", "2000", "0", "Concrete round 300", "C35/45", "-930", "-18930", "18000"]);
    assert_eq!(cells(1)[1..4], ["2", "0", "0"]);
    // a structural plan says their numbers
    let _ = app.update(Message::NewPlanOf(level.into(), crate::document::PlanKind::Structural, "structure"));
    let plan = app.document.plans()[0].path.clone();
    let tags: Vec<&str> = app.document.view_tags(&plan).iter().map(|n| n.text.as_str()).collect();
    assert_eq!(tags, ["1", "2"]);
    // in a driving zone, which the schedule then says of each pile
    let zone = bim_core::pile::DrivingZone { tip_level: Some(-20.0), ..Default::default() };
    let outline = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| glam::DVec2::new(x, y)).to_vec();
    let zone = app.modeller.model.add(zone.element(&app.modeller.model.grid.clone(), "Zone A", None, outline, 0.1)).unwrap();
    app.modeller.model.assign_to_zone(ElementId(2), zone, true).unwrap();
    app.show_modelled();
    let schedule = app.schedules.iter().find(|s| s.name == "Pile schedule").unwrap();
    assert_eq!(schedule.columns.last().map(String::as_str), Some("Driving zone"));
    let cells = |row: usize| schedule.rows[row].cells.iter().map(|c| c.clone().unwrap_or_default()).collect::<Vec<_>>();
    assert_eq!(cells(0)[7..], ["-18930", "18000", ""]);
    assert_eq!(cells(1)[7..], ["-20000", "19070", "Zone A"]);
    app.modeller.model.remove(zone);
    app.show_modelled();
    // the piles gone: the schedule stays, empty
    for id in [1, 2] {
        app.select_modelled(ElementId(id));
        let _ = app.update(Message::DeletePicked);
    }
    assert_eq!((app.schedules.len(), app.schedules[0].rows.len()), (1, 0));
}

#[test]
fn a_reinforced_beam_lists_its_bars_and_loses_them_again() {
    use crate::app::{App, Message};
    use bim_core::{LinearDef, Shape};
    let mut app = App::default();
    let _ = app.update(Message::NewModel("Level 0"));
    let level = app.work_plane().2;
    let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
    let id = app.add_element("Beam", level.clone(), beam).unwrap();
    let steel = app.add_element("Steel", level, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 4.0, 3.0), end: DVec3::new(6.0, 4.0, 3.0), profile: ProfileDef::steel("IPE 300").unwrap(), roll: 0.0 })).unwrap();
    assert!(app.schedules.iter().all(|s| s.name != "Bar schedule"));
    let select = |app: &mut App, id: bim_core::ElementId| {
        let scene = app.model.clone().unwrap();
        let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: id.0 }).unwrap();
        app.sel.set(Some(crate::selection::Pickable::Element(shown)));
    };
    select(&mut app, id);
    let _ = app.update(Message::Reinforce(true));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").expect("the bar schedule");
    let cells: Vec<Vec<String>> = listed.rows.iter().map(|r| r.cells.iter().map(|c| c.clone().unwrap_or_default()).collect()).collect();
    assert_eq!(cells[0], ["Beam 1", "1", "top", "12", "2", "straight", "", "", "5940", "10.5"]);
    assert_eq!(cells[1][..9], ["Beam 1", "2", "bottom", "16", "3", "straight", "", "", "5940"]);
    // a stirrup is cut to the length of its centre line round its five bends
    assert_eq!(cells[2][..9], ["Beam 1", "3", "stirrup", "8", "40", "stirrup", "232", "432", "1468"]);
    assert_eq!(listed.rows[0].elements, vec![id.0]);
    // for the bending shop: a line a mark, the thickest bars first
    let exchange = app.bar_exchange().expect("the bending schedule");
    let lines: Vec<&str> = exchange.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("@p1@l5940@n3@") && lines[0].contains("@d16@gB500B@") && lines[2].contains("@p3@l1520@n40@") && lines[2].contains("@Gl80@w135@l240@w90@l440@w90@l240@w90@l440@w135@l80@w0@C"), "{exchange}");
    // a beam longer than the bars are delivered in: its bars are pieces that lap (4a, 4b)
    let long = app.add_element("Long", app.work_plane().2, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 8.0, 3.0), end: DVec3::new(20.0, 8.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 })).unwrap();
    select(&mut app, long);
    let _ = app.update(Message::Reinforce(true));
    let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
    let of_long: Vec<Vec<String>> = listed.rows.iter().filter(|r| r.elements == vec![long.0]).map(|r| r.cells[1..5].iter().chain(&r.cells[8..9]).map(|c| c.clone().unwrap_or_default()).collect()).collect();
    // top bars Ø12, held poorly: a lap of 1.5 × 613 mm, in whole centimetres 920
    assert_eq!(of_long[..2], [["4a", "top", "12", "2", "12000"], ["4b", "top", "12", "2", "8860"]], "{of_long:?}");
    assert!(of_long[2][0] == "5a" && of_long[4][..2] == ["6", "stirrup"], "{of_long:?}");
    // its properties say the weight the schedule adds up to: with the laps and the hooks
    let listed: f64 = listed.rows.iter().filter(|r| r.elements == vec![long.0]).filter_map(|r| r.cells[9].as_ref()?.parse::<f64>().ok()).sum();
    let said = format!("{} · {listed:.0} kg", crate::app::common::bars::bars_text(app.modeller.model.get(long).unwrap().reinforcement.as_ref().unwrap()));
    assert!(crate::app::test_ui(&app, iced::Size::new(1400.0, 1600.0)).find(said.as_str()).is_ok(), "{said}");
    // the rules of the project: bars delivered 16 m long, a quarter of them lapped at one place
    let rules = app.document.bar_rules();
    let _ = app.update(Message::BarRules(bim_core::reinforcement::detailing::Detailing { stock: 16.0, lapped: 0.25, ..rules }));
    let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
    let top: Vec<String> = listed.rows.iter().filter(|r| r.elements == vec![long.0]).take(2).map(|r| r.cells[8].clone().unwrap_or_default()).collect();
    // a lap of 613 mm, in whole centimetres 620: 16 m and 19.94 - 16 + 0.62
    assert_eq!(top, ["16000", "4560"]);
    // they are kept with the file, and rules that cannot be are not taken
    assert!(serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap().contains(r#""bar_rules":{"fck":30.0,"fyk":500.0,"lapped":0.25,"stock":16.0}"#));
    let _ = app.update(Message::BarRules(bim_core::reinforcement::detailing::Detailing { stock: 0.0, ..rules }));
    assert_eq!(app.document.bar_rules().stock, 16.0);
    let _ = app.update(Message::BarRules(rules));
    select(&mut app, long);
    let _ = app.update(Message::Reinforce(false));
    assert!(app.modeller.model.get(long).unwrap().reinforcement.is_none());
    // an I section takes none
    select(&mut app, steel);
    let _ = app.update(Message::Reinforce(true));
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotRectangular));
    assert!(app.modeller.model.get(steel).unwrap().reinforcement.is_none());
    // taken away again: the schedule stays, empty
    select(&mut app, id);
    let _ = app.update(Message::Reinforce(false));
    assert!(app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap().rows.is_empty());
}

#[test]
fn a_hollow_core_floor_is_marked_plank_by_plank_and_listed() {
    use crate::app::{App, Message};
    use bim_core::SystemDef;
    use glam::DVec2;
    let mut app = App::default();
    let _ = app.update(Message::NewModel("Level 0"));
    let level = app.work_plane().2;
    let path = level.clone().unwrap();
    // 4.2 m wide (three planks of 1200 and a narrow one) spanning 6 m
    let t = app.library.system_type("system.hollow-core-200").unwrap().clone();
    let generic = SystemDef { grid: None, start: DVec2::ZERO, end: DVec2::new(4.2, 0.0), base: t.lying.unwrap(), height: 6.0, spacing: DVec2::splat(0.6), member: DVec2::new(0.045, 0.14), panel: 0.012, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
    let floor = app.add_element("Floor", level, Shape::System(generic.clone().laid(&t).unwrap())).unwrap();
    // a second floor beside it, spanning 4 m: other planks, another mark
    let short = SystemDef { start: DVec2::new(5.0, 0.0), end: DVec2::new(7.4, 0.0), height: 4.0, ..generic.clone() };
    app.add_element("Floor", app.work_plane().2, Shape::System(short.laid(&t).unwrap())).unwrap();
    let planks = planks(&app.modeller.model, &app.library, &path);
    // Standard-width planks are 3 apart at their foot, and a narrower one closes the floor.
    let first: Vec<&Plank> = planks.iter().filter(|p| p.floor == floor).collect();
    assert_eq!(first.len(), 4, "{planks:?}");
    assert_eq!(first.iter().map(|p| p.sizes).collect::<Vec<_>>(), [[6000,1197,200],[6000,1197,200],[6000,1197,200],[6000,599,200]]);
    assert!(first.iter().all(|p| (p.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9) && first[1].mark == first[2].mark);
    // one laid askew has the same planks, each named along the way it spans
    {
        let on = |x: f64, y: f64| DVec2::new(20.0, 0.0) + DVec2::from_angle(0.5).rotate(DVec2::new(x, y));
        let mut other = App::default();
        let _ = other.update(Message::NewModel("Level 0"));
        let level = other.work_plane().2;
        let askew = SystemDef { start: on(0.0, 0.0), end: on(4.2, 0.0), ..generic.clone() };
        other.add_element("Floor", level.clone(), Shape::System(askew.laid(&t).unwrap())).unwrap();
        let own = suite_modeller::structure::planks(&other.modeller.model, &other.library, &level.unwrap());
        let mut sizes: Vec<_> = own.iter().map(|p| p.sizes).collect();
        sizes.sort();
        // (the narrow one is 598.5 wide, which rounds either way)
        assert!(matches!(sizes[..], [[6000, 598 | 599, 200], [6000, 1197, 200], [6000, 1197, 200], [6000, 1197, 200]]), "{sizes:?}");
        assert!(own.iter().all(|p| (p.angle - (0.5 - std::f64::consts::FRAC_PI_2)).abs() < 1e-9), "{own:?}");
        let foot = own.iter().map(|p| (p.at - on(0.0, 0.0)).dot(DVec2::from_angle(0.5))).fold(f64::INFINITY, f64::min);
        assert!((0.25..0.7).contains(&foot), "{foot}");
    }
    let other: Vec<&Plank> = planks.iter().filter(|p| p.floor != floor).collect();
    assert!(!other.is_empty() && other.iter().all(|p| p.sizes[0] == 4000 && p.mark != first[0].mark), "{planks:?}");
    // whole and narrow of 6 m, and whole of 4 m
    assert_eq!(planks.iter().map(|p| p.mark).collect::<std::collections::BTreeSet<_>>(), [1, 2, 3].into(), "{planks:?}");
    // a wide-slab floor: its planks of 60 count, its joints and its topping do not
    let wide = app.library.system_type("system.wide-slab-200").unwrap().clone();
    let slab = SystemDef { start: DVec2::new(10.0, 0.0), end: DVec2::new(14.8, 0.0), ..generic.clone() };
    let slab = app.add_element("Floor", app.work_plane().2, Shape::System(slab.laid(&wide).unwrap())).unwrap();
    let planks = suite_modeller::structure::planks(&app.modeller.model, &app.library, &path);
    let wide: Vec<&Plank> = planks.iter().filter(|p| p.floor == slab).collect();
    assert!(wide.len() == 2 && wide.iter().all(|p| p.sizes[2] == 60 && p.sizes[1] > 2000), "{wide:?}");
    // the plan says each plank's mark and length; the schedule counts them
    let notes = tags(&app.modeller.model, &app.library, &path, 0.0, 100.0, "top");
    assert_eq!(notes.iter().filter(|n| n.text.starts_with('P')).count(), planks.len());
    let listed = app.schedules.iter().find(|s| s.name == "Precast schedule").expect("the precast schedule");
    let number: usize = listed.rows.iter().map(|r| r.cells[6].as_deref().unwrap().parse::<usize>().unwrap()).sum();
    assert_eq!(number, planks.len());
    assert_eq!(listed.rows.iter().map(|r| r.cells[1].as_deref().unwrap()).collect::<Vec<_>>(), (1..=planks.iter().map(|p| p.mark).max().unwrap()).map(|n| format!("P{n}")).collect::<Vec<_>>());
    assert!(listed.rows.iter().any(|r| r.elements == vec![floor.0]));
    // the plan may say how each field spans instead: its outline, an arrow and what it is
    app.keep_model_history();
    let _ = app.update(Message::NewPlanOf(path.as_str().into(), crate::document::PlanKind::Structural, "structure"));
    let plan = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::Structural).unwrap().path.clone();
    app.keep_model_history();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let said = |app: &App| app.document.view_tags(&plan).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    assert_eq!((said(&app).len(), app.document.view_symbols(&plan).len()), (planks.len(), 0));
    // the cores of its planks are not dashed as what lies under a floor is (these floors lie 3 m
    // over their level)
    let _ = app.update(Message::ViewField(crate::app::common::view_props::ViewField::Cut, "4000".into()));
    app.cut_view(&plan);
    assert!(!app.cuts[&plan].below.is_empty() && app.cuts[&plan].hidden.is_empty(), "{}", app.cuts[&plan].hidden.len());
    let _ = app.update(Message::ViewField(crate::app::common::view_props::ViewField::FloorNames, "span".into()));
    app.cut_view(&plan);
    assert!(app.cuts[&plan].below.is_empty() && app.cuts[&plan].hidden.is_empty(), "nor are its joints drawn");
    let spans = said(&app);
    assert_eq!(spans.len(), 3, "{spans:?}");
    assert!(spans.iter().filter(|t| t.contains("200")).count() == 3 && spans.iter().all(|t| !t.starts_with('P')), "{spans:?}");
    let lines = app.document.view_symbols(&plan).to_vec();
    assert_eq!(lines.len(), 3 * 7, "four sides, an arrow and its two barbs each");
    // the arrow of the first: along the 6 m it spans, over seven tenths of that
    let long = |[a, b]: &[[f64; 2]; 2]| (b[0] - a[0], b[1] - a[1]);
    assert!(lines.iter().map(long).any(|(x, y)| x.abs() < 1e-9 && (y - 4.2).abs() < 1e-9), "{lines:?}");
    // the loads typed for two floors at once stand in the field of each, one step to take back
    {
        use crate::app::modeller::element_props::ElementField;
        use bim_core::FloorLoad;
        app.select_modelled_all(&[floor, slab]);
        app.keep_model_history();
        let _ = app.update(Message::ElementField(ElementField::Load(FloorLoad::Imposed), "4".into()));
        let with = |app: &App, line: &str| said(app).iter().filter(|t| t.lines().any(|own| own == line)).count();
        assert_eq!((with(&app, "imposed 4 kN/m²"), app.selected_modelled().len()), (2, 2), "{:?}", said(&app));
        let _ = app.update(Message::ElementField(ElementField::Load(FloorLoad::Finish), "1,2".into()));
        assert_eq!((with(&app, "imposed 4 kN/m²"), with(&app, "finish 1.2 kN/m²")), (2, 2), "{:?}", said(&app));
        assert!(app.floor_load_rows(app.theme.palette(), openaec_ui::Language::English).is_some());
        let _ = app.update(Message::Undo);
        assert_eq!((with(&app, "imposed 4 kN/m²"), with(&app, "finish 1.2 kN/m²")), (2, 0), "{:?}", said(&app));
        let _ = app.update(Message::Undo);
        assert_eq!(said(&app), spans);
    }
    let _ = app.update(Message::Undo);
    assert_eq!(said(&app).len(), planks.len(), "one step back");
}

#[test]
fn the_analysis_model_of_what_is_modelled_has_its_sloping_beams_and_opens_again() {
    use crate::app::App;
    use bim_core::{LinearDef, ProfileDef, Shape};
    let mut app = App::default();
    let mut add = |name: &str, a: glam::DVec3, b: glam::DVec3, profile: &str| {
        app.add_element(name, None, Shape::Linear(LinearDef { role: Default::default(), start: a, end: b, profile: ProfileDef::steel(profile).unwrap(), roll: 0.0 })).unwrap()
    };
    let point = glam::DVec3::new;
    add("Column", point(0.0, 0.0, 0.0), point(0.0, 0.0, 3.0), "HEA 200");
    add("Column", point(6.0, 0.0, 0.0), point(6.0, 0.0, 5.0), "HEA 200");
    let rafter = add("Rafter", point(0.0, 0.0, 3.0), point(6.0, 0.0, 5.0), "IPE 200");
    let text = suite_modeller::exchange::analysis_text(&app.modeller.model, "Frame", &app.library).unwrap();
    let source = crate::loaders::Source::Bytes { name: "frame.samjson".into(), data: std::sync::Arc::new(text.into_bytes()) };
    let model = crate::loaders::load_with(&source, &Default::default()).expect("the file opens");
    let part = &model.structural[0].doc;
    assert_eq!((part.members.len(), part.nodes.len()), (3, 4));
    let sloping = part.members.iter().find(|m| m.links == [rafter.0]).expect("the rafter is a member");
    let (a, b) = part.member_ends(sloping).unwrap();
    assert_eq!((a, b), (point(0.0, 0.0, 3.0), point(6.0, 0.0, 5.0)));
}
