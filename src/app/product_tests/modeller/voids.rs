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

#[test]
fn a_wall_bowed_in_the_pane_takes_its_window_along_and_is_cut_in_two_arcs() {
    let mut app = walled();
    app.select_modelled(WALL);
    let _ = app.update(Message::Void(VoidMessage::In(false)));
    let id = app.selected_modelled()[0];
    let before = point(&app, id);
    app.keep_model_history();
    app.select_modelled(WALL);
    assert!(app.element_properties(app.theme.palette(), openaec_ui::Language::English).is_some());
    let bow = |app: &mut App, typed: &str| {
        app.select_modelled(WALL);
        let _ = app.update(Message::ElementField(ElementField::Bow, typed.into()));
        let _ = app.update(Message::ElementFieldDone);
    };
    bow(&mut app, "1500");
    assert_eq!(app.modeller.refusal, None);
    let wall = app.modeller.model.get(WALL).unwrap().clone();
    let arc = wall.arc().expect("it runs along an arc");
    assert!(arc.at(arc.length() / 2.0).0.distance(glam::DVec2::new(3.0, -1.5)) < 1e-6);
    assert_eq!(app.element_field_text(&wall, ElementField::Bow), "1500");
    // the opening in the middle of it went along, and is still in it
    let after = point(&app, id);
    assert!((after.at - before.at).distance(DVec3::new(0.0, -1.5, 0.0)) < 0.2, "{after:?}");
    assert_eq!(app.modeller.model.standing_in(WALL), vec![id]);
    // more than half a circle it cannot be
    bow(&mut app, "4000");
    assert!(app.modeller.refusal.is_some() && app.modeller.model.get(WALL).unwrap().bow == wall.bow);
    // one step
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(WALL).unwrap().bow.is_none());
    assert!(point(&app, id).at.distance(before.at) < 1e-9);
    let _ = app.update(Message::Redo);
    // cut in two: two arcs of the same circle, each in the frame of its own tile
    let other = app.split_element(WALL, glam::DVec2::new(1.0, 0.0)).expect("a cut");
    let model = &app.modeller.model;
    let origin = |e: &bim_core::Element| model.grid.origin(e.tile).truncate();
    let arcs = [WALL, other].map(|id| model.get(id).unwrap().arc().unwrap());
    let centres = [WALL, other].map(|id| model.get(id).unwrap()).map(|e| e.arc().unwrap().centre + origin(e));
    assert!(centres.iter().all(|c| c.distance(arc.centre + origin(&wall)) < 1e-6), "{centres:?} {arc:?}");
    assert!((arcs[0].length() + arcs[1].length() - arc.length()).abs() < 1e-6);
}

#[test]
fn an_opening_goes_down_through_a_sloping_roof() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let outline = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)].map(|(x, y)| glam::DVec2::new(x, y)).to_vec();
    let form = bim_core::element::PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::SlabRole::Roof, slope: Some(bim_core::Slope { edge: 0, angle: 0.5 }) };
    let roof = app.add_element("Roof", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.show_modelled();
    app.keep_model_history();
    let solid = |app: &App| app.modeller.model.evaluate(roof).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let whole = solid(&app);
    app.select_modelled(roof);
    let _ = app.update(Message::Void(VoidMessage::In(false)));
    assert_eq!(app.modeller.refusal, None);
    let p = point(&app, app.selected_modelled()[0]);
    // as deep, upright, as the roof is thick along the plumb line
    let gone = whole - solid(&app);
    assert!((gone - p.size.x * p.size.y * 0.2 / 0.5f64.cos()).abs() < 1e-6, "{gone}");
    let _ = app.update(Message::Undo);
    assert!((solid(&app) - whole).abs() < 1e-9);
}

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
fn an_opening_is_put_at_a_typed_place_along_its_wall_or_in_its_floor() {
    let mut app = walled();
    app.select_modelled_all(&[WALL]);
    let _ = app.update(Message::Void(VoidMessage::In(false)));
    let [id] = voids(&app)[..] else { panic!() };
    let before = volume(&app);
    assert_eq!(app.void_field_text(app.modeller.model.get(id).unwrap(), ElementField::VoidAlong).as_deref(), Some("3.000"));
    typed(&mut app, ElementField::VoidAlong, "1.25");
    let p = point(&app, id);
    assert!((p.at.x - 1.25).abs() < 1e-9 && p.at.y.abs() < 1e-9);
    assert!((volume(&app) - before).abs() < 1e-9, "it still goes through its wall");
    let _ = app.update(Message::Undo);
    assert!((point(&app, id).at.x - 3.0).abs() < 1e-9, "one step");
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

/// The wall with a floor of 6 by 4 m under it.
fn with_floor() -> (App, ElementId) {
    let mut app = walled();
    let outline = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)].map(|(x, y)| glam::DVec2::new(x, y)).to_vec();
    let level = app.modeller.model.get(WALL).unwrap().level.clone();
    let slab = Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let grid = app.modeller.model.grid;
    let id = app.modeller.model.add(bim_core::Element::in_project(&grid, "Floor", level, slab)).unwrap();
    app.show_modelled();
    let _ = app.update(Message::Escape);
    (app, id)
}

