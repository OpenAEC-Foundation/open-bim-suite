use crate::app::ext::*;
use super::*;
use super::update::url_opener;
use super::view::{desktop_only_text, formats_hint, hint_text, one_line};
use openaec_ui::design::a11y::Collect;
use openaec_ui::iced::advanced::layout::{self, Layout};
use openaec_ui::iced::advanced::widget::Tree;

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
fn triangle(name: &str) -> std::sync::Arc<crate::model::Model> {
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

fn accessibility(studio: &Studio) -> Collect {
    accessibility_at(studio, 1600.0)
}

fn accessibility_at(studio: &Studio, width: f32) -> Collect {
    let mut element = studio.view();
    let mut tree = Tree::new(&element);
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(fonts::BODY, iced::Pixels(12.0)));
    let limits = layout::Limits::new(iced::Size::ZERO, iced::Size::new(width, 900.0));
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let mut collect = Collect::default();
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut collect);
    collect
}

/// Renders the shell's screens to `target/shell-renders` for review:
/// `cargo test --release --lib shell -- --ignored`.
#[test]
#[ignore = "writes PNG files"]
fn export_renders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::Dutch;
    studio.prefs.recent = vec![PathBuf::from("C:/Projecten/Kade 12/kade12.ifc"), PathBuf::from("C:/Projecten/Snowdon/snowdon_arch_2025.rvt")];
    let shots: [(&str, ThemeId, bool, Option<Dialog>, SettingsPage); 6] = [
        ("leeg-light", ThemeId::Light, false, None, SettingsPage::General),
        ("leeg-dark", ThemeId::Dark, false, None, SettingsPage::General),
        ("leeg-blueprint", ThemeId::Blueprint, false, None, SettingsPage::General),
        ("bestand", ThemeId::Light, true, None, SettingsPage::General),
        ("instellingen", ThemeId::Light, false, Some(Dialog::Settings), SettingsPage::General),
        ("sneltoetsen", ThemeId::Light, false, Some(Dialog::Settings), SettingsPage::Shortcuts),
    ];
    for (name, theme, backstage, dialog, page) in shots {
        studio.prefs.theme = theme.key().into();
        studio.backstage = backstage;
        studio.dialog = dialog;
        studio.settings_page = page;
        studio.snapshot(iced::Size::new(1280.0, 800.0), &dir.join(format!("{name}.png"))).expect("snapshot");
    }
}

#[test]
#[ignore = "writes PNG files"]
fn export_modeller_renders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    for l in Language::ALL {
        let mut app = App::default();
        app.add_demo_building();
        // the wall with the door and the window, selected
        app.select_modelled(bim_core::ElementId(2));
        let mut studio = Studio::new(app);
        studio.prefs.language = l;
        studio.set_product(Product::Modeller);
        let _ = studio.update(Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Wall, "Wall")))));
        studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(format!("modeller-{}.png", l.code()))).expect("snapshot");
    }
    // edit mode (Tab) on the slab, its far corner picked
    let mut app = App::default();
    app.add_demo_building();
    app.select_modelled(bim_core::ElementId(1));
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::EditMode));
    let _ = studio.update(Msg::App(Message::Edit(crate::app::edit_press(2))));
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-edit-nl.png")).expect("snapshot");
    // the selected wall's grips, without edit mode
    let mut app = App::default();
    app.add_demo_building();
    app.select_modelled(bim_core::ElementId(2));
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-grips-nl.png")).expect("snapshot");
    // a wall being placed: from the building's corner to the cursor
    let _ = studio.update(Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Wall, "Wand")))));
    studio.app.modeller.points = vec![glam::DVec3::new(10.0, 0.0, 0.0)];
    studio.app.modeller.cursor = Some(glam::DVec3::new(10.0, -4.0, 0.0));
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-placing-nl.png")).expect("snapshot");
    // a window aimed at the front wall's face
    let _ = studio.update(Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Window, "Raam")))));
    let (w, h) = studio.viewport_in(1440.0, 900.0);
    studio.app.viewport_size = (w, h);
    let (x, y) = studio.app.on_screen(glam::DVec3::new(7.0, -0.1, 1.5), w, h).expect("on screen");
    let _ = studio.update(Msg::App(Message::Navigate(crate::viewport::Navigate::Hover { x, y, width: w, height: h })));
    assert!(studio.app.modeller.aim.is_some(), "the cursor is over the wall");
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-window-nl.png")).expect("snapshot");
    // the Project tab, and the Draw tab in a floor plan
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    studio.ribbon_tab = 2;
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-project-nl.png")).expect("snapshot");
    let level: std::sync::Arc<str> = studio.app.document.levels()[0].path.as_str().into();
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    studio.ribbon_tab = 1;
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-annotate-nl.png")).expect("snapshot");
    // a wall of an opened Revit file: its grips in the Modeller, then taken over by a drag of
    // its end, the project now an IFCX document
    let mut app = App::default();
    app.set_model(crate::app::revit_house());
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.app.modeller.in_modeller = true;
    studio.app.click(Some(crate::selection::Pickable::Element(7)), false);
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-revit-wall-nl.png")).expect("snapshot");
    let _ = studio.update(Msg::App(Message::Edit(crate::app::edit_press(1))));
    if let Some(g) = studio.app.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
        g.delta = glam::DVec3::new(2.0, 0.0, 0.0);
    }
    let _ = studio.update(Msg::App(Message::Edit(crate::app::edit_release())));
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-revit-taken-nl.png")).expect("snapshot");
    // the end plate joining the pergola's beam to its column, selected, seen close up
    let mut app = App::default();
    app.add_demo_building();
    let plate = app.modeller.model.iter().find(|e| e.class() == "IfcElementAssembly").map(|e| e.id).expect("the demo's end plate");
    app.select_modelled(plate);
    app.camera.target = glam::Vec3::new(13.3, 0.0, 2.6);
    app.camera.distance = 3.5;
    app.camera.yaw = -0.9;
    app.camera.pitch = 0.35;
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-end-plate-nl.png")).expect("snapshot");
}

/// The Library tab with a build-up and a steel profile picked, in every language:
/// `cargo test --lib export_library_renders -- --ignored`.
#[test]
#[ignore = "writes PNG files"]
fn export_library_renders() {
    use crate::app::library::explorer_tab::{Group, LibraryMessage, Pick};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let shots: [(&str, Group, Pick); 4] = [
        ("wall", Group::BuildUps(bim_library::Role::Wall), Pick::BuildUp("wall.timber-frame-outer".into())),
        ("steel", Group::Series(bim_library::Series::Hea), Pick::Steel("HEA 200".into())),
        ("masonry", Group::SystemGroup(bim_library::SystemGroup::Masonry), Pick::System("system.masonry-waal-stretcher".into())),
        ("timber-frame", Group::SystemGroup(bim_library::SystemGroup::TimberFrame), Pick::System("system.timber-frame-140".into())),
    ];
    for l in Language::ALL {
        for (name, group, pick) in shots.clone() {
            let mut app = App::default();
            app.explorer_tab = crate::app::ExplorerTab::Library;
            match group {
                Group::Series(_) => {
                    let _ = app.update(Message::Library(LibraryMessage::Toggle(Group::Steel)));
                }
                Group::SystemGroup(_) => {
                    let _ = app.update(Message::Library(LibraryMessage::Toggle(Group::Systems)));
                }
                _ => {}
            }
            let _ = app.update(Message::Library(LibraryMessage::Toggle(group)));
            let _ = app.update(Message::Library(LibraryMessage::Pick(pick)));
            let mut studio = Studio::new(app);
            studio.prefs.language = l;
            studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(format!("library-{name}-{}.png", l.code()))).expect("snapshot");
        }
    }
}

/// The three products, empty and with the demo building: target/shell-renders/product-*.png.
#[test]
#[ignore = "writes PNG files"]
fn export_product_renders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    for product in Product::ALL {
        for model in [false, true] {
            let mut app = App::default();
            if model {
                app.add_demo_building();
            }
            let mut studio = Studio::new(app);
            studio.prefs.language = Language::Dutch;
            studio.set_product(product);
            let name = format!("product-{}{}.png", product.key(), if model { "" } else { "-leeg" });
            studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(name)).expect("snapshot");
        }
    }
}

/// A floor plan of the demo building in its tab, with the fields of its kind of drawing open
/// in the View section of the right pane: target/shell-renders/view-kind.png.
#[test]
#[ignore = "writes PNG files"]
fn export_view_kind_render() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Viewer);
    let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
    for message in [Message::NewPlan(level), Message::ViewKindEdit(true)] {
        let _ = studio.update(Msg::App(message));
    }
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("view-kind.png")).expect("snapshot");
}

/// The Library product with each of its sources: target/shell-renders/library-product-*.png.
#[test]
#[ignore = "writes PNG files"]
fn export_library_product_renders() {
    use crate::app::libraries::{Country, Source};
    use crate::app::LibrariesMessage;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let shots = [
        ("general", LibrariesMessage::Source(Source::General)),
        ("country-nl", LibrariesMessage::Country(Country::Netherlands)),
        ("country-de", LibrariesMessage::Country(Country::Germany)),
        ("company", LibrariesMessage::Source(Source::Company)),
        ("project", LibrariesMessage::Source(Source::Project)),
        ("search", LibrariesMessage::Search("beton 2".into())),
        ("buildup", LibrariesMessage::Source(Source::Project)),
        ("profile", LibrariesMessage::Source(Source::Project)),
        ("material", LibrariesMessage::Source(Source::Project)),
        ("system", LibrariesMessage::Source(Source::Project)),
        ("system-layer", LibrariesMessage::Source(Source::Project)),
        ("follow", LibrariesMessage::Source(Source::Project)),
        ("search-steel", LibrariesMessage::Search("hea 2".into())),
        ("hatches-nen47", LibrariesMessage::Country(Country::Netherlands)),
        ("hatches-openaec", LibrariesMessage::Source(Source::Project)),
        ("ifcx", LibrariesMessage::Source(Source::Project)),
        ("ifcx-hatch", LibrariesMessage::Source(Source::General)),
        ("search-hatch", LibrariesMessage::Search("isolatie".into())),
        ("3d-system", LibrariesMessage::Source(Source::Project)),
        ("3d-system-apart", LibrariesMessage::Source(Source::Project)),
        ("3d-wall", LibrariesMessage::Source(Source::Project)),
        ("3d-steel", LibrariesMessage::Source(Source::General)),
    ];
    for (name, show) in shots {
        let mut studio = Studio::new(App::default());
        studio.prefs.language = Language::Dutch;
        studio.set_product(Product::Library);
        let _ = studio.update(Msg::App(Message::Libraries(show)));
        // the Netherlands with a kind of drawing picked, so the right pane shows its fields
        // the project with its first wall picked, so the right pane is its editor
        if name == "buildup" {
            let id = studio.app.library.buildups[0].id.clone();
            let _ = studio.update(Msg::App(Message::BuildUp(crate::app::buildups::BuildUpMessage::Pick(id))));
        }
        // the project with a column of the steel table picked, in its profile editor, and
        // the series it is of shown under the types
        if name == "profile" {
            use crate::app::profiles::ProfileMessage;
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Category(crate::app::libraries::Category::Steel))));
            for message in [ProfileMessage::Add, ProfileMessage::Steel("HEB 300".into()), ProfileMessage::Series(Some("HEB"))] {
                let _ = studio.update(Msg::App(Message::Profile(message)));
            }
        }
        // the project with a material picked, in its editor
        if name == "material" {
            let _ = studio.update(Msg::App(Message::Material(crate::app::materials::MaterialMessage::Pick("brick".into()))));
        }
        // the project with a timber frame picked, in its editor: the face open, or a layer
        if name.starts_with("system") {
            use crate::app::systems::{Part, SystemMessage};
            let _ = studio.update(Msg::App(Message::SystemType(SystemMessage::Pick("system.timber-frame-140".into()))));
            if name == "system-layer" {
                let _ = studio.update(Msg::App(Message::SystemType(SystemMessage::Part(Part::Layer(3)))));
            }
        }
        // the project with a model: a wall of the demo building given the first build-up,
        // and the build-up then made thicker without its wall (as in a file whose elements
        // are older than their type), so the pane says the wall is not as its type is now
        if name == "follow" {
            use crate::app::buildups::BuildUpMessage;
            studio.app.add_demo_building();
            let wall = studio.app.modeller.model.iter().find(|e| e.class() == "IfcWall").map(|e| e.id).expect("a wall of the demo");
            let id = studio.app.library.buildups[0].id.clone();
            studio.app.select_modelled(wall);
            let _ = studio.update(Msg::App(Message::Library(crate::app::library::explorer_tab::LibraryMessage::Assign(id.clone()))));
            crate::app::buildups::change(&mut studio.app.library, &id, |b| b.layers[0].thickness = 0.12).expect("a thicker layer");
            let _ = studio.update(Msg::App(Message::BuildUp(BuildUpMessage::Pick(id))));
        }
        // the hatches: the signs of NEN 47 with one looked at, the suite's own with a species
        // of wood looked at
        if name.starts_with("hatches") {
            use crate::app::libraries::{Category, Item};
            let (set, key) = if name == "hatches-nen47" { (bim_library::HatchSet::Nen47, "nen47-25") } else { (bim_library::HatchSet::OpenAec, "openaec-12-larch") };
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Category(Category::HatchSet(set)))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Look(Item::Hatch(key.into())))));
        }
        // the IFCX tab: the project's materials with one picked, and the general library's
        // hatches with one looked at
        if name == "ifcx" {
            let _ = studio.update(Msg::App(Message::Material(crate::app::materials::MaterialMessage::Pick("brick".into()))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Page(crate::app::libraries::Page::Code))));
        }
        if name == "ifcx-hatch" {
            use crate::app::libraries::{Category, Item};
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Category(Category::HatchSet(bim_library::HatchSet::OpenAec)))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Look(Item::Hatch("openaec-17-pir".into())))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Page(crate::app::libraries::Page::Code))));
        }
        // the 3D tab: a timber frame of the project as it lies and pulled apart, a wall of the
        // project pulled apart, and a profile of the steel table
        if name.starts_with("3d") {
            use crate::app::libraries::{Item, Page};
            match name {
                "3d-wall" => {
                    let id = studio.app.library.buildups.iter().find(|b| b.layers.len() >= 4).map(|b| b.id.clone()).expect("a layered wall");
                    let _ = studio.update(Msg::App(Message::BuildUp(crate::app::buildups::BuildUpMessage::Pick(id))));
                }
                "3d-steel" => {
                    let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Look(Item::Steel("HEB 300".into())))));
                }
                _ => {
                    let _ = studio.update(Msg::App(Message::SystemType(crate::app::systems::SystemMessage::Pick("system.timber-frame-140".into()))));
                }
            }
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Page(Page::Solid))));
            if name != "3d-system" {
                let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Apart(true))));
            }
        }
        if name == "country-nl" {
            let _ = studio.update(Msg::App(Message::Standard(crate::app::standards::StandardMessage::Pick(crate::app::standards::Setting::Kind("floor-plan".into())))));
        }
        studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(format!("library-product-{name}.png"))).expect("snapshot");
    }
}

#[test]
fn every_setting_has_a_name_in_every_language() {
    for i in 0..LANGUAGES {
        assert_eq!(THEMES[i].map(|n| n.value), ThemeId::ALL);
        assert_eq!(WORKSPACES[i].map(|n| n.value), WorkspaceSetting::ALL);
        assert_eq!(STATUSBARS[i].map(|n| n.value), StatusbarSetting::ALL);
    }
    // the Dutch names are the library's
    assert!(THEMES[0].iter().all(|n| n.label == n.value.name()));
    assert!(WORKSPACES[0].iter().all(|n| n.label == n.value.name()));
    assert!(STATUSBARS[0].iter().all(|n| n.label == n.value.name()));
}

#[test]
fn the_ifc_structure_button_closes_what_it_opened() {
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    let _ = studio.update(studio.command("view.ifc").message);
    assert!(studio.app.ifc.shown);
    let _ = studio.update(studio.command("view.ifc").message);
    assert!(!studio.app.ifc.shown && !studio.app.ifc.open);
}

#[test]
fn no_two_commands_share_a_shortcut() {
    let studio = Studio::new(App::default());
    assert_eq!(cm::conflicts(&studio.default_commands()), Vec::<(&str, &str)>::new());
}

#[test]
fn clear_all_also_clears_a_saved_measurement_on_its_own() {
    let mut studio = Studio::new(App::default());
    let enabled = |s: &Studio| s.commands().into_iter().find(|c| c.id == "measure.clear").unwrap().enabled;
    assert!(!enabled(&studio));
    studio.app.measurements.push(crate::annotations::Measurement {
        points: vec![glam::Vec3::ZERO, glam::Vec3::X],
        label: "1 m".into(),
    });
    assert!(enabled(&studio));
    let _ = studio.update(Msg::App(Message::MeasureClear));
    assert!(studio.app.measurements.is_empty());
    assert!(!enabled(&studio));
}

#[test]
fn every_ribbon_and_title_command_exists() {
    let studio = Studio::new(App::default());
    let _ = studio.view();
    let _ = studio.backstage_view(studio.look());
}

