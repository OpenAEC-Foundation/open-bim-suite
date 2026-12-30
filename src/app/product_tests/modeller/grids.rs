#![allow(dead_code)]
use suite_modeller::*;
use glam::{DVec2};


use super::modeller_lib::{click, modelling};

use suite_modeller::ModelTool;

use crate::app::Message;

use bim_core::Shape;


pub fn names(app: &crate::app::App) -> Vec<String> {
    app.model.as_ref().unwrap().project.grids.iter().map(|g| g.name.clone()).collect()
}

/// Three vertical grid lines at x = 2, 5 and 8, from y = -1 up to 8, 4 and 8.
pub fn three_grid_lines() -> crate::app::App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    for (x, top) in [(2.0, 8.0), (5.0, 4.0), (8.0, 8.0)] {
        app.add_grid_line(DVec2::new(x, -1.0), DVec2::new(x, top)).unwrap();
    }
    app
}

pub fn drag(app: &mut crate::app::App, from: (f32, f32), to: (f32, f32)) {
    use crate::viewport::Navigate;
    let (w, h) = app.viewport_size;
    for done in [false, true] {
        let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done, add: false }));
    }
}

/// Where the bubble at the end `end` (0 or 1) of modelled grid line `index` is on screen.
pub fn bubble(app: &crate::app::App, index: usize, end: usize) -> (f32, f32) {
    let (w, h) = app.viewport_size;
    let shown = app.shown_grid(index).unwrap();
    let view_proj = app.camera.view_proj(w / h);
    let datum = app.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown)).unwrap();
    let c = crate::annotations::bubble_centres(&view_proj, (w, h), &datum.line).unwrap()[end];
    (c.x, c.y)
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn viewport_click_confirms_grid_move_in_empty_space() {
    let mut app = three_grid_lines();
    app.set_picked_grids(vec![0]);
    let _ = app.update(Message::EditProfile);
    let click = |app: &mut crate::app::App, (x, y): (f32, f32)| {
        let args = serde_json::json!({ "x": x, "y": y, "select": true });
        let (call, reply) = crate::remote::RemoteCall::new("pick", args);
        let _ = app.update(Message::Remote(call));
        reply.try_recv().unwrap().unwrap()
    };
    let end = app.handles_shown().unwrap()[1].unwrap();
    assert_eq!(click(&mut app, end)["selected_grid_ends"], 1);
    for c in "gz1000".chars() { let _ = app.update(Message::EditKey(c)); }
    assert!(app.modeller.grid_edit.as_ref().unwrap().moving.is_some());
    assert_eq!(click(&mut app, (1., 1.))["moving"], false);
    assert_eq!(app.modeller.model.grids()[0].z_offsets, [0., 1.]);
}

#[test]
fn tab_box_moves_only_the_enclosed_ends_and_preserves_height() {
    use suite_modeller::keys::ModelKey;
    use crate::viewport::Navigate;
    let mut app = three_grid_lines();
    app.set_picked_grids(vec![0,1,2]);
    let before = app.modeller.model.grids().to_vec();
    let original = app.model.clone().unwrap();
    let units = app.explode_index.clone().unwrap();
    let _ = app.update(Message::EditProfile);
    let hs = app.handles_shown().unwrap();
    let (a,b) = (hs[1].unwrap(),hs[5].unwrap());
    let (width,height) = app.viewport_size;
    let _ = app.update(Message::Navigate(Navigate::Box {
        x0:a.0.max(b.0)+14., y0:a.1-14., x1:a.0.min(b.0)-14., y1:b.1+14., width,height,done:true,add:false
    }));
    assert_eq!(app.modeller.grid_edit.as_ref().unwrap().selected.len(),2);
    for (command,value) in [(ModelKey::Grab,"x1000"),(ModelKey::Move,"y-500,0"),(ModelKey::Grab,"z2000")] {
        let _ = app.update(Message::ModelKey(command,openaec_ui::Language::English));
        for c in value.chars() { let _ = app.update(Message::EditKey(c)); }
        assert!(app.modeller.grid_edit.as_ref().unwrap().moving.is_some());
        let _ = app.update(Message::MeasureFinish);
    }
    let now = app.modeller.model.grids().to_vec();
    assert_eq!(original.id, app.model.as_ref().unwrap().id);
    assert!(std::sync::Arc::ptr_eq(&units, app.explode_index.as_ref().unwrap()));
    assert_ne!(original.project.grids,app.model.as_ref().unwrap().project.grids);
    assert_eq!(now[1],before[1]);
    for i in [0,2] {
        assert_eq!(now[i].start,before[i].start);
        assert_eq!(now[i].end,before[i].end + DVec2::new(1.,-0.5));
        assert_eq!(now[i].z_offsets,[0.,2.]);
    }
    for c in "gx2000".chars() {let _ = app.update(Message::EditKey(c));}
    let _ = app.update(Message::Escape);
    assert!(app.modeller.grid_edit.is_some());
    let _ = app.update(Message::EditProfile);
    assert_eq!(app.modeller.model.grids(),now);
    let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "grid.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name:"grid.ifcx".into(), data:std::sync::Arc::new(bytes) };
    let mut back = crate::app::App::default();
    back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source,&crate::loaders::Progress::default()).unwrap()));
    assert_eq!(back.modeller.model.grids(),now);
}

/// The plan of the first level of a project with three grid lines, shown in its tab.
fn grid_plan() -> crate::app::App {
    let mut app = three_grid_lines();
    let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
    let _ = app.update(Message::Browser(suite_modeller::browser::BrowserMessage::Level(level)));
    if let Some((_, to, _)) = app.anim.take() { app.camera = to; }
    assert!(app.active_plan.is_some() && app.drawing_on_paper);
    app
}

/// Clicks viewport point `at`, as the mouse does.
fn plan_click(app: &mut crate::app::App, at: (f32, f32)) {
    let (w, h) = app.viewport_size;
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: at.0, y: at.1, width: w, height: h, add: false }));
}

