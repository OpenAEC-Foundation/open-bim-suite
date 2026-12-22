use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::Message;
use bim_core::element::PlanarForm;
use bim_core::{CastInKind, ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};
use openaec_ui::Language;
use suite_modeller::placement::PlaceMessage;
use suite_modeller::ModelTool;

/// A model with a concrete wall of 4 m long, 3 m high and 0.2 m thick along x (id 1), the Cast-in
/// tool on.
fn with_wall() -> crate::app::App {
    let mut app = modelling();
    let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
    app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.set_model_tool(Some((ModelTool::CastIn, "Cast-in item")));
    app
}

/// The cast-in items of the model, with what they are cast into.
fn items(app: &crate::app::App) -> Vec<(ElementId, ElementId, CastInKind)> {
    app.modeller.model.iter().filter_map(|e| e.cast_in.as_ref().map(|c| (e.id, c.host, c.kind))).collect()
}

#[test]
fn the_cast_in_tool_puts_an_item_on_the_face_clicked_held_by_that_element_in_one_undo_step() {
    let mut app = with_wall();
    // seen from above, the click lands on the head of the wall: the coupler goes in there, flush
    click(&mut app, 2.0, 0.0);
    assert_eq!(items(&app), [(ElementId(2), ElementId(1), CastInKind::Coupler)]);
    let grid = app.modeller.model.grid;
    let e = app.modeller.model.get(ElementId(2)).unwrap();
    assert_eq!((e.class(), e.name.as_str()), ("IfcDiscreteAccessory", "Threaded coupler M30 1"));
    let Shape::Point(p) = e.shape_in_project(&grid) else { panic!("a point element") };
    // (a click is placed to the pixel: 10 px to the metre)
    assert!((p.at - DVec3::new(2.0, 0.0, 3.0)).length() < 0.02, "{:?}", p.at);
    assert_eq!(p.size, DVec3::new(0.03, 0.03, 0.15));
    assert!((e.cast_in.as_ref().unwrap().axis - -DVec3::Z).length() < 1e-9, "into the wall");
    // the host's name is what its properties show
    assert_eq!(app.modeller.model.get(e.cast_in.as_ref().unwrap().host).map(|h| h.name.as_str()), Some("Wall 1"));
    // one step: back, and again
    let _ = app.update(Message::Undo);
    assert_eq!((app.modeller.model.len(), items(&app).len()), (1, 0), "placing is one step");
    let _ = app.update(Message::Redo);
    assert_eq!(items(&app).len(), 1);
    // away from every wall nothing is placed
    click(&mut app, 20.0, 20.0);
    assert_eq!(app.modeller.model.len(), 2);
}

#[test]
fn choosing_a_kind_changes_what_is_placed_and_the_remote_control_finds_it_in_the_list() {
    let mut app = with_wall();
    app.place_message(PlaceMessage::CastIn(CastInKind::Plate));
    click(&mut app, 1.0, 0.0);
    // the remote control picks by name, in English or as shown
    let list = app.tool_options(Language::English).into_iter().find(|(name, _, _)| *name == "kind").expect("a list of kinds");
    assert_eq!((list.1.len(), list.2.as_str()), (5, "Cast-in plate"));
    assert!(app.pick_tool_option("kind", "hijsanker", Language::Dutch));
    click(&mut app, 2.0, 0.0);
    assert!(app.pick_tool_option("kind", "doorvoer", Language::Dutch));
    click(&mut app, 3.0, 0.0);
    assert!(!app.pick_tool_option("kind", "sofa", Language::English));
    let placed: Vec<(CastInKind, DVec3, &str)> = app
        .modeller
        .model
        .iter()
        .filter_map(|e| match (&e.shape, &e.cast_in) {
            (Shape::Point(p), Some(c)) => Some((c.kind, p.size, e.class())),
            _ => None,
        })
        .collect();
    // (each as long as the wall's head allows: a plate of 10 mm, an anchor of 200 mm, and a sleeve through the
    // whole wall, which is 3 m high)
    assert_eq!(placed[0], (CastInKind::Plate, DVec3::new(0.15, 0.15, 0.01), "IfcDiscreteAccessory"));
    assert_eq!(placed[1], (CastInKind::LiftingAnchor, DVec3::new(0.02, 0.02, 0.2), "IfcDiscreteAccessory"));
    assert_eq!((placed[2].0, placed[2].2), (CastInKind::Sleeve, "IfcBuildingElementProxy"));
    // the strip takes the sizes of the kind and shows them in its fields
    assert_eq!(app.tool_settings().map(|(_, s)| (s.cast_in, s.width, s.height)), Some((CastInKind::Sleeve, 0.11, Some(0.2))));
}

#[test]
fn in_a_plan_the_item_goes_in_the_side_of_the_wall_nearer_the_point_and_a_sleeve_goes_through() {
    let mut app = with_wall();
    app.place_message(PlaceMessage::CastIn(CastInKind::Sleeve));
    let wall_volume = |app: &crate::app::App| app.modeller.model.evaluate(ElementId(1)).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let whole = wall_volume(&app);
    app.place_cast_in_plan(DVec2::new(1.0, 0.05));
    let grid = app.modeller.model.grid;
    let e = app.modeller.model.get(ElementId(2)).expect("the sleeve");
    let Shape::Point(p) = e.shape_in_project(&grid) else { panic!() };
    // on the side face at y = 0.1, at the 1 m of the strip above the level, running in along -y
    assert!((p.at - DVec3::new(1.0, 0.1, 1.0)).length() < 1e-6, "{:?}", p.at);
    assert!((e.cast_in.as_ref().unwrap().axis - -DVec3::Y).length() < 1e-9);
    assert!((p.size.z - 0.2).abs() < 1e-6, "as long as the wall is thick");
    // its hole is out of the concrete
    assert!(whole - wall_volume(&app) > 0.9 * std::f64::consts::PI / 4.0 * 0.11 * 0.11 * 0.2);
    // from the other side it goes in the other face
    app.place_cast_in_plan(DVec2::new(3.0, -0.05));
    let Shape::Point(q) = app.modeller.model.get(ElementId(3)).unwrap().shape_in_project(&grid) else { panic!() };
    assert!((q.at - DVec3::new(3.0, -0.1, 1.0)).length() < 1e-6, "{:?}", q.at);
}

#[test]
fn deleting_the_host_deletes_its_items_in_one_step_and_taking_it_back_restores_both() {
    let mut app = with_wall();
    click(&mut app, 1.0, 0.0);
    click(&mut app, 3.0, 0.0);
    assert_eq!(items(&app).len(), 2);
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::Delete, Language::English));
    assert_eq!(app.modeller.model.len(), 0, "the items went with the wall");
    let _ = app.update(Message::Undo);
    assert_eq!((app.modeller.model.len(), items(&app).len()), (3, 2));
    assert!(items(&app).iter().all(|(_, host, _)| *host == ElementId(1)));
}

#[test]
fn moving_the_host_takes_its_items_along() {
    let mut app = with_wall();
    click(&mut app, 2.0, 0.0);
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    let map = suite_modeller::transform::Map::Shift(DVec3::new(0.0, 5.0, 0.0));
    app.transform_elements(&[ElementId(1)], &map, false);
    let grid = app.modeller.model.grid;
    let Shape::Point(p) = app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&grid) else { panic!() };
    assert!((p.at - DVec3::new(2.0, 5.0, 3.0)).length() < 0.02, "{:?}", p.at);
}