#[test]
fn closing_with_work_not_saved_asks_first_and_saving_it_lets_it_close() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    // a new model, nothing done: it closes at once
    assert!(studio.unsaved_projects().is_empty());
    let _ = studio.update(Msg::CloseWindow);
    assert!(studio.dialog.is_none());
    // a grid line drawn: closing asks
    studio.app.modeller_insert_grid_for_test();
    assert_eq!(studio.unsaved_projects(), ["model.ifcx"]);
    let _ = studio.update(Msg::CloseWindow);
    assert_eq!(studio.dialog, Some(Dialog::Unsaved(None)));
    let _ = studio.update(Msg::Dialog(None));
    // closing its tab asks too, and Don't save closes it
    let _ = studio.update(Msg::CloseProject(0));
    assert_eq!(studio.dialog, Some(Dialog::Unsaved(Some(0))));
    let _ = studio.update(Msg::CloseAnyway(Some(0)));
    assert!(studio.dialog.is_none() && studio.unsaved_projects().is_empty());
    // saved as IFCX, it closes without asking
    studio.app.modeller_insert_grid_for_test();
    studio.app.saved_to_for_test(std::path::Path::new("project.ifcx"));
    assert!(studio.unsaved_projects().is_empty());
    // an IFC 4 export is no save of the project
    studio.app.modeller_insert_grid_for_test();
    studio.app.saved_to_for_test(std::path::Path::new("export.ifc"));
    assert_eq!(studio.unsaved_projects().len(), 1);
}

#[test]
fn the_file_page_says_by_which_release_of_the_schema_a_recent_file_is_written() {
    let mut studio = Studio::new(App::default());
    let path = std::path::PathBuf::from("house.ifcx");
    studio.prefs.recent = vec![path.clone(), "house.ifc".into()];
    let _ = studio.update(Msg::Backstage(true));
    let _ = studio.update(Msg::RecentSchemas(vec![(path, "2026.51.0".into())]));
    let said: Vec<String> = accessibility(&studio).nodes.into_iter().map(|found| found.node).filter(|n| n.name.starts_with("house.")).filter_map(|n| n.description).collect();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].ends_with("2026.51.0") && !said[1].contains("2026"), "{said:?}");
}

#[test]
fn new_from_the_file_page_closes_it_on_the_new_model() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::Backstage(true));
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    assert!(!studio.backstage, "the new model is shown, not the file page");
    assert!(studio.app.model.is_some());
    // its first level has its floor plan to draw in
    assert_eq!(studio.app.document.plans().len(), 1);
}

#[test]
fn the_modellers_right_pane_shows_the_explorer_above_the_properties() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    assert!(iced_test::simulator(studio.view()).find("MODEL EXPLORER").is_err(), "not in the Viewer");
    studio.set_product(Product::Modeller);
    let mut ui = iced_test::simulator(studio.view());
    for label in ["MODEL EXPLORER", "Storeys", "Grid lines", "Properties"] {
        assert!(ui.find(label).is_ok(), "{label}");
    }
}

#[test]
fn a_long_model_explorer_leaves_the_properties_their_share_of_the_pane() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    studio.set_product(Product::Modeller);
    for _ in 0..200 {
        studio.app.modeller_insert_grid_for_test();
    }
    studio.app.modeller.explorer_open.insert("grids".into());
    let mut ui = iced_test::simulator(studio.view());
    assert!(ui.find("T3").is_ok(), "the grid lines are listed");
    let explorer = ui.find("MODEL EXPLORER").unwrap().visible_bounds().expect("the explorer is seen");
    let properties = ui.find("Properties").unwrap().visible_bounds().expect("the properties are seen under it");
    assert!(properties.y > explorer.y && properties.y < 500.0, "{explorer:?} {properties:?}");
}

#[test]
fn the_gis_and_geo_tabs_of_the_right_pane_are_only_in_gic() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    for (product, there) in [(Product::Validator, false), (Product::Viewer, false), (Product::Gis, true)] {
        studio.set_product(product);
        let mut ui = iced_test::simulator(studio.view());
        assert_eq!(ui.find("Geo").is_ok(), there, "{product:?}");
    }
    // GIC opened its tab; elsewhere the pane shows the properties instead
    assert_eq!(studio.app.side_tab, crate::app::SideTab::Gis);
    studio.set_product(Product::Validator);
    assert!(iced_test::simulator(studio.view()).find("Properties").is_ok());
}

/// Key `c`, without anything held.
fn letter(studio: &mut Studio, c: char) {
    let _ = studio.update(Msg::Key(KeyPress { key: iced::keyboard::Key::Character(c.to_string().into()), modifiers: Default::default() }));
}

#[test]
fn the_shortcuts_page_lists_every_function_and_finds_it_by_name_or_key() {
    let mut studio = modeller();
    studio.dialog = Some(Dialog::Settings);
    studio.settings_page = SettingsPage::Shortcuts;
    let seen = accessibility(&studio);
    assert!(seen.unnamed.is_empty(), "{:?}", seen.unnamed);
    let names = seen.summary();
    for name in ["Button: Change: Wall", "Button: Take away WA: Wall", "Button: Add: Wall", "Button: Take away PgUp: Level up", "Button: Change: Terrain mesh", "Button: Take away LI: Line"] {
        assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
    }
    let shown = |studio: &Studio| accessibility(studio).summary().into_iter().filter(|n| n.starts_with("Button: Change: ")).collect::<Vec<_>>();
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Search("mv".into())));
    assert_eq!(shown(&studio), ["Button: Change: Move"]);
    // those without a key, and those changed
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Search(String::new())));
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Show(2)));
    assert!(!shown(&studio).is_empty() && shown(&studio).iter().all(|n| n != "Button: Change: Move"));
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Show(1)));
    assert!(shown(&studio).is_empty());
}

#[test]
fn no_two_functions_come_with_the_same_key() {
    let studio = modeller();
    let entries = studio.key_entries();
    for (i, a) in entries.iter().enumerate() {
        assert!(entries[..i].iter().all(|b| b.id != a.id), "{} twice", a.id);
    }
    // a set of keys read back as it was written is no change, so nothing was there twice
    let (map, told) = Keymap::import(&Keymap::default().export(&entries), &entries, Language::English).unwrap();
    assert_eq!((told.read, told.unknown, told.unread, told.double), (entries.len(), 0, 0, 0));
    assert_eq!(map, Keymap::default());
}

#[test]
fn a_function_of_the_modeller_takes_other_letters_and_a_key_with_ctrl() {
    use crate::app::modeller::ModelTool;
    let mut studio = modeller();
    let record = |studio: &mut Studio, id: &'static str, add: bool| { let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record(id, add))); };
    // the wall by QQ, and by Ctrl+Shift+W beside it
    record(&mut studio, "model.wall", false);
    letter(&mut studio, 'q');
    letter(&mut studio, 'q');
    record(&mut studio, "model.wall", true);
    let ctrl_w = KeyPress { key: iced::keyboard::Key::Character("W".into()), modifiers: iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT };
    let _ = studio.update(Msg::Key(ctrl_w.clone()));
    let tool = |studio: &Studio| studio.app.modeller.tool.map(|t| t.0);
    assert_eq!(tool(&studio), None, "recording runs nothing");
    letter(&mut studio, 'q');
    letter(&mut studio, 'q');
    assert_eq!(tool(&studio), Some(ModelTool::Wall));
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    let _ = studio.update(Msg::Key(ctrl_w));
    assert_eq!(tool(&studio), Some(ModelTool::Wall));
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    // WA draws no wall any more, the tooltip names the new letters
    letter(&mut studio, 'w');
    letter(&mut studio, 'a');
    assert_eq!(tool(&studio), None);
    let wall = studio.command("model.wall");
    assert!(wall.description().contains("(QQ)") && wall.shortcut_label().is_some(), "{}", wall.description());
    // and back to what it came with
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Reset("model.wall")));
    studio.keys.clear();
    letter(&mut studio, 'w');
    letter(&mut studio, 'a');
    assert_eq!(tool(&studio), Some(ModelTool::Wall));
    assert_eq!(studio.keymap, Keymap::default());
}

#[test]
fn a_key_another_function_has_is_asked_about_before_it_moves() {
    let mut studio = modeller();
    let keys = |studio: &Studio, id: &str| {
        let entries = studio.key_entries();
        studio.keymap.of(entries.iter().find(|e| e.id == id).unwrap()).iter().map(|k| k.label()).collect::<Vec<_>>()
    };
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.roof", false)));
    letter(&mut studio, 'w');
    letter(&mut studio, 'a');
    assert_eq!((keys(&studio, "model.roof"), keys(&studio, "model.wall")), (vec!["RF".to_string()], vec!["WA".to_string(), "W".to_string()]), "not yet");
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Take));
    assert_eq!((keys(&studio, "model.roof"), keys(&studio, "model.wall")), (vec!["WA".to_string()], vec!["W".to_string()]));
    // one letter alone, taken by the button
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.ramp", false)));
    letter(&mut studio, 'u');
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Accept));
    assert_eq!(keys(&studio, "model.ramp"), ["U"]);
    // a key of the interface itself is refused
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.ramp", true)));
    let _ = studio.update(Msg::Key(KeyPress { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Home), modifiers: Default::default() }));
    assert!(studio.shortcuts.notice.is_some() && keys(&studio, "model.ramp") == ["U"]);
}

#[test]
fn a_key_set_gives_every_function_its_keys_and_no_key_to_two() {
    use super::keymap::{KeySet, ShortcutsMsg};
    let mut studio = modeller();
    let keys = |studio: &Studio, id: &str| {
        let entries = studio.key_entries();
        studio.keymap.of(entries.iter().find(|e| e.id == id).unwrap_or_else(|| panic!("{id}"))).iter().map(|k| k.label()).collect::<Vec<_>>()
    };
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(KeySet::Pairs)));
    assert_eq!([keys(&studio, "model.split"), keys(&studio, "model.wall"), keys(&studio, "object.hide"), keys(&studio, "view.hidden")], [vec!["SL", "SP"], vec!["WA"], vec!["HH"], vec!["HL"]]);
    assert_eq!(keys(&studio, "model.slab"), ["SB", "FL"], "it gave SL away");
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(KeySet::Single)));
    assert_eq!([keys(&studio, "model.rotate"), keys(&studio, "model.scale"), keys(&studio, "model.copy"), keys(&studio, "camera.top")], [vec!["R"], vec!["S"], vec!["Shift+D", "CO"], vec!["7"]]);
    assert!(keys(&studio, "object.hide") == ["H"] && keys(&studio, "model.select").iter().all(|k| k != "S"));
    // no key goes to two functions, and what is written to a file comes back the same
    for set in KeySet::ALL {
        let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(set)));
        let entries = studio.key_entries();
        let (back, told) = Keymap::import(&studio.keymap.export(&entries), &entries, Language::English).unwrap();
        assert_eq!((told.double, told.unread, back == studio.keymap), (0, 0, true), "{set:?}");
    }
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(KeySet::Mixed)));
    assert!(!studio.keymap.is_changed("model.split"), "mixed is as they come");
}

#[test]
fn a_set_of_keys_goes_to_a_file_and_comes_back_on_another_computer() {
    let mut studio = modeller();
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.wall", false)));
    letter(&mut studio, 'q');
    letter(&mut studio, 'q');
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Remove("view.grid", 0)));
    let file = studio.keymap.export(&studio.key_entries());
    assert!(file.contains("\"Wall\"") && file.contains("\"qq\""), "a person can read it");
    let dir = std::env::temp_dir().join(format!("o3v-keys-{}", std::process::id()));
    let mut other = Studio::new(App::default()).with_settings_in(dir.clone());
    let _ = other.update(Msg::Shortcuts(ShortcutsMsg::Imported(Some(Ok(file)))));
    assert_eq!(other.keymap, studio.keymap);
    // it is kept for the next time
    assert_eq!(Studio::new(App::default()).with_settings_in(dir.clone()).keymap, studio.keymap);
    let _ = std::fs::remove_dir_all(&dir);
    // what cannot be used is left out and counted; a file of something else changes nothing
    let entries = studio.key_entries();
    let odd = r#"{"model.wall": ["zz", "home"], "model.slab": "zz", "no.such": "f9"}"#;
    let (_, told) = Keymap::import(odd, &entries, Language::English).unwrap();
    assert_eq!((told.read, told.unknown, told.unread, told.double), (2, 1, 1, 1));
    let kept = studio.keymap.clone();
    for wrong in ["", "[1]", r#"{"a": 1}"#] {
        let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Imported(Some(Ok(wrong.into())))));
        assert!(studio.keymap == kept && studio.shortcuts.notice.is_some(), "{wrong}");
    }
}

#[test]
fn an_extension_switched_off_leaves_the_switch_and_comes_back() {
    let mut studio = Studio::new(App::default());
    assert_eq!(studio.products, studio.extensions());
    let _ = studio.update(Msg::Product(Product::Gis));
    assert_eq!(studio.product(), Product::Gis);
    // the product shown is switched off: the first that is on is shown
    let _ = studio.update(Msg::Extension(Product::Gis, false));
    assert!(!studio.products.contains(&Product::Gis) && !studio.extension_on(Product::Gis));
    assert_eq!(studio.product(), Product::Viewer);
    // the list of the switch offers what is on
    assert!(studio.products.contains(&Product::Docs));
    // the manager still lists it, and switching it on puts it back where it stood
    assert!(studio.extensions().contains(&Product::Gis));
    let _ = studio.update(Msg::Extension(Product::Gis, true));
    assert_eq!(studio.products, studio.extensions());
    // the Viewer is the suite itself: it cannot be switched off
    let _ = studio.update(Msg::Extension(Product::Viewer, false));
    assert!(studio.products.contains(&Product::Viewer) && studio.extension_on(Product::Viewer));
    // the page lists every extension by its name
    studio.dialog = Some(Dialog::Settings);
    studio.settings_page = SettingsPage::Extensions;
    let mut ui = iced_test::simulator(studio.view());
    for product in studio.extensions() {
        assert!(ui.find(product.full_name()).is_ok(), "{product:?}");
    }
}

#[test]
fn the_tools_of_an_extension_are_listed_under_it_and_switch_off() {
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Gis));
    let groups = studio.ribbon_groups_of(RibbonPage::Gis);
    assert!(groups.len() >= 3, "the GIS tab has its file, map, surroundings and terrain");
    let (name, key) = (groups[2].0, group_key(&groups[2]));
    // the page lists the tools of every extension under it
    studio.dialog = Some(Dialog::Settings);
    studio.settings_page = SettingsPage::Extensions;
    assert!(iced_test::simulator(studio.view()).find(name).is_ok(), "{name}");
    // a tool switched off there leaves the ribbon, and comes back
    studio.dialog = None;
    let shown = |studio: &Studio| !studio.prefs.ribbon_hidden.iter().any(|hidden| hidden == key);
    assert!(shown(&studio));
    let _ = studio.update(Msg::RibbonGroup(key, false));
    assert!(!shown(&studio));
    let _ = studio.update(Msg::RibbonGroup(key, true));
    assert!(shown(&studio));
}

