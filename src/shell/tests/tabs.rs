//! The start screen, the tabs of the main window and the projects open in them.

use super::*;

#[test]
fn start_screen_names_only_formats_this_build_opens() {
    let featured = ["IFC", "SketchUp", "glTF", "OBJ", "STL", "PLY"];
    assert_eq!(
        hint_text(Language::English, &featured, 29),
        "Open a file or drop it here: IFC, SketchUp, glTF, OBJ, STL, PLY or one of 29 other formats."
    );
    assert_eq!(
        hint_text(Language::Dutch, &featured, 29),
        "Open een bestand of sleep het hierheen: IFC, SketchUp, glTF, OBJ, STL, PLY of een van 29 andere formaten."
    );
    assert_eq!(hint_text(Language::English, &["IFC", "PLY"], 0), "Open a file or drop it here: IFC or PLY.");
    // from the registry: this build's featured formats, the desktop-only ones on the desktop alone
    let (names, others) = crate::loaders::featured_formats();
    let hint = formats_hint(Language::English);
    assert!(names.iter().all(|name| hint.contains(name)), "{hint}");
    assert!(hint.contains("IFC") && hint.contains(&format!("{others} other formats")), "{hint}");
    assert_eq!(hint.contains("Revit"), cfg!(not(target_arch = "wasm32")), "{hint}");
}

#[test]
fn status_bar_shows_the_desktop_app_message_in_the_chosen_language() {
    let mut studio = Studio::new(App::default());
    studio.app.status = Status::Error(crate::loaders::desktop_only_message("Revit", false));
    studio.prefs.language = Language::Dutch;
    assert_eq!(studio.status_text(), "Fout: Revit vereist de desktop-app");
    studio.prefs.language = Language::English;
    assert_eq!(studio.status_text(), "Error: Revit needs the desktop app");
    // short enough for one status-bar line on a phone (390 px), where one_line cuts the rest
    assert_eq!(one_line(&studio.status_text(), 390.0), studio.status_text());
    studio.app.status = Status::Error("Unsupported file type: .abc".into());
    assert_eq!(studio.status_text(), "Error: Unsupported file type: .abc");
}

/// A model of one triangle, opened from file `name`.
pub(super) fn triangle(name: &str) -> std::sync::Arc<crate::model::Model> {
    let layer = crate::model::Layer {
        name: "Walls".into(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        elements: vec![(1, 0, 3)],
        ..Default::default()
    };
    std::sync::Arc::new(crate::model::Model::new(PathBuf::from(name), "Revit", vec![layer]))
}

/// Sheets and views open as document tabs of the application's own window, beside the 3D
/// view's, on the desktop as in the browser.
#[test]
fn sheets_and_views_are_tabs_of_the_main_window() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.prefs.language = Language::English;
    let _ = studio.update(Msg::App(Message::Loaded(Ok(triangle("a.rvt")))));
    let _ = studio.update(Msg::App(Message::NewSheet("Sheet")));
    assert_eq!(studio.app.doc_tabs(), [DocTab::Model, DocTab::DocSheet(0)]);
    assert_eq!(studio.app.active_doc_tab(), 1);
    let names = accessibility(&studio).summary();
    assert!(names.iter().any(|n| n.contains("A01 Sheet")), "{names:?}");
}

#[test]
fn global_3d_button_returns_to_the_current_project_from_every_product() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::Loaded(Ok(triangle("project.ifc")))));
    let _ = studio.update(Msg::App(Message::NewSheet("Sheet")));
    for product in studio.products.clone() {
        let _ = studio.update(Msg::Product(product));
        let _ = studio.update(Msg::SelectTab(1));
        studio.backstage = true;
        studio.compact_panel = Some(Side::Left);
        let _ = studio.update(Msg::ShowModel3d);
        assert_eq!(studio.app.active_doc_tab(), 0, "{product:?}");
        assert!(studio.app.doc_tabs().contains(&DocTab::DocSheet(0)));
        assert!(!studio.backstage && studio.compact_panel.is_none());
        // the Modeller shows the 3D view itself and stays the product; the others hand over
        if product == Product::Modeller {
            assert_eq!(studio.product(), Product::Modeller);
            continue;
        }
        assert_eq!(studio.product(), Product::Viewer);
        let tabs = studio.app.doc_tabs();
        let _ = studio.update(Msg::App(Message::NewSheet("Forbidden")));
        assert_eq!(studio.app.doc_tabs(), tabs);
        assert!(!studio.command("model.edit").enabled);
    }
}

