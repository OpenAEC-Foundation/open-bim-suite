#![allow(dead_code)]
use suite_modeller::spaces::*;
use crate::app::ext::*;
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use glam::{DVec2};


fn wall(a: (f64, f64), b: (f64, f64)) -> Bound {
    Bound { a: DVec2::new(a.0, a.1), b: DVec2::new(b.0, b.1), half: 0.1, reach: 0.1 }
}

fn areas(bounds: &[Bound]) -> Vec<f64> {
    let mut areas: Vec<f64> = regions(bounds).iter().map(|r| (signed_area(r) * 1e6).round() / 1e6).collect();
    areas.sort_by(f64::total_cmp);
    areas
}

#[test]
fn a_door_between_two_wall_ends_closes_the_room() {
    use suite_modeller::ModelTool;
    let mut app = App::default();
    app.new_model("Level 0");
    let level = app.work_plane().2;
    let wall = |a: (f64, f64), b: (f64, f64)| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    // four walls with a gap of a metre in the south one
    for (a, b) in [((0.0, 0.0), (2.0, 0.0)), ((3.0, 0.0), (6.0, 0.0)), ((6.0, 0.0), (6.0, 4.0)), ((6.0, 4.0), (0.0, 4.0)), ((0.0, 4.0), (0.0, 0.0))] {
        app.add_element("Wall", level.clone(), wall(a, b)).unwrap();
    }
    assert!(app.spaces().is_empty());
    app.set_model_tool(Some((ModelTool::Door, "Door")));
    app.place_message(suite_modeller::placement::PlaceMessage::Field(suite_modeller::placement::PlaceField::Width, "1.0".into()));
    app.place_opening_at(ModelTool::Door, 2.5, 0.0, 0.0, None);
    assert_eq!(app.spaces().len(), 1, "{:?}", app.modeller.refusal);
}