#[test]
fn the_user_chooses_whether_an_ai_agent_may_use_the_app_and_where() {
    use crate::remote::choice::{Choice, WhenClosed};
    use agents::AgentsMsg;
    let dir = std::env::temp_dir().join(format!("o3v-agents-page-{}", std::process::id()));
    let mut studio = Studio::new(App::default());
    studio.prefs_path = Some(dir.join("prefs.json"));
    studio.dialog = Some(Dialog::Settings);
    let _ = studio.update(Msg::SettingsPage(SettingsPage::Agents));
    assert!(studio.agents.settings.allow, "until the user says otherwise");
    // the sentence an assistant connects itself with
    assert!(studio.agents_sentence.ends_with("\" connect") && studio.agents_sentence.contains("suite-cli"), "{}", studio.agents_sentence);
    let _ = studio.update(Msg::Agents(AgentsMsg::WhenClosed(WhenClosed::Headless)));
    let _ = studio.update(Msg::Agents(AgentsMsg::Folder(true, Some(dir.clone()))));
    let _ = studio.update(Msg::Agents(AgentsMsg::Allow(false)));
    // it is kept at once, for the next command of an agent
    let kept = Choice::now(&dir).settings;
    assert_eq!((kept.allow, kept.when_app_closed, kept.read_folder.as_str(), kept.write_folder), (false, WhenClosed::Headless, "", dir.to_string_lossy().into_owned()));
    // the folder Documents again
    let _ = studio.update(Msg::Agents(AgentsMsg::Folder(true, None)));
    assert_eq!(Choice::now(&dir).settings.write_folder, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_control_has_a_name_in_every_view() {
    let mut studio = Studio::new(App::default());
    studio.update = Some(Available { app: studio.edition.app_id().into(), current: VERSION.into(), latest: "2099.1.0".into(), page_url: None, installer: None });
    for (backstage, dialog, page) in [(false, None, SettingsPage::General), (true, None, SettingsPage::General), (false, Some(Dialog::Settings), SettingsPage::General), (false, Some(Dialog::Settings), SettingsPage::Shortcuts), (false, Some(Dialog::Settings), SettingsPage::Agents), (false, Some(Dialog::DesktopOnly("Revit")), SettingsPage::General)] {
        studio.backstage = backstage;
        studio.dialog = dialog;
        studio.settings_page = page;
        let unnamed = accessibility(&studio).unnamed;
        assert!(unnamed.is_empty(), "unnamed controls with backstage {backstage}, dialog {dialog:?}, {page:?}: {unnamed:?}");
    }
    // every product's ribbon tabs and panels, also in the compact layout
    studio.dialog = None;
    studio.backstage = false;
    for width in [1280.0, 400.0] {
        studio.width = width;
        for product in Product::ALL {
            studio.set_product(product);
            for tab in 0..product.pages().len() {
                studio.ribbon_tab = tab;
                let unnamed = accessibility(&studio).unnamed;
                assert!(unnamed.is_empty(), "unnamed controls in {product:?}, tab {tab}, width {width}: {unnamed:?}");
            }
        }
    }
}

#[test]
fn the_modellers_project_and_annotate_tabs_open_levels_views_and_marks() {
    use crate::app::ExplorerTab;
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio.prefs.left = false;
    // Level opens the form of a new level in the explorer's Levels tab, and shows the explorer
    let _ = studio.update(studio.command("project.level").message);
    assert!(studio.prefs.left && studio.app.explorer_tab == ExplorerTab::Levels && studio.app.level_form.is_some());
    // Floor plan lists the levels to make one of, in the Views tab; again closes the list
    let _ = studio.update(studio.command("project.floor-plan").message);
    assert_eq!((studio.app.explorer_tab, studio.app.views_picker), (ExplorerTab::Views, Some(crate::document::PlanKind::Floor)));
    let _ = studio.update(studio.command("project.floor-plan").message);
    assert_eq!(studio.app.views_picker, None);
    let _ = studio.update(studio.command("project.library").message);
    assert_eq!(studio.app.explorer_tab, ExplorerTab::Library);
    assert!(studio.command("annotate.dimension").enabled);
    let _ = studio.update(studio.command("annotate.dimension").message);
    assert_eq!(studio.app.measure.tool, Some(crate::measure::Tool::Dimension));
    let _ = studio.update(studio.command("annotate.dimension").message);
    assert!(studio.app.measure.tool.is_none());
    for id in ["annotate.standard-dimensions", "annotate.text", "annotate.section"] {
        assert!(!studio.command(id).enabled, "{id} without a plan");
    }
    let level: std::sync::Arc<str> = studio.app.document.levels()[0].path.as_str().into();
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    for id in ["annotate.dimension", "annotate.standard-dimensions", "annotate.text", "annotate.section"] {
        assert!(studio.command(id).enabled, "{id} in a plan");
    }
    // the Draw tab, second after Model: selecting, the six drawing tools, what is written and
    // measured on the drawing, and changing what is selected; each a command that is there
    let _ = studio.update(Msg::RibbonTab(1));
    assert_eq!(studio.ribbon_page(), RibbonPage::Draw);
    let groups = studio.ribbon_groups();
    assert_eq!(groups.iter().map(|g| g.0).collect::<Vec<_>>(), ["Selection", "Draw", "Signs", "Annotate", "Modify", "Edit"]);
    let ids: Vec<&str> = groups
        .iter()
        .flat_map(|g| &g.1)
        .flat_map(RibbonPart::ids)
        .collect();
    for kind in crate::app::DrawKind::ALL.into_iter().chain(crate::app::DrawKind::signs()) {
        assert!(ids.contains(&kind.command()) && studio.command(kind.command()).enabled, "{kind:?}");
    }
    for id in &ids {
        assert_eq!(studio.command(id).id, *id);
    }
    let _ = studio.update(studio.command("draw.arc").message);
    assert_eq!(studio.app.draw_tool, Some(crate::app::DrawKind::Arc));
    assert!(studio.command("draw.arc").kind == openaec_ui::design::command::CommandKind::Toggle(true));
    let _ = studio.update(studio.command("annotate.dimension").message);
    assert!(studio.app.dimension_tool && studio.command("annotate.dimension").kind == openaec_ui::design::command::CommandKind::Toggle(true));
    // the door and window tools are on the Model tab
    assert!(studio.command("model.door").enabled && studio.command("model.window").enabled);
}

/// The command ids of the ribbon group of the Model tab that holds `id`.
fn model_group_with(studio: &Studio, id: &str) -> Vec<&'static str> {
    let groups = studio.ribbon_groups_of(RibbonPage::Model);
    let group = groups.iter().find(|(_, parts)| parts.iter().flat_map(RibbonPart::ids).any(|c| c == id)).unwrap_or_else(|| panic!("{id} is on no group of the Model tab"));
    group.1.iter().flat_map(RibbonPart::ids).collect()
}

#[test]
fn hairpins_use_the_selected_wall_from_the_ribbon_without_a_property_button() {
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio.app.select_modelled(bim_core::ElementId(2));
    let names = accessibility(&studio).summary();
    assert!(!names.iter().any(|n| n == "Button: Draw hairpin area"));
    let action = studio.command("model.rebar-hairpins").message;
    assert!(matches!(action, Msg::App(Message::Reinforcement(crate::app::reinforcement::Action::Hairpins(bim_core::ElementId(2))))));
    let _ = studio.update(action);
    assert!(studio.app.modeller.rebar_edit.is_some());
}

#[test]
fn the_grid_buttons_pick_all_grid_lines_and_lock_the_picked_ones() {
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    // the Grid tool, picking all and locking, and the Level tool are together on the Model tab; the Project tab has them too
    assert_eq!(model_group_with(&studio, "project.grid"), ["project.grid", "project.level", "grid.select-all", "grid.lock", "project.trace"]);
    let project = studio.ribbon_groups_of(RibbonPage::Project);
    let group = project.iter().find(|g| g.1.iter().any(|p| matches!(p, RibbonPart::Large("project.grid")))).expect("a Grid group on the Project tab");
    let ids: Vec<&str> = group.1.iter().flat_map(RibbonPart::ids).collect();
    assert_eq!(ids, ["project.grid", "grid.select-all", "grid.lock"]);
    // no grid lines: nothing to pick or lock
    assert!(!studio.command("grid.select-all").enabled && !studio.command("grid.lock").enabled);
    studio.app.add_grid_line(glam::DVec2::new(0.0, 0.0), glam::DVec2::new(0.0, 9.0)).unwrap();
    studio.app.add_grid_line(glam::DVec2::new(4.0, 0.0), glam::DVec2::new(4.0, 9.0)).unwrap();
    studio.app.pick_grid(None);
    // (the shell keeps its command list until the next message: the app was changed behind its back)
    *studio.commands_kept.lock().unwrap() = None;
    assert!(studio.command("grid.select-all").enabled, "Ctrl+A is on it");
    assert!(!studio.command("grid.lock").enabled, "none picked");
    let _ = studio.update(studio.command("grid.select-all").message);
    assert_eq!(studio.app.picked_modelled_grids(), [0, 1]);
    assert!(studio.command("grid.lock").enabled);
    let _ = studio.update(studio.command("grid.lock").message);
    assert!(studio.app.modeller.model.grid_locked(0) && studio.app.modeller.model.grid_locked(1));
    // all locked: the same button is Unlock, and shows as on
    assert!(studio.command("grid.lock").kind == openaec_ui::design::command::CommandKind::Toggle(true));
}

#[test]
fn a_door_and_a_window_are_one_frame_button_beside_the_stair_and_the_roof_is_planar() {
    // a model is open: the buttons of the Model tab need one
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    assert!(studio.command("model.frame").enabled);
    assert_eq!(model_group_with(&studio, "model.wall"), ["model.wall", "model.slab", "model.roof", "model.ceiling", "model.ceiling-room", "model.ramp"]);
    assert_eq!(model_group_with(&studio, "model.frame"), ["model.frame", "model.stair", "model.point", "mep.appliance", "model.void", "model.recess", "model.cast-in", "studio.quick-frame", "studio.quick-stair", "stair.place", "stair.detail", "stair.export"]);
    // the door and window have no buttons of their own; their tools stay for the keys
    let on_ribbon: Vec<&str> = studio.ribbon_groups_of(RibbonPage::Model).iter().flat_map(|g| g.1.iter()).flat_map(RibbonPart::ids).collect();
    assert!(!on_ribbon.contains(&"model.door") && !on_ribbon.contains(&"model.window"));
    assert!(on_ribbon.iter().all(|id| studio.commands().iter().any(|c| c.id == *id)), "every button is a command");
    assert!(on_ribbon.contains(&"studio.quick-frame") && on_ribbon.contains(&"studio.quick-stair"));
    // with no linked editors beside the program, as in a test, the buttons take the Modeller's own
    // tools: never a message that something is missing
    assert!(matches!(studio.command("model.frame").message, Msg::App(Message::ModelTool(Some(_)))));
    assert!(matches!(studio.command("model.stair").message, Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Stair, _))))));
    assert!(matches!(studio.command("studio.quick-stair").message,
        Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Stair, _))))));
    // Quick place starts the last opening tool and a second press stops it.
    let tool = |studio: &Studio| studio.app.modeller.tool.map(|t| t.0);
    let press = |studio: &mut Studio| {
        let id = if cfg!(windows) { "studio.quick-frame" } else { "model.frame" };
        let _ = studio.update(studio.command(id).message);
    };
    press(&mut studio);
    assert_eq!(tool(&studio), Some(crate::app::modeller::ModelTool::Window));
    press(&mut studio);
    assert_eq!(tool(&studio), None);
    let _ = studio.update(Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Door, "Deur")))));
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    press(&mut studio);
    assert_eq!(tool(&studio), Some(crate::app::modeller::ModelTool::Door));
}

/// A project folder for a test: `drawings/A-101.pdf` and `notes.docx`.
fn project_folder(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("o3v-shell-docs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("drawings")).expect("folder");
    std::fs::write(root.join("drawings/A-101.pdf"), b"plan").expect("file");
    std::fs::write(root.join("notes.docx"), b"notes").expect("file");
    root
}

#[test]
fn the_planner_lays_its_web_frame_over_the_workspace_and_hides_it_elsewhere() {
    use openaec_ui::design::shell::{RIBBON_TABS, STATUSBAR, TITLEBAR};
    let mut studio = Studio::new(App::default());
    // a web frame in the window: on Windows, for now
    assert_eq!(studio.products.contains(&Product::Planner), cfg!(windows));
    if !Product::Planner.built() {
        return;
    }
    let _ = studio.update(Msg::Product(Product::Planner));
    assert_eq!((studio.product(), studio.ribbon_page()), (Product::Planner, RibbonPage::Planner));
    // no window yet: no frame; under it the page names the program and opens it outside
    assert_eq!(studio.planner_area(), None);
    {
        let mut ui = iced_test::simulator(studio.view());
        assert!(ui.find("Open Planner Studio").is_ok() && ui.find("Open in browser").is_ok());
    }
    // the frame is the workspace: the window's width, from under the ribbon to the status bar
    studio.window_open = true;
    let _ = studio.update(Msg::Sized(iced::Size::new(1400.0, 900.0)));
    // (but for the window's left and right edge, where a press resizes the window)
    // (the app keeps its tabs only: the page has its own ribbon)
    let (top, scale, edge) = (TITLEBAR + RIBBON_TABS, studio.prefs.scale() as f32, crate::resize_frame::EDGE);
    assert_eq!(studio.planner_area(), Some([edge * scale, top * scale, (1400.0 - 2.0 * edge) * scale, (900.0 - top - STATUSBAR) * scale]));
    // a maximized window has no edges to drag
    studio.maximized = true;
    assert_eq!(studio.planner_area(), Some([0.0, top * scale, 1400.0 * scale, (900.0 - top - STATUSBAR) * scale]));
    studio.maximized = false;
    // it follows the window
    let _ = studio.update(Msg::Sized(iced::Size::new(1000.0, 700.0)));
    assert_eq!(studio.planner_area().map(|[_, _, w, h]| (w, h)), Some(((1000.0 - 2.0 * edge) * scale, (700.0 - top - STATUSBAR) * scale)));
    // and the app's interface size: the frame is laid in the window's own units
    studio.prefs.scale = 1.5;
    let _ = studio.update(Msg::Sized(iced::Size::new(800.0, 500.0)));
    assert_eq!(studio.planner_area(), Some([edge * 1.5, top * 1.5, (800.0 - 2.0 * edge) * 1.5, (500.0 - top - STATUSBAR) * 1.5]));
    studio.prefs.scale = scale as f64;
    let _ = studio.update(Msg::Sized(iced::Size::new(1000.0, 700.0)));
    // the page keeps its place wherever the pointer is: moving it for a tip made it jump
    let full = studio.planner_area().expect("frame");
    let _ = studio.update(Msg::PlannerPointer(Some(iced::Point::new(900.0, 695.0))));
    assert_eq!(studio.planner_area(), Some(full));
    let _ = studio.update(Msg::PlannerPointer(Some(iced::Point::new(60.0, 100.0))));
    assert_eq!(studio.planner_area(), Some(full));
    // on the title bar its tips end above the workspace, and over the page the app sees no pointer
    let _ = studio.update(Msg::PlannerPointer(Some(iced::Point::new(60.0, 10.0))));
    assert_eq!(studio.planner_area(), Some(full));
    let _ = studio.update(Msg::PlannerPointer(Some(iced::Point::new(900.0, 695.0))));
    let _ = studio.update(Msg::PlannerPointer(None));
    assert_eq!(studio.planner_area(), Some(full));
    // no web view on this computer: no frame, the page says so and still opens the browser
    let _ = studio.update(Msg::PlannerFrame(Err("no runtime".into())));
    assert_eq!(studio.planner_area(), None);
    assert!(matches!(&studio.app.status, Status::Error(e) if e.contains("no runtime")));
    {
        let mut ui = iced_test::simulator(studio.view());
        assert!(ui.find("The system's web view runtime (WebView2 Runtime) is missing or does not start. Open the planning in the browser, or choose Refresh to try again.").is_ok());
        assert!(ui.find("Open in browser").is_ok());
    }
    assert_eq!(url_opener(), if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
    // Refresh tries again
    let _ = studio.update(Msg::PlannerReload);
    assert_eq!(studio.planner_area(), Some(full));
    // a dialog and File are drawn by the app, which a frame would cover: it hides for them
    studio.dialog = Some(Dialog::Settings);
    assert_eq!(studio.planner_area(), None);
    studio.dialog = None;
    studio.backstage = true;
    assert_eq!(studio.planner_area(), None);
    studio.backstage = false;
    assert!(studio.planner_area().is_some());
    // and for every other product
    let _ = studio.update(Msg::Product(Product::Viewer));
    assert_eq!(studio.planner_area(), None);
}

#[test]
fn geotechniek_studio_is_a_product_on_the_switch_with_its_page_in_the_web_frame() {
    let mut studio = Studio::new(App::default());
    // a web frame in the window, as the Planner: on Windows, for now
    assert_eq!(studio.products.contains(&Product::Geotechnics), cfg!(windows));
    if !Product::Geotechnics.built() {
        return;
    }
    let _ = studio.update(Msg::Product(Product::Geotechnics));
    assert_eq!((studio.product(), studio.ribbon_page()), (Product::Geotechnics, RibbonPage::GeoStudio));
    // its page: the web version on this computer, unless the environment names another
    let tool = super::products::web_tool(Product::Geotechnics).expect("a web tool");
    assert_eq!(studio.frame_url(), super::products::tool_url(tool));
    assert!(studio.frame_url().is_some(), "its repository here, else its web version on the web");
    // the page has its own ribbon: the app keeps its tabs only
    assert!(studio.page_is_interface());
    // its repository on this computer, when it is beside this one
    if let Some(folder) = super::products::tool_folder(tool) {
        assert!(folder.join("package.json").is_file());
        if std::env::var("O3V_GEOTECHNICS_URL").is_err() {
            assert_eq!(studio.frame_url().as_deref(), Some("http://localhost:3020/"));
        }
    }
    // no window yet: no frame; under it the page names the program and opens it outside
    assert_eq!(studio.planner_area(), None);
    {
        let mut ui = iced_test::simulator(studio.view());
        assert!(ui.find("Open Geotechniek Studio").is_ok() && ui.find("Open in browser").is_ok());
    }
    // with a window the frame is the workspace, and it hides for every other product
    studio.window_open = true;
    let _ = studio.update(Msg::Sized(iced::Size::new(1400.0, 900.0)));
    assert!(studio.planner_area().is_some());
    // the menu of the product switch opens over the workspace: the frame hides while it is open,
    // and comes back when it closes or a product is chosen
    let _ = studio.update(Msg::ProductMenu(true));
    assert_eq!(studio.planner_area(), None);
    let _ = studio.update(Msg::ProductMenu(false));
    assert!(studio.planner_area().is_some());
    let _ = studio.update(Msg::ProductMenu(true));
    let _ = studio.update(Msg::Product(Product::Geotechnics));
    assert!(studio.planner_area().is_some());
    // the switch says what it is
    assert!(iced_test::simulator(studio.view()).find("Active tool").is_ok());
    // a tool beside it: each page has a half of the workspace
    let whole = studio.planner_area().expect("frame");
    assert!(studio.beside_choices().contains(&super::products::Beside(Some(Product::Calc))));
    let _ = studio.update(Msg::Beside(Some(Product::Calc)));
    let scale = studio.prefs.scale() as f32;
    let (left, right) = (studio.planner_area().expect("left"), studio.beside_area().expect("right"));
    assert_eq!((left[0], left[1], left[3]), (whole[0], whole[1], whole[3]));
    assert_eq!(left[0] + left[2], 1400.0 * scale / 2.0);
    assert_eq!((right[0], right[1], right[3]), (1400.0 * scale / 2.0, whole[1], whole[3]));
    assert!(iced_test::simulator(studio.view()).find("Beside").is_ok());
    // beside a product the app draws, the tool has the right half under the ribbon and the
    // product the left; the tool is not offered beside itself
    let _ = studio.update(Msg::Product(Product::Viewer));
    assert_eq!(studio.planner_area(), None);
    let beside = studio.beside_area().expect("beside the viewer");
    assert_eq!(beside[0], 1400.0 * scale / 2.0);
    assert!(beside[1] > whole[1], "under the ribbon of the viewer");
    let _ = studio.update(Msg::Product(Product::Calc));
    assert_eq!((studio.beside(), studio.beside_area()), (None, None));
    assert!(studio.planner_area().is_some());
    let _ = studio.update(Msg::Beside(None));
    let _ = studio.update(Msg::Product(Product::Viewer));
    assert_eq!(studio.planner_area(), None);
}

#[test]
fn docs_is_a_product_with_its_ribbon_its_page_and_the_folders_in_the_left_pane() {
    let root = project_folder("product");
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Docs));
    assert_eq!((studio.product(), studio.ribbon_page()), (Product::Docs, RibbonPage::Docs));
    assert!(studio.app.docs.open && studio.app.docs.shown, "its page shows");
    // it is on the switch once: a product there is, is no product to come; it stands where it
    // was announced, after the Modeller (GIS, the Planner and the platform came after it)
    assert_eq!(Product::ALL[Product::Modeller.index() + 1], Product::Docs);
    assert_eq!(Product::ALL.last(), Some(&Product::Platform));
    // no project folder yet: the page asks for one
    assert!(iced_test::simulator(studio.view()).find("Choose project folder…").is_ok());
    // with one: its folders are the left pane, its files the page
    studio.app.docs_at(root.clone(), None);
    let _ = studio.update(Msg::Resized(1600.0));
    assert_eq!(studio.left_panel(studio.look()).0, "Project folder");
    {
        let mut ui = iced_test::simulator(studio.view());
        assert!(ui.find("drawings").is_ok() && ui.find("notes.docx").is_ok());
    }
    // the ribbon's commands follow what is picked: a text opens in its program, not in the suite
    assert!(studio.command("docs.refresh").enabled);
    assert!(!studio.command("docs.open-outside").enabled && !studio.command("docs.link").enabled);
    let _ = studio.update(Msg::App(Message::Docs(crate::app::DocsMessage::Pick("notes.docx".into()))));
    assert!(studio.command("docs.open-outside").enabled && studio.command("docs.reveal").enabled);
    assert!(!studio.command("docs.open").enabled);
    // in another product Docs is closed: it is no tab of theirs, and no command of their ribbon
    let _ = studio.update(Msg::Product(Product::Viewer));
    assert!(!studio.app.docs.open && !studio.app.docs.shown);
    assert!(studio.default_commands().iter().all(|c| c.id != "view.docs"));
    // back in Docs the folder is still there
    let _ = studio.update(Msg::Product(Product::Docs));
    assert!(studio.app.docs.shown && studio.app.docs.folder.as_deref() == Some(root.as_path()));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_document_of_an_element_opens_in_the_docs_product() {
    let root = project_folder("show");
    let mut studio = Studio::new(App::default());
    studio.app.docs.folder = Some(root.clone());
    assert_eq!(studio.product(), Product::Viewer);
    let _ = studio.update(Msg::App(Message::Docs(crate::app::DocsMessage::Show("drawings/A-101.pdf".into()))));
    assert_eq!(studio.product(), Product::Docs);
    assert!(studio.app.docs.shown);
    assert_eq!(studio.app.docs.pick.as_deref(), Some("drawings/A-101.pdf"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_switch_at_the_top_right_shows_each_product_with_its_own_ribbon() {
    let mut studio = Studio::new(App::default());
    assert_eq!(studio.product(), Product::Viewer);
    let tabs = |studio: &Studio| -> Vec<String> { accessibility(studio).summary().into_iter().filter(|n| n.starts_with("Tab: ")).collect() };
    // the switch is one list with the product shown on it, and offers every product that is on;
    // the Viewer's ribbon has one tab, without modelling
    let shown = tabs(&studio);
    assert_eq!(studio.products, studio.extensions());
    let all = accessibility(&studio).summary();
    assert!(all.iter().any(|n| n.to_lowercase().contains("combo") && n.contains(Product::Viewer.label())), "{all:?}");
    assert!(!shown.contains(&format!("Tab: {}", Product::Modeller.label())), "no row of product tabs: {shown:?}");
    assert!(shown.contains(&"Tab: Home".to_string()) && !shown.contains(&"Tab: Model".to_string()), "{shown:?}");
    let _ = studio.update(Msg::Product(Product::Modeller));
    assert_eq!((studio.product(), studio.ribbon_page()), (Product::Modeller, RibbonPage::Model));
    let shown = tabs(&studio);
    for tab in ["Tab: Model", "Tab: Draw", "Tab: Project", "Tab: View"] {
        assert!(shown.contains(&tab.to_string()), "{shown:?}");
    }
    let _ = studio.update(Msg::RibbonTab(3));
    assert_eq!(studio.ribbon_page(), RibbonPage::View);
    // another product opens on its first tab
    let _ = studio.update(Msg::Product(Product::Validator));
    assert_eq!(studio.ribbon_page(), RibbonPage::Collaborate);
    assert_eq!(studio.left_panel(studio.look()).0, "");
    // every command of the Validator and the Collaborator is there; those that work on issues
    // wait for the first one, optimizing for a model of IFC
    let commands = studio.default_commands();
    let needs_issues = ["bcf.save", "bcf.save-selection", "bcf.send", "bcf.report", "bcf.pdf", "bcf.server-connect", "bcf.server-sync", "bcf.server-off", "collaborate.optimize"];
    for planned in PLANNED {
        assert!(commands.iter().any(|c| c.id == planned.id && (c.enabled || needs_issues.contains(&planned.id))), "{}", planned.id);
    }
    assert!(commands.iter().any(|c| c.id == Product::Validator.command() && c.kind == openaec_ui::design::command::CommandKind::Mode(true)));
    // Take-off and the Collaborator open on their own tabs, with a panel of their own
    let _ = studio.update(Msg::Product(Product::Takeoff));
    assert_eq!((studio.ribbon_page(), studio.app.collab.tab), (RibbonPage::Takeoff, crate::app::kinds::validator::state::Tab::Takeoff));
    let _ = studio.update(Msg::Product(Product::Collaborator));
    assert_eq!((studio.ribbon_page(), studio.app.collab.tab), (RibbonPage::Bcf, crate::app::kinds::validator::state::Tab::Issues));
    // back in the Validator: its checks, not the issues
    let _ = studio.update(Msg::Product(Product::Validator));
    assert_eq!(studio.app.collab.tab, crate::app::kinds::validator::state::Tab::Checks);
}

#[test]
fn the_validator_bar_keeps_the_model_quality_and_the_collaborator_bar_the_issues_and_packages() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    let radios = |studio: &Studio| -> Vec<String> { accessibility(studio).summary().into_iter().filter(|n| n.starts_with("RadioButton: ")).collect() };
    let _ = studio.update(Msg::Product(Product::Validator));
    let shown = radios(&studio);
    for tab in ["Checks", "Clashes", "Compare", "Colours", "Classification"] {
        assert!(shown.iter().any(|n| n.starts_with(&format!("RadioButton: {tab}"))), "{tab}: {shown:?}");
    }
    for tab in ["Issues", "Work packages", "Takeoff"] {
        assert!(!shown.iter().any(|n| n.starts_with(&format!("RadioButton: {tab}"))), "{tab}: {shown:?}");
    }
    let _ = studio.update(Msg::Product(Product::Collaborator));
    let shown = radios(&studio);
    assert!(shown.iter().any(|n| n.starts_with("RadioButton: Issues")) && shown.iter().any(|n| n == "RadioButton: Work packages"), "{shown:?}");
    assert!(!shown.iter().any(|n| n.starts_with("RadioButton: Checks")), "{shown:?}");
}

/// The ids of the commands on a ribbon tab, in the order of its groups.
fn ribbon_ids(studio: &Studio, page: RibbonPage) -> Vec<&'static str> {
    studio
        .ribbon_groups_of(page)
        .into_iter()
        .flat_map(|(_, parts)| parts)
        .flat_map(|part| part.ids())
        .collect()
}

#[test]
fn the_bcf_tab_holds_the_issue_commands_and_the_collaborate_tab_no_longer_offers_them() {
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Collaborator));
    assert_eq!(Product::Validator.pages(), [RibbonPage::Collaborate, RibbonPage::View]);
    assert_eq!(Product::Collaborator.pages(), [RibbonPage::Bcf, RibbonPage::View]);
    // the Collaborator's first tab is named BCF, and its pane shows the issues
    assert!(accessibility(&studio).summary().contains(&"Tab: BCF".to_string()));
    assert_eq!(studio.ribbon_page(), RibbonPage::Bcf);
    assert_eq!(studio.app.collab.tab, crate::app::kinds::validator::state::Tab::Issues);
    let bcf = ribbon_ids(&studio, RibbonPage::Bcf);
    for id in ["bcf.issue", "bcf.open", "bcf.save", "bcf.save-selection", "bcf.v21", "bcf.v30", "bcf.send", "bcf.open-only", "bcf.report", "bcf.pdf"] {
        assert!(bcf.contains(&id), "{id} on the BCF tab: {bcf:?}");
    }
    // nothing about BCF is left on the Collaborate tab, and the other commands stay
    let collaborate = ribbon_ids(&studio, RibbonPage::Collaborate);
    assert!(collaborate.iter().all(|id| !id.starts_with("bcf.") && !matches!(*id, "collaborate.issue" | "collaborate.bcf-import" | "collaborate.bcf-export")), "{collaborate:?}");
    for id in ["collaborate.check", "collaborate.ids", "collaborate.report", "collaborate.optimize", "collaborate.clash", "collaborate.rules-open", "collaborate.rules-save"] {
        assert!(collaborate.contains(&id), "{id}: {collaborate:?}");
    }
    // every command on the tab exists, once, and the old ids are gone
    let commands = studio.default_commands();
    for id in &bcf {
        assert_eq!(commands.iter().filter(|c| c.id == *id).count(), 1, "{id}");
    }
    assert!(!commands.iter().any(|c| matches!(c.id, "collaborate.issue" | "collaborate.bcf-import" | "collaborate.bcf-export")));
}