#[test]
fn in_a_floor_plan_a_click_picks_a_grid_line_and_tab_edits_its_ends_in_one_undo_step() {
    let mut app = grid_plan();
    app.modeller.touched = true;
    app.keep_model_history();
    let before = app.modeller.model.grids().to_vec();
    let (w, h) = app.viewport_size;
    let at = app.on_screen(glam::DVec3::new(5.0, 1.0, 0.0), w, h).unwrap();
    plan_click(&mut app, at);
    assert_eq!(app.picked_modelled_grids(), [1], "the click picks the grid line");
    assert!(app.wants_tab());
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.grid_edit.is_some(), "Tab edits its ends");
    let handles = app.handles_shown().unwrap();
    assert_eq!(handles.len(), 2);
    // the plan draws a grip at each end, where the grid line has them
    let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).expect("the plan's tab shows");
    assert_eq!(marks.grid_grips.iter().map(|g| g.0).collect::<Vec<_>>(), [[5.0, -1.0], [5.0, 4.0]]);
    let p = handles[1].unwrap();
    drag(&mut app, p, (p.0, p.1 - 20.));
    assert!(app.modeller.model.grids()[1].end.y > before[1].end.y, "the end follows the drag");
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.grid_edit.is_none());
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids(), before.as_slice(), "the whole edit is one step");
}

#[test]
fn in_a_floor_plan_the_grid_line_drawn_follows_a_drag_and_escape_ends_the_edit() {
    let mut app = grid_plan();
    app.set_picked_grids(vec![0]);
    let _ = app.update(Message::EditMode);
    let p = app.handles_shown().unwrap()[1].unwrap();
    let (w, h) = app.viewport_size;
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Box { x0: p.0, y0: p.1, x1: p.0, y1: p.1 - 20., width: w, height: h, done: false, add: false }));
    let drawn = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap().datums;
    assert!(drawn[0].b[1] > 8.0, "the drawing shows the end where it is dragged to");
    let _ = app.update(Message::Escape);
    assert!(app.modeller.grid_edit.is_none());
    assert_eq!(app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap().datums[0].b[1], 8.0);
}

#[test]
fn in_a_floor_plan_a_click_on_a_picked_bubble_names_the_grid_line_and_delete_removes_it() {
    let mut app = grid_plan();
    app.modeller.touched = true;
    app.keep_model_history();
    let before = app.modeller.model.grids().to_vec();
    app.set_picked_grids(vec![0]);
    let (w, h) = app.viewport_size;
    let shown = app.picked_grid.unwrap();
    let datum = app.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown)).unwrap();
    let bubble = datum.bubbles(&app.camera.view_proj(w / h), (w, h)).unwrap()[1].0;
    plan_click(&mut app, (bubble.x, bubble.y));
    assert!(app.modeller.grid_name_edit.is_some(), "the bubble opens the name");
    let _ = app.update(Message::GridNameTyped("Z9".into()));
    let _ = app.update(Message::GridNameApply);
    assert_eq!(app.modeller.model.grids()[0].name, "Z9");
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids(), before.as_slice(), "the name is one step");
    app.set_picked_grids(vec![0]);
    let _ = app.update(Message::DeletePicked);
    assert_eq!(app.modeller.model.grids().len(), 2);
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids(), before.as_slice(), "the removal is one step");
}

#[test]
fn tab_edits_the_selected_grid_ends_and_escape_restores_them() {
    let mut app = three_grid_lines();
    app.modeller.touched = true;
    app.keep_model_history();
    app.set_picked_grids(vec![0, 1]);
    let before = app.modeller.model.grids().to_vec();
    assert!(app.wants_tab());
    let _ = app.update(Message::EditMode);
    let handles = app.handles_shown().unwrap();
    assert_eq!(handles.len(),4);
    let p = handles[1].unwrap();
    let (width, height) = app.viewport_size;
    let move_end = |done| Message::Navigate(crate::viewport::Navigate::Box {
        x0: p.0, y0: p.1, x1: p.0 + 5., y1: p.1 - 20., width, height, done, add: false,
    });
    let _ = app.update(move_end(false));
    assert_eq!(app.modeller.model.grids(), before.as_slice());
    assert!(app.handles_shown().unwrap()[1].unwrap().1 < p.1);
    let _ = app.update(move_end(true));
    let now = app.modeller.model.grids();
    assert_eq!(now[0].start,before[0].start);
    assert!(now[0].end.y > before[0].end.y);
    assert_eq!(now[0].end.x,before[0].end.x);
    assert_eq!(now[2],before[2]);
    let _ = app.update(Message::Escape);
    assert_eq!(app.modeller.model.grids(),before.as_slice());
    assert!(app.modeller.grid_edit.is_none());
    let _ = app.update(Message::EditMode);
    drag(&mut app,p,(p.0,p.1-20.));
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.grid_edit.is_none());
    assert_ne!(app.modeller.model.grids(),before.as_slice());
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids(), before.as_slice());
}

#[test]
fn a_series_typed_beside_a_picked_grid_line_adds_parallel_lines_with_the_next_names() {
    use super::modeller_lib::modelling;
    use suite_modeller::grids::spacings;
    use suite_modeller::grids::SeriesMessage;
    use crate::app::Message;
    use glam::DVec2;
    assert_eq!(spacings("5000 3000 3x5400"), Some(vec![5.0, 3.0, 5.4, 5.4, 5.4]));
    assert_eq!(spacings(" 2X1200,5 "), Some(vec![1.2005, 1.2005]));
    for wrong in ["", "abc", "0", "-5", "3x", "x5", "0x5"] {
        assert_eq!(spacings(wrong), None, "{wrong}");
    }
    let mut app = modelling();
    // a line up the plan is numbered: its series goes to the right
    app.add_grid_line(DVec2::new(0.0, 0.0), DVec2::new(0.0, 8.0)).unwrap();
    assert!(app.grid_series_overlay(crate::theme::ThemeKind::Light.palette(), openaec_ui::Language::English).is_some());
    // the field for the series is in the right pane, not over the view: there only when asked for
    let light = crate::theme::ThemeKind::Light.palette();
    assert!(app.grid_series_options(light, openaec_ui::Language::English).is_none());
    let _ = app.update(Message::GridSeries(SeriesMessage::Toggle));
    assert!(app.grid_series_options(light, openaec_ui::Language::English).is_some());
    let _ = app.update(Message::GridSeries(SeriesMessage::Typed("5000 2x3000".into())));
    let _ = app.update(Message::GridSeries(SeriesMessage::Create));
    let lines: Vec<(String, f64)> = app.modeller.model.grids().iter().map(|g| (g.name.clone(), g.start.x)).collect();
    assert_eq!(lines, [("1".to_string(), 0.0), ("2".to_string(), 5.0), ("3".to_string(), 8.0), ("4".to_string(), 11.0)]);
    assert!(app.modeller.grid_series.is_none() && app.picked_modelled_grid() == Some(0), "the field closes, the line stays picked");
    // a line across the plan is lettered: its series goes up
    app.add_grid_line(DVec2::new(12.0, 0.0), DVec2::new(-1.0, 0.0)).unwrap();
    assert!(app.add_grid_series(&[4.0]));
    let across: Vec<(String, f64)> = app.modeller.model.grids().iter().skip(4).map(|g| (g.name.clone(), g.start.y)).collect();
    assert_eq!(across, [("A".to_string(), 0.0), ("B".to_string(), 4.0)]);
    // a text that is no series adds nothing
    let _ = app.update(Message::GridSeries(SeriesMessage::Typed("abc".into())));
    let _ = app.update(Message::GridSeries(SeriesMessage::Create));
    assert_eq!(app.modeller.model.grids().len(), 6);
}

