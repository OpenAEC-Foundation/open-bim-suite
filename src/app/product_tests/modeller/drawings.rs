//! The drawings of a structure: curved grid lines and what is measured between the grid lines, and
//! what a structural plan and a structural section say by themselves.

use super::modeller_lib::{click, modelling};
use crate::app::common::view_props::ViewField;
use crate::app::ext::*;
use crate::app::{App, Message};
use bim_core::{Course, LinearDef, ProfileDef, Shape};
use glam::{DVec2, DVec3};
use openaec_ui::Language;
use std::sync::Arc;
use suite_modeller::structure::section_tags::KIND;

/// The Modeller with the Grid tool on, set to draw curved lines.
fn curving() -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let _ = app.update(Message::GridTool);
    let _ = app.update(Message::GridCurved(true));
    app
}

fn grid(app: &App, k: usize) -> bim_core::GridDef {
    app.modeller.model.grids()[k].clone()
}

#[test]
fn a_curved_grid_line_takes_three_points_and_its_rise_is_typed() {
    let mut app = curving();
    click(&mut app, -6.0, 0.0);
    click(&mut app, 6.0, 0.0);
    assert!(app.modeller.grid_tool && app.modeller.model.grids().is_empty(), "it waits for the point of its arc");
    click(&mut app, 0.0, 2.0);
    assert!(app.modeller.grid_tool && app.modeller.points.is_empty() && app.picked_grid == Some(0));
    let line = grid(&app, 0);
    assert!((line.rise - 2.0).abs() < 1e-6, "{line:?}");
    assert!(app.model.as_ref().unwrap().project.grids[0].is_curved(), "shown as it is");
    // the field in the pane: another rise, straight for 0, each one step to take back
    let _ = app.update(Message::GridRise("-1500".into()));
    let _ = app.update(Message::GridRiseDone);
    assert!((grid(&app, 0).rise + 1.5).abs() < 1e-9 && grid(&app, 0).start == line.start);
    let _ = app.update(Message::Undo);
    assert!((grid(&app, 0).rise - 2.0).abs() < 1e-6);
    // no bubble at its end, and back
    let _ = app.update(Message::GridBubbles([false, true]));
    assert_eq!(grid(&app, 0).bare, [false, true]);
    let _ = app.update(Message::Undo);
    assert_eq!(grid(&app, 0).bare, [false, false]);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.grids().is_empty(), "the line itself");
}

/// Five straight grid lines that fan out from (0, -20), and two rings across them.
fn fan() -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let centre = DVec2::new(0.0, -20.0);
    let on = |degrees: f64, far: f64| centre + DVec2::from_angle(degrees.to_radians()) * far;
    for k in 0..5 {
        let a = 80.0 + 5.0 * f64::from(k);
        app.modeller.model.add_grid(on(a, 16.0), on(a, 27.0)).unwrap();
    }
    for far in [18.0, 25.2] {
        app.modeller.model.add_grid_along(Course::through(on(70.0, far), on(90.0, far), on(110.0, far)).unwrap()).unwrap();
    }
    app.show_modelled();
    app
}

fn lengths(app: &App, view: &str) -> Vec<i64> {
    app.document.view_marks(view).unwrap().0.iter().flat_map(|d| d.intervals()).map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect()
}

#[test]
fn a_plan_measures_a_fan_of_grid_lines_and_the_rings_across_it() {
    let mut app = fan();
    let level = app.work_plane().2.unwrap();
    let plan = app.document.add_plan_of(&level, crate::document::PlanKind::Structural, "structure").unwrap();
    assert_eq!(app.dimension_grids(&plan), 5, "four between the five that fan out, one across the rings");
    // on one ring, 5 degrees apart
    let wide = (2.0 * 27.0 * 2.5f64.to_radians().sin() * 1000.0).round() as i64;
    assert_eq!(lengths(&app, &plan), [wide, wide, wide, wide, 7200]);
    assert_eq!(app.dimension_grids(&plan), 0, "nothing twice");
}

