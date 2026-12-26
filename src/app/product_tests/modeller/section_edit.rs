//! Editing the model from a section: what is picked, moved and changed in the section's tab is
//! the model itself, so the floor plan follows, and what is changed in the plan shows in the
//! section.
use suite_modeller::edit::{edit_points, EditEvent};
use suite_modeller::shape_handles::{stands, TOP_GRIP};
use suite_modeller::keys::ModelKey;
use crate::app::ext::*;
use crate::app::kinds::modeller::element_props::ElementField;
use crate::app::{App, Message};
use crate::viewport::Navigate;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::DVec3;
use iced::Color;
use openaec_ui::Language;
use std::sync::Arc;

/// Two walls along x at y = 0 and y = 3 (elements 1 and 2, 6 m long and 3 m high), a floor
/// plan with a dimension between them, and a section along x = 2 from y = -1 to y = 5 (looking
/// west) shown in its tab.
fn in_section() -> (App, Arc<str>, Arc<str>) {
    let (mut app, plan) = super::dim_refs::dimensioned();
    let _ = app.update(Message::NewSection([2.0, -1.0], [2.0, 5.0], "Section"));
    let section: Arc<str> = Arc::from(app.document.sections()[0].path.as_str());
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    assert_eq!(app.shown_view(), Some(&*section));
    (app, plan, section)
}

fn at(app: &App, p: DVec3) -> (f32, f32) {
    let (x, y) = app.on_screen(p, 1000.0, 800.0).expect("on screen");
    assert!((0.0..1000.0).contains(&x) && (0.0..800.0).contains(&y), "{p:?}: ({x}, {y}) is off the viewport");
    (x, y)
}

fn pick(app: &mut App, p: DVec3, add: bool) {
    let (x, y) = at(app, p);
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add }));
}

fn shape_of(app: &App, id: u64) -> Shape {
    app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid)
}

fn height_of(app: &App, id: u64) -> f64 {
    stands(&shape_of(app, id)).unwrap().1
}

/// The wall's first end (project coordinates) and its base.
fn start_of(app: &App, id: u64) -> DVec3 {
    edit_points(&shape_of(app, id)).0[0]
}

/// The top of everything the viewport shows (what the floor plan and the 3D view are made of).
fn top_shown(app: &App) -> f64 {
    f64::from(app.model.as_ref().unwrap().bounds.max[2])
}

#[test]
fn a_wall_is_picked_by_a_click_on_its_cut_in_the_section() {
    let (mut app, _, _) = in_section();
    // the cut of the wall at y = 0 (u = 1) half way up, and of the one at y = 3 (u = 4)
    pick(&mut app, DVec3::new(2.0, 0.0, 1.5), false);
    assert_eq!(app.selected_modelled(), [ElementId(1)]);
    pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
    assert_eq!(app.selected_modelled(), [ElementId(2)]);
    pick(&mut app, DVec3::new(2.0, 0.0, 1.5), true);
    assert_eq!(app.selected_modelled().len(), 2, "Shift adds the other");
}