#[test]
fn copy_and_move_take_the_picked_grid_line_when_no_element_is_selected() {
    use suite_modeller::transform::TransformKind;
    let mut app = modelling();
    app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
    app.show_modelled();
    app.pick_grid(Some(0));
    // CO: from one click to the next, the line stays and a parallel one gets the next number
    let _ = app.update(Message::Transform(TransformKind::Copy));
    // (a click near a grid line's end snaps to it, so the clicks are on the ends)
    click(&mut app, 2.0, -1.0);
    click(&mut app, 7.4, -1.0);
    assert_eq!(names(&app), ["1", "2"]);
    let grids = app.modeller.model.grids();
    assert_eq!((grids[0].start, grids[1].start, grids[1].end), (DVec2::new(2.0, -1.0), DVec2::new(7.4, -1.0), DVec2::new(7.4, 8.0)));
    assert_eq!(app.picked_grid, Some(1), "the copy is picked, to copy on");
    // MV: the picked line itself goes, and keeps its name
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 7.4, -1.0);
    click(&mut app, 9.0, -1.0);
    assert_eq!(names(&app), ["1", "2"]);
    assert_eq!(app.modeller.model.grids()[1].start, DVec2::new(9.0, -1.0));
    // a turn takes it too: by the angle typed, about its own middle
    let light = crate::theme::ThemeKind::Light.palette();
    assert!(app.turn_options(light, openaec_ui::Language::English).is_none());
    let _ = app.update(Message::Transform(TransformKind::Rotate));
    assert!(app.turn_options(light, openaec_ui::Language::English).is_some(), "the angle field is in the right pane");
    let _ = app.update(Message::TurnTyped("90".into()));
    let _ = app.update(Message::TurnApply);
    let turned = &app.modeller.model.grids()[1];
    assert!(app.modeller.transform.is_none());
    assert!((turned.start - DVec2::new(13.5, 3.5)).length() < 1e-9 && (turned.end - DVec2::new(4.5, 3.5)).length() < 1e-9, "{turned:?}");
    assert_eq!(app.picked_grid, Some(1), "it stays picked");
}

#[test]
fn a_box_picks_several_grid_lines_which_are_dragged_turned_and_deleted_together() {
    use crate::viewport::Navigate;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    for x in [2.0, 5.0, 8.0] {
        app.add_grid_line(DVec2::new(x, -1.0), DVec2::new(x, 8.0)).unwrap();
    }
    let (w, h) = app.viewport_size;
    let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
    // a box drawn to the right over the first two, whole: they are picked, the third is not
    let (a, b) = (at(&app, 1.0, 9.0), at(&app, 6.0, -2.0));
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    let _ = app.update(Message::Navigate(Navigate::Box { x0, y0, x1, y1, width: w, height: h, done: true, add: false }));
    assert_eq!(app.picked_modelled_grids(), [0, 1]);
    // a drag that starts on one of them moves both, as one step
    let (from, to) = (at(&app, 2.0, 3.0), at(&app, 3.5, 3.0));
    let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done: false, add: false }));
    let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done: true, add: false }));
    let xs: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.start.x).collect();
    assert!((xs[0] - 3.5).abs() < 0.011 && (xs[1] - 6.5).abs() < 0.011 && xs[2] == 8.0, "{xs:?}");
    assert!(app.box_select.is_none() && app.modeller.grid_drag.is_none());
    assert_eq!(app.picked_modelled_grids(), [0, 1], "they stay picked");
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids()[0].start.x, 2.0, "one step back");
    let _ = app.update(Message::Redo);
    // dragged to near the side of a wall that runs its way, the line held lands on that side
    use bim_core::element::PlanarForm;
    let form = PlanarForm::Wall { start: DVec2::new(12.0, -1.0), end: DVec2::new(12.0, 8.0), base: 0.0, height: 3.0 };
    app.add_element("Wall", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
    app.set_picked_grids(vec![2]);
    let (from, to) = (at(&app, 8.0, 3.0), at(&app, 11.6, 3.0));
    for done in [false, true] {
        let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done, add: false }));
    }
    assert!((app.modeller.model.grids()[2].start.x - 11.85).abs() < 1e-9, "{:?}", app.modeller.model.grids()[2]);
    // and near its middle, on its axis
    let (from, to) = (at(&app, 11.85, 3.0), at(&app, 12.04, 3.0));
    for done in [false, true] {
        let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done, add: false }));
    }
    assert!((app.modeller.model.grids()[2].start.x - 12.0).abs() < 1e-9, "{:?}", app.modeller.model.grids()[2]);
    // Delete takes both
    app.set_picked_grids(vec![0, 1]);
    let _ = app.update(Message::DeletePicked);
    assert_eq!(names(&app), ["3"]);
}

