//! Openings as elements of their own: placed in a wall with a draft, or made for a window and
//! following it, taken back in one step, kept in the file and written as openings in IFC.

use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::kinds::modeller::placement::PlaceMessage;
use crate::app::kinds::modeller::voids::VoidMessage;
use crate::app::{App, Message};
use bim_core::element::PointDef;
use bim_core::{ElementId, Shape};
use glam::DVec3;
use serde_json::json;
use suite_modeller::element_props::ElementField;
use suite_modeller::transform::Map;
use suite_modeller::ModelTool;

const WALL: ElementId = ElementId(1);

/// A wall of 6 m along x, in the Modeller, with no tool on.
fn walled() -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    let _ = app.update(Message::Escape);
    app.select_tool();
    app
}

fn volume(app: &App) -> f64 {
    app.modeller.model.evaluate(WALL).unwrap().iter().map(|p| p.solid.volume()).sum()
}

fn point(app: &App, id: ElementId) -> PointDef {
    let Shape::Point(p) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    p
}

fn voids(app: &App) -> Vec<ElementId> {
    app.modeller.model.iter().filter(|e| e.void_form().is_some()).map(|e| e.id).collect()
}

/// A wall with a window in it that is selected.
fn with_window() -> (App, ElementId) {
    let mut app = walled();
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    app.place_opening_at(ModelTool::Window, 2.0, 0.0, 0.0, None);
    app.select_tool();
    let window = app.modeller.model.iter().find(|e| e.class() == "IfcWindow").unwrap().id;
    app.select_modelled_all(&[window]);
    (app, window)
}

fn typed(app: &mut App, field: ElementField, value: &str) {
    let _ = app.update(Message::ElementField(field, value.into()));
    let _ = app.update(Message::ElementFieldDone);
}

#[test]
fn an_opening_is_placed_with_its_draft_and_changed_by_its_properties() {
    let mut app = walled();
    let whole = volume(&app);
    let thick = 0.2f64.max(match app.modeller.model.get(WALL).unwrap().shape { Shape::Planar(ref p) => p.total_thickness(), _ => 0.0 });
    app.set_model_tool(Some((ModelTool::Void, "Opening")));
    assert_eq!(app.modeller.placement.frame, ModelTool::Window, "the Frame button goes on with frames");
    let _ = app.update(Message::Place(PlaceMessage::Field(suite_modeller::placement::PlaceField::Depth, "0.02".into())));
    app.place_opening_at(ModelTool::Void, 3.0, 0.0, 0.0, None);
    app.select_tool();
    let [id] = voids(&app)[..] else { panic!() };
    assert_eq!(app.modeller.model.get(id).unwrap().void_form().unwrap().draft, 0.02);
    let p = point(&app, id);
    assert!((p.size.y - thick).abs() < 1e-9, "as deep as its wall");
    assert!(whole - volume(&app) > p.size.x * p.size.z * thick, "wider at one face");
    app.select_modelled_all(&[id]);
    typed(&mut app, ElementField::VoidDraft, "0");
    assert!((whole - volume(&app) - p.size.x * p.size.z * thick).abs() < 1e-9);
    typed(&mut app, ElementField::Width, "0.8");
    typed(&mut app, ElementField::VoidSill, "0.5");
    typed(&mut app, ElementField::VoidAngle, "5");
    let form = app.modeller.model.get(id).unwrap().void_form().unwrap();
    assert!((form.draft - thick * 5f64.to_radians().tan()).abs() < 1e-9);
    let p = point(&app, id);
    assert!((p.size.x - 0.8).abs() < 1e-9 && (p.at.z - 0.5).abs() < 1e-9);
    let _ = app.update(Message::Void(VoidMessage::WideLeft(true)));
    assert!(app.modeller.model.get(id).unwrap().void_form().unwrap().left);
    let _ = app.update(Message::Undo);
    assert!(!app.modeller.model.get(id).unwrap().void_form().unwrap().left);
}

