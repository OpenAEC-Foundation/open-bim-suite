#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::edit::edit_points;
use suite_modeller::transform::Map;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};

use super::modeller_lib::click;

use suite_modeller::ModelTool;


use std::sync::Arc;

/// Two walls along x, at y = 0 and y = 3, in the Modeller, with a floor plan and a dimension
/// between them at x = 2, from the first wall to the second.
pub fn dimensioned() -> (App, Arc<str>) {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 3.0);
    click(&mut app, 6.0, 3.0);
    app.set_model_tool(None);
    let level = app.document.levels()[0].path.clone();
    let plan: Arc<str> = Arc::from(app.document.add_plan(&level).expect("a floor plan").as_str());
    let _ = app.update(Message::AddDimension(plan.clone(), [2.0, 0.0], [2.0, 3.0]));
    app.keep_model_history();
    (app, plan)
}

pub fn dimension(app: &App, plan: &str) -> crate::document::Dimension {
    app.document.plan(plan).unwrap().dimensions[0].clone()
}

/// Wall `id` with its end at `end`.
pub fn with_end(app: &App, id: ElementId, end: DVec2) -> bim_core::Element {
    let e = app.modeller.model.get(id).unwrap().clone();
    let grid = app.modeller.model.grid;
    let mut shape = e.shape_in_project(&grid);
    if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end: its, .. }, .. }) = &mut shape {
        *its = end;
    }
    e.reshaped(&grid, shape)
}

#[test]
fn a_dimension_holds_on_to_the_walls_it_was_clicked_on_and_follows_them() {
    let (mut app, plan) = dimensioned();
    let d = dimension(&app, &plan);
    assert_eq!(d.anchors.map(|a| a.map(|a| (a.element, a.point))), [Some((1, 0)), Some((2, 0))]);
    // 2 m along each wall from its start, on its axis
    assert!(d.anchors.iter().flatten().all(|a| (a.offset[0] - 2.0).abs() < 1e-9 && a.offset[1].abs() < 1e-9));
    // the second wall moved a metre north: the dimension is a metre longer
    app.select_modelled(ElementId(2));
    app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
    let d = dimension(&app, &plan);
    assert_eq!((d.from, d.to), ([2.0, 0.0], [2.0, 4.0]));
    assert!((d.length() - 4.0).abs() < 1e-9);
    // its end dragged, the wall turns: the end stays 2 m along it
    let turned = with_end(&app, ElementId(2), DVec2::new(6.0, 7.0));
    app.modeller.model.replace(turned).unwrap();
    app.show_modelled();
    let d = dimension(&app, &plan);
    let along = DVec2::new(6.0, 3.0).normalize() * 2.0;
    assert!((DVec2::from_array(d.to) - (DVec2::new(0.0, 4.0) + along)).length() < 1e-9, "{:?}", d.to);
}

#[test]
fn an_end_whose_wall_is_gone_is_marked_and_holds_on_again_when_it_comes_back() {
    let (mut app, plan) = dimensioned();
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::DeletePicked);
    let d = dimension(&app, &plan);
    assert_eq!(d.anchors.map(|a| a.map(|a| a.lost)), [Some(false), Some(true)]);
    assert_eq!(d.to, [2.0, 3.0], "it stays where it was");
    let _ = app.update(Message::Undo);
    assert_eq!(dimension(&app, &plan).anchors.map(|a| a.map(|a| a.lost)), [Some(false), Some(false)]);
}

#[test]
fn a_length_typed_moves_the_wall_picked_last_in_one_step() {
    let (mut app, plan) = dimensioned();
    assert!(app.set_dimension_length(&plan, 0, 3.6));
    let (p, _) = edit_points(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid));
    assert!((p[0].y - 3.6).abs() < 1e-9 && (p[1].y - 3.6).abs() < 1e-9, "{p:?}");
    let (first, _) = edit_points(&app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid));
    assert!(first[0].y.abs() < 1e-9, "the wall picked first stays");
    assert!((dimension(&app, &plan).length() - 3.6).abs() < 1e-9);
    app.keep_model_history();
    let _ = app.update(Message::Undo);
    assert!((dimension(&app, &plan).length() - 3.0).abs() < 1e-9, "one step back, and the dimension with it");
    // no length, or a dimension that holds on to nothing: nothing moves
    assert!(!app.set_dimension_length(&plan, 0, 0.0));
    let _ = app.update(Message::AddDimension(plan.clone(), [10.0, 10.0], [12.0, 10.0]));
    assert_eq!(app.document.plan(&plan).unwrap().dimensions[1].anchors, [None, None]);
    assert!(!app.set_dimension_length(&plan, 1, 5.0));
}

