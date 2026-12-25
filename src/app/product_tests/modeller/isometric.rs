//! Isometric views: turned to another corner, kept in the file, the bars in them a layer of their
//! own; and the drawings of a concrete hull that are put together by its drawing templates.

use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::reinforcement::{Net, Nets, BAR_CLASS};
use bim_core::{ElementId, PlanarDef, Shape};
use glam::DVec2;
use openaec_ui::Language::English;
use suite_modeller::{GroupsExt, ModelTool};

/// Two walls of 4 m, 2 m apart, with nets in the first.
fn walls_with_a_net() -> App {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for y in [0.0, 2.0] {
        click(&mut app, 0.0, y);
        click(&mut app, 4.0, y);
        let _ = app.update(Message::Escape);
    }
    app.select_tool();
    let mut e = app.modeller.model.get(ElementId(1)).unwrap().clone();
    e.nets = Some(Nets { cover: None, bottom: Net { diameter: 0.008, spacing: 0.15 }, top: None, cages: None });
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    app
}

/// How many lines the drawing of the view has.
fn lines(app: &mut App, view: &str) -> usize {
    app.cut_view(view);
    crate::drawing::drawn(app.cuts.get(view).expect("its drawing")).count()
}

#[test]
fn an_isometric_view_is_turned_to_another_corner_and_kept_in_the_file() {
    let mut app = walls_with_a_net();
    let _ = app.update(Message::NewIsometric("Isometric"));
    assert_eq!(app.document.sections().len(), 1);
    let view = app.document.sections()[0].clone();
    assert!(view.is_isometric());
    assert_eq!(app.active_plan.as_deref(), Some(view.path.as_str()));
    // from the opposite corner it looks the other way in plan, and as far down
    let was = view.looks();
    let _ = app.update(Message::IsometricFrom(view.path.as_str().into(), 2));
    let now = app.document.sections()[0].looks();
    assert!((was[0] + now[0]).abs() < 1e-9 && (was[1] + now[1]).abs() < 1e-9 && (was[2] - now[2]).abs() < 1e-9, "{was:?} {now:?}");
    let scene = app.model.clone().unwrap();
    let written = crate::export::ifcx::write_value(&scene, &app.document, "iso.ifcx", false).to_string();
    let source = crate::loaders::Source::Bytes { name: "iso.ifcx".into(), data: std::sync::Arc::new(written.into_bytes()) };
    let read = crate::loaders::load_stack(&[source], &crate::loaders::Progress::default()).expect("the file opens");
    let mut again = modelling();
    let _ = again.update(Message::Loaded(Ok(std::sync::Arc::new(read))));
    assert!(again.document.sections().iter().any(|s| s.is_isometric()));
}

#[test]
fn the_bars_in_an_isometric_view_go_with_their_layer() {
    let mut app = walls_with_a_net();
    let _ = app.update(Message::NewIsometric("Isometric"));
    let view = app.document.sections()[0].path.clone();
    let with = lines(&mut app, &view);
    let bars = app.rebar_lines(None).len();
    assert!(bars > 20 && with > bars, "{with} lines, {bars} bars");
    // the formwork template hides the bars
    assert!(app.set_view_template(&view, Some("fabrication-prefab-concrete-hull-formwork")));
    assert_eq!(app.template_shows(&view, &format!("Level 0 › {BAR_CLASS}")), Some(false));
    let without = lines(&mut app, &view);
    assert!(without > 0 && without + bars <= with + 1, "{without} of {with}, {bars} bars");
    // and leaves the wall they lie in: the drawing is that of the walls without a net
    let mut e = app.modeller.model.get(ElementId(1)).unwrap().clone();
    e.nets = None;
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    assert_eq!(lines(&mut app, &view), without);
}

#[test]
fn a_view_made_or_removed_is_a_step_that_is_taken_back() {
    let mut app = walls_with_a_net();
    app.keep_model_history();
    let _ = app.update(Message::NewIsometric("Isometric"));
    let view = app.document.sections()[0].clone();
    let _ = app.update(Message::Undo);
    assert!(app.document.sections().is_empty() && !app.open_plans.iter().any(|v| *v.path == view.path));
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.sections()[0], view);
    let _ = app.update(Message::RemoveSection(view.path.as_str().into()));
    assert!(app.document.sections().is_empty());
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.sections()[0], view);
}

