#![allow(dead_code)]
use suite_library::explorer_tab::*;
use crate::app::{App, Message};
use iced::{Color};


fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
    crate::app::test_ui(app, iced::Size::new(1400.0, 900.0))
}

fn click(app: &mut App, label: &str) {
    let mut ui = simulator(app);
    ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
    let messages: Vec<Message> = ui.into_messages().collect();
    for m in messages {
        let _ = app.update(m);
    }
}

#[test]
fn the_library_tab_lists_the_starter_library_and_draws_a_picked_type() {
    let mut app = App::default();
    click(&mut app, "Library");
    assert_eq!(app.explorer_tab, crate::app::ExplorerTab::Library);
    click(&mut app, "Walls");
    click(&mut app, "Brickwork-air cavity-PIR insulation-sand-lime brick 360");
    assert_eq!(app.library_view.picked, Some(Pick::BuildUp("wall.cavity-pir-360".into())));
    // its layers are listed under it
    {
        let mut ui = simulator(&app);
        assert!(ui.find("PIR insulation").is_ok());
        assert!(ui.find("Exterior side up").is_ok());
    }
    // the walls closed again, so the steel table is in view
    click(&mut app, "Walls");
    click(&mut app, "Steel profiles");
    click(&mut app, "HEA");
    click(&mut app, "HEA 200");
    assert_eq!(app.library_view.picked, Some(Pick::Steel("HEA 200".into())));
    let mut ui = simulator(&app);
    assert!(ui.find("A 53.8 cm² · Iy 3692 cm⁴ · Iz 1336 cm⁴").is_ok());
}

#[test]
fn the_library_tab_lists_the_system_types_and_draws_one() {
    let mut app = App::default();
    click(&mut app, "Library");
    click(&mut app, "Systems");
    click(&mut app, "Masonry");
    click(&mut app, "Brickwork 100 220×62.5 stretcher bond");
    assert_eq!(app.library_view.picked, Some(Pick::System("system.masonry-waal-stretcher".into())));
    let mut ui = simulator(&app);
    assert!(ui.find("Joints: mortar 10×90").is_ok());
    assert!(ui.find("Panels: brickwork 100").is_ok());
    // its face as the kernel makes it: six bays, eight courses, each shifted course with half
    // a brick at either end
    let face = elevation(app.library.system_type("system.masonry-waal-stretcher").unwrap(), &app.library, Color::BLACK);
    let bricks = face.rects.iter().filter(|(_, c)| *c == [205, 140, 115]).count();
    assert_eq!(bricks, 4 * 6 + 4 * 7);
    // a timber frame's section from the exterior in: the breather membrane, the frame, plywood,
    // the vapour control layer, the service zone, gypsum board
    let frame = app.library.system_type("system.timber-frame-140").unwrap().clone();
    let section = system_section(&frame, &app.library, Color::BLACK);
    let thick: Vec<String> = section.bands.iter().map(|b| format!("{:.4}", b.0)).collect();
    assert_eq!(thick, ["0.0005", "0.1400", "0.0180", "0.0002", "0.0450", "0.0125"]);
    drop(ui);
    click(&mut app, "Timber frames");
    click(&mut app, "Timber frame 38×140 c/c 600");
    let mut ui = simulator(&app);
    assert!(ui.find("Bottom plates 1 · top plates 1 · header 200 mm").is_ok() && ui.find("Prefab units up to 3300 mm").is_ok());
    // its face: the plates through, studs between them
    let face = elevation(&frame, &app.library, Color::BLACK);
    let timber = face.rects.iter().filter(|(_, c)| *c == [205, 165, 115]).map(|(r, _)| r[2] - r[0]).fold(0.0, f64::max);
    assert!((timber - face.size[0]).abs() < 1e-9, "a plate as long as the face");
    // a window in the middle, framed: its header 200 high over the window and its trimmers,
    // nothing in the window itself
    let header = face.rects.iter().find(|(r, _)| (r[3] - r[1] - 0.2).abs() < 1e-9).map(|(r, _)| *r).expect("a header");
    assert!((header[1] - 2.1).abs() < 1e-9 && (header[2] - header[0] - (1.2 + 2.0 * 0.038)).abs() < 1e-9, "{header:?}");
    let middle = (face.size[0] / 2.0, 1.5);
    assert!(face.rects.iter().all(|(r, _)| !(r[0] < middle.0 && middle.0 < r[2] && r[1] < middle.1 && middle.1 < r[3])));
}