/// Where wall `id` lies across the plan.
fn y_of(app: &App, id: u64) -> f64 {
    edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid)).0[0].y
}

#[test]
fn a_dimension_that_divides_equally_keeps_the_wall_between_in_the_middle() {
    let (mut app, plan) = dimensioned();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 8.0);
    click(&mut app, 6.0, 8.0);
    app.set_model_tool(None);
    let _ = app.update(Message::InsertDimensionReference(plan.clone(), 0, [2.0, 8.0]));
    assert_eq!(dimension(&app, &plan).references().filter(|(_, a)| a.is_some()).count(), 3);
    app.keep_model_history();
    let _ = app.update(Message::KeepDimension(plan.clone(), 0, true));
    assert!((y_of(&app, 2) - 4.0).abs() < 1e-9, "{}", y_of(&app, 2));
    let says = |app: &App| {
        let d = dimension(app, &plan);
        let style = app.document.dimension_style(0).clone();
        d.intervals().map(|(_, [a, b])| style.figure(d.interval_value(a, b, &style))).collect::<Vec<_>>()
    };
    assert_eq!(says(&app), ["EQ", "EQ"]);
    // one step back: the wall and the dimension as they were
    let _ = app.update(Message::Undo);
    assert!((y_of(&app, 2) - 3.0).abs() < 1e-9 && dimension(&app, &plan).keep().is_none());
    let _ = app.update(Message::Redo);
    assert!((y_of(&app, 2) - 4.0).abs() < 1e-9 && says(&app) == ["EQ", "EQ"]);
    // the wall at its end moved: the one between follows, in that step
    app.select_modelled(ElementId(3));
    app.transform_elements(&[ElementId(3)], &Map::Shift(DVec3::Y * 2.0), false);
    let _ = app.update(Message::ToggleGrid);
    assert!((y_of(&app, 2) - 5.0).abs() < 1e-9);
    assert_eq!(app.selected_modelled(), [ElementId(3)], "what was selected still is");
    let _ = app.update(Message::Undo);
    assert_eq!([2, 3].map(|id| y_of(&app, id).round()), [4.0, 8.0]);
}

#[test]
fn a_locked_dimension_keeps_two_walls_as_far_apart_whichever_moves() {
    let (mut app, plan) = dimensioned();
    let _ = app.update(Message::KeepDimension(plan.clone(), 0, false));
    for (moved, by, at) in [(1, 1.0, [1.0, 4.0]), (2, -0.5, [0.5, 3.5])] {
        app.transform_elements(&[ElementId(moved)], &Map::Shift(DVec3::Y * by), false);
        let _ = app.update(Message::ToggleGrid);
        assert!([1, 2].map(|id| y_of(&app, id)).iter().zip(at).all(|(a, b)| (a - b).abs() < 1e-9), "{at:?}");
        assert!(!dimension(&app, &plan).broken());
    }
    // along the walls nothing is kept
    app.transform_elements(&[ElementId(1)], &Map::Shift(DVec3::X), false);
    let _ = app.update(Message::ToggleGrid);
    assert!((y_of(&app, 2) - 3.5).abs() < 1e-9);
    // a length typed is what it is locked at from then on
    assert!(app.set_dimension_length(&plan, 0, 4.0));
    let _ = app.update(Message::ToggleGrid);
    assert!((y_of(&app, 1) - 0.5).abs() < 1e-9 && (y_of(&app, 2) - 4.5).abs() < 1e-9);
    // unlocked it only measures
    let _ = app.update(Message::KeepDimension(plan.clone(), 0, false));
    app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::Y), false);
    let _ = app.update(Message::ToggleGrid);
    assert!((y_of(&app, 1) - 0.5).abs() < 1e-9);
}