#[test]
fn the_distances_between_grid_lines_run_inside_their_bubbles() {
    let mut app = fan();
    let level = app.work_plane().2.unwrap();
    let plan = app.document.add_plan_of(&level, crate::document::PlanKind::Structural, "structure").unwrap();
    app.dimension_grids(&plan);
    let centre = DVec2::new(0.0, -20.0);
    let lines = |app: &App| -> Vec<f64> {
        let scale = app.document.view_scale(&plan).unwrap();
        app.document.view_marks(&plan).unwrap().0.iter().take(4).map(|d| {
            let ([x, y], [nx, ny]) = (d.from, [-d.axis()[1], d.axis()[0]]);
            DVec2::new(x + nx * d.paper_offset() * scale, y + ny * d.paper_offset() * scale).distance(centre)
        }).collect()
    };
    // the bubbles stand from the ends of the lines on, 27 m from the centre
    let scale = app.document.view_scale(&plan).unwrap();
    assert!(lines(&app).iter().all(|far| (far - (27.0 - 0.005 * scale)).abs() < 0.03), "{:?}", lines(&app));
    // one from before that rule goes there too; one that was moved stays
    app.document.dimension_mut(&plan, 0).unwrap().set_paper_offset(crate::document::DIMENSION_OFFSET);
    app.document.dimension_mut(&plan, 1).unwrap().set_paper_offset(0.02);
    assert_eq!(app.dimension_grids(&plan), 0);
    assert!(lines(&app)[0] < 27.0 && lines(&app)[1] > 27.0, "{:?}", lines(&app));
}

#[test]
fn rings_that_start_apart_are_measured_where_all_of_them_run() {
    let mut app = fan();
    let centre = DVec2::new(0.0, -20.0);
    let on = |degrees: f64, far: f64| centre + DVec2::from_angle(degrees.to_radians()) * far;
    app.modeller.model.add_grid_along(Course::through(on(84.0, 32.4), on(97.0, 32.4), on(110.0, 32.4)).unwrap()).unwrap();
    app.show_modelled();
    let level = app.work_plane().2.unwrap();
    let plan = app.document.add_plan_of(&level, crate::document::PlanKind::Structural, "structure").unwrap();
    app.dimension_grids(&plan);
    let (dims, ..) = app.document.view_marks(&plan).unwrap();
    let rings = dims.iter().find(|d| d.references().count() == 3).expect("one row across the three");
    for (p, _) in rings.references() {
        // between the first two axes that cross all three: 85 and 90 degrees
        let way = (DVec2::from(p) - centre).to_angle().to_degrees();
        assert!((way - 87.5).abs() < 0.01, "{way}");
    }
    assert_eq!(lengths(&app, &plan)[4..], [7200, 7200]);
}

#[test]
fn rings_drawn_to_the_centimetre_are_measured_in_one_row() {
    // three rings about one centre, the outer ones flat, each typed by its ends and its rise in
    // whole centimetres: their own centres then lie decimetres apart
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let whole = |v: f64| (v * 100.0).round() / 100.0;
    for (far, half) in [(100.0, 50.0f64), (92.8, 25.0), (85.6, 13.0)] {
        let (sin, cos) = half.to_radians().sin_cos();
        let (x, y, low) = (whole(far * sin), whole(-far * cos), whole(-far));
        app.modeller.model.add_grid_along(Course::through(DVec2::new(-x, y), DVec2::new(0.0, low), DVec2::new(x, y)).unwrap()).unwrap();
    }
    app.show_modelled();
    let level = app.work_plane().2.unwrap();
    let plan = app.document.add_plan_of(&level, crate::document::PlanKind::Structural, "structure").unwrap();
    assert_eq!(app.dimension_grids(&plan), 1, "one row, not a row for each two that happen to agree");
    let made = lengths(&app, &plan);
    assert!(made.len() == 2 && made.iter().all(|l| (7190..=7210).contains(l)), "{made:?}");
}

