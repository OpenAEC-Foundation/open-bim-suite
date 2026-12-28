//! The sketch tab, work not saved, the order of the ribbon, kept panels and the window worked by
//! what it shows.

use super::*;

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
    let left = super::super::recovery::left_over(&dir, std::time::Duration::ZERO);
    assert_eq!(left.len(), 1);
    assert_eq!(super::super::recovery::name_of(&left[0]), "house");
    // closed without an answer (its cross, or Esc): it stays, and is offered again
    use iced::keyboard::{key::Named, Key, Modifiers};
    let escape = Msg::Key(KeyPress { key: Key::Named(Named::Escape), modifiers: Modifiers::empty() });
    for close in [Msg::Dialog(None), escape] {
        studio.recovered = left.clone();
        studio.dialog = Some(Dialog::Recover);
        let _ = studio.update(close);
        assert!(studio.dialog.is_none());
        assert_eq!(super::super::recovery::left_over(&dir, std::time::Duration::ZERO), left);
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
pub(super) fn shown_groups(studio: &Studio) -> Vec<&'static str> {
    studio.ribbon_groups_shown().iter().map(|g| g.0).collect()
}

pub(super) fn modeller() -> Studio {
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

/// Under a drawing view stand its scale and two switches, for its crop and for the frame of it;
/// the 3D view has none.
#[test]
fn a_drawing_view_has_its_crop_and_its_frame_in_a_bar_under_it() {
    let mut studio = modeller();
    let bar = |studio: &Studio| accessibility(studio).summary().iter().filter(|n| n.contains("ToggleButton: Crop view") || n.contains("ToggleButton: Crop region")).count();
    assert_eq!(bar(&studio), 0, "no bar under the 3D view");
    if studio.app.document.levels().is_empty() {
        studio.app.document.add_level("Ground", 0.0).unwrap();
    }
    let level = studio.app.document.levels()[0].path.clone();
    let plan = studio.app.document.add_plan(&level).expect("a floor plan");
    let _ = studio.update(Msg::App(Message::OpenPlan(plan.as_str().into())));
    assert_eq!(bar(&studio), 2, "{:?}", accessibility(&studio).summary());
    // the frame's switch shows and hides the frame, the crop's crops and shows all again
    let _ = studio.update(Msg::App(Message::CropRegionShown(true)));
    assert!(studio.app.crop_shown);
    let _ = studio.update(Msg::App(Message::CropRegionShown(false)));
    assert!(!studio.app.crop_shown);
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
    assert_eq!([2.0, 12.0, 17.0, 29.0].map(|x| super::super::reorder::slot(&row, 0, x)), [None, None, Some(2), Some(3)]);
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
pub(super) fn window_command(studio: &mut Studio, cmd: &str, args: serde_json::Value) -> serde_json::Value {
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