#[test]
fn two_clicks_draw_a_grid_line_that_names_itself_and_is_picked() {
    let mut app = modelling();
    let _ = app.update(Message::GridTool);
    assert!(app.modeller.grid_tool && app.grid_hint(openaec_ui::Language::English).is_some());
    click(&mut app, 2.0, -1.0);
    // nearly straight up: put in line with the first point
    click(&mut app, 2.05, 8.0);
    assert!(app.modeller.grid_tool && app.modeller.points.is_empty(), "the tool stays on for the next line");
    let grid = &app.modeller.model.grids()[0];
    assert_eq!((grid.name.as_str(), grid.start, grid.end), ("1", DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)));
    assert_eq!(names(&app), ["1"]);
    assert_eq!(app.picked_grid, Some(0));
    // one across it: lettered
    click(&mut app, -1.0, 3.0);
    click(&mut app, 9.0, 3.0);
    assert_eq!(names(&app), ["1", "A"]);
    // a click of a modelling tool snaps to where they cross
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    click(&mut app, 2.2, 3.2);
    let column = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
    let Shape::Linear(l) = column else { panic!() };
    assert_eq!(l.start.truncate(), DVec2::new(2.0, 3.0));
    app.set_model_tool(None);
}

#[test]
fn a_grid_line_is_taken_back_removed_and_refused_without_length() {
    let mut app = modelling();
    let _ = app.update(Message::GridTool);
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 6.0);
    click(&mut app, 4.0, 0.0);
    click(&mut app, 4.0, 6.0);
    assert_eq!(names(&app), ["1", "2"]);
    // Esc with no point given puts the tool away at once
    let _ = app.update(Message::Escape);
    assert!(!app.modeller.grid_tool);
    // undo takes the last one back, redo gives it again
    let _ = app.update(Message::Undo);
    assert_eq!(names(&app), ["1"]);
    let _ = app.update(Message::Redo);
    assert_eq!(names(&app), ["1", "2"]);
    // Delete removes the picked one
    app.pick_grid(Some(0));
    let _ = app.update(Message::DeletePicked);
    assert_eq!(names(&app), ["2"]);
    assert_eq!(app.picked_grid, None);
    // a line without length is refused and the tool stays on; Esc drops the point, then the tool
    let _ = app.update(Message::GridTool);
    click(&mut app, 8.0, 8.0);
    click(&mut app, 8.0, 8.0);
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::ZeroLength));
    assert!(app.modeller.grid_tool);
    click(&mut app, 1.0, 1.0);
    let _ = app.update(Message::Escape);
    assert!(app.modeller.grid_tool && app.modeller.points.is_empty());
    let _ = app.update(Message::Escape);
    assert!(!app.modeller.grid_tool);
}

#[test]
fn every_grid_line_is_picked_at_once() {
    let mut app = three_grid_lines();
    app.pick_grid(None);
    let _ = app.update(Message::GridSelectAll);
    assert_eq!(app.picked_modelled_grids(), [0, 1, 2]);
    // grid lines and elements are not picked together
    assert!(app.selected_modelled().is_empty());
    // none to pick in a project without
    let mut app = modelling();
    assert!(!app.select_all_grids());
}

#[test]
fn the_length_typed_goes_to_every_grid_line_picked_and_is_one_step() {
    let mut app = three_grid_lines();
    let _ = app.update(Message::GridSelectAll);
    // they differ in length (9, 5, 9): the field shows nothing until one is typed
    assert_eq!(app.grid_length_text(), "");
    let _ = app.update(Message::GridLength("12000".into()));
    assert_eq!(app.grid_length_text(), "12000", "what is typed shows as typed");
    let _ = app.update(Message::GridLengthDone);
    let ends: Vec<(DVec2, DVec2)> = app.modeller.model.grids().iter().map(|g| (g.start, g.end)).collect();
    assert_eq!(
        ends,
        [(DVec2::new(2.0, -1.0), DVec2::new(2.0, 11.0)), (DVec2::new(5.0, -1.0), DVec2::new(5.0, 11.0)), (DVec2::new(8.0, -1.0), DVec2::new(8.0, 11.0))],
        "the starts stay, the ends go to 12 m"
    );
    assert_eq!(app.grid_length_text(), "12000", "they have one length now");
    assert_eq!(app.picked_modelled_grids(), [0, 1, 2], "they stay picked");
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids()[1].end, DVec2::new(5.0, 4.0), "one step back");
    // a comma is a decimal point, and a length of nothing is refused
    let _ = app.update(Message::GridLength("6500,0".into()));
    let _ = app.update(Message::GridLengthDone);
    assert_eq!(app.modeller.model.grids()[1].end, DVec2::new(5.0, 5.5));
    let _ = app.update(Message::GridLength("0".into()));
    let _ = app.update(Message::GridLengthDone);
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotPositive));
    assert_eq!(app.modeller.model.grids()[1].end, DVec2::new(5.0, 5.5));
    // what is not a number leaves them alone
    let _ = app.update(Message::GridLength("abc".into()));
    let _ = app.update(Message::GridLengthDone);
    assert_eq!(app.modeller.model.grids()[0].end, DVec2::new(2.0, 5.5));
}

#[test]
fn a_drag_by_a_bubble_changes_the_length_of_every_grid_line_picked_by_the_same_distance() {
    let mut app = three_grid_lines();
    let _ = app.update(Message::GridSelectAll);
    let (w, h) = app.viewport_size;
    let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
    // the bubble at the far end of the first line, pulled 2 m on
    let from = bubble(&app, 0, 1);
    let (a, b) = (at(&app, 2.0, 8.0), at(&app, 2.0, 10.0));
    drag(&mut app, from, (from.0 + b.0 - a.0, from.1 + b.1 - a.1));
    let tops: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.end.y).collect();
    assert!((tops[0] - 10.0).abs() < 0.05 && (tops[1] - 6.0).abs() < 0.05 && (tops[2] - 10.0).abs() < 0.05, "{tops:?}");
    assert!(app.modeller.model.grids().iter().all(|g| g.start.y == -1.0), "the starts stay");
    assert_eq!(names(&app), ["1", "2", "3"]);
    assert_eq!(app.picked_modelled_grids(), [0, 1, 2], "they stay picked");
    assert!(app.modeller.grid_drag.is_none());
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids()[0].end, DVec2::new(2.0, 8.0), "one step");
    // the bubble at the start end moves the start; a line that would shrink to nothing stays as it is
    let from = bubble(&app, 0, 0);
    let (a, b) = (at(&app, 2.0, -1.0), at(&app, 2.0, 5.0));
    drag(&mut app, from, (from.0 + b.0 - a.0, from.1 + b.1 - a.1));
    let g = app.modeller.model.grids();
    assert!((g[0].start.y - 5.0).abs() < 0.05 && g[0].end.y == 8.0, "{:?}", g[0]);
    assert!(g[1].start.y == -1.0 && g[1].end.y == 4.0, "the short one would pass its other end: it stays {:?}", g[1]);
}

