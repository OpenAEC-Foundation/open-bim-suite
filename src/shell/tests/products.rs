//! The products on the switch, each with its ribbon and its page, and the tabs of the ribbon.

use super::*;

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
    assert_eq!(groups.iter().map(|g| g.0).collect::<Vec<_>>(), ["Selection", "Clipboard", "Draw", "Signs", "Annotate", "Modify", "Edit"]);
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
pub(super) fn model_group_with(studio: &Studio, id: &str) -> Vec<&'static str> {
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
    assert_eq!(model_group_with(&studio, "project.grid"), ["project.grid", "project.level", "grid.select-all", "grid.lock", "project.zero-cube", "project.trace"]);
    let project = studio.ribbon_groups_of(RibbonPage::Project);
    let group = project.iter().find(|g| g.1.iter().any(|p| matches!(p, RibbonPart::Large("project.grid")))).expect("a Grid group on the Project tab");
    let ids: Vec<&str> = group.1.iter().flat_map(RibbonPart::ids).collect();
    assert_eq!(ids, ["project.grid", "grid.select-all", "grid.lock", "project.zero-cube"]);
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
    assert_eq!(model_group_with(&studio, "model.wall"), ["model.wall", "model.slab", "model.roof", "model.ceiling", "model.ceiling-room", "model.ramp", "model.ramp-landings", "model.railing", "model.wall-sweep", "model.wall-reveal", "model.skirting"]);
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
pub(super) fn project_folder(name: &str) -> std::path::PathBuf {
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
    let tool = super::super::products::web_tool(Product::Geotechnics).expect("a web tool");
    assert_eq!(studio.frame_url(), super::super::products::tool_url(tool));
    assert!(studio.frame_url().is_some(), "its repository here, else its web version on the web");
    // the page has its own ribbon: the app keeps its tabs only
    assert!(studio.page_is_interface());
    // its repository on this computer, when it is beside this one
    if let Some(folder) = super::super::products::tool_folder(tool) {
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
    assert!(studio.beside_choices().contains(&super::super::products::Beside(Some(Product::Calc))));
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
fn a_part_of_the_validator_shows_in_the_right_pane_above_the_properties() {
    use crate::app::collab::Event;
    use crate::app::kinds::validator::state::Tab;
    let mut studio = Studio::new(App::default());
    studio.app.set_model(std::sync::Arc::new(crate::app::product_tests::validator::panel::two_blocks()));
    let _ = studio.update(Msg::Product(Product::Validator));
    (studio.width, studio.height) = (1600.0, 1000.0);
    // asked for with the right pane hidden: the pane comes with it, wide enough to read
    studio.prefs.right = false;
    let _ = studio.update(Msg::App(Message::Collab(Event::Beside(Some(Tab::Clashes)))));
    assert_eq!(studio.app.collab.tab, Tab::Checks);
    assert!(studio.prefs.right && studio.right_width() >= 340.0);
    const CLOSE: &str = "No longer show at the right";
    let found = accessibility(&studio);
    let at = found.nodes.iter().find(|f| f.node.name == CLOSE).unwrap_or_else(|| panic!("{:?}", found.summary())).bounds;
    assert!(at.x > 1600.0 - studio.right_width() && at.y < 500.0, "above the properties: {at:?}");
    // in another product the pane has the properties alone, and back here it is there again, with
    // the part the panel was left on
    let _ = studio.update(Msg::App(Message::Collab(Event::Tab(Tab::Colours))));
    let _ = studio.update(Msg::Product(Product::Collaborator));
    assert!(accessibility(&studio).nodes.iter().all(|f| f.node.name != CLOSE));
    let _ = studio.update(Msg::Product(Product::Validator));
    assert_eq!((studio.app.collab.tab, studio.app.collab.beside), (Tab::Colours, Some(Tab::Clashes)));
}

#[test]
fn a_part_of_the_validator_docks_under_the_3d_view_between_the_side_panes() {
    use crate::app::collab::Event;
    use crate::app::kinds::validator::state::Tab;
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    studio.app.set_model(std::sync::Arc::new(crate::app::product_tests::validator::panel::two_blocks()));
    let _ = studio.update(Msg::Product(Product::Validator));
    (studio.width, studio.height) = (1600.0, 1000.0);
    const CLOSE: &str = "No longer show under the 3D view";
    let close = |studio: &Studio| accessibility(studio).nodes.iter().find(|f| f.node.name == CLOSE).map(|f| f.bounds);
    assert!(close(&studio).is_none());
    let _ = studio.update(Msg::App(Message::Collab(Event::Below(Some(Tab::Clashes)))));
    let at = close(&studio).expect("the pane");
    assert!(at.x > studio.left_width() && at.x < 1600.0 - studio.right_width() && at.y > 450.0, "{at:?}");
    // higher: its head comes up
    let _ = studio.update(Msg::App(Message::Collab(Event::BelowHeight(Some(450.0)))));
    let higher = close(&studio).expect("the pane");
    assert!((at.y - higher.y - (450.0 - 1000.0 / 3.0)).abs() < 2.0, "{at:?} {higher:?}");
    // it is the Validator's, and the way back takes it away
    let _ = studio.update(Msg::Product(Product::Viewer));
    assert!(close(&studio).is_none());
    let _ = studio.update(Msg::Product(Product::Validator));
    assert!(close(&studio).is_some());
    let _ = studio.update(Msg::App(Message::Collab(Event::LayoutReset)));
    assert!(close(&studio).is_none());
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
pub(super) fn ribbon_ids(studio: &Studio, page: RibbonPage) -> Vec<&'static str> {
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
fn the_properties_of_the_3d_view_have_the_sun_with_its_day_and_time() {
    let mut app = App::default();
    app.set_model(crate::app::revit_house());
    let shows = |app: &App, words: &str| {
        let part = app.shadow_rows(app.theme.palette().look, Language::English);
        crate::app::test_ui_of(iced::Size::new(320.0, 600.0), part.into()).find(words).is_ok()
    };
    assert!(!app.sun.on && shows(&app, "Show the sun with its shadows") && !shows(&app, "Time of the sun"), "off, there is nothing to set");
    // the switch in the right pane, with nothing selected
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1000.0));
    ui.click("Zon met slagschaduw tonen").or_else(|_| ui.click("Show the sun with its shadows")).expect("the switch stands in the pane");
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(messages.iter().any(|m| matches!(m, Message::ToggleSun)), "{messages:?}");
    for message in messages {
        let _ = app.update(message);
    }
    assert!(app.sun.on && shows(&app, "Time of the sun") && shows(&app, "21 June") && shows(&app, "14:00") && !shows(&app, "The sun is down at this time."));
    let _ = app.update(Message::SunTime(30));
    assert!(shows(&app, "The sun is down at this time."));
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
fn the_environment_around_the_web_app_keeps_the_preferences() {
    let start = || Studio::new(App::default());
    // without one that keeps them there are the usual ones, and nothing is handed over
    let mut studio = start();
    let usual = serde_json::to_string(&Prefs::default()).unwrap();
    assert_eq!(serde_json::to_string(&studio.prefs).unwrap(), usual);
    let _ = studio.update(Msg::Theme(ThemeId::Dark));
    assert_eq!(studio.to_keep(), None);
    // one that has none yet changes nothing, and gets them from now on
    let _ = studio.take_kept(None, false);
    assert_eq!(studio.prefs.theme(), ThemeId::Dark);
    let _ = studio.update(Msg::Scale(1.25));
    let _ = studio.update(Msg::Product(Product::Modeller));
    let _ = studio.update(Msg::App(Message::ToggleSun));
    // (as in a file: with the message after the change)
    let _ = studio.update(Msg::App(Message::Escape));
    let text = studio.to_keep().unwrap();
    // the next start has them, in the window as it is
    let mut again = start();
    let (width, height) = (again.width, again.height);
    let _ = again.take_kept(Some(&text), false);
    assert_eq!(again.to_keep().as_deref(), Some(&text[..]));
    assert_eq!((again.prefs.theme(), again.product(), again.app.sun.on), (ThemeId::Dark, Product::Modeller, true));
    assert!(again.app.modeller.in_modeller);
    assert!((again.width * 1.25 - width).abs() < 0.01 && (again.height * 1.25 - height).abs() < 0.01, "{} x {}", again.width, again.height);
    // the product the address names stays, and so does one the user went to meanwhile
    let mut named = start();
    let _ = named.take_kept(Some(&text), true);
    assert_eq!((named.product(), named.prefs.theme()), (Product::Viewer, ThemeId::Dark));
    let mut quick = start();
    quick.set_product(Product::Validator);
    let _ = quick.take_kept(Some(&text), false);
    assert_eq!((quick.product(), quick.prefs.theme()), (Product::Validator, ThemeId::Dark));
    // what does not read gives the usual ones
    let mut odd = start();
    let _ = odd.take_kept(Some("{"), false);
    assert_eq!(odd.to_keep(), Some(usual));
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
