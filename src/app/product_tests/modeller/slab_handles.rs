#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::slab_handles::*;
use suite_modeller::edit::{EditEvent};
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape, SystemDef};
use glam::{DVec2, DVec3};
use iced::Color;

use super::modeller_lib::modelling;


use crate::app::Message;

use crate::viewport::camera::ViewPreset;

pub fn slab_shape(outline: &[(f64, f64)], top: f64, thickness: f64) -> Shape {
    let outline = outline.iter().map(|&(x, y)| DVec2::new(x, y)).collect();
    Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness, openings: Vec::new(), build_up: None })
}

pub fn parts(shape: &Shape) -> (Vec<DVec2>, f64, f64) {
    let (outline, top, thickness) = slab(shape).unwrap();
    (outline, top, thickness)
}

/// A floor 4 × 3 m, its top at 3 m, 0.25 m thick, selected, seen from above.
pub fn floor_selected() -> (App, ElementId) {
    let mut app = modelling();
    let id = app.add_element("Floor", None, slab_shape(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)], 3.0, 0.25)).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    (app, id)
}

pub fn now(app: &App, id: ElementId) -> (Vec<DVec2>, f64, f64) {
    parts(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid))
}

/// Drags `handle` of the selected floor to under scene point `to` and lets go.
pub fn drag(app: &mut App, id: ElementId, handle: SlabHandle, to: DVec3) {
    let index = app.slab_grips(id).iter().position(|(h, _)| *h == handle).expect("the grip shows");
    let (sx, sy) = app.on_screen(to, 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
    let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Edit(EditEvent::Release));
}

pub fn close(a: &[DVec2], b: &[(f64, f64)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, &(x, y))| (*p - DVec2::new(x, y)).length() < 1e-9)
}

const RECT: [(f64, f64); 4] = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];

/// A floor of hollow-core slabs, 3.6 m of line along y = 0 and 6 m wide, its top at 3 m,
/// selected, seen from above.
pub fn lying_selected() -> (App, ElementId) {
    let mut app = modelling();
    let library = bim_library::Library::starter();
    let generic = SystemDef { start: DVec2::ZERO, end: DVec2::new(3.6, 0.0), base: 3.0, height: 6.0, spacing: DVec2::new(1.2, 6.0), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let floor = generic.laid(library.system_type("system.hollow-core-260").unwrap()).unwrap();
    let id = app.add_element("Floor", None, Shape::System(floor)).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    (app, id)
}

pub fn lying(app: &App, id: ElementId) -> SystemDef {
    let Shape::System(s) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!("a system") };
    s
}

#[test]
fn a_selected_slab_has_a_grip_on_every_edge_and_dragging_one_moves_the_edge() {
    let (mut app, id) = floor_selected();
    // from above: the four edges; the top and the underside go the way the view looks
    let grips = app.slab_grips(id);
    assert_eq!(grips.iter().map(|(h, _)| *h).collect::<Vec<_>>(), (0..4).map(SlabHandle::Edge).collect::<Vec<_>>());
    assert!((grips[1].1 - DVec3::new(4.0, 1.5, 2.875)).length() < 1e-9);
    let overlay = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
    assert_eq!(overlay.points.len(), 4);
    assert_eq!(overlay.lines.as_ref().map(Vec::len), Some(4));
    // the east edge a metre out; the cursor off its line counts for nothing
    drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(5.0, 2.6, 0.0));
    assert!(close(&now(&app, id).0, &[(0.0, 0.0), (5.0, 0.0), (5.0, 3.0), (0.0, 3.0)]), "{:?}", now(&app, id).0);
    assert!(app.modeller.slab_drag.is_none());
    assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
    let _ = app.update(Message::Undo);
    assert!(close(&now(&app, id).0, &RECT), "one step back");
}

#[test]
fn in_a_section_the_side_of_a_floor_is_dragged() {
    let (mut app, id) = floor_selected();
    app.camera.set_preset(ViewPreset::Front);
    // from the front: the two sides the view cuts, the top and the underside
    let shown: Vec<SlabHandle> = app.slab_grips(id).iter().map(|(h, _)| *h).collect();
    assert_eq!(shown, vec![SlabHandle::Edge(1), SlabHandle::Edge(3), SlabHandle::Top]);
    drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(5.0, 0.0, 2.9));
    assert!(close(&now(&app, id).0, &[(0.0, 0.0), (5.0, 0.0), (5.0, 3.0), (0.0, 3.0)]), "{:?}", now(&app, id).0);
    // the top up 0.2 m: the whole floor goes up, as thick as it was (its thickness is its type's)
    app.select_modelled(id);
    drag(&mut app, id, SlabHandle::Top, DVec3::new(1.0, 0.0, 3.2));
    let (_, top, thickness) = now(&app, id);
    assert!((top - 3.2).abs() < 1e-9 && (thickness - 0.25).abs() < 1e-9, "{top} {thickness}");
}