#[test]
fn a_shortcut_or_hidden_group_kept_under_an_old_command_id_follows_the_command_to_the_bcf_tab() {
    assert_eq!(crate::product::current_command_id("collaborate.bcf-import"), "bcf.open");
    assert_eq!(crate::product::current_command_id("collaborate.bcf-export"), "bcf.save");
    assert_eq!(crate::product::current_command_id("collaborate.issue"), "bcf.issue");
    // the others keep theirs
    assert_eq!(crate::product::current_command_id("collaborate.check"), "collaborate.check");
    assert_eq!(crate::product::current_command_id("file.open"), "file.open");
    let dir = std::env::temp_dir().join(format!("o3v-bcf-ids-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("shortcuts.json"), r#"{"collaborate.bcf-import": "ctrl+shift+b", "collaborate.check": null}"#).unwrap();
    std::fs::write(dir.join("preferences.json"), r#"{"ribbon_hidden": ["collaborate.issue", "collaborate.check"]}"#).unwrap();
    let studio = Studio::new(App::default()).with_settings_in(dir.clone());
    assert!(studio.keymap.is_changed("bcf.open") && !studio.keymap.is_changed("collaborate.bcf-import"));
    assert!(studio.keymap.is_changed("collaborate.check"));
    assert_eq!(studio.prefs.ribbon_hidden, ["bcf.issue", "collaborate.check"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_pane_of_the_bcf_tab_tells_what_changed_and_an_issue_of_it_can_be_picked() {
    use crate::app::kinds::validator::events::Overview;
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Collaborator));
    let fresh = bim_bcf::issues::Topic::new("Fresh duct", "bo");
    let shut = bim_bcf::issues::Topic::new("Sprinkler", "bo");
    studio.app.collab.issues.topics = vec![fresh.clone(), shut.clone()];
    // nothing taken in yet: no overview
    assert!(!accessibility(&studio).summary().iter().any(|n| n.contains("Fresh duct") && n.contains("New")));
    studio.app.collab.overview = Some(Overview {
        from: "from-bo.bcf".into(),
        date: "2026-12-03T09:00:00Z".into(),
        new: vec![(fresh.guid.clone(), "Fresh duct".into())],
        changed: Vec::new(),
        closed: vec![(shut.guid.clone(), "Sprinkler".into())],
        gone: vec![("g".into(), "Shaft".into())],
    });
    let summary = accessibility(&studio).summary();
    for line in ["Group: Changes since the last exchange: from-bo.bcf", "Button: New: Fresh duct", "Button: Closed: Sprinkler", "Row: Gone: Shaft", "Button: Close the overview"] {
        assert!(summary.contains(&line.to_string()), "{line} in {summary:?}");
    }
    assert!(!summary.iter().any(|n| n.starts_with("Button: Changed")), "{summary:?}");
    // in Dutch
    studio.prefs.language = Language::Dutch;
    let summary = accessibility(&studio).summary();
    assert!(summary.contains(&"Group: Veranderd sinds de vorige uitwisseling: from-bo.bcf".to_string()) && summary.contains(&"Row: Verdwenen: Shaft".to_string()), "{summary:?}");
    // choosing one of them picks the issue in the list
    let _ = studio.update(Msg::App(Message::Collab(crate::app::kinds::validator::events::Event::Topic(Some(fresh.guid.clone())))));
    assert_eq!(studio.app.collab.topic.as_deref(), Some(fresh.guid.as_str()));
}

#[test]
fn the_issue_list_narrows_to_a_status_and_to_who_it_is_assigned_to() {
    use crate::app::kinds::validator::events::Event;
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Collaborator));
    let mut topics = Vec::new();
    for (title, status, whom) in [("Duct clash", "Open", "ann"), ("Stair width", "Resolved", "bob"), ("Door swing", "Open", "bob")] {
        let mut topic = bim_bcf::issues::Topic::new(title, "bo");
        topic.status = status.into();
        topic.assigned_to = whom.into();
        topics.push(topic);
    }
    studio.app.collab.issues.topics = topics;
    let rows = |studio: &Studio| -> Vec<String> { accessibility(studio).summary().into_iter().filter_map(|n| n.strip_prefix("Row: Issue: ").map(str::to_string)).collect() };
    assert_eq!(rows(&studio), ["Duct clash", "Stair width", "Door swing"]);
    let say = |studio: &mut Studio, event: Event| {
        let _ = studio.update(Msg::App(Message::Collab(event)));
    };
    say(&mut studio, Event::FilterStatus("Open".into()));
    assert_eq!(rows(&studio), ["Duct clash", "Door swing"]);
    say(&mut studio, Event::FilterAssignee("bob".into()));
    assert_eq!(rows(&studio), ["Door swing"]);
    // each filter lifts again by itself
    say(&mut studio, Event::FilterStatus(String::new()));
    assert_eq!(rows(&studio), ["Stair width", "Door swing"]);
    say(&mut studio, Event::FilterAssignee(String::new()));
    assert_eq!(rows(&studio).len(), 3);
    // what the two lists to choose from hold: all first, then each status and each assignee
    let names = |list: &[crate::app::kinds::validator::view::Choice]| list.iter().map(|c| c.1.clone()).collect::<Vec<_>>();
    assert_eq!(names(&studio.app.collab.filter_statuses)[..2], ["All statuses", "Open"]);
    assert_eq!(names(&studio.app.collab.filter_people), ["Everyone", "ann", "bob"]);
}

#[test]
fn the_pane_leaves_connecting_and_syncing_to_the_bcf_tab_and_keeps_the_fields() {
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Collaborator));
    studio.app.collab.server = Default::default();
    studio.app.collab.setup_open = true;
    let summary = accessibility(&studio).summary();
    // the sharing through a folder is still set up in the pane
    assert!(summary.contains(&"Button: Choose folder".to_string()), "{summary:?}");
    // connecting and syncing are in the ribbon once; the pane no longer holds them
    let count = |what: &str| summary.iter().filter(|s| s.as_str() == what).count();
    assert_eq!(count("Button: Connect"), 1, "{summary:?}");
    assert_eq!(count("Button: Sync"), 1, "{summary:?}");
    assert_eq!(count("Button: Stop"), 0, "{summary:?}");
    // the commands are on the tab
    let bcf = ribbon_ids(&studio, RibbonPage::Bcf);
    for id in ["bcf.server-setup", "bcf.server-connect", "bcf.server-sync", "bcf.server-off"] {
        assert!(bcf.contains(&id), "{id}: {bcf:?}");
    }
}