/// The two walls with their floor plan open in its tab (no dimension yet): the plan's name.
pub(super) fn plan_open() -> (App, Arc<str>) {
    let (mut app, _) = dimensioned();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlan(Arc::from(level.as_str())));
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    for plan in app.document.plans().iter().map(|p| p.path.clone()).collect::<Vec<_>>() {
        while app.document.remove_dimension(&plan, 0) {}
    }
    let plan: Arc<str> = Arc::from(app.shown_view().expect("the plan shows"));
    (app, plan)
}

/// Where drawing point `q` of the plan shown is on screen.
fn at_px(app: &App, q: [f64; 2]) -> (f32, f32) {
    let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).expect("the tab shows");
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(app.viewport_size.0, app.viewport_size.1));
    let p = marks.px(&marks.screen(bounds), q).expect("in front of the camera");
    (p.x, p.y)
}

fn thickness_of(app: &App, id: u64) -> f64 {
    match app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(p) => p.total_thickness(),
        _ => panic!("no wall"),
    }
}

#[test]
fn a_dimension_to_wall_faces_holds_on_to_the_faces_and_follows_the_thickness() {
    let (mut app, plan) = plan_open();
    let t = thickness_of(&app, 1);
    app.modeller.dimension_reference = suite_modeller::DimensionReference::Faces;
    // clicked 30 mm off each wall's axis, facing each other: the ends go on to the faces
    let _ = app.update(Message::AddDimension(plan.clone(), [2.0, 0.03], [2.0, 2.97]));
    let d = dimension(&app, &plan);
    assert_eq!(d.anchors.map(|a| a.map(|a| a.side)), [Some(1), Some(-1)]);
    assert!((d.from[1] - t / 2.0).abs() < 1e-9 && (d.to[1] - (3.0 - t / 2.0)).abs() < 1e-9, "{d:?}");
    assert!((d.length() - (3.0 - t)).abs() < 1e-9);
    // both walls 0.4 thick: the faces move with them
    for id in [1, 2] {
        let e = app.modeller.model.get(ElementId(id)).unwrap().clone();
        let grid = app.modeller.model.grid;
        let mut shape = e.shape_in_project(&grid);
        if let Shape::Planar(p) = &mut shape {
            p.build_up = None;
            p.thickness = 0.4;
        }
        app.modeller.model.replace(e.reshaped(&grid, shape)).unwrap();
    }
    app.show_modelled();
    let d = dimension(&app, &plan);
    assert!((d.length() - 2.6).abs() < 1e-9, "3 m between the axes, 0.4 thick: 2.6 between the faces, {d:?}");
}

#[test]
fn a_dimension_to_the_centre_line_of_a_wall_goes_on_to_the_axis() {
    let (mut app, plan) = plan_open();
    app.modeller.dimension_reference = suite_modeller::DimensionReference::Centre;
    let _ = app.update(Message::AddDimension(plan.clone(), [2.0, 0.04], [2.0, 2.96]));
    let d = dimension(&app, &plan);
    assert_eq!((d.from, d.to), ([2.0, 0.0], [2.0, 3.0]));
    assert_eq!(d.anchors.map(|a| a.map(|a| a.side)), [Some(0), Some(0)]);
    // clicked as it is: where it was clicked
    app.modeller.dimension_reference = suite_modeller::DimensionReference::AsClicked;
    let _ = app.update(Message::AddDimension(plan.clone(), [3.0, 0.04], [3.0, 2.96]));
    assert_eq!(app.document.plan(&plan).unwrap().dimensions[1].from, [3.0, 0.04]);
}

