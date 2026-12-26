#![allow(dead_code)]
use suite_modeller::take_over::*;
use crate::app::ext::*;
use crate::app::{App};
use crate::model::Model;
use crate::selection::Pickable;
use std::sync::Arc;





use glam::Vec3;

use iced::Color;


/// The app with the house open, seen from the top (10 px per metre, the origin in the middle
/// of 1000 × 800), in the Modeller.
fn opened() -> App {
    let mut app = App::default();
    app.set_model(house());
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app.modeller.in_modeller = true;
    app
}

fn select(app: &mut App, id: u64) {
    app.click(Some(Pickable::Element(id)), false);
}

/// A file with a concrete beam (21) along x, a column (22) and a floor (23).
fn frame() -> Arc<Model> {
    let with = |mut layer: crate::model::Layer, props: &str| {
        let id = layer.elements[0].0;
        layer.name = "Structure".into();
        layer.props = vec![(id, props.into())];
        layer
    };
    let layers = vec![
        with(boxed(21, [0.0, 5.0, 2.5], [6.0, 5.3, 3.0]), r#"{"IfcType":"IfcBeam","type":"Concrete beam 300x500"}"#),
        with(boxed(22, [10.0, 0.0, 0.0], [10.4, 0.4, 3.0]), r#"{"IfcType":"IfcColumn","type":"Column 400x400"}"#),
        with(boxed(23, [0.0, 0.0, -0.2], [6.0, 4.0, 0.0]), r#"{"IfcType":"IfcSlab","type":"Floor 200"}"#),
    ];
    let mut model = Model::new(std::path::PathBuf::from("C:/work/frame.ifc"), "IFC", layers);
    model.project.levels = vec![("Level 0".into(), 0.0)];
    Arc::new(model)
}

#[test]
fn a_wall_of_the_file_has_grips_in_the_modeller_only_on_the_middle_of_its_mesh() {
    let mut app = opened();
    app.modeller.in_modeller = false;
    select(&mut app, 7);
    assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "not in the Viewer");
    app.modeller.in_modeller = true;
    let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
    // the location line is the outer face: the axis lies on the mesh's middle, 0.15 m in
    assert_eq!(grips.points, vec![Vec3::new(0.0, 0.15, 0.0), Vec3::new(6.0, 0.15, 0.0), Vec3::new(3.0, 0.15, 0.0)]);
    select(&mut app, 8);
    assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "a wall without a definition stays a mesh");
}
