#![allow(dead_code)]
use suite_modeller::*;
use crate::app::ext::*;
use crate::app::{App};
use bim_core::element::PlanarForm;
use bim_core::{Element, PlanarDef, Shape};
use glam::{DVec2, Vec3};
use std::sync::Arc;




/// An app with a new model, seen from the top, the viewport 1000 × 800 with the origin in
/// its middle and 10 px per metre.
pub fn modelling() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    // ortho framing: half height = distance · tan(fov / 2) = 40 m for 400 px
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app
}

#[test]
fn a_new_model_has_a_level_and_shows_the_viewport() {
    let app = modelling();
    assert!(app.model.is_some());
    assert_eq!(app.document.levels().len(), 1);
    assert_eq!(app.work_plane().0, 0.0);
}

#[test]
fn tab_on_a_framed_wall_opens_its_sketch_and_a_rectangle_in_it_is_a_framed_opening() {
    use suite_modeller::sketch::{Segment, SketchError};
    let mut app = App::default();
    let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(6.8, 1.0), base: 0.0, height: 2.7, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
    let s = generic.typed_from(&app.library, "system.timber-frame-140").unwrap();
    let grid = app.modeller.model.grid;
    let id = app.modeller.model.add(Element::in_project(&grid, "Frame", None, Shape::System(s))).unwrap();
    app.show_modelled();
    let whole = app.modeller.model.evaluate(id).unwrap().len();
    assert!(app.sketchable(id));
    app.open_sketch(id);
    // its outline in its own face: four lines, upright from its base at its start
    let sketch = app.modeller.sketch.clone().unwrap();
    assert_eq!(sketch.segments.len(), 4);
    let face = sketch.face.unwrap();
    assert_eq!((face.origin, face.along), (glam::DVec3::new(2.0, 1.0, 0.0), glam::DVec3::X));
    // a window drawn in it, 1.2 by 1.2 at 1.2 along and 0.9 up
    let p = glam::DVec2::new;
    let rectangle = |a: glam::DVec2, b: glam::DVec2| [Segment::line(a, p(b.x, a.y)), Segment::line(p(b.x, a.y), b), Segment::line(b, p(a.x, b.y)), Segment::line(p(a.x, b.y), a)];
    app.modeller.sketch.as_mut().unwrap().segments.extend(rectangle(p(1.2, 0.9), p(2.4, 2.1)));
    app.finish_sketch();
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
    let mm = |v: f64| (v * 1000.0).round() as i64;
    assert_eq!(made.openings.iter().map(|o| (mm(o.along), mm(o.sill), mm(o.width), mm(o.height))).collect::<Vec<_>>(), [(1200, 900, 1200, 1200)]);
    assert!(made.outline.is_empty());
    // framed: a header, a sill, trimmers and king studs more than the studs it took out
    assert!(app.modeller.model.evaluate(id).unwrap().len() > whole);

    // again: the window is there as four lines; a corner off the top at the end
    app.open_sketch(id);
    let sketch = app.modeller.sketch.as_mut().unwrap();
    assert_eq!(sketch.segments.len(), 8);
    sketch.segments.splice(0..4, [Segment::line(p(0.0, 0.0), p(4.8, 0.0)), Segment::line(p(4.8, 0.0), p(4.8, 1.8)), Segment::line(p(4.8, 1.8), p(3.9, 2.7)), Segment::line(p(3.9, 2.7), p(0.0, 2.7)), Segment::line(p(0.0, 2.7), p(0.0, 0.0))]);
    app.finish_sketch();
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
    assert_eq!((made.outline.len(), made.openings.len(), made.height), (5, 1, 2.7));
    // as high as ever at its start, and under the cut at its end
    let highest = |from: f64, to: f64| app.modeller.model.evaluate(id).unwrap().iter().flat_map(|part| part.solid.positions.clone()).filter(|q| q.x - 2.0 >= from && q.x - 2.0 <= to).map(|q| q.z).fold(0.0, f64::max);
    assert!(highest(0.0, 1.0) > 2.69 && highest(4.6, 4.8) < 2.0 && highest(4.6, 4.8) > 1.7, "{} {}", highest(0.0, 1.0), highest(4.6, 4.8));

    // an opening that is not a rectangle is told, and the sketch stays open
    app.open_sketch(id);
    app.modeller.sketch.as_mut().unwrap().segments.extend([Segment::line(p(0.3, 0.3), p(0.9, 0.3)), Segment::line(p(0.9, 0.3), p(0.6, 0.9)), Segment::line(p(0.6, 0.9), p(0.3, 0.3))]);
    app.finish_sketch();
    assert_eq!(app.modeller.sketch.as_ref().unwrap().error, Some(SketchError::OpeningNotSquare));
}