#[test]
fn a_dimension_to_grid_lines_lies_on_them_and_follows_them() {
    let (mut app, plan) = plan_open();
    app.modeller.model.add_grid(DVec2::new(1.0, -1.0), DVec2::new(1.0, 4.0)).unwrap();
    app.modeller.model.add_grid(DVec2::new(5.0, -1.0), DVec2::new(5.0, 4.0)).unwrap();
    app.modeller.dimension_reference = suite_modeller::DimensionReference::Grids;
    // clicked a little beside each line: the ends are on them
    let _ = app.update(Message::AddDimension(plan.clone(), [1.1, 1.5], [4.9, 1.5]));
    let d = dimension(&app, &plan);
    assert_eq!((d.from, d.to), ([1.0, 1.5], [5.0, 1.5]));
    assert_eq!(d.anchors.map(|a| a.map(|a| a.grid)), [Some(true), Some(true)]);
    assert!((d.length() - 4.0).abs() < 1e-9);
    // the second line moved a metre east: the dimension is a metre longer
    let mut moved = app.modeller.model.grids()[1].clone();
    moved.start.x = 6.0;
    moved.end.x = 6.0;
    app.modeller.model.set_grid(1, moved).unwrap();
    app.show_modelled();
    let d = dimension(&app, &plan);
    assert_eq!((d.from, d.to), ([1.0, 1.5], [6.0, 1.5]));
    // a line is no element: a length typed moves nothing
    assert!(!app.set_dimension_length(&plan, 0, 7.0));
}

#[test]
fn the_lines_a_floor_plan_draws_are_lines_to_land_on() {
    use suite_modeller::snaps::SnapsExt;
    // what the plan cuts is drawn as lines, whatever file it is of: each is there to land on
    let (app, _) = plan_open();
    let cut: Vec<_> = app.face_outlines_except(ElementId(0)).into_iter().filter(|(ring, _, _)| ring.len() == 2).collect();
    assert!(!cut.is_empty(), "the lines of the cut");
    let half = thickness_of(&app, 1) / 2.0;
    assert!(cut.iter().any(|(ring, _, _)| ring.iter().all(|p| (p.y - half).abs() < 1e-4)), "the face of the first wall as the plan draws it");
    // no plan shown: only the elements themselves
    let (app, _) = dimensioned();
    assert!(app.face_outlines_except(ElementId(0)).iter().all(|(ring, _, _)| ring.len() != 2));
}

#[test]
fn a_dimension_clicked_beside_a_grid_line_or_a_face_lands_on_it() {
    let (mut app, plan) = plan_open();
    app.modeller.model.add_grid(DVec2::new(1.0, -1.0), DVec2::new(1.0, 4.0)).unwrap();
    app.modeller.model.add_grid(DVec2::new(5.0, -1.0), DVec2::new(5.0, 4.0)).unwrap();
    app.show_modelled();
    let _ = app.update(Message::DimensionTool(true));
    // a few centimetres beside each grid line, as the tool is from the ribbon (no choice of
    // Grids): the ends are on the lines, and hold on to them
    let clicks = [at_px(&app, [1.03, 1.5]), at_px(&app, [4.96, 1.5])];
    app.click_marks(&clicks).expect("a drawing shows");
    let d = dimension(&app, &plan);
    assert!((d.from[0] - 1.0).abs() < 1e-6 && (d.to[0] - 5.0).abs() < 1e-6, "{:?} {:?}", d.from, d.to);
    assert_eq!(d.anchors.map(|a| a.map(|a| a.grid)), [Some(true), Some(true)]);
    let _ = app.update(Message::EndDimensionChain);
    // beside the faces of the two walls, outside them: on the faces
    let half = thickness_of(&app, 1) / 2.0;
    let clicks = [at_px(&app, [2.0, half + 0.03]), at_px(&app, [2.0, 3.0 - half - 0.03])];
    app.click_marks(&clicks).expect("a drawing shows");
    let d = app.document.plan(&plan).unwrap().dimensions[1].clone();
    assert!((d.from[1] - half).abs() < 1e-5 && (d.to[1] - (3.0 - half)).abs() < 1e-5, "{:?} {:?} for {half}", d.from, d.to);
    assert!((d.length() - (3.0 - 2.0 * half)).abs() < 1e-5, "the clear width between the walls: {}", d.length());
}