#[test]
fn curved_grid_lines_come_back_from_the_file() {
    let app = fan();
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "rings.ifcx").unwrap();
    let mut back = App::default();
    let source = crate::loaders::Source::Bytes { name: "rings.ifcx".into(), data: Arc::new(bytes) };
    back.set_model(Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap()));
    let grids = back.modeller.model.grids();
    assert_eq!(grids.len(), 7);
    for (was, is) in app.modeller.model.grids().iter().zip(grids) {
        assert!(was.name == is.name && (was.rise - is.rise).abs() < 1e-3 && was.start.distance(is.start) < 1e-3, "{was:?} {is:?}");
    }
}

#[test]
fn a_structural_plan_says_sizes_only_beside_its_columns() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    let column = Shape::Linear(LinearDef { start: DVec3::new(2.0, 1.0, 0.0), end: DVec3::new(2.0, 1.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() });
    app.add_element("Column", level.clone(), column).unwrap();
    // one of another storey that runs on through the cut, and one that ends under it
    let other = |x: f64, top: f64| Shape::Linear(LinearDef { start: DVec3::new(x, 1.0, -3.0), end: DVec3::new(x, 1.0, top), profile: ProfileDef::Catalogue { designation: "Round column 420".into(), shape: bim_library::ProfileShape::Circle { diameter: 0.42 } }, roll: 0.0, role: Default::default() });
    app.add_element("Column", Some("below".into()), other(5.0, 3.0)).unwrap();
    app.add_element("Column", Some("below".into()), other(8.0, 0.5)).unwrap();
    let _ = app.update(Message::NewPlanOf(level.unwrap().as_str().into(), crate::document::PlanKind::Structural, "structure"));
    let plan = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::Structural).unwrap().path.clone();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let _ = app.update(Message::ViewField(ViewField::MemberNames, "size".into()));
    let scale = app.document.view_scale(&plan).unwrap();
    let tags = app.document.view_tags(&plan);
    assert_eq!(tags.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["400×400", "Ø420"]);
    // a line from the column to its size
    let [[from, to], _] = app.document.view_symbols(&plan)[..] else { panic!("{:?}", app.document.view_symbols(&plan)) };
    assert_eq!(to, tags[0].at);
    assert!((to[0] - from[0] - 0.004 * scale).abs() < 1e-9 && from[0] > 2.0 && from[0] < 2.2, "{from:?}");
    let _ = app.update(Message::Undo);
    assert!(app.document.view_symbols(&plan).is_empty(), "one step back");
}

#[test]
fn a_structural_plan_may_say_the_same_once_to_an_area() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    // five columns 3 m apart and one 40 m on, all alike, and one of another size among them
    for (x, side) in [(8.0, 0.4), (11.0, 0.4), (14.0, 0.4), (17.0, 0.4), (20.0, 0.4), (60.0, 0.4), (12.0, 0.5)] {
        let column = Shape::Linear(LinearDef { start: DVec3::new(x, 1.0, 0.0), end: DVec3::new(x, 1.0, 3.0), profile: ProfileDef::Rectangle { width: side, height: side }, roll: 0.0, role: Default::default() });
        app.add_element("Column", level.clone(), column).unwrap();
    }
    let _ = app.update(Message::NewPlanOf(level.unwrap().as_str().into(), crate::document::PlanKind::Structural, "structure"));
    let plan = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::Structural).unwrap().path.clone();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let _ = app.update(Message::ViewField(ViewField::Scale, "100".into()));
    let _ = app.update(Message::ViewField(ViewField::MemberNames, "size".into()));
    let said = |app: &App| (app.document.view_tags(&plan).iter().map(|n| (n.at[0].round() as i32, n.text.clone())).collect::<Vec<_>>(), app.document.view_symbols(&plan).len());
    assert_eq!(said(&app).0.len(), 7);
    let _ = app.update(Message::ViewField(ViewField::LabelRepeat, "once".into()));
    // of the five the one nearest the middle of all, the far one, and the other size; each with
    // its line and none without
    let (tags, lines) = said(&app);
    assert_eq!(tags, [(21, "400×400".to_string()), (61, "400×400".into()), (13, "500×500".into())]);
    assert_eq!(lines, 3);
    let _ = app.update(Message::Undo);
    assert_eq!(said(&app).0.len(), 7, "one step back");
}

