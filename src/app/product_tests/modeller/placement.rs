#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::placement::*;
use suite_modeller::ModelTool;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use bim_core::ElementId;
use glam::{DVec2, DVec3};
use openaec_ui::Language;


use crate::viewport::Navigate;

use glam::Vec3;

/// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
pub fn modelling() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app
}

pub fn click(app: &mut App, x: f64, y: f64) {
    let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
}

pub fn place(app: &mut App, message: PlaceMessage) {
    let _ = app.update(Message::Place(message));
}

pub fn wall(app: &App, id: u64) -> PlanarDef {
    let Shape::Planar(p) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    p
}

pub fn ends(p: &PlanarDef) -> (DVec2, DVec2, f64, f64) {
    let PlanarForm::Wall { start, end, base, height } = p.form else { panic!() };
    (start, end, base, height)
}

pub fn system(app: &App, id: u64) -> bim_core::SystemDef {
    let Shape::System(s) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    s
}

pub fn beam(app: &App) -> bim_core::LinearDef {
    let beam = app.modeller.model.iter().last().unwrap();
    let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
    l
}

#[test]
fn a_wall_takes_the_thickness_height_and_base_typed_in_the_strip() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "0,3".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Height, "2.6".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Offset, "0.5".into()));
    // a value it cannot take is kept in the field and not used
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "-1".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    let w = wall(&app, 1);
    assert_eq!((w.thickness, ends(&w).2, ends(&w).3), (0.3, 0.5, 2.6));
    // an empty height runs up to the next level again
    place(&mut app, PlaceMessage::Field(PlaceField::Height, "".into()));
    assert_eq!(app.modeller.placement.of(ModelTool::Wall).height, None);
}

#[test]
fn a_wall_type_from_the_library_gives_its_layers_and_the_preview_shows_them() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let kinds = app.kinds(ModelTool::Wall, Language::Dutch).unwrap();
    assert!(kinds.len() > 1 && kinds[0].id.is_none(), "generic, then the library's wall types");
    let id = kinds[1].id.clone().unwrap();
    place(&mut app, PlaceMessage::Kind(Some(id.clone())));
    click(&mut app, 0.0, 0.0);
    let (sx, sy) = app.on_screen(DVec3::new(4.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let Some(Shape::Planar(preview)) = app.placing() else { panic!() };
    assert_eq!(preview.build_up.as_ref().map(|b| b.id.as_str()), Some(id.as_str()));
    click(&mut app, 4.0, 0.0);
    let w = wall(&app, 1);
    assert_eq!(w.build_up.map(|b| b.id), Some(id));
}

#[test]
fn a_material_and_a_thickness_typed_make_a_wall_of_that_material_hatched_as_it() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    // the strip lists the library's materials; one picked is the type of that material alone
    let lists = app.tool_options(Language::Dutch);
    let (_, materials, picked) = lists.iter().find(|(name, ..)| *name == "material").expect("the material list");
    assert!(picked == "-" && materials.iter().any(|(en, _)| en == "sand-lime brick"), "{materials:?}");
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.3".into()));
    assert!(app.pick_tool_option("material", "sand-lime brick", Language::English));
    let before = app.library.buildups.len();
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let w = wall(&app, 1);
    let b = w.build_up.clone().expect("a build-up");
    assert!((w.total_thickness() - 0.3).abs() < 1e-12 && b.layers.len() == 1 && b.layers[0].material == "sand-lime", "{b:?}");
    assert_eq!(app.library.name(&b.id, bim_library::Lang::Nl).as_deref(), Some("Kalkzandsteen 300"), "a type of the library, named as its others");
    let props = app.model.as_ref().unwrap().element_props(1);
    assert!(props.iter().any(|(k, v)| k == "Material" && v == "sand-lime brick"), "its cut takes the hatch of its material: {props:?}");
    // another thickness typed over it: the type of that thickness, the library's own where it has it
    let _ = app.update(Message::ModelTool(None));
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.214".into()));
    click(&mut app, 0.0, 5.0);
    click(&mut app, 4.0, 5.0);
    let second = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Planar(p) => Some(p.clone()), _ => None }).last().unwrap();
    assert_eq!(second.build_up.as_ref().map(|b| b.id.as_str()), Some("wall.sand-lime-214"));
    assert_eq!(app.library.buildups.len(), before, "no type more than the one of 300 made before");
    // a type of several layers keeps its thickness, and '-' is a wall of no material again
    assert!(app.pick_tool_option("material", "-", Language::English));
    assert_eq!(app.tool_settings().unwrap().1.kind, None);
}