#[test]
fn a_grid_line_not_picked_is_dragged_at_once_and_alone() {
    let mut app = three_grid_lines();
    let (w, h) = app.viewport_size;
    let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
    // nothing picked: grabbed by its line, the middle one moves, the others stay
    app.pick_grid(None);
    assert!(app.picked_modelled_grids().is_empty());
    let (from, to) = (at(&app, 5.0, 2.0), at(&app, 6.2, 2.0));
    drag(&mut app, from, to);
    let xs: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.start.x).collect();
    assert!(xs[0] == 2.0 && (xs[1] - 6.2).abs() < 0.011 && xs[2] == 8.0, "{xs:?}");
    assert_eq!(app.picked_modelled_grids(), [1], "it is picked after");
    assert!(app.box_select.is_none());
}

#[test]
fn a_locked_grid_line_is_not_moved_dragged_lengthened_or_deleted() {
    use suite_modeller::transform::TransformKind;
    let mut app = three_grid_lines();
    // the middle one is locked
    app.set_picked_grids(vec![1]);
    let _ = app.update(Message::GridLock);
    assert!(app.modeller.model.grid_locked(1) && app.picked_grids_locked());
    assert_eq!(app.locked_shown_grids(), [app.shown_grid(1).unwrap()]);
    let _ = app.update(Message::GridSelectAll);
    // a drag of all three moves the free ones, the locked one stays, picked, and the status line says why
    let (w, h) = app.viewport_size;
    let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
    let (from, to) = (at(&app, 2.0, 3.0), at(&app, 3.5, 3.0));
    drag(&mut app, from, to);
    let xs: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.start.x).collect();
    assert!((xs[0] - 3.5).abs() < 0.011 && xs[1] == 5.0 && (xs[2] - 9.5).abs() < 0.011, "{xs:?}");
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Locked));
    assert_eq!(app.picked_modelled_grids(), [0, 1, 2]);
    // a drag that starts on the locked one alone moves nothing, and starts no selection box
    app.set_picked_grids(vec![1]);
    let (from, to) = (at(&app, 5.0, 2.0), at(&app, 6.0, 2.0));
    drag(&mut app, from, to);
    assert_eq!(app.modeller.model.grids()[1].start.x, 5.0);
    assert!(app.box_select.is_none());
    // a length typed leaves it too
    let _ = app.update(Message::GridSelectAll);
    let _ = app.update(Message::GridLength("20000".into()));
    let _ = app.update(Message::GridLengthDone);
    let tops: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.end.y).collect();
    assert_eq!(tops, [19.0, 4.0, 19.0]);
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Locked));
    // Move takes the free ones as well
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 3.5, -1.0);
    click(&mut app, 4.5, -1.0);
    assert_eq!(app.modeller.model.grids()[1].start.x, 5.0);
    // Delete takes the free ones; the locked one stays, picked, under its own name
    let _ = app.update(Message::GridSelectAll);
    let _ = app.update(Message::DeletePicked);
    assert_eq!(names(&app), ["2"]);
    assert_eq!(app.picked_modelled_grids(), [0]);
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Locked));
    // unlocked (the button again, all being locked), it goes
    let _ = app.update(Message::GridLock);
    assert!(!app.modeller.model.grid_locked(0));
    let _ = app.update(Message::DeletePicked);
    assert!(names(&app).is_empty());
}


#[test]
fn a_dragged_grid_line_slides_sideways_only_and_does_not_drift_along_its_length() {
    let mut app = three_grid_lines();
    let (w, h) = app.viewport_size;
    let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
    app.pick_grid(None);
    // the cursor goes 1.2 m across and 3 m up: the line goes 1.2 m across and stays as long
    let (from, to) = (at(&app, 5.0, 2.0), at(&app, 6.2, 5.0));
    drag(&mut app, from, to);
    let line = &app.modeller.model.grids()[1];
    assert!((line.start - DVec2::new(6.2, -1.0)).length() < 0.011 && (line.end - DVec2::new(6.2, 4.0)).length() < 0.011, "{line:?}");
    assert_eq!(line.start.x, line.end.x, "it stays upright");
    // a line across the plan only goes up and down
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.add_grid_line(DVec2::new(-1.0, 3.0), DVec2::new(9.0, 3.0)).unwrap();
    app.pick_grid(None);
    let (from, to) = (at(&app, 2.0, 3.0), at(&app, 6.0, 5.0));
    drag(&mut app, from, to);
    let line = &app.modeller.model.grids()[0];
    assert!((line.start - DVec2::new(-1.0, 5.0)).length() < 0.011 && (line.end - DVec2::new(9.0, 5.0)).length() < 0.011, "{line:?}");
}

#[test]
fn a_grid_line_dragged_along_itself_slides_in_its_own_direction() {
    let mut app = three_grid_lines();
    let (w, h) = app.viewport_size;
    let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
    app.pick_grid(None);
    let before = app.modeller.model.grids().to_vec();
    // the cursor goes 2 m up along the line, and 0.2 m beside it: the line goes 2 m up, as long as it was
    let (from, to) = (at(&app, 5.0, 1.0), at(&app, 5.2, 3.0));
    drag(&mut app, from, to);
    let by = DVec2::new(0.0, 2.0);
    let line = app.modeller.model.grids()[1].clone();
    assert!((line.start - before[1].start - by).length() < 0.011 && (line.end - before[1].end - by).length() < 0.011, "{line:?}");
    assert_eq!(line.start.x, before[1].start.x, "it does not go sideways");
    assert_eq!(app.modeller.model.grids()[0], before[0]);
    // the lines picked with it go along, and it is one step to take back
    app.set_picked_grids(vec![0, 1, 2]);
    let (from, to) = (at(&app, 5.0, 2.0), at(&app, 5.0, 1.0));
    drag(&mut app, from, to);
    for (line, was) in app.modeller.model.grids().iter().zip([&before[0], &line, &before[2]]) {
        assert!((line.start - was.start - DVec2::new(0.0, -1.0)).length() < 0.011, "{line:?} {was:?}");
    }
    app.undo_step();
    assert_eq!(app.modeller.model.grids(), [before[0].clone(), line, before[2].clone()]);
}

