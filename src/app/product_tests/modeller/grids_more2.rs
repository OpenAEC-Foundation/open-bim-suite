#![allow(dead_code)]
use suite_modeller::*;
use super::modeller_lib::*;
use glam::{DVec2};





pub fn names(app: &crate::app::App) -> Vec<String> {
    app.model.as_ref().unwrap().project.grids.iter().map(|g| g.name.clone()).collect()
}

/// Three vertical grid lines at x = 2, 5 and 8, from y = -1 up to 8, 4 and 8.
pub fn three_grid_lines() -> crate::app::App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    for (x, top) in [(2.0, 8.0), (5.0, 4.0), (8.0, 8.0)] {
        app.add_grid_line(DVec2::new(x, -1.0), DVec2::new(x, top)).unwrap();
    }
    app
}

/// Where the bubble at the end `end` (0 or 1) of modelled grid line `index` is on screen.
pub fn bubble(app: &crate::app::App, index: usize, end: usize) -> (f32, f32) {
    let (w, h) = app.viewport_size;
    let shown = app.shown_grid(index).unwrap();
    let view_proj = app.camera.view_proj(w / h);
    let datum = app.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown)).unwrap();
    let c = crate::annotations::bubble_centres(&view_proj, (w, h), &datum.line).unwrap()[end];
    (c.x, c.y)
}

#[test]
fn the_grid_lines_of_a_project_come_back_when_it_is_opened_again() {
    use std::sync::Arc;
    let mut app = modelling();
    app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
    app.add_grid_line(DVec2::new(-1.0, 3.25), DVec2::new(9.0, 3.25)).unwrap();
    let written = app.modeller.model.grids().to_vec();
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document, "house.ifcx").expect("IFCX");
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("openaec::grid") && text.contains("IfcGridAxis"));
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
    let mut back = crate::app::App::default();
    back.set_model(Arc::new(loaded));
    assert_eq!(back.modeller.model.grids(), written, "every grid line comes back");
    // shown once, and the project's own: the next one takes the next name
    assert_eq!(names(&back), ["1", "A"]);
    back.add_grid_line(DVec2::new(6.0, -1.0), DVec2::new(6.0, 8.0)).unwrap();
    assert_eq!(names(&back), ["1", "A", "2"]);
}