#[test]
fn the_dimension_tool_goes_on_with_a_chain_until_it_is_ended() {
    let (mut app, plan) = plan_open();
    let _ = app.update(Message::DimensionTool(true));
    let points: Vec<(f32, f32)> = [[0.0, 1.0], [2.0, 1.0], [5.0, 1.0], [6.0, 1.0]].into_iter().map(|q| at_px(&app, q)).collect();
    // two clicks make the dimension; each click after them adds a reference to it
    app.click_marks(&points[..2]).expect("a drawing shows");
    assert_eq!(app.document.plan(&plan).unwrap().dimensions.len(), 1);
    assert_eq!(app.modeller.dimension_chain.as_ref().map(|(p, i)| (p.clone(), *i)), Some((plan.clone(), 0)));
    app.click_marks(&points[2..]).expect("a drawing shows");
    let made = app.document.plan(&plan).unwrap();
    assert_eq!(made.dimensions.len(), 1, "one dimension line, not a new dimension");
    let lengths: Vec<f64> = made.dimensions[0].intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round()).collect();
    assert_eq!(lengths, [2000.0, 3000.0, 1000.0]);
    // Enter ends the chain: the next two clicks make a dimension of their own
    let _ = app.update(Message::EndDimensionChain);
    assert!(app.modeller.dimension_chain.is_none());
    let two = [at_px(&app, [0.0, 2.0]), at_px(&app, [3.0, 2.0])];
    app.click_marks(&two).expect("a drawing shows");
    assert_eq!(app.document.plan(&plan).unwrap().dimensions.len(), 2);
    // a reference of the chain taken away, the others stay
    assert!(app.document.remove_dimension_reference(&plan, 0, 1));
    let lengths: Vec<f64> = app.document.plan(&plan).unwrap().dimensions[0].intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round()).collect();
    assert_eq!(lengths, [5000.0, 1000.0]);
}

#[test]
fn a_point_added_to_a_chain_holds_on_to_the_wall_it_is_on() {
    let (mut app, plan) = plan_open();
    let _ = app.update(Message::AddDimension(plan.clone(), [0.0, -1.0], [2.0, -1.0]));
    let _ = app.update(Message::InsertDimensionReference(plan.clone(), 0, [3.0, 3.0]));
    let d = dimension(&app, &plan);
    let held: Vec<Option<u64>> = d.references().map(|(_, a)| a.map(|a| a.element)).collect();
    assert_eq!(held, [None, None, Some(2)]);
}

/// A section along x = 2 from y = -1 to y = 5 (u = y + 1, v = up), with these dimensions.
fn sectioned(dimensions: &[([f64; 2], [f64; 2])]) -> (App, Arc<str>) {
    let (mut app, _) = dimensioned();
    let section: Arc<str> = Arc::from(app.document.add_section("Section A", [2.0, -1.0], [2.0, 5.0], 20.0).expect("a section").as_str());
    for (from, to) in dimensions {
        let _ = app.update(Message::AddDimension(section.clone(), *from, *to));
    }
    (app, section)
}

fn section_dimension(app: &App, section: &str, index: usize) -> crate::document::Dimension {
    app.document.section(section).unwrap().dimensions[index].clone()
}