#[test]
fn a_gable_is_drawn_in_the_sketch_of_a_framed_wall_with_points_in_metres() {
    use crate::app::kinds::modeller::sketch::SketchTool;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(2.0, 7.0), base: 3.0, height: 4.2, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
    let s = generic.typed_from(&app.library, "system.timber-frame-140").unwrap();
    let grid = app.modeller.model.grid;
    let id = app.modeller.model.add(Element::in_project(&grid, "Gable", None, Shape::System(s))).unwrap();
    app.show_modelled();
    app.open_sketch(id);
    // the slopes of the roof across the wall, from 1.2 up its sides to the ridge
    app.sketch_set_tool(SketchTool::Line);
    for (x, y) in [(0.0, 1.2), (3.0, 4.2), (6.0, 1.2)] {
        app.place_model_point(x, y, None, None).unwrap();
    }
    // and what stands out above them cut off
    app.sketch_set_tool(SketchTool::Trim);
    for (x, y) in [(0.0, 2.5), (1.0, 4.2), (5.0, 4.2), (6.0, 2.5)] {
        app.place_model_point(x, y, None, None).unwrap();
    }
    assert!(app.place_model_point(3.0, 2.0, None, None).is_err(), "no line lies there");
    // with no tool a line is selected
    app.sketch_set_tool(SketchTool::Pick);
    let picked = app.place_model_point(3.0, 0.0, None, None).unwrap();
    assert_eq!((&picked["sketch_lines"], &picked["selected_lines"]), (&serde_json::json!(5), &serde_json::json!(1)));
    assert_eq!(picked["point"], serde_json::json!([2.0, 4.0, 3.0]));
    app.finish_sketch();
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
    let mm = |q: &glam::DVec2| ((q.x * 1000.0).round() as i64, (q.y * 1000.0).round() as i64);
    let corners: std::collections::BTreeSet<_> = made.outline.iter().map(mm).collect();
    assert_eq!(corners, [(0, 0), (6000, 0), (6000, 1200), (3000, 4200), (0, 1200)].into_iter().collect());
}

#[test]
fn an_opening_sketched_in_brickwork_goes_to_the_courses_and_gets_a_lintel() {
    use suite_modeller::sketch::Segment;
    let mut app = App::default();
    let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(6.4, 1.0), base: 0.0, height: 2.5, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
    let s = generic.typed_from(&app.library, "system.masonry-waal-stretcher").unwrap();
    let grid = app.modeller.model.grid;
    let id = app.modeller.model.add(Element::in_project(&grid, "Wall", None, Shape::System(s))).unwrap();
    app.show_modelled();
    assert!(app.sketchable(id));
    app.open_sketch(id);
    // a window drawn from 0.92 to 2.13 up: its sill goes to course 15, its head to course 34
    let p = glam::DVec2::new;
    let (a, b) = (p(1.5, 0.92), p(2.5, 2.13));
    app.modeller.sketch.as_mut().unwrap().segments.extend([Segment::line(a, p(b.x, a.y)), Segment::line(p(b.x, a.y), b), Segment::line(b, p(a.x, b.y)), Segment::line(p(a.x, b.y), a)]);
    app.finish_sketch();
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
    let o = made.openings[0];
    assert!((o.sill - 15.0 * 0.0625).abs() < 1e-9 && (o.sill + o.height - 34.0 * 0.0625).abs() < 1e-9, "{o:?}");
    let parts = app.modeller.model.evaluate(id).unwrap();
    assert_eq!(parts.iter().filter(|p| p.class == "IfcBeam").count(), 1);
    // no brick thinner than a whole one less its joints
    let thin = parts.iter().filter(|p| p.class == "IfcPlate").filter(|p| {
        let (lo, hi) = p.solid.bounds();
        hi.z - lo.z < 0.05
    }).count();
    assert_eq!(thin, 0);
}