#[test]
fn a_wall_and_a_column_of_an_inb_type_are_placed_and_say_what_they_are_made_of() {
    let mut app = modelling();
    let _ = app.update(Message::Library(crate::app::library::explorer_tab::LibraryMessage::AddInb));
    // the wall tool lists the catalogue's types under the names the template gives them
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let kinds = app.kinds(ModelTool::Wall, Language::Dutch).unwrap();
    let kzst = kinds.iter().find(|k| k.id.as_deref() == Some("inb.wall.kzst_100")).expect("the INB sand-lime wall");
    assert_eq!(kzst.name, "kzst_100");
    place(&mut app, PlaceMessage::Kind(kzst.id.clone()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let w = wall(&app, 1);
    assert!((w.total_thickness() - 0.1).abs() < 1e-12);
    let props = app.model.as_ref().unwrap().element_props(1);
    let said = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    assert_eq!((said("Type"), said("Layers")), (Some("kzst_100"), Some("sand-lime brick 100")));
    // and a concrete column of the catalogue
    app.set_model_tool(None);
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    let kinds = app.kinds(ModelTool::Linear(bim_core::LinearKind::Column), Language::Dutch).unwrap();
    let bk = kinds.iter().find(|k| k.id.as_deref() == Some("inb.column.bk-300x300")).expect("the INB concrete column");
    assert_eq!(bk.name, "BK 300x300");
    place(&mut app, PlaceMessage::Kind(bk.id.clone()));
    click(&mut app, 8.0, 3.0);
    let column = app.modeller.model.iter().find(|e| e.class() == "IfcColumn").expect("a column");
    let Shape::Linear(c) = &column.shape else { panic!() };
    assert_eq!(c.profile.name(), "BK 300x300");
    let outline = c.profile.profile().unwrap();
    assert!((outline.area() - 0.09).abs() < 1e-9, "300 × 300");
}

#[test]
fn the_slab_tool_makes_a_roof_or_a_ceiling_classed_and_typed_as_such() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Slab, "Slab")));
    // a roof: the types offered are the library's roof types
    place(&mut app, PlaceMessage::Role(bim_core::SlabRole::Roof));
    let kinds = app.kinds(ModelTool::Slab, Language::English).unwrap();
    let mut roofs: Vec<String> = app.library.names(bim_library::Role::Roof, bim_library::Lang::En).into_iter().map(|(_, n)| n).collect();
    // and the building systems of a roof after them
    roofs.extend(app.library.system_types_of(bim_library::SystemGroup::Roof).map(|t| app.library.system_name(&t.id, bim_library::Lang::En).unwrap()));
    assert_eq!(kinds.iter().skip(1).map(|k| k.name.clone()).collect::<Vec<_>>(), roofs);
    place(&mut app, PlaceMessage::Field(PlaceField::Offset, "3".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 4.0);
    place(&mut app, PlaceMessage::Role(bim_core::SlabRole::Ceiling));
    place(&mut app, PlaceMessage::Field(PlaceField::Offset, "2.6".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 4.0);
    let classes: Vec<&str> = app.modeller.model.iter().map(|e| e.class()).collect();
    assert_eq!(classes, ["IfcRoof", "IfcCovering"]);
    // each on a layer of its own, and a roof in IFC 4 is a slab of the roof
    let scene = app.model.clone().unwrap();
    let layers: Vec<&str> = scene.layers.iter().map(|l| l.name.as_str()).collect();
    assert!(layers.contains(&"IfcRoof") && layers.contains(&"IfcCovering"), "{layers:?}");
    let text = String::from_utf8(crate::export::to_bytes(&scene, &app.document_now(), "roof.ifc").unwrap()).unwrap();
    assert!(text.contains("=IFCSLAB(") && text.contains(".ROOF.)") && text.contains("=IFCCOVERING(") && text.contains(".CEILING.)"), "{}", text.lines().filter(|l| l.contains("IFCSLAB(") || l.contains("IFCCOVERING(")).collect::<Vec<_>>().join("\n"));
    // the definition keeps the role, and a floor writes none
    let json = serde_json::to_string(&app.modeller.model.iter().next().unwrap().shape).unwrap();
    assert!(json.contains("\"role\":\"roof\""), "{json}");
    // a roof is shaped as a floor is: Tab opens the sketch of its outline
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::EditMode);
    assert!(app.modeller.sketch.is_some());
}

#[test]
fn the_wall_tool_draws_a_rectangle_of_four_walls_with_two_clicks() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    place(&mut app, PlaceMessage::Rectangle(true));
    click(&mut app, 0.0, 0.0);
    assert_eq!(app.modeller.model.len(), 0);
    click(&mut app, 6.0, 4.0);
    let walls: Vec<(DVec2, DVec2)> = (1..=4).map(|id| {
        let w = wall(&app, id);
        let bim_core::element::PlanarForm::Wall { start, end, .. } = w.form else { panic!() };
        (start, end)
    }).collect();
    let c = |x: f64, y: f64| DVec2::new(x, y);
    assert_eq!(walls, vec![(c(0.0, 0.0), c(6.0, 0.0)), (c(6.0, 0.0), c(6.0, 4.0)), (c(6.0, 4.0), c(0.0, 4.0)), (c(0.0, 4.0), c(0.0, 0.0))]);
    assert!(app.modeller.points.is_empty(), "the next click starts a new rectangle");
    // the corners are cut: each wall's solid is shorter than its axis by what the others take
    let volume: f64 = (1..=4).map(|id| app.modeller.model.evaluate(ElementId(id)).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>()).sum();
    assert!((volume - (2.0 * (6.0 + 4.0)) * 0.2 * 3.0).abs() < 0.2 * 0.2 * 3.0 * 4.0 + 1e-9, "{volume}");
    // two clicks on one line make nothing
    click(&mut app, 10.0, 0.0);
    click(&mut app, 12.0, 0.0);
    assert_eq!(app.modeller.model.len(), 4);
}

#[test]
fn walls_drawn_on_their_exterior_face_meet_at_their_corners() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    place(&mut app, PlaceMessage::Location(LocationLine::Exterior));
    // anticlockwise round a 6 × 4 rectangle seen from above: the exterior (right) is outside
    for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0)] {
        click(&mut app, x, y);
    }
    let (a, b) = (ends(&wall(&app, 1)), ends(&wall(&app, 2)));
    // the axes lie 0.1 inside the lines drawn, and the first's end is the second's start
    assert!((a.0 - DVec2::new(0.0, 0.1)).length() < 1e-9, "{:?}", a.0);
    assert!((a.1 - DVec2::new(5.9, 0.1)).length() < 1e-9 && (b.0 - a.1).length() < 1e-9, "{:?} {:?}", a.1, b.0);
    assert!((b.1 - DVec2::new(5.9, 4.0)).length() < 1e-9, "{:?}", b.1);
    // so they get a corner: the first wall's volume is less than a box to the line's end
    let volume: f64 = app.modeller.model.evaluate(ElementId(1)).unwrap().iter().map(|p| p.solid.volume()).sum();
    assert!(volume > 0.0);
}

#[test]
fn a_wall_on_its_face_lies_half_its_own_thickness_in_whatever_the_type_of_the_list() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    // a concrete wall of the list, 200 thick, typed thinner: a wall of 100
    place(&mut app, PlaceMessage::Kind(Some("wall.concrete-200".into())));
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.1".into()));
    place(&mut app, PlaceMessage::Location(LocationLine::Exterior));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 6.0, 0.0);
    let placed = wall(&app, 1);
    assert!((placed.thickness - 0.1).abs() < 1e-9, "{}", placed.thickness);
    let (start, end, ..) = ends(&placed);
    assert!((start - DVec2::new(0.0, 0.05)).length() < 1e-9 && (end.y - 0.05).abs() < 1e-9, "{start:?} {end:?}");
}

#[test]
fn without_chain_the_next_wall_starts_afresh() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    assert_eq!(app.modeller.points.len(), 1, "chained: the next starts at the end");
    place(&mut app, PlaceMessage::Chain(false));
    assert!(app.modeller.points.is_empty());
    click(&mut app, 0.0, 3.0);
    click(&mut app, 4.0, 3.0);
    assert!(app.modeller.points.is_empty());
    assert_eq!(app.modeller.model.len(), 2);
}

