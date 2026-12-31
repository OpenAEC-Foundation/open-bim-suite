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

/// Every command, in the order the search and the keyboard page list them. What comes out of a table
/// (the tools, the products, the kinds) is asked of that table; a command added to the list by name
/// is added here too.
#[test]
fn the_commands_and_their_order_are_as_they_were() {
    use crate::app::drawn_edit::PairKind;
    use crate::app::modeller::{curtain::CurtainTool, ModelTool};
    use crate::app::{transform::TransformKind, DrawKind};
    let studio = Studio::new(App::default());
    let mut ids: Vec<&str> = Vec::new();
    ids.extend("file.new file.open file.open-folder file.add file.save file.save-as file.save-project \
         file.render file.build-film agents.show agents.play agents.film file.export-step \
         file.export-analysis file.export-energy file.export-ifc4x3 view.solid view.wireframe view.edges view.hidden view.rendered view.shadows view.sun \
         view.grid view.grid-lines view.grid-dims view.crop view.crop-region view.levels-3d \
         view.thin-lines view.gizmo view.3d view.tile view.views-3d view.flip-up view.left view.looks \
         view.right camera.fit camera.iso camera.top camera.front camera.right camera.perspective \
         camera.ortho section.box section.plane section.flip edit.undo edit.redo selection.layer \
         selection.instances selection.instances-view frames.select frames.take-over object.hide \
         object.isolate object.show-all object.reveal-hidden object.unhide section.selection \
         section.fill section.reset docs.folder fm.import fm.colour planner.reload planner.browser \
         pdf.reload pdf.browser energy.reload energy.browser pileplan.reload pileplan.browser \
         fem.reload fem.browser calcsheet.reload calcsheet.browser calc.reload calc.browser \
         geotechnics.reload geotechnics.browser gis.map geo.fetch geo.borings geo.open-borings \
         geo.model geo.open gis.surroundings gis.terrain gis.points gis.rain docs.refresh docs.leave \
         docs.open docs.open-outside docs.reveal docs.save docs.link view.ifc view.models \
         view.explode measure.clear-saved measure.clear app.settings model.new model.select \
         model.butt model.butt-profile model.apart model.connector model.connect-frame \
         model.end-plate model.fin-plate model.splice model.base-plate model.rebar \
         model.rebar-stirrups model.rebar-extra model.rebar-hairpins model.rebar-area \
         model.rebar-cover model.rebar-hairpin-area model.cut model.join-again model.mitre \
         model.join-planes model.keep-flush model.walls-through model.walls-mitre model.edit \
         model.group model.ungroup model.number model.delete".split_whitespace());
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    ids.extend(["clash.next", "clash.previous", "clash.accept", "clash.reject", "clash.issue"]);
    ids.extend("model.roof model.railing model.ramp-landings model.wall-sweep model.wall-reveal model.ramp model.ceiling model.ceiling-room model.skirting sketch.pick sketch.line \
         sketch.rectangle sketch.circle sketch.arc sketch.ellipse sketch.spline sketch.trace \
         sketch.trim sketch.copy sketch.path sketch.finish sketch.cancel sketch.edit free.line \
         free.rectangle free.circle free.arc free.push model.zone model.assign-zone".split_whitespace());
    ids.extend(CurtainTool::ALL.map(|t| t.id()));
    ids.extend("model.split model.match-type".split_whitespace());
    ids.extend(TransformKind::ALL.map(|k| k.id()));
    ids.extend("edit.offset".split_whitespace());
    ids.extend(PairKind::ALL.map(|k| k.id()));
    ids.extend("edit.explode edit.join-lines edit.select-all edit.deselect edit.cut edit.copy edit.paste \
         edit.group-lines edit.find-text".split_whitespace());
    ids.extend(crate::app::IfcView::ALL.map(|v| v.command()));
    ids.extend("project.level grid.select-all grid.lock project.grid project.zero-cube project.floor-plan \
         project.structural-plan project.pile-plan project.ceiling-plan project.sheet project.booklet \
         sheets.export project.booklet-pdf project.library annotate.dimension \
         annotate.standard-dimensions".split_whitespace());
    ids.extend(DrawKind::ALL.into_iter().chain(DrawKind::signs()).map(|k| k.command()));
    ids.extend("annotate.component annotate.image annotate.underlay annotate.text annotate.label annotate.label-all annotate.level \
         project.isometric project.empty-view schedule.own project.lap-table annotate.section \
         annotate.camera project.dependent-view".split_whitespace());
    ids.extend(ModelTool::ALL.into_iter().chain(ModelTool::OPENINGS).chain(ModelTool::VOIDS).chain(ModelTool::APPLIANCES).chain(ModelTool::CAST_INS).map(|t| t.id()));
    ids.extend(crate::app::modeller::SystemPreset::ALL.map(|p| p.id));
    ids.extend("project.trace project.register studio.quick-stair stair.place stair.detail stair.export \
         mep.supply mep.return mep.exhaust mep.heat mep.heat-return mep.gas mep.cold mep.hot \
         mep.waste mep.rain mep.fire-water mep.power mep.data mep.network mep.open mep.beside \
         mep.offset mep.sleeve mep.cap mep.route mep.loss-routes mep.loss-runs mep.loss-report mep.pieces mep.check mep.colour-flow mep.colour-speed \
         mep.colour-friction".split_whitespace());
    ids.extend(ModelTool::LINEAR.map(|p| p.id));
    ids.extend("studio.quick-frame model.frame".split_whitespace());
    ids.extend(["measure.distance", "measure.angle", "measure.area", "measure.volume", "measure.polygon", "measure.note", "measure.arrow", "measure.line", "measure.cloud"]);
    ids.extend(studio.products.iter().map(|p| p.command()));
    ids.extend(crate::app::libraries::Source::ALL.map(|s| s.command()));
    ids.extend("library.purge cloud.mesh-terrain cloud.mesh-surface cloud.mesh-closed cloud.faces \
         cloud.points-smaller cloud.points-larger cloud.export-points cloud.export-mesh \
         cloud.export-faces cloud.drawing-view cloud.drawing cloud.cancel cloud.pick cloud.pick-all cloud.pick-none \
         cloud.delete cloud.thin cloud.details cloud.depth analysis.n analysis.vy analysis.vz \
         analysis.mx analysis.my analysis.mz analysis.deformed analysis.reactions analysis.supports \
         analysis.loads analysis.case-next analysis.case-previous analysis.set-next \
         analysis.set-previous analysis.larger analysis.smaller field.next field.previous \
         field.step-next field.step-previous cloud.color-stored cloud.color-elevation \
         cloud.color-intensity cloud.color-class".split_whitespace());
    ids.extend(PLANNED.iter().map(|p| p.id));
    let made: Vec<&str> = studio.default_commands().iter().map(|c| c.id).collect();
    // the first that differs says more than two lists of hundreds
    let differs = (0..ids.len().max(made.len())).find(|&i| ids.get(i) != made.get(i));
    assert_eq!(differs.map(|i| (i, ids.get(i), made.get(i))), None);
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
