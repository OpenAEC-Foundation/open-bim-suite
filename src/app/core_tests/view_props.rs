#![allow(unused_imports)]
use suite_app::app::common::view_props::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::layers::LayersOf;
use crate::app::{App, Message};
use crate::document::parse_elevation;
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use iced::widget::{row, text, text_input};
use iced::{Center, Element, Length};

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::core_tests::layers::tests::{app_with_plan, room, shows};
    use crate::app::paper::SheetPick;
    use crate::app::views::DocTab;
    use std::sync::Arc;

    fn type_in(app: &mut App, field: ViewField, typed: &str) {
        let _ = app.update(Message::ViewField(field, typed.into()));
    }

    /// The app with the plan of level 00 placed on a sheet (cut there), the sheet shown.
    fn plan_on_sheet() -> (App, Arc<str>) {
        let (mut app, plan) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let sheet = Arc::<str>::from(app.document.sheets()[0].path.as_str());
        let _ = app.update(Message::PlaceOnSheet(sheet, plan.clone()));
        assert!(app.cuts.contains_key(&*plan));
        (app, plan)
    }

    #[test]
    fn a_name_typed_renames_the_view_in_its_tab_and_in_the_ifcx() {
        let (mut app, plan) = app_with_plan();
        let other = app.document.levels()[1].path.clone();
        app.document.add_plan(&other).unwrap();
        type_in(&mut app, ViewField::Name, "Ground floor");
        assert_eq!(app.document.view_name(&plan), Some("Ground floor"));
        assert_eq!(app.tab_title(DocTab::Plan(0)), "Ground floor");
        let ifcx = serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap();
        assert!(ifcx.contains("Ground floor"), "{ifcx}");
        // empty, or the other plan's name: the view keeps its name, the field what was typed
        for typed in [" ", "01"] {
            type_in(&mut app, ViewField::Name, typed);
            assert_eq!(app.document.view_name(&plan), Some("Ground floor"), "{typed:?}");
            assert_eq!(app.view_field_text(&plan, ViewField::Name), typed);
        }
        let _ = app.update(Message::ViewFieldDone);
        assert_eq!(app.view_field_text(&plan, ViewField::Name), "Ground floor");
    }

    #[test]
    fn a_cut_height_or_view_depth_typed_cuts_the_plan_again_and_its_box_follows() {
        let (mut app, plan) = plan_on_sheet();
        let both = app.cuts[&*plan].segments.len();
        let _ = app.update(Message::SelectTab(1));
        assert_eq!(app.active_plan.as_deref(), Some(&*plan));
        assert_eq!(app.view_field_text(&plan, ViewField::Cut), "1.200");
        type_in(&mut app, ViewField::Cut, "2,5");
        assert_eq!(app.document.plan(&plan).unwrap().cut, 2.5);
        let walls = app.cuts[&*plan].segments.len();
        assert!(walls < both, "the cupboard is under the cut now: {walls} of {both}");
        assert!((app.section.expect("the tab's box").max.z - 2.5).abs() < 1e-4);
        type_in(&mut app, ViewField::Depth, "0.5 m");
        assert_eq!(app.document.plan(&plan).unwrap().depth, 0.5);
        assert!((app.section.unwrap().min.z + 0.5).abs() < 1e-4);
        // not a height, or under the view depth: not used, the field keeps what was typed
        for typed in ["", "abc", "-0,6"] {
            type_in(&mut app, ViewField::Cut, typed);
            assert_eq!(app.document.plan(&plan).unwrap().cut, 2.5, "{typed:?}");
            assert_eq!(app.view_field_text(&plan, ViewField::Cut), typed);
        }
        type_in(&mut app, ViewField::Depth, "-1");
        assert_eq!(app.document.plan(&plan).unwrap().depth, 0.5);
        let _ = app.update(Message::ViewFieldDone);
        assert_eq!(app.view_field_text(&plan, ViewField::Cut), "2.500");
        assert_eq!(app.view_field_text(&plan, ViewField::Depth), "0.500");
    }

    #[test]
    fn picked_on_a_sheet_a_view_is_typed_into_and_the_sheet_bar_follows() {
        let (mut app, plan) = plan_on_sheet();
        let both = app.cuts[&*plan].segments.len();
        let _ = app.update(Message::SelectTab(0));
        let _ = app.update(Message::SelectTab(2));
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::View(0))));
        assert_eq!(app.properties_view().as_deref(), Some(&*plan));
        type_in(&mut app, ViewField::Cut, "2.5");
        assert!(app.cuts[&*plan].segments.len() < both);
        assert_eq!(app.cut_edit, Some((plan.to_string(), "2.500".to_string())));
        // typed in the sheet bar, the right pane shows it
        let _ = app.update(Message::CutText("1.2".into()));
        let _ = app.update(Message::ApplyCut);
        assert_eq!(app.view_field_text(&plan, ViewField::Cut), "1.200");
        assert_eq!(app.cuts[&*plan].segments.len(), both);
    }

    #[test]
    fn a_sections_depth_typed_cuts_it_again() {
        let mut app = App::default();
        app.set_model(room());
        // across the room at y 2.5, looking to -y: the cupboard is cut, the wall at y 0 is seen
        let section = app.document.add_section("Section A", [9.0, 2.5], [-1.0, 2.5], 10.0).unwrap();
        let _ = app.update(Message::OpenPlan(Arc::from(section.as_str())));
        assert_eq!(app.active_plan.as_deref(), Some(section.as_str()));
        app.cut_view(&section);
        let lines = |app: &App| app.cuts[&section].segments.len() + app.cuts[&section].below.len();
        let far = lines(&app);
        let before = app.section;
        assert_eq!(app.view_field_text(&section, ViewField::Depth), "10.000");
        type_in(&mut app, ViewField::Depth, "1");
        assert_eq!(app.document.section(&section).unwrap().depth, 1.0);
        assert!(lines(&app) < far, "the wall at y 0 is out of sight: {} of {far}", lines(&app));
        assert_ne!(app.section, before, "its tab's box follows");
        type_in(&mut app, ViewField::Depth, "0");
        assert_eq!(app.document.section(&section).unwrap().depth, 1.0);
    }

    #[test]
    fn the_view_section_has_fields_for_what_can_be_typed() {
        let (mut app, _) = app_with_plan();
        assert!(shows(&app, "Cut height (m)"));
        assert!(shows(&app, "View depth (m)"));
        let _ = app.update(Message::SelectTab(0));
        assert!(shows(&app, "3D view"));
        assert!(!shows(&app, "Cut height (m)"), "the 3D view has none");
    }
}