#[test]
fn a_click_move_of_a_grid_line_goes_square_to_it_only() {
    use suite_modeller::transform::TransformKind;
    let mut app = three_grid_lines();
    app.show_modelled();
    app.set_picked_grids(vec![2]);
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 8.0, -1.0);
    click(&mut app, 9.5, 3.0);
    let line = &app.modeller.model.grids()[2];
    assert_eq!((line.start, line.end), (DVec2::new(9.5, -1.0), DVec2::new(9.5, 8.0)));
}

#[test]
fn the_grid_tool_snaps_to_the_origin_and_to_the_crossings_of_grid_lines() {
    let mut app = modelling();
    // Ortho would hold the second point along an axis: this is about the snap
    app.modeller.snaps.ortho = false;
    app.add_grid_line(DVec2::new(3.0, -2.0), DVec2::new(3.0, 6.0)).unwrap();
    app.add_grid_line(DVec2::new(-2.0, 4.0), DVec2::new(8.0, 4.0)).unwrap();
    app.show_modelled();
    app.pick_grid(None);
    let _ = app.update(Message::GridTool);
    // a click near the origin (a few pixels off) lands exactly on it
    let (sx, sy) = app.on_screen(glam::DVec3::new(0.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx + 3.0, y: sy - 2.0, width: 1000.0, height: 800.0, add: false }));
    assert_eq!(app.modeller.points.first().copied(), Some(glam::DVec3::ZERO));
    // the second click near where two grid lines cross lands on the crossing
    let (sx, sy) = app.on_screen(glam::DVec3::new(3.0, 4.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx - 2.0, y: sy + 2.0, width: 1000.0, height: 800.0, add: false }));
    let line = app.modeller.model.grids().last().unwrap();
    assert_eq!((line.start, line.end), (DVec2::ZERO, DVec2::new(3.0, 4.0)));
    // and another tool snaps to the crossing too: the first point of a wall
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let (sx, sy) = app.on_screen(glam::DVec3::new(3.0, 4.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx + 2.0, y: sy - 3.0, width: 1000.0, height: 800.0, add: false }));
    assert_eq!(app.modeller.points.first().copied(), Some(glam::DVec3::new(3.0, 4.0, 0.0)));
}

#[test]
fn a_new_project_shows_its_origin_at_zero_and_other_tools_snap_to_it() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    // the mark sits at (0, 0, 0) of a project that has no model opened
    let mark = app.project_origin_mark(openaec_ui::Language::English).unwrap();
    assert_eq!((mark.0, mark.1.as_str()), (glam::Vec3::ZERO, "Origin"));
    assert_eq!(app.project_origin_mark(openaec_ui::Language::Dutch).unwrap().1, "Oorsprong");
    // outside the Modeller there is none
    app.modeller.in_modeller = false;
    assert!(app.project_origin_mark(openaec_ui::Language::English).is_none());
}
#[test]
fn a_cube_stands_with_its_corner_on_the_zero_point_and_goes_along_in_the_ifc() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.show_modelled();
    app.keep_model_history();
    let (before, mark) = (app.modeller.model.iter().count(), app.step_mark());
    let _ = app.update(Message::ZeroCube);
    let cube = *app.selected_modelled().first().expect("it is selected");
    assert_eq!((app.modeller.model.iter().count(), app.step_mark().0), (before + 1, mark.0 + 1));
    // again selects the one there is
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::ZeroCube);
    assert_eq!((app.modeller.model.iter().count(), app.step_mark().0, app.selected_modelled()), (before + 1, mark.0 + 1, vec![cube]));
    // in the IFC, read back, it runs from the zero point to one metre along each axis
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("zero.ifc");
    let ifc = String::from_utf8(crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "zero.ifc").unwrap()).unwrap();
    let name = &app.modeller.model.get(cube).unwrap().name;
    assert!(ifc.lines().any(|line| line.contains("=IFCBUILDINGELEMENTPROXY(") && line.contains(name.as_str())), "{ifc}");
    std::fs::write(&path, ifc).unwrap();
    let read = crate::loaders::load(&path).unwrap();
    let anchor = read.origins.iter().find_map(|o| o.anchor).unwrap_or_default();
    let (mut lo, mut hi) = (glam::DVec3::INFINITY, glam::DVec3::NEG_INFINITY);
    for layer in read.layers.iter() {
        for p in layer.positions.chunks_exact(3) {
            let p = glam::DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64) + anchor;
            (lo, hi) = (lo.min(p), hi.max(p));
        }
    }
    assert!(lo.distance(glam::DVec3::ZERO) < 1e-5 && hi.distance(glam::DVec3::ONE) < 1e-5, "{lo:?} {hi:?}");
    // and it is taken back
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.iter().count(), before);
}

#[test]
fn a_new_model_starts_with_the_cube_when_that_is_chosen() {
    use crate::app::App;
    let mut app = App::default();
    let _ = app.update(Message::NewModel("Level 0"));
    assert_eq!(app.modeller.model.iter().count(), 0);
    let _ = app.update(Message::ToggleZeroCubeNew);
    let _ = app.update(Message::NewModel("Level 0"));
    assert_eq!(app.modeller.model.iter().count(), 1);
    assert!(app.selected_modelled().is_empty(), "nothing is selected in a new model");
    // it is part of the model as it starts: there is no step to take back, and nothing to save
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.iter().count(), 1);
}

#[test]
fn the_lock_button_locks_all_picked_unless_all_are_locked_and_is_a_step_to_take_back() {
    let mut app = three_grid_lines();
    // nothing picked: nothing to lock
    app.pick_grid(None);
    assert!(!app.toggle_grid_lock());
    app.set_picked_grids(vec![0]);
    let _ = app.update(Message::GridLock);
    let _ = app.update(Message::GridSelectAll);
    // one of three is locked: the button locks the rest
    assert!(!app.picked_grids_locked());
    let _ = app.update(Message::GridLock);
    assert!((0..3).all(|i| app.modeller.model.grid_locked(i)));
    let _ = app.update(Message::Undo);
    assert_eq!((0..3).map(|i| app.modeller.model.grid_locked(i)).collect::<Vec<_>>(), [true, false, false], "one step back");
    let _ = app.update(Message::Redo);
    // all locked: it unlocks them
    let _ = app.update(Message::GridLock);
    assert!((0..3).all(|i| !app.modeller.model.grid_locked(i)));
    assert!(app.locked_shown_grids().is_empty());
}