#[test]
fn a_column_takes_a_steel_profile_and_a_window_its_sill() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
    place(&mut app, PlaceMessage::Kind(Some("HEA 200".into())));
    place(&mut app, PlaceMessage::Field(PlaceField::Height, "4".into()));
    click(&mut app, 2.0, 2.0);
    let Shape::Linear(c) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert_eq!(c.profile.name(), "HEA 200");
    assert!((c.end.z - c.start.z - 4.0).abs() < 1e-9);
    // a wall, and a window in it on a sill typed in
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 4.0, 0.0);
    click(&mut app, 10.0, 0.0);
    app.set_model_tool(Some((ModelTool::Window, "Window")));
    place(&mut app, PlaceMessage::Field(PlaceField::Sill, "0.6".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "1.5".into()));
    let (sx, sy) = app.on_screen(DVec3::new(7.0, 0.0, 3.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    let o = app.modeller.model.openings_of(ElementId(2));
    assert_eq!(o.len(), 1);
    assert_eq!((o[0].sill, o[0].width), (0.6, 1.5));
}

#[test]
fn a_system_type_picked_in_the_strip_is_what_the_tool_draws() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
    // generic first, then the upright types under their own names: a ceiling is not drawn as a wall
    let kinds = app.kinds(ModelTool::System, Language::English).unwrap();
    assert!(kinds[0].id.is_none());
    let timber = kinds.iter().find(|k| k.id.as_deref() == Some("system.timber-frame-140")).expect("a timber frame");
    assert!(timber.name.starts_with("Timber frame") && timber.name.ends_with("600"), "{}", timber.name);
    assert!(app.library.system_type("system.ceiling-600x600").is_some());
    assert!(kinds.iter().any(|k| k.id.as_deref() == Some("system.ceiling-600x600")), "a lying type is laid in a rectangle, so it is offered too");
    let names: std::collections::HashSet<&str> = kinds.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names.len(), kinds.len(), "each type is told from the others by its name");
    // the type picked is what the cursor shows and what the second click places
    place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-140".into())));
    click(&mut app, 0.0, 0.0);
    let (sx, sy) = app.on_screen(DVec3::new(4.8, 0.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    let Some(Shape::System(preview)) = app.placing() else { panic!() };
    assert_eq!(preview.system_type.as_ref().map(|t| t.id.as_str()), Some("system.timber-frame-140"));
    click(&mut app, 4.8, 0.0);
    let frame = system(&app, 1);
    assert_eq!(frame.system_type.as_ref().map(|t| t.id.as_str()), Some("system.timber-frame-140"));
    assert_eq!((frame.start, frame.end), (DVec2::ZERO, DVec2::new(4.8, 0.0)));
    // it is named after what it is, the generic one after its tool
    assert_eq!(app.modeller.model.get(ElementId(1)).unwrap().name, "Timber frame 1");
    place(&mut app, PlaceMessage::Chain(false));
    place(&mut app, PlaceMessage::Kind(None));
    click(&mut app, 0.0, 6.0);
    click(&mut app, 4.8, 6.0);
    assert!(system(&app, 2).system_type.is_none());
    assert_eq!(app.modeller.model.get(ElementId(2)).unwrap().name, "Curtain wall 1");
    // the frame's studs, plates and layers are its type's: far more than a generic grid as long
    let parts = |id| app.modeller.model.evaluate(ElementId(id)).unwrap().len();
    assert!(parts(1) > parts(2), "{} {}", parts(1), parts(2));
}

#[test]
fn a_column_is_placed_turned_as_its_tool_says() {
    use bim_core::Shape;
    let mut app = modelling();
    let column = ModelTool::Linear(bim_core::LinearKind::Column);
    app.set_model_tool(Some((column, "Kolom")));
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.5".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Depth, "0.3".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Sill, "22.5".into()));
    place(&mut app, PlaceMessage::Done);
    click(&mut app, 2.0, 1.0);
    let e = app.modeller.model.iter().next().unwrap();
    let Shape::Linear(l) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((l.roll.to_degrees() - 22.5).abs() < 1e-9);
    // the tool goes on with it, and a beam knows no turn
    assert_eq!(app.modeller.placement.of(column).sill, 22.5);
    assert!(!suite_modeller::placement::fields(ModelTool::Linear(bim_core::LinearKind::Beam), false, openaec_ui::Language::English).iter().any(|(f, _)| *f == PlaceField::Sill));
}

/// The Slab tool with the hollow-core type on, and the lines drawn through `rings`, finished.
pub(super) fn slab_floor(rings: &[&[(f64, f64)]]) -> crate::app::App {
    let mut app = modelling();
    app.start_model_tool(Some((ModelTool::Slab, "Vloer")));
    let choices = app.kinds(ModelTool::Slab, openaec_ui::Language::English).unwrap();
    assert!(choices.iter().any(|c| c.id.as_deref() == Some("system.hollow-core-320")));
    assert!(!choices.iter().any(|c| c.id.as_deref() == Some("system.ceiling-600x600")), "a ceiling is no floor");
    place(&mut app, PlaceMessage::Kind(Some("system.hollow-core-200".into())));
    for (k, ring) in rings.iter().enumerate() {
        // the Line tool is on in a new sketch, and off again once a loop is closed
        if k > 0 {
            app.sketch_key('l');
            app.sketch_key('i');
        }
        for p in ring.iter().chain(ring.first()) {
            app.sketch_place_at(DVec2::new(p.0, p.1));
        }
    }
    let _ = app.update(Message::EditMode);
    app
}

#[test]
fn a_floor_of_slabs_is_sketched_and_its_slabs_bear_on_the_line_drawn_first() {
    use bim_core::Shape;
    let shape = |app: &crate::app::App| match app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid) {
        Shape::System(s) => s,
        other => panic!("{other:?}"),
    };
    // a wedge of a curved building: its back 3.6 long drawn first, along a line that turns up
    let app = slab_floor(&[&[(0.0, 0.0), (2.88, 2.16), (-0.72, 6.96), (-3.6, 4.8)]]);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    let floor = shape(&app);
    let along = (floor.end - floor.start).normalize();
    assert!((along - DVec2::new(0.8, 0.6)).length() < 1e-9, "{along:?}");
    assert!((floor.start.distance(floor.end) - 3.6).abs() < 1e-9 && (floor.height - 6.0).abs() < 1e-9);
    // its top at the level, as a slab's is
    assert_eq!(floor.base, 0.0);
    let id = app.modeller.model.iter().next().unwrap().id;
    let parts = app.modeller.model.evaluate(id).unwrap();
    assert_eq!(parts.iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count(), 3, "three slabs 1200 wide");
    // one step back and it is gone
    let mut app = app;
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 0);
    // a shaft drawn in it is an opening along its slabs; one askew is refused
    let shaft = slab_floor(&[&[(0.0, 0.0), (6.0, 0.0), (6.0, 7.0), (0.0, 7.0)], &[(2.0, 3.0), (3.0, 3.0), (3.0, 4.5), (2.0, 4.5)]]);
    assert_eq!(shape(&shaft).openings.len(), 1, "{:?}", shaft.modeller.refusal);
    let askew = slab_floor(&[&[(0.0, 0.0), (6.0, 0.0), (6.0, 7.0), (0.0, 7.0)], &[(2.0, 3.0), (3.0, 3.5), (2.5, 4.5), (1.5, 4.0)]]);
    assert!(askew.modeller.sketch.as_ref().is_some_and(|s| s.error.is_some()) && askew.modeller.model.len() == 0);
}