#[test]
fn a_structural_plan_is_measured_along_its_cores() {
    use bim_core::element::{PlanarDef, PlanarForm};
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2.unwrap();
    // a core of 6.2 x 3.2 m, and a column far off
    for (start, end) in [((0.0, 0.0), (6.0, 0.0)), ((6.0, 0.0), (6.0, 3.0)), ((6.0, 3.0), (0.0, 3.0)), ((0.0, 3.0), (0.0, 0.0)), ((2.0, 0.0), (2.0, 3.0))] {
        let wall = PlanarDef { form: PlanarForm::Wall { start: start.into(), end: end.into(), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
        app.add_element("Wall", Some(level.clone()), Shape::Planar(wall)).unwrap();
    }
    let column = Shape::Linear(LinearDef { start: DVec3::new(30.0, 20.0, 0.0), end: DVec3::new(30.0, 20.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() });
    app.add_element("Column", Some(level.clone()), column).unwrap();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Structural, "structure"));
    let plan = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::Structural).unwrap().path.clone();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let _ = app.update(Message::StandardDimensions(plan.as_str().into()));
    let made = |app: &App| -> Vec<Vec<i64>> {
        app.document.plan(&plan).unwrap().dimensions.iter().map(|d| d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect()).collect()
    };
    let all = made(&app);
    assert!([vec![200, 1800, 200, 3800, 200], vec![200, 2800, 200]].iter().all(|row| all.iter().any(|m| m == row || m.iter().rev().eq(row))), "{all:?}");
    let _ = app.update(Message::StandardDimensions(plan.as_str().into()));
    assert_eq!(made(&app), all, "not twice");
    let _ = app.update(Message::Undo);
    assert!(made(&app).is_empty(), "one step back");
}

#[test]
fn a_plan_takes_over_the_looks_of_another_in_one_step() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2.unwrap();
    let structural = |app: &App| app.document.plans().iter().filter(|p| p.kind == crate::document::PlanKind::Structural).map(|p| p.path.clone()).collect::<Vec<_>>();
    for name in ["first", "second"] {
        let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Structural, name));
    }
    let [first, second] = <[String; 2]>::try_from(structural(&app)).unwrap();
    let _ = app.update(Message::OpenPlan(first.as_str().into()));
    for (field, typed) in [(ViewField::Scale, "200"), (ViewField::Cut, "1.4"), (ViewField::FloorNames, "span"), (ViewField::MemberNames, "size"), (ViewField::LabelRepeat, "once")] {
        let _ = app.update(Message::ViewField(field, typed.into()));
    }
    let _ = app.update(Message::OpenPlan(second.as_str().into()));
    assert_eq!(app.plans_like(&second).iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), [first.as_str()], "of its kind alone");
    let _ = app.update(Message::ViewFieldDone);
    let was = app.document.plan(&second).map(|p| (p.scale, p.cut, p.depth)).unwrap();
    let _ = app.update(Message::ViewField(ViewField::Like, first.clone()));
    let looks = |app: &App| {
        let plan = app.document.plan(&second).unwrap();
        let said = |key: &str| plan.presentation[key].as_str().unwrap_or_default().to_string();
        (plan.scale, plan.cut, said("floor_names"), said("member_names"), said("label_repeat"))
    };
    assert_eq!(looks(&app), (200.0, 1.4, "span".into(), "size".into(), "once".into()));
    let _ = app.update(Message::Undo);
    let back = looks(&app);
    assert!(back.0 != 200.0 && back.2.is_empty() && back.3.is_empty() && back.4.is_empty(), "one step back: {back:?}");
    assert_eq!(app.document.plan(&second).map(|p| (p.scale, p.cut, p.depth)), Some(was), "cut where it was");
}