#[test]
fn new_grid_lines_are_locked_when_asked() {
    use suite_modeller::transform::TransformKind;
    let mut app = modelling();
    // not to begin with
    app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
    assert!(!app.modeller.model.grid_locked(0));
    let _ = app.update(Message::GridLockNew(true));
    // one drawn, a series beside it, a copy of it
    app.add_grid_line(DVec2::new(4.0, -1.0), DVec2::new(4.0, 8.0)).unwrap();
    assert!(app.modeller.model.grid_locked(1));
    app.set_picked_grids(vec![0]);
    assert!(app.add_grid_series(&[3.0, 3.0]));
    assert_eq!(app.modeller.model.grids().len(), 4);
    assert!(!app.modeller.model.grid_locked(0) && (1..4).all(|i| app.modeller.model.grid_locked(i)));
    app.set_picked_grids(vec![0]);
    let _ = app.update(Message::Transform(TransformKind::Copy));
    click(&mut app, 2.0, -1.0);
    click(&mut app, 9.0, -1.0);
    assert_eq!(app.modeller.model.grids().len(), 5);
    assert!(app.modeller.model.grid_locked(4) && !app.modeller.model.grid_locked(0));
    let _ = app.update(Message::GridLockNew(false));
    app.add_grid_line(DVec2::new(12.0, -1.0), DVec2::new(12.0, 8.0)).unwrap();
    assert!(!app.modeller.model.grid_locked(5));
}

#[test]
fn a_locked_grid_line_is_written_with_the_project_and_read_back_locked() {
    let mut app = three_grid_lines();
    app.set_picked_grids(vec![2]);
    let _ = app.update(Message::GridLock);
    let json = serde_json::to_value(app.modeller.model.grids()).unwrap();
    let read: Vec<bim_core::GridDef> = serde_json::from_value(json).unwrap();
    assert_eq!(read.iter().map(|g| g.locked).collect::<Vec<_>>(), [false, false, true]);
}

/// Types `text` the way the keyboard does while a tool draws, then Enter.
fn type_and_enter(app: &mut crate::app::App, text: &str) {
    for c in text.chars() {
        let _ = app.update(Message::ToolDigit(c));
    }
    let _ = app.update(Message::MeasureFinish);
}

fn type_name(app: &mut crate::app::App, name: &str) {
    let _ = app.update(Message::GridName(name.into()));
    let _ = app.update(Message::GridNameDone);
}

fn starts(app: &crate::app::App) -> Vec<(String, f64, f64)> {
    app.modeller.model.grids().iter().map(|g| (g.name.clone(), g.start.x, g.start.y)).collect()
}

#[test]
fn copy_with_typed_distances_makes_a_row_of_grid_lines_in_one_step() {
    use suite_modeller::transform::TransformKind;
    let mut app = modelling();
    app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
    app.show_modelled();
    app.pick_grid(Some(0));
    let _ = app.update(Message::Transform(TransformKind::Copy));
    // no click is needed: the distances are typed at once, one after another
    type_and_enter(&mut app, "5400, 5400, 3600");
    let rounded: Vec<(String, f64, f64)> = starts(&app).into_iter().map(|(n, x, y)| (n, (x * 1000.0).round() / 1000.0, y)).collect();
    assert_eq!(rounded, [("1".into(), 2.0, -1.0), ("2".into(), 7.4, -1.0), ("3".into(), 12.8, -1.0), ("4".into(), 16.4, -1.0)]);
    // each copy keeps the length of its source
    assert!(app.modeller.model.grids().iter().all(|g| (g.end.y - 8.0).abs() < 1e-9));
    assert!(app.modeller.transform.is_none() && app.modeller.length_typed.is_empty());
    assert_eq!(app.picked_modelled_grids(), vec![3], "the last copy is picked, to copy on");
    let _ = app.update(Message::Undo);
    assert_eq!(names(&app), ["1"], "one undo takes the row back");
}

#[test]
fn copy_with_a_count_and_a_spacing_goes_towards_the_cursor_and_names_letters() {
    use suite_modeller::transform::TransformKind;
    let mut app = modelling();
    app.add_grid_line(DVec2::new(-1.0, 4.0), DVec2::new(9.0, 4.0)).unwrap();
    app.show_modelled();
    app.pick_grid(Some(0));
    let _ = app.update(Message::Transform(TransformKind::Copy));
    // the cursor is below the line: the copies go down
    app.modeller.cursor = Some(glam::DVec3::new(3.0, 1.0, 0.0));
    type_and_enter(&mut app, "3*2500");
    let ys: Vec<(String, f64)> = app.modeller.model.grids().iter().map(|g| (g.name.clone(), (g.start.y * 1000.0).round() / 1000.0)).collect();
    assert_eq!(ys, [("A".into(), 4.0), ("B".into(), 1.5), ("C".into(), -1.0), ("D".into(), -3.5)]);
    // a text that is no list leaves everything as it is, and stays typed
    let _ = app.update(Message::Transform(TransformKind::Copy));
    for c in "abc".chars() {
        let _ = app.update(Message::ToolDigit(c));
    }
    let _ = app.update(Message::MeasureFinish);
    assert_eq!(app.modeller.model.grids().len(), 4);
}

#[test]
fn a_click_copy_of_a_grid_line_goes_square_to_it_and_every_picked_line_is_copied() {
    use suite_modeller::transform::TransformKind;
    let mut app = three_grid_lines();
    app.show_modelled();
    // the first two, together
    app.set_picked_grids(vec![0, 1]);
    let _ = app.update(Message::Transform(TransformKind::Copy));
    // 3 m across, 2 m up: only the 3 m counts
    click(&mut app, 2.0, -1.0);
    click(&mut app, 5.0, 1.0);
    let grids = app.modeller.model.grids();
    assert_eq!(names(&app), ["1", "2", "3", "4", "5"]);
    assert_eq!((grids[3].start, grids[3].end), (DVec2::new(5.0, -1.0), DVec2::new(5.0, 8.0)));
    assert_eq!((grids[4].start, grids[4].end), (DVec2::new(8.0, -1.0), DVec2::new(8.0, 4.0)));
}