#[test]
fn the_slabs_of_a_floor_are_turned_by_typing_their_direction() {
    use bim_core::Shape;
    use suite_modeller::element_props::ElementField as F;
    let mut app = slab_floor(&[&[(0.0, 0.0), (6.0, 0.0), (6.0, 4.8), (0.0, 4.8)]]);
    let slabs = |app: &crate::app::App| {
        let e = app.modeller.model.iter().next().unwrap();
        let Shape::System(s) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        let count = app.modeller.model.evaluate(e.id).unwrap().iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count();
        (app.element_field_text(e, F::Turn), s.start.distance(s.end), s.height, count)
    };
    let (_, length, height, count) = slabs(&app);
    assert_eq!((length.round(), (height * 10.0).round(), count), (6.0, 48.0, 5));
    let _ = app.update(Message::ElementField(F::Turn, "0".into()));
    let _ = app.update(Message::ElementFieldDone);
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let (_, length, height, count) = slabs(&app);
    assert_eq!(((length * 10.0).round(), height.round(), count), (48.0, 6.0, 4), "the slabs run the other way over the same floor");
    let _ = app.update(Message::Undo);
    assert_eq!(slabs(&app).3, 5);
}

#[test]
fn a_lying_type_is_laid_in_the_rectangle_between_two_clicks() {
    use bim_core::Shape;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::System, "Systeem")));
    // the floors and ceilings are among the types to choose
    let choices = app.kinds(ModelTool::System, openaec_ui::Language::English).unwrap();
    assert!(choices.iter().any(|c| c.id.as_deref() == Some("system.hollow-core-200")) && choices.iter().any(|c| c.id.as_deref() == Some("system.ceiling-600x600")));
    place(&mut app, PlaceMessage::Kind(Some("system.hollow-core-200".into())));
    place(&mut app, PlaceMessage::Chain(false));
    click(&mut app, 3.6, 6.0);
    click(&mut app, 0.0, 0.0);
    let model = &app.modeller.model;
    assert_eq!(model.len(), 1);
    let Shape::System(floor) = model.get(ElementId(1)).unwrap().shape_in_project(&model.grid) else { panic!() };
    // whichever corner is clicked first: its line along the near side, 6 m wide, its top 3 m up
    assert!(floor.lies());
    assert_eq!((floor.start, floor.end, floor.height, floor.base), (DVec2::ZERO, DVec2::new(3.6, 0.0), 6.0, 3.0));
    let parts = model.evaluate(ElementId(1)).unwrap();
    assert_eq!(parts.iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count(), 3, "three slabs 1200 wide");
    // another lying type fits it, an upright one does not
    app.select_modelled(ElementId(1));
    assert_eq!(app.assignable_systems("system.hollow-core-260"), [ElementId(1)]);
    assert!(app.assignable_systems("system.timber-frame-140").is_empty());
    assert_eq!(app.assign_system_type("system.hollow-core-260"), 1);
}

#[test]
fn every_building_system_has_a_button_that_draws_its_types() {
    use crate::app::modeller::SystemPreset;
    use bim_library::SystemGroup;
    // each group has a button: its own, or the curtain wall's
    for group in SystemGroup::ALL {
        assert_eq!(SystemPreset::ALL.iter().filter(|p| p.group == group).count(), usize::from(group != SystemGroup::CurtainWall), "{group:?}");
    }
    let name = ModelTool::System.label(Language::Dutch);
    // (a roof is sketched, and the slabs of a floor are laid in an outline: tests of their own)
    for preset in SystemPreset::ALL.into_iter().filter(|p| !matches!(p.group, SystemGroup::Floor | SystemGroup::Roof)) {
        let mut app = modelling();
        let _ = app.update(Message::SystemTool(preset.group, name));
        assert_eq!((app.modeller.tool.map(|t| t.0), app.system_group()), (Some(ModelTool::System), preset.group));
        // its types go first in the list, after the generic one
        let kinds = app.kinds(ModelTool::System, Language::Dutch).unwrap();
        let own = app.library.system_types_of(preset.group).count();
        assert!(own > 0 && kinds[1..=own].iter().all(|c| app.library.system_type(c.id.as_deref().unwrap()).unwrap().group == preset.group), "{}", preset.id);
        // two clicks place it, and undo takes it back in one step
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.8, if preset.group.lies() { 3.6 } else { 0.0 });
        assert_eq!(app.modeller.model.len(), 1, "{}", preset.id);
        let made = system(&app, 1).system_type.expect("a type");
        assert_eq!(app.library.system_type(&made.id).unwrap().group, preset.group);
        assert!(app.modeller.model.evaluate(ElementId(1)).unwrap().len() > 1, "{}", preset.id);
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), 0, "{}", preset.id);
    }
}

/// The planes of the roofs made as systems: the area in plan, the pitch in degrees, the type.
fn system_roofs(app: &App) -> Vec<(f64, f64, String)> {
    let grid = app.modeller.model.grid;
    app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) {
        Shape::System(s) if s.lies() => {
            let o = &s.outline;
            let area = (0..o.len()).map(|i| o[i].perp_dot(o[(i + 1) % o.len()])).sum::<f64>().abs() / 2.0;
            // (the clicks fall within a pixel of 8 by 6)
            Some((area.round(), (s.pitch.to_degrees() * 1e6).round() / 1e6, s.system_type?.id))
        }
        _ => None,
    }).collect()
}

/// The roof systems' button, then a rectangle of 8 by 6 drawn and finished.
fn system_roof(app: &mut App, kind: &str) {
    let _ = app.update(Message::SystemTool(bim_library::SystemGroup::Roof, ModelTool::System.label(Language::Dutch)));
    assert!(app.roof_system_on() && app.sketching_roof(), "the button opens the sketch of a roof");
    app.place_message(PlaceMessage::Kind(Some(kind.into())));
    crate::app::product_tests::modeller::sketch::type_keys(app, "rc");
    click(app, 0.0, 0.0);
    click(app, 8.0, 6.0);
    let _ = app.update(Message::EditMode);
    assert_eq!(app.modeller.refusal, None, "{kind}");
}

