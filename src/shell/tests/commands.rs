//! Settings, commands and their shortcuts, the file page and the right pane of the Modeller.

use super::*;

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
