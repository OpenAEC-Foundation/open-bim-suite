#![allow(dead_code)]
use suite_library::explorer_tab::*;
use crate::app::ext::*;
use crate::app::{App};
use bim_core::element::PlanarForm;
use bim_core::{Shape, SystemDef};
use bim_library::{Role};
use std::collections::HashSet;


#[test]
fn a_layered_wall_written_as_ifc4_reads_back_with_its_layers() {
    use bim_core::{PlanarDef, Shape};
    use glam::DVec2;
    let mut app = App::default();
    app.new_model("Level 0");
    let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
    let id = app.add_element("Wall", None, Shape::Planar(wall)).unwrap();
    app.select_modelled(id);
    assert_eq!(app.assign_build_up("wall.cavity-pir-360"), 1);
    let scene = app.model.clone().unwrap();
    let said = |model: &crate::model::Model, element: u64, key: &str| model.element_props(element).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
    let layers = said(&scene, id.0, "Layers").expect("the modelled wall says its layers");
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "wall.ifc").unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    // a wall, not a proxy, with one layer set of four layers, the cavity ventilated
    assert_eq!((text.matches("=IFCWALL(").count(), text.matches("=IFCBUILDINGELEMENTPROXY(").count()), (1, 0), "{text}");
    assert_eq!((text.matches("=IFCMATERIALLAYERSET(").count(), text.matches("=IFCMATERIALLAYER(").count()), (1, 4));
    assert!(text.contains(",.T.,'air cavity'") && text.contains(",.F.,'brickwork'"), "the cavity alone is ventilated");
    assert!(text.contains("IFCMATERIALLAYERSETUSAGE(") && text.contains(".AXIS2.,.POSITIVE.,-0.18"), "centred on the axis");
    assert!(text.contains("'Brickwork-air cavity-PIR insulation-sand-lime brick 360'"));
    // read back: the same layers, thicknesses and material names, and the type's name
    let source = crate::loaders::Source::Bytes { name: "wall.ifc".into(), data: std::sync::Arc::new(bytes) };
    let back = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    // one wall (its solids come by colour, each naming it)
    let mut read: Vec<u64> = back.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
    read.dedup();
    assert_eq!(read.len(), 1);
    assert_eq!(said(&back, read[0], "Layers"), Some(layers.clone()));
    assert_eq!(layers, "brickwork 100, air cavity 40, PIR insulation 100, sand-lime brick 120");
    assert_eq!(said(&back, read[0], "Type").as_deref(), Some("Brickwork-air cavity-PIR insulation-sand-lime brick 360"));
    assert_eq!(said(&back, read[0], "IfcType").as_deref(), Some("IfcWall"));
}

#[test]
fn a_modelled_building_written_as_ifc4_has_its_openings_its_grid_and_extrusions() {
    use bim_core::{LinearDef, OpeningKind, PlanarDef, PointDef, ProfileDef, Shape};
    use glam::{DVec2, DVec3};
    let mut app = App::default();
    app.new_model("Level 0");
    let planar = |form, thickness| Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None });
    let wall = app.add_element("Wall", None, planar(PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 }, 0.2)).unwrap();
    let point = |x: f64, z: f64, size: DVec3, kind| Shape::Point(PointDef { at: DVec3::new(x, 0.0, z), rotation: 0.0, size, opening: Some(kind), mirrored: false, role: Default::default() });
    let door = app.add_element("Door", None, point(1.5, 0.0, DVec3::new(0.9, 0.04, 2.1), OpeningKind::Door)).unwrap();
    let window = app.add_element("Window", None, point(4.5, 0.9, DVec3::new(1.2, 0.04, 1.2), OpeningKind::Window)).unwrap();
    // apart from the wall and each other, so no joint changes their ends
    let slab = vec![DVec2::new(20.0, 0.0), DVec2::new(25.0, 0.0), DVec2::new(25.0, 4.0), DVec2::new(20.0, 4.0)];
    app.add_element("Floor", None, planar(PlanarForm::Slab { outline: slab, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, 0.25)).unwrap();
    let linear = |start: DVec3, end: DVec3| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
    app.add_element("Column", None, linear(DVec3::new(10.0, 5.0, 0.0), DVec3::new(10.0, 5.0, 3.0))).unwrap();
    app.add_element("Beam", None, linear(DVec3::new(12.0, 8.0, 3.0), DVec3::new(17.0, 8.0, 3.0))).unwrap();
    // two grid lines, one each way
    app.modeller.model.add_grid(DVec2::new(-1.0, -2.0), DVec2::new(-1.0, 10.0)).unwrap();
    app.modeller.model.add_grid(DVec2::new(-2.0, -1.0), DVec2::new(30.0, -1.0)).unwrap();
    app.show_modelled();
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "building.ifc").unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let count = |what: &str| text.matches(what).count();
    // the door and the window each fill an opening that voids the wall
    assert_eq!((count("=IFCOPENINGELEMENT("), count("=IFCRELVOIDSELEMENT("), count("=IFCRELFILLSELEMENT(")), (2, 2, 2), "{text}");
    // one of each: found by its class
    let entity = |class: &str| text.lines().find(|l| l.contains(&format!("={class}("))).and_then(|l| l.split('=').next()).map(str::to_string).unwrap_or_else(|| panic!("{class}"));
    let (wall_ref, door_ref, window_ref) = (entity("IFCWALL"), entity("IFCDOOR"), entity("IFCWINDOW"));
    assert_eq!(text.lines().filter(|l| l.contains("=IFCRELVOIDSELEMENT(") && l.contains(&format!(",{wall_ref},"))).count(), 2);
    for filler in [&door_ref, &window_ref] {
        assert!(text.lines().any(|l| l.contains("=IFCRELFILLSELEMENT(") && l.ends_with(&format!(",{filler});"))), "{filler} fills an opening");
    }
    // the grid: one axis each way
    assert_eq!((count("=IFCGRID("), count("=IFCGRIDAXIS(")), (1, 2));
    // wall, slab, column and beam extruded; the door and window, of frames and leaves, stay triangles
    assert_eq!(count("=IFCEXTRUDEDAREASOLID("), 4 + 2, "four bodies and two openings");
    assert!(count("'SweptSolid'") >= 6 && count("'Tessellation'") >= 2);
    let _ = (wall, door, window);
    // read back by the app's own reader: the walls, slab, column, beam, door and window, and the grid
    let source = crate::loaders::Source::Bytes { name: "building.ifc".into(), data: std::sync::Arc::new(bytes) };
    let back = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut names: Vec<String> = back.project.grids.iter().map(|g| g.name.clone()).collect();
    names.sort();
    assert_eq!(names.len(), 2, "{names:?}");
    let mut classes: Vec<String> = back.props.keys().filter_map(|&id| back.element_props(id).into_iter().find(|(k, _)| k == "IfcType").map(|(_, v)| v)).collect();
    classes.sort();
    classes.dedup();
    for class in ["IfcWall", "IfcSlab", "IfcColumn", "IfcBeam", "IfcDoor", "IfcWindow"] {
        assert!(classes.iter().any(|c| c == class), "{class} in {classes:?}");
    }
}