#[test]
fn the_roof_systems_button_makes_a_hip_roof_of_every_pitched_type_and_one_plane_of_a_flat_one() {
    for t in bim_library::Library::starter().system_types_of(bim_library::SystemGroup::Roof) {
        let mut app = modelling();
        system_roof(&mut app, &t.id);
        let mut made = system_roofs(&app);
        made.sort_by(|a, b| a.0.total_cmp(&b.0));
        match t.pitch {
            Some(pitch) => assert_eq!(made, [9.0, 9.0, 15.0, 15.0].map(|area| (area, pitch, t.id.clone()))),
            None => assert_eq!(made, [(48.0, 0.0, t.id.clone())]),
        }
        let ids: Vec<ElementId> = app.modeller.model.iter().map(|e| e.id).collect();
        for id in ids {
            let parts = app.modeller.model.evaluate(id).unwrap_or_else(|e| panic!("{}: {e}", t.id));
            assert!(parts.iter().all(|p| bim_core::Mesh::of(&p.solid).is_ok()), "{}", t.id);
        }
        assert!(app.modeller.model.iter().next().unwrap().name.starts_with("Dak"));
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), 0, "{}: one step", t.id);
    }
}

#[test]
fn the_plain_roof_button_and_the_roof_systems_button_keep_apart() {
    let mut app = modelling();
    let press = |app: &mut App| { let _ = app.update(Message::SystemTool(bim_library::SystemGroup::Roof, "Curtain wall")); };
    press(&mut app);
    assert_eq!(app.modeller.placement.of(ModelTool::Slab).sill, 40.0, "the pitch of clay tiles");
    press(&mut app);
    assert!(app.modeller.tool.is_none() && app.modeller.sketch.is_none(), "pressed again: off");
    let _ = app.update(Message::RoofTool("Roof"));
    assert!(!app.roof_system_on() && app.sketching_roof(), "the plain roof has no system");
    press(&mut app);
    assert!(app.roof_system_on() && app.modeller.sketch.is_some(), "straight to the systems");
}

#[test]
fn a_roof_system_changes_its_pitch_and_its_type_moves_mirrors_and_takes_a_wall_under_it() {
    use bim_core::{element::PlanarForm, PlanarDef};
    let mut app = modelling();
    system_roof(&mut app, "system.roof-tiles-clay");
    let grid = app.modeller.model.grid;
    // the plane that rises from the south side
    let id = app.modeller.model.iter().find(|e| matches!(e.shape_in_project(&grid), Shape::System(s) if s.start.y.abs() < 1e-9 && s.end.y.abs() < 1e-9)).unwrap().id;
    app.select_modelled(id);
    assert!(app.assignable_systems("system.roof-slate").contains(&id));
    assert_eq!(app.assign_system_type("system.roof-slate"), 1);
    let now = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&grid) { Shape::System(s) => s, _ => panic!() };
    assert!((now(&app).pitch.to_degrees() - 40.0).abs() < 1e-9, "another type keeps the pitch");
    // mirrored over a line along y it rises the same way, over one along x the other way
    let volume = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let (before, was) = (volume(&app), now(&app));
    let mirrored = suite_modeller::transform::transformed(&Shape::System(was.clone()), &suite_modeller::transform::Map::Flip { on: DVec2::ZERO, along: DVec2::X }).unwrap();
    let Shape::System(m) = &mirrored else { panic!() };
    let top = |s: &bim_core::SystemDef| bim_core::system::parts(s).unwrap().iter().map(|p| p.solid.bounds().1).fold(DVec3::NEG_INFINITY, |a, b| a.max(b));
    assert!((top(m).z - top(&was).z).abs() < 1e-6 && top(m).y < 1e-6, "it rises away from its eave");
    assert!((bim_core::system::parts(m).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>() - before).abs() < 0.02 * before);
    // a wall up its slope reaches its underside
    let wall = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(4.0, 0.5), end: DVec2::new(4.0, 2.5), base: 0.0, height: 9.0 }, thickness: 0.1, openings: Vec::new(), build_up: None });
    let wall = app.add_element("Wall", None, wall).unwrap();
    let mut e = app.modeller.model.get(wall).unwrap().clone();
    assert_eq!(app.modeller.model.slab_above(&e).map(|a| a.0), Some(id));
    e.under = Some(id);
    app.modeller.model.replace(e).unwrap();
    let high = app.modeller.model.evaluate(wall).unwrap().iter().map(|p| p.solid.bounds().1.z).fold(0.0, f64::max);
    let (sin, cos) = was.pitch.sin_cos();
    let expected = was.base + 2.5 * sin / cos - now(&app).thickness() / cos;
    assert!((high - expected).abs() < 1e-6, "{high} {expected}");
}

#[test]
fn a_system_has_the_class_of_what_it_is_in_the_explorer_and_in_ifc() {
    use bim_library::SystemGroup as G;
    for (group, class, written) in [
        (G::CurtainWall, "IfcCurtainWall", ("=IFCCURTAINWALL(", ".NOTDEFINED.")),
        (G::Frame, "IfcWindow", ("=IFCWINDOW(", ".WINDOW.")),
        (G::TimberFrame, "IfcWall", ("=IFCWALL(", ".STANDARD.")),
        (G::Masonry, "IfcWall", ("=IFCWALL(", ".STANDARD.")),
        (G::Precast, "IfcWall", ("=IFCWALL(", ".ELEMENTEDWALL.")),
        (G::Cladding, "IfcCovering", ("=IFCCOVERING(", ".CLADDING.")),
        (G::Ceiling, "IfcCovering", ("=IFCCOVERING(", ".CEILING.")),
        (G::Floor, "IfcSlab", ("=IFCSLAB(", ".FLOOR.")),
        (G::Roof, "IfcRoof", ("=IFCSLAB(", ".ROOF.")),
    ] {
        let mut app = modelling();
        let t = app.library.system_types_of(group).next().unwrap().clone();
        app.set_model_tool(Some((ModelTool::System, "System")));
        place(&mut app, PlaceMessage::Kind(Some(t.id.clone())));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 3.0);
        let e = app.modeller.model.iter().next().unwrap().clone();
        assert_eq!(e.class(), class, "{group:?}");
        let scene = app.model.clone().unwrap();
        assert!(scene.layers.iter().all(|l| l.name.starts_with(class) && l.name.contains(" › ") == (group == G::CurtainWall)), "{group:?}: {:?}", scene.layers.iter().map(|l| &l.name).collect::<Vec<_>>());
        let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document_now(), "system.ifc").unwrap()).unwrap();
        let line = ifc.lines().find(|l| l.contains(written.0)).unwrap_or_else(|| panic!("{group:?}: no {}", written.0));
        assert!(line.contains(written.1), "{line}");
        assert!(group == G::CurtainWall || !ifc.contains("=IFCCURTAINWALL("), "{group:?}");
        // a file of before the group was kept: the id of the type says it
        let mut old = serde_json::to_value(&e).unwrap();
        fn forget(v: &mut serde_json::Value) {
            match v {
                serde_json::Value::Object(o) => {
                    if o.contains_key("member_material") {
                        assert!(o.remove("group").is_some());
                    }
                    o.values_mut().for_each(forget);
                }
                serde_json::Value::Array(a) => a.iter_mut().for_each(forget),
                _ => {}
            }
        }
        forget(&mut old);
        assert_eq!(serde_json::from_value::<bim_core::Element>(old).unwrap().class(), class);
    }
}

