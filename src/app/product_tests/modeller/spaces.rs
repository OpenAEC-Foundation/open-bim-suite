#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::spaces::*;
use crate::app::App;
use glam::{DVec2};
use iced::{Color};

use super::modeller_lib::{click, modelling};

use suite_modeller::ModelTool;


pub fn wall(a: (f64, f64), b: (f64, f64)) -> Bound {
    Bound { a: DVec2::new(a.0, a.1), b: DVec2::new(b.0, b.1), half: 0.1, reach: 0.1 }
}

pub fn areas(bounds: &[Bound]) -> Vec<f64> {
    let mut areas: Vec<f64> = regions(bounds).iter().map(|r| (signed_area(r) * 1e6).round() / 1e6).collect();
    areas.sort_by(f64::total_cmp);
    areas
}

#[test]
fn a_ceiling_is_sketched_from_its_button_or_made_by_a_click_in_a_room() {
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape, SlabRole};
    use crate::app::Message;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    let walls = app.modeller.model.len();
    // Automatic ceiling: a click outside every room makes nothing, one in the room its ceiling
    let _ = app.update(Message::CeilingRoomTool);
    assert!(app.modeller.ceiling_room && app.ceiling_room_hint(openaec_ui::Language::English).is_some());
    click(&mut app, 9.0, 2.0);
    assert_eq!(app.modeller.model.len(), walls);
    click(&mut app, 3.0, 2.0);
    assert_eq!(app.modeller.model.len(), walls + 1);
    assert!(app.modeller.ceiling_room, "on for the next room");
    let grid = app.modeller.model.grid;
    let ceiling = app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, role: SlabRole::Ceiling, .. }, .. }) => Some((outline, top)),
        _ => None,
    }).expect("a ceiling");
    // along the faces of the walls, at the ceiling height above the level
    let (lo, hi) = ceiling.0.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
    assert!(((hi.x - lo.x) - 5.8).abs() < 1e-6 && ((hi.y - lo.y) - 3.8).abs() < 1e-6, "{lo} {hi}");
    assert!((ceiling.1 - suite_modeller::sketch::CEILING_HEIGHT).abs() < 1e-9, "{}", ceiling.1);
    // Esc ends it; one step takes the ceiling back
    let _ = app.update(Message::Escape);
    assert!(!app.modeller.ceiling_room);
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), walls);
    // the Ceiling button: the sketch of a new slab that is a ceiling
    let _ = app.update(Message::CeilingTool("Ceiling"));
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some()));
    assert_eq!(app.modeller.placement.of(ModelTool::Slab).role, SlabRole::Ceiling);
}