#[test]
fn leaving_the_modeller_ends_its_tool_in_every_project() {
    use crate::app::modeller::ModelTool;
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Modeller));
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    let _ = studio.update(Msg::App(Message::ModelTool(Some((ModelTool::Wall, "Wall")))));
    // a second project with a tool on, then back to the first
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    let _ = studio.update(Msg::App(Message::ModelTool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")))));
    assert_eq!(studio.tabs.len(), 2);
    let _ = studio.update(Msg::SelectProject(0));
    assert!(studio.app.modeller.tool.is_some());
    let _ = studio.update(Msg::Product(Product::Viewer));
    assert!(studio.app.modeller.tool.is_none());
    assert!(studio.parked.iter().all(|(_, a)| a.modeller.tool.is_none()));
    // the project and its model stay
    assert!(studio.app.model.is_some());
}

#[test]
fn the_sun_of_the_3d_view_is_kept_with_its_day_and_time() {
    use suite_domain::view3d::sun::Sun;
    let dir = std::env::temp_dir().join(format!("o3v-sun-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut studio = Studio::new(App::default()).with_settings_in(dir.clone());
    assert!(studio.app.sun_towards().is_none(), "off to start with");
    for message in [Message::ToggleSun, Message::SunDay(355), Message::SunTime(12 * 60 + 30)] {
        let _ = studio.update(Msg::App(message));
    }
    // (the preferences are written with the message after the change)
    let _ = studio.update(Msg::App(Message::Escape));
    let kept = Sun { on: true, day: 355, minutes: 750 };
    let again = Studio::new(App::default()).with_settings_in(dir.clone());
    assert_eq!((studio.prefs.sun, again.app.sun), (kept, kept));
    // low in the south at noon in winter, over the Netherlands where no model says where it lies
    let to = again.app.sun_towards().unwrap();
    assert!(to.y < -0.9 && (0.2..0.3).contains(&to.z), "{to}");
    assert_eq!(suite_app::app::common::sun::said(kept, Language::Dutch), ("21 december".to_string(), "12:30".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_product_chosen_last_shows_at_the_next_start() {
    let dir = std::env::temp_dir().join(format!("o3v-products-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut studio = Studio::new(App::default()).with_settings_in(dir.clone());
    studio.set_product(Product::Validator);
    let again = Studio::new(App::default()).with_settings_in(dir.clone());
    assert_eq!(again.product(), Product::Validator);
    let _ = std::fs::remove_dir_all(&dir);
    // older preferences have no product: the Viewer
    let prefs: Prefs = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
    assert_eq!(prefs.product, Product::Viewer);
}

#[test]
fn ifcx_is_a_product_of_its_own_and_shows_the_project_as_ifcx() {
    // not a tab of the Modeller's ribbon: on the switch, for every project
    assert!(Product::ALL.iter().all(|p| (*p == Product::Ifcx) == p.pages().contains(&RibbonPage::Ifcx)));
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    let _ = studio.update(Msg::Product(Product::Ifcx));
    assert_eq!((studio.product(), studio.ribbon_page()), (Product::Ifcx, RibbonPage::Ifcx));
    assert!(studio.app.ifc.full && studio.app.ifc.shown && studio.app.ifc.structure.is_some(), "the project's IFCX fills the workspace");
    // another product gives the views back
    let _ = studio.update(Msg::Product(Product::Viewer));
    assert!(!studio.app.ifc.full && !studio.app.ifc.shown);
    // without a model there is nothing to show yet, and no error either
    let mut empty = Studio::new(App::default());
    let _ = empty.update(Msg::Product(Product::Ifcx));
    assert!(!empty.app.ifc.full && !matches!(empty.app.status, Status::Error(_)));
}

#[test]
fn the_product_chooser_stays_a_menu_at_every_width() {
    let mut studio = Studio::new(App::default());
    studio.products = vec![Product::Viewer, Product::Modeller];
    studio.set_product(Product::Modeller);
    for width in [800.0, 1280.0, 1920.0, 3840.0] {
        studio.width = width;
        let names = accessibility(&studio).summary();
        assert!(names.iter().any(|n| n == "ComboBox: Modeller"), "{width}: {names:?}");
        assert!(!names.iter().any(|n| n == "Tab: Modeller"));
    }
}

#[test]
fn a_build_of_one_product_shows_it_without_the_switch() {
    let mut studio = Studio::new(App::default());
    studio.products = vec![Product::Modeller];
    // what the preferences say does not count when the build lacks it
    assert_eq!(studio.product(), Product::Modeller);
    studio.set_product(Product::Viewer);
    assert_eq!(studio.product(), Product::Modeller);
    let names = accessibility(&studio).summary();
    assert!(!names.iter().any(|n| n == "Tab: Validator" || n == "Tab: PointCloud"), "{names:?}");
    assert!(names.contains(&"Tab: Model".to_string()), "{names:?}");
    // a product binary: its own name in the title and About
    let alone = Studio::new(App::default()).with_edition(Edition::Only(Product::Validator));
    assert_eq!((alone.products.clone(), alone.product(), alone.title()), (vec![Product::Validator, Product::Takeoff, Product::Collaborator], Product::Validator, format!("Open BIM Validator {SHOWN_VERSION}")));
    assert_eq!(Studio::new(App::default()).title(), format!("Open BIM Suite {SHOWN_VERSION}"));
}

#[test]
fn keys_go_through_the_command_list() {
    use iced::keyboard::{Key, Modifiers};
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("g".into()), modifiers: Modifiers::empty() }));
    assert!(!studio.app.grid || App::default().grid != studio.app.grid);
    let left = studio.prefs.left;
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("1".into()), modifiers: Modifiers::CTRL }));
    assert_eq!(studio.prefs.left, !left);
}

#[test]
fn tab_on_a_modelled_element_opens_edit_mode_and_its_keys_are_its_own() {
    use iced::keyboard::{Key, Modifiers};
    use openaec_ui::keyboard::Navigation;
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    // a column: Tab on a floor or a wall opens its sketch, on any other element its points
    let column = studio.app.modeller.model.iter().find(|e| matches!(e.shape, bim_core::Shape::Linear(_))).map(|e| e.id).expect("the demo building has a column or a beam");
    studio.app.select_modelled(column);
    let before = studio.app.modeller.model.clone();
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    let _ = studio.update(Msg::App(Message::DeletePicked));
    let _ = studio.update(Msg::App(Message::Undo));
    assert!(studio.app.modeller.edit.is_none() && studio.app.handles_shown().is_none());
    assert_eq!(studio.app.modeller.model, before);
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::ContextMenu(crate::app::MenuItem::ClearSelection)));
    // nothing selected: Tab moves the focus, edit mode stays shut
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.edit.is_none());
    studio.app.select_modelled(column);
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.edit.is_some(), "Tab edits the points of a linear element");
    // G is edit mode's, not the grid's
    let grid = studio.app.grid;
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("a".into()), modifiers: Modifiers::empty() }));
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("g".into()), modifiers: Modifiers::empty() }));
    assert_eq!(studio.app.grid, grid);
    assert!(studio.app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_some()), "G grabbed the points A picked");
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Named(iced::keyboard::key::Named::Escape), modifiers: Modifiers::empty() }));
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.edit.is_none(), "Tab leaves");
}

#[test]
fn w_a_s_d_walk_in_the_validator_and_in_the_modeller_while_looking_around() {
    use crate::viewport::Navigate;
    use iced::keyboard::{Key, Modifiers};
    let press = |c: &str| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: Modifiers::empty() });
    let mut app = App::default();
    app.set_model(std::sync::Arc::new(crate::model::Model::new(PathBuf::from("box.obj"), "OBJ", Vec::new())));
    let mut studio = Studio::new(app);
    for product in [Product::Viewer, Product::Validator] {
        studio.set_product(product);
        let mode = studio.app.mode;
        let _ = studio.update(press("w"));
        assert!(studio.app.is_walking(), "{product:?}: W walks");
        assert_eq!(studio.app.mode, mode, "{product:?}: W is no longer the wireframe");
        let _ = studio.update(Msg::App(Message::WalkStop));
    }
    // the render modes moved to 4, 5 and 6, beside the views on 0 to 3
    let _ = studio.update(press("5"));
    assert_eq!(studio.app.mode, RenderMode::Wireframe);
    // in the Modeller a letter is a tool, unless the right button looks around
    studio.set_product(Product::Modeller);
    let _ = studio.update(press("d"));
    assert!(!studio.app.is_walking());
    let _ = studio.update(Msg::App(Message::Navigate(Navigate::Hold { x: 100.0, y: 100.0 })));
    let _ = studio.update(press("d"));
    assert!(studio.app.is_walking(), "D walks while looking around");
}

#[test]
fn tapping_di_uses_dimensions_in_the_model_and_on_paper() {
    use iced::keyboard::{Key, Modifiers};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let di = |studio: &mut Studio| {
        let down = |key: &str| Msg::KeyDown(KeyPress { key: Key::Character(key.into()), modifiers: Modifiers::empty() });
        let _ = studio.update(down("d"));
        let _ = studio.update(Msg::App(Message::walk('d', false, false).unwrap()));
        let _ = studio.update(down("i"));
        assert!(!studio.app.is_walking() && !studio.app.modeller.grid_tool && studio.app.modeller.tool.is_none());
    };
    di(&mut studio);
    assert_eq!(studio.app.measure.tool, Some(crate::measure::Tool::Dimension));
    let _ = studio.update(Msg::App(Message::Escape));
    let level = studio.app.document.levels()[0].path.as_str().into();
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    di(&mut studio);
    assert!(studio.app.dimension_tool && studio.app.measure.tool.is_none());
}

#[test]
fn held_wasd_moves_in_3d_and_tapping_wa_still_draws_a_wall() {
    use iced::keyboard::{Key, Modifiers};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let down = |key: char| Msg::KeyDown(KeyPress { key: Key::Character(key.to_string().into()), modifiers: Modifiers::empty() });
    let up = |key: char| Msg::App(Message::walk(key, false, false).unwrap());
    for key in "wasd".chars() {
        let _ = studio.update(down(key));
        studio.start_movement(Instant::now() + Duration::from_millis(170));
        assert!(studio.app.is_walking());
        let _ = studio.update(up(key));
        assert!(!studio.app.is_walking());
        assert!(studio.app.modeller.tool.is_none());
    }
    let _ = studio.update(down('w'));
    let _ = studio.update(Msg::App(Message::WalkStop));
    assert!(studio.movement_keys.is_empty());
    for key in ['w', 'a'] {
        let _ = studio.update(down(key));
        let _ = studio.update(up(key));
    }
    assert!(matches!(studio.app.modeller.tool, Some((crate::app::modeller::ModelTool::Wall, _))));
}

#[test]
fn tl_shows_the_drawings_with_thin_lines_and_back_and_is_kept() {
    let mut studio = modeller();
    for on in [true, false] {
        letter(&mut studio, 't');
        letter(&mut studio, 'l');
        let _ = studio.view();
        assert_eq!((studio.app.thin_lines, studio.prefs.thin_lines, suite_app::pen::is_thin()), (on, on, on));
    }
    assert!(studio.command("view.thin-lines").description().contains("(TL)"));
}

#[test]
fn vv_and_vg_show_what_the_view_shows_with_nothing_picked() {
    for second in ['v', 'g'] {
        let mut studio = modeller();
        studio.app.add_demo_building();
        let id = studio.app.modeller.model.iter().next().unwrap().id;
        studio.app.select_modelled(id);
        studio.prefs.right = false;
        letter(&mut studio, 'v');
        letter(&mut studio, second);
        assert!(studio.prefs.right && studio.app.selected_modelled().is_empty(), "V{second}");
        let _ = studio.view();
    }
}

#[test]
fn f4_frees_the_next_click_of_snaps_and_the_snaps_and_angles_are_kept() {
    use crate::app::modeller::snaps::Snap;
    use iced::keyboard::{key::Named as NamedKey, Key, Modifiers};
    let mut studio = modeller();
    let press = |studio: &mut Studio, key: NamedKey| {
        let _ = studio.update(Msg::KeyDown(KeyPress { key: Key::Named(key), modifiers: Modifiers::empty() }));
    };
    press(&mut studio, NamedKey::F4);
    assert!(studio.app.modeller.snaps_off_once);
    press(&mut studio, NamedKey::F4);
    assert!(!studio.app.modeller.snaps_off_once);
    // a snap switched off and a step of 30 degrees are in the preferences
    let _ = studio.update(Msg::App(Message::SnapToggle(Snap::Middle)));
    let _ = studio.update(Msg::App(Message::AngleStep(30.0)));
    // what changed is written with the message after it
    let _ = studio.update(Msg::App(Message::WalkStop));
    assert!(!studio.prefs.snaps.is(Snap::Middle) && studio.prefs.snaps.is(Snap::End));
    assert_eq!(studio.prefs.angles.step, 30.0);
    // F3 puts them all off for now: what is kept stays
    press(&mut studio, NamedKey::F3);
    assert!(!studio.app.modeller.snaps.is(Snap::End) && studio.prefs.snaps.is(Snap::End));
    let kept: Prefs = serde_json::from_str(&serde_json::to_string(&studio.prefs).unwrap()).unwrap();
    assert_eq!((kept.snaps, kept.angles), (studio.prefs.snaps, studio.prefs.angles));
}

#[test]
fn shift_with_w_runs_at_once_and_shift_on_the_way_changes_the_pace() {
    use iced::keyboard::{Key, Modifiers};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let down = |key: &str, modifiers| Msg::KeyDown(KeyPress { key: Key::Character(key.into()), modifiers });
    let _ = studio.update(down("W", Modifiers::SHIFT));
    assert!(studio.app.is_walking() && studio.app.walking.fast, "no waiting for a second letter");
    // Shift let go: it walks on; pressed again: it runs
    let _ = studio.update(Msg::App(Message::Modifiers(Modifiers::empty())));
    assert!(studio.app.is_walking() && !studio.app.walking.fast);
    let _ = studio.update(Msg::App(Message::Modifiers(Modifiers::SHIFT)));
    assert!(studio.app.walking.fast);
    let _ = studio.update(Msg::App(Message::walk('W', false, true).unwrap()));
    assert!(!studio.app.is_walking() && studio.app.modeller.tool.is_none());
}

/// A drag from point to point of the window goes through the widgets, step by step.
#[test]
fn a_drag_over_the_window_pulls_the_splitter_under_it() {
    let mut studio = Studio::new(App::default());
    let size = iced::Size::new(1400.0, 900.0);
    let was = studio.prefs.left_width;
    // the splitter lies somewhere past the left panel: found by its first press
    let y = 500.0;
    let grip = (0..40).map(|k| was + k as f32 / 2.0 - 5.0).find(|x| {
        let (said, _) = studio.ui_drag(Point::new(*x, y), Point::new(*x, y), size);
        said.iter().any(|m| m.starts_with("SplitterPress"))
    }).expect("the splitter");
    let (said, _) = studio.ui_drag(Point::new(grip, y), Point::new(grip + 60.0, y), size);
    assert!(said.iter().any(|m| m.starts_with("SplitterRelease")), "{said:?}");
    assert!((studio.prefs.left_width - was - 60.0).abs() < 1.0, "{was} {}", studio.prefs.left_width);
}

#[test]
fn a_splitter_drag_follows_the_cursor_within_bounds() {
    let mut studio = Studio::new(App::default());
    let start = studio.prefs.left_width;
    let _ = studio.update(Msg::SplitterPress(Side::Left));
    let _ = studio.update(Msg::SplitterMove(Point::new(300.0, 10.0)));
    let _ = studio.update(Msg::SplitterMove(Point::new(340.0, 10.0)));
    assert_eq!(studio.prefs.left_width, start + 40.0);
    let _ = studio.update(Msg::SplitterMove(Point::new(5000.0, 10.0)));
    assert_eq!(studio.prefs.left_width, PANEL_MAX);
    let _ = studio.update(Msg::SplitterRelease);
    assert!(studio.drag.is_none());
}

#[test]
fn a_window_folded_to_the_taskbar_keeps_the_size_it_had() {
    let mut studio = Studio::new(App::default());
    let size = iced::Size::new(1536.0, 900.0);
    let _ = studio.update(Msg::Sized(size));
    let _ = studio.update(Msg::Sized(iced::Size::new(0.0, 0.0)));
    assert_eq!(studio.layout_size(), size);
    assert!(!studio.compact());
}

#[test]
fn the_compact_layout_follows_the_width_in_layout_units() {
    let mut studio = Studio::new(App::default());
    // a 1500 px window at interface size 1.5: iced reports 1000 layout units
    let _ = studio.update(Msg::Scale(1.5));
    let _ = studio.update(Msg::Resized(1000.0));
    assert!(!studio.compact());
    // twice the interface size on the same window: 750 units, still room for the panels
    let _ = studio.update(Msg::Scale(2.0));
    assert_eq!(studio.width, 750.0);
    assert!(!studio.compact());
    // a 412 px phone at size 1: compact; at 0.75 the same phone is 549 units wide
    let _ = studio.update(Msg::Scale(1.0));
    let _ = studio.update(Msg::Resized(412.0));
    assert!(studio.compact());
    let _ = studio.update(Msg::Scale(0.75));
    assert!((studio.width - 412.0 / 0.75).abs() < 0.01 && studio.compact());
}

#[test]
fn old_preferences_still_load() {
    let old = r#"{"theme":"Forge","language":"Dutch","scale":1.25,"explorer_visible":false}"#;
    let prefs: Prefs = serde_json::from_str(old).unwrap();
    assert_eq!((prefs.theme(), prefs.language, prefs.scale()), (ThemeId::Light, Language::Dutch, 1.25));
}

#[test]
fn escape_cancels_an_imported_component_grab_while_gr_is_still_possible() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    use crate::{model::{Layer, Model}, selection::Pickable};
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.app.set_model(std::sync::Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![Layer {
        positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.],
        indices: vec![0, 1, 2],
        ..Default::default()
    }])));
    studio.app.click(Some(Pickable::Layer(0)), false);
    let press = |key| Msg::Key(KeyPress { key, modifiers: Modifiers::empty() });
    for suffix in ["", "x1"] {
        let _ = studio.update(press(Key::Character("g".into())));
        assert!(studio.app.moving_imported());
        for c in suffix.chars() { let _ = studio.update(press(Key::Character(c.to_string().into()))); }
        let _ = studio.update(press(Key::Named(Named::Escape)));
        assert!(studio.app.modeller.edit.is_none());
        assert!(studio.app.modeller.mesh_changes.is_empty());
    }
}

#[test]
fn f8_switches_ortho_f10_polar_f3_the_snaps_of_objects_and_x_holds_the_line_while_drawing() {
    use crate::app::modeller::snaps::{AxisHold, Snap};
    use iced::keyboard::{key::Named, Key, Modifiers};
    let named = |n: Named| Msg::Key(KeyPress { key: Key::Named(n), modifiers: Modifiers::empty() });
    let press = |c: &str| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: Modifiers::empty() });
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.app.new_model("Level 0");
    assert!(studio.app.modeller.snaps.ortho);
    let _ = studio.update(named(Named::F8));
    assert!(!studio.app.modeller.snaps.ortho, "F8 switches Ortho off");
    let _ = studio.update(named(Named::F8));
    assert!(studio.app.modeller.snaps.ortho);
    assert!(!studio.app.modeller.snaps.polar);
    let _ = studio.update(named(Named::F10));
    assert!(studio.app.modeller.snaps.polar, "F10 switches polar tracking on");
    let _ = studio.update(named(Named::F10));
    assert!(!studio.app.modeller.snaps.polar);
    let _ = studio.update(named(Named::F3));
    assert!(!studio.app.modeller.snaps.end && !studio.app.modeller.snaps.grid, "F3 puts the snaps of objects off");
    let _ = studio.update(named(Named::F3));
    assert!(studio.app.modeller.snaps.end && studio.app.modeller.snaps.grid, "and back on");
    // X holds the line only while a tool draws
    let _ = studio.update(press("x"));
    assert!(studio.app.modeller.axis_hold.is_none());
    studio.app.set_model_tool(Some((suite_modeller::ModelTool::Wall, "Wall")));
    studio.app.modeller.points.push(glam::DVec3::ZERO);
    let _ = studio.update(press("x"));
    assert_eq!(studio.app.modeller.axis_hold, Some(AxisHold::X));
    assert!(studio.app.modeller.snaps.is(Snap::Ortho));
    // < starts the angle after a length
    let _ = studio.update(press("3"));
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character("<".into()), modifiers: Modifiers::SHIFT }));
    assert_eq!(studio.app.modeller.length_typed, "3<");
}