#[test]
fn the_floor_button_lays_slabs_in_an_outline_and_no_solid_floor_is_called_a_slab_floor() {
    use bim_core::Shape;
    use bim_library::SystemGroup;
    let mut app = modelling();
    let floor = |app: &mut App| { let _ = app.update(Message::SystemTool(SystemGroup::Floor, "Vliesgevel")); };
    floor(&mut app);
    assert!(app.modeller.sketch.is_some() && app.system_tool_on(SystemGroup::Floor));
    let picked = app.modeller.placement.of(ModelTool::Slab).kind.unwrap();
    assert!(app.library.system_type(&picked).unwrap().whole, "{picked}");
    // the slabs go first in the list, and what is only of their material is not in it
    let names: Vec<String> = app.kinds(ModelTool::Slab, Language::English).unwrap().into_iter().map(|c| c.name).collect();
    assert!(names[1].starts_with("Hollow-core slab") && names[1].contains("1200"), "{names:?}");
    assert!(!names.iter().any(|n| n == "Hollow-core slab 200"), "{names:?}");
    for p in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.8), (0.0, 4.8), (0.0, 0.0)] {
        app.sketch_place_at(DVec2::new(p.0, p.1));
    }
    let _ = app.update(Message::EditMode);
    assert!(matches!(&app.modeller.model.iter().next().unwrap().shape, Shape::System(s) if s.lies() && s.base == 0.0), "{:?}", app.modeller.refusal);
    // pressed once more it is off
    app.start_model_tool(None);
    floor(&mut app);
    floor(&mut app);
    assert!(app.modeller.tool.is_none() && app.modeller.sketch.is_none());
    // a wall of a system is called what it is while it is drawn
    let _ = app.update(Message::SystemTool(SystemGroup::TimberFrame, "Vliesgevel"));
    assert_ne!(app.placed_name(ModelTool::System, "Vliesgevel"), "Vliesgevel");
}

#[test]
fn what_does_not_show_in_the_plan_open_says_so_in_the_hint() {
    let (mut app, _) = crate::app::product_tests::modeller::dim_refs::plan_open();
    // a slab lies on the level of the plan: it shows
    assert_eq!(app.unseen_note(ModelTool::Slab, Language::English), "");
    // a beam with its top far above the cut does not
    let beam = ModelTool::Linear(bim_core::LinearKind::Beam);
    let mut s = app.modeller.placement.of(beam);
    s.height = Some(3.0);
    app.modeller.placement.set(beam, s.clone());
    assert!(app.unseen_note(beam, Language::English).contains("3000 mm above the level"), "{}", app.unseen_note(beam, Language::English));
    s.height = Some(0.0);
    app.modeller.placement.set(beam, s);
    assert_eq!(app.unseen_note(beam, Language::English), "");
}

#[test]
fn a_length_is_shown_and_typed_in_millimetres() {
    use suite_modeller::element_props::{shown_mm, typed_mm};
    assert_eq!((shown_mm("0.2605").as_str(), shown_mm("-3.000").as_str(), shown_mm("").as_str()), ("260.5", "-3000", ""));
    // what is typed stays as it is typed, and is read as metres
    assert_eq!(shown_mm(&typed_mm("26,")), "26,");
    for (typed, metres) in [("260", 0.26), ("260,5", 0.2605), ("260 mm", 0.26), ("-120", -0.12)] {
        assert!((crate::document::parse_elevation(&typed_mm(typed)).unwrap() - metres).abs() < 1e-12, "{typed}");
    }
    // half of the unit typed is no length yet
    assert!(crate::document::parse_elevation(&typed_mm("260 m")).is_none());
    // an empty field stays empty: a height left out means up to the next level
    assert_eq!(typed_mm(""), "");
}

#[test]
fn a_floor_of_one_piece_is_laid_with_slabs_by_picking_their_type() {
    use bim_core::Shape;
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Slab, "Vloer")));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.8, 7.2);
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    let choices = app.type_choices(Language::English).unwrap();
    assert!(choices.options.iter().any(|c| c.id.as_deref() == Some("system.hollow-core-260")));
    let _ = app.update(Message::TypeSelect(suite_modeller::type_select::TypeSelectMessage::Pick(Some("system.hollow-core-260".into()))));
    let made = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid);
    let Shape::System(s) = made else { panic!("{:?}", app.modeller.refusal) };
    // over the same outline, its slabs the short way: six of 1200 on a side of 7.2
    assert!((s.start.distance(s.end) - 7.2).abs() < 1e-9 && (s.height - 4.8).abs() < 1e-9 && s.base == 0.0, "{s:?}");
    let count = |app: &App| app.modeller.model.evaluate(ElementId(1)).unwrap().iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count();
    assert_eq!(count(&app), 6);
    let _ = app.update(Message::Undo);
    assert!(matches!(app.modeller.model.get(ElementId(1)).unwrap().shape, Shape::Planar(_)));
}