#[test]
fn an_opening_is_chosen_for_the_wall_or_the_floor_selected_and_is_one_step() {
    let (mut app, floor) = with_floor();
    let solid = |app: &App, id: ElementId| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    for (host, round) in [(floor, false), (floor, true), (WALL, false), (WALL, true)] {
        let whole = solid(&app, host);
        let count = voids(&app).len();
        app.sel.clear();
        app.select_modelled_all(&[host]);
        assert!(app.element_properties(app.theme.palette(), openaec_ui::Language::English).is_some());
        let _ = app.update(Message::Void(VoidMessage::In(round)));
        assert_eq!(app.modeller.refusal, None);
        let [id] = app.selected_modelled()[..] else { panic!("the opening is selected") };
        let form = app.modeller.model.get(id).unwrap().void_form().unwrap();
        assert_eq!((form.lying, form.round), (host == floor, round));
        let p = point(&app, id);
        let area = if round { std::f64::consts::PI * p.size.x * p.size.x / 4.0 } else { p.size.x * if form.lying { p.size.y } else { p.size.z } };
        let gone = whole - solid(&app, host);
        assert!((gone - area * form.through(p.size)).abs() < 0.003 * gone, "{host:?} {round}: {gone}");
        // what is shown is what is modelled: the floor on screen has the hole too
        let _ = app.update(Message::Undo);
        assert_eq!(voids(&app).len(), count);
        assert!((solid(&app, host) - whole).abs() < 1e-9, "one step back");
        let _ = app.update(Message::Redo);
        assert_eq!(voids(&app).len(), count + 1);
    }
    // the second in a host stands beside the first
    let made = voids(&app);
    let (a, b) = (point(&app, made[0]), point(&app, made[1]));
    assert!(a.at.truncate().distance(b.at.truncate()) >= (a.size.x + b.size.x) / 2.0);
}

#[test]
fn an_opening_in_a_floor_is_changed_kept_in_the_file_and_an_opening_in_ifc() {
    let (mut app, floor) = with_floor();
    let told = crate::remote::openings::openings(&mut app, &json!({ "action": "place", "floor": floor.0, "x": 2.0, "y": 1.5, "width": 700, "height": 400, "draft": 10, "wide": "underside" })).unwrap();
    assert_eq!((told["openings"][0]["in"].as_str(), told["openings"][0]["wide"].as_str(), told["openings"][0]["walls"][0].as_u64(), told["openings"][0]["length"].as_f64()), (Some("floor"), Some("underside"), Some(floor.0), Some(200.0)), "{told}");
    let id = voids(&app)[0];
    app.sel.clear();
    app.select_modelled_all(&[id]);
    typed(&mut app, ElementField::Depth, "0.9");
    assert!((point(&app, id).size.y - 0.9).abs() < 1e-9);
    let _ = app.update(Message::Void(VoidMessage::Round(true)));
    typed(&mut app, ElementField::Width, "0.3");
    let p = point(&app, id);
    assert!((p.size - DVec3::new(0.3, 0.3, 0.2)).length() < 1e-9, "{:?}", p.size);
    let scene = app.model.clone().unwrap();
    let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document_now(), "floor.ifc").unwrap()).unwrap();
    assert_eq!((ifc.matches("IFCOPENINGELEMENT(").count(), ifc.matches("IFCRELVOIDSELEMENT(").count()), (1, 1));
    assert!(ifc.contains("'Diameter'") && ifc.contains("underside") && !ifc.contains("IFCBUILDINGELEMENTPROXY("));
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "floor.ifcx").unwrap();
    let source = crate::loaders::Source::Bytes { name: "floor.ifcx".into(), data: std::sync::Arc::new(bytes) };
    let mut back = App::default();
    back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap()));
    assert_eq!(back.modeller.model.get(id), app.modeller.model.get(id));
}

