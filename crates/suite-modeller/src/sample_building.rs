//! A small building to draw as a sample: outer walls of several layers, an inner wall with a
//! door, a window front and back, a floor, a flat roof, a column under a steel beam, and a duct
//! and a radiator of its services. The Library draws it as a view template says, so what a rule
//! does is seen at once.

use bim_core::{BuildUpDef, Element, LinearDef, LinearRole, OpeningKind, PlanarDef, PointDef, PointRole, ProfileDef, Shape, SlabRole};
use bim_core::element::PlanarForm;
use bim_library::annotate::DrawingSet;
use bim_library::drawing::{Discipline, Standard, View};
use bim_library::{Library, Role};
use crate::app::App;
use crate::document::{AnnotateMode, PlanKind, SectionKind};
use crate::drawing2d::{self, Drawing2d};
use crate::{LabelsExt, ModellerExt};
use glam::{DVec2, DVec3};

/// How long and deep it is, along the axes of its outer walls (metres).
pub const SIZE: (f64, f64) = (8.0, 5.0);

/// How high its walls stand.
const HEIGHT: f64 = 2.8;

/// The elements of the sample building, of the types in `library`.
pub fn sample_elements(library: &Library) -> bim_core::Model {
    let mut model = bim_core::Model::default();
    let grid = model.grid;
    // the build-up that shows most: the one of most layers
    let layered = |role: Role| library.buildups.iter().filter(|b| b.role == role).max_by_key(|b| b.layers.len()).and_then(|b| BuildUpDef::from_library(library, &b.id));
    let one = |role: Role| library.buildups.iter().filter(|b| b.role == role && b.layers.len() == 1).max_by(|a, b| a.thickness().total_cmp(&b.thickness())).and_then(|b| BuildUpDef::from_library(library, &b.id));
    let mut put = |name: &str, shape: Shape| {
        // (what the model refuses is simply not in the sample)
        let _ = model.add(Element::in_project(&grid, name, None, shape));
    };
    let wall = |a: DVec2, b: DVec2, thickness: f64, of: Option<BuildUpDef>| {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: 0.0, height: HEIGHT }, thickness, openings: Vec::new(), build_up: None }.with_build_up(of))
    };
    let (x, y) = SIZE;
    let corners = [DVec2::ZERO, DVec2::new(x, 0.0), DVec2::new(x, y), DVec2::new(0.0, y)];
    for k in 0..4 {
        put("Outer wall", wall(corners[k], corners[(k + 1) % 4], 0.3, layered(Role::Wall)));
    }
    put("Inner wall", wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, y), 0.1, None));
    let slab = |top: f64, thickness: f64, role: SlabRole, of: Option<BuildUpDef>| {
        let outline = vec![DVec2::new(-0.1, -0.1), DVec2::new(x + 0.1, -0.1), DVec2::new(x + 0.1, y + 0.1), DVec2::new(-0.1, y + 0.1)];
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role, slope: None };
        Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None }.with_build_up(of))
    };
    put("Floor", slab(0.0, 0.2, SlabRole::Floor, one(Role::Floor)));
    let roof = one(Role::Roof).or_else(|| one(Role::Floor));
    let thick = roof.as_ref().map_or(0.2, BuildUpDef::thickness);
    put("Roof", slab(HEIGHT + thick, thick, SlabRole::Roof, roof));
    let stands = |at: DVec3, turn: f64, size: DVec3, opening: Option<OpeningKind>, role: PointRole| Shape::Point(PointDef { at, rotation: turn, size, opening, mirrored: false, role });
    let quarter = std::f64::consts::FRAC_PI_2;
    put("Door", stands(DVec3::new(5.0, 1.1, 0.0), quarter, DVec3::new(0.93, 0.1, 2.3), Some(OpeningKind::Door), PointRole::Object));
    for (at, across) in [(1.8, 0.0), (6.5, 0.0), (1.8, y), (6.5, y)] {
        put("Window", stands(DVec3::new(at, across, 0.9), 0.0, DVec3::new(1.4, 0.1, 1.4), Some(OpeningKind::Window), PointRole::Object));
    }
    let run = |from: DVec3, to: DVec3, profile: ProfileDef, role: LinearRole| Shape::Linear(LinearDef { start: from, end: to, profile, roll: 0.0, role });
    let beam = ProfileDef::steel("HEA 200").unwrap_or(ProfileDef::Rectangle { width: 0.2, height: 0.19 });
    let under = HEIGHT - 0.19;
    put("Column", run(DVec3::new(2.6, 3.4, 0.0), DVec3::new(2.6, 3.4, under), ProfileDef::Rectangle { width: 0.3, height: 0.3 }, LinearRole::Member));
    put("Beam", run(DVec3::new(0.2, 3.4, HEIGHT - 0.095), DVec3::new(4.9, 3.4, HEIGHT - 0.095), beam, LinearRole::Member));
    put("Duct", run(DVec3::new(6.5, 0.4, 2.4), DVec3::new(6.5, 4.6, 2.4), ProfileDef::Rectangle { width: 0.4, height: 0.2 }, LinearRole::Duct));
    put("Radiator", stands(DVec3::new(1.8, 4.7, 0.1), 0.0, DVec3::new(1.2, 0.1, 0.6), None, PointRole::Radiator));
    model
}