#[test]
fn every_file_opened_beside_a_model_gets_a_tab_of_its_own() {
    let mut studio = Studio::new(App::default());
    // the first file goes in the empty project
    let _ = studio.update(Msg::App(Message::Open(PathBuf::from("a.rvt"))));
    assert_eq!(studio.tabs.len(), 1);
    let a = studio.project;
    // two more dropped while it loads: each in a tab of its own, loading at the same time
    let _ = studio.update(Msg::App(Message::Open(PathBuf::from("b.ifc"))));
    let _ = studio.update(Msg::App(Message::Open(PathBuf::from("c.skp"))));
    assert_eq!(studio.tabs.len(), 3);
    let (b, c) = (studio.tabs[1], studio.tabs[2]);
    assert_eq!(studio.project, c, "the newest tab is shown");
    assert!(matches!(studio.app.status, Status::Loading { .. }));
    assert!(studio.parked.iter().all(|(_, app)| matches!(app.status, Status::Loading { .. })));
    // the loads end in any order, each in its own tab
    let _ = studio.update(Msg::Project(a, Message::Loaded(Ok(triangle("a.rvt")))));
    let _ = studio.update(Msg::Project(c, Message::Loaded(Ok(triangle("c.skp")))));
    assert_eq!(studio.app.model.as_ref().map(|m| m.file_name()).as_deref(), Some("c.skp"));
    let _ = studio.update(Msg::SelectProject(0));
    assert_eq!(studio.project, a);
    assert_eq!(studio.app.model.as_ref().map(|m| m.file_name()).as_deref(), Some("a.rvt"));
    assert!(matches!(studio.parked.iter().find(|(p, _)| *p == b).map(|(_, app)| &app.status), Some(Status::Loading { .. })));
    // the tabs carry the file names
    studio.prefs.language = Language::English;
    let names = accessibility(&studio).summary();
    assert!(["a.rvt", "b.ifc", "c.skp"].iter().all(|f| names.iter().any(|n| n.contains(f))), "{names:?}");
}

#[test]
fn one_open_model_has_its_tab_already() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    assert!(!studio.shows_project_tabs(), "no tab over the start page");
    let _ = studio.update(Msg::App(Message::Open(PathBuf::from("a.rvt"))));
    assert!(studio.shows_project_tabs(), "a tab while the file loads");
    let a = studio.project;
    let _ = studio.update(Msg::Project(a, Message::Loaded(Ok(triangle("a.rvt")))));
    let names = accessibility(&studio).summary();
    assert!(names.iter().any(|n| n.contains("a.rvt")), "{names:?}");
}