#[test]
fn a_dimension_in_a_section_measures_to_the_centre_the_faces_or_the_grids() {
    use suite_modeller::DimensionReference as R;
    // the walls stand at u = 1 and u = 4; clicked 20 mm beside their axes
    let clicked = ([1.02, 1.0], [3.98, 1.0]);
    let measured = |choice: R| {
        let (mut app, section) = sectioned(&[]);
        app.modeller.model.insert_grid(bim_core::GridDef { name: "A".into(), start: glam::DVec2::new(-1.0, 0.1), end: glam::DVec2::new(7.0, 0.1), z_offsets: [0.0; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
        app.modeller.dimension_reference = choice;
        let _ = app.update(Message::AddDimension(section.clone(), clicked.0, clicked.1));
        (app, section)
    };
    let (app, section) = measured(R::Centre);
    let d = section_dimension(&app, &section, 0);
    assert!((d.from[0] - 1.0).abs() < 1e-9 && (d.to[0] - 4.0).abs() < 1e-9, "{d:?}");
    // the faces: they follow the thickness of the wall
    let (mut app, section) = measured(R::Faces);
    let thick = |app: &App| match app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(p) => p.total_thickness(),
        _ => panic!("no wall"),
    };
    let d = section_dimension(&app, &section, 0);
    assert!((d.length() - (3.0 - thick(&app))).abs() < 1e-9, "between the walls: {d:?}");
    app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
    assert!((section_dimension(&app, &section, 0).length() - (4.0 - thick(&app))).abs() < 1e-9);
    // the grid line at y = 0.1 stands at u = 1.1; there is none by the other end
    let (mut app, section) = measured(R::Grids);
    let d = section_dimension(&app, &section, 0);
    assert!((d.from[0] - 1.1).abs() < 1e-9 && d.anchors[0].is_some_and(|a| a.grid) && d.anchors[1].is_none(), "{d:?}");
    app.modeller.model.set_grid(0, bim_core::GridDef { name: "A".into(), start: glam::DVec2::new(-1.0, 0.5), end: glam::DVec2::new(7.0, 0.5), z_offsets: [0.0; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
    app.follow_dimensions();
    assert!((section_dimension(&app, &section, 0).from[0] - 1.5).abs() < 1e-9, "it follows the line");
}

fn wall_height(app: &App, id: u64) -> f64 {
    match app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) => height,
        _ => panic!("no wall"),
    }
}

#[test]
fn a_dimension_in_a_section_holds_on_to_the_walls_there_and_follows_them() {
    // from the axis of the wall at y = 0 (u = 1) to that of the wall at y = 3 (u = 4), 1 m up
    let (mut app, section) = sectioned(&[([1.0, 1.0], [4.0, 1.0])]);
    let d = section_dimension(&app, &section, 0);
    assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(1), Some(2)]);
    assert_eq!((d.from, d.to), ([1.0, 1.0], [4.0, 1.0]), "an end stays where it was clicked");
    assert!((d.length() - 3.0).abs() < 1e-9);
    // the second wall moved a metre north: the dimension is a metre longer
    app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
    let d = section_dimension(&app, &section, 0);
    assert_eq!((d.from, d.to), ([1.0, 1.0], [5.0, 1.0]));
    // the same wall moved a metre up: its end follows up
    app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 0.0, 1.0)), false);
    let d = section_dimension(&app, &section, 0);
    assert_eq!(d.to, [5.0, 2.0]);
    // its wall gone: the end stays and is marked
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::DeletePicked);
    let d = section_dimension(&app, &section, 0);
    assert_eq!(d.anchors.map(|a| a.map(|a| a.lost)), [Some(false), Some(true)]);
    assert_eq!(d.to, [5.0, 2.0]);
}

#[test]
fn a_dimension_in_a_section_follows_a_walls_height() {
    let h = {
        let (app, _) = sectioned(&[]);
        wall_height(&app, 1)
    };
    // from the foot of the wall at y = 0 to its head
    let (mut app, section) = sectioned(&[([1.0, 0.0], [1.0, h])]);
    let d = section_dimension(&app, &section, 0);
    assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(1), Some(1)]);
    assert_ne!(d.anchors[0].unwrap().point, d.anchors[1].unwrap().point, "the head is a point of its own");
    let e = app.modeller.model.get(ElementId(1)).unwrap().clone();
    let grid = app.modeller.model.grid;
    let mut shape = e.shape_in_project(&grid);
    if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) = &mut shape {
        *height += 0.5;
    }
    app.modeller.model.replace(e.reshaped(&grid, shape)).unwrap();
    app.show_modelled();
    let d = section_dimension(&app, &section, 0);
    assert!((d.length() - (h + 0.5)).abs() < 1e-9, "half a metre higher, {d:?}");
}