#[test]
fn a_copy_names_itself_in_every_floor_plan_and_the_name_can_be_changed() {
    use suite_modeller::transform::TransformKind;
    let mut app = modelling();
    app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
    app.show_modelled();
    // a second storey, with its plan shown
    app.document.add_level("Level 1", 3.0).unwrap();
    app.show_modelled();
    let level = std::sync::Arc::<str>::from(app.document.levels()[1].path.as_str());
    let _ = app.update(Message::Browser(suite_modeller::browser::BrowserMessage::Level(level)));
    assert!(app.shown_view().is_some(), "a floor plan is shown");
    app.pick_grid(Some(0));
    let _ = app.update(Message::Transform(TransformKind::Copy));
    type_and_enter(&mut app, "5400");
    assert_eq!(names(&app), ["1", "2"]);
    assert!((app.modeller.model.grids()[1].start.x - 7.4).abs() < 1e-9);
    // the copy is picked: its name is typed in the properties
    type_name(&mut app, "B1");
    assert_eq!(names(&app), ["1", "B1"]);
    // a name in use, or none, is not taken
    type_name(&mut app, "1");
    type_name(&mut app, "  ");
    assert_eq!(names(&app), ["1", "B1"]);
    let _ = app.update(Message::Undo);
    assert_eq!(names(&app), ["1", "2"], "the rename is a step of its own");
}

#[test]
fn selected_grid_bubble_renames_only_its_line_and_respects_locks() {
    use crate::app::Message;
    use crate::viewport::Navigate;
    let mut app = three_grid_lines();
    app.pick_grid(None);
    let click = |app: &mut crate::app::App, end| {
        let (width, height) = app.viewport_size;
        let (x, y) = bubble(app, 0, end);
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width, height, add: false }));
    };
    let original = app.modeller.model.grids().to_vec();
    click(&mut app, 0);
    assert!(app.modeller.grid_name_edit.is_none());
    click(&mut app, 1);
    assert_eq!(app.modeller.grid_name_edit.as_ref().unwrap().value, original[0].name);
    for bad in [String::from(" "), original[1].name.clone()] {
        let _ = app.update(Message::GridNameTyped(bad));
        let _ = app.update(Message::GridNameApply);
        assert!(app.modeller.grid_name_edit.is_some());
        assert_eq!(app.modeller.model.grids(), original);
    }
    let _ = app.update(Message::GridNameTyped("  A-12  ".into()));
    let _ = app.update(Message::GridNameApply);
    assert!(app.modeller.grid_name_edit.is_none());
    assert_eq!(app.modeller.model.grids()[0].name, "A-12");
    assert_eq!(app.model.as_ref().unwrap().project.grids[0].name, "A-12");
    assert_eq!(&app.modeller.model.grids()[1..], &original[1..]);
    click(&mut app, 0);
    let _ = app.update(Message::GridNameTyped("100".into()));
    let _ = app.update(Message::Escape);
    assert_eq!(app.modeller.model.grids()[0].name, "A-12");
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.grids(), original);
    app.pick_grid(Some(0));
    app.modeller.model.lock_grid(0, true).unwrap();
    click(&mut app, 1);
    assert!(app.modeller.grid_name_edit.is_none());
    assert!(matches!(app.modeller.refusal, Some(bim_core::Refusal::Locked)));
}

/// The grid lines and levels drawn on view `path`.
fn drawn_on(app: &crate::app::App, path: &str) -> Vec<String> {
    crate::signs::runs(&app.document, path, &app.view_datums(path)).into_iter().map(|r| r.name).collect()
}

#[test]
fn a_grid_line_drawn_on_a_plan_that_names_its_grid_lines_shows_there_and_undo_takes_both_back() {
    let mut app = grid_plan();
    // a second plan, which names its grid lines too
    let added = app.document.add_level("Level 1", 3.0).unwrap();
    let view = app.shown_view().unwrap().to_string();
    let other = app.document.levels()[added].path.clone();
    app.level_added(&other);
    let other = app.document.plans().iter().find(|p| p.level == other).unwrap().path.clone();
    let look = serde_json::json!({ "look": { "show": ["1", "2"], "heads": { "2": "low" } } });
    assert!(app.document.set_view_presentation(&view, look.clone()) && app.document.set_view_presentation(&other, look));
    app.settle_modelled();
    assert_eq!(drawn_on(&app, &view), ["1", "2"]);
    let _ = app.update(Message::GridTool);
    let (w, h) = app.viewport_size;
    for y in [-1.0, 4.0] {
        let at = app.on_screen(glam::DVec3::new(6.5, y, 0.0), w, h).unwrap();
        plan_click(&mut app, at);
    }
    let _ = app.update(Message::Escape);
    assert_eq!(names(&app), ["1", "2", "3", "4"]);
    assert_eq!(drawn_on(&app, &view), ["1", "2", "4"], "the new line shows where it was drawn");
    assert_eq!(drawn_on(&app, &other), ["1", "2"], "the other plan keeps its choice");
    let _ = app.update(Message::Undo);
    assert_eq!(names(&app), ["1", "2", "3"]);
    assert!(!app.modeller.history.can_undo(), "it was one step");
    assert_eq!(app.document.view_presentation(&view)["look"]["show"], serde_json::json!(["1", "2"]), "one step takes the line and its place back");
    let _ = app.update(Message::Redo);
    assert_eq!(drawn_on(&app, &view), ["1", "2", "4"]);
}

#[test]
fn a_grid_line_given_another_name_keeps_its_place_on_the_views_that_name_it() {
    let mut app = grid_plan();
    let view = app.shown_view().unwrap().to_string();
    assert!(app.document.set_view_presentation(&view, serde_json::json!({ "look": { "show": ["1", "2"], "heads": { "2": "low" } } })));
    app.settle_modelled();
    app.pick_grid(Some(1));
    type_name(&mut app, "2a");
    assert_eq!(names(&app), ["1", "2a", "3"]);
    assert_eq!(drawn_on(&app, &view), ["1", "2a"]);
    assert_eq!(app.document.view_presentation(&view)["look"]["heads"], serde_json::json!({ "2a": "low" }));
    let _ = app.update(Message::Undo);
    assert_eq!(drawn_on(&app, &view), ["1", "2"], "the name and its place are one step");
}
