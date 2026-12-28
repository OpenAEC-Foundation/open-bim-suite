//! The project's zero level against NAP: typed in the Levels tab, shown on the levels and on
//! the level marks of a section, and kept in the saved file.
use crate::app::ext::*;
use crate::app::{App, ExplorerTab, Message};
use crate::loaders::{load_with, Progress, Source};
use crate::model::{Layer, Model};
use bim_core::LevelBasis;
use openaec_ui::Language;
use std::path::PathBuf;
use std::sync::Arc;

/// A triangle on two levels: ground at 0 and a first floor at 3 m above the project zero.
fn two_levels() -> Arc<Model> {
    let layer = Layer { name: "Slab".into(), color: [0.8, 0.8, 0.8], positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], indices: vec![0, 1, 2], ..Layer::default() };
    let mut model = Model::new(PathBuf::from("peil.rvt"), "Revit", vec![layer]);
    model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
    Arc::new(model)
}

fn shows(app: &App, text: &str) -> bool {
    iced_test::simulator(app.explorer_body(crate::theme::ThemeKind::Light.palette(), Language::English)).find(text).is_ok()
}

fn send(app: &mut App, message: Message) {
    let _ = app.update(message);
}

#[test]
fn the_levels_and_the_level_marks_show_their_height_against_nap_and_it_is_kept_in_the_file() {
    let mut app = App::default();
    app.set_model(two_levels());
    send(&mut app, Message::ExplorerTab(ExplorerTab::Levels));
    assert!(shows(&app, "+3.000 m") && shows(&app, "Zero level above NAP (m)"), "relative to the zero until it is told otherwise");

    // the zero lies 1.25 m above NAP; typed with a decimal comma, a half-typed number waits
    send(&mut app, Message::ReferenceHeight("1,25".into()));
    assert_eq!(app.document.reference_height(), Some(1.25));
    send(&mut app, Message::ReferenceHeight("1,2x".into()));
    assert_eq!(app.document.reference_height(), Some(1.25), "not a number: the height stays");
    send(&mut app, Message::ReferenceHeight("1,25".into()));
    send(&mut app, Message::LevelBasis(LevelBasis::Nap));
    assert!(shows(&app, "NAP +4.250 m") && shows(&app, "NAP +1.250 m"));
    send(&mut app, Message::LevelBasis(LevelBasis::Both));
    assert!(shows(&app, "+3.000 = NAP +4.250 m") && shows(&app, "+0.000 = NAP +1.250 m"));

    // a level mark in a section says both
    let section: Arc<str> = app.document.add_section("Section A", [0.0, 0.0], [8.0, 0.0], 6.0).unwrap().into();
    send(&mut app, Message::AddLevelMark(section.clone(), [1.0, 2.7]));
    assert_eq!(app.document.view_notes(&section).unwrap()[0].text, "+2.700 = NAP +3.950");

    // saved and opened again: the height, the basis and the mark are as they were
    let model = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&model, &app.document_now(), "peil.ifcx").unwrap();
    let loaded = load_with(&Source::Bytes { name: "peil.ifcx".into(), data: Arc::new(bytes) }, &Progress::default()).unwrap();
    let mut back = App::default();
    back.set_model(Arc::new(loaded));
    send(&mut back, Message::ExplorerTab(ExplorerTab::Levels));
    assert_eq!((back.document.reference_height(), back.document.level_basis()), (Some(1.25), LevelBasis::Both));
    assert_eq!(back.document.view_notes(&section).unwrap()[0].text, "+2.700 = NAP +3.950");
    assert!(shows(&back, "+3.000 = NAP +4.250 m"));

    // a height typed is taken back as one step, with what the level mark says
    for typed in ["2", "2,", "2,5"] {
        send(&mut back, Message::ReferenceHeight(typed.into()));
    }
    assert_eq!(back.document.view_notes(&section).unwrap()[0].text, "+2.700 = NAP +5.200");
    back.undo_step();
    assert_eq!(back.document.reference_height(), Some(1.25));
    assert_eq!(back.document.view_notes(&section).unwrap()[0].text, "+2.700 = NAP +3.950");
    assert!(shows(&back, "+3.000 = NAP +4.250 m"));

    // emptied, the project says no height: levels are shown against the zero again
    send(&mut back, Message::ReferenceHeight(String::new()));
    assert_eq!(back.document.reference_height(), None);
    assert!(shows(&back, "+3.000 m"));
    assert_eq!(back.document.view_notes(&section).unwrap()[0].text, "+2.700");
}