/// The sample building as the drawings take a model.
pub fn sample_building(library: &Library) -> crate::model::Model {
    let mut built = crate::viewer_model(&sample_elements(library), &[], library);
    // no plan marks its doors and windows with signs: they are drawn as they stand
    built.project.symbolised = Default::default();
    built
}

/// The sample building between grid lines, drawn as the kind of drawing of `set` by `standard`
/// and annotated by its rules: what a view that follows the set gets, by the same way.
pub fn annotated(standard: &Standard, set: &DrawingSet) -> Option<Drawing2d> {
    let mut app = App::default();
    app.library = Library::starter();
    app.library.drawing_sets = vec![set.clone()];
    app.standard = standard.clone();
    app.new_model("0");
    let mut model = sample_elements(&app.library);
    let (x, y) = SIZE;
    let past = 1.2;
    for at in [0.0, 5.0, x] {
        // (a line the model refuses is simply not in the sample)
        let _ = model.add_grid(DVec2::new(at, -past), DVec2::new(at, y + past));
    }
    for at in [0.0, y] {
        let _ = model.add_grid(DVec2::new(-past, at), DVec2::new(x + past, at));
    }
    app.modeller.model = model;
    app.show_modelled();
    let kind = app.standard.kind(&set.kind);
    let scale = set.scale.or_else(|| kind?.scales.first().copied()).unwrap_or(100);
    let look = kind.map_or(if set.kind == "section" { View::Section } else { View::Plan }, |kind| kind.view);
    let key = kind.map(|kind| kind.key.clone());
    let level = app.document.levels().first()?.path.clone();
    let view = match look {
        View::Section => app.document.add_section("A", [-1.0, 2.0], [x + 1.0, 2.0], 10.0),
        View::Elevation => app.document.add_section_of(SectionKind::Elevation, "A", [-1.0, -2.0], [x + 1.0, -2.0], 10.0),
        View::CeilingPlan => app.document.add_plan_of(&level, PlanKind::Ceiling, "A"),
        View::Plan | View::Model => {
            let structural = kind_is_structural(&app, &set.kind);
            app.document.add_plan_of(&level, if structural { PlanKind::Structural } else { PlanKind::Floor }, "A")
        }
    }?;
    app.document.set_view_drawing(&view, key);
    app.document.set_view_scale(&view, f64::from(scale));
    app.follow_drawing_set(&view, Some(&set.key), AnnotateMode::Manual);
    app.cut_view(&view);
    let (rules, datums) = (app.view_rules(&view), app.view_datums(&view));
    drawing2d::view_drawing_with(&app.document, &view, app.cuts.get(&view)?, &rules, &datums)
}

/// Whether the kind of drawing `key` is one of the structure.
fn kind_is_structural(app: &App, key: &str) -> bool {
    app.standard.kind(key).is_some_and(|kind| kind.discipline == Discipline::Structure)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_building_has_every_element_it_is_made_of() {
        let library = Library::starter();
        let model = sample_elements(&library);
        let count = |class: &str| model.iter().filter(|e| e.class() == class).count();
        assert_eq!((count("IfcWall"), count("IfcDoor"), count("IfcWindow")), (5, 1, 4));
        assert_eq!(model.iter().count(), 16, "nothing was refused");
        // the outer walls show their layers
        assert!(model.iter().any(|e| matches!(&e.shape, Shape::Planar(p) if p.build_up.as_ref().is_some_and(|b| b.layers.len() > 1))));
        let built = sample_building(&library);
        assert!(built.layers.iter().any(|l| l.name.contains("IfcDuctSegment")), "{:?}", built.layers.iter().map(|l| &l.name).collect::<Vec<_>>());
    }
}