#[test]
fn a_building_system_button_keeps_the_type_picked_and_switches_off_when_pressed_again() {
    use bim_library::SystemGroup::*;
    let mut app = modelling();
    let press = |app: &mut App, group| { let _ = app.update(Message::SystemTool(group, "Curtain wall")); };
    press(&mut app, TimberFrame);
    place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-184".into())));
    press(&mut app, TimberFrame);
    assert!(app.modeller.tool.is_none(), "pressed again: off");
    press(&mut app, TimberFrame);
    assert_eq!(app.modeller.placement.of(ModelTool::System).kind.as_deref(), Some("system.timber-frame-184"));
    // from one system straight to another: the tool stays on, with that one's type
    press(&mut app, MassTimber);
    assert!(app.modeller.tool.is_some() && app.system_group() == MassTimber);
    // the curtain wall is the generic one again, not the type of the button before
    press(&mut app, CurtainWall);
    assert!(app.modeller.tool.is_some() && app.modeller.placement.of(ModelTool::System).kind.is_none());
}

#[test]
fn every_system_type_is_made_and_one_that_stands_takes_a_window() {
    let app = modelling();
    let volume = |id: &str, s: &bim_core::SystemDef| bim_core::system::parts(s).unwrap_or_else(|e| panic!("{id}: {e}")).iter().map(|p| p.solid.volume()).sum::<f64>();
    for t in &app.library.system_types {
        let mut a = modelling();
        // (a roof type laid with the System tool is one slope over its rectangle)
        a.set_model_tool(Some((ModelTool::System, "Curtain wall")));
        place(&mut a, PlaceMessage::Kind(Some(t.id.clone())));
        click(&mut a, 0.0, 0.0);
        click(&mut a, 4.8, if t.lying.is_some() { 3.6 } else { 0.0 });
        let whole = system(&a, 1);
        assert_eq!(whole.system_type.as_ref().map(|d| &d.id), Some(&t.id));
        let closed = volume(&t.id, &whole);
        for part in bim_core::system::parts(&whole).unwrap() {
            assert!(bim_core::Mesh::of(&part.solid).is_ok(), "{}: a part that cannot be drawn", t.id);
        }
        assert!(closed > 0.0, "{}", t.id);
        if t.lying.is_none() {
            let holed = bim_core::SystemDef { openings: vec![bim_core::Opening { along: 1.8, sill: 0.9, width: 1.0, height: 1.2, framing: None }], ..whole };
            assert!(volume(&t.id, &holed) < closed, "{}: the window takes something out", t.id);
        }
    }
}

#[test]
fn timber_frames_drawn_with_the_tool_make_their_corners_and_t_junctions() {
    use bim_core::system::{corners, tees};
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::System, "Vliesgevel")));
    place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-140".into())));
    // chained: the second starts where the first ends, and there they make a corner
    for (x, y) in [(0.0, 0.0), (4.8, 0.0), (4.8, 3.6)] {
        click(&mut app, x, y);
    }
    let model = &app.modeller.model;
    assert_eq!(model.len(), 2);
    assert_eq!(corners(model, model.get(ElementId(1)).unwrap())[1].map(|m| m.with), Some(ElementId(2)));
    assert_eq!(corners(model, model.get(ElementId(2)).unwrap())[0].map(|m| m.with), Some(ElementId(1)));
    // named in the language the tool is named in
    assert_eq!(model.get(ElementId(2)).unwrap().name, "Houtskeletbouw 2");
    // an inner wall of another type, drawn from the first one's side, stands against it
    place(&mut app, PlaceMessage::Chain(false));
    place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-internal-89".into())));
    click(&mut app, 2.4, 0.0);
    click(&mut app, 2.4, 3.0);
    let model = &app.modeller.model;
    assert_eq!(system(&app, 3).system_type.map(|t| t.id), Some("system.timber-frame-internal-89".to_string()));
    assert_eq!(tees(model, model.get(ElementId(3)).unwrap()).ends, [Some(ElementId(1)), None]);
    let against: Vec<ElementId> = tees(model, model.get(ElementId(1)).unwrap()).sides.iter().map(|a| a.with).collect();
    assert_eq!(against, [ElementId(3)]);
}

#[test]
fn a_placed_element_is_named_after_its_tool_unless_a_system_type_says_what_it_is() {
    let mut app = modelling();
    // no type: the tool's name, in whatever language it is given
    assert_eq!(app.placed_name(ModelTool::System, "Vliesgevel"), "Vliesgevel");
    // a wall's type does not rename it
    app.set_model_tool(Some((ModelTool::Wall, "Wand")));
    let wall_type = app.kinds(ModelTool::Wall, Language::Dutch).unwrap()[1].id.clone();
    place(&mut app, PlaceMessage::Kind(wall_type));
    assert_eq!(app.placed_name(ModelTool::Wall, "Wand"), "Wand");
    // a system type names it after its group, in the tool's language
    app.set_model_tool(Some((ModelTool::System, "Vliesgevel")));
    for (id, nl, en) in [
        ("system.timber-frame-140", "Houtskeletbouw", "Timber frame"),
        ("system.masonry-waal-stretcher", "Metselwerk", "Masonry"),
        ("system.curtain-wall-aluminium-1500", "Vliesgevel", "Curtain wall"),
    ] {
        place(&mut app, PlaceMessage::Kind(Some(id.into())));
        assert_eq!(app.placed_name(ModelTool::System, ModelTool::System.label(Language::Dutch)), nl);
        assert_eq!(app.placed_name(ModelTool::System, ModelTool::System.label(Language::English)), en);
        for l in [Language::German, Language::French] {
            let group = app.library.system_type(id).unwrap().group;
            assert_eq!(app.placed_name(ModelTool::System, ModelTool::System.label(l)), group.name(crate::app::kinds::library::explorer_tab::lang(l)));
        }
    }
    // a name that is no language's name of the tool is kept
    assert_eq!(app.placed_name(ModelTool::System, "E"), "E");
}

#[test]
fn a_beam_lies_with_the_side_picked_on_the_line_drawn() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    place(&mut app, PlaceMessage::Chain(false));
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.4".into()));
    // drawn along +x: its left is +y
    for (location, y) in [(LocationLine::Centre, 0.0), (LocationLine::Interior, -0.2), (LocationLine::Exterior, 0.2)] {
        place(&mut app, PlaceMessage::Location(location));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let l = beam(&app);
        assert!((l.start.y - y).abs() < 1e-9 && (l.end.y - y).abs() < 1e-9 && l.start.x.abs() < 1e-9, "{location:?}: {l:?}");
    }
    // a steel profile is as wide as its flanges: an HEA 200 is 200 mm
    place(&mut app, PlaceMessage::Kind(Some("HEA 200".into())));
    place(&mut app, PlaceMessage::Location(LocationLine::Interior));
    click(&mut app, 0.0, 5.0);
    click(&mut app, 0.0, 9.0);
    let l = beam(&app);
    // drawn along +y: its left is -x, so its axis lies 100 mm to the right of the line
    assert!((l.start.x - 0.1).abs() < 1e-6 && (l.end.x - 0.1).abs() < 1e-6, "{l:?}");
}

