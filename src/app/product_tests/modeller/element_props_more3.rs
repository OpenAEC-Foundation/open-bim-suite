#![allow(dead_code)]
use suite_modeller::element_props::*;
use crate::app::ext::*;
use crate::app::{App};
use bim_core::element::PlanarForm;
use bim_core::{Opening, PlanarDef, ProfileDef, Shape};


use suite_modeller::ModelTool;

use bim_core::{ElementId, LinearDef, PointDef};

use glam::{DVec2, DVec3};

/// A new model with a 5 m wall, selected.
fn wall_selected() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }))
        .unwrap();
    app.set_model_tool(None);
    app.select_modelled(ElementId(1));
    app
}

fn wall(app: &App) -> PlanarDef {
    let Shape::Planar(p) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    p
}

fn wall_selected_def() -> PlanarDef {
    wall(&wall_selected())
}

/// A new model with a timber frame 7.2 m long with a window in it, selected.
fn frame_selected() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let generic = bim_core::SystemDef { start: DVec2::ZERO, end: DVec2::new(7.2, 0.0), base: 0.0, height: 2.7, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: vec![window], breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let frame = generic.typed_from(&bim_library::Library::starter(), "system.timber-frame-140").unwrap();
    app.add_element("Frame", None, Shape::System(frame)).unwrap();
    app.select_modelled(ElementId(1));
    app
}

fn frame(app: &App) -> bim_core::SystemDef {
    let Shape::System(s) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    s
}

#[test]
fn a_member_shows_its_ends_and_its_length() {
    let mut app = App::default();
    app.new_model("Level 0");
    let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 1.0, 2.8), end: DVec3::new(3.0, 5.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
    let id = app.add_element("Beam", None, beam).unwrap();
    app.select_modelled(id);
    let rows = app.member_rows(app.defined().unwrap(), openaec_ui::Language::English);
    assert_eq!(rows, [("Start".to_string(), "0.000; 1.000; 2.800".to_string()), ("End".to_string(), "3.000; 5.000; 2.800".to_string()), ("Length".to_string(), "5.000 m".to_string())]);
    // a wall has none
    let wall = wall_selected();
    assert!(wall.member_rows(wall.defined().unwrap(), openaec_ui::Language::English).is_empty());
}

#[test]
fn every_value_a_shape_shows_can_be_set_back() {
    use ElementField as F;
    let shapes = [
        Shape::Point(PointDef { at: DVec3::new(1.0, 2.0, 0.5), rotation: 0.3, size: DVec3::ONE, opening: None, mirrored: false, role: Default::default() }),
        Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(4.0, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.1, role: Default::default() }),
        Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(4.0, 0.0, 0.0), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0, role: Default::default() }),
        wall_selected().modeller.model.get(ElementId(1)).unwrap().shape.clone(),
    ];
    for shape in shapes {
        for f in [F::Height, F::Thickness, F::Base, F::Width, F::Depth, F::Diameter, F::Turn, F::SpacingAlong, F::SpacingUp, F::Fall] {
            if let Some(v) = value(&shape, f) {
                let back = with_value(&shape, f, v).unwrap();
                assert!((value(&back, f).unwrap() - v).abs() < 1e-12, "{f:?}");
            }
        }
    }
}

#[test]
fn a_rectangle_sketched_in_a_floor_of_slabs_is_an_opening_trimmed_as_its_type_says() {
    use suite_modeller::sketch::{Segment, SketchError};
    for (of, trimmed) in [("system.hollow-core-200", true), ("system.wide-slab-200", false)] {
        let mut app = App::default();
        app.new_model("Level 0");
        let generic = bim_core::SystemDef { grid: None, start: DVec2::ZERO, end: DVec2::new(4.8, 0.0), base: 3.0, height: 6.0, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
        let floor = generic.laid(app.library.system_type(of).unwrap()).unwrap();
        let id = app.add_element("Floor", None, Shape::System(floor)).unwrap();
        let volume = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let whole = volume(&app);
        // a stair hole of 1.0 by 2.4 drawn in its sketch
        app.open_sketch(id);
        let p = DVec2::new;
        let rectangle = |a: DVec2, b: DVec2| [Segment::line(a, p(b.x, a.y)), Segment::line(p(b.x, a.y), b), Segment::line(b, p(a.x, b.y)), Segment::line(p(a.x, b.y), a)];
        app.modeller.sketch.as_mut().unwrap().segments.extend(rectangle(p(1.5, 2.0), p(2.5, 4.4)));
        app.finish_sketch();
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{of}: {:?}", app.modeller.refusal);
        let Shape::System(s) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!("a system") };
        assert_eq!(s.openings.len(), 1, "{of}");
        let o = s.openings[0];
        assert!((o.along - 1.5).abs() < 1e-6 && (o.sill - 2.0).abs() < 1e-6 && (o.width - 1.0).abs() < 1e-6 && (o.height - 2.4).abs() < 1e-6, "{of}: {o:?}");
        assert!(volume(&app) < whole - 0.5 * 1.0 * 2.4 * 0.05, "{of}");
        // hollow-core slabs hang in steel trimmers beside it; a wide-slab floor is cut
        assert_eq!(app.modeller.model.evaluate(id).unwrap().iter().any(|p| p.material.as_deref() == Some("steel")), trimmed, "{of}");
        // opened again it is there as four lines more, and removed it is gone
        app.open_sketch(id);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 8, "{of}");
        app.modeller.sketch.as_mut().unwrap().segments.truncate(4);
        app.finish_sketch();
        assert!((volume(&app) - whole).abs() < 1e-6, "{of}");
        // a loop askew is told
        app.open_sketch(id);
        app.modeller.sketch.as_mut().unwrap().segments.extend([Segment::line(p(1.0, 1.0), p(2.0, 1.0)), Segment::line(p(2.0, 1.0), p(1.5, 2.0)), Segment::line(p(1.5, 2.0), p(1.0, 1.0))]);
        app.finish_sketch();
        assert_eq!(app.modeller.sketch.as_ref().unwrap().error, Some(SketchError::OpeningNotAlong), "{of}");
    }
}