#[test]
fn a_dev_build_starts_in_english_even_with_saved_dutch_preferences() {
    let dir = std::env::temp_dir().join(format!("o3v-dev-language-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let prefs = dir.join("preferences.json");
    std::fs::write(&prefs, br#"{"language":"Dutch"}"#).unwrap();
    let start = || Studio::new(App::default()).with_settings_in(dir.clone());
    assert_eq!(start().prefs.language, Language::Dutch);
    let mut dev = start().with_dev_session(dir.join("session.txt"), None);
    assert_eq!(dev.prefs.language, Language::English);
    dev.set_look(None, Some(Language::Dutch));
    assert_eq!(dev.prefs.language, Language::Dutch);
    assert_eq!(start().with_dev_session(dir.join("session.txt"), None).prefs.language, Language::English);
    assert_eq!(Prefs::load(&prefs).language, Language::Dutch);
    std::fs::remove_file(prefs).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn a_dev_build_opens_the_projects_the_build_before_had_open() {
    let dir = std::env::temp_dir().join(format!("o3v-dev-session-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b, session) = (dir.join("a.rvt"), dir.join("b.ifc"), dir.join("session.txt"));
    for f in [&a, &b] {
        std::fs::write(f, b"").unwrap();
    }
    let _ = std::fs::remove_file(&session);
    let kept = || std::fs::read_to_string(&session).unwrap();
    // the build before: two files in tabs, the first one shown
    let mut before = Studio::new(App::default()).with_dev_session(session.clone(), None);
    let _ = before.update(Msg::App(Message::Open(a.clone())));
    let _ = before.update(Msg::App(Message::Open(b.clone())));
    assert_eq!(kept(), format!("tab 1\n{}\n{}\n", a.display(), b.display()));
    let _ = before.update(Msg::SelectProject(0));
    assert_eq!(kept(), format!("tab 0\n{}\n{}\n", a.display(), b.display()));
    // the next build opens them again, in that order, and shows the same tab
    let mut after = Studio::new(App::default()).with_dev_session(session.clone(), Some("dev".into()));
    assert_eq!(after.app.pending_open.as_ref(), Some(&a));
    let _ = after.update(Msg::App(Message::Open(a.clone())));
    assert_eq!(after.dev.as_ref().map(|d| d.to_open.clone()), Some(vec![b.clone()]));
    let _ = after.update(Msg::App(Message::Open(b.clone())));
    assert_eq!(after.tabs.len(), 2);
    assert_eq!(after.project, after.tabs[0], "the tab shown before");
    assert!(after.title().ends_with(" · dev"), "{}", after.title());
    // a closed tab leaves the session
    let _ = after.update(Msg::CloseProject(0));
    assert_eq!(kept(), format!("tab 0\n{}\n", b.display()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// File, New (Ctrl+N): an empty project with a first level, in the empty project shown, else
/// in a tab of its own beside the model.
#[test]
fn new_starts_an_empty_project_with_a_level_beside_the_model_open() {
    use iced::keyboard::{Key, Modifiers};
    let ctrl_n = Msg::Key(KeyPress { key: Key::Character("n".into()), modifiers: Modifiers::CTRL });
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    let _ = studio.update(ctrl_n.clone());
    assert!(studio.app.model.is_none(), "Viewer cannot create models");
    studio.set_product(Product::Modeller);
    let _ = studio.update(ctrl_n.clone());
    assert_eq!(studio.tabs.len(), 1, "in the empty project");
    let model = studio.app.model.clone().expect("an empty model");
    assert!(model.layers.is_empty());
    assert_eq!(studio.app.document.levels().iter().map(|l| (l.name.as_str(), l.elevation)).collect::<Vec<_>>(), [("Level 0", 0.0)]);
    // beside it, the next new project in a tab of its own, shown
    let first = studio.project;
    let _ = studio.update(ctrl_n);
    assert_eq!(studio.tabs.len(), 2);
    assert_ne!(studio.project, first);
    assert_ne!(studio.app.model.as_ref().map(|m| m.id), Some(model.id));
    assert_eq!(studio.app.document.levels().len(), 1);
    // the File page has it first, and the start page beside Open
    studio.backstage = true;
    let names = accessibility(&studio).summary();
    assert!(names.iter().any(|n| n.contains("New")), "{names:?}");
    let mut blank = Studio::new(App::default());
    blank.prefs.language = Language::English;
    let names = accessibility(&blank).summary();
    assert!(names.iter().any(|n| n.contains("New")) && names.iter().any(|n| n.contains("Open…")), "{names:?}");
}

#[test]
fn closing_a_tab_shows_its_neighbour_and_the_last_leaves_an_empty_project() {
    let mut studio = Studio::new(App::default());
    studio.app.set_model(triangle("a.rvt"));
    let _ = studio.update(Msg::App(Message::Open(PathBuf::from("b.ifc"))));
    let b = studio.project;
    let _ = studio.update(Msg::Project(b, Message::Loaded(Ok(triangle("b.ifc")))));
    let _ = studio.update(Msg::CloseProject(1));
    assert_eq!(studio.tabs.len(), 1);
    assert_eq!(studio.app.model.as_ref().map(|m| m.file_name()).as_deref(), Some("a.rvt"));
    // a load for the closed tab that still comes in goes nowhere
    let _ = studio.update(Msg::Project(b, Message::Loaded(Ok(triangle("b.ifc")))));
    assert_eq!(studio.app.model.as_ref().map(|m| m.file_name()).as_deref(), Some("a.rvt"));
    let _ = studio.update(Msg::CloseProject(0));
    assert_eq!(studio.tabs.len(), 1);
    assert!(studio.app.model.is_none(), "an empty project in its place");
}

#[test]
fn closing_a_project_stops_the_file_it_is_loading() {
    let mut studio = Studio::new(App::default());
    for beside in [true, false] {
        if beside {
            studio.app.set_model(triangle("a.rvt"));
        }
        let _ = studio.update(Msg::App(Message::Open(PathBuf::from("b.ifc"))));
        let Status::Loading { progress, .. } = &studio.app.status else { panic!("{:?}", studio.app.status) };
        let progress = progress.clone();
        let at = studio.tabs.iter().position(|t| *t == studio.project).unwrap();
        studio.close_project_now(at);
        assert!(progress.go_on().is_err() && !progress.answer(), "nothing comes of it any more");
        if beside {
            // the only project left, empty again
            studio.close_project_now(0);
        }
    }
}

#[test]
fn a_project_closed_lets_go_of_its_model_however_often_it_is_opened() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let mut gone: Vec<std::sync::Weak<crate::model::Model>> = Vec::new();
    // the only project first, then one beside another
    for beside in [false, false, false, true, true, true] {
        if beside && studio.tabs.len() == 1 {
            studio.app.set_model(triangle("stays.rvt"));
        }
        if beside {
            let _ = studio.update(Msg::App(Message::Open(PathBuf::from("house.rvt"))));
        }
        let model = crate::app::revit_house();
        gone.push(std::sync::Arc::downgrade(&model));
        let _ = studio.update(Msg::Project(studio.project, Message::Loaded(Ok(model))));
        assert_eq!(studio.tabs.len(), 1 + usize::from(beside));
        // what is worked out of it and kept: a plan with its cut, a selection and its data
        let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
        let _ = studio.update(Msg::App(Message::NewPlan(level)));
        studio.app.click(Some(crate::selection::Pickable::Element(7)), false);
        assert!(!studio.app.sel.is_empty());
        drop(iced_test::simulator(studio.view()));
        let at = studio.tabs.iter().position(|t| *t == studio.project).unwrap();
        studio.close_project_now(at);
        drop(iced_test::simulator(studio.view()));
        let held: Vec<usize> = gone.iter().map(std::sync::Weak::strong_count).collect();
        assert!(held.iter().all(|n| *n == 0), "what a closed project held is still there: {held:?}");
    }
}

#[test]
fn desktop_only_file_opens_a_dialog_with_the_download_link() {
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::App(Message::Loaded(Err(crate::loaders::desktop_only_message("Vertex BD", false)))));
    assert_eq!(studio.dialog, Some(Dialog::DesktopOnly("Vertex BD")));
    assert!(matches!(&studio.app.status, Status::Error(e) if e == "Vertex BD needs the desktop app"));
    // the dialog names the format and the button, in both languages, and is reachable by assistive tech
    assert!(desktop_only_text(Language::English, "Vertex BD").starts_with("Vertex BD files open only in the desktop app"));
    assert!(desktop_only_text(Language::Dutch, "Vertex BD").contains("Downloaden opent de releasepagina"));
    studio.prefs.language = Language::English;
    let names = accessibility(&studio).summary();
    assert!(names.iter().any(|n| n.ends_with(": Desktop app needed")) && names.iter().any(|n| n.ends_with(": Download")), "{names:?}");
    let _ = studio.update(Msg::Dialog(None));
    // any other load error leaves the dialog closed
    let _ = studio.update(Msg::App(Message::Loaded(Err("Unsupported file type: .abc".into()))));
    assert_eq!(studio.dialog, None);
}