#[test]
fn a_selected_wall_takes_a_build_up_and_keeps_it_in_ifcx() {
    use bim_core::{PlanarDef, Shape};
    use glam::DVec2;
    let mut app = App::default();
    app.new_model("Level 0");
    let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
    let id = app.add_element("Wall", None, Shape::Planar(wall)).unwrap();
    app.select_modelled(id);
    assert_eq!(app.assignable(Role::Wall), vec![id]);
    assert!(app.assignable(Role::Floor).is_empty(), "a floor type does not fit a wall");
    assert_eq!(app.assign_build_up("wall.cavity-pir-360"), 1);
    let Shape::Planar(p) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
    assert!((p.total_thickness() - 0.36).abs() < 1e-12 && p.build_up.as_ref().unwrap().id == "wall.cavity-pir-360");
    assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
    // three solids (the cavity has none) in the colours of brick, PIR and sand-lime
    let parts = app.modeller.model.evaluate(id).unwrap();
    assert_eq!(parts.iter().map(|p| p.material.as_deref().unwrap()).collect::<Vec<_>>(), ["brick", "insulation-pir", "sand-lime"]);
    let scene = crate::app::modeller::viewer_model(&app.modeller.model, &[], &app.library);
    let colours: std::collections::HashSet<[u8; 4]> = scene.layers[0].colors.as_ref().unwrap().iter().copied().collect();
    assert!(colours.contains(&[205, 140, 115, 255]) && colours.contains(&[225, 220, 205, 255]), "{colours:?}");
    let props = scene.element_props(id.0);
    let prop = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    assert_eq!(prop("Type").as_deref(), Some("Brickwork-air cavity-PIR insulation-sand-lime brick 360"));
    assert_eq!(prop("Layers").as_deref(), Some("brickwork 100, air cavity 40, PIR insulation 100, sand-lime brick 120"));
    // the definition, with its layers, goes into IFCX and comes back
    let definition: serde_json::Value = serde_json::from_str(&prop(crate::export::ifcx::DEFINITION).unwrap()).unwrap();
    let back: Vec<bim_core::Element> = serde_json::from_value(definition).unwrap();
    assert_eq!(back[0].shape, app.modeller.model.get(id).unwrap().shape);
}

#[test]
fn a_selected_system_takes_a_system_type_with_its_layers() {
    use glam::DVec2;
    let mut app = App::default();
    app.new_model("Level 0");
    let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(2.4, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
    app.select_modelled(id);
    assert_eq!(app.assignable_systems("system.timber-frame-140"), vec![id]);
    assert!(app.assignable_systems("system.ceiling-600x600").is_empty(), "a lying type does not fit an upright system");
    assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
    assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
    // the frame's plates and studs at 600 and the service zone's battens, mineral wool in both,
    // plywood and gypsum boards of 1200, the membranes in courses of 1.5 m
    let parts = app.modeller.model.evaluate(id).unwrap();
    let count = |m: &str| parts.iter().filter(|p| p.material.as_deref() == Some(m)).count();
    assert_eq!((count("timber"), count("mineral-wool"), count("plywood"), count("gypsum-board")), (2 * 7, 2 * 4, 2, 2));
    assert_eq!((count("breather-membrane"), count("vapour-control-membrane")), (2, 2));
    let scene = crate::app::modeller::viewer_model(&app.modeller.model, &[], &app.library);
    let colours: HashSet<[u8; 4]> = scene.layers[0].colors.as_ref().unwrap().iter().copied().collect();
    assert!(colours.contains(&[222, 196, 150, 255]) && colours.contains(&[240, 240, 236, 255]), "{colours:?}");
    let props = scene.element_props(id.0);
    let prop = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    assert_eq!(prop("Type").as_deref(), Some("Timber frame 38×140 c/c 600"));
    // the definition, with its type, goes into IFCX and comes back
    let definition: serde_json::Value = serde_json::from_str(&prop(crate::export::ifcx::DEFINITION).unwrap()).unwrap();
    let back: Vec<bim_core::Element> = serde_json::from_value(definition).unwrap();
    assert_eq!(back[0].shape, app.modeller.model.get(id).unwrap().shape);
}