#[test]
fn a_cut_height_typed_is_one_step_to_take_back() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2.unwrap();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Structural, "structure"));
    let plan = app.document.plans().last().unwrap().path.clone();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let cut = |app: &App| app.document.plan(&plan).unwrap().cut;
    let was = cut(&app);
    for typed in ["2", "2.", "2.5"] {
        let _ = app.update(Message::ViewField(ViewField::Cut, typed.into()));
    }
    assert_eq!(cut(&app), 2.5);
    let _ = app.update(Message::Undo);
    assert_eq!(cut(&app), was);
    assert_eq!(app.view_field_text(&plan, ViewField::Cut), format!("{was:.3}"), "the field says so");
    let _ = app.update(Message::Redo);
    assert_eq!(cut(&app), 2.5);
}

#[test]
fn a_structural_plan_may_say_what_its_walls_are_and_how_thick() {
    use bim_core::element::{BuildUpDef, PlanarDef, PlanarForm};
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    let concrete = BuildUpDef::from_library(&app.library, "wall.concrete-200").unwrap();
    // one up the plan, drawn from its top down; one too short for its text; one the cut goes over
    for (start, end, height) in [((2.0, 9.0), (2.0, 1.0), 3.0), ((4.0, 0.0), (4.4, 0.0), 3.0), ((6.0, 0.0), (14.0, 0.0), 0.4)] {
        let wall = PlanarDef { form: PlanarForm::Wall { start: start.into(), end: end.into(), base: 0.0, height }, thickness: 0.2, openings: Vec::new(), build_up: Some(concrete.clone()) };
        app.add_element("Wall", level.clone(), Shape::Planar(wall)).unwrap();
    }
    let _ = app.update(Message::NewPlanOf(level.unwrap().as_str().into(), crate::document::PlanKind::Structural, "structure"));
    let plan = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::Structural).unwrap().path.clone();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let _ = app.update(Message::ViewField(ViewField::Scale, "100".into()));
    assert!(app.document.view_tags(&plan).is_empty());
    let _ = app.update(Message::ViewField(ViewField::WallNames, "size".into()));
    let [said] = app.document.view_tags(&plan) else { panic!("{:?}", app.document.view_tags(&plan)) };
    assert!(["Betonwand d=200", "Concrete wall d=200"].contains(&said.text.as_str()), "{}", said.text);
    // read from the right of the sheet, on its left
    assert!((said.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9 && said.at[0] < 1.9 && (said.at[1] - 5.0).abs() < 1e-9, "{said:?}");
    let _ = app.update(Message::Undo);
    assert!(app.document.view_tags(&plan).is_empty(), "one step back");
}