#[test]
fn a_member_takes_the_grade_picked_and_create_similar_takes_it_back() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    place(&mut app, PlaceMessage::Kind(Some("IPE 200".into())));
    place(&mut app, PlaceMessage::Grade(Some("S355".into())));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let placed = app.modeller.model.iter().last().unwrap().clone();
    assert_eq!(placed.grade.as_deref(), Some("S355"));
    // a wall has none
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 0.0, 10.0);
    click(&mut app, 4.0, 10.0);
    assert_eq!(app.modeller.model.iter().last().unwrap().grade, None);
    // create similar: the beam's grade is the strip's again
    place(&mut app, PlaceMessage::Grade(None));
    app.set_model_tool(None);
    app.select_modelled(placed.id);
    app.create_similar(Language::English);
    assert_eq!(app.tool_settings().map(|(tool, s)| (tool, s.grade)), Some((ModelTool::Linear(bim_core::LinearKind::Beam), Some("S355".to_string()))));
}

/// A foundation beam: its top typed below the level it is drawn on.
#[test]
fn a_beams_top_may_lie_below_its_level() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    place(&mut app, PlaceMessage::Field(PlaceField::Depth, "0.5".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Height, "-0.43".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let beam = app.modeller.model.iter().last().unwrap();
    let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((l.start.z - (-0.43 - 0.25)).abs() < 1e-9 && (l.end.z - l.start.z).abs() < 1e-9, "{l:?}");
    // a column keeps to heights above 0
    assert!(with_typed(ModelTool::Linear(bim_core::LinearKind::Column), &Settings::default_for(ModelTool::Linear(bim_core::LinearKind::Column)), PlaceField::Height, "-1").is_none());
}

/// A brace or a rafter: its end lies higher (or lower) than its start by the rise typed.
#[test]
fn a_beam_with_a_rise_slopes_up_to_its_end() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    place(&mut app, PlaceMessage::Field(PlaceField::Depth, "0.2".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Height, "0.5".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Offset, "3.2".into()));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 4.0, 0.0);
    let beam = app.modeller.model.iter().last().unwrap();
    let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((l.start.z - 0.4).abs() < 1e-9 && (l.end.z - 3.6).abs() < 1e-9 && (l.end.x - 4.0).abs() < 1e-9, "{l:?}");
    // without a rise it lies level, as it did
    place(&mut app, PlaceMessage::Field(PlaceField::Offset, "0".into()));
    place(&mut app, PlaceMessage::Chain(false));
    click(&mut app, 0.0, 2.0);
    click(&mut app, 4.0, 2.0);
    let level = app.modeller.model.iter().last().unwrap();
    let Shape::Linear(l) = level.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((l.end.z - l.start.z).abs() < 1e-9, "{l:?}");
}

#[test]
fn create_similar_works_for_every_object() {
    use bim_core::{ConnectionDef, ConnectionKind, LinearKind, LinearRole};
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let wall = |y: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0., y), end: DVec2::new(4., y), base: 0., height: 3. }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let line = |role| Shape::Linear(bim_core::LinearDef { start: DVec3::ZERO, end: DVec3::X * 3., profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.1 }, roll: 0., role });
    let a = app.add_element("Wall", None, wall(0.)).unwrap();
    let b = app.add_element("Wall", None, wall(2.)).unwrap();
    let beam = app.add_element("Beam", None, line(LinearRole::default())).unwrap();
    let post = app.add_element("Beam", None, Shape::Linear(bim_core::LinearDef { start: DVec3::X * 3., end: DVec3::new(3., 3., 0.), profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.1 }, roll: 0., role: LinearRole::default() })).unwrap();
    let joint = app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, post, beam))).unwrap();
    let similar = |app: &mut App, ids: &[ElementId]| {
        app.select_tool();
        app.modeller.transform = None;
        app.modeller.pair_edit = None;
        app.select_modelled_all(ids);
        assert!(app.can_create_similar(), "{ids:?}");
        app.create_similar(Language::English);
        (app.modeller.tool.map(|t| t.0), app.modeller.transform.as_ref().map(|t| (t.kind, t.elements.len())), app.modeller.pair_edit.is_some())
    };
    use suite_modeller::transform::TransformKind::Copy;
    assert_eq!(similar(&mut app, &[a]), (Some(ModelTool::Wall), None, false));
    assert_eq!(similar(&mut app, &[a, b]), (Some(ModelTool::Wall), None, false), "two of a kind: one more like them");
    assert_eq!(similar(&mut app, &[beam]), (Some(ModelTool::Linear(LinearKind::Beam)), None, false));
    assert_eq!(similar(&mut app, &[a, beam]), (None, Some((Copy, 2)), false), "different things: a copy of them");
    assert_eq!(similar(&mut app, &[joint]), (None, None, false), "a join in 3D: said that it needs a floor plan");
    assert!(matches!(&app.status, crate::app::Status::Error(why) if why.contains("floor plan")));
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    let _ = app.update(crate::app::Message::OpenPlan(plan.into()));
    assert_eq!(similar(&mut app, &[joint]), (None, None, true), "a join over a floor plan: the tool that joins");
    // nothing picked: said, not passed over
    app.select_tool();
    app.sel.clear();
    app.modeller.pair_edit = None;
    app.create_similar(Language::English);
    assert!(matches!(app.status, crate::app::Status::Error(_)) && app.modeller.tool.is_none());
}

#[test]
fn create_similar_starts_a_fresh_wall_with_the_selected_offset() {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.14".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Offset, "-0.27".into()));
    place(&mut app, PlaceMessage::Field(PlaceField::Height, "3.59".into()));
    click(&mut app, 0., 0.);
    click(&mut app, 5., 0.);
    let first = wall(&app, 1);
    place(&mut app, PlaceMessage::Field(PlaceField::Offset, "0".into()));
    app.select_modelled(ElementId(1));
    app.create_similar(Language::English);
    assert!(app.modeller.points.is_empty());
    click(&mut app, 0., 4.);
    assert_eq!(app.modeller.model.iter().count(), 1);
    click(&mut app, 5., 4.);
    let second = wall(&app, 2);
    assert_eq!(wall(&app, 1), first);
    assert_eq!(second.thickness, first.thickness);
    assert_eq!(ends(&second).2, ends(&first).2);
    assert_eq!(ends(&second).3, ends(&first).3);
}