#[test]
fn a_floor_has_no_grip_on_its_underside_and_an_edge_pushed_through_is_refused() {
    let (mut app, id) = floor_selected();
    app.camera.set_preset(ViewPreset::Front);
    assert_eq!(app.slab_grips(id).len(), 3, "two sides and the top");
    // an edge pushed through the far side: the outline would cross itself
    app.camera.set_preset(ViewPreset::Top);
    drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(-2.0, 1.5, 0.0));
    assert!(app.modeller.refusal.is_some());
    assert!(close(&now(&app, id).0, &RECT));
}

#[test]
fn a_top_near_a_level_goes_to_it_and_esc_drops_a_drag() {
    let (mut app, id) = floor_selected();
    let _ = app.document.add_level("Level 1", 3.3);
    app.camera.set_preset(ViewPreset::Front);
    drag(&mut app, id, SlabHandle::Top, DVec3::new(2.0, 0.0, 3.26));
    assert!((now(&app, id).1 - 3.3).abs() < 1e-9, "{}", now(&app, id).1);
    app.select_modelled(id);
    let index = app.slab_grips(id).iter().position(|(h, _)| *h == SlabHandle::Edge(1)).unwrap();
    let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
    assert!(app.modeller.slab_drag.is_some());
    let _ = app.update(Message::Escape);
    assert!(app.modeller.slab_drag.is_none());
    assert!(close(&now(&app, id).0, &RECT));
    assert_eq!(app.selected_modelled(), vec![id], "the floor stays selected");
}

#[test]
fn a_lying_system_has_a_grip_on_each_side_and_they_keep_it_a_rectangle() {
    let (mut app, id) = lying_selected();
    let shown: Vec<SlabHandle> = app.slab_grips(id).into_iter().map(|(h, _)| h).collect();
    assert_eq!(shown, (0..4).map(SlabHandle::Edge).collect::<Vec<_>>(), "from above: its four sides");
    let near = |a: DVec2, x: f64, y: f64| (a - DVec2::new(x, y)).length() < 1e-9;
    // the far side: it reaches farther, its line stays
    drag(&mut app, id, SlabHandle::Edge(2), DVec3::new(1.8, 7.2, 3.0));
    let s = lying(&app, id);
    assert!(near(s.start, 0.0, 0.0) && near(s.end, 3.6, 0.0) && (s.height - 7.2).abs() < 1e-9, "{s:?}");
    // the side on its line: the line goes along, the far side stays
    drag(&mut app, id, SlabHandle::Edge(0), DVec3::new(1.8, -1.2, 3.0));
    let s = lying(&app, id);
    assert!(near(s.start, 0.0, -1.2) && near(s.end, 3.6, -1.2) && (s.height - 8.4).abs() < 1e-9, "{s:?}");
    // its ends: the line longer at either one
    drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(4.8, 3.0, 3.0));
    drag(&mut app, id, SlabHandle::Edge(3), DVec3::new(-1.2, 3.0, 3.0));
    let s = lying(&app, id);
    assert!(near(s.start, -1.2, -1.2) && near(s.end, 4.8, -1.2) && (s.height - 8.4).abs() < 1e-9, "{s:?}");
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
}

#[test]
fn a_lying_system_dragged_through_itself_is_refused_and_its_top_moves_all_of_it() {
    let (mut app, id) = lying_selected();
    let before = lying(&app, id);
    drag(&mut app, id, SlabHandle::Edge(2), DVec3::new(1.8, -3.0, 3.0));
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotPositive));
    assert_eq!(lying(&app, id), before, "nothing changed");
    // in an elevation the top shows, and no underside: its type makes its thickness
    app.select_modelled(id);
    app.camera.set_preset(ViewPreset::Front);
    let shown: Vec<SlabHandle> = app.slab_grips(id).into_iter().map(|(h, _)| h).collect();
    assert!(shown.contains(&SlabHandle::Top) && shown.iter().all(|h| matches!(h, SlabHandle::Top | SlabHandle::Edge(_))), "{shown:?}");
    drag(&mut app, id, SlabHandle::Top, DVec3::new(1.8, 0.0, 3.5));
    let s = lying(&app, id);
    assert!((s.base - 3.5).abs() < 1e-9 && (s.height - 6.0).abs() < 1e-9, "{s:?}");
}