#[test]
fn a_hollow_core_floor_gets_its_laying_plan_and_its_table_on_a_sheet() {
    use bim_core::SystemDef;
    use glam::DVec2;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    let t = app.library.system_type("system.hollow-core-200").unwrap().clone();
    let floor = |x: f64, wide: f64, long: f64| SystemDef { grid: None, start: DVec2::new(x, 0.0), end: DVec2::new(x + wide, 0.0), base: 0.0, height: long, spacing: DVec2::splat(0.6), member: DVec2::new(0.045, 0.14), panel: 0.012, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 }.laid(&t).unwrap();
    app.add_element("Floor", level.clone(), Shape::System(floor(5.0, 2.4, 4.0))).unwrap();
    let id = app.add_element("Floor", level, Shape::System(floor(0.0, 4.2, 6.0))).unwrap();
    app.select_modelled(id);
    app.keep_model_history();
    let _ = app.update(Message::LayingSheet(Language::Dutch));
    let [sheet] = app.document.sheets() else { panic!("{:?}", app.document.sheets()) };
    assert_eq!(sheet.views.len(), 2);
    let (plan, table) = (sheet.views[0].plan.clone(), sheet.views[1].plan.clone());
    assert!(sheet.views[0].scale == sheet.views[1].scale && app.document.view_scale(&plan) == Some(50.0));
    assert!(app.document.view_presentation(&table)["schedule"]["of"] == "planks" && app.document.view_drawing(&plan) == Some("structural-plan"));
    // the plan says every plank's mark, the table counts them by mark
    let marks = app.document.view_tags(&plan).iter().filter(|n| n.text.starts_with('P')).count();
    let said: Vec<String> = app.document.view_tags(&table).iter().map(|n| n.text.clone()).collect();
    assert!(marks == 6 && said.contains(&"P1".to_string()) && said.contains(&marks.to_string()), "{marks} {said:?}");
    // a table higher than it may be goes on beside itself, under the same heads
    let wide = |app: &mut App| { let i = &app.layout_items(&[table.clone()])[0]; [i.hi[0] - i.lo[0], i.hi[1] - i.lo[1]] };
    let before = wide(&mut app);
    let rows = said.len();
    app.present(&table, "table_high", "18".into());
    app.tag_plans();
    let after = wide(&mut app);
    assert!(after[0] > before[0] * 1.5 && after[1] < before[1], "{before:?} {after:?}");
    assert!(app.document.view_tags(&table).len() > rows, "its heads again");
    app.present(&table, "table_high", "".into());
    app.tag_plans();
    assert_eq!(wide(&mut app), before);
    // the two stand clear of each other
    let views = [plan.clone(), table.clone()];
    let sheet = app.document.sheets()[0].clone();
    let items = app.layout_items(&views);
    let right = sheet.views[0].at[0] + items[0].hi[0] / 50.0;
    let left = sheet.views[1].at[0] + items[1].lo[0] / 50.0;
    assert!(left > right && sheet.views[1].at[0] + items[1].hi[0] / 50.0 < sheet.paper[0], "{left} {right}");
}

#[test]
fn a_laying_plan_too_wide_for_its_table_beside_it_gets_the_table_on_the_next_sheet() {
    use bim_core::SystemDef;
    use glam::DVec2;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    let t = app.library.system_type("system.hollow-core-200").unwrap().clone();
    let floor = SystemDef { grid: None, start: DVec2::ZERO, end: DVec2::new(162.0, 0.0), base: 0.0, height: 6.0, spacing: DVec2::splat(0.6), member: DVec2::new(0.045, 0.14), panel: 0.012, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 }.laid(&t).unwrap();
    let id = app.add_element("Floor", level, Shape::System(floor)).unwrap();
    app.select_modelled(id);
    app.keep_model_history();
    let _ = app.update(Message::LayingSheet(Language::Dutch));
    let [plan, table] = app.document.sheets() else { panic!("{:?}", app.document.sheets()) };
    assert!(plan.views.len() == 1 && table.views.len() == 1 && plan.views[0].scale == 100.0, "{plan:?}");
    assert!(plan.paper[0] > 1.7 && table.paper[0] < 0.5, "{:?} {:?}", plan.paper, table.paper);
    assert!(app.document.view_presentation(&table.views[0].plan)["schedule"]["of"] == "planks");
}