#[test]
fn the_walls_drawn_give_spaces_that_follow_them() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    let spaces = app.spaces();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].name, "Space 1");
    assert!((spaces[0].area - 5.8 * 3.8).abs() < 1e-9, "{}", spaces[0].area);
    let labels = app.space_labels(Color::BLACK).expect("a label");
    assert_eq!(labels.labels[0].1, "Space 1\n22.04 m²");
    // a wall moved, the space is what the walls close in now: the east wall a metre out
    app.select_modelled(bim_core::ElementId(2));
    assert!(app.set_temp_dim(0, 7.0), "the east wall 7 m from the west wall");
    assert!((app.spaces()[0].area - 6.8 * 3.8).abs() < 1e-9, "{}", app.spaces()[0].area);
    // the model shown holds the space as an element of its own, on a layer switched off
    let scene = app.model.clone().unwrap();
    let k = scene.layers.iter().position(|l| l.name == SPACE_LAYER).expect("a layer of spaces");
    assert!(scene.layers[k].hidden && !app.visible[k]);
    assert_eq!(scene.layers[k].elements.len(), 1);
    let props = scene.element_props(scene.layers[k].elements[0].0);
    let prop = |key: &str| props.iter().find(|(p, _)| p == key).map(|(_, v)| v.as_str());
    assert_eq!((prop("Name"), prop("class"), prop("Area"), prop("Volume")), (Some("Space 1"), Some("IfcSpace"), Some("25.84 m²"), Some("67.18 m³")));
    // the Project tab lists it with its area; its row selects it
    let _ = app.update(crate::app::Message::Browser(suite_modeller::browser::BrowserMessage::Space(0)));
    let picked = app.sel.primary();
    assert!(matches!(picked, Some(crate::selection::Pickable::Element(e)) if scene.element_props(e).iter().any(|(k, v)| k == "Name" && v == "Space 1")), "{picked:?}");
    app.sel.set(None);
    // a name typed for it is its own: the plan, the list and the files say it
    let _ = app.update(crate::app::Message::Browser(suite_modeller::browser::BrowserMessage::Space(0)));
    assert_eq!(app.selected_space(), Some(0));
    assert!(app.selected_modelled().is_empty() && app.space_properties(crate::theme::ThemeKind::Light.palette(), openaec_ui::Language::English).is_some());
    let _ = app.update(crate::app::Message::SpaceName("Living room".into()));
    let _ = app.update(crate::app::Message::SpaceNameDone);
    assert_eq!(app.spaces()[0].name, "Living room");
    assert_eq!(app.selected_space(), Some(0), "it stays selected while its name is typed");
    let scene = app.model.clone().unwrap();
    // an IFC file says it as a space, an IFCX file too; read again, the project makes it anew
    let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document, "house.ifc").unwrap()).unwrap();
    assert!(ifc.contains("IFCSPACE("), "the space is in the IFC file");
    let ifcx = crate::export::to_bytes(&scene, &app.document, "house.ifcx").unwrap();
    assert!(String::from_utf8_lossy(&ifcx).contains("IfcSpace"));
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: std::sync::Arc::new(ifcx) };
    let read = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap();
    assert!(read.layers.iter().all(|l| l.indices.is_empty()), "a space is no mesh of the file's own");
    assert!(ifc.contains("Living room"));
    let mut back = App::default();
    back.set_model(std::sync::Arc::new(read));
    assert_eq!(back.spaces().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Living room"], "the file keeps the name");
    // without a name it has its number again
    app.name_space(0, "");
    assert_eq!(app.spaces()[0].name, "Space 1");
    app.sel.set(None);
    // a floor plan says its spaces itself, and draws the swing of a door standing on it
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    click(&mut app, 3.0, 0.0);
    app.set_model_tool(None);
    let tags: Vec<String> = app.document.view_tags(&plan).iter().map(|n| n.text.clone()).collect();
    assert_eq!(tags, ["Space 1", "25.84 m²"]);
    // a tag dragged on the plan stays where it was put, name and area together, as one step
    let ats = |app: &App| app.document.view_tags(&plan).iter().map(|n| n.at).collect::<Vec<_>>();
    let made = ats(&app);
    let to = [made[0][0] + 1.0, made[0][1] + 0.5];
    let _ = app.update(crate::app::Message::MoveNote(plan.as_str().into(), 0, to));
    let near = |a: [f64; 2], b: [f64; 2]| DVec2::from(a).distance(b.into()) < 1e-9;
    assert!(near(ats(&app)[0], to) && near(ats(&app)[1], [made[1][0] + 1.0, made[1][1] + 0.5]), "{:?}", ats(&app));
    app.undo_step();
    assert!(near(ats(&app)[0], made[0]) && near(ats(&app)[1], made[1]), "{:?}", ats(&app));
    app.redo_step();
    assert!(near(ats(&app)[0], to));
    app.undo_step();
    let swing = app.document.view_symbols(&plan);
    assert_eq!(swing.len(), 15, "the leaf open (three sides of it) and the quarter circle in twelve chords");
    // the leaf stands square to the wall at the hinge on its jamb, as long as the door is
    // wide between its jambs
    let (a, b) = (DVec2::from_array(swing[0][0]), DVec2::from_array(swing[0][1]));
    assert!((a - DVec2::new(2.61, 0.0)).length() < 1e-9 && (b - DVec2::new(2.61, 0.78)).length() < 1e-9, "{a} {b}");
    // a door hung the other way is hinged on its other jamb, and opens to the same side
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    app.place_opening_at(ModelTool::Door, 7.0, 4.0, 0.0, Some(true));
    app.set_model_tool(None);
    let other = app.document.view_symbols(&plan)[15..].to_vec();
    let (a, b) = (DVec2::from_array(other[0][0]), DVec2::from_array(other[0][1]));
    assert!((a - DVec2::new(7.39, 4.0)).length() < 1e-9 && (b - DVec2::new(7.39, 4.78)).length() < 1e-9, "{a} {b}");
    app.select_modelled(bim_core::ElementId(app.modeller.model.iter().map(|e| e.id.0).max().unwrap()));
    let _ = app.update(crate::app::Message::DeletePicked);
    app.sel.set(None);
    // and the plan does not cut the leaf where it stands closed
    let scene = app.model.clone().unwrap();
    assert_eq!(scene.project.symbolised.len(), 1, "the door's leaf");
    // drawn as on a sheet, the plan's drawing holds both
    let drawing = crate::drawing2d::view_drawing(&app.document, &plan, &crate::drawing::Cut::default(), &crate::drawing2d::Rules::default()).unwrap();
    assert!(drawing.texts.iter().any(|t| t.text == "Space 1") && drawing.lines.len() >= 15);
    // a wall gone, no space, and the plan says none
    app.select_modelled(bim_core::ElementId(2));
    let _ = app.update(crate::app::Message::DeletePicked);
    assert!(app.spaces().is_empty() && app.space_labels(Color::BLACK).is_none());
    assert!(app.document.view_tags(&plan).is_empty());
}

