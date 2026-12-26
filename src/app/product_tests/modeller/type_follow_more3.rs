#![allow(dead_code)]
use suite_modeller::type_follow::*;
use crate::app::ext::*;
use crate::app::App;
use bim_core::{BuildUpDef, ElementId, LinearDef, ProfileDef, Shape};


use bim_core::element::PlanarForm;

use bim_core::{PlanarDef};


use glam::{DVec2, DVec3};

fn wall(app: &App, x: f64, build_up: &str) -> Shape {
    let form = PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 };
    Shape::Planar(PlanarDef { form, thickness: 0.1, openings: Vec::new(), build_up: None }.with_build_up(BuildUpDef::from_library(&app.library, build_up)))
}

fn column(app: &App, x: f64, id: &str) -> Shape {
    let profile = linear_profile(&app.library, id).expect("a linear type of the library");
    Shape::Linear(LinearDef { start: DVec3::new(x, 10.0, 0.0), end: DVec3::new(x, 10.0, 3.0), profile, roll: 0.0, role: Default::default() })
}

fn thickness(app: &App, id: ElementId) -> f64 {
    match &app.modeller.model.get(id).unwrap().shape {
        Shape::Planar(p) => p.total_thickness(),
        _ => panic!("no wall"),
    }
}

fn profile(app: &App, id: ElementId) -> ProfileDef {
    match &app.modeller.model.get(id).unwrap().shape {
        Shape::Linear(l) => l.profile.clone(),
        _ => panic!("no column"),
    }
}

/// An app with a project of its own to model in.
fn project() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app
}

#[test]
fn a_layered_wall_is_cut_layer_by_layer_each_with_its_materials_hatch() {
    let mut app = project();
    let a = app.add_element("Wall", None, wall(&app, 0.0, "wall.cavity-pir-360")).unwrap();
    let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).expect("the model shows").model.clone();
    // a plan at 1 m: the brick, the insulation and the sand-lime brick are each a face (the
    // cavity is no solid), and each is hatched as its material
    let mut cut = crate::drawing::cut_at(&shown, crate::drawing::Shown::all(), 1.0);
    let of_wall: Vec<&crate::drawing::Fill> = cut.fills.iter().filter(|f| f.element == Some(a.0)).collect();
    assert_eq!(of_wall.len(), 3, "a face per solid layer");
    let material = |fill: &crate::drawing::Fill| shown.project.part_materials[fill.part.expect("a part") as usize].name.clone();
    let mut names: Vec<String> = of_wall.iter().map(|f| material(f)).collect();
    names.sort();
    assert_eq!(names, ["PIR insulation", "brickwork", "sand-lime brick"]);
    let pattern = |name: &str| crate::hatching::fill_pattern(&shown, of_wall.iter().find(|f| material(f) == name).unwrap(), bim_library::DrawingStandard::Nen47);
    // brickwork: the pairs of lines of its sign; PIR: the crossed lines of insulation in its own colour
    assert_eq!((pattern("brickwork").grids.len(), pattern("PIR insulation").grids.len(), pattern("PIR insulation").fill), (2, 2, Some([245, 235, 195])));
    assert_ne!(pattern("brickwork"), pattern("sand-lime brick"));
    // hatched, every face has lines
    crate::hatching::hatch(&mut cut, &shown, bim_library::DrawingStandard::Nen47, 50.0);
    assert!(cut.fills.iter().filter(|f| f.element == Some(a.0)).all(|f| !f.rows.is_empty() && f.look.is_some()));
    // a wall of one material is one face, as before
    let concrete = app.library.buildups.iter().find(|b| b.layers.len() == 1 && b.layers[0].material == "concrete" && b.role == bim_library::Role::Wall).unwrap().id.clone();
    let b = app.add_element("Wall", None, wall(&app, 5.0, &concrete)).unwrap();
    let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).unwrap().model.clone();
    let cut = crate::drawing::cut_at(&shown, crate::drawing::Shown::all(), 1.0);
    assert_eq!(cut.fills.iter().filter(|f| f.element == Some(b.0)).map(|f| f.part).collect::<Vec<_>>(), [None]);
}
