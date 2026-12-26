#![allow(dead_code)]
use suite_modeller::placement::*;
use crate::app::ext::*;
use suite_modeller::ModelTool;
use crate::app::{App};
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use bim_core::ElementId;
use glam::{DVec2};
use openaec_ui::Language;



use glam::Vec3;

/// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
fn modelling() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app
}

fn wall(app: &App, id: u64) -> PlanarDef {
    let Shape::Planar(p) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    p
}

fn ends(p: &PlanarDef) -> (DVec2, DVec2, f64, f64) {
    let PlanarForm::Wall { start, end, base, height } = p.form else { panic!() };
    (start, end, base, height)
}

fn system(app: &App, id: u64) -> bim_core::SystemDef {
    let Shape::System(s) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    s
}

fn beam(app: &App) -> bim_core::LinearDef {
    let beam = app.modeller.model.iter().last().unwrap();
    let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
    l
}

#[test]
fn the_strip_shows_while_a_tool_is_on() {
    let mut app = modelling();
    assert!(app.placement_bar(crate::theme::ThemeKind::Light.palette(), Language::Dutch).is_none());
    for tool in ModelTool::ALL.into_iter().chain(ModelTool::OPENINGS).chain(ModelTool::LINEAR.map(|p| ModelTool::Linear(p.kind))) {
        app.set_model_tool(Some((tool, "E")));
        assert!(app.placement_bar(crate::theme::ThemeKind::Light.palette(), Language::Dutch).is_some(), "{tool:?}");
        assert!(!fields(tool, false, Language::Dutch).is_empty());
        app.set_model_tool(None);
    }
}