#[test]
fn a_length_typed_for_a_dimension_in_a_section_moves_the_wall_along_it() {
    let (mut app, section) = sectioned(&[([1.0, 1.0], [4.0, 1.0])]);
    assert!(app.set_dimension_length(&section, 0, 3.6));
    let (p, _) = edit_points(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid));
    assert!((p[0].y - 3.6).abs() < 1e-9 && (p[1].y - 3.6).abs() < 1e-9 && p[0].z.abs() < 1e-9, "{p:?}");
    assert!((section_dimension(&app, &section, 0).length() - 3.6).abs() < 1e-9);
}

#[test]
fn a_dimension_in_an_elevation_holds_on_follows_and_moves_the_wall() {
    let (mut app, _) = dimensioned();
    app.make_elevations(["North", "East", "South", "West"]);
    // from the east looking west: u runs north, as y does
    let east = app.document.sections().iter().find(|s| s.name == "East").unwrap().clone();
    assert_eq!(east.kind, crate::document::SectionKind::Elevation);
    let path: Arc<str> = Arc::from(east.path.as_str());
    let u = |y: f64| y - east.from[1];
    let _ = app.update(Message::AddDimension(path.clone(), [u(0.0), 1.0], [u(3.0), 1.0]));
    let d = section_dimension(&app, &path, 0);
    assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(1), Some(2)]);
    assert!((d.length() - 3.0).abs() < 1e-9, "{d:?}");
    // the wall moved: the dimension follows
    app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
    assert!((section_dimension(&app, &path, 0).length() - 4.0).abs() < 1e-9);
    // a length typed: the wall moves
    assert!(app.set_dimension_length(&path, 0, 3.6));
    let (p, _) = edit_points(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid));
    assert!((p[0].y - 3.6).abs() < 1e-9, "{p:?}");
}

/// The two walls with a section along x = 2 from y = -1 to y = 5 (looking west), made as the
/// section tool makes it, and the floor plan open again: the plan's and the section's names.
fn plan_with_section() -> (App, Arc<str>, Arc<str>) {
    let (mut app, plan) = plan_open();
    let _ = app.update(Message::NewSection([2.0, -1.0], [2.0, 5.0], "Section"));
    let section: Arc<str> = Arc::from(app.document.sections()[0].path.as_str());
    assert_eq!(app.shown_view(), Some(&*section), "the new section opens");
    app.open_plan(&plan);
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    assert_eq!(app.shown_view(), Some(&*plan));
    (app, plan, section)
}

#[test]
fn a_click_on_a_sections_mark_picks_it_and_a_double_click_goes_to_it() {
    use crate::app::drawings::marks::MarkPick;
    let (mut app, _, section) = plan_with_section();
    let on_line = at_px(&app, [2.0, 4.2]);
    let sent = app.click_marks(&[on_line]).expect("a drawing shows");
    assert_eq!(app.mark_pick, Some(MarkPick::Section(0)), "{sent:?}");
    // the mark of a section that is open shows in the accent colour
    assert_eq!(app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap().open_sections, [0]);
    // two clicks one after the other: the section opens
    let _ = app.update(Message::PickMark(None));
    app.click_marks(&[on_line, on_line]).expect("a drawing shows");
    assert_eq!(app.shown_view(), Some(&*section));
}

#[test]
fn a_section_marks_depth_and_direction_are_changed_in_the_pane_and_it_is_cut_anew() {
    use crate::app::drawings::marks::MarkPick;
    let (mut app, _, section) = plan_with_section();
    let _ = app.update(Message::PickMark(Some(MarkPick::Section(0))));
    app.cuts.insert(section.to_string(), Arc::default());
    let _ = app.update(Message::SectionDepth("7.5".to_string()));
    let _ = app.update(Message::SectionDepthApply);
    assert_eq!(app.document.section(&section).unwrap().depth, 7.5);
    assert!(!app.cuts.contains_key(&*section), "cut anew");
    // a text that is no length changes nothing
    let _ = app.update(Message::SectionDepth("far".to_string()));
    let _ = app.update(Message::SectionDepthApply);
    assert_eq!(app.document.section(&section).unwrap().depth, 7.5);
    // a dimension in it between the two walls, then the section looks the other way: the line
    // runs from y = 5 to y = -1, u = 5 - y, the dimension stays on its walls
    let _ = app.update(Message::AddDimension(section.clone(), [1.0, 1.0], [4.0, 1.0]));
    let _ = app.update(Message::FlipSection(0));
    let s = app.document.section(&section).unwrap();
    assert_eq!((s.from, s.to), ([2.0, 5.0], [2.0, -1.0]));
    let d = &s.dimensions[0];
    assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(2), Some(1)], "the walls changed places");
    assert_eq!((d.from, d.to), ([2.0, 1.0], [5.0, 1.0]));
}

