#![allow(dead_code)]
use suite_library::online::*;
use crate::app::{App};
use bim_library::lod::Lod;
use bim_library::remote::{Index};
use openaec_ui::Language;


use bim_library::object::{ObjectGroup, ObjectType};

use bim_library::{Library, Names};

/// A place with one library of two objects: its index and its file, as they would be fetched.
fn place() -> (String, String) {
    let mut library = Library { codes: bim_library::nlsfb::starter(), ..Library::default() };
    for (id, name) in [("nl.luminaire.led-panel-595-595", "LED panel 595 × 595"), ("nl.luminaire.recessed-spot-85", "recessed spot Ø85")] {
        let mut object = ObjectType::new(id, ObjectGroup::Luminaire, Names::same(name), [0.595, 0.595, 0.04]);
        object.lod = Lod::L300;
        library.add_object_type(object).unwrap();
    }
    let entry = bim_library::remote::entry(&library, "nl-objects-electrical", "ifcx/nl-objects-electrical.ifcx", Names::new("objecten elektra", "electrical objects", "x", "y"), "Luminaires.", "test");
    let index = Index { name: "Test library".into(), libraries: vec![entry] };
    (serde_json::to_string(&index).unwrap(), serde_json::to_string(&bim_library::ifcx::file(&library, "x.ifcx", "test", "2026-11-19T00:00:00Z")).unwrap())
}

#[test]
fn a_library_of_the_index_is_added_to_the_project() {
    let (index, file) = place();
    let mut app = App::default();
    assert_eq!(app.online_tiles(app.theme.palette(), Language::English).len(), 1, "before the index: the tile that fetches it");
    // the index came back: its library shows, with what it holds
    let _ = app.online_update(OnlineMessage::Index(Ok(index)));
    let entry = app.online.index.as_ref().unwrap().entry("nl-objects-electrical").unwrap().clone();
    assert_eq!((holds(&entry, Language::English), levels(&entry)), ("objects 2".to_string(), "LOD 300: 2".to_string()));
    assert_eq!(app.online_tiles(app.theme.palette(), Language::English).len(), 2);
    let _ = app.online_update(OnlineMessage::Pick("nl-objects-electrical".into()));
    // its file came back: what the project lacks is added, once
    let before = app.library.object_types.len();
    let _ = app.online_update(OnlineMessage::Library("nl-objects-electrical".into(), Ok(file.clone())));
    assert_eq!((app.library.object_types.len(), app.online.added.clone()), (before + 2, Some(("nl-objects-electrical".to_string(), 2))));
    let _ = app.online_update(OnlineMessage::Library("nl-objects-electrical".into(), Ok(file)));
    assert_eq!((app.library.object_types.len(), app.online.added.clone().map(|a| a.1)), (before + 2, Some(0)));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.online_pane(app.theme.palette(), Language::English));
    assert!(pane.find("Test library").is_ok() && pane.find("electrical objects").is_ok() && pane.find("LOD 300: 2").is_ok() && pane.find("Add to the project").is_ok());
}

#[test]
fn what_does_not_come_back_or_is_no_library_is_said() {
    let mut app = App::default();
    let _ = app.online_update(OnlineMessage::Index(Err("no network".into())));
    assert_eq!((app.online.index.is_none(), app.online.failed.as_deref(), app.online.busy), (true, Some("no network"), false));
    let _ = app.online_update(OnlineMessage::Index(Ok("{\"libraries\": [{\"key\": \"a\", \"file\": \"../a.ifcx\", \"names\": {\"nl\": \"a\", \"en\": \"a\", \"de\": \"a\", \"fr\": \"a\"}, \"counts\": {}}]}".into())));
    assert!(app.online.index.is_none() && app.online.failed.is_some(), "an index that names a file outside its place is refused");
    let objects = app.library.object_types.len();
    let _ = app.online_update(OnlineMessage::Library("a".into(), Ok("not a library".into())));
    assert_eq!((app.library.object_types.len(), app.online.failed.is_some()), (objects, true));
    // a library the index does not have is not fetched
    let _ = app.online_update(OnlineMessage::Take("none".into()));
    assert!(!app.online.busy);
    assert_eq!(address("https://example.org/lib/", "ifcx/a.ifcx"), "https://example.org/lib/ifcx/a.ifcx");
    assert_eq!(fetch("http://example.org/index.json"), Err("only https addresses are fetched".into()));
}