#[test]
fn a_hull_gets_a_formwork_and_a_reinforcement_drawing() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    let _ = app.update(Message::Escape);
    app.select_tool();
    let level = app.work_plane().2;
    let p = DVec2::new;
    let form = PlanarForm::Slab { outline: vec![p(-0.1, -0.1), p(4.1, -0.1), p(4.1, 2.1), p(-0.1, 2.1)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
    app.add_element("Floor", level, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    let ids: Vec<ElementId> = app.modeller.model.iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), 5);
    for id in &ids {
        let mut e = app.modeller.model.get(*id).unwrap().clone();
        e.nets = Some(Nets { cover: None, bottom: Net { diameter: 0.008, spacing: 0.15 }, top: None, cages: None });
        app.modeller.model.replace(e).unwrap();
    }
    app.show_modelled();
    app.select_modelled_group(&ids);
    assert!(app.group_selected());
    let id = app.modeller.model.groups()[0].id;
    app.rename_group(id, "Hull");
    app.keep_model_history();
    let views = |app: &App| app.document.plans().len() + app.document.sections().len();
    let before = views(&app);
    app.assembly_drawing(id, English);
    app.keep_model_history();
    // one step: its sheets and every view on them go, and come again
    let made = views(&app);
    let _ = app.update(Message::Undo);
    assert!(app.document.sheets().is_empty() && views(&app) == before && made == before + 10);
    let _ = app.update(Message::Redo);
    assert!(app.document.sheets().len() == 2 && views(&app) == made);
    let names: Vec<String> = app.document.sheets().iter().map(|s| s.name.clone()).collect();
    assert!(names.len() == 2 && names[0].ends_with("formwork drawing") && names[1].ends_with("reinforcement drawing"), "{names:?}");
    // each: a plan, an isometric view, a table and two sections, none over another on the paper
    for sheet in app.document.sheets().to_vec() {
        assert_eq!(sheet.views.len(), 5);
        let boxes: Vec<([f64; 2], [f64; 2])> = sheet.views.iter().map(|v| {
            let item = app.layout_items(std::slice::from_ref(&v.plan)).into_iter().next().expect("its size");
            (std::array::from_fn(|k| v.at[k] + item.lo[k] / v.scale), std::array::from_fn(|k| v.at[k] + item.hi[k] / v.scale))
        }).collect();
        for (k, (alo, ahi)) in boxes.iter().enumerate() {
            assert!((0..2).all(|i| alo[i] >= -1e-6 && ahi[i] <= sheet.paper[i] + 1e-6), "on the paper: {alo:?} {ahi:?} {:?}", sheet.paper);
            for (blo, bhi) in &boxes[..k] {
                assert!((0..2).any(|i| ahi[i] <= blo[i] + 1e-6 || bhi[i] <= alo[i] + 1e-6), "{alo:?} {ahi:?} over {blo:?} {bhi:?}");
            }
        }
    }
    // no two views have one path, not after the file was opened again and drawn again either
    let scene = app.model.clone().unwrap();
    let written = crate::export::ifcx::write_value(&scene, &app.document, "hull.ifcx", false).to_string();
    let source = crate::loaders::Source::Bytes { name: "hull.ifcx".into(), data: std::sync::Arc::new(written.into_bytes()) };
    let read = crate::loaders::load_stack(&[source], &crate::loaders::Progress::default()).expect("the file opens");
    let mut again = modelling();
    let _ = again.update(Message::Loaded(Ok(std::sync::Arc::new(read))));
    let id = again.modeller.model.groups()[0].id;
    again.assembly_drawing(id, English);
    let paths: Vec<&str> = again.document.plans().iter().map(|v| v.path.as_str()).chain(again.document.sections().iter().map(|s| s.path.as_str())).collect();
    assert!(again.document.sheets().len() == 4 && paths.iter().collect::<std::collections::HashSet<_>>().len() == paths.len(), "{paths:?}");
}