#[test]
fn a_timber_frame_is_exported_as_an_assembly_for_every_prefab_unit() {
    // 7.2 m of timber frame: three units of 2400
    let mut app = App::default();
    let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(9.2, 1.0), base: 0.0, height: 2.7, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
    let s = generic.typed_from(&app.library, "system.timber-frame-140").unwrap();
    let grid = app.modeller.model.grid;
    let id = app.modeller.model.add(Element::in_project(&grid, "Frame", None, Shape::System(s))).unwrap();
    app.show_modelled();
    let scene = app.model.clone().unwrap();
    let units = &scene.project.assemblies;
    assert_eq!(units.iter().map(|a| (a.element, a.number, a.of, a.mark.as_str())).collect::<Vec<_>>(), [(id.0, 1, 3, "Frame 1-1"), (id.0, 2, 3, "Frame 1-2"), (id.0, 3, 3, "Frame 1-3")]);
    // together they are the element's triangles, one after the other
    let (li, &(_, first, count)) = scene.layers.iter().enumerate().find_map(|(li, l)| l.elements.iter().find(|e| e.0 == id.0).map(|e| (li, e))).unwrap();
    assert!(units.iter().all(|a| a.layer == li && a.count > 0));
    assert_eq!((units[0].first, units[1].first, units[2].first + units[2].count), (first, units[0].first + units[0].count, first + count));
    assert!(scene.element_props(id.0).iter().any(|(k, v)| k == "Assemblies" && v == "Frame 1-1, Frame 1-2, Frame 1-3"));

    // IFCX: the frame without a mesh, its three assemblies under it with theirs
    let bytes = crate::export::to_bytes(&scene, &app.document, "frame.ifcx").expect("IFCX");
    let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let nodes = file["data"].as_array().unwrap();
    let class = |n: &serde_json::Value| n["attributes"]["bsi::ifc::class"]["code"].as_str().unwrap_or_default().to_string();
    let frame = nodes.iter().find(|n| class(n) == "IfcWall").unwrap();
    assert!(frame["attributes"].get("usd::usdgeom::mesh").is_none() && frame["attributes"].get("openaec::obs::modelElement").is_some());
    let children: Vec<&str> = frame["children"].as_object().unwrap().values().filter_map(|v| v.as_str()).collect();
    let made: Vec<&serde_json::Value> = nodes.iter().filter(|n| class(n) == "IfcElementAssembly").collect();
    assert_eq!(made.len(), 3);
    for n in &made {
        assert!(children.contains(&n["path"].as_str().unwrap()));
        assert!(!n["attributes"]["usd::usdgeom::mesh"]["points"].as_array().unwrap().is_empty());
        assert_eq!(n["attributes"]["bsi::ifc::prop::Length"], 2.4);
    }
    // read back: the one frame, to be edited as before
    let source = crate::loaders::Source::Bytes { name: "frame.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    assert_eq!(back.modeller.model.iter().count(), 1);

    // IFC: the wall without a shape, three assemblies made in the workshop, part of it
    let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document, "frame.ifc").expect("IFC")).unwrap();
    let wall = ifc.lines().find(|l| l.contains("=IFCWALL(")).unwrap();
    assert!(wall.contains(".STANDARD."), "{wall}");
    assert!(wall.contains(",$,'1',"), "no shape: {wall}");
    let made: Vec<&str> = ifc.lines().filter(|l| l.contains("=IFCELEMENTASSEMBLY(")).collect();
    assert_eq!(made.len(), 3);
    assert!(made.iter().all(|l| l.contains(".FACTORY.") && l.contains("'Frame 1-")), "{made:?}");
    let number = |l: &str| l.split('=').next().unwrap().to_string();
    let parts = format!("{},({},{},{}))", number(wall), number(made[0]), number(made[1]), number(made[2]));
    assert!(ifc.lines().any(|l| l.contains("=IFCRELAGGREGATES(") && l.ends_with(&format!("{parts};"))), "{parts}");
    // in the storey: the wall, not its assemblies
    let contained = ifc.lines().find(|l| l.contains("=IFCRELCONTAINEDINSPATIALSTRUCTURE(")).unwrap();
    assert!(contained.contains(&number(wall)) && !contained.contains(&number(made[0])), "{contained}");
}

#[test]
fn an_ifcx_file_keeps_the_definitions_and_gives_editable_elements_back() {
    let mut app = App::default();
    app.add_demo_building();
    let written: Vec<Element> = app.modeller.model.iter().cloned().collect();
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document, "house.ifcx").expect("IFCX");
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("openaec::obs::modelElement") && text.contains("IfcCurtainWall") && text.contains("IfcWall"));
    assert!(!text.contains(crate::export::ifcx::DEFINITION), "the definition is an attribute, not a property");
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    let read: Vec<Element> = back.modeller.model.iter().cloned().collect();
    assert_eq!(read, written, "every definition comes back exactly");
    // shown once: from the definitions, not also as the file's meshes
    let shown = back.model.as_ref().unwrap();
    let walls = shown.layers.iter().filter(|l| l.name.ends_with("IfcWall")).map(|l| l.elements.len()).sum::<usize>();
    assert_eq!(walls, 3);
    // and editable: a new wall gets the next id
    back.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let id = back.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, 10.0), end: DVec2::new(4.0, 10.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    assert!(id.0 > written.iter().map(|e| e.id.0).max().unwrap());
}

/// A wall of a level made in the app still belongs to that level after the project is saved
/// and opened again.
#[test]
fn a_wall_keeps_its_level_when_the_project_is_opened_again() {
    let mut app = modelling();
    let _ = app.document.add_level("Level 1", 3.0);
    let level = app.document.levels().iter().find(|l| l.name == "Level 1").unwrap().path.clone();
    let wall = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 3.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let id = app.add_element("Wall", Some(level), wall).unwrap();
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document, "house.ifcx").expect("IFCX");
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    let names: Vec<&str> = back.document.levels().iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Level 0", "Level 1"]);
    let kept = back.modeller.model.get(id).and_then(|e| e.level.clone()).expect("the wall names a level");
    let of = back.document.level(&kept).map(|l| l.name.as_str());
    assert_eq!(of, Some("Level 1"), "the wall's level is one of the project's");
}
