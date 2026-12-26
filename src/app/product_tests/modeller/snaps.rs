#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::snaps::*;
use crate::app::App;





use glam::DVec3;

#[test]
fn a_floor_plan_looks_straight_down_even_when_empty_and_does_not_turn_and_the_origin_snaps() {
    let mut app = App::default();
    app.modeller.in_modeller = true;
    app.new_model("Level 0");
    // a floor plan of its level, opened: from above, flat, also with nothing in it yet
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).expect("a plan");
    let _ = app.update(crate::app::Message::OpenPlan(plan.into()));
    app.finish_animation();
    assert!(app.camera.ortho, "a plan is flat");
    assert!(app.camera.pitch.to_degrees() > 89.0, "from above: {}", app.camera.pitch.to_degrees());
    assert!(app.fixed_view());
    // a drag that would turn it moves it instead
    let (yaw, pitch, target) = (app.camera.yaw, app.camera.pitch, app.camera.target);
    app.orbit_drag(40.0, 25.0);
    assert_eq!((app.camera.yaw, app.camera.pitch), (yaw, pitch));
    assert_ne!(app.camera.target, target);
    // nor do the views of the cube (keys 1 to 7, Home) turn it
    for preset in [crate::viewport::camera::ViewPreset::Right, crate::viewport::camera::ViewPreset::Iso] {
        let _ = app.update(crate::app::Message::Preset(preset));
        app.finish_animation();
        assert_eq!((app.camera.yaw, app.camera.pitch), (yaw, pitch), "{preset:?}");
    }
    // the Grid tool lands on the origin from near it
    app.toggle_grid_tool();
    let (w, h) = (800.0, 600.0);
    let near = DVec3::new(0.04, -0.03, 0.0);
    let (x, y) = app.on_screen(near, w, h).unwrap();
    assert_eq!(app.snapped_as(near, x, y, w, h), (DVec3::ZERO, Some(Snap::Grid)));
}