#[test]
fn a_detail_out_of_a_structural_section_is_dimensioned_over_what_it_cuts() {
    use crate::app::marks::MarkPick;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    let member = |a: DVec3, b: DVec3, w: f64, h: f64| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: w, height: h }, roll: 0.0, role: Default::default() });
    // a beam through the section, one that runs along it to the right, and one far away
    app.add_element("Beam", level.clone(), member(DVec3::new(2.0, -3.0, 1.0), DVec3::new(2.0, 3.0, 1.0), 0.3, 0.5)).unwrap();
    app.add_element("Edge", level.clone(), member(DVec3::new(2.15, 0.0, 1.15), DVec3::new(6.0, 0.0, 1.15), 0.4, 0.2)).unwrap();
    app.add_element("Far", level.clone(), member(DVec3::new(30.0, -3.0, 1.0), DVec3::new(30.0, 3.0, 1.0), 0.3, 0.5)).unwrap();
    app.new_section([-1.0, -0.1], [32.0, -0.1], "Section");
    let path = app.document.sections()[0].path.clone();
    let _ = app.update(Message::ViewKind(KIND.into()));
    assert!(app.document.add_sign(&path, serde_json::json!({"kind": "callout", "from": [2.4, 0.5], "to": [4.0, 1.5], "text": "1"})).is_some());
    app.keep_model_history();
    let _ = app.update(Message::PickMark(Some(MarkPick::Sign(0))));
    let _ = app.update(Message::MakeDetail);
    let detail = app.document.sections().last().unwrap().clone();
    assert!(detail.path != path && detail.scale == 10.0 && detail.depth < 0.5, "{detail:?}");
    assert_eq!(app.document.view_drawing(&detail.path), Some("structural-detail"));
    let said: Vec<_> = app.document.view_tags(&detail.path).iter().map(|n| n.text.clone()).collect();
    assert!(said.iter().any(|t| t == "300×500"), "{said:?}");
    let _ = app.update(Message::StandardDimensions(detail.path.as_str().into()));
    let made: Vec<Vec<i64>> = app.document.section(&detail.path).unwrap().dimensions.iter()
        .map(|d| d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect()).collect();
    assert_eq!(made, [vec![300], vec![500], vec![200]], "the beam's width, its height, and the height of what runs on to the right");
}

#[test]
fn a_section_made_a_structural_one_looks_shallow_and_names_what_it_cuts() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.work_plane().2;
    for y in [0.0, 30.0] {
        let column = Shape::Linear(LinearDef { start: DVec3::new(2.0, y, 0.0), end: DVec3::new(2.0, y, 3.0), profile: ProfileDef::Circle { diameter: 0.5 }, roll: 0.0, role: Default::default() });
        app.add_element("Column", level.clone(), column).unwrap();
    }
    app.new_section([0.0, -0.1], [6.0, -0.1], "Section");
    app.keep_model_history();
    let path = app.document.sections()[0].path.clone();
    assert!(app.document.view_tags(&path).is_empty() && app.document.section(&path).unwrap().depth > 20.0);
    let _ = app.update(Message::ViewKind(KIND.into()));
    let depth = app.document.section(&path).unwrap().depth;
    assert!(depth < 2.0, "{depth}");
    let said: Vec<_> = app.document.view_tags(&path).iter().map(|n| n.text.clone()).collect();
    assert_eq!(said.iter().filter(|t| t.contains("500")).count(), 1, "the near column alone: {said:?}");
    // and the height of every level, left of its line
    let levels: Vec<_> = app.view_datums(&path).into_iter().filter(|d| d.level.is_some()).collect();
    assert!(!levels.is_empty() && said.len() == 1 + levels.len(), "{said:?}");
    let heights: Vec<_> = app.document.view_tags(&path).iter().filter(|n| !n.text.contains("500")).cloned().collect();
    assert!(heights.iter().zip(&levels).all(|(n, d)| n.at[0] < d.a[0].min(d.b[0]) && (n.at[1] - d.a[1]).abs() < 0.2), "{heights:?} {levels:?}");
    let _ = app.update(Message::Undo);
    assert!(app.document.section(&path).unwrap().depth > 20.0 && app.document.view_tags(&path).is_empty(), "one step back");
}