#[test]
fn an_opening_made_for_a_window_follows_it_and_is_one_step() {
    let (mut app, window) = with_window();
    let before = volume(&app);
    let _ = app.update(Message::Void(VoidMessage::Around));
    let [id] = voids(&app)[..] else { panic!() };
    assert_eq!(app.selected_modelled(), [id]);
    let (w, v) = (point(&app, window), point(&app, id));
    assert!((v.size.x - w.size.x - 0.02).abs() < 1e-9 && (v.size.z - w.size.z - 0.02).abs() < 1e-9);
    assert!(volume(&app) < before);
    // moved and widened, the opening goes with it
    app.transform_elements(&[window], &Map::Shift(DVec3::new(1.0, 0.0, 0.0)), false);
    assert!((point(&app, id).at.x - 3.0).abs() < 1e-9);
    app.sel.clear();
    app.select_modelled_all(&[window]);
    typed(&mut app, ElementField::Width, "1.5");
    assert!((point(&app, id).size.x - 1.52).abs() < 1e-9);
    // copied with its window it is the copy's; copied alone it stands by itself
    let made = app.transform_elements(&[window, id], &Map::Shift(DVec3::new(-2.0, 0.0, 0.0)), true);
    assert_eq!(app.modeller.model.get(made[1]).unwrap().void_form().unwrap().around, Some(made[0]));
    assert_eq!(app.modeller.model.get(id).unwrap().void_form().unwrap().around, Some(window));
    // let go, it stays where it is
    app.sel.clear();
    app.select_modelled_all(&[id]);
    let _ = app.update(Message::Void(VoidMessage::LetGo));
    app.transform_elements(&[window], &Map::Shift(DVec3::new(0.5, 0.0, 0.0)), false);
    assert!((point(&app, id).at.x - 3.0).abs() < 1e-9);
}

#[test]
fn making_an_opening_is_taken_back_in_one_step() {
    let (mut app, _) = with_window();
    // (what was done before is a step of its own)
    let _ = app.update(Message::Escape);
    let window = app.modeller.model.iter().find(|e| e.class() == "IfcWindow").unwrap().id;
    app.select_modelled_all(&[window]);
    let before = volume(&app);
    let _ = app.update(Message::Void(VoidMessage::Around));
    assert_eq!(voids(&app).len(), 1);
    let _ = app.update(Message::Undo);
    assert!(voids(&app).is_empty());
    assert!((volume(&app) - before).abs() < 1e-12 && app.modeller.model.get(window).is_some());
    let _ = app.update(Message::Redo);
    assert_eq!(voids(&app).len(), 1);
}

#[test]
fn an_opening_is_kept_in_the_file_and_is_an_opening_in_ifc() {
    let (mut app, window) = with_window();
    crate::remote::openings::openings(&mut app, &json!({ "action": "around", "elements": [window.0], "clearance": 15, "draft": 10, "wide": "inside" })).unwrap();
    let told = crate::remote::openings::openings(&mut app, &json!({ "action": "place", "wall": 1, "along": 4500, "sill": 0, "width": 900, "height": 2100 })).unwrap();
    assert_eq!(told["openings"].as_array().unwrap().len(), 2, "{told}");
    assert_eq!((told["openings"][0]["clearance"].as_f64(), told["openings"][0]["wide"].as_str(), told["openings"][0]["walls"][0].as_u64()), (Some(15.0), Some("inside"), Some(1)), "{told}");
    let id = told["openings"][1]["id"].as_u64().unwrap();
    crate::remote::openings::openings(&mut app, &json!({ "action": "set", "elements": [id], "width": 1000, "draft": 5 })).unwrap();
    assert!((point(&app, ElementId(id)).size.x - 1.0).abs() < 1e-9);
    assert!(crate::remote::openings::openings(&mut app, &json!({ "action": "set", "elements": [window.0], "width": 1000 })).is_err());

    let scene = app.model.clone().unwrap();
    let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document_now(), "wall.ifc").unwrap()).unwrap();
    assert_eq!(ifc.matches("IFCOPENINGELEMENT(").count(), 2);
    assert_eq!(ifc.matches("IFCRELVOIDSELEMENT(").count(), 2);
    assert_eq!(ifc.matches("IFCRELFILLSELEMENT(").count(), 1, "the window stands in its opening");
    assert_eq!(ifc.matches("IFCFACETEDBREP(").count(), 2, "both have a draft");
    assert!(ifc.contains("OpenAEC_Opening") && ifc.contains("'Draft'") && !ifc.contains("IFCBUILDINGELEMENTPROXY("));

    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "wall.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "wall.ifcx".into(), data: std::sync::Arc::new(bytes) };
    let mut back = App::default();
    back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap()));
    for id in voids(&app) {
        assert_eq!(back.modeller.model.get(id), app.modeller.model.get(id));
    }
    assert_eq!(voids(&back).len(), 2);
}