#[test]
fn skirting_boards_go_round_a_room_and_stop_at_its_door() {
    use crate::app::Message;
    use bim_core::{ConnectionKind, LinearKind, OpeningKind, PointDef, Shape};
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0), (0.0, 0.0)] {
        click(&mut app, x, y);
    }
    app.set_model_tool(None);
    let door = Shape::Point(PointDef { at: glam::DVec3::new(2.0, 0.0, 0.0), rotation: 0.0, size: glam::DVec3::new(0.9, 0.04, 2.1), opening: Some(OpeningKind::Door), mirrored: false, role: Default::default() });
    app.add_element("Door", None, door).unwrap();
    let window = Shape::Point(PointDef { at: glam::DVec3::new(3.0, 4.0, 0.9), rotation: 0.0, size: glam::DVec3::new(1.2, 0.04, 1.2), opening: Some(OpeningKind::Window), mirrored: false, role: Default::default() });
    app.add_element("Window", None, window).unwrap();
    app.keep_model_history();
    let before = app.modeller.model.len();
    assert!(!app.takes_skirting(), "nothing is selected that has a foot to lay it along");
    app.select_space(0);
    let _ = app.update(Message::Skirting);
    let boards = |app: &App| app.modeller.model.iter().filter(|e| e.linear_kind() == Some(LinearKind::Skirting)).cloned().collect::<Vec<_>>();
    // four sides, the one with the door in two; the window stands above it
    let laid = boards(&app);
    assert_eq!(laid.len(), 5);
    assert!(laid.iter().all(|e| e.class() == "IfcCovering"));
    let long: f64 = laid.iter().map(|e| match &e.shape { Shape::Linear(l) => l.start.distance(l.end), _ => 0.0 }).sum();
    // (12 mm thick: its middle goes round 6 mm inside the faces of the walls)
    assert!((long - (2.0 * (5.788 + 3.788) - 0.9)).abs() < 1e-6, "{long}");
    // mitred in the four corners
    let mitres = app.modeller.model.iter().filter(|e| matches!(&e.shape, Shape::Connection(c) if c.kind == ConnectionKind::Mitre)).filter(|e| matches!(&e.shape, Shape::Connection(c) if laid.iter().any(|b| b.id == c.primary))).count();
    assert_eq!(mitres, 4);
    // in the file it says what it is
    let shown = app.shown_modelled(laid[0].id).expect("shown");
    let said = app.model.as_ref().unwrap().element_props(shown);
    assert!(said.iter().any(|(k, v)| k == "PredefinedType" && v == "SKIRTINGBOARD"), "{said:?}");
    // once more lays none beside them; one step takes them all back
    app.select_space(0);
    let _ = app.update(Message::Skirting);
    assert_eq!(boards(&app).len(), 5);
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), before);
    // along one wall alone: that side only
    let wall = app.modeller.model.iter().find(|e| e.class() == "IfcWall").unwrap().id;
    app.select_modelled(wall);
    let _ = app.update(Message::Skirting);
    assert_eq!(boards(&app).len(), 2, "the wall with the door");
}