/// Every command that is defined can be reached: from a ribbon group of some product, by a
/// shortcut, or from a control the views name by its id (the backstage, panels, status bar).
#[test]
fn every_defined_command_is_reachable() {
    let mut studio = Studio::new(App::default());
    let mut on_ribbon: std::collections::HashSet<&'static str> = std::collections::HashSet::new();
    for product in Product::ALL {
        studio.set_product(product);
        for page in product.pages() {
            for (_, parts) in studio.ribbon_groups_of(*page) {
                on_ribbon.extend(parts.iter().flat_map(RibbonPart::ids));
            }
        }
    }
    // the shell's own views name commands too: a literal id in them is a control
    let views = [include_str!("view.rs"), include_str!("mod.rs"), include_str!("products.rs"), include_str!("projects.rs"), include_str!("ui_control.rs"), include_str!("update.rs"), include_str!("feedback.rs")].concat();
    let mut unreachable = Vec::new();
    for command in studio.commands() {
        let named = views.contains(&format!("\"{}\"", command.id));
        // by design not on a ribbon: the backstage's own rows, the product tabs made from a
        // list, and the door and window that the Frame button replaces
        let elsewhere = ["file.save-project", "file.export-step", "file.export-ifc4x3", "model.door", "model.window"].contains(&command.id) || command.id.starts_with("product.");
        if !on_ribbon.contains(command.id) && command.shortcut_label().is_none() && !named && !elsewhere {
            unreachable.push(command.id);
        }
    }
    assert!(unreachable.is_empty(), "commands on no ribbon group, shortcut or control: {unreachable:?}");
}

/// Every button, menu row and shortcut is run by its name too (`app.button`), as a click does.
#[test]
fn every_button_is_run_by_its_name() {
    use serde_json::{json, Value};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let ask = |studio: &mut Studio, args: Value| {
        let (call, answer) = crate::remote::RemoteCall::new("ui_button", args);
        let _ = studio.update(Msg::App(Message::Remote(call)));
        answer.try_recv().expect("an answer at once")
    };
    let names = ask(&mut studio, json!({})).unwrap();
    assert_eq!(names["names"].as_array().unwrap().len(), studio.commands().len());
    // the best first, and at most as many as asked for
    let found = ask(&mut studio, json!({ "search": "view.wireframe", "max": 1 })).unwrap();
    assert_eq!((found["buttons"][0]["id"].as_str(), found["buttons"][0]["on"].as_bool()), (Some("view.wireframe"), Some(false)));
    let pressed = ask(&mut studio, json!({ "id": "view.wireframe" })).unwrap();
    assert_eq!((pressed["pressed"]["on"].as_bool(), studio.app.mode), (Some(true), RenderMode::Wireframe));
    // what the window would not do is refused with the reason
    assert!(ask(&mut studio, json!({ "id": "view.nothing" })).unwrap_err().contains("no button"));
    let grey = studio.commands().into_iter().find(|c| !c.enabled).unwrap();
    assert!(ask(&mut studio, json!({ "id": grey.id })).unwrap_err().contains("cannot be used now"));
    // without a window nobody can choose a file
    studio.app.remote.enabled = false;
    assert!(ask(&mut studio, json!({ "id": "file.open" })).unwrap_err().contains("file_path"));
}

/// A field below the end of its pane takes Enter as one that shows does: what was typed into it by
/// a remote command would else never be taken.
#[test]
fn a_key_reaches_a_field_below_the_end_of_its_pane() {
    use bim_core::{element::PointDef, Element, PointRole, Shape};
    use glam::DVec3;
    use serde_json::json;
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    let shape = Shape::Point(PointDef { at: DVec3::new(0.0, 0.0, 2.0), rotation: 0.0, size: DVec3::new(0.3, 0.3, 0.1), opening: None, mirrored: false, role: PointRole::AirTerminal });
    let model = &mut studio.app.modeller.model;
    let id = model.add(Element::in_project(&model.grid.clone(), "Terminal", None, shape)).unwrap();
    studio.app.show_modelled();
    studio.app.select_modelled(id);
    // (the size of the window, which is asked for when it is not known)
    let _ = studio.update(Msg::Sized(iced::Size::new(1280.0, 800.0)));
    studio.sized = true;
    let mut ask = |cmd: &str, args: serde_json::Value| {
        let (call, answer) = crate::remote::RemoteCall::new(cmd, args);
        let _ = studio.update(Msg::App(Message::Remote(call)));
        answer.try_recv().expect("an answer at once").unwrap()
    };
    let shown = ask("ui_controls", json!({}));
    let field = shown["controls"].as_array().unwrap().iter().find(|c| c["name"].as_str().is_some_and(|n| n.ends_with("(m³/h)"))).expect("the field of the flow").clone();
    assert!(field["bounds"][1].as_f64() > shown["size"][1].as_f64(), "it lies below the window: {field}");
    ask("ui_type", json!({ "name": field["name"], "text": "600" }));
    let done = ask("ui_key", json!({ "name": field["name"], "key": "Enter" }));
    assert_eq!(done["answered"], json!(true), "{done}");
    assert_eq!(studio.app.modeller.model.get(id).unwrap().flow, Some(600.0));
}

/// The kinds of a clash rule are one pick list that fits the right pane, not a row of seven
/// buttons that runs out of width.
#[test]
fn the_kind_of_a_clash_rule_is_a_pick_list_that_fits_the_pane() {
    use suite_validator::panel::{Event, Tab};
    use crate::app::ext::*;
    for (language, name) in [(Language::Dutch, "Soort regel"), (Language::English, "Rule kind")] {
        for width in [1280.0, 900.0] {
            let mut app = App::default();
            let _ = app.collab_update(Event::Tab(Tab::Clashes));
            let _ = app.collab_update(Event::ShowClashAdvanced(true));
            let _ = app.collab_update(Event::AddClashRule);
            let mut studio = Studio::new(app);
            studio.prefs.language = language;
            studio.width = width;
            studio.set_product(Product::Validator);
            // (the pop-up lies in the middle of the window: laid out as wide as that is)
            let found = accessibility_at(&studio, width);
            let kinds: Vec<_> = found.nodes.iter().filter(|f| f.node.name.ends_with(name)).collect();
            assert!(!kinds.is_empty(), "{language:?} {width}: {:?}", found.summary());
            for kind in kinds {
                let bounds = kind.bounds;
                assert!(bounds.width >= 80.0 && bounds.x >= 0.0 && bounds.x + bounds.width <= width, "{language:?} {width}: {bounds:?}");
            }
            assert!(!found.summary().iter().any(|n| n.ends_with(" Moet") || n.ends_with(" Must")), "no row of kind buttons");
        }
    }
}

/// Both elevations and the underlay and edit buttons fit on a single level row.
#[test]
fn a_level_row_with_peil_and_nap_keeps_its_buttons_whole() {
    use crate::app::ExplorerTab;
    for language in [Language::Dutch, Language::English] {
        let mut app = App::default();
        app.add_demo_building();
        app.document.set_reference_height(Some(1.5)).unwrap();
        app.document.set_level_basis(bim_core::LevelBasis::Both);
        app.explorer_tab = ExplorerTab::Levels;
        let mut studio = Studio::new(app);
        studio.prefs.language = language;
        studio.prefs.left = true;
        studio.set_product(Product::Modeller);
        let top = studio.app.document.levels().last().unwrap();
        let found = accessibility(&studio);
        let bounds = |name: String| found.nodes.iter().find(|f| f.node.name == name)
            .unwrap_or_else(|| panic!("missing {name}")).bounds;
        let underlay = bounds(format!("{} {}", language.text("Onderlegger", "Underlay"), top.name));
        let edit = bounds(format!("{} {}", language.text("Bewerken", "Edit"), top.name));
        let mut ui = iced_test::simulator(studio.view());
        let elevation = format!("{} m", studio.app.document.level_label(top.elevation));
        let height = ui.find(elevation.as_str()).expect("the height of the highest level").visible_bounds().unwrap_or_default();
        assert!(underlay.width >= 20. && edit.width >= 20. && height.width > 0., "{language:?} {underlay:?} {edit:?} {height:?}");
        assert!(underlay.x + underlay.width <= edit.x && (underlay.center_y() - edit.center_y()).abs() <= 1.);
        assert!((height.center_y() - underlay.center_y()).abs() <= 2., "{language:?} {underlay:?} {height:?}");
    }
}

/// A long status message is cut to the room the bar has beside the version and the snaps, and
/// says all of it in a tooltip; a short one is left alone.
#[test]
fn a_long_status_message_is_one_line_with_the_whole_text_in_a_tooltip() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.width = 1280.0;
    studio.app.status = Status::Error(bim_core::options::OptionsRefusal::ViewOnly.reason().to_string());
    let (line, full) = studio.status_line();
    let full = full.expect("cut");
    assert_eq!(full, studio.status_text());
    assert!(line.ends_with('…') && line.chars().count() < full.chars().count(), "{line}");
    // 11 px text, about 6.5 px a character, beside the version, the snaps and the lamp
    assert!(line.chars().count() as f32 * 6.5 < 1280.0 - 640.0 - 150.0, "{line}");
    studio.app.status = Status::Ready;
    assert_eq!(studio.status_line(), ("Gereed".to_string(), None));
}

#[test]
fn what_the_app_says_about_a_file_and_its_tab_is_in_the_language_of_the_window() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::Dutch;
    // the shell tells the app the language, as every update and view does
    crate::app::set_ui_language(studio.prefs.language);
    studio.app.set_scene(std::sync::Arc::new(crate::model::Model::new(PathBuf::from("box.obj"), "OBJ", Vec::new())));
    let said = studio.status_text();
    assert!(said.starts_with("box.obj geladen in "), "{said}");
    assert!(said.ends_with(" s") && said.contains(','), "a decimal comma: {said}");
    // two models together: so in the title, on the status bar and on the tab
    let one = |name: &str| std::sync::Arc::new(crate::model::Model::new(PathBuf::from(name), "OBJ", Vec::new()));
    studio.app.set_scene(std::sync::Arc::new(crate::model::Model::combine(&[one("a.obj"), one("b.obj")])));
    assert!(studio.title().starts_with("2 modellen · "), "{}", studio.title());
    assert!(studio.status_text().starts_with("2 modellen geladen in "), "{}", studio.status_text());
    assert_eq!(Studio::shown_model_name("3 models", Language::Dutch), "3 modellen");
    assert_eq!(Studio::shown_model_name("3 models", Language::English), "3 models");
    assert_eq!(Studio::shown_model_name("huis.ifc", Language::Dutch), "huis.ifc");
    studio.prefs.language = Language::English;
    crate::app::set_ui_language(Language::English);
    studio.app.set_scene(std::sync::Arc::new(crate::model::Model::new(PathBuf::from("box.obj"), "OBJ", Vec::new())));
    assert!(studio.status_text().starts_with("Loaded box.obj in "));
}

#[test]
fn the_foundation_group_draws_a_driving_zone() {
    let mut app = App::default();
    app.new_model("Ground");
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    assert_eq!(model_group_with(&studio, "model.zone"), ["model.pile", "model.zone", "model.assign-zone"]);
    let group = studio.ribbon_groups_of(RibbonPage::Model).into_iter().find(|g| g.1.iter().any(|p| p.ids().contains(&"model.zone"))).unwrap().0;
    assert_eq!(group, studio.l().text("Fundering", "Foundation"));
    assert!(studio.command("model.zone").enabled);
    // the button opens the zone's sketch, with no tool strip; pressed again it closes it
    let press = |studio: &mut Studio| {
        let _ = studio.update(studio.command("model.zone").message);
    };
    press(&mut studio);
    assert!(studio.app.modeller.sketch.as_ref().is_some_and(|s| s.zone));
    assert!(studio.app.modeller.tool.is_none());
    assert!(studio.command("model.zone").kind == openaec_ui::design::command::CommandKind::Mode(true));
    press(&mut studio);
    assert!(studio.app.modeller.sketch.is_none());
}

#[test]
fn piles_and_one_zone_selected_are_assigned_to_the_zone_from_the_foundation_group() {
    use bim_core::pile::{DrivingZone, ZoneLink};
    use bim_core::{Element, LinearDef, ProfileDef, Shape};
    use glam::{DVec2, DVec3};
    let mut app = App::default();
    app.new_model("Ground");
    let pile = |app: &mut App, x: f64| {
        let l = LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, -18.93), end: DVec3::new(x, 0.0, -0.93), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 };
        let mut e = Element::in_project(&app.modeller.model.grid, "Pile", None, Shape::Linear(l));
        e.kind_data.pile_data_mut();
        app.modeller.model.add(e).unwrap()
    };
    let (p, q) = (pile(&mut app, 0.0), pile(&mut app, 2.0));
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(6.0, -1.0), DVec2::new(6.0, 2.0), DVec2::new(-1.0, 2.0)];
    let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: None }.element(&app.modeller.model.grid, "Zone A", None, outline, 0.25);
    let zone = app.modeller.model.add(zone).unwrap();
    app.show_modelled();
    app.settle_modelled();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    assert_eq!(model_group_with(&studio, "model.assign-zone"), ["model.pile", "model.zone", "model.assign-zone"]);
    // (the buttons are made again after a change of the selection)
    let fresh = |studio: &mut Studio| *studio.commands_kept.lock().unwrap() = None;
    // piles alone, or a zone alone, have nothing to assign
    studio.app.select_modelled_all(&[p, q]);
    fresh(&mut studio);
    assert!(!studio.command("model.assign-zone").enabled);
    studio.app.select_modelled(zone);
    fresh(&mut studio);
    assert!(!studio.command("model.assign-zone").enabled);
    // two piles and the zone: the button assigns the piles; they keep their values until locked
    studio.app.select_modelled_all(&[p, q, zone]);
    fresh(&mut studio);
    assert!(studio.command("model.assign-zone").enabled);
    let _ = studio.update(studio.command("model.assign-zone").message);
    let m = &studio.app.modeller.model;
    assert_eq!(m.pile_values(p).unwrap().zone, Some(ZoneLink { zone, locked: false }));
    assert_eq!(m.pile_values(q).unwrap().zone, Some(ZoneLink { zone, locked: false }));
    assert_eq!(m.pile_values(p).unwrap().levels.head, -0.93);
    assert_eq!(m.piles_of_zone(zone).len(), 2);
    // one step takes both back
    let _ = studio.update(Msg::App(Message::Undo));
    assert!(studio.app.modeller.model.piles_of_zone(zone).is_empty());
}

/// The button that registers a column as a pile and the checkbox that locks a pile to its zone are
/// controls like the others: a screen reader gets a name for each.
#[test]
fn the_pile_controls_of_the_properties_have_a_name() {
    use bim_core::pile::DrivingZone;
    use bim_core::{Element, LinearDef, ProfileDef, Shape};
    use glam::{DVec2, DVec3};
    let mut app = App::default();
    app.new_model("Ground");
    // (a column that ends below the level is taken for a pile, so the column stands above it)
    let linear = |app: &mut App, x: f64, z: f64| {
        let l = LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, z), end: DVec3::new(x, 0.0, z + 3.0), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 };
        Element::in_project(&app.modeller.model.grid, "Member", None, Shape::Linear(l))
    };
    let column = {
        let e = linear(&mut app, 4.0, 1.0);
        app.modeller.model.add(e).unwrap()
    };
    let pile = {
        let mut e = linear(&mut app, 0.0, -3.0);
        e.kind_data.pile_data_mut();
        app.modeller.model.add(e).unwrap()
    };
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(2.0, -1.0), DVec2::new(2.0, 2.0), DVec2::new(-1.0, 2.0)];
    let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: None }.element(&app.modeller.model.grid, "Zone A", None, outline, 0.25);
    let zone = app.modeller.model.add(zone).unwrap();
    app.modeller.model.assign_to_zone(pile, zone, false).unwrap();
    app.show_modelled();
    app.settle_modelled();
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::English;
    studio.set_product(Product::Modeller);
    studio.prefs.right = true;
    studio.app.select_modelled(column);
    let names = accessibility(&studio).summary();
    assert!(names.contains(&"Button: Register as pile".to_string()), "{names:?}");
    studio.app.select_modelled(pile);
    let names = accessibility(&studio).summary();
    assert!(names.contains(&"CheckBox: Locked to zone".to_string()), "{names:?}");
    // in Dutch they are named in Dutch
    studio.prefs.language = Language::Dutch;
    studio.app.select_modelled(column);
    assert!(accessibility(&studio).summary().contains(&"Button: Opnemen in paalstaat".to_string()));
}