#[test]
fn the_top_grip_of_a_wall_picked_in_the_section_changes_its_height_and_the_plan_follows() {
    let (mut app, plan, _) = in_section();
    pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
    // the section looks from the side: the grip of the top shows apart from the middle one
    let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
    assert_eq!(grips.points.len(), 5);
    assert_eq!(grips.points[TOP_GRIP], glam::Vec3::new(3.0, 3.0, 3.0));
    assert!((top_shown(&app) - 3.0).abs() < 1e-3);
    // dragged up to 3.5 m
    let (x, y) = at(&app, DVec3::new(3.0, 3.0, 3.5));
    let _ = app.update(Message::Edit(EditEvent::Press { index: TOP_GRIP, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    assert!((height_of(&app, 2) - 3.5).abs() < 1e-9, "{}", height_of(&app, 2));
    assert!((height_of(&app, 1) - 3.0).abs() < 1e-9, "the other wall stays");
    // the floor plan, opened again, is made of the model as it is now
    app.open_plan(&plan);
    assert!((top_shown(&app) - 3.5).abs() < 1e-3, "{}", top_shown(&app));
    // and one step takes it back
    let _ = app.update(Message::Undo);
    assert!((height_of(&app, 2) - 3.0).abs() < 1e-9);
}

#[test]
fn a_wall_grabbed_in_the_section_moves_along_the_section_and_up_and_the_dimension_in_the_plan_follows() {
    let (mut app, plan, _) = in_section();
    pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
    // G, then the cursor from the wall's foot to half a metre further along, a quarter up
    let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
    for p in [DVec3::new(2.0, 3.0, 0.0), DVec3::new(2.0, 3.5, 0.25)] {
        let (x, y) = at(&app, p);
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
    }
    let _ = app.update(Message::MeasureFinish);
    let start = start_of(&app, 2);
    assert!((start.y - 3.5).abs() < 1e-9 && (start.z - 0.25).abs() < 1e-9 && start.x.abs() < 1e-9, "{start:?}");
    // the plan's dimension between the two walls follows: 3.5 m now
    let d = app.document.plan(&plan).unwrap().dimensions[0].clone();
    assert!((d.length() - 3.5).abs() < 1e-9, "{d:?}");
    let _ = app.update(Message::Undo);
    assert!((start_of(&app, 2).y - 3.0).abs() < 1e-9 && start_of(&app, 2).z.abs() < 1e-9, "one step back");
}

#[test]
fn an_end_of_a_wall_dragged_in_the_section_moves_along_the_view_and_keeps_its_height() {
    let (mut app, _, _) = in_section();
    pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
    // its first end, seen end-on, taken sideways to y = 3.6
    let (x, y) = at(&app, DVec3::new(0.0, 3.6, 0.0));
    let _ = app.update(Message::Edit(EditEvent::Press { index: 0, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
    let start = start_of(&app, 2);
    assert!((start.y - 3.6).abs() < 0.011 && start.z.abs() < 1e-9 && start.x.abs() < 1e-9, "{start:?}");
}

#[test]
fn a_height_typed_for_the_wall_picked_in_the_section_is_the_wall_in_the_plan() {
    let (mut app, plan, _) = in_section();
    pick(&mut app, DVec3::new(2.0, 0.0, 1.5), false);
    app.type_element_field(ElementField::Height, "3.4".into());
    assert!((height_of(&app, 1) - 3.4).abs() < 1e-9);
    app.open_plan(&plan);
    assert!((top_shown(&app) - 3.4).abs() < 1e-3);
}

#[test]
fn a_sill_typed_for_a_window_in_the_wall_picked_in_the_section_changes_it() {
    let (mut app, _, _) = in_section();
    pick(&mut app, DVec3::new(2.0, 0.0, 1.5), false);
    app.add_opening(false);
    let sill = |app: &App| match shape_of(app, 1) {
        Shape::Planar(PlanarDef { openings, .. }) => openings[0].sill,
        _ => panic!(),
    };
    let first = sill(&app);
    assert!(first > 0.0);
    app.type_element_field(ElementField::Sill(0), "1.1".into());
    assert!((sill(&app) - 1.1).abs() < 1e-9, "{} was {first}", sill(&app));
}
#[test]
fn a_level_line_of_the_section_is_picked_and_changed_and_the_section_follows() {
    let (mut app, _, _) = in_section();
    let _ = app.document.add_level("Level 1", 3.0);
    app.modeller.in_modeller = true;
    let first = app.document.levels().iter().find(|l| l.name == "Level 1").unwrap().path.clone();
    let level_line = |app: &App| app.datums().into_iter().find_map(|d| match d.kind {
        crate::annotations::DatumKind::Level(e) if d.line.name == "Level 1" => Some(e),
        _ => None,
    });
    assert_eq!(level_line(&app), Some(3.0));
    // a click on the line between the two walls (nothing else lies there)
    pick(&mut app, DVec3::new(2.0, 1.5, 3.0), false);
    assert_eq!(app.modeller.level_edit.as_ref().map(|f| f.level.as_str()), Some(first.as_str()));
    assert!(app.selected_modelled().is_empty());
    // another height typed in the form: the line in the section moves
    let _ = app.update(Message::LevelEdit(suite_modeller::levels::LevelEditMessage::Elevation("3,4".into())));
    let _ = app.update(Message::LevelEdit(suite_modeller::levels::LevelEditMessage::Apply));
    assert_eq!(app.document.level(&first).map(|l| l.elevation), Some(3.4));
    assert_eq!(level_line(&app), Some(3.4));
}

#[test]
fn a_wall_changed_in_the_plan_shows_in_the_section_when_it_is_opened_again() {
    let (mut app, plan, section) = in_section();
    assert!((top_shown(&app) - 3.0).abs() < 1e-3);
    // back in the plan: the second wall made 3.6 m high
    app.open_plan(&plan);
    app.select_modelled(ElementId(2));
    app.type_element_field(ElementField::Height, "3.6".into());
    assert!((height_of(&app, 2) - 3.6).abs() < 1e-9);
    app.open_plan(&section);
    assert!((top_shown(&app) - 3.6).abs() < 1e-3, "{}", top_shown(&app));
}

#[test]
fn a_move_and_a_copy_in_the_section_go_the_distance_typed_the_way_the_drawing_shows() {
    use suite_modeller::transform::TransformKind;
    let (mut app, _, _) = in_section();
    let hover = |app: &mut App, p: DVec3| {
        let (x, y) = at(app, p);
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
    };
    let type_in = |app: &mut App, typed: &str| {
        typed.chars().for_each(|c| assert!(app.tool_digit(c), "{typed}"));
        let _ = app.update(Message::MeasureFinish);
    };
    pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
    let _ = app.update(Message::Transform(TransformKind::Move));
    pick(&mut app, DVec3::new(2.0, 3.0, 0.0), false);
    // the cursor points straight up: so does the distance typed, and not along the ground
    hover(&mut app, DVec3::new(2.0, 3.0, 0.6));
    assert!(app.tool_readout().unwrap().ends_with("90.0°"), "{:?}", app.tool_readout());
    type_in(&mut app, "1250");
    let start = start_of(&app, 2);
    assert!((start - DVec3::new(0.0, 3.0, 1.25)).length() < 1e-9, "{start}");
    // a copy half a metre away from the cursor
    let _ = app.update(Message::Transform(TransformKind::Copy));
    pick(&mut app, DVec3::new(2.0, 3.0, 1.25), false);
    hover(&mut app, DVec3::new(2.0, 4.5, 1.25));
    type_in(&mut app, "-500");
    assert_eq!(app.modeller.model.len(), 3);
    let copy = app.selected_modelled()[0].0;
    let made = start_of(&app, copy);
    assert!((made - DVec3::new(0.0, 2.5, 1.25)).length() < 1e-9, "{made}");
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 2, "one step");
}

#[test]
fn a_beam_drawn_in_the_section_takes_a_length_and_an_angle_typed_in_the_drawing() {
    use suite_modeller::ModelTool;
    let (mut app, _, _) = in_section();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    pick(&mut app, DVec3::new(2.0, 1.0, 0.5), false);
    "2000<30".chars().for_each(|c| assert!(app.tool_digit(c)));
    // a click makes what is typed, as Enter does
    pick(&mut app, DVec3::new(2.0, 2.0, 0.9), false);
    let beam = app.modeller.model.iter().last().unwrap().id.0;
    let Shape::Linear(l) = shape_of(&app, beam) else { panic!("a beam") };
    assert!((l.start - DVec3::new(2.0, 1.0, 0.5)).length() < 1e-9 && (l.end - DVec3::new(2.0, 1.0 + 3f64.sqrt(), 1.5)).length() < 1e-9, "{} {}", l.start, l.end);
}

#[test]
fn split_in_a_section_cuts_a_column_at_the_height_clicked() {
    use suite_modeller::ModelTool;
    let (mut app, _, _) = in_section();
    let tool = ModelTool::Linear(bim_core::LinearKind::Column);
    let foot = DVec3::new(2.0, 4.2, 0.0);
    let shape = app.shape_for(tool, foot, foot + DVec3::Z * 3.0);
    let id = app.add_element("Column", None, shape).unwrap();
    let Shape::Linear(whole) = shape_of(&app, id.0) else { panic!("a column") };
    app.keep_model_history();
    let _ = app.update(Message::SplitTool);
    let half = (whole.start + whole.end) / 2.0;
    pick(&mut app, half, false);
    let new = app.modeller.model.iter().last().unwrap().id;
    assert_ne!(new, id, "cut in two");
    let (Shape::Linear(a), Shape::Linear(b)) = (shape_of(&app, id.0), shape_of(&app, new.0)) else { panic!("two columns") };
    assert!((a.start - whole.start).length() < 1e-9 && (a.end - half).length() < 1e-6 && (b.start - half).length() < 1e-6 && (b.end - whole.end).length() < 1e-9, "{a:?} {b:?}");
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(new).is_none());
}
