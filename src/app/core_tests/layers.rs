use suite_app::app::common::layers::*;
use crate::app::{App};

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::paper::SheetPick;
    use crate::app::Message;
    use crate::document::LayerSwitches;
    use crate::model::{Layer, Model};
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A room of 8 x 5 m with walls 3 m high (layer 0, "Walls") and a cupboard in it (layer 1,
    /// "Furniture", a box 2 m high), levels 00 at 0 and 01 at 3.
    pub fn room() -> Arc<Model> {
        let positions = vec![0.,0.,0., 8.,0.,0., 8.,5.,0., 0.,5.,0., 0.,0.,3., 8.,0.,3., 8.,5.,3., 0.,5.,3.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let walls = Layer { name: "Walls".into(), positions, indices, elements: vec![(10, 0, 24)], ..Layer::default() };
        let positions = vec![3.,2.,0., 5.,2.,0., 5.,3.,0., 3.,3.,0., 3.,2.,2., 5.,2.,2., 5.,3.,2., 3.,3.,2.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let cupboard = Layer { name: "Furniture".into(), positions, indices, elements: vec![(20, 0, 24)], ..Layer::default() };
        let mut model = Model::new(PathBuf::from("room.rvt"), "Revit", vec![walls, cupboard]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        Arc::new(model)
    }

    const WALLS: usize = 0;
    const FURNITURE: usize = 1;

    /// The app with the room and the floor plan of level 00 open in its tab.
    pub(in crate::app) fn app_with_plan() -> (App, Arc<str>) {
        let mut app = App::default();
        app.set_model(room());
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = Arc::<str>::from(app.document.plans()[0].path.as_str());
        assert_eq!(app.active_plan.as_deref(), Some(&*plan));
        (app, plan)
    }

    pub fn shows(app: &App, wording: &str) -> bool {
        let mut ui = crate::app::test_ui(app, iced::Size::new(1400.0, 900.0));
        ui.find(wording).is_ok()
    }

    #[test]
    fn the_rendered_view_knows_what_the_surfaces_are_made_of() {
        use crate::viewport::render::RenderMode;
        let mut app = App::default();
        let mut model = (*room()).clone();
        model.props = [(10, r#"{"Material":"Baksteen"}"#.to_string()), (20, r#"{"Material":"Unknown"}"#.to_string())].into_iter().collect();
        app.set_model(Arc::new(model));
        // nothing is looked up for a view that does not show it
        assert!(app.finishes.is_empty());
        let _ = app.update(Message::Mode(RenderMode::Rendered));
        let brick = app.finishes[WALLS].clone().unwrap();
        assert!(brick.iter().all(|f| *f == suite_domain::finish::Finish::Brick as u8));
        assert_eq!(app.finishes[FURNITURE], None);
        // what stays as it was is not looked up again, what is added is
        app.add_model(room());
        assert_eq!(app.finishes.len(), app.model.as_ref().unwrap().layers.len());
        // the style is a choice in the list of the view, and a button on the ribbon
        assert!(shows(&app, "Rendered"));
        let _ = app.update(Message::Mode(RenderMode::Solid));
        assert_eq!(app.mode, RenderMode::Solid);
    }

    #[test]
    fn switching_a_model_waits_for_hidden_views_and_keeps_pattern_geometry() {
        let mut app = App::default();
        app.set_model(room());
        app.add_model(room());
        let level = app.document.levels()[0].path.clone();
        let paths: Vec<_> = (0..5).map(|_| app.document.add_plan(&level).unwrap()).collect();
        for path in &paths { app.cut_view(path); }
        // The views are the fixture, independent of the visibility history.
        app.settle_modelled();
        assert!(paths.iter().all(|p| app.cuts.contains_key(p)));
        let old = app.cuts[&paths[0]].clone();
        let epoch = app.cut_epoch;
        let patterns = app.surface_pattern_lines.clone();
        let _ = app.update(Message::ModelVisible(1, false));
        assert_eq!(app.cut_epoch,epoch+1);
        assert!(app.cuts.is_empty());
        assert!(Arc::ptr_eq(&patterns,&app.surface_pattern_lines));
        assert_eq!(app.visible, vec![true,true,false,false]);
        let _ = app.update(Message::ModelVisible(1,false));
        assert_eq!(app.cut_epoch,epoch+1);
        app.cut_view(&paths[0]);
        assert!(!Arc::ptr_eq(&old,&app.cuts[&paths[0]]));
        let _ = app.update(Message::Undo);
        assert!(app.cuts.is_empty() && app.visible.iter().all(|v| *v));
        app.cut_view(&paths[0]);
        let _ = app.update(Message::Redo);
        assert!(app.cuts.is_empty() && !app.visible[2]);
    }

    #[test]
    fn linking_another_model_reuses_unchanged_placed_layers() {
        let mut app = App::default();
        app.modeller.in_modeller = true;
        app.set_model(room());
        app.add_model(room());
        let before = app.model.clone().unwrap();
        app.add_model(room());
        let after = app.model.as_ref().unwrap();
        assert_eq!(after.layers.len(),6);
        for i in 0..4 {
            assert!(std::ptr::eq(&before.layers[i],&after.layers[i]));
        }
        let ids: std::collections::HashSet<_> = after.layers.iter().map(|l| l.elements[0].0).collect();
        assert_eq!(ids.len(),6);
    }

    fn off(name: &str) -> LayerSwitches {
        LayerSwitches::from([(name.to_string(), false)])
    }

    /// Look per kind of element: the tick turns the class off in this view alone, as the Layers tab
    /// does, and one undo step brings it back.
    #[test]
    fn a_class_is_switched_off_from_the_look_of_a_view() {
        let (mut app, plan) = app_with_plan();
        let class = crate::app::layer_group("Furniture").1.to_string();
        assert_eq!(app.class_layers(&class), [FURNITURE]);
        let _ = app.update(Message::ViewLookClass(class.clone()));
        // a press on the tick of the pane
        let press = |app: &mut App| {
            let rows = app.look_rows(&plan, app.theme.palette(), openaec_ui::Language::English);
            let mut ui = crate::app::test_ui_of(iced::Size::new(400.0, 1600.0), rows);
            ui.click("Visible").expect("the tick");
            let pressed: Vec<Message> = ui.into_messages().collect();
            assert!(matches!(&pressed[..], [Message::ClassShown(..)]), "{pressed:?}");
            for message in pressed {
                let _ = app.update(message);
            }
        };
        press(&mut app);
        assert_eq!((app.visible[WALLS], app.visible[FURNITURE]), (true, false));
        assert_eq!(app.document.view_layers(&plan), Some(&off("Furniture")), "kept in the document, with the view");
        let _ = app.update(Message::Undo);
        assert!(app.visible[FURNITURE], "one step back");
        let _ = app.update(Message::Redo);
        press(&mut app);
        assert!(app.visible[FURNITURE], "a second press shows it again");
        // the 3D view never followed
        press(&mut app);
        let _ = app.update(Message::SelectTab(0));
        assert!(app.visible[FURNITURE]);
    }

    #[test]
    fn a_layer_switched_off_in_a_floor_plan_stays_on_in_the_3d_view() {
        let (mut app, plan) = app_with_plan();
        let _ = app.update(Message::Layer(FURNITURE, false));
        assert!(!app.visible[FURNITURE]);
        assert_eq!(app.document.view_layers(&plan), Some(&off("Furniture")), "kept in the document");
        let _ = app.update(Message::SelectTab(0));
        assert!(app.visible[FURNITURE], "the 3D view keeps its own layers");
        let _ = app.update(Message::Layer(WALLS, false));
        assert_eq!(app.document.view_layers(&plan), Some(&off("Furniture")), "the plan's stay");
        let _ = app.update(Message::SelectTab(1));
        assert_eq!((app.visible[WALLS], app.visible[FURNITURE]), (true, false));
        let _ = app.update(Message::SelectTab(0));
        assert_eq!((app.visible[WALLS], app.visible[FURNITURE]), (false, true));
        // on again in the plan: it shows the layers as the model does
        let _ = app.update(Message::SelectTab(1));
        let _ = app.update(Message::AllLayers(true));
        assert!(app.document.view_layers(&plan).unwrap().is_empty());
    }

    #[test]
    fn undo_goes_back_through_the_switches_of_the_view_shown() {
        let (mut app, _) = app_with_plan();
        let _ = app.update(Message::SelectTab(0));
        let _ = app.update(Message::Layer(WALLS, false));
        let _ = app.update(Message::SelectTab(1));
        let _ = app.update(Message::Layer(FURNITURE, false));
        let _ = app.update(Message::Undo);
        assert!(app.visible[FURNITURE]);
        assert!(!app.history.can_undo(), "the 3D view's switch is not undone here");
        let _ = app.update(Message::SelectTab(0));
        assert!(!app.visible[WALLS]);
        let _ = app.update(Message::Undo);
        assert!(app.visible[WALLS]);
    }

    #[test]
    fn a_placed_view_is_cut_through_its_own_layers_and_picked_on_a_sheet_they_switch_it() {
        let (mut app, plan) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let sheet = Arc::<str>::from(app.document.sheets()[0].path.as_str());
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), plan.clone()));
        let all = app.cuts[&*plan].segments.len();
        // in the plan's own tab
        let _ = app.update(Message::SelectTab(1));
        let _ = app.update(Message::Layer(FURNITURE, false));
        let walls = app.cuts[&*plan].segments.len();
        assert!(walls < all, "cut again without the cupboard: {walls} of {all}");
        // picked on the sheet, while the 3D view is under it
        let _ = app.update(Message::SelectTab(0));
        let _ = app.update(Message::SelectTab(2));
        assert_eq!(app.active_doc_sheet.as_deref(), Some(&*sheet));
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::View(0))));
        let _ = app.update(Message::Layer(FURNITURE, true));
        assert!(app.document.view_layers(&plan).unwrap().is_empty());
        assert_eq!(app.cuts[&*plan].segments.len(), all);
        let _ = app.update(Message::Layer(WALLS, false));
        assert_eq!(app.document.view_layers(&plan), Some(&off("Walls")));
        assert!(app.visible[WALLS], "the 3D view under the sheet keeps its layers");
    }

    #[test]
    fn an_element_hidden_in_a_floor_plan_stays_in_the_3d_view_and_leaves_the_plans_drawing() {
        use crate::explode::UnitOwner;
        use crate::selection::Pickable;
        let (mut app, plan) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let sheet = Arc::<str>::from(app.document.sheets()[0].path.as_str());
        let _ = app.update(Message::PlaceOnSheet(sheet, plan.clone()));
        let all = app.cuts[&*plan].segments.len();
        let (walls, cupboard) = (app.unit_key(UnitOwner::Element(10)), app.unit_key(UnitOwner::Element(20)));
        // hidden in the plan's tab
        let _ = app.update(Message::SelectTab(1));
        app.click(Some(Pickable::Element(20)), false);
        let _ = app.update(Message::HideSelection);
        assert!(app.hidden.contains(&cupboard));
        assert!(app.document.view_hidden(&plan).unwrap().contains(&cupboard), "kept in the document");
        assert!(app.cuts[&*plan].segments.len() < all, "cut again without the cupboard");
        let _ = app.update(Message::SelectTab(0));
        assert!(app.hidden.is_empty(), "the 3D view hides nothing");
        // hidden in the 3D view: the plan keeps its own
        app.click(Some(Pickable::Element(10)), false);
        let _ = app.update(Message::HideSelection);
        let _ = app.update(Message::SelectTab(1));
        assert_eq!(app.hidden.iter().collect::<Vec<_>>(), [&cupboard]);
        let _ = app.update(Message::ShowAllElements);
        assert!(app.document.view_hidden(&plan).unwrap().is_empty());
        assert_eq!(app.cuts[&*plan].segments.len(), all);
        let _ = app.update(Message::SelectTab(0));
        assert_eq!(app.hidden.iter().collect::<Vec<_>>(), [&walls], "the walls stay hidden in the 3D view");
    }

    #[test]
    fn isolating_in_a_view_hides_the_rest_there_and_undo_brings_it_back() {
        use crate::explode::UnitOwner;
        use crate::selection::Pickable;
        let (mut app, plan) = app_with_plan();
        assert!(shows(&app, "Hidden elements") && shows(&app, "none"));
        app.click(Some(Pickable::Element(20)), false);
        let _ = app.update(Message::IsolateSelection);
        let walls = app.unit_key(UnitOwner::Element(10));
        assert_eq!(app.document.view_hidden(&plan).unwrap().iter().collect::<Vec<_>>(), [&walls]);
        let _ = app.update(Message::Undo);
        assert!(app.document.view_hidden(&plan).unwrap().is_empty());
        assert!(app.hidden.is_empty());
    }

    #[test]
    fn the_layers_are_in_the_right_pane_for_the_view_shown() {
        let (mut app, _) = app_with_plan();
        assert!(!shows(&app, "Furniture"), "no longer in the explorer");
        assert!(shows(&app, "VIEW"), "the properties name the view shown");
        assert!(shows(&app, "Floor plan"));
        let _ = app.update(Message::SideTab(SideTab::Layers));
        assert!(shows(&app, "Furniture"));
        assert!(shows(&app, "These layers apply to this view only"));
        let _ = app.update(Message::LayersQuery("furn".into()));
        assert!(!shows(&app, "Walls"));
        let _ = app.update(Message::AllLayers(false));
        assert!(app.visible[WALLS], "Hide all hides what the search finds");
        assert!(!app.visible[FURNITURE]);
        // on a sheet nothing is picked yet
        let _ = app.update(Message::NewSheet("Sheet"));
        assert!(shows(&app, "Pick a view on the sheet to switch its layers"));
    }

    #[test]
    fn discipline_changes_default_but_keeps_manual_overrides() {
        use bim_library::drawing::Discipline;
        let mut app = App::default();
        let mut model = room();
        Arc::get_mut(&mut model).unwrap().layers[1].name = "M-HVAC-DUCT".into();
        app.set_model(model);
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let path = app.active_plan.clone().unwrap();
        assert_eq!(app.view_visibility(&path), [true, false]);
        assert!(!app.discipline_default(&path, "Link / M-HVAC-DUCT", false));
        let _ = app.update(Message::ViewDiscipline(Some(Discipline::Services)));
        assert_eq!(app.visible, [true, true]);
        let _ = app.update(Message::ViewDiscipline(None));
        assert_eq!(app.visible, [true, false]);
        app.switch_layers(&[1], true);
        app.keep_view_layers();
        assert_eq!(app.view_visibility(&path), [true, true]);
    }
}