#[test]
fn an_opening_in_a_floor_becomes_a_shaft_through_all_floors() {
    let (mut app, floor) = with_floor();
    let grid = app.modeller.model.grid;
    // two more floors over it
    let floors = [3.0, 6.0].map(|top| {
        let mut e = app.modeller.model.get(floor).unwrap().clone();
        let Shape::Planar(mut p) = e.shape_in_project(&grid) else { panic!() };
        let bim_core::element::PlanarForm::Slab { top: t, .. } = &mut p.form else { panic!() };
        *t = top;
        e = e.reshaped(&grid, Shape::Planar(p));
        e.id = ElementId(0);
        app.modeller.model.add(e).unwrap()
    });
    app.show_modelled();
    app.keep_model_history();
    app.sel.clear();
    app.select_modelled_all(&[floor]);
    let _ = app.update(Message::Void(VoidMessage::In(false)));
    let id = voids(&app)[0];
    let through = |app: &App| app.modeller.model.iter().filter(|s| app.modeller.model.lies_in(s, app.modeller.model.get(id).unwrap())).map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(through(&app), [floor]);
    let _ = app.update(Message::Void(VoidMessage::Shaft(true)));
    assert_eq!(app.modeller.refusal, None);
    assert_eq!(through(&app), [floor, floors[0], floors[1]]);
    assert!((point(&app, id).size.z - 6.2).abs() < 1e-9);
    // an opening in each floor of the IFC, as thick as that floor
    let scene = app.model.clone().unwrap();
    let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document_now(), "shaft.ifc").unwrap()).unwrap();
    assert_eq!((ifc.matches("IFCOPENINGELEMENT(").count(), ifc.matches("IFCRELVOIDSELEMENT(").count()), (3, 3));
    // its foot up over the lowest floor, with its top where it was
    typed(&mut app, ElementField::VoidSill, "1.0");
    assert_eq!(through(&app), floors);
    assert!((point(&app, id).at.z + point(&app, id).size.z - 6.0).abs() < 1e-9);
    let _ = app.update(Message::Undo);
    assert_eq!(through(&app).len(), 3);
    app.select_modelled(id);
    let _ = app.update(Message::Void(VoidMessage::Shaft(false)));
    assert_eq!(through(&app), [floor]);
}

#[test]
fn the_opening_tool_clicks_through_a_floor() {
    let (mut app, floor) = with_floor();
    app.set_model_tool(Some((ModelTool::Void, "Opening")));
    let _ = app.update(Message::Place(PlaceMessage::Round(true)));
    click(&mut app, 3.0, 2.0);
    assert_eq!(app.modeller.refusal, None);
    let [id] = voids(&app)[..] else { panic!("{:?}", voids(&app)) };
    let form = app.modeller.model.get(id).unwrap().void_form().unwrap();
    assert!(form.lying && form.round);
    assert!((point(&app, id).at.truncate() - glam::DVec2::new(3.0, 2.0)).length() < 0.06);
    assert_eq!(app.modeller.model.standing_in(floor), [id]);
}

#[test]
fn a_framed_wall_in_front_of_a_floor_takes_the_opening_clicked_on_it() {
    let (mut app, floor) = with_floor();
    let s = bim_core::SystemDef { start: glam::DVec2::new(0.0, 2.0), end: glam::DVec2::new(6.0, 2.0), base: 0.0, height: 2.7, pitch: 0.0, spacing: glam::DVec2::splat(1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None };
    let frame = app.add_element("Frame", None, Shape::System(s)).unwrap();
    app.select_modelled(frame);
    assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
    app.set_model_tool(Some((ModelTool::Void, "Opening")));
    click(&mut app, 3.0, 2.0);
    assert!(app.modeller.model.floor_voids(app.modeller.model.get(floor).unwrap()).is_empty(), "the floor stays whole");
    click(&mut app, 3.0, 3.0);
    assert_eq!(app.modeller.model.floor_voids(app.modeller.model.get(floor).unwrap()).len(), 1);
}

#[test]
fn an_opening_typed_to_the_end_of_its_wall_stays_in_it_as_a_recess() {
    let mut app = walled();
    app.select_modelled_all(&[WALL]);
    let whole = volume(&app);
    let _ = app.update(Message::Void(VoidMessage::In(false)));
    let [id] = voids(&app)[..] else { panic!() };
    let cut = whole - volume(&app);
    // each key typed moves it: a "0" typed first puts its middle at the very end
    typed(&mut app, ElementField::VoidAlong, "0");
    assert!((whole - volume(&app) - cut / 2.0).abs() < 1e-9, "the half of it that lies in the wall");
    typed(&mut app, ElementField::VoidAlong, "0.4");
    assert!((point(&app, id).at.x - 0.4).abs() < 1e-9 && point(&app, id).at.y.abs() < 1e-9);
}

#[test]
fn a_copy_takes_a_name_no_other_opening_has_and_free_snaps_last_one_click() {
    let mut app = walled();
    for _ in 0..3 {
        app.sel.clear();
        app.select_modelled_all(&[WALL]);
        let _ = app.update(Message::Void(VoidMessage::In(true)));
    }
    let made = voids(&app);
    // the first goes: counting the others would give the last one's name again
    app.sel.clear();
    app.select_modelled_all(&made[..1]);
    let _ = app.update(Message::DeletePicked);
    app.transform_elements(&made[1..2], &Map::Shift(DVec3::new(0.0, 0.0, 0.5)), true);
    let mut names: Vec<String> = voids(&app).iter().map(|id| app.modeller.model.get(*id).unwrap().name.clone()).collect();
    assert_eq!(names.len(), 3);
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 3, "{names:?}");
    app.sel.clear();
    app.select_modelled_all(&made[1..2]);
    let _ = app.update(Message::Transform(suite_modeller::transform::TransformKind::Move));
    let _ = app.update(Message::SnapsOffOnce);
    click(&mut app, 1.0, 0.0);
    assert!(!app.modeller.snaps_off_once, "one click only");
}