/// The wall tool with its first point set: digits typed on the keyboard make the preview that long
/// at once, Enter places exactly that wall, and one undo takes it away.
#[test]
fn a_length_typed_with_the_wall_tool_shows_in_the_preview_and_enter_places_it_in_one_step() {
    use crate::app::modeller::ModelTool;
    use iced::keyboard::{Key, Modifiers};
    let key = |k: Key| Msg::Key(KeyPress { key: k, modifiers: Modifiers::empty() });
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = glam::Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app.modeller.in_modeller = true;
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio.app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let (sx, sy) = studio.app.on_screen(glam::DVec3::new(1.0, 1.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = studio.update(Msg::App(Message::Navigate(crate::viewport::Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false })));
    // the cursor lies in +x, a metre from the first point
    studio.app.modeller.cursor = Some(glam::DVec3::new(2.0, 1.0, 0.0));
    let width = |app: &App| {
        let o = app.placing_overlay(iced::Color::BLACK).unwrap();
        let all: Vec<glam::Vec3> = o.faces.iter().flatten().flatten().copied().collect();
        all.iter().map(|p| p.x).fold(f32::MIN, f32::max) - all.iter().map(|p| p.x).fold(f32::MAX, f32::min)
    };
    assert!((width(&studio.app) - 1.0).abs() < 1e-4);
    for c in "3500".chars() {
        let _ = studio.update(key(Key::Character(c.to_string().into())));
    }
    assert!((width(&studio.app) - 3.5).abs() < 1e-4, "the preview is as long as what was typed: {}", width(&studio.app));
    // a digit taken back with Backspace
    let _ = studio.update(Msg::App(Message::DeletePicked));
    assert!((width(&studio.app) - 0.35).abs() < 1e-4, "{}", width(&studio.app));
    let _ = studio.update(key(Key::Character("0".into())));
    let before = studio.app.modeller.model.iter().count();
    let _ = studio.update(Msg::App(Message::MeasureFinish));
    assert_eq!(studio.app.modeller.model.iter().count(), before + 1);
    let wall = studio.app.modeller.model.iter().last().unwrap().shape_in_project(&studio.app.modeller.model.grid);
    match wall {
        bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start, end, .. }, .. }) => {
            assert!(((end - start).length() - 3.5).abs() < 1e-9 && (end - start).y.abs() < 1e-9, "{start} {end}");
        }
        other => panic!("{other:?}"),
    }
    // the chain goes on clean, and one undo takes the wall away
    assert!(studio.app.modeller.length_typed.is_empty());
    let _ = studio.update(Msg::App(Message::Undo));
    assert_eq!(studio.app.modeller.model.iter().count(), before);
}

/// The tooltip of a command of the Modeller names the letters that give it: its pairs, then its
/// letter alone. Elsewhere those letters mean nothing, so nothing is said.
#[test]
fn the_tooltips_of_the_modeller_name_the_letters_of_their_commands() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let description = |studio: &Studio, id: &str| studio.command(id).description();
    assert!(description(&studio, "model.wall").ends_with("(WA, W)"), "{}", description(&studio, "model.wall"));
    assert!(description(&studio, "model.copy").ends_with("(CO)"), "{}", description(&studio, "model.copy"));
    assert!(description(&studio, "annotate.level").ends_with("(LV)"));
    assert!(description(&studio, "edit.offset").ends_with("(OF)"));
    assert!(description(&studio, "camera.fit").ends_with("(ZA, ZF, ZE)"), "{}", description(&studio, "camera.fit"));
    assert!(description(&studio, "model.mirror").ends_with("(MM, DM)"), "{}", description(&studio, "model.mirror"));
    // a command without letters keeps its own text
    assert_eq!(description(&studio, "file.new"), studio.command("file.new").label);
    let mut viewer = Studio::new(App::default());
    viewer.set_product(Product::Viewer);
    assert!(!description(&viewer, "model.wall").contains("(WA"));
}

/// Two letters typed at once are a command (WA the wall), Esc ends it, and the space bar runs it
/// again; a letter that waits for its pair is dropped by Esc.
#[test]
fn two_letters_start_a_command_esc_ends_it_and_space_runs_it_again() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    let named = |n: Named| Msg::Key(KeyPress { key: Key::Named(n), modifiers: Modifiers::empty() });
    let press = |c: &str| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: Modifiers::empty() });
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.app.new_model("Level 0");
    let tool = |studio: &Studio| studio.app.modeller.tool.map(|t| t.0);
    let _ = studio.update(press("w"));
    let _ = studio.update(press("a"));
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
    let _ = studio.update(named(Named::Escape));
    assert_eq!(tool(&studio), None);
    let _ = studio.update(named(Named::Space));
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
    // Space with the tool on does not start another
    let _ = studio.update(named(Named::Space));
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
    // a letter waiting for its pair goes with Esc, and the tool stays
    let _ = studio.update(press("l"));
    assert_eq!(studio.keys.pending(), Some('l'));
    let _ = studio.update(named(Named::Escape));
    assert_eq!(studio.keys.pending(), None);
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
}

#[test]
fn h_hides_the_selection_and_shift_h_shows_all_again_in_the_modeller_while_shift_i_isolates_it() {
    use iced::keyboard::{Key, Modifiers};
    let key = |c: &str, shift: bool| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: if shift { Modifiers::SHIFT } else { Modifiers::empty() } });
    let mut app = App::default();
    app.add_demo_building();
    app.select_modelled(bim_core::ElementId(2));
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    assert!(studio.app.hidden.is_empty());
    // H: the selected wall goes
    let _ = studio.update(key("h", false));
    let _ = studio.update(Msg::KeyWindow);
    assert!(!studio.app.hidden.is_empty(), "H hides the selection");
    let hidden = studio.app.hidden.len();
    // Shift+H: all of it back (it did not hide once more)
    let _ = studio.update(key("H", true));
    assert!(studio.app.hidden.is_empty(), "Shift+H shows all");
    // I alone is the grid tool; Shift+I isolates: every unit but the selected one is hidden
    studio.app.select_modelled(bim_core::ElementId(2));
    let _ = studio.update(key("I", true));
    assert!(studio.app.hidden.len() > hidden, "Shift+I hides all but the selection");
    assert!(!studio.app.modeller.grid_tool, "and starts no grid tool");
    let _ = studio.update(key("H", true));
    let _ = studio.update(key("i", false));
    // (it waits a moment for the V of IV, the cast-in tool)
    studio.expire_keys(std::time::Instant::now() + std::time::Duration::from_secs(2));
    assert!(studio.app.modeller.grid_tool, "I alone is still the grid tool");
}

/// The sketch's tools, Finish and Cancel are the buttons of a ribbon tab of their own while a
/// sketch is open, not a bar over the view; they end up where Tab, Esc and the two-letter keys do.
#[test]
fn the_sketch_tools_are_a_ribbon_tab_of_their_own_while_a_sketch_is_open() {
    use suite_modeller::sketch::SketchTool;
    use openaec_ui::design::command::CommandKind;
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let ids_of = |studio: &Studio, page: RibbonPage| -> Vec<&'static str> {
        studio.ribbon_groups_of(page).iter().flat_map(|g| g.1.iter()).flat_map(RibbonPart::ids).collect()
    };
    // no sketch: no tab, and the tools are off
    assert!(!studio.ribbon_pages().contains(&RibbonPage::Sketch));
    assert_eq!(studio.ribbon_page(), RibbonPage::Model);
    assert!(!studio.command("sketch.line").enabled && !studio.command("sketch.finish").enabled);
    // the Roof button opens a sketch: the tab is there and shown, with every tool and the two
    // ends, all of them large buttons
    let _ = studio.update(studio.command("model.roof").message);
    assert!(studio.app.modeller.sketch.is_some());
    assert_eq!(studio.ribbon_pages().last(), Some(&RibbonPage::Sketch));
    assert_eq!(studio.ribbon_page(), RibbonPage::Sketch, "the tab is selected when the sketch opens");
    let ids = ids_of(&studio, RibbonPage::Sketch);
    for id in ["sketch.pick", "sketch.line", "sketch.arc", "sketch.circle", "sketch.ellipse", "sketch.spline", "sketch.rectangle", "sketch.trace", "sketch.trim", "sketch.copy", "sketch.finish", "sketch.cancel"] {
        assert!(ids.contains(&id) && studio.command(id).enabled, "{id}: {ids:?}");
    }
    assert!(studio.ribbon_groups_of(RibbonPage::Sketch).iter().flat_map(|g| g.1.iter()).all(|p| matches!(p, RibbonPart::Large(_))));
    // the tools are no longer a group of the Model tab
    assert!(ids_of(&studio, RibbonPage::Model).iter().all(|id| !id.starts_with("sketch.")));
    // a stair's climb line is a tool of a stair's sketch alone
    assert!(!ids.contains(&"sketch.path"));
    // the tool that is on shows so; a press changes it
    assert!(studio.command("sketch.line").kind == CommandKind::Mode(true));
    let _ = studio.update(studio.command("sketch.rectangle").message);
    assert_eq!(studio.app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Rectangle));
    assert!(studio.command("sketch.rectangle").kind == CommandKind::Mode(true) && studio.command("sketch.line").kind == CommandKind::Mode(false));
    let _ = studio.update(studio.command("sketch.spline").message);
    assert_eq!(studio.app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Spline));
    // another tab can be chosen meanwhile; the sketch stays, and so does the tab
    let _ = studio.update(Msg::RibbonTab(1));
    assert_eq!(studio.ribbon_page(), RibbonPage::Draw);
    assert!(studio.ribbon_pages().contains(&RibbonPage::Sketch));
    // Finish asks the sketch to end as Tab does: an empty sketch says why it cannot
    let _ = studio.update(studio.command("sketch.finish").message);
    assert!(studio.app.modeller.sketch.as_ref().is_some_and(|s| s.error.is_some()));
    // Cancel ends the sketch, the tab goes with it, and the tab chosen last stays
    let _ = studio.update(studio.command("sketch.cancel").message);
    assert!(studio.app.modeller.sketch.is_none());
    assert!(!studio.ribbon_pages().contains(&RibbonPage::Sketch));
    assert_eq!(studio.ribbon_page(), RibbonPage::Draw);
    // opened and left on the Sketch tab, the tab that was shown before comes back
    let _ = studio.update(Msg::RibbonTab(0));
    let _ = studio.update(studio.command("model.roof").message);
    assert_eq!(studio.ribbon_page(), RibbonPage::Sketch);
    let _ = studio.update(studio.command("sketch.cancel").message);
    assert_eq!(studio.ribbon_page(), RibbonPage::Model);
    // a stair's sketch has the climb line too
    studio.app.set_model_tool(Some((suite_modeller::ModelTool::Stair, "Stair")));
    studio.app.toggle_stair_sketch();
    assert!(ids_of(&studio, RibbonPage::Sketch).contains(&"sketch.path") && studio.command("sketch.path").enabled);
}

#[test]
fn a_selected_floor_has_an_edit_sketch_button_that_opens_its_outline_as_a_sketch() {
    use openaec_ui::design::command::CommandKind;
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let group_of = |studio: &Studio| -> Vec<&'static str> {
        studio.ribbon_groups_of(RibbonPage::Model).iter().filter(|g| g.0 == studio.l().text("Wijzigen", "Modify")).flat_map(|g| g.1.iter()).flat_map(RibbonPart::ids).collect()
    };
    let tab_of = |studio: &Studio| -> Vec<&'static str> {
        studio.ribbon_groups_of(RibbonPage::Sketch).iter().flat_map(|g| g.1.iter()).flat_map(RibbonPart::ids).collect()
    };
    // nothing selected: no such button, and the command is off
    assert!(!group_of(&studio).contains(&"sketch.edit") && !studio.command("sketch.edit").enabled);
    // a floor selected: the group is there with the button, which is on
    let floor = studio.app.modeller.model.iter().find(|e| e.class() == "IfcSlab").map(|e| e.id).expect("the demo building has a floor");
    studio.app.select_modelled(floor);
    let _ = studio.update(Msg::RibbonFold(None));
    assert!(group_of(&studio).contains(&"sketch.edit") && studio.command("sketch.edit").enabled);
    // a press opens the floor's outline as a sketch: the button goes, and the Sketch tab has the tools
    let _ = studio.update(studio.command("sketch.edit").message);
    assert_eq!(studio.app.modeller.sketch.as_ref().map(|s| s.element), Some(Some(floor)));
    assert!(!group_of(&studio).contains(&"sketch.edit"));
    let ids = tab_of(&studio);
    assert!(ids.contains(&"sketch.ellipse") && ids.contains(&"sketch.finish"), "{ids:?}");
    // the Ellipse tool is one of them
    let _ = studio.update(studio.command("sketch.ellipse").message);
    assert_eq!(studio.app.modeller.sketch.as_ref().map(|s| s.tool), Some(suite_modeller::sketch::SketchTool::Ellipse));
    assert!(studio.command("sketch.ellipse").kind == CommandKind::Mode(true));
}

#[test]
fn tab_on_a_floor_opens_the_sketch_tab_and_a_tool_is_two_letters_typed_in_it() {
    use iced::keyboard::{Key, Modifiers};
    use openaec_ui::keyboard::Navigation;
    use suite_modeller::sketch::SketchTool;
    let press = |c: &str| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: Modifiers::empty() });
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let floor = studio.app.modeller.model.iter().find(|e| e.class() == "IfcSlab").map(|e| e.id).expect("the demo building has a floor");
    studio.app.select_modelled(floor);
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.sketch.is_some());
    assert_eq!(studio.ribbon_page(), RibbonPage::Sketch, "the Sketch tab opens with the sketch");
    let state = |studio: &Studio| studio.app.modeller.sketch.as_ref().map(|s| (s.tool, s.pending));
    // T alone waits; T and R together are Trim
    let _ = studio.update(press("t"));
    assert_eq!(state(&studio), Some((SketchTool::Pick, Some('t'))));
    let _ = studio.update(press("r"));
    assert_eq!(state(&studio), Some((SketchTool::Trim, None)));
    // Esc lets a waiting letter go and leaves the sketch open
    let _ = studio.update(press("l"));
    assert_eq!(state(&studio), Some((SketchTool::Trim, Some('l'))));
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Named(iced::keyboard::key::Named::Escape), modifiers: Modifiers::empty() }));
    assert_eq!(state(&studio), Some((SketchTool::Trim, None)));
    // the two letters of the other tools, in capitals too
    for (pair, tool) in [("li", SketchTool::Line), ("sp", SketchTool::Spline), ("PK", SketchTool::Trace)] {
        for c in pair.chars() {
            let _ = studio.update(press(&c.to_string()));
        }
        assert_eq!(state(&studio).map(|s| s.0), Some(tool), "{pair}");
    }
    // Tab finishes the sketch: the tab goes and the tab that was shown comes back
    let _ = studio.update(Msg::Navigate(Navigation::Next));
    assert!(studio.app.modeller.sketch.is_none());
    assert_eq!(studio.ribbon_page(), RibbonPage::Model);
}

#[test]
fn new_or_open_over_work_not_saved_goes_to_a_tab_of_its_own() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    // a grid line drawn and not saved: the next new model opens beside it, and the work stays
    studio.app.modeller_insert_grid_for_test();
    let tabs = studio.tabs.len();
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    assert_eq!(studio.tabs.len(), tabs + 1);
    assert!(studio.parked.iter().any(|(_, app)| app.unsaved()), "the work not saved is in its own tab still");
    assert!(!studio.app.unsaved());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_copy_of_the_work_not_saved_is_kept_and_what_a_crashed_run_left_is_offered() {
    let dir = std::env::temp_dir().join(format!("o3v-recovery-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut studio = Studio::new(App::default());
    studio.recovery_dir_set = Some(dir.clone());
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    let files = |dir: &std::path::Path| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).map(|e| e.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        names.sort();
        names
    };
    // nothing not saved: no copy
    let _ = studio.update(Msg::Autosave);
    studio.recovery_worker.take().unwrap().handle.join().unwrap();
    assert!(files(&dir).is_empty());
    // a grid line drawn: a copy of this run, an IFCX file the app reads back
    studio.app.modeller_insert_grid_for_test();
    let _ = studio.update(Msg::Autosave);
    studio.recovery_worker.take().unwrap().handle.join().unwrap();
    let kept = files(&dir);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].starts_with(&format!("{}-", std::process::id())) && kept[0].ends_with(".ifcx"), "{kept:?}");
    let text = std::fs::read_to_string(dir.join(&kept[0])).unwrap();
    assert!(text.contains("ifcx") || text.contains("IFCX") || text.starts_with('{'), "an IFCX file");
    // saved: the copy goes
    studio.app.saved_to_for_test(std::path::Path::new("project.ifcx"));
    let _ = studio.update(Msg::Autosave);
    studio.recovery_worker.take().unwrap().handle.join().unwrap();
    assert!(files(&dir).is_empty());
    // a copy another run left (a crash) is offered: by its name, and only that one
    std::fs::write(dir.join("1-3-house.ifcx"), b"{}").unwrap();
    std::fs::write(dir.join(format!("{}-9-mine.ifcx", std::process::id())), b"{}").unwrap();
    let left = super::recovery::left_over(&dir, std::time::Duration::ZERO);
    assert_eq!(left.len(), 1);
    assert_eq!(super::recovery::name_of(&left[0]), "house");
    // closed without an answer (its cross, or Esc): it stays, and is offered again
    use iced::keyboard::{key::Named, Key, Modifiers};
    let escape = Msg::Key(KeyPress { key: Key::Named(Named::Escape), modifiers: Modifiers::empty() });
    for close in [Msg::Dialog(None), escape] {
        studio.recovered = left.clone();
        studio.dialog = Some(Dialog::Recover);
        let _ = studio.update(close);
        assert!(studio.dialog.is_none());
        assert_eq!(super::recovery::left_over(&dir, std::time::Duration::ZERO), left);
    }
    // thrown away: it goes
    studio.recovered = left;
    studio.dialog = Some(Dialog::Recover);
    let _ = studio.update(Msg::Recover(false));
    assert!(studio.dialog.is_none() && !dir.join("1-3-house.ifcx").exists());
    // closing the window removes the copies of this run
    let _ = studio.update(Msg::CloseAnyway(None));
    assert!(files(&dir).is_empty(), "{:?}", files(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The page around the embedded viewer lays a drawing under the model: the viewer, which changes
/// no model, takes the drawing that was read.
#[test]
fn the_viewer_takes_a_drawing_laid_under_the_model() {
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Viewer);
    let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
    let _ = studio.update(Msg::App(Message::UnderlayRead(level, "plan.dxf".into(), Ok((vec![[[1.0, 1.0], [7.0, 1.0]]], 0)))));
    assert_eq!(studio.app.underlays.len(), 1);
}

#[cfg(windows)]
#[test]
fn tab_routes_openings_and_stairs_to_their_own_editor() {
    use bim_core::{element::PlanarForm, Shape, PlanarDef, StairShape};
    use openaec_ui::keyboard::Navigation;
    use suite_modeller::ModelTool;
    let mut app = App::default();
    app.new_model("Ground");
    app.place_opening_at(ModelTool::Window, 3., 4., 0., None);
    let frame = app.modeller.model.iter().next().unwrap().id;
    let shape = Shape::Planar(PlanarDef {
        form: PlanarForm::Stair {
            base: 0., height: 3., risers: 16, railing: false,
            shape: StairShape::Run { path: vec![glam::DVec2::ZERO, glam::DVec2::X * 4.], width: 1., winders: 0 },
        },
        thickness: 0.15, openings: vec![], build_up: None,
    });
    let grid = app.modeller.model.grid;
    let stair = app.modeller.model.add(bim_core::Element::in_project(&grid, "Stair", None, shape)).unwrap();
    app.show_modelled();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    for (id, editor) in [(frame, "frame"), (stair, "stair")] {
        studio.app.select_modelled(id);
        // An existing link receives the duplicate-open guard without a child process.
        studio.studio_links = vec![(studio.project, editor)];
        studio.app.status = Status::Loaded(String::new());
        let _ = studio.update(Msg::Navigate(Navigation::Next));
        assert!(matches!(&studio.app.status,Status::Loaded(s) if s.contains("linked editor")), "{editor}");
        assert!(studio.app.modeller.edit.is_none());
        assert_eq!(studio.app.selected_modelled(), vec![id]);
    }
}

/// The extension of a country is on until it is switched off, and the Modeller is told.
#[test]
fn the_extension_for_the_netherlands_is_switched_in_the_extension_manager() {
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Modeller));
    assert!(studio.country_on("nl") && studio.app.modeller.netherlands);
    let _ = studio.update(Msg::CountryExtension("nl", false));
    assert!(!studio.country_on("nl") && !studio.app.modeller.netherlands);
    // the products are left as they were
    assert!(studio.products.contains(&Product::Modeller));
    let _ = studio.update(Msg::CountryExtension("nl", true));
    assert!(studio.app.modeller.netherlands);
}