#[test]
fn dragging_an_end_of_a_picked_section_mark_turns_it_and_a_drag_of_the_line_moves_it() {
    use crate::app::drawings::marks::{MarkPick, MarksState};
    use iced::widget::canvas::Program;
    let (mut app, _, section) = plan_with_section();
    // a line that lies in the picture
    let _ = app.update(Message::SetSectionLine(0, [2.0, -0.5], [2.0, 3.5]));
    let _ = app.update(Message::PickMark(Some(MarkPick::Section(0))));
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(app.viewport_size.0, app.viewport_size.1));
    let message = |action: Option<iced::widget::canvas::Action<Message>>| action.and_then(|a| a.into_inner().0);
    let press = iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
    let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: iced::Point::ORIGIN });
    let at = |app: &App, q: [f64; 2]| {
        let (x, y) = at_px(app, q);
        iced::mouse::Cursor::Available(iced::Point::new(x, y))
    };
    // the end at y = 3.5 taken and brought to (4, 3.8): the section turns
    let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap();
    let mut state = MarksState::default();
    let _ = marks.update(&mut state, &press, bounds, at(&app, [2.0, 3.5]));
    let sent = message(marks.update(&mut state, &moved, bounds, at(&app, [4.0, 3.8]))).expect("the line moves");
    let Message::SetSectionLine(0, from, to) = sent else { panic!("{sent:?}") };
    assert_eq!(from, [2.0, -0.5], "the other end stays");
    assert!((to[0] - 4.0).abs() < 0.05 && (to[1] - 3.8).abs() < 0.05, "{to:?}");
    let _ = app.update(Message::SetSectionLine(0, from, to));
    assert_eq!(app.document.section(&section).unwrap().to, to);
    // the line dragged by its middle: it moves as the pointer does
    let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap();
    let mut state = MarksState::default();
    let (a, b) = (app.document.section(&section).unwrap().from, app.document.section(&section).unwrap().to);
    let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let _ = marks.update(&mut state, &press, bounds, at(&app, middle));
    let sent = message(marks.update(&mut state, &moved, bounds, at(&app, [middle[0] + 1.0, middle[1]]))).expect("the line moves");
    let Message::SetSectionLine(0, from, to2) = sent else { panic!("{sent:?}") };
    assert!((from[0] - (a[0] + 1.0)).abs() < 1e-3 && (to2[0] - (b[0] + 1.0)).abs() < 1e-3 && (from[1] - a[1]).abs() < 1e-3, "{from:?} {to2:?}");
}

#[test]
fn a_dimension_in_a_section_follows_the_line_when_it_is_moved() {
    let (mut app, _, section) = plan_with_section();
    let _ = app.update(Message::AddDimension(section.clone(), [1.0, 1.0], [4.0, 1.0]));
    // the line starts a metre further south: u = y + 2, so the walls are at u = 2 and u = 5
    let _ = app.update(Message::SetSectionLine(0, [2.0, -2.0], [2.0, 5.0]));
    let d = section_dimension(&app, &section, 0);
    assert_eq!((d.from, d.to), ([2.0, 1.0], [5.0, 1.0]));
    assert!((d.length() - 3.0).abs() < 1e-9, "the walls did not move");
}

#[test]
fn a_dimension_keeps_what_it_holds_on_to_in_the_file() {
    let (app, plan) = dimensioned();
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    let read = &back.document.plans()[0].dimensions[0];
    assert_eq!(read.anchors, dimension(&app, &plan).anchors);
}