/// The labels of the groups the ribbon shows.
fn shown_groups(studio: &Studio) -> Vec<&'static str> {
    studio.ribbon_groups_shown().iter().map(|g| g.0).collect()
}

fn modeller() -> Studio {
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio
}

#[test]
fn the_model_tab_begins_with_what_is_built_and_ends_with_the_changes() {
    let mut studio = modeller();
    let groups = shown_groups(&studio);
    assert_eq!(&groups[..2], ["Planar", "Linear"]);
    assert_eq!(groups.last(), Some(&"Modify"));
    // with one element selected the array is there and on, and the ribbon still lays out
    studio.app.select_modelled(bim_core::ElementId(2));
    let _ = studio.update(Msg::RibbonFold(None));
    assert!(studio.command("model.array").enabled);
    for width in [900.0, 1280.0, 1920.0, 2560.0] {
        studio.width = width;
        let names = accessibility(&studio).summary();
        assert!(names.iter().any(|n| n.contains("Button: Array")), "{width}: {names:?}");
    }
}

/// The Model tab has a few large buttons for each kind of element and one list for the rest.
#[test]
fn the_model_tab_has_few_buttons_and_lists_the_rest_under_one() {
    let mut studio = modeller();
    let groups = studio.ribbon_groups_of(RibbonPage::Model);
    for group in groups.iter().filter(|g| !is_modify(g)) {
        assert!(group.1.len() <= 4 && group.1.iter().all(|p| !matches!(p, RibbonPart::Smalls(_))), "{}", group.0);
    }
    assert_eq!(model_group_with(&studio, "model.beam")[..3], ["model.beam", "model.column", "mep.duct"]);
    // joining is the same tool for members, walls and the runs of the services
    let joins = |page| studio.ribbon_groups_of(page).into_iter().find(|g| group_key(g) == "model.connector").map(|g| (g.0, g.1.iter().flat_map(RibbonPart::ids).collect::<Vec<_>>())).expect("a connection button");
    assert_eq!(joins(RibbonPage::Model), joins(RibbonPage::Mep));
    // a press on the button opens its list, and a tool chosen in it starts and closes the list
    studio.width = 2560.0;
    let names = accessibility(&studio).summary();
    assert!(!names.iter().any(|n| n.contains("Mass timber")), "{names:?}");
    let _ = studio.update(Msg::RibbonFold(Some("systems.more")));
    assert_eq!(studio.ribbon_open, Some("systems.more"));
    let _ = studio.update(Msg::RibbonRun(Box::new(studio.command("system.mass-timber").message)));
    assert!(studio.ribbon_open.is_none() && studio.command("system.mass-timber").kind.is_on());
}

#[test]
fn the_numbering_is_a_window_of_its_own() {
    let mut studio = modeller();
    let _ = studio.update(studio.command("model.number").message);
    assert_eq!(studio.dialog, Some(Dialog::Numbering));
    let seen = accessibility(&studio);
    assert!(seen.unnamed.is_empty(), "{:?}", seen.unnamed);
    assert!(seen.summary().iter().any(|n| n == "Button: Apply"), "{:?}", seen.summary());
    // closed by its cross or Esc it is gone from the app too
    let _ = studio.update(Msg::Dialog(None));
    assert!(studio.dialog.is_none() && studio.app.modeller.numbering.is_none());
    // and closed by its own button the window goes along
    let _ = studio.update(studio.command("model.number").message);
    use crate::app::kinds::modeller::{explorer::ExplorerMessage, numbering::NumberingMessage};
    let _ = studio.update(Msg::App(Message::Explorer(ExplorerMessage::Numbering(NumberingMessage::Close))));
    assert!(studio.dialog.is_none());
}

/// In a window of the usual width the snaps of the Modeller have a line of their own: beside them
/// there was no room left for the message, the number selected and the version.
#[test]
fn the_status_bar_keeps_room_for_its_message_beside_the_snaps() {
    use openaec_ui::design::{a11y::Role, shell::STATUSBAR};
    let mut studio = modeller();
    for (width, lines) in [(1280.0, 2.0), (1600.0, 2.0), (2200.0, 1.0)] {
        studio.width = width;
        assert_eq!(studio.status_height(width), lines * STATUSBAR, "{width}");
        let found = accessibility_at(&studio, width);
        let bar = found.nodes.iter().find(|f| f.node.role == Role::Status).expect("status bar");
        assert!(bar.bounds.width > 600.0, "{width}: {:?}", bar.bounds);
        let snap = found.nodes.iter().find(|f| f.node.role == Role::CheckBox && f.node.name == "Ortho").expect("Ortho");
        assert_eq!(snap.bounds.y > bar.bounds.y + bar.bounds.height, lines == 2.0, "{width}");
        assert!(snap.bounds.y + snap.bounds.height <= 900.0, "{width}: {:?}", snap.bounds);
    }
    // the other tools have no snaps, and one line
    studio.set_product(Product::Viewer);
    assert_eq!(studio.status_height(1280.0), STATUSBAR);
}

/// Groups that do not fit fold up into one button: that has the group's name too, for a screen
/// reader and for the Tab key.
#[test]
fn a_group_folded_into_one_button_has_its_name() {
    let mut studio = modeller();
    studio.width = 1100.0;
    let _ = studio.update(Msg::RibbonFold(None));
    let names = accessibility(&studio).summary();
    for group in ["Foundation", "Connection", "Reinforcement"] {
        assert!(names.iter().any(|n| n.contains(&format!("Button: {group}"))), "{group}: {names:?}");
    }
}

#[test]
fn a_group_and_a_tab_are_dragged_to_another_place_and_put_back() {
    let mut studio = modeller();
    let before = shown_groups(&studio);
    // the third group goes to the front
    let _ = studio.update(Msg::RibbonMove(2, 0));
    let after = shown_groups(&studio);
    assert_eq!((after[0], after[1], after[2]), (before[2], before[0], before[1]));
    let pages = studio.ribbon_pages();
    let shown = studio.ribbon_page();
    let last = pages.len();
    let _ = studio.update(Msg::RibbonTabMove(0, last));
    assert_eq!(studio.ribbon_pages().last(), Some(&pages[0]));
    assert_eq!(studio.ribbon_page(), shown, "the tab shown stays the one shown");
    let _ = studio.update(Msg::RibbonReset);
    assert_eq!((shown_groups(&studio), studio.ribbon_pages()), (before, pages));
    // where a drag lands: before the item whose middle is past the pointer; nowhere on its own place
    let row = [(0.0, 10.0), (10.0, 10.0), (20.0, 10.0)];
    assert_eq!([2.0, 12.0, 17.0, 29.0].map(|x| super::reorder::slot(&row, 0, x)), [None, None, Some(2), Some(3)]);
}

#[test]
fn a_field_of_work_switched_off_takes_its_groups_and_tab_along() {
    let mut studio = modeller();
    let all = shown_groups(&studio);
    let _ = studio.update(Msg::Discipline(Some(Discipline::Structure), false));
    let _ = studio.update(Msg::Discipline(Some(Discipline::Fabrication), false));
    let groups = shown_groups(&studio);
    assert!(!groups.contains(&"Reinforcement") && !groups.contains(&"Foundation") && groups.contains(&"Planar"));
    let _ = studio.update(Msg::Discipline(Some(Discipline::Mep), false));
    assert!(!studio.ribbon_pages().contains(&RibbonPage::Mep));
    // the last one off: all are on again
    let _ = studio.update(Msg::Discipline(Some(Discipline::Architecture), false));
    assert_eq!(shown_groups(&studio), all);
    assert!(studio.ribbon_pages().contains(&RibbonPage::Mep));
}

#[test]
fn a_dimension_picked_on_a_drawing_can_be_turned_and_moved() {
    let mut studio = modeller();
    let level: std::sync::Arc<str> = studio.app.document.levels()[0].path.as_str().into();
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    assert!(!studio.command("model.rotate").enabled);
    studio.app.mark_pick = Some(crate::app::drawings::marks::MarkPick::Dimension(0));
    let _ = studio.update(Msg::RibbonFold(None));
    assert!(studio.command("model.rotate").enabled && studio.command("model.move").enabled && !studio.command("model.mirror").enabled);
}

/// The panels are kept between frames ([`Studio::kept`]): the wheel still scrolls them, and
/// where a panel was scrolled to stays, through a move of the camera and through a change.
#[test]
fn a_kept_panel_scrolls_and_stays_where_it_was_scrolled_to() {
    use iced_test::core::widget::operation::{Operation, Scrollable};
    use iced_test::runtime::{user_interface::Cache, UserInterface};
    struct Scrolled(Vec<(iced::Rectangle, f32)>);
    impl Operation for Scrolled {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn scrollable(&mut self, _: Option<&iced::widget::Id>, bounds: iced::Rectangle, _: iced::Rectangle, by: iced::Vector, _: &mut dyn Scrollable) {
            self.0.push((bounds, by.y));
        }
    }
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Modeller));
    let _ = studio.update(Msg::App(Message::NewModel("Level 0".into())));
    let size = iced::Size::new(1280.0, 800.0);
    let at = iced::Point::new(1130.0, 700.0);
    let mut renderer = crate::ui_control::renderer();
    // a frame of the window as `cache` left it, with the wheel turned `lines` over the panel
    let mut frame = |studio: &Studio, cache: Cache, lines: f32| {
        let mut ui = UserInterface::build(studio.view(), size, cache, &mut renderer);
        if lines != 0.0 {
            let wheel = iced::mouse::Event::WheelScrolled { delta: iced::mouse::ScrollDelta::Lines { x: 0.0, y: lines } };
            let _ = ui.update(&[iced::Event::Mouse(wheel)], iced::mouse::Cursor::Available(at), &mut renderer, &mut iced_test::core::clipboard::Null, &mut Vec::new());
        }
        let mut found = Scrolled(Vec::new());
        ui.operate(&renderer, &mut found);
        let by = found.0.iter().filter(|(b, _)| b.contains(at)).map(|(_, y)| *y).fold(0.0, f32::max);
        (ui.into_cache(), by)
    };
    let (cache, by) = frame(&studio, Cache::default(), 0.0);
    assert_eq!(by, 0.0);
    let (cache, by) = frame(&studio, cache, -2.0);
    assert!(by > 20.0, "the wheel moved the panel {by}");
    let made = studio.panels_made;
    let _ = studio.update(Msg::App(Message::Navigate(crate::viewport::Navigate::Orbit { dx: 10.0, dy: 0.0 })));
    assert_eq!(studio.panels_made, made, "a move of the camera makes no panel again");
    let _ = studio.update(Msg::App(Message::NavigateSheet { zoom: 1.2, pan: [0.0; 2] }));
    assert_eq!(studio.panels_made, made, "nor does a step of the wheel over a sheet");
    let (cache, after) = frame(&studio, cache, 0.0);
    assert_eq!(after, by);
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    assert!(studio.panels_made > made);
    assert_eq!(frame(&studio, cache, 0.0).1, by);
}

/// A command on the window, as a remote client sends it, and its answer.
#[cfg(not(target_arch = "wasm32"))]
fn window_command(studio: &mut Studio, cmd: &str, args: serde_json::Value) -> serde_json::Value {
    let (call, answer) = crate::remote::RemoteCall::new(cmd, args);
    let _ = studio.ui_command(call);
    answer.try_recv().expect("an answer").expect("a command that works")
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn the_window_can_be_worked_by_what_it_shows() {
    use serde_json::json;
    let mut studio = modeller();
    let _ = studio.update(Msg::Sized(iced::Size::new(2560.0, 1200.0)));
    // the tools of an open list on the ribbon are controls like the buttons beside it
    let item = json!({ "filter": "Mass timber" });
    assert_eq!(window_command(&mut studio, "ui_controls", item.clone())["count"], 0);
    let _ = studio.update(Msg::RibbonFold(Some("systems.more")));
    assert_eq!(window_command(&mut studio, "ui_controls", item)["controls"][0]["role"], "MenuItem");
    let _ = window_command(&mut studio, "ui_press", json!({ "name": "Mass timber" }));
    assert!(studio.ribbon_open.is_none() && studio.command("system.mass-timber").kind.is_on());
    // the Library: a kind in the tree and a tile are pressed by name, a text by what it says
    let _ = studio.update(Msg::Product(Product::Library));
    let shown = window_command(&mut studio, "ui_controls", json!({ "texts": true }));
    let text = shown["texts"].as_array().unwrap().iter().filter_map(|t| t["text"].as_str()).collect::<Vec<_>>();
    assert!(text.contains(&"Walls"), "{text:?}");
    let floors = window_command(&mut studio, "ui_press", json!({ "name": "Systems · Floor", "dry_run": true }));
    assert_eq!(floors["answered"], true, "{floors}");
    // a text typed into a field arrives in one go, in place of what was there
    let name = "Search the libraries…";
    for word in ["concrete", "timber"] {
        let typed = window_command(&mut studio, "ui_type", json!({ "name": name, "text": word }));
        assert_eq!(typed["messages"].as_array().map(Vec::len), Some(1), "{typed}");
        assert_eq!(studio.app.libraries.query, word);
    }
}

/// Visibility and look, with the pane open and nothing picked: it scrolls to what the view shows.
#[test]
fn the_look_of_a_view_is_brought_into_sight_in_the_pane() {
    use crate::app::drawings::view_looks::{ToLooks, PANE};
    use iced_test::core::widget::operation::{Operation, Outcome, Scrollable};
    use iced_test::runtime::{user_interface::Cache, UserInterface};
    #[derive(Default)]
    struct By(f32);
    impl Operation for By {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn scrollable(&mut self, id: Option<&iced::widget::Id>, _: iced::Rectangle, _: iced::Rectangle, by: iced::Vector, _: &mut dyn Scrollable) {
            if id == Some(&PANE) {
                self.0 = by.y;
            }
        }
    }
    let mut studio = modeller();
    let level: std::sync::Arc<str> = studio.app.document.levels()[0].path.as_str().into();
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    let _ = studio.update(Msg::ViewLooks);
    let mut renderer = crate::ui_control::renderer();
    let mut ui = UserInterface::build(studio.view(), iced::Size::new(1280.0, 800.0), Cache::default(), &mut renderer);
    let mut next: Option<Box<dyn Operation>> = Some(Box::new(ToLooks::default()));
    while let Some(mut step) = next.take() {
        ui.operate(&renderer, step.as_mut());
        next = match step.finish() {
            Outcome::Chain(then) => Some(then),
            _ => None,
        };
    }
    let mut by = By::default();
    ui.operate(&renderer, &mut by);
    assert!(by.0 > 50.0, "scrolled {}", by.0);
}

#[test]
fn the_title_bar_is_black_in_every_theme_and_what_stands_on_it_is_read() {
    let light = |c: iced::Color| {
        let part = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
    };
    for theme in ThemeId::ALL {
        let look = Look::from(theme);
        let bar = Studio::on_black(look);
        assert_eq!(bar.color.frame, iced::Color::BLACK);
        assert_eq!((bar.text_size, bar.high_contrast()), (look.text_size, look.high_contrast()));
        // on black the contrast is (light + 0.05) / 0.05; text asks 4.5 at the least
        for text in [bar.color.text, bar.color.text_secondary, bar.color.accent_text] {
            assert!((light(text) + 0.05) / 0.05 >= 4.5, "{theme:?}: {text:?}");
        }
    }
}
